//! Tests of `ffx-core/src/sphere.rs`.

use super::*;
use crate::tests::fixtures::{early, later, set_activated};
use crate::{abilities, tables};


#[test]
fn bulk_actions_leave_empty_nodes_alone() {
    let mut s = later();
    let empties: Vec<usize> = (0..NODE_SLOTS).filter(|&i| node_type(&s, i).unwrap() == EMPTY_NODE).collect();
    assert!(!empties.is_empty());
    // Give the empty nodes some bits, as a save might have.
    for &i in &empties {
        s.set(node_offset(i) + 1, &[0x55]).unwrap();
    }
    let before: Vec<u8> = empties.iter().map(|&i| s.buf[node_offset(i) + 1]).collect();
    activate_all(&mut s, Some(0)).unwrap();
    deactivate_all(&mut s, Some(1)).unwrap();
    activate_all(&mut s, None).unwrap();
    deactivate_all(&mut s, None).unwrap();
    for (lo, hi) in CATEGORIES.iter().map(|c| (c.1, c.2)) {
        set_category(&mut s, Some(2), lo, hi, true).unwrap();
        set_category(&mut s, None, lo, hi, false).unwrap();
    }
    let after: Vec<u8> = empties.iter().map(|&i| s.buf[node_offset(i) + 1]).collect();
    assert_eq!(before, after);
    // Other nodes were still cleared.
    assert!((0..NODE_SLOTS).filter(|i| !empties.contains(i)).all(|i| s.buf[node_offset(i) + 1] == 0));
}

/// The game's lists are what its own new save has, and all that differs in later ones is what a player can do.
#[test]
fn the_starting_grid_is_that_of_the_game() {
    assert_eq!(changed_nodes(&early()), Ok(BTreeMap::new()));
    let changed = changed_nodes(&later()).unwrap();
    assert!(!changed.is_empty() && changed.values().all(|&t| t == EMPTY_NODE || is_lock(t)), "{changed:?}");
}

/// Only type bytes change, whatever was done to the grid, on each of them. What characters know follows their nodes.
#[test]
fn a_reset_changes_only_types() {
    let ops: [fn(&mut Save) -> Result<(), String>; 5] = [
        max_sphere_grid,
        delete_all_nodes,
        |s| delete_lock_nodes(s).and_then(|_| activate_all(s, Some(3))),
        |s| scramble(s, 42, 126, &mut |n| n / 2),
        |s| {
            // Known without a node.
            delete_ability_nodes(s)?;
            (0..PARTY).try_for_each(|ch| abilities::all().iter().try_for_each(|a| abilities::set(s, ch, a, true)))
        },
    ];
    for grid in [Grid::Original, Grid::Standard, Grid::Expert] {
        for op in ops {
            let mut s = early();
            s.set_bit(GRID_FLAGS, 6, grid == Grid::Standard).unwrap();
            s.set_bit(GRID_FLAGS, 7, grid == Grid::Expert).unwrap();
            assert_eq!(Grid::of(&s), grid);
            reset_nodes(&mut s).unwrap();
            op(&mut s).unwrap();
            let before = s.clone();
            reset_nodes(&mut s).unwrap();
            assert_eq!(changed_nodes(&s), Ok(BTreeMap::new()));
            for i in 0..NODE_SLOTS {
                assert_eq!(s.buf[node_offset(i) + 1], before.buf[node_offset(i) + 1], "{grid:?} node {i}");
            }
            assert!(s.buf[LINKS..LINKS + LINK_COUNT] == before.buf[LINKS..LINKS + LINK_COUNT]);
            assert!(s.buf[POSITIONS..POSITIONS + 2 * PARTY] == before.buf[POSITIONS..POSITIONS + 2 * PARTY]);
            for a in abilities::all() {
                let home = (0..grid.node_count()).find(|&i| node_type(&s, i) == Ok(a.node));
                let Some(home) = home else { continue };
                for ch in (0..PARTY).filter(|&ch| activated(&s, home, ch).unwrap()) {
                    assert_eq!(edit::character_flag(&s, a.flag, ch), Ok(true));
                }
            }
        }
    }
}

