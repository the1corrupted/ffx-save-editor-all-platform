//! Misc / Flags tab: whole-save numbers, story and sidequest flags, optional bosses, and the
//! global overdrive / special-ability unlocks.

use crate::unmapped_view;
use crate::widgets::{self, card_fill, number, offset_tip, MUTED};
use eframe::egui::{self, RichText, Ui};
use ffx_core::actions::{self, MISC_ACTIONS};
use ffx_core::flags::{Flag, OVERDRIVES, SPECIAL_ABILITIES};
use ffx_core::misc::{Field, Group, Kind, GAME_TIME, GROUPS};
use ffx_core::monsters::ARENA;
use ffx_core::save::Save;
use ffx_core::translate::tr;

/// Space between cards.
const GAP: f32 = 10.0;

/// Seconds as h:mm:ss, the way the game's save screen shows play time.
pub fn clock(secs: u32) -> String {
    format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// Narrowest a card column may get before the layout drops a column.
const MIN_COL: f32 = 330.0;

#[derive(Default)]
pub struct State {
    combo_filter: String,
    confirm: Option<usize>,
    /// Card heights measured last frame, for balancing the columns.
    heights: Vec<f32>,
    /// (width, column cap): a card was wider than its column at this width, so use fewer.
    col_cap: Option<(f32, usize)>,
    pub unmapped: unmapped_view::State,
}

/// Rows of a name and its value. `filter` is what was typed to search in an open list.
pub fn fields(ui: &mut Ui, filter: &mut String, save: &mut Save, id: &str, fs: &[Field]) -> bool {
    let mut dirty = false;
    egui::Grid::new(id).num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
        for f in fs {
            let Ok(v) = f.read(save) else { continue };
            ui.label(tr(f.label));
            match f.kind {
                Kind::Number { size } => {
                    ui.horizontal(|ui| {
                        if let Some(n) = number(ui, v, f.max(), f.offset, size) {
                            dirty |= f.write(save, n).is_ok();
                        }
                        if f.offset == GAME_TIME {
                            ui.label(RichText::new(clock(v)).color(MUTED)).on_hover_text(tr("Hours:minutes:seconds"));
                        }
                    });
                }
                Kind::Float32 => {
                    // Stored as a float; shown and edited as whole gil.
                    if let Some(n) = number(ui, v, f.max(), f.offset, 4) {
                        dirty |= f.write(save, n).is_ok();
                    }
                }
                Kind::Choice(t) => {
                    if let Some(e) = widgets::table_combo(ui, (id, f.offset), t, &[v as u8], 140.0, filter, offset_tip(f.offset, 1)) {
                        dirty |= f.write(save, e.id() as u32).is_ok();
                    }
                }
            }
            ui.end_row();
        }
    });
    dirty
}

fn group(ui: &mut Ui, st: &mut State, save: &mut Save, g: &Group) -> bool {
    let mut dirty = false;
    card_fill(ui, tr(g.title), |ui| {
        if !g.fields.is_empty() {
            dirty |= fields(ui, &mut st.combo_filter, save, g.title, g.fields);
        }
        for f in g.flags {
            dirty |= widgets::multi_flag(ui, save, f);
        }
    });
    dirty
}

/// How many of each fiend were captured, one section for each area.
fn arena(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    card_fill(ui, tr("Monster Arena Captures"), |ui| {
        for area in ARENA {
            let done = area.fields.iter().filter(|f| f.read(save).is_ok_and(|n| n > 0)).count();
            egui::CollapsingHeader::new(tr!("{place} ({done} of {n})", place = tr(area.title), done, n = area.fields.len())).id_salt(area.title).show(ui, |ui| {
                dirty |= fields(ui, &mut st.combo_filter, save, area.title, area.fields);
            });
        }
    });
    dirty
}

fn single_bits(ui: &mut Ui, save: &mut Save, id: &str, list: &[Flag], cols: usize) -> bool {
    let mut dirty = false;
    let min_col = ui.spacing().interact_size.x;
    widgets::columns_grid(ui, id, list, cols, min_col, |ui, f| {
        if let Ok(on) = save.bit(f.offset, f.bit) {
            if let Some(v) = widgets::bit_checkbox(ui, tr(f.label), on, f.offset, f.bit) {
                dirty |= save.set_bit(f.offset, f.bit, v).is_ok();
            }
        }
    });
    dirty
}

fn overdrive_list(ui: &mut Ui, save: &mut Save, shown: &Save, saved: &Save, cols: usize) -> bool {
    let mut dirty = false;
    let min_col = ui.spacing().interact_size.x;
    let all: Vec<usize> = (0..OVERDRIVES.len()).collect();
    widgets::columns_grid(ui, "ods", &all, cols, min_col, |ui, &i| dirty |= widgets::overdrive_checkbox(ui, save, shown, saved, i));
    dirty
}

