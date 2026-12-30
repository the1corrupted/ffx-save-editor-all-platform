//! Whether a character's stat, once the game adds the activated sphere grid nodes, goes past the
//! cap the game shows. The save keeps the stats without the nodes (verified: in the later test
//! save, Tidus has Base HP 520 plus two HP +200 nodes, and Current HP 920; Base MP 12 plus two
//! MP +40 and two MP +20, and Current MP 132; Yuna, Kimahri and Wakka match with their HP +5%
//! armor on top). `too_high` is for a caution only and changes nothing; `fill` sets current HP and MP
//! to the most the character can have.
//!
//! Added in the port; the Java editor had no such check.

use crate::aeon::OwnStats;
use crate::edit::{self, Stat, BASE_HP, BASE_MP, CURRENT_HP, CURRENT_MP, DEFENSE, MAGIC, MAGIC_DEFENSE, STRENGTH};
use crate::equipment::{self as eq, Record};
use crate::new_save;
use crate::save::Save;
use crate::sphere;
use crate::tables;

pub const HP_CAP: u32 = 9999;
pub const HP_CAP_BREAK: u32 = 99999;
pub const MP_CAP: u32 = 999;
pub const MP_CAP_BREAK: u32 = 9999;
/// Break HP Limit / Break MP Limit, stored low byte first.
const BREAK_HP: [u8; 2] = eq::ability_code(23);
const BREAK_MP: [u8; 2] = eq::ability_code(24);

/// The most HP and MP the character has, with nodes and armor. The game works them out again when it
/// loads a save, and shows them next to the current HP and MP.
pub use crate::schema::{MAX_HP, MAX_MP};
/// HP +5%, +10%, +20% and +30% by the first byte of their code.
const HP_PERCENT: [(u8, u32); 4] = [(114, 5), (115, 10), (116, 20), (117, 30)];
const MP_PERCENT: [(u8, u32); 4] = [(118, 5), (119, 10), (120, 20), (121, 30)];
/// The same for +3%, +5%, +10% and +20% of the stats where the bonus changes the damage and not the stat.
const STRENGTH_PERCENT: [(u8, u32); 4] = [(98, 3), (99, 5), (100, 10), (101, 20)];
const MAGIC_PERCENT: [(u8, u32); 4] = [(102, 3), (103, 5), (104, 10), (105, 20)];
const DEFENSE_PERCENT: [(u8, u32); 4] = [(106, 3), (107, 5), (108, 10), (109, 20)];
const MAGIC_DEFENSE_PERCENT: [(u8, u32); 4] = [(110, 3), (111, 5), (112, 10), (113, 20)];

/// Total of the nodes character `ch` (0..7) has activated for this stat.
pub fn sphere_bonus(save: &Save, ch: usize, stat: &Stat) -> u32 {
    if ch >= sphere::PARTY {
        return 0;
    }
    nodes_of(save, stat).filter(|&(i, _)| sphere::activated(save, i, ch) == Ok(true)).map(|(_, v)| v).sum()
}

/// Total of every node of this stat on the grid, activated or not.
pub fn grid_total(save: &Save, stat: &Stat) -> u32 {
    nodes_of(save, stat).map(|(_, v)| v).sum()
}

/// The nodes of a stat, and what each adds.
fn nodes_of<'a>(save: &'a Save, stat: &Stat) -> impl Iterator<Item = (usize, u32)> + 'a {
    let nodes = sphere::nodes_for(stat);
    (0..sphere::NODE_SLOTS).filter_map(move |i| Some((i, nodes?.bonus(sphere::node_type(save, i).ok()?)?)))
}

/// The highest base stat that stays within `limit` with every node of the stat on the save's grid active. `None` if
/// the nodes reach it on their own.
pub fn recommended_base(save: &Save, stat: &Stat, limit: u32) -> Option<u32> {
    limit.checked_sub(grid_total(save, stat)).filter(|&m| m > 0)
}

