//! The questions before a save is written: save anyway, with yellow warnings in it, or over a file that something else
//! changed? Everything in the app that writes the open
//! save goes through `App::request_write`. Nothing changes, in the save or on disk, before the answer is yes.

use crate::extra_windows::{BLITZBALL, MONSTER_ARENA, SPHERE_GRID};
use crate::warnings::{self, Warning};
use crate::widgets::{self, WARN};
use crate::{App, ToOpen};
use eframe::egui::{self, Frame, RichText, Ui, ViewportBuilder, ViewportClass, ViewportId};
use ffx_core::platform::Platform;
use ffx_core::translate::tr;

/// A window beside the main one that has a "Save all" button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Beside {
    SphereGrid,
    Blitzball,
    MonsterArena,
}

/// What the user asked for that writes the open save.
#[derive(Clone)]
pub enum Write {
    Save,
    /// "Save all" in this window, which also shows how it went.
    SaveAll(Beside),
    SaveAs,
    Export(Platform),
    /// Save, then close the app.
    Quit,
    /// Save, then open this instead.
    Open(ToOpen),
}

#[derive(Default)]
pub struct State {
    /// Waiting for an answer.
    pub asking: Option<Write>,
    /// The question is about the file, which something else changed, and not about yellow warnings.
    pub changed: bool,
    /// The warnings the user has agreed to since this save was opened. Only others ask again.
    accepted: Vec<String>,
    alert: Alert,
}

/// Where the question's window is.
#[derive(Default)]
struct Alert {
    at: Option<egui::Pos2>,
    /// As high as its text, once that has been drawn.
    height: Option<f32>,
}

/// Width of the question's window, and its height before the text has been measured.
const WIDTH: f32 = 470.0;
const HEIGHT: f32 = 130.0;

/// Ask in a small window that looks like the system's alerts and stays on top of the others, in the middle of the window
/// it is about. That window still works, so the user can look at the ⚠ list or use a Fix first.
/// Returns the answer once there is one.
fn question(ctx: &egui::Context, alert: &mut Alert, about: ViewportId, export: bool, changed: bool) -> Option<bool> {
    let title = if export { tr("Check before exporting") } else { tr("Check before saving") };
    let size = egui::vec2(WIDTH, alert.height.unwrap_or(HEIGHT));
    let mut builder = ViewportBuilder::default()
        .with_title(title)
        .with_inner_size(size)
        .with_resizable(false)
        .with_minimize_button(false)
        .with_maximize_button(false)
        .with_window_type(egui::X11WindowType::Dialog)
        .with_always_on_top();
    // Wayland doesn't tell where a window is, and places new ones itself.
    if alert.at.is_none() {
        alert.at = ctx.input_for(about, |i| i.viewport().outer_rect).map(|r| r.center() - size / 2.0);
    }
    if let Some(at) = alert.at {
        builder = builder.with_position(at);
    }
    let mut answer = None;
    ctx.show_viewport_immediate(ViewportId::from_hash_of("save_check"), builder, |ctx, class| {
        // Without windows of its own, as in the tests, egui wants it drawn into the main one.
        if class == ViewportClass::Embedded {
            widgets::dialog(ctx, title, |ui| {
                message(ui, changed);
                ui.horizontal(|ui| answer = buttons(ui, export, false));
            });
            return;
        }
        let below = egui::TopBottomPanel::bottom("answers").show_separator_line(false).frame(Frame::new().fill(ctx.style().visuals.extreme_bg_color).inner_margin(12)).show(ctx, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| answer = buttons(ui, export, alert.height.is_none()));
        });
        let above = egui::CentralPanel::default().frame(Frame::new().fill(ctx.style().visuals.window_fill).inner_margin(16)).show(ctx, |ui| message(ui, changed).rect.height() + 32.0);
        let height = (below.response.rect.height() + above.inner).ceil();
        if alert.height != Some(height) {
            alert.height = Some(height);
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) {
            answer = Some(false);
        }
    });
    answer
}

/// The warning triangle with the text beside it. What is wrong with the values is in the ⚠ list.
fn message(ui: &mut Ui, changed: bool) -> egui::Response {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        let r = ui.allocate_exact_size(egui::vec2(40.0, 36.0), egui::Sense::hover()).0;
        let points = vec![r.center_top(), r.right_bottom(), r.left_bottom()];
        ui.painter().add(egui::Shape::convex_polygon(points, WARN, egui::Stroke::new(2.0_f32, WARN)));
        let mark = ui.visuals().extreme_bg_color;
        ui.painter().vline(r.center().x, r.top() + 12.0..=r.top() + 24.0, egui::Stroke::new(3.5_f32, mark));
        ui.painter().circle_filled(egui::pos2(r.center().x, r.top() + 30.0), 2.0, mark);
        ui.vertical(|ui| {
            let (title, text) = if changed {
                (tr("The file on disk has changed since you opened or saved it."), tr("The game or another program wrote it. If you save anyway, that version is lost: the .bak file doesn't have it. To keep both, cancel and use Save As."))
            } else {
                (tr("Unverified or potentially dangerous values have been set."), tr("Check the ⚠ for details."))
            };
            ui.label(RichText::new(title).color(egui::Color32::WHITE));
            ui.label(text);
        });
    })
    .response
}

