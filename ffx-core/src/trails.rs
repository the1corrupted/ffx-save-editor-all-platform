//! The trails on the sphere grid: which of its links each character has walked along (`sphere::travelled`).
//!
//! As in the game, walking and unlocking are separate. Unlocking or locking a node leaves the trails alone, and a trail
//! can pass nodes the character hasn't unlocked. Opening a save adds none either. The grid's map alone says which nodes
//! are neighbors.
//!
//! Max Stats draws one route from where the character starts the game (`retrace`), in place of the walk they would have
//! needed.
//!
//! Someone who walks to another node draws the way there (`walk`). A closed lock stops it. Someone who teleports draws
//! nothing.
//!
//! Auto-build walks the grid as a player would and writes its own trails (`auto_build`).

use crate::new_save;
use crate::save::Save;
use crate::sphere::{self, Grid, EMPTY_NODE, NODE_SLOTS};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// One character's side of the grid.
struct Trails<'a> {
    near: &'static sphere::Neighbors,
    save: &'a mut Save,
    ch: usize,
}

impl Trails<'_> {
    /// They have unlocked it, and there is something in it.
    fn has(&self, node: usize) -> bool {
        let t = sphere::node_type(self.save, node);
        sphere::activated(self.save, node, self.ch) == Ok(true) && t.is_ok_and(|t| t != EMPTY_NODE && !sphere::is_lock(t))
    }

    fn on(&self, link: usize) -> bool {
        sphere::travelled(self.save, link, self.ch) == Ok(true)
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
}

/// The way someone would walk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Way {
    /// The links on it that have no trail yet, in order.
    pub links: Vec<usize>,
    /// The closed locks in the way, in order.
    pub locks: Vec<usize>,
    /// How many of the links come before the first lock.
    pub open: usize,
}

/// The way from one node, or from anywhere a character's trail leads from there, to another. It passes as few locks as
/// it can and then as few new links. `None` if nothing connects them.
pub fn way(save: &Save, ch: usize, from: usize, to: usize) -> Option<Way> {
    let near = sphere::neighbors(Grid::read(save).ok()?);
    if from >= NODE_SLOTS || to >= NODE_SLOTS {
        return None;
    }
    let on = |link: usize| sphere::travelled(save, link, ch) == Ok(true);
    let locked = |n: usize| sphere::node_type(save, n).is_ok_and(sphere::is_lock);
    // (locks, new links, all links) to each node, and the step before it.
    let mut best = vec![(usize::MAX, 0, 0); NODE_SLOTS];
    let mut step = vec![None; NODE_SLOTS];
    best[from] = (0, 0, 0);
    let mut queue = BinaryHeap::from([Reverse((best[from], from))]);
    while let Some(Reverse((cost, at))) = queue.pop() {
        if best[at] != cost {
            continue;
        }
        for &(next, link) in &near[at] {
            let new = !on(link);
            let cost = (cost.0 + usize::from(new && locked(next)), cost.1 + usize::from(new), cost.2 + 1);
            if cost < best[next] {
                best[next] = cost;
                step[next] = Some((at, link));
                queue.push(Reverse((cost, next)));
            }
        }
    }
    if best[to].0 == usize::MAX {
        return None;
    }
    let mut steps = vec![];
    let mut n = to;
    while let Some((before, link)) = step[n] {
        steps.push((n, link));
        n = before;
    }
    let mut way = Way::default();
    for (n, link) in steps.into_iter().rev().filter(|s| !on(s.1)) {
        if locked(n) {
            way.locks.push(n);
        }
        way.links.push(link);
        if way.locks.is_empty() {
            way.open = way.links.len();
        }
    }
    Some(way)
}

/// Draw the `way` from one node to another, up to the first closed lock.
pub fn walk(save: &mut Save, ch: usize, from: usize, to: usize) -> Result<(), String> {
    let way = way(save, ch, from, to).unwrap_or_default();
    way.links[..way.open].iter().try_for_each(|&link| sphere::set_travelled(save, link, ch, true))
}

