// Release builds on Windows are GUI programs: no console window opens behind the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! FFX Save Editor desktop app. All save logic lives in `ffx-core`; this crate only draws.
//!
//!     cargo run --release -p ffx-gui -- [save-file]

mod about;
mod blitzball_window;
mod chapter_window;
mod characters;
mod details_window;
mod equipment;
#[cfg(test)]
mod fixtures;
mod help;
mod history;
#[cfg(test)]
mod history_endurance;
#[cfg(test)]
mod memory_tests;
#[cfg(test)]
mod history_stress;
#[cfg(test)]
mod history_tests;
mod items;
mod misc_tab;
mod sphere_window;
mod unmapped_view;
mod warnings;
mod widgets;
#[cfg(test)]
mod write_tests;

use eframe::egui::{self, Color32, RichText};
use ffx_core::changes::Changes;
use ffx_core::copying::Source;
use ffx_core::edit::{self, WrongGauge};
use ffx_core::language::{self, Language};
use ffx_core::new_save;
use ffx_core::platform::Platform;
use ffx_core::save::Save;
use ffx_core::session::{self, Session};
use ffx_core::sphere::Grid;
use ffx_core::stat_caps::{self, Mismatch};
use history::{History, Move, Snapshot};
use std::path::{Path, PathBuf};
use widgets::{ACCENT, MUTED, OK, REVIEW, WARN};

const EXPORT_TARGETS: [Platform; 5] = [Platform::Steam, Platform::Switch, Platform::Ps3, Platform::Vita, Platform::Ps2];

/// The shortcuts on the first screen.
const OPEN_SAVES_FOLDER: &str = "Open detected saves folder";
const GENERATE: &str = "Generate me a save";

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Characters,
    Equipment,
    Items,
    Misc,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Characters, Tab::Equipment, Tab::Items, Tab::Misc];

    /// Shown on the tab, and the title of its Help topic.
    fn name(self) -> &'static str {
        match self {
            Tab::Characters => "Characters",
            Tab::Equipment => "Equipment",
            Tab::Items => "Items",
            Tab::Misc => "Misc / Flags",
        }
    }
}

#[derive(Default)]
struct ExportResult {
    path: String,
    notes: Vec<String>,
}

struct App {
    session: Option<Session>,
    /// The game's saves folder, if it was found when the app started. The first screen has a shortcut to it.
    saves_folder: Option<PathBuf>,
    tab: Tab,
    status: String,
    /// The status last seen, and what was unsaved then.
    status_seen: (String, Changes),
    details: details_window::State,
    show_about: bool,
    about: about::State,
    help: help::State,
    export_result: Option<ExportResult>,
    history: History,
    /// Undo and redo asked for in the last frame.
    moves: Vec<Move>,
    /// What to call the edit made in this frame, if the button's own label won't do.
    edit_name: Option<String>,
    /// A file waiting to be opened once the user confirms discarding unsaved edits.
    pending_open: Option<PathBuf>,
    /// The main window's close was held back because of unsaved edits; asking what to do.
    confirm_close: bool,
    /// The user chose to close anyway (or saved first), so let the next close through.
    allow_close: bool,
    /// A file that opened but may be damaged, waiting for "Open anyway".
    suspect: Option<(Session, String)>,
    /// The save just opened has items on more than one inventory line; warn about them.
    warn_duplicates: bool,
    /// Someone's HP or MP wasn't at the maximum in the save just opened: a bubble says so once.
    low_hp: Option<Bubble>,
    chars: characters::State,
    equip: equipment::State,
    items: items::State,
    misc: misc_tab::State,
    sphere: sphere_window::State,
    chapter: chapter_window::State,
    blitz: blitzball_window::State,
}

/// Draw one of the editor's extra windows, each an OS window of its own. `min` is its smallest size.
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
fn with_pending(save: &Save, pending: &sphere_window::Pending) -> (Save, sphere_window::Pending) {
    let (mut new, mut left) = (save.clone(), pending.clone());
    match left.apply(&mut new) {
        Ok(_) => (new, left),
        Err(_) => (save.clone(), pending.clone()),
    }
}

impl App {
    fn new(cc: &eframe::CreationContext, arg: Option<String>) -> Self {
        style(&cc.egui_ctx);
        let mut a = App::empty();
        a.saves_folder = ffx_core::saves_folder::find();
        if let Some(p) = arg {
            a.open(Path::new(&p));
        }
        a
    }

    fn empty() -> Self {
        App {
            session: None,
            saves_folder: None,
            tab: Tab::Characters,
            status: String::new(),
            status_seen: Default::default(),
            details: Default::default(),
            show_about: false,
            about: Default::default(),
            help: Default::default(),
            export_result: None,
            history: Default::default(),
            moves: vec![],
            edit_name: None,
            pending_open: None,
            confirm_close: false,
            allow_close: false,
            suspect: None,
            warn_duplicates: false,
            low_hp: None,
            chars: Default::default(),
            equip: Default::default(),
            items: Default::default(),
            misc: Default::default(),
            sphere: Default::default(),
            chapter: Default::default(),
            blitz: Default::default(),
        }
    }

    fn request_open(&mut self, p: PathBuf) {
        if self.unsaved() {
            self.pending_open = Some(p);
        } else {
            self.open(&p);
        }
    }

    /// Ask for a file to open. The dialog starts in `folder`, or wherever the system likes.
    fn pick_file(&mut self, folder: Option<&Path>) {
        let mut d = rfd::FileDialog::new().set_title("Open FFX save");
        if let Some(f) = folder {
            d = d.set_directory(f);
        }
        if let Some(p) = d.pick_file() {
            self.request_open(p);
        }
    }

    fn open(&mut self, p: &Path) {
        match Session::open(p, None) {
            Ok(s) => match s.opened.detection.suspect.clone() {
                Some(why) => {
                    self.status = format!("{} may be damaged", p.display());
                    self.suspect = Some((s, why));
                }
                None => self.show_session(s),
            },
            Err(e) => self.status = format!("Could not open {}: {e}", p.display()),
        }
    }

    fn show_session(&mut self, s: Session) {
        self.status = s.synced_note().unwrap_or_default();
        self.warn_duplicates = !items::duplicate_list(&s.opened.save).is_empty();
        self.low_hp = Bubble::new(&s.opened.save);
        self.chars = characters::State::default();
        self.session = Some(s);
        self.equip = Default::default();
        self.items = Default::default();
        let open = self.sphere.open;
        self.sphere = Default::default();
        self.sphere.open = open;
        self.chapter.new_save();
        self.blitz.new_save();
        self.moves.clear();
        self.history = self.snapshot().map(History::new).unwrap_or_default();
    }

    /// Read the open file again, dropping unsaved edits. That is a step to undo like any other.
    fn revert(&mut self) {
        // A name still being typed is part of what Undo brings back.
        self.apply_name();
        self.record(history::Input::default());
        let Some((path, platform, layout, odd)) = self.session.as_ref().map(|s| (s.path.clone(), s.opened.platform, s.opened.container.format, s.opened.detection.suspect.is_some())) else { return };
        match Session::open(&path, None) {
            // Still the kind of file the history is about, and no reason to ask again.
            Ok(s) if s.opened.platform == platform && s.opened.container.format == layout && (odd || s.opened.detection.suspect.is_none()) => {
                let history = std::mem::take(&mut self.history);
                self.show_session(s);
                self.history = history;
                self.edit_name = Some("Revert".into());
                self.record(history::Input::default());
            }
            _ => self.open(&path),
        }
    }

