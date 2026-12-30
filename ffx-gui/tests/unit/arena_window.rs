//! Tests of `ffx-gui/src/arena_window.rs`.

use super::*;
use crate::tests::app::{draw, key, Test};
use crate::tests::fixtures::{changed, early, later};
use crate::{App, Tab};
use eframe::egui::{vec2, Event, Key, Modifiers, Pos2};
use std::collections::HashSet;

/// The window over the Items tab, which has none of its labels.
fn window(page: Page) -> Test {
    let mut t = Test::new();
    t.app.tab = Tab::Items;
    t.app.arena.open = true;
    t.app.arena.page = page;
    t
}

fn creation(name: &str) -> usize {
    CREATIONS.iter().position(|c| c.name == name).unwrap()
}

/// The creations, one of which is half unlocked, so that all the notes show.
pub fn open_with_a_fix(app: &mut App) {
    app.change(|s| CREATIONS[2].unlocked.bits[1].write(s, true));
    (app.arena.open, app.arena.page) = (true, Page::Creations);
}

/// What is in this line of a card in the window, from the left: the text itself, then what is right of it. A text can be
/// clicked too, to select it. A card is less than 400 wide.
fn row(t: &mut Test, name: &str) -> Vec<Pos2> {
    // The tab behind it has buttons and fields in the same places.
    t.app.arena.open = false;
    let behind: HashSet<_> = t.shown().iter().map(|t| t.id).collect();
    t.app.arena.open = true;
    let shown = t.shown();
    let at = *t.places(name).first().unwrap_or_else(|| panic!("no {name}"));
    let near = |p: &Pos2| at.y_range().contains(p.y) && p.x > at.left() && p.x < at.left() + 360.0;
    let mut all: Vec<_> = shown.iter().filter(|t| !behind.contains(&t.id)).map(|t| t.rect.center()).filter(near).collect();
    all.sort_by(|a, b| a.x.total_cmp(&b.x));
    all
}

#[test]
fn drawing_changes_nothing() {
    let ctx = egui::Context::default();
    let mut half = later();
    CREATIONS[2].unlocked.bits[1].write(&mut half, true).unwrap();
    for s in [early(), later(), half] {
        for page in [Page::Fiends, Page::Creations] {
            let (mut st, mut now) = (State { page, ..Default::default() }, s.clone());
            for _ in 0..2 {
                draw(&ctx, vec2(1260.0, 720.0), vec![], |ui| show(ui, &mut st, &mut now));
            }
            assert!(now.bytes() == s.bytes());
        }
    }
}

/// The button in the top bar opens and closes it, and the pages switch.
#[test]
fn it_opens_from_the_top_bar() {
    let mut t = Test::new();
    t.app.tab = Tab::Items;
    assert!(!t.has("Fiends (0 of 102)"));
    t.click("Monster Arena");
    assert!(t.app.arena.open && t.has("10 of each") && !t.has("Stratoavis"));
    t.click("Creations (0 of 35)");
    assert!(t.has("Stratoavis") && !t.has("10 of each"));
    // Another save keeps the page.
    t.open("ffx_000");
    assert!(t.app.arena.open && t.has("Stratoavis"));
    t.click("Monster Arena");
    assert!(!t.app.arena.open && !t.has("Stratoavis"));
}

/// The first area is Besaid: its fields and its button change its three fiends and no other.
#[test]
fn an_area_fills_its_own_fiends() {
    let mut t = window(Page::Fiends);
    let start = t.app.opened().clone();
    let besaid: Vec<_> = ARENA[0].fields.iter().map(|f| f.offset).collect();
    let field = row(&mut t, "Dingo")[1];
    t.tap(field);
    t.frame([vec![Event::Text("99".into())], key(Modifiers::NONE, Key::Enter).into()].concat());
    assert_eq!(changed(&start, t.app.opened()), [besaid[0]]);
    assert_eq!(ARENA[0].fields[0].read(t.app.opened()), Ok(MOST), "it stops at 10");
    assert!(t.has("Fiends (1 of 102)"));
    t.undo();
    assert!(t.app.opened().bytes() == start.bytes());

    let mut buttons: Vec<_> = t.shown().iter().filter(|t| t.label == "10 of each").map(|t| t.rect.center()).collect();
    buttons.sort_by(|a, b| (a.y + a.x / 100.0).total_cmp(&(b.y + b.x / 100.0)));
    t.tap(buttons[0]);
    let mut want = besaid;
    want.sort();
    assert_eq!(changed(&start, t.app.opened()), want);
    assert!(ARENA[0].fields.iter().all(|f| f.read(t.app.opened()) == Ok(MOST)));
    assert!(t.has("Fiends (3 of 102)"));
}

/// "Catch" leaves the creation to the arena's owner. Its checkbox unlocks it right away.
#[test]
fn a_creation_is_caught_for_or_unlocked() {
    let mut t = window(Page::Creations);
    let start = t.app.opened().clone();
    let i = creation("Stratoavis");
    let [unlock, _, beat, catch] = row(&mut t, "Stratoavis")[..] else { panic!("not four things in the line") };
    t.tap(catch);
    assert!(arena::ready(t.app.opened(), i) && !arena::unlocked(t.app.opened(), i));
    assert!(t.texts().contains(&"Ready: talk to the owner".to_string()));
    assert_eq!(row(&mut t, "Stratoavis").len(), 3, "nothing left to catch");
    assert!(t.pointing_at(catch).contains("Everything it needs is caught."));

    let caught = t.app.opened().clone();
    t.tap(unlock);
    assert!(arena::unlocked(t.app.opened(), i) && t.has("Creations (1 of 35)"));
    let mut bits: Vec<_> = CREATIONS[i].unlocked.bits.iter().map(|b| b.offset).collect();
    bits.sort();
    assert_eq!(changed(&caught, t.app.opened()), bits);
    t.tap(beat);
    assert!(arena::beaten(t.app.opened(), i));
    (0..3).for_each(|_| t.undo());
    assert!(t.app.opened().bytes() == start.bytes(), "each click is one step");
}

