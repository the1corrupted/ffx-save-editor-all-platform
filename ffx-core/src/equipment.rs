//! Equipment records, ported from the Java "Equipment" dialog and `ItemDisplayLabel` (type 2).
//!
//! The save holds 200 fixed 22-byte records starting at 17628. The Java list shows them in this
//! order (record = raw index, offset = 17628 + 22 * record):
//!
//! * "Slot 1".."Slot 12"    -> records 0..=11
//! * "Slot 13".."Slot 178"  -> records 34..=199   (Java: `484 + n * 22`)
//! * named aeon / Seymour / Magus Sisters gear -> records 12..=33
//!
//! Field layout inside a record (Java offsets for record 0 in brackets). Two-byte codes are read
//! by the Java editor backwards from the given offset, so the high byte is the later one:
//!
//! | +off | Java  | field |
//! |------|-------|-------|
//! | 0    | 17628 | name index (into the owner's equipment table) |
//! | 1    | 17629 | name high byte (0x50, or 0 for "-") |
//! | 2    | 17630 | bit 0: slot occupied |
//! | 3    | -     | not edited by the Java editor (left untouched) |
//! | 4    | 17632 | equip character (owner) |
//! | 5    | 17633 | type: 0 weapon, 1 armor |
//! | 6    | 17634 | equipped on (character id, 0xFF nobody) |
//! | 7    | -     | not edited |
//! | 8    | 17636 | damage formula |
//! | 9    | 17637 | attack power |
//! | 10   | 17638 | critical hit +% |
//! | 11   | 17639 | auto-ability capacity (0..=4) |
//! | 12-13| 17641 | appearance (low, high) |
//! | 14-21| 17643+| auto-abilities 1..4, two bytes each (low, high) |
//!
//! Verified against the later Steam save: occupied records have 0x50 at +1, weapons and armor
//! alternate in the aeon block, and every auto-ability pair is either 0xFF00 or 0x80xx.

use crate::edit::NOBODY;
use crate::save::Save;
use crate::sphere::PARTY;
use crate::tables::{self, Entry};
use crate::translate::tr;

pub const BASE: usize = 17628;
pub const RECORD_LEN: usize = 22;
pub const RECORDS: usize = 200;

pub const NAME: usize = 0;
pub const OCCUPIED: usize = 2;
pub const OWNER: usize = 4;
pub const KIND: usize = 5;
pub const EQUIPPED_ON: usize = 6;
pub const DAMAGE_FORMULA: usize = 8;
pub const ATTACK_POWER: usize = 9;
pub const CRITICAL: usize = 10;
pub const CAPACITY: usize = 11;
pub const APPEARANCE: usize = 12;
pub const AUTO_ABILITY: usize = 14;
pub const AUTO_ABILITY_SLOTS: usize = 4;

/// Damage formula, attack power and critical hit +% of nearly all gear in the game, armor and the aeons' too. Only celestial
/// weapons have another formula, one of `CELESTIAL_FORMULAS`, and only what some enemies drop has other numbers.
pub const NORMAL_FORMULA: u8 = 1;
pub const NORMAL_ATTACK_POWER: u8 = 16;
pub const NORMAL_CRITICAL: u8 = 3;
/// Every attack power and critical hit +% the game gives, from the monster data in Grayfox96/FFX-RNG-tracker (MIT): Bombs,
/// Grenade and Puroboros drop gear with 18, the Monster Arena's creations and the Dark Aeons with +6%, Penance with +10%.
const GAME_ATTACK_POWERS: [u8; 2] = [NORMAL_ATTACK_POWER, 18];
const GAME_CRITICALS: [u8; 3] = [NORMAL_CRITICAL, 6, 10];
/// From this attack power on, the game's damage math may overflow. By the formula in FFX-RNG-tracker, at Strength 255 against
/// almost no Defense, `damage * (random + 0xf0)` before the last division passes a signed 32-bit number from 247 on,
/// or 233 with five Cheers. Whether the game uses one there isn't known, and it wasn't tested. The limit leaves some room.
pub const RISKY_ATTACK_POWER: u8 = 200;
/// Celestial High HP, High MP and Low HP.
const CELESTIAL_FORMULAS: std::ops::RangeInclusive<u8> = 17..=19;

pub fn record_offset(record: usize) -> usize {
    BASE + RECORD_LEN * record
}

/// One row of the Java equipment list: its label and which raw record it edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEntry {
    /// In the user's language.
    pub label: String,
    /// The number of a party slot, from 1. 0 for the others.
    pub number: usize,
    pub record: usize,
    /// True for the 22 fixed aeon / Seymour / Magus Sisters records.
    pub fixed: bool,
}

/// The 200 entries in the Java editor's order.
pub fn list() -> Vec<ListEntry> {
    let mut v = Vec::with_capacity(RECORDS);
    for n in 0..178 {
        let record = if n < 12 { n } else { n + 22 };
        v.push(ListEntry { label: tr!("Slot {slot}", slot = n + 1), number: n + 1, record, fixed: false });
    }
    // Who it belongs to, and their weapon's record. The armor is the one after it.
    let owners: [(&str, usize); 11] = [
        ("Seymour", 26), ("Valefor", 12), ("Ifrit", 14), ("Ixion", 16), ("Shiva", 18), ("Bahamut", 20), ("Anima", 22), ("Yojimbo", 24),
        ("Cindy", 28), ("Sandy", 30), ("Mindy", 32),
    ];
    for (who, record) in owners {
        for armor in [false, true] {
            v.push(ListEntry { label: gear_name(tr(who), armor), number: 0, record: record + armor as usize, fixed: true });
        }
    }
    v
}

/// What to call the weapon or armor of someone whose gear has no names of its own.
fn gear_name(who: &str, armor: bool) -> String {
    if armor { tr!("{who} Armor", who) } else { tr!("{who} Weapon", who) }
}

/// A typed view of one record. Unknown bytes (+3, +7) are kept as they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    pub raw: [u8; RECORD_LEN],
}

impl Record {
    pub fn read(save: &Save, record: usize) -> Result<Record, String> {
        if record >= RECORDS {
            return Err(format!("equipment record {record} is out of range"));
        }
        let mut raw = [0u8; RECORD_LEN];
        raw.copy_from_slice(save.get(record_offset(record), RECORD_LEN)?);
        Ok(Record { raw })
    }

    /// A weapon or armor of a party member with four ability slots that nobody wears. `name` is its place in the
    /// character's name table. It gets the look the name calls for, or else number `look` of `standard_looks`.
    pub(crate) fn party(owner: usize, armor: bool, name: u8, look: usize, damage_formula: u8, abilities: &[&str]) -> Result<Record, String> {
        let mut raw = [0; RECORD_LEN];
        raw[NAME..NAME + 2].copy_from_slice(&[name, 0x50]);
        raw[OCCUPIED] = 1;
        raw[OWNER] = owner as u8;
        raw[KIND] = armor as u8;
        raw[EQUIPPED_ON] = NOBODY;
        raw[DAMAGE_FORMULA] = damage_formula;
        raw[ATTACK_POWER] = NORMAL_ATTACK_POWER;
        raw[CRITICAL] = NORMAL_CRITICAL;
        raw[CAPACITY] = AUTO_ABILITY_SLOTS as u8;
        let standard = standard_looks(owner as u8, armor);
        let look = look_for_name(owner as u8, name, [0, 0]).or_else(|| standard.get(look % standard.len().max(1)).copied()).ok_or("no look for this character")?;
        raw[APPEARANCE..APPEARANCE + 2].copy_from_slice(&look.memory_bytes());
        for i in 0..AUTO_ABILITY_SLOTS {
            let code = match abilities.get(i) {
                Some(ability) => tables::find_name(tables::AUTO_ABILITIES, ability).ok_or(format!("no ability {ability}"))?.memory_bytes(),
                None => NO_ABILITY.to_vec(),
            };
            raw[AUTO_ABILITY + 2 * i..][..2].copy_from_slice(&code);
        }
        Ok(Record { raw })
    }

