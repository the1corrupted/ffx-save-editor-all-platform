//! Tests of `ffx-gui/src/save_check.rs`.

use super::*;
use crate::questions::CloseChoice;
use crate::tests::write::{frame, tap, Folder, Target};
use crate::tests::fixtures;
use ffx_core::edit;

struct Test {
    folder: Folder,
    ctx: egui::Context,
    app: App,
}

impl Test {
    /// A save with one yellow warning, from an edit that isn't saved, and a pending sphere grid change.
    fn new(name: &str) -> Test {
        let folder = Folder::new(name, &[("ffx_012", fixtures::LATER), ("ffx_000", fixtures::EARLY)]);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::empty();
        app.open(&folder.dir.join("ffx_012"));
        let mut t = Test { folder, ctx, app };
        assert!(t.app.risks().is_empty(), "the save itself has nothing yellow");
        t.app.sphere.pending.toggle(&t.app.session.as_ref().unwrap().opened.save, 6, 1);
        t.double_item();
        assert_eq!(t.app.risks().len(), 1);
        t
    }

    /// Put an item that is on one line on a second one too.
    fn double_item(&mut self) {
        let s = self.app.session.as_mut().unwrap();
        let save = &mut s.opened.save;
        let slots = edit::inventory(save).unwrap();
        let lines = |i: usize| slots.iter().filter(|s| (s.index, s.kind) == (slots[i].index, slots[i].kind)).count();
        let have = (0..slots.len()).find(|&i| !slots[i].is_empty() && lines(i) == 1).unwrap();
        let free = slots.iter().position(|s| s.is_empty()).unwrap();
        save.set(edit::ITEM_CODES_OFFSET + 2 * free, &[slots[have].index, slots[have].kind]).unwrap();
        edit::set_slot_quantity(save, free, 1).unwrap();
        s.dirty = true;
    }

    fn shown(&mut self) -> Vec<Target> {
        frame(&self.ctx, &mut self.app, vec![]);
        frame(&self.ctx, &mut self.app, vec![])
    }

    fn has(&mut self, label: &str) -> bool {
        self.shown().iter().any(|t| t.label == label)
    }

    fn click(&mut self, label: &str) {
        let at = self.shown().iter().find(|t| t.label == label).unwrap_or_else(|| panic!("no {label}")).rect.center();
        tap(&self.ctx, &mut self.app, at);
    }

    fn request(&mut self, what: Write) {
        let ctx = self.ctx.clone();
        self.app.request_write(&ctx, what);
    }
}

/// Cancel leaves the file and the edits alone, whatever was going to write them.
#[test]
fn cancel_writes_nothing_and_keeps_the_edits() {
    let mut t = Test::new("risky-cancel");
    let before = t.app.snapshot().unwrap();
    let next = ToOpen::File(t.folder.dir.join("ffx_000"));
    for what in [Write::Save, Write::SaveAs, Write::Export(Platform::Switch), Write::Quit, Write::Open(next)] {
        let label = if matches!(what, Write::Export(_)) { "Export anyway" } else { "Save anyway" };
        t.request(what);
        assert!(t.has(label));
        t.click("Cancel");
        assert!(!t.has(label) && t.app.save_check.asking.is_none());
        let now = t.app.snapshot().unwrap();
        assert!(now.save.buf == before.save.buf && now.pending == before.pending);
        assert!(t.folder.untouched() && t.app.unsaved() && !t.app.allow_close);
    }
}

/// The Save button asks, and "Save anyway" writes. After that only another warning asks again.
#[test]
fn save_anyway_asks_once() {
    let mut t = Test::new("risky-save");
    t.click("Save");
    assert!(t.folder.untouched());
    t.click("Save anyway");
    assert!(!t.app.unsaved() && !t.folder.untouched(), "{}", t.app.status);
    let gil = |t: &mut Test, n| {
        let s = t.app.session.as_mut().unwrap();
        ffx_core::misc::GIL_FIELD.write(&mut s.opened.save, n).unwrap();
        s.dirty = true;
    };
    gil(&mut t, 4321);
    t.click("Save");
    assert!(!t.app.unsaved() && !t.has("Save anyway"), "the user has agreed to this one");
    t.double_item();
    t.click("Save");
    assert!(t.app.unsaved() && t.has("Save anyway"), "another one asks");
    t.click("Cancel");
    // Opening it again starts over.
    let path = t.app.session.as_ref().unwrap().path.clone();
    t.app.open(&path);
    t.app.warn_duplicates = false;
    gil(&mut t, 1234);
    t.click("Save");
    assert!(t.app.unsaved() && t.has("Save anyway"));
}

