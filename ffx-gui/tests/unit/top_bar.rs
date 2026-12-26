//! Tests of `ffx-gui/src/top_bar.rs`.

use super::*;
use crate::tests::app::{bounds, Test};
use eframe::egui::vec2;

/// "CRC mismatch" is for a file that was already bad when opened, never for an edit.
#[test]
fn edits_show_as_unsaved_not_as_a_crc_mismatch() {
    assert!(App::empty().save_state().is_none());
    let mut t = Test::new();
    let state = |t: &Test| t.app.save_state().unwrap().0;
    assert_eq!(state(&t), "CRC ok");
    // A pending sphere grid change, an edit in the save itself, and a language picked for the next save.
    let edits: [fn(&mut App); 3] = [
        |a| a.sphere.pending.toggle(&a.session.as_ref().unwrap().opened.save, 6, 1),
        |a| a.change(|s| ffx_core::edit::set_affection(s, 1, 77)),
        |a| a.session.as_mut().unwrap().language = Some(Language::German),
    ];
    for edit in edits {
        edit(&mut t.app);
        assert_eq!(state(&t), "Unsaved");
        t.app.save();
        assert_eq!(state(&t), "CRC ok");
    }
    // A file that is damaged on disk says so, until it is edited.
    let path = t.folder.path("ffx_012");
    let mut raw = std::fs::read(&path).unwrap();
    raw[9000] ^= 1;
    std::fs::write(&path, raw).unwrap();
    t.app.show_session(Session::open(&path, Some(Platform::Steam)).unwrap());
    assert_eq!(state(&t), "CRC mismatch");
    t.app.session.as_mut().unwrap().dirty = true;
    assert_eq!(state(&t), "Unsaved");
}

/// A click just beside a button doesn't reach the next one, and Revert is well away from everything else, also in
/// the smallest window.
#[test]
fn the_top_bar_leaves_room_between_its_buttons() {
    let mut t = Test::new();
    // For both Undo and Redo to be on.
    for gil in [1, 2] {
        t.app.change(|s| misc::GIL_FIELD.write(s, gil));
        t.frame(vec![]);
    }
    t.undo();
    for width in [900.0, 1180.0] {
        let nodes = t.nodes(vec2(width, 600.0));
        let x = |label: &str| nodes.iter().find(|n| n.label() == Some(label)).and_then(bounds).map(|b| (b.min.x, b.max.x)).unwrap_or_else(|| panic!("no {label}"));
        let names = ["Open…", "New ⏷", "Save", "Save As…", "Export ⏷", "Undo", "Redo", "Revert", "Help", "About"].map(|l| (l, x(l)));
        for w in names.windows(2) {
            let ((a, (_, end)), (b, (start, _))) = (w[0], w[1]);
            let least = if a == "Revert" || b == "Revert" { 3.0 * widgets::BAR_GAP } else { widgets::BAR_GAP };
            assert!(start - end >= least - 0.5, "{width}: only {} between {a} and {b}", start - end);
        }
        let undo = names[5].1;
        assert!(undo.1 - undo.0 >= 36.0);
        assert!(names[9].1 .1 <= width);
    }
}

/// The play time in the file's row follows unsaved edits, and stays in the row and clear of the rest of it, also in
/// the smallest window and with the longest text.
#[test]
fn the_play_time_follows_edits_and_undo() {
    let mut t = Test::new();
    let shown = |t: &mut Test, width: f32| {
        let texts: Vec<_> = t.nodes(vec2(width, 600.0)).iter().filter_map(|n| Some((n.value().or(n.label())?.to_string(), bounds(n)?))).collect();
        let find = |start: &str| texts.iter().find(|(l, _)| l.starts_with(start)).unwrap_or_else(|| panic!("no {start}")).clone();
        let ((time, at), (_, details), (_, language)) = (find("Play time: "), find("Details"), find("Detected language: "));
        assert!(at.min.x > details.max.x && at.min.y < details.max.y && at.max.y > details.min.y, "{width}: beside Details");
        assert!(at.max.x <= width && (language.min.x > at.max.x || language.min.y >= at.max.y), "{width}: clear of the language");
        time
    };
    let secs = t.app.opened().uint(misc::PLAY_TIME_FIELD.offset, 4).unwrap();
    let old = shown(&mut t, 1180.0);
    assert_eq!(old, format!("Play time: {}", misc_tab::clock(secs)));
    for (value, text) in [(3_661, "Play time: 1:01:01"), (u32::MAX, "Play time: 1193046:28:15")] {
        t.app.change(|s| misc::PLAY_TIME_FIELD.write(s, value));
        t.frame(vec![]);
        for width in [900.0, 1180.0] {
            assert_eq!(shown(&mut t, width), text);
        }
        t.undo();
        assert_eq!(shown(&mut t, 1180.0), old);
        t.redo();
        assert_eq!(shown(&mut t, 1180.0), text);
        t.undo();
    }
}
