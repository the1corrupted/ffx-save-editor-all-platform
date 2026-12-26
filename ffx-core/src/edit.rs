//! Typed editing operations on a decoded save, built on the generated tables and flags.
//! No UI code lives here, so everything is unit-testable (and checked against real saves).
//!
//! Offsets and limits come from the original Java editor; those marked "verified" were also
//! checked against two genuine Steam saves (see `tests/fixtures`).

use crate::flags::{Flag, CHARACTER_STRIDE, OVERDRIVE_MODE_FLAGS};
use crate::item_groups;
use crate::overdrives;
use crate::save::Save;
use crate::sphere::PARTY;
use crate::stat_caps::{HP_CAP_BREAK, MP_CAP_BREAK};
use crate::tables::{self, Entry};
use crate::translate::tr;

/// A little-endian integer field. For per-character fields `offset` is Tidus's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    pub label: &'static str,
    pub offset: usize,
    pub size: usize,
    /// Highest value the editor allows.
    pub max: u32,
}

impl Stat {
    /// The label without "Base": "HP" for "Base HP". In the user's language, so only for display.
    pub fn short(&self) -> &'static str {
        tr(self.label.trim_start_matches("Base "))
    }
}

const fn stat(label: &'static str, offset: usize, size: usize, max: u32) -> Stat {
    Stat { label, offset, size, max }
}

/// The characters' English names, in save order.
pub const CHARACTERS: [&str; 18] = {
    let mut names = [""; 18];
    let mut ch = 0;
    while ch < names.len() {
        names[ch] = tables::PARTY_MEMBERS[ch].name;
        ch += 1;
    }
    names
};
pub const CHARACTER_COUNT: usize = CHARACTERS.len();
/// Places in `CHARACTERS`.
pub const TIDUS: usize = 0;
pub const YUNA: usize = 1;
pub const AURON: usize = 2;
pub const KIMAHRI: usize = 3;
pub const WAKKA: usize = 4;
pub const LULU: usize = 5;
pub const RIKKU: usize = 6;
pub const SEYMOUR: usize = 7;
pub const VALEFOR: usize = 8;
pub const SHIVA: usize = 11;
pub const YOJIMBO: usize = 14;
pub const CINDY: usize = 15;

/// What a character knows: one bit for each ability (`flags::CHARACTER_ABILITIES`), from Tidus's first byte.
pub const ABILITIES_OFFSET: usize = 22090;
pub const ABILITIES_LEN: usize = 12;
/// Effects of the abilities on what a character wears, right after what they know.
pub const EFFECTS_OFFSET: usize = ABILITIES_OFFSET + ABILITIES_LEN;

/// How full the overdrive gauge is. Aeons have a lower limit, see `overdrive_gauge_max`.
pub const OVERDRIVE_GAUGE: Stat = stat("Overdrive Gauge", 22085, 1, 100);
/// The full gauge, which the game stores beside it. No save has another one than `overdrive_gauge_max`, but the game keeps an
/// edited one through a battle and saving. Java let it be edited, as `write_gauge_max` does.
pub const OVERDRIVE_GAUGE_MAX: Stat = stat("Overdrive Gauge Max", 22086, 1, 255);

/// What the game stores as `OVERDRIVE_GAUGE_MAX`: 100, or 20 for an aeon (the same in every save checked).
/// Every overdrive costs that much too, by the game's own command table.
pub fn overdrive_gauge_max(ch: usize) -> u32 {
    if ch < FIRST_AEON { 100 } else { 20 }
}

/// Where the characters' numbers start. Each has `CHARACTER_STRIDE` bytes.
pub const CHARACTERS_OFFSET: usize = 22032;
pub const SPHERE_LEVEL: Stat = stat("Sphere Level", 22087, 1, 99);
/// Java shows this as the "/ n" after Sphere Level.
pub const SPHERE_LEVELS_USED: Stat = stat("Sphere Levels Used", 22088, 1, 255);
pub const ABILITY_POINTS: Stat = stat("Ability Points", 22052, 4, 999_999);
pub const ENEMIES_DEFEATED: Stat = stat("Enemies Defeated", 22112, 4, 999_999);
pub const TOTAL_AP: Stat = stat("Total AP Earned", 22048, 4, 999_999_999);

