//! Chapter skip window: pick a point of the story to move the open save to.

use crate::widgets::{ACCENT, MUTED, OK, WARN};
use eframe::egui::{self, RichText, Ui};
use egui::scroll_area::ScrollBarVisibility;
use ffx_core::auto_build::Build;
use ffx_core::chapter::{self, Chapter};
use ffx_core::edit::CHARACTERS;
use ffx_core::save::Save;
use ffx_core::strength::{self, CatchUp};

#[derive(Default)]
pub struct State {
    pub open: bool,
    /// Filled when the window is first shown.
    chapters: Vec<Chapter>,
    error: Option<String>,
    filter: String,
    selected: Option<usize>,
    /// The list was scrolled to the save's own chapter since the window or the save was opened.
    scrolled: bool,
    /// The skip was asked for and the party is behind: asking whether to add resources, or to have
    /// the levels spent on the grid.
    asking: Option<(CatchUp, Build)>,
    /// Shown after a skip, until another chapter is picked.
    done: Option<String>,
}

/// The save moved to a chapter.
pub struct Skip<'a> {
    pub save: Save,
    pub chapter: &'a Chapter,
    /// Auto-build's changes to the grid. They aren't in `save`: they belong with the pending changes.
    pub build: Option<Build>,
}

impl State {
    /// Move a copy of `save` to the selected chapter, with what the user chose to add.
    fn skip(&mut self, save: &Save, extra: Extra) -> Option<Skip<'_>> {
        let i = self.selected?;
        let c = &self.chapters[i];
        let mut moved = save.clone();
        c.apply(&mut moved);
        let build = match extra {
            Extra::None => Ok(None),
            Extra::Resources(catch_up) => catch_up.give(&mut moved).map(|_| None),
            // Worked out again, as the save may have been edited since the question came up.
            Extra::Build => c.auto_build(&moved).map(Some),
        };
        let build = match build {
            Ok(b) => b,
            Err(e) => {
                self.error = Some(format!("Nothing was changed: {e}"));
                return None;
            }
        };
        self.error = None;
        let mut done = String::from(if build.is_some() { DONE_BUILT } else { DONE });
        if let Some(note) = c.missing_names(&moved) {
            done = format!("{done} {note}");
        }
        self.done = Some(done);
        // Nothing stays selected, so the row turns green: the save is there now.
        self.selected = None;
        Some(Skip { save: moved, chapter: &self.chapters[i], build })
    }

    /// Another save was opened: the last skip's message no longer applies.
    pub fn new_save(&mut self) {
        self.done = None;
        self.asking = None;
        self.scrolled = false;
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.scrolled = false;
    }
}

const DONE: &str = "Moved. Use Save As with an unused slot, so your original save stays as it is.";
const DONE_BUILT: &str = "Moved. The new nodes are pending in the Sphere Grid window until you save. Use Save As with an unused slot, so your original save stays as it is.";

const COLUMNS: [(&str, f32); 5] = [("", 30.0), ("Place", 260.0), ("Story", 50.0), ("Time", 50.0), ("Joined", 0.0)];

