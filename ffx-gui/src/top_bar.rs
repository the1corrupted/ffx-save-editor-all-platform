//! The top of the main window: a row for the app and its files, one for the open save, and one for the tabs and the
//! windows beside them.

use crate::first_screen::GENERATE_TIP;
use crate::history::{self, Move};
use crate::save_check::Write;
use crate::widgets::{self, ACCENT, MUTED, OK, WARN};
use crate::{characters, help, misc_tab, warnings, App, Tab};
use eframe::egui::{self, Color32, RichText};
use ffx_core::language::{self, Language};
use ffx_core::misc;
use ffx_core::platform::Platform;
use ffx_core::save::Save;
use ffx_core::session::Session;
use ffx_core::sphere::Grid;
use ffx_core::translate::tr;

const EXPORT_TARGETS: [Platform; 5] = [Platform::Steam, Platform::Switch, Platform::Ps3, Platform::Vita, Platform::Ps2];

impl App {
    pub fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        // One row each for the app and its files, the open save, and what to edit in it.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = widgets::BAR_GAP;
            self.bar_buttons(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.bar_end(ui);
            });
        });
        if self.session.is_some() {
            ui.add_space(2.0);
            self.file_row(ui);
        }
        ui.add_space(6.0);
        if self.session.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for t in Tab::ALL {
                    let n = t.name();
                    let selected = self.tab == t;
                    let text = RichText::new(n);
                    // Selected: filled accent. Others: outlined chips that light up on hover, so
                    // they read as clickable tabs rather than labels.
                    let b = if selected {
                        egui::Button::new(text.color(Color32::WHITE)).fill(ACCENT.linear_multiply(0.55)).stroke(egui::Stroke::new(1.5_f32, ACCENT))
                    } else {
                        egui::Button::new(text.color(Color32::from_gray(200))).fill(Color32::from_rgb(38, 42, 52)).stroke(egui::Stroke::new(1.0_f32, Color32::from_gray(90)))
                    }
                    .corner_radius(14.0)
                    .min_size(egui::vec2(120.0, 30.0));
                    let r = ui.add(b);
                    let r = if selected { r } else { r.on_hover_cursor(egui::CursorIcon::PointingHand) };
                    if r.clicked() {
                        self.tab = t;
                    }
                }
                self.bar_tools(ui);
            });
            ui.add_space(4.0);
        }
    }

    fn bar_buttons(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("FFX Save Editor")).heading().color(ACCENT));
        ui.add_space(12.0);
        if ui.button(tr("Open…")).clicked() {
            self.pick_file(None);
        }
        let has = self.session.is_some();
        // Without a save open, the first screen has the same menu.
        if has {
            let r = ui.menu_button(format!("{} ⏷", tr("New")), |ui| {
                self.generate_menu(ui);
                if ui.ui_contains_pointer() && ui.input(|i| i.pointer.primary_clicked()) {
                    ui.close_menu();
                }
            });
            r.response.on_hover_text(tr(GENERATE_TIP));
        }
        let can_save = has && !self.save_locked();
        let dirty = self.unsaved();
        if ui.add_enabled(can_save && dirty, egui::Button::new(tr("Save"))).on_hover_text(tr("Ctrl+S. Includes pending sphere grid changes. A .bak of the original is kept the first time.")).clicked() {
            self.request_write(ui.ctx(), Write::Save);
        }
        if ui.add_enabled(can_save, egui::Button::new(tr("Save As…"))).clicked() {
            self.request_write(ui.ctx(), Write::SaveAs);
        }
        ui.add_enabled_ui(can_save, |ui| {
            widgets::drop_menu(ui, tr("Export"), |ui| {
                let from = self.session.as_ref().map(|s| s.opened.platform);
                for p in EXPORT_TARGETS {
                    let label = if p.verified() { p.name().to_string() } else { tr!("{platform}  (unverified)", platform = p.name()) };
                    if ui.add_enabled(Some(p) != from, egui::Button::new(label)).clicked() {
                        ui.close_menu();
                        self.request_write(ui.ctx(), Write::Export(p));
                    }
                }
            });
        });
    }

    /// The right end of the top row, from right to left: the app itself, then Revert, then redo and undo. Files stay
    /// on the left, so nothing that takes edits back is beside something that writes them.
    fn bar_end(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr("About")).on_hover_text(tr("Version, licence and third-party notices")).clicked() {
            self.show_about = !self.show_about;
        }
        let has = self.session.is_some();
        if ui.button(tr("Help")).on_hover_text(tr("How the editor behaves, tab by tab")).clicked() {
            self.help.toggle(if has { self.tab.title() } else { help::FILES });
        }
        widgets::divider(ui);
        if ui.add_enabled(has, egui::Button::new(tr("Revert"))).on_hover_text(tr("Reload the file from disk, dropping unsaved edits. Undo brings them back.")).clicked() {
            self.revert();
        }
        widgets::divider(ui);
        for m in [Move::Redo, Move::Undo] {
            self.move_button(ui, m);
        }
    }

    /// Undo or Redo. The hover text names the step.
    fn move_button(&mut self, ui: &mut egui::Ui, m: Move) {
        let undo = m == Move::Undo;
        let next = self.history.next(m).cloned();
        // A name being typed becomes a step as soon as the click takes the focus from its box.
        let typed = m == Move::Undo && self.session.as_ref().is_some_and(|s| characters::name_pending(&self.chars, &s.opened.save));
        let r = widgets::arrow_button(ui, next.is_some() || typed, if undo { tr("Undo") } else { tr("Redo") }, !undo);
        let r = r.on_disabled_hover_text(if undo { tr("Nothing to undo") } else { tr("Nothing to redo") });
        let r = r.on_hover_ui(|ui| {
            ui.set_max_width(420.0);
            match next.as_ref().filter(|_| !typed) {
                Some(n) => {
                    let what = &n.title;
                    ui.label(RichText::new(if undo { tr!("Undo {what}", what) } else { tr!("Redo {what}", what) }).strong());
                    if !n.detail.is_empty() {
                        ui.label(RichText::new(&n.detail).color(MUTED));
                    }
                }
                None => {
                    ui.label(RichText::new(tr("Undo the name")).strong());
                }
            }
            ui.label(RichText::new(ui.ctx().format_shortcut(&m.shortcut())).small().color(MUTED));
        });
        if r.clicked() {
            history::ask(ui.ctx(), m);
        }
    }

    /// The editors with a window of their own, at the right end of the tab row. If the row is too
    /// narrow for that they follow the tabs instead.
    fn bar_tools(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.session.as_ref() else { return };
        let grid = Grid::of(&s.opened.save);
        let label = match grid {
            Grid::Original => tr("Sphere Grid (Original)"),
            Grid::Standard => tr("Sphere Grid (Standard)"),
            Grid::Expert => tr("Sphere Grid (Expert)"),
        };
        let tip = if grid.is_international() { tr("International / HD Remaster grid") } else { tr("First PS2 release grid") };
        let blitzball = tr("Blitzball");
        let chapter = tr("Chapter Skip");
        let need = button_width(ui, label) + button_width(ui, blitzball) + button_width(ui, chapter) + 2.0 * ui.spacing().item_spacing.x;
        let spare = ui.available_size_before_wrap().x - need;
        if spare > 0.0 {
            ui.add_space(spare.floor());
        }
        let b = egui::Button::new(RichText::new(label).color(if grid.is_international() { ACCENT } else { OK }));
        if ui.add(b).on_hover_text(tip).clicked() {
            self.sphere.open = !self.sphere.open;
        }
        if ui.button(RichText::new(blitzball).color(ACCENT)).on_hover_text(tr("Players, teams, league, tournament and prizes")).clicked() {
            self.blitz.open = !self.blitz.open;
        }
        if ui.button(chapter).on_hover_text(tr("Move this save to another point of the story")).clicked() {
            self.chapter.toggle();
        }
    }

    /// The open file, with the warnings pinned to the right edge of the window. Their room stays free when
    /// there are none, so nothing moves when they appear.
    fn file_row(&mut self, ui: &mut egui::Ui) {
        let (right, room) = (ui.max_rect().right(), warnings::BUTTON_W);
        let row = ui.horizontal_wrapped(|ui| {
            ui.set_max_width(ui.available_width() - room - ui.spacing().item_spacing.x);
            self.bar_file(ui);
        });
        let top = row.response.rect.top();
        let rect = egui::Rect::from_min_max(egui::pos2(right - room, top), egui::pos2(right, top + ui.spacing().interact_size.y));
        // Not allocated: the row above already has the space.
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("warnings").max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
        self.warnings(&mut ui);
    }

    /// The open file: its name, status pills and Details, then its play time and language.
    fn bar_file(&mut self, ui: &mut egui::Ui) {
        let state = self.save_state();
        let Some(s) = self.session.as_mut() else { return };
        let name = s.path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        // A long name is cut short, so the rest of the row (up to about 870 points) still fits.
        let room = (ui.available_width() - 870.0).clamp(80.0, 420.0);
        let name = egui::WidgetText::from(RichText::new(name).color(MUTED)).into_galley(ui, Some(egui::TextWrapMode::Truncate), room, egui::TextStyle::Body);
        ui.label(name).on_hover_text(s.path.display().to_string());
        let p = s.opened.platform;
        pill(ui, p.name(), if p.verified() { OK } else { WARN }).on_hover_text(p.verification_note());
        if let Some((txt, color, tip)) = state {
            let r = pill(ui, txt, color);
            if let Some(tip) = tip {
                r.on_hover_text(tip);
            }
        }
        if ui.button(tr("Details")).on_hover_text(tr("About this file, its unsaved changes, and what differs from another save")).clicked() {
            self.details.open = !self.details.open;
        }
        ui.separator();
        ui.label(RichText::new(play_time(&s.opened.save)).color(MUTED))
            .on_hover_text(format!("{}\n{}", tr!("Hours:minutes:seconds. Change it on the {tab} tab.", tab = Tab::Misc.name()), widgets::offset_tip(misc::GAME_TIME, 4)));
        // The picker's box doesn't wrap by itself.
        if ui.available_size_before_wrap().x < language_width(ui, s) {
            ui.end_row();
        } else {
            ui.separator();
        }
        language_picker(ui, s);
    }

    /// The pill for the state of the save: text, color and, for the CRC, a tooltip. Any edit leaves the stored CRC out of
    /// date until Save recomputes it, which is no fault, so the CRC only shows for a file as it is on
    /// disk.
    fn save_state(&self) -> Option<(&'static str, Color32, Option<String>)> {
        let s = self.session.as_ref()?;
        if self.unsaved() {
            return Some((tr("Unsaved"), WARN, None));
        }
        if !s.opened.container.format.has_crc() {
            return None;
        }
        let (stored, _) = s.opened.save.stored_crc();
        let computed = s.opened.save.computed_crc();
        let (txt, color) = if stored == computed { (tr("CRC ok"), OK) } else { (tr("CRC mismatch"), WARN) };
        let crcs = tr!("stored {stored}, computed {computed}", stored = format!("{stored:#06X}"), computed = format!("{computed:#06X}"));
        Some((txt, color, Some(format!("{crcs}\n{}", tr("Saving recomputes it.")))))
    }
}

