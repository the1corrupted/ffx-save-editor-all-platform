//! Tests of `ffx-core/src/chapter.rs`.

use super::*;
use crate::tests::fixtures::{changed, early, later};
use crate::misc::{character_name, name_offset, set_character_name, NAME_SLOT};

fn at(number: usize, save: Save) -> Chapter {
    Chapter { number, bonus: false, save, goal: Goal::default(), minutes: 0 }
}

/// A stand-in chapter, with a different value in every byte that matters.
fn chapter(story: u32) -> Chapter {
    let mut s = later();
    for b in s.bytes_mut()[64..].iter_mut() {
        *b = b.wrapping_add(1);
    }
    s.set_uint(STORY, 2, story).unwrap();
    at(1, s)
}

#[test]
fn finds_the_chapter_a_save_is_at() {
    let save_at = |story: u32, room: u32, flag: u8| {
        let mut s = later();
        s.set_uint(STORY, 2, story).unwrap();
        s.set_uint(ROOM, 2, room).unwrap();
        s.bytes_mut()[FLAGS.start + 500..][..10].fill(flag);
        s
    };
    let list: Vec<Chapter> = [(100, 5, 0), (200, 6, 0), (200, 7, 1), (200, 7, 2), (300, 7, 0)]
        .into_iter()
        .map(|(story, room, flag)| at(0, save_at(story, room, flag)))
        .collect();
    let find = |story, room, flag| closest(&list, &save_at(story, room, flag));
    assert_eq!(find(100, 5, 0), Some(0));
    assert_eq!(find(199, 99, 0), Some(0), "200 isn't reached yet, although it is closer");
    assert_eq!(find(199, 6, 0), Some(1), "but it is if the save is in its room already");
    assert_eq!(find(299, 7, 1), Some(2), "unless the last one is in that room too");
    assert_eq!(find(250, 6, 2), Some(1), "the room comes before the flags");
    assert_eq!((find(200, 7, 1), find(200, 7, 2)), (Some(2), Some(3)), "the flags tell them apart");
    assert_eq!(find(200, 99, 2), Some(3), "in none of the rooms");
    assert_eq!(find(9999, 5, 0), Some(4));
    assert_eq!(find(20, 5, 0), Some(0), "before the first");
    assert_eq!(closest(&[], &later()), None);
}

#[test]
fn going_back_undoes_the_later_chapter() {
    let (first, second) = (at(1, early()), at(2, later()));
    let mut direct = later();
    direct.bytes_mut()[17616] = 0;
    let mut back = direct.clone();
    let mut ahead = second;
    ahead.save.bytes_mut()[17616] = 0b10; // a key item from the later chapter
    ahead.apply(&mut back);
    first.apply(&mut back);
    first.apply(&mut direct);
    assert_eq!(back.bytes()[17616] & 0b10, 0b10, "key items stay");
    for i in COMBINED.into_iter().flatten() {
        back.bytes_mut()[i] = direct.bytes()[i];
    }
    assert!(back.bytes() == direct.bytes());
}

#[test]
fn copies_the_place_and_keeps_the_player() {
    let c = at(29, later());
    assert_eq!((c.place(), c.story()), ("Luca", 583));
    let mut s = early();
    c.apply(&mut s);
    assert_eq!((current_place(&s), story(&s)), ("Luca", 583));
    for ch in 0..CHARACTER_COUNT {
        assert_eq!(s.bytes()[activation(ch)], c.save.bytes()[activation(ch)]);
    }
    // Affection, play time, settings, gil, sphere grid, items, equipment, stats, names.
    let mut kept = vec![108..220, 252..256, 15692..15696, 15752..15756, 8748..15692, 16140..17612, 17628..22072, 25484..25844];
    kept.extend((0..CHARACTER_COUNT).map(|c| activation(c) + 1..activation(c) + 140));
    for r in kept {
        assert!(s.bytes()[r.clone()] == early().bytes()[r.clone()], "{r:?}");
    }
}

