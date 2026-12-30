//! Tests of `ffx-gui/src/characters.rs`.

use super::*;
use crate::tests::app::{key, texts, Target, Test};
use crate::tests::fixtures::{changed, early, later};
use crate::history::Move;
use crate::warnings::{self, Fix};
use eframe::egui::{pos2, vec2, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, Rect, TouchPhase};
use ffx_core::{equipment as eq, sphere};

/// The box is there for every aeon and no one else, and the Magus Sisters share Cindy's.
#[test]
fn a_click_sets_whether_an_aeon_was_summoned() {
    let mut t = Test::new();
    let start = t.app.opened().clone();
    for ch in 0..CHARACTER_COUNT {
        t.app.chars.ch = ch;
        let shown = t.has("Summoned before");
        assert_eq!(shown, ch >= edit::FIRST_AEON);
        if !shown {
            continue;
        }
        t.click("Summoned before");
        assert_eq!(changed(&start, t.app.opened()), [aeon::summoned_flag(ch).unwrap().0]);
        t.undo();
        assert!(t.app.opened().bytes() == start.bytes());
    }
}

/// Max Stats queues the nodes. Saving gives what the core action writes, and Discard gives back
/// the stats that counted on those nodes.
#[test]
fn max_stats_waits_on_the_grid() {
    let everyone: Vec<usize> = (0..CHARACTER_COUNT).collect();
    for chars in [&[0][..], &[2], &[9], &everyone] {
        let mut start = later();
        // An edited gauge maximum, which Max Stats puts back.
        edit::write_stat(&mut start, &edit::OVERDRIVE_GAUGE_MAX, chars[0], 255).unwrap();
        let nodes = |s: &Save| s.bytes()[sphere::NODES..sphere::NODES + 2 * sphere::NODE_SLOTS].to_vec();
        let (mut save, mut grid) = (start.clone(), Pending::default());
        assert!(max_stats(&mut save, &mut grid, chars).unwrap());
        assert_eq!(nodes(&save), nodes(&start), "nothing on the grid is written yet");
        assert_eq!(grid.is_empty(), chars == [9], "only aeons have nothing to queue");

        let mut want = start.clone();
        chars.iter().for_each(|&ch| actions::max_stats(&mut want, ch).unwrap());
        let (mut saved, mut g) = (save.clone(), grid.clone());
        g.apply(&mut saved).unwrap();
        assert!(saved.bytes() == want.bytes(), "the trails too");

        // A second click, and an ability queued after it, don't lose the old stats.
        max_stats(&mut save, &mut grid, chars).unwrap();
        set_abilities(&mut save, &mut grid, &[3], &abilities::all()[..1], true).unwrap();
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
    let mut save = later();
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
    max_stats(&mut save, &mut grid, &[0, 1]).unwrap();
    let links = |s: &Save| s.bytes()[sphere::LINKS..][..sphere::LINK_COUNT].to_vec();
    assert!(links(&grid.applied(&save).unwrap()) == links(&want));
    grid.prune(&save);
    max_stats(&mut save, &mut grid, &[0, 1]).unwrap();
    assert!(links(&grid.applied(&save).unwrap()) == links(&want));

    let node = find(&save, &|n, t| sphere::is_stat(t) && grid.state(&save, n, 0) == crate::pending::Unlock::TurningOn);
    grid.toggle(&save, node, 0);
    assert!(links(&grid.applied(&save).unwrap()) == links(&want));
}

/// Max Base Stats leaves the grid alone, also what is pending, and is one step to undo.
#[test]
fn max_base_stats_leaves_the_grid_alone() {
    let mut t = Test::new();
    let before = t.app.opened().clone();
    t.click_start("More");
    t.click("Max Base Stats");
    assert!(t.app.sphere.pending.is_empty() && t.app.unsaved());
    let mut want = before.clone();
    actions::max_base_stats(&mut want, 0).unwrap();
    assert!(t.app.opened().bytes() == want.bytes());
    t.undo();
    assert!(t.app.opened().bytes() == before.bytes());
}

/// Once the nodes are saved, a later Discard leaves the stats alone.
#[test]
fn saved_max_stats_survive_a_later_discard() {
    let (mut save, mut grid) = (later(), Pending::default());
    max_stats(&mut save, &mut grid, &[0]).unwrap();
    grid.apply(&mut save).unwrap();
    let saved = save.bytes().to_vec();
    max_stats(&mut save, &mut grid, &[0]).unwrap();
    let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::is_stat(sphere::node_type(&save, n).unwrap())).unwrap();
    grid.toggle(&save, node, 0);
    grid.discard(&mut save);
    assert!(save.bytes() == saved);
    // The same when the nodes got into the save through the grid window's Actions menu.
    let mut save = later();
    max_stats(&mut save, &mut grid, &[0]).unwrap();
    sphere::activate_all(&mut save, Some(0)).unwrap();
    let before = save.bytes().to_vec();
    grid.prune(&save);
    grid.discard(&mut save);
    assert!(save.bytes() == before);
}

/// Lulu's Fury waits with the grid change that teaches its spell, and one always stays.
#[test]
fn a_fury_waits_with_its_spell() {
    let mut save = later();
    let start = save.bytes().to_vec();
    let mut grid = Pending::default();
    let fury = |s: &Save, name: &str| overdrives::of(edit::LULU).any(|i| ffx_core::flags::OVERDRIVES[i].label == name && overdrives::is_on(s, i));
    let ultima: Vec<_> = abilities::all().iter().filter(|a| a.flag.label == "Ultima").copied().collect();
    set_abilities(&mut save, &mut grid, &[edit::LULU], &ultima, true).unwrap();
    assert!(save.bytes() == start && fury(&grid.shown(&save), "Ultima Fury"));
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

    set_abilities(&mut save, &mut grid, &[edit::LULU], abilities::all(), false).unwrap();
    grid.apply(&mut save).unwrap();
    let on: Vec<_> = overdrives::of(edit::LULU).filter(|&i| overdrives::is_on(&save, i)).collect();
    assert_eq!(on, [overdrives::of(edit::LULU).start]);
    set_abilities(&mut save, &mut grid, &[edit::LULU], abilities::all(), true).unwrap();
    grid.apply(&mut save).unwrap();
    assert!(overdrives::of(edit::LULU).all(|i| overdrives::is_on(&save, i)));
}

