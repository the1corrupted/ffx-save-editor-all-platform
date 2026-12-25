//! The story flags of the celestial weapons, compared with the weapons in the equipment.

use crate::bits::{FlagState, MultiFlag};
use crate::equipment::{self as eq, Record};
use crate::misc::CELESTIAL_WEAPONS;
use crate::save::Save;
use crate::sphere::PARTY;
use crate::tables;

/// A character's checkboxes: weapon found, crest used, crest and sigil used.
pub fn steps(owner: usize) -> &'static [MultiFlag] {
    &CELESTIAL_WEAPONS.flags[3 * owner..][..3]
}

/// How many of the three steps a celestial weapon has been through. Its abilities show it: the crest swaps in Double
/// Overdrive, and the sigil gives everyone's Break Damage Limit and Triple Overdrive.
fn steps_taken(r: &Record) -> usize {
    let has = |name| (0..eq::AUTO_ABILITY_SLOTS).any(|i| tables::find_memory(tables::AUTO_ABILITIES, &r.auto_ability_code(i)).is_some_and(|e| e.name == name));
    match () {
        _ if has("Break Damage Limit") && has("Triple Overdrive") => 3,
        _ if has("Double Overdrive") => 2,
        _ => 1,
    }
}

/// A celestial weapon in the equipment, and the flags it should have that are off.
pub struct Unmarked {
    /// Its equipment record.
    pub record: usize,
    pub flags: Vec<&'static MultiFlag>,
}

/// The characters whose celestial weapon is further than their flags say.
pub fn unmarked(save: &Save) -> Vec<Unmarked> {
    let weapons: Vec<_> = eq::list().iter().filter_map(|e| Some((e.record, Record::read(save, e.record).ok()?))).filter(|(_, r)| r.occupied() && r.is_celestial()).collect();
    let of = |owner: usize| {
        let (record, r) = weapons.iter().filter(|(_, r)| r.owner() as usize == owner).max_by_key(|(_, r)| steps_taken(r))?;
        let flags: Vec<_> = steps(owner)[..steps_taken(r)].iter().filter(|f| f.state(save) != Ok(FlagState::On)).collect();
        (!flags.is_empty()).then_some(Unmarked { record: *record, flags })
    };
    (0..PARTY).filter_map(of).collect()
}

/// Turn on the flags in `unmarked`. The weapons stay as they are, and no flag is turned off.
pub fn mark(save: &mut Save) -> Result<(), String> {
    for f in unmarked(save).iter().flat_map(|u| &u.flags) {
        f.write(save, true)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::later;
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
}
