//! Blitzball window: players, teams, league and tournament, and prizes.

use crate::widgets::{self, card_fill, number, offset_tip, ACCENT, MUTED, WARN};
use eframe::egui::{self, RichText, Ui};
use egui::scroll_area::ScrollBarVisibility;
use ffx_core::blitzball::{self as blitz, Match, Stat};
use ffx_core::misc_flags;
use ffx_core::save::Save;
use ffx_core::tables;
use std::path::PathBuf;

#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Players,
    Teams,
    League,
    Tournament,
}

const PAGES: [(Page, &str); 4] = [(Page::Players, "Players"), (Page::Teams, "Teams"), (Page::League, "League & Prizes"), (Page::Tournament, "Tournament")];

/// Shown next to fields whose place is only known from the Java editor.
const LEARNED: &str = "Techniques the player has and can equip.";
const TECH_FIND: &str = "A prize that lets the player learn a technique they normally couldn't. They still have to Techcopy it in a match.";
const LEARN_ALL: &str = "All but the Jecht Shots (Tidus only) and Aurochs Spirit (Wakka only)";
const UNTESTED_FIND: &str = "No save checked so far had a Tech Find, so try it on a copy first.";
const FIND_ALL: &str = "Lets the player learn every technique but the Jecht Shots and Aurochs Spirit. They still have to Techcopy them in a match.";
const UNTESTED: &str = "Taken from the old Java editor. No save checked so far had anything here, so try it on a copy first.";

#[derive(Default)]
pub struct State {
    pub open: bool,
    page: Page,
    player: usize,
    team: Option<usize>,
    filter: String,
    combo_filter: String,
    /// Offer techniques the player doesn't know in the equip lists.
    all_techs: bool,
    /// The techniques card shows the Tech Finds.
    finds: bool,
    /// Edit the league round though the save has no league to go with it.
    any_round: bool,
    message: Option<Message>,
    /// A save picked to import players from.
    import: Option<PathBuf>,
    pub save_all: widgets::SaveAll,
}

struct Message {
    text: String,
    bad: bool,
}

impl State {
    /// Another save was opened.
    pub fn new_save(&mut self) {
        *self = State { open: self.open, page: self.page, player: self.player, team: self.team, ..Default::default() };
    }

    /// Note the result of an edit. True if it changed the save.
    fn did(&mut self, r: Result<(), String>, done: &str) -> bool {
        self.message = match &r {
            Ok(()) if done.is_empty() => None,
            Ok(()) => Some(Message { text: done.into(), bad: false }),
            Err(e) => Some(Message { text: e.clone(), bad: true }),
        };
        r.is_ok()
    }
}

/// Draws the window. Returns true if the save was changed.
pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    egui::TopBottomPanel::bottom("blitz_save").show_inside(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            st.save_all.button(ui);
            st.save_all.message(ui);
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE).show_inside(ui, |ui| pages(ui, st, save)).inner
}

