//! Bulk actions and Apply-time side effects, ported from `ffxed.ui.panels.ActionButtonPanel` (and the
//! `FFXSaveEditor` helpers it calls). Each function names the Java action number it ports.
//!
//! Java helpers used below, for reading the port against the source:
//! * `saveData.a(off, byte)` writes one byte.
//! * `saveData.b(off, byte[])` writes the array *backwards* from `off` (so `b(22035, {0,1,-122,-97})`
//!   stores 99999 little-endian at 22032).
//! * `saveData.c(off, byte[])` writes the array forwards.
//! * `saveData.a(off, bit, v)` / `b(off, bit, v)` set a bit (the first normalises bits above 7).

use crate::aeon;
use crate::bits::{Bit, MultiFlag, RUSTY_SWORD_FLAGS};
use crate::edit::{self, Stat, CHARACTER_COUNT, FIRST_AEON, INVENTORY_SLOTS, ITEM_CODES_OFFSET, ITEM_QUANTITIES_OFFSET, MAX_QUANTITY, PARTY_ORDER_OFFSET, SEYMOUR, TIDUS};
use crate::flags::OVERDRIVES;
use crate::layout::{at, OMEGA_RUINS_CHESTS};
use crate::misc;
use crate::overdrives;
use crate::misc_flags::KEY_ITEMS;
use crate::save::Save;
use crate::schema;
use crate::overdrive_modes::Counts;
use crate::sphere;
use crate::stat_caps;
use crate::strength;
use crate::trails;
use crate::translate::tr;
use std::ops::Range;

type R = Result<(), String>;

fn byte(s: &mut Save, off: usize, v: u8) -> R {
    s.set(off, &[v])
}

// ------------------------------------------------------------------ characters

/// Java action 44 (one character, "Max Stats") and 7 (every character, "Max All Stats").
/// Both set the same fields (`FFXSaveEditor.a(boolean)` and the action 7 loop): the ten base
/// stats, sphere level 99 / 101 used, overdrive gauge, enemies defeated 10000, AP 0,
/// current HP 99999, current MP 9999. The port fills current HP and MP to the most the character can
/// have instead (`stat_caps::fill`), which is less without Break HP / MP Limit armor.
/// It also fills the overdrive gauge to the game's maximum (100, aeons 20) where Java writes 255, and
/// puts that maximum back if it was edited.
///
/// Java writes the limits (HP 99999, MP 9999, the others 255) as the base stats. The game adds the
/// activated stat nodes on top, so for the seven characters on the sphere grid this also activates
/// every stat node and lowers each base stat by what those nodes add. Where the nodes reach the
/// limit on their own (after "Max Sphere Grid", say), the base stat is where the
/// game starts it (`stat_caps::start_base`). The HP and MP limits are the ones with Break HP / MP Limit armor, so the
/// total is right whenever it is put on.
///
/// The trails to those nodes are one route from where the character starts the game (`trails::retrace`).
///
/// An aeon's base stats are only a bonus on top of what the game works out from Yuna, so they get what is missing to
/// the limit (`aeon::max_bonuses`). Yuna comes before the aeons, so with everyone maxed her new stats count.
pub fn max_stats(s: &mut Save, ch: usize) -> R {
    if ch >= FIRST_AEON {
        aeon::max_bonuses(s, ch)?;
    } else {
        edit::BASE_STATS.iter().try_for_each(|stat| max_stat(s, ch, stat))?;
        if ch < sphere::PARTY {
            trails::retrace(s, ch)?;
        }
    }
    stat_caps::fill(s, ch)?;
    let gauge = edit::overdrive_gauge_max(ch);
    for (stat, v) in [
        (edit::SPHERE_LEVEL, edit::SPHERE_LEVEL.max),
        (edit::SPHERE_LEVELS_USED, strength::SPENT_CAP),
        (edit::ABILITY_POINTS, 0),
        (edit::OVERDRIVE_GAUGE_MAX, gauge),
        (edit::OVERDRIVE_GAUGE, gauge),
        (edit::ENEMIES_DEFEATED, 10000),
    ] {
        edit::write_stat(s, &stat, ch, v)?;
    }
    Ok(())
}

