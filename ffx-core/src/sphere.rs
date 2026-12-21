//! Sphere grid data, ported from the Java editor's "Sphere Grid" dialog, `ItemDisplayLabel` (type 3),
//! the `FFXSaveEditor` sphere grid helpers and `ActionButtonPanel` actions 11-14, 17, 19, 22, 23,
//! 32, 33 and 35-38.
//!
//! Layout (all verified to read sensibly on the later Steam save):
//! * nodes: 2 bytes each from 8748. Byte 0 is the node type (`tables::SPHERE_GRID_NODES`), byte 1
//!   has one activation bit per party member (bit 0 Tidus .. bit 6 Rikku; 127 = all seven).
//!   The Java editor always walks 8748..=10466, i.e. 860 slots, whatever the grid.
//! * the grid in use: byte 15693, bit 6 = Standard, bit 7 = Expert, neither = Original.
//! * links: 881 bytes from 11308 with the same per-character bits (Java "Activate All Links").
//! * where each party member stands: 7 little-endian u16 node numbers from 12588.
//!
//! The save holds no geometry: nodes are a numbered list. Drawing them on a map needs a separate
//! position table per grid.

use crate::save::Save;

pub const NODES: usize = 8748;
pub const NODE_SLOTS: usize = 860;
pub const LINKS: usize = 11308;
pub const LINK_COUNT: usize = 12188 - 11308 + 1;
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

    /// Node count the Java editor lists for this grid.
    pub fn node_count(self) -> usize {
        match self {
            Grid::Standard => 860,
            Grid::Expert => 814,
            Grid::Original => 828,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Grid::Original => "Original",
            Grid::Standard => "Standard",
            Grid::Expert => "Expert",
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
    s.set(node_offset(i), &[t])
}

pub fn activated(s: &Save, i: usize, ch: usize) -> Result<bool, String> {
    s.bit(node_offset(i) + 1, ch)
}

pub fn set_activated(s: &mut Save, i: usize, ch: usize, on: bool) -> Result<(), String> {
    check_node(i)?;
    if ch >= PARTY {
        return Err("only the seven party members have sphere grid bits".into());
    }
    s.set_bit(node_offset(i) + 1, ch, on)
}

fn check_node(i: usize) -> Result<(), String> {
    if i >= NODE_SLOTS {
        return Err(format!("node {i} is out of range"));
    }
    Ok(())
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
pub const INTERNATIONAL_ONLY: [u8; 8] = [119, 120, 121, 122, 123, 124, 125, 126];

/// Node type of an empty node ("Empty" in the Java node list).
pub const EMPTY_NODE: u8 = 1;

/// Java treats the type byte as signed; these predicates copy its tests exactly.
fn signed(t: u8) -> i8 {
    t as i8
}
/// Stat nodes (`> 1 && < 39`): Strength..Accuracy, HP, MP.
pub fn is_stat(t: u8) -> bool {
    (2..39).contains(&signed(t))
}
/// Ability nodes (`> 41 && < 127`).
pub fn is_ability(t: u8) -> bool {
    (42..127).contains(&signed(t))
}
/// Lock nodes (39, 40, 0, 41, and the extra level-3 codes 127 and 0x81).
pub fn is_lock(t: u8) -> bool {
    matches!(t, 39 | 40 | 0 | 41 | 127 | 0x81)
}

/// Java's filter categories (`FFXSaveEditor.aw`), in the order of the "Activate / Deactivate" list
/// after "All Nodes". Each is an inclusive range of node types.
pub const CATEGORIES: [(&str, u8, u8); 12] = [
    ("Stat Nodes", 2, 38),
    ("Ability Nodes", 42, 126),
    ("HP Nodes", 34, 35),
    ("MP Nodes", 36, 38),
    ("Strength Nodes", 2, 5),
    ("Defense Nodes", 6, 9),
    ("Magic Nodes", 10, 13),
    ("M. Defense Nodes", 14, 17),
    ("Agility Nodes", 18, 21),
    ("Luck Nodes", 22, 25),
    ("Evasion Nodes", 26, 29),
    ("Accuracy Nodes", 30, 33),
];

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
        Grid::Original => "Original sphere grid: the first PS2 release (NA/JP). HD Remaster saves never use it.".to_string(),
        g => format!("{} sphere grid: International release or HD Remaster.", g.name()),
    };
    let warning = match (grid.is_international(), international_nodes) {
        (false, n) if n > 0 => Some(format!(
            "The grid flag says Original, but {n} node(s) use International-only abilities. The flag at 15693 may be wrong."
        )),
        (true, 0) => Some(format!(
            "The grid flag says {}, but none of the International-only ability nodes are present. The nodes may have been edited.",
            grid.name()
        )),
        _ => None,
    };
    Ok(Edition { grid, international_nodes, summary, warning })
}

// ------------------------------------------------------------------ actions

