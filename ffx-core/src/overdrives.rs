//! Which overdrives each character has. The save keeps one switch for each overdrive, not one per character,
//! so the Characters tab and the list under Misc / Flags show the same bits.
//!
//! In all 110 developer saves and every player's save checked, each command (such as Swordplay) and the overdrives
//! everyone starts with are on from the beginning, also for those who haven't joined yet. So nobody is ever without one.
//!
//! Each of Lulu's Furies goes with the Black Magic spell of the same name. The game turns on the Fury of a spell she knows
//! by itself, but never takes one away. Here `edit::set_character_flag` keeps them in step through `follow_spell`, so whatever
//! teaches or removes a spell does the same with its Fury. Without any spell, Fire Fury stays on, because nobody is without an overdrive.

use crate::edit::{self, CHARACTER_COUNT, LULU};
use crate::flags::{Flag, CHARACTER_ABILITIES, OVERDRIVES};
use crate::save::Save;
use crate::schema;
use std::ops::Range;
use std::sync::OnceLock;

/// What one character has, as places in `OVERDRIVES`.
struct Set {
    /// The command that opens the overdrives in battle, if it has a switch of its own.
    command: Option<usize>,
    /// The first one is on from the start.
    moves: Range<usize>,
}

const fn set(command: usize, moves: Range<usize>) -> Set {
    Set { command: Some(command), moves }
}

const fn only(moves: Range<usize>) -> Set {
    Set { command: None, moves }
}

/// By character. Yojimbo has none in the list: what he does depends on his pay. The Magus Sisters share Delta Attack.
static SETS: [Set; CHARACTER_COUNT] = [
    set(0, 1..5),    // Tidus: Swordplay
    only(5..6),      // Yuna
    set(6, 7..11),   // Auron: Bushido
    set(11, 12..24), // Kimahri: Ronso Rage
    set(24, 25..29), // Wakka: Slots
    set(29, 30..49), // Lulu: Fury
    only(49..50),    // Rikku
    only(50..51),    // Seymour
    only(51..53),    // Valefor
    only(53..54),
    only(54..55),
    only(55..56),
    only(56..57),
    only(57..58),
    only(0..0), // Yojimbo
    only(58..59),
    only(58..59),
    only(58..59),
];

pub fn is_on(save: &Save, i: usize) -> bool {
    save.bit(OVERDRIVES[i].offset, OVERDRIVES[i].bit) == Ok(true)
}

/// Tidus's later overdrives, as places in `OVERDRIVES`, and how many times he has to use one to learn each.
const LEARNED_BY_USE: [(usize, u32); 3] = [(2, 10), (3, 30), (4, 80)];

/// How many uses this one takes, if it is learned that way.
pub fn uses_needed(i: usize) -> Option<u32> {
    LEARNED_BY_USE.iter().find(|l| l.0 == i).map(|l| l.1)
}

/// Turn on what Tidus has learned after this many uses. Nothing is turned off if there are fewer than before.
pub(crate) fn learn_by_count(save: &mut Save, uses: u32) -> Result<(), String> {
    LEARNED_BY_USE.iter().filter(|l| uses >= l.1).map(|l| &OVERDRIVES[l.0]).try_for_each(|f| save.set_bit(f.offset, f.bit, true))
}

/// Switch one of `OVERDRIVES`. Everything that does goes through here, except `learn_by_count`. Tidus's count of uses goes
/// along: up to what the overdrive takes, which also teaches those that take fewer, or down to one less.
pub fn set_on(save: &mut Save, f: &Flag, on: bool) -> Result<(), String> {
    save.set_bit(f.offset, f.bit, on)?;
    let Some(needed) = OVERDRIVES.iter().position(|o| o == f).and_then(uses_needed) else { return Ok(()) };
    let count = schema::TIDUS_OVERDRIVES.read(save, 0);
    let count = schema::TIDUS_OVERDRIVES.write(save, 0, if on { count.max(needed) } else { count.min(needed - 1) })?;
    if on { learn_by_count(save, count) } else { Ok(()) }
}

fn switch(save: &mut Save, i: usize, on: bool) -> Result<(), String> {
    set_on(save, &OVERDRIVES[i], on)
}

/// Lulu's Furies, as places in `OVERDRIVES`, each with the switch of its spell among the abilities.
fn furies() -> &'static [(usize, &'static Flag)] {
    static FURIES: OnceLock<Vec<(usize, &'static Flag)>> = OnceLock::new();
    FURIES.get_or_init(|| {
        let spell = |i: usize| CHARACTER_ABILITIES.iter().find(|f| OVERDRIVES[i].label.strip_suffix(" Fury") == Some(f.label));
        of(LULU).filter_map(|i| Some((i, spell(i)?))).collect()
    })
}

/// The spell that this overdrive goes with, for one of Lulu's Furies.
pub fn spell_of(i: usize) -> Option<&'static Flag> {
    furies().iter().find(|f| f.0 == i).map(|f| f.1)
}

fn knows(save: &Save, spell: &Flag) -> bool {
    edit::character_flag(save, spell, LULU) == Ok(true)
}

