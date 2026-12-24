//! Ready-made weapons and armor for the seven party members, for the Equipment tab's Actions menu.
//!
//! To change what the menu offers, edit `SHORTCUTS`. The names are the ones the game gives gear with those abilities
//! (naming rules from Grayfox96/FFX-RNG-tracker, MIT).

use crate::equipment::{self as eq, Record};
use crate::save::Save;
use crate::sphere::PARTY;
use crate::tables::{self, Entry};
use crate::translate::{msg, tr};

/// Who a shortcut is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum For {
    Everyone,
    /// Tidus, Auron, Kimahri, Wakka and Rikku.
    Fighters,
    /// Yuna and Lulu.
    Mages,
}

/// A weapon or armor that isn't a celestial one. All have four slots.
struct Shortcut {
    label: &'static str,
    about: &'static str,
    who: For,
    armor: bool,
    /// Its place in the owner's name table, which is the same for everyone.
    name: u8,
    /// Its place in `eq::standard_looks`. Auron and Rikku have only four, so for them the fifth is the first one again,
    /// which is the blank weapon's.
    look: usize,
    abilities: &'static [&'static str],
}

const fn weapon(label: &'static str, about: &'static str, who: For, name: u8, look: usize, abilities: &'static [&'static str]) -> Shortcut {
    Shortcut { label, about, who, armor: false, name, look, abilities }
}

const fn armor(label: &'static str, about: &'static str, name: u8, look: usize, abilities: &'static [&'static str]) -> Shortcut {
    Shortcut { label, about, who: For::Everyone, armor: true, name, look, abilities }
}

/// In the menu's order.
static SHORTCUTS: [Shortcut; 10] = [
    weapon(msg!("Endgame weapon"), msg!("For the most damage with attacks"), For::Fighters, 4, 1, &["Break Damage Limit", "Strength +20%", "Strength +10%", "Strength +5%"]),
    weapon(msg!("Endgame weapon"), msg!("For the most damage with magic"), For::Mages, 4, 1, &["Break Damage Limit", "Magic +20%", "Magic +10%", "Magic +5%"]),
    weapon(msg!("Overdrive weapon"), msg!("Charges overdrives fast, for high damage and more AP"), For::Everyone, 4, 2, &["Break Damage Limit", "Triple Overdrive", "Triple AP", "Sensor"]),
    weapon(msg!("AP farming weapon"), msg!("Turns overdrive charge into AP"), For::Everyone, 5, 4, &["Overdrive -> AP", "Triple Overdrive", "Triple AP", "First Strike"]),
    weapon(msg!("Monster catching weapon"), msg!("Catches fiends for the Monster Arena. Those not immune to death fall in one hit"), For::Everyone, 2, 3, &["Deathstrike", "Capture", "First Strike", "Sensor"]),
    weapon(msg!("Blank weapon"), msg!("To customize yourself"), For::Everyone, 60, 0, &[]),
    armor(msg!("Endgame armor"), msg!("Against ailments, with more HP and turns"), 158, 1, &["Ribbon", "Auto-Haste", "Auto-Phoenix", "Break HP Limit"]),
    armor(msg!("Survival armor"), msg!("Heals over time and guards against death"), 94, 3, &["Auto-Haste", "Auto-Regen", "Deathproof", "Auto-Phoenix"]),
    // Without Pickpocket, which only raises the odds of the rare items that Master Thief always steals.
    armor(msg!("Stealing armor"), msg!("Steals only rare items, with more turns to do it"), 158, 2, &["Master Thief", "Ribbon", "Auto-Haste", "Auto-Phoenix"]),
    armor(msg!("Blank armor"), msg!("To customize yourself"), 141, 0, &[]),
];

/// Byte +3 of a celestial weapon in every save that has one. It is 0 on the gear in `SHORTCUTS`.
const CELESTIAL_KIND: u8 = 4;
const KIND_OF_ITEM: usize = 3;

/// Each party member's celestial weapon: its damage formula and the abilities it has at full power. As found, all of them
/// have only No AP.
static CELESTIALS: [(u8, [&str; 4]); PARTY] = [
    (17, ["Break Damage Limit", "Triple Overdrive", "Evade & Counter", "Magic Counter"]),
    (18, ["Break Damage Limit", "Triple Overdrive", "Double AP", "One MP Cost"]),
    (19, ["Break Damage Limit", "Triple Overdrive", "First Strike", "Counterattack"]),
    (17, ["Break Damage Limit", "Triple Overdrive", "Double AP", "Evade & Counter"]),
    (17, ["Break Damage Limit", "Triple Overdrive", "Double AP", "Evade & Counter"]),
    (18, ["Break Damage Limit", "Triple Overdrive", "Magic Booster", "One MP Cost"]),
    (17, ["Break Damage Limit", "Triple Overdrive", "Double AP", "Gillionaire"]),
];
const AS_FOUND: &[&str] = &["No AP"];

