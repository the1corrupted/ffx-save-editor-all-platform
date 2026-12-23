//! What the window shows while no save is open.

use crate::widgets::{self, MUTED};
use crate::{App, FullFolder};
use eframe::egui::{self, RichText};
use ffx_core::new_save;
use ffx_core::sphere::Grid;
use ffx_core::translate::{msg, tr};

/// The shortcuts on the first screen.
pub const OPEN_SAVES_FOLDER: &str = msg!("Open detected saves folder");
pub const GENERATE: &str = msg!("Generate me a save");

impl App {
    /// What the window shows while no save is open.
    pub fn first_screen(&mut self, ui: &mut egui::Ui) {
        const TEXT: f32 = 18.0;
        const GAP: f32 = 16.0;
        let button = egui::vec2(260.0, 32.0);
        let buttons = if self.saves_folder.is_some() { 2.0 } else { 1.0 };
        let high = TEXT + buttons * (GAP + button.y);
        ui.add_space(((ui.available_height() - high) / 2.0).max(0.0));
        ui.vertical_centered(|ui| {
            ui.label(RichText::new(tr("Drop a Final Fantasy X save here, or use Open…")).size(TEXT).color(MUTED));
            if let Some(folder) = self.saves_folder.clone() {
                ui.add_space(GAP);
                if ui.add(egui::Button::new(tr(OPEN_SAVES_FOLDER)).min_size(button)).on_hover_text(folder.display().to_string()).clicked() {
                    self.pick_file(Some(&folder));
                }
            }
            ui.add_space(GAP);
            let popup = ui.make_persistent_id(tr(GENERATE));
            let tip = tr("A new save for the Steam version at the first point of Chapter Skip, Baaj Temple. It gets a free number, so no file is replaced.");
            let r = ui.add(egui::Button::new(format!("{} ⏷", tr(GENERATE))).min_size(button)).on_hover_text(tip);
            if r.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup));
            }
            egui::popup_below_widget(ui, popup, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.label(RichText::new(tr("The game can't change this later:")).small().color(MUTED));
                for grid in new_save::GRIDS {
                    if ui.selectable_label(false, tr!("{grid} Sphere Grid", grid = grid.name())).clicked() {
                        self.generate(grid);
                    }
                }
                ui.label(RichText::new(tr("The save will be in English.")).small().color(MUTED));
            });
        });
    }

    /// Write a new save into the saves folder, or where the user says if there is none, and open it.
    fn generate(&mut self, grid: Grid) {
        let made = match self.saves_folder.as_deref() {
            Some(folder) if new_save::free_name(folder).is_none() => {
                self.full_folder = Some(FullFolder { path: folder.to_path_buf(), save_as: false });
                return;
            }
            Some(folder) => new_save::create_in(folder, grid),
            None => {
                let Some(p) = widgets::file_dialog(tr(GENERATE), None).set_file_name("ffx_001").save_file() else { return };
                new_save::create(&p, grid).map(|_| p)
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
