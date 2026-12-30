//! Multi-bit checkboxes, as the Java editor's `BitFieldAccessor` / `ConditionalCheckboxPanel` use them.
//!
//! A Java checkbox can drive several bits at once (for example a key item's own bit plus a story
//! bit). Each bit has a polarity: `set_when_on = false` means the box is ticked when the bit is 0
//! ("Nemesis Disabled", "Penance Disabled"). The editor writes every bit of a flag together, exactly
//! like `BitFieldAccessor.a(boolean)`, after the flag's `SideEffect` (if any).

use crate::actions;
use crate::celestial;
use crate::layout::at;
use crate::misc_flags::KEY_ITEMS;
use crate::save::Save;
use crate::translate::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bit {
    /// Byte offset in the save (already normalised: `bit` is 0..=7).
    pub offset: usize,
    pub bit: u8,
    /// The bit value that means "ticked".
    pub set_when_on: bool,
}

impl Bit {
    pub const fn new(offset: usize, bit: u8, set_when_on: bool) -> Bit {
        Bit { offset, bit, set_when_on }
    }

    pub fn is_on(&self, save: &Save) -> Result<bool, String> {
        Ok(save.bit(self.offset, self.bit as usize)? == self.set_when_on)
    }

    pub fn write(&self, save: &mut Save, on: bool) -> Result<(), String> {
        save.set_bit(self.offset, self.bit as usize, if on { self.set_when_on } else { !self.set_when_on })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MultiFlag {
    pub label: &'static str,
    pub bits: &'static [Bit],
    pub side_effect: Option<SideEffect>,
}

/// What else changes along with a flag, before its own bits are written: the numbered cases of Java's
/// `ConditionalCheckboxPanel.b()`. (Its case 8 only disables the box "Slot Occupied", see `equipment`.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SideEffect {
    /// Unticking it clears the whole byte its first bit is in.
    ClearWhenUnticked,
    /// Ticking it clears the whole byte its first bit is in.
    ClearWhenTicked,
    RustySword,
    /// A second flag about the same fight.
    Fight,
    /// A second flag about the same chocobo training.
    Training,
    CloudyMirror,
    CelestialMirror,
    // The ones below aren't from Java. Every save checked has these values in step.
    /// One of a celestial weapon's three steps, see `celestial::follow_step`.
    WeaponStep,
    /// An optional aeon was obtained, see `actions::follow_obtained`.
    Obtained,
    /// A prize for dodging lightning was earned or taken.
    Prize,
}

/// State of a multi-bit flag. `Mixed` means the bits disagree (some ticked, some not).
/// The Java editor shows a box as ticked only when every bit matches, so `Mixed` reads as unticked
/// there; here it is shown separately, and behaves like unticked when written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagState {
    Off,
    On,
    Mixed,
}

impl MultiFlag {
    pub const fn new(label: &'static str, bits: &'static [Bit], side_effect: Option<SideEffect>) -> MultiFlag {
        MultiFlag { label, bits, side_effect }
    }

    pub fn state(&self, save: &Save) -> Result<FlagState, String> {
        let mut on = 0;
        for b in self.bits {
            on += b.is_on(save)? as usize;
        }
        Ok(match on {
            0 => FlagState::Off,
            n if n == self.bits.len() => FlagState::On,
            _ => FlagState::Mixed,
        })
    }

    /// Ticked, which it only is when every bit matches.
    pub fn is_on(&self, save: &Save) -> Result<bool, String> {
        Ok(self.state(save)? == FlagState::On)
    }

    /// Tick or untick, exactly like `ConditionalCheckboxPanel.b()` / `CheckboxPanel.b()`:
    /// nothing happens unless the box actually changes, then the side effect runs,
    /// then every bit is written. Returns true if anything was written.
    pub fn write(&self, save: &mut Save, on: bool) -> Result<bool, String> {
        if self.is_on(save)? == on {
            return Ok(false);
        }
        if let Some(effect) = self.side_effect {
            effect.apply(save, self.bits[0], on)?;
        }
        for b in self.bits {
            b.write(save, on)?;
        }
        Ok(true)
    }
}