/// One weapon or armor that the menu can add.
pub struct Piece {
    /// Short, for the menu. In the user's language.
    pub label: String,
    /// What it is for.
    pub about: &'static str,
    /// A celestial weapon at full power.
    pub full_power: bool,
    pub record: Record,
}

/// The shortcuts of a party member, in the menu's order.
pub fn pieces(owner: usize) -> Result<Vec<Piece>, String> {
    let mage = [crate::edit::YUNA, crate::edit::LULU].contains(&owner);
    let fits = |s: &&Shortcut| s.who == For::Everyone || (s.who == For::Mages) == mage;
    SHORTCUTS
        .iter()
        .filter(fits)
        .map(|s| Ok(Piece { label: tr(s.label).into(), about: tr(s.about), full_power: false, record: Record::party(owner, s.armor, s.name, s.look, eq::NORMAL_FORMULA, s.abilities)? }))
        .collect()
}

/// Everyone's celestial weapon, as found and then at full power.
pub fn celestials() -> Result<Vec<Piece>, String> {
    let mut v = Vec::new();
    for (owner, (formula, full)) in CELESTIALS.iter().enumerate() {
        for full_power in [false, true] {
            let mut record = Record::party(owner, false, 0, 0, *formula, if full_power { full } else { AS_FOUND })?;
            record.raw[KIND_OF_ITEM] = CELESTIAL_KIND;
            let about = if full_power { tr("At full power, with crest and sigil") } else { tr("As found, without crest and sigil") };
            v.push(Piece { label: record.name(), about, full_power, record });
        }
    }
    Ok(v)
}

impl Piece {
    /// Why it can't be added, if so: a second celestial weapon of the same character, or no free slot.
    pub fn blocked(&self, save: &Save) -> Option<String> {
        if self.record.is_celestial() {
            let same = |r: &Record| r.occupied() && r.is_celestial() && r.owner() == self.record.owner();
            if let Some(e) = eq::list().iter().find(|e| !e.fixed && Record::read(save, e.record).is_ok_and(|r| same(&r))) {
                return Some(tr!("{who} already has it, in slot {slot}.", who = self.owner(), slot = e.number));
            }
        }
        eq::first_free_slot(save).is_none().then(|| tr("Every equipment slot is in use.").into())
    }