/// Draws the window. Returns the save moved to a chapter once the user has asked for it and answered
/// whether to add resources.
pub fn show<'a>(ui: &mut Ui, st: &'a mut State, save: &Save) -> Option<Skip<'a>> {
    if st.chapters.is_empty() {
        st.chapters = chapter::all();
    }
    let here = chapter::closest(&st.chapters, save);
    ui.horizontal(|ui| {
        ui.label(format!("This save is at: {} (story {})", chapter::current_place(save), chapter::story(save)));
        if let Some(i) = here {
            ui.colored_label(OK, format!("Closest chapter: {}", st.chapters[i].number))
                .on_hover_text("A guess from the save's story progress, room and flags: the last chapter it has reached.");
        }
    });
    ui.add_space(4.0);
    if let (Some((catch_up, build)), Some(i)) = (&st.asking, st.selected) {
        let answer = ask(ui, &st.chapters[i], catch_up, build)?;
        let (catch_up, _) = st.asking.take()?;
        let extra = match answer {
            Answer::Add => Extra::Resources(catch_up),
            Answer::Build => Extra::Build,
            Answer::Skip => Extra::None,
            Answer::Cancel => return None,
        };
        return st.skip(save, extra);
    }

    let mut go = false;
    egui::TopBottomPanel::bottom("chapter_actions").show_inside(ui, |ui| {
        ui.add_space(6.0);
        ui.label(RichText::new("Changes: place, story progress, story and side quest flags, opened chests, party and who has joined. Al Bhed primers and key items are added.").small());
        ui.label(RichText::new("Keeps: stats, sphere grid, equipment, items, gil, play time and names. Rikku and Shiva are \"????\" until the story names them, unless you renamed them.").small());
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
            if let Some(d) = &st.done {
                ui.colored_label(ACCENT, d);
            }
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
                let is_here = here == Some(i);
                let row = egui::Frame::new()
                    .fill(if selected { ui.visuals().selection.bg_fill } else if is_here { OK.gamma_multiply(0.3) } else if i % 2 == 0 { ui.visuals().faint_bg_color } else { egui::Color32::TRANSPARENT })
                    .inner_margin(egui::Margin::symmetric(0, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let texts = [c.number.to_string(), c.place().to_string(), c.story().to_string(), c.play_time(), joined.clone()];
                            for ((title, width), text) in COLUMNS.into_iter().zip(texts) {
                                let text = RichText::new(text);
                                let text = if selected || is_here { text.color(egui::Color32::WHITE) } else { text };
                                if is_here && title == "Place" {
                                    let mark = RichText::new("You are here").strong().color(if selected { egui::Color32::WHITE } else { OK });
                                    in_cell(ui, width, |ui| {
                                        ui.add(egui::Label::new(text).selectable(false));
                                        ui.add(egui::Label::new(mark).selectable(false));
                                    });
                                } else {
                                    cell(ui, width, text);
                                }
                            }
                        });
                    });
                let r = ui.interact(row.response.rect, ui.id().with(("chapter", i)), egui::Sense::click()).on_hover_text(joined);
                if is_here && !st.scrolled {
                    st.scrolled = true;
                    r.scroll_to_me(Some(egui::Align::Center));
                }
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
    // Only a skip ahead leaves a gap in what the party had the chance to earn.
    let i = st.selected?;
    let ahead = here.is_none_or(|h| i > h);
    let catch_up = st.chapters[i].catch_up(save);
    if ahead && !catch_up.is_empty() {
        match st.chapters[i].auto_build(save) {
            Ok(build) => st.asking = Some((catch_up, build)),
            Err(e) => st.error = Some(format!("Nothing was changed: {e}")),
        }
        return None;
    }
    st.skip(save, Extra::None)
}

/// The level to have at a chapter next to the user's party, so a gap shows before skipping.
fn compare(ui: &mut Ui, c: &Chapter, save: &Save) {
    let mine = strength::player(save);
    ui.label(RichText::new("Sphere levels earned, spent or not. Auron, Kimahri and Rikku start with some already counted.").small().color(MUTED));
    egui::Grid::new("strength").num_columns(8).spacing([18.0, 2.0]).show(ui, |ui| {
        ui.label("");
        for name in &CHARACTERS[..mine.len()] {
            ui.label(RichText::new(*name).small().color(MUTED));
        }
        ui.end_row();
        ui.label("Expected here");
        for joined in c.goal.joined {
            if joined {
                ui.label(c.goal.level.to_string());
            } else {
                ui.label(RichText::new("not yet").color(MUTED));
            }
        }
        ui.end_row();
        ui.label("Your party");
        for (m, joined) in mine.iter().zip(c.goal.joined) {
            let text = RichText::new(m.level().to_string());
            ui.label(if joined && m.level() < c.goal.level { text.color(WARN) } else { text });
        }
        ui.end_row();
    });
}

/// What goes along with a skip.
enum Extra {
    None,
    Resources(CatchUp),
    Build,
}

enum Answer {
    Add,
    Build,
    Skip,
    Cancel,
}

