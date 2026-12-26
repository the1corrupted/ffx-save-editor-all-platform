//! Tests of `ffx-core/src/blitzball.rs`.

/// The ranges Java copies.
#[test]
fn an_import_copies_every_byte_java_does() {
    let mut s = crate::tests::fixtures::later();
    let other = Save { buf: s.buf.iter().map(|b| !b).collect() };
    let before = s.clone();
    import_players(&mut s, &other).unwrap();
    let ranges = [3252..3258, 4652..5132, 5266..5686, 5702..5750, 5974..6034, 6036..6156, 6356..6716, 6732..7212];
    assert_eq!(changed(&before, &s), ranges.into_iter().flatten().collect::<Vec<_>>());
}

#[test]
fn techniques_are_sorted_by_name() {
    for t in 1..=TECHS {
        let name = tech_name(t);
        let want = match name.split(' ').find(|w| ["Shot", "Pass"].contains(w)).unwrap_or(name) {
            "Shot" => TechKind::Shot,
            "Pass" => TechKind::Pass,
            n if n.contains(" Tackle") => TechKind::Tackle,
            n if n.starts_with("Anti-") || n.starts_with("Tackle Slip") || n == "Elite Defense" => TechKind::Defense,
            _ => TechKind::Special,
        };
        assert_eq!(TechKind::of(t), want, "{name}");
    }
}

/// The flag comes on the ship and the technique in Luca, so the technique is never alone.
#[test]
fn the_jecht_shot_comes_with_its_story_flag() {
    assert_eq!((JECHT_SHOT_CHALLENGE.label, tech_name(JECHT_SHOT)), ("Jecht Shot Challenge Success", "Jecht Shot"));
    let states = states();
    assert!(states.iter().any(|s| knows(s, TIDUS, JECHT_SHOT)) && states.iter().any(|s| !knows(s, TIDUS, JECHT_SHOT)));
    for s in states {
        assert!(!jecht_shot_unearned(&s), "story {}", chapter::story(&s));
        let mut t = s.clone();
        set_known(&mut t, TIDUS, JECHT_SHOT, true).unwrap();
        // Either bit of the flag missing counts.
        for b in JECHT_SHOT_CHALLENGE.bits {
            let mut t = t.clone();
            b.write(&mut t, false).unwrap();
            assert!(jecht_shot_unearned(&t));
            let before = t.clone();
            win_jecht_shot_challenge(&mut t).unwrap();
            assert!(!jecht_shot_unearned(&t) && knows(&t, TIDUS, JECHT_SHOT));
            assert!(changed(&before, &t).iter().all(|i| JECHT_SHOT_CHALLENGE.bits.iter().any(|b| b.offset == *i)));
        }
    }
}

/// Forgetting an equipped technique takes it off; restoring puts it back, but not over a new pick.
#[test]
fn restoring_techniques_refills_their_slot() {
    let from = crate::tests::fixtures::later();
    assert!(knows(&from, TIDUS, 1) && equipped(&from, TIDUS, 0) == 1);
    let mut s = from.clone();
    set_known(&mut s, TIDUS, 1, false).unwrap();
    set_found(&mut s, TIDUS, 5, true).unwrap();
    assert!(techs_differ(&s, &from, TIDUS) && !techs_differ(&s, &from, WAKKA));
    restore_techs(&mut s, &from, TIDUS).unwrap();
    assert!(s.buf == from.buf);

    // Sphere Shot, which he knew all along, was picked instead.
    set_known(&mut s, TIDUS, 1, false).unwrap();
    equip(&mut s, TIDUS, 0, 3).unwrap();
    restore_techs(&mut s, &from, TIDUS).unwrap();
    assert!(knows(&s, TIDUS, 1) && equipped(&s, TIDUS, 0) == 3);
    // A technique learned by equipping it goes, and the old one returns.
    let mut s = from.clone();
    equip(&mut s, TIDUS, 0, 23).unwrap();
    restore_techs(&mut s, &from, TIDUS).unwrap();
    assert!(s.buf == from.buf);
    // A slot emptied by hand stays empty.
    equip(&mut s, TIDUS, 0, 0).unwrap();
    learn_all(&mut s, TIDUS..TIDUS + 1).unwrap();
    restore_techs(&mut s, &from, TIDUS).unwrap();
    assert!(!techs_differ(&s, &from, TIDUS) && equipped(&s, TIDUS, 0) == 0);
}

