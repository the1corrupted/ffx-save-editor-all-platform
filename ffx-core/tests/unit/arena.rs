//! Tests of `ffx-core/src/arena.rs`.

use super::*;
use crate::tests::fixtures::{changed, early, later, real_saves};
use std::collections::HashSet;

fn creation(name: &str) -> usize {
    CREATIONS.iter().position(|c| c.name == name).unwrap()
}

/// The creations that are ready, by name.
fn all_ready(s: &Save) -> Vec<&'static str> {
    (0..CREATIONS.len()).filter(|&i| ready(s, i)).map(|i| CREATIONS[i].name).collect()
}

/// A save where the owner has reopened the arena, as the game leaves it.
fn reopened() -> Save {
    let mut s = later();
    set_open(&mut s, true).unwrap();
    s
}

#[test]
fn every_creation_has_its_own_switches() {
    let place = |i: usize| CREATIONS[i].unlocked.bits[0];
    let places: HashSet<usize> = (0..CREATIONS.len()).map(|i| place(i).offset).collect();
    assert_eq!(places, (17076..17111).collect(), "the whole list to fight");
    assert!(CREATIONS.iter().all(|c| c.unlocked.bits.len() == 2 && c.name == c.unlocked.label));
    let all: Vec<_> = switches().collect();
    // Two for each but Nemesis, which only has the one for being beaten here.
    // And the four for the arena itself.
    assert_eq!(all.len(), 2 * NEMESIS + CREATIONS.len() + 4);
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
    assert_eq!((beaten_place(0), beaten_place(NEMESIS)), ((15980, 0), (15984, 2)));
    assert_eq!((CREATIONS[NEMESIS].name, place(NEMESIS).offset), ("Nemesis", 17076));
}

#[test]
fn the_kinds_split_the_list() {
    assert_eq!(KINDS.iter().cloned().flatten().collect::<Vec<_>>(), (0..CREATIONS.len()).collect::<Vec<_>>());
    // The areas are in the order of the arena, so a card's creation is the one with the same number.
    assert!(KINDS[0].clone().all(|i| CREATIONS[i].needs == Area(i)) && KINDS[0].len() == ARENA.len());
    assert!(KINDS[1].clone().all(|i| matches!(CREATIONS[i].needs, Each(..))));
}

#[test]
fn what_a_creation_takes_can_be_caught() {
    for c in &CREATIONS {
        let (each, which) = fiends(c.needs);
        assert!(each <= MOST && which.iter().all(|&n| fiend(n).is_some()), "{}", c.name);
        assert_eq!(which.iter().collect::<HashSet<_>>().len(), which.len(), "{}", c.name);
        assert_eq!(which.is_empty(), matches!(c.needs, Areas(_) | Species(_)), "{}", c.name);
    }
    assert!(FILLED_IN.iter().all(|&n| fiend(n).is_none()));
    let names = |name| fiends(CREATIONS[creation(name)].needs).1.into_iter().map(|n| fiend(n).unwrap().label).collect::<Vec<_>>();
    assert_eq!(names("Stratoavis"), ["Dingo", "Condor", "Water Flan"]);
    assert_eq!(names("Pteryx"), ["Condor", "Simurgh", "Alcyone"]);
    assert_eq!(fiends(Everything).1.len(), FIENDS - FILLED_IN.len());
}

/// One of each is enough for an area, and more of one fiend doesn't stand in for another.
#[test]
fn progress_counts_each_fiend_up_to_what_is_needed() {
    let mut s = reopened();
    let (dingo, condor, flan) = (8, 27, 15);
    let besaid = |s: &Save| progress(s, Area(0));
    assert_eq!(besaid(&s), Progress { done: 0, all: 3 });
    catch(&mut s, &[dingo], 9).unwrap();
    assert_eq!(besaid(&s), Progress { done: 1, all: 3 });
    catch(&mut s, &[condor, flan], 1).unwrap();
    assert!(besaid(&s).complete());
    assert_eq!(all_ready(&s), ["Stratoavis"]);
    assert_eq!(progress(&s, Areas(2)), Progress { done: 1, all: 2 });
    // Pteryx takes 4 each of Condor, Simurgh and Alcyone.
    let pteryx = CREATIONS[creation("Pteryx")].needs;
    assert_eq!(progress(&s, pteryx), Progress { done: 1, all: 12 });
    catch(&mut s, &[condor], 10).unwrap();
    assert_eq!(progress(&s, pteryx), Progress { done: 4, all: 12 });
}

