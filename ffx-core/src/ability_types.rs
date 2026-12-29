//! Which item type each auto-ability belongs on. The Java editor offered every ability on every
//! item; in reference to Java source, the port added this split so the editor could filter the
//! lists and mark unexpected values. Saved values are never changed because of it.

mod about;
mod data;

use crate::tables::Entry;
use crate::translate::msg;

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

/// What an ability does, for a two-byte code as stored. `None` for "Empty", "Nothing" and codes outside the table.
pub fn about(mem: [u8; 2]) -> Option<&'static str> {
    match mem {
        // The game has no text for these two. The second is what its table has for the ability.
        [122, 0x80] => Some(msg!("Captures fiends for the Monster Arena when an attack with this weapon defeats them.")),
        [123, 0x80] => Some(msg!("Protects against death, most status ailments, and Power, Magic, Armor and Mental Break.")),
        [id, 0x80] => about::ABOUT.get(id as usize).copied(),
        _ => None,
    }
}

/// The game's own texts among them, which have an official translation.
#[cfg(test)]
pub(crate) fn game_texts() -> impl Iterator<Item = &'static str> {
    about::ABOUT.into_iter().filter(|t| !t.is_empty())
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
#[path = "../tests/unit/ability_types.rs"]
mod tests;
