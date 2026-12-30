//! What the window shows while no save is open, and generating a new save, which the top bar offers too.

use crate::widgets::{self, MUTED};
use crate::{App, FullFolder, NewSave, ToOpen};
use eframe::egui::{self, RichText};
use ffx_core::new_save;
use ffx_core::platform::Platform;
use ffx_core::session::Session;
use ffx_core::translate::{msg, tr};
use std::path::{Path, PathBuf};

/// How to open a save, where files can be dropped on the window and where they can't.
pub const DROP_OR_OPEN: &str = msg!("Drop a Final Fantasy X save here, or use Open…");
pub const ONLY_OPEN: &str = msg!("Use Open… to pick a Final Fantasy X save");
/// The shortcuts on the first screen.
pub const OPEN_SAVES_FOLDER: &str = msg!("Open detected saves folder");
pub const GENERATE: &str = msg!("Generate me a save");
/// The choices for a New Game+ in the same menu, without and with a save open.
pub const FROM_A_SAVE: &str = msg!("From a save…");
pub const FROM_ANOTHER: &str = msg!("From another save…");
pub const NEW_GAME_PLUS: &str = msg!("New Game+");
pub const GENERATE_TIP: &str = msg!("A new Steam save at the first point of Chapter Skip, Baaj Temple, or a New Game+ from a save you have. No file is replaced.");

impl App {
    /// What the window shows while no save is open.
    pub fn first_screen(&mut self, ui: &mut egui::Ui) {
        const GAP: f32 = 16.0;
        let button = egui::vec2(260.0, 32.0);
        let buttons = if self.saves_folder.is_some() { 2.0 } else { 1.0 };
        let high = widgets::BIG + buttons * (GAP + button.y);
        ui.add_space(((ui.available_height() - high) / 2.0).max(0.0));
        ui.vertical_centered(|ui| {
            let how = if self.takes_drops { DROP_OR_OPEN } else { ONLY_OPEN };
            ui.label(RichText::new(tr(how)).heading().color(MUTED));
            if let Some(folder) = self.saves_folder.clone() {
                ui.add_space(GAP);
                if ui.add(egui::Button::new(tr(OPEN_SAVES_FOLDER)).min_size(button)).on_hover_text(folder.display().to_string()).clicked() {
                    self.pick_file(Some(&folder));
                }
            }
            ui.add_space(GAP);
            let r = ui.add(egui::Button::new(format!("{} ⏷", tr(GENERATE))).min_size(button)).on_hover_text(tr(GENERATE_TIP));
            egui::Popup::menu(&r).show(|ui| {
                // As wide as the button.
                ui.set_min_width(r.rect.width() - egui::Frame::popup(ui.style()).total_margin().sum().x);
                self.generate_menu(ui);
            });
        });
    }

    /// What a new save can be, in the menu of the button on the first screen and of New in the top bar.
    pub fn generate_menu(&mut self, ui: &mut egui::Ui) {
        widgets::menu_heading(ui, tr("New game"));
        ui.label(RichText::new(tr("The game can't change this later:")).small().color(MUTED));
        for grid in new_save::GRIDS {
            if ui.selectable_label(false, tr!("{grid} Sphere Grid", grid = grid.name())).clicked() {
                self.request_new(NewSave::Game(grid));
            }
        }
        ui.label(RichText::new(tr("The save will be in English.")).small().color(MUTED));
        ui.separator();
        widgets::menu_heading(ui, tr(NEW_GAME_PLUS));
        let open = self.session.as_ref().map(|s| s.path.clone());
        if let Some(path) = &open {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if ui.selectable_label(false, tr!("From {name}, the open save", name)).clicked() {
                self.request_plus(path.clone());
            }
        }
        if ui.selectable_label(false, if open.is_some() { tr(FROM_ANOTHER) } else { tr(FROM_A_SAVE) }).clicked() {
            let folder = self.saves_folder.as_deref().or(open.as_ref().and_then(|p| p.parent()));
            if let Some(p) = widgets::file_dialog(tr(NEW_GAME_PLUS), folder).pick_file() {
                self.request_plus(p);
            }
        }
    }

    /// Check the save to make a New Game+ from, then say what that resets.
    fn request_plus(&mut self, from: PathBuf) {
        // The open save has been through the question about damage.
        let is_open = self.session.as_ref().is_some_and(|s| s.path == from);
        match Session::open(&from, None) {
            Ok(s) if s.opened.detection.suspect.is_some() && !is_open => {
                self.status = tr!("{path} may be damaged. Open it first to see what is wrong.", path = from.display());
            }
            Ok(s) => {
                let new = NewSave::Plus(from, s.opened.platform);
                if !self.warn_if_full(&new) {
                    self.plus_note = Some(new);
                }
            }
            Err(e) => self.status = tr!("Could not open {path}: {why}", path = from.display(), why = e),
        }
    }

    /// Make a new save, but ask first if that would discard unsaved edits. A full folder has no room for one, so
    /// there is nothing to ask then.
    pub fn request_new(&mut self, new: NewSave) {
        if self.warn_if_full(&new) {
            return;
        }
        if self.unsaved() {
            self.pending_open = Some(ToOpen::New(new));
        } else {
            self.generate(&new);
        }
    }

    /// The saves folder is the Steam version's. Saves for other platforms go where the user says.
    fn folder_for(&self, new: &NewSave) -> Option<&Path> {
        self.saves_folder.as_deref().filter(|_| matches!(new, NewSave::Game(_) | NewSave::Plus(_, Platform::Steam)))
    }

    /// Whether every number is taken in the folder `new` would go to. A note then says so.
    fn warn_if_full(&mut self, new: &NewSave) -> bool {
        let full = self.folder_for(new).filter(|f| new_save::free_name(f).is_none()).map(|f| FullFolder { path: f.to_path_buf(), save_as: false });
        let is_full = full.is_some();
        if is_full {
            self.full_folder = full;
        }
        is_full
    }

    /// Write a new save into the saves folder, or where the user says if it can't go there, and open it.
    pub fn generate(&mut self, new: &NewSave) {
        if self.warn_if_full(new) {
            return;
        }
        let bytes = match new {
            NewSave::Game(grid) => new_save::steam_file(*grid),
            NewSave::Plus(from, _) => Session::open(from, None).and_then(new_save::plus_file),
        };
        let made = match (bytes, self.folder_for(new)) {
            (Err(e), _) => Err(e),
            (Ok(bytes), Some(folder)) => new_save::create_in(folder, &bytes),
            (Ok(bytes), None) => {
                let Some(p) = pick_new_file(new) else { return };
                new_save::create(&p, &bytes).map(|_| p)
            }
        };
        match made {
            Ok(p) => {
                self.open(&p);
                if self.session.is_some() {
                    self.status = tr!("Created {path}", path = p.display());
                }
            }
            Err(e) => self.status = tr!("Could not create a save: {why}", why = e),
        }
    }
}

/// Ask where to write `new`, starting beside the save it is from.
fn pick_new_file(new: &NewSave) -> Option<PathBuf> {
    let (title, folder, name) = match new {
        NewSave::Game(_) => (GENERATE, None, None),
        NewSave::Plus(from, Platform::Steam | Platform::Switch) => (NEW_GAME_PLUS, from.parent(), from.parent().and_then(new_save::free_name)),
        // These don't number their files.
        NewSave::Plus(from, _) => (NEW_GAME_PLUS, from.parent(), from.file_name().and_then(|n| n.to_str()).map(String::from)),
    };
    widgets::file_dialog(tr(title), folder).set_file_name(name.unwrap_or_else(|| "ffx_001".into())).save_file()
}