/// "Max Base Stats": brings the base stats to the limit with the nodes that are activated already, and fills current HP
/// and MP. Unlike `max_stats` it leaves the sphere grid, the sphere levels and everything else as they are. Where the
/// nodes reach the limit on their own, the base stat is where the game starts it. An aeon's bonuses are the same as there.
pub fn max_base_stats(s: &mut Save, ch: usize) -> R {
    if ch >= FIRST_AEON {
        aeon::max_bonuses(s, ch)?;
    } else {
        edit::BASE_STATS.iter().try_for_each(|stat| max_base(s, ch, stat))?;
    }
    stat_caps::fill(s, ch)
}

/// The part of `max_stats` for one of the `edit::BASE_STATS`: activates every node of that stat on the whole
/// grid, then sets the base stat to what is missing to the limit, but not below the
/// starting value. Nothing else changes.
fn max_stat(s: &mut Save, ch: usize, stat: &Stat) -> R {
    if let Some((lo, hi)) = sphere::nodes_for(stat).map(|n| n.types()) {
        sphere::set_category(s, Some(ch), lo, hi, true)?;
    }
    max_base(s, ch, stat)
}

/// Set a base stat to what the activated nodes leave to the limit, but not below the starting value.
fn max_base(s: &mut Save, ch: usize, stat: &Stat) -> R {
    let nodes = stat_caps::sphere_bonus(s, ch, stat);
    let lowest = stat_caps::start_base(ch, stat).unwrap_or(1);
    edit::write_stat(s, stat, ch, stat.max.saturating_sub(nodes).max(lowest)).map(drop)
}

/// How `fix_stat` brings a stat down, with the new base stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatFix {
    /// HP or MP of Tidus to Rikku that is over the limit now: only the base goes back to where the game starts it, as the
    /// limit depends on the armor and the nodes can pass it on their own.
    Start { base: u32, break_armor: bool },
    /// Every node of the stat is activated, the way `max_stats` reaches the limit. `nodes` is what all of them add.
    EveryNode { base: u32, nodes: u32 },
    /// All of them together are too much, so the nodes stay as they are. `nodes` is what the activated ones add.
    SameNodes { base: u32, nodes: u32 },
}

/// What `fix_stat` will do. Fails if the activated nodes reach the limit on their own.
pub fn stat_fix(s: &Save, ch: usize, stat: &Stat) -> Result<StatFix, String> {
    if let Some(over) = stat_caps::over_now(s, ch, stat) {
        return Ok(StatFix::Start { base: over.start, break_armor: over.break_armor });
    }
    let nodes = stat_caps::sphere_bonus(s, ch, stat);
    if nodes >= stat.max {
        return Err(tr!("the sphere grid alone reaches the {stat} limit", stat = tr(stat.label)));
    }
    let every = stat_caps::grid_total(s, stat);
    // The game stops at the limit, so there is no need to go below the starting value.
    let base = |nodes: u32| (stat.max - nodes).max(stat_caps::start_base(ch, stat).unwrap_or(0));
    Ok(if every < stat.max { StatFix::EveryNode { base: base(every), nodes: every } } else { StatFix::SameNodes { base: base(nodes), nodes } })
}

/// Bring a stat that adds up to more than its limit back to the limit (see `StatFix`). HP and MP also fill up. Fails
/// without a change if that isn't possible.
pub fn fix_stat(s: &mut Save, ch: usize, stat: &Stat) -> R {
    match stat_fix(s, ch, stat)? {
        StatFix::EveryNode { .. } => max_stat(s, ch, stat)?,
        StatFix::Start { base, .. } | StatFix::SameNodes { base, .. } => edit::write_stat(s, stat, ch, base).map(drop)?,
    }
    if [edit::BASE_HP, edit::BASE_MP].contains(stat) {
        stat_caps::fill(s, ch)?;
    }
    Ok(())
}

