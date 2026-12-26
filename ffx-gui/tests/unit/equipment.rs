//! Tests of `ffx-gui/src/equipment.rs`.

use super::*;
use crate::tests::app::Test;
use crate::tests::fixtures::later;
use crate::Tab;
use eframe::egui::vec2;

/// The Actions menu adds one item as one undo step, and the combat values stay locked without the override.
#[test]
fn the_equipment_menu_adds_an_item() {
    let mut t = Test::new();
    let gear = |t: &Test| (0..eq::RECORDS).map(|i| Record::read(t.app.opened(), i).unwrap()).filter(|r| r.occupied()).map(|r| r.name()).collect::<Vec<_>>();
    t.click("Equipment");
    let before = gear(&t);
    t.click("Actions ⏷");
    t.click("Celestial Weapons");
    // Resting on an entry shows the whole item.
    let at = t.at("Nirvana+").center();
    let hover = t.pointing_at(at);
    for want in ["Nirvana, Yuna's weapon", "Damage Formula: Celestial High MP", "Attack Power: 16", "Critical Hit: +3%", "Appearance: Nirvana", "4. One MP Cost"] {
        assert!(hover.contains(want), "{want}: {hover}");
    }
    t.click("Nirvana+");
    let after = gear(&t);
    assert_eq!(after.len(), before.len() + 1);
    assert!(after.contains(&"Nirvana".to_string()) && t.app.unsaved());
    assert_eq!(t.app.status, "Added Nirvana for Yuna");
    // Now she has one, so both versions are grayed out.
    t.click("Actions ⏷");
    t.click("Celestial Weapons");
    assert!(!t.has("Nirvana+") && t.has("Caladbolg+"));
    t.undo();
    assert_eq!(gear(&t), before);
    assert!(!t.app.unsaved());
    // Removing asks first. The menu is still open.
    t.click("Remove Unequipped");
    assert_eq!(gear(&t), before);
    t.click("Remove Unequipped");
    assert!(gear(&t).len() < before.len() && t.app.status.starts_with("Removed "), "{}", t.app.status);
}

/// An ability picker offers its own ability but not those of the item's other slots.
#[test]
fn an_item_is_not_offered_an_ability_it_has() {
    let mut save = later();
    // The first item in the list is armor.
    let entry = |name: &str| tables::find_name(tables::AUTO_ABILITIES, name).unwrap();
    for (slot, name) in ["Auto-Haste", "Empty", "Auto-Med", "Auto-Phoenix"].into_iter().enumerate() {
        eq::set_auto_ability(&mut save, 0, slot, entry(name)).unwrap();
    }
    save.finalize(true);
    let mut t = Test::with(save.bytes());
    t.app.tab = Tab::Equipment;
    for all in [false, true] {
        let check = t.at("Show all abilities");
        if all {
            t.tap(check.center());
        }
        // The picker of the fourth slot is right above the checkbox.
        t.tap(check.right_top() - vec2(10.0, 18.0));
        for (name, want) in [("Empty", true), ("Auto-Phoenix", true), ("Auto-Potion", true), ("Auto-Haste", false), ("Auto-Med", false), ("Alchemy", all), ("Nothing", false)] {
            assert_eq!(t.has(name), want, "{name}, all: {all}");
        }
        t.click("Auto-Potion");
        assert_eq!(Record::read(t.app.opened(), 0).unwrap().auto_ability_code(3), entry("Auto-Potion").memory_bytes()[..]);
        // Back, for the next round.
        t.app.change(|s| eq::set_auto_ability(s, 0, 3, entry("Auto-Phoenix")));
    }
}