pub const CURRENT_HP: Stat = stat("Current HP", 22056, 4, HP_CAP_BREAK);
pub const CURRENT_MP: Stat = stat("Current MP", 22060, 4, MP_CAP_BREAK);
pub const BASE_HP: Stat = stat("Base HP", CHARACTERS_OFFSET, 4, HP_CAP_BREAK);
pub const BASE_MP: Stat = stat("Base MP", 22036, 4, MP_CAP_BREAK);
pub const STRENGTH: Stat = stat("Strength", 22040, 1, 255);
pub const DEFENSE: Stat = stat("Defense", 22041, 1, 255);
pub const MAGIC: Stat = stat("Magic", 22042, 1, 255);
pub const MAGIC_DEFENSE: Stat = stat("Magic Defense", 22043, 1, 255);
pub const AGILITY: Stat = stat("Agility", 22044, 1, 255);
pub const LUCK: Stat = stat("Luck", 22045, 1, 255);
pub const EVASION: Stat = stat("Evasion", 22046, 1, 255);
pub const ACCURACY: Stat = stat("Accuracy", 22047, 1, 255);

pub const POISON_DAMAGE: Stat = stat("Poison Damage %", 22083, 1, 255);

/// Per-character numbers (verified: base HP/MP and the eight base stats match the game's
/// published starting values), in the order the editor shows them. `STAT_GROUPS` splits them up.
pub static CHARACTER_STATS: &[Stat] = &[
    CURRENT_HP,
    CURRENT_MP,
    OVERDRIVE_GAUGE,
    BASE_HP,
    BASE_MP,
    STRENGTH,
    DEFENSE,
    MAGIC,
    MAGIC_DEFENSE,
    AGILITY,
    LUCK,
    EVASION,
    ACCURACY,
    SPHERE_LEVEL,
    SPHERE_LEVELS_USED,
    ABILITY_POINTS,
    TOTAL_AP,
    stat("Battles Fought", 22108, 4, 999_999),
    ENEMIES_DEFEATED,
    stat("Times Knocked Out", 22116, 4, 999_999),
    stat("Overdrives Charged", 22120, 4, 999_999),
    POISON_DAMAGE,
];

/// Base HP to Accuracy: the stats the sphere grid adds to. `max` is the game's highest limit.
pub static BASE_STATS: &[Stat] = CHARACTER_STATS.split_at(3).1.split_at(10).0;

/// `CHARACTER_STATS` as shown, with a divider between: the current values, base HP and MP, the other base stats, the rest.
pub static STAT_GROUPS: [&[Stat]; 4] = [CHARACTER_STATS.split_at(3).0, BASE_STATS.split_at(2).0, BASE_STATS.split_at(2).1, CHARACTER_STATS.split_at(13).1];

/// Affection toward Tidus, 4 bytes per character from offset 108 (Java "Affection:" field).
/// The Java field passes a special mode (-2) whose code we don't have; the 4-byte stride is
/// inferred from the real saves (Yuna 12, Wakka 10, Lulu 12, Rikku 8 in the later save).
pub const AFFECTION_OFFSET: usize = 108;
pub const AFFECTION_CHARACTERS: usize = PARTY;

fn affection_offset(ch: usize) -> Result<usize, String> {
    if ch >= AFFECTION_CHARACTERS {
        return Err("affection is only stored for the seven party members".into());
    }
    Ok(AFFECTION_OFFSET + 4 * ch)
}

pub fn affection(save: &Save, ch: usize) -> Result<u32, String> {
    save.uint(affection_offset(ch)?, 4)
}

pub fn set_affection(save: &mut Save, ch: usize, v: u32) -> Result<(), String> {
    save.set_uint(affection_offset(ch)?, 4, v)
}

pub const ACTIVATION_OFFSET: usize = 22072;
/// Values of the activation byte (`tables::ACTIVATION`).
pub const ENABLED: u8 = 17;
pub const DISABLED: u8 = 16;
pub const INACTIVATED: u8 = 0;
pub const OVERDRIVE_MODE_OFFSET: usize = 22084;
/// First byte of the overdrive modes learned, one bit per mode id.
pub(crate) const OVERDRIVE_MODE_FLAGS_OFFSET: usize = 22164;