    pub fn occupied(&self) -> bool {
        self.raw[OCCUPIED] & 1 == 1
    }
    /// The capacity (0..=4) closest to `v` that it can have. Rule added in the port (Java let it go below the
    /// abilities): it never goes below the number of filled ability slots.
    pub(crate) fn capacity_for(&self, v: u8) -> u8 {
        v.min(AUTO_ABILITY_SLOTS as u8).max(self.filled_abilities() as u8)
    }
    pub fn owner(&self) -> u8 {
        self.raw[OWNER]
    }
    /// Whether it belongs to one of the seven party members.
    pub fn is_party(&self) -> bool {
        (self.owner() as usize) < PARTY
    }
    pub fn is_armor(&self) -> bool {
        self.raw[KIND] != 0
    }
    pub fn equipped_on(&self) -> u8 {
        self.raw[EQUIPPED_ON]
    }

    /// Whether it is a celestial weapon (Caladbolg, Nirvana…), which is the first name of each party member's table.
    pub fn is_celestial(&self) -> bool {
        self.is_party() && !self.is_armor() && self.name_code() == [0, 0x50]
    }

    /// An attack power that no item in the game has.
    pub fn odd_attack(&self) -> bool {
        !GAME_ATTACK_POWERS.contains(&self.raw[ATTACK_POWER])
    }

    /// A critical hit +% that no item in the game has.
    pub fn odd_critical(&self) -> bool {
        !GAME_CRITICALS.contains(&self.raw[CRITICAL])
    }

    /// An attack power so high that the damage may overflow. It is odd too.
    pub fn risky_attack(&self) -> bool {
        self.raw[ATTACK_POWER] >= RISKY_ATTACK_POWER
    }

    /// Something odd besides a `risky_attack`, which has a warning of its own.
    pub fn odd_attack_or_critical(&self) -> bool {
        (self.odd_attack() && !self.risky_attack()) || self.odd_critical()
    }

    /// The damage formula of a celestial weapon on something else.
    pub fn odd_formula(&self) -> bool {
        CELESTIAL_FORMULAS.contains(&self.raw[DAMAGE_FORMULA]) && !self.is_celestial()
    }

    /// An ability slot with zeros in it, the "Nothing" entry. No item in the game has one: a slot without an ability
    /// holds "Empty", and only slots without an item are zero.
    pub fn zero_ability(&self, i: usize) -> bool {
        self.auto_ability_code(i) == [0, 0]
    }
    pub fn odd_zero_ability(&self) -> bool {
        (0..AUTO_ABILITY_SLOTS).any(|i| self.zero_ability(i))
    }

    /// Name code as stored (low, high).
    pub fn name_code(&self) -> [u8; 2] {
        [self.raw[NAME], self.raw[NAME + 1]]
    }
    pub fn appearance_code(&self) -> [u8; 2] {
        [self.raw[APPEARANCE], self.raw[APPEARANCE + 1]]
    }
    pub fn auto_ability_code(&self, i: usize) -> [u8; 2] {
        let o = AUTO_ABILITY + 2 * i;
        [self.raw[o], self.raw[o + 1]]
    }
    /// The stored auto-ability capacity (byte +11). It is its own byte, not derived from the
    /// abilities: the game counts empty slots against it, which is how customisable gear works.
    pub fn capacity(&self) -> u8 {
        self.raw[CAPACITY]
    }
    /// What the four ability slots hold, without those that are "Empty".
    pub fn held_abilities(&self) -> impl Iterator<Item = [u8; 2]> + '_ {
        (0..AUTO_ABILITY_SLOTS).map(|i| self.auto_ability_code(i)).filter(|&code| code != NO_ABILITY)
    }
    pub fn filled_abilities(&self) -> usize {
        self.held_abilities().count()
    }

    /// Slot `i` holds an ability that doesn't belong on this item's type (a weapon ability on
    /// armor or the reverse). Gear of Seymour, the aeons and the Magus Sisters (owner 7 and up)
    /// is never flagged, since it doesn't follow the party's rules.
    pub fn ability_mismatch(&self, i: usize) -> bool {
        self.is_party() && !crate::ability_types::fits(crate::ability_types::kind_of_memory(self.auto_ability_code(i)), self.is_armor())
    }

    /// Whether a slot other than `slot` holds this ability. "Empty" and "Nothing" are not abilities.
    pub fn ability_elsewhere(&self, slot: usize, code: [u8; 2]) -> bool {
        is_ability(code) && (0..AUTO_ABILITY_SLOTS).any(|i| i != slot && self.auto_ability_code(i) == code)
    }

    /// Slot `i` holds an ability that an earlier slot has too.
    pub fn ability_repeated(&self, i: usize) -> bool {
        let code = self.auto_ability_code(i);
        is_ability(code) && (0..i).any(|j| self.auto_ability_code(j) == code)
    }

    /// The equipment table for this record's owner, if the owner is one of the seven party members.
    pub fn name_table(&self) -> Option<&'static [Entry]> {
        tables::EQUIPMENT_BY_CHARACTER.get(self.owner() as usize).copied()
    }

    /// Display name, following `ItemDisplayLabel.c()` for type 2.
    pub fn name(&self) -> String {
        let owner = self.owner();
        if self.is_party() {
            if self.raw[NAME + 1] == 0 {
                return "-".into();
            }
            return match self.name_table().and_then(|t| t.get(self.raw[NAME] as usize)) {
                Some(e) => tr(e.name).to_string(),
                None => tr!("Unknown ({code})", code = format!("{:#04x}", self.raw[NAME])),
            };
        }
        let who = tables::find_id(tables::PARTY_MEMBERS, owner).map_or("?", |e| tr(e.name));
        gear_name(who, self.is_armor())
    }
}

/// What an ability slot holds without an ability: the "Empty" entry, low byte first.
pub(crate) const NO_ABILITY: [u8; 2] = [0xFF, 0];

/// The code of the ability with this number, low byte first. All of them have 0x80 as their high byte; "Empty" and
/// "Nothing" don't.
pub(crate) const fn ability_code(id: u8) -> [u8; 2] {
    [id, 0x80]
}

fn is_ability(code: [u8; 2]) -> bool {
    code == ability_code(code[0])
}

/// "Strength" and 5 for "Strength +5%". None for an ability that isn't a percentage.
fn set_byte(save: &mut Save, record: usize, field: usize, v: u8) -> Result<(), String> {
    save.set(record_offset(record) + field, &[v])
}

pub fn set_occupied(save: &mut Save, record: usize, on: bool) -> Result<(), String> {
    save.set_bit(record_offset(record) + OCCUPIED, 0, on)
}
/// Set the character an item belongs to. Gear is only ever worn by its own character, so an item
/// worn by someone else comes off them first. Fails without writing anything if that would leave
/// them without a weapon (see `set_equipped_on`).
pub fn set_owner(save: &mut Save, record: usize, character: u8) -> Result<(), String> {
    let r = Record::read(save, record)?;
    if r.owner() != character && r.equipped_on() != character {
        set_equipped_on(save, record, NOBODY)?;
    }
    set_byte(save, record, OWNER, character)
}
pub fn set_armor(save: &mut Save, record: usize, armor: bool) -> Result<(), String> {
    check_type_change(save, record, armor)?;
    set_byte(save, record, KIND, armor as u8)
}

/// `equipped_on` when nobody wears the item, and the character's index byte for an empty slot.
/// Whether "equipped on" can be set to this value: the item's own character, or `NOBODY`. Every
/// worn item in the real saves is worn by its own character.
pub fn can_equip_on(r: &Record, character: u8) -> bool {
    character == NOBODY || character == r.owner()
}

/// Tidus's equipped weapon and armor: one byte each holding a record index. Add 148 per character.
const WORN_WEAPON: usize = 22073;

/// Where a character's block stores the record index of the weapon or armor they wear.
pub fn worn_offset(character: usize, armor: bool) -> usize {
    crate::edit::char_offset(WORN_WEAPON, character) + armor as usize
}

/// The character whose block points at this record as worn gear of its type, if any.
fn worn_by(save: &Save, record: usize) -> Result<Option<usize>, String> {
    let armor = Record::read(save, record)?.is_armor();
    for c in 0..crate::edit::CHARACTER_COUNT {
        if save.u8(worn_offset(c, armor))? as usize == record {
            return Ok(Some(c));
        }
    }
    Ok(None)
}

