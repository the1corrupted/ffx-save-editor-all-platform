//! An aeon's stats. The game works them out from Yuna's stats and the number of battles, and adds what
//! the player gave the aeon with Aeon's Soul. Where the other characters have their base stats, an aeon has
//! only that bonus, and the stat itself is stored a second time as a total.
//!
//! Verified with one save before and after a single use on Valefor's Strength
//! (`tests/fixtures/aeon_soul_*`): bonus 0 to 1, total 18 to 19. The other nine are taken to work the same way.

use crate::edit::{self, Stat, BASE_STATS, CHARACTER_COUNT, FIRST_AEON};
use crate::save::Save;
use crate::stat_caps::{MAX_HP, MAX_MP};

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

/// What an aeon has of a stat without the bonus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Own {
    Known(u32),
    /// The save doesn't say, only that it is this or more: the total was cut off at the limit, or is older than the bonus.
    AtLeast(u32),
}

/// What every aeon has without the bonuses, read from the totals before anything is edited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnStats(Vec<Vec<Own>>);

impl OwnStats {
    pub fn read(save: &Save) -> OwnStats {
        let own = |ch: usize, stat: &Stat| {
            let read = |s: &Stat| edit::read_stat(save, s, ch).unwrap_or(0);
            let (bonus, total) = (read(stat), read(&total_stat(stat)));
            match total.checked_sub(bonus) {
                Some(own) if total < stat.max || bonus == 0 => Own::Known(own),
                own => Own::AtLeast(own.unwrap_or(0)),
            }
        };
        OwnStats((FIRST_AEON..CHARACTER_COUNT).map(|ch| BASE_STATS.iter().map(|s| own(ch, s)).collect()).collect())
    }

    /// The stat with this bonus, up to the game's limit. `None` if the save doesn't say, or for anyone but an aeon.
    pub fn total(&self, ch: usize, stat: &Stat, bonus: u32) -> Option<u32> {
        let i = BASE_STATS.iter().position(|s| s == stat)?;
        match *self.0.get(ch.checked_sub(FIRST_AEON)?)?.get(i)? {
            Own::Known(own) => Some((own + bonus).min(stat.max)),
            Own::AtLeast(own) => (own + bonus >= stat.max).then_some(stat.max),
        }
    }
}

/// Set an aeon's bonus, and the stored total with it if it is known. The game writes both too.
pub fn write_bonus(save: &mut Save, own: &OwnStats, ch: usize, stat: &Stat, bonus: u32) -> Result<(), String> {
    let bonus = edit::write_stat(save, stat, ch, bonus)?;
    if let Some(total) = own.total(ch, stat, bonus) {
        edit::write_stat(save, &total_stat(stat), ch, total)?;
    }
    Ok(())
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
            let own = OwnStats::read(&start);
            for ch in FIRST_AEON..CHARACTER_COUNT {
                let mut s = start.clone();
                for stat in BASE_STATS {
                    let total = |s: &Save| edit::read_stat(s, &total_stat(stat), ch).unwrap();
                    let was = total(&start);
                    assert_eq!(own.total(ch, stat, 0), Some(was));
                    write_bonus(&mut s, &own, ch, stat, 7).unwrap();
                    assert_eq!(total(&s), was + 7);
                    write_bonus(&mut s, &own, ch, stat, u32::MAX).unwrap();
                    assert_eq!(total(&s), stat.max);
                    write_bonus(&mut s, &own, ch, stat, 0).unwrap();
                }
                assert!(s.buf == start.buf);
            }
        }
        assert_eq!(OwnStats::read(&later()).total(0, &BASE_STATS[2], 0), None, "Tidus has real base stats");
    }

    /// A total that is older than the bonus, or cut off at the limit, doesn't give the aeon's own part.
    #[test]
    fn unknown_totals_are_not_made_up() {
        let strength = &BASE_STATS[2];
        for total in [18, 255] {
            let mut s = later();
            edit::write_stat(&mut s, strength, VALEFOR, 100).unwrap();
            edit::write_stat(&mut s, &total_stat(strength), VALEFOR, total).unwrap();
            let own = OwnStats::read(&s);
            assert_eq!(own.total(VALEFOR, strength, 50), None);
            assert_eq!(own.total(VALEFOR, strength, 255), Some(255));
            assert_eq!(own.total(VALEFOR, strength, 100), (total == 255).then_some(255));
            write_bonus(&mut s, &own, VALEFOR, strength, 50).unwrap();
            assert_eq!(edit::read_stat(&s, &total_stat(strength), VALEFOR), Ok(total), "left alone");
        }
    }
}