/// Draw a route one character could have walked, for Max Stats: from where they start the game to where they stand and to
/// each node they have, without going in circles. It takes the trails they have along and runs through empty nodes and,
/// where there is no other way, abilities they haven't learned. Locks stop it. A part of the grid behind one is walked
/// from where they stand, if that is there, and otherwise gets no trail.
pub(crate) fn retrace(save: &mut Save, ch: usize) -> Result<(), String> {
    let grid = Grid::read(save)?;
    let mut t = Trails { near: sphere::neighbors(grid), save, ch };
    let mut reached = vec![false; NODE_SLOTS];
    for root in [new_save::positions(grid)[ch], sphere::position(t.save, ch)?] {
        t.walk_from(root as usize, &mut reached)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{abilities, actions};
    use crate::fixtures::{early, later};
    use crate::sphere::{node_type, travelled, LINKS, LINK_COUNT, PARTY};
    use std::collections::BTreeSet;

    fn trail(s: &Save, ch: usize) -> Vec<(usize, usize)> {
        let links = sphere::links(Grid::of(s));
        (0..LINK_COUNT).filter(|&l| travelled(s, l, ch).unwrap()).map(|l| links[l]).collect()
    }

    fn all_trails(s: &Save) -> Vec<u8> {
        s.buf[LINKS..][..LINK_COUNT].to_vec()
    }

    /// Unlocking and locking draw no trail and take none away, however it is done. Nor does emptying a node, or
    /// opening a lock.
    #[test]
    fn a_change_to_the_nodes_leaves_the_trails_alone() {
        type Op = fn(&mut Save) -> Result<(), String>;
        let ops: [Op; 7] = [
            |s| sphere::activate_all(s, None),
            |s| sphere::deactivate_all(s, None),
            |s| abilities::all().iter().try_for_each(|a| (0..PARTY).try_for_each(|ch| abilities::set(s, ch, a, true))),
            |s| abilities::all().iter().try_for_each(|a| (0..PARTY).try_for_each(|ch| abilities::set(s, ch, a, false))),
            sphere::delete_lock_nodes,
            sphere::max_sphere_grid,
            sphere::delete_all_nodes,
        ];
        for start in [early(), later()] {
            let mut s = start.clone();
            for op in ops {
                let nodes = s.buf[sphere::NODES..][..2 * NODE_SLOTS].to_vec();
                op(&mut s).unwrap();
                assert!(s.buf[sphere::NODES..][..2 * NODE_SLOTS] != nodes);
                assert!(all_trails(&s) == all_trails(&start));
            }
        }
    }

    /// The nodes `ch` can get to from `start`, along the links that `open` accepts.
    fn within(s: &Save, start: usize, open: impl Fn(usize, usize) -> bool) -> BTreeSet<usize> {
        let near = sphere::neighbors(Grid::of(s));
        let (mut seen, mut todo) = (BTreeSet::from([start]), vec![start]);
        while let Some(n) = todo.pop() {
            todo.extend(near[n].iter().filter(|l| open(l.0, l.1) && seen.insert(l.0)).map(|l| l.0));
        }
        seen
    }

    /// Max Stats draws one route from the start to all they have up to the locks, without circles. Trails from before
    /// stay, and nobody else's change.
    #[test]
    fn max_stats_draws_a_route_from_the_start() {
        let expert = new_save::build(Grid::Expert).unwrap();
        for (before, fresh) in [(early(), true), (later(), false), (expert, true)] {
            let grid = Grid::of(&before);
            for ch in 0..PARTY {
                let mut s = before.clone();
                actions::max_stats(&mut s, ch).unwrap();
                let start = new_save::positions(grid)[ch] as usize;
                let on = |l| travelled(&s, l, ch).unwrap();
                let locked = |n| sphere::is_lock(node_type(&s, n).unwrap());
                let area = within(&s, start, |n, _| !locked(n));
                let route = within(&s, start, |_, l| on(l));
                let has = |n| Trails { near: sphere::neighbors(grid), save: &mut s.clone(), ch }.has(n);
                assert!(area.iter().all(|&n| !has(n) || route.contains(&n)), "{grid:?} {ch}");
                assert!(route.contains(&(sphere::position(&s, ch).unwrap() as usize)) && route.iter().all(|&n| !locked(n)));
                for (l, (a, _)) in sphere::links(grid).into_iter().enumerate() {
                    assert!(on(l) || !travelled(&before, l, ch).unwrap());
                    assert!((0..PARTY).all(|c| c == ch || travelled(&s, l, c) == travelled(&before, l, c)));
                    assert!(!fresh || !on(l) || area.contains(&a), "{grid:?} {ch}: link {l} is behind a lock");
                }
                if fresh {
                    let links = sphere::links(grid).into_iter().enumerate().filter(|(l, (a, _))| on(*l) && route.contains(a)).count();
                    assert_eq!(links, route.len() - 1, "a circle: {grid:?} {ch}");
                }
            }
        }
    }

    /// Walking past two locks: the way stops at the first, and opening each carries it on. Opening all of them first
    /// draws the way that was announced.
    #[test]
    fn a_walk_stops_at_each_lock() {
        for ch in 0..PARTY {
            let mut s = early();
            let from = sphere::position(&s, ch).unwrap() as usize;
            // Somewhere at least two locks away.
            let far = |&n: &usize| !sphere::is_lock(node_type(&s, n).unwrap()) && way(&s, ch, from, n).is_some_and(|w| w.locks.len() > 1);
            let to = (0..NODE_SLOTS).find(far).unwrap();
            let planned = way(&s, ch, from, to).unwrap();
            for (i, &lock) in planned.locks.iter().enumerate() {
                walk(&mut s, ch, from, to).unwrap();
                let route = within(&s, from, |_, l| travelled(&s, l, ch).unwrap());
                assert!(!route.contains(&lock) && !route.contains(&to));
                assert!(sphere::neighbors(Grid::of(&s))[lock].iter().any(|l| route.contains(&l.0)), "it leads up to the lock");
                let left = way(&s, ch, from, to).unwrap();
                assert!(left.locks == planned.locks[i..] && left.open == 0);
                sphere::set_node_type(&mut s, lock, EMPTY_NODE).unwrap();
            }
            walk(&mut s, ch, from, to).unwrap();
            assert_eq!(way(&s, ch, from, to), Some(Way::default()));
            assert_eq!((0..LINK_COUNT).filter(|&l| travelled(&s, l, ch).unwrap()).collect::<BTreeSet<_>>(), planned.links.into_iter().collect());
            assert!((0..PARTY).all(|c| c == ch || trail(&s, c).is_empty()));
        }
    }
}
