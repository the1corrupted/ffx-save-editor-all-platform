//! Monster Arena window: the fiends caught, and the arena's own creations.

use crate::widgets::{self, card_fill, card_fill_with_button, number, ACCENT, MUTED, OK, REVIEW, WARN};
use eframe::egui::{self, RichText, Ui};
use ffx_core::bits::MultiFlag;
use ffx_core::arena::{self, Needs, Progress, CREATIONS, KINDS, NEMESIS};
use ffx_core::monsters::{ARENA, MOST};
use ffx_core::save::Save;
use ffx_core::translate::{fill, list, msg, tr, trn};

#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Fiends,
    Creations,
}

#[derive(Default)]
pub struct State {
    pub open: bool,
    page: Page,
    /// Why the last edit failed.
    error: String,
    pub save_all: widgets::SaveAll,
}

impl State {
    /// Another save was opened.
    pub fn new_save(&mut self) {
        *self = State { open: self.open, page: self.page, ..Default::default() };
    }

    fn did(&mut self, r: Result<(), String>) {
        self.error = r.err().unwrap_or_default();
    }
}

const NO_REWARD: &str = msg!("Unlocks it right away, without the reward the arena's owner gives for it. To get the reward, catch the fiends instead and talk to him.");
const CATCH: &str = msg!("Adds the fiends it still needs. The arena's owner then creates it and gives you the reward when you talk to him.");
const TWO_FILLED_IN: &str = msg!("The game counts two entries that can't be caught, and fills them in when the arena reopens. They are empty here, so the creations of Besaid and Inside Sin can't be unlocked.");
const MET: &str = msg!("Your first conversation with the owner, where you agree to catch fiends for him. Unticking it also closes the arena.");
const REOPENED: &str = msg!("The game does this once you catch one of each fiend in the Calm Lands and talk to the owner. Ticking it here skips that.");
const HALF: &str = msg!("The arena's owner counts these as done, but they aren't on the list to fight, so they would never come up: {names}. Chapter Skip did this in older versions of the editor. After Fix, he can create them again.");

/// Draws the window.
pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save) {
    egui::TopBottomPanel::bottom("arena_save").show_inside(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            st.save_all.button(ui);
            st.save_all.message(ui);
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE).show_inside(ui, |ui| {
        let caught = ARENA.iter().flat_map(|g| g.fields);
        let (some, all) = (caught.clone().filter(|f| f.read(save).is_ok_and(|n| n > 0)).count(), caught.count());
        let unlocked = (0..CREATIONS.len()).filter(|&i| arena::unlocked(save, i)).count();
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut st.page, Page::Fiends, tr!("Fiends ({done} of {all})", done = some, all));
            ui.selectable_value(&mut st.page, Page::Creations, tr!("Creations ({done} of {all})", done = unlocked, all = CREATIONS.len()));
            ui.separator();
            widgets::drop_menu(ui, tr("Actions"), |ui| actions(ui, st, save));
            owner(ui, st, save);
            if !st.error.is_empty() {
                ui.colored_label(WARN, &st.error);
            }
        });
        notes(ui, st, save);
        ui.separator();
        egui::ScrollArea::vertical().id_salt(st.page == Page::Fiends).auto_shrink([false; 2]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            match st.page {
                Page::Fiends => fiends(ui, st, save),
                Page::Creations => creations(ui, st, save),
            }
        });
    });
}

fn actions(ui: &mut Ui, st: &mut State, save: &mut Save) {
    type Run = fn(&mut Save) -> Result<(), String>;
    let entries: [(&str, &str, Run); 4] = [
        (tr("Catch at least 1 of every fiend"), tr("Enough for every area's creation"), |s| arena::catch_all(s, 1)),
        (tr("Catch 10 of every fiend"), tr("Enough for every creation. Nemesis also needs all the others beaten."), |s| arena::catch_all(s, MOST)),
        (tr("Unlock every creation"), tr(NO_REWARD), |s| (0..CREATIONS.len()).try_for_each(|i| CREATIONS[i].unlocked.write(s, true).map(drop))),
        (tr("Mark every creation as beaten"), tr("Nemesis needs all the others beaten."), |s| (0..CREATIONS.len()).try_for_each(|i| arena::set_beaten(s, i, true))),
    ];
    for (label, tip, run) in entries {
        if widgets::menu_item(ui, label, tip) {
            st.did(run(save));
        }
    }
}