/// "Save and quit" and "Save and open" go on after "Save anyway".
#[test]
fn quitting_and_opening_go_on_after_the_answer() {
    let mut t = Test::new("risky-quit");
    let ctx = t.ctx.clone();
    t.app.close_choice(&ctx, CloseChoice::Save);
    assert!(!t.app.allow_close && t.folder.untouched());
    t.click("Save anyway");
    assert!(t.app.allow_close && !t.app.unsaved());

    let mut t = Test::new("risky-open");
    let other = t.folder.dir.join("ffx_000");
    t.app.request_open(other.clone());
    t.click("Save and open");
    assert!(t.app.session.as_ref().unwrap().path != other && t.folder.untouched());
    t.click("Save anyway");
    assert!(t.app.session.as_ref().unwrap().path == other && !t.folder.untouched());
}

/// "Save all" asks too, and still does if its window is closed first.
#[test]
fn save_all_asks_too() {
    for window in [Beside::SphereGrid, Beside::Blitzball] {
        let mut t = Test::new(&format!("risky-{window:?}"));
        let open = |t: &mut Test, on| if window == Beside::SphereGrid { t.app.sphere.open = on } else { t.app.blitz.open = on };
        open(&mut t, true);
        t.click("Save all");
        assert!(t.has("Save anyway") && t.folder.untouched());
        open(&mut t, false);
        assert!(t.has("Save anyway"));
        open(&mut t, true);
        t.click("Save anyway");
        assert!(!t.app.unsaved() && !t.folder.untouched(), "{}", t.app.status);
    }
}

/// While the question is open, nothing else saves: not the buttons, and not Ctrl+S.
#[test]
fn the_question_turns_saving_off() {
    let mut t = Test::new("risky-lock");
    t.app.sphere.open = true;
    let saves = ["Save", "Save As…", "Export ⏷", "Save all"];
    for label in saves {
        assert!(t.has(label), "{label} is on at first");
    }
    t.click("Save");
    for label in saves {
        assert!(!t.has(label), "{label} is off");
    }
    let key = egui::Event::Key { key: egui::Key::S, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
    frame(&t.ctx, &mut t.app, vec![key]);
    assert!(matches!(t.app.save_check.asking, Some(Write::Save)), "the same question");
    t.app.request_open(t.folder.dir.join("ffx_000"));
    assert!(t.has("Discard and open") && !t.has("Save and open"));
    t.app.pending_open = None;
    assert!(t.folder.untouched());
    t.click("Cancel");
    for label in saves {
        assert!(t.has(label), "{label} is back");
    }
}

/// Gray warnings don't ask, and fixing the yellow one closes the question without saving.
#[test]
fn gray_warnings_never_ask() {
    let mut t = Test::new("risky-gray");
    t.request(Write::Save);
    assert!(t.has("Save anyway"));
    t.app.fix(crate::warnings::Fix::Combine);
    assert!(!t.has("Save anyway") && t.folder.untouched() && t.app.unsaved());
    let s = t.app.session.as_mut().unwrap();
    ffx_core::misc_flags::JECHT_SHOT_CHALLENGE.write(&mut s.opened.save, false).unwrap();
    assert!(warnings::list(&s.opened.save).iter().any(|w| w.soft));
    t.click("Save");
    assert!(!t.app.unsaved() && !t.folder.untouched(), "{}", t.app.status);
}

/// An attack power that could overflow in battle asks, one that is only odd doesn't.
#[test]
fn a_risky_attack_power_asks() {
    for (attack, asks) in [(18, false), (199, false), (200, true)] {
        let folder = Folder::new(&format!("risky-attack-{attack}"), &[("ffx_012", fixtures::LATER)]);
        let ctx = egui::Context::default();
        let mut app = App::empty();
        app.open(&folder.dir.join("ffx_012"));
        let s = app.session.as_mut().unwrap();
        ffx_core::equipment::set_attack_power(&mut s.opened.save, 0, attack).unwrap();
        s.dirty = true;
        app.request_write(&ctx, Write::Save);
        assert_eq!((app.save_check.asking.is_some(), folder.untouched()), (asks, asks), "{attack}");
    }
}