/// Ticking an ability here saves the same as clicking its node on the map: the ability, the node and
/// Lulu's Fury. So does going back, also among the pending nodes of Max Stats.
#[test]
fn an_ability_and_its_node_change_alike() {
    let start = later();
    let mut maxed = (start.clone(), Pending::default());
    max_stats(&mut maxed.0, &mut maxed.1, &(0..sphere::PARTY).collect::<Vec<_>>()).unwrap();
    let compare = |(save, pending): &(Save, Pending), ch: usize, a: &abilities::GridAbility| {
        let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::node_type(save, n) == Ok(a.node)).unwrap();
        let had = sphere::activated(save, node, ch).unwrap();
        let (mut save, mut here, mut map) = (save.clone(), pending.clone(), pending.clone());
        for on in [!had, had] {
            let what = format!("{} of {ch}: {on}", a.flag.label);
            assert!(!set_abilities(&mut save, &mut here, &[ch], std::slice::from_ref(a), on).unwrap(), "{what} waits for a save");
            map.toggle(&save, node, ch);
            let (here, map) = (here.applied(&save).unwrap(), map.applied(&save).unwrap());
            assert!(here.bytes() == map.bytes(), "{what}");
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
    let mut save = early();
    let start = save.bytes().to_vec();
    let mut grid = Pending::default();
    let a = abilities::all().iter().find(|a| a.flag.label == "Ultima").unwrap();
    let one = std::slice::from_ref(a);
    let (lulu, yojimbo) = (5, 14);

    assert!(!set_abilities(&mut save, &mut grid, &[lulu], one, true).unwrap());
    assert!(save.bytes() == start && grid.len() == 1);
    let new = grid.applied(&save).unwrap();
    assert!(edit::character_flag(&new, a.flag, lulu).unwrap());
    let node = (0..sphere::NODE_SLOTS).find(|&i| sphere::node_type(&save, i) == Ok(a.node)).unwrap();
    assert_eq!(grid.state(&save, node, lulu), crate::pending::Unlock::TurningOn);
    assert!(!set_abilities(&mut save, &mut grid, &[lulu], one, false).unwrap());
    assert!(grid.is_empty(), "unticking it again leaves nothing pending");

    assert!(set_abilities(&mut save, &mut grid, &[yojimbo], one, true).unwrap());
    assert!(grid.is_empty() && edit::character_flag(&save, a.flag, yojimbo).unwrap());

    // Attack, Item, Defend and the like are never touched.
    let fixed = |s: &Save| {
        let listed = |f| abilities::with_flag(f).is_some();
        let fixed = ffx_core::flags::CHARACTER_ABILITIES.iter().filter(|f| !listed(*f));
        fixed.flat_map(|f| (0..CHARACTER_COUNT).map(|c| edit::character_flag(s, f, c).unwrap())).collect::<Vec<_>>()
    };
    let before = fixed(&save);
    let all: Vec<usize> = (0..CHARACTER_COUNT).collect();
    assert!(set_abilities(&mut save, &mut grid, &all, abilities::all(), true).unwrap());
    grid.apply(&mut save).unwrap();
    assert!(all.iter().all(|&ch| abilities::all().iter().all(|a| edit::character_flag(&save, a.flag, ch).unwrap())));
    assert!(abilities::sync(&mut save).unwrap().is_empty());
    set_abilities(&mut save, &mut grid, &all, abilities::all(), false).unwrap();
    grid.apply(&mut save).unwrap();
    assert!(all.iter().all(|&ch| abilities::all().iter().all(|a| !edit::character_flag(&save, a.flag, ch).unwrap())));
    assert!(fixed(&save) == before);
}

/// The Abilities card adds and removes what its tab says. For a party member that waits on the grid; an aeon's goes into the save.
#[test]
fn the_ability_tabs_edit_their_own_kind() {
    use abilities::Kind;
    for ch in [edit::TIDUS, edit::VALEFOR] {
        let mut t = Test::new();
        t.app.chars.ch = ch;
        let known = |t: &Test| {
            let save = t.app.sphere.pending.applied(t.app.opened()).unwrap();
            abilities::all().iter().filter(|a| edit::character_flag(&save, a.flag, ch).unwrap()).map(|a| a.flag.label).collect::<Vec<_>>()
        };
        let black: Vec<_> = abilities::all().iter().filter(|a| a.kind == Kind::BlackMagic).map(|a| a.flag.label).collect();
        let (start, before) = (t.app.opened().clone(), known(&t));
        t.click_start("Black Magic (");

        // The picker is left of the button. Take its last entry that is on screen.
        let picker = t.at("Learn all").left_center() - vec2(40.0, 0.0);
        t.tap(picker);
        let open = t.shown();
        let new = black.iter().find(|n| !before.contains(n)).unwrap();
        assert!(open.iter().all(|t| t.label != "Holy"), "only black magic is offered");
        t.tap(open.iter().rfind(|t| t.label == *new).expect("an entry in the picker").rect.center());
        let now = known(&t);
        assert!(now.contains(new) && now.len() == before.len() + 1);
        assert_eq!(t.app.opened().bytes() == start.bytes(), ch == edit::TIDUS, "only the grid's wait");
        assert_eq!(t.app.sphere.pending.is_empty(), ch != edit::TIDUS);

        t.click("Learn all");
        let now = known(&t);
        assert!(black.iter().all(|n| now.contains(n)));
        assert!(now.iter().all(|n| before.contains(n) || black.contains(n)), "the other tabs stay");

        // Take off everything that was added.
        while known(&t).len() > before.len() {
            let list: Vec<_> = known(&t).into_iter().filter(|n| black.contains(n)).collect();
            let i = list.iter().position(|n| !before.contains(n)).unwrap();
            let mut removers: Vec<_> = t.shown().iter().filter(|t| t.label == "×").map(|t| t.rect.center()).collect();
            removers.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
            assert_eq!(removers.len(), list.len(), "a × per line");
            t.tap(removers[i]);
            assert!(!known(&t).contains(&list[i]));
        }
        assert_eq!(known(&t), before);
        assert!(t.app.opened().bytes() == start.bytes() && t.app.sphere.pending.is_empty(), "back where it began");
    }
}

/// Discard on the Abilities card takes back one character's ability changes, those on the grid and those in the
/// save, and leaves everything else pending.
#[test]
fn discarding_abilities_leaves_other_changes() {
    for ch in [edit::TIDUS, edit::VALEFOR] {
        let mut t = Test::new();
        t.app.chars.ch = ch;
        assert!(!t.has("Discard"), "nothing to discard yet");
        // A stat node of Tidus's and an ability of Yuna's, which stay.
        let save = t.app.opened().clone();
        let stat = (0..sphere::NODE_SLOTS).find(|&n| sphere::is_stat(sphere::node_type(&save, n).unwrap()) && !sphere::activated(&save, n, 0).unwrap()).unwrap();
        t.app.sphere.pending.toggle(&save, stat, 0);
        t.app.sphere.pending.stage(&save, |s| abilities::set(s, 1, &abilities::all()[0], true)).unwrap();
        assert_eq!(t.app.sphere.pending.len(), 2);
        // And Kimahri's defeated enemies.
        t.app.change(|s| s.set_uint(edit::char_offset(22112, 3), 4, 777));
        // Current HP goes along if the node is HP.
        t.frame(vec![]);
        let want = t.app.opened().clone();

        ["×", "Learn all", "×", "Discard"].into_iter().for_each(|label| t.click(label));
        assert_eq!(t.app.sphere.pending.len(), 2);
        assert!(t.app.opened().bytes() == want.bytes());
        assert!(!t.has("Discard"));

        // After a save, that is what Discard goes back to.
        t.click("Learn all");
        assert!(t.has("Discard"));
        t.app.save();
        assert!(!t.has("Discard"), "{}", t.app.status);
    }
}

/// The overdrive gauge's maximum is locked. With Advanced Override it can be changed, and saving keeps it,
/// also after the save is opened again. Fix puts it back.
#[test]
fn saving_keeps_a_gauge_maximum_with_the_override() {
    let mut t = Test::new();
    let max = |t: &Test| edit::read_stat(t.app.opened(), &edit::OVERDRIVE_GAUGE_MAX, 0).unwrap();
    assert!(!t.has("Advanced Override"), "in the menu");
    let locked = t.shown().len();
    t.click_start("More");
    assert!(!t.app.chars.advanced_override);
    t.click("Advanced Override");
    assert!(t.app.chars.advanced_override && !t.app.unsaved());
    t.press(Modifiers::NONE, Key::Escape);
    assert_eq!(t.shown().len(), locked + 3, "the maximum is a field now, and the poison damage has a name and a field");

    t.app.change(|s| edit::write_gauge_max(s, 0, 200));
    t.app.save();
    assert!(!t.app.unsaved(), "{}", t.app.status);
    assert_eq!(max(&t), 200);
    t.open("ffx_012");
    assert!(!t.app.chars.advanced_override && !t.app.unsaved());
    let found = warnings::list(t.app.opened());
    assert!(found.iter().any(|w| w.soft && w.text == "Tidus has an edited overdrive gauge maximum"), "{found:#?}");
    t.app.save();
    assert_eq!(max(&t), 200, "saving again without the override");
    t.app.fix(Fix::Gauges);
    assert_eq!(max(&t), 100);

    t.app.change(|s| edit::write_gauge_max(s, 0, 50));
    t.app.change(|s| edit::write_stat(s, &edit::OVERDRIVE_GAUGE, 0, 50));
    let found = warnings::list(t.app.opened());
    let short = found.iter().find(|w| w.fix == Some(Fix::Gauges)).unwrap();
    assert!(!short.soft && short.text == "Tidus's overdrives will fail, the gauge maximum is too low", "{found:#?}");
    // The ⚠ beside the maximum says why.
    let shapes = t.frame_with_shapes(vec![]).1;
    let maximum = texts(&shapes).into_iter().find(|(text, _)| text == "/ 50").unwrap().1;
    assert!(t.pointing_at(maximum.right_center() + vec2(12.0, 0.0)).contains("the overdrive doesn't happen and the turn is skipped"));
}

/// Checking an overdrive mode zeroes its count, and unchecking it brings the count back, also after a
/// look at someone else and after Get All Overdrive Modes.
#[test]
fn an_overdrive_mode_gets_its_count_back() {
    let mut t = Test::new();
    // Tidus's Healer: the count and the learned bit.
    let healer = |t: &Test| (t.app.opened().uint(22130, 2).unwrap(), t.app.opened().bit(22164, 3).unwrap());
    let start = t.app.opened().clone();
    assert_eq!(healer(&t), (80, false));
    t.click_start("Healer");
    assert_eq!(healer(&t), (0, true));
    t.app.chars.ch = 1;
    t.frame(vec![]);
    t.app.chars.ch = 0;
    t.click_start("Healer");
    assert!(t.app.opened().bytes() == start.bytes());

    t.click_start("More");
    t.click("Get All Overdrive Modes");
    assert_eq!(healer(&t), (0, true));
    t.click_start("Healer");
    assert_eq!(healer(&t), (80, false));
}

/// Picking a mode learns it, and going back to the one before restores the save. So does undo.
#[test]
fn picking_an_overdrive_mode_learns_it() {
    let mut t = Test::new();
    let start = t.app.opened().clone();
    let old = tables::OVERDRIVE_MODES.iter().find(|e| e.id() == edit::overdrive_mode(&start, 0).unwrap()).unwrap().name;
    let state = |t: &Test| (edit::overdrive_mode(t.app.opened(), 0).unwrap(), t.app.opened().uint(22130, 2).unwrap(), t.app.opened().bit(22164, 3).unwrap());
    pick_mode(&mut t, "Healer");
    assert_eq!(state(&t), (3, 0, true));
    let picked = t.app.opened().clone();
    pick_mode(&mut t, old);
    assert!(t.app.opened().bytes() == start.bytes());
    // Undo and redo take what is remembered along.
    t.undo();
    assert!(t.app.opened().bytes() == picked.bytes());
    pick_mode(&mut t, old);
    assert!(t.app.opened().bytes() == start.bytes());
    t.undo();
    t.undo();
    assert!(t.app.opened().bytes() == start.bytes());
}

/// Advanced Override offers the party the modes nobody learns, and an aeon nothing.
#[test]
fn advanced_override_offers_every_overdrive_mode() {
    let mut t = Test::new();
    let start = t.app.opened().clone();
    let at = mode_box(&mut t);
    assert!(!offered(&mut t, at).iter().any(|l| l.contains("Aeons Only")));
    t.app.chars.advanced_override = true;
    let all = offered(&mut t, at);
    assert!(all.iter().any(|l| l == "⚠ Aeons Only") && all.iter().any(|l| l == "⚠ Boss") && all.iter().any(|l| l == "Healer"), "{all:?}");
    pick_mode(&mut t, "⚠ Aeons Only");
    let s = t.app.opened();
    assert_eq!((edit::overdrive_mode(s, 0), s.bit(22166, 3), s.uint(22162, 2)), (Ok(19), Ok(true), Ok(65535)));
    let old = tables::OVERDRIVE_MODES.iter().find(|e| e.id() == edit::overdrive_mode(&start, 0).unwrap()).unwrap().name;
    pick_mode(&mut t, old);
    assert!(t.app.opened().bytes() == start.bytes());
    t.app.chars.ch = edit::FIRST_AEON;
    assert!(!t.texts().iter().any(|text| text == "Overdrive Mode"));
}

/// Inside the box beside "Overdrive Mode".
fn mode_box(t: &mut Test) -> Pos2 {
    let shapes = t.frame_with_shapes(vec![]).1;
    texts(&shapes).into_iter().find(|(text, _)| text == "Overdrive Mode").unwrap().1.right_center() + vec2(40.0, 0.0)
}

fn pick_mode(t: &mut Test, name: &str) {
    let at = mode_box(t);
    let before: Vec<_> = t.shown().iter().map(|t| t.id).collect();
    t.tap(at);
    // The list is on top of the check boxes with the same names. It may be longer than its window, so search.
    t.frame(vec![Event::Text(name.trim_start_matches("⚠ ").into())]);
    t.frame(vec![]);
    let row = t.shown().into_iter().find(|t| !before.contains(&t.id) && t.label == name).unwrap_or_else(|| panic!("no {name}"));
    t.tap(row.rect.center());
}

/// The ↔ between the party slots that can be clicked, from the left.
fn swaps(t: &mut Test) -> Vec<Rect> {
    let mut all: Vec<_> = t.shown().iter().filter(|t| t.label == "↔").map(|t| t.rect).collect();
    all.sort_by(|a, b| a.left().total_cmp(&b.left()));
    all
}

/// The names in the list that opens here.
fn offered(t: &mut Test, picker: Pos2) -> Vec<String> {
    let before: Vec<_> = t.shown().iter().map(|t| t.id).collect();
    t.tap(picker);
    let mut new = t.shown();
    // Long lists scroll.
    new.append(&mut t.hidden);
    let mut new: Vec<_> = new.into_iter().filter(|t| !before.contains(&t.id) && !t.label.is_empty()).collect();
    new.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
    t.tap(picker);
    new.into_iter().map(|t| t.label).collect()
}

/// A party slot offers the enabled main characters who aren't in another slot, and Override everyone who isn't.
#[test]
fn the_party_order_offers_only_who_can_join() {
    let mut t = Test::new();
    // Slots 1 to 3 hold someone, the rest nobody.
    let first = swaps(&mut t);
    assert_eq!(first.len(), 2, "nobody swaps with an empty slot");
    let first = first[0];
    let (slot_1, slot_2) = (first.left_center() - vec2(60.0, 0.0), first.right_center() + vec2(60.0, 0.0));
    let order = |s: &Save| [0, 1, 2].map(|i| edit::party_member(s, i).unwrap());
    let start = order(t.app.opened());
    t.tap(first.center());
    assert_eq!(order(t.app.opened()), [start[1], start[0], start[2]]);
    // Tidus is in slot 1 now, Lulu in slot 2 and Kimahri in slot 3. The rest of the party comes last, to swap with.
    assert_eq!(offered(&mut t, slot_2), ["Lulu", "Nobody", "Tidus", "Kimahri"]);
    // An aeon in the party is like anyone else there, also without Override.
    t.app.change(|s| s.set(edit::PARTY_ORDER_OFFSET + 3, &[8]));
    assert_eq!(offered(&mut t, slot_2), ["Lulu", "Nobody", "Tidus", "Kimahri", "Valefor"]);
    t.app.change(actions::only_tidus_in_party);
    let characters = ["Yuna", "Auron", "Kimahri", "Wakka", "Lulu", "Rikku", "Seymour", "Nobody"];
    assert_eq!(offered(&mut t, slot_2), characters, "the empty slot after Tidus takes anyone but aeons");
    assert_eq!(offered(&mut t, slot_1), ["Tidus"], "the first slot can't be emptied");
    assert!(swaps(&mut t).is_empty(), "Tidus can't swap with nobody");
    // The same in the Activation list of Tidus, until someone else is there. It is under the party order.
    t.app.chars.ch = 0;
    let activation = t.at("Max Stats").left_center() - vec2(335.0, 0.0);
    assert_eq!(offered(&mut t, activation), ["Enabled"]);
    t.app.change(|s| actions::set_activation(s, 1, edit::ENABLED));
    assert_eq!(offered(&mut t, activation), ["Enabled", "Disabled", "Inactivated"]);
    assert_eq!(offered(&mut t, slot_2), ["Yuna", "Nobody"], "only the empty slot takes someone who isn't enabled");
    // Choosing Nobody for her inactivates her, and picking her again brings her back.
    let pick = |t: &mut Test, name: &str| {
        t.tap(slot_2);
        // The list is right under its slot.
        let far = |t: &&Target| (t.rect.center() - slot_2).length();
        let row = t.shown().iter().filter(|t| t.label == name).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap().rect.center();
        t.tap(row);
    };
    let yuna = |t: &Test| (edit::party_member(t.app.opened(), 1).unwrap(), edit::activation(t.app.opened(), 1).unwrap());
    pick(&mut t, "Nobody");
    assert_eq!(yuna(&t), (edit::NOBODY, edit::INACTIVATED));
    pick(&mut t, "Yuna");
    assert_eq!(yuna(&t), (1, edit::ENABLED));
    pick(&mut t, "Nobody");
    t.app.change(|s| edit::set_activation(s, 2, edit::DISABLED));
    t.app.chars.party_override = true;
    assert!(!offered(&mut t, slot_1).contains(&"Nobody".into()));
    let all = offered(&mut t, slot_2);
    assert_eq!(all[..8], characters, "everyone but Tidus, who is in slot 1");
    assert_eq!(all[8..], edit::CHARACTERS[edit::FIRST_AEON..], "the aeons are apart");
}

/// What the party order of a save holds already is pointed out, and only someone's second slot has a fix.
#[test]
fn an_odd_party_order_is_pointed_out() {
    const NO: u8 = edit::NOBODY;
    let mut s = later();
    actions::only_tidus_in_party(&mut s).unwrap();
    edit::set_activation(&mut s, 2, edit::DISABLED).unwrap();
    let auron = ("Auron is in party slot 2".to_string(), None);
    let repeated = ("Tidus is in the party again in slot 3".to_string(), Some(Fix::RepeatedMembers));
    // An aeon only gets a note.
    let aeon = ("Valefor is in party slot 3".to_string(), None);
    let gap = ("Party slot 1 is empty, but a later one isn't".to_string(), None);
    let nobody = ("Nobody is in the party".to_string(), None);
    for (order, want) in [
        ([0, NO, NO], vec![]),
        ([0, 2, 0], vec![auron.clone(), repeated]),
        ([0, 2, 8], vec![auron.clone(), aeon]),
        ([0, 2, NO], vec![auron.clone()]),
        ([NO, 2, NO], vec![gap, auron]),
        ([NO, NO, NO], vec![nobody]),
    ] {
        s.set(edit::PARTY_ORDER_OFFSET, &order).unwrap();
        let found: Vec<_> = warnings::list(&s).into_iter().filter(|w| w.text.to_lowercase().contains("party")).map(|w| (w.text, w.fix)).collect();
        assert_eq!(found, want, "{order:?}");
    }
}

/// The party order scrolls sideways with a plain mouse wheel when it doesn't fit.
#[test]
fn the_mouse_wheel_scrolls_the_party_order() {
    let mut t = Test::new();
    t.app.chars.party_override = true;
    let before = swaps(&mut t)[0].center();
    // The slots that hold someone are the first three, so their ↔ leave on the left.
    let wheel = Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(0.0, -100.0), phase: TouchPhase::Move, modifiers: Default::default(), source: MouseWheelSource::Wheel };
    t.frame(vec![Event::PointerMoved(before + vec2(60.0, 0.0)), wheel]);
    (0..30).for_each(|_| drop(t.frame(vec![])));
    let after = swaps(&mut t)[0].center();
    assert!(after.x < before.x - 50.0, "{before} {after}");
}

