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
use crate::bits::{MultiFlag, RUSTY_SWORD_FLAGS};
use crate::edit::{self, Stat, CHARACTER_COUNT, FIRST_AEON, INVENTORY_SLOTS, ITEM_CODES_OFFSET, ITEM_QUANTITIES_OFFSET, MAX_QUANTITY, PARTY_ORDER_OFFSET, SEYMOUR, TIDUS};
use crate::flags::OVERDRIVES;
use crate::misc;
use crate::overdrives;
use crate::misc_flags::KEY_ITEMS;
use crate::save::Save;
use crate::monsters;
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

/// The part of `max_stats` for one of the `edit::BASE_STATS`: activates every node of that stat on the whole
/// grid, then sets the base stat to what is missing to the limit, but not below the
/// starting value. Nothing else changes.
fn max_stat(s: &mut Save, ch: usize, stat: &Stat) -> R {
    if let Some((lo, hi)) = sphere::nodes_for(stat).map(|n| n.types()) {
        sphere::set_category(s, Some(ch), lo, hi, true)?;
    }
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
/// save: enabling adds them after the last member, anything else takes them out and moves everyone behind them up.
pub fn set_activation(s: &mut Save, ch: usize, v: u8) -> R {
    if ch <= SEYMOUR {
        let mut order = party_order(s)?;
        if v == edit::ENABLED { join(&mut order, ch as u8)? } else { leave(&mut order, ch as u8) }
        set_party(s, order)?;
    }
    // Disabled or inactivated, and those who were in the party already.
    edit::set_activation(s, ch, v)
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
        if !f.java_checked(s)? {
            return Ok(false);
        }
    }
    Ok(true)
}

// ------------------------------------------------------------------ misc

// Where the actions below write, for `unmapped` too: other bits there have no field in the editor.
pub(crate) const LIGHTNING_PRIZES: [usize; 3] = [1075, 1076, 1090];
pub(crate) const AIRSHIP_DESTINATIONS: usize = 3265;
pub(crate) const OMEGA_TREASURE: usize = 1022;
pub(crate) const SANDRAGORAS: usize = 765;
pub(crate) const DARK_VALEFOR_GLITCH: usize = 837;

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

/// Java action 21 ("Capture All Monsters"): bytes 16972..=17075 to 10.
pub(crate) fn capture_all_monsters(s: &mut Save) -> R {
    s.set(monsters::CAPTURED, &[monsters::MOST as u8; monsters::FIENDS])
}

/// Java action 24 ("Reset Omega Ruins Treasure").
fn reset_omega_treasure(s: &mut Save) -> R {
    for b in 3..=7 {
        s.set_bit(OMEGA_TREASURE, b, false)?;
    }
    s.set_bit(OMEGA_TREASURE + 1, 0, false)?;
    s.set_bit(OMEGA_TREASURE + 1, 1, false)
}

/// Java action 25 ("Get All Luca Theater Spheres").
fn luca_theater_spheres(s: &mut Save) -> R {
    misc::SPHERE_THEATER.fields.iter().try_for_each(|f| f.write(s, f.max()).map(drop))
}

/// Java action 56 ("Reset Bikanel Island Sandragoras").
fn reset_sandragoras(s: &mut Save) -> R {
    byte(s, SANDRAGORAS + 1, 0)?;
    s.set_bit(SANDRAGORAS, 0, false)?;
    s.set_bit(SANDRAGORAS, 1, false)
}

/// Java action 57 ("Fix Dark Valefor Glitch"): writes `FFXSaveEditor.aE` forwards at 837.
pub(crate) const DARK_VALEFOR_FIX: [u8; 24] = [16, 1, 13, 1, 2, 1, 20, 13, 20, 1, 1, 3, 19, 6, 1, 22, 2, 1, 1, 1, 21, 19, 15, 2];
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