/// Equip an item on its own character, or on `NOBODY`. The game stores this twice: in the item's
/// `EQUIPPED_ON` byte and as a record index in the character's block. The two agree for every
/// character in the real saves, so both are written here, and the item the character wore before
/// is taken off (Java wrote only the item's byte).
///
/// Fails without writing anything if it would leave a character without a weapon: every
/// character in the real saves has one, while an empty armor slot (index 0xFF) is normal.
pub fn set_equipped_on(save: &mut Save, record: usize, character: u8) -> Result<(), String> {
    let r = Record::read(save, record)?;
    if character != NOBODY {
        if character as usize >= crate::edit::CHARACTER_COUNT {
            return Err(format!("character {character} is out of range"));
        }
        if !r.occupied() {
            return Err(tr("an empty slot can't be equipped").into());
        }
        if !can_equip_on(&r, character) {
            return Err(tr("an item can only be equipped on its own character").into());
        }
    }
    let armor = r.is_armor();
    if let Some(old) = worn_by(save, record)?.filter(|&c| c != character as usize) {
        if !armor {
            let who = tr(crate::edit::CHARACTERS[old]);
            return Err(tr!("{who} needs a weapon: equip another one on {who} first", who));
        }
        save.set(worn_offset(old, armor), &[NOBODY])?;
    }
    if character != NOBODY {
        for other in 0..RECORDS {
            let o = Record::read(save, other)?;
            if other != record && o.is_armor() == armor && o.equipped_on() == character {
                set_byte(save, other, EQUIPPED_ON, NOBODY)?;
            }
        }
        save.set(worn_offset(character as usize, armor), &[record as u8])?;
    }
    set_byte(save, record, EQUIPPED_ON, character)
}

/// Worn gear can't switch between weapon and armor: the character's block would then point at
/// an item of the wrong type.
fn check_type_change(save: &Save, record: usize, armor: bool) -> Result<(), String> {
    if Record::read(save, record)?.is_armor() != armor && worn_by(save, record)?.is_some() {
        return Err(tr("this item is equipped: take it off before switching between weapon and armor").into());
    }
    Ok(())
}
pub fn set_damage_formula(save: &mut Save, record: usize, v: u8) -> Result<(), String> {
    set_byte(save, record, DAMAGE_FORMULA, v)
}
pub fn set_attack_power(save: &mut Save, record: usize, v: u8) -> Result<(), String> {
    set_byte(save, record, ATTACK_POWER, v)
}
pub fn set_critical(save: &mut Save, record: usize, v: u8) -> Result<(), String> {
    set_byte(save, record, CRITICAL, v)
}
/// The items that `odd` is true for, such as `Record::odd_formula`, in the order of the list.
pub fn odd_items(save: &Save, odd: fn(&Record) -> bool) -> Vec<ListEntry> {
    list().into_iter().filter(|e| Record::read(save, e.record).is_ok_and(|r| r.occupied() && odd(&r))).collect()
}
/// Give every item with a risky attack power the usual one.
pub fn reset_risky_attack(save: &mut Save) -> Result<(), String> {
    odd_items(save, Record::risky_attack).iter().try_for_each(|e| set_attack_power(save, e.record, NORMAL_ATTACK_POWER))
}
/// Give every item with an attack power or critical hit +% that the game's gear never has the usual one instead. Leaves
/// a risky attack power to `reset_risky_attack`.
pub fn reset_attack_and_critical(save: &mut Save) -> Result<(), String> {
    for e in odd_items(save, Record::odd_attack_or_critical) {
        let r = Record::read(save, e.record)?;
        if r.odd_attack() && !r.risky_attack() {
            set_attack_power(save, e.record, NORMAL_ATTACK_POWER)?;
        }
        if r.odd_critical() {
            set_critical(save, e.record, NORMAL_CRITICAL)?;
        }
    }
    Ok(())
}
/// Give every item with an unexpected damage formula the normal one.
pub fn reset_damage_formulas(save: &mut Save) -> Result<(), String> {
    odd_items(save, Record::odd_formula).iter().try_for_each(|e| set_damage_formula(save, e.record, NORMAL_FORMULA))
}
/// Make every ability slot that holds zeros an empty one, on every item.
pub fn empty_zero_abilities(save: &mut Save) -> Result<(), String> {
    for e in odd_items(save, Record::odd_zero_ability) {
        let r = Record::read(save, e.record)?;
        for i in (0..AUTO_ABILITY_SLOTS).filter(|&i| r.zero_ability(i)) {
            save.set(record_offset(e.record) + AUTO_ABILITY + 2 * i, &NO_ABILITY)?;
        }
    }
    Ok(())
}
/// Set the capacity (see `Record::capacity_for`).
pub fn set_capacity(save: &mut Save, record: usize, v: u8) -> Result<(), String> {
    let v = Record::read(save, record)?.capacity_for(v);
    set_byte(save, record, CAPACITY, v)
}

/// Write a two-byte table code (Java order `[high, low]`) at a field, low byte first.
fn set_code(save: &mut Save, record: usize, field: usize, e: &Entry) -> Result<(), String> {
    if e.code.len() != 2 {
        return Err(format!("{} is not a two-byte code", e.name));
    }
    save.set(record_offset(record) + field, &e.memory_bytes())
}

/// Set the name from the owner's equipment table.
pub fn set_name(save: &mut Save, record: usize, e: &Entry) -> Result<(), String> {
    set_code(save, record, NAME, e)
}
pub fn set_appearance(save: &mut Save, record: usize, e: &Entry) -> Result<(), String> {
    set_code(save, record, APPEARANCE, e)
}
pub fn set_auto_ability(save: &mut Save, record: usize, slot: usize, e: &Entry) -> Result<(), String> {
    if slot >= AUTO_ABILITY_SLOTS {
        return Err(format!("auto-ability slot {slot} is out of range"));
    }
    set_code(save, record, AUTO_ABILITY + 2 * slot, e)?;
    // Rule added in the port: capacity is raised to cover the filled slots. It's never lowered
    // here, so clearing an ability leaves an empty slot, as in the game.
    let r = Record::read(save, record)?;
    if r.filled_abilities() > r.capacity() as usize {
        set_byte(save, record, CAPACITY, r.filled_abilities() as u8)?;
    }
    Ok(())
}

/// Empty every slot that repeats an ability of an earlier slot. Capacity stays, so the slots are free.
pub fn empty_repeated_abilities(save: &mut Save, record: usize) -> Result<(), String> {
    let r = Record::read(save, record)?;
    let empty = tables::find_name(tables::AUTO_ABILITIES, "Empty").ok_or("no Empty entry")?;
    for i in (0..AUTO_ABILITY_SLOTS).filter(|&i| r.ability_repeated(i)) {
        set_auto_ability(save, record, i, empty)?;
    }
    Ok(())
}

// --- Keeping character, type, look and name in step (added in the port) ---------------------
//
// Every party weapon and armor piece belongs to one character, and the save's records agree on
// it: the look (appearance) codes are grouped by character and type, and the name index is the
// same slot in every character's table, weapons first (0..=73), then armor (74..). Checked against
// the fixture saves (see `fixture_looks_match_their_owner`). The `*_linked` setters below change
// one field and then move the others to the first value that fits, so a Tidus sword can't quietly
// sit on Wakka. Only the seven party members are linked; Seymour, the aeons and the Magus Sisters
// keep whatever they have, and so do looks outside the party ranges (Rifle, Kozuka and the like).

/// First name index of the armor half of each character's equipment table: Endless Road and its counterparts, for armor with
/// Break HP Limit and Break MP Limit. The game's name table (w_name.bin) gives them an armor look.
const FIRST_ARMOR_NAME: u8 = 74;

/// Low bytes (high byte 0x40) of each party member's looks, weapons then armor, in table order.
const PARTY_LOOKS: [(std::ops::RangeInclusive<u8>, std::ops::RangeInclusive<u8>); PARTY] = [
    (1..=8, 66..=70),   // Tidus: longswords (and Buster Sword), shields
    (11..=16, 71..=75), // Yuna: staffs, rings
    (21..=25, 76..=79), // Auron: katanas, bracers
    (31..=36, 80..=84), // Kimahri: spears, armlets
    (41..=46, 85..=89), // Wakka: blitzballs, armguards
    (51..=56, 90..=94), // Lulu: dolls, bangles
    (61..=65, 95..=98), // Rikku: claws, targes
];