#[test]
fn a_name_still_being_typed_can_be_undone() {
    let mut t = Test::new();
    let name = |t: &Test| misc::character_name(t.app.opened(), 0).unwrap();
    let old = name(&t);
    let heading = t.at("Max Stats");
    // The name's box is in the row above.
    let found = (0..60).map(|i| pos2(heading.left() - 200.0 + 10.0 * i as f32, heading.top() - 24.0)).find(|&at| {
        t.tap(at);
        t.ctx.egui_wants_keyboard_input()
    });
    assert!(found.is_some(), "the box");
    t.frame(vec![Event::Text("X".into())]);
    assert!(t.app.unsaved() && name(&t) == old);
    t.click("Undo");
    assert!(!t.app.unsaved() && name(&t) == old);
    assert!(!t.has("Undo"));
    t.redo();
    assert!(name(&t).contains('X'), "{}", name(&t));
}

/// The Name box still holds the old name when something else writes one. That isn't typing, so Revert and Save leave it.
#[test]
fn a_name_changed_elsewhere_stays() {
    let mut t = Test::new();
    let name = |t: &Test| misc::character_name(t.app.opened(), 0).unwrap();
    let old = name(&t);
    t.app.change(|s| misc::set_character_name(s, 0, "Shuyin"));
    t.app.revert();
    assert_eq!(name(&t), old);
    t.app.go(crate::history::Move::Undo);
    assert_eq!(name(&t), "Shuyin");
    t.frame(vec![]);
    t.app.change(|s| misc::set_character_name(s, 0, "Jecht"));
    t.app.save();
    assert_eq!(name(&t), "Jecht");
}

