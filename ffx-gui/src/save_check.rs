//! The question before a save with yellow warnings is written: save anyway? Everything in the app that writes the open
//! save goes through `App::request_write`. Nothing changes, in the save or on disk, before the answer is yes.

use crate::extra_windows::{BLITZBALL, SPHERE_GRID};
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
fn question(ctx: &egui::Context, alert: &mut Alert, about: ViewportId, export: bool) -> Option<bool> {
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
                message(ui);
                ui.horizontal(|ui| answer = buttons(ui, export, false));
            });
            return;
        }
        let below = egui::TopBottomPanel::bottom("answers").show_separator_line(false).frame(Frame::new().fill(ctx.style().visuals.extreme_bg_color).inner_margin(12)).show(ctx, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| answer = buttons(ui, export, alert.height.is_none()));
        });
        let above = egui::CentralPanel::default().frame(Frame::new().fill(ctx.style().visuals.window_fill).inner_margin(16)).show(ctx, |ui| message(ui).rect.height() + 32.0);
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

/// The warning triangle with the text beside it. What is wrong is in the ⚠ list.
fn message(ui: &mut Ui) -> egui::Response {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        let r = ui.allocate_exact_size(egui::vec2(40.0, 36.0), egui::Sense::hover()).0;
        let points = vec![r.center_top(), r.right_bottom(), r.left_bottom()];
        ui.painter().add(egui::Shape::convex_polygon(points, WARN, egui::Stroke::new(2.0_f32, WARN)));
        let mark = ui.visuals().extreme_bg_color;
        ui.painter().vline(r.center().x, r.top() + 12.0..=r.top() + 24.0, egui::Stroke::new(3.5_f32, mark));
        ui.painter().circle_filled(egui::pos2(r.center().x, r.top() + 30.0), 2.0, mark);
        ui.vertical(|ui| {
            ui.label(RichText::new(tr("Unverified or potentially dangerous values have been set.")).color(egui::Color32::WHITE));
            ui.label(tr("Check the ⚠ for details."));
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

    /// Write the open save, but ask first if it has a yellow warning the user hasn't agreed to yet.
    pub fn request_write(&mut self, ctx: &egui::Context, what: Write) {
        // Quitting comes from the system's own dialog, which can't gray out a button, so the question is about that then.
        if self.save_locked() && !matches!(what, Write::Quit) {
            return;
        }
        if self.risks().iter().all(|w| self.save_check.accepted.contains(&w.text)) {
            self.save_check.asking = None;
            self.write_now(ctx, what);
        } else {
            self.save_check.asking = Some(what);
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
            _ => ViewportId::ROOT,
        };
        let export = matches!(what, Write::Export(_));
        let risks = self.risks();
        let answer = question(ctx, &mut self.save_check.alert, about, export);
        self.answer_risky(ctx, risks, answer);
    }

    /// Act on the answer to `question`, if there is one yet.
    fn answer_risky(&mut self, ctx: &egui::Context, risks: Vec<Warning>, answer: Option<bool>) {
        // Fixed while the question was open. The user can save again when they are done.
        if risks.is_empty() || answer == Some(false) {
            self.save_check.asking = None;
            return;
        }
        if answer == Some(true) {
            self.save_check.accepted = risks.into_iter().map(|w| w.text).collect();
            if let Some(what) = self.save_check.asking.take() {
                self.write_now(ctx, what);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::questions::CloseChoice;
    use crate::write_tests::{frame, tap, Folder, Target};
    use crate::fixtures;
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
}
