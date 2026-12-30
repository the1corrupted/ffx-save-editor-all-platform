//! Tests of `ffx-core/src/edit.rs`.

use super::*;
use crate::tests::fixtures::{changed, early, fill_inventory, item, later, stat};
use crate::flags::{CHARACTER_ABILITIES, OVERDRIVE_MODE_COUNTERS};

#[test]
fn only_overdrive_modes_a_character_can_use_are_listed() {
    for s in [early(), later()] {
        for (ch, who) in CHARACTERS.iter().enumerate() {
            // The game stores 65535 for exactly the modes the character can't learn.
            for (f, c) in OVERDRIVE_MODE_FLAGS.iter().zip(OVERDRIVE_MODE_COUNTERS) {
                let id = overdrive_mode_id(f);
                let count = s.uint(char_offset(c.offset, ch), c.size).unwrap();
                assert_eq!(can_use_overdrive_mode(ch, id), count != 65535, "{who} {}", f.label);
            }
            assert!(can_use_overdrive_mode(ch, overdrive_mode(&s, ch).unwrap()));
            let expected: Vec<usize> = if ch < FIRST_AEON { (0..17).collect() } else { vec![] };
            assert_eq!(listed_overdrive_modes(&s, ch), expected, "{who}");
        }
    }
    // A mode that shouldn't be on still shows.
    let mut s = later();
    set_character_flag(&mut s, &OVERDRIVE_MODE_FLAGS[17], 0, true).unwrap();
    set_character_flag(&mut s, &OVERDRIVE_MODE_FLAGS[3], 8, true).unwrap();
    assert_eq!(listed_overdrive_modes(&s, 0), (0..18).collect::<Vec<_>>());
    assert_eq!(listed_overdrive_modes(&s, 8), [3]);
}

#[test]
fn empty_slots_never_keep_a_quantity() {
    let mut s = later();
    let nothing = tables::ITEMS.iter().find(|e| e.memory_bytes() == EMPTY_SLOT).unwrap();
    let empty = inventory(&s).unwrap().iter().position(|x| x.is_empty()).unwrap();
    // Typing a quantity into an empty slot is refused.
    assert_eq!(set_slot_quantity(&mut s, empty, 40).unwrap(), 0);
    assert_eq!(inventory_slot(&s, empty).unwrap().quantity, 0);
    // Emptying an occupied slot clears its quantity too.
    assert!(inventory_slot(&s, 0).unwrap().quantity > 0);
    set_slot_item(&mut s, 0, nothing).unwrap();
    assert_eq!(inventory_slot(&s, 0).unwrap(), InventorySlot { index: 0xFF, kind: 0, quantity: 0 });
    // A stray quantity already in the bytes is cleared before a write.
    s.bytes_mut()[ITEM_QUANTITIES_OFFSET + empty] = 7;
    assert_eq!(clear_empty_slot_quantities(&mut s).unwrap(), vec![empty]);
    assert_eq!(inventory_slot(&s, empty).unwrap().quantity, 0);
    assert!(clear_empty_slot_quantities(&mut s).unwrap().is_empty());
}

#[test]
fn add_item_stacks_or_takes_the_first_empty_slot() {
    let mut s = later();
    // Potion is already in slot 1 of this save with 97.
    assert_eq!(add_item(&mut s, item("Potion"), 5).unwrap(), 0);
    assert_eq!(inventory_slot(&s, 0).unwrap().quantity, 99);
    let first_empty = inventory(&s).unwrap().iter().position(|x| x.is_empty()).unwrap();
    let before = s.clone();
    let slot = add_item(&mut s, item("Megalixir"), 3).unwrap();
    assert_eq!(slot, first_empty);
    let got = inventory_slot(&s, slot).unwrap();
    assert_eq!((got.name(), got.quantity), ("Megalixir".to_string(), 3));
    let own = [ITEM_CODES_OFFSET + 2 * slot, ITEM_CODES_OFFSET + 2 * slot + 1, ITEM_QUANTITIES_OFFSET + slot];
    assert!(changed(&before, &s).iter().all(|i| own.contains(i)));
}

