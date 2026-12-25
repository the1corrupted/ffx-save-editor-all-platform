//! The windows beside the main one: Sphere Grid, Blitzball, Chapter Skip, About, Help and File details. Each has a
//! module that draws what is in it; here they are opened, given what they need, and closed.

use crate::save_check::{self, Beside, Write};
use crate::sphere_window::{self, Pending};
use crate::widgets::SaveAll;
use crate::{about, blitzball_window, chapter_window, characters, details_window, help, history, App};
use eframe::egui;
use ffx_core::changes::Changes;
use ffx_core::save::Save;
use ffx_core::sphere::Grid;
use ffx_core::translate::tr;

/// Draw one of these windows, each an OS window of its own. `min` is its smallest size.
/// Returns true when the user closes it.
fn window(ctx: &egui::Context, id: &str, title: &str, size: [f32; 2], min: Option<[f32; 2]>, mut add: impl FnMut(&mut egui::Ui)) -> bool {
    let mut builder = egui::ViewportBuilder::default().with_title(title).with_inner_size(size);
    if let Some(min) = min {
        builder = builder.with_min_inner_size(min);
    }
    ctx.show_viewport_immediate(egui::ViewportId::from_hash_of(id), builder, |ctx, _class| {
        history::shortcuts(ctx);
        egui::CentralPanel::default().show(ctx, &mut add);
        history::watch(ctx);
        ctx.input(|i| i.viewport().close_requested())
    })
}

/// The save as the user sees it, with the sphere grid's pending changes in it, and what is still
/// pending after that. Chapter skip works on this, so nodes just activated count towards the party's
/// level. If the changes can't be applied, both come back as they were.
fn with_pending(save: &Save, pending: &Pending) -> (Save, Pending) {
    let (mut new, mut left) = (save.clone(), pending.clone());
    match left.apply(&mut new) {
        Ok(_) => (new, left),
        Err(_) => (save.clone(), pending.clone()),
    }
}

impl App {
    /// Draw the windows that are open.
    pub fn extra_windows(&mut self, ctx: &egui::Context, changes: &Changes) {
        if self.sphere.open {
            self.sphere_grid_window(ctx);
        }
        if self.blitz.open {
            self.blitzball_window(ctx);
        }
        if self.chapter.open {
            self.chapter_window(ctx);
        }
        if self.show_about {
            // The Windows release is a single .exe, so the licence texts travel inside it.
            let about = &mut self.about;
            self.show_about = !window(ctx, "about", tr("About FFX Save Editor"), [680.0, 560.0], Some([400.0, 300.0]), |ui| about::show(ui, about));
        }
        if self.help.open {
            let help = &mut self.help;
            let close = window(ctx, "help", tr("FFX Save Editor Help"), [720.0, 480.0], Some([460.0, 300.0]), |ui| help::show(ui, help));
            help.open &= !close;
        }
        if self.details.open {
            self.details_window(ctx, changes);
        }
        if let Some(what) = self.details.wanted.take() {
            self.clone_value(what);
        }
        // However it was closed.
        if !self.details.open {
            self.details.unload();
        }
    }

    fn sphere_grid_window(&mut self, ctx: &egui::Context) {
        let unsaved = self.unsaved();
        let (risks, mut answer) = (self.risks_for(Beside::SphereGrid), None);
        if let Some(s) = self.session.as_mut() {
            let grid = Grid::of(&s.opened.save);
            let st = &mut self.sphere;
            st.save_all.unsaved = unsaved;
            let close = window(ctx, "sphere_grid", &tr!("Sphere Grid ({grid})", grid = grid.name()), [1300.0, 900.0], None, |ui| {
                s.dirty |= sphere_window::show(ui, st, &mut s.opened.save);
                answer = risks.as_ref().and_then(|r| save_check::question(ui.ctx(), r, false));
            });
            st.open &= !close;
        } else {
            self.sphere.open = false;
        }
        if let Some(risks) = risks {
            self.answer_risky(ctx, risks, answer);
        }
        self.save_if_asked(ctx, Beside::SphereGrid);
        if std::mem::take(&mut self.sphere.show_details) {
            if self.details.open {
                // It may be behind this window.
                ctx.send_viewport_cmd_to(egui::ViewportId::from_hash_of("details"), egui::ViewportCommand::Focus);
            }
            self.details.show_unsaved();
        }
    }

