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
#[path = "../tests/unit/shortcuts.rs"]
mod tests;