/// Base HP and MP of Tidus to Rikku at the start of the game. The same in published guides
/// (vorxu.com/final-fantasy-x/characters) and in the real saves.
const START_HP_MP: [(u32, u32); sphere::PARTY] = [(520, 12), (475, 84), (1030, 33), (644, 78), (618, 10), (380, 92), (360, 85)];

/// The value one of the `BASE_STATS` starts the game with, for Tidus to Rikku. `None` for other stats and characters.
/// Nothing in the game raises it: a real save with every node activated for all seven still has these.
pub fn start_base(ch: usize, stat: &Stat) -> Option<u32> {
    let &(hp, mp) = START_HP_MP.get(ch)?;
    match *stat {
        BASE_HP => Some(hp),
        BASE_MP => Some(mp),
        _ => new_save::start_stat(ch, stat),
    }
}

/// A party member's HP or MP that comes out over the limit with what they have now: the base stat, the activated
/// nodes and the armor they wear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverNow {
    pub total: Total,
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
        ((self.base + self.nodes) as u64 * (100 + self.percent) as u64 / 100) as u32
    }

    pub fn value(&self) -> u32 {
        self.uncut().min(self.limit)
    }

    /// The base and the nodes, without armor.
    pub fn without_gear(&self) -> u32 {
        self.base + self.nodes
    }

    /// What HP +% or MP +% armor adds, if there was no limit.
    pub fn from_gear(&self) -> u32 {
        self.uncut() - self.without_gear()
    }
}

/// The abilities on worn gear that raise a stat, such as Strength +5%.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GearBonus {
    /// Their English names, in the order of the gear and its slots.
    pub abilities: Vec<&'static str>,
    /// What they add up to.
    pub percent: u32,
}

/// The gear bonus for a stat of Tidus to Seymour, empty if they wear none. `None` for a stat no ability raises.
///
/// Only that of HP and MP, from armor, is part of the stat (`Total::percent`). In battle, Strength +% and Magic +% raise
/// the damage dealt, and Defense +% and Magic Def +% lower the damage taken.
pub fn gear_bonus(save: &Save, ch: usize, stat: &Stat) -> Option<GearBonus> {
    if ch >= edit::FIRST_AEON {
        return None;
    }
    let (percents, worn) = match *stat {
        BASE_HP => (HP_PERCENT, armor_abilities(save, ch)),
        BASE_MP => (MP_PERCENT, armor_abilities(save, ch)),
        STRENGTH => (STRENGTH_PERCENT, worn_abilities(save, ch, |_| true)),
        MAGIC => (MAGIC_PERCENT, worn_abilities(save, ch, |_| true)),
        DEFENSE => (DEFENSE_PERCENT, worn_abilities(save, ch, |_| true)),
        MAGIC_DEFENSE => (MAGIC_DEFENSE_PERCENT, worn_abilities(save, ch, |_| true)),
        _ => return None,
    };
    let raises = |code: &[u8; 2]| percents.iter().any(|&(id, _)| *code == eq::ability_code(id));
    let abilities = worn.iter().filter(|a| raises(a)).filter_map(|a| tables::find_memory(tables::AUTO_ABILITIES, a)).map(|e| e.name).collect();
    Some(GearBonus { abilities, percent: ability_percent(&worn, percents) })
}

/// The total of a base stat with this value, and the nodes and armor in `save`. `None` for the aeons (see `aeon::OwnStats`)
/// and for other stats.
pub fn total(save: &Save, ch: usize, stat: &Stat, base: u32) -> Option<Total> {
    if ch >= edit::FIRST_AEON || !edit::BASE_STATS.contains(stat) {
        return None;
    }
    let (percent, limit) = match *stat {
        BASE_HP => armor_effect(save, ch, HP_PERCENT, BREAK_HP, (HP_CAP, HP_CAP_BREAK)),
        BASE_MP => armor_effect(save, ch, MP_PERCENT, BREAK_MP, (MP_CAP, MP_CAP_BREAK)),
        _ => (0, stat.max),
    };
    Some(Total { base, nodes: sphere_bonus(save, ch, stat), percent, limit })
}

