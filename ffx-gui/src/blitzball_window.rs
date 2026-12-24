//! Blitzball window: players, teams, league and tournament, and prizes.

use crate::sphere_window::Unlock;
use crate::warnings;
use crate::widgets::{self, card_fill, number, offset_tip, ListEdit, Unsaved, ACCENT, MUTED, WARN};
use eframe::egui::{self, RichText, Ui};
use egui::scroll_area::ScrollBarVisibility;
use ffx_core::blitzball::{self as blitz, Match, Stat, TechKind};
use ffx_core::misc_flags;
use ffx_core::save::Save;
use ffx_core::tables;
use ffx_core::translate::{msg, tr, trn};
use std::path::PathBuf;

#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Players,
    Teams,
    League,
    Tournament,
}

const PAGES: [(Page, &str); 4] = [(Page::Players, msg!("Players")), (Page::Teams, msg!("Teams")), (Page::League, msg!("League & Prizes")), (Page::Tournament, msg!("Tournament"))];

const LEARNED: &str = msg!("Techniques the player has and can equip.");
const TECH_FIND: &str = msg!("A prize that lets the player learn a technique they normally couldn't. They still have to Techcopy it in a match.");
const LEARN_ALL: &str = msg!("All but the Jecht Shots (Tidus only) and Aurochs Spirit (Wakka only)");
const DISCARD: &str = msg!("Forget the unsaved changes to this player's techniques and Tech Finds. Other edits are kept.");
const UNTESTED: &str = msg!("No save checked so far had a Tech Find, so try it on a copy first.");
const FIND_ALL: &str = msg!("Lets the player learn every technique but the Jecht Shots and Aurochs Spirit. They still have to Techcopy them in a match.");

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
    /// The kind of technique the card lists. `None` is all of them.
    kind: Option<TechKind>,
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

    /// Undo or redo changed the save: the last edit's message no longer applies.
    pub fn clear_message(&mut self) {
        self.message = None;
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
pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save, saved: &Save) -> bool {
    egui::TopBottomPanel::bottom("blitz_save").show_inside(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            st.save_all.button(ui);
            st.save_all.message(ui);
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE).show_inside(ui, |ui| pages(ui, st, save, saved)).inner
}

fn pages(ui: &mut Ui, st: &mut State, save: &mut Save, saved: &Save) -> bool {
    let mut dirty = false;
    ui.horizontal_wrapped(|ui| {
        for (page, name) in PAGES {
            ui.selectable_value(&mut st.page, page, tr(name));
        }
        ui.separator();
        widgets::drop_menu(ui, tr("Actions"), |ui| dirty |= actions(ui, st, save));
        if let Some(m) = &st.message {
            ui.colored_label(if m.bad { WARN } else { ACCENT }, &m.text);
        }
    });
    if blitz::before_story_tournament(save) {
        ui.colored_label(WARN, tr("The story's Luca tournament isn't over yet. It uses these teams, so changes to the Aurochs may affect it."));
    }
    let problems = blitz::problems(save);
    if !problems.is_empty() {
        let text = match problems.len() {
            1 => problems[0].clone(),
            n => trn!(n, "{n} thing here doesn't look like a normal save. Hover for the list.", "{n} things here don't look like a normal save. Hover for the list.", n),
        };
        ui.colored_label(widgets::REVIEW, format!("⚠ {text}")).on_hover_text(problems.join("\n"));
    }
    if blitz::jecht_shot_unearned(save) {
        let tip = format!("{}\n{}", tr(warnings::JECHT_SHOT_TIP), tr("Fix in the ⚠ list turns it on. So does Jecht Shot Challenge Success under League & Prizes."));
        ui.colored_label(widgets::REVIEW, format!("⚠ {}", tr(warnings::JECHT_SHOT))).on_hover_text(tip);
    }
    ui.separator();
    dirty |= match st.page {
        Page::Players => players(ui, st, save, saved),
        Page::Teams => scroll(ui, "teams", |ui| teams(ui, st, save)),
        Page::League => scroll(ui, "league", |ui| league(ui, st, save)),
        Page::Tournament => scroll(ui, "tournament", |ui| tournament(ui, st, save)),
    };
    if let Some(path) = st.import.take() {
        let done = tr!("Imported the players and teams from {file}.", file = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default());
        let r = import(&path, save);
        dirty |= st.did(r, &done);
    }
    dirty
}