/// The checkboxes for how far you are with the arena's owner.
fn owner(ui: &mut Ui, st: &mut State, save: &mut Save) {
    let tip = |text, flag: &MultiFlag| {
        let bits: Vec<_> = flag.bits.iter().map(|b| widgets::bit_tip(b.offset, b.bit.into())).collect();
        format!("{}\n\n{}", tr(text), bits.join("\n"))
    };
    if let Some(on) = widgets::checkbox_with_tip(ui, tr("Talked to the owner"), arena::is_met(save), tip(MET, &arena::MET)) {
        st.did(arena::set_met(save, on));
    }
    if let Some(on) = widgets::checkbox_with_tip(ui, tr("Arena reopened"), arena::is_open(save), tip(REOPENED, &arena::REOPENED)) {
        st.did(arena::set_open(save, on));
    }
}

/// What is unusual about the arena in this save.
fn notes(ui: &mut Ui, st: &mut State, save: &mut Save) {
    if !arena::is_open(save) {
        ui.colored_label(WARN, tr("The arena hasn't reopened yet. In the game, catch one of each fiend in the Calm Lands and talk to the owner. Or tick Arena reopened here."));
    }
    let half: Vec<&str> = arena::half_unlocked(save).into_iter().map(|i| tr(CREATIONS[i].name)).collect();
    let empty = arena::not_filled_in(save);
    if half.is_empty() && !empty {
        return;
    }
    let mut tip = vec![];
    if !half.is_empty() {
        tip.push(fill(tr(HALF), &[("names", &list(&half))]));
    }
    if empty {
        tip.push(tr(TWO_FILLED_IN).to_string());
    }
    ui.horizontal(|ui| {
        ui.colored_label(REVIEW, format!("⚠ {}", tr("Some creations can't be unlocked in the game with this save."))).on_hover_text(tip.join("\n\n"));
        if ui.small_button(tr("Fix")).on_hover_text(tip.join("\n\n")).clicked() {
            st.did(arena::repair(save));
        }
    });
}

/// `count` cards in as many columns as fit, each in the column that is the shortest so far by `size`.
fn cards(ui: &mut Ui, count: usize, width: f32, size: impl Fn(usize) -> usize, mut card: impl FnMut(&mut Ui, usize)) {
    let columns = ((ui.available_width() / width) as usize).clamp(1, 3);
    let mut parts = vec![(0, vec![]); columns];
    for i in 0..count {
        if let Some(shortest) = parts.iter_mut().min_by_key(|p| p.0) {
            shortest.0 += size(i);
            shortest.1.push(i);
        }
    }
    ui.columns(columns, |uis| {
        for (ui, (_, part)) in uis.iter_mut().zip(&parts) {
            for &i in part {
                ui.push_id(i, |ui| card(ui, i));
                ui.add_space(8.0);
            }
        }
    });
}

// ------------------------------------------------------------------ fiends

/// One card for each area, with the creation it leads to.
fn fiends(ui: &mut Ui, st: &mut State, save: &mut Save) {
    cards(ui, ARENA.len(), 270.0, |i| ARENA[i].fields.len() + 4, |ui, i| {
        let area = &ARENA[i];
        let done = area.fields.iter().filter(|f| f.read(save).is_ok_and(|n| n > 0)).count();
        let note = tr!("{done} of {all}", done, all = area.fields.len());
        let mut r = Ok(());
        let all = card_fill_with_button(ui, tr(area.title), &note, tr("10 of each"), |ui| {
            egui::Grid::new("fiends").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
                for f in area.fields {
                    let n = f.read(save).unwrap_or(0);
                    let name = RichText::new(tr(f.label));
                    widgets::cell(ui, 150.0, |ui| {
                        ui.label(if n == 0 { name.color(MUTED) } else { name });
                    });
                    if let Some(v) = number(ui, n, MOST, f.offset, f.size) {
                        r = f.write(save, v).map(drop);
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr(CREATIONS[i].name)).small().color(MUTED));
                status(ui, save, i);
            });
        });
        if all {
            r = area.fields.iter().try_for_each(|f| f.write(save, MOST).map(drop));
        }
        if r.is_err() {
            st.did(r);
        }
    });
}

// ------------------------------------------------------------------ creations

