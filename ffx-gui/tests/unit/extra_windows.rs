//! Tests of `ffx-gui/src/extra_windows.rs`.

use super::*;
use crate::tests::fixtures;
use crate::tests::write::Folder;
use ffx_core::session::Session;

/// Chapter skip suggests changing the sphere grid first, so changes that aren't saved yet count.
#[test]
fn chapter_skip_counts_pending_grid_changes() {
    use ffx_core::{sphere, strength};
    let save = fixtures::save(fixtures::EARLY);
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
    let folder = Folder::new("grid-pending", &[("ffx_012", fixtures::LATER)]);
    let path = folder.dir.join("ffx_012");
    let mut app = App::empty();
    app.open(&path);

    let ctx = egui::Context::default();
    let draw = |app: &mut App| {
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let s = app.session.as_mut().unwrap();
                s.edit(|save, _| sphere_window::show(ui, &mut app.sphere, save));
            });
        });
    };
    let (node, yuna) = (6, 1);
    // Something pending before the window is first opened, as from the Characters tab, stays.
    app.sphere.pending.toggle(&app.session.as_ref().unwrap().opened.save, node, yuna);
    app.sphere.open = true;
    draw(&mut app);
    assert_eq!(app.sphere.pending.len(), 1);
    app.sphere.pending = Default::default();
    let save = &app.session.as_ref().unwrap().opened.save;
    let was = ffx_core::sphere::activated(save, node, yuna).unwrap();
    app.sphere.pending.toggle(save, node, yuna);

    app.sphere.open = false;
    app.sphere.open = true;
    draw(&mut app);
    assert_eq!(app.sphere.pending.len(), 1, "reopening the window picks up where it was left");
    assert!(app.unsaved(), "quitting would ask first");
    assert_eq!(app.changes().text(), "1 sphere grid");

    app.sphere.show_details = true;
    let _ = ctx.run(Default::default(), |ctx| app.sphere_grid_window(ctx));
    assert!(app.details.open && !app.sphere.show_details);

    app.sphere.open = false;
    app.save();
    assert!(!app.unsaved(), "{}", app.status);
    assert!(app.changes().is_empty());
    let disk = Session::open(&path, None).unwrap();
    assert_eq!(ffx_core::sphere::activated(&disk.opened.save, node, yuna).unwrap(), !was);
}