fn pages(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    ui.horizontal_wrapped(|ui| {
        for (page, name) in PAGES {
            ui.selectable_value(&mut st.page, page, RichText::new(name).size(15.0));
        }
        ui.separator();
        widgets::drop_menu(ui, "Actions", |ui| dirty |= actions(ui, st, save));
        if let Some(m) = &st.message {
            ui.colored_label(if m.bad { WARN } else { ACCENT }, &m.text);
        }
    });
    if blitz::before_story_tournament(save) {
        ui.colored_label(WARN, "The story's Luca tournament isn't over yet. It uses these teams, so changes to the Aurochs may affect it.");
    }
    let problems = blitz::problems(save);
    if !problems.is_empty() {
        let text = if problems.len() == 1 { problems[0].clone() } else { format!("{} things here don't look like a normal save. Hover for the list.", problems.len()) };
        ui.colored_label(widgets::REVIEW, format!("⚠ {text}")).on_hover_text(problems.join("\n"));
    }
    ui.separator();
    dirty |= match st.page {
        Page::Players => players(ui, st, save),
        Page::Teams => scroll(ui, "teams", |ui| teams(ui, st, save)),
        Page::League => scroll(ui, "league", |ui| league(ui, st, save)),
        Page::Tournament => scroll(ui, "tournament", |ui| tournament(ui, st, save)),
    };
    if let Some(path) = st.import.take() {
        let done = format!("Imported the players and teams from {}.", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
        let r = import(&path, save);
        dirty |= st.did(r, &done);
    }
    dirty
}

fn import(path: &std::path::Path, save: &mut Save) -> Result<(), String> {
    let from = ffx_core::session::Session::open(path, None)?;
    if from.opened.detection.suspect.is_some() {
        return Err("Nothing imported: that file doesn't look like a Final Fantasy X save.".into());
    }
    blitz::import_players(save, &from.opened.save)
}

fn actions(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    type Run = fn(&mut Save) -> Result<(), String>;
    const ALL: std::ops::Range<usize> = 0..blitz::PLAYERS;
    let list: [(&str, &str, &str, Run); 4] = [
        ("Max All Levels", "Level 99, 9,999 experience and five technique slots for all 60 players", "Every player is at level 99.", |s| blitz::max_levels(s, ALL)),
        ("Learn All Techniques (everyone)", "The Jecht Shots stay Tidus's and Aurochs Spirit stays Wakka's", "Every player learned their techniques.", |s| blitz::learn_all(s, ALL)),
        ("Get All Tech Finds (everyone)", FIND_ALL, "Every player has every Tech Find.", |s| blitz::find_all(s, ALL)),
        ("Reset Tournament", "Back to round 1 with the same teams, no winners and no tournament goals", "The tournament is back at round 1.", blitz::reset_tournament),
    ];
    let mut dirty = false;
    for (label, tip, done, run) in list {
        if ui.button(label).on_hover_text(tip).clicked() {
            dirty |= st.did(run(save), done);
            ui.close_menu();
        }
    }
    ui.separator();
    if ui.button("Import players from another save…").on_hover_text("Replaces every player and roster. Standings, bracket, prizes and total wins stay.").clicked() {
        st.import = rfd::FileDialog::new().set_title("Import blitzball players from").pick_file();
        ui.close_menu();
    }
    dirty
}

fn scroll(ui: &mut Ui, id: &str, add: impl FnOnce(&mut Ui) -> bool) -> bool {
    egui::ScrollArea::vertical().id_salt(id).auto_shrink([false; 2]).show(ui, |ui| {
        ui.set_max_width(ui.available_width() - 12.0);
        add(ui)
    })
    .inner
}

fn untested(ui: &mut Ui) {
    ui.label(RichText::new("untested").small().color(WARN)).on_hover_text(UNTESTED);
}

/// A drag field for a player's or team's number. Returns the new value if it changed.
fn stat(ui: &mut Ui, save: &Save, f: &Stat, i: usize) -> Option<u32> {
    number(ui, f.read(save, i), f.max, f.offset(i), f.size)
}

fn team_name(t: Option<usize>) -> &'static str {
    t.map_or("Free agent", |t| blitz::TEAMS[t])
}

// ------------------------------------------------------------------ players

