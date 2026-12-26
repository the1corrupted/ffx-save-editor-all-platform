//! The link between what a character knows (one bit per ability from 22090) and the ability nodes
//! they have activated on the sphere grid. The save stores both, and the game keeps them the same.
//!
//! For the seven party members, an ability with a node on the save's grid is known exactly when a
//! node with it is activated. `set` changes both, `sphere` runs every change to the grid through
//! `grid_edit`, and `sync` repairs a save that comes in mismatched.
//!
//! Two kinds of ability have nothing to be linked to and stand on their own: those of Seymour and the
//! aeons, who aren't on the grid, and those with no node on this save's grid (the
//! International-only ones on the Original grid, for example).

use crate::edit::{character_flag, has_fixed_abilities, set_character_flag, CHARACTER_COUNT, LULU};
use crate::flags::{Flag, CHARACTER_ABILITIES};
use crate::overdrives;
use crate::save::Save;
use crate::sphere::{self, Grid, PARTY};
use crate::tables::SPHERE_GRID_NODES;
use crate::translate::tr;
use std::sync::OnceLock;

/// An ability that the sphere grid teaches.
#[derive(Debug, Clone, Copy)]
pub struct GridAbility {
    pub flag: &'static Flag,
    /// The type of the nodes that teach it.
    pub node: u8,
    pub kind: Kind,
}

/// The menu an ability is under in a battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Skill,
    Special,
    WhiteMagic,
    BlackMagic,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Skill, Kind::Special, Kind::WhiteMagic, Kind::BlackMagic];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Skill => tr("Skill"),
            Kind::Special => tr("Special"),
            Kind::WhiteMagic => tr("White Magic"),
            Kind::BlackMagic => tr("Black Magic"),
        }
    }
}

/// The 85 abilities on the sphere grid, in the order of `CHARACTER_ABILITIES`.
///
/// The other 10 there (Attack, Switch, Item, Weapon, Armor, Escape, Shield, Boost, Dismiss, Defend) are
/// fixed per character: they are the same in every save seen, so the editor leaves them alone.
///
/// Paired by name, because the two numberings don't run in step: bits go Aim, Focus, Reflex and
/// node types go Focus, Reflex, Aim.
pub fn all() -> &'static [GridAbility] {
    static ALL: OnceLock<Vec<GridAbility>> = OnceLock::new();
    ALL.get_or_init(|| {
        let node = |f: &Flag| SPHERE_GRID_NODES.iter().find(|e| sphere::is_ability(e.id()) && e.name == f.label);
        // `CHARACTER_ABILITIES` lists one kind after the other.
        let mut kind = Kind::Skill;
        let ability = |flag: &'static Flag| {
            kind = match flag.label {
                "Steal" => Kind::Special,
                "Cure" => Kind::WhiteMagic,
                "Fire" => Kind::BlackMagic,
                _ => kind,
            };
            Some(GridAbility { flag, node: node(flag)?.id(), kind })
        };
        CHARACTER_ABILITIES.iter().filter_map(ability).collect()
    })
}

/// The ability on the sphere grid that this flag is for, if there is one.
pub fn with_flag(flag: &Flag) -> Option<&'static GridAbility> {
    all().iter().find(|a| a.flag == flag)
}

/// The nodes on this save's grid that teach an ability. The game's grids have one per ability, but an
/// edited grid can have several or none.
fn nodes(s: &Save, a: &GridAbility) -> Result<Vec<usize>, String> {
    let mut found = vec![];
    for i in 0..Grid::read(s)?.node_count() {
        if sphere::node_type(s, i)? == a.node {
            found.push(i);
        }
    }
    Ok(found)
}

/// Teach a character an ability or take it away, on the sphere grid too. If several nodes teach it, all of them
/// go on or off.
pub fn set(s: &mut Save, ch: usize, a: &GridAbility, on: bool) -> Result<(), String> {
    set_character_flag(s, a.flag, ch, on)?;
    if ch >= PARTY {
        return Ok(());
    }
    nodes(s, a)?.iter().try_for_each(|&i| sphere::write_bit(s, i, ch, on))
}

/// Whether what a character knows about an ability differs from `from` and `restore` can put it back.
/// It can't after the nodes that teach it were moved or changed: that is a change to the grid.
pub fn can_restore(s: &Save, from: &Save, ch: usize, a: &GridAbility) -> bool {
    character_flag(s, a.flag, ch) != character_flag(from, a.flag, ch) && (ch >= PARTY || nodes(s, a) == nodes(from, a))
}

/// Put an ability and its nodes back to how `from` has them for one character.
pub fn restore(s: &mut Save, from: &Save, ch: usize, a: &GridAbility) -> Result<(), String> {
    if ch < PARTY {
        for i in nodes(from, a)? {
            sphere::write_bit(s, i, ch, sphere::activated(from, i, ch)?)?;
        }
    }
    set_character_flag(s, a.flag, ch, character_flag(from, a.flag, ch)?)
}

