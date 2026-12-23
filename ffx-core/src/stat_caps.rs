//! Whether a character's stat, once the game adds the activated sphere grid nodes, goes past the
//! cap the game shows. The save keeps the stats without the nodes (verified: in the later test
//! save, Tidus has Base HP 520 plus two HP +200 nodes, and Current HP 920; Base MP 12 plus two
//! MP +40 and two MP +20, and Current MP 132; Yuna, Kimahri and Wakka match with their HP +5%
//! armor on top). `overflow` is for a caution only and changes nothing; `fill` sets current HP and MP
//! to the most the character can have.
//!
//! Added in the port; the Java editor had no such check.

use crate::aeon::OwnStats;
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

/// The most HP and MP the character has, with nodes and armor. The game works them out again when it
/// loads a save, and shows them next to the current HP and MP.
pub const MAX_HP: Stat = Stat { label: "Max HP", offset: 22064, size: 4, max: HP_CAP_BREAK };
pub const MAX_MP: Stat = Stat { label: "Max MP", offset: 22068, size: 4, max: MP_CAP_BREAK };
/// HP +5%, +10%, +20% and +30% by the first byte of their code; the second is 0x80.
const HP_PERCENT: [(u8, u32); 4] = [(114, 5), (115, 10), (116, 20), (117, 30)];
const MP_PERCENT: [(u8, u32); 4] = [(118, 5), (119, 10), (120, 20), (121, 30)];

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

/// Total of every node of this stat on the grid, activated or not.
pub fn grid_total(save: &Save, label: &str) -> u32 {
    (0..sphere::NODE_SLOTS).filter_map(|i| node_bonus(sphere::node_type(save, i).ok()?)).filter(|(stat, _)| *stat == label).map(|(_, v)| v).sum()
}

/// The highest base stat that stays within `limit` with every node of the stat on the save's grid active. `None` if
/// the nodes reach it on their own.
pub fn recommended_base(save: &Save, stat: &Stat, limit: u32) -> Option<u32> {
    limit.checked_sub(grid_total(save, stat.label)).filter(|&m| m > 0)
}

/// Base HP and MP of Tidus to Rikku at the start of the game. The same in published guides
/// (vorxu.com/final-fantasy-x/characters) and in the real saves.
const START_HP_MP: [(u32, u32); sphere::PARTY] = [(520, 12), (475, 84), (1030, 33), (644, 78), (618, 10), (380, 92), (360, 85)];

/// The starting value of "Base HP" or "Base MP" for Tidus to Rikku. `None` for the other stats and characters.
pub fn start_base(ch: usize, stat: &Stat) -> Option<u32> {
    let &(hp, mp) = START_HP_MP.get(ch)?;
    match stat.label {
        "Base HP" => Some(hp),
        "Base MP" => Some(mp),
        _ => None,
    }
}

/// A party member's HP or MP that comes out over the limit with what they have now: the base stat, the activated
/// nodes and the armor they wear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverNow {
    pub base: u32,
    /// From the activated nodes.
    pub nodes: u32,
    /// From HP +% or MP +% armor.
    pub percent: u32,
    pub limit: u32,
    /// Whether they wear the armor that raises the limit.
    pub break_armor: bool,
    /// The highest base that stays within the limit, or `None` if it is over with the starting value too.
    pub highest: Option<u32>,
    /// The base the character starts the game with.
    pub start: u32,
}

impl OverNow {
    /// Whether the nodes alone reach the limit, so that only Break Limit armor makes use of the base.
    pub fn needs_armor(&self) -> bool {
        !self.break_armor && self.highest.is_none()
    }

    /// What the maximum would be if there was no limit.
    pub fn total(&self) -> u32 {
        percent_more(self.base + self.nodes, self.percent)
    }
}

fn percent_more(sum: u32, percent: u32) -> u32 {
    (sum as u64 * (100 + percent) as u64 / 100) as u32
}

/// How the game gets from one of the `BASE_STATS` to the stat it uses, for Tidus to Seymour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Total {
    pub base: u32,
    /// From the activated nodes. None for Seymour.
    pub nodes: u32,
    /// From HP +% or MP +% armor, 0 for the other stats.
    pub percent: u32,
    /// Where the game stops, with the armor they wear.
    pub limit: u32,
}

impl Total {
    /// What it would be if there was no limit.
    pub fn uncut(&self) -> u32 {
        percent_more(self.base + self.nodes, self.percent)
    }

    pub fn value(&self) -> u32 {
        self.uncut().min(self.limit)
    }
}

