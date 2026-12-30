//! An aeon's stats. The game works them out from Yuna's stats and the number of battles, and adds what
//! the player gave the aeon with Aeon's Soul. Where the other characters have their base stats, an aeon has
//! only that bonus, and the stat itself is stored a second time as a total.
//!
//! The bonus: verified with one save before and after a single use on Valefor's Strength
//! (`tests/fixtures/aeon_soul_*`): bonus 0 to 1, total 18 to 19. All ten were then
//! checked in the game with edited bonuses on Valefor: it adds each of them, and works the totals out again when the save is
//! loaded. A Strength of 329 for Bahamut showed as 255, so the game stops at the limit and the points above it do nothing.
//!
//! The base (`OwnStats`): the formula and its numbers are from JungleJim's Aeon Stats FAQ. They give the stored totals of all ten
//! aeons in every real save checked (after 21, 29, 420 and 678 battles), and all twenty stats of Valefor and Bahamut and the HP and MP
//! of all ten in the game with a much stronger Yuna. From the FAQ alone: the `AT_LEAST` rows other than 0, 420 and 600, and that Yuna's HP over 9999 and MP
//! over 999 add nothing. Luck isn't in the FAQ: it was Yuna's Luck every time, with 17 and with 43.
//! HP +% on Yuna's armor doesn't count: a PS2 save after 1,245 battles, with HP +45% on her, stores exactly the totals for 8,875
//! HP, her base and nodes, for all ten aeons, and not those for the 9,999 or more she has with the armor. MP +% is left out in
//! the same way, but no save has shown it.

use crate::edit::{self, Stat, BASE_HP, BASE_MP, BASE_STATS, CHARACTER_COUNT, CINDY, FIRST_AEON, YUNA};
use crate::misc::BATTLES_FOUGHT;
use crate::save::Save;
use crate::schema;
use crate::stat_caps::{self, MAX_HP, MAX_MP};

/// Strength to Accuracy are stored again this many bytes later, with everything added.
const TOTAL_AFTER: usize = schema::STAT_TOTALS.offset - edit::STRENGTH.offset;

/// Where the total of one of the `BASE_STATS` is stored.
pub fn total_stat(stat: &Stat) -> Stat {
    match *stat {
        BASE_HP => MAX_HP,
        BASE_MP => MAX_MP,
        _ => Stat { offset: stat.offset + TOTAL_AFTER, ..*stat },
    }
}

/// The `BASE_STATS` in the tables below, which leave out Luck.
const IN_TABLES: [usize; 9] = [0, 1, 2, 3, 4, 5, 6, 8, 9];
const LUCK: usize = 7;

/// How much an aeon gets of Yuna's stat, in percent, and of the sum of all her stats (`from_yuna`).
const SHARES: [[(u32, u32); 9]; CHARACTER_COUNT - FIRST_AEON] = [
    [(20, 6), (4, 2), (60, 7), (50, 5), (100, 70), (100, 30), (50, 20), (50, 24), (200, 20)], // Valefor
    [(70, 5), (3, 2), (80, 7), (170, 5), (90, 33), (90, 34), (40, 20), (30, 70), (200, 20)], // Ifrit
    [(55, 6), (5, 2), (100, 7), (100, 5), (90, 38), (130, 30), (30, 20), (30, 47), (250, 20)], // Ixion
    [(40, 6), (7, 2), (120, 8), (40, 7), (100, 28), (100, 25), (100, 23), (100, 44), (200, 20)], // Shiva
    [(100, 7), (5, 3), (160, 7), (200, 6), (90, 250), (100, 12), (50, 20), (50, 20), (200, 20)], // Bahamut
    [(120, 8), (4, 4), (330, 6), (100, 5), (70, 12), (100, 30), (40, 20), (50, 20), (200, 20)], // Anima
    [(18, 9), (0, 0), (240, 6), (250, 8), (60, 23), (100, 30), (40, 20), (180, 20), (300, 10)], // Yojimbo
    [(240, 10), (18, 3), (230, 6), (300, 6), (100, 60), (100, 12), (50, 20), (50, 20), (200, 20)], // Cindy
    [(200, 8), (5, 3), (550, 7), (180, 6), (110, 40), (100, 12), (50, 20), (40, 20), (270, 20)], // Sandy
    [(150, 5), (20, 4), (160, 7), (140, 6), (130, 40), (100, 12), (70, 20), (60, 20), (240, 20)], // Mindy
];

