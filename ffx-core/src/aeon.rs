//! An aeon's stats. The game works them out from Yuna's stats and the number of battles, and adds what
//! the player gave the aeon with Aeon's Soul. Where the other characters have their base stats, an aeon has
//! only that bonus, and the stat itself is stored a second time as a total.
//!
//! Verified with one save before and after a single use on Valefor's Strength
//! (`tests/fixtures/aeon_soul_*`): bonus 0 to 1, total 18 to 19. All ten were then
//! checked in the game with edited bonuses on Valefor: it adds each of them, and works the totals out again when the save is
//! loaded. A Strength of 329 for Bahamut showed as 255, so the game stops at the limit and the points above it do nothing.

use crate::edit::{self, Stat, BASE_STATS, CHARACTER_COUNT, FIRST_AEON};
use crate::save::Save;
use crate::stat_caps::{self, MAX_HP, MAX_MP};

/// Strength to Accuracy are stored again this many bytes later, with everything added.
const TOTAL_AFTER: usize = 35;

/// Where the total of one of the `BASE_STATS` is stored.
pub fn total_stat(stat: &Stat) -> Stat {
    match stat.label {
        "Base HP" => MAX_HP,
        "Base MP" => MAX_MP,
        _ => Stat { offset: stat.offset + TOTAL_AFTER, ..*stat },
    }
}

/// The stats in the earliest save checked, in the order of `BASE_STATS`. They only grow from there.
const START: [[u32; 10]; CHARACTER_COUNT - FIRST_AEON] = [
    [725, 24, 18, 23, 21, 23, 10, 17, 19, 11],
    [857, 23, 19, 29, 21, 21, 9, 17, 10, 11],
    [891, 25, 20, 26, 20, 29, 8, 17, 11, 12],
    [820, 26, 19, 17, 23, 24, 14, 17, 32, 11],
    [1210, 35, 23, 27, 18, 28, 10, 17, 20, 11],
    [1410, 45, 33, 26, 22, 23, 9, 17, 20, 11],
    [1030, 0, 29, 25, 16, 23, 9, 17, 59, 19],
    [2190, 46, 28, 32, 21, 28, 10, 17, 20, 11],
    [1790, 35, 42, 26, 24, 28, 10, 17, 17, 13],
    [1237, 58, 23, 24, 28, 28, 12, 17, 23, 12],
];

/// What an aeon has of a stat without the bonus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Own {
    Known(u32),
    /// The stored total was cut off at the limit, so the save only says that it is this or more.
    AtLeast(u32),
}

impl Own {
    fn read(save: &Save, ch: usize, i: usize) -> Own {
        let stat = &BASE_STATS[i];
        let read = |s: &Stat| edit::read_stat(save, s, ch).unwrap_or(0);
        let (bonus, total, start) = (read(stat), read(&total_stat(stat)), START[ch - FIRST_AEON][i]);
        // Without a bonus, the limit is the aeon's own: a maxed Yuna gives them that much.
        if total >= stat.max && bonus > 0 {
            return Own::AtLeast(stat.max.saturating_sub(bonus).max(start));
        }
        match total.checked_sub(bonus) {
            Some(own) if own >= start => Own::Known(own),
            // The total is older than the bonus, as in a save edited but not played since.
            _ => Own::Known(total),
        }
    }

    fn least(self) -> u32 {
        let (Own::Known(v) | Own::AtLeast(v)) = self;
        v
    }
}

/// What every aeon has without the bonuses, read from the totals before anything is edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnStats(Vec<Vec<Own>>);

impl OwnStats {
    pub fn read(save: &Save) -> OwnStats {
        OwnStats((FIRST_AEON..CHARACTER_COUNT).map(|ch| (0..BASE_STATS.len()).map(|i| Own::read(save, ch, i)).collect()).collect())
    }

    fn get(&self, ch: usize, stat: &Stat) -> Option<Own> {
        let i = BASE_STATS.iter().position(|s| s == stat)?;
        self.0.get(ch.checked_sub(FIRST_AEON)?)?.get(i).copied()
    }

