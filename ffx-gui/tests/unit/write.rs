//! Only a save may write to disk. This runs the whole app without a window, clicks everything that isn't a save
//! button, and checks that the file and its folder stay exactly as they were.

use crate::first_screen::{FROM_ANOTHER, FROM_A_SAVE};
use crate::history::Move;
use crate::tests::app::{key, Target, Test, SCREEN};
use crate::{details_window, misc_tab, App, Tab};
use eframe::egui::{accesskit, vec2, Event, Key, Modifiers, Pos2, Rect};
use std::collections::{HashMap, HashSet};

/// The buttons that write a file, and those that only open the system's file dialog.
pub const NOT_CLICKED: [&str; 10] = ["Save", "Save As…", "Save all", "Export", "Open…", "New ⏷", FROM_A_SAVE, FROM_ANOTHER, "Import players from another save…", details_window::CHOOSE];
const SPHERE_GRID: &str = "Sphere Grid (";
/// How the buttons that open the tabs and windows start. A new one belongs here.
pub const VIEWS: [&str; 12] = ["Characters", "Equipment", "Items", MISC, SPHERE_GRID, "Blitzball", "Monster Arena", "Chapter Skip", "About", "Help", "Details", WARNINGS];
const MISC: &str = "Misc / Flags";
/// Only there with a save that has any, and tested in `warnings`.
const WARNINGS: &str = "⚠ ⏷";
const CLICKS_PER_VIEW: usize = 200;

/// Click, then type a digit and Enter if that put the cursor in a field. Returns what is on screen after that.
fn click_and_type(t: &mut Test, pos: Pos2) -> Vec<Target> {
    let shown = t.tap(pos);
    if !t.ctx.egui_wants_keyboard_input() {
        return shown;
    }
    let [down, up] = key(Modifiers::NONE, Key::Enter);
    t.frame(vec![Event::Text("7".into()), down, up]);
    t.frame(vec![])
}

#[test]
fn clicking_everything_writes_nothing() {
    std::thread::scope(|scope| {
        for view in VIEWS.into_iter().filter(|v| ![MISC, WARNINGS].contains(v)) {
            scope.spawn(move || click_everything(view, |_| {}));
        }
        for page in misc_tab::Page::ALL {
            scope.spawn(move || click_everything(MISC, |app| app.misc.page = page));
        }
    });
}

/// Click the button that opens `view`, then click around in there. What was clicked least comes first,
/// and a button that opens a menu is clicked again until the menu's items have had their turn. Every
/// fourth click in the sphere grid is anywhere at all, which reaches its map. `prepare` turns to one part of the view.
fn click_everything(view: &str, prepare: impl FnOnce(&mut App)) {
    let mut t = Test::new();
    prepare(&mut t.app);

    let behind = t.shown();
    let opener = behind.iter().find(|t| t.label.starts_with(view)).unwrap_or_else(|| panic!("no {view} button"));
    let is_tab = Tab::ALL.iter().any(|t| t.name() == view);
    // The extra windows are drawn over the main one here, so leave alone what is behind them.
    let place = |t: &Target| format!("{} {:?}", t.label, t.rect);
    let behind: HashSet<_> = if is_tab { HashSet::new() } else { behind.iter().map(place).collect() };
    let skipped = |t: &Target| behind.contains(&place(t)) || NOT_CLICKED.contains(&t.label.as_str()) || VIEWS.iter().any(|v| t.label.starts_with(v));
    let start = t.app.now();
    let mut on_screen = click_and_type(&mut t, opener.rect.center());

    // Clicks on each label, and on each thing. Many have no label, such as number fields.
    let (mut labels, mut things) = (HashMap::<String, usize>::new(), HashMap::<accesskit::NodeId, usize>::new());
    let mut reopened = HashMap::<accesskit::NodeId, usize>::new();
    let mut edited = false;
    let mut random = 12345_u32;
    for n in 0..CLICKS_PER_VIEW {
        let writes: Vec<Rect> = on_screen.iter().filter(|t| NOT_CLICKED.contains(&t.label.as_str())).map(|t| t.rect).collect();
        on_screen.retain(|t| !skipped(t));
        // Ties go by id, which is no order in particular: from the top, a filter would hide its list before that was clicked.
        let count = |t: &Target| (things.get(&t.id).copied().unwrap_or(0), labels.get(&t.label).copied().unwrap_or(0), t.id.0);
        let anywhere = view == SPHERE_GRID && n % 4 == 3;
        let target = on_screen.iter().min_by_key(|t| count(t)).filter(|_| !anywhere);
        let pos = match target {
            Some(t) => t.rect.center(),
            None if anywhere => {
                let mut next = || {
                    random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (random >> 16) as f32 / 65536.0
                };
                SCREEN.min + vec2(next(), next()) * SCREEN.size()
            }
            None => break,
        };
        // A row scrolled out of sight can lie under a save button, and egui also takes clicks just beside one.
        if writes.iter().any(|r| r.expand(8.0).contains(pos)) {
            if let Some(t) = target {
                *things.entry(t.id).or_default() += 1;
            }
            continue;
        }
        let after = click_and_type(&mut t, pos);
        edited |= t.app.unsaved();
        assert!(t.folder.untouched(), "{view}: clicking {:?} at {pos:?} wrote to disk without a save", target.map(|t| &t.label));
        if let Some(t) = target {
            *labels.entry(t.label.clone()).or_default() += 1;
            *things.entry(t.id).or_default() += 1;
            let was: HashSet<_> = on_screen.iter().map(|t| t.id).collect();
            let more = after.iter().any(|a| !was.contains(&a.id) && !skipped(a) && !a.label.is_empty() && !labels.contains_key(&a.label));
            let again = reopened.entry(t.id).or_default();
            // A box with a list has no label. One look at each list is enough.
            if more && *again < if t.label.is_empty() { 1 } else { 25 } {
                *again += 1;
                things.remove(&t.id);
                labels.remove(&t.label);
            }
        }
        on_screen = after;
    }
    // About, Help and Details only show text.
    assert!(edited || ["About", "Help", "Details"].contains(&view), "{view}: the clicks edited nothing");

    // Whatever the clicks edited can be undone, step by step, and redone.
    // The clicks may have undone some of it already.
    while t.app.history.next(Move::Redo).is_some() {
        t.app.go(Move::Redo);
    }
    let end = t.app.now();
    for (m, goal, word) in [(Move::Undo, &start, "undoing"), (Move::Redo, &end, "redoing")] {
        for n in 0.. {
            if t.app.history.next(m).is_none() {
                break;
            }
            t.app.go(m);
            // Drawing must not get in the way, but is too slow to do after each step.
            if n % 10 == 0 {
                t.frame(vec![]);
            }
        }
        let (goal_save, now) = (goal.applied(), t.app.now().applied());
        let left = ffx_core::changes::between(&goal_save, &now, &[]).unwrap();
        assert!(goal_save.same_content(&now), "{view}: {word} everything leaves {}", left.text());
        assert!(t.app.now().language == goal.language, "{view}: {word} the language");
    }
    assert!(t.folder.untouched(), "{view}: undo or redo wrote to disk");

    // The check does notice a save.
    t.app.save();
    assert!(!t.folder.untouched(), "{view}: {}", t.app.status);
}
