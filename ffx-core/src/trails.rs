//! The trails on the sphere grid: which of its links each character has walked along (`sphere::travelled`).
//!
//! As in the game, walking and unlocking are separate. Unlocking or locking a node leaves the trails alone, and a trail
//! can pass nodes the character hasn't unlocked. Opening a save adds none either. The grid's map alone says which nodes
//! are neighbors.
//!
//! Max Stats draws one route from where the character starts the game (`retrace`), in place of the walk they would have
//! needed.
//!
//! Moving a character draws the way they would walk there (`way_to_character`). A closed lock stops it, and opening that
//! lock carries it on.
//!
//! Auto-build walks the grid as a player would and writes its own trails (`auto_build`).

use crate::new_save;
use crate::save::Save;
use crate::sphere::{self, Grid, EMPTY_NODE, NODE_SLOTS, PARTY};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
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

/// One character's side of the grid.
struct Trails<'a> {
    near: &'static Neighbors,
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

/// Draw a route one character could have walked, for Max Stats: from where they start the game to where they stand and to
/// each node they have, without going in circles. It takes the trails they have along and runs through empty nodes and,
/// where there is no other way, abilities they haven't learned. Locks stop it. A part of the grid behind one is walked
/// from where they stand, if that is there, and otherwise gets no trail.
pub(crate) fn retrace(save: &mut Save, ch: usize) -> Result<(), String> {
    let grid = Grid::read(save)?;
    let mut t = Trails { near: neighbors(grid), save, ch };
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
    use crate::sphere::{node_type, set_position, travelled, LINKS, LINK_COUNT};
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
        let near = neighbors(Grid::of(s));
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
                let has = |n| Trails { near: neighbors(grid), save: &mut s.clone(), ch }.has(n);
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
}