fn knows_any(save: &Save) -> bool {
    furies().iter().any(|f| knows(save, f.1))
}

/// The one Fury that is on although Lulu doesn't know its spell, because she knows none at all.
pub fn is_stand_in(save: &Save, i: usize) -> bool {
    spell_of(i).is_some() && !knows_any(save) && must_stay(save, i)
}

/// Whether a Fury should be on with the spells Lulu knows. Always true for the other overdrives.
pub fn is_earned(save: &Save, i: usize) -> bool {
    spell_of(i).is_none_or(|spell| knows(save, spell) || (i == of(LULU).start && !knows_any(save)))
}

/// Lulu just learned or lost an ability: do the same with its Fury, if it has one.
pub(crate) fn follow_spell(save: &mut Save, ability: &Flag, on: bool) -> Result<(), String> {
    let Some(&(i, _)) = furies().iter().find(|f| f.1 == ability) else { return Ok(()) };
    switch(save, i, on)?;
    let first = of(LULU).start;
    if !of(LULU).any(|m| is_on(save, m)) {
        return switch(save, first, true);
    }
    // Her only spell: the Fury that was on for want of one goes.
    let only = on && furies().iter().all(|f| f.0 == i || !knows(save, f.1));
    if only && i != first { switch(save, first, false) } else { Ok(()) }
}

/// Turn on the Furies of the spells Lulu knows, as the game does, and return those that were off.
pub(crate) fn sync(save: &mut Save) -> Result<Vec<&'static Flag>, String> {
    let off: Vec<_> = furies().iter().filter(|f| knows(save, f.1) && !is_on(save, f.0)).map(|f| f.0).collect();
    off.iter().try_for_each(|&i| switch(save, i, true))?;
    Ok(off.into_iter().map(|i| &OVERDRIVES[i]).collect())
}

/// The Furies that are on although Lulu doesn't know the spell. If she knows none, one of them has to stay and isn't among these.
pub fn unearned(save: &Save) -> Vec<&'static Flag> {
    let mut list: Vec<_> = furies().iter().filter(|f| is_on(save, f.0) && !knows(save, f.1)).map(|f| f.0).collect();
    if !knows_any(save) && !list.is_empty() {
        // The list is in order, so this is Fire Fury if that is on.
        list.remove(0);
    }
    list.into_iter().map(|i| &OVERDRIVES[i]).collect()
}

/// Whether a Fury is different only because Lulu learned or lost a spell.
pub(crate) fn changed_with_spell(before: &Save, after: &Save, i: usize) -> bool {
    let Some(spell) = spell_of(i) else { return false };
    let stand_in = i == of(LULU).start && knows_any(before) != knows_any(after);
    is_on(after, i) == is_earned(after, i) && (stand_in || knows(before, spell) != knows(after, spell))
}

/// Turn off everything `unearned` finds.
pub fn remove_unearned(save: &mut Save) -> Result<(), String> {
    unearned(save).iter().try_for_each(|f| set_on(save, f, false))
}

/// A character's overdrives, as places in `OVERDRIVES`. The command isn't among them.
pub fn of(ch: usize) -> Range<usize> {
    SETS[ch].moves.clone()
}

/// Who has this one, as an overdrive or as the command for them.
pub fn owners(i: usize) -> impl Iterator<Item = usize> {
    (0..CHARACTER_COUNT).filter(move |&ch| SETS[ch].command == Some(i) || SETS[ch].moves.contains(&i))
}

/// Whether this one is on and has to stay on: a command, or the last overdrive its owner has.
pub fn must_stay(save: &Save, i: usize) -> bool {
    let last = |s: &Set| s.moves.contains(&i) && s.moves.clone().all(|m| m == i || !is_on(save, m));
    is_on(save, i) && SETS.iter().any(|s| s.command == Some(i) || last(s))
}

/// Someone without any overdrive, or without the command for them, which no save from the game shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Missing {
    pub ch: usize,
    /// What `fix` turns on.
    pub flags: Vec<&'static Flag>,
}

pub fn missing(save: &Save) -> Vec<Missing> {
    let missing = |ch: usize| {
        let s = &SETS[ch];
        let command = s.command.filter(|&c| !is_on(save, c));
        let none = !s.moves.clone().any(|m| is_on(save, m));
        let earned = |&m: &usize| if ch == LULU { is_earned(save, m) } else { m == s.moves.start };
        let first = s.moves.clone().filter(|m| none && earned(m));
        let flags: Vec<_> = command.into_iter().chain(first).map(|i| &OVERDRIVES[i]).collect();
        (!flags.is_empty()).then_some(Missing { ch, flags })
    };
    (0..edit::CHARACTER_COUNT).filter_map(missing).collect()
}

/// Turn on what is `missing`, and return it.
pub fn fix(save: &mut Save) -> Result<Vec<Missing>, String> {
    let list = missing(save);
    for f in list.iter().flat_map(|m| &m.flags) {
        set_on(save, f, true)?;
    }
    Ok(list)
}

#[cfg(test)]
#[path = "../tests/unit/overdrives.rs"]
mod tests;