    fn snapshot(&self) -> Option<Snapshot> {
        let s = self.session.as_ref()?;
        Some(Snapshot { save: s.opened.save.clone(), pending: self.sphere.pending.clone(), language: s.language, counts: self.chars.mode_counts.clone() })
    }

    /// Give the history whatever was edited since the last time.
    fn record(&mut self, input: history::Input) {
        let named = self.edit_name.take();
        let Some(s) = self.session.as_ref() else { return };
        if self.history.unchanged(&s.opened.save, &self.sphere.pending, s.language, &self.chars.mode_counts) {
            self.history.follow(input.gesture);
        } else if let Some(now) = self.snapshot() {
            self.history.record(now, input.gesture, named, input.button);
        }
    }

    /// Undo or redo one step. Files on disk stay as they are.
    fn go(&mut self, m: Move) {
        let Some((to, name)) = self.history.go(m) else { return };
        let Some(s) = self.session.as_mut() else { return };
        s.dirty = to.save.buf != s.saved.buf || !s.synced.is_empty();
        s.opened.save = to.save;
        s.language = to.language;
        self.sphere.restore(&s.opened.save, to.pending);
        self.chars.mode_counts = to.counts;
        self.chars.reload_name();
        self.chapter.new_save();
        self.blitz.clear_message();
        self.items.clear_message();
        self.status = format!("{}: {}", if m == Move::Undo { "Undone" } else { "Redone" }, name.title);
    }

    /// Put a name still being typed into the save.
    fn apply_name(&mut self) {
        if let Some(s) = self.session.as_mut() {
            s.dirty |= characters::commit_name(&self.chars, &mut s.opened.save);
        }
    }

    /// Copy one value from the save Details compares with into the open one.
    fn clone_value(&mut self, what: Source) {
        self.apply_name();
        let (Some(from), Some(s)) = (self.details.other(), self.session.as_mut()) else { return };
        match details_window::clone_value(what, from, &mut s.opened.save, &mut self.sphere.pending, &mut self.chars.mode_counts) {
            Ok(changed) => s.dirty |= changed,
            Err(e) => self.status = format!("Could not clone it: {e}"),
        }
        self.chars.reload_name();
    }

    /// Edits held outside the save until something applies them: the sphere grid's staged
    /// changes and a character name still being typed.
    fn has_staged(&self) -> bool {
        self.session.as_ref().is_some_and(|s| !self.sphere.pending.is_empty() || characters::name_pending(&self.chars, &s.opened.save))
    }

    /// Anything not yet on disk: edits in the save, or staged edits that a save would apply.
    fn unsaved(&self) -> bool {
        self.session.as_ref().is_some_and(|s| s.dirty || s.language_changed()) || self.has_staged()
    }

    /// Put every staged edit into the save, so Save, Save As and Export write all of it, and set current
    /// HP and MP to the maximum and wrong overdrive gauges right.
    /// On failure nothing is written and the reason is returned.
    fn commit_staged(&mut self) -> Result<(), String> {
        self.apply_name();
        // A step of its own, where what follows only belongs to the save or export.
        self.record(history::Input::default());
        let Some(s) = self.session.as_mut() else { return Ok(()) };
        match self.sphere.pending.apply(&mut s.opened.save) {
            Ok(changed) => s.dirty |= changed,
            Err(e) => return Err(format!("could not apply the pending sphere grid changes: {e}")),
        }
        s.dirty |= !self.sphere.pending.fix_hp_mp(&mut s.opened.save)?.is_empty();
        s.dirty |= !edit::fix_gauges(&mut s.opened.save)?.is_empty();
        Ok(())
    }

