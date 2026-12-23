//! Misc / Flags tab: whole-save numbers in a row at the top, and below it pages of cards about quests, bosses, the story
//! and so on, picked from a list on the left.

use crate::equipment::LIST_W;
use crate::unmapped_view;
use crate::widgets::{self, amount, card_fill, card_fill_with_button, card_fill_with_note, columns_grid_fill, number, offset_tip, MUTED};
use eframe::egui::{self, RichText, Ui};
use ffx_core::actions::{self, MiscAction};
use ffx_core::bits::MultiFlag;
use ffx_core::edit::{CHARACTERS, KIMAHRI, TIDUS, YUNA};
use ffx_core::flags::{OVERDRIVES, SPECIAL_ABILITIES};
use ffx_core::misc::{self, Field, Group, Kind, GAME_TIME};
use ffx_core::monsters::{ARENA, MOST};
use ffx_core::overdrives;
use ffx_core::save::Save;
use ffx_core::translate::{self, msg, tr};

/// Space between cards.
const GAP: f32 = 10.0;
/// The least and most width of a column of cards. There are two if they fit.
const MIN_COL: f32 = 320.0;
const MAX_COL: f32 = 560.0;

/// Seconds as h:mm:ss, the way the game's save screen shows play time.
pub fn clock(secs: u32) -> String {
    format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    #[default]
    SideQuests,
    Bosses,
    MonsterArena,
    Minigames,
    Story,
    Commands,
    Records,
    Advanced,
}

impl Page {
    pub const ALL: [Page; 8] =
        [Page::SideQuests, Page::Bosses, Page::MonsterArena, Page::Minigames, Page::Story, Page::Commands, Page::Records, Page::Advanced];

    fn name(self) -> &'static str {
        tr(match self {
            Page::SideQuests => msg!("Side Quests"),
            Page::Bosses => msg!("Bosses"),
            Page::MonsterArena => msg!("Monster Arena"),
            Page::Minigames => msg!("Minigames"),
            Page::Story => msg!("Story & Airship"),
            Page::Commands => msg!("Battle Commands"),
            Page::Records => msg!("Records & Settings"),
            Page::Advanced => msg!("Advanced"),
        })
    }
}

#[derive(Default)]
pub struct State {
    pub page: Page,
    combo_filter: String,
    /// The question about New Game+ is on screen.
    confirm: bool,
    pub unmapped: unmapped_view::State,
}

/// Rows of a name and its value. `filter` is what was typed to search in an open list.
pub fn fields(ui: &mut Ui, filter: &mut String, save: &mut Save, id: &str, fs: &[Field]) -> bool {
    let mut dirty = false;
    egui::Grid::new(id).num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
        for f in fs {
            ui.label(tr(f.label));
            ui.horizontal(|ui| dirty |= value(ui, filter, save, f));
            ui.end_row();
        }
    });
    dirty
}

/// The field for a value, without its name.
fn value(ui: &mut Ui, filter: &mut String, save: &mut Save, f: &Field) -> bool {
    let Ok(v) = f.read(save) else { return false };
    let new = match f.kind {
        // A float is shown and edited as whole gil.
        Kind::Number { size: 4 } | Kind::Float32 => amount(ui, v, f.max(), f.highest(), f.offset),
        Kind::Number { size } => number(ui, v, f.max(), f.offset, size),
        Kind::Choice(t) => widgets::table_combo(ui, f.offset, t, &[v as u8], 140.0, filter, offset_tip(f.offset, 1)).map(|e| e.id().into()),
    };
    if f.offset == GAME_TIME {
        ui.label(RichText::new(clock(v)).color(MUTED)).on_hover_text(tr("Hours:minutes:seconds"));
    }
    new.is_some_and(|n| f.write(save, n).is_ok())
}

/// Space below a card, as wide as between the columns.
fn gap(ui: &mut Ui) {
    ui.add_space(GAP - ui.spacing().item_spacing.y);
}

type Card = fn(&mut Ui, &mut State, &mut Save) -> bool;