/// The party member and type (true for armor) a look belongs to, if it is a party look.
fn look_owner(code: [u8; 2]) -> Option<(u8, bool)> {
    let [lo, hi] = code;
    if hi != 0x40 {
        return None;
    }
    PARTY_LOOKS.iter().enumerate().find_map(|(c, (w, a))| {
        if w.contains(&lo) {
            Some((c as u8, false))
        } else if a.contains(&lo) {
            Some((c as u8, true))
        } else {
            None
        }
    })
}

/// Look code (low, high) of the Buster Sword model. It sits in Tidus's weapon range, but the game
/// never gives it out and save-editing guides report crashes with it.
const BUSTER_SWORD: [u8; 2] = [8, 0x40];

/// Whether a look on party gear is a special model rather than one of the party's own weapon or
/// armor looks, so the game may hang in battle. In-game test on Steam: Tidus's sword with the
/// Knight Sword look (0x5062) soft-locked a battle after an attack; a Longsword look was fine.
/// "Nothing" (0) is not counted.
pub fn risky_look(code: [u8; 2]) -> bool {
    code != [0, 0] && (code == BUSTER_SWORD || look_owner(code).is_none())
}

/// How well a look fits a party member's weapon or armor, for ordering the Appearance list:
/// this character's looks for this type, other party looks, risky special models, then Nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LookFit {
    Own,
    OtherParty,
    Risky,
    NoLook,
}

pub fn look_fit(owner: u8, armor: bool, e: &Entry) -> LookFit {
    let m = e.memory_bytes();
    let code = [m[0], m.get(1).copied().unwrap_or(0)];
    if code == [0, 0] {
        LookFit::NoLook
    } else if risky_look(code) {
        LookFit::Risky
    } else if look_owner(code) == Some((owner, armor)) {
        LookFit::Own
    } else {
        LookFit::OtherParty
    }
}

/// The first look in the appearance list for a party member's weapons or armor.
fn first_look(owner: u8, armor: bool) -> Option<&'static Entry> {
    tables::EQUIPMENT_APPEARANCE.iter().find(|e| look_entry_owner(e) == Some((owner, armor)))
}

/// A party member's looks for weapons or armor, without those of the Brotherhood, the celestial weapon and the Buster
/// Sword. There are five, or four for Auron and Rikku. The first is the one of their simplest gear.
pub(crate) fn standard_looks(owner: u8, armor: bool) -> Vec<&'static Entry> {
    let celestial = look_for_name(owner, 0, [0, 0]).map(|e| e.name);
    let special = |e: &Entry| e.name == "Brotherhood" || e.memory_bytes() == BUSTER_SWORD || Some(e.name) == celestial;
    tables::EQUIPMENT_APPEARANCE.iter().filter(|e| look_entry_owner(e) == Some((owner, armor)) && !special(e)).collect()
}

/// Whether the name is an armor name, or None for "-" and anything outside the party tables.
fn name_is_armor(r: &Record) -> Option<bool> {
    let t = r.name_table()?;
    if r.raw[NAME + 1] == 0 || r.raw[NAME] as usize >= t.len() {
        return None;
    }
    Some(r.raw[NAME] >= FIRST_ARMOR_NAME)
}

/// The party member and type a look-table entry belongs to (see `look_owner`).
fn look_entry_owner(e: &Entry) -> Option<(u8, bool)> {
    let m = e.memory_bytes();
    (m.len() == 2).then(|| look_owner([m[0], m[1]])).flatten()
}

/// Whether an entry of a character's equipment table is armor (the second half of the table),
/// or None for the "-" (no name) entry at the end.
pub fn name_entry_is_armor(e: &Entry) -> Option<bool> {
    match e.code {
        [0x50, i] => Some(*i >= FIRST_ARMOR_NAME),
        _ => None,
    }
}

/// After a change, bring the look and the name in line with the record's character and type.
/// Returns true if anything was changed.
fn fix_look_and_name(save: &mut Save, record: usize) -> Result<bool, String> {
    let r = Record::read(save, record)?;
    let (owner, armor) = (r.owner(), r.is_armor());
    if owner as usize >= PARTY {
        return Ok(false);
    }
    let mut changed = false;
    if look_owner(r.appearance_code()).is_some_and(|l| l != (owner, armor)) {
        if let Some(e) = first_look(owner, armor) {
            set_appearance(save, record, e)?;
            changed = true;
        }
    }
    if name_is_armor(&r).is_some_and(|a| a != armor) {
        let t = r.name_table().expect("name_is_armor needs a table");
        set_name(save, record, &t[if armor { FIRST_ARMOR_NAME as usize } else { 0 }])?;
        changed = true;
    }
    Ok(changed)
}

/// Set the character; a look or name of the wrong character or type moves to the first that fits.
pub fn set_owner_linked(save: &mut Save, record: usize, character: u8) -> Result<bool, String> {
    set_owner(save, record, character)?;
    fix_look_and_name(save, record)
}

/// Set weapon or armor; a look or name of the other type moves to the first that fits.
pub fn set_armor_linked(save: &mut Save, record: usize, armor: bool) -> Result<bool, String> {
    set_armor(save, record, armor)?;
    fix_look_and_name(save, record)
}

/// Set the look. A party look on party gear also sets the character and type it belongs to
/// (and the name moves to the right half of the table if it has to).
pub fn set_appearance_linked(save: &mut Save, record: usize, e: &Entry) -> Result<bool, String> {
    if let Some((_, armor)) = look_entry_owner(e).filter(|_| Record::read(save, record).is_ok_and(|r| r.is_party())) {
        check_type_change(save, record, armor)?;
    }
    let r = Record::read(save, record)?;
    let Some((owner, armor)) = look_entry_owner(e).filter(|&l| r.is_party() && l != (r.owner(), r.is_armor())) else {
        set_appearance(save, record, e)?;
        return Ok(false);
    };
    // The owner goes first: it's the step that can be refused.
    set_owner(save, record, owner)?;
    set_appearance(save, record, e)?;
    set_armor(save, record, armor)?;
    fix_look_and_name(save, record)?;
    Ok(true)
}

/// The look a weapon name calls for, where the game ties the two together. Name 0 is the
/// celestial weapon (Caladbolg, Nirvana…), which has its own look, the last of the character's
/// weapon looks apart from the Buster Sword. Name 1 is the starting weapon (Brotherhood, Staff…), the first look. Any other
/// name keeps the current look, since in the game an item's look is its own byte and Customize
/// renames gear without changing it (the fixture saves have the same name on different looks);
/// only the celestial look is taken off a weapon that isn't the celestial.
fn look_for_name(owner: u8, name: u8, look: [u8; 2]) -> Option<&'static Entry> {
    let (weapons, _) = PARTY_LOOKS.get(owner as usize)?;
    let code = |lo: u8| tables::EQUIPMENT_APPEARANCE.iter().find(|e| e.code == [0x40, lo]);
    let celestial = weapons.clone().rfind(|&lo| [lo, 0x40] != BUSTER_SWORD)?;
    match name {
        0 => code(celestial),
        1 => code(*weapons.start()),
        n if n < FIRST_ARMOR_NAME && look == [celestial, 0x40] => code(*weapons.start()),
        _ => None,
    }
}

/// Set the name. A weapon name on armor (or the reverse) also switches the type, and the look
/// follows; a celestial or starting weapon gets its own look (see `look_for_name`).
pub fn set_name_linked(save: &mut Save, record: usize, e: &Entry) -> Result<bool, String> {
    if let Some(armor) = name_entry_is_armor(e).filter(|_| Record::read(save, record).is_ok_and(|r| r.is_party())) {
        check_type_change(save, record, armor)?;
    }
    set_name(save, record, e)?;
    let r = Record::read(save, record)?;
    if !r.is_party() {
        return Ok(false);
    }
    let mut moved = false;
    if name_is_armor(&r).is_some_and(|a| a != r.is_armor()) {
        set_armor(save, record, !r.is_armor())?;
        fix_look_and_name(save, record)?;
        moved = true;
    }
    let r = Record::read(save, record)?;
    if name_is_armor(&r) == Some(false) {
        if let Some(look) = look_for_name(r.owner(), r.raw[NAME], r.appearance_code()) {
            if look.memory_bytes() != r.appearance_code() {
                set_appearance(save, record, look)?;
                moved = true;
            }
        }
    }
    Ok(moved)
}

