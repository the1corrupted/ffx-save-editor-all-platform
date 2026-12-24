//! Sphere grid data, ported from the Java editor's "Sphere Grid" dialog, `ItemDisplayLabel` (type 3),
//! the `FFXSaveEditor` sphere grid helpers and `ActionButtonPanel` actions 11-14, 17, 19, 22, 23,
//! 32, 33 and 35-38.
//!
//! Layout (all verified to read sensibly on the later Steam save):
//! * nodes: 2 bytes each from 8748. Byte 0 is the node type (`tables::SPHERE_GRID_NODES`), byte 1
//!   has one activation bit per party member (bit 0 Tidus .. bit 6 Rikku; 127 = all seven).
//!   The Java editor always walks 8748..=10466, i.e. 860 slots, whatever the grid.
//! * the grid in use: byte 15693, bit 6 = Standard, bit 7 = Expert, neither = Original.
//! * links: 881 bytes from 11308 with the same per-character bits, set for links that character has
//!   walked along (Java "Activate All Links"). See `trails`.
//! * where each party member stands: 7 little-endian u16 node numbers from 12588.
//!
//! Every change made here keeps what the characters know in step with their activated ability nodes
//! (see `abilities`).
//!
//! The save holds no geometry: nodes and links are numbered lists. Where they are is in `map_text`.

use crate::abilities::{follow_nodes, grid_edit};
use crate::edit::{self, Stat};
use crate::save::Save;
use crate::translate::{tr, trn};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub const NODES: usize = 8748;
pub const NODE_SLOTS: usize = 860;
pub const LINKS: usize = 11308;
pub const LINK_COUNT: usize = 881;
pub const POSITIONS: usize = 12588;
pub const GRID_FLAGS: usize = 15693;
pub const PARTY: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grid {
    Original,
    Standard,
    Expert,
}

impl Grid {
    pub fn read(s: &Save) -> Result<Grid, String> {
        Ok(if s.bit(GRID_FLAGS, 6)? {
            Grid::Standard
        } else if s.bit(GRID_FLAGS, 7)? {
            Grid::Expert
        } else {
            Grid::Original
        })
    }

    /// The grid to show for a save.
    pub fn of(s: &Save) -> Grid {
        Grid::read(s).unwrap_or(Grid::Original)
    }

    /// Node count the Java editor lists for this grid.
    pub fn node_count(self) -> usize {
        match self {
            Grid::Standard => NODE_SLOTS,
            Grid::Expert => 814,
            Grid::Original => 828,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Grid::Original => tr("Original"),
            Grid::Standard => tr("Standard"),
            Grid::Expert => tr("Expert"),
        }
    }

    /// Standard and Expert only exist in the International release and the HD Remaster.
    pub fn is_international(self) -> bool {
        self != Grid::Original
    }
}

pub fn node_offset(i: usize) -> usize {
    NODES + 2 * i
}

pub fn node_type(s: &Save, i: usize) -> Result<u8, String> {
    s.u8(node_offset(i))
}

pub fn set_node_type(s: &mut Save, i: usize, t: u8) -> Result<(), String> {
    check_node(i)?;
    grid_edit(s, |s| write_type(s, i, t))
}

/// Make a set of changes to the grid at once: node -> new type, and (node, character) -> activated.
pub fn change_nodes(s: &mut Save, types: &BTreeMap<usize, u8>, act: &BTreeMap<(usize, usize), bool>) -> Result<(), String> {
    types.keys().chain(act.keys().map(|(i, _)| i)).try_for_each(|&i| check_node(i))?;
    grid_edit(s, |s| {
        types.iter().try_for_each(|(&i, &t)| write_type(s, i, t))?;
        act.iter().try_for_each(|(&(i, ch), &on)| write_bit(s, i, ch, on))
    })
}

/// `change_nodes` that touches no other activation bits than those in `act`: whoever had a node still has it, also if it
/// becomes empty or a lock. For `reset_nodes`.
pub fn change_types(s: &mut Save, types: &BTreeMap<usize, u8>, act: &BTreeMap<(usize, usize), bool>) -> Result<(), String> {
    types.keys().chain(act.keys().map(|(i, _)| i)).try_for_each(|&i| check_node(i))?;
    follow_nodes(s, |s| {
        types.iter().try_for_each(|(&i, &t)| s.set(node_offset(i), &[t]))?;
        act.iter().try_for_each(|(&(i, ch), &on)| write_bit(s, i, ch, on))
    })
}

