//! Chapter skip window: pick one of the developers' saves as the point to move the open save to.

use crate::widgets::{ACCENT, MUTED, WARN};
use eframe::egui::{self, RichText, Ui};
use egui::scroll_area::ScrollBarVisibility;
use ffx_core::chapter::{self, Chapter};
use ffx_core::fields::CHARACTERS;
use ffx_core::save::Save;
use ffx_core::strength::{self, CatchUp};
use std::path::Path;

#[derive(Default)]
pub struct State {
    pub open: bool,
    /// Looked for the game's files once already.
    searched: bool,
    chapters: Vec<Chapter>,
    error: Option<String>,
    filter: String,
    selected: Option<usize>,
    /// The skip was asked for and the party is behind: asking whether to add resources.
    asking: Option<CatchUp>,
    /// Shown after a skip, until another chapter is picked.
    done: Option<&'static str>,
}

impl State {
    fn load(&mut self, path: &Path) {
        match chapter::load(path) {
            Ok(c) => {
                self.chapters = c;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Move a copy of `save` to the selected chapter, adding resources if given.
    fn skip(&mut self, save: &Save, catch_up: Option<CatchUp>) -> Option<(Save, &Chapter)> {
        let c = &self.chapters[self.selected?];
        let mut moved = save.clone();
        c.apply(&mut moved);
        if let Some(Err(e)) = catch_up.map(|g| g.give(&mut moved)) {
            self.error = Some(format!("Nothing was changed: {e}"));
            return None;
        }
        self.error = None;
        self.done = Some(DONE);
        Some((moved, c))
    }

    /// Another save was opened: the last skip's message no longer applies.
    pub fn new_save(&mut self) {
        self.done = None;
        self.asking = None;
    }
}

const DONE: &str = "Moved. Use Save As with an unused slot, so your original save stays as it is.";

const COLUMNS: [(&str, f32); 5] = [("", 30.0), ("Place", 190.0), ("Story", 50.0), ("Time", 50.0), ("Joined", 0.0)];

/// Draws the window. Returns the save moved to a chapter, and that chapter, once the user has
/// asked for it and answered whether to add resources.
pub fn show<'a>(ui: &mut Ui, st: &'a mut State, save: &Save) -> Option<(Save, &'a Chapter)> {
    if !st.searched {
        st.searched = true;
        if let Some(p) = chapter::find_archive() {
            st.load(&p);
        }
    }
    ui.label(format!("This save is at: {} (story {})", chapter::current_place(save), chapter::story(save)));
    ui.add_space(4.0);
    if st.chapters.is_empty() {
        ui.label("Chapter skip uses 110 saves that the developers left in the game's own files. It needs FFX_Data.vbf, from the data folder of the Steam version of FINAL FANTASY X/X-2 HD Remaster.");
        if st.error.is_none() {
            ui.label(RichText::new("The game wasn't found in this computer's Steam folders.").color(MUTED));
        }
        if let Some(e) = &st.error {
            ui.colored_label(WARN, e);
        }
        if ui.button("Find FFX_Data.vbf…").clicked() {
            if let Some(p) = rfd::FileDialog::new().set_title("Find FFX_Data.vbf").add_filter("Game archive", &["vbf"]).pick_file() {
                st.load(&p);
            }
        }
        return None;
    }

    if let (Some(catch_up), Some(i)) = (&st.asking, st.selected) {
        let answer = ask(ui, &st.chapters[i], catch_up)?;
        let catch_up = st.asking.take().filter(|_| matches!(answer, Answer::Add));
        return if matches!(answer, Answer::Cancel) { None } else { st.skip(save, catch_up) };
    }

    let mut go = false;
    egui::TopBottomPanel::bottom("chapter_actions").show_inside(ui, |ui| {
        ui.add_space(6.0);
        ui.label(RichText::new("Changes: place, story progress, story and side quest flags, opened chests, party and who has joined. Al Bhed primers and key items are added.").small());
        ui.label(RichText::new("Keeps: stats, sphere grid, equipment, items, gil, play time and names.").small());
        if let Some(i) = st.selected {
            ui.add_space(4.0);
            compare(ui, &st.chapters[i], save);
        }
        ui.add_space(4.0);
        if let Some(e) = &st.error {
            ui.colored_label(WARN, e);
        }
        ui.horizontal_wrapped(|ui| {
            let c = st.selected.map(|i| &st.chapters[i]);
            let label = c.map_or("Pick a chapter".to_string(), |c| format!("Chapter skip to {}: {}", c.number, c.place()));
            go = ui.add_enabled(c.is_some() && st.done.is_none(), egui::Button::new(label)).clicked();
            match &st.done {
                Some(d) => ui.colored_label(ACCENT, *d),
                None => ui.label(RichText::new("Nothing is written until you save.").small().color(MUTED)),
            };
        });
    });
    egui::CentralPanel::default().show_inside(ui, |ui| {
        ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text("Filter by place or character…").desired_width(220.0));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (title, width) in COLUMNS {
                cell(ui, width, RichText::new(title).small().color(MUTED));
            }
        });
        let filter = st.filter.trim().to_lowercase();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible).show(ui, |ui| {
            for (i, c) in st.chapters.iter().enumerate() {
                let joined = c.joined().join(", ");
                if !filter.is_empty() && !c.place().to_lowercase().contains(&filter) && !joined.to_lowercase().contains(&filter) {
                    continue;
                }
                let selected = st.selected == Some(i);
                let row = egui::Frame::new()
                    .fill(if selected { ui.visuals().selection.bg_fill } else if i % 2 == 0 { ui.visuals().faint_bg_color } else { egui::Color32::TRANSPARENT })
                    .inner_margin(egui::Margin::symmetric(0, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let texts = [c.number.to_string(), c.place().to_string(), c.story().to_string(), c.play_time(), joined.clone()];
                            for ((_, width), text) in COLUMNS.into_iter().zip(texts) {
                                let text = RichText::new(text);
                                cell(ui, width, if selected { text.color(egui::Color32::WHITE) } else { text });
                            }
                        });
                    });
                let r = ui.interact(row.response.rect, ui.id().with(("chapter", i)), egui::Sense::click()).on_hover_text(joined);
                if r.clicked() {
                    st.selected = Some(i);
                    st.done = None;
                    st.error = None;
                }
            }
        });
    });
    if !go {
        return None;
    }
    let c = &st.chapters[st.selected?];
    let catch_up = c.catch_up(save);
    if !catch_up.is_empty() {
        st.asking = Some(catch_up);
        return None;
    }
    st.skip(save, None)
}