pub fn char_offset(base: usize, ch: usize) -> usize {
    base + CHARACTER_STRIDE * ch
}

pub fn read_stat(save: &Save, s: &Stat, ch: usize) -> Result<u32, String> {
    save.uint(char_offset(s.offset, ch), s.size)
}

/// Highest value the editor allows for this character.
pub fn stat_limit(s: &Stat, ch: usize) -> u32 {
    if *s == OVERDRIVE_GAUGE { overdrive_gauge_max(ch) } else { s.max }
}

/// Write a per-character stat, clamped to its limit. Returns the stored value.
pub fn write_stat(save: &mut Save, s: &Stat, ch: usize, v: u32) -> Result<u32, String> {
    let v = v.min(stat_limit(s, ch));
    save.set_uint(char_offset(s.offset, ch), s.size, v)?;
    Ok(v)
}

/// Write the overdrive gauge, up to the maximum stored beside it instead of the game's. Returns the stored value.
pub fn write_gauge(save: &mut Save, ch: usize, v: u32) -> Result<u32, String> {
    let v = v.min(read_stat(save, &OVERDRIVE_GAUGE_MAX, ch)?);
    save.set_uint(char_offset(OVERDRIVE_GAUGE.offset, ch), OVERDRIVE_GAUGE.size, v)?;
    Ok(v)
}

/// Write the overdrive gauge's maximum. It is at least 1, in case the game divides by it. The gauge itself stays, even
/// over the maximum, until `fix_gauges`: a number being typed starts with its first digit. Returns the stored value.
pub fn write_gauge_max(save: &mut Save, ch: usize, v: u32) -> Result<u32, String> {
    write_stat(save, &OVERDRIVE_GAUGE_MAX, ch, v.max(1))
}

/// An overdrive gauge the game would never store: over its maximum, or with an edited maximum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WrongGauge {
    pub ch: usize,
    /// (gauge, maximum) as stored.
    pub stored: (u32, u32),
    /// The same after `fix_gauges`.
    pub fixed: (u32, u32),
}

impl WrongGauge {
    /// Over its own maximum, or without one. Otherwise only the maximum was edited.
    pub fn is_over(&self) -> bool {
        self.stored.0 > self.stored.1 || self.stored.1 == 0
    }

    /// The maximum is less than an overdrive costs, so the gauge can never pay for one: the game skips the turn.
    pub fn is_short(&self) -> bool {
        self.stored.1 < self.fixed.1
    }
}

/// Everyone whose overdrive gauge or its maximum is wrong. A gauge that isn't full is fine.
pub fn wrong_gauges(save: &Save) -> Vec<WrongGauge> {
    let wrong = |ch: usize| {
        let stored = (read_stat(save, &OVERDRIVE_GAUGE, ch).ok()?, read_stat(save, &OVERDRIVE_GAUGE_MAX, ch).ok()?);
        let max = overdrive_gauge_max(ch);
        let fixed = (stored.0.min(max), max);
        (stored != fixed).then_some(WrongGauge { ch, stored, fixed })
    };
    (0..CHARACTER_COUNT).filter_map(wrong).collect()
}

/// Set all `wrong_gauges` right, and return them.
pub fn fix_gauges(save: &mut Save) -> Result<Vec<WrongGauge>, String> {
    let list = wrong_gauges(save);
    for w in &list {
        write_gauge_max(save, w.ch, w.fixed.1)?;
        write_gauge(save, w.ch, w.fixed.0)?;
    }
    Ok(list)
}

/// Per-character flag (abilities, overdrive modes): `flag.offset` is Tidus's.
/// Setting one of Lulu's spells sets its Fury too (see `overdrives`).
pub fn character_flag(save: &Save, f: &Flag, ch: usize) -> Result<bool, String> {
    save.bit(char_offset(f.offset, ch), f.bit)
}

