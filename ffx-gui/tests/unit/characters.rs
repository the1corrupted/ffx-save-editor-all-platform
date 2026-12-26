//! Tests of `ffx-gui/src/characters.rs`.

use super::*;
use crate::tests::fixtures;
use ffx_core::sphere;

/// The box is there for every aeon and no one else, and the Magus Sisters share Cindy's.
#[test]
fn a_click_sets_whether_an_aeon_was_summoned() {
    let mut t = crate::history::tests::Test::new("summoned-before");
    let start = t.app.session.as_ref().unwrap().opened.save.buf.clone();
    for ch in 0..CHARACTER_COUNT {
        t.app.chars.ch = ch;
        t.frame(vec![]);
        let shown = t.frame(vec![]).iter().any(|w| w.label == "Summoned before");
        assert_eq!(shown, ch >= edit::FIRST_AEON);
        if !shown {
            continue;
        }
        t.click("Summoned before");
        let save = &t.app.session.as_ref().unwrap().opened.save;
        let changed: Vec<_> = (0..start.len()).filter(|&i| save.buf[i] != start[i]).collect();
        assert_eq!(changed, [aeon::summoned_flag(ch).unwrap().0]);
        t.undo();
        assert!(t.app.session.as_ref().unwrap().opened.save.buf == start);
    }
}

/// Max Stats queues the nodes. Saving gives what the core action writes, and Discard gives back
/// the stats that counted on those nodes.
#[test]
fn max_stats_waits_on_the_grid() {
    let everyone: Vec<usize> = (0..CHARACTER_COUNT).collect();
    for chars in [&[0][..], &[2], &[9], &everyone] {
        let mut start = fixtures::save(fixtures::LATER);
        // An edited gauge maximum, which Max Stats puts back.
        edit::write_stat(&mut start, &edit::OVERDRIVE_GAUGE_MAX, chars[0], 255).unwrap();
        let nodes = |s: &Save| s.buf[sphere::NODES..sphere::NODES + 2 * sphere::NODE_SLOTS].to_vec();
        let (mut save, mut grid) = (start.clone(), Pending::default());
        assert!(max_stats(&mut save, &mut grid, chars));
        assert_eq!(nodes(&save), nodes(&start), "nothing on the grid is written yet");
        assert_eq!(grid.is_empty(), chars == [9], "only aeons have nothing to queue");

        let mut want = start.clone();
        chars.iter().for_each(|&ch| actions::max_stats(&mut want, ch).unwrap());
        let (mut saved, mut g) = (save.clone(), grid.clone());
        g.apply(&mut saved).unwrap();
        assert!(saved.buf == want.buf, "the trails too");

        // A second click, and an ability queued after it, don't lose the old stats.
        max_stats(&mut save, &mut grid, chars);
        set_abilities(&mut save, &mut grid, &[3], &abilities::all()[..1], true);
        // A stat typed in by hand afterwards stays.
        let strength = &edit::STRENGTH;
        edit::write_stat(&mut save, strength, chars[0], 50).unwrap();
        grid.discard(&mut save);
        assert!(grid.is_empty() && nodes(&save) == nodes(&start));
        assert_eq!(edit::read_stat(&save, strength, chars[0]), Ok(50));
        for &ch in chars.iter().filter(|&&ch| ch < sphere::PARTY) {
            for stat in edit::BASE_STATS.iter().filter(|s| ch != chars[0] || s.label != strength.label) {
                assert_eq!(edit::read_stat(&save, stat, ch), edit::read_stat(&start, stat, ch), "{} of {ch}", stat.label);
            }
        }
        // The aeons count on Yuna's nodes. If she has none pending, theirs stay as maxed.
        let after = |ch| if chars.contains(&1) && ch >= edit::FIRST_AEON { &start } else { &want };
        for &ch in chars.iter().filter(|&&ch| ch >= sphere::PARTY) {
            assert_eq!(edit::read_stat(&save, &edit::BASE_HP, ch), edit::read_stat(after(ch), &edit::BASE_HP, ch));
        }
    }
}

