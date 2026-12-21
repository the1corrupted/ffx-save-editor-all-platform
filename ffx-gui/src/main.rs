// Release builds on Windows are GUI programs: no console window opens behind the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! FFX Save Editor desktop app. All save logic lives in `ffx-core`; this crate only draws.
//!
//!     cargo run --release -p ffx-gui -- [save-file]

mod characters;
mod equipment;
mod items;
mod misc_tab;
mod sphere_window;
mod widgets;

use eframe::egui::{self, Color32, RichText};
use ffx_core::platform::Platform;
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
    export_result: Option<ExportResult>,
    /// A file waiting to be opened once the user confirms discarding unsaved edits.
    pending_open: Option<PathBuf>,
    chars: characters::State,
    equip: equipment::State,
    items: items::State,
    misc: misc_tab::State,
    sphere: sphere_window::State,
}

impl App {
    fn new(cc: &eframe::CreationContext, arg: Option<String>) -> Self {
        style(&cc.egui_ctx);
        let mut a = App {
            session: None,
            tab: Tab::Characters,
            status: "Open a save file to begin (File › Open, or drop it on the window).".into(),
            show_details: false,
            export_result: None,
            pending_open: None,
            chars: Default::default(),
            equip: Default::default(),
            items: Default::default(),
            misc: Default::default(),
            sphere: Default::default(),
        };
        if let Some(p) = arg {
            a.open(Path::new(&p));
        }
        a
    }

    fn request_open(&mut self, p: PathBuf) {
        if self.session.as_ref().is_some_and(|s| s.dirty) {
            self.pending_open = Some(p);
        } else {
            self.open(&p);
        }
    }

    fn open(&mut self, p: &Path) {
        match Session::open(p, None) {
            Ok(s) => {
                self.status = format!("Opened {} as {}", p.display(), s.opened.platform.name());
                self.session = Some(s);
                self.chars = Default::default();
                self.equip = Default::default();
                self.items = Default::default();
                let open = self.sphere.open;
                self.sphere = Default::default();
                self.sphere.open = open;
            }
            Err(e) => self.status = format!("Could not open {}: {e}", p.display()),
        }
    }

    fn save(&mut self) {
        if let Some(s) = self.session.as_mut() {
            self.status = match s.save() {
                Ok(m) => m.join(" · "),
                Err(e) => format!("Save failed: {e}"),
            };
        }
    }

