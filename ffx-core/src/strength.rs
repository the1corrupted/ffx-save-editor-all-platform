//! How strong the party is at a chapter, and the resources to catch up.
//!
//! The game has no character level. What the player earns is sphere levels, and what they become is
//! activated sphere grid nodes, one level each unless the path doubles back. So a character's
//! strength is counted as activated nodes plus unspent sphere levels. That works across the three
//! grids, and it isn't thrown off by HP bonuses from armor or by the "spent levels" byte, which
//! starts above 0, stops at 101 and isn't changed when nodes are edited.

use crate::edit;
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
    /// Spheres to add. All of them fit in the inventory.
    pub spheres: Vec<Spheres>,
    /// Spheres that would help but have no room: name, how many.
    pub no_room: Vec<(&'static str, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spheres {
    pub name: &'static str,
    pub add: u32,
    /// Inventory lines they will take in all, 99 to a line.
    pub lines: usize,
}

impl CatchUp {
    pub fn is_empty(&self) -> bool {
        self.levels.iter().all(|&l| l == 0)
    }

    /// Some kind of sphere ends up on more than one line (see `give`).
    pub fn has_extra_lines(&self) -> bool {
        self.spheres.iter().any(|s| s.lines > 1)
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
        let keys = KEY_SPHERES.map(|k| (k, total(&lines(target, k))));
        // Name, how many are missing, how many are held, lines in use.
        let wanted: Vec<(&str, u32, u32, usize)> = NODE_SPHERES
            .into_iter()
            .zip(needed)
            .chain(keys)
            .filter_map(|(name, n)| {
                let l = lines(mine, name);
                let held = total(&l);
                (n > held).then(|| (name, n - held, held, l.len()))
            })
            .collect();
        let mut free = free_slots(mine).len();
        // If slots are short, every kind gets its first line before any gets another.
        let first: Vec<usize> = wanted
            .iter()
            .map(|w| {
                let new = (w.3 == 0 && free > 0) as usize;
                free -= new;
                w.3 + new
            })
            .collect();
        for ((name, missing, held, _), first) in wanted.into_iter().zip(first) {
            let extra = if first == 0 { 0 } else { ((held + missing).div_ceil(LINE) as usize).saturating_sub(first).min(free) };
            free -= extra;
            let lines = first + extra;
            let add = missing.min((lines as u32 * LINE).saturating_sub(held));
            if add > 0 {
                out.spheres.push(Spheres { name, add, lines });
            }
            if missing > add {
                out.no_room.push((name, missing - add));
            }
        }
        out
    }

    /// Add the levels and spheres. If the spheres don't fit after all, the save is left as it was.
    ///
    /// The game has no notion of two lines of one item, but copes with most of it. According to
    /// ffx-rust's port of the game code, it counts, uses and adds to the first line that isn't
    /// empty, and moves on to the next once that is used up. But sorting the inventory merges
    /// them into one line with the *last* line's amount. So the full lines go last and the
    /// remainder first: the first line has room for more, and a sort keeps 99.
    pub fn give(&self, save: &mut Save) -> Result<(), String> {
        let mut s = save.clone();
        for (c, &l) in self.levels.iter().enumerate() {
            let o = SPHERE_LEVEL + CHAR_BLOCK_STRIDE * c;
            s.buf[o] = (s.buf[o] as u32 + l).min(MAX_LEVELS.max(s.buf[o] as u32)) as u8;
        }
        for x in &self.spheres {
            let item = tables::ITEMS.iter().find(|e| e.name == x.name).ok_or_else(|| format!("unknown item {}", x.name))?;
            let held = lines(&s, x.name);
            let mut left = total(&held) + x.add;
            let mut slots: Vec<usize> = held.iter().map(|l| l.0).collect();
            let more = (left.div_ceil(LINE) as usize).saturating_sub(slots.len());
            slots.extend(free_slots(&s).into_iter().take(more));
            if slots.len() as u32 * LINE < left {
                return Err(format!("the inventory has no room for {} {}", x.add, x.name));
            }
            slots.sort_unstable();
            for (i, &slot) in slots.iter().enumerate().rev() {
                // Leave at least 1 for each line before this one.
                let n = left.saturating_sub(i as u32).min(LINE);
                edit::set_slot_item(&mut s, slot, item)?;
                edit::set_slot_quantity(&mut s, slot, n as u8)?;
                left -= n;
            }
        }
        *save = s;
        Ok(())
    }
}

/// The most of an item one inventory line holds.
const LINE: u32 = edit::MAX_QUANTITY as u32;

/// The inventory lines holding an item: slot, quantity.
fn lines(save: &Save, name: &str) -> Vec<(usize, u8)> {
    let slots = edit::inventory(save).unwrap_or_default();
    slots.iter().enumerate().filter(|(_, s)| s.entry().is_some_and(|e| e.name == name)).map(|(i, s)| (i, s.quantity)).collect()
}

fn total(lines: &[(usize, u8)]) -> u32 {
    lines.iter().map(|l| l.1 as u32).sum()
}