use super::*;
use crate::tests::fixtures::{save, EARLY, LATER};

/// The points of the chapter table, which hold the blitzball data of one whole playthrough,
/// and the two real saves.
fn states() -> Vec<Save> {
    let mut all = vec![save(EARLY), save(LATER)];
    for c in crate::chapter::all() {
        let mut s = save(EARLY);
        c.apply(&mut s);
        all.push(s);
    }
    all
}

fn finished() -> Save {
    let s = states().pop().unwrap();
    assert!(has_bracket(&s));
    s
}

/// Offsets whose bytes differ.
fn changed(a: &Save, b: &Save) -> Vec<usize> {
    (0..a.buf.len()).filter(|&i| a.buf[i] != b.buf[i]).collect()
}

#[test]
fn real_states_follow_the_rules() {
    for (i, s) in states().iter().enumerate() {
        assert_eq!(problems(s), Vec::<String>::new(), "state {i}");
        for p in 0..PLAYERS {
            assert_eq!(slots(s, p), slots_at(LEVEL.read(s, p)), "state {i} {}", player_name(p));
            assert_eq!(team_of(s, p).is_some() || p < 2, CONTRACT.read(s, p) > 0 || p < 2);
        }
    }
}

/// Writing back what is there changes nothing, in every state.
#[test]
fn same_values_change_nothing() {
    for (n, s) in states().iter().enumerate() {
        let mut t = s.clone();
        for p in 0..PLAYERS {
            for f in [LEVEL, EXPERIENCE, CONTRACT, SALARY, LEAGUE_GOALS, TOURNAMENT_GOALS] {
                assert!(f.read(s, p) <= f.max);
                f.write(&mut t, p, f.read(s, p)).unwrap();
            }
            set_level(&mut t, p, LEVEL.read(s, p)).unwrap();
            for slot in 0..slots(s, p) {
                equip(&mut t, p, slot, equipped(s, p, slot)).unwrap();
            }
            for tech in 1..=TECHS {
                set_known(&mut t, p, tech, knows(s, p, tech)).unwrap();
                set_found(&mut t, p, tech, found(s, p, tech)).unwrap();
            }
        }
        for team in 0..TEAMS.len() {
            for i in 0..team_len(s, team) {
                sign(&mut t, team, i, member(s, team, i) as usize).unwrap();
            }
            set_roster(&mut t, team, &roster(s, team)).unwrap();
        }
        set_games_won(&mut t, games_won(s)).unwrap();
        set_status(&mut t, byte(s, TOURNAMENT_STATUS)).unwrap();
        if has_bracket(s) {
            for m in Match::ALL {
                set_winner(&mut t, m, m.winner(s)).unwrap();
            }
            for i in 0..6 {
                set_bracket_team(&mut t, i, byte(s, bracket_offset(i))).unwrap();
            }
        }
        assert_eq!(changed(s, &t), Vec::<usize>::new(), "state {n}");
    }
}

