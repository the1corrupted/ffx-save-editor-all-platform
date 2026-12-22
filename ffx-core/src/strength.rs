//! How strong the party is at a chapter, and the resources to catch up.
//!
//! The game has no character level. What the player earns is sphere levels, and what they become is
//! activated sphere grid nodes, one level each unless the path doubles back. So a character's
//! strength is counted as activated nodes plus unspent sphere levels. That works across the three
//! grids, and it isn't thrown off by HP bonuses from armor or by the "spent levels" byte, which
//! starts above 0, stops at 101 and isn't changed when nodes are edited.

use crate::edit::{self, InventorySlot};
use crate::fields::CHAR_BLOCK_STRIDE;
use crate::save::Save;
use crate::sphere::{self, NODE_SLOTS, PARTY};
use crate::tables;

const SPHERE_LEVEL: usize = 22087;
const MAX_LEVELS: u32 = 99;

/// The spheres that activate nodes, and those that open locks.
const NODE_SPHERES: [&str; 5] = ["Power Sphere", "Mana Sphere", "Speed Sphere", "Ability Sphere", "Fortune Sphere"];
const KEY_SPHERES: [&str; 4] = ["Lv. 1 Key Sphere", "Lv. 2 Key Sphere", "Lv. 3 Key Sphere", "Lv. 4 Key Sphere"];

/// Index into `NODE_SPHERES` of the sphere a node needs, or `None` for empty nodes and locks.
fn sphere_for(node_type: u8) -> Option<usize> {
    match node_type {
        2..=9 | 34 | 35 => Some(0),    // Strength, Defense, HP
        10..=17 | 36..=38 => Some(1),  // Magic, Magic Defense, MP
        18..=21 | 26..=33 => Some(2),  // Agility, Evasion, Accuracy
        22..=25 => Some(4),            // Luck
        t if sphere::is_ability(t) => Some(3),
        _ => None,
    }
}

/// One character's progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strength {
    /// Activated nodes, by the sphere they take (see `NODE_SPHERES`).
    by_sphere: [u32; 5],
    /// Sphere levels not spent yet.
    pub levels: u32,
}

impl Strength {
    pub fn nodes(&self) -> u32 {
        self.by_sphere.iter().sum()
    }

    pub fn total(&self) -> u32 {
        self.nodes() + self.levels
    }
}

/// The seven party members' progress.
pub fn party(save: &Save) -> [Strength; PARTY] {
    let mut out = [Strength::default(); PARTY];
    for (c, s) in out.iter_mut().enumerate() {
        s.levels = save.buf[SPHERE_LEVEL + CHAR_BLOCK_STRIDE * c] as u32;
    }
    for n in 0..NODE_SLOTS {
        let o = sphere::node_offset(n);
        if let Some(k) = sphere_for(save.buf[o]) {
            for (c, s) in out.iter_mut().enumerate() {
                s.by_sphere[k] += (save.buf[o + 1] >> c & 1) as u32;
            }
        }
    }
    out
}

/// What it takes to bring one save's party up to another's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatchUp {
    /// Sphere levels to add, per party member.
    pub levels: [u32; PARTY],
    /// Spheres to add: name, how many.
    pub spheres: Vec<(&'static str, u8)>,
    /// The nodes to fill take more spheres of some kind than the 99 the game can hold.
    pub over_limit: bool,
}

impl CatchUp {
    pub fn is_empty(&self) -> bool {
        self.levels.iter().all(|&l| l == 0)
    }

    /// What `mine` lacks to reach the party of `target`. Only what is missing is counted, and
    /// nothing at all if no one is behind.
    pub fn between(mine: &Save, target: &Save) -> CatchUp {
        let (have, want) = (party(mine), party(target));
        let mut out = CatchUp::default();
        let mut needed = [0u32; 5];
        for c in 0..PARTY {
            let (h, w) = (have[c], want[c]);
            out.levels[c] = w.total().saturating_sub(h.total()).min(MAX_LEVELS.saturating_sub(h.levels));
            // Every node still to fill takes a sphere. The kinds are split like the target's nodes.
            let missing = w.total().saturating_sub(h.nodes());
            for (n, k) in needed.iter_mut().zip(w.by_sphere) {
                *n += (missing * k).div_ceil(w.nodes().max(1));
            }
        }
        if out.is_empty() {
            return out;
        }
        out.over_limit = needed.iter().any(|&n| n > edit::MAX_QUANTITY as u32);
        let keys = KEY_SPHERES.map(|k| (k, held(target, k) as u32));
        for (name, n) in NODE_SPHERES.into_iter().zip(needed).chain(keys) {
            let add = (n.min(edit::MAX_QUANTITY as u32) as u8).saturating_sub(held(mine, name));
            if add > 0 {
                out.spheres.push((name, add));
            }
        }
        out
    }

