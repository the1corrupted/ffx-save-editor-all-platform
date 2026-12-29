//! Tests of `ffx-core/src/ability_types.rs`.

use super::*;
use crate::tables::{self, AUTO_ABILITIES};

fn kind(name: &str) -> Option<AbilityKind> {
    kind_of_entry(tables::find_name(AUTO_ABILITIES, name).unwrap())
}

#[test]
fn every_java_ability_has_a_kind() {
    for e in AUTO_ABILITIES.iter().filter(|e| e.code[0] == 0x80) {
        assert!(kind_of_entry(e).is_some(), "{}", e.name);
    }
    assert_eq!(kind("Empty"), None);
}

#[test]
fn known_examples() {
    use AbilityKind::*;
    assert_eq!(kind("Auto-Haste"), Some(Armor));
    assert_eq!(kind("Ribbon"), Some(Armor));
    assert_eq!(kind("Break Damage Limit"), Some(Weapon));
    assert_eq!(kind("Firestrike"), Some(Weapon));
    assert_eq!(kind("Fire Eater"), Some(Armor));
    assert_eq!(kind("No Encounters"), Some(Both));
    assert!(fits(kind("No Encounters"), true) && fits(kind("No Encounters"), false));
    assert_eq!(kind("Magic Counter"), Some(Both));
    assert!(!fits(kind("Auto-Haste"), false));
}

#[test]
fn every_ability_has_a_help_text() {
    for e in AUTO_ABILITIES {
        let code = e.memory_bytes().try_into().unwrap();
        assert_eq!(about(code).is_some_and(|t| !t.is_empty()), !["Empty", "Nothing"].contains(&e.name), "{}", e.name);
    }
    // Codes the table doesn't have: past its end, and an ability's number in another kind of code.
    for code in [[129, 0x80], [255, 0x80], [86, 0], [86, 0x40], [86, 0xFF]] {
        assert_eq!(about(code), None, "{code:?}");
    }
}

/// The texts are only a list in the order of the codes, so check them against the names that say what they do.
#[test]
fn the_help_text_is_that_of_the_ability() {
    let starts = [
        ("Strength +", "Enhances physical attack power by "),
        ("Magic +", "Enhances magic attack power by "),
        ("Defense +", "Reduces damage from physical attacks by "),
        ("Magic Def +", "Reduces damage from magical attacks by "),
        ("HP +", "Raises max HP by "),
        ("MP +", "Raises max MP by "),
        ("Distill ", "Adds "),
    ];
    let ends = [
        ("strike", "Almost always adds "),
        ("touch", "Sometimes adds "),
        ("proof", "Almost completely protects against "),
        (" Ward", "Sometimes protects against "),
    ];
    let elements = [("strike", "Adds "), (" Ward", "Reduces "), ("proof", "Grants immunity to "), (" Eater", "Converts ")];
    let mut checked = 0;
    for e in AUTO_ABILITIES.iter().filter(|e| e.code[0] == 0x80) {
        let text = about(e.memory_bytes().try_into().unwrap()).unwrap();
        let element = ["Fire", "Ice", "Lightning", "Water"].iter().find(|n| e.name.starts_with(*n));
        let ends = if element.is_some() { &elements } else { &ends };
        let by_start = starts.iter().find(|(name, _)| e.name.starts_with(name));
        let Some((_, want)) = by_start.or_else(|| ends.iter().find(|(name, _)| e.name.ends_with(name))) else { continue };
        assert!(text.starts_with(want), "{}: {text}", e.name);
        if let Some((_, percent)) = e.name.split_once('+') {
            assert!(text.ends_with(&format!(" {percent}.")), "{}: {text}", e.name);
        }
        if let Some(element) = element {
            assert!(text.contains(&element.to_lowercase()), "{}: {text}", e.name);
        }
        checked += 1;
    }
    assert!(checked > 70, "{checked}");
    let text = |name| about(tables::find_name(AUTO_ABILITIES, name).unwrap().memory_bytes().try_into().unwrap()).unwrap();
    assert_eq!(text("Auto-Haste"), "Automatically casts Haste on user.");
    assert_eq!(text("Break Damage Limit"), "Allows max damage to exceed 9999.");
    assert_eq!(text("Ribbon"), "Almost completely protects against all status ailments.");
    assert!(text("Capture").contains("Monster Arena") && text("Aeon Immunities").contains("death"));
}