pub fn set_character_flag(save: &mut Save, f: &Flag, ch: usize, on: bool) -> Result<(), String> {
    save.set_bit(char_offset(f.offset, ch), f.bit, on)?;
    if ch == LULU { overdrives::follow_spell(save, f, on) } else { Ok(()) }
}

/// 18 consecutive bytes giving the character id in each party-order slot (0xFF = nobody). Only `actions::set_party`
/// changes them.
pub const PARTY_ORDER_OFFSET: usize = 15768;
/// An empty party-order slot.
pub const NOBODY: u8 = 0xFF;

/// Character id in a party-order slot (0xFF = nobody).
pub fn party_member(save: &Save, slot: usize) -> Result<u8, String> {
    save.u8(PARTY_ORDER_OFFSET + slot)
}

/// Whether a party-order slot holds someone who is in an earlier slot already.
pub fn party_member_repeated(save: &Save, slot: usize) -> bool {
    party_member(save, slot).is_ok_and(|id| id != NOBODY && (0..slot).any(|i| party_member(save, i) == Ok(id)))
}

/// Whether the party order lists this character for a slot without Override. An empty slot takes the main characters and
/// Seymour, who are enabled when they are picked. A filled one only takes main characters who are enabled already.
pub fn can_join_party(save: &Save, slot: usize, id: u8) -> bool {
    let ch = id as usize;
    let fits = if party_member(save, slot) == Ok(NOBODY) { ch <= SEYMOUR } else { ch < SEYMOUR && activation(save, ch) == Ok(ENABLED) };
    fits && !in_other_party_slot(save, slot, id)
}

/// How many party-order slots to show without Override: up to the last one that holds someone, and an empty one after it
/// as long as a main character or Seymour isn't in the party.
pub fn party_slots_shown(save: &Save) -> usize {
    let used = (0..CHARACTER_COUNT).rev().find(|&i| party_member(save, i) != Ok(NOBODY)).map_or(0, |last| last + 1);
    let missing = (0..=SEYMOUR).any(|ch| (0..CHARACTER_COUNT).all(|i| party_member(save, i) != Ok(ch as u8)));
    (used + missing as usize).min(CHARACTER_COUNT)
}

/// Whether the party order lists Nobody for a slot. The first slot is never empty in a real save.
pub fn can_empty_party_slot(slot: usize) -> bool {
    slot != 0
}

/// Whether two party-order slots can change places: both hold someone, and not the same one.
pub fn can_swap_party_slots(save: &Save, a: usize, b: usize) -> bool {
    matches!((party_member(save, a), party_member(save, b)), (Ok(a), Ok(b)) if a != b && a != NOBODY && b != NOBODY)
}

/// Who a party-order slot offers to change places with: the rest of the party. With two members or fewer the button
/// between their slots is enough.
pub fn party_swaps(save: &Save, slot: usize) -> Vec<u8> {
    let filled = (0..CHARACTER_COUNT).filter(|&i| party_member(save, i) != Ok(NOBODY)).count();
    if filled <= 2 {
        return vec![];
    }
    (0..CHARACTER_COUNT).filter(|&i| can_swap_party_slots(save, slot, i)).filter_map(|i| party_member(save, i).ok()).collect()
}

/// The first of slots 1 to 3 that is empty while a later slot isn't. The real saves fill these three from the front,
/// but slots after them can be empty anywhere.
pub fn party_gap(save: &Save) -> Option<usize> {
    gap_in(save.get(PARTY_ORDER_OFFSET, CHARACTER_COUNT).ok()?)
}

/// `party_gap` for an order that isn't in a save.
pub(crate) fn gap_in(order: &[u8]) -> Option<usize> {
    let last = order.iter().rposition(|&id| id != NOBODY)?;
    order[..last.min(3)].iter().position(|&id| id == NOBODY)
}

/// Whether someone is in the party order in any slot but this one.
pub fn in_other_party_slot(save: &Save, slot: usize, id: u8) -> bool {
    id != NOBODY && (0..CHARACTER_COUNT).any(|i| i != slot && party_member(save, i) == Ok(id))
}

pub fn activation(save: &Save, ch: usize) -> Result<u8, String> {
    save.u8(char_offset(ACTIVATION_OFFSET, ch))
}

