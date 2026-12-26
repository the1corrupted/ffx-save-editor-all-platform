//! Tests of `ffx-core/src/strength.rs`.

use super::*;
use crate::tests::fixtures::{early, fill_inventory, item, later};
use crate::supplies::free_slots;
use crate::tables;

fn goal(s: &Save) -> Goal {
    Goal::along(&[s]).remove(0)
}

#[test]
fn every_sphere_exists_and_every_stat_node_takes_one() {
    for n in NODE_SPHERES.iter().chain(&KEY_SPHERES) {
        assert!(tables::ITEMS.iter().any(|e| e.name == *n), "{n}");
    }
    for t in 0..=255u8 {
        assert_eq!(sphere_for(t).is_some(), sphere::is_stat(t) || sphere::is_ability(t), "{t}");
    }
}

#[test]
fn reads_real_saves() {
    // At the start everyone is at their head start, plus what was earned since.
    assert_eq!(party(&early()).map(|s| s.nodes()), [0, 2, 1, 1, 1, 4, 2]);
    assert_eq!(party(&early()).map(|s| (s.spent, s.unspent)), [(0, 5), (2, 3), (12, 0), (6, 1), (2, 3), (2, 3), (25, 0)]);
    assert_eq!(party(&later()).map(|s| s.level()), [35, 31, 12, 25, 25, 31, 25]);
    // Nodes switched on in an editor count, although the game's own count stays.
    let mut s = early();
    for n in 0..10 {
        s.bytes_mut()[sphere::node_offset(n)] = 2;
        s.bytes_mut()[sphere::node_offset(n) + 1] |= 1;
    }
    assert_eq!(party(&s)[0].spent, 10);
}

#[test]
fn everyone_catches_up_to_the_same_level() {
    let (mut s, goal) = (early(), goal(&later()));
    assert_eq!(goal.level, 30, "between Tidus at 35 and Wakka at 25");
    assert_eq!(goal.joined, [true, true, false, true, true, true, false]);
    let c = CatchUp::new(&s, &goal);
    assert_eq!(c.levels, [25, 25, 0, 23, 25, 25, 0], "Auron and Rikku haven't joined yet");
    c.give(&mut s).unwrap();
    assert_eq!(party(&s).map(|s| s.level()), [30, 30, 12, 30, 30, 30, 25]);
    assert!(CatchUp::new(&s, &goal).is_empty());
    // Once Auron and Rikku have joined, their head starts count.
    let later_goal = Goal { joined: [true; PARTY], ..goal.clone() };
    assert_eq!(CatchUp::new(&s, &later_goal).levels, [0, 0, 18, 0, 0, 0, 5]);
    // A stronger party gets nothing.
    let weak = Goal { level: 5, ..goal };
    assert_eq!(CatchUp::new(&s, &weak), CatchUp::default());
}

#[test]
fn tidus_alone_sets_the_pace_before_wakka_joins() {
    let mut s = early();
    s.characters[TIDUS].sphere_levels_used = 9;
    s.characters[WAKKA].sphere_levels_used = start_levels(WAKKA) as u8;
    s.characters[WAKKA].sphere_level = 0;
    edit::set_activation(&mut s, WAKKA, 0).unwrap();
    let g = goal(&s);
    assert!(!g.joined[WAKKA]);
    assert_eq!(g.level, 14);
}

#[test]
fn goals_rise_past_the_cap_and_never_fall() {
    let mut capped = later();
    for c in 0..PARTY {
        capped.characters[c].sphere_levels_used = SPENT_CAP as u8;
        capped.characters[c].sphere_level = 0;
    }
    let mut more = capped.clone();
    for node in more.nodes.iter_mut().filter(|n| sphere_for(n.kind).is_some() && n.activated.0[0] == 0).take(10) {
        node.activated.0[0] = 127;
    }
    let goals = Goal::along(&[&later(), &capped, &more, &early()]);
    assert_eq!(goals.iter().map(|g| g.level).collect::<Vec<_>>(), [30, 101, 111, 111]);
}