/// What the equipped armor adds to HP or MP in percent, and the limit with it.
fn armor_effect(save: &Save, ch: usize, percents: [(u8, u32); 4], code: [u8; 2], (normal, broken): (u32, u32)) -> (u32, u32) {
    let armor = armor_abilities(save, ch);
    (ability_percent(&armor, percents), if armor.contains(&code) { broken } else { normal })
}

/// `OverNow` for base HP or MP of Tidus to Rikku, if it is over. With the starting base or less it isn't worth a
/// word: the nodes can pass the limit in normal play. Nor is what Max Stats sets, or less, once they wear Break Limit
/// armor: it can only be over because of HP +% or MP +% armor, which they may take off again.
pub fn over_now(save: &Save, ch: usize, stat: &Stat) -> Option<OverNow> {
    if ![BASE_HP, BASE_MP].contains(stat) {
        return None;
    }
    let start = start_base(ch, stat)?;
    let total = total(save, ch, stat, edit::read_stat(save, stat, ch).ok()?)?;
    let Total { base, nodes, percent, limit } = total;
    let break_armor = limit == stat.max;
    // The highest sum that is still within the limit once the armor's share is added and rounded down.
    let sum = ((limit + 1) * 100 - 1) / (100 + percent);
    let highest = sum.checked_sub(nodes).filter(|&b| b >= start);
    let as_maxed = break_armor && recommended_base(save, stat, limit).is_some_and(|max| base <= max);
    (total.uncut() > limit && base > start && !as_maxed).then_some(OverNow { total, break_armor, highest, start })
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
    worn_abilities(save, ch, Record::is_armor)
}

/// The abilities on the gear equipped on `ch` that `keep` picks.
fn worn_abilities(save: &Save, ch: usize, keep: impl Fn(&Record) -> bool) -> Vec<[u8; 2]> {
    (0..eq::RECORDS)
        .filter_map(|r| Record::read(save, r).ok())
        .filter(|r| r.occupied() && r.equipped_on() as usize == ch && keep(r))
        .flat_map(|r| (0..eq::AUTO_ABILITY_SLOTS).map(|i| r.auto_ability_code(i)).collect::<Vec<_>>())
        .collect()
}

/// How much the +% abilities among these add up to.
fn ability_percent(worn: &[[u8; 2]], percents: [(u8, u32); 4]) -> u32 {
    percents.iter().map(|&(id, p)| p * worn.iter().filter(|&&a| a == eq::ability_code(id)).count() as u32).sum()
}

/// The most HP and MP a character can have: the base stat and the activated nodes, raised by the HP +%
/// and MP +% on their armor and rounded down, up to the cap. This is what the game stores. An aeon's is worked out
/// from Yuna's stats and the bonus instead, without nodes and armor (`aeon::OwnStats`).
pub fn maximum(save: &Save, ch: usize) -> Result<(u32, u32), String> {
    if ch >= edit::FIRST_AEON {
        return OwnStats::read(save).hp_and_mp(save, ch);
    }
    let most = |stat| Ok::<_, String>(total(save, ch, stat, edit::read_stat(save, stat, ch)?).ok_or("no such stat")?.value());
    Ok((most(&BASE_HP)?, most(&BASE_MP)?))
}

/// Set a character's current HP and MP to their `maximum`, and store that maximum too. An aeon's stored one is a total like
/// those of the other stats, which `aeon` looks after.
pub fn fill(save: &mut Save, ch: usize) -> Result<(), String> {
    let (hp, mp) = maximum(save, ch)?;
    for (stat, full) in [(CURRENT_HP, hp), (CURRENT_MP, mp)] {
        edit::write_stat(save, &stat, ch, full)?;
    }
    if ch < edit::FIRST_AEON {
        edit::write_stat(save, &MAX_HP, ch, hp)?;
        edit::write_stat(save, &MAX_MP, ch, mp)?;
    }
    Ok(())
}

/// Everyone's current HP and MP, each as (current, maximum). `None` for someone the save has no numbers for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vitals([Option<[(u32, u32); 2]>; edit::CHARACTER_COUNT]);