/// The nodes that hold something else than at the start of a new game, and what they had.
pub fn changed_nodes(s: &Save) -> Result<BTreeMap<usize, u8>, String> {
    let start = new_game_types(Grid::read(s)?).iter().copied().enumerate();
    Ok(start.filter(|&(i, t)| t != 0xFF && node_type(s, i) != Ok(t)).collect())
}

/// Give every node what it has in a new game, locks included. Activation bits, trails and positions stay.
pub fn reset_nodes(s: &mut Save) -> Result<(), String> {
    let types = changed_nodes(s)?;
    change_types(s, &types, &BTreeMap::new())
}

/// What someone does on the grid as they walk, the way Auto-build plans it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Walked {
    /// (node, character) for each node unlocked on the way.
    pub nodes: BTreeSet<(usize, usize)>,
    /// (link, character)
    pub links: BTreeSet<(usize, usize)>,
    /// Locks opened, which empties the node for everyone.
    pub locks: BTreeSet<usize>,
}

pub fn walk(s: &mut Save, w: &Walked) -> Result<(), String> {
    w.nodes.iter().map(|(i, _)| i).chain(&w.locks).try_for_each(|&i| check_node(i))?;
    follow_nodes(s, |s| {
        w.locks.iter().try_for_each(|&i| write_type(s, i, EMPTY_NODE))?;
        w.nodes.iter().try_for_each(|&(i, ch)| write_bit(s, i, ch, true))
    })?;
    w.links.iter().try_for_each(|&(link, ch)| set_travelled(s, link, ch, true))
}

/// The type alone, for use inside `grid_edit`. Nobody keeps an emptied node, because there is nothing left to have.
fn write_type(s: &mut Save, i: usize, t: u8) -> Result<(), String> {
    s.set(node_offset(i), if t == EMPTY_NODE { &[EMPTY_NODE, 0] } else { std::slice::from_ref(&t) })
}

pub fn activated(s: &Save, i: usize, ch: usize) -> Result<bool, String> {
    s.bit(node_offset(i) + 1, ch)
}

/// The activation bit alone, for use inside `grid_edit` and by `abilities`.
pub(crate) fn write_bit(s: &mut Save, i: usize, ch: usize, on: bool) -> Result<(), String> {
    s.set_bit(node_offset(i) + 1, ch, on)
}

fn check_node(i: usize) -> Result<(), String> {
    if i >= NODE_SLOTS {
        return Err(format!("node {i} is out of range"));
    }
    Ok(())
}

/// The map of a grid, one line per node and link. `ffx-gui/assets/source/game_layout_to_map.py` builds
/// it from the game's own layout tables: map node i is save node i, and links are in the save's order.
pub fn map_text(grid: Grid) -> &'static str {
    match grid {
        Grid::Original => include_str!("../assets/original_map.txt"),
        Grid::Expert => include_str!("../assets/expert_map.txt"),
        Grid::Standard => include_str!("../assets/standard_map.txt"),
    }
}

/// The type of every node in a new game, from the game's own layout data. Slots the grid doesn't use have 0xFF.
pub fn new_game_types(grid: Grid) -> &'static [u8] {
    static ALL: [OnceLock<Vec<u8>>; 3] = [const { OnceLock::new() }; 3];
    ALL[grid as usize].get_or_init(|| {
        // One hex number per line.
        let list = match grid {
            Grid::Original => include_str!("../../ffx-gui/assets/source/game_layout/dat09.csv"),
            Grid::Standard => include_str!("../../ffx-gui/assets/source/game_layout/dat10.csv"),
            Grid::Expert => include_str!("../../ffx-gui/assets/source/game_layout/dat11.csv"),
        };
        list.split_whitespace().map(|n| u8::from_str_radix(n, 16).expect("a hex number")).collect()
    })
}

