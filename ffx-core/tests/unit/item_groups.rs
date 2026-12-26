//! Tests of `ffx-core/src/item_groups.rs`.

use super::*;
use std::collections::HashSet;

#[test]
fn every_inventory_item_is_in_one_group() {
    let names: Vec<&str> = ITEM_GROUPS.iter().flat_map(|g| g.items).copied().collect();
    let real: HashSet<&str> = tables::ITEMS.iter().filter(|e| e.code[0] == ITEM_KIND).map(|e| e.name).collect();
    assert_eq!(names.len(), real.len(), "an item is missing or listed twice");
    assert_eq!(names.iter().copied().collect::<HashSet<_>>(), real);
    for e in tables::ITEMS {
        let named = place_of_entry(e).map(|(g, i)| ITEM_GROUPS[g].items[i]);
        assert_eq!(named, (e.code[0] == ITEM_KIND).then_some(e.name), "{:?}", e.code);
    }
}

#[test]
fn empty_and_unknown_codes_have_no_group() {
    for mem in [crate::edit::EMPTY_SLOT, [0, 0], [112, ITEM_KIND], [148, 48]] {
        assert_eq!(place(mem), None);
    }
}