    /// Add the levels and spheres. On failure (a full inventory) the save is left as it was.
    pub fn give(&self, save: &mut Save) -> Result<(), String> {
        let mut s = save.clone();
        for (c, &l) in self.levels.iter().enumerate() {
            let o = SPHERE_LEVEL + CHAR_BLOCK_STRIDE * c;
            s.buf[o] = (s.buf[o] as u32 + l).min(255) as u8;
        }
        for &(name, n) in &self.spheres {
            let item = tables::ITEMS.iter().find(|e| e.name == name).ok_or_else(|| format!("unknown item {name}"))?;
            edit::add_item(&mut s, item, n)?;
        }
        *save = s;
        Ok(())
    }
}

fn held(save: &Save, name: &str) -> u8 {
    let slots = edit::inventory(save).unwrap_or_default();
    let is_it = |s: &&InventorySlot| s.entry().is_some_and(|e| e.name == name);
    slots.iter().find(is_it).map_or(0, |s| s.quantity)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn early() -> Save {
        Save::from_bytes(&include_bytes!("../tests/fixtures/ffx_000.work")[..25848]).unwrap()
    }
    fn later() -> Save {
        Save::from_bytes(&include_bytes!("../tests/fixtures/ffx_012")[..25848]).unwrap()
    }

    #[test]
    fn every_sphere_exists_and_every_stat_node_takes_one() {
        for n in NODE_SPHERES.iter().chain(&KEY_SPHERES) {
            assert!(tables::ITEMS.iter().any(|e| e.name == *n), "{n}");
        }
        for t in 0..=255u8 {
            assert_eq!(sphere_for(t).is_some(), sphere::is_stat(t) || sphere::is_ability(t), "{t}");
        }
    }

    #[test]
    fn reads_real_saves() {
        assert_eq!(party(&early()).map(|s| (s.nodes(), s.levels)), [(0, 5), (2, 3), (1, 0), (1, 1), (1, 3), (4, 3), (2, 0)]);
        assert_eq!(party(&later())[0].total(), 33);
    }

    #[test]
    fn catching_up_closes_the_gap_once() {
        let (mut s, target) = (early(), later());
        let c = CatchUp::between(&s, &target);
        assert_eq!(c.levels[0], 28, "33 minus the 5 already there");
        assert_eq!(c.levels[2], 0, "Auron is the same in both");
        c.give(&mut s).unwrap();
        for (a, b) in party(&s).iter().zip(party(&target)) {
            assert!(a.total() >= b.total());
        }
        let spheres: u32 = NODE_SPHERES.iter().map(|n| held(&s, n) as u32).sum();
        let nodes: u32 = party(&target).iter().zip(party(&early())).map(|(t, h)| t.total().saturating_sub(h.nodes())).sum();
        assert!(spheres >= nodes.min(99), "{spheres} for {nodes}");
        assert!(CatchUp::between(&s, &target).is_empty());
        // A stronger party gets nothing.
        assert_eq!(CatchUp::between(&target, &early()), CatchUp::default());
    }

    #[test]
    fn a_full_inventory_changes_nothing() {
        let mut s = early();
        let potion = tables::ITEMS.iter().find(|e| e.name == "Potion").unwrap();
        for i in 0..edit::INVENTORY_SLOTS {
            edit::set_slot_item(&mut s, i, potion).unwrap();
        }
        let before = s.buf.clone();
        assert!(CatchUp::between(&s, &later()).give(&mut s).is_err());
        assert!(s.buf == before);
    }
}
