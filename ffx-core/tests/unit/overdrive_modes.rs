//! Tests of `ffx-core/src/overdrive_modes.rs`.

use super::*;
use crate::{actions, tables};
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

/// Healer (id 3) and Tactician (4) aren't learned yet, Warrior (0) is.
#[test]
fn picking_a_mode_learns_it_until_another_is_picked() {
    let (mut s, mut counts) = (later(), Counts::default());
    let start = s.clone();
    let old = edit::overdrive_mode(&s, 0).unwrap();
    let learned = |s: &Save, i: usize| character_flag(s, &OVERDRIVE_MODE_FLAGS[i], 0).unwrap();
    let (warrior, healer, tactician) = (1, 3, 4);
    assert_eq!([warrior, healer, tactician].map(|i| learned(&s, i)), [true, false, false]);

    counts.pick(&mut s, 0, 3).unwrap();
    counts.pick(&mut s, 0, 3).unwrap();
    assert!(learned(&s, healer) && count(&s, 0, healer) == 0);
    counts.pick(&mut s, 0, 4).unwrap();
    assert!(!learned(&s, healer) && learned(&s, tactician));
    counts.pick(&mut s, 0, 0).unwrap();
    assert!(learned(&s, warrior) && !learned(&s, tactician));
    counts.pick(&mut s, 0, old).unwrap();
    assert!(s.bytes() == start.bytes(), "a mode that was learned already stays learned");

    // One learned in another way since stays, with its count remembered.
    counts.pick(&mut s, 0, 3).unwrap();
    actions::get_all_overdrive_modes(&mut s, &mut counts, 0).unwrap();
    counts.pick(&mut s, 0, old).unwrap();
    assert!(learned(&s, healer));
    counts.set_learned(&mut s, 0, healer, false).unwrap();
    assert_eq!(count(&s, 0, healer), 80);

    // A count typed in for the mode in use stays too.
    counts.pick(&mut s, 0, 3).unwrap();
    counts.set_count(&mut s, 0, healer, 5).unwrap();
    counts.pick(&mut s, 0, old).unwrap();
    assert!(!learned(&s, healer) && count(&s, 0, healer) == 5);
}

#[test]
fn the_unusual_modes_leave_the_counters_alone() {
    let (mut s, mut counts) = (later(), Counts::default());
    let start = s.clone();
    let old = edit::overdrive_mode(&s, 0).unwrap();
    for id in 17..=22 {
        counts.pick(&mut s, 0, id).unwrap();
        assert_eq!(edit::overdrive_mode(&s, 0), Ok(id));
        for i in 0..OVERDRIVE_MODE_FLAGS.len() {
            assert_eq!(count(&s, 0, i), count(&start, 0, i));
        }
        assert_eq!(s.bit(22166, usize::from(id) - 16), Ok(id < 20));
    }
    counts.pick(&mut s, 0, old).unwrap();
    assert!(s.bytes() == start.bytes());
}

/// The texts are only a list in the order of the ids, so check some against what the modes are known to do.
#[test]
fn the_help_text_is_that_of_the_mode() {
    let id = |name| tables::find_name(tables::OVERDRIVE_MODES, name).unwrap().id();
    for (name, text) in [
        ("Warrior", "Charges when character damages enemy."),
        ("Comrade", "Charges when allies take damage."),
        ("Stoic", "Charges when character takes damage."),
        ("Slayer", "Charges when character defeats an enemy."),
        ("Coward", "Charges when character flees from battle."),
        ("Loner", "Charges when character fights alone."),
    ] {
        assert_eq!(about(id(name)), Some(text), "{name}");
    }
    for e in tables::OVERDRIVE_MODES {
        assert_eq!(about(e.id()).is_some(), edit::can_use_overdrive_mode(0, e.id()), "{}", e.name);
    }
}
