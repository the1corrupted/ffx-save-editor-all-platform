//! Tests of `ffx-core/src/supplies.rs`.

use super::*;
use crate::aeon::OwnStats;
use crate::chapter;
use crate::edit::BASE_STATS;
use crate::tests::fixtures::{early, fill_inventory, later};

fn item(name: &str) -> &'static tables::Entry {
    tables::find_name(tables::ITEMS, name).unwrap()
}

#[test]
fn every_item_exists() {
    ITEMS.iter().for_each(|name| assert_eq!(item(name).code.len(), 2, "{name}"));
}

#[test]
fn a_line_reads_back_the_same() {
    let s = Supplies::read(&later());
    assert_eq!((s.gil, s.battles), (999_982_003, 420));
    assert!(s.items.iter().any(|&n| n > 0));
    assert_eq!(Supplies::parse(&s.line()), Some(s));
    for bad in ["", "gil 1 battles 2 items 3", "gil x battles 2 items 0 0 0 0 0 0 0 0 0 0 0 0 0"] {
        assert_eq!(Supplies::parse(bad), None, "{bad}");
    }
}

/// Along the whole story, for a save short of everything and one that has plenty.
#[test]
fn brings_the_party_up_and_takes_nothing_away() {
    for c in chapter::all().iter().step_by(12) {
        let goal = &c.goal.supplies;
        for before in [early(), later()] {
            let had = Supplies::read(&before);
            let short = c.shortfall(&before);
            assert!(short.no_room.is_empty());
            let mut s = before.clone();
            short.give(&mut s).unwrap();
            let now = Supplies::read(&s);
            assert_eq!((now.gil, now.battles), (had.gil.max(goal.gil), had.battles.max(goal.battles)));
            for (i, name) in ITEMS.iter().enumerate() {
                assert_eq!(now.items[i], had.items[i].max(goal.items[i]), "{} {name}", c.number);
            }
            assert!(c.shortfall(&s).is_empty(), "a second time adds nothing");
            // Other items, and everything outside the inventory, gil, battles and the aeons' HP and MP, stay.
            for (a, b) in edit::inventory(&before).unwrap().iter().zip(edit::inventory(&s).unwrap()) {
                assert!(a.is_empty() || (a.index, a.kind) == (b.index, b.kind) && a.quantity <= b.quantity);
            }
            let inventory = edit::ITEM_CODES_OFFSET..edit::ITEM_QUANTITIES_OFFSET + edit::INVENTORY_SLOTS;
            for i in (0..s.buf.len()).filter(|&i| s.buf[i] != before.buf[i]) {
                let hp_mp = i >= edit::char_offset(22032, FIRST_AEON) && (24..40).contains(&((i - 22032) % 148));
                assert!(inventory.contains(&i) || (GIL..GIL + 4).contains(&i) || (BATTLES_FOUGHT..BATTLES_FOUGHT + 4).contains(&i) || hp_mp, "{i}");
            }
        }
    }
}

#[test]
fn more_battles_make_the_aeons_stronger() {
    use crate::edit::VALEFOR;
    let mut s = early();
    edit::set_activation(&mut s, VALEFOR, edit::ENABLED).unwrap();
    let before = OwnStats::read(&s);
    chapter::all()[104].shortfall(&s).give(&mut s).unwrap();
    let after = OwnStats::read(&s);
    for stat in BASE_STATS.iter().filter(|s| s.label != "Luck") {
        assert!(after.base(VALEFOR, stat) >= before.base(VALEFOR, stat), "{}", stat.label);
    }
    assert!(after.base(VALEFOR, &edit::STRENGTH) > before.base(VALEFOR, &edit::STRENGTH));
    let full = stat_caps::maximum(&s, VALEFOR).unwrap();
    assert!(full.0 > before.base(VALEFOR, &edit::BASE_HP).unwrap());
    let now = |offset| s.uint(edit::char_offset(offset, VALEFOR), 4).unwrap();
    assert_eq!((now(22056), now(22060)), full);
}

#[test]
fn missing_items_leave_gil_and_battles_alone() {
    let c = &chapter::all()[81];
    let mut s = early();
    (0..crate::sphere::PARTY).for_each(|ch| s.buf[edit::char_offset(edit::SPHERE_LEVEL.offset, ch)] = 0);
    s.buf[edit::char_offset(edit::SPHERE_LEVEL.offset, edit::TIDUS)] = 90;
    let had = Supplies::read(&s);
    let short = c.missing_items(&s);
    assert!(short.items_blocked(&s).is_none());
    short.give(&mut s).unwrap();
    let now = Supplies::read(&s);
    assert_eq!((now.gil, now.battles), (had.gil, had.battles));
    assert_eq!(s.u8(edit::char_offset(edit::SPHERE_LEVEL.offset, edit::TIDUS)), Ok(90), "no levels either");
    // For the 70 nodes that 90 levels reach. There were enough Mana Spheres.
    assert_eq!(["Power Sphere", "Mana Sphere", "Speed Sphere", "Ability Sphere", "Fortune Sphere"].map(|n| held(&s, n)), [32, 15, 19, 9, 0]);
    assert!(held(&s, "Lv. 1 Key Sphere") >= c.goal.keys[0] && c.goal.keys[0] > 0);
    assert!((0..ITEMS.len()).all(|i| now.items[i] == had.items[i].max(c.goal.supplies.items[i])));
    assert!(c.missing_items(&s).items_blocked(&s).is_some(), "nothing is missing any more");
    fill_inventory(&mut s, &ITEMS);
    assert!(c.missing_items(&s).items_blocked(&s).is_some(), "no slots");
}

#[test]
fn items_without_a_slot_are_reported() {
    let mut s = early();
    fill_inventory(&mut s, &ITEMS);
    assert_eq!(free_slots(&s), 0);
    edit::set_slot_item(&mut s, 3, item("Remedy")).unwrap();
    edit::set_slot_quantity(&mut s, 3, 2).unwrap();
    let goal = Supplies { gil: 5_000, battles: 60, items: [9; ITEMS.len()] };
    let short = Shortfall::new(&s, &goal);
    assert!(short.items.contains(&("Remedy", 7)));
    assert!(short.no_room.contains(&("Ether", 9)));
    short.give(&mut s).unwrap();
    assert_eq!((held(&s, "Remedy"), held(&s, "Ether"), Supplies::read(&s).gil), (9, 0, 5_000));
    // Out of date: the line filled up since.
    let before = s.clone();
    edit::set_slot_quantity(&mut s, 3, 99).unwrap();
    let full = s.clone();
    assert!(Shortfall { gil: 1, items: vec![("Remedy", 1)], ..Shortfall::default() }.give(&mut s).is_err());
    assert!(s.buf == full.buf && s.buf != before.buf, "all or nothing");
}
