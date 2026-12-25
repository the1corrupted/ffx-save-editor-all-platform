//! What the app asks or tells the user over the main window: before it quits or opens another save, about a save that
//! may be damaged or has an item twice, when the saves folder is full, and after an export.

use crate::first_screen::NEW_GAME_PLUS;
use crate::save_check::Write;
use crate::widgets::{self, MUTED, WARN};
use crate::{items, App, NewSave, ToOpen};
use eframe::egui::{self, RichText};
use ffx_core::edit;
use ffx_core::new_save;
use ffx_core::translate::{msg, tr};

#[derive(Clone, Copy)]
pub enum CloseChoice {
    Save,
    Discard,
    Cancel,
}

const CLOSE_QUESTION: &str = msg!("You have edits that aren't saved. Are you sure you want to quit?");
const SAVE_AND_QUIT: &str = msg!("Save and quit");
const QUIT_WITHOUT_SAVING: &str = msg!("Quit without saving");

/// Ask in the system's alert dialog. `None` when no dialog could be shown.
///
/// Windows: a standard message box. Without the common-controls v6 manifest rfd can't relabel its
/// buttons, so the question is worded for Yes / No / Cancel, like Notepad's.
#[cfg(windows)]
fn ask_close() -> Option<CloseChoice> {
    let r = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(tr("Unsaved changes"))
        .set_description(tr("You have edits that aren't saved. Save them before quitting?\n\nYes: save and quit\nNo: quit without saving\nCancel: keep editing"))
        .set_buttons(rfd::MessageButtons::YesNoCancel)
        .show();
    Some(match r {
        rfd::MessageDialogResult::Yes => CloseChoice::Save,
        rfd::MessageDialogResult::No => CloseChoice::Discard,
        _ => CloseChoice::Cancel,
    })
}

/// Linux: zenity's question dialog with our own button labels. If zenity isn't installed rfd
/// answers a bare Cancel instead of one of the custom buttons, and the window asks instead.
#[cfg(not(windows))]
fn ask_close() -> Option<CloseChoice> {
    let r = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(tr("Unsaved changes"))
        .set_description(tr(CLOSE_QUESTION))
        .set_buttons(rfd::MessageButtons::YesNoCancelCustom(tr(SAVE_AND_QUIT).into(), tr(QUIT_WITHOUT_SAVING).into(), tr("Cancel").into()))
        .show();
    match r {
        rfd::MessageDialogResult::Custom(b) if b == tr(SAVE_AND_QUIT) => Some(CloseChoice::Save),
        rfd::MessageDialogResult::Custom(b) if b == tr(QUIT_WITHOUT_SAVING) => Some(CloseChoice::Discard),
        rfd::MessageDialogResult::Custom(_) => Some(CloseChoice::Cancel),
        _ => None,
    }
}

impl App {
    /// Draw the questions that are open.
    pub fn questions(&mut self, ctx: &egui::Context) {
        self.export_note(ctx);
        self.full_folder_note(ctx);
        self.ask_suspect(ctx);
        self.ask_duplicates(ctx);
        self.ask_unsaved(ctx);
        self.ask_plus(ctx);
        self.ask_open(ctx);
        self.ask_risky(ctx);
    }