/// Cards in two columns, or one below the other if the window is narrow.
fn columns(ui: &mut Ui, st: &mut State, save: &mut Save, left: &[Card], right: &[Card]) -> bool {
    let mut dirty = false;
    let mut stack = |ui: &mut Ui, cards: &[Card]| {
        for card in cards {
            dirty |= card(ui, st, save);
            gap(ui);
        }
    };
    let half = (ui.available_width() - GAP) / 2.0;
    if half < MIN_COL {
        stack(ui, left);
        stack(ui, right);
        return dirty;
    }
    let width = half.min(MAX_COL);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for cards in [left, right] {
            ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(width);
                stack(ui, cards);
            });
        }
    });
    dirty
}

/// A card with an action's button beside its title.
fn action_card(ui: &mut Ui, save: &mut Save, title: &str, note: &str, action: &MiscAction, add: impl FnOnce(&mut Ui, &mut Save) -> bool) -> bool {
    let (clicked, dirty) = card_fill_with_button(ui, title, note, tr(action.label), |ui| add(ui, save));
    dirty | (clicked && (action.run)(save).is_ok())
}

/// Checkboxes in as many columns as fit, by their own label.
fn flags(ui: &mut Ui, save: &mut Save, id: &str, list: &[MultiFlag], min_cell: f32) -> bool {
    let mut dirty = false;
    columns_grid_fill(ui, id, list, min_cell, |ui, f| dirty |= widgets::multi_flag(ui, save, f));
    dirty
}

/// The same with shorter labels, because the card's title says the rest.
fn short_flags(ui: &mut Ui, save: &mut Save, id: &str, list: &[MultiFlag], labels: &[&str], min_cell: f32) -> bool {
    let mut dirty = false;
    let both: Vec<_> = list.iter().zip(labels).collect();
    columns_grid_fill(ui, id, &both, min_cell, |ui, (f, label)| dirty |= widgets::multi_flag_as(ui, save, f, label));
    dirty
}

/// A table of checkboxes, `heads.len()` in each row.
fn flag_table(ui: &mut Ui, save: &mut Save, id: &str, heads: &[&str], rows: &[(&str, Vec<&MultiFlag>)]) -> bool {
    let mut dirty = false;
    egui::Grid::new(id).num_columns(heads.len() + 1).spacing([12.0, 4.0]).show(ui, |ui| {
        ui.label("");
        for head in heads {
            ui.label(RichText::new(*head).small().color(MUTED));
        }
        ui.end_row();
        for (name, flags) in rows {
            ui.label(*name);
            for f in flags {
                dirty |= widgets::multi_flag_as(ui, save, f, "");
            }
            ui.end_row();
        }
    });
    dirty
}

/// A group as it is: its fields, then its checkboxes.
fn group(ui: &mut Ui, st: &mut State, save: &mut Save, g: &Group) -> bool {
    card_fill(ui, tr(g.title), |ui| group_rows(ui, st, save, g, 0.0))
}

fn group_rows(ui: &mut Ui, st: &mut State, save: &mut Save, g: &Group, min_cell: f32) -> bool {
    let mut dirty = false;
    if !g.fields.is_empty() {
        dirty |= fields(ui, &mut st.combo_filter, save, g.title, g.fields);
    }
    if min_cell > 0.0 {
        return dirty | flags(ui, save, &format!("{} flags", g.title), g.flags, min_cell);
    }
    for f in g.flags {
        dirty |= widgets::multi_flag(ui, save, f);
    }
    dirty
}

/// Wide enough for two columns of short names in a card.
const SHORT: f32 = 130.0;

