//! Tests of `ffx-gui/src/details_window.rs`.

use super::*;
use crate::history::Move;
use crate::tests::app::{key, Test};
use crate::tests::fixtures::{early, KEYSPHERE_AFTER, KEYSPHERE_BEFORE};
use eframe::egui::{Key, Modifiers};
use ffx_core::{aeon, stat_caps};

impl State {
    /// Compare with a save that isn't in a file.
    pub fn set_other(&mut self, save: Save) {
        self.tab = Tab::Compare;
        self.compare.other = Some(Other { path: PathBuf::new(), save, suspect: None });
    }
}

/// Open the window at the comparison with `path`.
pub fn compare_with(st: &mut State, path: &Path) {
    *st = State { open: true, tab: Tab::Compare, ..Default::default() };
    st.compare.choose(path);
}

/// Choose another file to compare with, as in the file dialog.
pub fn choose(st: &mut State, path: &Path) {
    st.compare.choose(path);
}

pub fn result(st: &State) -> Option<&Comparison> {
    st.compare.made.as_ref()?.result.as_ref().ok()
}

/// Whether anything of the other save is in memory.
pub fn loaded(st: &State) -> bool {
    let c = &st.compare;
    c.other.is_some() || c.made.is_some() || c.error.is_some()
}

pub fn error(st: &State) -> Option<&str> {
    st.compare.error.as_deref()
}

/// The two saves around the use of a Key Sphere, with the later one open and compared with the earlier.
fn compared() -> Test {
    let mut t = Test::files(&[("ffx_002", KEYSPHERE_AFTER), ("ffx_001", KEYSPHERE_BEFORE), ("notes.txt", b"no save")]);
    compare(&mut t, "ffx_002", "ffx_001");
    t
}

fn compare(t: &mut Test, open: &str, other: &str) {
    t.open(open);
    compare_with(&mut t.app.details, &t.folder.path(other));
    t.shown();
}

/// Comparing with another save lists what differs from the earlier one to the later one, and changes neither.
#[test]
fn comparing_two_saves_writes_nothing() {
    let mut t = compared();
    let spent = |t: &Test| result(&t.app.details).expect("a comparison").text().contains("− Lv. 1 Key Sphere 2 → 1");
    let mut lengths = vec![];
    // The earlier save comes first whichever of them is open.
    for (open, other) in [("ffx_001", "ffx_002"), ("ffx_002", "ffx_001")] {
        compare(&mut t, open, other);
        let (save, unsaved) = (t.app.opened().clone(), t.app.unsaved());
        let found = result(&t.app.details).unwrap();
        assert!(spent(&t) && !found.text().contains("Cheer"), "abilities matched on opening aren't differences between the files");
        lengths.push(found.unmapped.len());
        t.click("Swap");
        assert!(!spent(&t), "the other direction");
        t.click("Swap");
        assert!(spent(&t));
        assert!(t.app.opened().bytes() == save.bytes() && t.app.unsaved() == unsaved);
    }
    assert!(lengths[0] > 0 && lengths[0] == lengths[1]);

    compare(&mut t, "ffx_002", "ffx_002");
    assert!(result(&t.app.details).unwrap().is_empty(), "a file and itself");
    compare(&mut t, "ffx_002", "notes.txt");
    assert!(error(&t.app.details).is_some() && result(&t.app.details).is_none());
    assert!(t.folder.untouched());
}

/// Closing Details drops the other save, whichever way it is closed. Its tabs keep it.
#[test]
fn closing_details_unloads_the_other_save() {
    let mut t = compared();
    t.click("File");
    assert!(loaded(&t.app.details), "another tab");
    t.click("Compare");
    assert!(t.has("Swap"), "still there");

    type Close = fn(&mut Test);
    let ways: [(&str, Close); 3] = [
        ("the window's own button", |t| {
            let mut input = egui::RawInput::default();
            input.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
            t.run(input);
        }),
        ("the Details button", |t| t.app.details.open = false),
        ("no save open any more", |t| t.app.session = None),
    ];
    for (way, close) in ways {
        compare(&mut t, "ffx_002", "ffx_001");
        assert!(loaded(&t.app.details));
        close(&mut t);
        t.frame(vec![]);
        assert!(!t.app.details.open && !loaded(&t.app.details), "{way}");
    }
    // Opened again, it starts empty.
    t.open("ffx_002");
    t.app.details.open = true;
    assert!(t.has(CHOOSE) && !t.has("Swap"));
}

