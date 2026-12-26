//! Tests of `ffx-core/src/equipment.rs`.

use super::*;
use crate::tests::fixtures::{auto_ability, changed, later, real_saves};

fn read(s: &Save, at: usize) -> Record {
    Record::read(s, at).unwrap()
}

fn look(name: &str) -> &'static Entry {
    tables::find_name(tables::EQUIPMENT_APPEARANCE, name).unwrap()
}

/// The record a character wears.
fn worn(s: &Save, ch: usize, armor: bool) -> usize {
    s.u8(worn_offset(ch, armor)).unwrap() as usize
}

#[test]
fn add_copy_fills_the_first_free_slot() {
    let mut s = later();
    let src = read(&s, 4); // equipped on Yuna
    let i = first_free_slot(&s).unwrap();
    let at = list()[i].record;
    let before = s.clone();
    assert_eq!(add_copy(&mut s, &src).unwrap(), i);
    let r = read(&s, at);
    assert!(r.occupied());
    assert_eq!(r.equipped_on(), 0xFF, "the copy isn't worn");
    assert_eq!(r.name_code(), src.name_code());
    assert_eq!(r.raw[AUTO_ABILITY..], src.raw[AUTO_ABILITY..]);
    let o = record_offset(at);
    assert!(changed(&before, &s).iter().all(|b| (o..o + RECORD_LEN).contains(b)));
    // The next free slot is further on.
    assert!(first_free_slot(&s).unwrap() > i);
}

/// The item bytes and the characters' record indexes tell the same story.
fn assert_worn_gear_agrees(s: &Save) {
    for c in 0..crate::edit::CHARACTER_COUNT {
        for armor in [false, true] {
            let wearing: Vec<u8> = (0..RECORDS)
                .filter(|&i| {
                    let r = read(s, i);
                    r.occupied() && r.is_armor() == armor && r.equipped_on() as usize == c
                })
                .map(|i| i as u8)
                .collect();
            let index = s.u8(worn_offset(c, armor)).unwrap();
            let expected = if index == NOBODY { vec![] } else { vec![index] };
            assert_eq!(wearing, expected, "character {c}, armor {armor}");
        }
    }
}

/// What the game itself wrote is never pointed out as odd.
#[test]
fn real_saves_have_no_odd_equipment() {
    let mut spare_slots = false;
    for s in real_saves() {
        assert_worn_gear_agrees(&s);
        for (at, r) in (0..RECORDS).map(|at| (at, read(&s, at))).filter(|(_, r)| r.occupied()) {
            assert!(!r.odd_attack_or_critical() && !r.odd_formula() && !r.odd_zero_ability(), "record {at}: {:?}", r.raw);
            // Two strengths of a bonus can be on one item, but never the same ability twice.
            for i in 0..AUTO_ABILITY_SLOTS {
                assert!(!r.ability_repeated(i) && !r.ability_mismatch(i), "record {at} slot {i}: {:?}", r.auto_ability_code(i));
                assert!(tables::find_memory(tables::AUTO_ABILITIES, &r.auto_ability_code(i)).is_some(), "record {at} slot {i}");
            }
            assert!(r.capacity() <= 4 && !r.name().starts_with("Unknown"), "record {at}: {:?}", r.raw);
            spare_slots |= r.capacity() as usize > r.filled_abilities();
            if r.is_party() {
                assert_eq!(look_owner(r.appearance_code()), Some((r.owner(), r.is_armor())), "record {at}: {:?}", r.raw);
                assert_eq!(name_is_armor(&r), Some(r.is_armor()), "record {at}: {}", r.name());
                assert!(!risky_look(r.appearance_code()), "record {at}");
            }
        }
    }
    assert!(spare_slots, "some gear has empty slots left over");
}

fn free_item(s: &Save, owner: u8, armor: bool) -> usize {
    (0..RECORDS)
        .find(|&i| {
            let r = read(s, i);
            r.occupied() && r.owner() == owner && r.is_armor() == armor && r.equipped_on() == NOBODY
        })
        .unwrap()
}

#[test]
fn what_enemies_drop_is_not_odd() {
    let mut s = later();
    for (attack, critical) in [(18, 3), (16, 6), (16, 10)] {
        set_attack_power(&mut s, 0, attack).unwrap();
        set_critical(&mut s, 0, critical).unwrap();
        assert!(!read(&s, 0).odd_attack_or_critical(), "{attack} {critical}");
    }
    // The reset leaves a number the game gives alone.
    set_attack_power(&mut s, 0, 18).unwrap();
    set_critical(&mut s, 0, 7).unwrap();
    reset_attack_and_critical(&mut s).unwrap();
    let r = read(&s, 0);
    assert_eq!((r.raw[ATTACK_POWER], r.raw[CRITICAL]), (18, 3));
}