/// Java "Slot Occupied" checkbox (handler 8): it can only be changed when byte +3 is 0 and the
/// item is equipped on nobody.
pub fn can_toggle_occupied(r: &Record) -> bool {
    r.raw[3] == 0 && r.equipped_on() == NOBODY
}

/// Java Paste (action 47), net effect after the dialog's Apply.
///
/// The Java code builds a merged record: the clipboard, but keeping the target's own byte +3 and
/// "equipped on" (+6); if the target is in use (+3 != 0 or equipped) it also keeps the target's
/// type (+5) and marks it occupied; if +3 != 0 it keeps the owner (+4). Rule added in the port: a
/// worn target keeps its owner too, so it isn't left on a character it doesn't belong to. The dialog then writes the
/// merged values through its fields, which cover +0..=+1, bit 0 of +2, +4, +5, +6 and +8..=+21.
/// Bytes +3, +7 and the other bits of +2 keep the target's values.
///
/// Also added in the port: where the target keeps a character or type that isn't the clipboard's, a look or name of the
/// wrong one moves to the first that fits, as when the character is changed (`set_owner_linked`).
pub fn paste(save: &mut Save, record: usize, clip: &Record) -> Result<(), String> {
    let target = Record::read(save, record)?;
    let w = target.raw;
    let mut m = clip.raw;
    m[3] = w[3];
    m[EQUIPPED_ON] = w[EQUIPPED_ON];
    if w[3] != 0 || w[EQUIPPED_ON] != NOBODY {
        m[OCCUPIED] = 1;
        m[KIND] = w[KIND];
        m[OWNER] = w[OWNER];
    }
    let mut out = w;
    for i in [0, 1, 4, 5, 6] {
        out[i] = m[i];
    }
    out[8..].copy_from_slice(&m[8..]);
    out[OCCUPIED] = (w[OCCUPIED] & !1) | (m[OCCUPIED] & 1);
    save.set(record_offset(record), &out)?;
    if (out[OWNER], out[KIND]) != (clip.raw[OWNER], clip.raw[KIND]) {
        fix_look_and_name(save, record)?;
    }
    Ok(())
}

/// The first free party slot in the Java list order (Slot 1 onwards, never the fixed aeon /
/// Seymour / Magus Sisters records): not occupied, byte +3 clear and worn by nobody.
/// Returns its position in `list()`.
pub fn first_free_slot(save: &Save) -> Option<usize> {
    list().iter().position(|e| !e.fixed && Record::read(save, e.record).is_ok_and(|r| !r.occupied() && can_toggle_occupied(&r)))
}