    /// Act on the answer to "quit with unsaved edits?".
    fn close_choice(&mut self, ctx: &egui::Context, choice: CloseChoice) {
        let close = match choice {
            CloseChoice::Save => {
                self.save();
                // Quit only if the save went through; otherwise stay, with the error in the status bar.
                !self.unsaved()
            }
            CloseChoice::Discard => true,
            CloseChoice::Cancel => false,
        };
        if close {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn save(&mut self) {
        self.write(Session::save);
    }

    /// Put the staged edits into the save and write it.
    fn write(&mut self, to: impl FnOnce(&mut Session) -> Result<Vec<String>, String>) {
        if let Err(e) = self.commit_staged() {
            self.status = format!("Save failed, nothing written: {e}");
            return;
        }
        let Some(s) = self.session.as_mut() else { return };
        self.status = match to(s) {
            Ok(m) => m.join(" · "),
            Err(e) => format!("Save failed: {e}"),
        };
        self.after_save();
    }

    fn save_as(&mut self) {
        let Some(s) = self.session.as_ref() else { return };
        let mut d = rfd::FileDialog::new().set_title("Save as");
        if let Some(dir) = s.path.parent() {
            d = d.set_directory(dir);
        }
        if let Some(name) = s.path.file_name().and_then(|n| n.to_str()) {
            // The next number up. If that file exists, the system's dialog asks before replacing it.
            d = d.set_file_name(session::next_slot(name).unwrap_or_else(|| name.to_string()));
        }
        // Staged edits only go into the save once there is a file to write, so that they can still be
        // discarded after the dialog is cancelled.
        let Some(p) = d.save_file() else { return };
        self.write(|s| s.save_as(&p));
    }

    fn after_save(&mut self) {
        self.chars.reload_name();
        // After a failed save, what it corrected in the open save is an edit like any other.
        if self.session.as_ref().is_some_and(|s| s.dirty) {
            return;
        }
        if let Some(now) = self.snapshot() {
            self.history.saved(now);
        }
    }

    fn export(&mut self, target: Platform) {
        let Some(s) = self.session.as_ref() else { return };
        if target == s.opened.platform {
            self.status = "That is the platform this save is already in. Use Save instead.".into();
            return;
        }
        // Only for the file name to suggest.
        let name = match s.export(target) {
            Ok(ex) => ex.file_name,
            Err(e) => {
                self.status = format!("Export failed: {e}");
                return;
            }
        };
        let mut d = rfd::FileDialog::new().set_title(format!("Export for {}", target.name())).set_file_name(name);
        if let Some(dir) = s.path.parent() {
            d = d.set_directory(dir);
        }
        let Some(out) = d.save_file() else { return };
        if out == s.path {
            self.status = "Refusing to overwrite the open file with an export.".into();
            return;
        }
        // As in `save_as`, not before there is a file to write.
        if let Err(e) = self.commit_staged() {
            self.status = format!("Export failed, nothing written: {e}");
            return;
        }
        let Some(s) = self.session.as_mut() else { return };
        // Apply the Java stamp first so the export carries the current edits (same as Save).
        let _ = s.render();
        self.chars.reload_name();
        self.edit_name = Some("Corrections made by Export".into());
        let ex = match s.export(target) {
            Ok(ex) => ex,
            Err(e) => {
                self.status = format!("Export failed: {e}");
                return;
            }
        };
        match std::fs::write(&out, &ex.bytes) {
            Ok(()) => {
                self.status = format!("Exported for {} to {}", target.name(), out.display());
                let mut notes = ex.notes.clone();
                notes.push(ex.instructions.to_string());
                self.export_result = Some(ExportResult { path: out.display().to_string(), notes });
            }
            Err(e) => self.status = format!("Export failed: {e}"),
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
        let close = window(ctx, "chapter_skip", "Chapter Skip", [860.0, 640.0], Some([560.0, 360.0]), |ui| {
            if let Some(s) = chapter_window::show(ui, st, save) {
                skip = Some((s.save, s.build, format!("Moved to {} (story {})", s.chapter.place(), s.chapter.story())));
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
                status.push_str(&format!(", but Auto-build failed: {e}"));
            }
            s.opened.save = moved;
            s.dirty = true;
            self.chars.reload_name();
            self.status = status;
            self.edit_name = Some("Chapter Skip".into());
        }
        if close {
            self.chapter.open = false;
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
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
                    let text = RichText::new(n).size(15.0);
                    // Selected: filled accent. Others: outlined chips that light up on hover, so
                    // they read as clickable tabs rather than labels.
                    let b = if selected {
                        egui::Button::new(text.strong().color(Color32::WHITE)).fill(ACCENT.linear_multiply(0.55)).stroke(egui::Stroke::new(1.5_f32, ACCENT))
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
        ui.label(RichText::new("FFX Save Editor").size(18.0).strong().color(ACCENT));
        ui.add_space(12.0);
        if ui.button("Open…").clicked() {
            self.pick_file(None);
        }
        let has = self.session.is_some();
        let dirty = self.unsaved();
        if ui.add_enabled(has && dirty, egui::Button::new("Save")).on_hover_text("Ctrl+S. Includes pending sphere grid changes. A .bak of the original is kept the first time.").clicked() {
            self.save();
        }
        if ui.add_enabled(has, egui::Button::new("Save As…")).clicked() {
            self.save_as();
        }
        ui.add_enabled_ui(has, |ui| {
            widgets::drop_menu(ui, "Export", |ui| {
                let from = self.session.as_ref().map(|s| s.opened.platform);
                for p in EXPORT_TARGETS {
                    let mut label = p.name().to_string();
                    if !p.verified() {
                        label.push_str("  (unverified)");
                    }
                    if ui.add_enabled(Some(p) != from, egui::Button::new(label)).clicked() {
                        ui.close_menu();
                        self.export(p);
                    }
                }
            });
        });
    }

    /// What the window shows while no save is open.
    fn first_screen(&mut self, ui: &mut egui::Ui) {
        const TEXT: f32 = 18.0;
        const GAP: f32 = 16.0;
        let button = egui::vec2(260.0, 32.0);
        let buttons = if self.saves_folder.is_some() { 2.0 } else { 1.0 };
        let high = TEXT + buttons * (GAP + button.y);
        ui.add_space(((ui.available_height() - high) / 2.0).max(0.0));
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("Drop a Final Fantasy X save here, or use Open…").size(TEXT).color(MUTED));
            if let Some(folder) = self.saves_folder.clone() {
                ui.add_space(GAP);
                if ui.add(egui::Button::new(OPEN_SAVES_FOLDER).min_size(button)).on_hover_text(folder.display().to_string()).clicked() {
                    self.pick_file(Some(&folder));
                }
            }
            ui.add_space(GAP);
            let popup = ui.make_persistent_id(GENERATE);
            let tip = "A new save for the Steam version at the first point of Chapter Skip, Baaj Temple. It gets a free number, so no file is replaced.";
            let r = ui.add(egui::Button::new(format!("{GENERATE} ⏷")).min_size(button)).on_hover_text(tip);
            if r.clicked() {
                ui.memory_mut(|m| m.toggle_popup(popup));
            }
            egui::popup_below_widget(ui, popup, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.label(RichText::new("The game can't change this later:").small().color(MUTED));
                for grid in new_save::GRIDS {
                    if ui.selectable_label(false, format!("{} Sphere Grid", grid.name())).clicked() {
                        self.generate(grid);
                    }
                }
            });
        });
    }

    /// Write a new save into the saves folder, or where the user says if there is none, and open it.
    fn generate(&mut self, grid: Grid) {
        let made = match self.saves_folder.as_deref() {
            Some(folder) => new_save::create_in(folder, grid),
            None => {
                let Some(p) = rfd::FileDialog::new().set_title(GENERATE).set_file_name("ffx_001").save_file() else { return };
                new_save::create(&p, grid).map(|_| p)
            }
        };
        match made {
            Ok(p) => {
                self.open(&p);
                if self.session.is_some() {
                    self.status = format!("Created {}", p.display());
                }
            }
            Err(e) => self.status = format!("Could not create a save: {e}"),
        }
    }

    /// The right end of the top row, from right to left: the app itself, then Revert, then redo and undo. Files stay
    /// on the left, so nothing that takes edits back is beside something that writes them.
    fn bar_end(&mut self, ui: &mut egui::Ui) {
        if ui.button("About").on_hover_text("Version, licence and third-party notices").clicked() {
            self.show_about = !self.show_about;
        }
        let has = self.session.is_some();
        if ui.button("Help").on_hover_text("How the editor behaves, tab by tab").clicked() {
            self.help.toggle(if has { self.tab.name() } else { help::FILES });
        }
        widgets::divider(ui);
        if ui.add_enabled(has, egui::Button::new("Revert")).on_hover_text("Reload the file from disk, dropping unsaved edits. Undo brings them back.").clicked() {
            self.revert();
        }
        widgets::divider(ui);
        for m in [Move::Redo, Move::Undo] {
            self.move_button(ui, m);
        }
    }

    /// Undo or Redo. The hover text names the step.
    fn move_button(&mut self, ui: &mut egui::Ui, m: Move) {
        let word = if m == Move::Undo { "Undo" } else { "Redo" };
        let next = self.history.next(m).cloned();
        // A name being typed becomes a step as soon as the click takes the focus from its box.
        let typed = m == Move::Undo && self.session.as_ref().is_some_and(|s| characters::name_pending(&self.chars, &s.opened.save));
        let r = widgets::arrow_button(ui, next.is_some() || typed, word, m == Move::Redo);
        let r = r.on_disabled_hover_text(format!("Nothing to {}", word.to_lowercase()));
        let r = r.on_hover_ui(|ui| {
            ui.set_max_width(420.0);
            match next.as_ref().filter(|_| !typed) {
                Some(n) => {
                    ui.label(RichText::new(format!("{word} {}", n.title)).strong());
                    if !n.detail.is_empty() {
                        ui.label(RichText::new(&n.detail).color(MUTED));
                    }
                }
                None => {
                    ui.label(RichText::new(format!("{word} the name")).strong());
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
        let grid = ffx_core::sphere::Grid::read(&s.opened.save).unwrap_or(ffx_core::sphere::Grid::Original);
        let (label, tip) = if grid.is_international() {
            (format!("Sphere Grid ({})", grid.name()), "International / HD Remaster grid".to_string())
        } else {
            ("Sphere Grid (Original)".to_string(), "First PS2 release grid".to_string())
        };
        const BLITZBALL: &str = "Blitzball";
        const CHAPTER: &str = "Chapter Skip";
        let need = button_width(ui, &label) + button_width(ui, BLITZBALL) + button_width(ui, CHAPTER) + 2.0 * ui.spacing().item_spacing.x;
        let spare = ui.available_size_before_wrap().x - need;
        if spare > 0.0 {
            ui.add_space(spare.floor());
        }
        let b = egui::Button::new(RichText::new(label).color(if grid.is_international() { ACCENT } else { OK }));
        if ui.add(b).on_hover_text(tip).clicked() {
            self.sphere.open = !self.sphere.open;
        }
        if ui.button(RichText::new(BLITZBALL).color(ACCENT)).on_hover_text("Players, teams, league, tournament and prizes").clicked() {
            self.blitz.open = !self.blitz.open;
        }
        if ui.button(CHAPTER).on_hover_text("Move this save to another point of the story").clicked() {
            self.chapter.toggle();
        }
    }

    /// The pill for the state of the save: text, color and, for the CRC, a tooltip. Any edit leaves the stored CRC out of
    /// date until Save recomputes it, which is no fault, so the CRC only shows for a file as it is on
    /// disk.
    fn save_state(&self) -> Option<(&'static str, Color32, Option<String>)> {
        let s = self.session.as_ref()?;
        if self.unsaved() {
            return Some(("Unsaved", WARN, None));
        }
        if !s.opened.container.format.has_crc() {
            return None;
        }
        let (stored, _) = s.opened.save.stored_crc();
        let computed = s.opened.save.computed_crc();
        let (txt, color) = if stored == computed { ("CRC ok", OK) } else { ("CRC mismatch", WARN) };
        Some((txt, color, Some(format!("stored {stored:#06X}, computed {computed:#06X}\nSaving recomputes it."))))
    }

    /// Everything a save would change, for the bar at the bottom.
    fn changes(&self) -> Changes {
        let Some(s) = self.session.as_ref().filter(|_| self.unsaved()) else { return Changes::default() };
        let mut after = self.sphere.pending.shown(&s.opened.save);
        characters::commit_name(&self.chars, &mut after);
        s.changes(&after).unwrap_or_default()
    }

    /// Forget the status message once something else is changed, to leave the bar to the unsaved changes.
    fn drop_old_status(&mut self, changes: &Changes) {
        if self.status != self.status_seen.0 {
            self.status_seen = (self.status.clone(), changes.clone());
        } else if !changes.is_empty() && *changes != self.status_seen.1 {
            self.status.clear();
            self.status_seen = Default::default();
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

    fn warnings(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.session.as_ref() else { return };
        let shown = self.sphere.pending.shown(&s.opened.save);
        let list = warnings::list(&shown);
        if !list.iter().any(|w| matches!(w.fix, Some(warnings::Fix::HpMp | warnings::Fix::Gauges))) {
            self.low_hp = None;
        }
        // The bubble and the hover text would cover each other.
        let Some((button, action)) = warnings::menu(ui, &shown, &list, self.low_hp.is_none()) else { return };
        if button.clicked() || self.low_hp.as_mut().is_some_and(|b| b.show(ui.ctx(), button.rect)) {
            self.low_hp = None;
        }
        match action {
            Some(warnings::Action::Fix(f)) => self.fix(f),
            Some(warnings::Action::Go(p)) => self.go_to(p),
            None => {}
        }
    }

    /// Run the button of one warning.
    fn fix(&mut self, fix: warnings::Fix) {
        let Some(s) = self.session.as_mut() else { return };
        let save = &mut s.opened.save;
        let (done, result) = match fix {
            warnings::Fix::HpMp => ("Current HP and MP now match the maximum".to_string(), self.sphere.pending.fix_hp_mp(save).map(|_| ())),
            warnings::Fix::Gauges => ("The overdrive gauges now have values the game uses".to_string(), edit::fix_gauges(save).map(|_| ())),
            warnings::Fix::Stat { ch, stat } => {
                let done = format!("{}'s {} now adds up to {}", edit::CHARACTERS[ch], stat.short(), stat.max);
                let result = self.sphere.pending.fix_stat(save, ch, stat);
                match stat.label {
                    "Base HP" | "Base MP" if ch < ffx_core::sphere::PARTY => {
                        (format!("{}'s {} is now {}", edit::CHARACTERS[ch], stat.label.replace("Base", "base"), edit::read_stat(save, stat, ch).unwrap_or(0)), result)
                    }
                    _ => (done, result),
                }
            }
            warnings::Fix::BlitzSlots => ("The technique slots now match the levels".to_string(), ffx_core::blitzball::fix_slots(save)),
            warnings::Fix::AeonBonus => {
                ("The aeons' bonuses now just reach the maximum".to_string(), self.sphere.pending.fix_aeons(save))
            }
            warnings::Fix::AeonAbilities => {
                ("Removed the abilities the game normally doesn't give".to_string(), ffx_core::abilities::remove_unexpected(save))
            }
            warnings::Fix::RepeatedAbilities(record) => {
                ("Emptied the slots with a repeated ability".to_string(), ffx_core::equipment::empty_repeated_abilities(save, record))
            }
            warnings::Fix::Combine => ("Combined the duplicate inventory lines".to_string(), edit::combine_duplicates(save)),
        };
        self.status = match result {
            Ok(()) => {
                s.dirty = true;
                done
            }
            Err(e) => format!("Could not fix this: {e}"),
        };
    }

    /// Show what a warning is about.
    fn go_to(&mut self, place: warnings::Place) {
        match place {
            warnings::Place::Character(ch) => {
                self.tab = Tab::Characters;
                self.chars.ch = ch;
            }
            warnings::Place::Equipment(record) => {
                self.tab = Tab::Equipment;
                self.equip.select(record);
            }
            warnings::Place::Item(name) => {
                self.tab = Tab::Items;
                self.items.find(name);
            }
            warnings::Place::SphereGrid => self.sphere.open = true,
            warnings::Place::Blitzball => self.blitz.open = true,
        }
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
        if ui.button("Details").on_hover_text("About this file, its unsaved changes, and what differs from another save").clicked() {
            self.details.open = !self.details.open;
        }
        ui.separator();
        ui.label(RichText::new(play_time(&s.opened.save)).color(MUTED))
            .on_hover_text(format!("Hours:minutes:seconds. Change it on the {} tab.\n{}", Tab::Misc.name(), widgets::offset_tip(misc_tab::GAME_TIME_OFFSET, 4)));
        // The picker's box doesn't wrap by itself.
        if ui.available_size_before_wrap().x < language_width(ui, s) {
            ui.end_row();
        } else {
            ui.separator();
        }
        language_picker(ui, s);
    }
}

/// "Tidus", "Tidus and Lulu", "Tidus, Yuna and Lulu", "Tidus, Yuna and 3 others".
fn name_list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} others", rest.len()),
    }
}

/// A note under the ⚠ button, shown once when a save is opened with someone's HP or MP over
/// or under the maximum, or with a wrong overdrive gauge. It goes away by itself, or when it or the button is clicked.
struct Bubble {
    text: String,
    /// When it first showed, in egui's time.
    since: Option<f64>,
}

impl Bubble {
    const SECONDS: f64 = 20.0;

    fn new(save: &Save) -> Option<Bubble> {
        let notes: Vec<_> = [Self::text(&stat_caps::mismatched(save)), Self::gauges(&edit::wrong_gauges(save))].into_iter().flatten().collect();
        (!notes.is_empty()).then(|| Bubble { text: notes.join("\n\n"), since: None })
    }

    fn text(off: &[Mismatch]) -> Option<String> {
        Some(format!("{}. Saving or exporting this will restore them to their maximum values.", warnings::hp_mp_text(off)?))
    }

    fn gauges(wrong: &[WrongGauge]) -> Option<String> {
        Some(format!("{}. Saving or exporting this will correct them to known safe values.", warnings::gauge_text(wrong)?))
    }

    /// Draw it with its tip on `target`. Returns true once it is over.
    fn show(&mut self, ctx: &egui::Context, target: egui::Rect) -> bool {
        let now = ctx.input(|i| i.time);
        let age = now - *self.since.get_or_insert(now);
        if age >= Self::SECONDS {
            return true;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(Self::SECONDS - age));
        let tip = target.center_bottom() + egui::vec2(0.0, 2.0);
        let fill = ctx.style().visuals.window_fill;
        let area = egui::Area::new("low_hp".into()).order(egui::Order::Foreground).sense(egui::Sense::click()).pivot(egui::Align2::CENTER_TOP).fixed_pos(tip + egui::vec2(0.0, 7.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(fill).stroke(egui::Stroke::new(1.0_f32, REVIEW)).show(ui, |ui| {
                ui.set_max_width(360.0);
                ui.add(egui::Label::new(RichText::new(&self.text).color(REVIEW)).selectable(false).wrap());
            });
            let base = tip.y + 8.0;
            let (left, right) = (egui::pos2(tip.x - 7.0, base), egui::pos2(tip.x + 7.0, base));
            let p = ui.ctx().layer_painter(ui.layer_id());
            p.add(egui::Shape::convex_polygon(vec![tip, right, left], fill, egui::Stroke::NONE));
            p.line_segment([left, tip], egui::Stroke::new(1.0_f32, REVIEW));
            p.line_segment([tip, right], egui::Stroke::new(1.0_f32, REVIEW));
        });
        area.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }
}

/// How wide a button with this text is.
fn button_width(ui: &egui::Ui, text: &str) -> f32 {
    let text = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    text.size().x + 2.0 * ui.spacing().button_padding.x
}

/// The save's play time, with unsaved edits.
fn play_time(save: &Save) -> String {
    format!("Play time: {}", misc_tab::clock(save.uint(misc_tab::GAME_TIME_OFFSET, 4).unwrap_or(0)))
}

fn language_label(l: Language) -> String {
    if l.verified() { l.name().to_string() } else { format!("{} (unverified)", l.name()) }
}

/// What the language picker shows: the detected language, and the choice in the box.
fn language_texts(s: &Session) -> (String, String) {
    let current = s.language.map_or("Leave as it is".to_string(), language_label);
    let action = if s.opened.platform == Platform::Ps2 { "Export as" } else { "Save as" };
    (format!("Detected language: {}", language::stored_name(&s.opened.save)), format!("{action}: {current}"))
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
            ui.selectable_value(&mut s.language, Some(l), language_label(l));
        }
    });
    let mut tip = "Pick the language your game is set to. If they differ, the game resets the characters' names when it loads the save. This doesn't change the language the game is shown in.".to_string();
    if ps2 {
        tip.push_str("\nPS2 saves: only used by Export.");
    }
    r.response.on_hover_text(tip);
}

/// How many changes of one kind the bar at the bottom names on hover.
const NAMED_ON_HOVER: usize = 12;

/// What a save would change, on one line, cut off where the room ends. Returns true when clicked.
fn changes_line(ui: &mut egui::Ui, changes: &Changes) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Unsaved:").strong().color(WARN));
        let text = egui::WidgetText::from(changes.text()).into_galley(ui, Some(egui::TextWrapMode::Truncate), ui.available_width(), egui::TextStyle::Body);
        let r = ui.add(egui::Label::new(text).selectable(false).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
        r.on_hover_ui(|ui| {
            ui.set_max_width(560.0);
            for (area, names) in changes.names(NAMED_ON_HOVER) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(area).strong());
                    ui.label(RichText::new(names).color(MUTED));
                });
            }
            ui.label(RichText::new("Click for the full list.").small().color(ACCENT));
        })
        .clicked()
    })
    .inner
}

