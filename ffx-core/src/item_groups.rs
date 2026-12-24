//! The types of inventory items, for lists with headings. Only the order on screen comes from here: a save keeps its
//! items in the player's own order, and every item keeps its code.
//!
//! What the items do is from the item pages of jegged.com.

use crate::tables::{self, Entry};
use crate::translate::msg;
use std::sync::OnceLock;

pub struct ItemGroup {
    /// The heading, in English: `tr` where it is shown.
    pub title: &'static str,
    /// The names in `tables::ITEMS`, from weak to strong within each kind, or from common to rare.
    pub items: &'static [&'static str],
}

/// Every item the inventory can hold, once.
pub static ITEM_GROUPS: [ItemGroup; 6] = [
    ItemGroup {
        title: msg!("Medicine"),
        items: &[
            // HP of one character, then of the party.
            "Potion", "Hi-Potion", "X-Potion", "Al Bhed Potion", "Mega-Potion", "Healing Water", "Tetra Elemental",
            "Ether", "Turbo Ether", "Phoenix Down", "Mega Phoenix", "Elixir", "Megalixir",
            "Antidote", "Eye Drops", "Echo Screen", "Soft", "Holy Water", "Remedy",
        ],
    },
    ItemGroup {
        title: msg!("Attack items"),
        items: &[
            "Bomb Fragment", "Bomb Core", "Fire Gem", "Antarctic Wind", "Arctic Wind", "Ice Gem",
            "Electro Marble", "Lightning Marble", "Lightning Gem", "Fish Scale", "Dragon Scale", "Water Gem",
            "Grenade", "Frag Grenade", "Smoke Bomb", "Silence Grenade", "Sleeping Grenade", "Dream Powder", "Poison Gem", "Petrify Grenade",
            "Silver Hourglass", "Gold Hourglass", "Purifying Salt", "Candle of Life", "Farplane Shadow", "Farplane Wind",
            "Shadow Gem", "Shining Gem", "Blessed Gem", "Supreme Gem", "Dark Matter",
        ],
    },
    ItemGroup {
        title: msg!("Support items"),
        items: &[
            "Healing Spring", "Mana Spring", "Stamina Spring", "Soul Spring", "Lunar Curtain", "Light Curtain", "Star Curtain",
            // One character, then the party.
            "Chocobo Feather", "Chocobo Wing", "Stamina Tablet", "Stamina Tonic", "Mana Tablet", "Mana Tonic", "Twin Stars", "Three Stars",
        ],
    },
    ItemGroup { title: msg!("Distillers"), items: &["Power Distiller", "Mana Distiller", "Speed Distiller", "Ability Distiller"] },
    ItemGroup {
        title: msg!("Spheres"),
        items: &[
            "Power Sphere", "Mana Sphere", "Speed Sphere", "Ability Sphere", "Fortune Sphere",
            "Lv. 1 Key Sphere", "Lv. 2 Key Sphere", "Lv. 3 Key Sphere", "Lv. 4 Key Sphere",
            "Return Sphere", "Friend Sphere", "Teleport Sphere", "Warp Sphere",
            "Attribute Sphere", "Special Sphere", "Skill Sphere", "Wht Magic Sphere", "Blk Magic Sphere", "Master Sphere",
            "HP Sphere", "MP Sphere", "Strength Sphere", "Defense Sphere", "Magic Sphere", "Magic Def Sphere",
            "Agility Sphere", "Evasion Sphere", "Accuracy Sphere", "Luck Sphere", "Clear Sphere",
        ],
    },
    ItemGroup {
        title: msg!("Other items"),
        items: &[
            "Map", "Rename Card", "Musk", "Hypello Potion", "Shining Thorn", "Pendulum", "Amulet", "Designer Wallet", "Door To Tomorrow",
            // SOS, Double and Triple Overdrive.
            "Gambler's Spirit", "Underdog's Secret", "Winning Formula", "Wings to Discovery",
        ],
    },
];

/// The second byte in memory of every real inventory item. `tables::ITEMS` also has battle moves, with other values.
const ITEM_KIND: u8 = 0x20;

/// An item's group (an index into `ITEM_GROUPS`) and its place in it, for a code as stored in the save. `None` for an
/// empty slot, a battle move or an unknown code.
pub fn place(mem: [u8; 2]) -> Option<(usize, usize)> {
    static PLACES: OnceLock<[Option<(usize, usize)>; 256]> = OnceLock::new();
    let places = PLACES.get_or_init(|| {
        let mut out = [None; 256];
        for (g, group) in ITEM_GROUPS.iter().enumerate() {
            for (i, name) in group.items.iter().enumerate() {
                if let Some(&[ITEM_KIND, index]) = tables::find_name(tables::ITEMS, name).map(|e| e.code) {
                    out[index as usize] = Some((g, i));
                }
            }
        }
        out
    });
    places[mem[0] as usize].filter(|_| mem[1] == ITEM_KIND)
}

/// `place` for an entry of `tables::ITEMS` (its code is high byte first).
pub fn place_of_entry(e: &Entry) -> Option<(usize, usize)> {
    match *e.code {
        [kind, index] => place([index, kind]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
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
}