/// The total of a base stat with this value, and the nodes and armor in `save`. `None` for the aeons (see `aeon::OwnStats`)
/// and for other stats.
pub fn total(save: &Save, ch: usize, stat: &Stat, base: u32) -> Option<Total> {
    if ch >= edit::FIRST_AEON || !edit::BASE_STATS.contains(stat) {
        return None;
    }
    let (percent, limit) = match stat.label {
        "Base HP" => armor_effect(save, ch, HP_PERCENT, BREAK_HP, (HP_CAP, HP_CAP_BREAK)),
        "Base MP" => armor_effect(save, ch, MP_PERCENT, BREAK_MP, (MP_CAP, MP_CAP_BREAK)),
        _ => (0, stat.max),
    };
    Some(Total { base, nodes: sphere_bonus(save, ch, stat.label), percent, limit })
}

/// What the equipped armor adds to HP or MP in percent, and the limit with it.
fn armor_effect(save: &Save, ch: usize, percents: [(u8, u32); 4], code: [u8; 2], (normal, broken): (u32, u32)) -> (u32, u32) {
    let armor = armor_abilities(save, ch);
    (armor_percent(&armor, percents), if armor.contains(&code) { broken } else { normal })
}

/// `OverNow` for "Base HP" or "Base MP" of Tidus to Rikku, if it is over. With the starting base or less it isn't worth a
/// word: the nodes can pass the limit in normal play. Nor is what Max Stats sets, or less, once they wear Break Limit
/// armor: it can only be over because of HP +% or MP +% armor, which they may take off again.
pub fn over_now(save: &Save, ch: usize, stat: &Stat) -> Option<OverNow> {
    let start = start_base(ch, stat)?;
    let Total { base, nodes, percent, limit } = total(save, ch, stat, edit::read_stat(save, stat, ch).ok()?)?;
    let break_armor = limit == stat.max;
    // The highest sum that is still within the limit once the armor's share is added and rounded down.
    let sum = ((limit + 1) * 100 - 1) / (100 + percent);
    let highest = sum.checked_sub(nodes).filter(|&b| b >= start);
    let over = OverNow { base, nodes, percent, limit, break_armor, highest, start };
    let as_maxed = break_armor && recommended_base(save, stat, limit).is_some_and(|max| base <= max);
    (over.total() > limit && base > start && !as_maxed).then_some(over)
}

/// The highest base stat that makes sense for a character on the sphere grid: the limit less every node of
/// the stat on the save's grid. `Some` with it when the base stat is higher, so that some of
/// the nodes add nothing once they are all activated. `None` too if the nodes reach the limit on their own, since no base stat avoids that. HP and MP go by `over_now` instead.
pub fn over_base_max(save: &Save, ch: usize, stat: &Stat) -> Option<u32> {
    if ch >= sphere::PARTY || !edit::BASE_STATS[2..].contains(stat) {
        return None;
    }
    let max = recommended_base(save, stat, stat.max)?;
    (edit::read_stat(save, stat, ch).ok()? > max).then_some(max)
}

/// The abilities on the armor equipped on `ch`.
fn armor_abilities(save: &Save, ch: usize) -> Vec<[u8; 2]> {
    (0..eq::RECORDS)
        .filter_map(|r| Record::read(save, r).ok())
        .filter(|r| r.occupied() && r.is_armor() && r.equipped_on() as usize == ch)
        .flat_map(|r| (0..eq::AUTO_ABILITY_SLOTS).map(|i| r.auto_ability_code(i)).collect::<Vec<_>>())
        .collect()
}

/// Whether armor equipped on `ch` carries this ability.
fn armor_has(save: &Save, ch: usize, code: [u8; 2]) -> bool {
    armor_abilities(save, ch).contains(&code)
}

/// How much the armor's HP +% or MP +% abilities add up to.
fn armor_percent(armor: &[[u8; 2]], percents: [(u8, u32); 4]) -> u32 {
    percents.iter().map(|&(id, p)| p * armor.iter().filter(|&&a| a == [id, 0x80]).count() as u32).sum()
}

/// The most HP and MP a character can have: the base stat and the activated nodes, raised by the HP +%
/// and MP +% on their armor and rounded down, up to the cap. This is what the game stores. An aeon's is worked out
/// from Yuna's stats and the bonus instead, without nodes and armor (`aeon::OwnStats`).
pub fn maximum(save: &Save, ch: usize) -> Result<(u32, u32), String> {
    if ch >= edit::FIRST_AEON {
        return OwnStats::read(save).hp_and_mp(save, ch);
    }
    let most = |stat| Ok::<_, String>(total(save, ch, stat, edit::read_stat(save, stat, ch)?).ok_or("no such stat")?.value());
    Ok((most(&edit::BASE_STATS[0])?, most(&edit::BASE_STATS[1])?))
}

