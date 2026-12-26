//! Sets of items of one kind to add to the inventory, one by one or in one go, from the Items tab's Actions menu.
//!
//! What a party lacks at its point of the story isn't here: that is `Chapter::missing_items`.

use crate::edit::{self, MAX_QUANTITY};
use crate::item_groups::ITEM_GROUPS;
use crate::save::Save;
use crate::supplies::{free_slots, held};
use crate::translate::{msg, tr};

pub struct Bundle {
    pub name: &'static str,
    /// What it is for.
    pub about: &'static str,
    /// Item names with how many of each.
    pub items: &'static [(&'static str, u8)],
}

/// 10 of each item of a list with N names.
const fn ten_each<const N: usize>(names: &[&'static str]) -> [(&'static str, u8); N] {
    assert!(names.len() == N);
    let mut out = [("", 10); N];
    let mut i = 0;
    while i < N {
        out[i].0 = names[i];
        i += 1;
    }
    out
}

/// Those with a menu of their own.
pub static BUNDLES: [Bundle; 4] = [
    Bundle {
        name: msg!("Healing"),
        about: msg!("To restore HP and MP"),
        items: &ten_each::<11>(&[
            "Potion", "Hi-Potion", "X-Potion", "Al Bhed Potion", "Mega-Potion", "Healing Water", "Tetra Elemental", "Ether",
            "Turbo Ether", "Elixir", "Megalixir",
        ]),
    },
    Bundle {
        name: msg!("Remedies"),
        about: msg!("To revive and to cure ailments"),
        items: &ten_each::<8>(&[
            "Phoenix Down", "Mega Phoenix", "Antidote", "Eye Drops", "Echo Screen", "Soft", "Holy Water", "Remedy",
        ]),
    },
    Bundle { name: msg!("Attack items"), about: msg!("To damage or weaken enemies"), items: &ten_each::<31>(ITEM_GROUPS[1].items) },
    Bundle {
        name: msg!("Spheres"),
        about: msg!("Every sphere for the sphere grid"),
        items: &[
            ("Power Sphere", 20),
            ("Mana Sphere", 10),
            ("Speed Sphere", 10),
            ("Ability Sphere", 10),
            ("Fortune Sphere", 10),
            ("Attribute Sphere", 10),
            ("Special Sphere", 10),
            ("Skill Sphere", 10),
            ("Wht Magic Sphere", 10),
            ("Blk Magic Sphere", 10),
            ("Master Sphere", 10),
            ("Lv. 1 Key Sphere", 10),
            ("Lv. 2 Key Sphere", 10),
            ("Lv. 3 Key Sphere", 10),
            ("Lv. 4 Key Sphere", 10),
            ("HP Sphere", 10),
            ("MP Sphere", 10),
            ("Strength Sphere", 10),
            ("Defense Sphere", 10),
            ("Magic Sphere", 10),
            ("Magic Def Sphere", 10),
            ("Agility Sphere", 10),
            ("Evasion Sphere", 10),
            ("Accuracy Sphere", 10),
            ("Luck Sphere", 10),
            ("Clear Sphere", 10),
            ("Return Sphere", 10),
            ("Friend Sphere", 10),
            ("Teleport Sphere", 10),
            ("Warp Sphere", 10),
        ],
    },
];

/// Those that share the menu Misc, each under its name.
pub static MISC: [Bundle; 2] = [
    Bundle { name: msg!("Support items"), about: msg!("To strengthen or protect the party"), items: &ten_each::<15>(ITEM_GROUPS[2].items) },
    Bundle {
        name: msg!("Distillers and other"),
        about: msg!("Items with one narrow use"),
        items: &ten_each::<5>(&[
            "Power Distiller", "Mana Distiller", "Speed Distiller", "Ability Distiller", "Hypello Potion",
        ]),
    },
];

/// Why these items (all of a bundle, or one of them) can't be added: there aren't enough empty slots, or it would change
/// nothing.
pub fn blocked(save: &Save, items: &[(&str, u8)]) -> Option<String> {
    let held: Vec<u32> = items.iter().map(|(name, _)| held(save, name)).collect();
    if held.iter().all(|&n| n >= MAX_QUANTITY.into()) {
        return Some(if items.len() == 1 { tr("You already have 99.") } else { tr("You already have 99 of each.") }.into());
    }
    no_slots(save, held.iter().filter(|&&n| n == 0).count())
}

/// Add these items to what the inventory holds, up to 99 of each, or nothing if that is blocked.
pub fn add(save: &mut Save, items: &[(&str, u8)]) -> Result<(), String> {
    match blocked(save, items) {
        Some(why) => Err(why),
        None => edit::add_items(save, items),
    }
}

/// What to say if this many new items don't fit.
pub(crate) fn no_slots(save: &Save, needed: usize) -> Option<String> {
    let free = free_slots(save);
    (needed > free).then(|| tr!("Not enough empty slots. Needed: {needed}. Empty: {free}.", needed, free))
}

#[cfg(test)]
#[path = "../tests/unit/bundles.rs"]
mod tests;
