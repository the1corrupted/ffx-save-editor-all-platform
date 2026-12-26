//! Tests of `ffx-core/src/overdrive_modes.rs`.

use super::*;
use crate::actions;
use crate::edit::FIRST_AEON;
use crate::tests::fixtures::{early, later, save, KEYSPHERE_AFTER, KEYSPHERE_BEFORE};

fn count(s: &Save, ch: usize, i: usize) -> u32 {
    left(s, ch, i).unwrap()
}

/// Counters only go down, so no save can have more left than a new game.
#[test]
fn real_saves_never_have_more_left_than_a_new_game() {
    for s in [early(), later(), save(KEYSPHERE_BEFORE), save(KEYSPHERE_AFTER)] {
        for ch in 0..FIRST_AEON {
            for (i, f) in OVERDRIVE_MODE_FLAGS.iter().enumerate().take(PARTY_MODES) {
                assert!(count(&s, ch, i) <= start(ch, i), "character {ch}, {}: {}", f.label, count(&s, ch, i));
            }
        }
    }
    // Learned and 0 go together.
    for s in [early(), later(), save(KEYSPHERE_BEFORE), save(KEYSPHERE_AFTER)] {
        for (ch, i) in (0..FIRST_AEON).flat_map(|ch| (0..17).map(move |i| (ch, i))) {
            assert_eq!(character_flag(&s, &OVERDRIVE_MODE_FLAGS[i], ch), Ok(count(&s, ch, i) == 0));
        }
    }
    // Many are still untouched early on.
    let s = early();
    let same = (0..7).flat_map(|ch| (1..17).map(move |i| (ch, i))).filter(|&(ch, i)| count(&s, ch, i) == start(ch, i)).count();
    assert!(same > 50, "{same}");
}

#[test]
fn forgetting_brings_the_count_back() {
    let (mut s, mut counts) = (later(), Counts::default());
    let before = s.bytes().to_vec();
    let healer = 3;
    counts.set_learned(&mut s, 0, healer, true).unwrap();
    assert_eq!((count(&s, 0, healer), character_flag(&s, &OVERDRIVE_MODE_FLAGS[healer], 0)), (0, Ok(true)));
    // Learning it again doesn't lose the count.
    actions::get_all_overdrive_modes_everyone(&mut s, &mut counts).unwrap();
    for (ch, i) in (0..FIRST_AEON).flat_map(|ch| (0..17).map(move |i| (ch, i))) {
        let was = Save::from_bytes(&before).unwrap();
        if !character_flag(&was, &OVERDRIVE_MODE_FLAGS[i], ch).unwrap() {
            counts.set_learned(&mut s, ch, i, false).unwrap();
        }
    }
    assert!(s.bytes() == before);
}

#[test]
fn a_mode_learned_in_the_game_goes_back_to_a_new_games_count() {
    let (mut s, mut counts) = (later(), Counts::default());
    let warrior = 1;
    assert_eq!(count(&s, 0, warrior), 0);
    counts.set_learned(&mut s, 0, warrior, false).unwrap();
    assert_eq!(count(&s, 0, warrior), 150);
}

#[test]
fn the_number_and_the_learned_bit_follow_each_other() {
    let (mut s, mut counts) = (later(), Counts::default());
    let warrior = 1;
    let learned = |s: &Save| character_flag(s, &OVERDRIVE_MODE_FLAGS[warrior], 0).unwrap();
    counts.set_count(&mut s, 0, warrior, 7).unwrap();
    assert!(count(&s, 0, warrior) == 7 && !learned(&s));
    counts.set_count(&mut s, 0, warrior, 0).unwrap();
    assert!(count(&s, 0, warrior) == 0 && learned(&s));
    counts.set_learned(&mut s, 0, warrior, false).unwrap();
    assert!(count(&s, 0, warrior) == 7 && !learned(&s), "the typed count comes back");
}
