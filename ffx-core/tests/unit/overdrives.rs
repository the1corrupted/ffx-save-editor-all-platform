//! Tests of `ffx-core/src/overdrives.rs`.

use super::*;
use crate::abilities;
use crate::edit::{CHARACTERS, KIMAHRI, SEYMOUR, TIDUS, VALEFOR, WAKKA, YOJIMBO, YUNA};
use crate::tests::fixtures::{early, grid_ability, later};

fn at(label: &str) -> usize {
    OVERDRIVES.iter().position(|f| f.label == label).unwrap()
}

fn turn_off(s: &mut Save, i: usize) {
    s.set_bit(OVERDRIVES[i].offset, OVERDRIVES[i].bit, false).unwrap();
}

#[test]
fn everyone_has_their_own_overdrives() {
    let ends = |ch: usize| (OVERDRIVES[of(ch).start].label, OVERDRIVES[of(ch).end - 1].label, of(ch).len());
    assert_eq!(ends(TIDUS), ("Spiral Cut", "Blitz Ace", 4));
    assert_eq!(ends(YUNA), ("Grand Summon", "Grand Summon", 1));
    assert_eq!(ends(2), ("Dragon Fang", "Tornado", 4));
    assert_eq!(ends(KIMAHRI), ("Jump", "Nova", 12));
    assert_eq!(ends(WAKKA), ("Element Reels", "Aurochs Reels", 4));
    assert_eq!(ends(LULU), ("Fire Fury", "Ultima Fury", 19));
    assert_eq!(ends(6), ("Mix", "Mix", 1));
    assert_eq!(ends(SEYMOUR), ("Requiem", "Requiem", 1));
    assert_eq!(ends(VALEFOR), ("Energy Ray", "Energy Blast", 2));
    let aeons: Vec<_> = (VALEFOR + 1..YOJIMBO).map(|ch| ends(ch).0).collect();
    assert_eq!(aeons, ["Hellfire", "Thor's Hammer", "Diamond Dust", "Mega Flare", "Oblivion"]);
    assert!(of(YOJIMBO).is_empty());
    assert!((YOJIMBO + 1..CHARACTER_COUNT).all(|ch| ends(ch) == ("Delta Attack", "Delta Attack", 1)));
    let commands: Vec<_> = SETS.iter().filter_map(|s| s.command).map(|c| OVERDRIVES[c].label).collect();
    assert_eq!(commands, ["Swordplay", "Bushido", "Ronso Rage", "Slots", "Fury"]);
    // Every entry of the list belongs to someone.
    assert!((0..OVERDRIVES.len()).all(|i| owners(i).count() == if i == at("Delta Attack") { 3 } else { 1 }));
    assert!(owners(at("Bushido")).eq([2]) && owners(at("Ultima Fury")).eq([LULU]));
}

#[test]
fn saves_from_the_game_miss_nothing() {
    for s in [early(), later()] {
        assert_eq!(missing(&s), []);
    }
}

#[test]
fn the_last_one_stays() {
    let mut s = early();
    assert!(must_stay(&s, at("Swordplay")) && must_stay(&s, at("Hellfire")) && must_stay(&s, at("Delta Attack")));
    assert!(must_stay(&s, at("Spiral Cut")), "the only one Tidus has yet");
    assert!(must_stay(&s, at("Energy Ray")) && !must_stay(&s, at("Energy Blast")), "one that is off can be turned on");
    assert!(!must_stay(&s, at("Fire Fury")));
    // With the second one, either can go, but not both.
    let blast = OVERDRIVES[at("Energy Blast")];
    s.set_bit(blast.offset, blast.bit, true).unwrap();
    assert!(!must_stay(&s, at("Energy Ray")) && !must_stay(&s, at("Energy Blast")));
    turn_off(&mut s, at("Energy Ray"));
    assert!(must_stay(&s, at("Energy Blast")));
    assert_eq!(missing(&s), [], "Valefor still has one");
}

#[test]
fn whoever_has_none_gets_the_first_back() {
    for clean in [early(), later()] {
        let mut s = clean.clone();
        (0..OVERDRIVES.len()).for_each(|i| turn_off(&mut s, i));
        let found = missing(&s);
        assert_eq!(found.len(), CHARACTERS.len() - 1, "all but Yojimbo");
        let lulu: Vec<_> = found.iter().find(|m| m.ch == LULU).unwrap().flags.iter().map(|f| f.label).collect();
        assert_eq!(lulu, ["Fury", "Fire Fury", "Thunder Fury", "Water Fury", "Blizzard Fury"]);
        assert_eq!(fix(&mut s).unwrap(), found);
        assert_eq!(missing(&s), []);
        // What the game has on from the start, without what is learned later.
        let mut want = early();
        turn_off(&mut want, at("Energy Blast"));
        assert!((0..OVERDRIVES.len()).all(|i| is_on(&s, i) == is_on(&want, i)));
    }
}

fn on(s: &Save) -> Vec<&'static str> {
    of(LULU).filter(|&i| is_on(s, i)).map(|i| OVERDRIVES[i].label).collect()
}

const BASIC: [&str; 4] = ["Fire Fury", "Thunder Fury", "Water Fury", "Blizzard Fury"];

