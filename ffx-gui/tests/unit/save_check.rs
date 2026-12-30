//! Tests of `ffx-gui/src/save_check.rs`.

use super::*;
use crate::questions::CloseChoice;
use crate::tests::app::{key, Test};
use eframe::egui::{Key, Modifiers};
use ffx_core::{edit, misc::GIL_FIELD};

/// A save with one yellow warning, from an edit that isn't saved, and a pending sphere grid change.
fn risky() -> Test {
    let mut t = Test::new();
    assert!(t.app.risks().is_empty(), "the save itself has nothing yellow");
    t.app.sphere.pending.toggle(&t.app.session.as_ref().unwrap().opened.save, 6, 1);
    t.app.change(double_item);
    assert_eq!(t.app.risks().len(), 1);
    t
}

/// Put an item that is on one line on a second one too.
fn double_item(save: &mut ffx_core::save::Save) -> Result<u8, String> {
    let slots = edit::inventory(save)?;
    let lines = |i: usize| slots.iter().filter(|s| (s.index, s.kind) == (slots[i].index, slots[i].kind)).count();
    let have = (0..slots.len()).find(|&i| !slots[i].is_empty() && lines(i) == 1).unwrap();
    let free = slots.iter().position(|s| s.is_empty()).unwrap();
    save.set(edit::ITEM_CODES_OFFSET + 2 * free, &[slots[have].index, slots[have].kind])?;
    edit::set_slot_quantity(save, free, 1)
}

/// Cancel leaves the file and the edits alone, whatever was going to write them.
#[test]
fn cancel_writes_nothing_and_keeps_the_edits() {
    let mut t = risky();
    let before = t.app.snapshot().unwrap();
    let next = ToOpen::File(t.folder.path("ffx_000"));
    for what in [Write::Save, Write::SaveAs, Write::Export(Platform::Switch), Write::Quit, Write::Open(next)] {
        let label = if matches!(what, Write::Export(_)) { "Export anyway" } else { "Save anyway" };
        t.app.request_write(&t.ctx, what);
        assert!(t.has(label));
        t.click("Cancel");
        assert!(!t.has(label) && t.app.save_check.asking.is_none());
        let now = t.app.snapshot().unwrap();
        assert!(now.save.bytes() == before.save.bytes() && now.pending == before.pending);
        assert!(t.folder.untouched() && t.app.unsaved() && !t.app.allow_close);
    }
}

/// The Save button asks, and "Save anyway" writes. After that only another warning asks again.
#[test]
fn save_anyway_asks_once() {
    let mut t = risky();
    t.click("Save");
    assert!(t.folder.untouched());
    t.click("Save anyway");
    assert!(!t.app.unsaved() && !t.folder.untouched(), "{}", t.app.status);
    t.app.change(|s| GIL_FIELD.write(s, 4321));
    t.click("Save");
    assert!(!t.app.unsaved() && !t.has("Save anyway"), "the user has agreed to this one");
    t.app.change(double_item);
    t.click("Save");
    assert!(t.app.unsaved() && t.has("Save anyway"), "another one asks");
    t.click("Cancel");
    // Opening it again starts over.
    t.open("ffx_012");
    t.app.warn_duplicates = false;
    t.app.change(|s| GIL_FIELD.write(s, 1234));
    t.click("Save");
    assert!(t.app.unsaved() && t.has("Save anyway"));
}

/// "Save and quit" and "Save and open" go on after "Save anyway".
#[test]
fn quitting_and_opening_go_on_after_the_answer() {
    let mut t = risky();
    t.app.close_choice(&t.ctx, CloseChoice::Save);
    assert!(!t.app.allow_close && t.folder.untouched());
    t.click("Save anyway");
    assert!(t.app.allow_close && !t.app.unsaved());

    let mut t = risky();
    let other = t.folder.path("ffx_000");
    t.app.request_open(other.clone());
    t.click("Save and open");
    assert!(t.app.session.as_ref().unwrap().path != other && t.folder.untouched());
    t.click("Save anyway");
    assert!(t.app.session.as_ref().unwrap().path == other && !t.folder.untouched());
}

/// With a yellow warning in a save whose file something else changed, both questions come, one after the other, and
/// quitting or opening goes on after them.
#[test]
fn a_changed_file_asks_after_the_warnings() {
    const CHANGED: &str = "The file on disk has changed since you opened or saved it.";
    let changed = |t: &mut Test| t.texts().iter().any(|l| l == CHANGED);
    for quit in [true, false] {
        let mut t = risky();
        let (path, other) = (t.folder.path("ffx_012"), t.folder.path("ffx_000"));
        std::fs::write(&path, b"junk").unwrap();
        if quit {
            t.app.close_choice(&t.ctx, CloseChoice::Save);
        } else {
            t.app.request_open(other.clone());
            t.click("Save and open");
        }
        assert!(!changed(&mut t));
        t.click("Save anyway");
        assert!(changed(&mut t) && !t.app.allow_close);
        assert_eq!(std::fs::read(&path).unwrap(), b"junk");
        t.click("Save anyway");
        assert!(!changed(&mut t) && std::fs::read(&path).unwrap() != b"junk");
        assert!(if quit { t.app.allow_close } else { t.app.session.as_ref().unwrap().path == other });
    }
}

/// "Save all" asks too, and still does if its window is closed first.
#[test]
fn save_all_asks_too() {
    for window in [Beside::SphereGrid, Beside::Blitzball, Beside::MonsterArena] {
        let mut t = risky();
        let open = |t: &mut Test, on| match window {
            Beside::SphereGrid => t.app.sphere.open = on,
            Beside::Blitzball => t.app.blitz.open = on,
            Beside::MonsterArena => t.app.arena.open = on,
        };
        open(&mut t, true);
        t.click("Save all");
        assert!(t.has("Save anyway") && t.folder.untouched());
        open(&mut t, false);
        assert!(t.has("Save anyway"));
        open(&mut t, true);
        t.frame(vec![]);
        t.raise("save_check");
        t.click("Save anyway");
        assert!(!t.app.unsaved() && !t.folder.untouched(), "{}", t.app.status);
    }
}

/// While the question is open, nothing else saves: not the buttons, and not Ctrl+S.
#[test]
fn the_question_turns_saving_off() {
    let mut t = risky();
    t.app.sphere.open = true;
    let saves = ["Save", "Save As…", "Export ⏷", "Save all"];
    for label in saves {
        assert!(t.has(label), "{label} is on at first");
    }
    t.app.request_write(&t.ctx, Write::Save);
    for label in saves {
        assert!(!t.has(label), "{label} is off");
    }
    t.frame(key(Modifiers::COMMAND, Key::S).into());
    assert!(matches!(t.app.save_check.asking, Some(Write::Save)), "the same question");
    t.app.request_open(t.folder.path("ffx_000"));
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
    let mut t = risky();
    t.app.request_write(&t.ctx, Write::Save);
    assert!(t.has("Save anyway"));
    t.app.fix(crate::warnings::Fix::Combine);
    assert!(!t.has("Save anyway") && t.folder.untouched() && t.app.unsaved());
    t.app.change(|s| ffx_core::misc_flags::JECHT_SHOT_CHALLENGE.write(s, false));
    assert!(warnings::list(t.app.opened()).iter().any(|w| w.soft));
    t.click("Save");
    assert!(!t.app.unsaved() && !t.folder.untouched(), "{}", t.app.status);
}