/// Added in the port: copy an item into the first free slot with the Java Paste rules, so the new
/// record starts from real, valid game data. It isn't worn by anyone. Returns its position in
/// `list()`, or an error when every party slot is in use.
pub fn add_copy(save: &mut Save, clip: &Record) -> Result<usize, String> {
    let i = first_free_slot(save).ok_or(tr("every equipment slot is in use"))?;
    paste(save, list()[i].record, clip)?;
    Ok(i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{early, later, save, EARLY, LATER, KEYSPHERE_BEFORE, KEYSPHERE_AFTER};

    #[test]
    fn add_copy_fills_the_first_free_slot() {
        let mut s = later();
        let src = Record::read(&s, 4).unwrap(); // equipped on Yuna
        let i = first_free_slot(&s).unwrap();
        let rec = list()[i].record;
        let before = s.buf.clone();
        assert_eq!(add_copy(&mut s, &src).unwrap(), i);
        let r = Record::read(&s, rec).unwrap();
        assert!(r.occupied());
        assert_eq!(r.equipped_on(), 0xFF, "the copy isn't worn");
        assert_eq!(r.name_code(), src.name_code());
        assert_eq!(r.raw[AUTO_ABILITY..], src.raw[AUTO_ABILITY..]);
        let o = record_offset(rec);
        assert!((0..s.buf.len()).filter(|&b| s.buf[b] != before[b]).all(|b| (o..o + RECORD_LEN).contains(&b)));
        // The next free slot is further on.
        assert!(first_free_slot(&s).unwrap() > i);
    }

    /// The item bytes and the characters' record indexes tell the same story.
    fn assert_worn_gear_agrees(s: &Save) {
        for c in 0..crate::edit::CHARACTER_COUNT {
            for armor in [false, true] {
                let worn: Vec<u8> = (0..RECORDS)
                    .filter(|&i| {
                        let r = Record::read(s, i).unwrap();
                        r.occupied() && r.is_armor() == armor && r.equipped_on() as usize == c
                    })
                    .map(|i| i as u8)
                    .collect();
                let index = s.u8(worn_offset(c, armor)).unwrap();
                let expected = if index == NOBODY { vec![] } else { vec![index] };
                assert_eq!(worn, expected, "character {c}, armor {armor}");
            }
        }
    }

    fn free_item(s: &Save, owner: u8, armor: bool) -> usize {
        (0..RECORDS)
            .find(|&i| {
                let r = Record::read(s, i).unwrap();
                r.occupied() && r.owner() == owner && r.is_armor() == armor && r.equipped_on() == NOBODY
            })
            .unwrap()
    }

    #[test]
    fn no_real_item_has_odd_combat_values() {
        for f in [EARLY, LATER, KEYSPHERE_BEFORE, KEYSPHERE_AFTER] {
            let s = save(f);
            let mut all = (0..RECORDS).map(|i| Record::read(&s, i).unwrap()).filter(Record::occupied);
            assert!(all.all(|r| !r.odd_attack_or_critical() && !r.odd_formula() && !r.odd_zero_ability()));
        }
    }

    #[test]
    fn what_enemies_drop_is_not_odd() {
        let mut s = later();
        for (attack, critical) in [(18, 3), (16, 6), (16, 10)] {
            set_attack_power(&mut s, 0, attack).unwrap();
            set_critical(&mut s, 0, critical).unwrap();
            assert!(!Record::read(&s, 0).unwrap().odd_attack_or_critical(), "{attack} {critical}");
        }
        // The reset leaves a number the game gives alone.
        set_attack_power(&mut s, 0, 18).unwrap();
        set_critical(&mut s, 0, 7).unwrap();
        reset_attack_and_critical(&mut s).unwrap();
        let r = Record::read(&s, 0).unwrap();
        assert_eq!((r.raw[ATTACK_POWER], r.raw[CRITICAL]), (18, 3));
    }

    #[test]
    fn a_risky_attack_power_is_apart_from_the_odd_values() {
        let mut s = later();
        let seen = |s: &Save| (odd_items(s, Record::risky_attack).len(), odd_items(s, Record::odd_attack_or_critical).len());
        for (attack, critical, want) in [(199, 3, (0, 1)), (200, 3, (1, 0)), (255, 3, (1, 0)), (255, 50, (1, 1)), (16, 255, (0, 1))] {
            set_attack_power(&mut s, 0, attack).unwrap();
            set_critical(&mut s, 0, critical).unwrap();
            assert_eq!(seen(&s), want, "{attack} {critical}");
        }
        // Each reset does its own part.
        set_attack_power(&mut s, 0, 255).unwrap();
        reset_attack_and_critical(&mut s).unwrap();
        assert_eq!(seen(&s), (1, 0));
        reset_risky_attack(&mut s).unwrap();
        let r = Record::read(&s, 0).unwrap();
        assert_eq!((r.raw[ATTACK_POWER], r.raw[CRITICAL]), (NORMAL_ATTACK_POWER, NORMAL_CRITICAL));
    }

    #[test]
    fn odd_combat_values_are_found_and_reset() {
        let mut s = later();
        let before = s.buf.clone();
        for i in 0..3 {
            set_critical(&mut s, i, 100).unwrap();
            set_attack_power(&mut s, i, 99).unwrap();
            set_damage_formula(&mut s, i, 17).unwrap();
        }
        assert_eq!((odd_items(&s, Record::odd_attack_or_critical).len(), odd_items(&s, Record::odd_formula).len()), (3, 3));
        reset_attack_and_critical(&mut s).unwrap();
        reset_damage_formulas(&mut s).unwrap();
        assert_eq!(s.buf, before);
        set_damage_formula(&mut s, 0, 2).unwrap();
        let r = Record::read(&s, 0).unwrap();
        assert!(!r.odd_attack_or_critical() && !r.odd_formula(), "only a celestial formula is unexpected");
    }

    #[test]
    fn zeros_in_ability_slots_are_found_and_emptied() {
        let mut s = later();
        with_abilities(&mut s, 5, ["Sensor", "Empty", "Empty", "Empty"]);
        set_capacity(&mut s, 5, 4).unwrap();
        let before = s.buf.clone();
        with_abilities(&mut s, 5, ["Sensor", "Nothing", "Empty", "Nothing"]);
        let found = odd_items(&s, Record::odd_zero_ability);
        assert_eq!(found.iter().map(|e| e.record).collect::<Vec<_>>(), [5]);
        empty_zero_abilities(&mut s).unwrap();
        assert!(odd_items(&s, Record::odd_zero_ability).is_empty());
        assert!(s.buf == before);
    }

    #[test]
    fn real_saves_store_worn_gear_twice() {
        for f in [EARLY, LATER, KEYSPHERE_BEFORE, KEYSPHERE_AFTER] {
            assert_worn_gear_agrees(&save(f));
        }
    }

    #[test]
    fn equipping_updates_the_item_and_the_character() {
        for armor in [false, true] {
            let mut s = later();
            let before = s.buf.clone();
            let old = s.u8(worn_offset(0, armor)).unwrap() as usize;
            let new = free_item(&s, 0, armor);
            set_equipped_on(&mut s, new, 0).unwrap();
            assert_eq!(s.u8(worn_offset(0, armor)).unwrap() as usize, new);
            assert_eq!(Record::read(&s, new).unwrap().equipped_on(), 0);
            assert_eq!(Record::read(&s, old).unwrap().equipped_on(), NOBODY);
            assert_worn_gear_agrees(&s);
            let changed = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).count();
            assert_eq!(changed, 3, "only the two items and the character's index");
            set_equipped_on(&mut s, old, 0).unwrap();
            assert!(s.buf == before, "putting the old item back restores the save");
        }
    }

    #[test]
    fn armor_comes_off_but_a_weapon_must_be_replaced() {
        let mut s = later();
        let armor = s.u8(worn_offset(0, true)).unwrap() as usize;
        set_equipped_on(&mut s, armor, NOBODY).unwrap();
        assert_eq!(s.u8(worn_offset(0, true)).unwrap(), NOBODY);
        assert_worn_gear_agrees(&s);

        let before = s.buf.clone();
        let weapon = s.u8(worn_offset(0, false)).unwrap() as usize;
        assert!(set_equipped_on(&mut s, weapon, NOBODY).is_err());
        assert!(set_equipped_on(&mut s, weapon, 4).is_err());
        assert!(set_equipped_on(&mut s, armor, 18).is_err());
        let empty = list()[first_free_slot(&s).unwrap()].record;
        assert!(set_equipped_on(&mut s, empty, 0).is_err());
        // Worn gear can't change type, by any of the three ways to do it.
        assert!(set_armor_linked(&mut s, weapon, true).is_err());
        assert!(set_appearance_linked(&mut s, weapon, first_look(0, true).unwrap()).is_err());
        assert!(set_name_linked(&mut s, weapon, &tables::EQUIPMENT_TIDUS[FIRST_ARMOR_NAME as usize]).is_err());
        assert!(s.buf == before, "a refused edit writes nothing");
    }

    #[test]
    fn gear_is_only_worn_by_its_own_character() {
        for armor in [false, true] {
            let mut s = later();
            let before = s.buf.clone();
            let item = free_item(&s, 0, armor);
            assert!(set_equipped_on(&mut s, item, 4).is_err());
            assert!(s.buf == before, "a refused edit writes nothing");
        }
    }

    #[test]
    fn changing_the_owner_takes_worn_armor_off_but_keeps_a_worn_weapon() {
        let find = |n: &str| tables::find_name(tables::EQUIPMENT_APPEARANCE, n).unwrap();
        let start = later();
        let armor = start.u8(worn_offset(0, true)).unwrap() as usize;
        let weapon = start.u8(worn_offset(0, false)).unwrap() as usize;
        type Edit = fn(&mut Save, usize, &Entry) -> Result<(), String>;
        let edits: [Edit; 3] = [
            |s, rec, _| set_owner(s, rec, 4),
            |s, rec, _| set_owner_linked(s, rec, 4).map(|_| ()),
            |s, rec, look| set_appearance_linked(s, rec, look).map(|_| ()),
        ];
        for edit in edits {
            let mut s = start.clone();
            edit(&mut s, armor, first_look(4, true).unwrap()).unwrap();
            let r = Record::read(&s, armor).unwrap();
            assert_eq!((r.owner(), r.equipped_on()), (4, NOBODY));
            assert_eq!(s.u8(worn_offset(0, true)).unwrap(), NOBODY);
            assert_worn_gear_agrees(&s);

            let mut s = start.clone();
            assert!(edit(&mut s, weapon, find("Ball Standard")).is_err());
            assert!(s.buf == start.buf, "a refused edit writes nothing");
        }
        // Picking the owner it already has changes nothing.
        let mut s = start.clone();
        set_owner(&mut s, weapon, 0).unwrap();
        assert!(s.buf == start.buf);
    }

    #[test]
    fn an_item_worn_by_the_wrong_character_can_be_put_right() {
        // Tidus's worn weapon, marked as Wakka's.
        let mut s = later();
        let good = s.buf.clone();
        let weapon = s.u8(worn_offset(0, false)).unwrap() as usize;
        set_byte(&mut s, weapon, OWNER, 4).unwrap();
        set_owner(&mut s, weapon, 0).unwrap();
        assert!(s.buf == good, "giving it back to its wearer keeps it worn");
    }

    #[test]
    fn paste_keeps_the_owner_of_worn_gear() {
        let mut s = later();
        let worn = s.u8(worn_offset(0, false)).unwrap() as usize;
        assert_eq!(Record::read(&s, worn).unwrap().owner(), 0);
        let clip = Record::read(&s, free_item(&s, 4, false)).unwrap();
        for rec in [worn, s.u8(worn_offset(1, false)).unwrap() as usize] {
            let owner = Record::read(&s, rec).unwrap().owner();
            paste(&mut s, rec, &clip).unwrap();
            let r = Record::read(&s, rec).unwrap();
            assert_eq!((r.owner(), r.equipped_on()), (owner, owner));
            // Wakka's blitzball doesn't come along, nor would a shield.
            assert_eq!((look_owner(r.appearance_code()), name_is_armor(&r)), (Some((owner, false)), Some(false)));
            assert_eq!(r.raw[AUTO_ABILITY..], clip.raw[AUTO_ABILITY..]);
        }
        let shield = Record::read(&s, free_item(&s, 4, true)).unwrap();
        paste(&mut s, worn, &shield).unwrap();
        let r = Record::read(&s, worn).unwrap();
        assert_eq!((r.is_armor(), look_owner(r.appearance_code()), name_is_armor(&r)), (false, Some((0, false)), Some(false)));
        // The same character's item keeps its own look and name.
        let clip = Record::read(&s, free_item(&s, 0, false)).unwrap();
        paste(&mut s, worn, &clip).unwrap();
        let r = Record::read(&s, worn).unwrap();
        assert_eq!((r.appearance_code(), r.name_code()), (clip.appearance_code(), clip.name_code()));
        assert_worn_gear_agrees(&s);
    }

    #[test]
    fn equipping_repairs_a_save_with_only_the_item_byte_set() {
        let mut s = later();
        // What the editor used to write: the item's byte alone.
        let new = free_item(&s, 0, false);
        set_byte(&mut s, new, EQUIPPED_ON, 0).unwrap();
        set_equipped_on(&mut s, new, 0).unwrap();
        assert_worn_gear_agrees(&s);
    }

    #[test]
    fn fixture_looks_match_their_owner() {
        for s in [later(), early()] {
            for rec in 0..RECORDS {
                let r = Record::read(&s, rec).unwrap();
                if !r.occupied() || !r.is_party() {
                    continue;
                }
                assert_eq!(look_owner(r.appearance_code()), Some((r.owner(), r.is_armor())), "record {rec}: {:?}", r.raw);
                assert_eq!(name_is_armor(&r), Some(r.is_armor()), "record {rec}: {}", r.name());
            }
        }
        for c in 0..7 {
            for armor in [false, true] {
                let e = first_look(c, armor).unwrap();
                let m = e.memory_bytes();
                assert_eq!(look_owner([m[0], m[1]]), Some((c, armor)), "{}", e.name);
            }
        }
        assert_eq!(first_look(4, false).unwrap().name, "Ball Standard");
        // Every character's table splits into 74 weapons and then armor.
        assert_eq!(tables::EQUIPMENT_TIDUS[FIRST_ARMOR_NAME as usize].name, "Endless Road");
        for t in tables::EQUIPMENT_BY_CHARACTER {
            assert_eq!(t.iter().filter(|e| name_entry_is_armor(e) == Some(false)).count(), FIRST_ARMOR_NAME as usize);
            let last = t.len() - 1;
            assert_eq!((t[last].name, name_entry_is_armor(&t[last])), ("-", None));
            assert!(t[..last].iter().enumerate().all(|(i, e)| name_entry_is_armor(e) == Some(i >= FIRST_ARMOR_NAME as usize)));
        }
    }

    #[test]
    fn linked_edits_keep_character_type_and_look_together() {
        let mut s = later();
        let rec = (0..RECORDS).find(|&r| {
            let r = Record::read(&s, r).unwrap();
            r.occupied() && r.owner() == 0 && !r.is_armor()
        }).unwrap();
        let before = Record::read(&s, rec).unwrap();
        let name_before = before.raw[NAME];

        // Character first: Tidus's sword becomes a Wakka weapon with a blitzball look.
        assert!(set_owner_linked(&mut s, rec, 4).unwrap());
        let r = Record::read(&s, rec).unwrap();
        assert_eq!((r.owner(), r.is_armor()), (4, false));
        assert_eq!(look_owner(r.appearance_code()), Some((4, false)));
        assert_eq!(r.raw[NAME], name_before, "the same slot of Wakka's table");
        assert_eq!(r.raw[DAMAGE_FORMULA..APPEARANCE], before.raw[DAMAGE_FORMULA..APPEARANCE], "combat values stay");
        assert_eq!(r.raw[AUTO_ABILITY..], before.raw[AUTO_ABILITY..], "abilities stay");

        // Type: armor gets an armor look and an armor name.
        assert!(set_armor_linked(&mut s, rec, true).unwrap());
        let r = Record::read(&s, rec).unwrap();
        assert_eq!(look_owner(r.appearance_code()), Some((4, true)));
        assert_eq!(r.raw[NAME], FIRST_ARMOR_NAME);

        // Look: a Lulu doll makes it Lulu's weapon, with a weapon name.
        let doll = tables::find_name(tables::EQUIPMENT_APPEARANCE, "Doll Moomba").unwrap();
        assert!(set_appearance_linked(&mut s, rec, doll).unwrap());
        let r = Record::read(&s, rec).unwrap();
        assert_eq!((r.owner(), r.is_armor(), r.appearance_code()), (5, false, [53, 0x40]));
        assert_eq!(name_is_armor(&r), Some(false));

        // Name: an armor name switches the type and the look.
        let bangle = &tables::EQUIPMENT_LULU[80];
        assert!(set_name_linked(&mut s, rec, bangle).unwrap());
        let r = Record::read(&s, rec).unwrap();
        assert!(r.is_armor());
        assert_eq!(look_owner(r.appearance_code()), Some((5, true)));

        // A celestial name brings its look; an ordinary name takes the celestial look off again.
        assert!(set_name_linked(&mut s, rec, &tables::EQUIPMENT_LULU[0]).unwrap());
        let r = Record::read(&s, rec).unwrap();
        assert_eq!((r.is_armor(), r.appearance_code()), (false, [56, 0x40]), "Onion Knight");
        assert!(set_name_linked(&mut s, rec, &tables::EQUIPMENT_LULU[30]).unwrap());
        assert_eq!(Record::read(&s, rec).unwrap().appearance_code(), [51, 0x40]);
        assert_eq!(look_for_name(0, 0, [2, 0x40]).unwrap().name, "Caladbolg", "not the Buster Sword, which comes after it");
        // Another ordinary name keeps the look, as Customize does in the game.
        set_appearance(&mut s, rec, tables::find_name(tables::EQUIPMENT_APPEARANCE, "Doll Cactuar").unwrap()).unwrap();
        assert!(!set_name_linked(&mut s, rec, &tables::EQUIPMENT_LULU[31]).unwrap());
        assert_eq!(Record::read(&s, rec).unwrap().appearance_code(), [54, 0x40]);
        set_armor_linked(&mut s, rec, true).unwrap();

        // A special look is left alone and changes nobody.
        let rifle = tables::find_name(tables::EQUIPMENT_APPEARANCE, "Rifle").unwrap();
        assert!(!set_appearance_linked(&mut s, rec, rifle).unwrap());
        assert!(!set_owner_linked(&mut s, rec, 6).unwrap());
        assert_eq!(Record::read(&s, rec).unwrap().appearance_code(), [101, 0x40]);

        // Aeon gear is never moved to a party member.
        let sword = tables::find_name(tables::EQUIPMENT_APPEARANCE, "Brotherhood").unwrap();
        assert!(!set_appearance_linked(&mut s, 12, sword).unwrap());
        assert_eq!(Record::read(&s, 12).unwrap().owner(), 8);
    }

    #[test]
    fn capacity_is_stored_separately_from_the_abilities() {
        let s = later();
        let mut seen_spare = false;
        for rec in 0..RECORDS {
            let r = Record::read(&s, rec).unwrap();
            if r.occupied() {
                assert!(r.capacity() <= 4);
                seen_spare |= (r.capacity() as usize) > r.filled_abilities();
            }
        }
        assert!(seen_spare, "expected some gear with empty slots left over");
    }

    #[test]
    fn capacity_covers_the_filled_abilities() {
        let mut s = later();
        let ribbon = tables::find_name(tables::AUTO_ABILITIES, "Ribbon").unwrap();
        let empty = &tables::AUTO_ABILITIES[0];
        let rec = (0..RECORDS).find(|&r| Record::read(&s, r).unwrap().filled_abilities() == 0).unwrap();
        for i in 0..AUTO_ABILITY_SLOTS {
            set_auto_ability(&mut s, rec, i, empty).unwrap();
        }
        set_capacity(&mut s, rec, 0).unwrap();
        assert_eq!(Record::read(&s, rec).unwrap().capacity(), 0);
        // Adding an ability raises capacity to match.
        set_auto_ability(&mut s, rec, 0, ribbon).unwrap();
        set_auto_ability(&mut s, rec, 1, ribbon).unwrap();
        assert_eq!(Record::read(&s, rec).unwrap().capacity(), 2);
        // Capacity can't go below the filled count, but can go above it.
        set_capacity(&mut s, rec, 1).unwrap();
        assert_eq!(Record::read(&s, rec).unwrap().capacity(), 2);
        set_capacity(&mut s, rec, 4).unwrap();
        assert_eq!(Record::read(&s, rec).unwrap().capacity(), 4);
        // Clearing an ability leaves the slot empty; capacity stays.
        set_auto_ability(&mut s, rec, 1, empty).unwrap();
        assert_eq!(Record::read(&s, rec).unwrap().capacity(), 4);
    }

    fn ability(name: &str) -> &'static Entry {
        tables::find_name(tables::AUTO_ABILITIES, name).unwrap()
    }

    fn with_abilities(s: &mut Save, record: usize, names: [&str; AUTO_ABILITY_SLOTS]) -> Record {
        for (i, name) in names.into_iter().enumerate() {
            set_auto_ability(s, record, i, ability(name)).unwrap();
        }
        Record::read(s, record).unwrap()
    }

    #[test]
    fn repeated_abilities_are_found_and_emptied() {
        let mut s = later();
        let r = with_abilities(&mut s, 5, ["Sensor", "Piercing", "Sensor", "Sensor"]);
        assert_eq!([0, 1, 2, 3].map(|i| r.ability_repeated(i)), [false, false, true, true]);
        let code = |name| <[u8; 2]>::try_from(&ability(name).memory_bytes()[..]).unwrap();
        assert!(r.ability_elsewhere(1, code("Sensor")) && !r.ability_elsewhere(1, code("Piercing")) && r.ability_elsewhere(0, code("Piercing")));
        let before = s.buf.clone();
        empty_repeated_abilities(&mut s, 5).unwrap();
        let r = Record::read(&s, 5).unwrap();
        assert_eq!([0, 1, 2, 3].map(|i| r.auto_ability_code(i)), ["Sensor", "Piercing", "Empty", "Empty"].map(code));
        assert_eq!(r.capacity(), 4);
        let slots = record_offset(5) + AUTO_ABILITY + 4..record_offset(5) + RECORD_LEN;
        assert!((0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).all(|i| slots.contains(&i)));

        // "Empty" and "Nothing" can repeat.
        for name in ["Empty", "Nothing"] {
            let r = with_abilities(&mut s, 5, [name; 4]);
            assert!((0..AUTO_ABILITY_SLOTS).all(|i| !r.ability_repeated(i) && !r.ability_elsewhere(i, code(name))), "{name}");
        }
    }

    #[test]
    fn two_strengths_of_a_bonus_are_not_a_repeat() {
        let mut s = later();
        let r = with_abilities(&mut s, 5, ["Magic Def +5%", "Magic +3%", "Magic Def +10%", "Magic Def +5%"]);
        assert_eq!((0..AUTO_ABILITY_SLOTS).filter(|&i| r.ability_repeated(i)).collect::<Vec<_>>(), [3]);
        let r = with_abilities(&mut s, 5, ["Strength +3%", "Magic +3%", "Double AP", "Triple AP"]);
        assert!((0..AUTO_ABILITY_SLOTS).all(|i| !r.ability_repeated(i)));
    }

    /// The game puts two strengths of a bonus on one item, but never the same ability twice.
    #[test]
    fn real_saves_repeat_no_ability() {
        for f in [EARLY, LATER, KEYSPHERE_BEFORE, KEYSPHERE_AFTER] {
            let s = save(f);
            for rec in 0..RECORDS {
                let r = Record::read(&s, rec).unwrap();
                assert!(!r.occupied() || (0..AUTO_ABILITY_SLOTS).all(|i| !r.ability_repeated(i)), "record {rec}");
            }
        }
    }

    #[test]
    fn endless_road_is_an_armor_name() {
        let mut s = later();
        let rec = (0..RECORDS).find(|&r| {
            let r = Record::read(&s, r).unwrap();
            r.occupied() && r.is_party() && r.is_armor() && r.equipped_on() == NOBODY
        }).unwrap();
        let before = Record::read(&s, rec).unwrap();
        assert!(!set_name_linked(&mut s, rec, &before.name_table().unwrap()[74]).unwrap(), "only the name changes");
        let r = Record::read(&s, rec).unwrap();
        assert!(r.is_armor());
        assert_eq!((r.raw[NAME], r.appearance_code()), (74, before.appearance_code()));
    }

    #[test]
    fn fixture_gear_matches_its_type() {
        for s in [later(), early()] {
            for rec in 0..RECORDS {
                let r = Record::read(&s, rec).unwrap();
                for i in 0..AUTO_ABILITY_SLOTS {
                    assert!(!r.occupied() || !r.ability_mismatch(i), "record {rec} slot {i}: {:?}", r.auto_ability_code(i));
                }
            }
        }
    }

    #[test]
    fn list_matches_the_java_order() {
        let l = list();
        assert_eq!(l.len(), 200);
        assert_eq!((l[11].record, l[12].record, l[177].record), (11, 34, 199));
        assert_eq!(l[178].label, "Seymour Weapon");
        assert_eq!(l[178].record, 26);
        assert_eq!(l[180].record, 12); // Valefor Weapon at 264
        let mut recs: Vec<usize> = l.iter().map(|e| e.record).collect();
        recs.sort();
        assert_eq!(recs, (0..200).collect::<Vec<_>>(), "every record appears exactly once");
    }

    #[test]
    fn real_save_records_decode() {
        let s = later();
        let r0 = Record::read(&s, 0).unwrap();
        assert!(r0.occupied());
        assert_eq!((r0.owner(), r0.is_armor(), r0.equipped_on()), (4, true, 0xFF));
        assert_eq!(r0.name(), tables::EQUIPMENT_WAKKA[0x9c].name);

        // Fixed aeon records name themselves after the owner.
        let valefor = Record::read(&s, 12).unwrap();
        assert_eq!(valefor.name(), "Valefor Weapon");
        assert_eq!(Record::read(&s, 13).unwrap().name(), "Valefor Armor");
        assert_eq!(Record::read(&s, 26).unwrap().name(), "Seymour Weapon");

        // Every occupied party record resolves through the tables.
        for r in (0..12).chain(34..200) {
            let rec = Record::read(&s, r).unwrap();
            if rec.occupied() {
                assert!(!rec.name().starts_with("Unknown"), "record {r}: {:?}", rec.raw);
                for i in 0..4 {
                    assert!(
                        tables::find_memory(tables::AUTO_ABILITIES, &rec.auto_ability_code(i)).is_some(),
                        "record {r} ability {i}: {:?}",
                        rec.auto_ability_code(i)
                    );
                }
            }
        }
    }

    #[test]
    fn edits_touch_only_their_bytes() {
        let mut s = later();
        let before = s.buf.clone();
        let ribbon = tables::find_name(tables::AUTO_ABILITIES, "Ribbon").unwrap();
        set_auto_ability(&mut s, 5, 3, ribbon).unwrap();
        set_attack_power(&mut s, 5, 99).unwrap();
        let o = record_offset(5);
        let changed: Vec<usize> = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).collect();
        assert!(changed.iter().all(|&i| [o + ATTACK_POWER, o + CAPACITY, o + 20, o + 21].contains(&i)), "{changed:?}");
        let r = Record::read(&s, 5).unwrap();
        assert_eq!(r.auto_ability_code(3), [0x80, 0x80]);
        assert_eq!(r.raw[ATTACK_POWER], 99);
    }

    #[test]
    fn paste_follows_the_java_rules() {
        let mut s = later();
        // Paste an unequipped record onto a free one: everything but +3, +7 comes across.
        let a = Record::read(&s, 3).unwrap();
        paste(&mut s, 40, &a).unwrap();
        let b = Record::read(&s, 40).unwrap();
        for i in (0..22).filter(|i| ![3, 7].contains(i)) {
            assert_eq!(b.raw[i], a.raw[i], "byte +{i}");
        }
        // Paste onto an equipped record (record 4 is equipped on Yuna): keeps +3, owner, type, wearer.
        let before = Record::read(&s, 4).unwrap();
        paste(&mut s, 4, &a).unwrap();
        let after = Record::read(&s, 4).unwrap();
        assert_eq!(after.raw[3], before.raw[3]);
        assert_eq!(after.raw[7], before.raw[7]);
        assert_eq!((after.owner(), after.raw[KIND], after.equipped_on()), (before.owner(), before.raw[KIND], before.equipped_on()));
        assert_eq!(after.raw[ATTACK_POWER], a.raw[ATTACK_POWER]);
        assert!(after.occupied());
        assert!(paste(&mut s, 200, &a).is_err());
        assert!(!can_toggle_occupied(&before));
    }

    #[test]
    fn look_fit_groups() {
        let find = |n: &str| tables::find_name(tables::EQUIPMENT_APPEARANCE, n).unwrap();
        assert_eq!(look_fit(0, false, find("Longsword Blue")), LookFit::Own);
        assert_eq!(look_fit(0, false, find("Caladbolg")), LookFit::Own);
        assert_eq!(look_fit(0, false, find("Buster Sword")), LookFit::Risky);
        assert_eq!(look_fit(0, false, find("Samurai Sword")), LookFit::Risky);
        assert_eq!(look_fit(0, true, find("Longsword Blue")), LookFit::OtherParty);
        assert_eq!(look_fit(0, false, find("Doll Moogle")), LookFit::OtherParty);
        assert_eq!(look_fit(0, false, find("Knight Sword")), LookFit::Risky);
        assert_eq!(look_fit(0, false, find("Rifle")), LookFit::Risky);
        assert_eq!(look_fit(0, false, find("Nothing")), LookFit::NoLook);
        // Nothing the game itself wrote in the fixtures is flagged.
        let s = later();
        for rec in 0..RECORDS {
            let r = Record::read(&s, rec).unwrap();
            assert!(!r.occupied() || !r.is_party() || !risky_look(r.appearance_code()), "record {rec}");
        }
    }

}