fn pill(ui: &mut egui::Ui, text: &str, c: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(c.linear_multiply(0.18))
        .stroke(egui::Stroke::new(1.0_f32, c))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| ui.label(RichText::new(text).color(c).small()))
        .response
}

/// How wide a button with this text is.
fn button_width(ui: &egui::Ui, text: &str) -> f32 {
    let text = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    text.size().x + 2.0 * ui.spacing().button_padding.x
}

/// The save's play time, with unsaved edits.
fn play_time(save: &Save) -> String {
    tr!("Play time: {game_time}", game_time = misc_tab::clock(misc::game_time(save)))
}

/// What the language picker shows: the detected language, and the choice in the box.
fn language_texts(s: &Session) -> (String, String) {
    let current = s.language.map_or(tr("Leave as it is"), Language::name);
    let choice = if s.opened.platform == Platform::Ps2 { tr!("Export as: {language}", language = current) } else { tr!("Save as: {language}", language = current) };
    (tr!("Detected language: {language}", language = language::detected_name(&s.opened.save, s.opened.platform)), choice)
}

/// The room the language picker takes, with the line before it.
fn language_width(ui: &egui::Ui, s: &Session) -> f32 {
    let (detected, choice) = language_texts(s);
    let sp = ui.spacing();
    let label = button_width(ui, &detected) - 2.0 * sp.button_padding.x;
    let choice = (button_width(ui, &choice) + sp.icon_width + sp.icon_spacing).max(130.0);
    // The line is 6 wide.
    label + choice + 6.0 + 2.0 * sp.item_spacing.x
}

/// The save's detected language, and a box to pick the one to write.
fn language_picker(ui: &mut egui::Ui, s: &mut Session) {
    let ps2 = s.opened.platform == Platform::Ps2;
    let (detected, choice) = language_texts(s);
    ui.label(RichText::new(detected).color(MUTED))
        .on_hover_text(widgets::offset_tip(language::LANGUAGE_OFFSET, 1));
    let r = egui::ComboBox::from_id_salt("save_language").selected_text(choice).width(130.0).height(300.0).show_ui(ui, |ui| {
        for l in Language::ALL {
            ui.selectable_value(&mut s.language, Some(l), l.name());
        }
    });
    let mut tip = tr("Pick the language your game is set to. If they differ, the game resets the characters' names when it loads the save. This doesn't change the language the game is shown in.").to_string();
    if ps2 {
        tip.push('\n');
        tip.push_str(tr("PS2 saves: only used by Export."));
    }
    r.response.on_hover_text(tip);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::write_tests::Folder;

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
}