#[test]
fn blitzball_is_kept_only_after_the_tournament() {
    for (now, to, kept) in [(583, 2400, false), (700, 583, false), (700, 2400, true)] {
        let mut s = later();
        s.set_uint(STORY, 2, now).unwrap();
        let c = chapter(to);
        c.apply(&mut s);
        assert_eq!(s.bytes()[BLITZBALL] == later().bytes()[BLITZBALL], kept, "{now} to {to}");
        assert_eq!(s.bytes()[BLITZBALL] == c.save.bytes()[BLITZBALL], !kept);
    }
}

#[test]
fn key_items_are_never_taken_away() {
    let (c, mut s) = (chapter(2400), later());
    c.apply(&mut s);
    for i in COMBINED.into_iter().flatten() {
        assert_eq!(s.bytes()[i], later().bytes()[i] | c.save.bytes()[i]);
    }
}

#[test]
fn the_built_in_table_is_complete() {
    let all = all();
    assert_eq!(all.iter().map(|c| c.number).collect::<Vec<_>>(), (1..=111).collect::<Vec<_>>());
    assert_eq!(all.iter().filter(|c| c.bonus).map(|c| c.number).collect::<Vec<_>>(), [111]);
    assert!(all[..110].windows(2).all(|w| w[0].story() <= w[1].story() && w[0].goal.level <= w[1].goal.level && w[0].minutes <= w[1].minutes));
    assert!(all.iter().all(|c| c.place() != place(9999)));
    let c = &all[17];
    assert_eq!((c.place(), c.story()), ("Kilika Temple", 333));
    assert_eq!(c.joined(), ["Tidus", "Yuna", "Kimahri", "Wakka", "Lulu", "Valefor"]);
    assert!(all.windows(2).all(|w| w[0].goal.supplies.battles <= w[1].goal.supplies.battles));
    // Every chapter is recognised after skipping to it, and a later one leaves nothing behind.
    for (i, c) in all.iter().enumerate() {
        let mut s = early();
        c.apply(&mut s);
        assert_eq!(closest(&all, &s), Some(i));
        let mut want = c.save.clone();
        keep(&mut want, &early()); // the arena and the temple treasures stay the player's
        assert!(s.bytes()[FLAGS] == want.bytes()[FLAGS]);
    }
}

#[test]
fn the_omega_ruins_come_last() {
    let all = all();
    let c = &all[110];
    assert_eq!((c.place(), c.story(), c.room(), c.play_time().as_str()), ("Omega Ruins", 2970, 258, "70:00"));
    assert!(c.save.airship_destinations_1.0.0[0] >> 2 & 1 == 1, "the airship can go back there");
    assert!(c.joined() == all[104].joined());
    // Only the bytes listed differ from the airship.
    let listed: Vec<usize> = OMEGA_RUINS.iter().flat_map(|&(off, size, _)| off..off + size).collect();
    assert!(changed(&c.save, &all[104].save).iter().all(|i| listed.contains(i)));
    assert!(listed.iter().all(|i| covered().binary_search(i).is_ok()));
    // Saves late in the story aren't taken for it, although its story progress is lower. In the ruins they are.
    let mut s = later();
    for (from, want) in [(104, 104), (105, 105), (109, 109)] {
        all[from].apply(&mut s);
        assert_eq!(closest(&all, &s), Some(want));
        for room in OMEGA_ROOMS {
            let mut there = s.clone();
            there.set_uint(ROOM, 2, room).unwrap();
            assert_eq!(closest(&all, &there), Some(110));
        }
    }
}