fn side_quests(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let left: [Card; 3] = [
        |ui, _, save| {
            card_fill(ui, tr(misc::CELESTIAL_WEAPONS.title), |ui| {
                let heads = [tr("Weapon found"), tr("Crest used"), tr("Crest and sigil used")];
                let who = [TIDUS, YUNA, KIMAHRI].map(|ch| tr(CHARACTERS[ch]));
                let rows: Vec<_> = who.into_iter().zip(misc::CELESTIAL_WEAPONS.flags.chunks(3).map(|c| c.iter().collect())).collect();
                flag_table(ui, save, "celestial", &heads, &rows)
            })
        },
        |ui, _, save| {
            let g = &misc::OPTIONAL_AEONS;
            card_fill(ui, tr(g.title), |ui| short_flags(ui, save, g.title, g.flags, &[tr("Anima"), tr("Yojimbo"), tr("Magus Sisters")], 100.0))
        },
        |ui, _, save| {
            let g = &misc::TEMPLE_TREASURES;
            let labels = [tr("Besaid"), tr("Kilika"), tr("Djose"), tr("Macalania"), tr("Bevelle"), tr("Zanarkand"), tr("Baaj Temple Seal Broken")];
            card_fill(ui, tr(g.title), |ui| short_flags(ui, save, g.title, g.flags, &labels, SHORT))
        },
    ];
    let right: [Card; 4] = [
        |ui, st, save| card_fill(ui, tr(misc::JECHT_SPHERES.title), |ui| group_rows(ui, st, save, &misc::JECHT_SPHERES, SHORT)),
        |ui, st, save| {
            let g = &misc::SPHERE_THEATER;
            action_card(ui, save, tr(g.title), "", &actions::ALL_THEATER_SPHERES, |ui, save| {
                let mut dirty = false;
                egui::Grid::new(g.title).num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                    for f in g.fields {
                        ui.label(tr(f.label));
                        ui.horizontal(|ui| {
                            dirty |= value(ui, &mut st.combo_filter, save, f);
                            ui.label(RichText::new(format!("/ {}", f.max())).color(MUTED));
                        });
                        ui.end_row();
                    }
                });
                dirty
            })
        },
        |ui, st, save| group(ui, st, save, &misc::CACTUAR_VILLAGE),
        |ui, _, save| {
            card_fill(ui, tr("Collect Again"), |ui| {
                let mut dirty = false;
                ui.horizontal_wrapped(|ui| {
                    for a in [actions::RESET_SANDRAGORAS, actions::RESET_OMEGA_TREASURE] {
                        dirty |= ui.button(tr(a.label)).clicked() && (a.run)(save).is_ok();
                    }
                });
                dirty
            })
        },
    ];
    columns(ui, st, save, &left, &right)
}

fn bosses(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    /// The Dark Aeons come last, and Penance after them, who only appears once they are beaten.
    const DARK_AEONS: usize = 6;
    let left: Card = |ui, _, save| {
        action_card(ui, save, tr("Dark Aeons"), "", &actions::FIX_DARK_VALEFOR, |ui, save| {
            flags(ui, save, "dark_aeons", &misc::OPTIONAL_BOSSES.flags[DARK_AEONS..], MAX_COL)
        })
    };
    let right: Card = |ui, _, save| card_fill(ui, tr("Other Bosses"), |ui| flags(ui, save, "bosses", &misc::OPTIONAL_BOSSES.flags[..DARK_AEONS], MAX_COL));
    columns(ui, st, save, &[left], &[right])
}

/// How many of each fiend were captured, one section for each area.
fn arena(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let note = tr!("(up to {n} of each)", n = MOST);
    action_card(ui, save, tr("Captures"), &note, &actions::CAPTURE_ALL_MONSTERS, |ui, save| {
        let mut dirty = false;
        ui.columns(2, |sides| {
            for (ui, areas) in sides.iter_mut().zip(ARENA.chunks(ARENA.len().div_ceil(2))) {
                for area in areas {
                    let done = area.fields.iter().filter(|f| f.read(save).is_ok_and(|n| n > 0)).count();
                    let title = tr!("{place} ({done} of {n})", place = tr(area.title), done, n = area.fields.len());
                    egui::CollapsingHeader::new(title).id_salt(area.title).show(ui, |ui| {
                        dirty |= fields(ui, &mut st.combo_filter, save, area.title, area.fields);
                    });
                }
            }
        });
        dirty
    })
}

