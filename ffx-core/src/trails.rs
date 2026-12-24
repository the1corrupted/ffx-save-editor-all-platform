//! The trails on the sphere grid: which of its links each character has walked along (`sphere::travelled`).
//!
//! In the game a trail comes from walking. An editor that only unlocks nodes leaves it out, so here every change to
//! the nodes takes the trails along (`follow`), and a save from such an editor gets the missing ones (`fill_in`).
//! The grid's map alone says which nodes are neighbors.
//!
//! * A node someone unlocks gets a trail to each neighbor they have. From there a trail also runs through empty nodes,
//!   which hold nothing to unlock, to the nearest node they have that way. A locked node or a lock stops it, and a
//!   trail that would lead nowhere isn't drawn: a node on its own stays without one.
//! * A node they lose takes the trails that touch it along.
//! * Opening a lock lets the trails through that it was stopping.
//!
//! Max Stats unlocks so much at once that this would light nearly every link. It draws one route instead, from where
//! the character starts the game (`retrace`).
//!
//! Moving a character draws the way they would walk there (`way_to_character`). A closed lock stops it, and opening that
//! lock carries it on.
//!
//! Auto-build walks the grid as a player would and writes its own trails (`auto_build`).

use crate::new_save;
use crate::save::Save;
use crate::sphere::{self, Grid, EMPTY_NODE, NODES, NODE_SLOTS, PARTY};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::sync::OnceLock;

/// For each node, its neighbors and the number of the link to each.
type Neighbors = Vec<Vec<(usize, usize)>>;

fn neighbors(grid: Grid) -> &'static Neighbors {
    static ALL: [OnceLock<Neighbors>; 3] = [const { OnceLock::new() }; 3];
    ALL[grid as usize].get_or_init(|| {
        let mut out = vec![vec![]; NODE_SLOTS];
        for (link, (a, b)) in sphere::links(grid).into_iter().enumerate() {
            out[a].push((b, link));
            out[b].push((a, link));
        }
        out
    })
}

/// Every node's type and activation bits, to compare with later.
pub(crate) fn nodes(s: &Save) -> Vec<u8> {
    s.buf[NODES..NODES + 2 * NODE_SLOTS].to_vec()
}

/// One character's side of the grid.
struct Trails<'a> {
    near: &'static Neighbors,
    save: &'a mut Save,
    ch: usize,
}