fn players(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    // A striped list like those of the Characters and Equipment tabs.
    egui::SidePanel::left("blitz_players").resizable(false).exact_width(290.0).show_inside(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text("Search players…").desired_width(ui.available_width() - 154.0));
            egui::ComboBox::from_id_salt("team_filter").width(130.0).selected_text(st.team.map_or("All players", |t| team_name((t < 6).then_some(t)))).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.team, None, "All players");
                for t in 0..=6 {
                    ui.selectable_value(&mut st.team, Some(t), team_name((t < 6).then_some(t)));
                }
            });
        });
        let q = st.filter.trim().to_lowercase();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible).show(ui, |ui| {
            ui.spacing_mut().button_padding.x = 6.0;
            // The team column takes the rest of the panel, so every stripe runs full width.
            let (name_w, level_w, gap) = (108.0, 38.0, 10.0);
            let team_w = (ui.available_width() - name_w - level_w - 2.0 * gap).max(100.0);
            let cell = |ui: &mut Ui, width: f32, add: &mut dyn FnMut(&mut Ui)| {
                ui.horizontal(|ui| {
                    ui.set_min_width(width);
                    ui.set_max_width(width);
                    add(ui);
                });
            };
            egui::Grid::new("player_list").num_columns(3).striped(true).spacing([gap, 4.0]).show(ui, |ui| {
                for (title, width, indent) in [("Player", name_w, 6.0), ("Level", level_w, 0.0), ("Team", team_w, 0.0)] {
                    cell(ui, width, &mut |ui| {
                        ui.add_space(indent);
                        ui.label(RichText::new(title).color(MUTED));
                    });
                }
                ui.end_row();
                for p in 0..blitz::PLAYERS {
                    let team = blitz::team_of(save, p);
                    if !blitz::player_name(p).to_lowercase().contains(&q) || st.team.is_some_and(|t| team.unwrap_or(6) != t) {
                        continue;
                    }
                    cell(ui, name_w, &mut |ui| {
                        if ui.selectable_label(st.player == p, blitz::player_name(p)).clicked() {
                            st.player = p;
                        }
                    });
                    cell(ui, level_w, &mut |ui| {
                        ui.label(blitz::LEVEL.read(save, p).to_string());
                    });
                    cell(ui, team_w, &mut |ui| {
                        let name = RichText::new(team_name(team));
                        ui.label(if team.is_none() { name.color(MUTED) } else { name });
                    });
                    ui.end_row();
                }
            });
        });
    });
    egui::CentralPanel::default().show_inside(ui, |ui| scroll(ui, "player", |ui| player(ui, st, save))).inner
}

fn player(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let p = st.player;
    let mut dirty = false;
    let team = blitz::team_of(save, p);
    ui.horizontal(|ui| {
        ui.label(RichText::new(blitz::player_name(p)).size(18.0).strong());
        ui.label(RichText::new(team_name(team)).color(MUTED));
    });
    if ui.available_width() < 600.0 {
        dirty |= card_fill(ui, "Stats", |ui| stats(ui, st, save, p, team));
        ui.add_space(10.0);
        dirty |= card_fill(ui, "Equipped techniques", |ui| equipped(ui, st, save, p));
    } else {
        let half = (ui.available_width() - 10.0) / 2.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            column(ui, half, |ui| dirty |= card_fill(ui, "Stats", |ui| stats(ui, st, save, p, team)));
            column(ui, half, |ui| dirty |= card_fill(ui, "Equipped techniques", |ui| equipped(ui, st, save, p)));
        });
    }
    ui.add_space(10.0);
    dirty |= card_fill(ui, "Techniques", |ui| techniques(ui, st, save, p));
    dirty
}

fn column(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

fn stats(ui: &mut Ui, st: &mut State, save: &mut Save, p: usize, team: Option<usize>) -> bool {
    let mut dirty = false;
    egui::Grid::new("stats").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
        ui.label(blitz::LEVEL.label);
        if let Some(v) = stat(ui, save, &blitz::LEVEL, p) {
            dirty |= st.did(blitz::set_level(save, p, v), "");
        }
        ui.end_row();
        for f in [blitz::EXPERIENCE, blitz::CONTRACT, blitz::SALARY, blitz::LEAGUE_GOALS, blitz::TOURNAMENT_GOALS] {
            ui.label(f.label);
            ui.horizontal(|ui| {
                if f == blitz::CONTRACT && team.is_none() && !blitz::unlimited(save, p) {
                    ui.label(RichText::new("No team").color(MUTED)).on_hover_text("Sign them on the Teams page to give them a contract.");
                    return;
                }
                if let Some(v) = stat(ui, save, &f, p) {
                    dirty |= st.did(f.write(save, p, v), "");
                }
                if f == blitz::EXPERIENCE {
                    ui.label(RichText::new("doesn't follow the level").small().color(MUTED)).on_hover_text("The experience each level needs isn't known, so the two are set separately.");
                } else if f == blitz::CONTRACT && f.read(save, p) == blitz::NO_LIMIT as u32 {
                    ui.label(RichText::new("no limit").small().color(MUTED));
                } else if f == blitz::LEAGUE_GOALS {
                    untested(ui);
                }
            });
            ui.end_row();
        }
    });
    if ui.button("Max level").on_hover_text("Level 99, 9,999 experience and five technique slots").clicked() {
        dirty |= st.did(blitz::max_levels(save, p..p + 1), "");
    }
    dirty
}

