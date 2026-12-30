//! The story flags of the celestial weapons, compared with the weapons in the equipment.

use crate::actions::CRESTS_AND_SIGILS;
use crate::bits::{Bit, FlagState, MultiFlag};
use crate::equipment::{self as eq, Record};
use crate::misc::CELESTIAL_WEAPONS;
use crate::save::Save;
use crate::sphere::PARTY;
use crate::tables;

/// A character's checkboxes: weapon found, crest used, crest and sigil used.
pub fn steps(owner: usize) -> &'static [MultiFlag] {
    &CELESTIAL_WEAPONS.flags[3 * owner..][..3]
}

/// The step with this bit is about to be switched. The earlier ones go on with it, along with the crest and the sigil used up
/// to there, which stay among the key items. The later ones go off with it, but the key items stay.
pub(crate) fn follow_step(save: &mut Save, bit: Bit, on: bool) -> Result<(), String> {
    let Some(i) = CELESTIAL_WEAPONS.flags.iter().position(|f| f.bits[0] == bit) else { return Ok(()) };
    let (owner, step) = (i / 3, i % 3);
    let flags = if on { &steps(owner)[..step] } else { &steps(owner)[step + 1..] };
    // The bits themselves, as each flag would come back here.
    flags.iter().flat_map(|f| f.bits).try_for_each(|b| b.write(save, on))?;
    let used = if on { step } else { 0 };
    CRESTS_AND_SIGILS[2 * owner..][..used].iter().try_for_each(|item| item.write(save, true).map(drop))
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

/// Turn on the flags in `unmarked`, along with the crests and sigils they stand for. The weapons stay as they are, and no flag
/// is turned off.
pub fn mark(save: &mut Save) -> Result<(), String> {
    for f in unmarked(save).iter().flat_map(|u| &u.flags) {
        f.write(save, true)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/celestial.rs"]
mod tests;