impl Trails<'_> {
    /// They have unlocked it, and there is something in it.
    fn has(&self, node: usize) -> bool {
        has(&self.save.buf[NODES..], node, self.ch)
    }

    fn is_empty(&self, node: usize) -> bool {
        sphere::node_type(self.save, node) == Ok(EMPTY_NODE)
    }

    fn on(&self, link: usize) -> bool {
        sphere::travelled(self.save, link, self.ch) == Ok(true)
    }

    /// The way from `node` to the nearest node they have, for each direction that leads to one through empty nodes alone.
    /// Of two ways to the same node only the shorter one counts. Links that already have a trail cost nothing.
    fn ways(&self, node: usize) -> BTreeMap<usize, Vec<usize>> {
        let mut ways: BTreeMap<usize, (usize, usize, Vec<usize>)> = BTreeMap::new();
        for &(first, link) in &self.near[node] {
            // (new links, all links, node), and how each node was reached.
            let mut queue = BinaryHeap::from([Reverse((usize::from(!self.on(link)), 1, first))]);
            let mut from: BTreeMap<usize, (usize, usize)> = [(first, (node, link))].into();
            let mut best: BTreeMap<usize, (usize, usize)> = [(first, (usize::from(!self.on(link)), 1))].into();
            while let Some(Reverse((new, all, at))) = queue.pop() {
                if best[&at] != (new, all) {
                    continue;
                }
                if self.has(at) {
                    let mut way = vec![];
                    let mut n = at;
                    while n != node {
                        let (before, link) = from[&n];
                        way.push(link);
                        n = before;
                    }
                    if ways.get(&at).is_none_or(|w| (new, all) < (w.0, w.1)) {
                        ways.insert(at, (new, all, way));
                    }
                    break;
                }
                if !self.is_empty(at) {
                    continue;
                }
                for &(next, link) in &self.near[at] {
                    let cost = (new + usize::from(!self.on(link)), all + 1);
                    if next != node && best.get(&next).is_none_or(|&b| cost < b) {
                        best.insert(next, cost);
                        from.insert(next, (at, link));
                        queue.push(Reverse((cost.0, cost.1, next)));
                    }
                }
            }
        }
        ways.into_iter().map(|(to, (_, _, way))| (to, way)).collect()
    }

    fn draw(&mut self, ways: BTreeMap<usize, Vec<usize>>) -> Result<(), String> {
        ways.into_values().flatten().try_for_each(|link| sphere::set_travelled(self.save, link, self.ch, true))
    }

    /// Draw a route from `root` to everything they have that no lock is in the way of, always going on to what is
    /// nearest to the route so far. `reached` gets the nodes on it, and what it holds already is left alone.
    fn walk_from(&mut self, root: usize, reached: &mut [bool]) -> Result<(), String> {
        if root >= NODE_SLOTS || reached[root] {
            return Ok(());
        }
        let near = self.near;
        let standing = sphere::position(self.save, self.ch)? as usize;
        // From the route to each node: (abilities to pass that they don't have, new links), and the step before it.
        let mut best = vec![(usize::MAX, usize::MAX); NODE_SLOTS];
        let mut from = vec![None; NODE_SLOTS];
        best[root] = (0, 0);
        reached[root] = true;
        let mut queue = BinaryHeap::from([Reverse((best[root], root))]);
        while let Some(Reverse((cost, at))) = queue.pop() {
            if best[at] != cost {
                continue;
            }
            if !reached[at] && (self.has(at) || at == standing) {
                let mut n = at;
                while let (false, Some((before, link))) = (reached[n], from[n]) {
                    sphere::set_travelled(self.save, link, self.ch, true)?;
                    reached[n] = true;
                    best[n] = (0, 0);
                    queue.push(Reverse((best[n], n)));
                    n = before;
                }
                continue;
            }
            for &(next, link) in &near[at] {
                let t = sphere::node_type(self.save, next)?;
                let mine = self.has(next) || t == EMPTY_NODE;
                if !mine && !sphere::is_ability(t) {
                    continue;
                }
                let new = !self.on(link);
                let cost = (best[at].0 + usize::from(new && !mine), best[at].1 + usize::from(new));
                if cost < best[next] {
                    best[next] = cost;
                    from[next] = Some((at, link));
                    queue.push(Reverse((cost, next)));
                }
            }
        }
        Ok(())
    }

    /// Take away the trails that touch a node, and what is left of those that came to it through empty nodes.
    fn erase(&mut self, node: usize) -> Result<(), String> {
        let standing = sphere::position(self.save, self.ch)? as usize;
        let near = self.near;
        for &(first, link) in &near[node] {
            let (mut at, mut next) = (first, self.on(link).then_some(link));
            while let Some(link) = next {
                sphere::set_travelled(self.save, link, self.ch, false)?;
                let left: Vec<_> = near[at].iter().filter(|l| self.on(l.1)).collect();
                next = None;
                if let (&[&(to, on)], true) = (&left[..], self.is_empty(at) && at != standing) {
                    (at, next) = (to, Some(on));
                }
            }
        }
        Ok(())
    }

    /// The nodes they have that no trail leads to, though the game would need one: it can only unlock the node
    /// someone stands on and those next to it. What they start the game with doesn't count.
    fn out_of_reach(&self) -> Vec<usize> {
        let standing = sphere::position(self.save, self.ch).ok().map(|n| n as usize);
        let been = |n: usize| Some(n) == standing || self.near[n].iter().any(|l| self.on(l.1));
        let reached = |n: usize| been(n) || self.near[n].iter().any(|l| been(l.0));
        let at_start = |n: usize| sphere::node_type(self.save, n).is_ok_and(|t| new_save::starts_with(self.ch, t));
        (0..NODE_SLOTS).filter(|&n| self.has(n) && !reached(n) && !at_start(n)).collect()
    }
}

fn has(nodes: &[u8], node: usize, ch: usize) -> bool {
    let (t, bits) = (nodes[2 * node], nodes[2 * node + 1]);
    bits >> ch & 1 == 1 && t != EMPTY_NODE && !sphere::is_lock(t)
}

