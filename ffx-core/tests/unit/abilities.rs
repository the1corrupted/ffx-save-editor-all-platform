//! Tests of `ffx-core/src/abilities.rs`.

use super::*;
use crate::tests::fixtures::{early, grid_ability, later, save, set_activated, KEYSPHERE_AFTER, KEYSPHERE_BEFORE};
use crate::sphere::{node_type, set_node_type, SplitMix, CATEGORIES, EMPTY_NODE};

fn knows(s: &Save, ch: usize, name: &str) -> bool {
    character_flag(s, grid_ability(name).flag, ch).unwrap()
}

/// Only the added abilities go: Shield, Boost and Dismiss, and what the other aeons know, stay.
#[test]
fn unexpected_abilities_are_taken_away() {
    for file in [early(), later()] {
        assert!(unexpected(&file).is_empty());
        let mut s = file.clone();
        for (ch, name) in [(13, "Ultima"), (14, "Ultima"), (14, "Cure"), (17, "Steal")] {
            set(&mut s, ch, grid_ability(name), true).unwrap();
        }
        let mut want = file.clone();
        set(&mut want, 13, grid_ability("Ultima"), true).unwrap();
        let found: Vec<_> = unexpected(&s).into_iter().map(|(ch, l)| (ch, l.iter().map(|a| a.flag.label).collect::<Vec<_>>())).collect();
        assert_eq!(found, [(14, vec!["Cure", "Ultima"]), (17, vec!["Steal"])]);
        remove_unexpected(&mut s).unwrap();
        assert!(s.bytes() == want.bytes());
    }
}

/// The node that teaches an ability in an unedited grid.
fn node(s: &Save, name: &str) -> usize {
    nodes(s, grid_ability(name)).unwrap()[0]
}

fn mismatches(s: &Save) -> Vec<(usize, &'static str)> {
    sync(&mut s.clone()).unwrap()
}

#[test]
fn abilities_are_sorted_into_the_battle_menus() {
    let count = |k| all().iter().filter(|a| a.kind == k).count();
    assert_eq!(Kind::ALL.map(count), [22, 22, 22, 19]);
    for (name, kind) in [("Full Break", Kind::Skill), ("Nab Gil", Kind::Skill), ("Pilfer Gil", Kind::Special), ("Doublecast", Kind::Special), ("Scan", Kind::WhiteMagic), ("Auto-Life", Kind::WhiteMagic), ("Blizzard", Kind::BlackMagic), ("Ultima", Kind::BlackMagic)] {
        assert_eq!(grid_ability(name).kind, kind, "{name}");
    }
}

/// Copies, moved abilities and missing ones all go back, and whoever knew them still does.
#[test]
fn abilities_go_back_where_the_game_has_them() {
    for file in [early(), later(), save(KEYSPHERE_AFTER)] {
        assert!(misplaced(&file).is_empty());
        let types = |s: &Save| (0..sphere::NODE_SLOTS).map(|n| node_type(s, n).unwrap()).collect::<Vec<_>>();
        let list = |s: &Save| misplaced(s).into_iter().map(|m| (m.ability.flag.label, m.nodes, m.home)).collect::<Vec<_>>();
        let (ultima, holy, flare) = (node(&file, "Ultima"), node(&file, "Holy"), node(&file, "Flare"));
        let stat = (0..sphere::NODE_SLOTS).find(|&n| sphere::is_stat(node_type(&file, n).unwrap()) && file.bytes()[sphere::node_offset(n) + 1] == 0).unwrap();
        let mut s = file.clone();
        set(&mut s, 3, grid_ability("Flare"), true).unwrap();
        // A copy of Ultima, with Holy and Flare in each other's place.
        set_node_type(&mut s, stat, grid_ability("Ultima").node).unwrap();
        set_activated(&mut s, stat, 5, true);
        set_node_type(&mut s, holy, grid_ability("Flare").node).unwrap();
        set_node_type(&mut s, flare, grid_ability("Holy").node).unwrap();
        let knew = |s: &Save, name| (0..PARTY).filter(|&ch| knows(s, ch, name)).collect::<Vec<_>>();
        let before = ["Ultima", "Holy", "Flare"].map(|n| knew(&s, n));
        let mut nodes = vec![ultima, stat];
        nodes.sort();
        let mut found = list(&s);
        found.sort();
        let mut want = vec![("Flare", vec![holy], flare), ("Holy", vec![flare], holy), ("Ultima", nodes, ultima)];
        want.sort();
        assert_eq!(found, want);
        put_back(&mut s).unwrap();
        assert!(list(&s).is_empty() && types(&s) == types(&file));
        assert_eq!(["Ultima", "Holy", "Flare"].map(|n| knew(&s, n)), before);
        assert_eq!(mismatches(&s), []);

        // Gone from the grid.
        sphere::delete_ability_nodes(&mut s).unwrap();
        assert!(misplaced(&s).iter().all(|m| m.nodes.is_empty()) && !misplaced(&s).is_empty());
        put_back(&mut s).unwrap();
        assert!(types(&s) == types(&file));
    }
}