#[test]
fn sorting_moves_whole_lines() {
    let mut s = later();
    // A gap, a battle move, and a second line of an item.
    empty_slot(&mut s, 2).unwrap();
    s.set(ITEM_CODES_OFFSET + 2 * 20, &[148, 48]).unwrap();
    s.set(ITEM_QUANTITIES_OFFSET + 20, &[4]).unwrap();
    s.set(ITEM_CODES_OFFSET + 2 * 21, &[0, 0x20]).unwrap();
    s.set(ITEM_QUANTITIES_OFFSET + 21, &[5]).unwrap();
    let before = s.clone();
    let lines = |s: &Save| {
        let mut all: Vec<_> = inventory(s).unwrap().iter().map(|l| (l.index, l.kind, l.quantity)).collect();
        all.sort_unstable();
        all
    };
    for descending in [false, true] {
        assert!(!is_sorted_by_type(&s, descending));
        sort_by_type(&mut s, descending).unwrap();
        assert!(is_sorted_by_type(&s, descending));
        assert_eq!(lines(&s), lines(&before), "nothing lost, and each with its quantity");
        let slots = inventory(&s).unwrap();
        let used = slots.iter().take_while(|l| !l.is_empty()).count();
        assert!(slots[used..].iter().all(|l| l.is_empty()));
        assert_eq!((slots[used - 1].index, slots[used - 1].kind), (148, 48), "after the items");
        let mut places: Vec<_> = slots[..used - 1].iter().map(|l| item_groups::place([l.index, l.kind]).unwrap()).collect();
        if descending {
            places.reverse();
        }
        assert!(places.is_sorted());
        let inside = ITEM_CODES_OFFSET..ITEM_QUANTITIES_OFFSET + INVENTORY_SLOTS;
        assert!(changed(&before, &s).iter().all(|i| inside.contains(i)));
    }
}

#[test]
fn clearing_the_inventory_leaves_the_rest() {
    let mut s = later();
    let before = s.clone();
    clear_inventory(&mut s).unwrap();
    assert!(inventory(&s).unwrap().iter().all(|slot| slot.is_empty() && slot.quantity == 0));
    let inside = ITEM_CODES_OFFSET..ITEM_QUANTITIES_OFFSET + INVENTORY_SLOTS;
    assert!(changed(&before, &s).iter().all(|i| inside.contains(i)));
}

#[test]
fn add_item_refuses_a_full_inventory() {
    let mut s = later();
    fill_inventory(&mut s, &["Elixir"]);
    assert!(add_item(&mut s, item("Elixir"), 1).is_err());
    // An item already there still stacks.
    assert_eq!(add_item(&mut s, item("Potion"), 1).unwrap(), 0);
}

#[test]
fn an_item_cannot_be_put_on_a_second_line() {
    let mut s = later();
    let empty = inventory(&s).unwrap().iter().position(|x| x.is_empty()).unwrap();
    let before = s.bytes().to_vec();
    // Potion is in slot 1.
    assert_eq!(set_slot_item(&mut s, empty, item("Potion")).unwrap_err(), "Potion is already in slot 1");
    assert!(set_slot_item(&mut s, 1, item("Potion")).is_err());
    assert!(s.bytes() == before);
    // Picking what the slot already holds changes nothing, and any number of slots can be empty.
    set_slot_item(&mut s, 0, item("Potion")).unwrap();
    assert!(s.bytes() == before);
    let nothing = tables::find_memory(tables::ITEMS, &EMPTY_SLOT).unwrap();
    set_slot_item(&mut s, 0, nothing).unwrap();
    set_slot_item(&mut s, 1, nothing).unwrap();
    // Once it is gone from its slot, it can go anywhere.
    set_slot_item(&mut s, empty, item("Potion")).unwrap();
    assert!(duplicate_slots(&s).unwrap().is_empty());
}

