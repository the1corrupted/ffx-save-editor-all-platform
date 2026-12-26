//! Tests of `ffx-gui/src/warnings.rs`.

use super::*;

#[test]
fn the_text_about_hp_and_mp_fits_the_case() {
    let m = |ch, hp, mp, over| Mismatch { ch, hp, mp, over };
    assert_eq!(hp_mp_text(&[]), None);
    assert_eq!(hp_mp_text(&[m(0, true, false, false), m(5, true, false, false)]).unwrap(), "Tidus and Lulu are low on HP");
    assert_eq!(hp_mp_text(&[m(1, true, false, false), m(0, false, true, false), m(5, true, false, false)]).unwrap(), "Yuna, Tidus and Lulu are low on HP and MP");
    assert_eq!(hp_mp_text(&[m(0, false, true, true)]).unwrap(), "Tidus has MP that doesn't match the maximum");
    let all: Vec<_> = (0..7).map(|c| m(c, true, true, c == 3)).collect();
    assert_eq!(hp_mp_text(&all).unwrap(), "Tidus, Yuna and 5 others have HP and MP that don't match the maximum");
}

#[test]
fn seymour_is_not_warned_about() {
    let mut s = crate::tests::fixtures::save(crate::tests::fixtures::LATER);
    for stat in edit::BASE_STATS {
        edit::write_stat(&mut s, stat, edit::SEYMOUR, stat.max).unwrap();
    }
    assert!(list(&s).iter().all(|w| w.place != Place::Character(edit::SEYMOUR)));
}