/// Java action 43 (one character, "Get All Overdrive Modes"): ticks the first 17 modes
/// (Stoic..Loner) and sets their counters to 0. Unlike Java, it leaves an aeon as it is, because
/// aeons can't use those modes.
pub fn get_all_overdrive_modes(s: &mut Save, counts: &mut Counts, ch: usize) -> R {
    if ch >= FIRST_AEON {
        return Ok(());
    }
    (0..edit::PARTY_MODES).try_for_each(|i| counts.set_learned(s, ch, i, true))
}

/// Java action 42 (every character): the same for Tidus through Seymour. Java also did it to the
/// aeons.
pub fn get_all_overdrive_modes_everyone(s: &mut Save, counts: &mut Counts) -> R {
    (0..FIRST_AEON).try_for_each(|ch| get_all_overdrive_modes(s, counts, ch))
}

/// Java action 4 ("Get All Overdrives"): every overdrive checkbox, plus bits 15793.3-7,
/// bytes 15794..=15800 to 0xFF, and bits 15801.0-2. Unlike Java, it leaves out the Furies of spells Lulu doesn't know.
fn get_all_overdrives(s: &mut Save) -> R {
    for (i, f) in OVERDRIVES.iter().enumerate() {
        if overdrives::is_earned(s, i) {
            overdrives::set_on(s, f, true)?;
        }
    }
    for b in 3..=7 {
        s.set_bit(15793, b, true)?;
    }
    s.set(15794, &[0xFF; 7])?;
    for b in 0..=2 {
        s.set_bit(15801, b, true)?;
    }
    Ok(())
}

/// Who is in each slot of the party order.
type Order = [u8; CHARACTER_COUNT];

fn party_order(s: &Save) -> Result<Order, String> {
    s.get(PARTY_ORDER_OFFSET, CHARACTER_COUNT)?.try_into().map_err(|_| "no party order".to_string())
}

/// Set the party order. Everything that changes who is in the party, or in which slot, comes through here: the slots,
/// the swap buttons, Activation, Only Tidus In Party, Chapter Skip and the fix for someone who is in it twice. They only differ in how
/// they work out `order`.
///
/// Whoever comes in is enabled and whoever leaves is turned off, unless it is an aeon, so the order and the activation
/// agree as in every real save. Those who stay keep theirs. Then the load screen's copy follows. An order without
/// anyone is refused.
pub fn set_party(s: &mut Save, order: Order) -> R {
    let old = party_order(s)?;
    if order != old && order == [edit::NOBODY; CHARACTER_COUNT] {
        return Err("The party can't be empty".into());
    }
    s.set(PARTY_ORDER_OFFSET, &order)?;
    for ch in 0..=SEYMOUR {
        match (old.contains(&(ch as u8)), order.contains(&(ch as u8))) {
            (false, true) => edit::set_activation(s, ch, edit::ENABLED)?,
            (true, false) => turn_off(s, ch)?,
            _ => {}
        }
    }
    sync_party_header(s)
}

/// Tidus alone in the party. Java action 6 ("Remove From Party") emptied every party-order slot,
/// which no game save shows.
///
/// In the developer saves a character is enabled (17) exactly when they are in the party order.
/// Where Tidus is on his own, the other main characters are inactivated (0), and Seymour is
/// disabled (16) once he has been in the party. The aeons are left alone.
pub fn only_tidus_in_party(s: &mut Save) -> R {
    let mut order = [edit::NOBODY; CHARACTER_COUNT];
    order[0] = TIDUS as u8;
    set_party(s, order)?;
    // Those the order didn't agree with, or who were disabled.
    edit::set_activation(s, TIDUS, edit::ENABLED)?;
    (1..=SEYMOUR).try_for_each(|ch| turn_off(s, ch))
}

/// Let two party-order slots change places.
pub fn swap_party_members(s: &mut Save, a: usize, b: usize) -> R {
    let mut order = party_order(s)?;
    if a.max(b) >= CHARACTER_COUNT {
        return Err(format!("there are no party slots {a} and {b}"));
    }
    order.swap(a, b);
    set_party(s, order)
}