/// Each number, slot, technique and prize changes its own bytes only, and saving changes only
/// the editor's stamp and the checksum.
#[test]
#[allow(clippy::single_range_in_vec_init)]
fn edits_stay_in_their_bytes() {
    let mut seen = std::collections::HashSet::new();
    for s in states() {
        let mut t = s.clone();
        t.finalize(true);
        assert!(changed(&s, &t).iter().all(|i| (26..48).contains(i) || *i == 16384 || (25844..25846).contains(i)));
        if !seen.insert(s.buf[4652..7212].to_vec()) {
            continue;
        }
        let check = |own: Vec<Range<usize>>, edit: &dyn Fn(&mut Save) -> R| {
            let mut t = s.clone();
            edit(&mut t).unwrap();
            let c = changed(&s, &t);
            assert!(c.iter().all(|i| own.iter().any(|r| r.contains(i))), "{c:?} outside {own:?}");
            assert!(!c.is_empty(), "{own:?} not written");
        };
        for p in 0..PLAYERS {
            for f in [EXPERIENCE, CONTRACT, SALARY, LEAGUE_GOALS, TOURNAMENT_GOALS] {
                let o = f.offset(p);
                check(vec![o..o + f.size], &|t| f.write(t, p, (f.read(&s, p) + 1) % f.max));
            }
            let slots = vec![LEVEL.offset(p)..LEVEL.offset(p) + 1, SLOTS + p..SLOTS + p + 1, equipped_offset(p, 0)..equipped_offset(p + 1, 0)];
            check(slots, &|t| set_level(t, p, 50));
            for tech in 1..=TECHS {
                let (o, b) = tech_flag(p, tech, true);
                check(vec![o + b / 8..o + b / 8 + 1], &|t| set_found(t, p, tech, !found(&s, p, tech)));
                let (o, b) = tech_flag(p, tech, false);
                let own = vec![o + b / 8..o + b / 8 + 1, equipped_offset(p, 0)..equipped_offset(p + 1, 0)];
                check(own, &|t| set_known(t, p, tech, !knows(&s, p, tech)));
            }
        }
        for team in 0..TEAMS.len() {
            for f in [WINS, LOSSES] {
                check(vec![f.offset(team)..f.offset(team) + 1], &|t| f.write(t, team, 7));
            }
        }
        check(vec![RANK..RANK + 1, GAMES_WON..GAMES_WON + 2], &|t| set_games_won(t, 999));
    }
    assert_eq!(seen.len(), 11);
}

#[test]
fn levels_open_and_close_slots() {
    let s = save(LATER);
    let mut t = s.clone();
    let p = 16; // Kulukan: level 7 with two techniques on
    set_level(&mut t, p, 5).unwrap();
    assert_eq!(slots(&t, p), 1);
    assert_eq!([0, 1].map(|i| equipped(&t, p, i)), [0, 1].map(|i| equipped(&s, p, i)), "both stay");
    assert_ne!(equipped(&t, p, 0), 0);
    assert!(equip(&mut t, p, 1, 3).is_err());
    // One that waits in a closed slot can't be on twice, and goes when it is forgotten.
    let waiting = equipped(&s, p, 1);
    let mut u = t.clone();
    equip(&mut u, p, 0, waiting).unwrap();
    assert_eq!([0, 1].map(|i| equipped(&u, p, i)), [waiting, equipped(&s, p, 0)]);
    let mut u = t.clone();
    set_known(&mut u, p, waiting as usize, false).unwrap();
    assert_eq!(equipped(&u, p, 1), 0);
    assert!(problems(&t).is_empty() && problems(&u).is_empty());
    // A save edited elsewhere may have more or fewer slots than the level gives.
    t.set(SLOTS + p, &[4]).unwrap();
    t.set(SLOTS, &[5]).unwrap();
    assert_eq!(wrong_slots(&t), [0, p]);
    fix_slots(&mut t).unwrap();
    assert_eq!((wrong_slots(&t), slots(&t, p)), (vec![], 1));
    set_level(&mut t, p, 99).unwrap();
    assert_eq!(slots(&t, p), 5);
    equip(&mut t, p, 4, 60).unwrap();
    assert!(knows(&t, p, 60));
    // The same technique can't be on twice: it moves.
    equip(&mut t, p, 0, 60).unwrap();
    assert_eq!((equipped(&t, p, 0), equipped(&t, p, 4)), (60, equipped(&s, p, 0)));
    set_known(&mut t, p, 60, false).unwrap();
    assert_eq!(equipped(&t, p, 0), 0);
    assert!(problems(&t).is_empty());
    let own = |i: &usize| {
        [LEVEL.offset(p), SLOTS + p].contains(i) || (equipped_offset(p, 0)..equipped_offset(p + 1, 0)).contains(i) || KNOWN.iter().any(|k| (k + 4 * p..k + 4 * p + 4).contains(i))
    };
    assert!(changed(&s, &t).iter().all(own), "only this player's bytes");
}