#[test]
fn scramble_shuffles_only_matching_type_bytes() {
    for (lo, hi) in [(2u8, 38u8), (42, 126)] {
        let mut s = later();
        let before = s.buf.clone();
        let mut rng = SplitMix(12345);
        scramble(&mut s, lo, hi, &mut |n| rng.below(n)).unwrap();
        let mut a = Vec::new();
        let mut b = Vec::new();
        let mut moved = 0;
        // What characters know follows their activated nodes (tested in `abilities`), and Lulu's Furies follow that.
        let known = |o: usize| (22090..22090 + 148 * PARTY).contains(&o) && (o - 22090) % 148 < 12 || (15791..=15793).contains(&o);
        for (o, (x, y)) in before.iter().zip(s.buf.iter()).enumerate() {
            if x != y && !known(o) {
                assert!((NODES..NODES + 2 * NODE_SLOTS).contains(&o) && (o - NODES).is_multiple_of(2), "offset {o} changed");
                assert!((*x as i8) >= lo as i8 && (*x as i8) <= hi as i8);
                moved += 1;
            }
        }
        for i in 0..NODE_SLOTS {
            let o = node_offset(i);
            if (before[o] as i8) >= lo as i8 && (before[o] as i8) <= hi as i8 {
                a.push(before[o]);
                b.push(s.buf[o]);
            }
        }
        assert!(moved > 0, "a real save has more than one distinct type in range");
        a.sort();
        b.sort();
        assert_eq!(a, b, "same multiset of types");
    }
}
#[test]
fn real_save_is_standard_with_international_nodes() {
    let s = later();
    let e = edition(&s).unwrap();
    assert_eq!(e.grid, Grid::Standard);
    assert_eq!(e.international_nodes, 8);
    assert!(e.warning.is_none());
    assert_eq!(position(&s, 0).unwrap(), 29);
    for i in 0..NODE_SLOTS {
        let t = node_type(&s, i).unwrap();
        assert!(tables::find_id(tables::SPHERE_GRID_NODES, t).is_some(), "node {i} type {t}");
    }
}

#[test]
fn original_flag_with_international_nodes_warns() {
    let mut s = later();
    s.set_bit(GRID_FLAGS, 6, false).unwrap();
    let e = edition(&s).unwrap();
    assert_eq!(e.grid, Grid::Original);
    assert!(e.warning.is_some());
}

#[test]
fn deletes_and_max_follow_java_ranges() {
    let mut s = later();
    delete_lock_nodes(&mut s).unwrap();
    assert!((0..NODE_SLOTS).all(|i| !is_lock(node_type(&s, i).unwrap())));
    let abilities_before: Vec<u8> = (0..NODE_SLOTS).map(|i| node_type(&s, i).unwrap()).filter(|&t| is_ability(t)).collect();
    max_sphere_grid(&mut s).unwrap();
    let abilities_after: Vec<u8> = (0..NODE_SLOTS).map(|i| node_type(&s, i).unwrap()).filter(|&t| is_ability(t)).collect();
    assert_eq!(abilities_before, abilities_after, "ability nodes are never overwritten");
    assert_eq!(node_type(&s, 0).unwrap(), 35);
    let mut s = later();
    maximize_stat_nodes(&mut s).unwrap();
    assert!((0..NODE_SLOTS).map(|i| node_type(&s, i).unwrap()).filter(|&t| is_stat(t)).all(|t| [5, 9, 13, 17, 21, 25, 29, 33, 35, 36].contains(&t)));
}

#[test]
fn activation_edits_one_bit() {
    let mut s = later();
    let before = s.buf.clone();
    set_activated(&mut s, 5, 3, true);
    let changed: Vec<usize> = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).collect();
    assert!(changed.iter().all(|&i| i == node_offset(5) + 1));
}