/// For each node, its neighbors and the number of the link to each.
pub(crate) type Neighbors = Vec<Vec<(usize, usize)>>;

pub(crate) fn neighbors(grid: Grid) -> &'static Neighbors {
    static ALL: [OnceLock<Neighbors>; 3] = [const { OnceLock::new() }; 3];
    ALL[grid as usize].get_or_init(|| {
        let mut out = vec![vec![]; NODE_SLOTS];
        for (link, (a, b)) in links(grid).into_iter().enumerate() {
            out[a].push((b, link));
            out[b].push((a, link));
        }
        out
    })
}

/// The two nodes of every link, in the save's order.
pub fn links(grid: Grid) -> Vec<(usize, usize)> {
    let link = |l: &str| {
        let mut words = l.split_whitespace();
        words.next().filter(|w| ["link", "arc"].contains(w))?;
        Some((words.next()?.parse().ok()?, words.next()?.parse().ok()?))
    };
    map_text(grid).lines().filter_map(link).collect()
}

/// Whether a character has walked along a link.
pub fn travelled(s: &Save, link: usize, ch: usize) -> Result<bool, String> {
    s.bit(LINKS + link, ch)
}

pub fn set_travelled(s: &mut Save, link: usize, ch: usize, on: bool) -> Result<(), String> {
    if link >= LINK_COUNT || ch >= PARTY {
        return Err(format!("link {link} of character {ch} is out of range"));
    }
    s.set_bit(LINKS + link, ch, on)
}

pub fn position(s: &Save, ch: usize) -> Result<u32, String> {
    s.uint(POSITIONS + 2 * ch, 2)
}

pub fn set_position(s: &mut Save, ch: usize, node: u32) -> Result<(), String> {
    if ch >= PARTY {
        return Err("only the seven party members have a sphere grid position".into());
    }
    s.set_uint(POSITIONS + 2 * ch, 2, node.min(65535))
}

// ------------------------------------------------------------------ node categories

/// Node types that only exist on the International / HD grids (Standard and Expert):
/// Pilfer Gil, Full Break, Extract Power/Mana/Speed/Ability, Nab Gil, Quick Pockets.
const INTERNATIONAL_ONLY: [u8; 8] = [119, 120, 121, 122, 123, 124, 125, 126];

/// Node type of an empty node ("Empty" in the Java node list).
pub const EMPTY_NODE: u8 = 1;

/// Java treats the type byte as signed; these predicates copy its tests exactly.
fn in_range(t: u8, lo: u8, hi: u8) -> bool {
    (lo as i8..=hi as i8).contains(&(t as i8))
}
/// Stat nodes (`> 1 && < 39`): Strength..Accuracy, HP, MP.
pub fn is_stat(t: u8) -> bool {
    stat_nodes(t).is_some()
}
/// Ability nodes (`> 41 && < 127`).
pub fn is_ability(t: u8) -> bool {
    in_range(t, ABILITIES.0, ABILITIES.1)
}
/// Lock nodes.
pub fn is_lock(t: u8) -> bool {
    lock_level(t).is_some()
}
/// The level of the Key Sphere that opens a lock, 1 to 4. Level 3 has the extra codes 127 and 0x81.
pub fn lock_level(t: u8) -> Option<usize> {
    match t {
        39 => Some(1),
        40 => Some(2),
        0 | 127 | 0x81 => Some(3),
        41 => Some(4),
        _ => None,
    }
}

/// The node types that raise one stat.
pub struct StatNodes {
    /// One of the `edit::BASE_STATS`.
    pub stat: Stat,
    first: u8,
    /// What each type adds, from `first` on.
    bonus: &'static [u32],
}

impl StatNodes {
    const fn last(&self) -> u8 {
        self.first + self.bonus.len() as u8 - 1
    }

    /// The first and last type.
    pub const fn types(&self) -> (u8, u8) {
        (self.first, self.last())
    }

    /// How much a node of this type raises the stat, `None` if it isn't one of these.
    pub fn bonus(&self, t: u8) -> Option<u32> {
        self.bonus.get(t.checked_sub(self.first)? as usize).copied()
    }

