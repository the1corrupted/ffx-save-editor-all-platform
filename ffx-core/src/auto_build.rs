//! Auto-build: spend sphere levels on the grid the way a player would.
//!
//! Every character starts where they stand and walks along the grid's links, activating what they pass.
//! They head for their own abilities first (`OWN`), then for those of the characters whose path they
//! usually take next (`NEXT`), then for the nearest nodes left. Locks stay closed until a character has
//! to pass one, and only as many are opened as there are Key Spheres to use.
//!
//! What moving costs, as in the game: one sphere level for each new link, and one for up to four links
//! already travelled. A node can be activated from the node next to it, which costs no level.

use crate::edit::{self, AURON, KIMAHRI, LULU, TIDUS, WAKKA, YUNA};
use crate::save::Save;
use crate::sphere::{self, Grid, Walked, EMPTY_NODE, PARTY};
use crate::stat_caps;
use crate::strength::{self, Goal};
use crate::tables::SPHERE_GRID_NODES;
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

/// The abilities in each character's own section of the Standard grid: the part they can walk to
/// without opening a lock. The Expert grid has no such sections, so there these mark the usual path.
const OWN: [&[&str]; PARTY] = [
    &["Cheer", "Flee", "Haste", "Extract Speed", "Provoke", "Delay Attack", "Slow", "Slowga", "Delay Buster", "Hastega", "Quick Hit"],
    &[
        "Esuna", "NulBlaze", "Cure", "NulShock", "NulFrost", "NulTide", "Life", "Pray", "Cura", "Shell", "Protect", "Reflect", "Dispel",
        "Curaga", "Regen", "Holy",
    ],
    &["Power Break", "Extract Power", "Guard", "Magic Break", "Threaten", "Armor Break", "Mental Break", "Sentinel"],
    &["Lancet", "Scan", "Extract Mana", "Jinx"],
    &[
        "Dark Attack", "Silence Attack", "Extract Ability", "Aim", "Sleep Attack", "Dark Buster", "Drain", "Silence Buster", "Sleep Buster",
        "Osmose", "Triple Foul",
    ],
    &[
        "Thunder", "Fire", "Blizzard", "Water", "Focus", "Fira", "Thundara", "Watera", "Blizzara", "Reflex", "Bio", "Demi", "Waterga",
        "Thundaga", "Death", "Firaga", "Blizzaga", "Flare",
    ],
    &["Steal", "Use", "Luck", "Spare Change", "Mug", "Bribe"],
];

/// Where to go once their own abilities are done: whose abilities to go for, in order. The usual advice of
/// published guides (docs/DEVELOPMENT.md links them).
const NEXT: [&[usize]; PARTY] = [
    &[AURON, WAKKA],
    &[LULU],
    &[TIDUS, WAKKA],
    &[TIDUS, WAKKA],
    &[AURON, TIDUS],
    &[YUNA],
    &[TIDUS, LULU],
];
/// Kimahri's own section teaches little, so he takes these from Rikku's before anything else.
const KIMAHRI_FIRST: &[&str] = &["Steal", "Use"];

/// An own ability is only worth a trip that brings at least one new node for this many levels.
const LEVELS_PER_NODE: u32 = 3;
/// Before moving on to someone else's abilities, nodes up to this many levels away are picked up.
const NEARBY: u32 = 3;
/// Links already travelled that one sphere level covers.
const BACK: u32 = 4;

/// What Auto-build does for one character.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Route {
    /// Nodes to activate.
    pub nodes: BTreeSet<usize>,
    /// Links to travel, by their number in the save.
    pub links: BTreeSet<usize>,
    /// Where they end up.
    pub end: usize,
    /// Sphere levels used.
    pub used: u32,
    /// Sphere levels with nowhere to go.
    pub left: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Build {
    pub routes: [Route; PARTY],
    /// Locks to open. That empties the node for everyone.
    pub locks: BTreeSet<usize>,
}

impl Build {
    /// Bring everyone who has joined up to `goal`, spending the levels they have saved up too. Changes
    /// nothing yet.
    pub fn new(save: &Save, goal: &Goal) -> Result<Build, String> {
        let gaps = goal.gaps(save);
        Build::with(save, std::array::from_fn(|c| if goal.joined[c] { gaps[c] + strength::unspent(save, c) } else { 0 }), goal.keys)
    }