fn creations(ui: &mut Ui, st: &mut State, save: &mut Save) {
    let cards_of = [
        (tr("Area Conquest"), tr("One of every fiend in an area")),
        (tr("Species Conquest"), tr("Several of every fiend of a species")),
        (tr("Original Creations"), tr("For completing the others")),
    ];
    cards(ui, KINDS.len(), 395.0, |k| KINDS[k].len(), |ui, k| {
        let (title, about) = cards_of[k];
        card_fill(ui, title, |ui| {
            ui.label(RichText::new(about).small().color(MUTED));
            egui::Grid::new("creations").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
                for head in [tr("Unlocked"), tr("Progress"), tr("Beaten"), ""] {
                    ui.label(RichText::new(head).small().color(MUTED));
                }
                ui.end_row();
                for i in KINDS[k].clone() {
                    ui.push_id(i, |ui| creation(ui, st, save, i));
                    // As wide as the longest text, so that the columns stay where they are.
                    widgets::cell(ui, 125.0, |ui| status(ui, save, i));
                    beaten(ui, st, save, i);
                    let done = arena::progress(save, CREATIONS[i].needs).complete();
                    if ui.add_enabled(!done, egui::Button::new(tr("Catch")).small()).on_hover_text(tr(CATCH)).on_disabled_hover_text(tr("Everything it needs is caught.")).clicked() {
                        st.did(arena::catch_for(save, i));
                    }
                    ui.end_row();
                }
            });
        });
    });
}

/// The checkbox that unlocks a creation.
fn creation(ui: &mut Ui, st: &mut State, save: &mut Save, i: usize) {
    let c = &CREATIONS[i];
    let mut on = arena::unlocked(save, i);
    let bits = c.unlocked.bits.iter().map(|b| widgets::bit_tip(b.offset, b.bit.into())).collect::<Vec<_>>().join("\n");
    let half = arena::is_mixed(save, i);
    let r = ui.add(egui::Checkbox::new(&mut on, tr(c.name)).indeterminate(half)).on_hover_text(format!("{}\n\n{bits}", tr(NO_REWARD)));
    if r.changed() {
        st.did(c.unlocked.write(save, on).map(drop));
    }
}

fn beaten(ui: &mut Ui, st: &mut State, save: &mut Save, i: usize) {
    let mut on = arena::beaten(save, i);
    let (offset, bit) = arena::beaten_place(i);
    if ui.checkbox(&mut on, "").on_hover_text(widgets::bit_tip(offset, bit)).changed() {
        st.did(arena::set_beaten(save, i, on));
    }
}

/// How far a creation is, with what it still needs on hover.
fn status(ui: &mut Ui, save: &Save, i: usize) {
    let p = arena::progress(save, CREATIONS[i].needs);
    let (text, color) = if arena::unlocked(save, i) {
        (tr("Unlocked").to_string(), OK)
    } else if arena::ready(save, i) {
        (tr("Ready: talk to the owner").to_string(), ACCENT)
    } else if p.complete() {
        // Only Nemesis has another condition.
        let Progress { done, all } = arena::beaten_before_nemesis(save);
        (tr!("{done} of {all} beaten", done, all), MUTED)
    } else {
        (tr!("{done} of {all}", done = p.done, all = p.all), MUTED)
    };
    ui.label(RichText::new(text).small().color(color)).on_hover_ui(|ui| {
        ui.set_max_width(360.0);
        needs(ui, save, i);
    });
}

/// What a creation takes, and which fiends are still missing.
fn needs(ui: &mut Ui, save: &Save, i: usize) {
    let c = &CREATIONS[i];
    ui.label(match c.needs {
        Needs::Area(a) => tr!("Takes 1 of every fiend of this area: {place}.", place = tr(ARENA[a].title)),
        Needs::Each(n, _) => tr!("Takes {n} of each of these fiends.", n),
        Needs::Areas(n) => tr!("Takes all the fiends of {n} areas.", n),
        Needs::Species(n) => tr!("Takes all the fiends of {n} species.", n),
        Needs::Every(n) => tr!("Takes {n} of every fiend.", n),
        Needs::Everything => tr!("Takes {n} of every fiend, and all the other creations beaten.", n = MOST),
    });
    if i == NEMESIS {
        let Progress { done, all } = arena::beaten_before_nemesis(save);
        ui.label(RichText::new(tr!("{done} of {all} beaten", done, all)).color(MUTED));
    }
    let (each, which) = arena::fiends(c.needs);
    let missing: Vec<usize> = which.into_iter().filter(|&n| arena::caught(save, n) < each).collect();
    const SHOWN: usize = 12;
    for &n in missing.iter().take(SHOWN) {
        if let Some(f) = arena::fiend(n) {
            ui.label(RichText::new(tr!("{fiend}: {n} of {all}", fiend = tr(f.label), n = arena::caught(save, n), all = each)).color(ACCENT));
        }
    }
    if missing.len() > SHOWN {
        let rest = missing.len() - SHOWN;
        ui.label(RichText::new(trn!(rest, "and {n} more", "and {n} more", n = rest)).color(MUTED));
    }
}

#[cfg(test)]
#[path = "../tests/unit/arena_window.rs"]
pub mod tests;
