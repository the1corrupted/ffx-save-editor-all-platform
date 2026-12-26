//! Tests of `ffx-core/src/celestial.rs`.

use super::*;
use crate::tests::fixtures::later;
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
    let double = tables::AUTO_ABILITIES.iter().find(|e| e.name == "Double Overdrive").unwrap().memory_bytes();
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
            let before = s.buf.clone();
            mark(&mut s).unwrap();
            assert!(unmarked(&s).is_empty());
            assert_eq!((0..before.len()).filter(|&b| s.buf[b] != before[b]).collect::<Vec<_>>(), FLAGS[..taken]);
        }
    }
}

#[test]
fn a_flag_without_the_weapon_is_left_alone() {
    let mut s = later();
    for f in CELESTIAL_WEAPONS.flags {
        f.write(&mut s, true).unwrap();
    }
    let before = s.buf.clone();
    assert!(unmarked(&s).is_empty());
    mark(&mut s).unwrap();
    assert_eq!(s.buf, before);
}