/// Resting on a creation's progress lists the fiends it still needs, but not all 102 for Nemesis.
#[test]
fn the_progress_says_what_is_missing() {
    let mut t = window(Page::Creations);
    t.app.change(|s| arena::catch(s, &[8], 1));
    let progress = |t: &mut Test, name: &str| {
        let at = row(t, name)[1];
        t.pointing_at(at)
    };
    let text = progress(&mut t, "Stratoavis");
    assert!(text.contains("Takes 1 of every fiend of this area: Besaid.") && text.contains("Condor: 0 of 1"), "{text}");
    assert!(!text.contains("Dingo:"), "caught already: {text}");
    let text = progress(&mut t, "Nemesis");
    assert!(text.contains("all the other creations beaten") && text.contains("0 of 34 beaten"), "{text}");
    assert!(text.contains("and 90 more"), "{text}");
}

/// The Actions menu, and what is left for Nemesis after each.
#[test]
fn the_actions_do_all_of_them() {
    let mut t = window(Page::Creations);
    let action = |t: &mut Test, label: &str| {
        // The Items tab behind has an Actions menu too.
        let menu = t.shown().iter().filter(|t| t.label == "Actions ⏷").map(|t| t.rect.center()).collect::<Vec<_>>();
        for at in menu {
            t.tap(at);
            if t.has(label) {
                return t.click(label);
            }
            t.tap(at);
        }
        panic!("no {label}");
    };
    let counts = |t: &Test| (0..104).map(|n| arena::caught(t.app.opened(), n)).collect::<Vec<_>>();
    action(&mut t, "Catch at least 1 of every fiend");
    assert!(counts(&t).iter().all(|&n| n == 1));
    action(&mut t, "Catch 10 of every fiend");
    assert!(counts(&t).iter().all(|&n| n == MOST));
    assert!(!arena::ready(t.app.opened(), NEMESIS));
    action(&mut t, "Mark every creation as beaten");
    assert!(arena::ready(t.app.opened(), NEMESIS));
    action(&mut t, "Unlock every creation");
    assert!((0..CREATIONS.len()).all(|i| arena::unlocked(t.app.opened(), i)) && t.has("Creations (35 of 35)"));
    assert!(arena::half_unlocked(t.app.opened()).is_empty());
}

/// Fix is only there when something is wrong, and says what.
#[test]
fn a_half_unlocked_creation_can_be_fixed() {
    let mut t = window(Page::Creations);
    assert!(!t.has("Fix"));
    let start = t.app.opened().clone();
    let kottos = creation("Kottos");
    t.app.change(|s| CREATIONS[kottos].unlocked.bits[1].write(s, true));
    let fix = t.at("Fix").center();
    let hover = t.pointing_at(fix);
    assert!(hover.contains("so they would never come up: Kottos."), "{hover}");
    t.tap(fix);
    assert!(!t.has("Fix") && t.app.opened().bytes() == start.bytes());
}

/// The checkbox reopens the arena in one step, and the note about it goes.
#[test]
fn the_arena_can_be_reopened() {
    let mut t = window(Page::Fiends);
    let start = t.app.opened().clone();
    let note = |t: &mut Test| t.texts().iter().any(|text| text.contains("hasn't reopened yet"));
    assert!(note(&mut t));
    t.click("Arena reopened");
    assert!(arena::is_open(t.app.opened()) && arena::is_met(t.app.opened()) && !note(&mut t) && !t.has("Fix"));
    t.undo();
    assert!(t.app.opened().bytes() == start.bytes());
}

/// The first conversation has its own checkbox, which leaves the arena closed. Unticking it closes the arena too.
#[test]
fn the_first_conversation_can_be_skipped() {
    let mut t = window(Page::Fiends);
    let state = |t: &Test| (arena::is_met(t.app.opened()), arena::is_open(t.app.opened()));
    t.click("Talked to the owner");
    assert_eq!(state(&t), (true, false));
    t.click("Arena reopened");
    assert_eq!(state(&t), (true, true));
    t.click("Talked to the owner");
    assert_eq!(state(&t), (false, false));
}

/// After New Game+ the creations are still there to fight, and the window has no warning about them.
#[test]
fn new_game_plus_gets_no_warning() {
    let mut t = window(Page::Creations);
    t.app.change(|s| {
        arena::set_open(s, true)?;
        CREATIONS[2].unlocked.write(s, true)?;
        ffx_core::chapter::new_game_plus(s)
    });
    assert!(!t.has("Fix") && !t.texts().iter().any(|text| text.contains('⚠')));
}

/// Save all is the main window's Save: it writes the edits made elsewhere too.
#[test]
fn save_all_saves_everything() {
    let mut t = window(Page::Fiends);
    assert!(!t.has("Save all"), "nothing to save yet");
    t.app.change(|s| arena::catch(s, &[8], 3));
    t.app.change(|s| ffx_core::misc::GIL_FIELD.write(s, 4321));
    assert!(t.has("Save all") && t.folder.untouched());
    t.click("Save all");
    assert!(!t.app.unsaved(), "{}", t.app.status);
    t.open("ffx_012");
    assert_eq!((arena::caught(t.app.opened(), 8), ffx_core::misc::GIL_FIELD.read(t.app.opened())), (3, Ok(4321)));
}