/// The tab about the open file also lists its unsaved changes, and the bar at the bottom leads there from any tab.
#[test]
fn unsaved_changes_are_listed_under_the_file_details() {
    let mut t = Test::files(&[("ffx_002", KEYSPHERE_AFTER), ("ffx_001", KEYSPHERE_BEFORE)]);
    let has = |t: &mut Test, start: &str| t.texts().iter().any(|t| t.starts_with(start));
    t.app.details.open = true;
    assert!(has(&mut t, "Detection checks") && !has(&mut t, "Unsaved changes ("));
    compare_with(&mut t.app.details, &t.folder.path("ffx_001"));
    t.app.change(|s| misc::GIL_FIELD.write(s, 12345));
    assert!(!has(&mut t, "Unsaved changes ("));
    t.app.details.show_unsaved();
    assert!(has(&mut t, "Unsaved changes (1)"));
}

/// Clone puts one value of the other save into the open one: a step to undo, dropped by Revert, and in no file.
#[test]
fn cloning_a_value_is_an_unsaved_edit() {
    let mut t = Test::new();
    compare(&mut t, "ffx_012", "ffx_000");
    let now = |t: &Test| t.app.now().applied().bytes().to_vec();
    let (start, unsaved) = (now(&t), t.app.unsaved());
    let sources: Vec<_> = result(&t.app.details).unwrap().changes.groups().iter().flat_map(|(_, lines)| lines.iter().filter_map(|l| l.source)).collect();
    let mut steps = 0;
    // A few of each kind, abilities on the grid among them.
    for what in sources.into_iter().step_by(9) {
        let before = t.app.now().applied();
        let mut wanted = before.clone();
        let can = copying::copy(what, &early(), &mut wanted, &mut t.app.chars.mode_counts.clone());
        if can.is_ok() {
            aeon::follow_yuna(&before, &mut wanted).unwrap();
        }
        // More battles make the aeons stronger, and their current HP and MP go along.
        let [old, new] = [&before, &wanted].map(stat_caps::Vitals::read);
        stat_caps::follow_maximum(&mut wanted, &old, &old, &new).unwrap();
        t.app.details.wanted = Some(what);
        t.frame(vec![]);
        if let Err(why) = can {
            assert!(now(&t) == before.bytes() && t.app.status.contains(&why), "{what:?}");
            continue;
        }
        assert!(now(&t) == wanted.bytes(), "{what:?}");
        if wanted.bytes() == before.bytes() {
            continue;
        }
        steps += 1;
        assert!(t.app.unsaved());
        t.app.go(Move::Undo);
        assert!(now(&t) == before.bytes(), "{what:?}: one step");
        t.app.go(Move::Redo);
        assert!(now(&t) == wanted.bytes(), "{what:?}: again");
    }
    assert!(steps > 20, "{steps}");
    t.app.revert();
    assert!(now(&t) == start && t.app.unsaved() == unsaved);
    assert!(t.folder.untouched());
}

/// The Clone button turns into a check mark, by mouse and by keyboard, until the clone is undone.
#[test]
fn the_clone_button_works_by_mouse_and_keyboard() {
    for keyboard in [false, true] {
        let mut t = compared();
        let shown = t.shown();
        let buttons: Vec<_> = shown.iter().filter(|t| t.label == CLONE).collect();
        assert!(!buttons.is_empty());
        if keyboard {
            let has_focus = |t: &Test| t.ctx.memory(|m| m.focused()).is_some_and(|f| buttons.iter().any(|b| b.id.0 == f.value()));
            let mut left = shown.len();
            while !has_focus(&t) {
                left = left.checked_sub(1).expect("Tab reaches the button");
                t.frame(key(Modifiers::NONE, Key::Tab).into());
            }
            t.frame(key(Modifiers::NONE, Key::Enter).into());
        } else {
            t.tap(buttons[0].rect.center());
        }
        let left = |t: &mut Test| t.shown().iter().filter(|t| t.label == CLONE).count();
        assert_eq!(left(&mut t), buttons.len() - 1, "a check mark in its place");
        assert!(t.app.history.next(Move::Undo).is_some());
        t.app.go(Move::Undo);
        assert_eq!(left(&mut t), buttons.len());
        assert!(t.folder.untouched());
    }
}
