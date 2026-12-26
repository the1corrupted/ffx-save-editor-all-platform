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
use crate::schema;
use crate::sphere::PARTY;
use crate::tables::{self, Entry};
use crate::translate::tr;

pub const BASE: usize = schema::GEAR_NAME.offset;
pub const RECORD_LEN: usize = schema::GEAR_NAME.rows[0].1;
pub const RECORDS: usize = schema::GEAR_NAME.rows[0].0;

// Where each value is within a record.
pub const NAME: usize = 0;
pub const OCCUPIED: usize = schema::GEAR_OCCUPIED.offset - BASE;
pub const OWNER: usize = schema::GEAR_OWNER.offset - BASE;
pub const KIND: usize = schema::GEAR_ARMOR.offset - BASE;
pub const EQUIPPED_ON: usize = schema::GEAR_EQUIPPED_ON.offset - BASE;
pub const DAMAGE_FORMULA: usize = schema::GEAR_FORMULA.offset - BASE;
pub const ATTACK_POWER: usize = schema::GEAR_ATTACK_POWER.offset - BASE;
pub const CRITICAL: usize = schema::GEAR_CRITICAL.offset - BASE;
pub const CAPACITY: usize = schema::GEAR_CAPACITY.offset - BASE;
pub const APPEARANCE: usize = schema::GEAR_LOOK.offset - BASE;
pub const AUTO_ABILITY: usize = schema::GEAR_ABILITIES.offset - BASE;
pub const AUTO_ABILITY_SLOTS: usize = schema::GEAR_ABILITIES.rows[1].0;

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

/// Whether "equipped on" can be set to this value: the item's own character, or `NOBODY`. Every
/// worn item in the real saves is worn by its own character.
pub fn can_equip_on(r: &Record, character: u8) -> bool {
    character == NOBODY || character == r.owner()
}

/// Where a character's block stores the record index of the weapon or armor they wear.
pub fn worn_offset(character: usize, armor: bool) -> usize {
    schema::WORN.at_place(character, armor as usize)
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
#[path = "../tests/unit/equipment.rs"]
mod tests;