fn free_slots(save: &Save) -> Vec<usize> {
    let slots = edit::inventory(save).unwrap_or_default();
    slots.iter().enumerate().filter(|(_, s)| s.is_empty()).map(|(i, _)| i).collect()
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

    fn held(save: &Save, name: &str) -> u32 {
        total(&lines(save, name))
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
        let spheres: u32 = NODE_SPHERES.iter().map(|n| held(&s, n)).sum();
        let nodes: u32 = party(&target).iter().zip(party(&early())).map(|(t, h)| t.total().saturating_sub(h.nodes())).sum();
        assert!(spheres >= nodes, "{spheres} for {nodes}");
        assert!(CatchUp::between(&s, &target).is_empty());
        // A stronger party gets nothing.
        assert_eq!(CatchUp::between(&target, &early()), CatchUp::default());
    }

    #[test]
    fn only_spheres_with_room_are_offered() {
        let item = |n: &str| tables::ITEMS.iter().find(|e| e.name == n).unwrap();
        let all = CatchUp::between(&early(), &later());
        assert!(all.no_room.is_empty());
        // Every slot holds something else, except a stack of Mana Spheres.
        let mut s = early();
        for i in 0..edit::INVENTORY_SLOTS {
            edit::set_slot_item(&mut s, i, item("Potion")).unwrap();
            edit::set_slot_quantity(&mut s, i, 1).unwrap();
        }
        edit::set_slot_item(&mut s, 50, item("Mana Sphere")).unwrap();
        let c = CatchUp::between(&s, &later());
        assert_eq!(c.levels, all.levels, "levels don't take inventory room");
        assert_eq!(c.spheres.iter().map(|x| x.name).collect::<Vec<_>>(), ["Mana Sphere"]);
        assert!(c.no_room.iter().any(|x| x.0 == "Power Sphere"));
        let codes = |s: &Save| s.buf[edit::ITEM_CODES_OFFSET..][..2 * edit::INVENTORY_SLOTS].to_vec();
        let before = codes(&s);
        c.give(&mut s).unwrap();
        assert!(codes(&s) == before, "no item is replaced");
        // One free slot takes one more kind.
        edit::set_slot_item(&mut s, 7, tables::find_memory(tables::ITEMS, &edit::EMPTY_SLOT).unwrap()).unwrap();
        s.buf[SPHERE_LEVEL] = 0;
        let c = CatchUp::between(&s, &later());
        assert!(c.spheres.iter().any(|x| x.name == "Power Sphere"));
        assert!(c.no_room.iter().all(|x| x.0 != "Power Sphere"));
        c.give(&mut s).unwrap();
        assert_eq!(edit::inventory_slot(&s, 7).unwrap().name(), "Power Sphere");
    }

    /// `later` with every node lit for everyone, so that more than 99 of a kind are needed.
    fn finished() -> Save {
        let mut s = later();
        for n in 0..300 {
            s.buf[sphere::node_offset(n) + 1] = 127;
        }
        s
    }

    #[test]
    fn more_than_99_goes_on_more_lines_with_the_full_ones_last() {
        let mut s = early();
        let c = CatchUp::between(&s, &finished());
        assert!(c.has_extra_lines() && c.no_room.is_empty());
        let power = c.spheres.iter().find(|x| x.name == "Power Sphere").unwrap().clone();
        let before = held(&s, "Power Sphere");
        c.give(&mut s).unwrap();
        let l = lines(&s, "Power Sphere");
        assert_eq!((l.len(), total(&l)), (power.lines, before + power.add));
        assert!(l.iter().all(|x| x.1 > 0));
        assert!(l[1..].iter().all(|x| x.1 == 99), "{l:?}");
        // Asking again finds the spheres on every line.
        let mut again = CatchUp::between(&s, &finished());
        again.spheres.retain(|x| x.name == "Power Sphere");
        assert!(again.spheres.is_empty());
    }

    #[test]
    fn having_more_than_needed_of_one_kind_is_fine() {
        let (mut s, item) = (early(), |n: &str| tables::ITEMS.iter().find(|e| e.name == n).unwrap());
        edit::add_item(&mut s, item("Power Sphere"), 99).unwrap();
        let mut target = later();
        target.buf[SPHERE_LEVEL] = 0;
        let c = CatchUp::between(&s, &target);
        assert!(!c.is_empty() && c.spheres.iter().all(|x| x.name != "Power Sphere"));
    }

    #[test]
    fn extra_lines_need_free_slots_too() {
        let item = |n: &str| tables::ITEMS.iter().find(|e| e.name == n).unwrap();
        let mut s = early();
        // Room for one more line than the kinds of spheres that aren't there yet.
        let all = CatchUp::between(&s, &finished());
        let new = all.spheres.iter().filter(|x| held(&s, x.name) == 0).count();
        for &i in &free_slots(&s)[new + 1..] {
            edit::set_slot_item(&mut s, i, item("Potion")).unwrap();
            edit::set_slot_quantity(&mut s, i, 1).unwrap();
        }
        let c = CatchUp::between(&s, &finished());
        assert_eq!(c.spheres.len(), all.spheres.len(), "each kind has a line");
        assert!(!c.no_room.is_empty());
        c.give(&mut s).unwrap();
        assert!(free_slots(&s).is_empty());
        for x in &c.spheres {
            assert_eq!(lines(&s, x.name).len(), x.lines);
        }
    }
}
