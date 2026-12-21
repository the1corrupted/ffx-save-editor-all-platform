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

use crate::save::Save;
use crate::tables::{self, Entry};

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

pub fn record_offset(record: usize) -> usize {
    BASE + RECORD_LEN * record
}

/// One row of the Java equipment list: its label and which raw record it edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListEntry {
    pub label: String,
    pub record: usize,
    /// True for the 22 fixed aeon / Seymour / Magus Sisters records.
    pub fixed: bool,
}

/// The 200 entries in the Java editor's order.
pub fn list() -> Vec<ListEntry> {
    let mut v = Vec::with_capacity(RECORDS);
    for n in 0..12 {
        v.push(ListEntry { label: format!("Slot {}", n + 1), record: n, fixed: false });
    }
    for n in 12..178 {
        v.push(ListEntry { label: format!("Slot {}", n + 1), record: n + 22, fixed: false });
    }
    let named: [(&str, usize); 22] = [
        ("Seymour Weapon", 572), ("Seymour Armor", 594), ("Valefor Weapon", 264), ("Valefor Armor", 286),
        ("Ifrit Weapon", 308), ("Ifrit Armor", 330), ("Ixion Weapon", 352), ("Ixion Armor", 374),
        ("Shiva Weapon", 396), ("Shiva Armor", 418), ("Bahamut Weapon", 440), ("Bahamut Armor", 462),
        ("Anima Weapon", 484), ("Anima Armor", 506), ("Yojimbo Weapon", 528), ("Yojimbo Armor", 550),
        ("Cindy Weapon", 616), ("Cindy Armor", 638), ("Sandy Weapon", 660), ("Sandy Armor", 682),
        ("Mindy Weapon", 704), ("Mindy Armor", 726),
    ];
    for (label, rel) in named {
        v.push(ListEntry { label: label.to_string(), record: rel / RECORD_LEN, fixed: true });
    }
    v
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

    pub fn occupied(&self) -> bool {
        self.raw[OCCUPIED] & 1 == 1
    }
    pub fn owner(&self) -> u8 {
        self.raw[OWNER]
    }
    pub fn is_armor(&self) -> bool {
        self.raw[KIND] != 0
    }
    pub fn equipped_on(&self) -> u8 {
        self.raw[EQUIPPED_ON]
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
    /// How many of the four ability slots hold something other than "Empty".
    pub fn filled_abilities(&self) -> usize {
        (0..AUTO_ABILITY_SLOTS)
            .filter(|&i| tables::find_memory(tables::AUTO_ABILITIES, &self.auto_ability_code(i)).map_or(true, |e| e.name != "Empty"))
            .count()
    }

    /// Slot `i` holds an ability that doesn't belong on this item's type (a weapon ability on
    /// armor or the reverse). Gear of Seymour, the aeons and the Magus Sisters (owner 7 and up)
    /// is never flagged, since it doesn't follow the party's rules.
    pub fn ability_mismatch(&self, i: usize) -> bool {
        self.owner() < 7 && !crate::ability_types::fits(crate::ability_types::kind_of_memory(self.auto_ability_code(i)), self.is_armor())
    }

    /// The equipment table for this record's owner, if the owner is one of the seven party members.
    pub fn name_table(&self) -> Option<&'static [Entry]> {
        tables::EQUIPMENT_BY_CHARACTER.get(self.owner() as usize).copied()
    }

    /// Display name, following `ItemDisplayLabel.c()` for type 2.
    pub fn name(&self) -> String {
        let owner = self.owner();
        if owner <= 6 {
            if self.raw[NAME + 1] == 0 {
                return "-".into();
            }
            return match self.name_table().and_then(|t| t.get(self.raw[NAME] as usize)) {
                Some(e) => e.name.to_string(),
                None => format!("Unknown ({:#04x})", self.raw[NAME]),
            };
        }
        let who = tables::find_id(tables::PARTY_MEMBERS, owner).map(|e| e.name).unwrap_or("?");
        format!("{who} {}", if self.is_armor() { "Armor" } else { "Weapon" })
    }
}

fn set_byte(save: &mut Save, record: usize, field: usize, v: u8) -> Result<(), String> {
    save.set(record_offset(record) + field, &[v])
}

pub fn set_occupied(save: &mut Save, record: usize, on: bool) -> Result<(), String> {
    save.set_bit(record_offset(record) + OCCUPIED, 0, on)
}
pub fn set_owner(save: &mut Save, record: usize, character: u8) -> Result<(), String> {
    set_byte(save, record, OWNER, character)
}
pub fn set_armor(save: &mut Save, record: usize, armor: bool) -> Result<(), String> {
    set_byte(save, record, KIND, armor as u8)
}
pub fn set_equipped_on(save: &mut Save, record: usize, character: u8) -> Result<(), String> {
    set_byte(save, record, EQUIPPED_ON, character)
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
/// Set the capacity (0..=4). Rule added in the port (Java let it go below the abilities): it
/// never goes below the number of filled ability slots.
pub fn set_capacity(save: &mut Save, record: usize, v: u8) -> Result<(), String> {
    let filled = Record::read(save, record)?.filled_abilities() as u8;
    set_byte(save, record, CAPACITY, v.min(4).max(filled))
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

/// Java "Slot Occupied" checkbox (handler 8): it can only be changed when byte +3 is 0 and the
/// item is equipped on nobody.
pub fn can_toggle_occupied(r: &Record) -> bool {
    r.raw[3] == 0 && r.equipped_on() == 0xFF
}

/// Java Paste (action 47), net effect after the dialog's Apply.
///
/// The Java code builds a merged record: the clipboard, but keeping the target's own byte +3 and
/// "equipped on" (+6); if the target is in use (+3 != 0 or equipped) it also keeps the target's
/// type (+5) and marks it occupied; if +3 != 0 it keeps the owner (+4). The dialog then writes the
/// merged values through its fields, which cover +0..=+1, bit 0 of +2, +4, +5, +6 and +8..=+21.
/// Bytes +3, +7 and the other bits of +2 keep the target's values.
pub fn paste(save: &mut Save, record: usize, clip: &Record) -> Result<(), String> {
    let target = Record::read(save, record)?;
    let w = target.raw;
    let mut m = clip.raw;
    m[3] = w[3];
    m[EQUIPPED_ON] = w[EQUIPPED_ON];
    if w[3] != 0 || w[EQUIPPED_ON] != 0xFF {
        m[OCCUPIED] = 1;
        m[KIND] = w[KIND];
    }
    if w[3] != 0 {
        m[OWNER] = w[OWNER];
    }
    let mut out = w;
    for i in [0, 1, 4, 5, 6] {
        out[i] = m[i];
    }
    out[8..].copy_from_slice(&m[8..]);
    out[OCCUPIED] = (w[OCCUPIED] & !1) | (m[OCCUPIED] & 1);
    save.set(record_offset(record), &out)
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
    let i = first_free_slot(save).ok_or("every equipment slot is in use")?;
    paste(save, list()[i].record, clip)?;
    Ok(i)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn later() -> Save {
        Save::from_bytes(&include_bytes!("../tests/fixtures/ffx_012")[..25848]).unwrap()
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
        let ribbon = tables::AUTO_ABILITIES.iter().find(|e| e.name == "Ribbon").unwrap();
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

    #[test]
    fn fixture_gear_matches_its_type() {
        for s in [later(), Save::from_bytes(&include_bytes!("../tests/fixtures/ffx_000.work")[..25848]).unwrap()] {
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
        let ribbon = tables::AUTO_ABILITIES.iter().find(|e| e.name == "Ribbon").unwrap();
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
}
