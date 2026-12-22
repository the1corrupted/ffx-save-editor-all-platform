//! Auto-build: spend sphere levels on the grid the way a player would.
//!
//! Every character starts where they stand and walks along the grid's links, activating what they pass.
//! They head for their own abilities first (`OWN`), then for those of the characters whose path they
//! usually take next (`NEXT`), then for the nearest nodes left. Locks stay closed until a character has
//! to pass one, and only as many are opened as there are Key Spheres to use.
//!
//! What moving costs, as in the game: one sphere level for each new link, and one for up to four links
//! already travelled. A node can be activated from the node next to it, which costs no level.

use crate::save::Save;
use crate::sphere::{self, Grid, EMPTY_NODE, PARTY};
use crate::stat_caps;
use crate::strength::{self, Goal};
use crate::tables::SPHERE_GRID_NODES;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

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
const TIDUS: usize = 0;
const YUNA: usize = 1;
const AURON: usize = 2;
const KIMAHRI: usize = 3;
const WAKKA: usize = 4;
const LULU: usize = 5;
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
        let mut links = vec![vec![]; count];
        for (i, (a, b)) in sphere::links(grid).into_iter().enumerate() {
            links[a].push((b, i));
            links[b].push((a, i));
        }
        let mut types = (0..count).map(|n| sphere::node_type(save, n)).collect::<Result<Vec<u8>, String>>()?;
        let before = types.clone();
        let mut out = Build::default();
        for (ch, levels) in levels.into_iter().enumerate() {
            let mut w = Walker {
                links: &links,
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
                    w.home = section(&links, &before, w.at);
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

    /// Write nodes, locks, links, where everyone stands and their levels, spent and left. Current HP and
    /// MP then go to the new maximum: the game raises the maximum when it loads the save, but not these.
    pub fn apply(&self, save: &mut Save) -> Result<(), String> {
        let act: BTreeMap<_, _> = self.routes.iter().enumerate().flat_map(|(ch, r)| r.nodes.iter().map(move |&n| ((n, ch), true))).collect();
        sphere::change_nodes(save, &self.locks.iter().map(|&n| (n, EMPTY_NODE)).collect(), &act)?;
        for (ch, r) in self.routes.iter().enumerate().filter(|(_, r)| r.used + r.left > 0) {
            for &l in &r.links {
                sphere::set_travelled(save, l, ch)?;
            }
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
    match node_type {
        39 => Some(0),
        40 => Some(1),
        41 => Some(3),
        t if sphere::is_lock(t) => Some(2),
        _ => None,
    }
}

/// Nodes worth having. Luck is left out: Fortune Spheres are too rare to spend for the player.
fn wanted(t: u8) -> bool {
    sphere::is_ability(t) || sphere::is_stat(t) && !(22..=25).contains(&t)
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
mod tests {
    use super::*;
    use crate::abilities;
    use crate::fixtures::{early, later};
    use crate::sphere::{node_type, set_node_type, GRID_FLAGS, NODE_SLOTS};

    const LEVELS: [u32; PARTY] = [40, 38, 30, 34, 38, 38, 20];

    /// The start of the game on each grid. The grids' own contents aren't in the save, so Original and
    /// Expert get a mix of nodes and locks, and starting points anywhere.
    fn saves() -> Vec<Save> {
        let mut out = vec![early(), later()];
        for bit in [None, Some(7)] {
            let mut s = early();
            s.set_bit(GRID_FLAGS, 6, false).unwrap();
            if let Some(b) = bit {
                s.set_bit(GRID_FLAGS, b, true).unwrap();
            }
            for n in 0..NODE_SLOTS {
                let t = if n % 17 == 5 { 39 + (n % 3) as u8 } else if n % 6 == 0 { 42 + (n / 6 % 85) as u8 } else if n % 4 == 0 { 1 } else { 2 + (n % 37) as u8 };
                s.set(sphere::node_offset(n), &[t, 0]).unwrap();
            }
            s.set(sphere::LINKS, &[0; sphere::LINK_COUNT]).unwrap();
            for c in 0..PARTY {
                sphere::set_position(&mut s, c, 100 * c as u32 + 8).unwrap();
                abilities::all().iter().for_each(|a| abilities::set(&mut s, c, a, false).unwrap());
            }
            out.push(s);
        }
        out
    }

    /// The nodes a character's travelled links lead to from where they stand.
    fn reached(s: &Save, ch: usize) -> BTreeSet<usize> {
        let links = sphere::links(Grid::read(s).unwrap());
        let mut seen = BTreeSet::from([sphere::position(s, ch).unwrap() as usize]);
        loop {
            let before = seen.len();
            for (i, &(a, b)) in links.iter().enumerate().filter(|(i, _)| sphere::travelled(s, *i, ch).unwrap()) {
                if seen.contains(&a) || seen.contains(&b) {
                    assert!(i < sphere::LINK_COUNT);
                    seen.extend([a, b]);
                }
            }
            if seen.len() == before {
                return seen;
            }
        }
    }

    #[test]
    fn link_numbers_match_the_save() {
        // In a real save, the links a character has travelled lead to where they stand.
        let s = later();
        let links = sphere::links(Grid::Standard);
        assert_eq!(links.len(), sphere::LINK_COUNT);
        for ch in 0..PARTY {
            let reached = reached(&s, ch);
            let mine: Vec<_> = (0..links.len()).filter(|&i| sphere::travelled(&s, i, ch).unwrap()).collect();
            assert!(mine.iter().all(|&i| reached.contains(&links[i].0)), "{ch}");
        }
        assert!((0..links.len()).any(|i| sphere::travelled(&s, i, 0).unwrap()));
    }

    #[test]
    fn own_abilities_are_those_of_the_standard_sections() {
        let s = early();
        let links = sphere::links(Grid::Standard);
        for ch in 0..PARTY {
            let mut seen = BTreeSet::from([sphere::position(&s, ch).unwrap() as usize]);
            loop {
                let more: Vec<usize> = links
                    .iter()
                    .flat_map(|&(a, b)| [(a, b), (b, a)])
                    .filter(|(a, b)| seen.contains(a) && !seen.contains(b) && !sphere::is_lock(node_type(&s, *b).unwrap()))
                    .map(|(_, b)| b)
                    .collect();
                if more.is_empty() {
                    break;
                }
                seen.extend(more);
            }
            let there: BTreeSet<u8> = seen.iter().map(|&n| node_type(&s, n).unwrap()).filter(|&t| sphere::is_ability(t)).collect();
            assert_eq!(goals(ch)[0].iter().copied().collect::<BTreeSet<_>>(), there, "{ch}");
            assert_eq!(goals(ch)[0].len(), OWN[ch].len());
        }
    }

    #[test]
    fn only_takes_paths_a_player_could() {
        for (i, s) in saves().iter().enumerate() {
            for keys in [[0; 4], [9; 4]] {
                let b = Build::with(s, LEVELS, keys).unwrap();
                let mut new = s.clone();
                b.apply(&mut new).unwrap();
                let links = sphere::links(Grid::read(s).unwrap());
                for (ch, r) in b.routes.iter().enumerate() {
                    assert_eq!(r.used + r.left, LEVELS[ch]);
                    assert!(r.links.len() as u32 <= r.used, "each new link costs a level");
                    assert_eq!(strength::spent(&new, ch), strength::spent(s, ch) + r.used);
                    assert_eq!(strength::unspent(&new, ch), r.left);
                    let reached = reached(&new, ch);
                    assert!(r.links.iter().all(|&l| reached.contains(&links[l].0) && reached.contains(&links[l].1)), "save {i} character {ch}");
                    for &n in &r.nodes {
                        assert!(wanted(node_type(s, n).unwrap()) && !sphere::activated(s, n, ch).unwrap());
                        assert!(sphere::activated(&new, n, ch).unwrap());
                        let beside = links.iter().any(|&(a, b)| a == n && reached.contains(&b) || b == n && reached.contains(&a));
                        assert!(beside || reached.contains(&n), "save {i} character {ch}: node {n} is off the path");
                    }
                    assert!(reached.iter().all(|&n| !sphere::is_lock(node_type(&new, n).unwrap())), "never through a closed lock");
                }
                assert!(!b.is_empty());
                assert!(keys != [0; 4] || b.locks.is_empty(), "no keys, no locks opened");
                assert_eq!(abilities::sync(&mut new.clone()).unwrap(), [], "abilities follow the nodes");
                for ch in b.built() {
                    let hp_mp = |i| new.uint(148 * ch + i, 4).unwrap();
                    assert_eq!((hp_mp(22056), hp_mp(22060)), stat_caps::maximum(&new, ch).unwrap(), "full HP and MP");
                }
                // Nothing already active is switched off, and only grid, levels, abilities, HP and MP change.
                for n in 0..NODE_SLOTS {
                    let o = sphere::node_offset(n) + 1;
                    assert_eq!(new.buf[o] & s.buf[o], s.buf[o]);
                }
                let per_char = |i: usize| i >= 22032 && matches!(22032 + (i - 22032) % 148, 22056..=22071 | 22087 | 22088 | 22090..=22101);
                for i in (0..s.buf.len()).filter(|&i| s.buf[i] != new.buf[i]) {
                    let grid = (sphere::NODES..sphere::NODES + 2 * NODE_SLOTS).contains(&i)
                        || (sphere::LINKS..sphere::LINKS + sphere::LINK_COUNT).contains(&i)
                        || (sphere::POSITIONS..sphere::POSITIONS + 2 * PARTY).contains(&i);
                    assert!(grid || per_char(i), "{i}");
                }
            }
        }
    }

    fn learned(before: &Save, r: &Route) -> BTreeSet<&'static str> {
        let name = |n: &usize| SPHERE_GRID_NODES.iter().find(|e| e.id() == node_type(before, *n).unwrap()).unwrap().name;
        r.nodes.iter().map(name).collect()
    }

    #[test]
    fn follows_the_own_section_before_the_next() {
        let s = early();
        let b = Build::with(&s, [102, 0, 0, 0, 0, 0, 0], [9; 4]).unwrap();
        assert!(["Haste", "Hastega", "Slowga", "Delay Buster"].iter().all(|a| learned(&s, &b.routes[0]).contains(a)));
        assert!(b.locks.is_empty(), "there was more to do in his own section");
        assert_eq!(b.routes[1], Route { end: sphere::position(&s, 1).unwrap() as usize, ..Route::default() });
        // After that, Tidus moves on to Auron's.
        let b = Build::with(&s, [220, 0, 0, 0, 0, 0, 0], [9; 4]).unwrap();
        assert!(["Quick Hit", "Armor Break"].iter().all(|a| learned(&s, &b.routes[0]).contains(a)));
    }

    #[test]
    fn kimahri_takes_steal_and_use_and_then_the_path_of_tidus() {
        let s = early();
        let b = Build::with(&s, [0, 0, 0, 60, 0, 0, 0], [9; 4]).unwrap();
        let got = learned(&s, &b.routes[3]);
        assert!(["Jinx", "Steal", "Use", "Haste"].iter().all(|a| got.contains(a)), "{got:?}");
        assert!(!b.locks.is_empty());
        // Without a key he stays in his own small section, and the rest of the levels is left.
        let shut = Build::with(&s, [0, 0, 0, 100, 0, 0, 0], [0; 4]).unwrap();
        assert!(shut.locks.is_empty() && shut.routes[3].left > 0);
    }

    #[test]
    fn spends_levels_saved_up_too() {
        let mut s = early();
        strength::change_levels(&mut s, 0, 0, 30);
        let goal = crate::chapter::all()[31].goal.clone();
        let b = Build::new(&s, &goal).unwrap();
        assert_eq!((b.routes[0].used, b.routes[0].left), (35, 0), "5 in the save, 30 more, and he needs none from the chapter");
        let b = Build::new(&early(), &goal).unwrap();
        assert_eq!(b.routes[0].used, goal.level);
        assert_eq!(b.routes[6].used, 0, "Rikku hasn't joined");
    }

    #[test]
    fn walking_back_costs_a_level_per_four_links() {
        // A line of travelled links with one missing node past its end.
        let links: Vec<Vec<(usize, usize)>> = (0..11).map(|n: usize| [n.checked_sub(1).map(|p| (p, p)), (n < 10).then_some((n + 1, n))].into_iter().flatten().collect()).collect();
        let mut types = vec![EMPTY_NODE; 11];
        types[10] = 2;
        let mut w = Walker {
            links: &links,
            types: &mut types,
            keys: &mut [0; 4],
            locks: &mut BTreeSet::new(),
            goals: vec![vec![]],
            home: vec![true; 11],
            active: vec![false; 11],
            travelled: (0..10).map(|l| l < 8).collect(),
            at: 0,
            levels: 5,
            route: Route::default(),
        };
        w.run();
        // Eight links back for two levels, then one new link; the node is active from the one before it.
        assert_eq!((w.at, w.levels, w.route.nodes.len(), w.route.links.len()), (9, 2, 1, 1));
    }

    #[test]
    fn odd_saves_are_left_alone() {
        let mut s = early();
        sphere::set_position(&mut s, 0, 60000).unwrap();
        let b = Build::with(&s, [10, 0, 0, 0, 0, 0, 0], [0; 4]).unwrap();
        assert!(b.is_empty() && b.routes[0].left == 10);
        // A grid emptied in the editor has nothing to spend levels on.
        let mut s = early();
        for n in 0..NODE_SLOTS {
            set_node_type(&mut s, n, EMPTY_NODE).unwrap();
        }
        let b = Build::with(&s, LEVELS, [9; 4]).unwrap();
        assert!(b.is_empty() && std::array::from_fn(|c| b.routes[c].left) == LEVELS);
        // Nothing to spend them on, so they are there for the player.
        let mut new = s.clone();
        b.apply(&mut new).unwrap();
        assert!((0..PARTY).all(|c| strength::unspent(&new, c) == LEVELS[c] && strength::spent(&new, c) == strength::spent(&s, c)));
    }
}