/// Cancel comes first, and with `focus` it is what Enter presses.
fn buttons(ui: &mut Ui, export: bool, focus: bool) -> Option<bool> {
    let cancel = ui.button(tr("Cancel"));
    if focus {
        cancel.request_focus();
    }
    let go_on = ui.button(if export { tr("Export anyway") } else { tr("Save anyway") });
    if cancel.clicked() { Some(false) } else { go_on.clicked().then_some(true) }
}

impl App {
    /// The yellow warnings, with the pending sphere grid changes counted in.
    fn risks(&self) -> Vec<Warning> {
        let Some(s) = self.session.as_ref() else { return vec![] };
        let mut list = warnings::list(&self.sphere.pending.shown(&s.opened.save));
        list.retain(|w| !w.soft);
        list
    }

    /// The question is open, so every other way to save is off until it is answered.
    pub fn save_locked(&self) -> bool {
        self.save_check.asking.is_some()
    }

    /// Ask before `what` writes over a file that something else changed.
    pub fn ask_changed(&mut self, what: Write) {
        self.save_check.asking = Some(what);
        self.save_check.changed = true;
        self.save_check.alert = Alert::default();
    }

    /// Write the open save, but ask first if it has a yellow warning the user hasn't agreed to yet, and then if
    /// something else changed the file.
    pub fn request_write(&mut self, ctx: &egui::Context, what: Write) {
        // Quitting comes from the system's own dialog, which can't gray out a button, so the question is about that then.
        if self.save_locked() && !matches!(what, Write::Quit) {
            return;
        }
        if self.risks().iter().all(|w| self.save_check.accepted.contains(&w.text)) {
            self.save_check.asking = None;
            // These two write another file.
            let elsewhere = matches!(what, Write::SaveAs | Write::Export(_));
            if !elsewhere && self.session.as_ref().is_some_and(|s| s.changed_on_disk()) {
                self.ask_changed(what);
                ctx.request_repaint();
            } else {
                self.write_now(ctx, what);
            }
        } else {
            self.save_check.asking = Some(what);
            self.save_check.changed = false;
            self.save_check.alert = Alert::default();
            ctx.request_repaint();
        }
    }

    fn write_now(&mut self, ctx: &egui::Context, what: Write) {
        match what {
            Write::Save => self.save(),
            Write::SaveAll(window) => {
                self.save();
                let (unsaved, status) = (self.unsaved(), self.status.clone());
                self.save_all(window).report(unsaved, &status);
            }
            Write::SaveAs => self.save_as(),
            Write::Export(platform) => self.export(platform),
            Write::Quit => {
                self.save();
                // Quit only if the save went through; otherwise stay, with the error in the status bar.
                if !self.unsaved() {
                    self.close(ctx);
                }
            }
            Write::Open(next) => {
                self.save();
                if !self.unsaved() {
                    self.go_on(next);
                }
            }
        }
    }

    /// Draw the question while there is one. It comes up over the window that asked to save.
    pub fn ask_risky(&mut self, ctx: &egui::Context) {
        let Some(what) = &self.save_check.asking else { return };
        let about = match what {
            Write::SaveAll(Beside::SphereGrid) if self.sphere.open => ViewportId::from_hash_of(SPHERE_GRID),
            Write::SaveAll(Beside::Blitzball) if self.blitz.open => ViewportId::from_hash_of(BLITZBALL),
            Write::SaveAll(Beside::MonsterArena) if self.arena.open => ViewportId::from_hash_of(MONSTER_ARENA),
            _ => ViewportId::ROOT,
        };
        let export = matches!(what, Write::Export(_));
        let changed = self.save_check.changed;
        let answer = question(ctx, &mut self.save_check.alert, about, export, changed);
        if changed {
            self.answer_changed(ctx, answer);
        } else {
            self.answer_risky(ctx, self.risks(), answer);
        }
    }

    /// Act on the answer about a changed file, if there is one yet.
    fn answer_changed(&mut self, ctx: &egui::Context, answer: Option<bool>) {
        let Some(go_on) = answer else { return };
        if let Some(what) = self.save_check.asking.take().filter(|_| go_on) {
            self.write_now(ctx, what);
        }
    }

    /// Act on the answer about yellow warnings, if there is one yet.
    fn answer_risky(&mut self, ctx: &egui::Context, risks: Vec<Warning>, answer: Option<bool>) {
        // Fixed while the question was open. The user can save again when they are done.
        if risks.is_empty() || answer == Some(false) {
            self.save_check.asking = None;
            return;
        }
        if answer == Some(true) {
            self.save_check.accepted = risks.into_iter().map(|w| w.text).collect();
            if let Some(what) = self.save_check.asking.take() {
                self.request_write(ctx, what);
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/save_check.rs"]
mod tests;