/// A gauge with an edited maximum can be filled without Advanced Override, and goes no higher.
#[test]
fn an_edited_gauge_can_be_filled() {
    let mut t = Test::new();
    t.app.change(|s| edit::write_gauge_max(s, 0, 200));
    assert!(!t.app.chars.advanced_override);
    for (typed, want) in [("150", 150), ("200", 200), ("7", 7), ("255", 200)] {
        // The field is right before its maximum.
        let maximum = t.places("/ 200")[0];
        let before = |t: &&Target| t.rect.y_range().contains(maximum.center().y) && t.rect.right() <= maximum.left();
        let field = t.shown().iter().filter(before).max_by(|a, b| a.rect.right().total_cmp(&b.rect.right())).unwrap().rect.center();
        t.tap(field);
        t.frame([vec![Event::Text(typed.into())], key(Modifiers::NONE, Key::Enter).into()].concat());
        assert_eq!(edit::read_stat(t.app.opened(), &edit::OVERDRIVE_GAUGE, 0), Ok(want), "typed {typed}");
    }
    assert_eq!(edit::read_stat(t.app.opened(), &edit::OVERDRIVE_GAUGE_MAX, 0), Ok(200));
    assert!(!t.app.chars.advanced_override);
}

/// Every kind of line the hover text of a total can have.
#[test]
fn the_total_explains_the_gear_bonus() {
    let total = |base, nodes, percent, limit| stat_caps::Total { base, nodes, percent, limit };
    let gear = |abilities: &[&'static str], percent| stat_caps::GearBonus { abilities: abilities.to_vec(), percent };
    let tip = |s: &edit::Stat, t: stat_caps::Total, g: Option<stat_caps::GearBonus>| total_tip(s, &t, g.as_ref());

    assert_eq!(tip(&edit::BASE_HP, total(1000, 200, 15, 9999), Some(gear(&["HP +5%", "HP +10%"], 15))), "\
        Base 1,000 + 200 from the sphere grid = 1,200\n\
        Gear: HP +5%, HP +10% = 15% of 1,200 = 180\n\
        Total: 1,200 + 180 = 1,380");
    assert_eq!(tip(&edit::BASE_HP, total(9000, 600, 10, 9999), Some(gear(&["HP +10%"], 10))).lines().last(), Some("The game stops at 9,999 without Break HP Limit armor."));
    assert_eq!(tip(&edit::BASE_HP, total(90_000, 9000, 10, 99_999), Some(gear(&["HP +10%"], 10))).lines().last(), Some("The game stops at 99,999."));

    let battle = "The game counts this in battle and leaves the stat as it is, so it isn't in the total.";
    for (stat, ability, what) in [
        (edit::STRENGTH, "Strength +5%", "more physical damage dealt"),
        (edit::MAGIC, "Magic +5%", "more magic damage dealt"),
        (edit::DEFENSE, "Defense +5%", "less physical damage taken"),
        (edit::MAGIC_DEFENSE, "Magic Def +5%", "less magic damage taken"),
    ] {
        let sum = "Base 20 + 6 from the sphere grid = 26";
        let with = tip(&stat, total(20, 6, 0, 255), Some(gear(&[ability], 5)));
        assert_eq!(with, format!("{sum}\nGear: {ability} = 5% {what}\n{battle}"));
        let without = tip(&stat, total(20, 6, 0, 255), Some(gear(&[], 0)));
        assert_eq!(without, format!("{sum}\nGear: no {} +% on what they wear", stat.short()));
        assert_eq!(tip(&stat, total(20, 6, 0, 255), None), sum);
    }
}

/// The hover text goes by what the character wears in the open save.
#[test]
fn pointing_at_a_total_names_the_worn_gear() {
    let mut t = Test::new();
    t.app.change(|s| {
        let weapon = s.u8(eq::worn_offset(0, false))? as usize;
        (0..eq::AUTO_ABILITY_SLOTS).try_for_each(|i| eq::set_auto_ability(s, weapon, i, tables::find_name(tables::AUTO_ABILITIES, ["Strength +5%", "Empty"][i.min(1)]).unwrap()))
    });
    // The total is at the right of the Strength field.
    let field = t.beside("Strength");
    let line = t.places("Strength")[0].center().y;
    let total = stat_caps::total(t.app.opened(), 0, &edit::STRENGTH, edit::read_stat(t.app.opened(), &edit::STRENGTH, 0).unwrap()).unwrap();
    let at = t.places(&thousands(total.value())).into_iter().find(|r| r.y_range().contains(line) && r.left() > field.x).unwrap().center();
    assert!(!t.texts().iter().any(|text| text.contains("more physical damage dealt")));
    let hover = t.pointing_at(at);
    assert!(hover.contains("Strength +5%") && hover.contains("more physical damage dealt"), "{hover}");
}

/// Tidus's current HP, and the most he has with what is pending.
fn tidus_hp(t: &Test) -> (u32, u32) {
    let shown = t.app.now().applied();
    (edit::read_stat(&shown, &edit::CURRENT_HP, 0).unwrap(), stat_caps::maximum(&shown, 0).unwrap().0)
}

/// Type into the field for one of the first five stats, one digit in each frame.
fn type_stat(t: &mut Test, stat: &edit::Stat, digits: &str) {
    let rank = edit::CHARACTER_STATS.iter().position(|s| s == stat).unwrap();
    let label = if rank < 3 { stat.label } else { stat.short() };
    let name = t.places(label)[0];
    // What the sphere grid adds stands between the name and the field.
    let field = |t: &Target| t.rect.y_range().contains(name.center().y) && t.rect.left() > name.left() + NAME_WIDTH;
    let at = t.shown().into_iter().filter(field).min_by(|a, b| a.rect.left().total_cmp(&b.rect.left())).unwrap().rect.center();
    t.tap(at);
    for d in digits.chars() {
        t.frame(vec![Event::Text(d.into())]);
    }
    t.frame(key(Modifiers::NONE, Key::Enter).into());
    t.frame(vec![]);
}

/// No digit on the way to the new base costs a hurt character HP, and typing is one step to undo.
#[test]
fn current_hp_follows_a_base_hp_being_typed() {
    let mut t = Test::new();
    for (current, base, want) in [(None, "3000", None), (None, "100", None), (Some(300), "3000", Some(300)), (Some(900), "100", None)] {
        if let Some(v) = current {
            t.app.change(|s| edit::write_stat(s, &edit::CURRENT_HP, 0, v));
            t.frame(vec![]);
        }
        let before = t.app.opened().clone();
        type_stat(&mut t, &edit::BASE_HP, base);
        assert_eq!(edit::read_stat(t.app.opened(), &edit::BASE_HP, 0), Ok(base.parse().unwrap()));
        let (now, most) = tidus_hp(&t);
        assert_eq!(now, want.unwrap_or(most), "{current:?} {base}");
        t.undo();
        assert!(t.app.opened().bytes() == before.bytes(), "one step takes back both");
        // The next case starts from the file again.
        t.app.revert();
        t.frame(vec![]);
        assert!(!t.app.unsaved());
    }
}

/// The field for current HP stops at the maximum, which stands beside it. MP does the same.
#[test]
fn current_hp_and_mp_stop_at_the_maximum() {
    let mut t = Test::new();
    let (hp, mp) = stat_caps::maximum(t.app.opened(), 0).unwrap();
    assert!(t.texts().contains(&format!("/ {}", thousands(hp))));
    for (stat, most) in [(edit::CURRENT_HP, hp), (edit::CURRENT_MP, mp)] {
        type_stat(&mut t, &stat, "7");
        assert_eq!(edit::read_stat(t.app.opened(), &stat, 0), Ok(7));
        type_stat(&mut t, &stat, "9999");
        assert_eq!(edit::read_stat(t.app.opened(), &stat, 0), Ok(most));
    }
}

/// Armor and pending nodes change the maximum as well. Revert brings back what the file has.
#[test]
fn current_hp_follows_armor_and_nodes() {
    let mut t = Test::new();
    let start = tidus_hp(&t);
    assert_eq!(start.0, start.1);
    let save = t.app.opened().clone();
    let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::node_type(&save, n) == Ok(34) && sphere::activated(&save, n, 0) == Ok(false)).unwrap();
    t.app.sphere.pending.toggle(&save, node, 0);
    t.frame(vec![]);
    let with_node = tidus_hp(&t);
    assert!(with_node.1 > start.1 && with_node.0 == with_node.1, "{with_node:?}");
    let armor = u8::try_from(eq::list().iter().find(|e| eq::Record::read(&save, e.record).is_ok_and(|r| r.occupied() && r.is_armor() && r.equipped_on() == 0)).unwrap().record).unwrap();
    let ability = ffx_core::tables::find_name(tables::AUTO_ABILITIES, "HP +20%").unwrap();
    t.app.change(|s| eq::set_auto_ability(s, armor.into(), 0, ability));
    t.frame(vec![]);
    let with_armor = tidus_hp(&t);
    assert!(with_armor.1 > with_node.1 && with_armor.0 == with_armor.1, "{with_armor:?}");
    t.app.change(|s| eq::set_equipped_on(s, armor.into(), edit::NOBODY));
    t.frame(vec![]);
    let bare = tidus_hp(&t);
    assert!(bare.1 < with_armor.1 && bare.0 == bare.1, "{bare:?}");
    t.app.revert();
    t.frame(vec![]);
    assert!(t.app.opened().bytes() == save.bytes() && !t.app.unsaved());
}