/// Keep everyone's first party-order slot and empty the others they are in.
pub fn empty_repeated_party_members(s: &mut Save) -> R {
    let mut order = party_order(s)?;
    for slot in (0..CHARACTER_COUNT).rev() {
        if edit::party_member_repeated(s, slot) {
            order[slot] = edit::NOBODY;
        }
    }
    set_party(s, order)
}

/// Set a character's activation. For a main character or Seymour the party order follows, as the two agree in every real
/// save: enabling adds them after the last member, anything else takes them out and moves everyone behind them up. For an
/// optional aeon "obtained" follows, and the Magus Sisters go together.
pub fn set_activation(s: &mut Save, ch: usize, v: u8) -> R {
    if ch <= SEYMOUR {
        let mut order = party_order(s)?;
        if v == edit::ENABLED { join(&mut order, ch as u8)? } else { leave(&mut order, ch as u8) }
        set_party(s, order)?;
    }
    if let Some((bit, group)) = OPTIONAL_AEONS.iter().find(|(_, group)| group.contains(&ch)) {
        s.set_bit(OBTAINED, *bit, v != edit::INACTIVATED)?;
        return group.clone().try_for_each(|ch| edit::set_activation(s, ch, v));
    }
    // Disabled or inactivated, and those who were in the party already.
    edit::set_activation(s, ch, v)
}

/// One switch for each of `OPTIONAL_AEONS`, by its bit.
const OBTAINED: usize = at!(optional_aeons).offset;
/// Anima, Yojimbo and the three Magus Sisters. In every save checked, those obtained are the ones with an activation, and the sisters
/// have the same one.
const OPTIONAL_AEONS: [(usize, std::ops::Range<usize>); 3] = [(0, 13..14), (1, 14..15), (2, 15..18)];

/// "Obtained" is about to be switched for an optional aeon. Those without an activation are enabled, or all of them are inactivated.
pub(crate) fn follow_obtained(s: &mut Save, bit: Bit, on: bool) -> R {
    let Some((_, group)) = OPTIONAL_AEONS.iter().find(|(b, _)| (bit.offset, bit.bit as usize) == (OBTAINED, *b)) else { return Ok(()) };
    for ch in group.clone() {
        if !on || edit::activation(s, ch)? == edit::INACTIVATED {
            edit::set_activation(s, ch, if on { edit::ENABLED } else { edit::INACTIVATED })?;
        }
    }
    Ok(())
}

/// What picking someone, or nobody, in the list of a party-order slot does: those who are in another slot change places
/// with whoever is in this one, and anyone else takes the slot.
pub fn pick_for_party_slot(s: &mut Save, slot: usize, id: u8) -> R {
    let other = (0..CHARACTER_COUNT).find(|&i| i != slot && id != edit::NOBODY && edit::party_member(s, i) == Ok(id));
    match other {
        Some(other) if edit::party_member(s, slot)? != id => swap_party_members(s, slot, other),
        _ => change_party_slot(s, slot, id),
    }
}

/// Put someone else, or nobody, in a party-order slot. After an emptied slot, everyone moves up.
fn change_party_slot(s: &mut Save, slot: usize, id: u8) -> R {
    let mut order = party_order(s)?;
    let old = std::mem::replace(order.get_mut(slot).ok_or(format!("there is no party slot {slot}"))?, id);
    if id == old {
        return Ok(());
    }
    if id == edit::NOBODY {
        close_slot(&mut order, slot);
        close_gaps(&mut order);
    }
    set_party(s, order)
}

/// Give someone who left the party the activation that the real saves nearly always have then: 0 for a main character,
/// and 16 for Seymour if he was enabled. Aeons keep theirs.
fn turn_off(s: &mut Save, ch: usize) -> R {
    match ch {
        0..SEYMOUR => edit::set_activation(s, ch, edit::INACTIVATED),
        SEYMOUR if edit::activation(s, ch)? == edit::ENABLED => edit::set_activation(s, ch, edit::DISABLED),
        _ => Ok(()),
    }
}