/// Everything rises with the battles, from 692 in chapter 110 to 850.
#[test]
fn the_omega_ruins_have_the_strongest_party() {
    let all = all();
    let (last, omega) = (&all[109].goal, &all[110].goal);
    assert_eq!((last.level, last.supplies.battles, last.supplies.gil), (119, 692, 476_275));
    assert_eq!((omega.level, omega.supplies.battles, omega.supplies.gil), (146, 850, 585_019));
    assert_eq!((last.keys, omega.keys), ([12, 17, 18, 1], [14, 20, 22, 1]));
    assert_eq!(last.supplies.items, [0, 78, 34, 98, 18, 46, 21, 45, 22, 26, 7, 38, 75]);
    assert_eq!(omega.supplies.items, [0, 95, 41, 99, 22, 56, 25, 55, 27, 31, 8, 46, 92]);
    assert_eq!(last.joined, omega.joined);
    // Auto-build gets everyone there, with more nodes than at 110.
    for grid in crate::new_save::GRIDS {
        let start = crate::new_save::build(grid).unwrap();
        let [less, more] = [109, 110].map(|i| all[i].auto_build(&start).unwrap().routes);
        for (l, m) in less.iter().zip(&more) {
            assert!(m.used == l.used + 27 && m.left == 0 && m.nodes.len() > l.nodes.len());
        }
    }
}

/// Most values have no known meaning, so a changed one wouldn't be noticed otherwise.
#[test]
fn no_value_in_the_table_was_changed() {
    let expected: Vec<&str> = include_str!("../chapter_checksums.txt").lines().collect();
    let sums = |all: &[Chapter]| all.iter().map(|c| format!("{} {:016x}", c.number, checksum(&c.save, c.minutes, &c.goal))).collect::<Vec<_>>();
    let all = parse(TABLE).unwrap();
    assert_eq!(expected.len(), all.len());
    for (have, want) in sums(&all).iter().zip(&expected) {
        assert_eq!(have, want, "chapter table changed; restore src/chapters.txt");
    }
    // Any single byte a skip covers would be caught.
    let c = &all[17];
    for i in covered() {
        let mut s = c.save.clone();
        s.bytes_mut()[i] ^= 1;
        assert_ne!(checksum(&s, c.minutes, &c.goal), checksum(&c.save, c.minutes, &c.goal), "{i}");
    }
}

#[test]
fn new_game_plus_starts_the_story_over() {
    use crate::misc_flags::KEY_ITEMS;
    let all = all();
    for from in [early(), later()].into_iter().chain(all.iter().step_by(12).map(|c| {
        let mut s = later();
        c.apply(&mut s);
        s
    })) {
        let mut s = from.clone();
        new_game_plus(&mut s).unwrap();
        assert_eq!((s.uint(ROOM, 2).unwrap(), s.bytes()[248], story(&s), current_place(&s)), (132, 0, 0, "Zanarkand Ruins"));
        // What the Java editor's Enable New Game+ cleared.
        assert!([692, 916, 917, 1068, 1071].iter().all(|&o| s.bytes()[o] == 0) && s.bytes()[3387] == 0);
        for (off, bit) in [(561, 5), (568, 0), (1069, 3), (1069, 5), (1069, 7), (1072, 1), (1072, 2), (1073, 3)] {
            assert!(!s.bit(off, bit).unwrap(), "{off}.{bit}");
        }
        // Only Tidus, and no key items but the primers the player had.
        assert_eq!(s.bytes()[PARTY_ORDER_OFFSET..][..3], [0, 255, 255]);
        assert_eq!((0..CHARACTER_COUNT).filter(|&c| s.bit(activation(c), 0).unwrap()).collect::<Vec<_>>(), [0]);
        for (i, f) in KEY_ITEMS.iter().enumerate() {
            let primer = (22..=47).contains(&i);
            assert_eq!(f.is_on(&s).unwrap(), primer && f.is_on(&from).unwrap(), "{}", f.label);
        }
        assert_eq!(s.bytes()[15696..15700], from.bytes()[15696..15700]);
        crate::actions::sync_copies(&mut s).unwrap();
        assert_eq!(s.bytes()[3212] as usize, PRIMERS.iter().filter(|f| f.is_on(&from).unwrap()).count());
        // Nothing outside what a skip covers.
        let covered = covered();
        assert_eq!([6, 11].map(|c| character_name(&s, c).unwrap()), ["????", "????"]);
        let names = [6, 11].map(|c| name_offset(c)..name_offset(c) + NAME_SLOT);
        for i in (0..SAVE_LEN).filter(|i| covered.binary_search(i).is_err() && !names.iter().any(|n| n.contains(i))) {
            assert_eq!(s.bytes()[i], from.bytes()[i], "{i}");
        }
        // What the player is told they keep.
        for f in crate::misc::GENERAL.fields {
            assert_eq!(f.read(&s), f.read(&from), "{}", f.label);
        }
        for ch in 0..CHARACTER_COUNT {
            for st in crate::edit::CHARACTER_STATS.iter().chain(crate::edit::BASE_STATS) {
                let at = char_offset(st.offset, ch);
                assert_eq!(s.uint(at, st.size), from.uint(at, st.size), "{} of {ch}", st.label);
            }
        }
        assert_eq!(crate::edit::inventory(&s).unwrap(), crate::edit::inventory(&from).unwrap());
        // Where the player came from leaves no trace in the story.
        let mut other = early();
        new_game_plus(&mut other).unwrap();
        other.bytes_mut()[3212] = s.bytes()[3212];
        assert!(s.bytes()[FLAGS] == other.bytes()[FLAGS] && s.bytes()[BLITZBALL] == other.bytes()[BLITZBALL]);
        // Doing it twice changes nothing more, and Chapter Skip works from there.
        let mut again = s.clone();
        new_game_plus(&mut again).unwrap();
        crate::actions::sync_copies(&mut again).unwrap();
        assert!(again.bytes() == s.bytes());
        assert_eq!(closest(&all, &s), Some(0));
    }
}