/// The status message on one line. One that doesn't fit loses its middle, which is where a long path
/// sits, and shows in full on hover.
fn status_line(ui: &mut egui::Ui, status: &str, room: f32) {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let shown = elide_middle(status, |t| ui.fonts(|f| f.layout_no_wrap(t.to_string(), font.clone(), MUTED).size().x) <= room);
    let r = ui.label(RichText::new(&shown).small());
    if shown != status {
        r.on_hover_text(status);
    }
}

/// `text`, or as much of its start and end as `fits`, with "…" between them.
fn elide_middle(text: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(text) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let keep = |n: usize| -> String {
        let end = chars.len() - n / 2;
        chars[..n - n / 2].iter().chain(&['…']).chain(&chars[end..]).collect()
    };
    let (mut lo, mut hi) = (0, chars.len());
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if fits(&keep(mid)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    keep(lo)
}

fn pill(ui: &mut egui::Ui, text: &str, c: Color32) -> egui::Response {
    egui::Frame::new()
        .fill(c.linear_multiply(0.18))
        .stroke(egui::Stroke::new(1.0_f32, c))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(8, 2))
        .show(ui, |ui| ui.label(RichText::new(text).color(c).small().strong()))
        .response
}

fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(24, 26, 31);
    v.window_fill = Color32::from_rgb(30, 33, 40);
    v.faint_bg_color = Color32::from_rgb(32, 35, 43);
    v.extreme_bg_color = Color32::from_rgb(18, 20, 24);
    v.selection.bg_fill = ACCENT.linear_multiply(0.6);
    v.hyperlink_color = ACCENT;
    v.widgets.noninteractive.corner_radius = 6.0.into();
    v.widgets.inactive.corner_radius = 6.0.into();
    v.widgets.hovered.corner_radius = 6.0.into();
    v.widgets.active.corner_radius = 6.0.into();
    v.window_corner_radius = 10.0.into();
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.interact_size.y = 24.0;
    });
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        self.frame(ctx);
    }
}