/// Whether this activation leaves someone in the party.
pub fn can_set_activation(s: &Save, ch: usize, v: u8) -> bool {
    let party = members(s);
    let alone = party.contains(&(ch as u8)) && party.iter().all(|&id| id as usize == ch);
    ch > SEYMOUR || v == edit::ENABLED || !alone
}

/// Everyone in the party order, without the empty slots.
fn members(s: &Save) -> Vec<u8> {
    (0..CHARACTER_COUNT).filter_map(|slot| edit::party_member(s, slot).ok()).filter(|&id| id != edit::NOBODY).collect()
}

fn join(order: &mut Order, id: u8) -> R {
    if order.contains(&id) {
        return Ok(());
    }
    // Right after the last member. If they are in the very last slot, any empty one will do.
    let after = order.iter().rposition(|&m| m != edit::NOBODY).map_or(0, |last| last + 1);
    let slot = Some(after).filter(|&n| n < CHARACTER_COUNT).or_else(|| order.iter().position(|&m| m == edit::NOBODY));
    order[slot.ok_or("The party order is full")?] = id;
    Ok(())
}

fn leave(order: &mut Order, id: u8) {
    while let Some(slot) = order.iter().position(|&m| m == id) {
        close_slot(order, slot);
        close_gaps(order);
    }
}

/// With slot 4 empty, as in many saves, moving everyone up can leave slot 3 empty.
fn close_gaps(order: &mut Order) {
    while let Some(gap) = edit::gap_in(order) {
        close_slot(order, gap);
    }
}

/// Move everyone behind a party-order slot up by one.
fn close_slot(order: &mut Order, slot: usize) {
    order[slot..].rotate_left(1);
    order[CHARACTER_COUNT - 1] = edit::NOBODY;
}

/// Java ComboActionButtonPanel type 5 ("Set Activation", options Enabled / Disabled /
/// Inactivated = 17 / 16 / 0), `FFXSaveEditor.a(byte)`: writes the byte at 22072 + 148·k for
/// every k while the offset is at most 24588, which is all 18 characters.
///
/// Java left the party order alone. Here it follows, and the first main character in it (or Seymour, without one) stays
/// as they are when the others are turned off, so that the party isn't empty.
pub fn set_activation_everyone(s: &mut Save, v: u8) -> R {
    let stays = members(s).into_iter().map(usize::from).filter(|&ch| ch <= SEYMOUR).min_by_key(|&ch| ch == SEYMOUR).filter(|_| v != edit::ENABLED);
    (0..CHARACTER_COUNT).filter(|&ch| Some(ch) != stays).try_for_each(|ch| set_activation(s, ch, v))
}

// ------------------------------------------------------------------ items

/// Java action 5 ("Get 99 of Every Item"): slot n gets item index n of type 0x20, quantity 99,
/// for all 112 slots. This replaces whatever was in the inventory.
pub fn get_99_of_every_item(s: &mut Save) -> R {
    for n in 0..INVENTORY_SLOTS {
        s.set(ITEM_CODES_OFFSET + 2 * n, &[n as u8, 0x20])?;
        byte(s, ITEM_QUANTITIES_OFFSET + n, MAX_QUANTITY)?;
    }
    Ok(())
}

/// Java action 0 ("Get All Key Items"): Cloudy Mirror off, entries 1-6 on, Rusty Sword on only
/// if bit 694.3 is clear, entries 8-50 on (entry 51, "-", untouched). Each goes through the
/// checkbox (so the mirror and Rusty Sword side effects run).
pub fn get_all_key_items(s: &mut Save) -> R {
    KEY_ITEMS[0].write(s, false)?;
    for f in &KEY_ITEMS[1..7] {
        f.write(s, true)?;
    }
    if !RUSTY_SWORD_FLAGS[0].is_on(s)? {
        KEY_ITEMS[7].write(s, true)?;
    }
    for f in &KEY_ITEMS[8..51] {
        f.write(s, true)?;
    }
    Ok(())
}

