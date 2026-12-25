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
mod tests {
    use super::*;
    use crate::fixtures::{early, fill_inventory, later, stat};
    use crate::flags::{CHARACTER_ABILITIES, OVERDRIVES, OVERDRIVE_MODE_COUNTERS};

    #[test]
    fn only_overdrive_modes_a_character_can_use_are_listed() {
        for s in [early(), later()] {
            for (ch, who) in CHARACTERS.iter().enumerate() {
                // The game stores 65535 for exactly the modes the character can't learn.
                for (f, c) in OVERDRIVE_MODE_FLAGS.iter().zip(OVERDRIVE_MODE_COUNTERS) {
                    let id = overdrive_mode_id(f);
                    let count = s.uint(char_offset(c.offset, ch), c.size).unwrap();
                    assert_eq!(can_use_overdrive_mode(ch, id), count != 65535, "{who} {}", f.label);
                }
                assert!(can_use_overdrive_mode(ch, overdrive_mode(&s, ch).unwrap()));
                let expected: Vec<usize> = if ch < FIRST_AEON { (0..17).collect() } else { vec![] };
                assert_eq!(listed_overdrive_modes(&s, ch), expected, "{who}");
            }
        }
        // A mode that shouldn't be on still shows.
        let mut s = later();
        set_character_flag(&mut s, &OVERDRIVE_MODE_FLAGS[17], 0, true).unwrap();
        set_character_flag(&mut s, &OVERDRIVE_MODE_FLAGS[3], 8, true).unwrap();
        assert_eq!(listed_overdrive_modes(&s, 0), (0..18).collect::<Vec<_>>());
        assert_eq!(listed_overdrive_modes(&s, 8), [3]);
    }

    #[test]
    fn empty_slots_never_keep_a_quantity() {
        let mut s = later();
        let nothing = tables::ITEMS.iter().find(|e| e.memory_bytes() == EMPTY_SLOT).unwrap();
        let empty = inventory(&s).unwrap().iter().position(|x| x.is_empty()).unwrap();
        // Typing a quantity into an empty slot is refused.
        assert_eq!(set_slot_quantity(&mut s, empty, 40).unwrap(), 0);
        assert_eq!(inventory_slot(&s, empty).unwrap().quantity, 0);
        // Emptying an occupied slot clears its quantity too.
        assert!(inventory_slot(&s, 0).unwrap().quantity > 0);
        set_slot_item(&mut s, 0, nothing).unwrap();
        assert_eq!(inventory_slot(&s, 0).unwrap(), InventorySlot { index: 0xFF, kind: 0, quantity: 0 });
        // A stray quantity already in the bytes is cleared before a write.
        s.buf[ITEM_QUANTITIES_OFFSET + empty] = 7;
        assert_eq!(clear_empty_slot_quantities(&mut s).unwrap(), vec![empty]);
        assert_eq!(inventory_slot(&s, empty).unwrap().quantity, 0);
        assert!(clear_empty_slot_quantities(&mut s).unwrap().is_empty());
    }