/// Set a character's current HP and MP to their `maximum`, and store that maximum too.
pub fn fill(save: &mut Save, ch: usize) -> Result<(), String> {
    let (hp, mp) = maximum(save, ch)?;
    for stat in edit::CHARACTER_STATS.iter().chain([&MAX_HP, &MAX_MP]) {
        let full = match stat.label {
            "Current HP" | "Max HP" => hp,
            "Current MP" | "Max MP" => mp,
            _ => continue,
        };
        edit::write_stat(save, stat, ch, full)?;
    }
    Ok(())
}

/// A character whose current HP or MP isn't at the maximum, over or under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mismatch {
    pub ch: usize,
    pub hp: bool,
    pub mp: bool,
    /// One of them is over the maximum, not under it.
    pub over: bool,
}

/// Tidus to Rikku and the aeons, once they have joined, if their current HP or MP isn't at the maximum. Seymour is
/// left out because he only visits.
pub fn mismatched(save: &Save) -> Vec<Mismatch> {
    let own = OwnStats::read(save);
    let off = |ch: usize| {
        if edit::activation(save, ch).ok()? == 0 {
            return None;
        }
        let (hp, mp) = if ch >= edit::FIRST_AEON { own.hp_and_mp(save, ch) } else { maximum(save, ch) }.ok()?;
        let now = |o| save.uint(edit::char_offset(o, ch), 4).ok();
        let (now_hp, now_mp) = (now(22056)?, now(22060)?);
        let m = Mismatch { ch, hp: now_hp != hp, mp: now_mp != mp, over: now_hp > hp || now_mp > mp };
        (m.hp || m.mp).then_some(m)
    };
    (0..sphere::PARTY).chain(edit::FIRST_AEON..edit::CHARACTER_COUNT).filter_map(off).collect()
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

/// `Some` when base plus activated nodes is above the cap for this stat. Aeons have no base stats, see `aeon::too_high`.
pub fn overflow(save: &Save, ch: usize, stat: &Stat) -> Option<Overflow> {
    if ch >= edit::FIRST_AEON {
        return None;
    }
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
    use crate::fixtures::later;
    use crate::edit::CHARACTER_STATS;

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
    fn maximum_is_what_the_game_stored() {
        let s = later();
        for ch in 0..sphere::PARTY {
            if edit::activation(&s, ch).unwrap() & 1 == 1 {
                let stored = |stat| edit::read_stat(&s, stat, ch).unwrap();
                assert_eq!(maximum(&s, ch).unwrap(), (stored(&MAX_HP), stored(&MAX_MP)), "character {ch}");
            }
        }
    }

    #[test]
    fn totals_match_what_the_game_stored() {
        let s = later();
        for ch in 0..edit::FIRST_AEON {
            for st in edit::BASE_STATS {
                let t = total(&s, ch, st, edit::read_stat(&s, st, ch).unwrap()).unwrap();
                assert_eq!((t.nodes == 0 || ch < sphere::PARTY, t.value()), (true, t.uncut()), "nobody is at a limit");
                if edit::activation(&s, ch).unwrap() & 1 == 1 && ch < sphere::PARTY {
                    assert_eq!(edit::read_stat(&s, &crate::aeon::total_stat(st), ch), Ok(t.value()), "{} of {ch}", st.label);
                }
            }
        }
        let strength = stat("Strength");
        assert_eq!(total(&s, 0, strength, 255).map(|t| (t.nodes, t.uncut(), t.value())), Some((6, 261, 255)));
        assert_eq!(total(&s, 1, stat("Base HP"), 475).map(|t| (t.percent, t.limit)), Some((5, HP_CAP)));
        assert_eq!(total(&s, edit::FIRST_AEON, strength, 1), None);
        assert_eq!(total(&s, 0, stat("Current HP"), 1), None);
    }

    #[test]
    fn mismatched_is_over_or_under_for_those_who_joined() {
        let mut s = later();
        assert_eq!(mismatched(&s), [], "nobody in this save is hurt, and armor counts");
        edit::write_stat(&mut s, stat("Current HP"), 0, 1).unwrap();
        edit::write_stat(&mut s, stat("Current MP"), 3, 999).unwrap();
        assert_eq!(mismatched(&s), [Mismatch { ch: 0, hp: true, mp: false, over: false }, Mismatch { ch: 3, hp: false, mp: true, over: true }]);
        fill(&mut s, 0).unwrap();
        edit::set_activation(&mut s, 3, 0).unwrap();
        assert_eq!(mismatched(&s), []);
    }

    #[test]
    fn fill_goes_up_to_the_cap() {
        let mut s = later();
        edit::write_stat(&mut s, stat("Base HP"), 3, 9900).unwrap();
        edit::write_stat(&mut s, stat("Base MP"), 3, 990).unwrap();
        fill(&mut s, 3).unwrap();
        let now = |stat| edit::read_stat(&s, stat, 3).unwrap();
        assert_eq!((now(stat("Current HP")), now(&MAX_HP)), (HP_CAP, HP_CAP));
        assert_eq!((now(stat("Current MP")), now(&MAX_MP)), (MP_CAP, MP_CAP));
    }

    #[test]
    fn starting_hp_and_mp_match_the_saves() {
        for s in [crate::fixtures::early(), later()] {
            let base = |ch| (edit::read_stat(&s, stat("Base HP"), ch).unwrap(), edit::read_stat(&s, stat("Base MP"), ch).unwrap());
            assert_eq!(std::array::from_fn(base), START_HP_MP);
        }
    }

    #[test]
    fn hp_and_mp_go_by_what_the_character_has_now() {
        let (hp, mp) = (stat("Base HP"), stat("Base MP"));
        let start = later();
        assert!((0..sphere::PARTY).all(|ch| over_now(&start, ch, hp).is_none() && over_now(&start, ch, mp).is_none()));
        // Tidus has no HP or MP armor, Yuna has HP +5%.
        for (ch, st, limit, percent) in [(0, hp, HP_CAP, 0), (0, mp, MP_CAP, 0), (1, hp, HP_CAP, 5)] {
            let mut s = start.clone();
            edit::write_stat(&mut s, st, ch, 9999).unwrap();
            let o = over_now(&s, ch, st).unwrap();
            assert_eq!((o.limit, o.percent, o.break_armor, o.nodes), (limit, percent, false, sphere_bonus(&s, ch, st.label)));
            let highest = o.highest.unwrap();
            edit::write_stat(&mut s, st, ch, highest).unwrap();
            assert_eq!(over_now(&s, ch, st), None);
            let max = maximum(&s, ch).unwrap();
            assert!([max.0, max.1].contains(&limit) || percent > 0);
            edit::write_stat(&mut s, st, ch, highest + 1).unwrap();
            assert_eq!(over_now(&s, ch, st).unwrap().highest, Some(highest));
        }
        // Every HP node of this grid together is 19400, so no base helps without the armor.
        let mut s = start.clone();
        sphere::activate_all(&mut s, Some(0)).unwrap();
        assert_eq!(over_now(&s, 0, hp), None, "but that is normal with the starting base");
        edit::write_stat(&mut s, hp, 0, 521).unwrap();
        assert_eq!(over_now(&s, 0, hp).unwrap().highest, None);
        assert_eq!([hp, mp].map(|st| recommended_base(&s, st, st.max)), [Some(80599), Some(8659)]);
        // With it there is room again.
        let worn = (0..eq::RECORDS).find(|&r| Record::read(&s, r).is_ok_and(|r| r.occupied() && r.is_armor() && r.equipped_on() == 0)).unwrap();
        let break_hp = crate::tables::AUTO_ABILITIES.iter().find(|e| e.name == "Break HP Limit").unwrap();
        eq::set_auto_ability(&mut s, worn, 0, break_hp).unwrap();
        assert_eq!(over_now(&s, 0, hp), None);
        edit::write_stat(&mut s, hp, 0, 99999).unwrap();
        let o = over_now(&s, 0, hp).unwrap();
        assert_eq!((o.limit, o.break_armor, o.highest), (HP_CAP_BREAK, true, Some(80599)));
        // HP +30% on top: what Max Stats sets is still fine.
        let plus = crate::tables::AUTO_ABILITIES.iter().find(|e| e.name == "HP +30%").unwrap();
        eq::set_auto_ability(&mut s, worn, 1, plus).unwrap();
        for (base, over) in [(80599, false), (80600, true)] {
            edit::write_stat(&mut s, hp, 0, base).unwrap();
            assert_eq!(maximum(&s, 0).unwrap().0, HP_CAP_BREAK);
            assert_eq!(over_now(&s, 0, hp).is_some(), over, "{base}");
        }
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
