//! Learning and forgetting overdrive modes. The save holds a learned bit and a counter for each: how many
//! more times the character has to do the mode's action, 0 once it is learned. In every real save seen, a mode
//! is learned exactly when its counter is 0, so changing one here changes the other.

use crate::edit::{char_offset, character_flag, set_character_flag, FIRST_AEON, PARTY_MODES};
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

/// The counters of modes that the editor marked as learned, from before it did, by character and mode
/// (an index into `OVERDRIVE_MODE_FLAGS`). They aren't in the save, so they last until another one is opened.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts(HashMap<(usize, usize), u32>);

impl Counts {
    /// Learn or forget mode `i`. Learning sets the counter to 0. Forgetting puts back the one from before,
    /// or a new game's if the mode was learned when the save was opened.
    pub fn set_learned(&mut self, s: &mut Save, ch: usize, i: usize, on: bool) -> Result<(), String> {
        let (off, size) = counter(ch, i);
        if on {
            self.remember(s, ch, i)?;
            s.set_uint(off, size, 0)?;
        } else if left(s, ch, i)? == 0 {
            let count = self.0.remove(&(ch, i)).unwrap_or_else(|| start(ch, i));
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

    /// Note the counters of everything these characters haven't learned, before an action teaches it.
    pub fn remember_all(&mut self, s: &Save, chars: std::ops::Range<usize>) -> Result<(), String> {
        chars.filter(|&ch| ch < FIRST_AEON).try_for_each(|ch| (0..OVERDRIVE_MODE_FLAGS.len()).try_for_each(|i| self.remember(s, ch, i)))
    }

    fn remember(&mut self, s: &Save, ch: usize, i: usize) -> Result<(), String> {
        if !character_flag(s, &OVERDRIVE_MODE_FLAGS[i], ch)? {
            self.0.insert((ch, i), left(s, ch, i)?);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions;
    use crate::fixtures::{early, later, save, KEYSPHERE_AFTER, KEYSPHERE_BEFORE};

    fn count(s: &Save, ch: usize, i: usize) -> u32 {
        left(s, ch, i).unwrap()
    }

    /// Counters only go down, so no save can have more left than a new game.
    #[test]
    fn real_saves_never_have_more_left_than_a_new_game() {
        for s in [early(), later(), save(KEYSPHERE_BEFORE), save(KEYSPHERE_AFTER)] {
            for ch in 0..FIRST_AEON {
                for (i, f) in OVERDRIVE_MODE_FLAGS.iter().enumerate().take(PARTY_MODES) {
                    assert!(count(&s, ch, i) <= start(ch, i), "character {ch}, {}: {}", f.label, count(&s, ch, i));
                }
            }
        }
        // Learned and 0 go together.
        for s in [early(), later(), save(KEYSPHERE_BEFORE), save(KEYSPHERE_AFTER)] {
            for (ch, i) in (0..FIRST_AEON).flat_map(|ch| (0..17).map(move |i| (ch, i))) {
                assert_eq!(character_flag(&s, &OVERDRIVE_MODE_FLAGS[i], ch), Ok(count(&s, ch, i) == 0));
            }
        }
        // Many are still untouched early on.
        let s = early();
        let same = (0..7).flat_map(|ch| (1..17).map(move |i| (ch, i))).filter(|&(ch, i)| count(&s, ch, i) == start(ch, i)).count();
        assert!(same > 50, "{same}");
    }

    #[test]
    fn forgetting_brings_the_count_back() {
        let (mut s, mut counts) = (later(), Counts::default());
        let before = s.buf.clone();
        let healer = 3;
        counts.set_learned(&mut s, 0, healer, true).unwrap();
        assert_eq!((count(&s, 0, healer), character_flag(&s, &OVERDRIVE_MODE_FLAGS[healer], 0)), (0, Ok(true)));
        // Learning it again doesn't lose the count.
        counts.remember_all(&s, 0..FIRST_AEON).unwrap();
        actions::get_all_overdrive_modes_everyone(&mut s).unwrap();
        for (ch, i) in (0..FIRST_AEON).flat_map(|ch| (0..17).map(move |i| (ch, i))) {
            let was = Save::from_bytes(&before).unwrap();
            if !character_flag(&was, &OVERDRIVE_MODE_FLAGS[i], ch).unwrap() {
                counts.set_learned(&mut s, ch, i, false).unwrap();
            }
        }
        assert!(s.buf == before);
    }

    #[test]
    fn a_mode_learned_in_the_game_goes_back_to_a_new_games_count() {
        let (mut s, mut counts) = (later(), Counts::default());
        let warrior = 1;
        assert_eq!(count(&s, 0, warrior), 0);
        counts.set_learned(&mut s, 0, warrior, false).unwrap();
        assert_eq!(count(&s, 0, warrior), 150);
    }

    #[test]
    fn the_number_and_the_learned_bit_follow_each_other() {
        let (mut s, mut counts) = (later(), Counts::default());
        let warrior = 1;
        let learned = |s: &Save| character_flag(s, &OVERDRIVE_MODE_FLAGS[warrior], 0).unwrap();
        counts.set_count(&mut s, 0, warrior, 7).unwrap();
        assert!(count(&s, 0, warrior) == 7 && !learned(&s));
        counts.set_count(&mut s, 0, warrior, 0).unwrap();
        assert!(count(&s, 0, warrior) == 0 && learned(&s));
        counts.set_learned(&mut s, 0, warrior, false).unwrap();
        assert!(count(&s, 0, warrior) == 7 && !learned(&s), "the typed count comes back");
    }
}
