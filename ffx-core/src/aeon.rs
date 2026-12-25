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
use crate::stat_caps::{self, MAX_HP, MAX_MP};

/// Strength to Accuracy are stored again this many bytes later, with everything added.
const TOTAL_AFTER: usize = 35;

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
    let sum = yuna[0] / 100 + yuna[1] / 10 + yuna[2..].iter().sum::<u32>();
    std::array::from_fn(|i| {
        let (percent, part) = shares[i];
        yuna[i] * percent / 100
            + match i {
                0 => sum * part,
                1 => sum * part / 10,
                _ => sum / part,
            }
    })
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
        let battles = save.uint(BATTLES_FOUGHT, 4).unwrap_or(0);
        let least = AT_LEAST.iter().rev().find(|(from, _)| battles >= *from).map_or(AT_LEAST[0].1, |r| r.1);
        OwnStats(SHARES.map(|shares| {
            let (a, b) = (from_yuna(&hers, &shares), from_yuna(&least, &shares));
            let mut own = [yuna[LUCK]; 10];
            for (n, &i) in IN_TABLES.iter().enumerate() {
                own[i] = a[n].max(b[n]).min(BASE_STATS[i].max);
            }
            own
        }))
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

/// Set an aeon's bonus, at most `OwnStats::limit`, and the stored total with it. The game writes both too.
pub fn write_bonus(save: &mut Save, own: &OwnStats, ch: usize, stat: &Stat, bonus: u32) -> Result<(), String> {
    let bonus = edit::write_stat(save, stat, ch, bonus.min(own.limit(ch, stat)))?;
    if let Some(total) = own.total(ch, stat, bonus) {
        edit::write_stat(save, &total_stat(stat), ch, total)?;
    }
    Ok(())
}

/// Set a stat typed in or cloned: an aeon's base stat is the bonus, with the total that goes with it.
pub fn set_stat(save: &mut Save, own: &OwnStats, ch: usize, stat: &Stat, v: u32) -> Result<(), String> {
    if ch >= FIRST_AEON && BASE_STATS.contains(stat) { write_bonus(save, own, ch, stat, v) } else { edit::write_stat(save, stat, ch, v).map(drop) }
}