impl Vitals {
    pub fn read(save: &Save) -> Vitals {
        let own = OwnStats::read(save);
        Vitals(std::array::from_fn(|ch| {
            let (hp, mp) = if ch >= edit::FIRST_AEON { own.hp_and_mp(save, ch) } else { maximum(save, ch) }.ok()?;
            Some([(edit::read_stat(save, &CURRENT_HP, ch).ok()?, hp), (edit::read_stat(save, &CURRENT_MP, ch).ok()?, mp)])
        }))
    }
}

/// Let current HP and MP go along with a maximum that an edit changed: full stays full, and anything else only comes
/// down to the maximum. Returns whether it wrote anything.
///
/// `began` is from before the edit, `last` from the last time this ran, and `now` from after it. The first two differ while a
/// number is being typed: on the way to 3800, a base HP of 3 mustn't cost the HP that was there before. What
/// the edit wrote itself, as Max Stats does, stays if it fits.
pub fn follow_maximum(save: &mut Save, began: &Vitals, last: &Vitals, now: &Vitals) -> Result<bool, String> {
    let mut changed = false;
    for (ch, ((began, last), now)) in began.0.iter().zip(&last.0).zip(&now.0).enumerate() {
        let (Some(began), Some(last), Some(now)) = (began, last, now) else { continue };
        for (i, stat) in [CURRENT_HP, CURRENT_MP].iter().enumerate() {
            let ((current, most), (last_current, last_most)) = (now[i], last[i]);
            if most == last_most {
                continue;
            }
            let new = match began[i] {
                _ if current != last_current => current.min(most),
                (was, full) if was == full => most,
                (was, _) => was.min(most),
            };
            if new != current {
                edit::write_stat(save, stat, ch, new)?;
                changed = true;
            }
        }
    }
    Ok(changed)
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
        let now = |stat| edit::read_stat(save, stat, ch).ok();
        let (now_hp, now_mp) = (now(&CURRENT_HP)?, now(&CURRENT_MP)?);
        let m = Mismatch { ch, hp: now_hp != hp, mp: now_mp != mp, over: now_hp > hp || now_mp > mp };
        (m.hp || m.mp).then_some(m)
    };
    (0..sphere::PARTY).chain(edit::FIRST_AEON..edit::CHARACTER_COUNT).filter_map(off).collect()
}

/// What there is to say about a base stat that is too high.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TooHigh {
    /// HP or MP of Tidus to Rikku that comes out over the limit now.
    Now(OverNow),
    /// The activated nodes reach the limit on their own.
    NodesAlone(Total),
    /// The base stat and the activated nodes add up to more than the limit.
    Sum(Total),
    /// The total is fine, but over the limit once every node is activated. With the highest base for which it isn't.
    Recommended(u32),
}

/// Whether one of the `BASE_STATS` is too high for Tidus to Rikku. The Characters tab and the ⚠ list both go by this.
///
/// Nothing is too high with the starting base stat or less: a grid with every node active goes past 255 in normal play,
/// and the game stops at 255 (seen in a real save, with sums from 257 to 292).
///
/// Seymour is left out. He is only a guest, has no nodes, and his HP and MP don't matter for long; his other stats can't
/// go over the limit. Aeons have no base stats, see `aeon::too_high`.
pub fn too_high(save: &Save, ch: usize, stat: &Stat) -> Option<TooHigh> {
    if ch >= sphere::PARTY {
        return None;
    }
    if [BASE_HP, BASE_MP].contains(stat) {
        return over_now(save, ch, stat).map(TooHigh::Now);
    }
    let total = total(save, ch, stat, edit::read_stat(save, stat, ch).ok()?)?;
    if start_base(ch, stat).is_some_and(|start| total.base <= start) {
        return None;
    }
    if total.uncut() <= total.limit {
        return over_base_max(save, ch, stat).map(TooHigh::Recommended);
    }
    Some(if total.nodes >= total.limit { TooHigh::NodesAlone(total) } else { TooHigh::Sum(total) })
}

#[cfg(test)]
#[path = "../tests/unit/stat_caps.rs"]
mod tests;