/// The route of Max Stats is saved as it was drawn, also with other changes pending: a node, an ability taken
/// away, a lock opened. A second click keeps it, and so does locking one of its nodes again.
#[test]
fn max_stats_keeps_its_route_among_pending_changes() {
    let mut save = fixtures::save(fixtures::LATER);
    let mut grid = Pending::default();
    let find = |s: &Save, ok: &dyn Fn(usize, u8) -> bool| (0..sphere::NODE_SLOTS).find(|&n| ok(n, sphere::node_type(s, n).unwrap())).unwrap();
    for ch in [0, 1] {
        let stat = find(&save, &|n, t| sphere::is_stat(t) && !sphere::activated(&save, n, ch).unwrap());
        let known = find(&save, &|n, t| sphere::is_ability(t) && sphere::activated(&save, n, ch).unwrap());
        grid.toggle(&save, stat, ch);
        grid.toggle(&save, known, ch);
    }
    let lock = find(&save, &|_, t| sphere::is_lock(t));
    assert!(grid.toggle_lock(&save, lock));
    let mut want = grid.applied(&save).unwrap();
    for ch in [0, 1] {
        actions::max_stats(&mut want, ch).unwrap();
    }
    max_stats(&mut save, &mut grid, &[0, 1]);
    let links = |s: &Save| s.buf[sphere::LINKS..][..sphere::LINK_COUNT].to_vec();
    assert!(links(&grid.applied(&save).unwrap()) == links(&want));
    grid.prune(&save);
    max_stats(&mut save, &mut grid, &[0, 1]);
    assert!(links(&grid.applied(&save).unwrap()) == links(&want));

    let node = find(&save, &|n, t| sphere::is_stat(t) && grid.state(&save, n, 0) == crate::pending::Unlock::TurningOn);
    grid.toggle(&save, node, 0);
    assert!(links(&grid.applied(&save).unwrap()) == links(&want));
}

/// Once the nodes are saved, a later Discard leaves the stats alone.
#[test]
fn saved_max_stats_survive_a_later_discard() {
    let (mut save, mut grid) = (fixtures::save(fixtures::LATER), Pending::default());
    max_stats(&mut save, &mut grid, &[0]);
    grid.apply(&mut save).unwrap();
    let saved = save.buf.clone();
    max_stats(&mut save, &mut grid, &[0]);
    let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::is_stat(sphere::node_type(&save, n).unwrap())).unwrap();
    grid.toggle(&save, node, 0);
    grid.discard(&mut save);
    assert!(save.buf == saved);
    // The same when the nodes got into the save through the grid window's Actions menu.
    let mut save = fixtures::save(fixtures::LATER);
    max_stats(&mut save, &mut grid, &[0]);
    sphere::activate_all(&mut save, Some(0)).unwrap();
    let before = save.buf.clone();
    grid.prune(&save);
    grid.discard(&mut save);
    assert!(save.buf == before);
}

/// Lulu's Fury waits with the grid change that teaches its spell, and one always stays.
#[test]
fn a_fury_waits_with_its_spell() {
    let mut save = fixtures::save(fixtures::LATER);
    let start = save.buf.clone();
    let mut grid = Pending::default();
    let fury = |s: &Save, name: &str| overdrives::of(edit::LULU).any(|i| ffx_core::flags::OVERDRIVES[i].label == name && overdrives::is_on(s, i));
    let ultima: Vec<_> = abilities::all().iter().filter(|a| a.flag.label == "Ultima").copied().collect();
    set_abilities(&mut save, &mut grid, &[edit::LULU], &ultima, true);
    assert!(save.buf == start && fury(&grid.shown(&save), "Ultima Fury"));
    grid.discard(&mut save);
    assert!(!fury(&grid.shown(&save), "Ultima Fury"));
    // The same from the node itself.
    let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::node_type(&save, n) == Ok(ultima[0].node)).unwrap();
    grid.toggle(&save, node, edit::LULU);
    assert!(fury(&grid.shown(&save), "Ultima Fury"));
    grid.apply(&mut save).unwrap();
    assert!(fury(&save, "Ultima Fury"));
    grid.toggle(&save, node, edit::LULU);
    assert!(!fury(&grid.shown(&save), "Ultima Fury"));

    set_abilities(&mut save, &mut grid, &[edit::LULU], abilities::all(), false);
    grid.apply(&mut save).unwrap();
    let on: Vec<_> = overdrives::of(edit::LULU).filter(|&i| overdrives::is_on(&save, i)).collect();
    assert_eq!(on, [overdrives::of(edit::LULU).start]);
    set_abilities(&mut save, &mut grid, &[edit::LULU], abilities::all(), true);
    grid.apply(&mut save).unwrap();
    assert!(overdrives::of(edit::LULU).all(|i| overdrives::is_on(&save, i)));
}