    /// Spend `levels` per character, opening locks with up to `keys` Key Spheres of each level.
    fn with(save: &Save, levels: [u32; PARTY], mut keys: [u32; 4]) -> Result<Build, String> {
        let grid = Grid::read(save)?;
        let count = grid.node_count();
        // `Walker` works with the nodes this grid has, not all the slots.
        let links = &sphere::neighbors(grid)[..count];
        let mut types = (0..count).map(|n| sphere::node_type(save, n)).collect::<Result<Vec<u8>, String>>()?;
        let before = types.clone();
        let mut out = Build::default();
        for (ch, levels) in levels.into_iter().enumerate() {
            let mut w = Walker {
                links,
                types: &mut types,
                keys: &mut keys,
                locks: &mut out.locks,
                goals: goals(ch),
                home: vec![false; count],
                active: (0..count).map(|n| sphere::activated(save, n, ch)).collect::<Result<_, String>>()?,
                travelled: (0..sphere::LINK_COUNT).map(|l| sphere::travelled(save, l, ch)).collect::<Result<_, String>>()?,
                at: sphere::position(save, ch)? as usize,
                levels,
                route: Route::default(),
            };
            if levels > 0 && w.at < count {
                if ch != KIMAHRI {
                    w.home = section(links, &before, w.at);
                }
                w.run();
            }
            out.routes[ch] = Route { end: w.at, used: levels - w.levels, left: w.levels, ..w.route };
        }
        Ok(out)
    }

    /// Nothing to change on the grid.
    pub fn is_empty(&self) -> bool {
        self.routes.iter().all(|r| r.nodes.is_empty() && r.links.is_empty())
    }

    /// The characters who get new nodes, and with them full HP and MP.
    pub fn built(&self) -> impl Iterator<Item = usize> + '_ {
        self.routes.iter().enumerate().filter(|(_, r)| !r.nodes.is_empty()).map(|(ch, _)| ch)
    }

    /// The nodes, links and locks of everyone together.
    pub fn walked(&self) -> Walked {
        let all = |of: fn(&Route) -> &BTreeSet<usize>| self.routes.iter().enumerate().flat_map(|(ch, r)| of(r).iter().map(move |&n| (n, ch))).collect();
        Walked { nodes: all(|r| &r.nodes), links: all(|r| &r.links), locks: self.locks.clone() }
    }

    /// Write nodes, locks, links, where everyone stands and their levels, spent and left. Current HP and
    /// MP then go to the new maximum: the game raises the maximum when it loads the save, but not these.
    pub fn apply(&self, save: &mut Save) -> Result<(), String> {
        sphere::walk(save, &self.walked())?;
        for (ch, r) in self.routes.iter().enumerate().filter(|(_, r)| r.used + r.left > 0) {
            sphere::set_position(save, ch, r.end as u32)?;
            let had = strength::unspent(save, ch) as i32;
            strength::change_levels(save, ch, r.used, r.left as i32 - had);
        }
        self.built().try_for_each(|ch| stat_caps::fill(save, ch))
    }
}

/// The node types that teach these abilities.
fn types(abilities: &[&str]) -> Vec<u8> {
    SPHERE_GRID_NODES.iter().filter(|e| sphere::is_ability(e.id()) && abilities.contains(&e.name)).map(|e| e.id()).collect()
}

/// What a character goes for, in order: their own abilities, then those of the characters in `NEXT`.
fn goals(ch: usize) -> Vec<Vec<u8>> {
    let first = (ch == KIMAHRI).then(|| types(KIMAHRI_FIRST));
    [types(OWN[ch])].into_iter().chain(first).chain(NEXT[ch].iter().map(|&c| types(OWN[c]))).collect()
}

/// The nodes within reach of `start` without opening a lock.
fn section(links: &[Vec<(usize, usize)>], types: &[u8], start: usize) -> Vec<bool> {
    let mut seen = vec![false; links.len()];
    seen[start] = true;
    let mut todo = vec![start];
    while let Some(n) = todo.pop() {
        for &(m, _) in &links[n] {
            if !seen[m] && !sphere::is_lock(types[m]) {
                seen[m] = true;
                todo.push(m);
            }
        }
    }
    seen
}

fn worth_it(p: &Path) -> bool {
    p.cost <= LEVELS_PER_NODE * (p.gain + 1)
}

/// Which Key Sphere opens a lock: 0 for level 1.
fn key_for(node_type: u8) -> Option<usize> {
    sphere::lock_level(node_type).map(|level| level - 1)
}

/// Nodes worth having. Luck is left out: Fortune Spheres are too rare to spend for the player.
fn wanted(t: u8) -> bool {
    sphere::is_ability(t) || sphere::stat_nodes(t).is_some_and(|n| n.stat != edit::LUCK)
}

/// A way to some node: the levels it costs, the new nodes on it, and each step's node and link.
struct Path {
    cost: u32,
    gain: u32,
    steps: Steps,
}

type Steps = Vec<(usize, usize)>;

/// One character on the grid. `links` holds each node's neighbours, with the link's number.
struct Walker<'a> {
    links: &'a [Vec<(usize, usize)>],
    types: &'a mut Vec<u8>,
    /// Key Spheres left, and the locks opened with them.
    keys: &'a mut [u32; 4],
    locks: &'a mut BTreeSet<usize>,
    /// The abilities to go for, in order: node types.
    goals: Vec<Vec<u8>>,
    /// Nodes to pick up before moving on to other characters' abilities: the ones no lock was in the way of
    /// at first. None for Kimahri, who has little to stay for.
    home: Vec<bool>,
    active: Vec<bool>,
    travelled: Vec<bool>,
    at: usize,
    levels: u32,
    route: Route,
}

