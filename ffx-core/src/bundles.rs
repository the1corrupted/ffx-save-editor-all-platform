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
        items: &[
            ("Potion", 10),
            ("Hi-Potion", 10),
            ("X-Potion", 10),
            ("Al Bhed Potion", 10),
            ("Mega-Potion", 10),
            ("Healing Water", 10),
            ("Tetra Elemental", 10),
            ("Ether", 10),
            ("Turbo Ether", 10),
            ("Elixir", 10),
            ("Megalixir", 10),
        ],
    },
    Bundle {
        name: msg!("Remedies"),
        about: msg!("To revive and to cure ailments"),
        items: &[
            ("Phoenix Down", 10),
            ("Mega Phoenix", 10),
            ("Antidote", 10),
            ("Eye Drops", 10),
            ("Echo Screen", 10),
            ("Soft", 10),
            ("Holy Water", 10),
            ("Remedy", 10),
        ],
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
        items: &[("Power Distiller", 10), ("Mana Distiller", 10), ("Speed Distiller", 10), ("Ability Distiller", 10), ("Hypello Potion", 10)],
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
mod tests {
    use super::*;
    use crate::edit::{inventory, lines_of};
    use crate::fixtures::{early, fill_inventory, later};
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
}