/// "Do you want to add resources?", shown in place of the list when the party is behind.
fn ask(ui: &mut Ui, c: &Chapter, catch_up: &CatchUp, build: &Build) -> Option<Answer> {
    ui.heading(format!("Chapter skip to {}: {}", c.number, c.place()));
    ui.add_space(4.0);
    ui.label("Your party is under-leveled for this chapter. How do you want to catch up?");
    ui.add_space(8.0);
    let mut answer = None;
    egui::ScrollArea::vertical().max_height((ui.available_height() - 120.0).max(80.0)).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            egui::Grid::new("levels").striped(true).spacing([24.0, 4.0]).show(ui, |ui| {
                ui.strong("Sphere levels");
                ui.label("");
                ui.strong("Auto-build");
                ui.end_row();
                for ((name, n), route) in CHARACTERS.iter().zip(catch_up.levels).zip(&build.routes).filter(|((_, n), r)| n + r.used + r.left > 0) {
                    ui.label(*name);
                    ui.label(format!("+{n}"));
                    ui.label(format!("{} levels on {} nodes", route.used, route.nodes.len()));
                    if route.left > 0 {
                        ui.colored_label(WARN, format!("{} left: no node within reach", route.left));
                    }
                    ui.end_row();
                }
            });
            ui.add_space(50.0);
            egui::Grid::new("spheres").striped(true).spacing([24.0, 4.0]).show(ui, |ui| {
                ui.strong("Party inventory");
                ui.end_row();
                for (name, n) in &catch_up.spheres {
                    ui.label(*name);
                    ui.label(format!("+{n}"));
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
        ui.colored_label(WARN, format!("Not enough inventory space for: {}. To include them, cancel and empty some slots in the Items tab.", list.join(", ")));
    }
    if catch_up.over_limit {
        ui.colored_label(WARN, strength::LIMIT_WARNING);
    }
    ui.add_space(4.0);
    let locks = match build.locks.len() {
        0 => String::new(),
        1 => " Opens 1 lock.".into(),
        n => format!(" Opens {n} locks."),
    };
    let choices = [
        ("Do it yourself", Answer::Skip, "Skips and adds nothing.".to_string()),
        ("Add levels and spheres", Answer::Add, "Skips and gives you the sphere levels and spheres listed, to spend on the sphere grid in the game.".into()),
        ("Auto-build", Answer::Build, format!("Skips and spends these levels, and any saved up, along each character's usual path.{locks} Takes none of your spheres.")),
    ];
    ui.horizontal_wrapped(|ui| {
        for (label, a, what) in choices {
            let on = !matches!(a, Answer::Build) || !build.is_empty();
            let r = ui.add_enabled(on, egui::Button::new(label)).on_hover_text(what);
            if r.on_disabled_hover_text("No node on the grid is within reach.").clicked() {
                answer = Some(a);
            }
        }
        if ui.button("Cancel").clicked() {
            answer = Some(Answer::Cancel);
        }
    });
    answer
}

/// One table cell of a fixed width, or the rest of the row if `width` is 0. Long text is cut off.
fn cell(ui: &mut Ui, width: f32, text: RichText) {
    in_cell(ui, width, |ui| {
        ui.add(egui::Label::new(text).truncate().selectable(false));
    });
}

fn in_cell(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    let width = if width > 0.0 { width } else { ui.available_width() };
    ui.allocate_ui_with_layout(egui::vec2(width, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(width);
        add(ui);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    #[test]
    fn auto_build_leaves_the_grid_for_the_pending_changes() {
        let save = fixtures::save(fixtures::LATER);
        let mut st = State { chapters: chapter::all(), selected: Some(64), ..State::default() };
        let skip = st.skip(&save, Extra::Build).unwrap();
        let build = skip.build.unwrap();
        assert!(!build.is_empty());
        let mut plain = save.clone();
        skip.chapter.apply(&mut plain);
        assert!(skip.save.buf == plain.buf, "items, grid and levels stay as they are");
        // With the grid changes, everyone who has joined is where the chapter expects them. Kimahri ends one
        // short: he has a node more than the levels he spent, which stops counting once he spends more.
        let mut built = skip.save.clone();
        build.apply(&mut built).unwrap();
        for (c, s) in strength::player(&built).iter().enumerate().filter(|(c, _)| skip.chapter.goal.joined[*c]) {
            assert_eq!(s.unspent, 0, "levels saved up are spent too");
            assert_eq!(s.level() + (CHARACTERS[c] == "Kimahri") as u32, skip.chapter.goal.level, "{}", CHARACTERS[c]);
        }
        assert_eq!(st.done.as_deref(), Some(DONE_BUILT));
    }

    #[test]
    fn asks_only_if_the_party_is_behind() {
        let ctx = egui::Context::default();
        for (levels, asks) in [(0, true), (99, false)] {
            let mut save = fixtures::save(fixtures::LATER);
            (0..7).for_each(|c| strength::change_levels(&mut save, c, 0, levels));
            let mut st = State { chapters: chapter::all(), selected: Some(55), ..State::default() };
            let catch_up = st.chapters[55].catch_up(&save);
            assert_eq!(catch_up.is_empty(), !asks);
            let mut moved = false;
            let mut frame = |events| {
                let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(860.0, 640.0))), events, ..Default::default() };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| moved |= show(ui, &mut st, &save).is_some());
                });
                out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect().center())) } else { None }).collect::<Vec<_>>()
            };
            frame(vec![]);
            let pos = frame(vec![]).into_iter().find(|t| t.0.starts_with("Chapter skip to")).unwrap().1;
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            frame(vec![egui::Event::PointerMoved(pos)]);
            frame(vec![button(true)]);
            frame(vec![button(false)]);
            let texts: Vec<String> = frame(vec![]).into_iter().map(|t| t.0).collect();
            let choices: Vec<&str> = texts.iter().map(|t| t.as_str()).filter(|t| ["Do it yourself", "Add levels and spheres", "Auto-build"].contains(t)).collect();
            assert_eq!(moved, !asks);
            // "Auto-build" is also the heading of a column.
            assert_eq!(choices, if asks { vec!["Auto-build", "Do it yourself", "Add levels and spheres", "Auto-build"] } else { vec![] });
        }
    }
}