impl App {
    /// One frame of the whole app. Apart from `update` so that the tests can run it without a window.
    fn frame(&mut self, ctx: &egui::Context) {
        history::shortcuts(ctx);
        self.draw(ctx);
        history::watch(ctx);
        let mut input = history::take_input(ctx);
        let moves = std::mem::replace(&mut self.moves, std::mem::take(&mut input.moves));
        self.record(input);
        for &m in &moves {
            self.go(m);
        }
        if !moves.is_empty() || !self.moves.is_empty() {
            ctx.request_repaint();
        }
    }

    fn draw(&mut self, ctx: &egui::Context) {
        // Drag and drop a save onto the window.
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone())) {
            self.request_open(p);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save();
        }
        // Closing the main window with unsaved edits (staged ones included) asks first, in the
        // system's own alert dialog.
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close && self.unsaved() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            match ask_close() {
                Some(choice) => self.close_choice(ctx, choice),
                // No system dialog available (on Linux it needs zenity): ask in the window instead.
                None => self.confirm_close = true,
            }
        }

        egui::TopBottomPanel::top("top").show(ctx, |ui| self.top_bar(ui));
        let changes = self.changes();
        self.drop_old_status(&changes);
        egui::TopBottomPanel::bottom("status").exact_height(26.0).show(ctx, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("Saving applies the Editor stamp").small().color(MUTED));
                if !changes.is_empty() && !self.status.is_empty() {
                    // Up to half of the room, so a failed save shows however much has changed.
                    status_line(ui, &self.status, ui.available_width() / 2.0);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if changes.is_empty() {
                        status_line(ui, &self.status, ui.available_width());
                    } else if changes_line(ui, &changes) {
                        self.details.show_unsaved();
                    }
                });
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let Some(s) = self.session.as_mut() else {
                self.first_screen(ui);
                return;
            };
            let (save, saved) = (&mut s.opened.save, &s.saved);
            let changed = match self.tab {
                Tab::Characters => characters::show(ui, &mut self.chars, save, saved, &mut self.sphere.pending),
                Tab::Equipment => equipment::show(ui, &mut self.equip, save, &mut self.status),
                Tab::Items => items::show(ui, &mut self.items, save),
                Tab::Misc => {
                    let changed = misc_tab::show(ui, &mut self.misc, save);
                    // New Game+ renames characters.
                    if changed {
                        self.chars.reload_name();
                    }
                    changed
                }
            };
            s.dirty |= changed;
        });

        if self.sphere.open {
            let unsaved = self.unsaved();
            if let Some(s) = self.session.as_mut() {
                let grid = ffx_core::sphere::Grid::read(&s.opened.save).unwrap_or(ffx_core::sphere::Grid::Original);
                let st = &mut self.sphere;
                st.save_all.unsaved = unsaved;
                let close = window(ctx, "sphere_grid", &format!("Sphere Grid ({})", grid.name()), [1300.0, 900.0], None, |ui| {
                    s.dirty |= sphere_window::show(ui, st, &mut s.opened.save);
                });
                st.open &= !close;
            } else {
                self.sphere.open = false;
            }
            if std::mem::take(&mut self.sphere.save_all.requested) {
                self.save();
                self.sphere.save_all.report(self.unsaved(), &self.status);
            }
        }

        if self.blitz.open {
            let unsaved = self.unsaved();
            if let Some(s) = self.session.as_mut() {
                let st = &mut self.blitz;
                st.save_all.unsaved = unsaved;
                let close = window(ctx, "blitzball", "Blitzball", [1060.0, 760.0], Some([760.0, 420.0]), |ui| {
                    s.dirty |= blitzball_window::show(ui, st, &mut s.opened.save, &s.saved);
                });
                st.open &= !close;
            } else {
                self.blitz.open = false;
            }
            if std::mem::take(&mut self.blitz.save_all.requested) {
                self.save();
                self.blitz.save_all.report(self.unsaved(), &self.status);
            }
        }

        if self.chapter.open {
            self.chapter_window(ctx);
        }

        if self.show_about {
            // The Windows release is a single .exe, so the licence texts travel inside it.
            let about = &mut self.about;
            self.show_about = !window(ctx, "about", "About FFX Save Editor", [680.0, 560.0], Some([400.0, 300.0]), |ui| about::show(ui, about));
        }

        if self.help.open {
            let help = &mut self.help;
            let close = window(ctx, "help", "FFX Save Editor Help", [720.0, 480.0], Some([460.0, 300.0]), |ui| help::show(ui, help));
            help.open &= !close;
        }

        if self.details.open {
            let open = self.details.other().and_then(|_| self.snapshot()).map(|now| {
                let mut save = now.applied();
                characters::commit_name(&self.chars, &mut save);
                details_window::Open { save, counts: now.counts }
            });
            if let Some(s) = self.session.as_ref() {
                let st = &mut self.details;
                let close = window(ctx, "details", "File details", [640.0, 620.0], Some([420.0, 240.0]), |ui| details_window::show(ui, st, s, &changes, open.as_ref()));
                st.open &= !close;
            } else {
                self.details.open = false;
            }
        }
        if let Some(what) = self.details.wanted.take() {
            self.clone_value(what);
        }
        // However it was closed.
        if !self.details.open {
            self.details.unload();
        }

        if let Some(r) = &self.export_result {
            let mut open = true;
            egui::Window::new("Export written").open(&mut open).collapsible(false).show(ctx, |ui| {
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

        if let Some((s, why)) = self.suspect.as_ref() {
            let name = s.path.display().to_string();
            let mut choice = None;
            widgets::dialog(ctx, "This save may be damaged", |ui| {
                ui.set_max_width(460.0);
                ui.label(RichText::new(&name).strong());
                ui.label(why);
                ui.label(RichText::new("If you open it anyway, the editor may show wrong values, and saving would overwrite the file (a .bak copy is kept).").color(MUTED));
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        choice = Some(false);
                    }
                    if ui.button("Open anyway").clicked() {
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
                    self.status = format!("Didn't open {name}");
                }
                None => {}
            }
        }

        if self.warn_duplicates {
            if let Some(s) = self.session.as_mut() {
                let mut combine = None;
                widgets::dialog(ctx, "This inventory isn't right", |ui| {
                    ui.set_max_width(460.0);
                    ui.label("This save has the same item on more than one line:");
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        for d in items::duplicate_list(&s.opened.save) {
                            ui.label(RichText::new(format!("⚠ {d}")).color(WARN));
                        }
                    });
                    ui.label(items::ONE_LINE);
                    ui.label(RichText::new(items::COMBINE_TIP).color(MUTED));
                    ui.horizontal(|ui| {
                        if ui.button("Combine duplicates").clicked() {
                            combine = Some(true);
                        }
                        if ui.button("Leave as they are").clicked() {
                            combine = Some(false);
                        }
                    });
                });
                if let Some(yes) = combine {
                    self.warn_duplicates = false;
                    if yes && ffx_core::edit::combine_duplicates(&mut s.opened.save).is_ok() {
                        s.dirty = true;
                        self.status = "Combined the duplicate inventory lines".into();
                    }
                }
            }
        }

        if self.confirm_close {
            let mut choice = None;
            egui::Window::new("Unsaved changes").id(egui::Id::new("confirm_close")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.set_min_width(380.0);
                ui.label(CLOSE_QUESTION);
                ui.horizontal(|ui| {
                    if ui.button(SAVE_AND_QUIT).clicked() {
                        choice = Some(CloseChoice::Save);
                    }
                    if ui.button(QUIT_WITHOUT_SAVING).clicked() {
                        choice = Some(CloseChoice::Discard);
                    }
                    if ui.button("Cancel").clicked() {
                        choice = Some(CloseChoice::Cancel);
                    }
                });
            });
            if let Some(c) = choice {
                self.confirm_close = false;
                self.close_choice(ctx, c);
            }
        }

        if let Some(p) = self.pending_open.clone() {
            widgets::dialog(ctx, "Unsaved changes", |ui| {
                ui.label(format!("Discard your edits and open {}?", p.display()));
                ui.horizontal(|ui| {
                    if ui.button("Discard and open").clicked() {
                        self.pending_open = None;
                        self.open(&p);
                    }
                    if ui.button("Cancel").clicked() {
                        self.pending_open = None;
                    }
                });
            });
        }
    }
}