#[test]
fn rikku_and_shiva_are_named_when_the_story_does() {
    let all = all();
    let names = |s: &Save| [6, 11].map(|c| character_name(s, c).unwrap());
    let mut s = early();
    for (number, want) in [(4, ["????", "????"]), (5, ["Rikku", "????"]), (57, ["Rikku", "????"]), (58, ["Rikku", "Shiva"]), (110, ["Rikku", "Shiva"]), (57, ["Rikku", "????"]), (1, ["????", "????"])] {
        let before = s.clone();
        let c = &all[number - 1];
        c.apply(&mut s);
        assert_eq!(names(&s), want, "{number}");
        assert_eq!(c.missing_names(&s), None);
        for ch in 0..CHARACTER_COUNT {
            let slot = name_offset(ch)..name_offset(ch) + NAME_SLOT;
            assert_eq!(s.bytes()[slot.clone()][18..], [1, 1], "still marked as default names");
            assert!([6, 11].contains(&ch) || s.bytes()[slot.clone()] == before.bytes()[slot]);
        }
    }
}

#[test]
fn names_the_player_chose_stay() {
    let all = all();
    let mut s = later();
    set_character_name(&mut s, 6, "Cid").unwrap();
    set_character_name(&mut s, 11, "Icy").unwrap();
    let slots = s.bytes()[name_offset(0)..name_offset(CHARACTER_COUNT)].to_vec();
    for number in [110, 1, 58] {
        all[number - 1].apply(&mut s);
        assert!(s.bytes()[name_offset(0)..name_offset(CHARACTER_COUNT)] == slots);
    }
    new_game_plus(&mut s).unwrap();
    assert!(s.bytes()[name_offset(0)..name_offset(CHARACTER_COUNT)] == slots);
}

