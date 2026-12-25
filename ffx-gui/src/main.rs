// Release builds on Windows are GUI programs: no console window opens behind the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

//! FFX Save Editor desktop app. All save logic lives in `ffx-core`; this crate only draws.
//!
//!     cargo run --release -p ffx-gui -- [save-file]
//!
//! This file has the app's state and what happens in each frame (`App::frame`). `docs/DEVELOPMENT.md` says which
//! module does the rest.

mod about;
mod blitzball_window;
mod chapter_window;
mod characters;
mod details_window;
mod equipment;
mod extra_windows;
mod files;
mod first_screen;
mod help;
mod history;
mod items;
mod languages;
mod low_hp_note;
mod misc_tab;
mod questions;
mod save_check;
mod sphere_window;
mod startup;
mod status_bar;
mod top_bar;
mod unmapped_view;
mod warnings;
mod widgets;

#[cfg(test)]
mod fixtures;
#[cfg(test)]
mod history_endurance;
#[cfg(test)]
mod history_stress;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod memory_tests;
#[cfg(test)]
mod text_tests;
#[cfg(test)]
mod translate_tests;
#[cfg(test)]
mod write_tests;

use eframe::egui;
use ffx_core::changes::Changes;
use ffx_core::copying::Source;
use ffx_core::platform::Platform;
use ffx_core::session::Session;
use ffx_core::sphere::Grid;
use ffx_core::translate::{msg, tr};
use files::ExportResult;
use history::{History, Move, Snapshot};
use low_hp_note::Bubble;
use save_check::Write;
use std::path::{Path, PathBuf};

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Characters,
    Equipment,
    Items,
    Misc,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Characters, Tab::Equipment, Tab::Items, Tab::Misc];

    /// Shown on the tab.
    fn name(self) -> &'static str {
        tr(self.title())
    }

    /// The name in English, which is also the title of the tab's Help topic.
    fn title(self) -> &'static str {
        match self {
            Tab::Characters => msg!("Characters"),
            Tab::Equipment => msg!("Equipment"),
            Tab::Items => msg!("Items"),
            Tab::Misc => msg!("Misc / Flags"),
        }
    }
}

/// A folder where every save number that the game lists is taken.
struct FullFolder {
    path: PathBuf,
    /// Save As found it, which can still replace a file or go to another folder.
    save_as: bool,
}

/// A save to open in place of the one that is open.
#[derive(Clone)]
enum ToOpen {
    File(PathBuf),
    /// A new save, which isn't written before the user has confirmed.
    New(NewSave),
}

/// What the menu for a new save offers.
#[derive(Clone)]
enum NewSave {
    /// At the first point of Chapter Skip.
    Game(Grid),
    /// A New Game+ from the save in this file, as it was last saved.
    Plus(PathBuf, Platform),
}

/// Everything the app keeps between frames. The modules named after a part of the window or a job add their methods.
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
    /// A new save has no free number in this folder; warning about it.
    full_folder: Option<FullFolder>,
    history: History,
    /// Undo and redo asked for in the last frame.
    moves: Vec<Move>,
    /// What to call the edit made in this frame, if the button's own label won't do.
    edit_name: Option<String>,
    /// What to open once the user confirms discarding unsaved edits.
    pending_open: Option<ToOpen>,
    /// The save to make a New Game+ from, while a note says what that resets.
    plus_note: Option<NewSave>,
    /// The main window's close was held back because of unsaved edits; asking what to do.
    confirm_close: bool,
    /// The user chose to close anyway (or saved first), so let the next close through.
    allow_close: bool,
    /// Asking before a save with yellow warnings is written.
    save_check: save_check::State,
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

impl App {
    fn new(cc: &eframe::CreationContext, arg: Option<String>) -> Self {
        startup::style(&cc.egui_ctx);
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
            full_folder: None,
            history: Default::default(),
            moves: vec![],
            edit_name: None,
            pending_open: None,
            plus_note: None,
            confirm_close: false,
            allow_close: false,
            save_check: Default::default(),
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
        s.dirty = to.save.buf != s.saved.buf || s.changed_by_opening();
        s.opened.save = to.save;
        s.language = to.language;
        self.sphere.restore(&s.opened.save, to.pending);
        self.chars.mode_counts = to.counts;
        self.chars.reload_name();
        self.chapter.new_save();
        self.blitz.clear_message();
        self.items.clear_message();
        self.status = if m == Move::Undo { tr!("Undone: {what}", what = name.title) } else { tr!("Redone: {what}", what = name.title) };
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
            Err(e) => self.status = tr!("Could not clone it: {why}", why = e),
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
            self.request_write(ctx, Write::Save);
        }
        self.hold_close(ctx);

        egui::TopBottomPanel::top("top").show(ctx, |ui| self.top_bar(ui));
        let changes = self.changes();
        self.drop_old_status(&changes);
        egui::TopBottomPanel::bottom("status").exact_height(26.0).show(ctx, |ui| self.status_bar(ui, &changes));

        egui::CentralPanel::default().show(ctx, |ui| self.tab_contents(ui));

        self.extra_windows(ctx, &changes);
        self.questions(ctx);
    }

    /// What is under the top bar: the open tab, or the first screen while no save is open.
    fn tab_contents(&mut self, ui: &mut egui::Ui) {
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
                let shown = self.sphere.pending.shown(save);
                misc_tab::show(ui, &mut self.misc, save, &shown, saved)
            }
        };
        s.dirty |= changed;
    }
}

fn main() {
    startup::run();
}

#[cfg(test)]
mod tests {
    use super::*;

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
                                    _ => misc_tab::show(ui, &mut misc_st, &mut save, &saved, &saved),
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
