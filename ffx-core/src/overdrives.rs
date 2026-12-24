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

/// Switch one of `OVERDRIVES`. Everything that does goes through here.
pub fn set_on(save: &mut Save, f: &Flag, on: bool) -> Result<(), String> {
    save.set_bit(f.offset, f.bit, on)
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
mod tests {
    use super::*;
    use crate::abilities::{self, GridAbility};
    use crate::edit::{CHARACTERS, KIMAHRI, SEYMOUR, TIDUS, VALEFOR, WAKKA, YOJIMBO, YUNA};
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

    fn spell(name: &str) -> &'static GridAbility {
        abilities::all().iter().find(|a| a.flag.label == name).unwrap()
    }

    fn on(s: &Save) -> Vec<&'static str> {
        of(LULU).filter(|&i| is_on(s, i)).map(|i| OVERDRIVES[i].label).collect()
    }

    const BASIC: [&str; 4] = ["Fire Fury", "Thunder Fury", "Water Fury", "Blizzard Fury"];

    #[test]
    fn every_fury_has_a_spell_and_matches_it_in_the_games_saves() {
        assert_eq!(furies().len(), 19);
        assert!(furies().iter().all(|f| abilities::with_flag(f.1).is_some_and(|a| a.kind == abilities::Kind::BlackMagic)));
        for s in [early(), later()] {
            assert_eq!(on(&s), BASIC);
            assert!(furies().iter().all(|f| is_on(&s, f.0) == knows(&s, f.1)));
            assert!(unearned(&s).is_empty());
            assert_eq!(sync(&mut s.clone()), Ok(vec![]));
        }
    }

    /// From the abilities and from the grid, and only for Lulu.
    #[test]
    fn a_fury_follows_its_spell() {
        let ultima = spell("Ultima");
        let mut s = later();
        let node = (0..crate::sphere::NODE_SLOTS).find(|&i| crate::sphere::node_type(&s, i) == Ok(ultima.node)).unwrap();
        let by_node = |s: &mut Save, on: bool| crate::sphere::change_nodes(s, &Default::default(), &[((node, LULU), on)].into()).unwrap();
        let by_list = |s: &mut Save, on: bool| abilities::set(s, LULU, ultima, on).unwrap();
        for learn_by_node in [true, false] {
            for forget_by_node in [true, false] {
                if learn_by_node { by_node(&mut s, true) } else { by_list(&mut s, true) }
                assert!(is_on(&s, at("Ultima Fury")) && knows(&s, ultima.flag));
                if forget_by_node { by_node(&mut s, false) } else { by_list(&mut s, false) }
                assert!(s.buf == later().buf);
            }
        }
        // What the node teaches can change too.
        by_node(&mut s, true);
        crate::sphere::set_node_type(&mut s, node, spell("Flare").node).unwrap();
        assert!(is_on(&s, at("Flare Fury")) && !is_on(&s, at("Ultima Fury")));

        let mut s = later();
        abilities::set(&mut s, TIDUS, ultima, true).unwrap();
        abilities::set(&mut s, LULU, spell("Cure"), true).unwrap();
        assert_eq!(on(&s), BASIC);
    }

    /// Whatever the order, Fire Fury is the one that stays, until she learns a spell again.
    #[test]
    fn one_fury_stays_without_any_spell() {
        let basic = ["Fire", "Thunder", "Water", "Blizzard"].map(spell);
        for first in 0..4 {
            let mut s = later();
            (0..4).for_each(|i| abilities::set(&mut s, LULU, basic[(first + i) % 4], false).unwrap());
            assert_eq!(on(&s), ["Fire Fury"]);
            assert!(is_stand_in(&s, at("Fire Fury")) && missing(&s).is_empty() && unearned(&s).is_empty());
            abilities::set(&mut s, LULU, spell("Bio"), true).unwrap();
            assert_eq!(on(&s), ["Bio Fury"]);
            assert!(!is_stand_in(&s, at("Bio Fury")));
            // Fixing a save that has lost them all gives the same.
            turn_off(&mut s, at("Bio Fury"));
            fix(&mut s).unwrap();
            assert_eq!(on(&s), ["Bio Fury"]);
        }
    }

    #[test]
    fn unearned_furies_are_found_and_removed() {
        let mut s = later();
        for name in ["Drain Fury", "Ultima Fury"] {
            switch(&mut s, at(name), true).unwrap();
        }
        assert_eq!(unearned(&s).iter().map(|f| f.label).collect::<Vec<_>>(), ["Drain Fury", "Ultima Fury"]);
        assert!(!is_earned(&s, at("Drain Fury")));
        remove_unearned(&mut s).unwrap();
        assert!(s.buf == later().buf);
    }
}