fn each_node(s: &mut Save, mut f: impl FnMut(u8) -> Option<(u8, Option<u8>)>) -> Result<(), String> {
    for i in 0..NODE_SLOTS {
        let o = node_offset(i);
        let t = s.u8(o)?;
        if let Some((nt, act)) = f(t) {
            s.set(o, &[nt])?;
            if let Some(a) = act {
                s.set(o + 1, &[a])?;
            }
        }
    }
    Ok(())
}

/// Java 11 "Delete All Nodes": every node that isn't 0xFF becomes Empty (1) with no activation.
pub fn delete_all_nodes(s: &mut Save) -> Result<(), String> {
    each_node(s, |t| (t != 0xFF).then_some((1, Some(0))))
}
/// Java 12 "Delete All Non-Ability Nodes": types 0..=41, 127 and 0x81.
pub fn delete_non_ability_nodes(s: &mut Save) -> Result<(), String> {
    each_node(s, |t| ((0..42).contains(&signed(t)) || t == 0x81 || t == 127).then_some((1, Some(0))))
}
/// Java 13 "Delete All Lock Nodes".
pub fn delete_lock_nodes(s: &mut Save) -> Result<(), String> {
    each_node(s, |t| matches!(t, 39 | 40 | 0 | 41 | 0x81 | 127).then_some((1, Some(0))))
}
/// Java 14 "Delete All Stat Nodes" (`> 1 && < 39`).
pub fn delete_stat_nodes(s: &mut Save) -> Result<(), String> {
    each_node(s, |t| is_stat(t).then_some((1, Some(0))))
}
/// Java 32 "Delete All Ability Nodes" (`> 41 && != 127`, signed).
pub fn delete_ability_nodes(s: &mut Save) -> Result<(), String> {
    each_node(s, |t| (signed(t) > 41 && t != 127).then_some((1, Some(0))))
}

/// Java 17 "Maximize All Stat Nodes": each stat node becomes the +4 (or HP +300 / MP +40) version.
pub fn maximize_stat_nodes(s: &mut Save) -> Result<(), String> {
    each_node(s, |t| {
        let n = signed(t);
        if n < 2 {
            return None;
        }
        let v = match n {
            ..=5 => 5,
            ..=9 => 9,
            ..=13 => 13,
            ..=17 => 17,
            ..=21 => 21,
            ..=25 => 25,
            ..=29 => 29,
            ..=33 => 33,
            ..=35 => 35,
            ..=38 => 36,
            _ => return None,
        };
        Some((v, None))
    })
}

/// Java 33 "Minimize All Stat Nodes": each stat node becomes the +1 (or HP +200 / MP +10) version.
pub fn minimize_stat_nodes(s: &mut Save) -> Result<(), String> {
    each_node(s, |t| {
        let n = signed(t);
        if n < 2 {
            return None;
        }
        let v = match n {
            ..=5 => 2,
            ..=9 => 6,
            ..=13 => 10,
            ..=17 => 14,
            ..=21 => 18,
            ..=25 => 22,
            ..=29 => 26,
            ..=33 => 30,
            ..=35 => 34,
            ..=38 => 38,
            _ => return None,
        };
        Some((v, None))
    })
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
    let plan: [(usize, u8); 9] = [(333, 35), (25, 36), (63, 5), (63, 9), (63, 13), (63, 17), (agi, 21), (luck, 25), (eva, 29)];
    let mut n = NODES;
    for (count, ty) in plan {
        let mut end = n + 2 * count;
        while n < end {
            let t = s.u8(n)?;
            if (0..42).contains(&signed(t)) || t == 0x81 || t == 127 {
                s.set(n, &[ty])?;
            } else {
                end += 2;
            }
            n += 2;
        }
    }
    Ok(())
}

/// Java 22 (one character, "Activate", All Nodes): set the character's bit on every stat and
/// ability node (`FFXSaveEditor.a(int)`).
pub fn activate_all(s: &mut Save, ch: usize) -> Result<(), String> {
    for i in 0..NODE_SLOTS {
        let t = node_type(s, i)?;
        if is_stat(t) || is_ability(t) {
            set_activated(s, i, ch, true)?;
        }
    }
    Ok(())
}
/// Java 23 (one character, "Deactivate", All Nodes): clear the character's bit on every node.
/// In reference to Java source, empty nodes are skipped: their bits stay as saved.
pub fn deactivate_all(s: &mut Save, ch: usize) -> Result<(), String> {
    for i in 0..NODE_SLOTS {
        if node_type(s, i)? != EMPTY_NODE {
            set_activated(s, i, ch, false)?;
        }
    }
    Ok(())
}
/// Java 15 (all characters, "Activate", All Nodes): activation byte 127 on every stat and ability node.
pub fn activate_all_everyone(s: &mut Save) -> Result<(), String> {
    for i in 0..NODE_SLOTS {
        let t = node_type(s, i)?;
        if is_stat(t) || is_ability(t) {
            s.set(node_offset(i) + 1, &[127])?;
        }
    }
    Ok(())
}
/// Java 16 (all characters, "Deactivate", All Nodes): activation byte 0 everywhere.
/// In reference to Java source, empty nodes are skipped: their bytes stay as saved.
pub fn deactivate_all_everyone(s: &mut Save) -> Result<(), String> {
    for i in 0..NODE_SLOTS {
        if node_type(s, i)? != EMPTY_NODE {
            s.set(node_offset(i) + 1, &[0])?;
        }
    }
    Ok(())
}