impl Walker<'_> {
    fn run(&mut self) {
        self.activate_around();
        while self.levels > 0 {
            let Some(steps) = self.next() else { break };
            self.walk(steps);
        }
    }

    fn missing(&self, n: usize) -> bool {
        wanted(self.types[n]) && !self.active[n]
    }

    /// Activate the node underfoot and those next to it.
    fn activate_around(&mut self) {
        let links = self.links;
        for n in links[self.at].iter().map(|l| l.0).chain([self.at]) {
            if self.missing(n) {
                self.active[n] = true;
                self.route.nodes.insert(n);
            }
        }
    }

    /// The cheapest path to every node within reach, and of equally cheap ones that with most new nodes.
    /// Locks are in the way, unless `unlock` is set and there is a key for them.
    fn paths(&self, unlock: bool) -> Vec<Option<Path>> {
        // A state is a node and how many more travelled links the last level still covers.
        let index = |n: usize, back: u32| n * BACK as usize + back as usize;
        let mut best = vec![None; self.links.len() * BACK as usize];
        let mut from = vec![None; best.len()];
        let mut out: Vec<Option<Path>> = self.links.iter().map(|_| None).collect();
        let mut queue = BinaryHeap::from([(Reverse(0u32), 0u32, Reverse((self.at, 0u32)))]);
        best[index(self.at, 0)] = Some((0, Reverse(0)));
        while let Some((Reverse(cost), gain, Reverse((n, back)))) = queue.pop() {
            if best[index(n, back)] != Some((cost, Reverse(gain))) {
                continue;
            }
            if out[n].is_none() {
                let mut steps = vec![];
                let mut state = index(n, back);
                while let Some((before, link)) = from[state] {
                    steps.push((state / BACK as usize, link));
                    state = before;
                }
                steps.reverse();
                out[n] = Some(Path { cost, gain, steps });
            }
            for &(m, link) in &self.links[n] {
                if key_for(self.types[m]).is_some_and(|k| !unlock || self.keys[k] == 0) {
                    continue;
                }
                let (step, back_left) = self.step(link, back);
                let new = (cost + step, Reverse(gain + self.missing(m) as u32));
                let state = index(m, back_left);
                if best[state].is_none_or(|b| new < b) {
                    best[state] = Some(new);
                    from[state] = Some((index(n, back), link));
                    queue.push((Reverse(new.0), new.1 .0, Reverse((m, back_left))));
                }
            }
        }
        out
    }

    /// Levels a step costs, and the travelled links covered after it.
    fn step(&self, link: usize, back: u32) -> (u32, u32) {
        match (self.travelled[link], back) {
            (false, _) => (1, 0),
            (true, 0) => (1, BACK - 1),
            (true, b) => (0, b - 1),
        }
    }

    /// Where to go next. Locks are only opened for someone else's abilities, or if nothing else is left.
    fn next(&self) -> Option<Steps> {
        let open = self.paths(false);
        if let Some(steps) = self.nearest(&open, |m, p| self.goals[0].contains(&self.types[m]) && worth_it(p)) {
            return Some(steps);
        }
        let locked = self.paths(true);
        for goal in &self.goals[1..] {
            let theirs = |m: usize, _: &Path| goal.contains(&self.types[m]);
            let steps = self.nearest(&open, |m, p| self.home[m] && p.cost <= NEARBY);
            if let Some(steps) = steps.or_else(|| self.nearest(&open, theirs)).or_else(|| self.nearest(&locked, theirs)) {
                return Some(steps);
            }
        }
        self.nearest(&open, |_, _| true).or_else(|| self.nearest(&locked, |_, _| true))
    }

    /// The way to the nearest missing node that `suits`, given the node and the path. Standing next to it
    /// is enough.
    fn nearest(&self, paths: &[Option<Path>], suits: impl Fn(usize, &Path) -> bool) -> Option<Steps> {
        let reach = |n: usize| self.links[n].iter().map(|l| l.0).chain([n]);
        let found = paths.iter().enumerate().filter_map(|(n, p)| Some((n, p.as_ref()?)));
        let suited = found.filter(|&(n, p)| reach(n).any(|m| self.missing(m) && suits(m, p)));
        suited.min_by_key(|(n, p)| (p.cost, *n)).map(|(_, p)| p.steps.clone())
    }

    /// Follow a path until it ends or the levels or keys run out, opening the locks on it.
    fn walk(&mut self, steps: Steps) {
        let mut back = 0;
        for (n, link) in steps {
            let (cost, back_left) = self.step(link, back);
            if cost > self.levels {
                return;
            }
            if let Some(key) = key_for(self.types[n]) {
                if self.keys[key] == 0 {
                    return;
                }
                self.keys[key] -= 1;
                self.locks.insert(n);
                self.types[n] = EMPTY_NODE;
            }
            self.levels -= cost;
            back = back_left;
            if !self.travelled[link] {
                self.travelled[link] = true;
                self.route.links.insert(link);
            }
            self.at = n;
            self.activate_around();
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/auto_build.rs"]
mod tests;