/// The developers' party at a chapter next to the user's, so a gap shows before skipping.
fn compare(ui: &mut Ui, c: &Chapter, save: &Save) {
    let (theirs, mine) = (c.party(), strength::party(save));
    ui.label(RichText::new("Sphere grid progress: activated nodes plus unspent sphere levels").small().color(MUTED));
    egui::Grid::new("strength").num_columns(8).spacing([18.0, 2.0]).show(ui, |ui| {
        ui.label("");
        for name in &CHARACTERS[..mine.len()] {
            ui.label(RichText::new(*name).small().color(MUTED));
        }
        ui.end_row();
        ui.label("Expected here");
        for s in &theirs {
            ui.label(s.total().to_string());
        }
        ui.end_row();
        ui.label("Your party");
        for (m, t) in mine.iter().zip(&theirs) {
            let text = RichText::new(m.total().to_string());
            ui.label(if m.total() < t.total() { text.color(WARN) } else { text });
        }
        ui.end_row();
    });
}

enum Answer {
    Add,
    Skip,
    Cancel,
}

/// "Do you want to add resources?", shown in place of the list when the party is behind.
fn ask(ui: &mut Ui, c: &Chapter, catch_up: &CatchUp) -> Option<Answer> {
    ui.heading(format!("Chapter skip to {}: {}", c.number, c.place()));
    ui.add_space(4.0);
    ui.label("Your party is under-leveled for this chapter. Do you want to add sphere levels and various spheres to the inventory?");
    ui.add_space(8.0);
    let mut answer = None;
    egui::ScrollArea::vertical().max_height((ui.available_height() - 160.0).max(80.0)).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            egui::Grid::new("levels").striped(true).spacing([24.0, 4.0]).show(ui, |ui| {
                ui.strong("Sphere levels");
                ui.end_row();
                for (name, n) in CHARACTERS.iter().zip(catch_up.levels).filter(|(_, n)| *n > 0) {
                    ui.label(*name);
                    ui.label(format!("+{n}"));
                    ui.end_row();
                }
            });
            ui.add_space(50.0);
            egui::Grid::new("spheres").striped(true).spacing([24.0, 4.0]).show(ui, |ui| {
                ui.strong("Party inventory");
                ui.end_row();
                for s in &catch_up.spheres {
                    ui.label(s.name);
                    ui.label(format!("+{}", s.add));
                    ui.label(if s.lines > 1 { format!("{} lines", s.lines) } else { String::new() });
                    ui.end_row();
                }
                if catch_up.spheres.is_empty() && !catch_up.no_room.is_empty() {
                    ui.label("Nothing can be added.");
                    ui.end_row();
                } else if catch_up.spheres.is_empty() {
                    ui.label("You already have enough spheres.");
                    ui.end_row();
                }
            });
        });
    });
    ui.add_space(6.0);
    if !catch_up.no_room.is_empty() {
        let list: Vec<String> = catch_up.no_room.iter().map(|(name, n)| format!("{n} {name}")).collect();
        ui.colored_label(WARN, format!("No room in the inventory for: {}. To include them, cancel and empty some slots in the Items tab.", list.join(", ")));
    }
    ui.label(RichText::new("You spend these on the sphere grid in the game. Stats and activated nodes are not changed.").small().color(MUTED));
    if catch_up.has_extra_lines() {
        ui.colored_label(WARN, "A line holds 99, so some spheres take more than one line. Spend them before you sort the items in the game: sorting likely keeps only one line of each item, and the rest is lost.");
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (label, a) in [("Add and skip", Answer::Add), ("Skip without them", Answer::Skip), ("Cancel", Answer::Cancel)] {
            if ui.button(label).clicked() {
                answer = Some(a);
            }
        }
    });
    answer
}

/// One table cell of a fixed width, or the rest of the row if `width` is 0. Long text is cut off.
fn cell(ui: &mut Ui, width: f32, text: RichText) {
    let width = if width > 0.0 { width } else { ui.available_width() };
    ui.allocate_ui_with_layout(egui::vec2(width, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(width);
        ui.add(egui::Label::new(text).truncate().selectable(false));
    });
}
