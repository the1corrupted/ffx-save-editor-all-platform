//! Chapter skip window: pick one of the developers' saves as the point to move the open save to.

use crate::widgets::{ACCENT, MUTED, WARN};
use eframe::egui::{self, RichText, Ui};
use egui::scroll_area::ScrollBarVisibility;
use ffx_core::chapter::{self, Chapter};
use ffx_core::save::Save;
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
    /// Shown after a skip, until another chapter is picked.
    done: Option<String>,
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

    /// Another save was opened: the last skip's message no longer applies.
    pub fn new_save(&mut self) {
        self.done = None;
    }
}

const COLUMNS: [(&str, f32); 5] = [("", 30.0), ("Place", 190.0), ("Story", 50.0), ("Time", 50.0), ("Joined", 0.0)];

/// Draws the window. Returns the chapter to move the save to when the user asks for it.
pub fn show<'a>(ui: &mut Ui, st: &'a mut State, save: &Save) -> Option<&'a Chapter> {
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

    let mut go = false;
    egui::TopBottomPanel::bottom("chapter_actions").show_inside(ui, |ui| {
        ui.add_space(6.0);
        ui.label(RichText::new("Changes: place, story progress, story and side quest flags, opened chests, party and who has joined. Al Bhed primers and key items are added.").small());
        ui.label(RichText::new("Keeps: stats, sphere grid, equipment, items, gil, play time and names. A long jump can leave the party weak for the area.").small());
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let c = st.selected.map(|i| &st.chapters[i]);
            let label = c.map_or("Pick a chapter".to_string(), |c| format!("Move save to {}: {}", c.number, c.place()));
            go = ui.add_enabled(c.is_some() && st.done.is_none(), egui::Button::new(label)).clicked();
            match &st.done {
                Some(d) => ui.colored_label(ACCENT, d),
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
                }
            }
        });
    });
    if !go {
        return None;
    }
    st.done = Some("Moved. Use Save As with an unused slot, so your original save stays as it is.".into());
    st.selected.map(|i| &st.chapters[i])
}

/// One table cell of a fixed width, or the rest of the row if `width` is 0. Long text is cut off.
fn cell(ui: &mut Ui, width: f32, text: RichText) {
    let width = if width > 0.0 { width } else { ui.available_width() };
    ui.allocate_ui_with_layout(egui::vec2(width, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(width);
        ui.add(egui::Label::new(text).truncate().selectable(false));
    });
}