#[test]
fn duplicate_lines_are_found_and_combined() {
    for mut s in [early(), later()] {
        assert!(duplicate_slots(&s).unwrap().is_empty());
        let at = inventory(&s).unwrap().iter().position(|x| !x.is_empty()).unwrap();
        let first = inventory_slot(&s, at).unwrap();
        let empty: Vec<usize> = (at..INVENTORY_SLOTS).filter(|&i| inventory_slot(&s, i).unwrap().is_empty()).collect();
        let (a, b) = (empty[0], empty[2]);
        for i in [a, b] {
            s.set(ITEM_CODES_OFFSET + 2 * i, &[first.index, first.kind]).unwrap();
        }
        for (i, q) in [(at, 10), (a, 20), (b, 5)] {
            set_slot_quantity(&mut s, i, q).unwrap();
        }
        assert_eq!(duplicate_slots(&s).unwrap(), vec![vec![at, a, b]]);
        let mut capped = s.clone();
        combine_duplicates(&mut s).unwrap();
        assert!(duplicate_slots(&s).unwrap().is_empty());
        assert_eq!(inventory_slot(&s, at).unwrap(), InventorySlot { quantity: 35, ..first });
        for i in [a, b] {
            assert_eq!(inventory_slot(&s, i).unwrap(), InventorySlot { index: 0xFF, kind: 0, quantity: 0 });
        }
        set_slot_quantity(&mut capped, a, 99).unwrap();
        combine_duplicates(&mut capped).unwrap();
        assert_eq!(inventory_slot(&capped, at).unwrap().quantity, 99);
    }
}

#[test]
fn writes_clamp_to_the_limit_and_round_trip() {
    let mut s = early();
    let hp = stat("Base HP");
    assert_eq!(write_stat(&mut s, hp, 0, 1_000_000).unwrap(), 99999);
    assert_eq!(read_stat(&s, hp, 0).unwrap(), 99999);
    // neighbours untouched
    assert_eq!(read_stat(&s, hp, 1).unwrap(), 475);
    assert_eq!(read_stat(&s, stat("Base MP"), 0).unwrap(), 12);
}

#[test]
fn the_overdrive_gauge_stops_at_its_maximum() {
    for mut s in [early(), later()] {
        for (ch, who) in CHARACTERS.iter().enumerate() {
            let full = overdrive_gauge_max(ch);
            assert_eq!(read_stat(&s, &OVERDRIVE_GAUGE_MAX, ch), Ok(full), "{who}");
            assert!(read_stat(&s, &OVERDRIVE_GAUGE, ch).unwrap() <= full);
            assert_eq!(write_stat(&mut s, &OVERDRIVE_GAUGE, ch, 255), Ok(full));
        }
    }
}

/// The gauge goes up to the maximum beside it, which is never 0. A lower maximum leaves the gauge as it is.
#[test]
fn the_gauge_maximum_can_be_edited() {
    let mut s = early();
    assert_eq!(write_gauge_max(&mut s, 0, 0), Ok(1));
    for (ch, max) in [(0, 50), (1, 200), (FIRST_AEON, 100)] {
        assert_eq!(write_gauge_max(&mut s, ch, max), Ok(max));
        assert_eq!(write_stat(&mut s, &OVERDRIVE_GAUGE, ch, 255), Ok(max));
    }
    write_gauge_max(&mut s, 1, 1).unwrap();
    assert_eq!(read_stat(&s, &OVERDRIVE_GAUGE, 1), Ok(200));
    let fixed: Vec<_> = fix_gauges(&mut s).unwrap().iter().map(|w| (w.ch, w.fixed)).collect();
    assert_eq!(fixed, [(0, (50, 100)), (1, (100, 100)), (FIRST_AEON, (20, 20))]);
}

#[test]
fn wrong_gauges_are_found_and_fixed() {
    for clean in [early(), later()] {
        assert_eq!(wrong_gauges(&clean), []);
        let (mut s, mut want) = (clean.clone(), clean.clone());
        // Over the maximum, a wrong maximum alone, and both on an aeon.
        for (ch, stored, fixed) in [(0, [255, 100], [100, 100]), (4, [30, 255], [30, 100]), (8, [90, 100], [20, 20])] {
            s.set(char_offset(OVERDRIVE_GAUGE.offset, ch), &stored).unwrap();
            want.set(char_offset(OVERDRIVE_GAUGE.offset, ch), &fixed).unwrap();
        }
        let found = wrong_gauges(&s);
        assert_eq!(found.iter().map(|w| w.ch).collect::<Vec<_>>(), [0, 4, 8]);
        assert_eq!(found.iter().map(WrongGauge::is_over).collect::<Vec<_>>(), [true, false, false]);
        assert!(!found.iter().any(WrongGauge::is_short));
        assert_eq!(fix_gauges(&mut s).unwrap(), found);
        assert!(s.bytes() == want.bytes() && wrong_gauges(&s).is_empty());
    }
}

