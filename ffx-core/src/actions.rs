//! Bulk actions and Apply-time side effects, ported from `ffxed.ui.panels.ActionButtonPanel` (and the
//! `FFXSaveEditor` helpers it calls). Each function names the Java action number it ports.
//!
//! Java helpers used below, for reading the port against the source:
//! * `saveData.a(off, byte)` writes one byte.
//! * `saveData.b(off, byte[])` writes the array *backwards* from `off` (so `b(22035, {0,1,-122,-97})`
//!   stores 99999 little-endian at 22032).
//! * `saveData.c(off, byte[])` writes the array forwards.
//! * `saveData.a(off, bit, v)` / `b(off, bit, v)` set a bit (the first normalises bits above 7).

use crate::edit::{self, char_offset, CHARACTER_COUNT, FIRST_AEON, PARTY_ORDER_OFFSET};
use crate::flags::{CHARACTER_STRIDE, OVERDRIVES, OVERDRIVE_MODE_COUNTERS, OVERDRIVE_MODE_FLAGS};
use crate::misc_flags::KEY_ITEMS;
use crate::save::Save;
use crate::sphere;

type R = Result<(), String>;

/// Seymour's character number, after the seven main characters.
const SEYMOUR: usize = 7;

fn byte(s: &mut Save, off: usize, v: u8) -> R {
    s.set(off, &[v])
}

// ------------------------------------------------------------------ characters

/// Java action 44 (one character, "Max Stats") and 7 (every character, "Max All Stats").
/// Both set the same fields (`FFXSaveEditor.a(boolean)` and the action 7 loop):
/// base HP 99999, base MP 9999, the eight base stats 255, sphere level 99 / 101 used,
/// overdrive gauge 255, enemies defeated 10000, AP 0, current HP 99999, current MP 9999.
pub fn max_stats(s: &mut Save, ch: usize) -> R {
    let b = CHARACTER_STRIDE * ch;
    s.set_uint(b + 22032, 4, 99999)?;
    s.set_uint(b + 22036, 4, 9999)?;
    s.set_uint(b + 22056, 4, 99999)?;
    s.set_uint(b + 22060, 4, 9999)?;
    for o in 22040..=22047 {
        byte(s, b + o, 255)?;
    }
    byte(s, b + 22087, 99)?;
    byte(s, b + 22088, 101)?;
    s.set_uint(b + 22052, 4, 0)?;
    byte(s, b + 22085, 255)?;
    s.set_uint(b + 22112, 4, 10000)
}

/// Java action 7.
pub fn max_all_stats(s: &mut Save) -> R {
    (0..CHARACTER_COUNT).try_for_each(|c| max_stats(s, c))
}

/// Ability bit numbers (from 22090) that "Get All Abilities" turns on: 1, 6..=32, 34..=85, 88..=95.
/// Attack, Switch, Weapon, Armor, Escape (0, 2-5), bit 33, and Dismiss (86-87) are left alone.
pub fn all_ability_bits() -> impl Iterator<Item = usize> {
    std::iter::once(1).chain(6..33).chain(34..86).chain(88..96)
}

/// Java action 1 (one character, "Get All", through the checkboxes) and 8 (every character).
pub fn get_all_abilities(s: &mut Save, ch: usize) -> R {
    all_ability_bits().try_for_each(|b| s.set_bit(char_offset(22090, ch), b, true))
}

pub fn get_all_abilities_everyone(s: &mut Save) -> R {
    (0..CHARACTER_COUNT).try_for_each(|c| get_all_abilities(s, c))
}

/// Java action 10 ("Remove All"): clears every ability checkbox from index 9 on (keeps Attack,
/// Switch, Item, Weapon, Armor, Escape, Shield, Boost, Dismiss), then for the seven party members
/// also deactivates their sphere grid nodes whose type is 42..=126 (`FFXSaveEditor.a(ch, aw[1], false)`).
pub fn remove_all_abilities(s: &mut Save, ch: usize) -> R {
    for f in &crate::flags::CHARACTER_ABILITIES[9..] {
        edit::set_character_flag(s, f, ch, false)?;
    }
    let (_, lo, hi) = sphere::CATEGORIES[1];
    sphere::set_category(s, Some(ch), lo, hi, false)
}