#[test]
fn catching_never_lowers_a_count() {
    let mut s = later();
    catch(&mut s, &[8], 7).unwrap();
    catch(&mut s, &[8, 27], 2).unwrap();
    assert_eq!((caught(&s, 8), caught(&s, 27)), (7, 2));
    catch_all(&mut s, 5).unwrap();
    assert!((0..FIENDS).all(|n| caught(&s, n) == if n == 8 { 7 } else { 5 }));
}

/// "Catch" makes just this creation ready, and leaves unlocking it to the game, for the reward.
#[test]
fn catching_for_a_creation_makes_it_ready() {
    let before = reopened();
    for (i, c) in CREATIONS.iter().enumerate() {
        let mut s = before.clone();
        catch_for(&mut s, i).unwrap();
        assert!(progress(&s, c.needs).complete(), "{}", c.name);
        assert_eq!(ready(&s, i), i != NEMESIS, "{}", c.name);
        assert!(!unlocked(&s, i), "{}", c.name);
        let captured = schema::CAPTURED.offset..schema::CAPTURED.offset + FIENDS;
        assert!(changed(&before, &s).iter().all(|b| captured.contains(b)), "{}", c.name);
        let again = s.clone();
        catch_for(&mut s, i).unwrap();
        assert!(s.bytes() == again.bytes(), "{}", c.name);
    }
}

/// A creation that takes complete areas or species gets those that lack the least.
#[test]
fn catching_for_areas_or_species_takes_the_shortest_way() {
    let mut s = reopened();
    // The Calm Lands are the biggest area, but only one fiend is left there.
    let calm = ARENA.iter().position(|g| g.title == "Calm Lands").unwrap();
    let (_, which) = area(calm);
    catch(&mut s, &which[1..], 1).unwrap();
    catch_for(&mut s, creation("Earth Eater")).unwrap();
    let areas: Vec<_> = KINDS[0].clone().filter(|&i| ready(&s, i)).collect();
    // Besaid has the fewest fiends of the others.
    assert_eq!(areas, [0, calm]);

    let mut s = reopened();
    let ironclad = CREATIONS[creation("Ironclad")].needs;
    catch(&mut s, &fiends(ironclad).1, 9).unwrap();
    catch_for(&mut s, creation("Greater Sphere")).unwrap();
    assert!(progress(&s, ironclad).complete());
    assert_eq!(progress(&s, Species(2)), Progress { done: 2, all: 2 });
}

#[test]
fn nemesis_also_needs_the_others_beaten() {
    let mut s = reopened();
    catch_all(&mut s, MOST).unwrap();
    assert_eq!(all_ready(&s).len(), NEMESIS, "all but Nemesis");
    // Beating Nemesis itself doesn't count.
    set_beaten(&mut s, NEMESIS, true).unwrap();
    assert_eq!(beaten_before_nemesis(&s), Progress { done: 0, all: NEMESIS });
    (0..NEMESIS - 1).for_each(|i| set_beaten(&mut s, i, true).unwrap());
    assert!(!ready(&s, NEMESIS));
    set_beaten(&mut s, NEMESIS - 1, true).unwrap();
    assert!(ready(&s, NEMESIS));
    schema::CAPTURED.write(&mut s, 8, MOST - 1).unwrap();
    assert!(!ready(&s, NEMESIS), "and 10 of every fiend");
}

#[test]
fn beaten_is_one_bit() {
    let before = later();
    for i in 0..CREATIONS.len() {
        let mut s = before.clone();
        set_beaten(&mut s, i, true).unwrap();
        let (offset, bit) = beaten_place(i);
        assert_eq!(changed(&before, &s), [offset]);
        assert_eq!(s.bytes()[offset] ^ before.bytes()[offset], 1 << bit);
        assert_eq!((0..CREATIONS.len()).filter(|&i| beaten(&s, i)).collect::<Vec<_>>(), [i]);
        set_beaten(&mut s, i, false).unwrap();
        assert!(s.bytes() == before.bytes());
    }
}

