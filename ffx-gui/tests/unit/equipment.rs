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

/// The Equipment tab with this record selected.
fn selected(save: &Save, record: usize) -> Test {
    let mut save = save.clone();
    save.finalize(true);
    let mut t = Test::with(save.bytes());
    t.app.tab = Tab::Equipment;
    t.app.equip.select(record);
    t
}

/// What Tidus wears.
fn worn(save: &Save, armor: bool) -> usize {
    save.u8(eq::worn_offset(0, armor)).unwrap() as usize
}

/// The question mark is only beside a chosen ability, and what it says only shows on hover.
#[test]
fn an_ability_explains_itself_on_hover() {
    let mut save = later();
    let armor = worn(&save, true);
    for (slot, name) in ["Auto-Haste", "Empty", "Auto-Med", "Empty"].into_iter().enumerate() {
        eq::set_auto_ability(&mut save, armor, slot, tables::find_name(tables::AUTO_ABILITIES, name).unwrap()).unwrap();
    }
    let mut t = selected(&save, armor);
    let marks = t.places("?");
    let lines: Vec<_> = (1..=4).map(|i| t.places(&format!("Ability {i}"))[0].center().y).collect();
    let marked: Vec<_> = lines.iter().map(|&y| marks.iter().filter(|m| m.y_range().contains(y)).count()).collect();
    assert_eq!(marked, [1, 0, 1, 0]);
    let texts = ["Automatically casts Haste on user.", "Automatically use items to cure status ailments."];
    assert!(!t.texts().iter().any(|shown| texts.iter().any(|text| shown.contains(text))), "not without pointing at it");
    for (line, text) in [(0, texts[0]), (2, texts[1])] {
        let at = marks.iter().find(|m| m.y_range().contains(lines[line])).unwrap().center();
        let hover = t.pointing_at(at);
        assert!(texts.iter().all(|other| hover.contains(other) == (*other == text)), "{hover}");
    }
}

/// Delete empties the selected slot in one undo step, and stays on it.
#[test]
fn delete_empties_the_slot() {
    let save = later();
    let armor = worn(&save, true);
    let mut t = selected(&save, armor);
    let start = t.app.opened().clone();
    let name = label(&Record::read(&start, armor).unwrap());
    t.click("Delete");
    assert!(!Record::read(t.app.opened(), armor).unwrap().occupied());
    assert_eq!(t.app.opened().u8(eq::worn_offset(0, true)), Ok(NOBODY), "he took it off");
    assert_eq!(t.app.status, format!("Deleted {name}"));
    // An empty slot has nothing to delete, and gets no warnings about its zeros.
    assert!(!t.has("Delete"));
    assert!(t.places("?").is_empty() && t.texts().contains(&"0 used, 0 empty".to_string()));
    t.undo();
    assert!(t.app.opened().bytes() == start.bytes() && t.has("Delete"));
}

/// The gray button says why, and a weapon there is only one of says so before it is deleted.
#[test]
fn delete_says_why_it_cant() {
    let mut save = later();
    let weapon = worn(&save, false);
    let nirvana = shortcuts::celestials().unwrap()[1].add(&mut save).unwrap();
    let fixed = eq::list().iter().find(|e| e.fixed && Record::read(&save, e.record).unwrap().occupied()).unwrap().record;
    for (record, can, want) in [(weapon, false, "Tidus needs a weapon"), (fixed, false, "can't be deleted"), (nirvana, true, "The game gives this weapon only once.")] {
        let mut t = selected(&save, record);
        assert_eq!(t.has("Delete"), can, "{want}");
        let at = t.places("Delete")[0].center();
        let hover = t.pointing_at(at);
        assert!(hover.contains(want), "{want}: {hover}");
        let before = t.app.opened().clone();
        t.tap(at);
        assert_eq!(t.app.opened().bytes() == before.bytes(), !can, "{want}");
    }
}

/// Someone always needs a weapon, so a worn one isn't offered Nobody. Armor and spare weapons are.
#[test]
fn a_worn_weapon_is_not_offered_nobody() {
    let save = later();
    let (weapon, armor) = (worn(&save, false), worn(&save, true));
    let spare = (0..eq::RECORDS).find(|&i| {
        let r = Record::read(&save, i).unwrap();
        r.occupied() && r.is_party() && !r.is_armor() && r.equipped_on() == NOBODY
    });
    for (record, want) in [(weapon, false), (armor, true), (spare.unwrap(), true)] {
        let mut t = selected(&save, record);
        let list = t.beside("Equipped On");
        t.tap(list);
        assert_eq!(t.has("Nobody"), want, "record {record}");
        if record == armor {
            t.click("Nobody");
            assert_eq!(Record::read(t.app.opened(), armor).unwrap().equipped_on(), NOBODY);
            assert_eq!(t.app.opened().u8(eq::worn_offset(0, true)), Ok(NOBODY));
        }
        if record == weapon {
            t.tap(list);
            assert!(t.pointing_at(list).contains("Tidus needs a weapon"));
        }
    }
}
