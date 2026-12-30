//! Tests of `ffx-gui/src/history.rs`, in the whole app. That undo covers every tab and window is tested in
//! `tests::write`, which undoes and redoes everything it clicked.

use super::*;
use crate::tests::app::{button, Test};
use crate::tests::history_stress::assert_same;
use crate::Tab;
use eframe::egui::{vec2, Event, Key, Modifiers, Pos2};
use ffx_core::{actions, misc};

const CTRL_SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };

impl History {
    /// How many steps there are to undo or redo.
    pub fn len(&self, m: Move) -> usize {
        match m {
            Move::Undo => self.undo.len(),
            Move::Redo => self.redo.len(),
        }
    }

    /// How much memory each step takes, by its own count: those to undo, then those to redo.
    pub fn costs(&self) -> Vec<usize> {
        self.undo.iter().chain(&self.redo).map(Step::memory).collect()
    }
}

impl Test {
    fn gil(&self) -> u32 {
        misc::GIL_FIELD.read(self.app.opened()).unwrap()
    }

    fn set_gil(&mut self, v: u32) {
        self.app.change(|s| misc::GIL_FIELD.write(s, v));
        self.frame(vec![]);
    }

    /// Where the gil field is.
    fn gil_field(&mut self) -> Pos2 {
        self.app.tab = Tab::Misc;
        let mut shown = self.shown();
        // From the top, because a click further down can open a section and move everything.
        shown.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
        let before = self.gil();
        // Fields have no label. It is the first one that the arrow key changes.
        for t in shown.iter().filter(|t| t.label.is_empty()) {
            let at = t.rect.center();
            self.tap(at);
            self.press(Modifiers::NONE, Key::ArrowUp);
            let found = self.gil() != before;
            self.app.revert();
            self.app.tab = Tab::Misc;
            self.press(Modifiers::NONE, Key::Escape);
            if found {
                self.app.history = History::new(self.app.now());
                return at;
            }
        }
        panic!("no field for gil");
    }

    fn title(&self, m: Move) -> Option<&str> {
        self.app.history.next(m).map(|n| n.title.as_str())
    }
}

#[test]
fn the_buttons_and_shortcuts_undo_and_redo() {
    let mut t = Test::new();
    let gil = t.gil();
    assert!(!t.has("Undo") && !t.has("Redo"), "both are disabled");
    t.set_gil(1);
    t.set_gil(2);
    assert_eq!(t.title(Move::Undo).unwrap(), "Misc: Gil 1 ➡ 2");
    t.click("Undo");
    assert_eq!(t.gil(), 1);
    t.undo();
    assert_eq!(t.gil(), gil);
    assert!(!t.app.unsaved() && !t.has("Undo"));
    t.click("Redo");
    assert_eq!((t.gil(), t.app.unsaved()), (1, true));
    t.press(CTRL_SHIFT, Key::Z);
    assert_eq!(t.gil(), 2);
    t.undo();
    t.redo();
    assert_eq!(t.gil(), 2);
    t.undo();
    t.set_gil(3);
    assert!(!t.has("Redo"), "a new edit ends what could be redone");
    assert!(t.folder.untouched());
}

#[test]
fn typing_a_number_is_one_step() {
    let mut t = Test::new();
    let gil = t.gil();
    let field = t.gil_field();
    t.tap(field);
    for c in ["1", "2", "3"] {
        t.frame(vec![Event::Text(c.into())]);
    }
    assert_eq!(t.gil(), 123);
    // In the field, the shortcut takes back the typing.
    t.undo();
    assert_ne!(t.gil(), 123);
    assert!(t.title(Move::Redo).is_none(), "the history wasn't used");
    t.redo();
    assert_eq!(t.gil(), 123);
    // The button ends typing and undoes the number.
    t.click("Undo");
    t.frame(vec![]);
    assert_eq!(t.gil(), gil);
    t.redo();
    assert_eq!(t.gil(), 123);
    t.press(Modifiers::NONE, Key::Enter);
    t.undo();
    assert_eq!((t.gil(), t.app.history.len(Move::Undo)), (gil, 0));
}

/// A field that was only clicked, such as the next one after Tab, leaves the shortcut to the history.
#[test]
fn a_field_without_typing_leaves_the_shortcut_alone() {
    let mut t = Test::new();
    let field = t.gil_field();
    let gil = t.gil();
    t.set_gil(5);
    t.tap(field);
    t.undo();
    assert_eq!(t.gil(), gil, "and the field doesn't write its old text back");
}

#[test]
fn every_drag_is_one_step() {
    let mut t = Test::new();
    let field = t.gil_field();
    // Below the most that can be entered, or there is no way up.
    t.set_gil(1000);
    t.app.history = History::new(t.app.now());
    let gil = t.gil();
    let mut after = vec![];
    for _ in 0..2 {
        t.frame(vec![Event::PointerMoved(field)]);
        t.frame(vec![button(field, true)]);
        for x in [20.0, 40.0, 60.0] {
            t.frame(vec![Event::PointerMoved(field + vec2(x, 0.0))]);
        }
        t.frame(vec![button(field + vec2(60.0, 0.0), false)]);
        t.frame(vec![]);
        after.push(t.gil());
    }
    assert!(gil < after[0] && after[0] < after[1], "{gil} {after:?}");
    t.undo();
    assert_eq!(t.gil(), after[0]);
    t.undo();
    assert_eq!((t.gil(), t.app.history.len(Move::Undo)), (gil, 0));
}