/// Two story flags about the Rusty Sword, before and after it is found.
pub(crate) const RUSTY_SWORD_FLAGS: [Bit; 2] = [Bit::new(694, 3, true), Bit::new(698, 3, true)];
/// One bit for each prize, in the same order.
const PRIZES_EARNED: usize = at!(lightning_prizes_earned).offset;
const PRIZES_TAKEN: usize = at!(lightning_prizes_taken).offset;
/// Set while the Cloudy or the Celestial Mirror is held.
const EITHER_MIRROR: Bit = Bit::new(3271, 1, true);

impl SideEffect {
    /// One line about it for a hover text.
    pub fn note(self) -> &'static str {
        match self {
            SideEffect::ClearWhenUnticked => tr("Unticking also clears the flags stored next to this one."),
            SideEffect::ClearWhenTicked => tr("Ticking also clears the flags stored next to this one."),
            SideEffect::RustySword => tr("Also updates two story flags about the sword."),
            SideEffect::Fight => tr("Also sets or clears a second flag about this fight."),
            SideEffect::Training => tr("Also sets or clears a second flag about this training."),
            SideEffect::CloudyMirror => tr("Ticking also sets the flag both mirrors share; unticking clears it unless the Celestial Mirror is held."),
            SideEffect::CelestialMirror => tr("Ticking also sets the flag both mirrors share and three story flags; unticking clears the shared flag unless the Cloudy Mirror is held."),
            SideEffect::WeaponStep => tr("Ticking also ticks the steps before it and adds the crest or sigil to the key items. Unticking also unticks the steps after it."),
            SideEffect::Obtained => tr("Also changes their Activation on the Characters tab."),
            SideEffect::Prize => tr("A prize is earned before it is taken, so ticking the second box ticks the first, and unticking the first unticks the second."),
        }
    }

    /// Whether all it changes is on the same card, so that nobody has to be told to look elsewhere.
    pub fn is_beside(self) -> bool {
        matches!(self, SideEffect::WeaponStep | SideEffect::Prize)
    }

    /// `first` is the flag's first bit (Java `this.a[0]`).
    fn apply(self, save: &mut Save, first: Bit, on: bool) -> Result<(), String> {
        match self {
            SideEffect::ClearWhenUnticked if !on => save.set(first.offset, &[0]),
            SideEffect::ClearWhenTicked if on => save.set(first.offset, &[0]),
            SideEffect::ClearWhenUnticked | SideEffect::ClearWhenTicked => Ok(()),
            SideEffect::RustySword => {
                let [before, after] = RUSTY_SWORD_FLAGS;
                let found = save.bit(3193, 3)?;
                before.write(save, !on && found)?;
                after.write(save, on || found)
            }
            SideEffect::Fight => save.set_bit(961, 0, on),
            SideEffect::Training => save.set_bit(741, 0, on),
            SideEffect::CloudyMirror => either_mirror(save, on, 1),
            SideEffect::CelestialMirror => {
                either_mirror(save, on, 0)?;
                if on {
                    (2..=4).try_for_each(|b| save.set_bit(710, b, true))?;
                }
                Ok(())
            }
            SideEffect::WeaponStep => celestial::follow_step(save, first, on),
            SideEffect::Obtained => actions::follow_obtained(save, first, on),
            SideEffect::Prize => match first.offset {
                PRIZES_TAKEN if on => save.set_bit(PRIZES_EARNED, first.bit as usize, true),
                PRIZES_EARNED if !on => save.set_bit(PRIZES_TAKEN, first.bit as usize, false),
                _ => Ok(()),
            },
        }
    }
}

/// Switch the flag both mirrors share. It stays on as long as the `other` one, by its place in `KEY_ITEMS`, is held.
fn either_mirror(save: &mut Save, on: bool, other: usize) -> Result<(), String> {
    if on || !KEY_ITEMS[other].bits[0].is_on(save)? {
        EITHER_MIRROR.write(save, on)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/bits.rs"]
mod tests;
