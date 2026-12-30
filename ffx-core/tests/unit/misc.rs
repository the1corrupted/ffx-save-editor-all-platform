//! Tests of `ffx-core/src/misc.rs`.

use super::*;
use crate::tests::fixtures::{changed, early, later};

#[test]
fn names_use_fixed_twenty_byte_slots() {
    let s = later();
    let n: Vec<String> = (0..18).map(|c| character_name(&s, c).unwrap()).collect();
    assert_eq!(&n[..8], ["Tidus", "Yuna", "Auron", "Kimahri", "Wakka", "Lulu", "Rikku", "Seymour"]);
    assert_eq!(n[17], "Mindy");
}

#[test]
fn group_fields_read_and_clamp() {
    let mut s = later();
    let gil = GIL_FIELD;
    assert_eq!(gil.read(&s).unwrap(), 999_982_003);
    assert_eq!(gil.read(&early()).unwrap(), 673);
    assert_eq!(gil.max, 99_999_999);
    assert_eq!(gil.write(&mut s, u32::MAX).unwrap(), 999_999_999);
    let battles = GENERAL.fields.iter().find(|f| f.label == "Battles Fought").unwrap();
    assert_eq!((battles.read(&early()).unwrap(), battles.read(&s).unwrap()), (21, 420));
    let spawn = LOCATION.fields.iter().find(|f| f.label == "Spawn Point").unwrap();
    assert_eq!(spawn.write(&mut s, 1000).unwrap(), 255);
    for g in GROUPS {
        for f in g.fields {
            f.read(&s).unwrap();
        }
        for fl in g.flags {
            fl.state(&s).unwrap();
        }
    }
}

#[test]
fn theater_spheres_go_in_both_copies() {
    let mut s = early();
    let before = s.clone();
    assert_eq!(SPHERE_THEATER.fields[0].write(&mut s, 2).unwrap(), 2);
    assert_eq!(SPHERE_THEATER.fields[1].write(&mut s, 200).unwrap(), 50);
    assert_eq!([895, 896, 906, 907].map(|o| s.bytes()[o]), [2, 50, 2, 50]);
    assert_eq!(changed(&before, &s).len(), 4);
}

#[test]
fn renaming_stays_inside_its_slot() {
    let mut s = early();
    let before = s.clone();
    set_character_name(&mut s, 17, "Abcdefghijklmnop").unwrap();
    assert!(set_character_name(&mut s, 0, "Abcdefghijklmnopq").is_err(), "17 characters are refused");
    // 16 characters + terminator: bytes 0..=16 at most, and the "default name" mark.
    let mark = name_offset(17) + NAME_IS_DEFAULT;
    assert!(changed(&before, &s).into_iter().all(|i| (name_offset(17)..name_offset(17) + 17).contains(&i) || i == mark));
    assert_eq!(s.bytes()[mark], 0);
    assert_eq!(character_name(&s, 17).unwrap(), "Abcdefghijklmnop");
    assert_eq!(character_name(&s, 16).unwrap(), "Sandy");
}

#[test]
fn oaka_donation_is_a_float() {
    let f = GROUPS.iter().flat_map(|g| g.fields).find(|f| f.label == "Gil Donated to O'aka").unwrap();
    let (early, later) = (early(), later());
    assert_eq!(f.read(&early).unwrap(), 700);
    assert_eq!(f.read(&later).unwrap(), 10001);
    let mut s = early.clone();
    assert_eq!(f.write(&mut s, 700).unwrap(), 700);
    assert!(s.bytes() == early.bytes(), "writing the same value must give the same bytes");
    f.write(&mut s, 1001).unwrap();
    assert_eq!(&s.bytes()[3168..3172], &1001f32.to_le_bytes());
    assert_eq!(f.read(&s).unwrap(), 1001);
}

#[test]
fn yojimbos_answer_goes_with_his_mode() {
    let mode = &YOJIMBO.fields[1];
    let mut s = early();
    let before = s.clone();
    assert!(!yojimbo_answered(&s));
    mode.write(&mut s, 1).unwrap();
    assert_eq!(s.bytes()[712], 0, "the mode alone answers nothing");
    set_yojimbo_answered(&mut s, true).unwrap();
    assert_eq!((s.bytes()[712], YOJIMBO_TURNED_DOWN.is_on(&s)), (2, Ok(true)));
    mode.write(&mut s, 2).unwrap();
    assert_eq!(s.bytes()[712], 3);
    set_yojimbo_answered(&mut s, false).unwrap();
    assert!(s.bytes() == before.bytes());

    // Once he is hired, the scene in his chamber is over.
    YOJIMBO_HIRED.write(&mut s, true).unwrap();
    set_yojimbo_answered(&mut s, true).unwrap();
    assert_eq!(YOJIMBO_TURNED_DOWN.is_on(&s), Ok(false));
}

#[test]
fn spheres_found_are_counted() {
    let mut s = early();
    JECHT_SPHERES.flags.iter().for_each(|f| f.write(&mut s, false).map(drop).unwrap());
    assert_eq!(spheres_found(&s), Ok(0));
    for (i, f) in JECHT_SPHERES.flags.iter().enumerate() {
        f.write(&mut s, true).unwrap();
        crate::actions::sync_copies(&mut s).unwrap();
        assert_eq!(s.bytes()[3263], i as u8 + 1, "{}", f.label);
    }
    // As in the saves that have all of them.
    assert_eq!(s.bytes()[3260..3264], [0xFF, 1, 0, 9]);
    for s in [early(), later()] {
        assert_eq!(spheres_found(&s), Ok(s.bytes()[3263]), "the game counted the same");
    }
}