/// Not in the Java editor: some of the key items, such as `PRIMERS`, and no other. `sync_copies` updates the count of primers.
pub fn get_key_items(s: &mut Save, items: &[MultiFlag]) -> R {
    items.iter().try_for_each(|f| f.write(s, true).map(|_| ()))
}

pub fn has_key_items(s: &Save, items: &[MultiFlag]) -> Result<bool, String> {
    for f in items {
        if !f.is_on(s)? {
            return Ok(false);
        }
    }
    Ok(true)
}

// ------------------------------------------------------------------ misc

// Where the actions below write.
const LIGHTNING_PRIZES: [usize; 3] = [at!(lightning_prizes).offset, at!(lightning_prizes_earned).offset, at!(lightning_prizes_taken).offset];
const AIRSHIP_DESTINATIONS: usize = at!(airship_destinations_1).offset;
const SANDRAGORAS: usize = at!(sandragoras_1).offset;
const DARK_VALEFOR_GLITCH: usize = at!(besaid_villager_talk).offset;

/// Java action 9 ("Get All Prizes", lightning dodging).
fn lightning_prizes(s: &mut Save) -> R {
    let [flags, to_pick_up, other] = LIGHTNING_PRIZES;
    byte(s, to_pick_up, 0xFF)?;
    byte(s, other, 0)?;
    s.set_bit(flags, 1, true)?;
    s.set_bit(flags, 2, false)?;
    s.set_bit(flags, 3, false)
}

/// Java action 18 ("Unlock Extra Airship Destinations").
fn unlock_airship_destinations(s: &mut Save) -> R {
    byte(s, AIRSHIP_DESTINATIONS, 0xFF)?;
    (0..=2).try_for_each(|b| s.set_bit(AIRSHIP_DESTINATIONS + 1, b, true))
}

/// Java action 24 ("Reset Omega Ruins Treasure").
fn reset_omega_treasure(s: &mut Save) -> R {
    OMEGA_RUINS_CHESTS.iter().try_for_each(|chest| s.set_bit(chest.offset, chest.bit, false))
}

/// Java action 25 ("Get All Luca Theater Spheres").
fn luca_theater_spheres(s: &mut Save) -> R {
    misc::SPHERE_THEATER.fields.iter().try_for_each(|f| f.write(s, f.max).map(drop))
}

/// Java action 56 ("Reset Bikanel Island Sandragoras").
fn reset_sandragoras(s: &mut Save) -> R {
    byte(s, SANDRAGORAS + 1, 0)?;
    s.set_bit(SANDRAGORAS, 0, false)?;
    s.set_bit(SANDRAGORAS, 1, false)
}

/// Java action 57 ("Fix Dark Valefor Glitch"): writes `FFXSaveEditor.aE` forwards at 837.
const DARK_VALEFOR_FIX: [u8; 24] = [16, 1, 13, 1, 2, 1, 20, 13, 20, 1, 1, 3, 19, 6, 1, 22, 2, 1, 1, 1, 21, 19, 15, 2];
fn fix_dark_valefor(s: &mut Save) -> R {
    s.set(DARK_VALEFOR_GLITCH, &DARK_VALEFOR_FIX)
}

// ------------------------------------------------------------------ Apply-time side effects
//
// Some Java buttons also run code every time their dialog's Apply is pressed. These keep summary
// bytes in step with the data they summarise. Here they run after an edit in the matching area.

/// The crest and the sigil of each of the seven celestial weapons.
pub static CRESTS_AND_SIGILS: &[MultiFlag] = KEY_ITEMS.split_at(8).1.split_at(14).0;
/// The 26 Al Bhed Primers.
pub static PRIMERS: &[MultiFlag] = KEY_ITEMS.split_at(22).1.split_at(26).0;

pub(crate) const PRIMER_COUNT: usize = schema::PRIMER_COUNT.offset;
/// Who the load screen shows in the party.
pub(crate) const HEADER_PARTY: Range<usize> = schema::HEADER_PARTY.span();

fn in_wetsuit(s: &Save) -> Result<bool, String> {
    s.bit(273, 0)
}

