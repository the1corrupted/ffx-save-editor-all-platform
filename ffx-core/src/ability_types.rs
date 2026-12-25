//! Which item type each auto-ability belongs on. The Java editor offered every ability on every
//! item; in reference to Java source, the port added this split so the editor could filter the
//! lists and mark unexpected values. Saved values are never changed because of it.

mod data;

use crate::tables::Entry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbilityKind {
    Weapon,
    Armor,
    /// Found on both weapons and armor (No Encounters, Magic Counter).
    Both,
    /// No known rule (No AP, Aeon Immunities); allowed anywhere.
    Any,
}

/// The kind for a two-byte code as stored (low byte first, then 0x80). `None` for "Empty",
/// "Nothing" and codes outside the table.
pub fn kind_of_memory(mem: [u8; 2]) -> Option<AbilityKind> {
    if mem[1] != 0x80 {
        return None;
    }
    data::KINDS.iter().find(|(id, _)| *id == mem[0]).map(|(_, k)| *k)
}

/// The kind for a table entry (code is high byte first).
pub fn kind_of_entry(e: &Entry) -> Option<AbilityKind> {
    match e.code {
        [0x80, id] => kind_of_memory([*id, 0x80]),
        _ => None,
    }
}

/// Whether an ability fits an item of this type. Codes with no kind ("Empty", unknown) fit.
pub fn fits(kind: Option<AbilityKind>, armor: bool) -> bool {
    match kind {
        Some(AbilityKind::Weapon) => !armor,
        Some(AbilityKind::Armor) => armor,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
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
}
