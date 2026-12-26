//! Multi-bit checkboxes, as the Java editor's `BitFieldAccessor` / `ConditionalCheckboxPanel` use them.
//!
//! A Java checkbox can drive several bits at once (for example a key item's own bit plus a story
//! bit). Each bit has a polarity: `set_when_on = false` means the box is ticked when the bit is 0
//! ("Nemesis Disabled", "Penance Disabled"). The editor writes every bit of a flag together, exactly
//! like `BitFieldAccessor.a(boolean)`, after the flag's `SideEffect` (if any).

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
    /// A second flag about the same race.
    Race,
    CloudyMirror,
    CelestialMirror,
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
            SideEffect::Race => tr("Also sets or clears a second flag about this race."),
            SideEffect::CloudyMirror => tr("Ticking also sets the flag both mirrors share; unticking clears it unless the Celestial Mirror is held."),
            SideEffect::CelestialMirror => tr("Ticking also sets the flag both mirrors share and three story flags; unticking clears the shared flag unless the Cloudy Mirror is held."),
        }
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
            SideEffect::Race => save.set_bit(741, 0, on),
            SideEffect::CloudyMirror => either_mirror(save, on, 1),
            SideEffect::CelestialMirror => {
                either_mirror(save, on, 0)?;
                if on {
                    (2..=4).try_for_each(|b| save.set_bit(710, b, true))?;
                }
                Ok(())
            }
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
mod tests {
    use super::*;
    use crate::fixtures::later;
    use crate::misc_flags::OPTIONAL_BOSSES;

    #[test]
    fn multi_bit_flags_write_every_bit_and_nothing_else() {
        let mut s = later();
        let before = s.buf.clone();
        let primer = KEY_ITEMS.iter().find(|f| f.label == "Al Bhed Primer X").unwrap();
        assert_eq!(primer.bits.len(), 2);
        let was = primer.state(&s).unwrap();
        primer.write(&mut s, was != FlagState::On).unwrap();
        let changed: Vec<usize> = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).collect();
        assert!(!changed.is_empty());
        assert!(changed.iter().all(|&i| primer.bits.iter().any(|b| b.offset == i)));
        primer.write(&mut s, was == FlagState::On).unwrap();
        if was != FlagState::Mixed {
            assert_eq!(s.buf, before);
        }
    }

    #[test]
    fn inverted_bits_read_ticked_when_clear() {
        let mut s = later();
        let pen = OPTIONAL_BOSSES.iter().find(|f| f.label == "Penance Disabled").unwrap();
        assert!(!pen.bits[0].set_when_on);
        pen.write(&mut s, true).unwrap();
        assert!(!s.bit(pen.bits[0].offset, pen.bits[0].bit as usize).unwrap());
        assert_eq!(pen.state(&s).unwrap(), FlagState::On);
    }

    #[test]
    fn handlers_match_conditional_checkbox_panel() {
        let mut s = later();
        let by = |n: &str| KEY_ITEMS.iter().chain(OPTIONAL_BOSSES).find(|f| f.label == n).unwrap();

        // 2: Dark Ifrit; ticking zeroes byte 3274 then sets bit 7.
        s.set(3274, &[0x5A]).unwrap();
        assert!(by("Dark Ifrit Defeated").write(&mut s, true).unwrap());
        assert_eq!(s.u8(3274).unwrap(), 0x80);
        // 1: Dark Magus Sisters; unticking zeroes byte 3280.
        s.set(3280, &[0xFF]).unwrap();
        assert!(by("Dark Magus Sisters Defeated").write(&mut s, false).unwrap());
        assert_eq!(s.u8(3280).unwrap(), 0);
        // 4: Geosgaeno also writes 961.0.
        let g = by("Geosgaeno Defeated");
        let now = g.is_on(&s).unwrap();
        g.write(&mut s, !now).unwrap();
        assert_eq!(s.bit(961, 0).unwrap(), s.bit(954, 0).unwrap());
        // 7 then 6: mirrors share 3271.1.
        let (cloudy, celestial) = (by("Cloudy Mirror"), by("Celestial Mirror"));
        celestial.write(&mut s, false).unwrap();
        cloudy.write(&mut s, false).unwrap();
        s.set_bit(3271, 1, false).unwrap();
        cloudy.write(&mut s, true).unwrap();
        assert!(s.bit(3271, 1).unwrap());
        celestial.write(&mut s, true).unwrap();
        assert!(s.bit(710, 2).unwrap() && s.bit(710, 3).unwrap() && s.bit(710, 4).unwrap());
        cloudy.write(&mut s, false).unwrap();
        assert!(s.bit(3271, 1).unwrap(), "kept: Celestial Mirror still held");
        // 3: Rusty Sword.
        let rusty = by("Rusty Sword");
        rusty.write(&mut s, false).unwrap();
        rusty.write(&mut s, true).unwrap();
        assert!(s.bit(698, 3).unwrap() && !s.bit(694, 3).unwrap());
    }

    #[test]
    fn unchanged_box_writes_nothing() {
        let mut s = later();
        let before = s.buf.clone();
        for f in KEY_ITEMS.iter().chain(OPTIONAL_BOSSES) {
            let cur = f.is_on(&s).unwrap();
            assert!(!f.write(&mut s, cur).unwrap());
        }
        assert_eq!(s.buf, before);
    }

    #[test]
    fn bits_above_seven_were_normalised() {
        let sigil = KEY_ITEMS.iter().find(|f| f.label == "Mercury Sigil (Rikku)").unwrap();
        // Java: BitFieldAccessor(17612, 49) -> byte 17618, bit 1
        assert_eq!(sigil.bits[0], Bit::new(17618, 1, true));
    }

    /// Key item n of the game is bit n from byte 17612. Crests and sigils have the game's names, here and as blitzball prizes.
    #[test]
    fn crests_and_sigils_are_named_as_in_the_game() {
        let signs = [
            (35, "Sun", "Tidus"),
            (37, "Moon", "Yuna"),
            (39, "Mars", "Auron"),
            (42, "Saturn", "Kimahri"),
            (44, "Jupiter", "Wakka"),
            (46, "Venus", "Lulu"),
            (48, "Mercury", "Rikku"),
        ];
        for (n, sign, who) in signs {
            for (n, kind) in [(n, "Crest"), (n + 1, "Sigil")] {
                let name = format!("{sign} {kind} ({who})");
                let item = KEY_ITEMS.iter().find(|f| f.bits[0] == Bit::new(17612 + n / 8, (n % 8) as u8, true)).unwrap();
                assert_eq!(item.label, name);
                assert!(crate::tables::BLITZ_PRIZES.iter().any(|e| e.name == name), "{name}");
            }
        }
    }
}