fn equipped(ui: &mut Ui, st: &mut State, save: &mut Save, p: usize) -> bool {
    let mut dirty = false;
    let open = blitz::slots(save, p);
    egui::Grid::new("equipped").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
        ui.label("Open slots");
        if let Some(n) = number(ui, open as u32, blitz::TECH_SLOTS as u32, blitz::SLOTS + p, 1) {
            dirty |= st.did(blitz::set_slots(save, p, n as usize), "");
        }
        ui.end_row();
        for slot in 0..blitz::TECH_SLOTS {
            ui.label(format!("Slot {}", slot + 1));
            let now = blitz::equipped(save, p, slot);
            if slot >= open {
                let text = if now == 0 { format!("Opens at level {}", blitz::SLOT_LEVELS[slot]) } else { format!("{} (slot not open)", blitz::tech_name(now as usize)) };
                ui.label(RichText::new(text).color(MUTED)).on_hover_text(offset_tip(blitz::equipped_offset(p, slot), 1));
            } else {
                let tip = offset_tip(blitz::equipped_offset(p, slot), 1);
                let all = st.all_techs;
                let width = (ui.available_width() - 20.0).clamp(100.0, 170.0);
                let keep = |e: &tables::Entry| e.id() == 0 || blitz::knows(save, p, e.id() as usize) || all && blitz::can_learn(p, e.id() as usize);
                let pick = widgets::table_combo_where(ui, ("equip", slot), tables::BLITZ_TECHNIQUES, &[now], width, &mut st.combo_filter, tip, keep);
                if let Some(e) = pick {
                    dirty |= st.did(blitz::equip(save, p, slot, e.id()), "");
                }
            }
            ui.end_row();
        }
    });
    ui.checkbox(&mut st.all_techs, "Offer techniques they haven't learned").on_hover_text("Picking one also teaches it.");
    dirty
}

/// The techniques a player has learned, or their Tech Finds: a list of what is there, and a picker with the rest.
fn techniques(ui: &mut Ui, st: &mut State, save: &mut Save, p: usize) -> bool {
    let has = |save: &Save, t: usize, found: bool| if found { blitz::found(save, p, t) } else { blitz::knows(save, p, t) };
    let mut dirty = false;
    ui.horizontal_wrapped(|ui| {
        for (found, name, tip) in [(false, "Learned", LEARNED), (true, "Tech Find", TECH_FIND)] {
            let n = (1..=blitz::TECHS).filter(|&t| has(save, t, found)).count();
            ui.selectable_value(&mut st.finds, found, format!("{name} ({n})")).on_hover_text(tip);
        }
        if st.finds {
            ui.label(RichText::new("untested").small().color(WARN)).on_hover_text(UNTESTED_FIND);
        }
    });
    let found = st.finds;
    let set = |save: &mut Save, t: usize, on: bool| if found { blitz::set_found(save, p, t, on) } else { blitz::set_known(save, p, t, on) };
    let free = |save: &Save, t: usize| (if found { blitz::can_find(t) } else { blitz::can_learn(p, t) }) && !has(save, t, found);
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let any = (1..=blitz::TECHS).any(|t| free(save, t));
        let hint = if found { "Add Tech Find…" } else { "Add technique…" };
        let pick = ui.add_enabled_ui(any, |ui| {
            widgets::table_picker(ui, "add_tech", tables::BLITZ_TECHNIQUES, hint, 170.0, &mut st.combo_filter, String::new(), "No match. Techniques on the\nlist aren't offered.", |e| free(save, e.id() as usize))
        });
        if let Some(e) = pick.inner {
            dirty |= st.did(set(save, e.id() as usize, true), "");
        }
        let (label, tip) = if found { ("Get all", FIND_ALL) } else { ("Learn all", LEARN_ALL) };
        if ui.add_enabled(any, egui::Button::new(label)).on_hover_text(tip).clicked() {
            let r = if found { blitz::find_all(save, p..p + 1) } else { blitz::learn_all(save, p..p + 1) };
            dirty |= st.did(r, "");
        }
    });
    ui.add_space(4.0);
    let list: Vec<usize> = (1..=blitz::TECHS).filter(|&t| has(save, t, found)).collect();
    if list.is_empty() {
        ui.label(RichText::new("None").color(MUTED));
    }
    widgets::columns_grid_fill(ui, "techs", &list, 150.0, |ui, &t| {
        ui.horizontal(|ui| {
            let tip = if found { "Remove" } else { "Remove. If it is equipped, it comes off." };
            if ui.add(egui::Button::new("×").small()).on_hover_text(tip).clicked() {
                dirty |= st.did(set(save, t, false), "");
            }
            let (o, b) = blitz::tech_flag(p, t, found);
            ui.label(blitz::tech_name(t)).on_hover_text(format!("{} bit {}", offset_tip(o + b / 8, 1), b % 8));
        });
    });
    dirty
}