#[test]
fn a_risky_attack_power_is_apart_from_the_odd_values() {
    let mut s = later();
    let seen = |s: &Save| (odd_items(s, Record::risky_attack).len(), odd_items(s, Record::odd_attack_or_critical).len());
    for (attack, critical, want) in [(199, 3, (0, 1)), (200, 3, (1, 0)), (255, 3, (1, 0)), (255, 50, (1, 1)), (16, 255, (0, 1))] {
        set_attack_power(&mut s, 0, attack).unwrap();
        set_critical(&mut s, 0, critical).unwrap();
        assert_eq!(seen(&s), want, "{attack} {critical}");
    }
    // Each reset does its own part.
    set_attack_power(&mut s, 0, 255).unwrap();
    reset_attack_and_critical(&mut s).unwrap();
    assert_eq!(seen(&s), (1, 0));
    reset_risky_attack(&mut s).unwrap();
    let r = read(&s, 0);
    assert_eq!((r.raw[ATTACK_POWER], r.raw[CRITICAL]), (NORMAL_ATTACK_POWER, NORMAL_CRITICAL));
}

#[test]
fn odd_combat_values_are_found_and_reset() {
    let mut s = later();
    let before = s.bytes().to_vec();
    for i in 0..3 {
        set_critical(&mut s, i, 100).unwrap();
        set_attack_power(&mut s, i, 99).unwrap();
        set_damage_formula(&mut s, i, 17).unwrap();
    }
    assert_eq!((odd_items(&s, Record::odd_attack_or_critical).len(), odd_items(&s, Record::odd_formula).len()), (3, 3));
    reset_attack_and_critical(&mut s).unwrap();
    reset_damage_formulas(&mut s).unwrap();
    assert_eq!(s.bytes(), before);
    set_damage_formula(&mut s, 0, 2).unwrap();
    let r = read(&s, 0);
    assert!(!r.odd_attack_or_critical() && !r.odd_formula(), "only a celestial formula is unexpected");
}

#[test]
fn zeros_in_ability_slots_are_found_and_emptied() {
    let mut s = later();
    with_abilities(&mut s, 5, ["Sensor", "Empty", "Empty", "Empty"]);
    set_capacity(&mut s, 5, 4).unwrap();
    let before = s.bytes().to_vec();
    with_abilities(&mut s, 5, ["Sensor", "Nothing", "Empty", "Nothing"]);
    let found = odd_items(&s, Record::odd_zero_ability);
    assert_eq!(found.iter().map(|e| e.record).collect::<Vec<_>>(), [5]);
    empty_zero_abilities(&mut s).unwrap();
    assert!(odd_items(&s, Record::odd_zero_ability).is_empty());
    assert!(s.bytes() == before);
}

#[test]
fn equipping_updates_the_item_and_the_character() {
    for armor in [false, true] {
        let mut s = later();
        let before = s.clone();
        let old = worn(&s, 0, armor);
        let new = free_item(&s, 0, armor);
        set_equipped_on(&mut s, new, 0).unwrap();
        assert_eq!(worn(&s, 0, armor), new);
        assert_eq!(read(&s, new).equipped_on(), 0);
        assert_eq!(read(&s, old).equipped_on(), NOBODY);
        assert_worn_gear_agrees(&s);
        assert_eq!(changed(&before, &s).len(), 3, "only the two items and the character's index");
        set_equipped_on(&mut s, old, 0).unwrap();
        assert!(s.bytes() == before.bytes(), "putting the old item back restores the save");
    }
}

