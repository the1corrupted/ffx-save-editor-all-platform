//! Tests of `ffx-core/src/bundles.rs`.

use super::*;
use crate::edit::{inventory, lines_of};
use crate::tests::fixtures::{early, fill_inventory, later};
use crate::tables::{find_name, ITEMS};

#[test]
fn the_sphere_bundle_has_every_sphere() {
    let spheres = ITEMS.iter().map(|e| e.name).filter(|n| n.ends_with(" Sphere"));
    assert!(spheres.eq(BUNDLES[3].items.iter().map(|i| i.0)));
}

#[test]
fn only_the_other_items_are_in_no_bundle() {
    let mut left: Vec<&str> = ITEM_GROUPS.iter().flat_map(|g| g.items).copied().collect();
    for (name, _) in BUNDLES.iter().chain(&MISC).flat_map(|b| b.items) {
        let at = left.iter().position(|n| n == name);
        left.remove(at.unwrap_or_else(|| panic!("{name} is unknown or listed twice")));
    }
    let other = ITEM_GROUPS[5].items.iter().copied().filter(|&n| n != "Hypello Potion");
    assert!(other.eq(left));
}

#[test]
fn a_bundle_adds_to_what_is_there() {
    for bundle in BUNDLES.iter().chain(&MISC) {
        for before in [early(), later()] {
            let mut s = before.clone();
            add(&mut s, bundle.items).unwrap();
            add(&mut s, bundle.items).unwrap();
            for &(name, n) in bundle.items {
                let item = find_name(ITEMS, name).unwrap();
                assert_eq!(held(&s, name), (held(&before, name) + 2 * u32::from(n)).min(99), "{} {name}", bundle.name);
                assert_eq!(lines_of(&s, item).unwrap().len(), 1, "{name}");
            }
            for (a, b) in inventory(&before).unwrap().iter().zip(inventory(&s).unwrap()) {
                assert!(a.is_empty() || (a.index, a.kind) == (b.index, b.kind) && a.quantity <= b.quantity);
            }
            // Only the inventory changes.
            let inside = edit::ITEM_CODES_OFFSET..edit::ITEM_QUANTITIES_OFFSET + edit::INVENTORY_SLOTS;
            assert!((0..s.buf.len()).all(|i| inside.contains(&i) || s.buf[i] == before.buf[i]));
        }
    }
}

#[test]
fn without_room_for_all_of_it_nothing_is_added() {
    let bundle = &BUNDLES[1];
    let mut s = early();
    fill_inventory(&mut s, &["Soft", "Remedy"]);
    let clear = |s: &mut Save, slot| edit::empty_slot(s, slot).unwrap();
    clear(&mut s, 111);
    let before = s.clone();
    assert!(blocked(&s, bundle.items).is_some() && add(&mut s, bundle.items).is_err());
    assert!(s.buf == before.buf);
    // With a slot for each, both fit.
    clear(&mut s, 110);
    assert!(blocked(&s, bundle.items).is_none());
    add(&mut s, bundle.items).unwrap();
    assert_eq!((held(&s, "Soft"), held(&s, "Remedy"), free_slots(&s)), (10, 10, 0));
}

#[test]
fn a_bundle_says_when_there_is_nothing_to_add() {
    let mut s = early();
    crate::actions::get_99_of_every_item(&mut s).unwrap();
    let before = s.clone();
    assert!(BUNDLES.iter().chain(&MISC).all(|b| add(&mut s, b.items).is_err()));
    assert!(s.buf == before.buf);
}
