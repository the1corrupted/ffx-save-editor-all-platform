//! Whether a character's stat, once the game adds the activated sphere grid nodes, goes past the
//! cap the game shows. The save keeps the stats without the nodes (verified: in the later test
//! save, Tidus has Base HP 520 plus two HP +200 nodes, and Current HP 920; Base MP 12 plus two
//! MP +40 and two MP +20, and Current MP 132; Yuna, Kimahri and Wakka match with their HP +5%
//! armor on top). This is for a caution only; nothing is changed.
//!
//! Added in the port; the Java editor had no such check.

use crate::edit::{self, Stat};
use crate::equipment::{self as eq, Record};
use crate::save::Save;
use crate::sphere;

/// Strength..Accuracy cap.
pub const STAT_CAP: u32 = 255;
pub const HP_CAP: u32 = 9999;
pub const HP_CAP_BREAK: u32 = 99999;
pub const MP_CAP: u32 = 999;
pub const MP_CAP_BREAK: u32 = 9999;
/// Break HP Limit / Break MP Limit, stored low byte first.
const BREAK_HP: [u8; 2] = [23, 0x80];
const BREAK_MP: [u8; 2] = [24, 0x80];

/// Which stat a sphere node type raises, and by how much. Stat names match `edit::CHARACTER_STATS`.
pub fn node_bonus(t: u8) -> Option<(&'static str, u32)> {
    const EIGHT: [&str; 8] = ["Strength", "Defense", "Magic", "Magic Defense", "Agility", "Luck", "Evasion", "Accuracy"];
    match t {
        2..=33 => Some((EIGHT[(t as usize - 2) / 4], (t as u32 - 2) % 4 + 1)),
        34 => Some(("Base HP", 200)),
        35 => Some(("Base HP", 300)),
        36 => Some(("Base MP", 40)),
        37 => Some(("Base MP", 20)),
        38 => Some(("Base MP", 10)),
        _ => None,
    }
}

/// Total of the nodes character `ch` (0..7) has activated for this stat.
pub fn sphere_bonus(save: &Save, ch: usize, label: &str) -> u32 {
    if ch >= sphere::PARTY {
        return 0;
    }
    (0..sphere::NODE_SLOTS)
        .filter_map(|i| {
            let (stat, v) = node_bonus(sphere::node_type(save, i).ok()?)?;
            (stat == label && sphere::activated(save, i, ch).ok()?).then_some(v)
        })
        .sum()
}

/// Whether armor equipped on `ch` carries this ability.
fn armor_has(save: &Save, ch: usize, code: [u8; 2]) -> bool {
    (0..eq::RECORDS).filter_map(|r| Record::read(save, r).ok()).any(|r| {
        r.occupied() && r.is_armor() && r.equipped_on() as usize == ch && (0..eq::AUTO_ABILITY_SLOTS).any(|i| r.auto_ability_code(i) == code)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overflow {
    pub base: u32,
    pub bonus: u32,
    pub cap: u32,
    /// Why the cap is what it is, e.g. "no Break HP Limit equipped".
    pub why: &'static str,
}

impl Overflow {
    pub fn total(&self) -> u32 {
        self.base + self.bonus
    }
}

/// `Some` when base plus activated nodes is above the cap for this stat.
pub fn overflow(save: &Save, ch: usize, stat: &Stat) -> Option<Overflow> {
    let (cap, why) = match stat.label {
        "Base HP" if armor_has(save, ch, BREAK_HP) => (HP_CAP_BREAK, "Break HP Limit is equipped"),
        "Base HP" => (HP_CAP, "no Break HP Limit armor is equipped"),
        "Base MP" if armor_has(save, ch, BREAK_MP) => (MP_CAP_BREAK, "Break MP Limit is equipped"),
        "Base MP" => (MP_CAP, "no Break MP Limit armor is equipped"),
        "Strength" | "Defense" | "Magic" | "Magic Defense" | "Agility" | "Luck" | "Evasion" | "Accuracy" => {
            (STAT_CAP, "the game's limit for this stat")
        }
        _ => return None,
    };
    let base = edit::read_stat(save, stat, ch).ok()?;
    let bonus = sphere_bonus(save, ch, stat.label);
    (base + bonus > cap).then_some(Overflow { base, bonus, cap, why })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::CHARACTER_STATS;

    fn later() -> Save {
        Save::from_bytes(&include_bytes!("../tests/fixtures/ffx_012")[..25848]).unwrap()
    }
    fn stat(n: &str) -> &'static Stat {
        CHARACTER_STATS.iter().find(|s| s.label == n).unwrap()
    }

    #[test]
    fn node_types_map_to_the_java_names() {
        for e in crate::tables::SPHERE_GRID_NODES {
            if let Some((s, v)) = node_bonus(e.id()) {
                let want = format!("{} +{v}", s.trim_start_matches("Base "));
                assert_eq!(e.name, want);
            }
        }
    }

    #[test]
    fn base_plus_nodes_matches_the_stored_current_values() {
        let s = later();
        // Tidus is at full HP and MP in this save.
        let full = |label: &str, ch| edit::read_stat(&s, stat(label), ch).unwrap() + sphere_bonus(&s, ch, label);
        assert_eq!(full("Base HP", 0), edit::read_stat(&s, stat("Current HP"), 0).unwrap());
        assert_eq!(full("Base MP", 0), edit::read_stat(&s, stat("Current MP"), 0).unwrap());
        // Yuna, Kimahri and Wakka are at full HP with HP +5% armor on top.
        for ch in [1, 3, 4] {
            assert_eq!(full("Base HP", ch) * 105 / 100, edit::read_stat(&s, stat("Current HP"), ch).unwrap(), "HP of {ch}");
        }
        assert_eq!(sphere_bonus(&s, 0, "Strength"), 6);
    }

    #[test]
    fn overflow_is_flagged_and_nothing_changes() {
        let mut s = later();
        assert!(CHARACTER_STATS.iter().all(|st| overflow(&s, 0, st).is_none()));
        edit::write_stat(&mut s, stat("Strength"), 0, 250).unwrap();
        let before = s.buf.clone();
        let o = overflow(&s, 0, stat("Strength")).unwrap();
        assert_eq!((o.base, o.bonus, o.cap, o.total()), (250, 6, 255, 256));
        assert_eq!(s.buf, before);
        edit::write_stat(&mut s, stat("Base HP"), 0, 9700).unwrap();
        assert_eq!(overflow(&s, 0, stat("Base HP")).unwrap().cap, 9999);
    }
}