    /// The stat with this bonus, up to the game's limit. `None` if the save doesn't say, or for anyone but an aeon.
    pub fn total(&self, ch: usize, stat: &Stat, bonus: u32) -> Option<u32> {
        match self.get(ch, stat)? {
            Own::Known(own) => Some(own.saturating_add(bonus).min(stat.max)),
            Own::AtLeast(own) => (own.saturating_add(bonus) >= stat.max).then_some(stat.max),
        }
    }

    /// The bonus that brings the stat exactly to the game's limit. `None` if the save doesn't say.
    pub fn full_bonus(&self, ch: usize, stat: &Stat) -> Option<u32> {
        match self.get(ch, stat)? {
            Own::Known(own) => Some(stat.max.saturating_sub(own)),
            Own::AtLeast(_) => None,
        }
    }

    /// The highest bonus the editor accepts: any more is over the game's limit for sure.
    pub fn limit(&self, ch: usize, stat: &Stat) -> u32 {
        stat.max.saturating_sub(self.get(ch, stat).map_or(0, Own::least))
    }
}

/// Set an aeon's bonus, at most `OwnStats::limit`, and the stored total with it if it is known. The game writes both too.
pub fn write_bonus(save: &mut Save, own: &OwnStats, ch: usize, stat: &Stat, bonus: u32) -> Result<(), String> {
    let bonus = edit::write_stat(save, stat, ch, bonus.min(own.limit(ch, stat)))?;
    if let Some(total) = own.total(ch, stat, bonus) {
        edit::write_stat(save, &total_stat(stat), ch, total)?;
    }
    Ok(())
}

const YUNA: usize = 1;

/// Whether Yuna's stats were raised since the game last worked out the totals. The aeons' own stats will go up with
/// hers the next time it does, so what the save says about them is too low.
pub fn yuna_raised(save: &Save) -> bool {
    BASE_STATS[2..].iter().any(|stat| {
        let read = |s: &Stat| edit::read_stat(save, s, YUNA).unwrap_or(0);
        (read(stat) + stat_caps::sphere_bonus(save, YUNA, stat.label)).min(stat.max) > read(&total_stat(stat))
    })
}

/// Raise every bonus of an aeon to the game's limit and no further. Where the save doesn't say how much that is,
/// the bonus stays: the total is at the limit already. They all stay while `yuna_raised`.
pub fn max_bonuses(save: &mut Save, ch: usize) -> Result<(), String> {
    if yuna_raised(save) {
        return Ok(());
    }
    let own = OwnStats::read(save);
    for stat in BASE_STATS {
        if let Some(full) = own.full_bonus(ch, stat) {
            write_bonus(save, &own, ch, stat, full)?;
        }
    }
    Ok(())
}

/// A bonus that takes a stat over the game's limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooHigh {
    pub ch: usize,
    pub stat: &'static Stat,
    pub bonus: u32,
    /// The bonus that just reaches the limit, if the save tells.
    pub full: Option<u32>,
}

/// Every bonus that is over the game's limit for sure.
pub fn too_high(save: &Save) -> Vec<TooHigh> {
    let own = OwnStats::read(save);
    let each = (FIRST_AEON..CHARACTER_COUNT).flat_map(|ch| BASE_STATS.iter().map(move |stat| (ch, stat)));
    each.filter_map(|(ch, stat)| {
        let bonus = edit::read_stat(save, stat, ch).ok()?;
        (bonus > own.limit(ch, stat)).then(|| TooHigh { ch, stat, bonus, full: own.full_bonus(ch, stat) })
    })
    .collect()
}

/// Lower the bonuses that are `too_high`: to what just reaches the limit, or to 0 where the save doesn't tell, so that the
/// game stores the aeon's own stat again. Returns what they were.
pub fn fix(save: &mut Save) -> Result<Vec<TooHigh>, String> {
    let (own, list) = (OwnStats::read(save), too_high(save));
    for t in &list {
        write_bonus(save, &own, t.ch, t.stat, t.full.unwrap_or(0))?;
    }
    Ok(list)
}

