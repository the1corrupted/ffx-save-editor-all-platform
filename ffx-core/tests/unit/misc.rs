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