#[test]
fn armor_comes_off_but_a_weapon_must_be_replaced() {
    let mut s = later();
    let armor = worn(&s, 0, true);
    set_equipped_on(&mut s, armor, NOBODY).unwrap();
    assert_eq!(s.u8(worn_offset(0, true)).unwrap(), NOBODY);
    assert_worn_gear_agrees(&s);

    let before = s.bytes().to_vec();
    let weapon = worn(&s, 0, false);
    assert!(set_equipped_on(&mut s, weapon, NOBODY).is_err());
    assert!(set_equipped_on(&mut s, weapon, 4).is_err());
    assert!(set_equipped_on(&mut s, armor, 18).is_err());
    // Nor does anyone wear someone else's.
    for armor in [false, true] {
        let free = free_item(&s, 0, armor);
        assert!(set_equipped_on(&mut s, free, 4).is_err());
    }
    let empty = list()[first_free_slot(&s).unwrap()].record;
    assert!(set_equipped_on(&mut s, empty, 0).is_err());
    // Worn gear can't change type, by any of the three ways to do it.
    assert!(set_armor_linked(&mut s, weapon, true).is_err());
    assert!(set_appearance_linked(&mut s, weapon, first_look(0, true).unwrap()).is_err());
    assert!(set_name_linked(&mut s, weapon, &tables::EQUIPMENT_TIDUS[FIRST_ARMOR_NAME as usize]).is_err());
    assert!(s.bytes() == before, "a refused edit writes nothing");
}

#[test]
fn changing_the_owner_takes_worn_armor_off_but_keeps_a_worn_weapon() {
    let start = later();
    let armor = worn(&start, 0, true);
    let weapon = worn(&start, 0, false);
    type Edit = fn(&mut Save, usize, &Entry) -> Result<(), String>;
    let edits: [Edit; 3] = [
        |s, at, _| set_owner(s, at, 4),
        |s, at, _| set_owner_linked(s, at, 4).map(|_| ()),
        |s, at, look| set_appearance_linked(s, at, look).map(|_| ()),
    ];
    for edit in edits {
        let mut s = start.clone();
        edit(&mut s, armor, first_look(4, true).unwrap()).unwrap();
        let r = read(&s, armor);
        assert_eq!((r.owner(), r.equipped_on()), (4, NOBODY));
        assert_eq!(s.u8(worn_offset(0, true)).unwrap(), NOBODY);
        assert_worn_gear_agrees(&s);

        let mut s = start.clone();
        assert!(edit(&mut s, weapon, look("Ball Standard")).is_err());
        assert!(s.bytes() == start.bytes(), "a refused edit writes nothing");
    }
    // Picking the owner it already has changes nothing.
    let mut s = start.clone();
    set_owner(&mut s, weapon, 0).unwrap();
    assert!(s.bytes() == start.bytes());
}

#[test]
fn an_item_worn_by_the_wrong_character_can_be_put_right() {
    // Tidus's worn weapon, marked as Wakka's.
    let mut s = later();
    let good = s.bytes().to_vec();
    let weapon = worn(&s, 0, false);
    set_byte(&mut s, weapon, OWNER, 4).unwrap();
    set_owner(&mut s, weapon, 0).unwrap();
    assert!(s.bytes() == good, "giving it back to its wearer keeps it worn");
}

#[test]
fn paste_keeps_the_owner_of_worn_gear() {
    let mut s = later();
    let mine = worn(&s, 0, false);
    assert_eq!(read(&s, mine).owner(), 0);
    let clip = Record::read(&s, free_item(&s, 4, false)).unwrap();
    for at in [mine, worn(&s, 1, false)] {
        let owner = read(&s, at).owner();
        paste(&mut s, at, &clip).unwrap();
        let r = read(&s, at);
        assert_eq!((r.owner(), r.equipped_on()), (owner, owner));
        // Wakka's blitzball doesn't come along, nor would a shield.
        assert_eq!((look_owner(r.appearance_code()), name_is_armor(&r)), (Some((owner, false)), Some(false)));
        assert_eq!(r.raw[AUTO_ABILITY..], clip.raw[AUTO_ABILITY..]);
    }
    let shield = Record::read(&s, free_item(&s, 4, true)).unwrap();
    paste(&mut s, mine, &shield).unwrap();
    let r = read(&s, mine);
    assert_eq!((r.is_armor(), look_owner(r.appearance_code()), name_is_armor(&r)), (false, Some((0, false)), Some(false)));
    // The same character's item keeps its own look and name.
    let clip = Record::read(&s, free_item(&s, 0, false)).unwrap();
    paste(&mut s, mine, &clip).unwrap();
    let r = read(&s, mine);
    assert_eq!((r.appearance_code(), r.name_code()), (clip.appearance_code(), clip.name_code()));
    assert_worn_gear_agrees(&s);
}

#[test]
fn equipping_repairs_a_save_with_only_the_item_byte_set() {
    let mut s = later();
    // What the editor used to write: the item's byte alone.
    let new = free_item(&s, 0, false);
    set_byte(&mut s, new, EQUIPPED_ON, 0).unwrap();
    set_equipped_on(&mut s, new, 0).unwrap();
    assert_worn_gear_agrees(&s);
}

