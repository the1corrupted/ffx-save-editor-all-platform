//! Chapter skip window: pick a point of the story to move the open save to.

use crate::widgets::{ACCENT, MUTED, OK, WARN};
use eframe::egui::{self, RichText, Ui};
use egui::scroll_area::ScrollBarVisibility;
use ffx_core::auto_build::Build;
use ffx_core::chapter::{self, Chapter};
use ffx_core::edit::CHARACTERS;
use ffx_core::save::Save;
use ffx_core::strength::{self, CatchUp};
use ffx_core::supplies::{Shortfall, Supplies, ITEMS};
use ffx_core::translate::{self, msg, tr, trn};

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
    /// the levels spent on the grid and the supplies topped up.
    asking: Option<Behind>,
    /// Shown after a skip, until another chapter is picked.
    done: Option<String>,
}

/// What the party lacks at the chosen chapter, and what Auto-build would do on the grid.
struct Behind {
    catch_up: CatchUp,
    build: Build,
    short: Shortfall,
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
            Extra::Build => c.shortfall(&moved).give(&mut moved).and_then(|()| c.auto_build(&moved)).map(Some),
        };
        let build = match build {
            Ok(b) => b,
            Err(e) => {
                self.error = Some(tr!("Nothing was changed: {why}", why = e));
                return None;
            }
        };
        self.error = None;
        let mut done = String::from(if build.is_some() { tr(DONE_BUILT) } else { tr(DONE) });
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

const DONE: &str = msg!("Moved. Use Save As with an unused slot, so your original save stays as it is.");
const DONE_BUILT: &str = msg!("Moved. Gil, items and battles were added where listed. New nodes are pending in the Sphere Grid window until you save. Use Save As with an unused slot, so your original save stays as it is.");

const COLUMNS: [(&str, f32); 7] = [("", 30.0), (msg!("Place"), 260.0), (msg!("Story"), 50.0), (msg!("Time"), 50.0), (msg!("Gil"), 60.0), (msg!("Battles"), 50.0), (msg!("Joined"), 0.0)];

