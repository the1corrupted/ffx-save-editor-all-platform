//! Learning and forgetting overdrive modes. The save holds a learned bit and a counter for each: how many
//! more times the character has to do the mode's action, 0 once it is learned. In every real save seen, a mode
//! is learned exactly when its counter is 0, so changing one here changes the other.

use crate::edit::{self, char_offset, character_flag, set_character_flag, CHARACTER_COUNT, PARTY_MODES};
use crate::flags::{OVERDRIVE_MODE_COUNTERS, OVERDRIVE_MODE_FLAGS};
use crate::save::Save;
use std::collections::HashMap;

/// The counters of a new game, Stoic to Loner, for Tidus to Rikku. Everyone starts with Stoic learned.
///
/// From published guides (StrategyWiki, Jegged, Game8). They disagree in a few places; there the real
/// saves decided, as a counter only goes down.
const START: [[u32; PARTY_MODES]; 7] = [
    [0, 150, 300, 80, 75, 100, 250, 100, 100, 50, 120, 120, 600, 600, 120, 170, 60],
    [0, 200, 240, 60, 100, 80, 200, 80, 110, 50, 110, 150, 900, 500, 100, 90, 180],
    [0, 100, 220, 200, 110, 120, 200, 120, 80, 40, 120, 200, 1000, 450, 160, 260, 35],
    [0, 120, 100, 100, 60, 130, 130, 100, 120, 45, 120, 120, 700, 300, 100, 200, 90],
    [0, 160, 100, 110, 80, 100, 200, 100, 90, 50, 120, 160, 400, 350, 110, 140, 110],
    [0, 300, 100, 170, 75, 110, 300, 150, 130, 70, 120, 200, 980, 480, 130, 150, 45],
    [0, 140, 100, 70, 90, 90, 200, 90, 100, 50, 120, 140, 450, 320, 125, 110, 170],
];

/// How each mode fills the gauge, by its id, in the words of the game's own menu: the English text in `menu_txt.bin` of the Steam version.
static ABOUT: [&str; PARTY_MODES] = [
    "Charges when character damages enemy.",
    "Charges when allies take damage.",
    "Charges when character takes damage.",
    "Charges when character heals allies.",
    "Charges when status attack succeeds.",
    "Charges when character hit with status attack.",
    "Charges when character evades attack.",
    "Charges when allies are KO'd.",
    "Charges when character defeats an enemy.",
    "Charges when character defeats powerful enemy.",
    "Charges when character magically blocks attack.",
    "Charges when party wins a battle.",
    "Charges when character flees from battle.",
    "Charges on character's turn.",
    "Charges while character suffers status ailments.",
    "Charges while character fights with low HP.",
    "Charges when character fights alone.",
];

/// How the mode with this id fills the gauge. The game has no text for the ones that nobody learns.
pub fn about(id: u8) -> Option<&'static str> {
    ABOUT.get(usize::from(id)).copied()
}

/// All of `about`, which have an official translation.
#[cfg(test)]
pub(crate) fn game_texts() -> impl Iterator<Item = &'static str> {
    ABOUT.into_iter()
}

/// The counter of mode `i` in a new game. Seymour joins with every mode learned, so his are 0.
pub(crate) fn start(ch: usize, i: usize) -> u32 {
    START.get(ch).and_then(|modes| modes.get(i)).copied().unwrap_or(0)
}

/// Where the counter of mode `i` is, and its size.
fn counter(ch: usize, i: usize) -> (usize, usize) {
    let c = &OVERDRIVE_MODE_COUNTERS[i];
    (char_offset(c.offset, ch), c.size)
}

/// How many more times the character has to do the action of mode `i` to learn it.
pub(crate) fn left(s: &Save, ch: usize, i: usize) -> Result<u32, String> {
    let (off, size) = counter(ch, i);
    s.uint(off, size)
}

/// What the editor remembers to take back a learned mode. A mode is an index into `OVERDRIVE_MODE_FLAGS`.
/// None of it is in the save, so it lasts until another one is opened.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    /// The counters of modes that the editor marked as learned, from before it did, by character and mode.
    before: HashMap<(usize, usize), u32>,
    /// By character: the mode in use, if it is learned only because it was picked. Small, as every undo step has room for it.
    picked: [Option<u8>; CHARACTER_COUNT],
}

impl Counts {
    /// Use the mode with this id, and learn it if it isn't. Picking another one afterwards forgets it again,
    /// unless it was learned in some other way in the meantime.
    pub fn pick(&mut self, s: &mut Save, ch: usize, id: u8) -> Result<(), String> {
        if edit::overdrive_mode(s, ch)? != id {
            if let Some(i) = self.picked[ch] {
                self.set_learned(s, ch, i.into(), false)?;
            }
        }
        edit::set_overdrive_mode(s, ch, id)?;
        // The last few ids have no learned bit.
        let Some(i) = OVERDRIVE_MODE_FLAGS.iter().position(|f| edit::overdrive_mode_id(f) == id) else { return Ok(()) };
        if !character_flag(s, &OVERDRIVE_MODE_FLAGS[i], ch)? {
            if i < PARTY_MODES {
                self.set_learned(s, ch, i, true)?;
            } else {
                // Their counter is 65535, learned or not.
                set_character_flag(s, &OVERDRIVE_MODE_FLAGS[i], ch, true)?;
            }
            self.picked[ch] = Some(i as u8);
        }
        Ok(())
    }

    /// Learn or forget mode `i`. Learning sets the counter to 0. Forgetting puts back the one from before,
    /// or a new game's if the mode was learned when the save was opened.
    pub fn set_learned(&mut self, s: &mut Save, ch: usize, i: usize, on: bool) -> Result<(), String> {
        if self.picked[ch] == Some(i as u8) {
            self.picked[ch] = None;
        }
        let (off, size) = counter(ch, i);
        if on {
            self.remember(s, ch, i)?;
            s.set_uint(off, size, 0)?;
        } else if left(s, ch, i)? == 0 {
            let count = self.before.remove(&(ch, i)).unwrap_or_else(|| start(ch, i));
            s.set_uint(off, size, count)?;
        }
        set_character_flag(s, &OVERDRIVE_MODE_FLAGS[i], ch, on)
    }

    /// Set the counter of mode `i`: 0 learns it, anything else forgets it.
    pub fn set_count(&mut self, s: &mut Save, ch: usize, i: usize, count: u32) -> Result<(), String> {
        self.set_learned(s, ch, i, count == 0)?;
        if count > 0 {
            let (off, size) = counter(ch, i);
            s.set_uint(off, size, count)?;
        }
        Ok(())
    }

    /// Roughly how much memory they take.
    pub fn memory(&self) -> usize {
        self.before.capacity() * size_of::<((usize, usize), u32)>()
    }

    fn remember(&mut self, s: &Save, ch: usize, i: usize) -> Result<(), String> {
        if !character_flag(s, &OVERDRIVE_MODE_FLAGS[i], ch)? {
            self.before.insert((ch, i), left(s, ch, i)?);
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/overdrive_modes.rs"]
mod tests;
