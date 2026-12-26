//! Tests of `ffx-core/src/trails.rs`.

use super::*;
use crate::{abilities, actions};
use crate::tests::fixtures::{early, later};
use crate::sphere::{node_type, travelled, LINKS, LINK_COUNT, PARTY};
use std::collections::BTreeSet;

fn trail(s: &Save, ch: usize) -> Vec<(usize, usize)> {
    let links = sphere::links(Grid::of(s));
    (0..LINK_COUNT).filter(|&l| travelled(s, l, ch).unwrap()).map(|l| links[l]).collect()
}

fn all_trails(s: &Save) -> Vec<u8> {
    s.bytes()[LINKS..][..LINK_COUNT].to_vec()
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
            let nodes = s.bytes()[sphere::NODES..][..2 * NODE_SLOTS].to_vec();
            op(&mut s).unwrap();
            assert!(s.bytes()[sphere::NODES..][..2 * NODE_SLOTS] != nodes);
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