fn teams(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    ui.label(RichText::new("Picking a player from another team swaps the two. A free agent gets a 10-game contract, and whoever they replace becomes a free agent.").small().color(MUTED));
    let cols = if ui.available_width() > 900.0 { 3 } else { 2 };
    let w = (ui.available_width() - 10.0 * (cols as f32 - 1.0)) / cols as f32;
    // The Aurochs first.
    let order = [blitz::AUROCHS, 0, 1, 2, 3, 4];
    for row in order.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for &t in row {
                column(ui, w, |ui| dirty |= card_fill(ui, blitz::TEAMS[t], |ui| team(ui, st, save, t)));
            }
        });
        ui.add_space(10.0);
    }
    dirty
}

fn team(ui: &mut Ui, st: &mut State, save: &mut Save, t: usize) -> bool {
    let mut dirty = false;
    let len = blitz::team_len(save, t);
    egui::Grid::new(("roster", t)).num_columns(3).spacing([8.0, 6.0]).show(ui, |ui| {
        for place in 0..blitz::ROSTER {
            let label = ui.label(RichText::new(blitz::POSITIONS[place]).small().color(MUTED));
            if place > len {
                // Only the next free place can be filled.
                label.on_hover_text("Fill the place above first.");
                ui.label(RichText::new("Empty").color(MUTED));
                ui.end_row();
                continue;
            }
            let now = blitz::member(save, t, place);
            let tip = offset_tip(blitz::member_offset(t, place), 1);
            let width = (ui.available_width() - 40.0).clamp(90.0, 150.0);
            let keep = |e: &tables::Entry| (e.id() as usize) < blitz::PLAYERS && blitz::blocked(save, t, place, e.id() as usize).is_none();
            let pick = if place < len {
                widgets::table_combo_where(ui, ("member", t, place), tables::BLITZ_PLAYERS, &[now], width, &mut st.combo_filter, tip, keep)
            } else {
                widgets::table_picker(ui, ("member", t, place), tables::BLITZ_PLAYERS, "Empty", width, &mut st.combo_filter, tip, "Nobody is free", keep)
            };
            if let Some(e) = pick {
                dirty |= st.did(blitz::sign(save, t, place, e.id() as usize), "");
            }
            if place < len {
                let why = blitz::release_blocked(save, t, place);
                if ui.add_enabled(why.is_none(), egui::Button::new("×").small()).on_hover_text("Release").on_disabled_hover_text(why.unwrap_or_default()).clicked() {
                    dirty |= st.did(blitz::release(save, t, place), "");
                }
            }
            ui.end_row();
        }
    });
    dirty
}

// ------------------------------------------------------------------ league and prizes