/// A save that has less than the maximum comes back from Revert as it was, even if the maximum was brought down to it.
#[test]
fn revert_does_not_fill_up_hp() {
    let mut file = later();
    edit::write_stat(&mut file, &edit::CURRENT_HP, 0, 620).unwrap();
    file.finalize(true);
    let mut t = Test::with(file.bytes());
    let nodes = tidus_hp(&t).1 - 520;
    t.app.change(|s| edit::write_stat(s, &edit::BASE_HP, 0, 620 - nodes));
    t.frame(vec![]);
    assert_eq!(tidus_hp(&t), (620, 620));
    t.app.revert();
    t.frame(vec![]);
    assert_eq!((tidus_hp(&t), t.app.unsaved()), ((620, 520 + nodes), false));
}

/// An aeon's page leaves out what never changes for one, and nobody's page has the poison damage. Advanced Override shows it all.
#[test]
fn fields_that_never_change_need_the_override() {
    let mut t = Test::new();
    let start = t.app.opened().clone();
    let names = [edit::SPHERE_LEVEL, edit::SPHERE_LEVELS_USED, edit::ABILITY_POINTS, edit::TOTAL_AP, schema::BATTLES_JOINED, edit::POISON_DAMAGE].map(|s| s.short());
    let mut shown = |ch: usize, unlocked: bool| {
        (t.app.chars.ch, t.app.chars.advanced_override) = (ch, unlocked);
        let texts = t.texts();
        assert!(texts.iter().any(|text| text == edit::ENEMIES_DEFEATED.short()));
        names.map(|name| texts.iter().any(|text| text == name))
    };
    for ch in 0..CHARACTER_COUNT {
        let aeon = ch >= edit::FIRST_AEON;
        assert_eq!(shown(ch, false), [!aeon, !aeon, !aeon, !aeon, !aeon, false], "{ch}");
        assert_eq!(shown(ch, true), [true; 6], "{ch}");
    }
    assert!(t.app.opened().bytes() == start.bytes());
}