#[test]
fn names_follow_the_saves_language() {
    let all = all();
    let shiva = name_offset(11);
    let japanese = [0xc5, 0xff, 0xaf, 0];
    for (language, tidus, want, marks) in [
        (1, None, &[0x62, 0x77, 0x78, 0x85, 0x70, 0][..], 4),
        (2, None, &[0x62, 0x77, 0x78, 0x85, 0x70, 0], 3),
        (4, None, &[0x62, 0x77, 0x78, 0x85, 0x70, 0], 5),
        (0, None, &[0x62, 0x77, 0x78, 0x85, 0x70, 0], 4), // a developer save: Japanese, with English names
        (0, Some([0xd4, 0xb1, 0x3c, 0xce, 0]), &japanese, 4),
    ] {
        let mut s = later();
        s.bytes_mut()[language::LANGUAGE_OFFSET] = language;
        if let Some(t) = tidus {
            s.bytes_mut()[name_offset(0)..][..5].copy_from_slice(&t);
        }
        all[57].apply(&mut s);
        assert_eq!(&s.bytes()[shiva..][..want.len()], want);
        all[56].apply(&mut s);
        assert!(language::is_unnamed(&s, 11));
        assert_eq!(s.bytes()[shiva..].iter().position(|&b| b == 0), Some(marks), "{language}");
        all[57].apply(&mut s);
        assert_eq!(&s.bytes()[shiva..][..want.len()], want);
    }
    // Shiva's Chinese name isn't known, so she gets the English one, and the game shows its own.
    for (language, rikku, shivas) in [(9, [0x2d, 0xa0, 0x2c, 0xd4, 0], &[0xa2, 0xfb, 0][..]), (10, [0x2f, 0xda, 0x2c, 0x84, 0], &[0x62, 0x77, 0x78, 0x85, 0x70, 0])] {
        let mut s = later();
        s.bytes_mut()[language::LANGUAGE_OFFSET] = language;
        s.bytes_mut()[name_offset(6)..][..5].copy_from_slice(&rikku);
        s.bytes_mut()[shiva..][..5].copy_from_slice(&[0x4f, 0x4f, 0x4f, 0x4f, 0]);
        all[0].apply(&mut s);
        assert!([6, 11].into_iter().all(|ch| language::is_unnamed(&s, ch)));
        all[57].apply(&mut s);
        assert_eq!(s.bytes()[name_offset(6)..][..5], rikku);
        assert_eq!(&s.bytes()[shiva..][..shivas.len()], shivas);
        assert_eq!(s.bytes()[shiva + 19], 1, "marked as default");
        assert_eq!(all[57].missing_names(&s), None);
    }
    // Without a known default nothing is written, and the user is told.
    for language in [11] {
        let mut s = later();
        s.bytes_mut()[language::LANGUAGE_OFFSET] = language;
        for c in [&all[57], &all[0]] {
            c.apply(&mut s);
            assert!(s.bytes()[name_offset(0)..name_offset(CHARACTER_COUNT)] == later().bytes()[name_offset(0)..name_offset(CHARACTER_COUNT)]);
        }
        assert!(all[57].missing_names(&s).unwrap().contains("Shiva"));
        assert_eq!(all[56].missing_names(&s), None);
    }
}

/// What PS2-size saves have after a name isn't a mark.
#[test]
fn leftovers_after_a_ps2_name_stay() {
    let mut s = later();
    s.bytes_mut()[name_offset(11) + 18..][..2].copy_from_slice(&[0, 0x68]);
    all()[57].apply(&mut s);
    assert_eq!(s.bytes()[name_offset(11) + 18..][..2], [0, 0x68]);
}