/// From this many battles on, the aeons are at least as strong as with these stats for Yuna.
const AT_LEAST: [(u32, [u32; 9]); 20] = [
    (0, [475, 84, 5, 5, 20, 20, 10, 30, 3]),
    (60, [475, 104, 5, 5, 23, 23, 10, 32, 3]),
    (90, [675, 104, 5, 7, 26, 23, 13, 32, 3]),
    (120, [875, 104, 5, 7, 26, 26, 13, 32, 3]),
    (150, [875, 124, 5, 7, 29, 29, 13, 32, 3]),
    (180, [1075, 144, 5, 7, 29, 32, 16, 36, 3]),
    (210, [1075, 144, 5, 7, 32, 36, 16, 36, 3]),
    (240, [1075, 164, 5, 7, 36, 36, 20, 36, 3]),
    (270, [1275, 184, 5, 7, 40, 36, 20, 40, 3]),
    (300, [1475, 184, 5, 11, 40, 40, 24, 40, 3]),
    (330, [1475, 204, 5, 11, 44, 40, 24, 44, 3]),
    (360, [1475, 204, 5, 11, 44, 44, 28, 44, 3]),
    (390, [1675, 224, 5, 11, 48, 48, 28, 44, 3]),
    (420, [1875, 224, 5, 11, 48, 48, 32, 48, 3]),
    (450, [1875, 244, 5, 11, 52, 52, 32, 48, 3]),
    (480, [1875, 244, 5, 15, 52, 52, 36, 52, 3]),
    (510, [2075, 264, 5, 15, 56, 52, 36, 52, 3]),
    (540, [2075, 264, 5, 15, 56, 56, 36, 56, 3]),
    (570, [2275, 304, 5, 15, 60, 56, 40, 56, 3]),
    (600, [2275, 304, 5, 15, 60, 60, 40, 60, 3]),
];

/// The stats these stats of Yuna's give one aeon.
fn from_yuna(yuna: &[u32; 9], shares: &[(u32, u32); 9]) -> [u32; 9] {
    let sum = sum_of(yuna);
    std::array::from_fn(|i| {
        let (percent, part) = shares[i];
        yuna[i] * percent / 100 + Share::of(i, part).amount(sum)
    })
}

/// All of Yuna's stats added up.
fn sum_of(yuna: &[u32; 9]) -> u32 {
    yuna[0] / 100 + yuna[1] / 10 + yuna[2..].iter().sum::<u32>()
}

/// How much of the sum of Yuna's stats goes into an aeon's stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Share {
    /// HP
    Times(u32),
    /// MP
    Tenths(u32),
    /// The others
    DividedBy(u32),
}

impl Share {
    /// For stat `i` of the tables.
    fn of(i: usize, part: u32) -> Share {
        match i {
            0 => Share::Times(part),
            1 => Share::Tenths(part),
            _ => Share::DividedBy(part),
        }
    }

    pub fn amount(self, sum: u32) -> u32 {
        match self {
            Share::Times(n) => sum * n,
            Share::Tenths(n) => sum * n / 10,
            Share::DividedBy(n) => sum / n,
        }
    }
}

/// Where the stat of an aeon without its bonus comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The same as Yuna's Luck, which is this.
    Luck(u32),
    Formula {
        /// Yuna's own stat, and the percentage of it that the aeon gets.
        yuna: u32,
        percent: u32,
        /// All her stats added up, and what the aeon gets of that.
        sum: u32,
        share: Share,
        /// The minimum for the number of battles, and from how many battles on it is that.
        least: u32,
        battles: u32,
    },
}