#[test]
fn every_look_and_name_belongs_to_someone() {
    for c in 0..7 {
        for armor in [false, true] {
            let e = first_look(c, armor).unwrap();
            let m = e.memory_bytes();
            assert_eq!(look_owner([m[0], m[1]]), Some((c, armor)), "{}", e.name);
        }
    }
    assert_eq!(first_look(4, false).unwrap().name, "Ball Standard");
    // Every character's table splits into 74 weapons and then armor.
    assert_eq!(tables::EQUIPMENT_TIDUS[FIRST_ARMOR_NAME as usize].name, "Endless Road");
    for t in tables::EQUIPMENT_BY_CHARACTER {
        assert_eq!(t.iter().filter(|e| name_entry_is_armor(e) == Some(false)).count(), FIRST_ARMOR_NAME as usize);
        let last = t.len() - 1;
        assert_eq!((t[last].name, name_entry_is_armor(&t[last])), ("-", None));
        assert!(t[..last].iter().enumerate().all(|(i, e)| name_entry_is_armor(e) == Some(i >= FIRST_ARMOR_NAME as usize)));
    }
}

#[test]
fn linked_edits_keep_character_type_and_look_together() {
    let mut s = later();
    let at = (0..RECORDS).find(|&r| {
        let r = read(&s, r);
        r.occupied() && r.owner() == 0 && !r.is_armor()
    }).unwrap();
    let before = read(&s, at);
    let name_before = before.raw[NAME];

    // Character first: Tidus's sword becomes a Wakka weapon with a blitzball look.
    assert!(set_owner_linked(&mut s, at, 4).unwrap());
    let r = read(&s, at);
    assert_eq!((r.owner(), r.is_armor()), (4, false));
    assert_eq!(look_owner(r.appearance_code()), Some((4, false)));
    assert_eq!(r.raw[NAME], name_before, "the same slot of Wakka's table");
    assert_eq!(r.raw[DAMAGE_FORMULA..APPEARANCE], before.raw[DAMAGE_FORMULA..APPEARANCE], "combat values stay");
    assert_eq!(r.raw[AUTO_ABILITY..], before.raw[AUTO_ABILITY..], "abilities stay");

    // Type: armor gets an armor look and an armor name.
    assert!(set_armor_linked(&mut s, at, true).unwrap());
    let r = read(&s, at);
    assert_eq!(look_owner(r.appearance_code()), Some((4, true)));
    assert_eq!(r.raw[NAME], FIRST_ARMOR_NAME);

    // Look: a Lulu doll makes it Lulu's weapon, with a weapon name.
    let doll = look("Doll Moomba");
    assert!(set_appearance_linked(&mut s, at, doll).unwrap());
    let r = read(&s, at);
    assert_eq!((r.owner(), r.is_armor(), r.appearance_code()), (5, false, [53, 0x40]));
    assert_eq!(name_is_armor(&r), Some(false));

    // Name: an armor name switches the type and the look.
    let bangle = &tables::EQUIPMENT_LULU[80];
    assert!(set_name_linked(&mut s, at, bangle).unwrap());
    let r = read(&s, at);
    assert!(r.is_armor());
    assert_eq!(look_owner(r.appearance_code()), Some((5, true)));

    // A celestial name brings its look; an ordinary name takes the celestial look off again.
    assert!(set_name_linked(&mut s, at, &tables::EQUIPMENT_LULU[0]).unwrap());
    let r = read(&s, at);
    assert_eq!((r.is_armor(), r.appearance_code()), (false, [56, 0x40]), "Onion Knight");
    assert!(set_name_linked(&mut s, at, &tables::EQUIPMENT_LULU[30]).unwrap());
    assert_eq!(read(&s, at).appearance_code(), [51, 0x40]);
    assert_eq!(look_for_name(0, 0, [2, 0x40]).unwrap().name, "Caladbolg", "not the Buster Sword, which comes after it");
    // Another ordinary name keeps the look, as Customize does in the game.
    set_appearance(&mut s, at, look("Doll Cactuar")).unwrap();
    assert!(!set_name_linked(&mut s, at, &tables::EQUIPMENT_LULU[31]).unwrap());
    assert_eq!(read(&s, at).appearance_code(), [54, 0x40]);
    set_armor_linked(&mut s, at, true).unwrap();

    // A special look is left alone and changes nobody.
    let rifle = look("Rifle");
    assert!(!set_appearance_linked(&mut s, at, rifle).unwrap());
    assert!(!set_owner_linked(&mut s, at, 6).unwrap());
    assert_eq!(read(&s, at).appearance_code(), [101, 0x40]);

    // Aeon gear is never moved to a party member.
    let sword = look("Brotherhood");
    assert!(!set_appearance_linked(&mut s, 12, sword).unwrap());
    assert_eq!(read(&s, 12).owner(), 8);
}