fn minigames(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let left: Card = |ui, st, save| {
        let g = &misc::LIGHTNING_DODGING;
        action_card(ui, save, tr(g.title), "", &actions::ALL_LIGHTNING_PRIZES, |ui, save| {
            let mut dirty = fields(ui, &mut st.combo_filter, save, g.title, g.fields);
            ui.add_space(6.0);
            let names = [
                tr("5 dodges"), tr("10 dodges"), tr("20 dodges"), tr("50 dodges"), tr("100 dodges"), tr("150 dodges"),
                tr("Struck 30 times"), tr("Struck 80 times"),
            ];
            // All the earned ones, then all the taken ones.
            let (earned, taken) = g.flags.split_at(names.len());
            let rows: Vec<_> = names.into_iter().zip(earned.iter().zip(taken).map(|(e, t)| vec![e, t])).collect();
            dirty |= flag_table(ui, save, "lightning_prizes", &[tr("Prize earned"), tr("Prize taken")], &rows);
            dirty
        })
    };
    let chocobo: Card = |ui, st, save| {
        let g = &misc::CHOCOBO_TRAINING;
        card_fill(ui, tr(g.title), |ui| {
            let mut dirty = false;
            egui::Grid::new(g.title).num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
                ui.label("");
                for head in [tr("Complete"), tr("Best time (min : sec . 1/100)")] {
                    ui.label(RichText::new(head).small().color(MUTED));
                }
                ui.end_row();
                let names = [tr("Wobbly"), tr("Dodger"), tr("Hyper Dodger"), tr("Catcher")];
                for ((name, f), time) in names.into_iter().zip(g.flags).zip(g.fields.chunks(3)) {
                    ui.label(name);
                    dirty |= widgets::multi_flag_as(ui, save, f, "");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for (part, after) in time.iter().zip([":", ".", ""]) {
                            dirty |= value(ui, &mut st.combo_filter, save, part);
                            ui.label(after);
                        }
                    });
                    ui.end_row();
                }
            });
            dirty
        })
    };
    columns(ui, st, save, &[left], &[chocobo, |ui, st, save| group(ui, st, save, &misc::BLITZBALL)])
}

fn story(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let airship: Card = |ui, _, save| {
        let g = &misc::AIRSHIP;
        action_card(ui, save, tr(g.title), "", &actions::UNLOCK_AIRSHIP, |ui, save| flags(ui, save, g.title, g.flags, SHORT))
    };
    let left: [Card; 2] = [|ui, st, save| group(ui, st, save, &misc::STORY), |ui, st, save| group(ui, st, save, &misc::LOCATION)];
    columns(ui, st, save, &left, &[airship, |ui, st, save| group(ui, st, save, &misc::SAVE_SPHERE_TIPS)])
}

fn commands(ui: &mut Ui, save: &mut Save) -> bool {
    const CELL: f32 = 150.0;
    let mut dirty = action_card(ui, save, tr("Overdrives"), tr("(all characters)"), &actions::ALL_OVERDRIVES, |ui, save| {
        let mut dirty = false;
        let all: Vec<usize> = (0..OVERDRIVES.len()).collect();
        columns_grid_fill(ui, "overdrives", &all, CELL, |ui, &i| {
            let owners: Vec<_> = overdrives::owners(i).map(|ch| tr(CHARACTERS[ch])).collect();
            dirty |= widgets::overdrive_checkbox(ui, save, i, &translate::list(&owners));
        });
        dirty
    });
    gap(ui);
    dirty |= card_fill_with_note(ui, tr("Special Abilities"), &[], tr("(all characters)"), |ui| {
        let mut dirty = false;
        ui.label(RichText::new(tr("Aeon and Yojimbo commands; their early-game meaning is unverified.")).small().color(MUTED));
        columns_grid_fill(ui, "specials", SPECIAL_ABILITIES, CELL, |ui, f| {
            let Ok(on) = save.bit(f.offset, f.bit) else { return };
            if let Some(v) = widgets::bit_checkbox(ui, tr(f.label), on, f.offset, f.bit) {
                dirty |= save.set_bit(f.offset, f.bit, v).is_ok();
            }
        });
        dirty
    });
    dirty
}

fn records(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let settings: Card = |ui, st, save| card_fill(ui, tr(misc::SETTINGS.title), |ui| group_rows(ui, st, save, &misc::SETTINGS, SHORT));
    columns(ui, st, save, &[|ui, st, save| group(ui, st, save, &misc::RECORDS)], &[settings])
}

/// The numbers players look for most, on every page, and New Game+.
fn top_row(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    ui.horizontal(|ui| {
        // As high as its fields, so that the first name lines up with them.
        ui.set_min_height(ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y);
        ui.add_space(8.0);
        for f in misc::GENERAL.fields {
            ui.label(tr(f.label));
            dirty |= value(ui, &mut st.combo_filter, save, f);
            ui.add_space(20.0);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let tip = tr("Starts the story over from the opening. You keep stats, sphere grid, equipment, items and gil. It asks before it does anything.");
            if ui.button(tr(actions::NEW_GAME_PLUS.label)).on_hover_text(tip).clicked() {
                st.confirm = true;
            }
        });
    });
    dirty
}

