//! Tests of `ffx-gui/src/items.rs`.

use super::*;
use crate::history::Move;
use crate::tests::app::{bounds, Test, SCREEN};
use crate::Tab;
use eframe::egui::{vec2, Pos2, Rect};
use ffx_core::misc;

#[test]
fn two_columns_fit_in_the_smallest_window() {
    // What the inventory gets in a window of 900 (the least the window allows) and of 1180 pixels (its first size).
    assert_eq!(columns(626.0), (2, 203.0));
    assert_eq!(columns(906.0), (2, 240.0));
    assert_eq!(columns(500.0), (1, 240.0));
}

/// Bundles add to the lines that are there, and each is one step to undo.
#[test]
fn an_item_bundle_is_one_step() {
    let mut t = Test::new();
    t.app.tab = Tab::Items;
    // The file has 97, with little room for more.
    t.app.change(|s| edit::set_slot_quantity(s, 0, 50));
    t.frame(vec![]);
    let save = |t: &Test| t.app.opened().clone();
    let potions = |t: &Test| edit::inventory(&save(t)).unwrap().iter().filter(|s| s.name() == "Potion").map(|s| s.quantity).collect::<Vec<_>>();
    let (start, had) = (save(&t), potions(&t));
    assert_eq!(had, [50]);
    for n in 1..=2 {
        t.click("Actions ⏷");
        t.click("Healing");
        t.click(if n == 1 { "All of these" } else { "10 × Potion" });
        assert_eq!(potions(&t), [(had[0] + 10 * n).min(99)]);
    }
    t.app.go(Move::Undo);
    assert_eq!(potions(&t), [(had[0] + 10).min(99)]);
    t.app.go(Move::Undo);
    assert!(save(&t).same_content(&start));

    // Sorting is one step too, and its button is off when there is nothing to move.
    t.click("Actions ⏷");
    t.click("Sort by");
    t.click("Type, ascending");
    assert!(edit::is_sorted_by_type(&save(&t), false) && !save(&t).same_content(&start));
    t.click("Actions ⏷");
    t.click("Sort by");
    assert!(!t.has("Type, ascending") && t.has("Type, descending"));
    t.click("Actions ⏷");
    t.app.go(Move::Undo);
    assert!(save(&t).same_content(&start));

    // What this point of the story calls for, and no gil.
    let gil = |t: &Test| misc::GIL_FIELD.read(t.app.opened()).unwrap();
    let had_gil = gil(&t);
    t.click("Actions ⏷");
    t.click("Add suggested missing items");
    assert!(!save(&t).same_content(&start) && gil(&t) == had_gil);
    t.click("Actions ⏷");
    assert!(!t.has("Add suggested missing items"), "nothing is missing any more");
    t.click("Actions ⏷");
    t.app.go(Move::Undo);
    assert!(save(&t).same_content(&start));

    // Without room for what is new in it, the button is off.
    t.app.change(actions::get_99_of_every_item);
    t.app.change(|s| edit::set_slot_item(s, 0, tables::find_memory(tables::ITEMS, &edit::EMPTY_SLOT).unwrap()));
    t.click("Actions ⏷");
    t.click("Healing");
    assert!(t.has("All of these") && t.has("10 × Potion"), "Potion is new, and has a slot");
    assert!(!t.has("10 × Ether"), "at 99");
    // In the smallest window, each list is on the screen as a whole.
    let lists = BUNDLES.iter().map(|b| (b.name, b)).chain(MISC.iter().map(|b| ("Misc", b)));
    t.screen = Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0));
    for (menu, bundle) in lists {
        t.click(menu);
        let nodes = t.nodes(t.screen.size());
        let places: Vec<_> = bundle.items.iter().map(|(name, n)| {
            let b = nodes.iter().find(|x| x.label() == Some(&format!("{n} × {name}"))).and_then(bounds).unwrap();
            assert!(b.min.x >= 0.0 && b.max.x <= 900.0 && b.min.y >= 0.0 && b.max.y <= 600.0, "{name}: {b:?}");
            (b.min.y, b.min.x)
        }).collect();
        // From left to right, then down.
        assert!(places.is_sorted(), "{}: {places:?}", bundle.name);
    }
    t.screen = SCREEN;
    t.click("Remedies");
    assert!(!t.has("All of these") && !t.has("10 × Remedy"), "all at 99");
    t.click("Actions ⏷");
    t.app.change(|s| {
        *s = start.clone();
        Ok(())
    });

    t.click("Actions ⏷");
    t.click("Clear Inventory");
    assert_eq!(potions(&t), had, "it asks first");
    t.click("Clear Inventory");
    assert!(edit::inventory(&save(&t)).unwrap().iter().all(|s| s.is_empty()));
    t.app.go(Move::Undo);
    assert!(save(&t).same_content(&start));
}

/// The hover text of a bundle lists what is in it, and says why when it is grayed out.
#[test]
fn a_bundle_says_what_is_in_it_and_why_it_is_off() {
    let mut t = Test::new();
    t.app.tab = Tab::Items;
    let pointing_at = |t: &mut Test, menu: Option<&str>, label: &str| {
        t.click("Actions ⏷");
        menu.into_iter().for_each(|m| t.click(m));
        // Also finds what is grayed out.
        let at = t.nodes(SCREEN.size()).iter().find(|n| n.label() == Some(label)).and_then(bounds).unwrap();
        let shown = t.pointing_at(at.center());
        t.click("Actions ⏷");
        shown
    };
    let shown = pointing_at(&mut t, Some("Spheres"), "All of these");
    assert!(shown.contains("20 × Power Sphere") && shown.contains("10 × Warp Sphere"), "{shown}");
    t.app.change(actions::get_99_of_every_item);
    let shown = pointing_at(&mut t, Some("Spheres"), "All of these");
    assert!(shown.contains("You already have 99 of each."), "{shown}");
    let shown = pointing_at(&mut t, None, "Add suggested missing items");
    assert!(shown.contains("Nothing is missing."), "{shown}");
}