impl Origin {
    /// `None` for anyone but an aeon.
    pub fn read(save: &Save, ch: usize, stat: &Stat) -> Option<Origin> {
        let shares = SHARES.get(ch.checked_sub(FIRST_AEON)?)?;
        let at = BASE_STATS.iter().position(|s| s == stat)?;
        let yuna = yuna(save);
        let Some(i) = IN_TABLES.iter().position(|&n| n == at) else { return Some(Origin::Luck(yuna[at])) };
        let hers = IN_TABLES.map(|n| yuna[n]);
        let (battles, least) = at_least(save);
        let (percent, part) = shares[i];
        Some(Origin::Formula { yuna: hers[i], percent, sum: sum_of(&hers), share: Share::of(i, part), least: from_yuna(least, shares)[i], battles })
    }
}

/// The row of `AT_LEAST` for the battles in the save.
fn at_least(save: &Save) -> (u32, &'static [u32; 9]) {
    let battles = save.uint(BATTLES_FOUGHT, 4).unwrap_or(0);
    let (from, stats) = AT_LEAST.iter().rev().find(|(from, _)| battles >= *from).unwrap_or(&AT_LEAST[0]);
    (*from, stats)
}

/// Yuna's stats with the sphere grid and without her armor, in the order of `BASE_STATS`.
fn yuna(save: &Save) -> [u32; 10] {
    std::array::from_fn(|i| {
        let stat = &BASE_STATS[i];
        let base = edit::read_stat(save, stat, YUNA).unwrap_or(0);
        let limit = match i {
            0 => stat_caps::HP_CAP,
            1 => stat_caps::MP_CAP,
            _ => stat.max,
        };
        (base + stat_caps::sphere_bonus(save, YUNA, stat)).min(limit)
    })
}

/// What every aeon has without the bonuses, worked out from Yuna's stats and the number of battles, as the game does
/// when it loads the save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnStats([[u32; 10]; CHARACTER_COUNT - FIRST_AEON]);

impl OwnStats {
    pub fn read(save: &Save) -> OwnStats {
        let yuna = yuna(save);
        let hers = IN_TABLES.map(|i| yuna[i]);
        let least = at_least(save).1;
        OwnStats(SHARES.map(|shares| {
            let (a, b) = (from_yuna(&hers, &shares), from_yuna(least, &shares));
            let mut own = [yuna[LUCK]; 10];
            for (n, &i) in IN_TABLES.iter().enumerate() {
                own[i] = a[n].max(b[n]).min(BASE_STATS[i].max);
            }
            own
        }))
    }

    /// `read`, but with what someone typed in instead (`set_base`), which the game replaces when it loads the save.
    pub fn as_stored(save: &Save) -> OwnStats {
        let mut own = OwnStats::read(save);
        for ch in FIRST_AEON..CHARACTER_COUNT {
            let typed: Vec<_> = BASE_STATS.iter().map(|stat| typed_base(save, &[&own], ch, stat)).collect();
            for (stat, typed) in own.0[ch - FIRST_AEON].iter_mut().zip(typed) {
                *stat = typed.unwrap_or(*stat);
            }
        }
        own
    }

    /// The stat without a bonus. `None` for anyone but an aeon.
    pub fn base(&self, ch: usize, stat: &Stat) -> Option<u32> {
        let i = BASE_STATS.iter().position(|s| s == stat)?;
        self.0.get(ch.checked_sub(FIRST_AEON)?).map(|own| own[i])
    }

    /// The stat with this bonus, up to the game's limit. `None` for anyone but an aeon.
    pub fn total(&self, ch: usize, stat: &Stat, bonus: u32) -> Option<u32> {
        Some(self.base(ch, stat)?.saturating_add(bonus).min(stat.max))
    }

    /// The bonus that brings the stat exactly to the game's limit. Any more does nothing.
    pub fn limit(&self, ch: usize, stat: &Stat) -> u32 {
        stat.max - self.base(ch, stat).unwrap_or(0)
    }

    /// An aeon's most HP and MP, with the bonuses in `save`.
    pub fn hp_and_mp(&self, save: &Save, ch: usize) -> Result<(u32, u32), String> {
        let total = |stat| self.total(ch, stat, edit::read_stat(save, stat, ch)?).ok_or("not an aeon".to_string());
        Ok((total(&BASE_HP)?, total(&BASE_MP)?))
    }
}