    /// MP counts down, the others count up.
    fn counts_up(&self) -> bool {
        self.bonus.is_sorted()
    }

    /// The type that raises it most: what the game's spheres make of an empty node.
    pub fn strongest(&self) -> u8 {
        if self.counts_up() { self.last() } else { self.first }
    }

    fn weakest(&self) -> u8 {
        if self.counts_up() { self.first } else { self.last() }
    }
}

const fn four(stat: Stat, first: u8) -> StatNodes {
    StatNodes { stat, first, bonus: &[1, 2, 3, 4] }
}

const STRENGTH: StatNodes = four(edit::STRENGTH, 2);
const DEFENSE: StatNodes = four(edit::DEFENSE, 6);
const MAGIC: StatNodes = four(edit::MAGIC, 10);
const MAGIC_DEFENSE: StatNodes = four(edit::MAGIC_DEFENSE, 14);
const AGILITY: StatNodes = four(edit::AGILITY, 18);
const LUCK: StatNodes = four(edit::LUCK, 22);
const EVASION: StatNodes = four(edit::EVASION, 26);
const ACCURACY: StatNodes = four(edit::ACCURACY, 30);
const HP: StatNodes = StatNodes { stat: edit::BASE_HP, first: 34, bonus: &[200, 300] };
const MP: StatNodes = StatNodes { stat: edit::BASE_MP, first: 36, bonus: &[40, 20, 10] };
/// In order of their types, with none in between.
static STAT_NODES: [StatNodes; 10] = [STRENGTH, DEFENSE, MAGIC, MAGIC_DEFENSE, AGILITY, LUCK, EVASION, ACCURACY, HP, MP];
/// First and last type of the ability nodes.
const ABILITIES: (u8, u8) = (42, 126);

/// The stat a node type raises, with its nodes.
pub fn stat_nodes(t: u8) -> Option<&'static StatNodes> {
    STAT_NODES.iter().find(|n| n.bonus(t).is_some())
}

/// The nodes that raise a stat.
pub fn nodes_for(stat: &Stat) -> Option<&'static StatNodes> {
    STAT_NODES.iter().find(|n| n.stat == *stat)
}

/// Java's filter categories (`FFXSaveEditor.aw`), in the order of the "Activate / Deactivate" list
/// after "All Nodes". Each is an inclusive range of node types.
pub const CATEGORIES: [(&str, u8, u8); 12] = [
    ("Stat Nodes", STRENGTH.first, MP.last()),
    ("Ability Nodes", ABILITIES.0, ABILITIES.1),
    category("HP Nodes", HP),
    category("MP Nodes", MP),
    category("Strength Nodes", STRENGTH),
    category("Defense Nodes", DEFENSE),
    category("Magic Nodes", MAGIC),
    category("M. Defense Nodes", MAGIC_DEFENSE),
    category("Agility Nodes", AGILITY),
    category("Luck Nodes", LUCK),
    category("Evasion Nodes", EVASION),
    category("Accuracy Nodes", ACCURACY),
];

const fn category(name: &'static str, nodes: StatNodes) -> (&'static str, u8, u8) {
    (name, nodes.first, nodes.last())
}

// ------------------------------------------------------------------ edition evidence

/// What the sphere grid says about which release wrote the save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edition {
    pub grid: Grid,
    /// Number of International-only node types found among the grid's nodes.
    pub international_nodes: usize,
    pub summary: String,
    /// Set when the grid flag and the node contents disagree.
    pub warning: Option<String>,
}

pub fn edition(s: &Save) -> Result<Edition, String> {
    let grid = Grid::read(s)?;
    let mut international_nodes = 0;
    for i in 0..grid.node_count() {
        if INTERNATIONAL_ONLY.contains(&node_type(s, i)?) {
            international_nodes += 1;
        }
    }
    let summary = match grid {
        Grid::Original => tr("Original sphere grid: the first PS2 release (NA/JP). HD Remaster saves never use it.").to_string(),
        g => tr!("{grid} sphere grid: International release or HD Remaster.", grid = g.name()),
    };
    let warning = match (grid.is_international(), international_nodes) {
        (false, n) if n > 0 => Some(trn!(n, "The grid flag says Original, but {n} node(s) use International-only abilities. That flag may be wrong.", "The grid flag says Original, but {n} node(s) use International-only abilities. That flag may be wrong.", n)),
        (true, 0) => Some(tr!("The grid flag says {grid}, but none of the International-only ability nodes are present. The nodes may have been edited.", grid = grid.name())),
        _ => None,
    };
    Ok(Edition { grid, international_nodes, summary, warning })
}