/// Draws the window. Returns the save moved to a chapter once the user has asked for it and answered
/// whether to add resources.
pub fn show<'a>(ui: &mut Ui, st: &'a mut State, save: &Save) -> Option<Skip<'a>> {
    if st.chapters.is_empty() {
        st.chapters = chapter::all();
    }
    let here = chapter::closest(&st.chapters, save);
    ui.horizontal(|ui| {
        ui.label(tr!("This save is at: {place} (story {story})", place = chapter::current_place(save), story = chapter::story(save)));
        if let Some(i) = here {
            ui.colored_label(OK, tr!("Closest chapter: {number}", number = st.chapters[i].number))
                .on_hover_text(tr("A guess from the save's story progress, room and flags: the last chapter it has reached."));
        }
    });
    ui.add_space(4.0);
    if let (Some(behind), Some(i)) = (&st.asking, st.selected) {
        let answer = ask(ui, &st.chapters[i], save, behind)?;
        let Behind { catch_up, .. } = st.asking.take()?;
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
        ui.label(RichText::new(tr("Changes: place, story progress, story and side quest flags, opened chests, party and who has joined. Al Bhed primers and key items are added.")).small());
        ui.label(RichText::new(tr("Keeps: stats, sphere grid, equipment, items, gil, play time and names. Rikku and Shiva are \"????\" until the story names them, unless you renamed them. If you skip ahead, you can choose what to add.")).small());
        if let Some(i) = st.selected {
            ui.add_space(4.0);
            if st.chapters[i].bonus {
                ui.label(tr!("A bonus area, not part of the story. The story is set to {story}, when the airship can go there but the battle with Sin hasn't started.", story = st.chapters[i].story()));
            }
            compare(ui, &st.chapters[i], save);
        }
        ui.add_space(4.0);
        if let Some(e) = &st.error {
            ui.colored_label(WARN, e);
        }
        ui.horizontal_wrapped(|ui| {
            let c = st.selected.map(|i| &st.chapters[i]);
            let label = c.map_or(tr("Pick a chapter").to_string(), |c| tr!("Chapter skip to {number}: {place}", number = c.number, place = c.place()));
            go = ui.add_enabled(c.is_some() && st.done.is_none(), egui::Button::new(label)).clicked();
            if let Some(d) = &st.done {
                ui.colored_label(ACCENT, d);
            }
        });
    });
    egui::CentralPanel::default().show_inside(ui, |ui| {
        ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter by place or character…")).desired_width(220.0));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (title, width) in COLUMNS {
                cell(ui, width, RichText::new(tr(title)).small().color(MUTED));
            }
        });
        let filter = st.filter.trim().to_lowercase();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible).show(ui, |ui| {
            for (i, c) in st.chapters.iter().enumerate() {
                let joined = translate::list(&c.joined());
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
                            let texts = [c.number.to_string(), c.place().to_string(), c.story().to_string(), c.play_time(), thousands(c.goal.supplies.gil), c.goal.supplies.battles.to_string(), joined.clone()];
                            for ((title, width), text) in COLUMNS.into_iter().zip(texts) {
                                let text = RichText::new(text);
                                let text = if selected || is_here { text.color(egui::Color32::WHITE) } else { text };
                                if is_here && title == "Place" {
                                    let mark = RichText::new(tr("You are here")).strong().color(if selected { egui::Color32::WHITE } else { OK });
                                    in_cell(ui, width, |ui| {
                                        ui.add(egui::Label::new(text).selectable(false));
                                        ui.add(egui::Label::new(mark).selectable(false));
                                    });
                                } else if c.bonus && title == "Place" {
                                    let mark = RichText::new(tr("Bonus area")).small().color(if selected { egui::Color32::WHITE } else { MUTED });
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
    let short = st.chapters[i].shortfall(save);
    if ahead && !(catch_up.is_empty() && short.is_empty()) {
        match st.chapters[i].auto_build(save) {
            Ok(build) => st.asking = Some(Behind { catch_up, build, short }),
            Err(e) => st.error = Some(tr!("Nothing was changed: {why}", why = e)),
        }
        return None;
    }
    st.skip(save, Extra::None)
}

/// The level to have at a chapter next to the user's party, so a gap shows before skipping.
fn compare(ui: &mut Ui, c: &Chapter, save: &Save) {
    let mine = strength::player(save);
    ui.label(RichText::new(tr("Sphere levels earned, spent or not. Auron, Kimahri and Rikku start with some already counted.")).small().color(MUTED));
    egui::Grid::new("strength").num_columns(8).spacing([18.0, 2.0]).show(ui, |ui| {
        ui.label("");
        for name in &CHARACTERS[..mine.len()] {
            ui.label(RichText::new(tr(name)).small().color(MUTED));
        }
        ui.end_row();
        ui.label(tr("Expected here"));
        for joined in c.goal.joined {
            if joined {
                ui.label(c.goal.level.to_string());
            } else {
                ui.label(RichText::new(tr("not yet")).color(MUTED));
            }
        }
        ui.end_row();
        ui.label(tr("Your party"));
        for (m, joined) in mine.iter().zip(c.goal.joined) {
            let text = RichText::new(m.level().to_string());
            ui.label(if joined && m.level() < c.goal.level { text.color(WARN) } else { text });
        }
        ui.end_row();
    });
    compare_supplies(ui, c, &Supplies::read(save));
}

/// What Auto-build tops the save up to at a chapter, with what it is short of in yellow.
fn compare_supplies(ui: &mut Ui, c: &Chapter, mine: &Supplies) {
    let goal = &c.goal.supplies;
    let tip = if c.bonus {
        tr("What the developers' last save, inside Sin, held, raised in step with the number of battles. The level is too. Whatever you have more of stays.")
    } else {
        tr("What the developers' own save held at this point. Whatever you have more of stays.")
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.label(tr("Auto-build tops up to")).on_hover_text(tip);
        let numbers = [(tr!("{n} gil", n = thousands(goal.gil)), goal.gil, mine.gil), (tr!("{n} battles", n = thousands(goal.battles)), goal.battles, mine.battles)];
        let items = ITEMS.iter().zip(goal.items).zip(mine.items).map(|((name, n), have)| (tr!("{n} {item}", n = thousands(n), item = tr(name)), n, have));
        for (text, n, have) in numbers.into_iter().chain(items).filter(|(_, n, _)| *n > 0) {
            // Goes to the next line whole.
            let label = egui::Label::new(if have < n { RichText::new(text).color(WARN) } else { RichText::new(text) }).extend();
            ui.add(label).on_hover_text(tr!("You have {n}", n = thousands(have)));
        }
    });
}

/// 1234567 as "1,234,567".
fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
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
fn ask(ui: &mut Ui, c: &Chapter, save: &Save, behind: &Behind) -> Option<Answer> {
    let Behind { catch_up, build, short } = behind;
    ui.heading(tr!("Chapter skip to {number}: {place}", number = c.number, place = c.place()));
    ui.add_space(4.0);
    let behind = if catch_up.is_empty() { tr("Your party has the levels for this chapter, but fewer supplies. How do you want to catch up?") } else { tr("Your party is under-leveled for this chapter. How do you want to catch up?") };
    ui.label(behind);
    ui.add_space(8.0);
    let mut answer = None;
    egui::ScrollArea::both().max_height((ui.available_height() - 120.0).max(80.0)).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            egui::Grid::new("levels").striped(true).spacing([24.0, 4.0]).show(ui, |ui| {
                ui.strong(tr("Sphere levels"));
                ui.label("");
                ui.strong(tr("Auto-build"));
                ui.end_row();
                for ((name, n), route) in CHARACTERS.iter().zip(catch_up.levels).zip(&build.routes).filter(|((_, n), r)| n + r.used + r.left > 0) {
                    ui.label(tr(name));
                    ui.label(format!("+{n}"));
                    ui.label(trn!(route.nodes.len(), "{used} levels on {n} nodes", "{used} levels on {n} nodes", used = route.used, n = route.nodes.len()));
                    if route.left > 0 {
                        ui.colored_label(WARN, tr!("{left} left: no node within reach", left = route.left));
                    }
                    ui.end_row();
                }
            });
            ui.add_space(30.0);
            egui::Grid::new("spheres").striped(true).spacing([24.0, 4.0]).show(ui, |ui| {
                ui.strong(tr("Spheres")).on_hover_text(tr("Only with \"Add levels and spheres\"."));
                ui.end_row();
                for (name, n) in &catch_up.spheres {
                    ui.label(tr(name));
                    ui.label(format!("+{n}"));
                    ui.end_row();
                }
                if catch_up.spheres.is_empty() && !catch_up.no_room.is_empty() {
                    ui.label(tr("Nothing can be added."));
                    ui.end_row();
                } else if catch_up.spheres.is_empty() {
                    ui.label(tr("You already have enough spheres."));
                    ui.end_row();
                }
            });
            ui.add_space(30.0);
            supplies(ui, &Supplies::read(save), short);
        });
    });
    ui.add_space(6.0);
    if !catch_up.no_room.is_empty() {
        ui.colored_label(WARN, tr!("Not enough inventory space for: {amounts}. To include them, cancel and empty some slots in the Items tab.", amounts = amounts(&catch_up.no_room)));
    }
    if !short.no_room.is_empty() {
        ui.colored_label(WARN, tr!("Auto-build has no inventory space for: {amounts}.", amounts = amounts(&short.no_room)));
    }
    if catch_up.over_limit {
        ui.colored_label(WARN, tr(strength::LIMIT_WARNING));
    }
    ui.add_space(4.0);
    let build_tip = match build.locks.len() {
        0 => tr("Skips and spends these levels, and any saved up, along each character's usual path. Takes none of your spheres. Also adds the gil, battles and items listed.").to_string(),
        n => trn!(n, "Skips and spends these levels, and any saved up, along each character's usual path. Opens {n} lock. Takes none of your spheres. Also adds the gil, battles and items listed.", "Skips and spends these levels, and any saved up, along each character's usual path. Opens {n} locks. Takes none of your spheres. Also adds the gil, battles and items listed.", n),
    };
    let choices = [
        (tr("Do it yourself"), Answer::Skip, tr("Skips and adds nothing.").to_string()),
        (tr("Add levels and spheres"), Answer::Add, tr("Skips and gives you the sphere levels and spheres listed, to spend on the sphere grid in the game.").into()),
        (tr("Auto-build"), Answer::Build, build_tip),
    ];
    ui.horizontal_wrapped(|ui| {
        for (label, a, what) in choices {
            let (on, why_not) = match a {
                Answer::Build => (!(build.is_empty() && short.is_empty()), tr("No node on the grid is within reach, and you have enough supplies.")),
                Answer::Add => (!catch_up.is_empty(), tr("Your party already has the levels for this chapter.")),
                _ => (true, ""),
            };
            let r = ui.add_enabled(on, egui::Button::new(label)).on_hover_text(what);
            if r.on_disabled_hover_text(why_not).clicked() {
                answer = Some(a);
            }
        }
        if ui.button(tr("Cancel")).clicked() {
            answer = Some(Answer::Cancel);
        }
    });
    answer
}