/// `FFXSaveEditor.a(ch, range, on)`: (de)activate nodes whose type is in `lo..=hi`, for one
/// character, or for everyone (`ch = None`, which writes 127 / 0). Characters above 6 are ignored.
pub fn set_category(s: &mut Save, ch: Option<usize>, lo: u8, hi: u8, on: bool) -> Result<(), String> {
    if ch.is_some_and(|c| c > 6) {
        return Ok(());
    }
    for i in 0..NODE_SLOTS {
        let t = signed(node_type(s, i)?);
        if t >= lo as i8 && t <= hi as i8 {
            match ch {
                None => s.set(node_offset(i) + 1, &[if on { 127 } else { 0 }])?,
                Some(c) => set_activated(s, i, c, on)?,
            }
        }
    }
    Ok(())
}

/// Java 35 / 36: every link byte to 127 / 0. Java 37 / 38: one character's bit on every link.
pub fn set_all_links(s: &mut Save, ch: Option<usize>, on: bool) -> Result<(), String> {
    for o in LINKS..LINKS + LINK_COUNT {
        match ch {
            None => s.set(o, &[if on { 127 } else { 0 }])?,
            Some(c) => s.set_bit(o, c, on)?,
        }
    }
    Ok(())
}

/// Java ComboActionButtonPanel type 7 ("Scramble", options Stat Nodes / Ability Nodes, which
/// index `aw` directly: 0 = types 2..=38, 1 = types 42..=126). Walks every node slot
/// (8748..=10466 step 2), collects the type bytes whose *signed* value is in `lo..=hi`, then
/// gives each of those slots a type drawn without replacement from that list. The result is a
/// shuffle: the same multiset of types on the same slots. Only type bytes change; activation
/// bytes, links and positions are untouched. `pick(n)` must return an index below `n` (Java
/// uses `Random.nextInt`).
pub fn scramble(s: &mut Save, lo: u8, hi: u8, pick: &mut dyn FnMut(usize) -> usize) -> Result<(), String> {
    let in_range = |t: u8| signed(t) >= lo as i8 && signed(t) <= hi as i8;
    let mut pool = Vec::new();
    for i in 0..NODE_SLOTS {
        let t = node_type(s, i)?;
        if in_range(t) {
            pool.push(t);
        }
    }
    for i in 0..NODE_SLOTS {
        if in_range(node_type(s, i)?) {
            if pool.is_empty() {
                return Err("scramble ran out of node types".into());
            }
            let k = pick(pool.len()).min(pool.len() - 1);
            let t = pool.remove(k);
            set_node_type(s, i, t)?;
        }
    }
    if !pool.is_empty() {
        // Java: "ERROR: Some nodes were not unloaded!"
        return Err("some nodes were not unloaded".into());
    }
    Ok(())
}

/// Small seeded generator for `scramble` (SplitMix64), so the core crate needs no RNG dependency.
pub struct SplitMix(pub u64);
impl SplitMix {
    pub fn next_u64(&mut self) -> u64 {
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
    use crate::tables;

    fn later() -> Save {
        Save::from_bytes(&include_bytes!("../tests/fixtures/ffx_012")[..25848]).unwrap()
    }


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
        activate_all(&mut s, 0).unwrap();
        deactivate_all(&mut s, 1).unwrap();
        activate_all_everyone(&mut s).unwrap();
        deactivate_all_everyone(&mut s).unwrap();
        for (lo, hi) in CATEGORIES.iter().map(|c| (c.1, c.2)) {
            set_category(&mut s, Some(2), lo, hi, true).unwrap();
            set_category(&mut s, None, lo, hi, false).unwrap();
        }
        let after: Vec<u8> = empties.iter().map(|&i| s.buf[node_offset(i) + 1]).collect();
        assert_eq!(before, after);
        // Other nodes were still cleared.
        assert!((0..NODE_SLOTS).filter(|i| !empties.contains(i)).all(|i| s.buf[node_offset(i) + 1] == 0));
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
            for (o, (x, y)) in before.iter().zip(s.buf.iter()).enumerate() {
                if x != y {
                    assert!(o >= NODES && o < NODES + 2 * NODE_SLOTS && (o - NODES) % 2 == 0, "offset {o} changed");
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
        set_activated(&mut s, 5, 3, true).unwrap();
        let changed: Vec<usize> = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).collect();
        assert!(changed.iter().all(|&i| i == node_offset(5) + 1));
        assert!(set_activated(&mut s, 5, 7, true).is_err());
    }
}