// ------------------------------------------------------------------ actions

/// Run `f` on every node and its type, as one change to the grid.
fn edit_nodes(s: &mut Save, mut f: impl FnMut(&mut Save, usize, u8) -> Result<(), String>) -> Result<(), String> {
    grid_edit(s, |s| {
        for i in 0..NODE_SLOTS {
            let t = node_type(s, i)?;
            f(s, i, t)?;
        }
        Ok(())
    })
}

/// Change the type of every node that `f` gives a new one for.
fn retype(s: &mut Save, f: impl Fn(u8) -> Option<u8>) -> Result<(), String> {
    edit_nodes(s, |s, i, t| f(t).map_or(Ok(()), |new| write_type(s, i, new)))
}

/// Turn every matching node into an empty one with no activation.
fn delete_nodes(s: &mut Save, matching: impl Fn(u8) -> bool) -> Result<(), String> {
    edit_nodes(s, |s, i, t| if matching(t) { write_type(s, i, EMPTY_NODE) } else { Ok(()) })
}

/// Everything but ability nodes and unused slots: types 0..=41, 127 and 0x81.
fn is_non_ability(t: u8) -> bool {
    t < ABILITIES.0 || is_lock(t)
}

/// Java 11 "Delete All Nodes": every node that isn't 0xFF.
pub fn delete_all_nodes(s: &mut Save) -> Result<(), String> {
    delete_nodes(s, |t| t != 0xFF)
}
/// Java 12 "Delete All Non-Ability Nodes".
pub fn delete_non_ability_nodes(s: &mut Save) -> Result<(), String> {
    delete_nodes(s, is_non_ability)
}
/// Java 13 "Delete All Lock Nodes".
pub fn delete_lock_nodes(s: &mut Save) -> Result<(), String> {
    delete_nodes(s, is_lock)
}
/// Java 14 "Delete All Stat Nodes".
pub fn delete_stat_nodes(s: &mut Save) -> Result<(), String> {
    delete_nodes(s, is_stat)
}
/// Java 32 "Delete All Ability Nodes".
pub fn delete_ability_nodes(s: &mut Save) -> Result<(), String> {
    delete_nodes(s, is_ability)
}

/// Java 17 "Maximize All Stat Nodes": each stat node becomes the +4 (or HP +300 / MP +40) version.
pub fn maximize_stat_nodes(s: &mut Save) -> Result<(), String> {
    retype(s, |t| stat_nodes(t).map(StatNodes::strongest))
}

/// Java 33 "Minimize All Stat Nodes": each stat node becomes the +1 (or HP +200 / MP +10) version.
pub fn minimize_stat_nodes(s: &mut Save) -> Result<(), String> {
    retype(s, |t| stat_nodes(t).map(StatNodes::weakest))
}

/// Java 19 "Max Sphere Grid" (`FFXSaveEditor.a(int, int, int)`): walking from the first node,
/// overwrite non-ability nodes (types 0..=41, 127, 0x81) with, in order: 333 HP +300, 25 MP +40,
/// 63 each of Strength/Defense/Magic/M. Defense +4, then Agility, Luck and Evasion +4 in counts that
/// depend on the grid (Standard 62/54/13, Expert 43/54/13, Original 62/29/30). Ability nodes are
/// skipped and don't count. Activation bits are left alone.
pub fn max_sphere_grid(s: &mut Save) -> Result<(), String> {
    let (agi, luck, eva) = match Grid::read(s)? {
        Grid::Standard => (62, 54, 13),
        Grid::Expert => (43, 54, 13),
        Grid::Original => (62, 29, 30),
    };
    let plan = [(333, HP), (25, MP), (63, STRENGTH), (63, DEFENSE), (63, MAGIC), (63, MAGIC_DEFENSE), (agi, AGILITY), (luck, LUCK), (eva, EVASION)];
    let mut n = NODES;
    for (count, nodes) in plan {
        let mut end = n + 2 * count;
        while n < end {
            let t = s.u8(n)?;
            if is_non_ability(t) {
                s.set(n, &[nodes.strongest()])?;
            } else {
                end += 2;
            }
            n += 2;
        }
    }
    Ok(())
}