pub fn set_activation(save: &mut Save, ch: usize, v: u8) -> Result<(), String> {
    save.set(char_offset(ACTIVATION_OFFSET, ch), &[v])
}

pub fn overdrive_mode(save: &Save, ch: usize) -> Result<u8, String> {
    save.u8(char_offset(OVERDRIVE_MODE_OFFSET, ch))
}

pub fn set_overdrive_mode(save: &mut Save, ch: usize, v: u8) -> Result<(), String> {
    save.set(char_offset(OVERDRIVE_MODE_OFFSET, ch), &[v])
}

/// Characters from this one on are aeons.
pub const FIRST_AEON: usize = VALEFOR;

/// Whether the game's Aeons menu won't teach them anything: Yojimbo and the Magus Sisters are grayed out there.
pub fn has_fixed_abilities(ch: usize) -> bool {
    (YOJIMBO..CHARACTER_COUNT).contains(&ch)
}

/// The only overdrive mode an aeon has ("Aeons Only"). Every aeon has it and nobody else can.
pub const AEON_OVERDRIVE_MODE: u8 = 19;

/// The modes the party and Seymour can learn, Stoic to Loner: the first ones, by id and in `OVERDRIVE_MODE_FLAGS`.
pub const PARTY_MODES: usize = 17;

/// Whether the character can have this overdrive mode (the id stored at `OVERDRIVE_MODE_OFFSET`):
/// Stoic to Loner for the party and Seymour, "Aeons Only" for the aeons.
pub fn can_use_overdrive_mode(ch: usize, id: u8) -> bool {
    if ch < FIRST_AEON { (id as usize) < PARTY_MODES } else { id == AEON_OVERDRIVE_MODE }
}

/// The mode's id, as stored at `OVERDRIVE_MODE_OFFSET`. The learned bits are in its order.
pub(crate) fn overdrive_mode_id(f: &Flag) -> u8 {
    (8 * (f.offset - OVERDRIVE_MODE_FLAGS_OFFSET) + f.bit) as u8
}

/// The entries of `OVERDRIVE_MODE_FLAGS` worth listing for a character: the modes they can learn,
/// and any other mode the save has switched on for them. An aeon's own mode is never listed.
pub fn listed_overdrive_modes(save: &Save, ch: usize) -> Vec<usize> {
    (0..OVERDRIVE_MODE_FLAGS.len())
        .filter(|&i| {
            let f = &OVERDRIVE_MODE_FLAGS[i];
            let id = overdrive_mode_id(f);
            match can_use_overdrive_mode(ch, id) {
                true => ch < FIRST_AEON,
                false => character_flag(save, f, ch).unwrap_or(false),
            }
        })
        .collect()
}

// ---------------------------------------------------------------- inventory

pub const INVENTORY_SLOTS: usize = 112;
/// Item codes: two bytes per slot, item index first then item type.
pub const ITEM_CODES_OFFSET: usize = 16140;
/// Quantities: one byte per slot (verified against both saves).
pub const ITEM_QUANTITIES_OFFSET: usize = 16652;
pub const MAX_QUANTITY: u8 = 99;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InventorySlot {
    /// First byte in memory.
    pub index: u8,
    /// Second byte in memory.
    pub kind: u8,
    pub quantity: u8,
}

impl InventorySlot {
    pub fn is_empty(&self) -> bool {
        self.index == 0xFF && self.kind == 0
    }

    pub fn entry(&self) -> Option<&'static Entry> {
        tables::find_memory(tables::ITEMS, &[self.index, self.kind])
    }

    pub fn name(&self) -> String {
        match self.entry() {
            Some(e) => tr(e.name).to_string(),
            None => tr!("Unknown ({code})", code = format!("{}, {}", self.kind, self.index)),
        }
    }
}

pub fn inventory_slot(save: &Save, slot: usize) -> Result<InventorySlot, String> {
    if slot >= INVENTORY_SLOTS {
        return Err(format!("inventory slot {slot} is out of range"));
    }
    let c = save.get(ITEM_CODES_OFFSET + 2 * slot, 2)?;
    Ok(InventorySlot { index: c[0], kind: c[1], quantity: save.u8(ITEM_QUANTITIES_OFFSET + slot)? })
}