    fn save_as(&mut self) {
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
                Ok(()) => format!("Saved {}", p.display()),
                Err(e) => format!("Save failed: {e}"),
            };
        }
    }

    fn export(&mut self, target: Platform) {
        let Some(s) = self.session.as_mut() else { return };
        if target == s.opened.platform {
            self.status = "That is the platform this save is already in. Use Save instead.".into();
            return;
        }
        // Apply the Java stamp first so the export carries the current edits (same as Save).
        let _ = s.render();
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

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        // Wide window: buttons on the left, file status on the right of one row. Narrow window:
        // the status moves to its own row, and both rows wrap instead of overlapping.
        let wide = ui.available_width() >= 1120.0;
        if wide {
            ui.horizontal(|ui| {
                self.bar_buttons(ui);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.bar_status(ui, true));
            });
        } else {
            ui.horizontal_wrapped(|ui| self.bar_buttons(ui));
            if self.session.is_some() {
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| self.bar_status(ui, false));
            }
        }
        ui.add_space(6.0);
        if self.session.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (t, n) in [(Tab::Characters, "Characters"), (Tab::Equipment, "Equipment"), (Tab::Items, "Items"), (Tab::Misc, "Misc / Flags")] {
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
        let dirty = self.session.as_ref().is_some_and(|s| s.dirty);
        if ui.add_enabled(has && dirty, egui::Button::new("Save")).on_hover_text("Ctrl+S. A .bak of the original is kept the first time.").clicked() {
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
        if let Some(s) = self.session.as_ref() {
            let grid = ffx_core::sphere::Grid::read(&s.opened.save).unwrap_or(ffx_core::sphere::Grid::Original);
            let (label, tip) = if grid.is_international() {
                (format!("Sphere Grid ({})", grid.name()), "International / HD Remaster grid. Opens the node editor in its own window.")
            } else {
                ("Sphere Grid (Original)".to_string(), "First PS2 release grid. Opens the map editor in its own window.")
            };
            let b = egui::Button::new(RichText::new(label).color(if grid.is_international() { ACCENT } else { OK }));
            if ui.add(b).on_hover_text(tip).clicked() {
                self.sphere.open = !self.sphere.open;
            }
        }
        if ui.add_enabled(has, egui::Button::new("Revert")).on_hover_text("Reload the file from disk, dropping unsaved edits").clicked() {
            if let Some(p) = self.session.as_ref().map(|s| s.path.clone()) {
                self.open(&p);
            }
        }
    }

    /// File name and status pills. `rtl`: drawn into a right-to-left layout, so in reverse order.
    fn bar_status(&mut self, ui: &mut egui::Ui, rtl: bool) {
        let Some(s) = self.session.as_ref() else { return };
        let mut items: Vec<Box<dyn FnOnce(&mut egui::Ui) -> bool>> = Vec::new();
        let name = s.path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let full = s.path.display().to_string();
        items.push(Box::new(move |ui| {
            ui.label(RichText::new(name).color(MUTED)).on_hover_text(full);
            false
        }));
        if s.dirty {
            items.push(Box::new(|ui| {
                pill(ui, "unsaved", WARN);
                false
            }));
        }
        let p = s.opened.platform;
        items.push(Box::new(move |ui| {
            pill(ui, p.name(), if p.verified() { OK } else { WARN }).on_hover_text(if p.verified() {
                "Layout verified against real saves".to_string()
            } else {
                p.verification_note().to_string()
            });
            false
        }));
        if s.opened.container.format.has_crc() {
            let (stored, _) = s.opened.save.stored_crc();
            let computed = s.opened.save.computed_crc();
            items.push(Box::new(move |ui| {
                let (txt, c) = if stored == computed { ("CRC ok", OK) } else { ("CRC mismatch", WARN) };
                pill(ui, txt, c).on_hover_text(format!("stored {stored:#06X}, computed {computed:#06X}\nSaving recomputes it."));
                false
            }));
        }
        items.push(Box::new(|ui| ui.button("Details").clicked()));
        if rtl {
            items.reverse();
        }
        for f in items {
            if f(ui) {
                self.show_details = !self.show_details;
            }
        }
    }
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

        egui::TopBottomPanel::top("top").show(ctx, |ui| self.top_bar(ui));
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&self.status).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new("Saving applies the Java editor's stamp: byte 16384 = 0xFE, key block at 32, fresh CRC").small().color(MUTED));
                });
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
            if let Some(s) = self.session.as_mut() {
                let grid = ffx_core::sphere::Grid::read(&s.opened.save).unwrap_or(ffx_core::sphere::Grid::Original);
                let st = &mut self.sphere;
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
        }

        if self.show_details {
            if let Some(s) = self.session.as_ref() {
                let o = &s.opened;
                egui::Window::new("File details").open(&mut self.show_details).resizable(true).show(ctx, |ui| {
                    ui.label(format!("Platform: {}", o.platform.name()));
                    ui.label(format!("Layout: {:?}", o.container.format));
                    if !o.platform.verified() {
                        ui.colored_label(WARN, o.platform.verification_note());
                    }
                    ui.separator();
                    ui.label(RichText::new("Detection checks").strong());
                    for c in &o.detection.checks {
                        let (m, col) = if c.ok { ("✔", OK) } else { ("–", MUTED) };
                        ui.horizontal(|ui| {
                            ui.colored_label(col, m);
                            ui.label(format!("{}: {}", c.name, c.detail));
                        });
                    }
                    for w in &o.detection.warnings {
                        ui.colored_label(WARN, w);
                    }
                });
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

fn main() -> eframe::Result<()> {
    let arg = std::env::args().nth(1);
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 800.0]).with_min_inner_size([900.0, 600.0]).with_title("FFX Save Editor"),
        ..Default::default()
    };
    eframe::run_native("FFX Save Editor", opts, Box::new(move |cc| Ok(Box::new(App::new(cc, arg.clone())))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffx_core::save::Save;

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
}