fn import(path: &std::path::Path, save: &mut Save) -> Result<(), String> {
    let from = ffx_core::session::Session::open(path, None)?;
    if from.opened.detection.suspect.is_some() {
        return Err(tr("Nothing imported: that save's checksum doesn't match, so it may be damaged.").into());
    }
    blitz::import_players(save, &from.opened.save)
}

fn actions(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    type Run = fn(&mut Save) -> Result<(), String>;
    const ALL: std::ops::Range<usize> = 0..blitz::PLAYERS;
    let list: [(&str, &str, &str, Run); 4] = [
        (tr("Max All Levels"), tr("Level 99, 9,999 experience and five technique slots for all 60 players"), tr("Every player is at level 99."), |s| blitz::max_levels(s, ALL)),
        (tr("Learn All Techniques (everyone)"), tr("The Jecht Shots stay Tidus's and Aurochs Spirit stays Wakka's"), tr("Every player learned their techniques."), |s| blitz::learn_all(s, ALL)),
        (tr("Get All Tech Finds (everyone)"), tr(FIND_ALL), tr("Every player has every Tech Find."), |s| blitz::find_all(s, ALL)),
        (tr("Reset Tournament"), tr("Back to round 1 with the same teams, no winners and no tournament goals"), tr("The tournament is back at round 1."), blitz::reset_tournament),
    ];
    let mut dirty = false;
    for (label, tip, done, run) in list {
        if ui.button(label).on_hover_text(tip).clicked() {
            dirty |= st.did(run(save), done);
            ui.close_menu();
        }
    }
    ui.separator();
    if ui.button(tr("Import players from another save…")).on_hover_text(tr("Replaces every player and roster. Standings, bracket, prizes and total wins stay.")).clicked() {
        st.import = widgets::file_dialog(tr("Import blitzball players from"), None).pick_file();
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

/// A drag field for a player's or team's number. Returns the new value if it changed.
fn stat(ui: &mut Ui, save: &Save, f: &Stat, i: usize) -> Option<u32> {
    number(ui, f.read(save, i), f.max, f.offset(i), f.size)
}

fn team_name(t: Option<usize>) -> &'static str {
    t.map_or(tr("Free agent"), |t| tr(blitz::TEAMS[t]))
}

// ------------------------------------------------------------------ players

fn players(ui: &mut Ui, st: &mut State, save: &mut Save, saved: &Save) -> bool {
    // A striped list like those of the Characters and Equipment tabs.
    egui::SidePanel::left("blitz_players").resizable(false).exact_width(290.0).show_inside(ui, |ui| {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Search players…")).desired_width(ui.available_width() - 154.0));
            egui::ComboBox::from_id_salt("team_filter").width(130.0).selected_text(st.team.map_or(tr("All players"), |t| team_name((t < 6).then_some(t)))).show_ui(ui, |ui| {
                ui.selectable_value(&mut st.team, None, tr("All players"));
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
            egui::Grid::new("player_list").num_columns(3).striped(true).spacing([gap, 4.0]).show(ui, |ui| {
                for (title, width, indent) in [(tr("Player"), name_w, 6.0), (tr("Level"), level_w, 0.0), (tr("Team"), team_w, 0.0)] {
                    widgets::cell(ui, width, |ui| {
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
                    widgets::cell(ui, name_w, |ui| {
                        if widgets::list_row(ui, st.player == p, blitz::player_name(p)).clicked() {
                            st.player = p;
                        }
                    });
                    widgets::cell(ui, level_w, |ui| {
                        ui.label(blitz::LEVEL.read(save, p).to_string());
                    });
                    widgets::cell(ui, team_w, |ui| {
                        let name = RichText::new(team_name(team));
                        ui.label(if team.is_none() { name.color(MUTED) } else { name });
                    });
                    ui.end_row();
                }
            });
        });
    });
    egui::CentralPanel::default().show_inside(ui, |ui| scroll(ui, "player", |ui| player(ui, st, save, saved))).inner
}

fn player(ui: &mut Ui, st: &mut State, save: &mut Save, saved: &Save) -> bool {
    let p = st.player;
    let mut dirty = false;
    let team = blitz::team_of(save, p);
    ui.horizontal(|ui| {
        ui.label(RichText::new(blitz::player_name(p)).heading().strong());
        ui.label(RichText::new(team_name(team)).color(MUTED));
    });
    if ui.available_width() < 600.0 {
        dirty |= card_fill(ui, tr("Stats"), |ui| stats(ui, st, save, p, team));
        ui.add_space(10.0);
        dirty |= card_fill(ui, tr("Equipped techniques"), |ui| equipped(ui, st, save, p));
    } else {
        let half = (ui.available_width() - 10.0) / 2.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            column(ui, half, |ui| dirty |= card_fill(ui, tr("Stats"), |ui| stats(ui, st, save, p, team)));
            column(ui, half, |ui| dirty |= card_fill(ui, tr("Equipped techniques"), |ui| equipped(ui, st, save, p)));
        });
    }
    ui.add_space(10.0);
    let counts = unsaved_techs(save, saved, p);
    dirty |= widgets::card_fill_with_note(ui, tr("Techniques"), &counts, "", |ui| techniques(ui, st, save, saved, p));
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
        ui.label(tr(blitz::LEVEL.label));
        if let Some(v) = stat(ui, save, &blitz::LEVEL, p) {
            dirty |= st.did(blitz::set_level(save, p, v), "");
        }
        ui.end_row();
        for f in [blitz::EXPERIENCE, blitz::CONTRACT, blitz::SALARY, blitz::LEAGUE_GOALS, blitz::TOURNAMENT_GOALS] {
            ui.label(tr(f.label));
            ui.horizontal(|ui| {
                if f == blitz::CONTRACT && team.is_none() && !blitz::unlimited(save, p) {
                    ui.label(RichText::new(tr("No team")).color(MUTED)).on_hover_text(tr("Sign them on the Teams page to give them a contract."));
                    return;
                }
                if let Some(v) = stat(ui, save, &f, p) {
                    dirty |= st.did(f.write(save, p, v), "");
                }
                if f == blitz::EXPERIENCE {
                    ui.label(RichText::new(tr("doesn't follow the level")).small().color(MUTED)).on_hover_text(tr("The experience each level needs isn't known, so the two are set separately."));
                } else if f == blitz::CONTRACT && f.read(save, p) == blitz::NO_LIMIT as u32 {
                    ui.label(RichText::new(tr("no limit")).small().color(MUTED));
                }
            });
            ui.end_row();
        }
    });
    if ui.button(tr("Max level")).on_hover_text(tr("Level 99, 9,999 experience and five technique slots")).clicked() {
        dirty |= st.did(blitz::max_levels(save, p..p + 1), "");
    }
    dirty
}