/// Set one character's bit in a node's or link's byte, or everyone's (`ch = None`, which writes 127 / 0).
fn set_bits(s: &mut Save, off: usize, ch: Option<usize>, on: bool) -> Result<(), String> {
    match ch {
        None => s.set(off, &[if on { 127 } else { 0 }]),
        Some(c) => s.set_bit(off, c, on),
    }
}

/// `set_bits` on every matching node.
fn activate(s: &mut Save, ch: Option<usize>, on: bool, matching: impl Fn(u8) -> bool) -> Result<(), String> {
    edit_nodes(s, |s, i, t| if matching(t) { set_bits(s, node_offset(i) + 1, ch, on) } else { Ok(()) })
}

/// "Activate", All Nodes: every stat and ability node, for one character (Java 22,
/// `FFXSaveEditor.a(int)`) or for everyone (`ch = None`, Java 15).
pub fn activate_all(s: &mut Save, ch: Option<usize>) -> Result<(), String> {
    activate(s, ch, true, |t| is_stat(t) || is_ability(t))
}
/// "Deactivate", All Nodes, for one character (Java 23) or for everyone (`ch = None`, Java 16).
/// In reference to Java source, empty nodes are skipped: their bits stay as saved.
pub fn deactivate_all(s: &mut Save, ch: Option<usize>) -> Result<(), String> {
    activate(s, ch, false, |t| t != EMPTY_NODE)
}

/// `FFXSaveEditor.a(ch, range, on)`: (de)activate nodes whose type is in `lo..=hi`, for one
/// character, or for everyone (`ch = None`, which writes 127 / 0). Characters above 6 are ignored.
pub fn set_category(s: &mut Save, ch: Option<usize>, lo: u8, hi: u8, on: bool) -> Result<(), String> {
    if ch.is_some_and(|c| c >= PARTY) {
        return Ok(());
    }
    activate(s, ch, on, |t| in_range(t, lo, hi))
}

/// Java 35 / 36: every link byte to 127 / 0. Java 37 / 38: one character's bit on every link.
pub fn set_all_links(s: &mut Save, ch: Option<usize>, on: bool) -> Result<(), String> {
    for o in LINKS..LINKS + LINK_COUNT {
        set_bits(s, o, ch, on)?;
    }
    Ok(())
}

/// Java ComboActionButtonPanel type 7 ("Scramble", options Stat Nodes / Ability Nodes, which
/// index `aw` directly: 0 = types 2..=38, 1 = types 42..=126). Walks every node slot
/// (8748..=10466 step 2), collects the type bytes whose *signed* value is in `lo..=hi`, then
/// gives each of those slots a type drawn without replacement from that list. The result is a
/// shuffle: the same multiset of types on the same slots. On the grid only type bytes change;
/// activation bytes, links and positions are untouched, so characters end up knowing whatever landed
/// on their activated nodes. `pick(n)` must return an index below `n` (Java
/// uses `Random.nextInt`).
pub fn scramble(s: &mut Save, lo: u8, hi: u8, pick: &mut dyn FnMut(usize) -> usize) -> Result<(), String> {
    let mut pool = Vec::new();
    for i in 0..NODE_SLOTS {
        let t = node_type(s, i)?;
        if in_range(t, lo, hi) {
            pool.push(t);
        }
    }
    edit_nodes(s, |s, i, t| {
        if !in_range(t, lo, hi) {
            return Ok(());
        }
        if pool.is_empty() {
            return Err("scramble ran out of node types".into());
        }
        let k = pick(pool.len()).min(pool.len() - 1);
        write_type(s, i, pool.remove(k))
    })?;
    if !pool.is_empty() {
        // Java: "ERROR: Some nodes were not unloaded!"
        return Err("some nodes were not unloaded".into());
    }
    Ok(())
}