    /// The name of the character it belongs to.
    pub fn owner(&self) -> &'static str {
        tr(crate::edit::CHARACTERS[self.record.owner() as usize])
    }

    /// Everything about the item, one line each.
    pub fn spec(&self) -> Vec<String> {
        let r = &self.record;
        let name = |table: &'static [Entry], code: &[u8]| tables::find_memory(table, code).map_or("?", |e| tr(e.name));
        let mut v = vec![
            tr!("Damage Formula: {formula}", formula = name(tables::DAMAGE_FORMULAS, &[r.raw[eq::DAMAGE_FORMULA]])),
            tr!("Attack Power: {n}", n = r.raw[eq::ATTACK_POWER]),
            tr!("Critical Hit: +{n}%", n = r.raw[eq::CRITICAL]),
            tr!("Appearance: {look}", look = name(tables::EQUIPMENT_APPEARANCE, &r.appearance_code())),
            tr!("Ability slots: {n}", n = r.capacity()),
        ];
        v.extend((0..r.capacity() as usize).map(|i| format!("{}. {}", i + 1, name(tables::AUTO_ABILITIES, &r.auto_ability_code(i)))));
        v
    }

    /// Put it in the first free slot. Nobody wears it. Returns its record.
    pub fn add(&self, save: &mut Save) -> Result<usize, String> {
        if let Some(why) = self.blocked(save) {
            return Err(why);
        }
        let record = eq::list()[eq::add_copy(save, &self.record)?].record;
        // A copy leaves this byte alone.
        save.set(eq::record_offset(record) + KIND_OF_ITEM, &[self.record.raw[KIND_OF_ITEM]])?;
        Ok(record)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::NOBODY;
    use crate::fixtures::later;

    fn everything() -> Vec<Piece> {
        (0..PARTY).flat_map(|c| pieces(c).unwrap()).chain(celestials().unwrap()).collect()
    }

    #[test]
    fn every_piece_is_one_the_game_could_have() {
        assert_eq!(everything().len(), 7 * 9 + 14);
        for p in everything() {
            let r = &p.record;
            let at = format!("{} {}", p.owner(), p.label);
            assert!(r.occupied() && r.equipped_on() == NOBODY && r.capacity() == 4, "{at}");
            // Only these have free slots, on purpose.
            let filled = match p.label.as_str() {
                "Blank weapon" | "Blank armor" => 0,
                _ if r.is_celestial() && !p.full_power => 1,
                _ => 4,
            };
            assert_eq!(r.filled_abilities(), filled, "{at}");
            assert!((0..4).all(|i| !r.ability_mismatch(i) && !r.ability_repeated(i)), "{at}");
            let look = tables::find_memory(tables::EQUIPMENT_APPEARANCE, &r.appearance_code()).unwrap();
            assert_eq!(eq::look_fit(r.owner(), r.is_armor(), look), eq::LookFit::Own, "{at}");
            let name = tables::find_memory(r.name_table().unwrap(), &r.name_code()).unwrap();
            assert_eq!(eq::name_entry_is_armor(name), Some(r.is_armor()), "{at}");
            // Only a celestial weapon looks like one, and nothing looks like the Brotherhood.
            assert_eq!(look.name == r.name(), r.is_celestial(), "{at}");
            assert_ne!(look.name, "Brotherhood");
            assert!(!r.odd_attack_or_critical() && !r.odd_formula(), "{at}");
            assert_eq!(p.spec().len(), 9);
        }
    }

    #[test]
    fn each_piece_has_its_own_look() {
        for owner in 0..PARTY {
            for armor in [false, true] {
                let looks: Vec<_> = pieces(owner).unwrap().iter().filter(|p| p.record.is_armor() == armor).map(|p| p.record.appearance_code()).collect();
                let standard = eq::standard_looks(owner as u8, armor).len();
                assert_eq!((looks.len(), standard), (if armor { 4 } else { 5 }, if [2, 6].contains(&owner) { 4 } else { 5 }));
                let shared: Vec<_> = (0..looks.len()).filter(|&i| looks[..i].contains(&looks[i])).collect();
                // The blank item is the last one.
                assert_eq!(shared, if looks.len() > standard { vec![4] } else { vec![] }, "{owner} {armor}");
            }
        }
    }

    #[test]
    fn celestials_match_the_games_own() {
        // Records of Tidus's and Yuna's weapons at full power in developer save 106, and of Auron's with only the crest.
        // The rest of a record is the same at every stage.
        let all = celestials().unwrap();
        assert_eq!(all[1].record.raw, [0, 0x50, 1, 4, 0, 0, 0xFF, 0, 17, 16, 3, 4, 7, 0x40, 0x19, 0x80, 0x0F, 0x80, 4, 0x80, 5, 0x80]);
        assert_eq!(all[3].record.raw, [0, 0x50, 1, 4, 1, 0, 0xFF, 0, 18, 16, 3, 4, 0x10, 0x40, 0x19, 0x80, 0x0F, 0x80, 0x12, 0x80, 0x0D, 0x80]);
        assert_eq!(all[4].record.raw[..14], [0, 0x50, 1, 4, 2, 0, 0xFF, 0, 19, 16, 3, 4, 0x19, 0x40]);
        assert_eq!(all[4].record.raw[14..], [0x14, 0x80, 0xFF, 0, 0xFF, 0, 0xFF, 0]);
        let looks: Vec<u8> = all.iter().step_by(2).map(|p| p.record.raw[eq::APPEARANCE]).collect();
        assert_eq!(looks, [0x07, 0x10, 0x19, 0x24, 0x2E, 0x38, 0x41]);
    }

    #[test]
    fn a_piece_goes_into_a_free_slot_and_changes_nothing_else() {
        for p in everything() {
            let mut s = later();
            let before = s.buf.clone();
            let record = p.add(&mut s).unwrap();
            assert_eq!(Record::read(&s, record).unwrap(), p.record, "{} {}", p.owner(), p.label);
            let o = eq::record_offset(record);
            assert!(!Record { raw: before[o..o + eq::RECORD_LEN].try_into().unwrap() }.occupied());
            assert!((0..s.buf.len()).filter(|&b| s.buf[b] != before[b]).all(|b| (o..o + eq::RECORD_LEN).contains(&b)));
        }
    }

    #[test]
    fn no_second_celestial_and_nothing_without_room() {
        let mut s = later();
        let all = celestials().unwrap();
        all[0].add(&mut s).unwrap();
        assert!(all[0].blocked(&s).is_some() && all[1].blocked(&s).is_some() && all[2].blocked(&s).is_none());
        let blank = pieces(0).unwrap().remove(4);
        while blank.add(&mut s).is_ok() {}
        let before = s.buf.clone();
        assert!(everything().iter().all(|p| p.blocked(&s).is_some() && p.add(&mut s).is_err()));
        assert_eq!(s.buf, before);
    }
}