#[test]
fn dodges_in_a_row_are_among_all_dodges() {
    let [_, all, row] = LIGHTNING_DODGING.fields else { panic!() };
    let mut s = early();
    row.write(&mut s, 0).unwrap();
    all.write(&mut s, 7).unwrap();
    row.write(&mut s, 5).unwrap();
    assert_eq!((all.read(&s), row.read(&s)), (Ok(7), Ok(5)));
    row.write(&mut s, 200).unwrap();
    assert_eq!((all.read(&s), row.read(&s)), (Ok(200), Ok(200)));
    assert_eq!(all.write(&mut s, 20), Ok(200));
    assert_eq!(all.write(&mut s, 300), Ok(300));
    assert_eq!(row.read(&s), Ok(200));
}

#[test]
fn a_time_that_passes_completes_the_training() {
    let done = |s: &Save| CHOCOBO_TRAINING.flags.iter().map(|f| f.is_on(s).unwrap()).collect::<Vec<_>>();
    let mut none = early();
    CHOCOBO_TRAINING.fields.iter().for_each(|f| f.write(&mut none, 0).map(drop).unwrap());
    CHOCOBO_TRAINING.flags.iter().for_each(|f| f.write(&mut none, false).map(drop).unwrap());
    // The slowest that passes, and one tenth more. Any time beats the trainer in the last one.
    for (i, pass, fail) in [(0, [0, 12, 8], Some([0, 12, 9])), (1, [0, 16, 8], Some([0, 16, 9])), (2, [0, 18, 5], Some([1, 0, 0])), (3, [2, 59, 9], None)] {
        let set = |s: &mut Save, time: [u32; 3]| CHOCOBO_TRAINING.fields[3 * i..].iter().zip(time).for_each(|(f, v)| assert_eq!(f.write(s, v), Ok(v)));
        let only = std::array::from_fn::<_, 4, _>(|n| n == i);
        let mut s = none.clone();
        set(&mut s, pass);
        assert_eq!(done(&s), only);
        if let Some(fail) = fail {
            set(&mut s, fail);
            assert_eq!(done(&s), [false; 4], "{i}: too slow");
        }
        set(&mut s, pass);
        set(&mut s, [0; 3]);
        assert_eq!(done(&s), only, "{i}: no time says nothing");
    }
}

#[test]
fn a_taken_prize_was_earned() {
    let (earned, taken) = LIGHTNING_DODGING.flags.split_at(8);
    let mut s = early();
    s.set(1076, &[0]).unwrap();
    s.set(1090, &[0]).unwrap();
    for (e, t) in earned.iter().zip(taken) {
        let both = |s: &Save| (e.is_on(s).unwrap(), t.is_on(s).unwrap());
        e.write(&mut s, true).unwrap();
        assert_eq!(both(&s), (true, false));
        e.write(&mut s, false).unwrap();
        let before = s.clone();
        t.write(&mut s, true).unwrap();
        assert_eq!(both(&s), (true, true));
        assert_eq!(changed(&before, &s), [1076, 1090]);
        t.write(&mut s, false).unwrap();
        assert_eq!(both(&s), (true, false));
        t.write(&mut s, true).unwrap();
        e.write(&mut s, false).unwrap();
        assert_eq!(both(&s), (false, false));
    }
}

#[test]
fn an_aeon_is_obtained_along_with_its_activation() {
    use crate::{actions, edit};
    for (f, group) in OPTIONAL_AEONS.flags.iter().zip([13..14, 14..15, 15..18]) {
        let mut s = early();
        f.write(&mut s, false).unwrap();
        group.clone().for_each(|ch| edit::set_activation(&mut s, ch, 0).unwrap());
        let start = s.clone();
        let state = |s: &Save| group.clone().map(|ch| edit::activation(s, ch).unwrap()).collect::<Vec<_>>();
        f.write(&mut s, true).unwrap();
        assert!(state(&s).iter().all(|&a| a == edit::ENABLED), "{}", f.label);
        assert_eq!(changed(&start, &s).len(), 1 + group.len(), "nothing else changes");
        f.write(&mut s, false).unwrap();
        assert!(s.bytes() == start.bytes());
        for ch in group.clone() {
            for v in [edit::ENABLED, edit::DISABLED, edit::INACTIVATED] {
                actions::set_activation(&mut s, ch, v).unwrap();
                assert!(state(&s).iter().all(|&a| a == v), "{ch}: the whole group");
                assert_eq!(f.is_on(&s), Ok(v != edit::INACTIVATED), "{ch}, {v}");
            }
        }
        // One who was obtained stays disabled.
        actions::set_activation(&mut s, group.start, edit::DISABLED).unwrap();
        f.bits[0].write(&mut s, false).unwrap();
        f.write(&mut s, true).unwrap();
        assert!(state(&s).iter().all(|&a| a == edit::DISABLED));
        actions::set_activation_everyone(&mut s, 0).unwrap();
        assert_eq!(f.is_on(&s), Ok(false));
    }
}

/// The saves of the game already follow all of these rules, so nothing in them would change.
#[test]
fn real_saves_follow_the_links() {
    for s in [early(), later()] {
        let mut same = s.clone();
        for f in GROUPS.iter().flat_map(|g| g.fields) {
            f.write(&mut same, f.read(&s).unwrap()).unwrap();
        }
        crate::actions::sync_copies(&mut same).unwrap();
        assert_eq!(changed(&s, &same), []);
        for (f, ch) in OPTIONAL_AEONS.flags.iter().zip([13, 14, 15]) {
            assert_eq!(f.is_on(&s).unwrap(), crate::edit::activation(&s, ch).unwrap() != 0, "{}", f.label);
        }
    }
}