fn league(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    let half = (ui.available_width() - 10.0) / 2.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        column(ui, half, |ui| {
            dirty |= card_fill(ui, "League", |ui| standings(ui, st, save));
            ui.add_space(10.0);
            dirty |= card_fill(ui, "Records", |ui| records(ui, st, save));
        });
        column(ui, half, |ui| dirty |= card_fill(ui, "Prizes", |ui| prizes(ui, st, save)));
    });
    dirty
}

fn standings(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    let started = blitz::league_started(save);
    ui.horizontal(|ui| {
        ui.label("Round");
        let now = [save.u8(blitz::LEAGUE_ROUND).unwrap_or(0)];
        // Without a line-up only going back to the start makes sense.
        let any = started || st.any_round;
        let pick = widgets::table_combo_where(ui, "league_round", tables::BLITZ_LEAGUE_STATUS, &now, 140.0, &mut st.combo_filter, offset_tip(blitz::LEAGUE_ROUND, 1), |e| any || matches!(e.id(), 0 | 10));
        if let Some(e) = pick {
            dirty |= st.did(save.set(blitz::LEAGUE_ROUND, e.code), "");
        }
        untested(ui);
    });
    if started {
        ui.label(RichText::new("The round's match-ups are stored separately and aren't changed. How the game picks them isn't known, so the next match may not be the one you expect.").small().color(WARN));
    } else {
        ui.label(RichText::new("No league line-up was found in this save, so later rounds would have no matches.").small().color(WARN));
        ui.checkbox(&mut st.any_round, "Allow any round");
    }
    ui.add_space(4.0);
    egui::Grid::new("standings").num_columns(3).striped(true).spacing([18.0, 6.0]).show(ui, |ui| {
        ui.label("");
        for f in [blitz::WINS, blitz::LOSSES] {
            ui.label(RichText::new(f.label).small().color(MUTED));
        }
        untested(ui);
        ui.end_row();
        for t in [blitz::AUROCHS, 0, 1, 2, 3, 4] {
            ui.label(blitz::TEAMS[t]);
            for f in [blitz::WINS, blitz::LOSSES] {
                if let Some(v) = stat(ui, save, &f, t) {
                    dirty |= st.did(f.write(save, t, v), "");
                }
            }
            ui.end_row();
        }
    });
    dirty
}

fn records(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    ui.horizontal(|ui| {
        ui.label("Total games won");
        if let Some(v) = number(ui, blitz::games_won(save), 65535, blitz::GAMES_WON, 2) {
            dirty |= st.did(blitz::set_games_won(save, v), "");
        }
    });
    for f in misc_flags::BLITZBALL {
        dirty |= widgets::multi_flag(ui, save, f);
    }
    dirty
}

fn prizes(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    egui::Grid::new("prizes").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
        for (label, off) in blitz::PRIZES {
            ui.label(label);
            let now = save.get(off, 2).map(<[u8]>::to_vec).unwrap_or_default();
            let keep = |e: &tables::Entry| blitz::is_prize(u16::from_be_bytes([e.code[0], e.code[1]]));
            let width = (ui.available_width() - 20.0).clamp(120.0, 210.0);
            if let Some(e) = widgets::table_combo_where(ui, ("prize", off), tables::BLITZ_PRIZES, &now, width, &mut st.combo_filter, offset_tip(off, 2), keep) {
                dirty |= st.did(save.set(off, &[e.code[1], e.code[0]]), "");
            }
            ui.end_row();
        }
    });
    ui.label(RichText::new("A number after a name tells prizes with the same item apart. They may differ in quantity.").small().color(MUTED));
    dirty
}

// ------------------------------------------------------------------ tournament

