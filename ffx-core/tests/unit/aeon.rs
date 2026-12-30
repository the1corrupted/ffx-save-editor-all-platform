//! Tests of `ffx-core/src/aeon.rs`.

use super::*;
use crate::edit::VALEFOR;
use crate::tests::fixtures::{early, later, real_saves, save, AEON_SOUL_AFTER, AEON_SOUL_BEFORE};

const BAHAMUT: usize = FIRST_AEON + 4;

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
    assert!(s.bytes() == later().bytes(), "nothing else changes");
    assert!(set_summoned_before(&mut s, YUNA, true).is_err());
}

/// Whatever the save had, a Chapter Skip keeps it for every aeon, also with everything it can add. So does New Game+.
#[test]
fn a_chapter_skip_keeps_who_was_summoned() {
    use crate::{chapter, new_save, sphere::Grid};
    // The commands everyone used, 44 bytes each.
    let all = |s: &Save| s.bytes()[24692..][..44 * CHARACTER_COUNT].to_vec();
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
    let (mut s, after) = (save(AEON_SOUL_BEFORE), save(AEON_SOUL_AFTER));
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
            edit::write_stat(&mut s, &total_stat(stat), ch, total).unwrap();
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
        assert!(s.bytes() == start.bytes());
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
        let once = s.bytes().to_vec();
        (FIRST_AEON..CHARACTER_COUNT).for_each(|ch| max_bonuses(&mut s, ch).unwrap());
        assert!(s.bytes() == once, "a second time changes nothing");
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

/// The parts shown to the user add up to the stat.
#[test]
fn the_origin_adds_up_to_the_stat() {
    let mut weak = later();
    edit::write_stat(&mut weak, &edit::STRENGTH, YUNA, 1).unwrap();
    let mut by_battles = 0;
    for s in [early(), later(), weak] {
        let own = OwnStats::read(&s);
        for ch in FIRST_AEON..CHARACTER_COUNT {
            for stat in BASE_STATS {
                let value = match Origin::read(&s, ch, stat).unwrap() {
                    Origin::Luck(luck) => luck,
                    Origin::Formula { yuna, percent, sum, share, least, .. } => {
                        let hers = yuna * percent / 100 + share.amount(sum);
                        by_battles += u32::from(least > hers);
                        hers.max(least).min(stat.max)
                    }
                };
                assert_eq!(Some(value), own.base(ch, stat), "{} of {ch}", stat.label);
            }
        }
    }
    assert!(by_battles > 0);
    assert_eq!(Origin::read(&later(), 0, &edit::STRENGTH), None, "Tidus has real base stats");
}

/// The stored total without the bonus.
fn stored_base(s: &Save, ch: usize, stat: &Stat) -> u32 {
    edit::read_stat(s, &total_stat(stat), ch).unwrap() - edit::read_stat(s, stat, ch).unwrap()
}

/// A base goes into the save as typed, above or below what the game works out, and stops where the total does. The bonus is left alone.
#[test]
fn an_edited_base_is_stored_as_it_is() {
    let start = later();
    let own = OwnStats::read(&start);
    for (stat, bonus, wanted, want) in [(&edit::STRENGTH, 5, 200, 200), (&edit::STRENGTH, 5, 1, 1), (&edit::STRENGTH, 0, 0, 0), (&edit::STRENGTH, 5, 9999, 250), (&BASE_HP, 300, 50000, 50000), (&BASE_MP, 0, 7, 7)] {
        let mut s = start.clone();
        write_bonus(&mut s, &own, VALEFOR, stat, bonus).unwrap();
        assert_eq!(OwnStats::as_stored(&s), own, "nothing typed yet");
        set_base(&mut s, VALEFOR, stat, wanted).unwrap();
        assert_eq!((edit::read_stat(&s, stat, VALEFOR), stored_base(&s, VALEFOR, stat)), (Ok(bonus), want));
        assert_eq!((OwnStats::read(&s), OwnStats::as_stored(&s).base(VALEFOR, stat)), (own.clone(), Some(want)));
        // It stays when the bonus is edited, with either view of the base.
        for view in [OwnStats::read(&s), OwnStats::as_stored(&s)] {
            let mut s = s.clone();
            write_bonus(&mut s, &view, VALEFOR, stat, 2).unwrap();
            assert_eq!((edit::read_stat(&s, stat, VALEFOR), stored_base(&s, VALEFOR, stat)), (Ok(2), want));
        }
        // Filling up HP and MP leaves it too. Only Max Stats sets everything.
        stat_caps::fill(&mut s, VALEFOR).unwrap();
        assert_eq!(stored_base(&s, VALEFOR, stat), want);
        max_bonuses(&mut s, VALEFOR).unwrap();
        assert_eq!(OwnStats::as_stored(&s), own);
    }
    assert!(set_base(&mut start.clone(), 0, &edit::STRENGTH, 10).is_err(), "Tidus has real base stats");
}

/// The stored totals go along with Yuna and the battles, except for a base that was typed in.
#[test]
fn stored_totals_follow_yuna() {
    let mut start = later();
    set_base(&mut start, BAHAMUT, &edit::STRENGTH, 200).unwrap();
    let edits: [fn(&mut Save); 2] = [|s| edit::write_stat(s, &edit::STRENGTH, YUNA, 150).map(drop).unwrap(), |s| s.set_uint(BATTLES_FOUGHT, 4, 600).unwrap()];
    for edit in edits {
        let mut s = start.clone();
        edit(&mut s);
        let own = OwnStats::read(&s);
        assert_ne!(own, OwnStats::read(&start));
        follow_yuna(&start, &mut s).unwrap();
        for ch in FIRST_AEON..CHARACTER_COUNT {
            for stat in BASE_STATS {
                let want = if (ch, stat) == (BAHAMUT, &edit::STRENGTH) { Some(200) } else { own.base(ch, stat) };
                assert_eq!(Some(stored_base(&s, ch, stat)), want, "{} of {ch}", stat.label);
            }
        }
    }
    let mut s = start.clone();
    follow_yuna(&start, &mut s).unwrap();
    assert!(s.bytes() == start.bytes());
}