#[test]
fn rosters_stay_whole() {
    let mut s = finished();
    let find = |n: &str| BLITZ_PLAYERS.iter().position(|e| e.name == n).unwrap();
    let (linna, bickson, keepa) = (find("Linna"), find("Bickson"), find("Keepa"));
    // The Aurochs are full. Linna takes Keepa's place, who becomes a free agent.
    let (_, place) = place_of(&s, keepa).unwrap();
    sign(&mut s, AUROCHS, place, linna).unwrap();
    assert_eq!((team_of(&s, keepa), CONTRACT.read(&s, keepa), CONTRACT.read(&s, linna)), (None, 0, 10));
    // Players of two teams swap and keep their contracts.
    let contracts = [linna, bickson].map(|p| CONTRACT.read(&s, p));
    sign(&mut s, AUROCHS, place, bickson).unwrap();
    assert_eq!((team_of(&s, linna), team_of(&s, bickson)), (Some(0), Some(AUROCHS)));
    assert_eq!([linna, bickson].map(|p| CONTRACT.read(&s, p)), contracts);
    // Two places of one team swap.
    sign(&mut s, AUROCHS, 0, bickson).unwrap();
    assert_eq!(member(&s, AUROCHS, place) as usize, TIDUS);
    // Letting someone go closes the gap, down to six.
    release(&mut s, AUROCHS, 1).unwrap();
    release(&mut s, AUROCHS, 1).unwrap();
    assert_eq!((byte(&s, TEAM_SIZE + AUROCHS), member(&s, AUROCHS, 6)), (6, EMPTY));
    assert!(release(&mut s, AUROCHS, 1).is_err());
    assert!(problems(&s).is_empty(), "{:?}", problems(&s));
    // Nobody leaves a team of six without a swap, and Tidus stays.
    assert!(sign(&mut s, AUROCHS, 7, linna).is_err());
    assert!(sign(&mut s, 0, 0, TIDUS).is_err());
    let tidus = place_of(&s, TIDUS).unwrap().1;
    assert!(sign(&mut s, AUROCHS, tidus, linna).is_err());
    assert!(sign(&mut s, AUROCHS, tidus, WAKKA).is_err());

    // Wakka comes and goes like any free agent, but not to another team.
    assert_eq!(CONTRACT.read(&s, WAKKA), 0);
    assert!(sign(&mut s, 0, 0, WAKKA).is_err());
    sign(&mut s, AUROCHS, 6, WAKKA).unwrap();
    assert_eq!((CONTRACT.read(&s, TIDUS), CONTRACT.read(&s, WAKKA)), (255, NEW_CONTRACT));
    let rival = member(&s, 0, 0) as usize;
    assert!(sign(&mut s, AUROCHS, 6, rival).is_err());
    assert!(release(&mut s, AUROCHS, tidus).is_err());
    release(&mut s, AUROCHS, 6).unwrap();
    assert_eq!((place_of(&s, WAKKA), CONTRACT.read(&s, WAKKA)), (None, 0));
    assert!(problems(&s).is_empty());

    // During the story's final Wakka plays for Tidus, who can take the place back.
    let mut s = save(LATER);
    assert_eq!((place_of(&s, TIDUS), place_of(&s, WAKKA)), (None, Some((AUROCHS, 2))));
    sign(&mut s, AUROCHS, 2, TIDUS).unwrap();
    assert_eq!((CONTRACT.read(&s, TIDUS), CONTRACT.read(&s, WAKKA)), (255, 255));
    assert!(problems(&s).is_empty());
}

/// Every player offered for every place of every team, in every state.
#[test]
fn no_signing_breaks_a_real_state() {
    let mut seen = std::collections::HashSet::new();
    for s in states() {
        if !seen.insert(s.buf[ROSTERS..ROSTERS + 48].to_vec()) {
            continue;
        }
        for team in 0..TEAMS.len() {
            for place in 0..ROSTER {
                for p in 0..PLAYERS {
                    let mut t = s.clone();
                    let ok = sign(&mut t, team, place, p).is_ok();
                    assert_eq!(ok, blocked(&s, team, place, p).is_none());
                    assert_eq!(problems(&t), Vec::<String>::new());
                    assert!((0..6).all(|x| team_len(&t, x) >= 6));
                }
            }
        }
    }
    assert!(seen.len() >= 4);
}