pub fn inventory(save: &Save) -> Result<Vec<InventorySlot>, String> {
    (0..INVENTORY_SLOTS).map(|i| inventory_slot(save, i)).collect()
}

/// The lines (0-based) that hold this item. The game keeps one per item, so more than one is a duplicate.
pub fn lines_of(save: &Save, item: &Entry) -> Result<Vec<(usize, InventorySlot)>, String> {
    let holds = |s: &InventorySlot| !s.is_empty() && item.matches_memory(&[s.index, s.kind]);
    Ok(inventory(save)?.into_iter().enumerate().filter(|(_, s)| holds(s)).collect())
}

/// The bytes an empty slot holds: item index 0xFF, item type 0 (the "Nothing" entry).
pub const EMPTY_SLOT: [u8; 2] = [0xFF, 0];

/// Put an item from `tables::ITEMS` into a slot. The quantity is left alone, except that
/// emptying a slot (picking "Nothing") also sets its quantity to 0, as the game stores it.
///
/// An item another slot already holds is refused. The game keeps one line of up to 99 per item:
/// it shows the wrong count for a second line on the sphere grid, and Sort deletes that line.
pub fn set_slot_item(save: &mut Save, slot: usize, item: &Entry) -> Result<(), String> {
    let now = inventory_slot(save, slot)?;
    check_item(item)?;
    let mem = item.memory_bytes();
    if mem[..] == EMPTY_SLOT {
        return empty_slot(save, slot);
    }
    if mem[..] != [now.index, now.kind] {
        if let Some(i) = slot_holding(save, item)? {
            return Err(tr!("{item} is already in slot {slot}", item = tr(item.name), slot = i + 1));
        }
    }
    save.set(ITEM_CODES_OFFSET + 2 * slot, &mem)
}

/// Take whatever is in a slot out of it.
pub(crate) fn empty_slot(save: &mut Save, slot: usize) -> Result<(), String> {
    save.set(ITEM_CODES_OFFSET + 2 * slot, &EMPTY_SLOT)?;
    save.set(ITEM_QUANTITIES_OFFSET + slot, &[0])
}

fn check_item(item: &Entry) -> Result<(), String> {
    if item.code.len() != 2 {
        return Err(format!("{} is not an inventory item", item.name));
    }
    Ok(())
}

/// The first slot (0-based) that holds `item`.
fn slot_holding(save: &Save, item: &Entry) -> Result<Option<usize>, String> {
    Ok(lines_of(save, item)?.first().map(|l| l.0))
}

/// Slots (0-based) that hold the same item, one group for each item on more than one line.
/// The editor doesn't create these, but a save edited elsewhere can have them.
pub fn duplicate_slots(save: &Save) -> Result<Vec<Vec<usize>>, String> {
    let slots = inventory(save)?;
    let mut groups: Vec<Vec<usize>> = vec![];
    for (i, s) in slots.iter().enumerate().filter(|(_, s)| !s.is_empty()) {
        match groups.iter_mut().find(|g| (slots[g[0]].index, slots[g[0]].kind) == (s.index, s.kind)) {
            Some(g) => g.push(i),
            None => groups.push(vec![i]),
        }
    }
    groups.retain(|g| g.len() > 1);
    Ok(groups)
}

/// Combine every item that is on more than one line into its first line, capped at 99, and empty
/// the other lines.
pub fn combine_duplicates(save: &mut Save) -> Result<(), String> {
    for group in duplicate_slots(save)? {
        let mut total = 0u32;
        for &i in &group {
            total += inventory_slot(save, i)?.quantity as u32;
        }
        set_slot_quantity(save, group[0], total.min(MAX_QUANTITY as u32) as u8)?;
        for &i in &group[1..] {
            empty_slot(save, i)?;
        }
    }
    Ok(())
}