fn run_action(save: &mut Save, i: usize) -> bool {
    (MISC_ACTIONS[i].run)(save).is_ok()
}

/// `shown` is the save with the pending grid changes, `saved` as it was last opened or saved.
pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save, shown: &Save, saved: &Save) -> bool {
    if st.unmapped.is_open() {
        return unmapped_view::show(ui, &mut st.unmapped, save);
    }
    let mut dirty = false;
    if let Some(i) = st.confirm {
        let a = &MISC_ACTIONS[i];
        widgets::dialog(ui.ctx(), tr(a.label), |ui| {
            ui.set_max_width(420.0);
            ui.label(tr(a.confirm.unwrap_or("")));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tr(a.label)).clicked() {
                    dirty |= run_action(save, i);
                    st.confirm = None;
                }
                if ui.button(tr("Cancel")).clicked() {
                    st.confirm = None;
                }
            });
        });
    }
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        // Keep clear of the scroll bar, which floats over the content's right edge.
        let full = ui.available_width() - 12.0;
        ui.set_max_width(full);
        ui.add_space(6.0);
        card_fill(ui, tr("Actions"), |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, a) in MISC_ACTIONS.iter().enumerate() {
                    if ui.button(tr(a.label)).clicked() {
                        if a.confirm.is_some() {
                            st.confirm = Some(i);
                        } else {
                            dirty |= run_action(save, i);
                        }
                    }
                }
            });
        });
        ui.add_space(GAP);

        // Masonry: as many equal columns as fit, each card going to the shortest column. Heights
        // come from the previous frame (first frame: an estimate from the row count).
        let w = ui.available_width();
        let mut n = (((w + GAP) / (MIN_COL + GAP)).floor() as usize).clamp(1, 6);
        match st.col_cap {
            Some((cw0, cap)) if (cw0 - w).abs() < 1.0 => n = n.min(cap),
            _ => st.col_cap = None,
        }
        let cw = (w - GAP * (n - 1) as f32) / n as f32;
        // Cards: every misc group, then the two long bit lists (they fill the short columns) and the arena.
        let arena_card = GROUPS.len() + 2;
        let count = arena_card + 1;
        let bit_cols = ((cw / 165.0).floor() as usize).max(1);
        st.heights.resize(count, 0.0);
        let mut cols: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut used = vec![0.0f32; n];
        for i in 0..count {
            let rows = match GROUPS.get(i) {
                Some(g) => g.fields.len() + g.flags.len(),
                None if i == arena_card => ARENA.len(),
                None if i == GROUPS.len() => OVERDRIVES.len().div_ceil(bit_cols),
                None => SPECIAL_ABILITIES.len().div_ceil(bit_cols),
            };
            let h = if st.heights[i] > 0.0 { st.heights[i] } else { 60.0 + 30.0 * rows as f32 };
            let c = (0..n).min_by(|&a, &b| used[a].total_cmp(&used[b])).unwrap_or(0);
            cols[c].push(i);
            used[c] += h + GAP;
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for col in &cols {
                let r = ui.allocate_ui_with_layout(egui::vec2(cw, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(cw);
                    for &i in col {
                        let top = ui.cursor().min.y;
                        dirty |= match GROUPS.get(i) {
                            Some(g) => group(ui, st, save, g),
                            None if i == arena_card => arena(ui, st, save),
                            None if i == GROUPS.len() => card_fill(ui, tr("Overdrives (all characters)"), |ui| {
                                ui.label(RichText::new(tr("The same switches as on the Characters tab, plus the battle commands.")).small().color(MUTED));
                                overdrive_list(ui, save, shown, saved, bit_cols)
                            }),
                            None => card_fill(ui, tr("Special Abilities (all characters)"), |ui| {
                                ui.label(RichText::new(tr("Aeon and Yojimbo commands; their early-game meaning is unverified.")).small().color(MUTED));
                                single_bits(ui, save, "specials", SPECIAL_ABILITIES, bit_cols)
                            }),
                        };
                        st.heights[i] = ui.cursor().min.y - top;
                        ui.add_space(GAP);
                    }
                });
                if r.response.rect.width() > cw + 1.0 && n > 1 {
                    // Some card can't shrink to this column width: one column fewer next frame.
                    st.col_cap = Some((w, n - 1));
                    ui.ctx().request_repaint();
                }
            }
        });

        ui.add_space(GAP);
        unmapped_view::advanced(ui, &mut st.unmapped);
        ui.add_space(GAP);
    });
    if dirty {
        // The Java Misc dialog's Apply copies the game time to 16-19 and refreshes Rikku's
        // wetsuit model in bytes 5-11.
        let _ = actions::sync_misc_header(save);
    }
    dirty
}