fn tournament(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    ui.horizontal(|ui| {
        ui.label("Status");
        let now = save.u8(blitz::TOURNAMENT_STATUS).unwrap_or(0);
        let keep = |e: &tables::Entry| blitz::status_blocked(save, e.id()).is_none();
        if let Some(e) = widgets::table_combo_where(ui, "status", tables::BLITZ_TOURNAMENT_STATUS, &[now], 180.0, &mut st.combo_filter, offset_tip(blitz::TOURNAMENT_STATUS, 1), keep) {
            dirty |= st.did(blitz::set_status(save, e.id()), "");
        }
        if let Some(why) = blitz::status_blocked(save, 22) {
            ui.label(RichText::new(format!("Later rounds: {}", why.to_lowercase())).small().color(MUTED));
        }
    });
    if blitz::round(save).is_some() {
        ui.colored_label(WARN, "A running tournament hasn't been tested on a real save. Try it on a copy first.");
    }
    ui.add_space(6.0);
    if !blitz::has_bracket(save) {
        ui.label("This save hasn't had a tournament yet, so there is no bracket.");
        if ui.button("Set up a bracket").clicked() {
            dirty |= st.did(blitz::new_bracket(save), "");
        }
        return dirty;
    }
    let w = (ui.available_width() - 20.0) / 3.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        column(ui, w, |ui| {
            dirty |= card_fill(ui, "Teams", |ui| bracket_teams(ui, st, save));
        });
        column(ui, w, |ui| {
            for (m, title) in [(Match::First, "Round 1: teams 2 and 3"), (Match::Second, "Round 1: teams 5 and 6"), (Match::Third, "Round 2: team 1")] {
                dirty |= card_fill(ui, title, |ui| winner(ui, st, save, m));
                ui.add_space(10.0);
            }
        });
        column(ui, w, |ui| {
            for (m, title) in [(Match::Fourth, "Round 2: team 4"), (Match::Consolation, "Round 3: third place"), (Match::Final, "Round 3: final")] {
                dirty |= card_fill(ui, title, |ui| winner(ui, st, save, m));
                ui.add_space(10.0);
            }
        });
    });
    dirty
}

fn bracket_teams(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    egui::Grid::new("bracket_teams").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        for place in 0..6 {
            ui.label(format!("{}{}", place + 1, if place % 3 == 0 { " (bye)" } else { "" }));
            let off = blitz::bracket_offset(place);
            let now = save.u8(off).unwrap_or(0);
            let width = (ui.available_width() - 20.0).clamp(100.0, 150.0);
            if let Some(e) = widgets::table_combo_where(ui, ("bracket", place), tables::BLITZ_TEAMS, &[now], width, &mut st.combo_filter, offset_tip(off, 1), |e| e.id() < 6) {
                dirty |= st.did(blitz::set_bracket_team(save, place, e.id()), "");
            }
            ui.end_row();
        }
    });
    ui.label(RichText::new("Picking a team swaps the two places. Results they no longer fit are cleared.").small().color(MUTED));
    dirty
}

/// The two teams of a match, with the winner picked.
fn winner(ui: &mut Ui, st: &mut State, save: &mut Save, m: Match) -> bool {
    let mut dirty = false;
    let now = m.winner(save);
    let can = blitz::can_decide(save, m);
    for t in m.teams(save) {
        let name = blitz::TEAMS.get(t as usize).copied().unwrap_or("Undecided");
        let r = ui.add_enabled(can, egui::RadioButton::new(can && now == t, name)).on_hover_text(offset_tip(m.offset(), 1));
        if r.on_disabled_hover_text("Not played yet").clicked() {
            dirty |= st.did(blitz::set_winner(save, m, t), "");
        }
    }
    if can && now != blitz::UNDECIDED && blitz::round(save).is_none() && ui.small_button("Clear").clicked() {
        dirty |= st.did(blitz::set_winner(save, m, blitz::UNDECIDED), "");
    }
    dirty
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{save, EARLY, LATER};

    /// Every page draws both real saves and every point of the chapter table without changing them.
    #[test]
    fn drawing_changes_nothing() {
        let ctx = egui::Context::default();
        let mut states = vec![save(EARLY), save(LATER)];
        for c in ffx_core::chapter::all() {
            let mut s = save(EARLY);
            c.apply(&mut s);
            states.push(s);
        }
        for s in states {
            for (page, _) in PAGES {
                let mut st = State { page, ..Default::default() };
                let mut now = s.clone();
                for _ in 0..2 {
                    let _ = ctx.run(Default::default(), |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| assert!(!show(ui, &mut st, &mut now)));
                    });
                }
                assert_eq!(now.buf, s.buf);
            }
        }
    }
}
