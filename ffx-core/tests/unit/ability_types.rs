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