/// Startup problems go here, because release builds on Windows have no console to print to.
fn error_log_path() -> PathBuf {
    std::env::temp_dir().join("ffx-save-editor-error.log")
}

fn log_error(msg: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(error_log_path()) {
        let _ = writeln!(f, "[{}] {msg}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0));
    }
    eprintln!("{msg}");
}

#[derive(Clone, Copy)]
enum CloseChoice {
    Save,
    Discard,
    Cancel,
}

const CLOSE_QUESTION: &str = "You have edits that aren't saved. Are you sure you want to quit?";
const SAVE_AND_QUIT: &str = "Save and quit";
const QUIT_WITHOUT_SAVING: &str = "Quit without saving";

/// Ask in the system's alert dialog. `None` when no dialog could be shown.
///
/// Windows: a standard message box. Without the common-controls v6 manifest rfd can't relabel its
/// buttons, so the question is worded for Yes / No / Cancel, like Notepad's.
#[cfg(windows)]
fn ask_close() -> Option<CloseChoice> {
    let r = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("Unsaved changes")
        .set_description("You have edits that aren't saved. Save them before quitting?\n\nYes: save and quit\nNo: quit without saving\nCancel: keep editing")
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
        .set_title("Unsaved changes")
        .set_description(CLOSE_QUESTION)
        .set_buttons(rfd::MessageButtons::YesNoCancelCustom(SAVE_AND_QUIT.into(), QUIT_WITHOUT_SAVING.into(), "Cancel".into()))
        .show();
    match r {
        rfd::MessageDialogResult::Custom(b) if b == SAVE_AND_QUIT => Some(CloseChoice::Save),
        rfd::MessageDialogResult::Custom(b) if b == QUIT_WITHOUT_SAVING => Some(CloseChoice::Discard),
        rfd::MessageDialogResult::Custom(_) => Some(CloseChoice::Cancel),
        _ => None,
    }
}

fn show_error(msg: &str) {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("FFX Save Editor could not start")
        .set_description(format!("{msg}\n\nThis was also written to {}", error_log_path().display()))
        .show();
}

/// Environment variable naming the renderer: `wgpu` (Direct3D 12 / Vulkan / Metal) or `glow` (OpenGL).
const RENDERER_VAR: &str = "FFX_RENDERER";
/// Set on the relaunched copy so a second failure is reported instead of retried forever.
const FALLBACK_VAR: &str = "FFX_RENDERER_FALLBACK";

fn renderer_name(r: eframe::Renderer) -> &'static str {
    match r {
        eframe::Renderer::Glow => "glow",
        eframe::Renderer::Wgpu => "wgpu",
    }
}