#[test]
fn capacity_covers_the_filled_abilities() {
    let mut s = later();
    let ribbon = auto_ability("Ribbon");
    let empty = &tables::AUTO_ABILITIES[0];
    let at = (0..RECORDS).find(|&r| read(&s, r).filled_abilities() == 0).unwrap();
    for i in 0..AUTO_ABILITY_SLOTS {
        set_auto_ability(&mut s, at, i, empty).unwrap();
    }
    set_capacity(&mut s, at, 0).unwrap();
    assert_eq!(read(&s, at).capacity(), 0);
    // Adding an ability raises capacity to match.
    set_auto_ability(&mut s, at, 0, ribbon).unwrap();
    set_auto_ability(&mut s, at, 1, ribbon).unwrap();
    assert_eq!(read(&s, at).capacity(), 2);
    // Capacity can't go below the filled count, but can go above it.
    set_capacity(&mut s, at, 1).unwrap();
    assert_eq!(read(&s, at).capacity(), 2);
    set_capacity(&mut s, at, 4).unwrap();
    assert_eq!(read(&s, at).capacity(), 4);
    // Clearing an ability leaves the slot empty; capacity stays.
    set_auto_ability(&mut s, at, 1, empty).unwrap();
    assert_eq!(read(&s, at).capacity(), 4);
}

fn with_abilities(s: &mut Save, record: usize, names: [&str; AUTO_ABILITY_SLOTS]) -> Record {
    for (i, name) in names.into_iter().enumerate() {
        set_auto_ability(s, record, i, auto_ability(name)).unwrap();
    }
    read(s, record)
}

#[test]
fn repeated_abilities_are_found_and_emptied() {
    let mut s = later();
    let r = with_abilities(&mut s, 5, ["Sensor", "Piercing", "Sensor", "Sensor"]);
    assert_eq!([0, 1, 2, 3].map(|i| r.ability_repeated(i)), [false, false, true, true]);
    let code = |name| <[u8; 2]>::try_from(&auto_ability(name).memory_bytes()[..]).unwrap();
    assert!(r.ability_elsewhere(1, code("Sensor")) && !r.ability_elsewhere(1, code("Piercing")) && r.ability_elsewhere(0, code("Piercing")));
    let before = s.clone();
    empty_repeated_abilities(&mut s, 5).unwrap();
    let r = read(&s, 5);
    assert_eq!([0, 1, 2, 3].map(|i| r.auto_ability_code(i)), ["Sensor", "Piercing", "Empty", "Empty"].map(code));
    assert_eq!(r.capacity(), 4);
    let slots = record_offset(5) + AUTO_ABILITY + 4..record_offset(5) + RECORD_LEN;
    assert!(changed(&before, &s).iter().all(|i| slots.contains(i)));

    // "Empty" and "Nothing" can repeat.
    for name in ["Empty", "Nothing"] {
        let r = with_abilities(&mut s, 5, [name; 4]);
        assert!((0..AUTO_ABILITY_SLOTS).all(|i| !r.ability_repeated(i) && !r.ability_elsewhere(i, code(name))), "{name}");
    }
}

#[test]
fn two_strengths_of_a_bonus_are_not_a_repeat() {
    let mut s = later();
    let r = with_abilities(&mut s, 5, ["Magic Def +5%", "Magic +3%", "Magic Def +10%", "Magic Def +5%"]);
    assert_eq!((0..AUTO_ABILITY_SLOTS).filter(|&i| r.ability_repeated(i)).collect::<Vec<_>>(), [3]);
    let r = with_abilities(&mut s, 5, ["Strength +3%", "Magic +3%", "Double AP", "Triple AP"]);
    assert!((0..AUTO_ABILITY_SLOTS).all(|i| !r.ability_repeated(i)));
}