/// Per ability in `all()`: whether the grid has a node for it, and the characters (as bits) with one on.
fn on_grid(s: &Save) -> Result<Vec<(bool, u8)>, String> {
    let mut by_type = [(false, 0u8); 256];
    for i in 0..Grid::read(s)?.node_count() {
        let e = &mut by_type[sphere::node_type(s, i)? as usize];
        *e = (true, e.1 | s.u8(sphere::node_offset(i) + 1)?);
    }
    Ok(all().iter().map(|a| by_type[a.node as usize]).collect())
}

/// Make any change to the grid, then let what each character knows follow it: an ability whose last
/// active node went is forgotten, one that gained an active node is learned.
pub(crate) fn grid_edit(s: &mut Save, change: impl FnOnce(&mut Save) -> Result<(), String>) -> Result<(), String> {
    follow_nodes(s, change)?;
    // A new node for an ability that someone already knew without one.
    sync(s).map(|_| ())
}

/// `grid_edit` for a change that must leave who has which node alone. Someone who knew an ability without a node still
/// knows it, and doesn't get its new one, until `sync` runs the next time.
pub(crate) fn follow_nodes(s: &mut Save, change: impl FnOnce(&mut Save) -> Result<(), String>) -> Result<(), String> {
    let before = on_grid(s)?;
    change(s)?;
    let after = on_grid(s)?;
    for (a, (b, n)) in all().iter().zip(before.iter().zip(&after)) {
        for ch in (0..PARTY).filter(|ch| (b.1 ^ n.1) >> ch & 1 == 1) {
            set_character_flag(s, a.flag, ch, n.1 >> ch & 1 == 1)?;
        }
    }
    overdrives::sync(s).map(|_| ())
}

/// Switch on whichever side is missing where a party member's abilities and activated nodes differ.
/// Lulu also gets the Fury of each spell she knows. Nothing is ever switched off. Returns the character and ability of each repair.
pub fn sync(s: &mut Save) -> Result<Vec<(usize, &'static str)>, String> {
    let mut fixed = vec![];
    let grid = on_grid(s)?;
    for ch in 0..PARTY {
        for (a, &(exists, active)) in all().iter().zip(&grid) {
            if exists && character_flag(s, a.flag, ch)? != (active >> ch & 1 == 1) {
                set(s, ch, a, true)?;
                fixed.push((ch, a.flag.label));
            }
        }
    }
    fixed.extend(overdrives::sync(s)?.into_iter().map(|f| (LULU, f.label)));
    Ok(fixed)
}

/// An ability whose nodes aren't where the game has them.
#[derive(Debug, Clone)]
pub struct Misplaced {
    pub ability: &'static GridAbility,
    /// The nodes that teach it now. None if it is gone from the grid.
    pub nodes: Vec<usize>,
    /// The node that does in the game.
    pub home: usize,
}

/// The abilities that are on several nodes, on the wrong one, or missing from the save's grid. The game has each on
/// one node and never moves it.
pub fn misplaced(s: &Save) -> Vec<Misplaced> {
    let layout = sphere::new_game_types(Grid::of(s));
    let place = |ability: &'static GridAbility| {
        let home = layout.iter().position(|&t| t == ability.node)?;
        let nodes = nodes(s, ability).ok()?;
        (nodes != [home]).then_some(Misplaced { ability, nodes, home })
    };
    all().iter().filter_map(place).collect()
}

/// Put every ability back on its node in the game, for whoever knows it. A node that held one by mistake gets what the
/// game has there, unlocked for nobody. Where that was a lock it is left empty, so that nothing closes.
pub fn put_back(s: &mut Save) -> Result<(), String> {
    let wrong = misplaced(s);
    let layout = sphere::new_game_types(Grid::read(s)?);
    let mut known = vec![];
    for m in &wrong {
        let mut bits = 0;
        for ch in 0..PARTY {
            bits |= u8::from(character_flag(s, m.ability.flag, ch)?) << ch;
        }
        known.push(bits);
    }
    grid_edit(s, |s| {
        for n in wrong.iter().flat_map(|m| m.nodes.iter().filter(|&&n| n != m.home)) {
            let t = if sphere::is_lock(layout[*n]) { sphere::EMPTY_NODE } else { layout[*n] };
            s.set(sphere::node_offset(*n), &[t, 0])?;
        }
        wrong.iter().zip(&known).try_for_each(|(m, &bits)| s.set(sphere::node_offset(m.home), &[m.ability.node, bits]))
    })
}

/// What Yojimbo and the Magus Sisters know but can't have from the game, for each of them who does.
///
/// None of the abilities in `all()` is ever set for them, not even in the developers' save with every aeon.
/// The spells the sisters cast by themselves aren't among these bits.
pub fn unexpected(s: &Save) -> Vec<(usize, Vec<&'static GridAbility>)> {
    let known = |ch| all().iter().filter(|a| character_flag(s, a.flag, ch) == Ok(true)).collect::<Vec<_>>();
    (0..CHARACTER_COUNT).filter(|&ch| has_fixed_abilities(ch)).map(|ch| (ch, known(ch))).filter(|(_, a)| !a.is_empty()).collect()
}

/// Take away everything `unexpected` finds.
pub fn remove_unexpected(s: &mut Save) -> Result<(), String> {
    for (ch, list) in unexpected(s) {
        list.iter().try_for_each(|a| set(s, ch, a, false))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/abilities.rs"]
mod tests;