/// Small seeded generator for `scramble` (SplitMix64), so the core crate needs no RNG dependency.
pub struct SplitMix(pub u64);
impl SplitMix {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform index below `n` (`n > 0`).
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next_u64() as u128 * n as u128) >> 64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{early, later, set_activated};
    use crate::{abilities, tables};


    #[test]
    fn bulk_actions_leave_empty_nodes_alone() {
        let mut s = later();
        let empties: Vec<usize> = (0..NODE_SLOTS).filter(|&i| node_type(&s, i).unwrap() == EMPTY_NODE).collect();
        assert!(!empties.is_empty());
        // Give the empty nodes some bits, as a save might have.
        for &i in &empties {
            s.set(node_offset(i) + 1, &[0x55]).unwrap();
        }
        let before: Vec<u8> = empties.iter().map(|&i| s.buf[node_offset(i) + 1]).collect();
        activate_all(&mut s, Some(0)).unwrap();
        deactivate_all(&mut s, Some(1)).unwrap();
        activate_all(&mut s, None).unwrap();
        deactivate_all(&mut s, None).unwrap();
        for (lo, hi) in CATEGORIES.iter().map(|c| (c.1, c.2)) {
            set_category(&mut s, Some(2), lo, hi, true).unwrap();
            set_category(&mut s, None, lo, hi, false).unwrap();
        }
        let after: Vec<u8> = empties.iter().map(|&i| s.buf[node_offset(i) + 1]).collect();
        assert_eq!(before, after);
        // Other nodes were still cleared.
        assert!((0..NODE_SLOTS).filter(|i| !empties.contains(i)).all(|i| s.buf[node_offset(i) + 1] == 0));
    }

    /// The game's lists are what its own new save has, and all that differs in later ones is what a player can do.
    #[test]
    fn the_starting_grid_is_that_of_the_game() {
        assert_eq!(changed_nodes(&early()), Ok(BTreeMap::new()));
        let changed = changed_nodes(&later()).unwrap();
        assert!(!changed.is_empty() && changed.values().all(|&t| t == EMPTY_NODE || is_lock(t)), "{changed:?}");
    }

    /// Only type bytes change, whatever was done to the grid, on each of them. What characters know follows their nodes.
    #[test]
    fn a_reset_changes_only_types() {
        let ops: [fn(&mut Save) -> Result<(), String>; 5] = [
            max_sphere_grid,
            delete_all_nodes,
            |s| delete_lock_nodes(s).and_then(|_| activate_all(s, Some(3))),
            |s| scramble(s, 42, 126, &mut |n| n / 2),
            |s| {
                // Known without a node.
                delete_ability_nodes(s)?;
                (0..PARTY).try_for_each(|ch| abilities::all().iter().try_for_each(|a| abilities::set(s, ch, a, true)))
            },
        ];
        for grid in [Grid::Original, Grid::Standard, Grid::Expert] {
            for op in ops {
                let mut s = early();
                s.set_bit(GRID_FLAGS, 6, grid == Grid::Standard).unwrap();
                s.set_bit(GRID_FLAGS, 7, grid == Grid::Expert).unwrap();
                assert_eq!(Grid::of(&s), grid);
                reset_nodes(&mut s).unwrap();
                op(&mut s).unwrap();
                let before = s.clone();
                reset_nodes(&mut s).unwrap();
                assert_eq!(changed_nodes(&s), Ok(BTreeMap::new()));
                for i in 0..NODE_SLOTS {
                    assert_eq!(s.buf[node_offset(i) + 1], before.buf[node_offset(i) + 1], "{grid:?} node {i}");
                }
                assert!(s.buf[LINKS..LINKS + LINK_COUNT] == before.buf[LINKS..LINKS + LINK_COUNT]);
                assert!(s.buf[POSITIONS..POSITIONS + 2 * PARTY] == before.buf[POSITIONS..POSITIONS + 2 * PARTY]);
                for a in abilities::all() {
                    let home = (0..grid.node_count()).find(|&i| node_type(&s, i) == Ok(a.node));
                    let Some(home) = home else { continue };
                    for ch in (0..PARTY).filter(|&ch| activated(&s, home, ch).unwrap()) {
                        assert_eq!(edit::character_flag(&s, a.flag, ch), Ok(true));
                    }
                }
            }
        }
    }

    #[test]
    fn scramble_shuffles_only_matching_type_bytes() {
        for (lo, hi) in [(2u8, 38u8), (42, 126)] {
            let mut s = later();
            let before = s.buf.clone();
            let mut rng = SplitMix(12345);
            scramble(&mut s, lo, hi, &mut |n| rng.below(n)).unwrap();
            let mut a = Vec::new();
            let mut b = Vec::new();
            let mut moved = 0;
            // What characters know follows their activated nodes (tested in `abilities`), and Lulu's Furies follow that.
            let known = |o: usize| (22090..22090 + 148 * PARTY).contains(&o) && (o - 22090) % 148 < 12 || (15791..=15793).contains(&o);
            for (o, (x, y)) in before.iter().zip(s.buf.iter()).enumerate() {
                if x != y && !known(o) {
                    assert!((NODES..NODES + 2 * NODE_SLOTS).contains(&o) && (o - NODES).is_multiple_of(2), "offset {o} changed");
                    assert!((*x as i8) >= lo as i8 && (*x as i8) <= hi as i8);
                    moved += 1;
                }
            }
            for i in 0..NODE_SLOTS {
                let o = node_offset(i);
                if (before[o] as i8) >= lo as i8 && (before[o] as i8) <= hi as i8 {
                    a.push(before[o]);
                    b.push(s.buf[o]);
                }
            }
            assert!(moved > 0, "a real save has more than one distinct type in range");
            a.sort();
            b.sort();
            assert_eq!(a, b, "same multiset of types");
        }
    }
    #[test]
    fn real_save_is_standard_with_international_nodes() {
        let s = later();
        let e = edition(&s).unwrap();
        assert_eq!(e.grid, Grid::Standard);
        assert_eq!(e.international_nodes, 8);
        assert!(e.warning.is_none());
        assert_eq!(position(&s, 0).unwrap(), 29);
        for i in 0..NODE_SLOTS {
            let t = node_type(&s, i).unwrap();
            assert!(tables::find_id(tables::SPHERE_GRID_NODES, t).is_some(), "node {i} type {t}");
        }
    }

    #[test]
    fn original_flag_with_international_nodes_warns() {
        let mut s = later();
        s.set_bit(GRID_FLAGS, 6, false).unwrap();
        let e = edition(&s).unwrap();
        assert_eq!(e.grid, Grid::Original);
        assert!(e.warning.is_some());
    }

    #[test]
    fn deletes_and_max_follow_java_ranges() {
        let mut s = later();
        delete_lock_nodes(&mut s).unwrap();
        assert!((0..NODE_SLOTS).all(|i| !is_lock(node_type(&s, i).unwrap())));
        let abilities_before: Vec<u8> = (0..NODE_SLOTS).map(|i| node_type(&s, i).unwrap()).filter(|&t| is_ability(t)).collect();
        max_sphere_grid(&mut s).unwrap();
        let abilities_after: Vec<u8> = (0..NODE_SLOTS).map(|i| node_type(&s, i).unwrap()).filter(|&t| is_ability(t)).collect();
        assert_eq!(abilities_before, abilities_after, "ability nodes are never overwritten");
        assert_eq!(node_type(&s, 0).unwrap(), 35);
        let mut s = later();
        maximize_stat_nodes(&mut s).unwrap();
        assert!((0..NODE_SLOTS).map(|i| node_type(&s, i).unwrap()).filter(|&t| is_stat(t)).all(|t| [5, 9, 13, 17, 21, 25, 29, 33, 35, 36].contains(&t)));
    }

    #[test]
    fn activation_edits_one_bit() {
        let mut s = later();
        let before = s.buf.clone();
        set_activated(&mut s, 5, 3, true);
        let changed: Vec<usize> = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).collect();
        assert!(changed.iter().all(|&i| i == node_offset(5) + 1));
    }
}