/// Bring the values that the save holds twice in line: the play time and the gil on the load screen, and how many Al Bhed
/// Primers and Jecht's Spheres there are. The Java editor did this in some of its dialogs only. Here every file that is written goes through
/// it, so it doesn't matter what changed the original: a field, a chapter skip, or a value cloned from another save.
/// `sync_party_header` isn't part of it, as many saves of the game don't follow that rule.
pub fn sync_copies(s: &mut Save) -> R {
    s.header_time = s.game_time;
    s.header_gil = s.gil;
    s.jecht_spheres_found = misc::spheres_found(s)?;
    sync_primer_count(s)
}

/// Item dialog Apply (panel 0): byte 3212 = number of Al Bhed Primers held (key items 22..=47,
/// each counted when every one of its bits is set). Matches both real saves (2 and 26).
fn sync_primer_count(s: &mut Save) -> R {
    let mut n = 0u8;
    for f in PRIMERS {
        n += f.is_on(s)? as u8;
    }
    byte(s, PRIMER_COUNT, n)
}

/// Character dialog Apply (panel 6): bytes 5..=11 mirror party slots 1-7 (15768..), with 7 written
/// as 8, and 6 written as 7 when Rikku wears the wetsuit (bit 273.0).
///
/// Note: in the early real save, party slots 4-5 hold Yuna and Kimahri but bytes 8-9 are 0xFF, so
/// the game itself seems to fill only the first three. This follows the Java editor anyway.
fn sync_party_header(s: &mut Save) -> R {
    let wetsuit = in_wetsuit(s)?;
    for n in HEADER_PARTY {
        let v = match s.u8(PARTY_ORDER_OFFSET + n - HEADER_PARTY.start)? {
            7 => 8,
            6 if wetsuit => 7,
            v => v,
        };
        byte(s, n, v)?;
    }
    Ok(())
}

/// Misc dialog Apply (panel 55): any 6 or 7 in bytes 5..=11 becomes 7 if Rikku wears the wetsuit, else 6.
/// Matches both real saves. Java also copied the game time here, which `sync_copies` does.
pub fn sync_wetsuit(s: &mut Save) -> R {
    let wetsuit = in_wetsuit(s)?;
    for n in HEADER_PARTY {
        let v = s.u8(n)?;
        if v == 6 || v == 7 {
            byte(s, n, if wetsuit { 7 } else { 6 })?;
        }
    }
    Ok(())
}

/// A button on the Misc / Flags tab.
pub struct MiscAction {
    pub label: &'static str,
    pub run: fn(&mut Save) -> R,
}

/// Extra airship destinations.
pub const UNLOCK_AIRSHIP: MiscAction = MiscAction { label: "Unlock extra", run: unlock_airship_destinations };
pub const ALL_THEATER_SPHERES: MiscAction = MiscAction { label: "Get all", run: luca_theater_spheres };
pub const ALL_LIGHTNING_PRIZES: MiscAction = MiscAction { label: "Get all prizes", run: lightning_prizes };
pub const RESET_SANDRAGORAS: MiscAction = MiscAction { label: "Reset Bikanel Island Sandragoras", run: reset_sandragoras };
pub const RESET_OMEGA_TREASURE: MiscAction = MiscAction { label: "Reset Omega Ruins Treasure", run: reset_omega_treasure };
pub const FIX_DARK_VALEFOR: MiscAction = MiscAction { label: "Fix Dark Valefor Glitch", run: fix_dark_valefor };
pub const ALL_OVERDRIVES: MiscAction = MiscAction { label: "Get all", run: get_all_overdrives };

/// Every action above.
pub static MISC_ACTIONS: &[MiscAction] = &[
    UNLOCK_AIRSHIP, ALL_THEATER_SPHERES, ALL_LIGHTNING_PRIZES, RESET_SANDRAGORAS, RESET_OMEGA_TREASURE, FIX_DARK_VALEFOR,
    ALL_OVERDRIVES,
];

#[cfg(test)]
#[path = "../tests/unit/actions.rs"]
mod tests;
