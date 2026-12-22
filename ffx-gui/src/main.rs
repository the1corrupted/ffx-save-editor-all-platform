// Release builds on Windows are GUI programs: no console window opens behind the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! FFX Save Editor desktop app. All save logic lives in `ffx-core`; this crate only draws.
//!
//!     cargo run --release -p ffx-gui -- [save-file]

mod about;
mod chapter_window;
mod characters;
mod equipment;
mod help;
mod items;
mod misc_tab;
mod sphere_window;
mod widgets;

use eframe::egui::{self, Color32, RichText};
use ffx_core::language::{self, Language};
use ffx_core::platform::Platform;
use ffx_core::save::Save;
use ffx_core::session::Session;
use std::path::{Path, PathBuf};
use widgets::{ACCENT, MUTED, OK, WARN};

const EXPORT_TARGETS: [Platform; 5] = [Platform::Steam, Platform::Switch, Platform::Ps3, Platform::Vita, Platform::Ps2];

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
    tab: Tab,
    status: String,
    show_details: bool,
    show_about: bool,
    about: about::State,
    help: help::State,
    export_result: Option<ExportResult>,
    /// A file waiting to be opened once the user confirms discarding unsaved edits.
    pending_open: Option<PathBuf>,
    /// The main window's close was held back because of unsaved edits; asking what to do.
    confirm_close: bool,
    /// The user chose to close anyway (or saved first), so let the next close through.
    allow_close: bool,
    /// A file that opened but doesn't look like an FFX save, waiting for "Open anyway".
    suspect: Option<(Session, String)>,
    /// The save just opened has items on more than one inventory line; warn about them.
    warn_duplicates: bool,
    chars: characters::State,
    equip: equipment::State,
    items: items::State,
    misc: misc_tab::State,
    sphere: sphere_window::State,
    chapter: chapter_window::State,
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
        if let Some(p) = arg {
            a.open(Path::new(&p));
        }
        a
    }

    fn empty() -> Self {
        App {
            session: None,
            tab: Tab::Characters,
            status: "Open a save file to begin (File › Open, or drop it on the window).".into(),
            show_details: false,
            show_about: false,
            about: Default::default(),
            help: Default::default(),
            export_result: None,
            pending_open: None,
            confirm_close: false,
            allow_close: false,
            suspect: None,
            warn_duplicates: false,
            chars: Default::default(),
            equip: Default::default(),
            items: Default::default(),
            misc: Default::default(),
            sphere: Default::default(),
            chapter: Default::default(),
        }
    }

    fn request_open(&mut self, p: PathBuf) {
        if self.unsaved() {
            self.pending_open = Some(p);
        } else {
            self.open(&p);
        }
    }

    fn open(&mut self, p: &Path) {
        match Session::open(p, None) {
            Ok(s) => match s.opened.detection.suspect.clone() {
                Some(why) => {
                    self.status = format!("{} doesn't look like a Final Fantasy X save", p.display());
                    self.suspect = Some((s, why));
                }
                None => self.show_session(s),
            },
            Err(e) => self.status = format!("Could not open {}: {e}", p.display()),
        }
    }

    fn show_session(&mut self, s: Session) {
        self.status = format!("Opened {} as {}", s.path.display(), s.opened.platform.name());
        self.warn_duplicates = !items::duplicate_list(&s.opened.save).is_empty();
        self.session = Some(s);
        self.chars = Default::default();
        self.equip = Default::default();
        self.items = Default::default();
        let open = self.sphere.open;
        self.sphere = Default::default();
        self.sphere.open = open;
        self.chapter.new_save();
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

    /// Put every staged edit into the save, so Save, Save As and Export write all of it.
    /// On failure nothing is written and the reason is returned.
    fn commit_staged(&mut self) -> Result<(), String> {
        let Some(s) = self.session.as_mut() else { return Ok(()) };
        if characters::commit_name(&self.chars, &mut s.opened.save) {
            s.dirty = true;
        }
        match self.sphere.pending.apply(&mut s.opened.save) {
            Ok(changed) => s.dirty |= changed,
            Err(e) => return Err(format!("could not apply the pending sphere grid changes: {e}")),
        }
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
        if let Err(e) = self.commit_staged() {
            self.status = format!("Save failed, nothing written: {e}");
            return;
        }
        if let Some(s) = self.session.as_mut() {
            self.status = match s.save() {
                Ok(m) => m.join(" · "),
                Err(e) => format!("Save failed: {e}"),
            };
            self.chars.reload_name();
        }
    }

    fn save_as(&mut self) {
        if let Err(e) = self.commit_staged() {
            self.status = format!("Save failed, nothing written: {e}");
            return;
        }
        let Some(s) = self.session.as_mut() else { return };
        let mut d = rfd::FileDialog::new().set_title("Save as");
        if let Some(dir) = s.path.parent() {
            d = d.set_directory(dir);
        }
        if let Some(name) = s.path.file_name().and_then(|n| n.to_str()) {
            d = d.set_file_name(name);
        }
        if let Some(p) = d.save_file() {
            self.status = match s.save_as(&p) {
                Ok(m) => m.join(" · "),
                Err(e) => format!("Save failed: {e}"),
            };
            self.chars.reload_name();
        }
    }

    fn export(&mut self, target: Platform) {
        if let Err(e) = self.commit_staged() {
            self.status = format!("Export failed, nothing written: {e}");
            return;
        }
        let Some(s) = self.session.as_mut() else { return };
        if target == s.opened.platform {
            self.status = "That is the platform this save is already in. Use Save instead.".into();
            return;
        }
        // Apply the Java stamp first so the export carries the current edits (same as Save).
        let _ = s.render();
        self.chars.reload_name();
        let ex = match s.export(target) {
            Ok(ex) => ex,
            Err(e) => {
                self.status = format!("Export failed: {e}");
                return;
            }
        };
        let mut d = rfd::FileDialog::new().set_title(format!("Export for {}", target.name())).set_file_name(ex.file_name);
        if let Some(dir) = s.path.parent() {
            d = d.set_directory(dir);
        }
        let Some(out) = d.save_file() else { return };
        if out == s.path {
            self.status = "Refusing to overwrite the open file with an export.".into();
            return;
        }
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
        let (mut skip, mut close) = (None, false);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("chapter_skip"),
            egui::ViewportBuilder::default().with_title("Chapter Skip").with_inner_size([860.0, 640.0]).with_min_inner_size([560.0, 360.0]),
            |ctx, _class| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    if let Some((moved, c)) = chapter_window::show(ui, st, save) {
                        skip = Some((moved, format!("Moved to {} (story {}). Nothing is written until you save.", c.place(), c.story())));
                    }
                });
                close = ctx.input(|i| i.viewport().close_requested());
            },
        );
        if let (Some((moved, status)), Some(s)) = (skip, self.session.as_mut()) {
            s.opened.save = moved;
            self.sphere.pending = pending;
            s.dirty = true;
            self.status = status;
        }
        if close {
            self.chapter.open = false;
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        // One row each for the app and its files, the open save, and what to edit in it.
        ui.horizontal(|ui| {
            self.bar_buttons(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("About").on_hover_text("Version, licence and third-party notices").clicked() {
                    self.show_about = !self.show_about;
                }
            });
        });
        if self.session.is_some() {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| self.bar_file(ui));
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
                    let r = if selected { r } else { r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("Open the {n} tab")) };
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
            if let Some(p) = rfd::FileDialog::new().set_title("Open FFX save").pick_file() {
                self.request_open(p);
            }
        }
        let has = self.session.is_some();
        let dirty = self.unsaved();
        if ui.add_enabled(has && dirty, egui::Button::new("Save")).on_hover_text("Ctrl+S. Saves every edit, including pending sphere grid changes. A .bak of the original is kept the first time.").clicked() {
            self.save();
        }
        if ui.add_enabled(has, egui::Button::new("Save As…")).clicked() {
            self.save_as();
        }
        ui.add_enabled_ui(has, |ui| {
            ui.menu_button("Export", |ui| {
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
        if ui.button("Help").on_hover_text("How the editor behaves, tab by tab").clicked() {
            self.help.toggle(if has { self.tab.name() } else { help::FILES });
        }
    }

    /// The editors with a window of their own, at the right end of the tab row. If the row is too
    /// narrow for that they follow the tabs instead.
    fn bar_tools(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.session.as_ref() else { return };
        let grid = ffx_core::sphere::Grid::read(&s.opened.save).unwrap_or(ffx_core::sphere::Grid::Original);
        let (mut label, mut tip) = if grid.is_international() {
            (format!("Sphere Grid ({})", grid.name()), "International / HD Remaster grid. Opens the node editor in its own window.".to_string())
        } else {
            ("Sphere Grid (Original)".to_string(), "First PS2 release grid. Opens the map editor in its own window.".to_string())
        };
        // The grid's staged changes outlive its window, so say so here while they wait.
        let pending = self.sphere.pending.len();
        if pending > 0 {
            label.push_str(&format!(" · {pending} pending"));
            tip.push_str("\nPending grid changes are kept when that window is closed. Save writes them too.");
        }
        const CHAPTER: &str = "Chapter Skip";
        let width = |text: &str| {
            let text = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
            text.size().x + 2.0 * ui.spacing().button_padding.x
        };
        let need = width(&label) + ui.spacing().item_spacing.x + width(CHAPTER);
        let spare = ui.available_size_before_wrap().x - need;
        if spare > 0.0 {
            ui.add_space(spare.floor());
        }
        let b = egui::Button::new(RichText::new(label).color(if grid.is_international() { ACCENT } else { OK }));
        if ui.add(b).on_hover_text(tip).clicked() {
            self.sphere.open = !self.sphere.open;
        }
        if ui.button(CHAPTER).on_hover_text("Move this save to another point of the story. Opens in its own window.").clicked() {
            self.chapter.open = !self.chapter.open;
        }
    }

    /// The pill for the state of the save: text, color, tooltip. Any edit leaves the stored CRC out of
    /// date until Save recomputes it, which is no fault, so the CRC only shows for a file as it is on
    /// disk.
    fn save_state(&self) -> Option<(&'static str, Color32, String)> {
        let s = self.session.as_ref()?;
        if self.unsaved() {
            return Some(("Unsaved", WARN, "Nothing is written until you save.".to_string()));
        }
        if !s.opened.container.format.has_crc() {
            return None;
        }
        let (stored, _) = s.opened.save.stored_crc();
        let computed = s.opened.save.computed_crc();
        let (txt, color) = if stored == computed { ("CRC ok", OK) } else { ("CRC mismatch", WARN) };
        Some((txt, color, format!("stored {stored:#06X}, computed {computed:#06X}\nSaving recomputes it.")))
    }

    /// The open file: its name, status pills, Details and Revert, then its language.
    fn bar_file(&mut self, ui: &mut egui::Ui) {
        let state = self.save_state();
        let Some(s) = self.session.as_mut() else { return };
        let name = s.path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        // A long name is cut short, so the rest of the row (up to about 800 points) still fits.
        let room = (ui.available_width() - 800.0).clamp(80.0, 420.0);
        let name = egui::WidgetText::from(RichText::new(name).color(MUTED)).into_galley(ui, Some(egui::TextWrapMode::Truncate), room, egui::TextStyle::Body);
        ui.label(name).on_hover_text(s.path.display().to_string());
        let p = s.opened.platform;
        pill(ui, p.name(), if p.verified() { OK } else { WARN }).on_hover_text(if p.verified() { "Layout verified against real saves" } else { p.verification_note() });
        if let Some((txt, color, tip)) = state {
            pill(ui, txt, color).on_hover_text(tip);
        }
        if ui.button("Details").clicked() {
            self.show_details = !self.show_details;
        }
        let revert = ui.button("Revert").on_hover_text("Reload the file from disk, dropping unsaved edits").clicked();
        ui.separator();
        language_picker(ui, s);
        if revert {
            let p = s.path.clone();
            self.open(&p);
        }
    }
}

/// The save's detected language, and a box to pick the one to write.
fn language_picker(ui: &mut egui::Ui, s: &mut Session) {
    let ps2 = s.opened.platform == Platform::Ps2;
    let detected = language::stored_name(&s.opened.save);
    ui.label(RichText::new(format!("Detected language: {detected}")).color(MUTED))
        .on_hover_text(widgets::offset_tip(language::LANGUAGE_OFFSET, 1));
    let label = |l: Language| if l.verified() { l.name().to_string() } else { format!("{} (unverified)", l.name()) };
    let current = s.language.map_or("Leave as it is".to_string(), label);
    let r = egui::ComboBox::from_id_salt("save_language").selected_text(format!("{}: {current}", if ps2 { "Export as" } else { "Save as" })).width(130.0).height(300.0).show_ui(ui, |ui| {
        for l in Language::ALL {
            ui.selectable_value(&mut s.language, Some(l), label(l));
        }
    });
    let mut tip = "Pick the language your game is set to. If they differ, the game resets the characters' names when it loads the save. This doesn't change the language the game is shown in.".to_string();
    if ps2 {
        tip.push_str("\nPS2 saves: only used by Export.");
    }
    r.response.on_hover_text(tip);
}

/// The status message on one line. One that doesn't fit loses its middle, which is where a long path
/// sits, and shows in full on hover.
fn status_line(ui: &mut egui::Ui, status: &str) {
    let room = ui.available_width();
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
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new("Saving applies the Java editor's stamp: byte 16384 = 0xFE, \"Edited by FFXSE\" at 32, fresh CRC").small().color(MUTED));
                // The message gets the room that is left.
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| status_line(ui, &self.status));
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let Some(s) = self.session.as_mut() else {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new("Drop a Final Fantasy X save here, or use Open…").size(18.0).color(MUTED));
                });
                return;
            };
            let save = &mut s.opened.save;
            let changed = match self.tab {
                Tab::Characters => characters::show(ui, &mut self.chars, save),
                Tab::Equipment => equipment::show(ui, &mut self.equip, save, &mut self.status),
                Tab::Items => items::show(ui, &mut self.items, save),
                Tab::Misc => misc_tab::show(ui, &mut self.misc, save),
            };
            s.dirty |= changed;
        });

        if self.sphere.open {
            let unsaved = self.unsaved();
            if let Some(s) = self.session.as_mut() {
                let grid = ffx_core::sphere::Grid::read(&s.opened.save).unwrap_or(ffx_core::sphere::Grid::Original);
                let st = &mut self.sphere;
                st.unsaved = unsaved;
                ctx.show_viewport_immediate(
                    egui::ViewportId::from_hash_of("sphere_grid"),
                    egui::ViewportBuilder::default().with_title(format!("Sphere Grid ({})", grid.name())).with_inner_size([1300.0, 900.0]),
                    |ctx, _class| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            s.dirty |= sphere_window::show(ui, st, &mut s.opened.save);
                        });
                        if ctx.input(|i| i.viewport().close_requested()) {
                            st.open = false;
                        }
                    },
                );
            } else {
                self.sphere.open = false;
            }
            if std::mem::take(&mut self.sphere.save_requested) {
                self.save();
                self.sphere.save_msg = self.status.clone();
                self.sphere.save_failed = self.unsaved();
            }
        }

        if self.chapter.open {
            self.chapter_window(ctx);
        }

        if self.show_about {
            // Its own OS window, like the sphere grid editor. The Windows release is a single .exe,
            // so the licence texts travel inside it.
            let mut close = false;
            let about = &mut self.about;
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("about"),
                egui::ViewportBuilder::default().with_title("About FFX Save Editor").with_inner_size([680.0, 560.0]).with_min_inner_size([400.0, 300.0]),
                |ctx, _class| {
                    egui::CentralPanel::default().show(ctx, |ui| about::show(ui, about));
                    if ctx.input(|i| i.viewport().close_requested()) {
                        close = true;
                    }
                },
            );
            if close {
                self.show_about = false;
            }
        }

        if self.help.open {
            // Its own OS window, like About, so it can stay beside the editor.
            let help = &mut self.help;
            ctx.show_viewport_immediate(
                egui::ViewportId::from_hash_of("help"),
                egui::ViewportBuilder::default().with_title("FFX Save Editor Help").with_inner_size([720.0, 480.0]).with_min_inner_size([460.0, 300.0]),
                |ctx, _class| {
                    egui::CentralPanel::default().show(ctx, |ui| help::show(ui, help));
                    if ctx.input(|i| i.viewport().close_requested()) {
                        help.open = false;
                    }
                },
            );
        }

        if self.show_details {
            if let Some(s) = self.session.as_ref() {
                // Its own OS window, like About and the sphere grid editor.
                let o = &s.opened;
                let mut close = false;
                ctx.show_viewport_immediate(
                    egui::ViewportId::from_hash_of("details"),
                    egui::ViewportBuilder::default().with_title(format!("File details: {}", s.path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default())).with_inner_size([560.0, 420.0]).with_min_inner_size([320.0, 200.0]),
                    |ctx, _class| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                                ui.label(format!("Platform: {}", o.platform.name()));
                                ui.label(format!("Layout: {:?}", o.container.format));
                                if !o.platform.verified() {
                                    ui.colored_label(WARN, o.platform.verification_note());
                                }
                                ui.separator();
                                ui.label(RichText::new("Detection checks").strong());
                                for c in &o.detection.checks {
                                    let (m, col) = if c.ok { ("✔", OK) } else { ("–", MUTED) };
                                    ui.horizontal_wrapped(|ui| {
                                        ui.colored_label(col, m);
                                        ui.label(format!("{}: {}", c.name, c.detail));
                                    });
                                }
                                for w in &o.detection.warnings {
                                    ui.colored_label(WARN, w);
                                }
                            });
                        });
                        if ctx.input(|i| i.viewport().close_requested()) {
                            close = true;
                        }
                    },
                );
                if close {
                    self.show_details = false;
                }
            } else {
                self.show_details = false;
            }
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
            egui::Window::new("This doesn't look like a Final Fantasy X save").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
                ui.set_max_width(460.0);
                ui.label(RichText::new(&name).strong());
                ui.label(why);
                ui.label(RichText::new("Nothing has been changed. If you open it anyway, the editor may show nonsense values, and saving would overwrite the file (a .bak copy is kept).").color(MUTED));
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
                egui::Window::new("This inventory isn't right").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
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
            egui::Window::new("Unsaved changes").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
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

    /// Drawing a tab must never change the save: only clicks and typing may write bytes.
    #[test]
    fn drawing_every_tab_leaves_the_save_untouched() {
        for fixture in [&include_bytes!("../../ffx-core/tests/fixtures/ffx_000.work")[..], &include_bytes!("../../ffx-core/tests/fixtures/ffx_012")[..]] {
            let mut save = Save::from_bytes(&fixture[..25848]).unwrap();
            let before = save.buf.clone();
            let ctx = egui::Context::default();
            let mut chars = characters::State::default();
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
                                    0 => characters::show(ui, &mut chars, &mut save),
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

    /// Chapter skip suggests changing the sphere grid first, so changes that aren't saved yet count.
    #[test]
    fn chapter_skip_counts_pending_grid_changes() {
        use ffx_core::{sphere, strength};
        let save = Save::from_bytes(&include_bytes!("../../ffx-core/tests/fixtures/ffx_000.work")[..25848]).unwrap();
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
        std::fs::write(&path, include_bytes!("../../ffx-core/tests/fixtures/ffx_012")).unwrap();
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

    /// Staged grid changes outlive the grid window: closing it keeps them, the main window's Save
    /// writes them.
    #[test]
    fn grid_changes_survive_closing_the_window_and_are_saved() {
        let dir = std::env::temp_dir().join(format!("ffx-grid-pending-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ffx_012");
        std::fs::write(&path, include_bytes!("../../ffx-core/tests/fixtures/ffx_012")).unwrap();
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
        app.sphere.open = true;
        draw(&mut app);
        let save = &app.session.as_ref().unwrap().opened.save;
        let was = ffx_core::sphere::activated(save, node, yuna).unwrap();
        app.sphere.pending.toggle(save, node, yuna);

        app.sphere.open = false;
        app.sphere.open = true;
        draw(&mut app);
        assert_eq!(app.sphere.pending.len(), 1, "reopening the window picks up where it was left");
        assert!(app.unsaved(), "quitting would ask first");

        app.sphere.open = false;
        app.save();
        assert!(!app.unsaved(), "{}", app.status);
        let disk = Session::open(&path, None).unwrap();
        assert_eq!(ffx_core::sphere::activated(&disk.opened.save, node, yuna).unwrap(), !was);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