/// The stat without the bonus that someone gave an aeon with `set_base`, going by the stored total. `None` if the total is what any of
/// `own` makes of the bonus.
fn typed_base(save: &Save, own: &[&OwnStats], ch: usize, stat: &Stat) -> Option<u32> {
    let bonus = edit::read_stat(save, stat, ch).ok()?;
    let total = edit::read_stat(save, &total_stat(stat), ch).ok()?;
    let follows = own.iter().any(|own| own.total(ch, stat, bonus).is_none_or(|t| t == total));
    (!follows).then(|| total.saturating_sub(bonus))
}

/// A stat of an aeon without the bonus, in two saves.
pub struct BaseChange {
    pub before: u32,
    pub after: u32,
}

/// Whether `set_base` changed an aeon's stat between these two saves. One that changed along with Yuna doesn't count.
pub fn base_change(before: (&Save, &OwnStats), after: (&Save, &OwnStats), ch: usize, stat: &Stat) -> Option<BaseChange> {
    let typed = |(save, own): (&Save, &OwnStats)| typed_base(save, &[own], ch, stat);
    let (old, new) = (typed(before), typed(after));
    let total = total_stat(stat);
    if old == new || edit::read_stat(before.0, &total, ch) == edit::read_stat(after.0, &total, ch) {
        return None;
    }
    Some(BaseChange { before: old.or(before.1.base(ch, stat))?, after: new.or(after.1.base(ch, stat))? })
}

/// Set an aeon's bonus, at most `OwnStats::limit`, and the stored total with it. The game writes both too. A base from `set_base` stays.
pub fn write_bonus(save: &mut Save, own: &OwnStats, ch: usize, stat: &Stat, bonus: u32) -> Result<(), String> {
    let typed = typed_base(save, &[own, &OwnStats::read(save)], ch, stat);
    let bonus = edit::write_stat(save, stat, ch, bonus.min(own.limit(ch, stat)))?;
    let total = typed.map(|base| base.saturating_add(bonus).min(stat.max)).or(own.total(ch, stat, bonus));
    if let Some(total) = total {
        edit::write_stat(save, &total_stat(stat), ch, total)?;
    }
    Ok(())
}

/// Set a stat typed in or cloned: an aeon's base stat is the bonus, with the total that goes with it.
pub fn set_stat(save: &mut Save, own: &OwnStats, ch: usize, stat: &Stat, v: u32) -> Result<(), String> {
    if ch >= FIRST_AEON && BASE_STATS.contains(stat) { write_bonus(save, own, ch, stat, v) } else { edit::write_stat(save, stat, ch, v).map(drop) }
}

/// The highest number `set_base` takes with the bonus in `save`. `None` for anyone but an aeon.
pub fn highest_base(save: &Save, ch: usize, stat: &Stat) -> Option<u32> {
    let bonus = edit::read_stat(save, stat, ch).ok()?;
    (ch >= FIRST_AEON).then(|| stat.max.saturating_sub(bonus))
}

/// Set an aeon's stat without the bonus to anything. The save only has the total, so that is what changes, and the bonus stays.
pub fn set_base(save: &mut Save, ch: usize, stat: &Stat, base: u32) -> Result<(), String> {
    let highest = highest_base(save, ch, stat).ok_or("not an aeon")?;
    let bonus = edit::read_stat(save, stat, ch)?;
    edit::write_stat(save, &total_stat(stat), ch, base.min(highest) + bonus).map(drop)
}

/// The stored totals in `after` to bring in line with an edit of Yuna's stats or the number of battles, as
/// (aeon, where it is stored, total). One that didn't go by them in `before` stays, such as after `set_base`.
pub fn outdated(before: &Save, after: &Save) -> Vec<(usize, Stat, u32)> {
    let (old, new) = (OwnStats::read(before), OwnStats::read(after));
    if old == new {
        return vec![];
    }
    let each = (FIRST_AEON..CHARACTER_COUNT).flat_map(|ch| BASE_STATS.iter().map(move |stat| (ch, stat)));
    each.filter_map(|(ch, stat)| {
        if old.base(ch, stat) == new.base(ch, stat) || typed_base(before, &[&old], ch, stat).is_some() {
            return None;
        }
        typed_base(after, &[&new], ch, stat)?;
        Some((ch, total_stat(stat), new.total(ch, stat, edit::read_stat(after, stat, ch).ok()?)?))
    })
    .collect()
}