/// Windows defaults to wgpu (Direct3D 12): OpenGL drivers are often missing there (virtual machines,
/// Remote Desktop, the basic display driver). Elsewhere OpenGL is the well-tested default.
fn pick_renderer() -> eframe::Renderer {
    match std::env::var(RENDERER_VAR).as_deref() {
        Ok("glow") => eframe::Renderer::Glow,
        Ok("wgpu") => eframe::Renderer::Wgpu,
        _ if cfg!(windows) => eframe::Renderer::Wgpu,
        _ => eframe::Renderer::Glow,
    }
}

/// Set once the window is up, so a later crash is reported rather than retried with another renderer.
static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn main() {
    std::panic::set_hook(Box::new(|info| log_error(&format!("The editor crashed: {info}"))));

    let arg = std::env::args().nth(1);
    let renderer = pick_renderer();
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 800.0]).with_min_inner_size([900.0, 600.0]).with_title("FFX Save Editor"),
        renderer,
        ..Default::default()
    };
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eframe::run_native(
            "FFX Save Editor",
            opts,
            Box::new(move |cc| {
                STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(Box::new(App::new(cc, arg.clone())))
            }),
        )
    }));
    let e = match run {
        Ok(Ok(())) => return,
        Ok(Err(e)) => e.to_string(),
        Err(p) => {
            let what = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            if STARTED.load(std::sync::atomic::Ordering::SeqCst) {
                show_error(&format!("The editor crashed: {what}"));
                std::process::exit(1);
            }
            format!("crashed during start-up: {what}")
        }
    };
    let first = format!("Could not open the window with the {} renderer: {e}", renderer_name(renderer));
    log_error(&first);

    // A window system can only be set up once per process, so try the other renderer in a fresh copy.
    if std::env::var_os(FALLBACK_VAR).is_none() {
        let other = if renderer == eframe::Renderer::Wgpu { "glow" } else { "wgpu" };
        if let Ok(exe) = std::env::current_exe() {
            match std::process::Command::new(exe).args(std::env::args_os().skip(1)).env(RENDERER_VAR, other).env(FALLBACK_VAR, "1").status() {
                Ok(st) if st.success() => return,
                Ok(_) => std::process::exit(1), // the copy already reported its own failure
                Err(e2) => log_error(&format!("Could not relaunch with the {other} renderer: {e2}")),
            }
        }
    }
    show_error(&format!("{first}\n\nYour graphics driver may not support Direct3D 12, Vulkan or OpenGL 2. Updating the graphics driver usually fixes this."));
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long status keeps its start and end, whatever the characters in the path.
    #[test]
    fn a_long_status_loses_its_middle() {
        let within = |n: usize| move |t: &str| t.chars().count() <= n;
        assert_eq!(elide_middle("Opened ffx_012", within(14)), "Opened ffx_012");
        assert_eq!(elide_middle("Opened /a/long/path/ffx_012", within(14)), "Opened …fx_012");
        assert_eq!(elide_middle("ééééゲーム", within(4)), "éé…ム");
        assert_eq!(elide_middle("abc", within(0)), "…");
        assert_eq!(elide_middle("", within(0)), "");
    }

    /// Clicking a list row far from its text, near the right edge of its cell, still selects it.
    #[test]
    fn list_rows_are_clickable_across_their_cell() {
        let ctx = egui::Context::default();
        let click = |pressed, pos| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let pos = egui::pos2(190.0, 10.0);
        let mut clicked = false;
        for events in [vec![], vec![egui::Event::PointerMoved(pos), click(true, pos)], vec![click(false, pos)]] {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 100.0))), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_max_width(200.0);
                        let row = widgets::list_row(ui, false, "Ifrit");
                        assert_eq!(row.rect.width(), 200.0);
                        clicked |= row.clicked();
                    });
                });
            });
        }
        assert!(clicked);
    }

    /// Drawing a tab must never change the save: only clicks and typing may write bytes.
    #[test]
    fn drawing_every_tab_leaves_the_save_untouched() {
        for fixture in [fixtures::EARLY, fixtures::LATER] {
            let mut save = fixtures::save(fixture);
            let before = save.buf.clone();
            let ctx = egui::Context::default();
            let mut chars = characters::State::default();
            let saved = save.clone();
            let mut equip = equipment::State::default();
            let mut items_st = items::State::default();
            let mut misc_st = misc_tab::State::default();
            let mut status = String::new();
            let mut sphere_st = sphere_window::State::default();
            // Each grid (the save's own, then Standard, Expert and Original flags) has its own map path.
            for flags in [None, Some((true, false)), Some((false, true)), Some((false, false))] {
                let mut copy = save.clone();
                if let Some((std_bit, exp_bit)) = flags {
                    copy.set_bit(ffx_core::sphere::GRID_FLAGS, 6, std_bit).unwrap();
                    copy.set_bit(ffx_core::sphere::GRID_FLAGS, 7, exp_bit).unwrap();
                }
                let shown = copy.buf.clone();
                for _ in 0..2 {
                    let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 860.0))), ..Default::default() };
                    let _ = ctx.run(raw, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| assert!(!sphere_window::show(ui, &mut sphere_st, &mut copy)));
                    });
                }
                assert!(copy.buf == shown, "sphere grid window changed bytes just by being drawn ({flags:?})");
            }
            assert!(save.buf == before);
            for tab in 0..4 {
                for ch in 0..18 {
                    chars.ch = ch;
                    for _ in 0..2 {
                        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 860.0))), ..Default::default() };
                        let _ = ctx.run(raw, |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                let changed = match tab {
                                    0 => characters::show(ui, &mut chars, &mut save, &saved, &mut Default::default()),
                                    1 => equipment::show(ui, &mut equip, &mut save, &mut status),
                                    2 => items::show(ui, &mut items_st, &mut save),
                                    _ => misc_tab::show(ui, &mut misc_st, &mut save),
                                };
                                assert!(!changed, "tab {tab} reported a change without input");
                            });
                        });
                    }
                    if tab != 0 {
                        break;
                    }
                }
                assert!(save.buf == before, "tab {tab} changed bytes just by being drawn");
            }
        }
    }

    #[test]
    fn the_bubble_fits_the_case() {
        let m = |ch, hp, mp, over| Mismatch { ch, hp, mp, over };
        let first = |off: &[Mismatch]| Bubble::text(off).map(|t| t.split(". ").next().unwrap().to_string());
        assert_eq!(first(&[]), None);
        assert_eq!(first(&[m(0, true, false, false), m(5, true, false, false)]).unwrap(), "Tidus and Lulu are low on HP");
        assert_eq!(first(&[m(1, true, false, false), m(0, false, true, false), m(5, true, false, false)]).unwrap(), "Yuna, Tidus and Lulu are low on HP and MP");
        assert_eq!(first(&[m(0, false, true, true)]).unwrap(), "Tidus has MP that doesn't match the maximum");
        let all: Vec<_> = (0..7).map(|c| m(c, true, true, c == 3)).collect();
        assert_eq!(first(&all).unwrap(), "Tidus, Yuna and 5 others have HP and MP that don't match the maximum");
    }

    /// Every save path fills HP and MP, for pending nodes and for damage. Looking at a hurt party
    /// doesn't make the save unsaved.
    #[test]
    fn saving_sets_hp_and_mp_to_the_maximum() {
        use ffx_core::sphere;
        let dir = std::env::temp_dir().join(format!("ffx-hp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ffx_012");
        let mut hurt = fixtures::save(fixtures::LATER);
        hurt.set_uint(22056, 4, 1).unwrap();
        hurt.finalize(true);
        std::fs::write(&path, &hurt.buf).unwrap();
        let mut app = App::empty();
        app.open(&path);
        assert!(app.session.is_some() && !app.unsaved());
        assert_eq!(app.low_hp.as_ref().map(|b| b.text.as_str()), Some("Tidus is low on HP. Saving or exporting this will restore them to their maximum values."));
        let save = &app.session.as_ref().unwrap().opened.save;
        assert_eq!(app.sphere.pending.mismatched(save).len(), 1);
        let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::node_type(save, n) == Ok(34) && sphere::activated(save, n, 3) == Ok(false)).unwrap();
        app.sphere.pending.toggle(save, node, 3);
        app.save();
        assert!(!app.unsaved(), "{}", app.status);
        app.open(&path);
        assert!(app.low_hp.is_none(), "nobody is hurt any more");
        let new = &app.session.as_ref().unwrap().opened.save;
        assert_eq!(stat_caps::mismatched(new), []);
        // Nobody else's HP or MP is touched, and nothing but HP, MP, the node and the stamp changes.
        let allowed = |i: usize| (22056..22072).contains(&i) || (22056 + 3 * 148..22072 + 3 * 148).contains(&i) || i == sphere::node_offset(node) + 1;
        let mut want = hurt.clone();
        (0..want.buf.len()).filter(|&i| allowed(i)).for_each(|i| want.buf[i] = new.buf[i]);
        want.finalize(true);
        assert!(want.buf == new.buf);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A gauge of 255, as Max Stats used to write, and an edited maximum are announced and go away on save.
    #[test]
    fn saving_corrects_wrong_overdrive_gauges() {
        let dir = std::env::temp_dir().join(format!("ffx-gauge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ffx_012");
        let clean = fixtures::save(fixtures::LATER);
        let mut odd = clean.clone();
        (0..7).for_each(|ch| stat_caps::fill(&mut odd, ch).unwrap());
        let mut want = odd.clone();
        odd.set(22085, &[255, 100]).unwrap();
        want.set(22085, &[100, 100]).unwrap();
        odd.set(22085 + 8 * 148, &[5, 255]).unwrap();
        want.set(22085 + 8 * 148, &[5, 20]).unwrap();
        odd.finalize(true);
        want.finalize(true);
        std::fs::write(&path, &odd.buf).unwrap();
        let mut app = App::empty();
        app.open(&path);
        assert!(app.session.is_some() && !app.unsaved(), "opening changes nothing");
        let note = "Tidus and Valefor have an overdrive gauge the game never uses. Saving or exporting this will correct them to known safe values.";
        assert_eq!(app.low_hp.as_ref().map(|b| b.text.as_str()), Some(note));
        app.save();
        assert!(!app.unsaved(), "{}", app.status);
        app.open(&path);
        assert!(app.low_hp.is_none());
        assert!(app.session.as_ref().unwrap().opened.save.buf == want.buf);
        std::fs::remove_dir_all(&dir).unwrap();
    }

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

    /// "CRC mismatch" is for a file that was already bad when opened, never for an edit.
    #[test]
    fn edits_show_as_unsaved_not_as_a_crc_mismatch() {
        let dir = std::env::temp_dir().join(format!("ffx-save-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ffx_012");
        std::fs::write(&path, fixtures::LATER).unwrap();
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
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A message stays beside the unsaved changes until the next edit, and the same one can come back.
    #[test]
    fn a_status_message_lasts_until_the_next_edit() {
        let (a, b) = (fixtures::save(fixtures::LATER), fixtures::save(fixtures::EARLY));
        let changes = ffx_core::changes::between(&a, &b, &[]).unwrap();
        let mut app = App::empty();
        for _ in 0..2 {
            app.status = "Save failed".into();
            app.drop_old_status(&Changes::default());
            app.drop_old_status(&Changes::default());
            assert_eq!(app.status, "Save failed");
            app.drop_old_status(&changes);
            assert_eq!(app.status, "");
        }
        app.status = "Save failed".into();
        app.drop_old_status(&changes);
        app.drop_old_status(&changes);
        assert_eq!(app.status, "Save failed");
    }

    /// Staged grid changes outlive the grid window: closing it keeps them, the main window's Save
    /// writes them.
    #[test]
    fn grid_changes_survive_closing_the_window_and_are_saved() {
        let dir = std::env::temp_dir().join(format!("ffx-grid-pending-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ffx_012");
        std::fs::write(&path, fixtures::LATER).unwrap();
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

        app.sphere.open = false;
        app.save();
        assert!(!app.unsaved(), "{}", app.status);
        assert!(app.changes().is_empty());
        let disk = Session::open(&path, None).unwrap();
        assert_eq!(ffx_core::sphere::activated(&disk.opened.save, node, yuna).unwrap(), !was);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