/// The aeons with a bonus on a stat that is stored at the limit, but isn't `too_high` for sure. Their own stats grow, so the
/// bonus can be more than is needed by now, and the save doesn't show it. While `yuna_raised`, any bonus can be.
pub fn may_have_outgrown(save: &Save) -> Vec<usize> {
    let sure = too_high(save);
    let raised = yuna_raised(save);
    let capped = |ch: usize, stat: &Stat| edit::read_stat(save, stat, ch).is_ok_and(|b| b > 0) && (raised || edit::read_stat(save, &total_stat(stat), ch) == Ok(stat.max));
    (FIRST_AEON..CHARACTER_COUNT).filter(|&ch| BASE_STATS.iter().any(|s| capped(ch, s) && !sure.iter().any(|t| t.ch == ch && t.stat == s))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{early, later, save};

    const VALEFOR: usize = FIRST_AEON;

    /// The edit gives the same stat bytes as the game did.
    #[test]
    fn a_bonus_is_written_like_the_game_does() {
        let (mut s, after) = (save(crate::fixtures::AEON_SOUL_BEFORE), save(crate::fixtures::AEON_SOUL_AFTER));
        let strength = &BASE_STATS[2];
        let own = OwnStats::read(&s);
        write_bonus(&mut s, &own, VALEFOR, strength, 1).unwrap();
        let block = |s: &Save| s.get(edit::char_offset(22032, VALEFOR), 148).unwrap().to_vec();
        assert_eq!(block(&s), block(&after));
        assert_eq!(own.total(VALEFOR, strength, 1), Some(19));
        assert_eq!(own, OwnStats::read(&after), "the bonus doesn't count as the aeon's own");
    }

    #[test]
    fn totals_follow_the_bonus_and_come_back() {
        for start in [early(), later()] {
            assert_eq!((too_high(&start), may_have_outgrown(&start)), (vec![], vec![]));
            let own = OwnStats::read(&start);
            for ch in FIRST_AEON..CHARACTER_COUNT {
                let mut s = start.clone();
                for stat in BASE_STATS {
                    let total = |s: &Save| edit::read_stat(s, &total_stat(stat), ch).unwrap();
                    let was = total(&start);
                    assert_eq!(own.total(ch, stat, 0), Some(was));
                    write_bonus(&mut s, &own, ch, stat, 7).unwrap();
                    assert_eq!(total(&s), was + 7);
                    assert_eq!(OwnStats::read(&s), own, "read back from the edited save");
                    write_bonus(&mut s, &own, ch, stat, u32::MAX).unwrap();
                    assert_eq!((edit::read_stat(&s, stat, ch), total(&s)), (Ok(stat.max - was), stat.max), "stops at the limit");
                    write_bonus(&mut s, &own, ch, stat, 0).unwrap();
                }
                assert!(s.buf == start.buf);
            }
        }
        assert_eq!(OwnStats::read(&later()).total(0, &BASE_STATS[2], 0), None, "Tidus has real base stats");
    }

    #[test]
    fn maxed_bonuses_reach_the_limit_exactly() {
        for start in [early(), later(), save(crate::fixtures::AEON_SOUL_AFTER)] {
            let (own, mut s) = (OwnStats::read(&start), start.clone());
            for ch in FIRST_AEON..CHARACTER_COUNT {
                max_bonuses(&mut s, ch).unwrap();
                for stat in BASE_STATS {
                    let bonus = edit::read_stat(&s, stat, ch).unwrap();
                    assert_eq!(own.get(ch, stat).unwrap().least() + bonus, stat.max);
                    assert_eq!(edit::read_stat(&s, &total_stat(stat), ch), Ok(stat.max));
                }
            }
            assert_eq!(too_high(&s), []);
            assert_eq!(may_have_outgrown(&s).len(), 10, "only a later look at the aeon's own stats can tell");
            let once = s.buf.clone();
            (FIRST_AEON..CHARACTER_COUNT).for_each(|ch| max_bonuses(&mut s, ch).unwrap());
            assert!(s.buf == once, "a second time changes nothing");
        }
    }

    /// Aeons get stronger with Yuna, so a bonus worked out from their old stats would be too high.
    #[test]
    fn a_raised_yuna_leaves_the_bonuses_alone() {
        for start in [early(), later(), save(crate::fixtures::AEON_SOUL_BEFORE), save(crate::fixtures::AEON_SOUL_AFTER)] {
            assert!(!yuna_raised(&start));
            let mut s = start.clone();
            (0..CHARACTER_COUNT).for_each(|ch| crate::actions::max_stats(&mut s, ch).unwrap());
            assert!(yuna_raised(&s));
            for ch in FIRST_AEON..CHARACTER_COUNT {
                for stat in BASE_STATS {
                    assert_eq!(edit::read_stat(&s, stat, ch), edit::read_stat(&start, stat, ch));
                }
            }
            // The game has stored the new totals: Strength at the limit without a bonus, Defense not.
            for stat in &BASE_STATS[2..] {
                edit::write_stat(&mut s, &total_stat(stat), YUNA, stat.max).unwrap();
            }
            let (strength, defense) = (&BASE_STATS[2], &BASE_STATS[3]);
            for (stat, total) in [(strength, 255), (defense, 200)] {
                edit::write_stat(&mut s, stat, VALEFOR, 0).unwrap();
                edit::write_stat(&mut s, &total_stat(stat), VALEFOR, total).unwrap();
            }
            max_bonuses(&mut s, VALEFOR).unwrap();
            assert_eq!((edit::read_stat(&s, strength, VALEFOR), edit::read_stat(&s, defense, VALEFOR)), (Ok(0), Ok(55)));
        }
    }

    /// The full limit as the bonus, which Max Stats used to write, before and after the game has stored the total.
    #[test]
    fn a_full_bonus_is_too_high() {
        let strength = &BASE_STATS[2];
        let at = |s: &Save| (edit::read_stat(s, strength, VALEFOR).unwrap(), edit::read_stat(s, &total_stat(strength), VALEFOR).unwrap());
        // Valefor's own Strength is 36. The stored total is still that, so the fix is exact.
        let mut s = later();
        edit::write_stat(&mut s, strength, VALEFOR, 255).unwrap();
        assert_eq!(too_high(&s), [TooHigh { ch: VALEFOR, stat: strength, bonus: 255, full: Some(219) }]);
        fix(&mut s).unwrap();
        assert_eq!((at(&s), too_high(&s)), ((219, 255), vec![]));

        // The game has cut the total off at 255, which hides the 36.
        let mut s = later();
        edit::write_stat(&mut s, strength, VALEFOR, 255).unwrap();
        edit::write_stat(&mut s, &total_stat(strength), VALEFOR, 255).unwrap();
        assert_eq!(too_high(&s), [TooHigh { ch: VALEFOR, stat: strength, bonus: 255, full: None }]);
        let before = s.buf.clone();
        max_bonuses(&mut s, VALEFOR).unwrap();
        assert_eq!(at(&s), (255, 255), "Max Stats doesn't guess");
        s.buf = before;
        fix(&mut s).unwrap();
        assert_eq!((at(&s).0, too_high(&s)), (0, vec![]));
        assert_eq!(OwnStats::read(&s).limit(VALEFOR, strength), 0, "no new bonus until the game has stored the 36 again");
        // Played once with no bonus, the save has it again.
        edit::write_stat(&mut s, &total_stat(strength), VALEFOR, 36).unwrap();
        max_bonuses(&mut s, VALEFOR).unwrap();
        assert_eq!(at(&s), (219, 255));
    }
}