    #[test]
    fn add_item_stacks_or_takes_the_first_empty_slot() {
        let mut s = later();
        let find = |n: &str| tables::find_name(tables::ITEMS, n).unwrap();
        // Potion is already in slot 1 of this save with 97.
        assert_eq!(add_item(&mut s, find("Potion"), 5).unwrap(), 0);
        assert_eq!(inventory_slot(&s, 0).unwrap().quantity, 99);
        let first_empty = inventory(&s).unwrap().iter().position(|x| x.is_empty()).unwrap();
        let before = s.buf.clone();
        let slot = add_item(&mut s, find("Megalixir"), 3).unwrap();
        assert_eq!(slot, first_empty);
        let got = inventory_slot(&s, slot).unwrap();
        assert_eq!((got.name(), got.quantity), ("Megalixir".to_string(), 3));
        let changed: Vec<usize> = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).collect();
        assert!(changed.iter().all(|&i| i == ITEM_CODES_OFFSET + 2 * slot || i == ITEM_CODES_OFFSET + 2 * slot + 1 || i == ITEM_QUANTITIES_OFFSET + slot), "{changed:?}");
    }

    #[test]
    fn sorting_moves_whole_lines() {
        let mut s = later();
        // A gap, a battle move, and a second line of an item.
        empty_slot(&mut s, 2).unwrap();
        s.set(ITEM_CODES_OFFSET + 2 * 20, &[148, 48]).unwrap();
        s.set(ITEM_QUANTITIES_OFFSET + 20, &[4]).unwrap();
        s.set(ITEM_CODES_OFFSET + 2 * 21, &[0, 0x20]).unwrap();
        s.set(ITEM_QUANTITIES_OFFSET + 21, &[5]).unwrap();
        let before = s.clone();
        let lines = |s: &Save| {
            let mut all: Vec<_> = inventory(s).unwrap().iter().map(|l| (l.index, l.kind, l.quantity)).collect();
            all.sort_unstable();
            all
        };
        for descending in [false, true] {
            assert!(!is_sorted_by_type(&s, descending));
            sort_by_type(&mut s, descending).unwrap();
            assert!(is_sorted_by_type(&s, descending));
            assert_eq!(lines(&s), lines(&before), "nothing lost, and each with its quantity");
            let slots = inventory(&s).unwrap();
            let used = slots.iter().take_while(|l| !l.is_empty()).count();
            assert!(slots[used..].iter().all(|l| l.is_empty()));
            assert_eq!((slots[used - 1].index, slots[used - 1].kind), (148, 48), "after the items");
            let mut places: Vec<_> = slots[..used - 1].iter().map(|l| item_groups::place([l.index, l.kind]).unwrap()).collect();
            if descending {
                places.reverse();
            }
            assert!(places.is_sorted());
            let inside = ITEM_CODES_OFFSET..ITEM_QUANTITIES_OFFSET + INVENTORY_SLOTS;
            assert!((0..s.buf.len()).all(|i| inside.contains(&i) || s.buf[i] == before.buf[i]));
        }
    }

    #[test]
    fn clearing_the_inventory_leaves_the_rest() {
        let mut s = later();
        let before = s.clone();
        clear_inventory(&mut s).unwrap();
        assert!(inventory(&s).unwrap().iter().all(|slot| slot.is_empty() && slot.quantity == 0));
        let inside = ITEM_CODES_OFFSET..ITEM_QUANTITIES_OFFSET + INVENTORY_SLOTS;
        assert!((0..s.buf.len()).all(|i| inside.contains(&i) || s.buf[i] == before.buf[i]));
    }

    #[test]
    fn add_item_refuses_a_full_inventory() {
        let mut s = later();
        let find = |n: &str| tables::find_name(tables::ITEMS, n).unwrap();
        fill_inventory(&mut s, &["Elixir"]);
        assert!(add_item(&mut s, find("Elixir"), 1).is_err());
        // An item already there still stacks.
        assert_eq!(add_item(&mut s, find("Potion"), 1).unwrap(), 0);
    }

    #[test]
    fn an_item_cannot_be_put_on_a_second_line() {
        let mut s = later();
        let find = |n: &str| tables::find_name(tables::ITEMS, n).unwrap();
        let empty = inventory(&s).unwrap().iter().position(|x| x.is_empty()).unwrap();
        let before = s.buf.clone();
        // Potion is in slot 1.
        assert_eq!(set_slot_item(&mut s, empty, find("Potion")).unwrap_err(), "Potion is already in slot 1");
        assert!(set_slot_item(&mut s, 1, find("Potion")).is_err());
        assert!(s.buf == before);
        // Picking what the slot already holds changes nothing, and any number of slots can be empty.
        set_slot_item(&mut s, 0, find("Potion")).unwrap();
        assert!(s.buf == before);
        let nothing = tables::find_memory(tables::ITEMS, &EMPTY_SLOT).unwrap();
        set_slot_item(&mut s, 0, nothing).unwrap();
        set_slot_item(&mut s, 1, nothing).unwrap();
        // Once it is gone from its slot, it can go anywhere.
        set_slot_item(&mut s, empty, find("Potion")).unwrap();
        assert!(duplicate_slots(&s).unwrap().is_empty());
    }

    #[test]
    fn duplicate_lines_are_found_and_combined() {
        for mut s in [early(), later()] {
            assert!(duplicate_slots(&s).unwrap().is_empty());
            let at = inventory(&s).unwrap().iter().position(|x| !x.is_empty()).unwrap();
            let first = inventory_slot(&s, at).unwrap();
            let empty: Vec<usize> = (at..INVENTORY_SLOTS).filter(|&i| inventory_slot(&s, i).unwrap().is_empty()).collect();
            let (a, b) = (empty[0], empty[2]);
            for i in [a, b] {
                s.set(ITEM_CODES_OFFSET + 2 * i, &[first.index, first.kind]).unwrap();
            }
            for (i, q) in [(at, 10), (a, 20), (b, 5)] {
                set_slot_quantity(&mut s, i, q).unwrap();
            }
            assert_eq!(duplicate_slots(&s).unwrap(), vec![vec![at, a, b]]);
            let mut capped = s.clone();
            combine_duplicates(&mut s).unwrap();
            assert!(duplicate_slots(&s).unwrap().is_empty());
            assert_eq!(inventory_slot(&s, at).unwrap(), InventorySlot { quantity: 35, ..first });
            for i in [a, b] {
                assert_eq!(inventory_slot(&s, i).unwrap(), InventorySlot { index: 0xFF, kind: 0, quantity: 0 });
            }
            set_slot_quantity(&mut capped, a, 99).unwrap();
            combine_duplicates(&mut capped).unwrap();
            assert_eq!(inventory_slot(&capped, at).unwrap().quantity, 99);
        }
    }

    #[test]
    fn writes_clamp_to_the_limit_and_round_trip() {
        let mut s = early();
        let hp = stat("Base HP");
        assert_eq!(write_stat(&mut s, hp, 0, 1_000_000).unwrap(), 99999);
        assert_eq!(read_stat(&s, hp, 0).unwrap(), 99999);
        // neighbours untouched
        assert_eq!(read_stat(&s, hp, 1).unwrap(), 475);
        assert_eq!(read_stat(&s, stat("Base MP"), 0).unwrap(), 12);
    }

    #[test]
    fn the_overdrive_gauge_stops_at_its_maximum() {
        for mut s in [early(), later()] {
            for (ch, who) in CHARACTERS.iter().enumerate() {
                let full = overdrive_gauge_max(ch);
                assert_eq!(read_stat(&s, &OVERDRIVE_GAUGE_MAX, ch), Ok(full), "{who}");
                assert!(read_stat(&s, &OVERDRIVE_GAUGE, ch).unwrap() <= full);
                assert_eq!(write_stat(&mut s, &OVERDRIVE_GAUGE, ch, 255), Ok(full));
            }
        }
    }

    /// The gauge goes up to the maximum beside it, which is never 0. A lower maximum leaves the gauge as it is.
    #[test]
    fn the_gauge_maximum_can_be_edited() {
        let mut s = early();
        assert_eq!(write_gauge_max(&mut s, 0, 0), Ok(1));
        for (ch, max) in [(0, 50), (1, 200), (FIRST_AEON, 100)] {
            assert_eq!(write_gauge_max(&mut s, ch, max), Ok(max));
            assert_eq!(write_gauge(&mut s, ch, 255), Ok(max));
        }
        write_gauge_max(&mut s, 1, 1).unwrap();
        assert_eq!(read_stat(&s, &OVERDRIVE_GAUGE, 1), Ok(200));
        let fixed: Vec<_> = fix_gauges(&mut s).unwrap().iter().map(|w| (w.ch, w.fixed)).collect();
        assert_eq!(fixed, [(0, (50, 100)), (1, (100, 100)), (FIRST_AEON, (20, 20))]);
    }

    #[test]
    fn wrong_gauges_are_found_and_fixed() {
        for clean in [early(), later()] {
            assert_eq!(wrong_gauges(&clean), []);
            let (mut s, mut want) = (clean.clone(), clean.clone());
            // Over the maximum, a wrong maximum alone, and both on an aeon.
            for (ch, stored, fixed) in [(0, [255, 100], [100, 100]), (4, [30, 255], [30, 100]), (8, [90, 100], [20, 20])] {
                s.set(char_offset(OVERDRIVE_GAUGE.offset, ch), &stored).unwrap();
                want.set(char_offset(OVERDRIVE_GAUGE.offset, ch), &fixed).unwrap();
            }
            let found = wrong_gauges(&s);
            assert_eq!(found.iter().map(|w| w.ch).collect::<Vec<_>>(), [0, 4, 8]);
            assert_eq!(found.iter().map(WrongGauge::is_over).collect::<Vec<_>>(), [true, false, false]);
            assert!(!found.iter().any(WrongGauge::is_short));
            assert_eq!(fix_gauges(&mut s).unwrap(), found);
            assert!(s.buf == want.buf && wrong_gauges(&s).is_empty());
        }
    }

    /// Tidus at 50 / 50 couldn't pay for Slice & Dice in the game. An aeon's overdrive costs 20.
    #[test]
    fn a_maximum_below_the_cost_is_short() {
        let mut s = early();
        for (ch, max, short) in [(0, 50, true), (0, 99, true), (0, 200, false), (FIRST_AEON, 19, true), (FIRST_AEON, 50, false)] {
            s.set(char_offset(OVERDRIVE_GAUGE.offset, ch), &[10, max]).unwrap();
            let found = wrong_gauges(&s);
            assert_eq!(found.iter().map(|w| (w.ch, w.is_short(), w.is_over())).collect::<Vec<_>>(), [(ch, short, false)], "{max}");
            fix_gauges(&mut s).unwrap();
        }
    }

    #[test]
    fn the_stat_groups_hold_every_stat() {
        assert_eq!(STAT_GROUPS.concat(), CHARACTER_STATS);
        assert_eq!(STAT_GROUPS.map(|g| g[0].label), ["Current HP", "Base HP", "Strength", "Sphere Level"]);
        assert_eq!(BASE_STATS.last().unwrap().label, "Accuracy");
    }

    #[test]
    fn abilities_decode_like_the_game() {
        let s = early();
        let known = |ch: usize| -> Vec<&str> {
            CHARACTER_ABILITIES.iter().filter(|f| character_flag(&s, f, ch).unwrap()).map(|f| f.label).collect()
        };
        assert_eq!(known(0), ["Attack", "Item", "Weapon", "Armor", "Escape"]);
        assert!(known(1).contains(&"Cure") && known(1).contains(&"Esuna"));
        for spell in ["Fire", "Thunder", "Water", "Blizzard"] {
            assert!(known(5).contains(&spell), "Lulu should know {spell}");
        }
        assert!(character_flag(&later(), CHARACTER_ABILITIES.iter().find(|f| f.label == "Haste").unwrap(), 0).unwrap());
    }

    #[test]
    fn flag_toggle_changes_exactly_one_bit() {
        let mut s = early();
        let before = s.buf.clone();
        let f = CHARACTER_ABILITIES.iter().find(|f| f.label == "Ultima").unwrap();
        set_character_flag(&mut s, f, 2, true).unwrap();
        let changed = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).count();
        assert_eq!(changed, 1);
        assert!(character_flag(&s, f, 2).unwrap());
        set_character_flag(&mut s, f, 2, false).unwrap();
        assert_eq!(s.buf, before);
        assert!(!OVERDRIVES.is_empty());
    }

    #[test]
    fn only_a_gap_in_the_first_three_party_slots_counts() {
        let mut s = early();
        // The orders of real saves, and then some no save has.
        for (order, gap) in [("X", None), ("XX", None), ("XXX.XX", None), ("XXXX..XX", None), ("XXXXXX.X", None), ("", None), (".X", Some(0)), ("X.X", Some(1)), ("XX..X", Some(2))] {
            for slot in 0..CHARACTER_COUNT {
                let id = if order.as_bytes().get(slot) == Some(&b'X') { slot as u8 } else { NOBODY };
                s.set(PARTY_ORDER_OFFSET + slot, &[id]).unwrap();
            }
            assert_eq!(party_gap(&s), gap, "{order}");
        }
    }

    #[test]
    fn the_party_order_shows_one_empty_slot_at_the_end() {
        const NO: u8 = NOBODY;
        let mut s = early();
        // The third has an empty slot in between, as in some real saves. With all eight in, there is nobody to add.
        for (order, slots) in [(&[][..], 1), (&[0], 2), (&[0, 1, 2, NO, 4], 6), (&[0, 1, 2, 3, 4, 5, 6], 8), (&[0, 1, 2, 3, 4, 5, 6, 7], 8), (&[0, 1, 2, 3, 4, 5, 7, NO, 6], 9), (&[8; 18], 18)] {
            for slot in 0..CHARACTER_COUNT {
                s.set(PARTY_ORDER_OFFSET + slot, &[*order.get(slot).unwrap_or(&NO)]).unwrap();
            }
            assert_eq!(party_slots_shown(&s), slots, "{order:?}");
        }
    }

    #[test]
    fn a_party_slot_swaps_with_the_rest_of_a_party_of_three_or_more() {
        const NO: u8 = NOBODY;
        let mut s = early();
        for (order, slot, want) in [(&[0, 1][..], 0, &[][..]), (&[0, 1, 2], 1, &[0, 2]), (&[0, 1, 2, NO, 7, 8], 4, &[0, 1, 2, 8]), (&[0, 1, 2, NO, 4], 3, &[]), (&[0, 1, 2], 3, &[])] {
            for i in 0..CHARACTER_COUNT {
                s.set(PARTY_ORDER_OFFSET + i, &[*order.get(i).unwrap_or(&NO)]).unwrap();
            }
            assert_eq!(party_swaps(&s, slot), want, "{order:?}, slot {slot}");
        }
    }

    #[test]
    fn party_and_activation_decode() {
        let s = early();
        let party: Vec<&str> = (0..5)
            .map(|i| tables::find_id(tables::PARTY_MEMBERS, party_member(&s, i).unwrap()).unwrap().name)
            .collect();
        assert_eq!(party, ["Lulu", "Tidus", "Wakka", "Yuna", "Kimahri"]);
        assert_eq!(party_member(&s, 5).unwrap(), 0xFF);
        let act = tables::find_id(tables::ACTIVATION, activation(&s, 0).unwrap()).unwrap();
        assert_eq!(act.name, "Enabled");
        let act = tables::find_id(tables::ACTIVATION, activation(&s, 2).unwrap()).unwrap();
        assert_eq!(act.name, "Inactivated");
    }

    #[test]
    fn inventory_names_and_quantities_decode() {
        let s = early();
        let inv = inventory(&s).unwrap();
        assert_eq!(inv.len(), 112);
        let named: Vec<(String, u8)> = inv.iter().filter(|x| !x.is_empty()).map(|x| (x.name(), x.quantity)).collect();
        assert!(named.contains(&("Phoenix Down".to_string(), 4)));
        assert!(named.contains(&("Mana Sphere".to_string(), 15)));
        assert!(named.contains(&("Power Sphere".to_string(), 14)));
        assert!(inv.iter().all(|x| x.is_empty() || x.entry().is_some()), "every held item should be in the table");
    }

    #[test]
    fn inventory_editing_round_trips() {
        let mut s = early();
        let elixir = tables::find_name(tables::ITEMS, "Elixir").unwrap();
        set_slot_item(&mut s, 0, elixir).unwrap();
        assert_eq!(set_slot_quantity(&mut s, 0, 250).unwrap(), 99);
        let slot = inventory_slot(&s, 0).unwrap();
        assert_eq!((slot.name().as_str(), slot.quantity), ("Elixir", 99));
        assert!(inventory_slot(&s, 112).is_err());
        assert!(set_slot_item(&mut s, 0, &tables::ACTIVATION[0]).is_err());
    }

    #[test]
    fn max_owned_quantities_skips_empty_slots() {
        let mut s = early();
        max_owned_quantities(&mut s).unwrap();
        for slot in inventory(&s).unwrap() {
            assert_eq!(slot.quantity == 99, !slot.is_empty() || slot.quantity == 99);
        }
        let empty = inventory(&s).unwrap().into_iter().filter(|x| x.is_empty()).count();
        assert!(empty > 0);
    }

    #[test]
    fn yojimbo_and_the_sisters_have_fixed_abilities() {
        let fixed: Vec<_> = (0..CHARACTER_COUNT).filter(|&ch| has_fixed_abilities(ch)).map(|ch| CHARACTERS[ch]).collect();
        assert_eq!(fixed, ["Yojimbo", "Cindy", "Sandy", "Mindy"]);
    }
}