#[test]
fn a_button_that_does_a_lot_is_one_step() {
    let mut t = Test::new();
    let start = t.app.now();
    t.click("Max Stats");
    let name = t.app.history.next(Move::Undo).unwrap().clone();
    assert_eq!(name.title, "Max Stats");
    assert!(name.detail.starts_with("Tidus: ") && name.detail.contains("sphere grid"), "{}", name.detail);
    assert!(!t.app.sphere.pending.is_empty());
    t.undo();
    assert!(t.app.sphere.pending.is_empty() && t.app.now().save.bytes() == start.save.bytes());
    assert!(!t.app.unsaved());
    assert_eq!(t.app.status, "Undone: Max Stats");
    t.redo();
    assert!(!t.app.sphere.pending.is_empty());
}

/// Dragged back to where it began a step is gone, and the one before it still leads to the very same bytes, even if a
/// remembered count changed along the way.
#[test]
fn a_step_that_ends_where_it_began_leaves_the_one_before() {
    let mut now = Test::new().app.now();
    let start = now.clone();
    let mut h = History::new(now.clone());
    let drag = Some(Id::unique("drag"));
    let mut record = |h: &mut History, gil, gesture| {
        misc::GIL_FIELD.write(&mut now.save, gil).unwrap();
        now.counts.set_count(&mut now.save.clone(), 0, gil as usize, 0).unwrap();
        h.record(now.clone(), gesture, None, None);
    };
    record(&mut h, 1, None);
    record(&mut h, 2, drag);
    record(&mut h, 3, drag);
    assert_eq!(h.len(Move::Undo), 2);
    record(&mut h, 1, drag);
    assert_eq!(h.len(Move::Undo), 1);
    assert_same(&h.go(Move::Undo).unwrap().0, &start, "undoing the first");
    assert_same(&h.go(Move::Redo).unwrap().0, &now, "redoing it");
}

/// An overdrive mode's remembered count can change without the save. That is no step, but undoing the next one keeps it.
#[test]
fn a_remembered_count_is_no_step_and_stays() {
    let mut t = Test::new();
    let mut s = t.app.opened().clone();
    actions::get_all_overdrive_modes_everyone(&mut s, &mut t.app.chars.mode_counts).unwrap();
    let counts = t.app.chars.mode_counts.clone();
    assert!(counts != Default::default());
    t.app.record(Default::default());
    assert!(t.app.history.next(Move::Undo).is_none());
    t.app.change(|s| misc::set_character_name(s, 0, "Jecht"));
    t.app.record(Default::default());
    t.app.go(Move::Undo);
    assert!(t.app.chars.mode_counts == counts);
}

#[test]
fn revert_can_be_undone() {
    let mut t = Test::new();
    let gil = t.gil();
    t.set_gil(1);
    t.app.sphere.pending.toggle(&t.app.session.as_ref().unwrap().opened.save, 6, 1);
    t.frame(vec![]);
    let pending = t.app.sphere.pending.clone();
    assert!(!pending.is_empty());
    t.click("Revert");
    assert!(t.gil() == gil && !t.app.unsaved());
    assert_eq!(t.title(Move::Undo), Some("Revert"));
    t.undo();
    assert!(t.gil() == 1 && t.app.sphere.pending == pending && t.app.unsaved());
    t.undo();
    t.undo();
    assert!(!t.app.unsaved());
    // Reverting nothing isn't a step, and keeps what can be redone.
    t.click("Revert");
    assert!(t.title(Move::Undo).is_none() && t.title(Move::Redo).is_some());
    assert!(t.folder.untouched());
}

#[test]
fn undo_goes_back_past_a_save_but_not_past_opening() {
    let mut t = Test::new();
    let gil = t.gil();
    t.set_gil(1);
    t.app.sphere.pending.toggle(&t.app.session.as_ref().unwrap().opened.save, 6, 1);
    t.frame(vec![]);
    t.app.save();
    t.frame(vec![]);
    let file = std::fs::read(t.folder.path("ffx_012")).unwrap();
    assert!(!t.app.unsaved());
    // Saving isn't a step. The first undo takes back the node, which is in the file now.
    t.undo();
    assert!(t.app.unsaved() && t.gil() == 1);
    assert!(t.app.changes().text().contains("1 sphere grid"), "{}", t.app.changes().text());
    t.undo();
    assert!(t.app.unsaved() && t.gil() == gil);
    t.redo();
    t.redo();
    assert!(!t.app.unsaved(), "the same as the file again: {}", t.app.changes().text());
    assert_eq!(std::fs::read(t.folder.path("ffx_012")).unwrap(), file);

    // Saved in the middle, the steps on both sides still lead to the very same bytes.
    let last = t.app.now();
    t.undo();
    t.undo();
    let first = t.app.now();
    t.redo();
    t.app.save();
    t.redo();
    assert_same(&t.app.now(), &last, "redoing past a save");
    t.undo();
    t.app.save();
    t.undo();
    assert_same(&t.app.now(), &first, "undoing past a save");

    t.open("ffx_000");
    t.frame(vec![]);
    assert!(t.title(Move::Undo).is_none() && t.title(Move::Redo).is_none());
}