/// Ticking an ability here saves the same as clicking its node on the map: the ability, the node and
/// Lulu's Fury. So does going back, also among the pending nodes of Max Stats.
#[test]
fn an_ability_and_its_node_change_alike() {
    let start = fixtures::save(fixtures::LATER);
    let mut maxed = (start.clone(), Pending::default());
    max_stats(&mut maxed.0, &mut maxed.1, &(0..sphere::PARTY).collect::<Vec<_>>());
    let compare = |(save, pending): &(Save, Pending), ch: usize, a: &abilities::GridAbility| {
        let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::node_type(save, n) == Ok(a.node)).unwrap();
        let had = sphere::activated(save, node, ch).unwrap();
        let (mut save, mut here, mut map) = (save.clone(), pending.clone(), pending.clone());
        for on in [!had, had] {
            let what = format!("{} of {ch}: {on}", a.flag.label);
            assert!(!set_abilities(&mut save, &mut here, &[ch], std::slice::from_ref(a), on), "{what} waits for a save");
            map.toggle(&save, node, ch);
            let (here, map) = (here.applied(&save).unwrap(), map.applied(&save).unwrap());
            assert!(here.buf == map.buf, "{what}");
            assert_eq!(edit::character_flag(&here, a.flag, ch), Ok(on), "{what}");
            assert_eq!(sphere::activated(&here, node, ch), Ok(on), "{what}");
        }
    };
    for (i, a) in abilities::all().iter().enumerate() {
        (0..sphere::PARTY).for_each(|ch| compare(&(start.clone(), Pending::default()), ch, a));
        compare(&maxed, i % sphere::PARTY, a);
    }
}

/// Abilities on the grid wait as pending grid changes; the others are written at once.
#[test]
fn abilities_wait_on_the_grid() {
    let mut save = fixtures::save(fixtures::EARLY);
    let start = save.buf.clone();
    let mut grid = Pending::default();
    let a = abilities::all().iter().find(|a| a.flag.label == "Ultima").unwrap();
    let one = std::slice::from_ref(a);
    let (lulu, yojimbo) = (5, 14);

    assert!(!set_abilities(&mut save, &mut grid, &[lulu], one, true));
    assert!(save.buf == start && grid.len() == 1);
    let new = grid.applied(&save).unwrap();
    assert!(edit::character_flag(&new, a.flag, lulu).unwrap());
    let node = (0..sphere::NODE_SLOTS).find(|&i| sphere::node_type(&save, i) == Ok(a.node)).unwrap();
    assert_eq!(grid.state(&save, node, lulu), crate::pending::Unlock::TurningOn);
    assert!(!set_abilities(&mut save, &mut grid, &[lulu], one, false));
    assert!(grid.is_empty(), "unticking it again leaves nothing pending");

    assert!(set_abilities(&mut save, &mut grid, &[yojimbo], one, true));
    assert!(grid.is_empty() && edit::character_flag(&save, a.flag, yojimbo).unwrap());

    // Attack, Item, Defend and the like are never touched.
    let fixed = |s: &Save| {
        let listed = |f| abilities::with_flag(f).is_some();
        let fixed = ffx_core::flags::CHARACTER_ABILITIES.iter().filter(|f| !listed(*f));
        fixed.flat_map(|f| (0..CHARACTER_COUNT).map(|c| edit::character_flag(s, f, c).unwrap())).collect::<Vec<_>>()
    };
    let before = fixed(&save);
    let all: Vec<usize> = (0..CHARACTER_COUNT).collect();
    assert!(set_abilities(&mut save, &mut grid, &all, abilities::all(), true));
    grid.apply(&mut save).unwrap();
    assert!(all.iter().all(|&ch| abilities::all().iter().all(|a| edit::character_flag(&save, a.flag, ch).unwrap())));
    assert!(abilities::sync(&mut save).unwrap().is_empty());
    set_abilities(&mut save, &mut grid, &all, abilities::all(), false);
    grid.apply(&mut save).unwrap();
    assert!(all.iter().all(|&ch| abilities::all().iter().all(|a| !edit::character_flag(&save, a.flag, ch).unwrap())));
    assert!(fixed(&save) == before);
}