/// Java action 43 (one character, "Get All Overdrive Modes"): ticks the first 17 modes
/// (Stoic..Loner) and sets their counters to 0. Unlike Java, it leaves an aeon as it is, because
/// aeons can't use those modes.
pub fn get_all_overdrive_modes(s: &mut Save, ch: usize) -> R {
    if ch >= FIRST_AEON {
        return Ok(());
    }
    for (f, c) in OVERDRIVE_MODE_FLAGS.iter().zip(OVERDRIVE_MODE_COUNTERS).take(17) {
        edit::set_character_flag(s, f, ch, true)?;
        s.set_uint(char_offset(c.offset, ch), c.size, 0)?;
    }
    Ok(())
}

/// Java action 42 (every character): the same for Tidus through Seymour. Java also did it to the
/// aeons.
pub fn get_all_overdrive_modes_everyone(s: &mut Save) -> R {
    (0..FIRST_AEON).try_for_each(|ch| get_all_overdrive_modes(s, ch))
}

/// Java action 4 ("Get All Overdrives"): every overdrive checkbox, plus bits 15793.3-7,
/// bytes 15794..=15800 to 0xFF, and bits 15801.0-2.
pub fn get_all_overdrives(s: &mut Save) -> R {
    for f in OVERDRIVES {
        s.set_bit(f.offset, f.bit, true)?;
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

/// Tidus alone in the party. Java action 6 ("Remove From Party") emptied every party-order slot,
/// which no game save shows.
///
/// In the developer saves a character is enabled (17) exactly when they are in the party order.
/// Where Tidus is on his own, the other main characters are inactivated (0), and Seymour is
/// disabled (16) once he has been in the party. The aeons are left alone.
/// The Character dialog's Apply then runs `sync_party_header`.
pub fn only_tidus_in_party(s: &mut Save) -> R {
    let mut order = [0xFF; 18];
    order[0] = 0;
    s.set(PARTY_ORDER_OFFSET, &order)?;
    edit::set_activation(s, 0, 17)?;
    for ch in 1..SEYMOUR {
        edit::set_activation(s, ch, 0)?;
    }
    if edit::activation(s, SEYMOUR)? == 17 {
        edit::set_activation(s, SEYMOUR, 16)?;
    }
    sync_party_header(s)
}

/// Java ComboActionButtonPanel type 5 ("Set Activation", options Enabled / Disabled /
/// Inactivated = 17 / 16 / 0), `FFXSaveEditor.a(byte)`: writes the byte at 22072 + 148·k for
/// every k while the offset is at most 24588, which is all 18 characters.
pub fn set_activation_everyone(s: &mut Save, v: u8) -> R {
    (0..CHARACTER_COUNT).try_for_each(|ch| edit::set_activation(s, ch, v))
}

// ------------------------------------------------------------------ items

/// Java action 5 ("Get 99 of Every Item"): slot n gets item index n of type 0x20, quantity 99,
/// for all 112 slots. This replaces whatever was in the inventory.
pub fn get_99_of_every_item(s: &mut Save) -> R {
    for n in 0..112 {
        s.set(16140 + 2 * n, &[n as u8, 0x20])?;
        byte(s, 16652 + n, 99)?;
    }
    Ok(())
}

/// Java action 0 ("Get All Key Items"): Cloudy Mirror off, entries 1-6 on, Rusty Sword on only
/// if bit 694.3 is clear, entries 8-50 on (entry 51, "-", untouched). Each goes through the
/// checkbox (so the mirror and Rusty Sword side effects run), then the primer count is refreshed.
pub fn get_all_key_items(s: &mut Save) -> R {
    KEY_ITEMS[0].write(s, false)?;
    for f in &KEY_ITEMS[1..7] {
        f.write(s, true)?;
    }
    if !s.bit(694, 3)? {
        KEY_ITEMS[7].write(s, true)?;
    }
    for f in &KEY_ITEMS[8..51] {
        f.write(s, true)?;
    }
    sync_primer_count(s)
}

// ------------------------------------------------------------------ misc

/// Java action 9 ("Get All Prizes", lightning dodging).
pub fn lightning_prizes(s: &mut Save) -> R {
    byte(s, 1076, 0xFF)?;
    byte(s, 1090, 0)?;
    s.set_bit(1075, 1, true)?;
    s.set_bit(1075, 2, false)?;
    s.set_bit(1075, 3, false)
}

/// Java action 18 ("Unlock Extra Airship Destinations").
pub fn unlock_airship_destinations(s: &mut Save) -> R {
    byte(s, 3265, 0xFF)?;
    (0..=2).try_for_each(|b| s.set_bit(3266, b, true))
}

/// Java action 21 ("Capture All Monsters"): bytes 16972..=17075 to 10.
pub fn capture_all_monsters(s: &mut Save) -> R {
    s.set(16972, &[10; 17075 - 16972 + 1])
}

/// Java action 24 ("Reset Omega Ruins Treasure").
pub fn reset_omega_treasure(s: &mut Save) -> R {
    for b in 3..=7 {
        s.set_bit(1022, b, false)?;
    }
    s.set_bit(1023, 0, false)?;
    s.set_bit(1023, 1, false)
}

/// Java action 25 ("Get All Luca Theater Spheres").
pub fn luca_theater_spheres(s: &mut Save) -> R {
    byte(s, 895, 71)?;
    byte(s, 896, 50)?;
    byte(s, 906, 71)?;
    byte(s, 907, 50)
}

/// Java action 56 ("Reset Bikanel Island Sandragoras").
pub fn reset_sandragoras(s: &mut Save) -> R {
    byte(s, 766, 0)?;
    s.set_bit(765, 0, false)?;
    s.set_bit(765, 1, false)
}

/// Java action 57 ("Fix Dark Valefor Glitch"): writes `FFXSaveEditor.aE` forwards at 837.
pub const DARK_VALEFOR_FIX: [u8; 24] = [16, 1, 13, 1, 2, 1, 20, 13, 20, 1, 1, 3, 19, 6, 1, 22, 2, 1, 1, 1, 21, 19, 15, 2];
pub fn fix_dark_valefor(s: &mut Save) -> R {
    s.set(837, &DARK_VALEFOR_FIX)
}

/// Java action 55 ("Enable New Game+"). After the confirmation the Java editor sets room 132,
/// spawn point 0 and storyline progress 0, then on Apply clears a set of story bytes and bits.
///
/// Bit 1073.3 is set from `ap.h >= 1315`, where `ap` is the Storyline Progress field (3116, 2
/// bytes). The confirm dialog puts "0" in that field's text box (`a("0", false)`, which leaves
/// `h` alone). On Apply, the Misc dialog runs its panels' `b()` in order, and the coordinates
/// (inside the first container) come before the New Game+ button (in the second). So
/// `NumericInputField.b()` writes 0 to 3116 and sets `h = 0` before the button reads `ap.h`.
/// The bit therefore follows the storyline value being written, which after the reset is 0, so
/// Java always clears it. This port does the same, by reading 3116 after the reset.
pub fn new_game_plus(s: &mut Save) -> R {
    s.set_uint(250, 2, 132)?;
    byte(s, 248, 0)?;
    s.set_uint(3116, 2, 0)?;
    byte(s, 1068, 0)?;
    for b in [3, 5, 7] {
        s.set_bit(1069, b, false)?;
    }
    byte(s, 1071, 0)?;
    s.set_bit(1072, 1, false)?;
    s.set_bit(1072, 2, false)?;
    byte(s, 916, 0)?;
    byte(s, 917, 0)?;
    byte(s, 3387, 0)?;
    byte(s, 692, 0)?;
    let story_now = s.uint(3116, 2)?; // 0 after the reset, as `ap.h` is in Java
    s.set_bit(1073, 3, story_now >= 1315)?;
    s.set_bit(568, 0, false)?;
    s.set_bit(561, 5, false)?;
    sync_misc_header(s)
}

// ------------------------------------------------------------------ Apply-time side effects
//
// Some Java buttons also run code every time their dialog's Apply is pressed. These keep summary
// bytes in step with the data they summarise. Here they run after an edit in the matching area.

/// Item dialog Apply (panel 0): byte 3212 = number of Al Bhed Primers held (key items 22..=47,
/// each counted when every one of its bits is set). Matches both real saves (2 and 26).
pub fn sync_primer_count(s: &mut Save) -> R {
    let mut n = 0u8;
    for f in &KEY_ITEMS[22..=47] {
        n += f.java_checked(s)? as u8;
    }
    byte(s, 3212, n)
}

/// Character dialog Apply (panel 6): bytes 5..=11 mirror party slots 1-7 (15768..), with 7 written
/// as 8, and 6 written as 7 when Rikku wears the wetsuit (bit 273.0).
///
/// Note: in the early real save, party slots 4-5 hold Yuna and Kimahri but bytes 8-9 are 0xFF, so
/// the game itself seems to fill only the first three. This follows the Java editor anyway.
pub fn sync_party_header(s: &mut Save) -> R {
    let wetsuit = s.bit(273, 0)?;
    for n in 5..=11 {
        let v = match s.u8(n + 15763)? {
            7 => 8,
            6 if wetsuit => 7,
            v => v,
        };
        byte(s, n, v)?;
    }
    Ok(())
}

/// Misc dialog Apply (panel 55): bytes 16..=19 copy the game time (252..=255), and any 6 or 7 in
/// bytes 5..=11 becomes 7 if Rikku wears the wetsuit, else 6. Matches both real saves.
pub fn sync_misc_header(s: &mut Save) -> R {
    let t: Vec<u8> = s.get(252, 4)?.to_vec();
    s.set(16, &t)?;
    let wetsuit = s.bit(273, 0)?;
    for n in 5..=11 {
        let v = s.u8(n)?;
        if v == 6 || v == 7 {
            byte(s, n, if wetsuit { 7 } else { 6 })?;
        }
    }
    Ok(())
}

/// Every misc-tab action, for listing in a front end.
pub struct MiscAction {
    pub label: &'static str,
    pub run: fn(&mut Save) -> R,
    /// Ask before running.
    pub confirm: Option<&'static str>,
}

pub static MISC_ACTIONS: &[MiscAction] = &[
    MiscAction { label: "Capture All Monsters", run: capture_all_monsters, confirm: None },
    MiscAction { label: "Unlock Extra Airship Destinations", run: unlock_airship_destinations, confirm: None },
    MiscAction { label: "Get All Luca Theater Spheres", run: luca_theater_spheres, confirm: None },
    MiscAction { label: "Get All Lightning Dodging Prizes", run: lightning_prizes, confirm: None },
    MiscAction { label: "Reset Bikanel Island Sandragoras", run: reset_sandragoras, confirm: None },
    MiscAction { label: "Reset Omega Ruins Treasure", run: reset_omega_treasure, confirm: None },
    MiscAction { label: "Fix Dark Valefor Glitch", run: fix_dark_valefor, confirm: None },
    MiscAction { label: "Get All Overdrives", run: get_all_overdrives, confirm: None },
    MiscAction {
        label: "Enable New Game+",
        run: new_game_plus,
        confirm: Some("Set game coordinates to the beginning (room 132, spawn 0, storyline 0) and clear the New Game+ story flags?"),
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{early, later};
    use crate::flags::CHARACTER_ABILITIES;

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
    fn all_overdrive_modes_go_to_everyone_but_the_aeons() {
        let mut s = later();
        let before = s.buf.clone();
        get_all_overdrive_modes(&mut s, FIRST_AEON).unwrap();
        assert_eq!(s.buf, before, "one aeon");
        get_all_overdrive_modes_everyone(&mut s).unwrap();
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
    fn set_activation_everyone_matches_java_offsets() {
        let mut s = later();
        let before = s.buf.clone();
        set_activation_everyone(&mut s, 16).unwrap();
        let offs: Vec<usize> = (0..).map(|k| 22072 + 148 * k).take_while(|&o| o <= 24588).collect();
        assert_eq!(offs.len(), 18);
        for (o, (x, y)) in before.iter().zip(s.buf.iter()).enumerate() {
            if offs.contains(&o) {
                assert_eq!(*y, 16);
            } else {
                assert_eq!(x, y, "offset {o}");
            }
        }
    }
    #[test]
    fn apply_syncs_already_hold_on_real_saves() {
        for mut s in [early(), later()] {
            let before = s.buf.clone();
            sync_primer_count(&mut s).unwrap();
            sync_misc_header(&mut s).unwrap();
            assert_eq!(s.buf, before, "primer count and time copy already match what the game wrote");
        }
        let mut s = later();
        let before = s.buf.clone();
        sync_party_header(&mut s).unwrap();
        assert_eq!(s.buf, before);
    }

    #[test]
    fn single_and_all_character_ability_lists_agree() {
        // Java action 1 ticks K[2], K[6], K[7], K[9..42), K[43..]; action 8 sets bit ranges.
        let mut from_k: Vec<usize> = [2, 6, 7].into_iter().chain(9..42).chain(43..CHARACTER_ABILITIES.len())
            .map(|i| (CHARACTER_ABILITIES[i].offset - 22090) * 8 + CHARACTER_ABILITIES[i].bit)
            .collect();
        from_k.sort();
        let ranges: Vec<usize> = all_ability_bits().collect();
        assert_eq!(from_k, ranges);
    }

    #[test]
    fn max_stats_matches_java() {
        let mut s = early();
        max_stats(&mut s, 1).unwrap();
        let b = 148;
        assert_eq!(s.uint(b + 22032, 4).unwrap(), 99999);
        assert_eq!(s.uint(b + 22036, 4).unwrap(), 9999);
        assert_eq!(s.uint(b + 22112, 4).unwrap(), 10000);
        assert_eq!((s.u8(b + 22087).unwrap(), s.u8(b + 22088).unwrap()), (99, 101));
        assert_eq!(s.uint(b + 22052, 4).unwrap(), 0);
        assert_eq!(s.uint(22032, 4).unwrap(), 520, "Tidus untouched");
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
        assert!(!KEY_ITEMS[0].java_checked(&s).unwrap());
        assert!(KEY_ITEMS[1].java_checked(&s).unwrap());
        assert_eq!(s.u8(3212).unwrap(), 26);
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

    #[test]
    fn new_game_plus_resets_coordinates() {
        let mut s = later();
        new_game_plus(&mut s).unwrap();
        assert_eq!((s.uint(250, 2).unwrap(), s.u8(248).unwrap(), s.uint(3116, 2).unwrap()), (132, 0, 0));
        assert!(!s.bit(1073, 3).unwrap(), "storyline was 583, below 1315");
    }

    #[test]
    fn new_game_plus_clears_1073_3_even_late_in_the_story() {
        // Java reads ap.h after the coordinates field has applied 0, so the bit is cleared.
        let mut s = later();
        s.set_uint(3116, 2, 3000).unwrap();
        s.set_bit(1073, 3, true).unwrap();
        new_game_plus(&mut s).unwrap();
        assert!(!s.bit(1073, 3).unwrap());
    }

    #[test]
    fn remove_all_abilities_keeps_the_basics() {
        let mut s = later();
        remove_all_abilities(&mut s, 0).unwrap();
        let known: Vec<&str> = CHARACTER_ABILITIES.iter().filter(|f| edit::character_flag(&s, f, 0).unwrap()).map(|f| f.label).collect();
        assert!(known.iter().all(|l| CHARACTER_ABILITIES[..9].iter().any(|f| f.label == *l)));
        assert!(known.contains(&"Attack"));
    }
}