#[test]
fn every_ability_node_type_has_one_ability() {
    let mut types: Vec<u8> = all().iter().map(|a| a.node).collect();
    types.sort();
    assert_eq!(types, (42..=126).collect::<Vec<u8>>());
    let rest: Vec<&str> = CHARACTER_ABILITIES.iter().map(|f| f.label).filter(|l| all().iter().all(|a| a.flag.label != *l)).collect();
    assert_eq!(rest, ["Attack", "Switch", "Item", "Weapon", "Armor", "Escape", "Shield", "Boost", "Dismiss", "Defend"]);
    assert_eq!([grid_ability("Aim").node, grid_ability("Focus").node, grid_ability("Reflex").node], [65, 63, 64]);
}

#[test]
fn saves_from_the_game_already_match() {
    for mut s in [early(), later(), save(KEYSPHERE_AFTER)] {
        let before = s.bytes().to_vec();
        assert_eq!(sync(&mut s).unwrap(), []);
        assert!(s.bytes() == before);
    }
}

/// Two nodes were activated by hand in the first save, without teaching the ability. The game taught
/// both by the time it wrote the second.
#[test]
fn sync_does_what_the_game_does() {
    let (mut s, game) = (save(KEYSPHERE_BEFORE), save(KEYSPHERE_AFTER));
    assert_eq!(sync(&mut s).unwrap(), [(0, "Cheer"), (5, "Focus")]);
    for a in all() {
        for ch in 0..PARTY {
            assert_eq!(character_flag(&s, a.flag, ch), character_flag(&game, a.flag, ch), "{ch} {}", a.flag.label);
        }
    }
}

#[test]
fn sync_switches_on_whichever_side_is_missing() {
    let mut s = early();
    let (holy, ultima) = (node(&s, "Holy"), node(&s, "Ultima"));
    set_character_flag(&mut s, grid_ability("Holy").flag, 4, true).unwrap();
    sphere::write_bit(&mut s, ultima, 5, true).unwrap();
    assert_eq!(sync(&mut s).unwrap(), [(4, "Holy"), (5, "Ultima")]);
    assert!(sphere::activated(&s, holy, 4).unwrap() && knows(&s, 5, "Ultima"));
    assert_eq!(mismatches(&s), []);
}

#[test]
fn either_side_changes_the_other() {
    let mut s = early();
    let before = s.bytes().to_vec();
    let n = node(&s, "Ultima");
    set(&mut s, 5, grid_ability("Ultima"), true).unwrap();
    assert!(sphere::activated(&s, n, 5).unwrap());
    set_activated(&mut s, n, 5, false);
    assert!(!knows(&s, 5, "Ultima"));
    assert!(s.bytes() == before);
    set_activated(&mut s, n, 5, true);
    assert!(knows(&s, 5, "Ultima"));
    set(&mut s, 5, grid_ability("Ultima"), false).unwrap();
    assert!(s.bytes() == before);
}

#[test]
fn seymour_and_the_aeons_have_no_link() {
    for ch in [7, 14] {
        let mut s = early();
        let grid = s.bytes()[sphere::NODES..sphere::LINKS].to_vec();
        set(&mut s, ch, grid_ability("Protect"), true).unwrap();
        assert!(knows(&s, ch, "Protect"));
        all().iter().for_each(|a| set(&mut s, ch, a, true).unwrap());
        assert!(s.bytes()[sphere::NODES..sphere::LINKS] == grid);
        assert_eq!(mismatches(&s), []);
    }
}

#[test]
fn an_ability_without_a_node_stands_alone() {
    let mut s = early();
    let n = node(&s, "Full Break");
    set_node_type(&mut s, n, EMPTY_NODE).unwrap();
    set(&mut s, 0, grid_ability("Full Break"), true).unwrap();
    assert!(knows(&s, 0, "Full Break") && !sphere::activated(&s, n, 0).unwrap());
    assert_eq!(mismatches(&s), []);
    // Another change to the grid doesn't take it away, and a node for it comes activated.
    let cheer = node(&s, "Cheer");
    set_node_type(&mut s, cheer, EMPTY_NODE).unwrap();
    assert!(knows(&s, 0, "Full Break"));
    set_node_type(&mut s, n, grid_ability("Full Break").node).unwrap();
    assert!(sphere::activated(&s, n, 0).unwrap());
}