/// Let the trails follow a change to the nodes. `before` is `nodes` from before it.
pub(crate) fn follow(save: &mut Save, before: &[u8]) -> Result<(), String> {
    let after = nodes(save);
    if after == before {
        return Ok(());
    }
    let near = neighbors(Grid::read(save)?);
    let opened: Vec<usize> = (0..NODE_SLOTS).filter(|&n| sphere::is_lock(before[2 * n]) && after[2 * n] == EMPTY_NODE).collect();
    for ch in 0..PARTY {
        let mut t = Trails { near, save: &mut *save, ch };
        // An emptied node can still be walked over.
        for n in (0..NODE_SLOTS).filter(|&n| has(before, n, ch) && !has(&after, n, ch) && after[2 * n] != EMPTY_NODE) {
            t.erase(n)?;
        }
        for n in (0..NODE_SLOTS).filter(|&n| has(&after, n, ch) && !has(before, n, ch)) {
            let ways = t.ways(n);
            t.draw(ways)?;
        }
        for &n in &opened {
            let ways = t.ways(n);
            if ways.len() > 1 {
                t.draw(ways)?;
            }
        }
    }
    Ok(())
}

/// Draw the trails that are missing in a save whose nodes were unlocked without them, for each node that nobody can
/// have unlocked in the game without a trail there. Returns the characters who get some, and how many links each.
///
/// The rest stays as it is, also where two neighbors have no trail between them: unlocking a node from the one
/// next to it leaves that in the game too.
pub fn fill_in(save: &mut Save) -> Result<Vec<(usize, usize)>, String> {
    let near = neighbors(Grid::read(save)?);
    let mut out = vec![];
    for ch in 0..PARTY {
        let mut t = Trails { near, save: &mut *save, ch };
        let mut links = BTreeSet::new();
        for n in t.out_of_reach() {
            let ways = t.ways(n);
            links.extend(ways.values().flatten().copied().filter(|&l| !t.on(l)));
            t.draw(ways)?;
        }
        if !links.is_empty() {
            out.push((ch, links.len()));
        }
    }
    Ok(out)
}

/// The way from a character's trail to where they stand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Way {
    /// The links still without a trail, up to the first lock in the way.
    pub links: Vec<usize>,
    /// That lock.
    pub lock: Option<usize>,
}

/// The way to where a character stands from `start`, or from anywhere their trail leads from there. It passes as few
/// locks as it can and then as few new links. Empty if they are on that trail, or if there is no way.
pub fn way_to_character(save: &Save, ch: usize, start: usize) -> Result<Way, String> {
    let near = neighbors(Grid::read(save)?);
    let standing = sphere::position(save, ch)? as usize;
    if start >= NODE_SLOTS || standing >= NODE_SLOTS {
        return Ok(Way::default());
    }
    let on = |link: usize| sphere::travelled(save, link, ch) == Ok(true);
    let locked = |n: usize| sphere::node_type(save, n).is_ok_and(sphere::is_lock);
    // (locks, new links, all links) to each node, and the step before it.
    let mut best = vec![(usize::MAX, 0, 0); NODE_SLOTS];
    let mut from = vec![None; NODE_SLOTS];
    best[start] = (0, 0, 0);
    let mut queue = BinaryHeap::from([Reverse((best[start], start))]);
    while let Some(Reverse((cost, at))) = queue.pop() {
        if best[at] != cost {
            continue;
        }
        for &(next, link) in &near[at] {
            let new = !on(link);
            let cost = (cost.0 + usize::from(new && locked(next)), cost.1 + usize::from(new), cost.2 + 1);
            if cost < best[next] {
                best[next] = cost;
                from[next] = Some((at, link));
                queue.push(Reverse((cost, next)));
            }
        }
    }
    let mut steps = vec![];
    let mut n = standing;
    while let Some((before, link)) = from[n] {
        steps.push((n, link));
        n = before;
    }
    let mut way = Way::default();
    for (n, link) in steps.into_iter().rev().filter(|s| !on(s.1)) {
        if locked(n) {
            way.lock = Some(n);
            break;
        }
        way.links.push(link);
    }
    Ok(way)
}

/// Where a character starts the game on this save's grid.
pub fn start(save: &Save, ch: usize) -> Result<usize, String> {
    Ok(new_save::positions(Grid::read(save)?)[ch] as usize)
}

/// Draw the way to a character who was moved from `before`. Returns the lock that stops it, if any.
pub fn walk_to_character(save: &mut Save, ch: usize, before: usize) -> Result<Option<usize>, String> {
    let way = way_to_character(save, ch, before)?;
    way.links.iter().try_for_each(|&link| sphere::set_travelled(save, link, ch, true))?;
    Ok(way.lock)
}