/// Bring every bonus of an aeon to the game's limit and no further.
pub fn max_bonuses(save: &mut Save, ch: usize) -> Result<(), String> {
    let own = OwnStats::read(save);
    BASE_STATS.iter().try_for_each(|stat| write_bonus(save, &own, ch, stat, own.limit(ch, stat)))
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

/// The commands each character has used in battle, one bit for each.
pub(crate) const COMMANDS_USED: usize = 24692;
const COMMANDS_LEN: usize = 44;
/// The command "Summon Aeon", which the aeon itself uses when it arrives.
const SUMMON: usize = 256;

/// The byte and bit that say an aeon was summoned before. Without it the game plays the long summoning animation.
/// `None` for anyone else. The Magus Sisters come with one summon, and the game keeps it with Cindy alone: in a
/// developer save where Mindy had fought, only Cindy had the bit.
pub fn summoned_flag(ch: usize) -> Option<(usize, usize)> {
    let keeper = ch.min(CINDY);
    (FIRST_AEON..CHARACTER_COUNT).contains(&ch).then_some((COMMANDS_USED + COMMANDS_LEN * keeper + SUMMON / 8, SUMMON % 8))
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
mod tests {
    use super::*;
    use crate::edit::VALEFOR;
    use crate::fixtures::{early, later, save};

    const BAHAMUT: usize = FIRST_AEON + 4;

    fn real_saves() -> Vec<Save> {
        use crate::fixtures::*;
        let mut all = vec![early(), later()];
        all.extend([AEON_SOUL_BEFORE, AEON_SOUL_AFTER, KEYSPHERE_BEFORE, KEYSPHERE_AFTER].map(save));
        all
    }

    /// The places tested in the game are Ifrit's and Ixion's.
    #[test]
    fn each_aeon_has_a_summoned_flag_and_the_sisters_share_one() {
        assert_eq!([9, 10].map(summoned_flag), [Some((25120, 0)), Some((25164, 0))]);
        assert_eq!([CINDY, CINDY + 1, CINDY + 2].map(summoned_flag), [Some((25384, 0)); 3]);
        assert!((0..FIRST_AEON).chain([CHARACTER_COUNT]).all(|ch| summoned_flag(ch).is_none()));
        // In this save only Valefor has been summoned.
        let mut s = later();
        assert!((FIRST_AEON..CHARACTER_COUNT).all(|ch| summoned_before(&s, ch) == Ok(ch == VALEFOR)));
        set_summoned_before(&mut s, CINDY + 2, true).unwrap();
        assert!((CINDY..CHARACTER_COUNT).all(|ch| summoned_before(&s, ch) == Ok(true)));
        set_summoned_before(&mut s, CINDY, false).unwrap();
        assert!(s.buf == later().buf, "nothing else changes");
        assert!(set_summoned_before(&mut s, YUNA, true).is_err());
    }

    /// Whatever the save had, a Chapter Skip keeps it for every aeon, also with everything it can add. So does New Game+.
    #[test]
    fn a_chapter_skip_keeps_who_was_summoned() {
        use crate::{chapter, new_save, sphere::Grid};
        let all = |s: &Save| s.buf[COMMANDS_USED..COMMANDS_USED + COMMANDS_LEN * CHARACTER_COUNT].to_vec();
        let chapters = chapter::all();
        for start in [new_save::build(Grid::Standard).unwrap(), new_save::build(Grid::Expert).unwrap(), later()] {
            for flip in [false, true] {
                let mut start = start.clone();
                for ch in (FIRST_AEON..=CINDY).filter(|_| flip) {
                    let on = summoned_before(&start, ch).unwrap();
                    set_summoned_before(&mut start, ch, !on).unwrap();
                }
                for (i, c) in chapters.iter().enumerate() {
                    let mut s = start.clone();
                    c.apply(&mut s);
                    assert!(all(&s) == all(&start), "chapter {}", c.number);
                    c.catch_up(&s).give(&mut s).unwrap();
                    c.shortfall(&s).give(&mut s).unwrap();
                    // Auto-build is slow, so not at every chapter.
                    if i % 20 == 6 {
                        c.auto_build(&s).unwrap().apply(&mut s).unwrap();
                    }
                    assert!(all(&s) == all(&start), "chapter {} with additions", c.number);
                }
                let mut s = start.clone();
                chapter::new_game_plus(&mut s).unwrap();
                assert!(all(&s) == all(&start));
            }
        }
    }

    /// A generated save has nobody summoned yet.
    #[test]
    fn nobody_was_summoned_in_a_new_save() {
        for grid in [crate::sphere::Grid::Standard, crate::sphere::Grid::Expert] {
            let s = crate::new_save::build(grid).unwrap();
            assert!((FIRST_AEON..CHARACTER_COUNT).all(|ch| summoned_before(&s, ch) == Ok(false)));
        }
    }

    /// The edit gives the same stat bytes as the game did.
    #[test]
    fn a_bonus_is_written_like_the_game_does() {
        let (mut s, after) = (save(crate::fixtures::AEON_SOUL_BEFORE), save(crate::fixtures::AEON_SOUL_AFTER));
        let strength = &edit::STRENGTH;
        let own = OwnStats::read(&s);
        write_bonus(&mut s, &own, VALEFOR, strength, 1).unwrap();
        let block = |s: &Save| s.get(edit::char_offset(22032, VALEFOR), 148).unwrap().to_vec();
        assert_eq!(block(&s), block(&after));
        assert_eq!((own.base(VALEFOR, strength), own.total(VALEFOR, strength, 1)), (Some(18), Some(19)));
    }

    #[test]
    fn the_formula_gives_what_the_game_stored() {
        for s in real_saves() {
            let own = OwnStats::read(&s);
            for ch in FIRST_AEON..CHARACTER_COUNT {
                for stat in BASE_STATS {
                    let bonus = edit::read_stat(&s, stat, ch).unwrap();
                    assert_eq!(own.total(ch, stat, bonus), edit::read_stat(&s, &total_stat(stat), ch).ok(), "{} of {ch}", stat.label);
                }
            }
            assert_eq!(too_high(&s), []);
        }
        assert_eq!(OwnStats::read(&later()).total(0, &edit::STRENGTH, 0), None, "Tidus has real base stats");
    }

    /// What the game's status screens showed for a much stronger Yuna and edited bonuses.
    #[test]
    fn the_formula_gives_what_the_game_showed() {
        let mut s = early();
        s.set_uint(BATTLES_FOUGHT, 4, 678).unwrap();
        for (stat, total) in BASE_STATS.iter().zip([9975, 994, 7, 17, 168, 141, 156, 43, 142, 3]) {
            let nodes = stat_caps::sphere_bonus(&s, YUNA, stat);
            edit::write_stat(&mut s, stat, YUNA, total - nodes).unwrap();
        }
        let shown = [
            (VALEFOR, [1000, 100, 11, 12, 13, 14, 15, 16, 17, 18], [7987, 305, 133, 186, 192, 182, 134, 59, 122, 65]),
            (BAHAMUT, [0, 0, 200, 0, 0, 0, 0, 0, 0, 0], [15799, 298, 255, 172, 154, 210, 119, 43, 112, 47]),
        ];
        let own = OwnStats::read(&s);
        for (ch, bonuses, totals) in shown {
            for ((stat, bonus), total) in BASE_STATS.iter().zip(bonuses).zip(totals) {
                assert_eq!(own.total(ch, stat, bonus), Some(total), "{} of {ch}", stat.label);
                edit::write_stat(&mut s, stat, ch, bonus).unwrap();
            }
            assert_eq!(stat_caps::maximum(&s, ch), Ok((totals[0], totals[1])));
        }
        // The aeon list, which shows only the most HP and MP. Ifrit had 5000 HP and Shiva 200 MP as a bonus, Valefor 1000 and 100.
        let bonuses = [(1000, 100), (5000, 0), (0, 0), (0, 200), (0, 0), (0, 0), (0, 0), (0, 0), (0, 0), (0, 0)];
        let listed = [
            (7987, 305), (16142, 195), (10478, 215), (8982, 435), (15799, 298),
            (18626, 371), (9283, 0), (32260, 427), (26606, 298), (19122, 530),
        ];
        for (ch, ((hp, mp), most)) in (FIRST_AEON..).zip(bonuses.into_iter().zip(listed)) {
            assert_eq!((own.total(ch, &edit::BASE_HP, hp), own.total(ch, &edit::BASE_MP, mp)), (Some(most.0), Some(most.1)), "{ch}");
        }
        let strength = &edit::STRENGTH;
        assert_eq!(own.base(BAHAMUT, strength), Some(129));
        assert_eq!(too_high(&s), [TooHigh { ch: BAHAMUT, stat: strength, bonus: 200, full: 126 }]);
        fix(&mut s).unwrap();
        assert_eq!((edit::read_stat(&s, strength, BAHAMUT), too_high(&s)), (Ok(126), vec![]));
        assert_eq!(edit::read_stat(&s, &total_stat(strength), BAHAMUT), Ok(255));
    }

    /// What a PS2 save stores: Yuna wears HP +45% there, and the aeons go by her 8,875 HP without it.
    #[test]
    fn hp_from_yunas_armor_does_not_count() {
        let mut s = later();
        s.set_uint(BATTLES_FOUGHT, 4, 1245).unwrap();
        for (stat, total) in BASE_STATS.iter().zip([8875, 734, 42, 68, 87, 74, 71, 18, 94, 25]) {
            let nodes = stat_caps::sphere_bonus(&s, YUNA, stat);
            edit::write_stat(&mut s, stat, YUNA, total - nodes).unwrap();
        }
        let base = edit::read_stat(&s, &BASE_HP, YUNA).unwrap();
        assert_eq!(stat_caps::total(&s, YUNA, &BASE_HP, base).map(|t| t.percent), Some(5), "she wears HP +5% here");
        let own = OwnStats::read(&s);
        // HP, MP, Strength, Defense, Magic, Magic Defense, Agility, Luck, Evasion and Accuracy, less the bonuses.
        let stored = [
            [5507, 153, 113, 158, 95, 94, 66, 18, 72, 81],
            [9322, 146, 121, 239, 96, 84, 59, 18, 36, 81],
            [8613, 160, 130, 192, 94, 116, 52, 18, 41, 93],
            [7282, 175, 127, 115, 109, 98, 98, 18, 108, 81],
            [13229, 222, 155, 239, 80, 125, 66, 18, 78, 81],
            [15626, 277, 241, 192, 111, 94, 59, 18, 78, 81],
            [7195, 0, 203, 247, 79, 94, 59, 18, 200, 137],
            [27520, 318, 199, 255, 97, 125, 66, 18, 78, 81],
            [22726, 222, 255, 225, 110, 125, 66, 18, 68, 98],
            [16422, 394, 155, 198, 128, 125, 80, 18, 87, 91],
        ];
        assert_eq!(own.0, stored);
    }

    /// The last use of Aeon's Soul can go past the limit in normal play. A whole use more can't be.
    #[test]
    fn a_bonus_over_by_less_than_one_use_is_fine() {
        let mut s = later();
        let own = OwnStats::read(&s);
        for (stat, extra) in [(&BASE_HP, 99), (&BASE_MP, 9), (&edit::STRENGTH, 0)] {
            let full = own.limit(VALEFOR, stat);
            edit::write_stat(&mut s, stat, VALEFOR, full + extra).unwrap();
            assert_eq!(too_high(&s), [], "{}", stat.label);
            edit::write_stat(&mut s, stat, VALEFOR, full + extra + 1).unwrap();
            assert_eq!(too_high(&s), [TooHigh { ch: VALEFOR, stat, bonus: full + extra + 1, full }]);
            fix(&mut s).unwrap();
            assert_eq!((edit::read_stat(&s, stat, VALEFOR), too_high(&s)), (Ok(full), vec![]));
        }
    }

    #[test]
    fn bonuses_stop_at_the_limit_and_come_back() {
        for start in real_saves() {
            let own = OwnStats::read(&start);
            let mut s = start.clone();
            for ch in FIRST_AEON..CHARACTER_COUNT {
                for stat in BASE_STATS {
                    let at = |s: &Save| (edit::read_stat(s, stat, ch).unwrap(), edit::read_stat(s, &total_stat(stat), ch).unwrap());
                    let (was, base) = (at(&start), own.base(ch, stat).unwrap());
                    write_bonus(&mut s, &own, ch, stat, u32::MAX).unwrap();
                    assert_eq!(at(&s), (stat.max - base, stat.max));
                    assert_eq!(OwnStats::read(&s), own, "a bonus doesn't count as the aeon's own");
                    write_bonus(&mut s, &own, ch, stat, was.0).unwrap();
                }
            }
            assert!(s.buf == start.buf);
        }
    }

    /// Max Stats goes by Yuna as she is now, not by the totals from the last time the game was played.
    #[test]
    fn maxed_bonuses_count_on_a_raised_yuna() {
        for start in real_saves() {
            let mut s = start.clone();
            (0..CHARACTER_COUNT).for_each(|ch| crate::actions::max_stats(&mut s, ch).unwrap());
            let (own, before) = (OwnStats::read(&s), OwnStats::read(&start));
            assert_eq!(own.base(VALEFOR, &edit::LUCK), Some(255), "Yuna's Luck");
            for ch in FIRST_AEON..CHARACTER_COUNT {
                for stat in BASE_STATS {
                    assert!(own.base(ch, stat) >= before.base(ch, stat));
                    assert_eq!(edit::read_stat(&s, stat, ch).unwrap() + own.base(ch, stat).unwrap(), stat.max);
                    assert_eq!(edit::read_stat(&s, &total_stat(stat), ch), Ok(stat.max));
                }
            }
            assert_eq!(too_high(&s), []);
            let once = s.buf.clone();
            (FIRST_AEON..CHARACTER_COUNT).for_each(|ch| max_bonuses(&mut s, ch).unwrap());
            assert!(s.buf == once, "a second time changes nothing");
        }
    }

    /// The table has a row for any number of battles, and more battles never make an aeon weaker.
    #[test]
    fn more_battles_never_hurt() {
        let mut s = early();
        let mut last: Option<OwnStats> = None;
        for battles in (0..=700).chain([999_999_999]) {
            s.set_uint(BATTLES_FOUGHT, 4, battles).unwrap();
            let own = OwnStats::read(&s);
            if let Some(last) = last {
                assert!(own.0.iter().flatten().zip(last.0.iter().flatten()).all(|(now, was)| now >= was), "{battles}");
            }
            last = Some(own);
        }
    }
}