/// Tidus at 50 / 50 couldn't pay for Slice & Dice in the game. An aeon's overdrive costs 20.
#[test]
fn a_maximum_below_the_cost_is_short() {
    let mut s = early();
    for (ch, max, short) in [(0, 50, true), (0, 99, true), (0, 200, false), (FIRST_AEON, 19, true), (FIRST_AEON, 50, false)] {
        s.set(char_offset(OVERDRIVE_GAUGE.offset, ch), &[10, max]).unwrap();
        let found = wrong_gauges(&s);
        assert_eq!(found.iter().map(|w| (w.ch, w.is_short(), w.is_over())).collect::<Vec<_>>(), [(ch, short, false)], "{max}");
        fix_gauges(&mut s).unwrap();
    }
}

#[test]
fn the_stat_groups_hold_every_stat() {
    assert_eq!(STAT_GROUPS.concat(), CHARACTER_STATS);
    assert_eq!(STAT_GROUPS.map(|g| g[0].label), ["Current HP", "Base HP", "Strength", "Sphere Level"]);
    assert_eq!(BASE_STATS.last().unwrap().label, "Accuracy");
}

#[test]
fn abilities_decode_like_the_game() {
    let s = early();
    let known = |ch: usize| -> Vec<&str> {
        CHARACTER_ABILITIES.iter().filter(|f| character_flag(&s, f, ch).unwrap()).map(|f| f.label).collect()
    };
    assert_eq!(known(0), ["Attack", "Item", "Weapon", "Armor", "Escape"]);
    assert!(known(1).contains(&"Cure") && known(1).contains(&"Esuna"));
    for spell in ["Fire", "Thunder", "Water", "Blizzard"] {
        assert!(known(5).contains(&spell), "Lulu should know {spell}");
    }
    assert!(character_flag(&later(), CHARACTER_ABILITIES.iter().find(|f| f.label == "Haste").unwrap(), 0).unwrap());
}

#[test]
fn flag_toggle_changes_exactly_one_bit() {
    let mut s = early();
    let before = s.clone();
    let f = CHARACTER_ABILITIES.iter().find(|f| f.label == "Ultima").unwrap();
    set_character_flag(&mut s, f, 2, true).unwrap();
    assert_eq!(changed(&before, &s).len(), 1);
    assert!(character_flag(&s, f, 2).unwrap());
    set_character_flag(&mut s, f, 2, false).unwrap();
    assert_eq!(s.bytes(), before.bytes());
}

#[test]
fn only_a_gap_in_the_first_three_party_slots_counts() {
    let mut s = early();
    // The orders of real saves, and then some no save has.
    for (order, gap) in [("X", None), ("XX", None), ("XXX.XX", None), ("XXXX..XX", None), ("XXXXXX.X", None), ("", None), (".X", Some(0)), ("X.X", Some(1)), ("XX..X", Some(2))] {
        let ids: Vec<u8> = order.bytes().zip(0..).map(|(c, id)| if c == b'X' { id } else { NOBODY }).collect();
        set_order(&mut s, &ids);
        assert_eq!(party_gap(&s), gap, "{order}");
    }
}

/// These in the party, and nobody in the other slots.
fn set_order(s: &mut Save, order: &[u8]) {
    for slot in 0..CHARACTER_COUNT {
        s.set(PARTY_ORDER_OFFSET + slot, &[*order.get(slot).unwrap_or(&NOBODY)]).unwrap();
    }
}

#[test]
fn the_party_order_shows_one_empty_slot_at_the_end() {
    const NO: u8 = NOBODY;
    let mut s = early();
    // The third has an empty slot in between, as in some real saves. With all eight in, there is nobody to add.
    for (order, slots) in [(&[][..], 1), (&[0], 2), (&[0, 1, 2, NO, 4], 6), (&[0, 1, 2, 3, 4, 5, 6], 8), (&[0, 1, 2, 3, 4, 5, 6, 7], 8), (&[0, 1, 2, 3, 4, 5, 7, NO, 6], 9), (&[8; 18], 18)] {
        set_order(&mut s, order);
        assert_eq!(party_slots_shown(&s), slots, "{order:?}");
    }
}