#[test]
fn only_spheres_with_room_are_offered() {
    let all = CatchUp::new(&early(), &goal(&later()));
    assert!(all.no_room.is_empty());
    // Every slot holds something else, except a stack of Mana Spheres.
    let mut s = early();
    fill_inventory(&mut s, &[&NODE_SPHERES[..], &KEY_SPHERES].concat());
    assert_eq!(free_slots(&s), 0);
    edit::set_slot_item(&mut s, 50, item("Mana Sphere")).unwrap();
    let c = CatchUp::new(&s, &goal(&later()));
    assert_eq!(c.levels, all.levels, "levels don't take inventory room");
    assert_eq!(c.spheres.iter().map(|x| x.0).collect::<Vec<_>>(), ["Mana Sphere"]);
    assert!(c.no_room.iter().any(|x| x.0 == "Power Sphere"));
    let codes = |s: &Save| s.bytes()[edit::ITEM_CODES_OFFSET..][..2 * edit::INVENTORY_SLOTS].to_vec();
    let before = codes(&s);
    c.give(&mut s).unwrap();
    assert!(codes(&s) == before, "no item is replaced");
    // One free slot takes one more kind.
    edit::empty_slot(&mut s, 7).unwrap();
    s.characters[TIDUS].sphere_level = 0;
    let c = CatchUp::new(&s, &goal(&later()));
    assert!(c.spheres.iter().any(|x| x.0 == "Power Sphere"));
    assert!(c.no_room.iter().all(|x| x.0 != "Power Sphere"));
    c.give(&mut s).unwrap();
    assert_eq!(edit::inventory_slot(&s, 7).unwrap().name(), "Power Sphere");
}

/// `later` with every node lit for everyone, so that more than 99 of a kind are needed.
fn finished() -> Save {
    let mut s = later();
    for n in 0..300 {
        s.bytes_mut()[sphere::node_offset(n) + 1] = 127;
    }
    s
}

#[test]
fn never_more_than_99_of_a_kind() {
    let mut s = early();
    let c = CatchUp::new(&s, &goal(&finished()));
    let find = |l: &[(&'static str, u32)]| l.iter().find(|x| x.0 == "Power Sphere").map(|x| x.1);
    let before = held(&s, "Power Sphere");
    assert_eq!(find(&c.spheres), Some(99 - before));
    assert!(c.over_limit && c.no_room.is_empty());
    assert!(!CatchUp::new(&s, &goal(&later())).over_limit);
    c.give(&mut s).unwrap();
    let slots = edit::inventory(&s).unwrap();
    for name in NODE_SPHERES.iter().chain(&KEY_SPHERES) {
        let lines: Vec<u8> = slots.iter().filter(|x| x.name() == *name).map(|x| x.quantity).collect();
        assert!(lines.len() <= 1 && lines.iter().all(|&q| q <= 99), "{name}: {lines:?}");
    }
    // Asking again adds no more.
    s.characters[TIDUS].sphere_level = 0;
    let again = CatchUp::new(&s, &goal(&finished()));
    assert_eq!((find(&again.spheres), again.over_limit), (None, true));
}

/// Past the cap, the links walked along show what was spent, so a second skip doesn't give it again.
#[test]
fn levels_spent_past_the_cap_still_count() {
    let mut s = later();
    s.characters[TIDUS].sphere_levels_used = SPENT_CAP as u8;
    for l in 0..110 {
        sphere::set_travelled(&mut s, l, 0, true).unwrap();
    }
    let links = (0..sphere::LINK_COUNT).filter(|&l| sphere::travelled(&s, l, 0).unwrap()).count() as u32;
    assert_eq!((party(&s)[0].spent, player(&s)[0].spent), (SPENT_CAP, links));
    s.characters[TIDUS].sphere_levels_used = 50;
    assert_eq!(party(&s), player(&s), "only past the cap");
}

#[test]
fn level_counts_stop_where_the_game_does() {
    let mut s = early();
    change_levels(&mut s, 0, 90, -100);
    assert_eq!((spent(&s, 0), unspent(&s, 0)), (90, 0));
    change_levels(&mut s, 0, 90, 200);
    assert_eq!((spent(&s, 0), unspent(&s, 0)), (SPENT_CAP, MAX_LEVELS));
    s.characters[TIDUS].sphere_levels_used = 200;
    change_levels(&mut s, 0, 1, -9);
    assert_eq!((spent(&s, 0), unspent(&s, 0)), (200, 90));
}

#[test]
fn having_more_than_needed_of_one_kind_is_fine() {
    let mut s = early();
    edit::add_item(&mut s, item("Power Sphere"), 99).unwrap();
    let mut target = later();
    target.characters[TIDUS].sphere_level = 0;
    let c = CatchUp::new(&s, &goal(&target));
    assert!(!c.is_empty() && c.spheres.iter().all(|x| x.0 != "Power Sphere"));
}
