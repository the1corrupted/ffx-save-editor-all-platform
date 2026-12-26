//! Tests of `ffx-gui/src/top_bar.rs`.

use super::*;
use crate::tests::fixtures;
use crate::tests::write::Folder;

/// "CRC mismatch" is for a file that was already bad when opened, never for an edit.
#[test]
fn edits_show_as_unsaved_not_as_a_crc_mismatch() {
    let folder = Folder::new("save-state", &[("ffx_012", fixtures::LATER)]);
    let path = folder.dir.join("ffx_012");
    let state = |a: &App| a.save_state().unwrap().0;
    let mut app = App::empty();
    assert!(app.save_state().is_none());
    app.open(&path);
    assert_eq!(state(&app), "CRC ok");
    // A pending sphere grid change.
    app.sphere.pending.toggle(&app.session.as_ref().unwrap().opened.save, 6, 1);
    assert_eq!(state(&app), "Unsaved");
    app.save();
    assert_eq!(state(&app), "CRC ok");
    // An edit in the save itself.
    let s = app.session.as_mut().unwrap();
    ffx_core::edit::set_affection(&mut s.opened.save, 1, 77).unwrap();
    s.dirty = true;
    assert_eq!(state(&app), "Unsaved");
    app.save();
    assert_eq!(state(&app), "CRC ok");
    // A language picked for the next save.
    app.session.as_mut().unwrap().language = Some(Language::German);
    assert_eq!(state(&app), "Unsaved");
    // A file that is damaged on disk says so, until it is edited.
    let mut raw = std::fs::read(&path).unwrap();
    raw[9000] ^= 1;
    std::fs::write(&path, raw).unwrap();
    app.show_session(Session::open(&path, Some(Platform::Steam)).unwrap());
    assert_eq!(state(&app), "CRC mismatch");
    app.session.as_mut().unwrap().dirty = true;
    assert_eq!(state(&app), "Unsaved");
}