#[test]
fn a_party_slot_swaps_with_the_rest_of_a_party_of_three_or_more() {
    const NO: u8 = NOBODY;
    let mut s = early();
    for (order, slot, want) in [(&[0, 1][..], 0, &[][..]), (&[0, 1, 2], 1, &[0, 2]), (&[0, 1, 2, NO, 7, 8], 4, &[0, 1, 2, 8]), (&[0, 1, 2, NO, 4], 3, &[]), (&[0, 1, 2], 3, &[])] {
        set_order(&mut s, order);
        assert_eq!(party_swaps(&s, slot), want, "{order:?}, slot {slot}");
    }
}

#[test]
fn party_and_activation_decode() {
    let s = early();
    let party: Vec<&str> = (0..5)
        .map(|i| tables::find_id(tables::PARTY_MEMBERS, party_member(&s, i).unwrap()).unwrap().name)
        .collect();
    assert_eq!(party, ["Lulu", "Tidus", "Wakka", "Yuna", "Kimahri"]);
    assert_eq!(party_member(&s, 5).unwrap(), 0xFF);
    let act = tables::find_id(tables::ACTIVATION, activation(&s, 0).unwrap()).unwrap();
    assert_eq!(act.name, "Enabled");
    let act = tables::find_id(tables::ACTIVATION, activation(&s, 2).unwrap()).unwrap();
    assert_eq!(act.name, "Inactivated");
}

#[test]
fn inventory_names_and_quantities_decode() {
    let s = early();
    let inv = inventory(&s).unwrap();
    assert_eq!(inv.len(), 112);
    let named: Vec<(String, u8)> = inv.iter().filter(|x| !x.is_empty()).map(|x| (x.name(), x.quantity)).collect();
    assert!(named.contains(&("Phoenix Down".to_string(), 4)));
    assert!(named.contains(&("Mana Sphere".to_string(), 15)));
    assert!(named.contains(&("Power Sphere".to_string(), 14)));
    assert!(inv.iter().all(|x| x.is_empty() || x.entry().is_some()), "every held item should be in the table");
}

#[test]
fn inventory_editing_round_trips() {
    let mut s = early();
    let elixir = item("Elixir");
    set_slot_item(&mut s, 0, elixir).unwrap();
    assert_eq!(set_slot_quantity(&mut s, 0, 250).unwrap(), 99);
    let slot = inventory_slot(&s, 0).unwrap();
    assert_eq!((slot.name().as_str(), slot.quantity), ("Elixir", 99));
    assert!(inventory_slot(&s, 112).is_err());
    assert!(set_slot_item(&mut s, 0, &tables::ACTIVATION[0]).is_err());
}

#[test]
fn max_owned_quantities_skips_empty_slots() {
    let mut s = early();
    max_owned_quantities(&mut s).unwrap();
    let slots = inventory(&s).unwrap();
    assert!(slots.iter().any(|x| x.is_empty()) && slots.iter().any(|x| !x.is_empty()));
    assert!(slots.iter().all(|x| x.quantity == if x.is_empty() { 0 } else { 99 }));
}

#[test]
fn yojimbo_and_the_sisters_have_fixed_abilities() {
    let fixed: Vec<_> = (0..CHARACTER_COUNT).filter(|&ch| has_fixed_abilities(ch)).map(|ch| CHARACTERS[ch]).collect();
    assert_eq!(fixed, ["Yojimbo", "Cindy", "Sandy", "Mindy"]);
}

/// What the editor hides for an aeon is 0 for all of them in the game's own saves, and the poison damage is 25 for everyone.
#[test]
fn stats_that_are_not_useful_never_change() {
    for s in [early(), later()] {
        for ch in 0..CHARACTER_COUNT {
            for stat in CHARACTER_STATS.iter().filter(|stat| !is_useful_stat(ch, stat)) {
                let want = if *stat == POISON_DAMAGE { 25 } else { 0 };
                assert_eq!(read_stat(&s, stat, ch), Ok(want), "{} of {ch}", stat.label);
            }
        }
    }
    let hidden = |ch| CHARACTER_STATS.iter().filter(|s| !is_useful_stat(ch, s)).count();
    assert_eq!([0, SEYMOUR, FIRST_AEON, CHARACTER_COUNT - 1].map(hidden), [1, 1, 6, 6]);
}