    /// Closing the main window with unsaved edits (staged ones included) asks first, in the
    /// system's own alert dialog.
    pub fn hold_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.unsaved() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            match ask_close() {
                Some(choice) => self.close_choice(ctx, choice),
                // No system dialog available (on Linux it needs zenity): ask in the window instead.
                None => self.confirm_close = true,
            }
        }
    }

    /// Act on the answer to "quit with unsaved edits?".
    pub fn close_choice(&mut self, ctx: &egui::Context, choice: CloseChoice) {
        match choice {
            CloseChoice::Save => self.request_write(ctx, Write::Quit),
            CloseChoice::Discard => self.close(ctx),
            CloseChoice::Cancel => {}
        }
    }

    pub fn close(&mut self, ctx: &egui::Context) {
        self.allow_close = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Where an export went and what to do with it.
    fn export_note(&mut self, ctx: &egui::Context) {
        if let Some(r) = &self.export_result {
            let mut open = true;
            egui::Window::new(tr("Export written")).open(&mut open).collapsible(false).show(ctx, |ui| {
                ui.label(RichText::new(&r.path).monospace());
                ui.separator();
                for n in &r.notes {
                    ui.label(format!("• {n}"));
                }
            });
            if !open {
                self.export_result = None;
            }
        }
    }

    /// No number is free for a new save. Save As can go on.
    fn full_folder_note(&mut self, ctx: &egui::Context) {
        let Some(full) = &self.full_folder else { return };
        let mut go_on = None;
        widgets::dialog(ctx, tr("The saves directory is full"), |ui| {
            ui.set_max_width(460.0);
            ui.label(RichText::new(full.path.display().to_string()).strong());
            ui.label(RichText::new(format!("⚠ {}", new_save::full_note())).color(WARN));
            if full.save_as {
                ui.label(RichText::new(tr("You can still replace a save or pick another folder.")).color(MUTED));
            }
            ui.horizontal(|ui| {
                if full.save_as && ui.button(tr("Continue to Save As")).clicked() {
                    go_on = Some(true);
                }
                if ui.button(if full.save_as { tr("Cancel") } else { tr("OK") }).clicked() {
                    go_on = Some(false);
                }
            });
        });
        if let Some(go_on) = go_on {
            self.full_folder = None;
            if go_on {
                self.pick_save_as();
            }
        }
    }

    /// A file that may be damaged: open it anyway?
    fn ask_suspect(&mut self, ctx: &egui::Context) {
        if let Some((s, why)) = self.suspect.as_ref() {
            let name = s.path.display().to_string();
            let mut choice = None;
            widgets::dialog(ctx, tr("This save may be damaged"), |ui| {
                ui.set_max_width(460.0);
                ui.label(RichText::new(&name).strong());
                ui.label(why);
                ui.label(RichText::new(tr("If you open it anyway, the editor may show wrong values, and saving would overwrite the file (a .bak copy is kept).")).color(MUTED));
                ui.horizontal(|ui| {
                    if ui.button(tr("Cancel")).clicked() {
                        choice = Some(false);
                    }
                    if ui.button(tr("Open anyway")).clicked() {
                        choice = Some(true);
                    }
                });
            });
            match choice {
                Some(true) => {
                    let (s, _) = self.suspect.take().unwrap();
                    self.show_session(s);
                }
                Some(false) => {
                    self.suspect = None;
                    self.status = tr!("Didn't open {path}", path = name);
                }
                None => {}
            }
        }
    }

    /// A save that was just opened with an item on more than one line: combine them?
    fn ask_duplicates(&mut self, ctx: &egui::Context) {
        if self.warn_duplicates {
            if let Some(s) = self.session.as_mut() {
                let mut combine = None;
                widgets::dialog(ctx, tr("This inventory isn't right"), |ui| {
                    ui.set_max_width(460.0);
                    ui.label(tr("This save has the same item on more than one line:"));
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        for d in items::duplicate_list(&s.opened.save) {
                            ui.label(RichText::new(format!("⚠ {}", d.text())).color(WARN));
                        }
                    });
                    ui.label(tr(items::ONE_LINE));
                    ui.label(RichText::new(tr(items::COMBINE_TIP)).color(MUTED));
                    ui.horizontal(|ui| {
                        if ui.button(tr("Combine duplicates")).clicked() {
                            combine = Some(true);
                        }
                        if ui.button(tr("Leave as they are")).clicked() {
                            combine = Some(false);
                        }
                    });
                });
                if let Some(yes) = combine {
                    self.warn_duplicates = false;
                    if yes && edit::combine_duplicates(&mut s.opened.save).is_ok() {
                        s.dirty = true;
                        self.status = tr("Combined the duplicate inventory lines").into();
                    }
                }
            }
        }
    }

    /// Quitting with unsaved edits, where the system has no dialog for it.
    fn ask_unsaved(&mut self, ctx: &egui::Context) {
        if self.confirm_close {
            let can_save = !self.save_locked();
            let mut choice = None;
            egui::Window::new(tr("Unsaved changes")).id(egui::Id::new("confirm_close")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.set_min_width(380.0);
                ui.label(tr(CLOSE_QUESTION));
                ui.horizontal(|ui| {
                    if ui.add_enabled(can_save, egui::Button::new(tr(SAVE_AND_QUIT))).clicked() {
                        choice = Some(CloseChoice::Save);
                    }
                    if ui.button(tr(QUIT_WITHOUT_SAVING)).clicked() {
                        choice = Some(CloseChoice::Discard);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        choice = Some(CloseChoice::Cancel);
                    }
                });
            });
            if let Some(c) = choice {
                self.confirm_close = false;
                self.close_choice(ctx, c);
            }
        }
    }

    /// What a New Game+ resets and what it keeps, before one is made.
    fn ask_plus(&mut self, ctx: &egui::Context) {
        let Some(NewSave::Plus(from, _)) = &self.plus_note else { return };
        let name = from.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut go_on = None;
        widgets::dialog(ctx, tr(NEW_GAME_PLUS), |ui| {
            ui.set_max_width(460.0);
            ui.label(RichText::new(&name).strong()).on_hover_text(from.display().to_string());
            ui.label(RichText::new(format!("⚠ {}", tr("A copy of this save will be converted to a new game. Chapter markers and story markers will be reset."))).color(WARN));
            ui.label(tr("Side quests, opened chests, the party, blitzball and key items go back to the start too."));
            ui.label(tr("You will retain Al Bhed Primers, gil, battles, stats, levels and items."));
            ui.label(RichText::new(tr!("The copy is a new file. {name} stays as it is.", name)).color(MUTED));
            ui.horizontal(|ui| {
                if ui.button(tr("Create New Game+")).clicked() {
                    go_on = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() {
                    go_on = Some(false);
                }
            });
        });
        if let Some(go_on) = go_on {
            let new = self.plus_note.take().filter(|_| go_on);
            new.into_iter().for_each(|new| self.request_new(new));
        }
    }

    /// Opening or making another save with unsaved edits.
    fn ask_open(&mut self, ctx: &egui::Context) {
        let Some(next) = &self.pending_open else { return };
        let (question, save, discard) = match next {
            ToOpen::File(p) => (tr!("You have edits that aren't saved. Save them before opening {path}?", path = p.display()), tr("Save and open"), tr("Discard and open")),
            ToOpen::New(_) => (tr("You have edits that aren't saved. Save them before making a new save?").to_string(), tr("Save and continue"), tr("Discard and continue")),
        };
        let can_save = !self.save_locked();
        let mut choice = None;
        widgets::dialog(ctx, tr("Unsaved changes"), |ui| {
            ui.label(question);
            ui.horizontal(|ui| {
                for (label, c) in [(save, CloseChoice::Save), (discard, CloseChoice::Discard), (tr("Cancel"), CloseChoice::Cancel)] {
                    let on = can_save || !matches!(c, CloseChoice::Save);
                    if ui.add_enabled(on, egui::Button::new(label)).clicked() {
                        choice = Some(c);
                    }
                }
            });
        });
        let Some(choice) = choice else { return };
        let Some(next) = self.pending_open.take() else { return };
        match choice {
            CloseChoice::Save => self.request_write(ctx, Write::Open(next)),
            CloseChoice::Discard => self.go_on(next),
            CloseChoice::Cancel => {}
        }
    }

    /// Open or make the save that was waiting for the open one.
    pub fn go_on(&mut self, next: ToOpen) {
        match next {
            ToOpen::File(p) => self.open(&p),
            ToOpen::New(new) => self.generate(&new),
        }
    }
}
