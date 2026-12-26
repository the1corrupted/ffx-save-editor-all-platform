//! Tests of `ffx-gui/src/extra_windows.rs`.

use super::*;
use crate::tests::app::Test;
use crate::tests::fixtures::early;
use ffx_core::session::Session;

/// Chapter skip suggests changing the sphere grid first, so changes that aren't saved yet count.
#[test]
fn chapter_skip_counts_pending_grid_changes() {
    use ffx_core::{sphere, strength};
    let save = early();
    let mut pending = Pending::default();
    let stat = |n: &usize| sphere::node_type(&save, *n).is_ok_and(sphere::is_stat) && !sphere::activated(&save, *n, 0).unwrap();
    for n in (0..sphere::NODE_SLOTS).filter(stat).take(20) {
        pending.toggle(&save, n, 0);
    }
    let before = strength::party(&save)[0].level();
    let (new, left) = with_pending(&save, &pending);
    assert_eq!(strength::party(&new)[0].spent, 20);
    assert!(strength::party(&new)[0].level() > before);
    assert!(left.is_empty() && pending.len() == 20, "applied to the copy only");
}

/// Staged grid changes outlive the grid window: closing it keeps them, the main window's Save
/// writes them.
#[test]
fn grid_changes_survive_closing_the_window_and_are_saved() {
    let mut t = Test::new();
    let (node, yuna) = (6, 1);
    let was = ffx_core::sphere::activated(t.app.opened(), node, yuna).unwrap();
    // Before the window is first opened, as from the Characters tab.
    t.app.sphere.pending.toggle(&t.app.session.as_ref().unwrap().opened.save, node, yuna);
    for open in [true, false, true] {
        t.app.sphere.open = open;
        t.shown();
        assert_eq!(t.app.sphere.pending.len(), 1, "open: {open}");
    }
    assert!(t.app.unsaved(), "quitting would ask first");
    assert_eq!(t.app.changes().text(), "1 sphere grid");

    t.app.sphere.show_details = true;
    t.frame(vec![]);
    assert!(t.app.details.open && !t.app.sphere.show_details);

    t.app.sphere.open = false;
    t.app.save();
    assert!(!t.app.unsaved(), "{}", t.app.status);
    assert!(t.app.changes().is_empty());
    let disk = Session::open(&t.folder.path("ffx_012"), None).unwrap();
    assert_eq!(ffx_core::sphere::activated(&disk.opened.save, node, yuna).unwrap(), !was);
}