#[test]
fn a_broken_table_is_an_error() {
    let mix = "mix 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1\n";
    let head = "1 time 5 level 2 nodes 100 joined 1000000 keys 0 0 0 0 gil 5 battles 3 items 1 2 3 4 5 6 7 8 9 10 11 12 13\n";
    let good = parse(&format!("{mix}{head} 3116 42 0\n 5000 0 7\n2{} 3116 50\n", &head[1..])).unwrap();
    assert_eq!((good[0].story(), good[1].story(), good[1].save.bytes()[5001]), (42, 50, 7));
    for bad in [" 3116 42", &format!("{mix}{head} 3116 300"), &format!("{mix}{head} 25848 1"), head, &format!("{mix}1 time 5 level 2")] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

/// Every byte and bit that a skip leaves alone inside the part it copies.
fn left_alone() -> Vec<(usize, u8)> {
    let bytes = ARENA.chain([YOJIMBO_ANSWER]).chain(OPTIONAL_AEONS.map(activation)).map(|i| (i, 0xFF));
    bytes.chain(CLOISTERS.iter().flat_map(|f| f.bits).chain(&KEPT).map(|b| (b.offset, 1 << b.bit))).collect()
}

/// A skip keeps the player's arena, optional aeons and temple treasures, whether they have them or not, and in both directions.
#[test]
fn a_skip_leaves_the_arena_and_the_optional_aeons_alone() {
    let all = all();
    for value in [0, 0xFF] {
        let mut start = later();
        for (i, mask) in left_alone() {
            let byte = &mut start.bytes_mut()[i];
            *byte = *byte & !mask | value & mask;
        }
        for c in all.iter().step_by(4).chain(&all[104..]).chain(&all[..1]) {
            let mut s = start.clone();
            c.apply(&mut s);
            for (i, mask) in left_alone() {
                assert_eq!(s.bytes()[i] & mask, value & mask, "{i} at {}", c.number);
            }
            // The bits beside them follow the story.
            for b in &KEPT {
                let rest = left_alone().iter().filter(|x| x.0 == b.offset).fold(0xFF, |m, x| m & !x.1);
                assert_eq!(s.bytes()[b.offset] & rest, c.save.bytes()[b.offset] & rest, "{} at {}", b.offset, c.number);
            }
        }
        // New Game+ starts them over instead.
        new_game_plus(&mut start).unwrap();
        for (i, mask) in left_alone() {
            assert_eq!(start.bytes()[i] & mask, 0, "{i}");
        }
    }
}

/// Whatever a skip no longer sets has a box or field of its own, so nobody needs the unmapped values for it. Only
/// Yojimbo's 697.7 has none: the box for his answer writes it.
#[test]
fn what_a_skip_leaves_alone_can_be_edited() {
    let mapped = schema::covered();
    for (i, mask) in left_alone() {
        // Nobody knows what the other bits of 715 and 719 mean, and no script uses them.
        let known = match i {
            697 => mask & !(1 << 7),
            715 => 0b1011,
            719 => 0b1110,
            _ => mask,
        };
        assert_eq!(mapped[i] & known, known, "{i}");
    }
    let mut s = later();
    crate::misc::set_yojimbo_answered(&mut s, true).unwrap();
    assert!(s.bit(697, 7).unwrap());
}

/// New Game+ keeps the fiends and the creations to fight. The owner makes those once more, which is nothing to repair.
#[test]
fn new_game_plus_leaves_the_arena_in_order() {
    use crate::arena;
    let mut s = later();
    arena::set_open(&mut s, true).unwrap();
    arena::catch_all(&mut s, 10).unwrap();
    for c in &arena::CREATIONS {
        c.unlocked.write(&mut s, true).unwrap();
    }
    new_game_plus(&mut s).unwrap();
    assert!(!arena::is_open(&s) && arena::half_unlocked(&s).is_empty() && !arena::not_filled_in(&s));
    assert!((0..arena::NEMESIS).all(|i| arena::is_mixed(&s, i) && arena::ready(&s, i)));
    let after = s.clone();
    arena::repair(&mut s).unwrap();
    assert!(s.bytes() == after.bytes());
}

/// The number of players of each team is stored apart from the roster and has to match it, whichever of the two saves the teams are from.
#[test]
fn the_team_sizes_go_with_the_rosters() {
    use crate::blitzball::problems;
    let all = all();
    let mut from: Vec<Save> = [0, 32, 109].map(|i| {
        let mut s = later();
        all[i].apply(&mut s);
        s
    }).into();
    from.push(early());
    for start in &from {
        assert_eq!(problems(start), [""; 0]);
        for c in &all {
            let mut s = start.clone();
            c.apply(&mut s);
            assert_eq!(problems(&s), [""; 0], "to {}", c.number);
        }
    }
}
