//! Auto-build: spend sphere levels on the grid the way a player would.
//!
//! Every character starts where they stand and walks along the grid's links, activating what they pass.
//! They head for their own abilities first (`OWN`), nearest first, then for the nearest nodes left. Locks
//! stay closed until a character has nothing else within reach, and only as many are opened as there are
//! Key Spheres to use.
//!
//! What moving costs, as in the game: one sphere level for each new link, and one for up to four links
//! already travelled. A node can be activated from the node next to it, which costs no level.

use crate::save::Save;
use crate::sphere::{self, Grid, EMPTY_NODE, PARTY};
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

/// An own ability is only worth a trip that brings at least one new node for this many levels.
const LEVELS_PER_NODE: u32 = 3;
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
    /// Bring everyone who has joined up to `goal`. Changes nothing yet.
    pub fn new(save: &Save, goal: &Goal) -> Result<Build, String> {
        Build::with(save, goal.gaps(save), goal.keys)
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
        let mut out = Build::default();
        for (ch, levels) in levels.into_iter().enumerate() {
            let mut w = Walker {
                links: &links,
                types: &mut types,
                own: own(ch),
                active: (0..count).map(|n| sphere::activated(save, n, ch)).collect::<Result<_, String>>()?,
                travelled: (0..sphere::LINK_COUNT).map(|l| sphere::travelled(save, l, ch)).collect::<Result<_, String>>()?,
                at: sphere::position(save, ch)? as usize,
                levels,
                route: Route::default(),
            };
            if levels > 0 && w.at < count {
                w.run(&mut keys, &mut out.locks);
            }
            out.routes[ch] = Route { end: w.at, used: levels - w.levels, left: w.levels, ..w.route };
        }
        Ok(out)
    }

    /// Nothing to change on the grid.
    pub fn is_empty(&self) -> bool {
        self.routes.iter().all(|r| r.nodes.is_empty() && r.links.is_empty())
    }

    /// Write the grid part: nodes, locks, links, where everyone stands and the levels spent.
    pub fn apply(&self, save: &mut Save) -> Result<(), String> {
        let act: BTreeMap<_, _> = self.routes.iter().enumerate().flat_map(|(ch, r)| r.nodes.iter().map(move |&n| ((n, ch), true))).collect();
        sphere::change_nodes(save, &self.locks.iter().map(|&n| (n, EMPTY_NODE)).collect(), &act)?;
        for (ch, r) in self.routes.iter().enumerate().filter(|(_, r)| r.used > 0) {
            for &l in &r.links {
                sphere::set_travelled(save, l, ch)?;
            }
            sphere::set_position(save, ch, r.end as u32)?;
            strength::spend(save, ch, r.used);
        }
        Ok(())
    }

    /// Levels with nowhere to go, for the player to spend.
    pub fn left(&self) -> [u32; PARTY] {
        std::array::from_fn(|c| self.routes[c].left)
    }
}

/// Node types that teach a character's own abilities.
fn own(ch: usize) -> Vec<u8> {
    SPHERE_GRID_NODES.iter().filter(|e| sphere::is_ability(e.id()) && OWN[ch].contains(&e.name)).map(|e| e.id()).collect()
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
    own: Vec<u8>,
    active: Vec<bool>,
    travelled: Vec<bool>,
    at: usize,
    levels: u32,
    route: Route,
}