#[test]
fn endless_road_is_an_armor_name() {
    let mut s = later();
    let at = (0..RECORDS).find(|&r| {
        let r = read(&s, r);
        r.occupied() && r.is_party() && r.is_armor() && r.equipped_on() == NOBODY
    }).unwrap();
    let before = read(&s, at);
    assert!(!set_name_linked(&mut s, at, &before.name_table().unwrap()[74]).unwrap(), "only the name changes");
    let r = read(&s, at);
    assert!(r.is_armor());
    assert_eq!((r.raw[NAME], r.appearance_code()), (74, before.appearance_code()));
}

#[test]
fn list_matches_the_java_order() {
    let l = list();
    assert_eq!(l.len(), 200);
    assert_eq!((l[11].record, l[12].record, l[177].record), (11, 34, 199));
    assert_eq!(l[178].label, "Seymour Weapon");
    assert_eq!(l[178].record, 26);
    assert_eq!(l[180].record, 12); // Valefor Weapon at 264
    let mut recs: Vec<usize> = l.iter().map(|e| e.record).collect();
    recs.sort();
    assert_eq!(recs, (0..200).collect::<Vec<_>>(), "every record appears exactly once");
}

#[test]
fn real_save_records_decode() {
    let s = later();
    let r0 = read(&s, 0);
    assert!(r0.occupied());
    assert_eq!((r0.owner(), r0.is_armor(), r0.equipped_on()), (4, true, 0xFF));
    assert_eq!(r0.name(), tables::EQUIPMENT_WAKKA[0x9c].name);

    // Fixed aeon records name themselves after the owner.
    let valefor = read(&s, 12);
    assert_eq!(valefor.name(), "Valefor Weapon");
    assert_eq!(read(&s, 13).name(), "Valefor Armor");
    assert_eq!(read(&s, 26).name(), "Seymour Weapon");
}

#[test]
fn edits_touch_only_their_bytes() {
    let mut s = later();
    let before = s.clone();
    let ribbon = auto_ability("Ribbon");
    set_auto_ability(&mut s, 5, 3, ribbon).unwrap();
    set_attack_power(&mut s, 5, 99).unwrap();
    let o = record_offset(5);
    assert!(changed(&before, &s).iter().all(|i| [o + ATTACK_POWER, o + CAPACITY, o + 20, o + 21].contains(i)));
    let r = read(&s, 5);
    assert_eq!(r.auto_ability_code(3), [0x80, 0x80]);
    assert_eq!(r.raw[ATTACK_POWER], 99);
}

#[test]
fn paste_follows_the_java_rules() {
    let mut s = later();
    // Paste an unequipped record onto a free one: everything but +3, +7 comes across.
    let a = read(&s, 3);
    paste(&mut s, 40, &a).unwrap();
    let b = read(&s, 40);
    for i in (0..22).filter(|i| ![3, 7].contains(i)) {
        assert_eq!(b.raw[i], a.raw[i], "byte +{i}");
    }
    // Paste onto an equipped record (record 4 is equipped on Yuna): keeps +3, owner, type, wearer.
    let before = read(&s, 4);
    paste(&mut s, 4, &a).unwrap();
    let after = read(&s, 4);
    assert_eq!(after.raw[3], before.raw[3]);
    assert_eq!(after.raw[7], before.raw[7]);
    assert_eq!((after.owner(), after.raw[KIND], after.equipped_on()), (before.owner(), before.raw[KIND], before.equipped_on()));
    assert_eq!(after.raw[ATTACK_POWER], a.raw[ATTACK_POWER]);
    assert!(after.occupied());
    assert!(paste(&mut s, 200, &a).is_err());
    assert!(!can_toggle_occupied(&before));
}

#[test]
fn look_fit_groups() {
    assert_eq!(look_fit(0, false, look("Longsword Blue")), LookFit::Own);
    assert_eq!(look_fit(0, false, look("Caladbolg")), LookFit::Own);
    assert_eq!(look_fit(0, false, look("Buster Sword")), LookFit::Risky);
    assert_eq!(look_fit(0, false, look("Samurai Sword")), LookFit::Risky);
    assert_eq!(look_fit(0, true, look("Longsword Blue")), LookFit::OtherParty);
    assert_eq!(look_fit(0, false, look("Doll Moogle")), LookFit::OtherParty);
    assert_eq!(look_fit(0, false, look("Knight Sword")), LookFit::Risky);
    assert_eq!(look_fit(0, false, look("Rifle")), LookFit::Risky);
    assert_eq!(look_fit(0, false, look("Nothing")), LookFit::NoLook);
}
