//! Tests of `ffx-core/src/celestial.rs`.

use super::*;
use crate::tests::fixtures::{auto_ability, changed, later};
use crate::shortcuts::celestials;

const FLAGS: [usize; 3] = [3193, 3244, 3245];

/// The bits the game's own scripts set, from the chests (3193) and the Macalania spring (3244 and 3245).
#[test]
fn every_step_has_the_bit_the_game_sets() {
    let found = [0, 1, 3, 4, 2, 5, 6];
    for (owner, found) in found.into_iter().enumerate() {
        let who = crate::edit::CHARACTERS[owner];
        let bits = [found, owner as u8, owner as u8];
        for ((step, what), (offset, bit)) in steps(owner).iter().zip(["weapon found", "crest used", "crest and sigil used"]).zip(FLAGS.into_iter().zip(bits)) {
            assert_eq!(step.label, format!("{who}: {what}"));
            assert_eq!(step.bits.iter().map(|b| (b.offset, b.bit)).collect::<Vec<_>>(), [(offset, bit)], "{}", step.label);
        }
    }
}

#[test]
fn a_weapon_proves_its_own_flags_and_no_others() {
    let double = auto_ability("Double Overdrive").memory_bytes();
    for (i, piece) in celestials().unwrap().iter().enumerate() {
        for crest in [false, true] {
            if crest && piece.full_power {
                continue;
            }
            let mut s = later();
            assert!(unmarked(&s).is_empty());
            let record = piece.add(&mut s).unwrap();
            if crest {
                s.set(eq::record_offset(record) + eq::AUTO_ABILITY + 2, &double).unwrap();
            }
            let taken = if piece.full_power { 3 } else { 1 + crest as usize };
            let missing = unmarked(&s);
            assert_eq!((missing.len(), missing[0].record), (1, record));
            assert_eq!(missing[0].flags.iter().map(|f| f.label).collect::<Vec<_>>(), steps(i / 2)[..taken].iter().map(|f| f.label).collect::<Vec<_>>());
            let before = s.clone();
            mark(&mut s).unwrap();
            assert!(unmarked(&s).is_empty());
            // The crest and the sigil are key items from there on.
            assert_eq!(changed(&before, &s).into_iter().filter(|i| !(17612..17619).contains(i)).collect::<Vec<_>>(), FLAGS[..taken]);
            assert!(CRESTS_AND_SIGILS[i / 2 * 2..][..taken - 1].iter().all(|f| f.is_on(&s) == Ok(true)));
        }
    }
}

#[test]
fn a_flag_without_the_weapon_is_left_alone() {
    let mut s = later();
    for f in CELESTIAL_WEAPONS.flags {
        f.write(&mut s, true).unwrap();
    }
    let before = s.bytes().to_vec();
    assert!(unmarked(&s).is_empty());
    mark(&mut s).unwrap();
    assert_eq!(s.bytes(), before);
}

#[test]
fn steps_go_in_order_and_bring_the_crest_and_sigil() {
    let mut s = later();
    CELESTIAL_WEAPONS.flags.iter().chain(CRESTS_AND_SIGILS).for_each(|f| f.write(&mut s, false).map(drop).unwrap());
    let none = s.clone();
    for owner in 0..PARTY {
        let on = |s: &Save, list: &[MultiFlag]| list.iter().map(|f| f.is_on(s).unwrap()).collect::<Vec<_>>();
        let items = &CRESTS_AND_SIGILS[2 * owner..][..2];
        for step in 0..3 {
            let mut s = none.clone();
            steps(owner)[step].write(&mut s, true).unwrap();
            assert_eq!(on(&s, steps(owner)), [true, step > 0, step > 1]);
            assert_eq!(on(&s, items), [step > 0, step > 1]);
            let switched = |list: &[MultiFlag]| on(&s, list).iter().filter(|&&on| on).count();
            assert_eq!((switched(CELESTIAL_WEAPONS.flags), switched(CRESTS_AND_SIGILS)), (step + 1, step), "nobody else's");

            steps(owner)[2].write(&mut s, true).unwrap();
            steps(owner)[step].write(&mut s, false).unwrap();
            assert_eq!(on(&s, steps(owner)), [step > 0, step > 1, false]);
            assert_eq!(on(&s, items), [true, true], "the key items stay");
        }
    }
}