#[test]
fn tournament_stays_consistent() {
    let s = finished();
    assert_eq!(Match::Consolation.teams(&s).to_vec(), s.get(BRACKET + 10, 2).unwrap());
    let mut t = s.clone();
    // A different winner of the first match undoes what followed from it.
    let [a, b] = Match::First.teams(&t);
    let other = if Match::First.winner(&t) == a { b } else { a };
    set_winner(&mut t, Match::First, other).unwrap();
    assert_eq!([Match::Third, Match::Final, Match::Consolation].map(|m| m.winner(&t)), [UNDECIDED; 3]);
    assert_eq!(status_blocked(&t, 21), None);
    assert!(status_blocked(&t, 22).is_some());
    assert!(set_winner(&mut t, Match::Final, 0).is_err());

    reset_tournament(&mut t).unwrap();
    assert_eq!(t.get(BRACKET, 6).unwrap(), s.get(BRACKET, 6).unwrap(), "the teams stay");
    assert!(Match::ALL.iter().all(|m| m.winner(&t) == UNDECIDED));
    assert_eq!(t.get(MARKERS, 14).unwrap(), [0; 14]);
    assert_eq!((0..PLAYERS).map(|p| TOURNAMENT_GOALS.read(&t, p)).sum::<u32>(), 0);
    assert!(!can_decide(&t, Match::First), "round 1 hasn't been played");
    assert!(problems(&t).is_empty());
    let allowed = |i: &usize| (BRACKET..BRACKET + 14).contains(i) || *i == TOURNAMENT_STATUS || (MARKERS..MARKERS + 14).contains(i) || (6476..6596).contains(i);
    assert!(changed(&s, &t).iter().all(allowed));

    // No bracket: nothing to edit until one is made.
    let mut e = save(EARLY);
    assert!(set_bracket_team(&mut e, 0, 3).is_err() && reset_tournament(&mut e).is_err());
    new_bracket(&mut e).unwrap();
    set_bracket_team(&mut e, 0, 5).unwrap();
    assert!(has_bracket(&e));
    reset_tournament(&mut e).unwrap();
    assert_eq!(round(&e), Some(1));
}

#[test]
fn bulk_actions_match_java() {
    let s = save(LATER);
    let mut t = s.clone();
    learn_all(&mut t, 0..PLAYERS).unwrap();
    find_all(&mut t, 0..PLAYERS).unwrap();
    let word = |t: &Save, o: usize| t.uint(o, 4).unwrap();
    // Java's masks: F8 FF FF 7F and FE FF FF 3F, plus the two owners' own techniques.
    assert_eq!(word(&t, 4652), 0x7FFF_FFFE);
    assert_eq!(word(&t, 4652 + 4), 0x7FFF_FFF8);
    assert_eq!(word(&t, 4892 + 4), 0x7FFF_FFFE);
    assert_eq!(word(&t, 4892 + 8), 0x3FFF_FFFE);
    for p in 0..PLAYERS {
        assert_eq!((word(&t, 6732 + 4 * p), word(&t, 6972 + 4 * p)), (0x7FFF_FFF8, 0x3FFF_FFFE));
    }
    max_levels(&mut t, 0..PLAYERS).unwrap();
    assert_eq!(t.get(SLOTS, 120).unwrap(), [[5u8; 60], [99; 60]].concat());
    assert_eq!(t.get(6036, 2).unwrap(), 9999u16.to_le_bytes());
    assert!(problems(&t).is_empty());
    set_games_won(&mut t, 34).unwrap();
    assert_eq!((games_won(&t), byte(&t, RANK)), (34, 7));

    let mut u = save(EARLY);
    let before = u.clone();
    import_players(&mut u, &t).unwrap();
    assert_eq!(u.buf[4652..5132], t.buf[4652..5132]);
    assert_eq!(games_won(&u), games_won(&before));
    assert!(problems(&u).is_empty());
    assert!(changed(&before, &u).iter().all(|&i| (3252..3258).contains(&i) || (4652..7212).contains(&i)));
}

#[test]
fn prizes_in_real_saves_are_offered() {
    for s in states() {
        for (label, off) in PRIZES {
            assert!(is_prize(s.uint(off, 2).unwrap() as u16), "{label}");
        }
    }
    let table = crate::tables::BLITZ_PRIZES;
    let offered: Vec<_> = table.iter().filter(|e| is_prize(u16::from_be_bytes([e.code[0], e.code[1]]))).collect();
    assert!(offered.iter().all(|e| e.name != "(blank)" && e.name != "---"));
    assert_eq!(offered.iter().filter(|e| e.name.ends_with("Reels")).count(), 3);
}