/// The slots in the order of `item_groups`: by type, then from weak to strong, or all of that backwards. Codes that aren't
/// inventory items come after the items, and empty slots last. Lines that tie stay in the order they had.
fn sorted_by_type(slots: &[InventorySlot], descending: bool) -> Vec<InventorySlot> {
    let mut out = slots.to_vec();
    out.sort_by(|a, b| {
        let last = |s: &InventorySlot| (s.is_empty(), item_groups::place([s.index, s.kind]).is_none());
        let place = |s: &InventorySlot| item_groups::place([s.index, s.kind]);
        let order = place(a).cmp(&place(b));
        last(a).cmp(&last(b)).then(if descending { order.reverse() } else { order })
    });
    out
}

/// Whether `sort_by_type` would change nothing.
pub fn is_sorted_by_type(save: &Save, descending: bool) -> bool {
    inventory(save).is_ok_and(|slots| sorted_by_type(&slots, descending) == slots)
}

/// Move the items to other slots, in order of type. Each keeps its quantity.
pub fn sort_by_type(save: &mut Save, descending: bool) -> Result<(), String> {
    for (i, s) in sorted_by_type(&inventory(save)?, descending).iter().enumerate() {
        save.set(ITEM_CODES_OFFSET + 2 * i, &[s.index, s.kind])?;
        save.set(ITEM_QUANTITIES_OFFSET + i, &[s.quantity])?;
    }
    Ok(())
}

/// Set a slot's quantity (capped at 99). An empty slot always keeps 0: giving one a quantity
/// would write an item with no ID into the save.
pub fn set_slot_quantity(save: &mut Save, slot: usize, qty: u8) -> Result<u8, String> {
    let q = if inventory_slot(save, slot)?.is_empty() { 0 } else { qty.min(MAX_QUANTITY) };
    save.set(ITEM_QUANTITIES_OFFSET + slot, &[q])?;
    Ok(q)
}

/// Add an item the way picking up one would: if it is already in the inventory, its quantity
/// goes up (capped at 99); otherwise it goes into the first empty slot. Returns the slot used, or
/// an error when the inventory is full. Added in the port; the Java editor only edited slots.
pub fn add_item(save: &mut Save, item: &Entry, qty: u8) -> Result<usize, String> {
    check_item(item)?;
    let slots = inventory(save)?;
    if let Some(i) = slot_holding(save, item)? {
        let q = slots[i].quantity.saturating_add(qty);
        set_slot_quantity(save, i, q)?;
        return Ok(i);
    }
    let i = slots.iter().position(|s| s.is_empty()).ok_or(tr("the inventory is full (all 112 slots are used)"))?;
    set_slot_item(save, i, item)?;
    set_slot_quantity(save, i, qty)?;
    Ok(i)
}

/// `add_item` for several items, by name with how many of each. If one has no slot, the save is left as it was.
pub fn add_items(save: &mut Save, items: &[(&str, u8)]) -> Result<(), String> {
    let mut s = save.clone();
    for &(name, qty) in items {
        let item = tables::find_name(tables::ITEMS, name).ok_or_else(|| format!("unknown item {name}"))?;
        add_item(&mut s, item, qty)?;
    }
    *save = s;
    Ok(())
}

/// Set the quantity of every empty slot that has one back to 0, so no item without an ID is
/// written. Returns the slots (0-based) that were changed. Run before every write.
pub fn clear_empty_slot_quantities(save: &mut Save) -> Result<Vec<usize>, String> {
    let mut fixed = vec![];
    for i in 0..INVENTORY_SLOTS {
        let s = inventory_slot(save, i)?;
        if s.is_empty() && s.quantity != 0 {
            save.set(ITEM_QUANTITIES_OFFSET + i, &[0])?;
            fixed.push(i);
        }
    }
    Ok(fixed)
}

/// Empty every slot. Key items are kept elsewhere, and stay.
pub fn clear_inventory(save: &mut Save) -> Result<(), String> {
    (0..INVENTORY_SLOTS).try_for_each(|i| empty_slot(save, i))
}

/// Set every occupied slot to 99 (a cautious "Get 99 of Every Item": it does not add new items).
pub fn max_owned_quantities(save: &mut Save) -> Result<(), String> {
    for i in 0..INVENTORY_SLOTS {
        if !inventory_slot(save, i)?.is_empty() {
            set_slot_quantity(save, i, MAX_QUANTITY)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/edit.rs"]
mod tests;