/// Only what the owner thinks he made and nobody can fight is wrong. The other way round he can still make it.
#[test]
fn repair_lets_the_owner_make_it_again() {
    let before = reopened();
    let (kottos, espada, fenrir) = (creation("Kottos"), creation("Espada"), creation("Fenrir"));
    let mut s = before.clone();
    let switch = |s: &mut Save, i: usize, which: usize| CREATIONS[i].unlocked.bits[which].write(s, true).unwrap();
    switch(&mut s, kottos, 1); // only the owner's
    switch(&mut s, espada, 0); // only in the list
    CREATIONS[fenrir].unlocked.write(&mut s, true).unwrap();
    assert_eq!(half_unlocked(&s), [kottos]);
    assert!(is_mixed(&s, kottos) && is_mixed(&s, espada) && !is_mixed(&s, fenrir));
    assert!(!unlocked(&s, kottos) && !unlocked(&s, espada) && unlocked(&s, fenrir));
    repair(&mut s).unwrap();
    assert!(half_unlocked(&s).is_empty());
    assert!(!is_mixed(&s, kottos) && is_mixed(&s, espada) && unlocked(&s, fenrir));

    let mut want = before;
    switch(&mut want, espada, 0);
    CREATIONS[fenrir].unlocked.write(&mut want, true).unwrap();
    assert!(s.bytes() == want.bytes(), "nothing else changed");
}

/// The two numbers no fiend has are only missing once the arena is open.
#[test]
fn repair_fills_in_what_cant_be_caught() {
    let mut s = later();
    assert!(!is_open(&s) && !not_filled_in(&s));
    MET.write(&mut s, true).unwrap();
    REOPENED.write(&mut s, true).unwrap();
    assert!(is_open(&s) && not_filled_in(&s));
    catch(&mut s, &FILLED_IN[..1], MOST).unwrap();
    assert!(not_filled_in(&s), "one is still missing");
    catch_all(&mut s, 1).unwrap();
    assert!(not_filled_in(&s), "the game sets both to 10");
    repair(&mut s).unwrap();
    assert!(!not_filled_in(&s));
    (0..FIENDS).filter(|n| !FILLED_IN.contains(n)).for_each(|n| assert_eq!(schema::CAPTURED.write(&mut s, n, 0), Ok(0)));
    assert!(s.bytes() == reopened().bytes());
}

#[test]
fn real_saves_need_no_repair() {
    for before in real_saves().into_iter().chain([early(), reopened()]) {
        assert!(half_unlocked(&before).is_empty() && !not_filled_in(&before));
        let mut s = before.clone();
        repair(&mut s).unwrap();
        assert!(s.bytes() == before.bytes());
    }
}

#[test]
fn reopening_writes_what_the_script_does() {
    let before = later();
    let mut s = before.clone();
    set_open(&mut s, true).unwrap();
    assert!(is_open(&s) && !not_filled_in(&s));
    let captured = |n: usize| schema::CAPTURED.at(n);
    assert_eq!(changed(&before, &s), [698, 715, captured(43), captured(59)]);
    // Closing it keeps what was caught.
    catch(&mut s, &[8], 4).unwrap();
    set_open(&mut s, false).unwrap();
    assert!(!is_open(&s));
    assert_eq!([8, 43, 59].map(|n| caught(&s, n)), [4, MOST, MOST]);
    // So does having talked to the owner.
    assert!(is_met(&s));
    set_met(&mut s, false).unwrap();
    assert_eq!(changed(&before, &s), [captured(8), captured(43), captured(59)]);
}

#[test]
fn the_first_conversation_is_two_switches() {
    let before = later();
    let mut s = before.clone();
    let byte = |s: &Save| s.bytes()[715];
    set_met(&mut s, true).unwrap();
    assert!(is_met(&s) && !is_open(&s));
    assert_eq!((byte(&s), changed(&before, &s)), (0b0011, vec![715]));
    set_open(&mut s, true).unwrap();
    assert_eq!(byte(&s), 0b1011);
    // The arena can't be open before that conversation.
    set_met(&mut s, false).unwrap();
    assert!(!is_met(&s) && !is_open(&s));
    assert_eq!((byte(&s), s.bytes()[698]), (0, before.bytes()[698]));
    // He explained it, but you turned him down.
    MET.bits[0].write(&mut s, true).unwrap();
    assert!(!is_met(&s));
}