/// After these locks were opened: carry on the ways they were stopping, for everyone.
pub fn walk_on(save: &mut Save, opened: &[usize]) -> Result<(), String> {
    let near = neighbors(Grid::read(save)?);
    for ch in 0..PARTY {
        let way = way_to_character(save, ch, start(save, ch)?)?;
        if opened.iter().any(|&n| near[n].iter().any(|l| way.links.contains(&l.1))) {
            way.links.iter().try_for_each(|&link| sphere::set_travelled(save, link, ch, true))?;
        }
    }
    Ok(())
}

/// Draw one character's trails again after unlocking many nodes at once, as a route they could have walked: from where
/// they start the game to where they stand and to each node they have, without going in circles. It takes the trails
/// from `before` the change along and runs through empty nodes and, where there is no other way, abilities they haven't
/// learned. Locks stop it. A part of the grid behind one is walked from where they stand, if that is there, and
/// otherwise its new nodes keep the trails `follow` gives them.
pub(crate) fn retrace(save: &mut Save, before: &Save, ch: usize) -> Result<(), String> {
    let grid = Grid::read(save)?;
    let old = nodes(before);
    for link in 0..sphere::LINK_COUNT {
        sphere::set_travelled(save, link, ch, sphere::travelled(before, link, ch)?)?;
    }
    let mut t = Trails { near: neighbors(grid), save, ch };
    let mut reached = vec![false; NODE_SLOTS];
    for root in [new_save::positions(grid)[ch], sphere::position(t.save, ch)?] {
        t.walk_from(root as usize, &mut reached)?;
    }
    for n in (0..NODE_SLOTS).filter(|&n| !reached[n] && !has(&old, n, ch)) {
        if t.has(n) {
            let ways = t.ways(n);
            t.draw(ways)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{abilities, actions};
    use crate::edit::{AURON, KIMAHRI, LULU, TIDUS, WAKKA, YUNA};
    use crate::fixtures::{early, later, save, set_activated, AEON_SOUL_BEFORE, KEYSPHERE_AFTER};
    use crate::sphere::{node_type, set_position, set_travelled, travelled, LINK_COUNT};

    fn trail(s: &Save, ch: usize) -> Vec<(usize, usize)> {
        let links = sphere::links(Grid::of(s));
        (0..LINK_COUNT).filter(|&l| travelled(s, l, ch).unwrap()).map(|l| links[l]).collect()
    }

    fn learn(s: &mut Save, ch: usize, ability: &str, on: bool) {
        let a = abilities::all().iter().find(|a| a.flag.label == ability).unwrap();
        abilities::set(s, ch, a, on).unwrap();
    }

    /// The first nodes of a chain a - b - c that `ok` accepts, with nothing of this character's on or around it.
    fn chain(s: &Save, ch: usize, ok: impl Fn([u8; 3]) -> bool) -> [usize; 3] {
        let near = neighbors(Grid::of(s));
        let has = |n: usize| has(&nodes(s), n, ch);
        let clear = |n: usize| !has(n) && near[n].iter().all(|l| !has(l.0));
        let chains = (0..NODE_SLOTS).flat_map(|b| near[b].iter().flat_map(move |a| near[b].iter().map(move |c| [a.0, b, c.0])));
        let direct = |[a, _, c]: [usize; 3]| a == c || near[a].iter().any(|l| l.0 == c);
        chains.filter(|&c| !direct(c) && c.iter().all(|&n| clear(n))).find(|c| ok(c.map(|n| node_type(s, n).unwrap()))).unwrap()
    }

    fn sorted(mut links: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
        links.iter_mut().for_each(|l| *l = (l.0.min(l.1), l.0.max(l.1)));
        links.sort();
        links
    }

    /// Yuna has Ultima, far away from everything else she has: only that node lights up.
    #[test]
    fn a_node_on_its_own_has_no_trail() {
        let mut s = early();
        learn(&mut s, YUNA, "Ultima", true);
        assert_eq!(trail(&s, YUNA), []);
        let mut s = later();
        let before = trail(&s, YUNA);
        learn(&mut s, YUNA, "Ultima", true);
        assert_eq!(trail(&s, YUNA), before);
    }

    /// Two nodes with a third between them: the trails to both appear with it, and go with it.
    #[test]
    fn the_node_in_between_connects_its_neighbors() {
        let mut s = early();
        let [a, b, c] = chain(&s, TIDUS, |t| t.iter().all(|&t| sphere::is_stat(t)));
        set_activated(&mut s, a, TIDUS, true);
        set_activated(&mut s, c, TIDUS, true);
        assert_eq!(trail(&s, TIDUS), [], "a node that is still locked stops the trail");
        set_activated(&mut s, b, TIDUS, true);
        assert_eq!(sorted(trail(&s, TIDUS)), sorted(vec![(a, b), (b, c)]));
        assert!((1..PARTY).all(|ch| trail(&s, ch).is_empty()), "nobody else's");
        set_activated(&mut s, b, TIDUS, false);
        assert_eq!(trail(&s, TIDUS), []);
    }

    #[test]
    fn trails_run_through_empty_nodes_but_not_locks() {
        let mut s = early();
        let [a, b, c] = chain(&s, TIDUS, |t| sphere::is_stat(t[0]) && t[1] == EMPTY_NODE && sphere::is_stat(t[2]));
        // Nothing else is near, so that the only way is through b.
        for n in (0..NODE_SLOTS).filter(|n| ![a, b, c].contains(n)) {
            s.set(sphere::node_offset(n), &[39, 0]).unwrap();
        }
        let closed = {
            let mut s = s.clone();
            s.set(sphere::node_offset(b), &[39]).unwrap();
            s
        };
        let way = sorted(vec![(a, b), (b, c)]);
        set_activated(&mut s, a, TIDUS, true);
        assert_eq!(trail(&s, TIDUS), [], "it would lead nowhere");
        set_activated(&mut s, c, TIDUS, true);
        assert_eq!(sorted(trail(&s, TIDUS)), way);
        assert!(!sphere::activated(&s, b, TIDUS).unwrap(), "the game leaves empty nodes without bits");
        set_activated(&mut s, c, TIDUS, false);
        assert_eq!(trail(&s, TIDUS), [], "no piece is left on the empty node");

        let mut s = closed;
        set_activated(&mut s, a, TIDUS, true);
        set_activated(&mut s, c, TIDUS, true);
        assert_eq!(trail(&s, TIDUS), []);
        sphere::set_node_type(&mut s, b, EMPTY_NODE).unwrap();
        assert_eq!(sorted(trail(&s, TIDUS)), way, "opening the lock lets it through");
    }

    /// Emptying a node someone walked over leaves their trail. So does filling one.
    #[test]
    fn a_change_of_contents_leaves_the_trail() {
        let mut s = later();
        let before = trail(&s, TIDUS);
        let near = neighbors(Grid::of(&s));
        let n = (0..NODE_SLOTS).find(|&n| has(&nodes(&s), n, TIDUS) && near[n].iter().any(|l| travelled(&s, l.1, TIDUS).unwrap())).unwrap();
        sphere::change_nodes(&mut s, &[(n, EMPTY_NODE)].into(), &(0..PARTY).map(|ch| ((n, ch), false)).collect()).unwrap();
        assert_eq!(trail(&s, TIDUS), before);
        sphere::set_node_type(&mut s, n, 35).unwrap();
        assert_eq!(trail(&s, TIDUS), before);
    }

    /// Nothing is missing in saves the game walked, at the start or later on.
    #[test]
    fn saves_from_the_game_stay_as_they_are() {
        let new = |g| new_save::build(g).unwrap();
        for mut s in [early(), later(), new(Grid::Standard), new(Grid::Expert)] {
            let before = s.buf.clone();
            assert_eq!(fill_in(&mut s).unwrap(), []);
            assert!(s.buf == before);
        }
    }

    /// Saves whose nodes were unlocked in an editor. Only those characters get trails, and only once.
    #[test]
    fn missing_trails_are_filled_in() {
        for (file, who) in [(AEON_SOUL_BEFORE, vec![TIDUS, KIMAHRI, WAKKA, LULU]), (KEYSPHERE_AFTER, vec![TIDUS, LULU])] {
            let mut s = save(file);
            let before = s.clone();
            let filled = fill_in(&mut s).unwrap();
            assert_eq!(filled.iter().map(|f| f.0).collect::<Vec<_>>(), who);
            for ch in 0..PARTY {
                let more = filled.iter().find(|f| f.0 == ch).map_or(0, |f| f.1);
                assert_eq!(trail(&s, ch).len(), trail(&before, ch).len() + more);
            }
            assert!(nodes(&s) == nodes(&before));
            assert_eq!(fill_in(&mut s).unwrap(), []);
        }
    }

    /// A few nodes added by hand, far from the trail of a real playthrough: the rest of it doesn't change.
    #[test]
    fn only_what_the_game_could_not_reach_is_filled_in() {
        let mut s = later();
        let [a, b, c] = chain(&s, AURON, |t| t.iter().all(|&t| sphere::is_stat(t)));
        for n in [a, b, c] {
            sphere::write_bit(&mut s, n, AURON, true).unwrap();
        }
        let others: Vec<_> = (0..PARTY).filter(|&ch| ch != AURON).map(|ch| trail(&s, ch)).collect();
        assert_eq!(fill_in(&mut s).unwrap(), [(AURON, 2)]);
        assert_eq!(sorted(trail(&s, AURON)), sorted(vec![(a, b), (b, c)]));
        assert_eq!((0..PARTY).filter(|&ch| ch != AURON).map(|ch| trail(&s, ch)).collect::<Vec<_>>(), others);
        // Someone standing next to them could have unlocked them.
        let mut s = later();
        [a, c].iter().for_each(|&n| sphere::write_bit(&mut s, n, AURON, true).unwrap());
        set_position(&mut s, AURON, b as u32).unwrap();
        assert_eq!(fill_in(&mut s).unwrap(), []);
    }

    /// Every node for everyone on every grid: each link between two nodes they have gets a trail.
    #[test]
    fn unlocking_everything_lights_the_whole_grid() {
        for (std_bit, exp_bit) in [(false, false), (true, false), (false, true)] {
            let mut s = early();
            s.set_bit(sphere::GRID_FLAGS, 6, std_bit).unwrap();
            s.set_bit(sphere::GRID_FLAGS, 7, exp_bit).unwrap();
            let grid = Grid::of(&s);
            for (n, &t) in sphere::new_game_types(grid).iter().enumerate() {
                s.set(sphere::node_offset(n), &[t, 0]).unwrap();
            }
            sphere::activate_all(&mut s, None).unwrap();
            let after = nodes(&s);
            for (l, (a, b)) in sphere::links(grid).into_iter().enumerate() {
                if has(&after, a, 0) && has(&after, b, 0) {
                    assert!((0..PARTY).all(|ch| travelled(&s, l, ch).unwrap()), "{grid:?} link {l}");
                }
            }
            sphere::deactivate_all(&mut s, None).unwrap();
            assert!((0..PARTY).all(|ch| trail(&s, ch).is_empty()), "{grid:?}");
        }
    }

    /// The nodes `ch` can get to from `start`, along the links that `open` accepts.
    fn within(s: &Save, start: usize, open: impl Fn(usize, usize) -> bool) -> BTreeSet<usize> {
        let near = neighbors(Grid::of(s));
        let (mut seen, mut todo) = (BTreeSet::from([start]), vec![start]);
        while let Some(n) = todo.pop() {
            todo.extend(near[n].iter().filter(|l| open(l.0, l.1) && seen.insert(l.0)).map(|l| l.0));
        }
        seen
    }

    /// Max Stats draws one route from the start to all they have up to the locks, without circles. Trails from before
    /// stay, nobody else's change, and behind a lock the usual ones appear.
    #[test]
    fn max_stats_draws_a_route_from_the_start() {
        let expert = new_save::build(Grid::Expert).unwrap();
        for (before, fresh) in [(early(), true), (later(), false), (expert, true)] {
            let grid = Grid::of(&before);
            for ch in 0..PARTY {
                let mut s = before.clone();
                actions::max_stats(&mut s, ch).unwrap();
                let (after, start) = (nodes(&s), new_save::positions(grid)[ch] as usize);
                let on = |l| travelled(&s, l, ch).unwrap();
                let locked = |n| sphere::is_lock(node_type(&s, n).unwrap());
                let area = within(&s, start, |n, _| !locked(n));
                let route = within(&s, start, |_, l| on(l));
                assert!(area.iter().all(|n| !has(&after, *n, ch) || route.contains(n)), "{grid:?} {ch}");
                assert!(route.contains(&(sphere::position(&s, ch).unwrap() as usize)) && route.iter().all(|&n| !locked(n)));
                let mut behind = 0;
                for (l, (a, b)) in sphere::links(grid).into_iter().enumerate() {
                    assert!(on(l) || !travelled(&before, l, ch).unwrap());
                    assert!((0..PARTY).all(|c| c == ch || travelled(&s, l, c) == travelled(&before, l, c)));
                    if !area.contains(&a) && has(&after, a, ch) && has(&after, b, ch) {
                        assert!(on(l), "{grid:?} {ch}: link {l}");
                        behind += 1;
                    }
                }
                assert!(behind > 0, "{grid:?} {ch}");
                if fresh {
                    let links = sphere::links(grid).into_iter().enumerate().filter(|(l, (a, _))| on(*l) && route.contains(a)).count();
                    assert_eq!(links, route.len() - 1, "a circle: {grid:?} {ch}");
                }
            }
        }
    }

    /// Someone moved past two locks: the way stops at the first, and opening each carries it on to them.
    #[test]
    fn opening_locks_carries_the_way_on() {
        for ch in 0..PARTY {
            let start = start(&early(), ch).unwrap();
            // Somewhere at least two locks away.
            let (s, first) = (0..NODE_SLOTS)
                .filter(|&n| !sphere::is_lock(node_type(&early(), n).unwrap()))
                .find_map(|n| {
                    let mut s = early();
                    set_position(&mut s, ch, n as u32).unwrap();
                    let first = way_to_character(&s, ch, start).unwrap().lock?;
                    let mut open = s.clone();
                    sphere::set_node_type(&mut open, first, EMPTY_NODE).unwrap();
                    way_to_character(&open, ch, start).unwrap().lock.map(|_| (s, first))
                })
                .unwrap();
            let there = sphere::position(&s, ch).unwrap() as usize;
            let mut s = s;
            let mut lock = walk_to_character(&mut s, ch, start).unwrap();
            assert_eq!(lock, Some(first));
            let mut opened = 0;
            while let Some(n) = lock {
                let route = within(&s, start, |_, l| travelled(&s, l, ch).unwrap());
                assert!(!route.contains(&n) && !route.contains(&there));
                assert!(neighbors(Grid::of(&s))[n].iter().any(|l| route.contains(&l.0)), "it leads up to the lock");
                assert_eq!(way_to_character(&s, ch, start).unwrap(), Way { links: vec![], lock });
                let shorter = trail(&s, ch).len();
                sphere::set_node_type(&mut s, n, EMPTY_NODE).unwrap();
                walk_on(&mut s, &[n]).unwrap();
                assert!(trail(&s, ch).len() > shorter);
                lock = way_to_character(&s, ch, start).unwrap().lock;
                opened += 1;
            }
            assert!(opened >= 2);
            assert!(within(&s, start, |_, l| travelled(&s, l, ch).unwrap()).contains(&there));
            assert_eq!(way_to_character(&s, ch, start).unwrap(), Way::default());
            assert!((0..PARTY).all(|c| c == ch || trail(&s, c).is_empty()));
        }
    }

    /// Of two ways of the same length through empty nodes, the one that already has a trail is taken.
    #[test]
    fn a_trail_that_is_there_is_used_again() {
        let mut s = early();
        let near = neighbors(Grid::of(&s));
        (0..NODE_SLOTS).for_each(|n| s.set(sphere::node_offset(n), &[EMPTY_NODE, 0]).unwrap());
        let two_steps = |a: usize, c: usize| near[a].iter().flat_map(move |x| near[x.0].iter().filter(move |y| y.0 == c).map(move |y| [x.1, y.1])).collect::<Vec<_>>();
        let pairs = (0..NODE_SLOTS).flat_map(|a| (0..a).map(move |c| (a, c)));
        let (a, c, ways) = pairs.map(|(a, c)| (a, c, two_steps(a, c))).find(|(a, c, w)| w.len() == 2 && near[*a].iter().all(|l| l.0 != *c)).unwrap();
        for n in [a, c] {
            s.set(sphere::node_offset(n), &[2, 1]).unwrap();
        }
        for way in ways {
            let mut s = s.clone();
            way.iter().for_each(|&l| set_travelled(&mut s, l, TIDUS, true).unwrap());
            let found = Trails { near, save: &mut s, ch: TIDUS }.ways(a);
            assert!(found.len() == 1 && way.iter().all(|l| found[&c].contains(l)), "{found:?}");
        }
    }
}