/// The check box of a mode, the box with the one in use and its open list all say how a mode fills the gauge.
#[test]
fn overdrive_modes_explain_themselves_on_hover() {
    let mut t = Test::new();
    let healer = "Charges when character heals allies.";
    let check = t.at_start("Healer").center();
    let hover = t.pointing_at(check);
    assert!(hover.contains(healer) && hover.contains("22164"), "{hover}");

    let at = mode_box(&mut t);
    let used = overdrive_modes::about(edit::overdrive_mode(t.app.opened(), 0).unwrap()).unwrap();
    assert!(t.pointing_at(at).contains(used));
    let before: Vec<_> = t.shown().iter().map(|t| t.id).collect();
    t.tap(at);
    let row = t.shown().into_iter().find(|t| t.label == "Healer" && !before.contains(&t.id)).unwrap().rect.center();
    assert!(t.pointing_at(row).contains(healer));
}

/// The question mark beside each base stat of an aeon shows the formula with the numbers of the save, for each kind of stat.
#[test]
fn an_aeons_base_explains_itself() {
    let mut t = Test::new();
    let bahamut = edit::FIRST_AEON + 4;
    t.app.chars.ch = bahamut;
    let base = OwnStats::read(t.app.opened()).base(bahamut, &edit::STRENGTH).unwrap();
    // Advanced Override turns the base into a field.
    let on_line = |t: &mut Test| {
        let line = t.places("Strength")[0];
        let mut found: Vec<_> = t.shown().iter().map(|t| t.rect).filter(|r| r.y_range().contains(line.center().y) && r.left() > line.right()).collect();
        found.sort_by(|a, b| a.left().total_cmp(&b.left()));
        found
    };
    let marks = t.places("?");
    assert_eq!(marks.len(), edit::BASE_STATS.len());
    let strength = t.places("Strength")[0].center().y;
    let mark = marks.iter().find(|m| m.y_range().contains(strength)).unwrap().center();
    let hover = t.pointing_at(mark);
    assert!(hover.contains("Yuna's Strength: 5 × 160% = 8") && hover.contains("÷ 7 =") && !hover.contains("her armor"), "{hover}");
    let number = t.places(&thousands(base)).into_iter().find(|r| r.y_range().contains(strength) && r.right() < mark.x).unwrap();
    assert!(t.pointing_at(number.center()).contains("Yuna's Strength: 5 × 160% = 8"));
    let edit_to = |t: &mut Test, at: Pos2, n: u32| {
        t.tap(at);
        t.frame([vec![Event::Text(n.to_string())], key(Modifiers::NONE, Key::Enter).into()].concat());
    };
    let bonus = |t: &Test| edit::read_stat(t.app.opened(), &edit::STRENGTH, bahamut).unwrap();
    let field = on_line(&mut t).iter().find(|r| r.left() > mark.x + 8.0).unwrap().center();
    edit_to(&mut t, field, 9);
    assert_eq!(bonus(&t), 9, "the bonus is a field without the override");

    t.app.chars.advanced_override = true;
    assert_eq!(t.places("?").len(), marks.len());
    let right = t.places("Strength")[0].right();
    let field = on_line(&mut t).iter().find(|r| r.left() > right + 8.0).unwrap().center();
    let hover = t.pointing_at(field);
    assert!(hover.contains("Yuna's Strength: 5 × 160% = 8"), "{hover}");
    let total = |t: &Test| edit::read_stat(t.app.opened(), &aeon::total_stat(&edit::STRENGTH), bahamut).unwrap();
    for typed in [base + 20, 3] {
        edit_to(&mut t, field, typed);
        t.frame(vec![]);
        assert_eq!((bonus(&t), total(&t)), (9, typed + 9), "written as typed, and the bonus stays");
        for shown in [typed, typed + 9] {
            assert!(t.places(&shown.to_string()).iter().any(|r| r.y_range().contains(strength)), "{shown}");
        }
        assert!(t.app.history.next(Move::Undo).unwrap().title.contains(&format!("Strength without the bonus {base} ➡ {typed}")));
        assert!(!t.app.changes().is_empty());
        // An edit of Yuna's changes every other total, and not this one.
        let hp = |t: &Test| edit::read_stat(t.app.opened(), &aeon::total_stat(&edit::BASE_HP), bahamut).unwrap();
        let before = hp(&t);
        t.app.change(|s| edit::write_stat(s, &edit::BASE_HP, 1, 5000));
        t.frame(vec![]);
        assert!(hp(&t) > before && total(&t) == typed + 9);
        t.undo();
        assert_eq!(hp(&t), before, "the same step");
        t.undo();
        assert_eq!((bonus(&t), total(&t)), (9, base + 9), "one step");
    }
    t.undo();
    t.app.chars.advanced_override = false;

    let s = t.app.opened();
    let tip = |stat| base_tip(s, bahamut, stat);
    assert!(tip(&edit::BASE_HP).contains("× 7 =") && tip(&edit::BASE_MP).contains("× 3 ÷ 10 ="));
    assert!(tip(&edit::LUCK).eq("Yuna's Luck: 17"), "{}", tip(&edit::LUCK));

    let with = |battles: u32, hp: u32| {
        let mut s = s.clone();
        s.set_uint(misc::BATTLES_FOUGHT, 4, battles).unwrap();
        for stat in edit::BASE_STATS {
            edit::write_stat(&mut s, stat, 1, 1).unwrap();
        }
        edit::write_stat(&mut s, &edit::BASE_HP, 1, hp).unwrap();
        s
    };
    assert!(base_tip(&with(700, 1), bahamut, &edit::MAGIC_DEFENSE).contains("Minimum from 600 battles on: "));
    assert!(!base_tip(&with(700, 9999), bahamut, &edit::BASE_HP).contains("Minimum"));
}