/// What Auto-build adds besides levels, and what the save has with it.
fn supplies(ui: &mut Ui, mine: &Supplies, short: &Shortfall) {
    egui::Grid::new("supplies").striped(true).spacing([24.0, 4.0]).show(ui, |ui| {
        ui.strong(tr("Supplies")).on_hover_text(tr("Only with \"Auto-build\"."));
        ui.strong(tr("Auto-build"));
        ui.strong(tr("Total"));
        ui.end_row();
        let have = |name: &str| ITEMS.iter().position(|i| *i == name).map_or(0, |i| mine.items[i]);
        let numbers = [(tr("Gil"), short.gil, mine.gil, ""), (tr("Battles"), short.battles, mine.battles, tr("The aeons grow with the number of battles."))];
        for (name, n, had, tip) in numbers.into_iter().chain(short.items.iter().map(|&(name, n)| (tr(name), n, have(name), ""))).filter(|(_, n, ..)| *n > 0) {
            let r = ui.label(name);
            if !tip.is_empty() {
                r.on_hover_text(tip);
            }
            ui.label(format!("+{}", thousands(n)));
            ui.label(thousands(had.saturating_add(n)));
            ui.end_row();
        }
        if short.is_empty() {
            ui.label(if short.no_room.is_empty() { tr("You already have enough.") } else { tr("Nothing can be added.") });
            ui.end_row();
        }
    });
}

