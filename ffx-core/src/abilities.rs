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
use crate::trails;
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

fn any_active(s: &Save, nodes: &[usize], ch: usize) -> Result<bool, String> {
    for &i in nodes {
        if sphere::activated(s, i, ch)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Teach a character an ability or take it away, on the sphere grid too, trails included. If several nodes teach it,
/// learning activates the first and forgetting turns all of them off.
pub fn set(s: &mut Save, ch: usize, a: &GridAbility, on: bool) -> Result<(), String> {
    let before = trails::nodes(s);
    set_alone(s, ch, a, on)?;
    trails::follow(s, &before)
}

/// `set` without the trails.
fn set_alone(s: &mut Save, ch: usize, a: &GridAbility, on: bool) -> Result<(), String> {
    set_character_flag(s, a.flag, ch, on)?;
    if ch >= PARTY {
        return Ok(());
    }
    let nodes = nodes(s, a)?;
    if !on {
        return nodes.iter().try_for_each(|&i| sphere::write_bit(s, i, ch, false));
    }
    match nodes.first() {
        Some(&i) if !any_active(s, &nodes, ch)? => sphere::write_bit(s, i, ch, true),
        _ => Ok(()),
    }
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
/// active node went is forgotten, one that gained an active node is learned. Their trails follow too.
pub(crate) fn grid_edit(s: &mut Save, change: impl FnOnce(&mut Save) -> Result<(), String>) -> Result<(), String> {
    let before = trails::nodes(s);
    grid_edit_alone(s, change)?;
    trails::follow(s, &before)
}

/// `grid_edit` without the trails.
pub(crate) fn grid_edit_alone(s: &mut Save, change: impl FnOnce(&mut Save) -> Result<(), String>) -> Result<(), String> {
    let before = on_grid(s)?;
    change(s)?;
    let after = on_grid(s)?;
    for (a, (b, n)) in all().iter().zip(before.iter().zip(&after)) {
        for ch in (0..PARTY).filter(|ch| (b.1 ^ n.1) >> ch & 1 == 1) {
            set_character_flag(s, a.flag, ch, n.1 >> ch & 1 == 1)?;
        }
    }
    // A new node for an ability that someone already knew without one.
    sync(s).map(|_| ())
}

/// Switch on whichever side is missing where a party member's abilities and activated nodes differ.
/// Lulu also gets the Fury of each spell she knows. Nothing is ever switched off. Returns the character and ability of each repair.
pub fn sync(s: &mut Save) -> Result<Vec<(usize, &'static str)>, String> {
    let mut fixed = vec![];
    let grid = on_grid(s)?;
    for ch in 0..PARTY {
        for (a, &(exists, active)) in all().iter().zip(&grid) {
            if exists && character_flag(s, a.flag, ch)? != (active >> ch & 1 == 1) {
                // Without trails: a new game has none, and `trails::fill_in` adds those a save is missing.
                set_alone(s, ch, a, true)?;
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
mod tests {
    use super::*;
    use crate::fixtures::{early, later, save, set_activated, KEYSPHERE_AFTER, KEYSPHERE_BEFORE};
    use crate::sphere::{node_type, set_node_type, SplitMix, CATEGORIES, EMPTY_NODE};

    fn ability(name: &str) -> &'static GridAbility {
        all().iter().find(|a| a.flag.label == name).unwrap()
    }

    fn knows(s: &Save, ch: usize, name: &str) -> bool {
        character_flag(s, ability(name).flag, ch).unwrap()
    }

    /// Only the added abilities go: Shield, Boost and Dismiss, and what the other aeons know, stay.
    #[test]
    fn unexpected_abilities_are_taken_away() {
        for file in [early(), later()] {
            assert!(unexpected(&file).is_empty());
            let mut s = file.clone();
            for (ch, name) in [(13, "Ultima"), (14, "Ultima"), (14, "Cure"), (17, "Steal")] {
                set(&mut s, ch, ability(name), true).unwrap();
            }
            let mut want = file.clone();
            set(&mut want, 13, ability("Ultima"), true).unwrap();
            let found: Vec<_> = unexpected(&s).into_iter().map(|(ch, l)| (ch, l.iter().map(|a| a.flag.label).collect::<Vec<_>>())).collect();
            assert_eq!(found, [(14, vec!["Cure", "Ultima"]), (17, vec!["Steal"])]);
            remove_unexpected(&mut s).unwrap();
            assert!(s.buf == want.buf);
        }
    }

    /// The node that teaches an ability in an unedited grid.
    fn node(s: &Save, name: &str) -> usize {
        nodes(s, ability(name)).unwrap()[0]
    }

    fn mismatches(s: &Save) -> Vec<(usize, &'static str)> {
        sync(&mut s.clone()).unwrap()
    }

    #[test]
    fn abilities_are_sorted_into_the_battle_menus() {
        let count = |k| all().iter().filter(|a| a.kind == k).count();
        assert_eq!(Kind::ALL.map(count), [22, 22, 22, 19]);
        for (name, kind) in [("Full Break", Kind::Skill), ("Nab Gil", Kind::Skill), ("Pilfer Gil", Kind::Special), ("Doublecast", Kind::Special), ("Scan", Kind::WhiteMagic), ("Auto-Life", Kind::WhiteMagic), ("Blizzard", Kind::BlackMagic), ("Ultima", Kind::BlackMagic)] {
            assert_eq!(ability(name).kind, kind, "{name}");
        }
    }

    /// Copies, moved abilities and missing ones all go back, and whoever knew them still does.
    #[test]
    fn abilities_go_back_where_the_game_has_them() {
        for file in [early(), later(), save(KEYSPHERE_AFTER)] {
            assert!(misplaced(&file).is_empty());
            let types = |s: &Save| (0..sphere::NODE_SLOTS).map(|n| node_type(s, n).unwrap()).collect::<Vec<_>>();
            let list = |s: &Save| misplaced(s).into_iter().map(|m| (m.ability.flag.label, m.nodes, m.home)).collect::<Vec<_>>();
            let (ultima, holy, flare) = (node(&file, "Ultima"), node(&file, "Holy"), node(&file, "Flare"));
            let stat = (0..sphere::NODE_SLOTS).find(|&n| sphere::is_stat(node_type(&file, n).unwrap()) && file.buf[sphere::node_offset(n) + 1] == 0).unwrap();
            let mut s = file.clone();
            set(&mut s, 3, ability("Flare"), true).unwrap();
            // A copy of Ultima, with Holy and Flare in each other's place.
            set_node_type(&mut s, stat, ability("Ultima").node).unwrap();
            set_activated(&mut s, stat, 5, true);
            set_node_type(&mut s, holy, ability("Flare").node).unwrap();
            set_node_type(&mut s, flare, ability("Holy").node).unwrap();
            let knew = |s: &Save, name| (0..PARTY).filter(|&ch| knows(s, ch, name)).collect::<Vec<_>>();
            let before = ["Ultima", "Holy", "Flare"].map(|n| knew(&s, n));
            let mut nodes = vec![ultima, stat];
            nodes.sort();
            let mut found = list(&s);
            found.sort();
            let mut want = vec![("Flare", vec![holy], flare), ("Holy", vec![flare], holy), ("Ultima", nodes, ultima)];
            want.sort();
            assert_eq!(found, want);
            put_back(&mut s).unwrap();
            assert!(list(&s).is_empty() && types(&s) == types(&file));
            assert_eq!(["Ultima", "Holy", "Flare"].map(|n| knew(&s, n)), before);
            assert_eq!(mismatches(&s), []);

            // Gone from the grid.
            sphere::delete_ability_nodes(&mut s).unwrap();
            assert!(misplaced(&s).iter().all(|m| m.nodes.is_empty()) && !misplaced(&s).is_empty());
            put_back(&mut s).unwrap();
            assert!(types(&s) == types(&file));
        }
    }

    #[test]
    fn every_ability_node_type_has_one_ability() {
        let mut types: Vec<u8> = all().iter().map(|a| a.node).collect();
        types.sort();
        assert_eq!(types, (42..=126).collect::<Vec<u8>>());
        let rest: Vec<&str> = CHARACTER_ABILITIES.iter().map(|f| f.label).filter(|l| all().iter().all(|a| a.flag.label != *l)).collect();
        assert_eq!(rest, ["Attack", "Switch", "Item", "Weapon", "Armor", "Escape", "Shield", "Boost", "Dismiss", "Defend"]);
        assert_eq!([ability("Aim").node, ability("Focus").node, ability("Reflex").node], [65, 63, 64]);
    }

    #[test]
    fn saves_from_the_game_already_match() {
        for mut s in [early(), later(), save(KEYSPHERE_AFTER)] {
            let before = s.buf.clone();
            assert_eq!(sync(&mut s).unwrap(), []);
            assert!(s.buf == before);
        }
    }

    /// Two nodes were activated by hand in the first save, without teaching the ability. The game taught
    /// both by the time it wrote the second.
    #[test]
    fn sync_does_what_the_game_does() {
        let (mut s, game) = (save(KEYSPHERE_BEFORE), save(KEYSPHERE_AFTER));
        assert_eq!(sync(&mut s).unwrap(), [(0, "Cheer"), (5, "Focus")]);
        for a in all() {
            for ch in 0..PARTY {
                assert_eq!(character_flag(&s, a.flag, ch), character_flag(&game, a.flag, ch), "{ch} {}", a.flag.label);
            }
        }
    }

    #[test]
    fn sync_switches_on_whichever_side_is_missing() {
        let mut s = early();
        let (holy, ultima) = (node(&s, "Holy"), node(&s, "Ultima"));
        set_character_flag(&mut s, ability("Holy").flag, 4, true).unwrap();
        sphere::write_bit(&mut s, ultima, 5, true).unwrap();
        assert_eq!(sync(&mut s).unwrap(), [(4, "Holy"), (5, "Ultima")]);
        assert!(sphere::activated(&s, holy, 4).unwrap() && knows(&s, 5, "Ultima"));
        assert_eq!(mismatches(&s), []);
    }

    #[test]
    fn either_side_changes_the_other() {
        let mut s = early();
        let before = s.buf.clone();
        let n = node(&s, "Ultima");
        set(&mut s, 5, ability("Ultima"), true).unwrap();
        assert!(sphere::activated(&s, n, 5).unwrap());
        set_activated(&mut s, n, 5, false);
        assert!(!knows(&s, 5, "Ultima"));
        assert!(s.buf == before);
        set_activated(&mut s, n, 5, true);
        assert!(knows(&s, 5, "Ultima"));
        set(&mut s, 5, ability("Ultima"), false).unwrap();
        assert!(s.buf == before);
    }

    #[test]
    fn seymour_and_the_aeons_have_no_link() {
        for ch in [7, 14] {
            let mut s = early();
            let grid = s.buf[sphere::NODES..sphere::LINKS].to_vec();
            set(&mut s, ch, ability("Protect"), true).unwrap();
            assert!(knows(&s, ch, "Protect"));
            all().iter().for_each(|a| set(&mut s, ch, a, true).unwrap());
            assert!(s.buf[sphere::NODES..sphere::LINKS] == grid);
            assert_eq!(mismatches(&s), []);
        }
    }

    #[test]
    fn an_ability_without_a_node_stands_alone() {
        let mut s = early();
        let n = node(&s, "Full Break");
        set_node_type(&mut s, n, EMPTY_NODE).unwrap();
        set(&mut s, 0, ability("Full Break"), true).unwrap();
        assert!(knows(&s, 0, "Full Break") && !sphere::activated(&s, n, 0).unwrap());
        assert_eq!(mismatches(&s), []);
        // Another change to the grid doesn't take it away, and a node for it comes activated.
        let cheer = node(&s, "Cheer");
        set_node_type(&mut s, cheer, EMPTY_NODE).unwrap();
        assert!(knows(&s, 0, "Full Break"));
        set_node_type(&mut s, n, ability("Full Break").node).unwrap();
        assert!(sphere::activated(&s, n, 0).unwrap());
    }

    #[test]
    fn a_changed_node_teaches_its_new_ability() {
        let mut s = early();
        let n = node(&s, "Flee");
        set_activated(&mut s, n, 0, true);
        set_node_type(&mut s, n, ability("Holy").node).unwrap();
        assert!(!knows(&s, 0, "Flee") && knows(&s, 0, "Holy"));
        // Holy is on two nodes now: it is known while either is on, and forgetting turns off both.
        let other = nodes(&s, ability("Holy")).unwrap().into_iter().find(|&i| i != n).unwrap();
        set_activated(&mut s, other, 0, true);
        set_activated(&mut s, n, 0, false);
        assert!(knows(&s, 0, "Holy"));
        set_activated(&mut s, n, 0, true);
        set(&mut s, 0, ability("Holy"), false).unwrap();
        assert!(!sphere::activated(&s, n, 0).unwrap() && !sphere::activated(&s, other, 0).unwrap());
    }

    /// New Game+, a chapter skip and a blitzball import copy ranges of bytes from another save. None of
    /// them may bring in that save's grid or abilities.
    #[test]
    fn copying_from_another_save_keeps_both_sides() {
        let mine = |s: &Save| {
            let known = (0..18).flat_map(|c| s.buf[22090 + 148 * c..22102 + 148 * c].to_vec());
            s.buf[sphere::NODES..sphere::LINKS].iter().copied().chain(known).collect::<Vec<u8>>()
        };
        let start = later();
        let mut s = start.clone();
        crate::chapter::new_game_plus(&mut s).unwrap();
        assert!(mine(&s) == mine(&start));
        for c in crate::chapter::all() {
            c.apply(&mut s);
            assert!(mine(&s) == mine(&start), "chapter {}", c.number);
        }
        crate::blitzball::import_players(&mut s, &early()).unwrap();
        assert!(mine(&s) == mine(&start));
        assert_eq!(mismatches(&s), []);
    }

    /// Long random runs of every operation that touches abilities or nodes, on every grid.
    #[test]
    fn nothing_makes_them_drift() {
        type Op = fn(&mut Save, usize) -> Result<(), String>;
        let bulk: [Op; 12] = [
            |s, _| sphere::delete_all_nodes(s),
            |s, _| sphere::delete_non_ability_nodes(s),
            |s, _| sphere::delete_ability_nodes(s),
            |s, _| sphere::max_sphere_grid(s),
            |s, c| sphere::activate_all(s, Some(c)),
            |s, _| sphere::activate_all(s, None),
            |s, c| sphere::deactivate_all(s, Some(c)),
            |s, _| sphere::deactivate_all(s, None),
            |s, c| all().iter().try_for_each(|a| set(s, c, a, true)),
            |s, c| all().iter().try_for_each(|a| set(s, c, a, false)),
            |s, _| (0..18).try_for_each(|c| all().iter().try_for_each(|a| set(s, c, a, true))),
            |s, _| sphere::maximize_stat_nodes(s),
        ];
        for grid_bits in [0b01, 0b10, 0b00] {
            for seed in 0..12 {
                let mut rng = SplitMix(seed);
                let mut s = later();
                s.set_bit(sphere::GRID_FLAGS, 6, grid_bits & 1 != 0).unwrap();
                s.set_bit(sphere::GRID_FLAGS, 7, grid_bits & 2 != 0).unwrap();
                sync(&mut s).unwrap();
                for step in 0..150 {
                    let (i, ch, on) = (rng.below(sphere::NODE_SLOTS), rng.below(PARTY), rng.below(2) == 1);
                    let op = rng.below(25);
                    match op {
                        0 => bulk[rng.below(bulk.len())](&mut s, ch),
                        1 => {
                            let (_, lo, hi) = CATEGORIES[1];
                            sphere::scramble(&mut s, lo, hi, &mut |n| rng.below(n))
                        }
                        24 => {
                            let types = (0..5).map(|_| (rng.below(sphere::NODE_SLOTS), 42 + rng.below(85) as u8)).collect();
                            sphere::change_nodes(&mut s, &types, &[((i, ch), on)].into())
                        }
                        2 => {
                            let (_, lo, hi) = CATEGORIES[rng.below(CATEGORIES.len())];
                            sphere::set_category(&mut s, on.then_some(ch), lo, hi, rng.below(2) == 1)
                        }
                        3..=9 => set_node_type(&mut s, i, SPHERE_GRID_NODES[rng.below(SPHERE_GRID_NODES.len())].id()),
                        10..=16 => sphere::change_nodes(&mut s, &Default::default(), &[((i, ch), on)].into()),
                        _ => set(&mut s, rng.below(18), &all()[rng.below(all().len())], on),
                    }
                    .unwrap();
                    assert_eq!(mismatches(&s), [], "grid {grid_bits} seed {seed} step {step} op {op} node {i} type {:?}", node_type(&s, i));
                }
            }
        }
    }
}