/// A typed base is in the file as it was typed, also with nodes of Yuna's that were still pending, and the override shows it again.
#[test]
fn a_typed_base_is_saved_as_it_is() {
    let mut t = Test::new();
    let (ch, strength) = (edit::FIRST_AEON, &edit::STRENGTH);
    let bonus = edit::read_stat(t.app.opened(), strength, ch);
    t.app.change(|s| aeon::set_base(s, ch, strength, 200));
    t.frame(vec![]);
    // Enough that the minimum for the battles doesn't hide the node.
    t.app.change(|s| edit::write_stat(s, &edit::BASE_HP, 1, 5000));
    t.frame(vec![]);
    let save = t.app.opened().clone();
    let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::node_type(&save, n) == Ok(34) && sphere::activated(&save, n, 1) == Ok(false)).unwrap();
    t.app.sphere.pending.toggle(&save, node, 1);
    t.frame(vec![]);
    let shown = t.app.now().applied();
    t.app.save();
    let saved = t.app.opened();
    assert!(!t.app.unsaved(), "{}", t.app.status);
    assert_eq!(edit::read_stat(saved, strength, ch), bonus);
    assert_eq!(OwnStats::as_stored(saved).base(ch, strength), Some(200));
    // The other totals went along with the node.
    let hp = OwnStats::read(saved).base(ch, &edit::BASE_HP);
    assert!(hp > OwnStats::read(&save).base(ch, &edit::BASE_HP));
    assert_eq!((OwnStats::as_stored(saved).base(ch, &edit::BASE_HP), OwnStats::as_stored(&shown)), (hp, OwnStats::as_stored(saved)));
}
