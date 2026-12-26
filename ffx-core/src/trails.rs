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
#[path = "../tests/unit/trails.rs"]
mod tests;