#[test]
fn every_fury_has_a_spell_and_matches_it_in_the_games_saves() {
    assert_eq!(furies().len(), 19);
    assert!(furies().iter().all(|f| abilities::with_flag(f.1).is_some_and(|a| a.kind == abilities::Kind::BlackMagic)));
    for s in [early(), later()] {
        assert_eq!(on(&s), BASIC);
        assert!(furies().iter().all(|f| is_on(&s, f.0) == knows(&s, f.1)));
        assert!(unearned(&s).is_empty());
        assert_eq!(sync(&mut s.clone()), Ok(vec![]));
    }
}

/// From the abilities and from the grid, and only for Lulu.
#[test]
fn a_fury_follows_its_spell() {
    let ultima = grid_ability("Ultima");
    let mut s = later();
    let node = (0..crate::sphere::NODE_SLOTS).find(|&i| crate::sphere::node_type(&s, i) == Ok(ultima.node)).unwrap();
    let by_node = |s: &mut Save, on: bool| crate::sphere::change_nodes(s, &Default::default(), &[((node, LULU), on)].into()).unwrap();
    let by_list = |s: &mut Save, on: bool| abilities::set(s, LULU, ultima, on).unwrap();
    for learn_by_node in [true, false] {
        for forget_by_node in [true, false] {
            if learn_by_node { by_node(&mut s, true) } else { by_list(&mut s, true) }
            assert!(is_on(&s, at("Ultima Fury")) && knows(&s, ultima.flag));
            if forget_by_node { by_node(&mut s, false) } else { by_list(&mut s, false) }
            assert!(s.bytes() == later().bytes());
        }
    }
    // What the node teaches can change too.
    by_node(&mut s, true);
    crate::sphere::set_node_type(&mut s, node, grid_ability("Flare").node).unwrap();
    assert!(is_on(&s, at("Flare Fury")) && !is_on(&s, at("Ultima Fury")));

    let mut s = later();
    abilities::set(&mut s, TIDUS, ultima, true).unwrap();
    abilities::set(&mut s, LULU, grid_ability("Cure"), true).unwrap();
    assert_eq!(on(&s), BASIC);
}

/// Whatever the order, Fire Fury is the one that stays, until she learns a spell again.
#[test]
fn one_fury_stays_without_any_spell() {
    let basic = ["Fire", "Thunder", "Water", "Blizzard"].map(grid_ability);
    for first in 0..4 {
        let mut s = later();
        (0..4).for_each(|i| abilities::set(&mut s, LULU, basic[(first + i) % 4], false).unwrap());
        assert_eq!(on(&s), ["Fire Fury"]);
        assert!(is_stand_in(&s, at("Fire Fury")) && missing(&s).is_empty() && unearned(&s).is_empty());
        abilities::set(&mut s, LULU, grid_ability("Bio"), true).unwrap();
        assert_eq!(on(&s), ["Bio Fury"]);
        assert!(!is_stand_in(&s, at("Bio Fury")));
        // Fixing a save that has lost them all gives the same.
        turn_off(&mut s, at("Bio Fury"));
        fix(&mut s).unwrap();
        assert_eq!(on(&s), ["Bio Fury"]);
    }
}

#[test]
fn unearned_furies_are_found_and_removed() {
    let mut s = later();
    for name in ["Drain Fury", "Ultima Fury"] {
        switch(&mut s, at(name), true).unwrap();
    }
    assert_eq!(unearned(&s).iter().map(|f| f.label).collect::<Vec<_>>(), ["Drain Fury", "Ultima Fury"]);
    assert!(!is_earned(&s, at("Drain Fury")));
    remove_unearned(&mut s).unwrap();
    assert!(s.bytes() == later().bytes());
}

#[test]
fn tidus_learns_by_using_his_overdrives() {
    let field = crate::misc::RECORDS.fields.iter().find(|f| ***f == schema::TIDUS_OVERDRIVES).unwrap();
    let count = |s: &Save| field.read(s).unwrap();
    let learned = |s: &Save| [2, 3, 4].map(|i| is_on(s, i));
    let mut none = early();
    [2, 3, 4].into_iter().for_each(|i| set_on(&mut none, &OVERDRIVES[i], false).unwrap());
    field.write(&mut none, 0).unwrap();
    assert_eq!([2, 3, 4].map(|i| OVERDRIVES[i].label), ["Slice & Dice", "Energy Rain", "Blitz Ace"]);
    for (uses, want) in [(9, [false; 3]), (10, [true, false, false]), (29, [true, false, false]), (30, [true, true, false]), (79, [true, true, false]), (80, [true; 3]), (500, [true; 3])] {
        let mut s = none.clone();
        field.write(&mut s, uses).unwrap();
        assert_eq!((count(&s), learned(&s)), (uses, want));
        field.write(&mut s, 0).unwrap();
        assert_eq!(learned(&s), want, "nothing is forgotten");
    }

    for (i, uses, want) in [(2, 10, [true, false, false]), (3, 30, [true, true, false]), (4, 80, [true; 3])] {
        let mut s = none.clone();
        set_on(&mut s, &OVERDRIVES[i], true).unwrap();
        assert_eq!((count(&s), learned(&s)), (uses, want));
        set_on(&mut s, &OVERDRIVES[i], false).unwrap();
        assert_eq!(count(&s), uses - 1, "or the next use would teach it again");
        field.write(&mut s, 500).unwrap();
        set_on(&mut s, &OVERDRIVES[i], true).unwrap();
        assert_eq!(count(&s), 500, "a higher count stays");
    }
    // Nobody else's overdrives go with it.
    let mut s = none.clone();
    set_on(&mut s, &OVERDRIVES[7], true).unwrap();
    assert_eq!(count(&s), 0);
}