#[test]
fn a_changed_node_teaches_its_new_ability() {
    let mut s = early();
    let n = node(&s, "Flee");
    set_activated(&mut s, n, 0, true);
    set_node_type(&mut s, n, grid_ability("Holy").node).unwrap();
    assert!(!knows(&s, 0, "Flee") && knows(&s, 0, "Holy"));
    // Holy is on two nodes now: it is known while either is on, and forgetting turns off both.
    let other = nodes(&s, grid_ability("Holy")).unwrap().into_iter().find(|&i| i != n).unwrap();
    set_activated(&mut s, other, 0, true);
    set_activated(&mut s, n, 0, false);
    assert!(knows(&s, 0, "Holy"));
    set_activated(&mut s, n, 0, true);
    set(&mut s, 0, grid_ability("Holy"), false).unwrap();
    assert!(!sphere::activated(&s, n, 0).unwrap() && !sphere::activated(&s, other, 0).unwrap());
}

/// New Game+, a chapter skip and a blitzball import copy ranges of bytes from another save. None of
/// them may bring in that save's grid or abilities.
#[test]
fn copying_from_another_save_keeps_both_sides() {
    let mine = |s: &Save| {
        let known = (0..18).flat_map(|c| s.bytes()[22090 + 148 * c..22102 + 148 * c].to_vec());
        s.bytes()[sphere::NODES..sphere::LINKS].iter().copied().chain(known).collect::<Vec<u8>>()
    };
    let start = later();
    let mut s = start.clone();
    crate::chapter::new_game_plus(&mut s).unwrap();
    assert!(mine(&s) == mine(&start));
    for c in crate::chapter::all() {
        c.apply(&mut s);
        assert!(mine(&s) == mine(&start), "chapter {}", c.number);
    }
    crate::blitzball::import_players(&mut s, &early()).unwrap();
    assert!(mine(&s) == mine(&start));
    assert_eq!(mismatches(&s), []);
}

/// Long random runs of every operation that touches abilities or nodes, on every grid.
#[test]
fn nothing_makes_them_drift() {
    type Op = fn(&mut Save, usize) -> Result<(), String>;
    let bulk: [Op; 12] = [
        |s, _| sphere::delete_all_nodes(s),
        |s, _| sphere::delete_non_ability_nodes(s),
        |s, _| sphere::delete_ability_nodes(s),
        |s, _| sphere::max_sphere_grid(s),
        |s, c| sphere::activate_all(s, Some(c)),
        |s, _| sphere::activate_all(s, None),
        |s, c| sphere::deactivate_all(s, Some(c)),
        |s, _| sphere::deactivate_all(s, None),
        |s, c| all().iter().try_for_each(|a| set(s, c, a, true)),
        |s, c| all().iter().try_for_each(|a| set(s, c, a, false)),
        |s, _| (0..18).try_for_each(|c| all().iter().try_for_each(|a| set(s, c, a, true))),
        |s, _| sphere::maximize_stat_nodes(s),
    ];
    for grid_bits in [0b01, 0b10, 0b00] {
        for seed in 0..12 {
            let mut rng = SplitMix(seed);
            let mut s = later();
            s.set_bit(sphere::GRID_FLAGS, 6, grid_bits & 1 != 0).unwrap();
            s.set_bit(sphere::GRID_FLAGS, 7, grid_bits & 2 != 0).unwrap();
            sync(&mut s).unwrap();
            for step in 0..150 {
                let (i, ch, on) = (rng.below(sphere::NODE_SLOTS), rng.below(PARTY), rng.below(2) == 1);
                let op = rng.below(25);
                match op {
                    0 => bulk[rng.below(bulk.len())](&mut s, ch),
                    1 => {
                        let (_, lo, hi) = CATEGORIES[1];
                        sphere::scramble(&mut s, lo, hi, &mut |n| rng.below(n))
                    }
                    24 => {
                        let types = (0..5).map(|_| (rng.below(sphere::NODE_SLOTS), 42 + rng.below(85) as u8)).collect();
                        sphere::change_nodes(&mut s, &types, &[((i, ch), on)].into())
                    }
                    2 => {
                        let (_, lo, hi) = CATEGORIES[rng.below(CATEGORIES.len())];
                        sphere::set_category(&mut s, on.then_some(ch), lo, hi, rng.below(2) == 1)
                    }
                    3..=9 => set_node_type(&mut s, i, SPHERE_GRID_NODES[rng.below(SPHERE_GRID_NODES.len())].id()),
                    10..=16 => sphere::change_nodes(&mut s, &Default::default(), &[((i, ch), on)].into()),
                    _ => set(&mut s, rng.below(18), &all()[rng.below(all().len())], on),
                }
                .unwrap();
                assert_eq!(mismatches(&s), [], "grid {grid_bits} seed {seed} step {step} op {op} node {i} type {:?}", node_type(&s, i));
            }
        }
    }
}