impl Walker<'_> {
    fn run(&mut self, keys: &mut [u32; 4], locks: &mut BTreeSet<usize>) {
        self.activate_around();
        while self.levels > 0 {
            let paths = self.paths();
            if let Some(path) = self.next(&paths) {
                self.walk(path);
            } else if let Some((path, lock, key)) = self.next_lock(&paths, keys) {
                self.walk(path);
                keys[key] -= 1;
                locks.insert(lock);
                self.types[lock] = EMPTY_NODE;
            } else {
                break;
            }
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
    fn paths(&self) -> Vec<Option<Path>> {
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
                if sphere::is_lock(self.types[m]) {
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

    /// Where to go next: the nearest own ability that is worth the trip, else the nearest missing node.
    fn next(&self, paths: &[Option<Path>]) -> Option<Steps> {
        let mut nearest: [Option<(u32, usize)>; 2] = [None; 2];
        for (n, path) in paths.iter().enumerate() {
            let Some(p) = path else { continue };
            for m in self.links[n].iter().map(|l| l.0).chain([n]).filter(|&m| self.missing(m)) {
                let own = self.own.contains(&self.types[m]) && p.cost <= LEVELS_PER_NODE * (p.gain + 1);
                let slot = &mut nearest[!own as usize];
                if slot.is_none_or(|s| (p.cost, n) < s) {
                    *slot = Some((p.cost, n));
                }
            }
        }
        let (_, n) = nearest[0].or(nearest[1])?;
        paths[n].as_ref().map(|p| p.steps.clone())
    }

    /// The nearest lock that a key is left for and that hides something to activate: the way to the node
    /// before it, the lock, and the key.
    fn next_lock(&self, paths: &[Option<Path>], keys: &[u32; 4]) -> Option<(Steps, usize, usize)> {
        let mut near = vec![];
        for (n, path) in paths.iter().enumerate() {
            let Some(p) = path else { continue };
            for &(lock, _) in &self.links[n] {
                if key_for(self.types[lock]).is_some_and(|k| keys[k] > 0) && p.cost < self.levels {
                    near.push((p.cost, lock, n));
                }
            }
        }
        near.sort_unstable();
        let (_, lock, n) = near.into_iter().find(|&(_, lock, _)| self.hides_something(lock, paths))?;
        Some((paths[n].as_ref()?.steps.clone(), lock, key_for(self.types[lock])?))
    }

    /// Whether opening a lock brings a missing node within reach.
    fn hides_something(&self, lock: usize, paths: &[Option<Path>]) -> bool {
        let mut seen = BTreeSet::from([lock]);
        let mut todo = vec![lock];
        while let Some(n) = todo.pop() {
            for &(m, _) in &self.links[n] {
                if self.missing(m) {
                    return true;
                }
                if paths[m].is_none() && !sphere::is_lock(self.types[m]) && seen.insert(m) {
                    todo.push(m);
                }
            }
        }
        false
    }

    /// Follow a path until it ends or the levels run out.
    fn walk(&mut self, steps: Steps) {
        let mut back = 0;
        for (n, link) in steps {
            let (cost, back_left) = self.step(link, back);
            if cost > self.levels {
                return;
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
            assert_eq!(own(ch).into_iter().collect::<BTreeSet<_>>(), there, "{ch}");
            assert_eq!(own(ch).len(), OWN[ch].len());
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
                // Nothing already active is switched off, and only grid, levels spent and abilities change.
                for n in 0..NODE_SLOTS {
                    let o = sphere::node_offset(n) + 1;
                    assert_eq!(new.buf[o] & s.buf[o], s.buf[o]);
                }
                let per_char = |i: usize| i >= 22032 && matches!(22032 + (i - 22032) % 148, 22088 | 22090..=22101);
                for i in (0..s.buf.len()).filter(|&i| s.buf[i] != new.buf[i]) {
                    let grid = (sphere::NODES..sphere::NODES + 2 * NODE_SLOTS).contains(&i)
                        || (sphere::LINKS..sphere::LINKS + sphere::LINK_COUNT).contains(&i)
                        || (sphere::POSITIONS..sphere::POSITIONS + 2 * PARTY).contains(&i);
                    assert!(grid || per_char(i), "{i}");
                }
            }
        }
    }

    #[test]
    fn follows_the_section_and_opens_locks_last() {
        let s = early();
        let b = Build::with(&s, [102, 0, 0, 30, 0, 0, 0], [9; 4]).unwrap();
        let teaches = |r: &Route, name: &str| r.nodes.iter().any(|&n| SPHERE_GRID_NODES.iter().any(|e| e.id() == node_type(&s, n).unwrap() && e.name == name));
        assert!(["Haste", "Hastega", "Slowga", "Delay Buster"].iter().all(|a| teaches(&b.routes[0], a)));
        assert!(teaches(&b.routes[3], "Jinx"));
        assert!(b.locks.is_empty(), "there was more to do in their own sections");
        assert_eq!(b.routes[1], Route { end: sphere::position(&s, 1).unwrap() as usize, ..Route::default() });
        // Kimahri's section is small: past it he needs a key, and without one the levels are left over.
        let far = [0, 0, 0, 100, 0, 0, 0];
        let open = Build::with(&s, far, [1, 0, 0, 0]).unwrap();
        let shut = Build::with(&s, far, [0; 4]).unwrap();
        assert_eq!((open.locks.len(), shut.locks.len()), (1, 0));
        assert!(shut.routes[3].left > 0 && open.routes[3].nodes.len() > shut.routes[3].nodes.len());
        assert_eq!(shut.left()[3], shut.routes[3].left);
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
            own: vec![],
            active: vec![false; 11],
            travelled: (0..10).map(|l| l < 8).collect(),
            at: 0,
            levels: 5,
            route: Route::default(),
        };
        w.run(&mut [0; 4], &mut BTreeSet::new());
        // Eight links back for two levels, then one new link; the node is active from the one before it.
        assert_eq!((w.at, w.levels, w.route.nodes.len(), w.route.links.len()), (9, 2, 1, 1));
    }

    #[test]
    fn odd_saves_are_left_alone() {
        let mut s = early();
        sphere::set_position(&mut s, 0, 60000).unwrap();
        let b = Build::with(&s, [10, 0, 0, 0, 0, 0, 0], [0; 4]).unwrap();
        assert!(b.is_empty() && b.left()[0] == 10);
        // A grid emptied in the editor has nothing to spend levels on.
        let mut s = early();
        for n in 0..NODE_SLOTS {
            set_node_type(&mut s, n, EMPTY_NODE).unwrap();
        }
        let b = Build::with(&s, LEVELS, [9; 4]).unwrap();
        assert!(b.is_empty() && b.left() == LEVELS);
        let mut same = s.clone();
        b.apply(&mut same).unwrap();
        assert!(same.buf == s.buf);
    }
}