pub(crate) const PRIMER_COUNT: usize = 3212;
/// Who the load screen shows in the party.
pub(crate) const HEADER_PARTY: Range<usize> = 5..12;
/// The load screen's copy of `misc::GAME_TIME`.
pub(crate) const HEADER_TIME: usize = 16;
/// The load screen's copy of the gil.
pub(crate) const HEADER_GIL: usize = 20;

fn in_wetsuit(s: &Save) -> Result<bool, String> {
    s.bit(273, 0)
}

/// Bring the values that the save holds twice in line: the play time and the gil on the load screen, and how many Al Bhed
/// Primers there are. The Java editor did this in some of its dialogs only. Here every file that is written goes through
/// it, so it doesn't matter what changed the original: a field, a chapter skip, or a value cloned from another save.
/// `sync_party_header` isn't part of it, as many saves of the game don't follow that rule.
pub fn sync_copies(s: &mut Save) -> R {
    for (from, to) in [(misc::GAME_TIME, HEADER_TIME), (misc::GIL, HEADER_GIL)] {
        let v = s.uint(from, 4)?;
        s.set_uint(to, 4, v)?;
    }
    sync_primer_count(s)
}

/// Item dialog Apply (panel 0): byte 3212 = number of Al Bhed Primers held (key items 22..=47,
/// each counted when every one of its bits is set). Matches both real saves (2 and 26).
fn sync_primer_count(s: &mut Save) -> R {
    let mut n = 0u8;
    for f in PRIMERS {
        n += f.java_checked(s)? as u8;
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

pub const CAPTURE_ALL_MONSTERS: MiscAction = MiscAction { label: "Capture all", run: capture_all_monsters };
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
    CAPTURE_ALL_MONSTERS, UNLOCK_AIRSHIP, ALL_THEATER_SPHERES, ALL_LIGHTNING_PRIZES, RESET_SANDRAGORAS, RESET_OMEGA_TREASURE, FIX_DARK_VALEFOR,
    ALL_OVERDRIVES,
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::char_offset;
    use crate::flags::CHARACTER_STRIDE;
    use crate::fixtures::{early, later};

    #[test]
    fn only_tidus_in_party_matches_the_games_solo_saves() {
        for (seymour, after) in [(0, 0), (16, 16), (17, 16)] {
            let mut s = later();
            edit::set_activation(&mut s, 0, 0).unwrap();
            edit::set_activation(&mut s, SEYMOUR, seymour).unwrap();
            let mut want = s.buf.clone();
            only_tidus_in_party(&mut s).unwrap();
            // The party order, and its copy in the header.
            for start in [PARTY_ORDER_OFFSET..PARTY_ORDER_OFFSET + 18, 5..12] {
                want[start.clone()].fill(0xFF);
                want[start.start] = 0;
            }
            for (ch, v) in [17, 0, 0, 0, 0, 0, 0, after].into_iter().enumerate() {
                want[22072 + CHARACTER_STRIDE * ch] = v;
            }
            assert_eq!(s.buf, want, "nothing else changes");
        }
    }

    #[test]
    fn fixing_a_stat_does_what_max_stats_does_to_it() {
        for (i, stat) in edit::BASE_STATS.iter().enumerate() {
            // HP and MP of the party have a rule of their own.
            for ch in [0, 5, SEYMOUR].into_iter().filter(|&ch| i > 1 || ch == SEYMOUR) {
                let mut s = later();
                let raw_max = if stat.size == 1 { 255 } else { 120_000 };
                s.set_uint(char_offset(stat.offset, ch), stat.size, raw_max).unwrap();
                let (mut fixed, mut maxed) = (s.clone(), s.clone());
                fix_stat(&mut fixed, ch, stat).unwrap();
                max_stats(&mut maxed, ch).unwrap();
                let total = |s: &Save| edit::read_stat(s, stat, ch).unwrap() + stat_caps::sphere_bonus(s, ch, stat);
                assert_eq!((total(&fixed), total(&maxed)), (stat.max, stat.max), "{} of {ch}", stat.label);
                assert_eq!(edit::read_stat(&fixed, stat, ch), edit::read_stat(&maxed, stat, ch));
                // The other stats and their nodes, and everyone else's nodes, stay.
                for other in edit::BASE_STATS.iter().filter(|o| o.label != stat.label) {
                    assert_eq!(edit::read_stat(&fixed, other, ch), edit::read_stat(&s, other, ch));
                    assert_eq!(stat_caps::sphere_bonus(&fixed, ch, other), stat_caps::sphere_bonus(&s, ch, other));
                }
                for c in (0..sphere::PARTY).filter(|&c| c != ch) {
                    assert_eq!(stat_caps::sphere_bonus(&fixed, c, stat), stat_caps::sphere_bonus(&s, c, stat));
                }
                // Sphere levels, AP, gauge and kills too.
                for o in [22052, 22085, 22087, 22088, 22112] {
                    assert_eq!(fixed.uint(char_offset(o, ch), 1), s.uint(char_offset(o, ch), 1));
                }
                if i > 1 {
                    assert_eq!(fixed.uint(char_offset(22056, ch), 4), s.uint(char_offset(22056, ch), 4), "current HP");
                }
            }
        }
    }

    #[test]
    fn fixing_hp_or_mp_resets_the_base() {
        for (i, label) in ["Base HP", "Base MP"].into_iter().enumerate() {
            let stat = &edit::BASE_STATS[i];
            assert_eq!(stat.label, label);
            for ch in 0..sphere::PARTY {
                let mut s = later();
                edit::write_stat(&mut s, stat, ch, stat.max).unwrap();
                let start = edit::read_stat(&later(), stat, ch).unwrap();
                let mut want = s.clone();
                edit::write_stat(&mut want, stat, ch, start).unwrap();
                stat_caps::fill(&mut want, ch).unwrap();
                fix_stat(&mut s, ch, stat).unwrap();
                assert!(s.buf == want.buf && stat_caps::over_now(&s, ch, stat).is_none());
            }
        }
        // With every node too, where the nodes stay and pass the limit on their own.
        let mut s = later();
        max_stats(&mut s, 0).unwrap();
        let nodes = stat_caps::sphere_bonus(&s, 0, &edit::BASE_HP);
        fix_stat(&mut s, 0, &edit::BASE_HP).unwrap();
        assert_eq!((edit::read_stat(&s, &edit::BASE_HP, 0), stat_caps::sphere_bonus(&s, 0, &edit::BASE_HP)), (Ok(520), nodes));
        assert_eq!(edit::read_stat(&s, &edit::BASE_MP, 0), Ok(8659), "MP stays");
        assert_eq!(stat_caps::over_now(&s, 0, &edit::BASE_HP), None);
    }

    /// A grid with too many Strength nodes: only the base goes down, or nothing does.
    #[test]
    fn fixing_a_stat_with_too_many_nodes() {
        let strength = &edit::STRENGTH;
        let mut s = later();
        (0..100).for_each(|n| s.set(sphere::node_offset(n), &[5, 0]).unwrap());
        assert!(stat_caps::grid_total(&s, strength) >= 255);
        for n in 0..10 {
            crate::fixtures::set_activated(&mut s, n, 0, true);
        }
        edit::write_stat(&mut s, strength, 0, 255).unwrap();
        let nodes = stat_caps::sphere_bonus(&s, 0, strength);
        fix_stat(&mut s, 0, strength).unwrap();
        assert_eq!(stat_caps::sphere_bonus(&s, 0, strength), nodes);
        assert_eq!(edit::read_stat(&s, strength, 0), Ok(255 - nodes));
        // Not below the 15 Tidus starts with, though 252 from the nodes leaves only 3.
        let mut most = s.clone();
        (0..63).for_each(|n| crate::fixtures::set_activated(&mut most, n, 0, true));
        assert_eq!(stat_caps::sphere_bonus(&most, 0, strength), 252);
        fix_stat(&mut most, 0, strength).unwrap();
        assert_eq!((edit::read_stat(&most, strength, 0), stat_caps::too_high(&most, 0, strength)), (Ok(15), None));
        (0..100).for_each(|n| s.set(sphere::node_offset(n), &[5, 1]).unwrap());
        assert_eq!(stat_caps::over_base_max(&s, 0, strength), None, "no base stat would do");
        let before = s.buf.clone();
        assert!(fix_stat(&mut s, 0, strength).is_err());
        assert_eq!(s.buf, before);
    }

    #[test]
    fn all_overdrive_modes_go_to_everyone_but_the_aeons() {
        let mut s = later();
        let before = s.buf.clone();
        get_all_overdrive_modes(&mut s, &mut Counts::default(), FIRST_AEON).unwrap();
        assert_eq!(s.buf, before, "one aeon");
        get_all_overdrive_modes_everyone(&mut s, &mut Counts::default()).unwrap();
        let mut want = before;
        for ch in 0..FIRST_AEON {
            let b = CHARACTER_STRIDE * ch;
            want[b + 22124..b + 22158].fill(0);
            want[b + 22164..b + 22166].fill(0xFF);
            want[b + 22166] |= 1;
        }
        assert_eq!(s.buf, want);
    }

    #[test]
    fn party_members_swap_and_lose_repeats() {
        let mut s = later();
        s.set(PARTY_ORDER_OFFSET, &[0xFF; CHARACTER_COUNT]).unwrap();
        s.set(PARTY_ORDER_OFFSET, &[0, 1, 0, 0xFF, 1, 5]).unwrap();
        empty_repeated_party_members(&mut s).unwrap();
        assert_eq!(s.get(PARTY_ORDER_OFFSET, 7).unwrap(), [0, 1, 0xFF, 0xFF, 0xFF, 5, 0xFF]);
        swap_party_members(&mut s, 1, 5).unwrap();
        assert_eq!(s.get(PARTY_ORDER_OFFSET, 7).unwrap(), [0, 5, 0xFF, 0xFF, 0xFF, 1, 0xFF]);
        // The header has the same seven.
        assert_eq!(s.get(5, 7).unwrap(), [0, 5, 0xFF, 0xFF, 0xFF, 1, 0xFF]);
    }

    /// The first slots of the party order.
    fn order(s: &Save) -> Vec<u8> {
        s.get(PARTY_ORDER_OFFSET, 8).unwrap().to_vec()
    }

    #[test]
    fn the_party_order_follows_the_activation() {
        const NO: u8 = edit::NOBODY;
        const KIMAHRI: usize = 3;
        let mut s = later();
        only_tidus_in_party(&mut s).unwrap();
        assert!(!can_set_activation(&s, TIDUS, 0) && set_activation(&mut s, TIDUS, 0).is_err(), "the last one stays");
        assert_eq!((order(&s)[0], edit::activation(&s, TIDUS)), (0, Ok(17)));
        set_activation(&mut s, KIMAHRI, 17).unwrap();
        set_activation(&mut s, 1, 17).unwrap();
        // Again changes nothing.
        set_activation(&mut s, KIMAHRI, 17).unwrap();
        assert_eq!(order(&s), [0, 3, 1, NO, NO, NO, NO, NO]);
        // The header has the same.
        assert_eq!(s.get(HEADER_PARTY.start, 7).unwrap(), &order(&s)[..7]);
        set_activation(&mut s, TIDUS, 16).unwrap();
        assert_eq!(order(&s), [3, 1, NO, NO, NO, NO, NO, NO]);
        assert_eq!(s.get(HEADER_PARTY.start, 7).unwrap(), &order(&s)[..7]);

        // A real order with an empty slot 4: whoever is behind it moves up too.
        s.set(PARTY_ORDER_OFFSET, &[0, 1, 2, NO, 4, 5]).unwrap();
        set_activation(&mut s, 1, 0).unwrap();
        assert_eq!(order(&s), [0, 2, 4, 5, NO, NO, NO, NO]);
        // Later gaps stay where they are for those in front of them.
        s.set(PARTY_ORDER_OFFSET, &[0, 1, 2, NO, 4, 5]).unwrap();
        set_activation(&mut s, 5, 0).unwrap();
        assert_eq!(order(&s), [0, 1, 2, NO, 4, NO, NO, NO]);
        set_activation(&mut s, 5, 17).unwrap();
        assert_eq!(order(&s), [0, 1, 2, NO, 4, 5, NO, NO]);
        // Seymour is like the others, and goes back out either way.
        for off in [16, 0] {
            set_activation(&mut s, SEYMOUR, 17).unwrap();
            assert_eq!((order(&s), edit::activation(&s, SEYMOUR)), (vec![0, 1, 2, NO, 4, 5, 7, NO], Ok(17)));
            set_activation(&mut s, SEYMOUR, off).unwrap();
            assert_eq!((order(&s), edit::activation(&s, SEYMOUR)), (vec![0, 1, 2, NO, 4, 5, NO, NO], Ok(off)));
        }
        // The aeons don't join by themselves.
        let before = order(&s);
        (FIRST_AEON..CHARACTER_COUNT).for_each(|ch| set_activation(&mut s, ch, 17).unwrap());
        assert_eq!(order(&s), before);
        // With the very last slot taken, there is still room.
        s.set(PARTY_ORDER_OFFSET + 17, &[8]).unwrap();
        set_activation(&mut s, 6, 17).unwrap();
        assert_eq!(order(&s), [0, 1, 2, 6, 4, 5, NO, NO]);
    }

    #[test]
    fn leaving_a_party_slot_inactivates() {
        const NO: u8 = edit::NOBODY;
        let mut s = later();
        only_tidus_in_party(&mut s).unwrap();
        for ch in [1, 3, 5] {
            set_activation(&mut s, ch, 17).unwrap();
        }
        change_party_slot(&mut s, 1, NO).unwrap();
        assert_eq!((order(&s)[..4].to_vec(), edit::activation(&s, 1)), (vec![0, 3, 5, NO], Ok(0)));
        assert_eq!(s.get(HEADER_PARTY.start, 7).unwrap(), &order(&s)[..7]);
        // Someone else takes Kimahri's place, here an aeon, whose own activation stays.
        let valefor = edit::activation(&s, 8);
        change_party_slot(&mut s, 1, 8).unwrap();
        assert_eq!((order(&s)[..4].to_vec(), edit::activation(&s, 3)), (vec![0, 8, 5, NO], Ok(0)));
        change_party_slot(&mut s, 1, NO).unwrap();
        assert_eq!((order(&s)[..4].to_vec(), edit::activation(&s, 8)), (vec![0, 5, NO, NO], valefor));
        // Seymour is turned off too, but to another value.
        for before in [17, 16, 0] {
            edit::set_activation(&mut s, SEYMOUR, before).unwrap();
            change_party_slot(&mut s, 2, 7).unwrap();
            assert_eq!(edit::activation(&s, SEYMOUR), Ok(17), "going in enables him");
            change_party_slot(&mut s, 2, NO).unwrap();
            assert_eq!((order(&s)[..4].to_vec(), edit::activation(&s, SEYMOUR)), (vec![0, 5, NO, NO], Ok(16)));
        }
        // Whoever is in another slot too is still in the party.
        s.set(PARTY_ORDER_OFFSET + 2, &[5]).unwrap();
        change_party_slot(&mut s, 2, NO).unwrap();
        assert_eq!((order(&s)[..4].to_vec(), edit::activation(&s, 5)), (vec![0, 5, NO, NO], Ok(17)));
        // The same choice again, or the last one in the party, changes nothing.
        change_party_slot(&mut s, 1, 5).unwrap();
        change_party_slot(&mut s, 1, NO).unwrap();
        let before = s.buf.clone();
        assert!(change_party_slot(&mut s, 0, NO).is_err());
        assert_eq!(s.buf, before);
    }

    #[test]
    fn the_party_order_and_the_activation_change_together() {
        let mut s = later();
        only_tidus_in_party(&mut s).unwrap();
        let aeon = edit::activation(&s, 8);
        let with = |ids: &[u8]| std::array::from_fn(|i| ids.get(i).copied().unwrap_or(edit::NOBODY));
        let on = |s: &Save| (0..=SEYMOUR).filter(|&ch| edit::activation(s, ch) == Ok(17)).collect::<Vec<_>>();
        set_party(&mut s, with(&[7, 2, 8, 0])).unwrap();
        assert_eq!((order(&s)[..5].to_vec(), on(&s)), (vec![7, 2, 8, 0, edit::NOBODY], vec![0, 2, 7]));
        assert_eq!(s.get(HEADER_PARTY.start, 4).unwrap(), [8, 2, 8, 0], "the load screen has 8 for Seymour");
        // Someone who stays keeps an activation that doesn't fit.
        edit::set_activation(&mut s, 2, 16).unwrap();
        set_party(&mut s, with(&[2, 3])).unwrap();
        assert_eq!((on(&s), edit::activation(&s, 2), edit::activation(&s, SEYMOUR)), (vec![3], Ok(16), Ok(16)));
        assert_eq!(edit::activation(&s, 8), aeon);
        let before = s.buf.clone();
        assert!(set_party(&mut s, with(&[])).is_err() && s.buf == before);
    }

    #[test]
    fn picking_a_party_member_swaps_any_two_slots() {
        let mut s = later();
        only_tidus_in_party(&mut s).unwrap();
        [1, 2, 3, 4].into_iter().for_each(|ch| set_activation(&mut s, ch, 17).unwrap());
        let activations = |s: &Save| -> Vec<u8> { (0..CHARACTER_COUNT).map(|ch| edit::activation(s, ch).unwrap()).collect() };
        let before = activations(&s);
        // Slot 5 to slot 1.
        pick_for_party_slot(&mut s, 0, 4).unwrap();
        assert_eq!(order(&s)[..5], [4, 1, 2, 3, 0]);
        assert_eq!(s.get(HEADER_PARTY.start, 7).unwrap(), &order(&s)[..7]);
        // Themselves again.
        pick_for_party_slot(&mut s, 0, 4).unwrap();
        assert_eq!((order(&s)[..5].to_vec(), activations(&s)), (vec![4, 1, 2, 3, 0], before));
        // Someone new still takes the slot.
        pick_for_party_slot(&mut s, 5, 6).unwrap();
        assert_eq!((order(&s)[5], edit::activation(&s, 6)), (6, Ok(17)));
        pick_for_party_slot(&mut s, 5, edit::NOBODY).unwrap();
        assert_eq!((order(&s)[5], edit::activation(&s, 6)), (edit::NOBODY, Ok(0)));
    }

    #[test]
    fn set_activation_everyone_keeps_someone_in_the_party() {
        let mut s = later();
        let first = edit::party_member(&s, 0).unwrap();
        let activations = |s: &Save| -> Vec<u8> { (0..CHARACTER_COUNT).map(|ch| edit::activation(s, ch).unwrap()).collect() };
        for v in [16, 0] {
            set_activation_everyone(&mut s, v).unwrap();
            assert!(activations(&s).iter().enumerate().all(|(ch, &a)| a == if ch == first as usize { 17 } else { v }));
            assert_eq!(order(&s)[..2], [first, edit::NOBODY]);
        }
        set_activation_everyone(&mut s, 17).unwrap();
        assert_eq!(activations(&s), [17; CHARACTER_COUNT]);
        let mut party = members(&s);
        assert_eq!(party[0], first);
        party.sort();
        assert_eq!(party, [0, 1, 2, 3, 4, 5, 6, 7]);
        // Seymour can't be turned off either if he is the last one, but a main character is kept rather than him.
        set_party(&mut s, std::array::from_fn(|i| if i == 0 { 7 } else { edit::NOBODY })).unwrap();
        assert!(!can_set_activation(&s, SEYMOUR, 0) && set_activation(&mut s, SEYMOUR, 0).is_err());
        set_activation_everyone(&mut s, 0).unwrap();
        assert_eq!((members(&s), edit::activation(&s, SEYMOUR)), (vec![7], Ok(17)));
        set_activation(&mut s, 3, 17).unwrap();
        set_activation_everyone(&mut s, 0).unwrap();
        assert_eq!((members(&s), edit::activation(&s, SEYMOUR)), (vec![3], Ok(0)));
    }

    #[test]
    fn apply_syncs_already_hold_on_real_saves() {
        for mut s in [early(), later()] {
            let before = s.buf.clone();
            sync_copies(&mut s).unwrap();
            sync_wetsuit(&mut s).unwrap();
            assert_eq!(s.buf, before, "gil, primer count and time copy already match what the game wrote");
        }
        let mut s = later();
        let before = s.buf.clone();
        sync_party_header(&mut s).unwrap();
        assert_eq!(s.buf, before);
    }

    #[test]
    fn max_stats_without_a_grid_matches_java_but_for_the_real_maximum() {
        for ch in sphere::PARTY..CHARACTER_COUNT {
            let total = |stat: &Stat| edit::read_stat(&later(), &aeon::total_stat(stat), ch).unwrap();
            let mut s = later();
            let mut want = s.buf.clone();
            // An edited gauge maximum is put back.
            s.buf[CHARACTER_STRIDE * ch + 22086] = 255;
            max_stats(&mut s, ch).unwrap();
            let b = CHARACTER_STRIDE * ch;
            // The aeons have Break HP Limit and Break MP Limit armor; Seymour doesn't.
            let (hp, mp) = if ch >= FIRST_AEON { (99999, 9999) } else { (9999, 999) };
            for (o, v) in [(22032, 99999u32), (22036, 9999), (22052, 0), (22056, hp), (22060, mp), (22064, hp), (22068, mp), (22112, 10000)] {
                want[b + o..b + o + 4].copy_from_slice(&v.to_le_bytes());
            }
            want[b + 22040..=b + 22047].fill(255);
            if ch >= FIRST_AEON {
                // Java wrote the limits themselves as the bonus.
                for (i, stat) in edit::BASE_STATS.iter().enumerate() {
                    let bonus = stat.max - total(stat);
                    match i {
                        0 | 1 => want[b + stat.offset..][..4].copy_from_slice(&bonus.to_le_bytes()),
                        _ => want[b + stat.offset] = bonus as u8,
                    }
                }
                want[b + 22075..=b + 22082].fill(255);
            }
            want[b + 22085] = if ch >= FIRST_AEON { 20 } else { 100 };
            want[b + 22087] = 99;
            want[b + 22088] = 101;
            assert_eq!(s.buf, want, "character {ch}");
        }
    }

    #[test]
    fn max_stats_counts_the_sphere_grid() {
        for before in [early(), later()] {
            for ch in 0..sphere::PARTY {
                let mut s = before.clone();
                max_stats(&mut s, ch).unwrap();
                for i in 0..sphere::NODE_SLOTS {
                    let t = sphere::node_type(&s, i).unwrap();
                    assert_eq!(t, sphere::node_type(&before, i).unwrap());
                    for c in 0..sphere::PARTY {
                        let was = sphere::activated(&before, i, c).unwrap();
                        let want = was || (c == ch && sphere::is_stat(t));
                        assert_eq!(sphere::activated(&s, i, c).unwrap(), want, "node {i}, character {c}");
                    }
                }
                for stat in edit::BASE_STATS {
                    let base = edit::read_stat(&s, stat, ch).unwrap();
                    assert_eq!(base + stat_caps::sphere_bonus(&s, ch, stat), stat.max, "{} of {ch}", stat.label);
                    // Without the armor, only the armor is missing: the nodes reach 9999 and 999 alone.
                    if edit::BASE_STATS[..2].contains(stat) {
                        assert!(stat_caps::over_now(&s, ch, stat).unwrap().needs_armor());
                    }
                    for other in (0..CHARACTER_COUNT).filter(|&c| c != ch) {
                        assert_eq!(edit::read_stat(&s, stat, other), edit::read_stat(&before, stat, other));
                    }
                }
                let stored = |o| s.uint(CHARACTER_STRIDE * ch + o, 4).unwrap();
                assert_eq!((stored(22056), stored(22060)), stat_caps::maximum(&s, ch).unwrap());
                let once = s.buf.clone();
                max_stats(&mut s, ch).unwrap();
                assert_eq!(s.buf, once, "a second click changes nothing");
            }
        }
        // The standard grid's own nodes, as a check on the numbers.
        let mut s = later();
        max_stats(&mut s, 0).unwrap();
        assert_eq!((s.uint(22032, 4), s.uint(22036, 4), s.u8(22040)), (Ok(99999 - 19400), Ok(9999 - 1340), Ok(255 - 172)));
    }

    #[test]
    fn max_stats_when_the_nodes_alone_pass_the_limit() {
        let mut s = later();
        sphere::max_sphere_grid(&mut s).unwrap();
        max_stats(&mut s, 0).unwrap();
        let base = |l: &str| edit::read_stat(&s, edit::BASE_STATS.iter().find(|x| x.label == l).unwrap(), 0).unwrap();
        assert_eq!((base("Base HP"), base("Base MP"), base("Strength")), (520, 9999 - 1020, 15), "where the game starts them");
        assert_eq!(base("Accuracy"), 255, "no accuracy nodes are left on the grid");
    }

    #[test]
    fn get_99_fills_every_slot_in_order() {
        let mut s = early();
        get_99_of_every_item(&mut s).unwrap();
        let inv = edit::inventory(&s).unwrap();
        assert_eq!(inv[6].name(), "Phoenix Down");
        assert!(inv.iter().all(|x| x.quantity == 99 && x.kind == 0x20));
        assert!(edit::duplicate_slots(&s).unwrap().is_empty());
    }

    #[test]
    fn key_items_get_all_leaves_cloudy_mirror_and_counts_primers() {
        let mut s = early();
        get_all_key_items(&mut s).unwrap();
        sync_copies(&mut s).unwrap();
        assert!(!KEY_ITEMS[0].java_checked(&s).unwrap());
        assert!(KEY_ITEMS[1].java_checked(&s).unwrap());
        assert_eq!(s.u8(3212).unwrap(), 26);
    }

    #[test]
    fn get_key_items_leaves_the_others() {
        assert_eq!((PRIMERS.len(), CRESTS_AND_SIGILS.len()), (26, 14));
        assert!(PRIMERS.iter().all(|f| f.label.starts_with("Al Bhed Primer")));
        assert!(CRESTS_AND_SIGILS.iter().all(|f| f.label.contains("Crest") || f.label.contains("Sigil")));
        for items in [PRIMERS, CRESTS_AND_SIGILS] {
            let mut s = early();
            let before = s.clone();
            assert!(!has_key_items(&s, items).unwrap());
            get_key_items(&mut s, items).unwrap();
            assert!(has_key_items(&s, items).unwrap());
            let bits = |o: usize| items.iter().flat_map(|f| f.bits).filter(|b| b.offset == o).fold(0u8, |m, b| m | 1 << b.bit);
            for o in 0..s.buf.len() {
                assert_eq!(s.buf[o], before.buf[o] | bits(o), "byte {o}");
            }
            sync_copies(&mut s).unwrap();
            let primers = PRIMERS.iter().filter(|f| f.java_checked(&s).unwrap()).count();
            assert_eq!(s.u8(PRIMER_COUNT).unwrap() as usize, primers);
        }
    }

    #[test]
    fn misc_actions_only_touch_their_bytes() {
        let mut s = later();
        let before = s.buf.clone();
        capture_all_monsters(&mut s).unwrap();
        let changed: Vec<usize> = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).collect();
        assert!(changed.iter().all(|&i| (16972..=17075).contains(&i)));
        fix_dark_valefor(&mut s).unwrap();
        assert_eq!(s.get(837, 24).unwrap(), DARK_VALEFOR_FIX);
    }
}