fn equipped(ui: &mut Ui, st: &mut State, save: &mut Save, p: usize) -> bool {
    let mut dirty = false;
    let open = blitz::slots(save, p);
    egui::Grid::new("equipped").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Open slots"));
        ui.horizontal(|ui| {
            ui.label(open.to_string()).on_hover_text(offset_tip(blitz::SLOTS + p, 1));
            let level = blitz::LEVEL.read(save, p);
            let right = blitz::slots_at(level);
            if open != right {
                ui.label(RichText::new(tr!("level {level} opens {n}", level, n = right)).small().color(widgets::REVIEW)).on_hover_text(tr("Changing the level sets the slots. So does Fix in the ⚠ list."));
            }
        });
        ui.end_row();
        for slot in 0..blitz::TECH_SLOTS {
            ui.label(tr!("Slot {slot}", slot = slot + 1));
            let now = blitz::equipped(save, p, slot);
            if slot >= open {
                let text = if now == 0 { tr!("Opens at level {level}", level = blitz::SLOT_LEVELS[slot]) } else { tr!("{technique}, opens at level {level}", technique = blitz::tech_name(now as usize), level = blitz::SLOT_LEVELS[slot]) };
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
    ui.checkbox(&mut st.all_techs, tr("Offer techniques they haven't learned")).on_hover_text(tr("Picking one also teaches it."));
    dirty
}

/// What changed in a player's Learned and Tech Find lists since the last save.
fn unsaved_techs(save: &Save, saved: &Save, p: usize) -> [Unsaved; 3] {
    let changed = |has: fn(&Save, usize, usize) -> bool, on: bool| (1..=blitz::TECHS).filter(|&t| has(save, p, t) == on && has(saved, p, t) != on).map(blitz::tech_name).collect::<Vec<_>>();
    let removed = [changed(blitz::knows, false), changed(blitz::found, false)].concat();
    [
        Unsaved { names: changed(blitz::knows, true), what: |n| trn!(n, "{n} to learn", "{n} to learn", n), state: Unlock::TurningOn },
        Unsaved { names: changed(blitz::found, true), what: |n| trn!(n, "{n} to tech", "{n} to tech", n), state: Unlock::TurningOn },
        Unsaved { names: removed, what: |n| trn!(n, "{n} to remove", "{n} to remove", n), state: Unlock::TurningOff },
    ]
}

/// The techniques a player has learned, or their Tech Finds: a list of what is there, and a picker with the rest.
fn techniques(ui: &mut Ui, st: &mut State, save: &mut Save, saved: &Save, p: usize) -> bool {
    let has = |save: &Save, t: usize, found: bool| if found { blitz::found(save, p, t) } else { blitz::knows(save, p, t) };
    ui.horizontal_wrapped(|ui| {
        for (found, name, tip) in [(false, tr("Learned"), tr(LEARNED)), (true, tr("Tech Find"), tr(TECH_FIND))] {
            let n = (1..=blitz::TECHS).filter(|&t| has(save, t, found)).count();
            ui.selectable_value(&mut st.finds, found, format!("{name} ({n})")).on_hover_text(tip);
        }
        if st.finds {
            ui.label(RichText::new(tr("untested")).small().color(WARN)).on_hover_text(tr(UNTESTED));
        }
    });
    let found = st.finds;
    let kind = |t: usize, k: Option<TechKind>| k.is_none_or(|k| TechKind::of(t) == k);
    ui.horizontal_wrapped(|ui| {
        let count = |k| (1..=blitz::TECHS).filter(|&t| kind(t, k) && has(save, t, found)).count();
        widgets::kind_tabs(ui, &mut st.kind, &TechKind::ALL, TechKind::name, count);
    });
    let shown = st.kind;
    let set = |save: &mut Save, t: usize, on: bool| if found { blitz::set_found(save, p, t, on) } else { blitz::set_known(save, p, t, on) };
    let free = |save: &Save, t: usize| (if found { blitz::can_find(t) } else { blitz::can_learn(p, t) }) && !has(save, t, found) && kind(t, shown);
    ui.add_space(4.0);
    let known: Vec<usize> = (1..=blitz::TECHS).filter(|&t| has(save, t, found) && kind(t, shown)).collect();
    let line = |&t: &usize| {
        let (o, b) = blitz::tech_flag(p, t, found);
        widgets::Listed { name: blitz::tech_name(t), tip: widgets::bit_tip(o + b / 8, b % 8), added: !has(saved, t, found) }
    };
    let list: Vec<_> = known.iter().map(line).collect();
    let (add, all, all_tip) = if found { (tr("Add Tech Find…"), tr("Get all"), tr(FIND_ALL)) } else { (tr("Add technique…"), tr("Learn all"), tr(LEARN_ALL)) };
    let all_tip = shown.map_or(all_tip.to_string(), |k| tr!("Everything under {kind}. {tip}", kind = k.name(), tip = all_tip));
    let text = widgets::ListText { add, none: tr("No match. Techniques on the\nlist aren't offered."), all, all_tip: &all_tip, discard_tip: tr(DISCARD) };
    let remove_tip = if found { tr("Remove") } else { tr("Remove. If it is equipped, it comes off.") };
    let offered = |e: &tables::Entry| free(save, e.id() as usize);
    let r = match widgets::add_list(ui, "techs", tables::BLITZ_TECHNIQUES, &text, &mut st.combo_filter, &list, remove_tip, blitz::techs_differ(save, saved, p), offered) {
        Some(ListEdit::Add(e)) => set(save, e.id() as usize, true),
        Some(ListEdit::All) => {
            let all: Vec<usize> = (1..=blitz::TECHS).filter(|&t| free(save, t)).collect();
            all.into_iter().try_for_each(|t| set(save, t, true))
        }
        Some(ListEdit::Discard) => blitz::restore_techs(save, saved, p),
        Some(ListEdit::Remove(i)) => set(save, known[i], false),
        None => return false,
    };
    st.did(r, "")
}

/// The Aurochs first.
const TEAM_ORDER: [usize; 6] = [blitz::AUROCHS, 0, 1, 2, 3, 4];

fn teams(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    ui.label(RichText::new(tr("Picking a player from another team swaps the two. A free agent gets a 10-game contract, and whoever they replace becomes a free agent.")).small().color(MUTED));
    let cols = if ui.available_width() > 900.0 { 3 } else { 2 };
    let w = (ui.available_width() - 10.0 * (cols as f32 - 1.0)) / cols as f32;
    for row in TEAM_ORDER.chunks(cols) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for &t in row {
                column(ui, w, |ui| dirty |= card_fill(ui, tr(blitz::TEAMS[t]), |ui| team(ui, st, save, t)));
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
            let label = ui.label(RichText::new(tr(blitz::POSITIONS[place])).small().color(MUTED));
            if place > len {
                // Only the next free place can be filled.
                label.on_hover_text(tr("Fill the place above first."));
                ui.label(RichText::new(tr("Empty")).color(MUTED));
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
                widgets::table_picker(ui, ("member", t, place), tables::BLITZ_PLAYERS, tr("Empty"), width, &mut st.combo_filter, tip, tr("Nobody is free"), keep)
            };
            if let Some(e) = pick {
                dirty |= st.did(blitz::sign(save, t, place, e.id() as usize), "");
            }
            if place < len {
                let why = blitz::release_blocked(save, t, place);
                if ui.add_enabled(why.is_none(), egui::Button::new("×").small()).on_hover_text(tr("Release")).on_disabled_hover_text(why.unwrap_or_default()).clicked() {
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
            dirty |= card_fill(ui, tr("League"), |ui| standings(ui, st, save));
            ui.add_space(10.0);
            dirty |= card_fill(ui, tr("Records"), |ui| records(ui, st, save));
        });
        column(ui, half, |ui| dirty |= card_fill(ui, tr("Prizes"), |ui| prizes(ui, st, save)));
    });
    dirty
}

fn standings(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    let started = blitz::league_started(save);
    ui.horizontal(|ui| {
        ui.label(tr("Round"));
        let now = [save.u8(blitz::LEAGUE_ROUND).unwrap_or(0)];
        // Without a line-up only going back to the start makes sense.
        let any = started || st.any_round;
        let pick = widgets::table_combo_where(ui, "league_round", tables::BLITZ_LEAGUE_STATUS, &now, 140.0, &mut st.combo_filter, offset_tip(blitz::LEAGUE_ROUND, 1), |e| any || matches!(e.id(), 0 | 10));
        if let Some(e) = pick {
            dirty |= st.did(save.set(blitz::LEAGUE_ROUND, e.code), "");
        }
    });
    if started {
        ui.label(RichText::new(tr("The round's match-ups are stored separately and aren't changed. How the game picks them isn't known, so the next match may not be the one you expect.")).small().color(WARN));
    } else {
        ui.label(RichText::new(tr("No league line-up was found in this save, so later rounds would have no matches.")).small().color(WARN));
        ui.checkbox(&mut st.any_round, tr("Allow any round"));
    }
    ui.add_space(4.0);
    egui::Grid::new("standings").num_columns(3).striped(true).spacing([18.0, 6.0]).show(ui, |ui| {
        ui.label("");
        for f in [blitz::WINS, blitz::LOSSES] {
            ui.label(RichText::new(tr(f.label)).small().color(MUTED));
        }
        ui.end_row();
        for t in TEAM_ORDER {
            ui.label(tr(blitz::TEAMS[t]));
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
        ui.label(tr("Total games won"));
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
            ui.label(tr(label));
            let now = save.get(off, 2).map(<[u8]>::to_vec).unwrap_or_default();
            let keep = |e: &tables::Entry| blitz::is_prize(u16::from_be_bytes([e.code[0], e.code[1]]));
            let width = (ui.available_width() - 20.0).clamp(120.0, 210.0);
            if let Some(e) = widgets::table_combo_where(ui, ("prize", off), tables::BLITZ_PRIZES, &now, width, &mut st.combo_filter, offset_tip(off, 2), keep) {
                dirty |= st.did(save.set(off, &[e.code[1], e.code[0]]), "");
            }
            ui.end_row();
        }
    });
    ui.label(RichText::new(tr("A number after a name tells prizes with the same item apart. They may differ in quantity.")).small().color(MUTED));
    dirty
}

// ------------------------------------------------------------------ tournament

fn tournament(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    ui.horizontal(|ui| {
        ui.label(tr("Status"));
        let now = save.u8(blitz::TOURNAMENT_STATUS).unwrap_or(0);
        let keep = |e: &tables::Entry| blitz::status_blocked(save, e.id()).is_none();
        if let Some(e) = widgets::table_combo_where(ui, "status", tables::BLITZ_TOURNAMENT_STATUS, &[now], 180.0, &mut st.combo_filter, offset_tip(blitz::TOURNAMENT_STATUS, 1), keep) {
            dirty |= st.did(blitz::set_status(save, e.id()), "");
        }
        if blitz::status_blocked(save, 22).is_some() {
            // What `status_blocked` can say, in the middle of a sentence.
            let why = if blitz::has_bracket(save) { tr("Later rounds: pick the winners of the earlier rounds first.") } else { tr("Later rounds: set up a bracket first.") };
            ui.label(RichText::new(why).small().color(MUTED));
        }
    });
    if blitz::round(save).is_some() {
        ui.colored_label(WARN, tr("A running tournament hasn't been tested on a real save. Try it on a copy first."));
    }
    ui.add_space(6.0);
    if !blitz::has_bracket(save) {
        ui.label(tr("This save hasn't had a tournament yet, so there is no bracket."));
        if ui.button(tr("Set up a bracket")).clicked() {
            dirty |= st.did(blitz::new_bracket(save), "");
        }
        return dirty;
    }
    let w = (ui.available_width() - 20.0) / 3.0;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        column(ui, w, |ui| {
            dirty |= card_fill(ui, tr("Teams"), |ui| bracket_teams(ui, st, save));
        });
        column(ui, w, |ui| {
            for (m, title) in [(Match::First, tr("Round 1: teams 2 and 3")), (Match::Second, tr("Round 1: teams 5 and 6")), (Match::Third, tr("Round 2: team 1"))] {
                dirty |= card_fill(ui, title, |ui| winner(ui, st, save, m));
                ui.add_space(10.0);
            }
        });
        column(ui, w, |ui| {
            for (m, title) in [(Match::Fourth, tr("Round 2: team 4")), (Match::Consolation, tr("Round 3: third place")), (Match::Final, tr("Round 3: final"))] {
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
            ui.label(if place % 3 == 0 { tr!("{n} (bye)", n = place + 1) } else { (place + 1).to_string() });
            let off = blitz::bracket_offset(place);
            let now = save.u8(off).unwrap_or(0);
            let width = (ui.available_width() - 20.0).clamp(100.0, 150.0);
            if let Some(e) = widgets::table_combo_where(ui, ("bracket", place), tables::BLITZ_TEAMS, &[now], width, &mut st.combo_filter, offset_tip(off, 1), |e| e.id() < 6) {
                dirty |= st.did(blitz::set_bracket_team(save, place, e.id()), "");
            }
            ui.end_row();
        }
    });
    ui.label(RichText::new(tr("Picking a team swaps the two places. Results they no longer fit are cleared.")).small().color(MUTED));
    dirty
}

/// The two teams of a match, with the winner picked.
fn winner(ui: &mut Ui, st: &mut State, save: &mut Save, m: Match) -> bool {
    let mut dirty = false;
    let now = m.winner(save);
    let can = blitz::can_decide(save, m);
    for t in m.teams(save) {
        let name = blitz::TEAMS.get(t as usize).map_or(tr("Undecided"), |team| tr(team));
        let r = ui.add_enabled(can, egui::RadioButton::new(can && now == t, name)).on_hover_text(offset_tip(m.offset(), 1));
        if r.on_disabled_hover_text(tr("Not played yet")).clicked() {
            dirty |= st.did(blitz::set_winner(save, m, t), "");
        }
    }
    if can && now != blitz::UNDECIDED && blitz::round(save).is_none() && ui.small_button(tr("Clear")).clicked() {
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
                        egui::CentralPanel::default().show(ctx, |ui| assert!(!show(ui, &mut st, &mut now, &s)));
                    });
                }
                assert_eq!(now.buf, s.buf);
            }
        }
    }
}
