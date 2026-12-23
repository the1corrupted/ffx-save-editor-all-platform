//! Which overdrives each character has. The save keeps one switch for each overdrive, not one per character,
//! so the Characters tab and the list under Misc / Flags show the same bits.
//!
//! In all 110 developer saves and every player's save checked, each command (such as Swordplay) and the overdrives
//! everyone starts with are on from the beginning, also for those who haven't joined yet. So nobody is ever without one.

use crate::edit::{self, CHARACTER_COUNT};
use crate::flags::{Flag, OVERDRIVES};
use crate::save::Save;
use std::ops::Range;

/// What one character has, as places in `OVERDRIVES`.
struct Set {
    /// The command that opens the overdrives in battle, if it has a switch of its own.
    command: Option<usize>,
    moves: Range<usize>,
    /// How many of the first `moves` are on from the start.
    start: usize,
}

const fn set(command: usize, moves: Range<usize>, start: usize) -> Set {
    Set { command: Some(command), moves, start }
}

const fn only(moves: Range<usize>) -> Set {
    Set { command: None, moves, start: 1 }
}

/// By character. Yojimbo has none in the list: what he does depends on his pay. The Magus Sisters share Delta Attack.
static SETS: [Set; CHARACTER_COUNT] = [
    set(0, 1..5, 1),    // Tidus: Swordplay
    only(5..6),         // Yuna
    set(6, 7..11, 1),   // Auron: Bushido
    set(11, 12..24, 1), // Kimahri: Ronso Rage
    set(24, 25..29, 1), // Wakka: Slots
    set(29, 30..49, 4), // Lulu: Fury
    only(49..50),       // Rikku
    only(50..51),       // Seymour
    only(51..53),       // Valefor
    only(53..54),
    only(54..55),
    only(55..56),
    only(56..57),
    only(57..58),
    Set { command: None, moves: 0..0, start: 0 }, // Yojimbo
    only(58..59),
    only(58..59),
    only(58..59),
];

fn is_on(save: &Save, i: usize) -> bool {
    save.bit(OVERDRIVES[i].offset, OVERDRIVES[i].bit) == Ok(true)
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
        let first = s.moves.clone().take(if none { s.start } else { 0 });
        let flags: Vec<_> = command.into_iter().chain(first).map(|i| &OVERDRIVES[i]).collect();
        (!flags.is_empty()).then_some(Missing { ch, flags })
    };
    (0..edit::CHARACTER_COUNT).filter_map(missing).collect()
}

/// Turn on what is `missing`, and return it.
pub fn fix(save: &mut Save) -> Result<Vec<Missing>, String> {
    let list = missing(save);
    for f in list.iter().flat_map(|m| &m.flags) {
        save.set_bit(f.offset, f.bit, true)?;
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{CHARACTERS, KIMAHRI, LULU, SEYMOUR, TIDUS, VALEFOR, WAKKA, YOJIMBO, YUNA};
    use crate::fixtures::{early, later};

    fn at(label: &str) -> usize {
        OVERDRIVES.iter().position(|f| f.label == label).unwrap()
    }

    fn turn_off(s: &mut Save, i: usize) {
        s.set_bit(OVERDRIVES[i].offset, OVERDRIVES[i].bit, false).unwrap();
    }

    #[test]
    fn everyone_has_their_own_overdrives() {
        let ends = |ch: usize| (OVERDRIVES[of(ch).start].label, OVERDRIVES[of(ch).end - 1].label, of(ch).len());
        assert_eq!(ends(TIDUS), ("Spiral Cut", "Blitz Ace", 4));
        assert_eq!(ends(YUNA), ("Grand Summon", "Grand Summon", 1));
        assert_eq!(ends(2), ("Dragon Fang", "Tornado", 4));
        assert_eq!(ends(KIMAHRI), ("Jump", "Nova", 12));
        assert_eq!(ends(WAKKA), ("Element Reels", "Aurochs Reels", 4));
        assert_eq!(ends(LULU), ("Fire Fury", "Ultima Fury", 19));
        assert_eq!(ends(6), ("Mix", "Mix", 1));
        assert_eq!(ends(SEYMOUR), ("Requiem", "Requiem", 1));
        assert_eq!(ends(VALEFOR), ("Energy Ray", "Energy Blast", 2));
        let aeons: Vec<_> = (VALEFOR + 1..YOJIMBO).map(|ch| ends(ch).0).collect();
        assert_eq!(aeons, ["Hellfire", "Thor's Hammer", "Diamond Dust", "Mega Flare", "Oblivion"]);
        assert!(of(YOJIMBO).is_empty());
        assert!((YOJIMBO + 1..CHARACTER_COUNT).all(|ch| ends(ch) == ("Delta Attack", "Delta Attack", 1)));
        let commands: Vec<_> = SETS.iter().filter_map(|s| s.command).map(|c| OVERDRIVES[c].label).collect();
        assert_eq!(commands, ["Swordplay", "Bushido", "Ronso Rage", "Slots", "Fury"]);
        // Every entry of the list belongs to someone.
        assert!((0..OVERDRIVES.len()).all(|i| owners(i).count() == if i == at("Delta Attack") { 3 } else { 1 }));
        assert!(owners(at("Bushido")).eq([2]) && owners(at("Ultima Fury")).eq([LULU]));
    }

    #[test]
    fn saves_from_the_game_miss_nothing() {
        for s in [early(), later()] {
            assert_eq!(missing(&s), []);
        }
    }

    #[test]
    fn the_last_one_stays() {
        let mut s = early();
        assert!(must_stay(&s, at("Swordplay")) && must_stay(&s, at("Hellfire")) && must_stay(&s, at("Delta Attack")));
        assert!(must_stay(&s, at("Spiral Cut")), "the only one Tidus has yet");
        assert!(must_stay(&s, at("Energy Ray")) && !must_stay(&s, at("Energy Blast")), "one that is off can be turned on");
        assert!(!must_stay(&s, at("Fire Fury")));
        // With the second one, either can go, but not both.
        let blast = OVERDRIVES[at("Energy Blast")];
        s.set_bit(blast.offset, blast.bit, true).unwrap();
        assert!(!must_stay(&s, at("Energy Ray")) && !must_stay(&s, at("Energy Blast")));
        turn_off(&mut s, at("Energy Ray"));
        assert!(must_stay(&s, at("Energy Blast")));
        assert_eq!(missing(&s), [], "Valefor still has one");
    }

    #[test]
    fn whoever_has_none_gets_the_first_back() {
        for clean in [early(), later()] {
            let mut s = clean.clone();
            (0..OVERDRIVES.len()).for_each(|i| turn_off(&mut s, i));
            let found = missing(&s);
            assert_eq!(found.len(), CHARACTERS.len() - 1, "all but Yojimbo");
            let lulu: Vec<_> = found.iter().find(|m| m.ch == LULU).unwrap().flags.iter().map(|f| f.label).collect();
            assert_eq!(lulu, ["Fury", "Fire Fury", "Thunder Fury", "Water Fury", "Blizzard Fury"]);
            assert_eq!(fix(&mut s).unwrap(), found);
            assert_eq!(missing(&s), []);
            // What the game has on from the start, without what is learned later.
            let mut want = early();
            turn_off(&mut want, at("Energy Blast"));
            assert!((0..OVERDRIVES.len()).all(|i| is_on(&s, i) == is_on(&want, i)));
        }
    }
}