    fn blitzball_window(&mut self, ctx: &egui::Context) {
        let unsaved = self.unsaved();
        let (risks, mut answer) = (self.risks_for(Beside::Blitzball), None);
        if let Some(s) = self.session.as_mut() {
            let st = &mut self.blitz;
            st.save_all.unsaved = unsaved;
            let close = window(ctx, "blitzball", tr("Blitzball"), [1060.0, 760.0], Some([760.0, 420.0]), |ui| {
                s.dirty |= blitzball_window::show(ui, st, &mut s.opened.save, &s.saved);
                answer = risks.as_ref().and_then(|r| save_check::question(ui.ctx(), r, false));
            });
            st.open &= !close;
        } else {
            self.blitz.open = false;
        }
        if let Some(risks) = risks {
            self.answer_risky(ctx, risks, answer);
        }
        self.save_if_asked(ctx, Beside::Blitzball);
    }

    pub fn save_all(&mut self, window: Beside) -> &mut SaveAll {
        match window {
            Beside::SphereGrid => &mut self.sphere.save_all,
            Beside::Blitzball => &mut self.blitz.save_all,
        }
    }

    /// Save the file if the "Save all" button of a window was clicked. That window then says how it went.
    fn save_if_asked(&mut self, ctx: &egui::Context, window: Beside) {
        if std::mem::take(&mut self.save_all(window).requested) {
            self.request_write(ctx, Write::SaveAll(window));
        }
    }

    /// The chapter skip window, and the skip itself when the user asks for one.
    fn chapter_window(&mut self, ctx: &egui::Context) {
        let Some(s) = self.session.as_ref() else {
            self.chapter.open = false;
            return;
        };
        let (save, pending) = with_pending(&s.opened.save, &self.sphere.pending);
        let (st, save) = (&mut self.chapter, &save);
        let mut skip = None;
        let close = window(ctx, "chapter_skip", tr("Chapter Skip"), [860.0, 660.0], Some([560.0, 440.0]), |ui| {
            if let Some(s) = chapter_window::show(ui, st, save) {
                skip = Some((s.save, s.build, tr!("Moved to {place} (story {story})", place = s.chapter.place(), story = s.chapter.story())));
            }
        });
        if let (Some((moved, build, mut status)), Some(s)) = (skip, self.session.as_mut()) {
            self.sphere.pending = pending;
            let mut moved = moved;
            if let Some(Err(e)) = build.map(|b| {
                self.sphere.pending.build(&mut moved, &b)?;
                // The aeons grow with Yuna's new nodes.
                self.sphere.pending.fix_hp_mp(&mut moved)
            }) {
                status = tr!("{status}, but Auto-build failed: {why}", status, why = e);
            }
            s.opened.save = moved;
            s.dirty = true;
            self.status = status;
            self.edit_name = Some(tr("Chapter Skip").into());
        }
        if close {
            self.chapter.open = false;
        }
    }

    fn details_window(&mut self, ctx: &egui::Context, changes: &Changes) {
        let open = self.details.other().and_then(|_| self.snapshot()).map(|now| {
            let mut save = now.applied();
            characters::commit_name(&self.chars, &mut save);
            details_window::Open { save, counts: now.counts }
        });
        if let Some(s) = self.session.as_ref() {
            let st = &mut self.details;
            let close = window(ctx, "details", tr("File details"), [640.0, 620.0], Some([420.0, 240.0]), |ui| details_window::show(ui, st, s, changes, open.as_ref()));
            st.open &= !close;
        } else {
            self.details.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::write_tests::Folder;
    use ffx_core::session::Session;

    /// Chapter skip suggests changing the sphere grid first, so changes that aren't saved yet count.
    #[test]
    fn chapter_skip_counts_pending_grid_changes() {
        use ffx_core::{sphere, strength};
        let save = fixtures::save(fixtures::EARLY);
        let mut pending = sphere_window::Pending::default();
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
                    s.dirty |= sphere_window::show(ui, &mut app.sphere, &mut s.opened.save);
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
}