fn ask_new_game_plus(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    widgets::dialog(ui.ctx(), tr("Are you sure?"), |ui| {
        ui.set_max_width(420.0);
        ui.label(tr(actions::NEW_GAME_PLUS_QUESTION));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(tr("Start New Game+")).clicked() {
                dirty = (actions::NEW_GAME_PLUS.run)(save).is_ok();
                st.confirm = false;
            }
            if ui.button(tr("Cancel")).clicked() {
                st.confirm = false;
            }
        });
    });
    dirty
}

fn page_list(ui: &mut Ui, st: &mut State) {
    let width = ui.available_width();
    ui.add_space(6.0);
    egui::Grid::new("misc_pages").num_columns(1).striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
        for page in Page::ALL {
            ui.scope(|ui| {
                ui.set_width(width);
                if widgets::list_row(ui, st.page == page, page.name()).clicked() {
                    st.page = page;
                }
            });
            ui.end_row();
        }
    });
}

pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    if st.unmapped.is_open() {
        return unmapped_view::show(ui, &mut st.unmapped, save);
    }
    let mut dirty = st.confirm && ask_new_game_plus(ui, st, save);
    ui.add_space(6.0);
    dirty |= top_row(ui, st, save);
    ui.add_space(2.0);
    ui.separator();
    egui::SidePanel::left("misc_page_list").resizable(false).exact_width(LIST_W).show_inside(ui, |ui| page_list(ui, st));
    egui::CentralPanel::default().show_inside(ui, |ui| dirty |= page(ui, st, save));
    if dirty {
        // The Java Misc dialog's Apply copies the game time to 16-19 and refreshes Rikku's
        // wetsuit model in bytes 5-11.
        let _ = actions::sync_misc_header(save);
    }
    dirty
}

fn page(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    // Each page keeps its own scroll position.
    egui::ScrollArea::vertical().id_salt(st.page).auto_shrink([false; 2]).show(ui, |ui| {
        // Keep clear of the scroll bar, which floats over the content's right edge.
        ui.set_max_width(ui.available_width() - 12.0);
        let dirty = match st.page {
            Page::SideQuests => side_quests(ui, st, save),
            Page::Bosses => bosses(ui, st, save),
            Page::MonsterArena => arena(ui, st, save),
            Page::Minigames => minigames(ui, st, save),
            Page::Story => story(ui, st, save),
            Page::Commands => commands(ui, save),
            Page::Records => records(ui, st, save),
            Page::Advanced => {
                unmapped_view::advanced(ui, &mut st.unmapped);
                false
            }
        };
        gap(ui);
        dirty
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write_tests::{frame, frame_with_shapes, Folder};
    use crate::{fixtures, App, Tab};
    use eframe::egui::{Event, Shape};

    /// Everything drawn while the pointer is on a checkbox.
    fn pointing_at(label: &str) -> String {
        let folder = Folder::new(&format!("owner-{label}"), &[("ffx_012", fixtures::LATER)]);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        ctx.style_mut(|s| s.interaction.tooltip_delay = 0.0);
        let mut app = App::empty();
        app.open(&folder.dir.join("ffx_012"));
        (app.tab, app.misc.page) = (Tab::Misc, Page::Commands);
        frame(&ctx, &mut app, vec![]);
        let at = frame(&ctx, &mut app, vec![]).iter().find(|t| t.label == label).unwrap().rect.center();
        frame(&ctx, &mut app, vec![Event::PointerMoved(at)]);
        (0..3).for_each(|_| drop(frame(&ctx, &mut app, vec![])));
        let text = |s: &Shape| if let Shape::Text(t) = s { t.galley.text().to_string() } else { String::new() };
        frame_with_shapes(&ctx, &mut app, vec![]).1.iter().map(|s| text(&s.shape) + "\n").collect()
    }

    #[test]
    fn pointing_at_an_overdrive_names_its_owner() {
        assert!(pointing_at("Banishing Blade").contains("Auron\noffset 15788"));
        assert!(pointing_at("Energy Blast").contains("Valefor\noffset"));
    }
}