/// Bring the stored totals in line with Yuna, see `outdated`.
pub fn follow_yuna(before: &Save, save: &mut Save) -> Result<(), String> {
    outdated(before, save).into_iter().try_for_each(|(ch, stat, total)| edit::write_stat(save, &stat, ch, total).map(drop))
}

/// Bring every bonus of an aeon to the game's limit and no further. The totals are what the game makes of that.
pub fn max_bonuses(save: &mut Save, ch: usize) -> Result<(), String> {
    let own = OwnStats::read(save);
    BASE_STATS.iter().try_for_each(|stat| {
        edit::write_stat(save, stat, ch, own.limit(ch, stat))?;
        edit::write_stat(save, &total_stat(stat), ch, stat.max).map(drop)
    })
}

/// A bonus that takes a stat over the game's limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooHigh {
    pub ch: usize,
    pub stat: &'static Stat,
    pub bonus: u32,
    /// The bonus that just reaches the limit.
    pub full: u32,
}

/// What one use of Aeon's Soul adds to a stat.
fn one_use(stat: &Stat) -> u32 {
    match *stat {
        BASE_HP => 100,
        BASE_MP => 10,
        _ => 1,
    }
}

/// Whether a bonus is over what `limit` says by a whole use of Aeon's Soul or more. The last use that counts can go past
/// the limit by less, as in a real save with all ten aeons at 99,999 HP.
pub fn is_wasted(stat: &Stat, bonus: u32, limit: u32) -> bool {
    bonus >= limit.saturating_add(one_use(stat))
}

/// Every bonus that is over the game's limit by at least one use of Aeon's Soul.
pub fn too_high(save: &Save) -> Vec<TooHigh> {
    let own = OwnStats::read(save);
    let each = (FIRST_AEON..CHARACTER_COUNT).flat_map(|ch| BASE_STATS.iter().map(move |stat| (ch, stat)));
    each.filter_map(|(ch, stat)| {
        let (bonus, full) = (edit::read_stat(save, stat, ch).ok()?, own.limit(ch, stat));
        is_wasted(stat, bonus, full).then_some(TooHigh { ch, stat, bonus, full })
    })
    .collect()
}

/// Lower the bonuses that are `too_high` to what just reaches the limit. Returns what they were.
pub fn fix(save: &mut Save) -> Result<Vec<TooHigh>, String> {
    let (own, list) = (OwnStats::read(save), too_high(save));
    for t in &list {
        write_bonus(save, &own, t.ch, t.stat, t.full)?;
    }
    Ok(list)
}

/// The byte and bit that say an aeon was summoned before: they used the command "Summon Aeon", as an aeon does when it arrives. Without it the game plays the long summoning animation.
/// `None` for anyone else. The Magus Sisters come with one summon, and the game keeps it with Cindy alone: in a
/// developer save where Mindy had fought, only Cindy had the bit.
pub fn summoned_flag(ch: usize) -> Option<(usize, usize)> {
    let keeper = ch.min(CINDY);
    (FIRST_AEON..CHARACTER_COUNT).contains(&ch).then(|| (schema::SUMMONED_BEFORE.at(keeper - FIRST_AEON), 0))
}

pub fn summoned_before(save: &Save, ch: usize) -> Result<bool, String> {
    let (offset, bit) = summoned_flag(ch).ok_or("only aeons are summoned")?;
    save.bit(offset, bit)
}

pub fn set_summoned_before(save: &mut Save, ch: usize, on: bool) -> Result<(), String> {
    let (offset, bit) = summoned_flag(ch).ok_or("only aeons are summoned")?;
    save.set_bit(offset, bit, on)
}

#[cfg(test)]
#[path = "../tests/unit/aeon.rs"]
mod tests;