/// "3 Ether, 1 Elixir"
fn amounts(items: &[(&str, u32)]) -> String {
    translate::list(&items.iter().map(|(name, n)| tr!("{n} {item}", n, item = tr(name))).collect::<Vec<_>>())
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
        assert!(skip.save.buf != plain.buf);
        skip.chapter.shortfall(&save).give(&mut plain).unwrap();
        assert!(skip.save.buf == plain.buf, "only the supplies are added; grid and levels stay as they are");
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
    fn long_numbers_get_commas() {
        assert_eq!([0, 999, 1000, 68_622, 1_234_567].map(thousands), ["0", "999", "1,000", "68,622", "1,234,567"]);
    }

    #[test]
    fn asks_only_if_the_party_is_behind() {
        let ctx = egui::Context::default();
        // Behind in levels, only in supplies, and in neither.
        for (levels, supplied) in [(0, true), (99, false), (99, true)] {
            let asks = levels == 0 || !supplied;
            let mut save = fixtures::save(fixtures::LATER);
            (0..7).for_each(|c| strength::change_levels(&mut save, c, 0, levels));
            let mut st = State { chapters: chapter::all(), selected: Some(55), ..State::default() };
            if supplied {
                st.chapters[55].shortfall(&save).give(&mut save).unwrap();
            }
            assert_eq!(st.chapters[55].catch_up(&save).is_empty(), levels > 0);
            assert_eq!(st.chapters[55].shortfall(&save).is_empty(), supplied);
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
            // "Auto-build" is also the heading of two columns.
            assert_eq!(choices, if asks { vec!["Auto-build", "Auto-build", "Do it yourself", "Add levels and spheres", "Auto-build"] } else { vec![] });
        }
    }
}
