//! Tests of `ffx-gui/src/blitzball_window.rs`.

use super::*;
use crate::tests::app::{draw, key, Test};
use crate::tests::fixtures::{early, later, EARLY};
use crate::Tab;
use eframe::egui::{vec2, Event, Key, Modifiers};

/// Every page draws both real saves and every point of the chapter table without changing them.
#[test]
fn drawing_changes_nothing() {
    let ctx = egui::Context::default();
    let chapters = ffx_core::chapter::all().into_iter().map(|c| {
        let mut s = early();
        c.apply(&mut s);
        s
    });
    for s in [early(), later()].into_iter().chain(chapters) {
        for (page, _) in PAGES {
            let mut st = State { page, ..Default::default() };
            let mut now = s.clone();
            for _ in 0..2 {
                draw(&ctx, vec2(1280.0, 860.0), vec![], |ui| show(ui, &mut st, &mut now, &s));
            }
            assert_eq!(now.bytes(), s.bytes());
        }
    }
}

/// Save all is the main window's Save: it writes the edits made elsewhere too.
#[test]
fn save_all_saves_everything() {
    let mut t = Test::new();
    t.app.blitz.open = true;
    assert!(!t.has("Save all"), "nothing to save yet");
    t.app.change(|s| blitz::set_level(s, 5, 42));
    t.app.sphere.pending.move_to(&t.app.session.as_ref().unwrap().opened.save, 0, 3, true);
    assert!(t.has("Save all") && t.folder.untouched());
    t.click("Save all");
    assert!(!t.app.unsaved(), "{}", t.app.status);
    assert!(t.folder.path("ffx_012.bak").exists(), "a backup is kept");
    t.open("ffx_012");
    assert_eq!(blitz::LEVEL.read(t.app.opened(), 5), 42);
    assert_eq!(t.app.sphere.pending.position(t.app.opened(), 0), Some(3));
}

/// The techniques card adds and removes what its tab says, and nothing else.
#[test]
fn the_technique_tabs_edit_their_own_list() {
    let mut t = Test::new();
    t.app.blitz.open = true;
    // The Abilities card on the Characters tab, behind the window, has the same buttons.
    t.app.tab = Tab::Items;
    let lists = |t: &Test| {
        let save = t.app.opened();
        [blitz::knows, blitz::found].map(|on| (1..=blitz::TECHS).filter(|&tech| on(save, blitz::TIDUS, tech)).collect::<Vec<_>>())
    };
    // Tidus knows the Jecht Shot and the Sphere Shot.
    let start = t.app.opened().clone();
    assert_eq!(lists(&t), [vec![1, 3], vec![]]);
    for (tab, all, add, want) in [("Learned (", "Learn all", 1, [vec![1, 3], vec![]]), ("Tech Find (", "Get all", 3, [vec![1, 3], vec![3]])] {
        t.click_start(tab);
        if add == 1 {
            t.click("×");
            assert_eq!(lists(&t), [vec![3], vec![]]);
            assert_eq!(blitz::equipped(t.app.opened(), blitz::TIDUS, 0), 0, "it was equipped");
        }
        // The picker is left of the button. Its first entry is the first technique not on the list.
        let picker = t.at_start(all).left_center() - vec2(40.0, 0.0);
        t.tap(picker);
        // The list on the page may have the same name further up, so take the last.
        let entry = t.shown().iter().rfind(|t| t.label == blitz::tech_name(add)).expect("an entry in the picker").rect.center();
        t.tap(entry);
        assert_eq!(lists(&t), want);
    }
    t.click("×");
    let mut end = t.app.opened().clone();
    end.bytes_mut()[blitz::equipped_offset(blitz::TIDUS, 0)] = 1;
    assert!(end.bytes() == start.bytes(), "back where it began, but for the slot");
}

/// Tidus starts with Sphere Shot in a slot that isn't open yet. It has to be there when the slot opens,
/// also after typing a level like 12 over another, which passes through level 1.
#[test]
fn a_technique_stays_in_its_slot_while_the_slot_is_closed() {
    const SPHERE_SHOT: u8 = 3;
    let mut t = Test::with(EARLY);
    t.app.blitz.open = true;
    let now = |t: &Test| (blitz::slots(t.app.opened(), blitz::TIDUS), blitz::equipped(t.app.opened(), blitz::TIDUS, 0));
    assert_eq!(now(&t), (0, SPHERE_SHOT));
    // The number fields have no label. The level is the top one of those above and right of this button.
    let below = t.at("Max level");
    let shown = t.shown();
    let fields = shown.iter().filter(|t| t.label.is_empty() && t.rect.width() < 50.0).map(|t| t.rect);
    let near = fields.filter(|r| r.left() > below.right() && r.left() < below.right() + 100.0 && (below.top() - 150.0..below.top()).contains(&r.top()));
    let level = near.min_by(|a, b| a.top().total_cmp(&b.top())).expect("the level").center();
    for (typed, slots, what) in [("3", 1, "opened"), ("2", 0, "closed"), ("12", 3, "past level 1"), ("20", 4, "past level 2")] {
        t.tap(level);
        for c in typed.chars() {
            t.frame(vec![Event::Text(c.into())]);
        }
        t.frame(key(Modifiers::NONE, Key::Enter).into());
        t.frame(vec![]);
        assert_eq!(now(&t), (slots, SPHERE_SHOT), "{what}");
    }
}
