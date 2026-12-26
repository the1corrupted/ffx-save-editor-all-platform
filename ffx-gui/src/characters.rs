//! Characters tab: per-character stats, name, activation, abilities, overdrives and their modes, plus party order.

use crate::misc_tab;
use crate::sphere_window::{Pending, Unlock};
use crate::widgets::{self, card, card_fill, number, offset_tip, ListEdit, Unsaved, ACCENT, MUTED, OK, WARN};
use eframe::egui::{self, Align, Layout, RichText, Ui};
use ffx_core::edit::{self, CHARACTER_COUNT};
use ffx_core::aeon::{self, OwnStats};
use ffx_core::stat_caps;
use ffx_core::overdrive_modes::Counts;
use ffx_core::flags::{CHARACTER_STRIDE, OVERDRIVE_MODE_COUNTERS, OVERDRIVE_MODE_FLAGS};
use ffx_core::save::Save;
use ffx_core::tables::Entry;
use ffx_core::{abilities, actions, language, misc, overdrives, tables};
use ffx_core::translate::{msg, thousands, tr, trn};

const MAX_STATS_TIP: &str = msg!("Brings HP to 99999, MP to 9999 and the other stats to 255.\n\
Mainline characters: unlocks every stat node on their sphere grid, then sets each base stat to what is still missing, \
so a base stat below the maximum is normal.\n\
Seymour has no sphere grid, so his base stats get the maximum itself. Aeons get just enough Aeon's Soul bonus to reach it, counting Yuna's stats as they are now.\n\
Without Break HP Limit or Break MP Limit armor, the game stops at 9999 HP and 999 MP, and a gray ⚠ says so. Current HP and MP are filled to what the character can have with the armor they wear.\n\
Also sets sphere level 99 / 101, enemies defeated 10000 and AP 0, and fills the overdrive gauge (100, aeons 20).");
const ABILITIES_TIP: &str = msg!("For party members, also unlocks the ability nodes on the sphere grid");
const DISCARD_TIP: &str = msg!("Forget this character's unsaved ability changes, on every tab. Other edits, and other pending sphere grid changes, are kept.");
const REMOVE_TIP: &str = msg!("For party members, also locks the ability nodes on the sphere grid");

const FIXED_ABILITIES_TIP: &str = msg!("The game's Aeons menu can't teach Yojimbo, Cindy, Sandy or Mindy anything. \
You can still change their abilities here, but whether they work in the game is untested.");

const ONLY_TIDUS_TIP: &str = msg!("Puts Tidus in the first party slot, empties the rest and inactivates the other mainline characters, \
as in the game's own saves where he is alone. To bring someone back, set their Activation to Enabled.");

const ACTIVATION_TIP: &str = msg!("Enabled adds them at the end of the party order. Disabled and Inactivated take them out, and those behind them move up. The last one in the party can't be turned off.");
const ACTIVATION_ALL_TIP: &str = msg!("The party order follows. Disabled and Inactivated leave the first mainline character in the party as they are, because the party can't be empty.");
const PARTY_LIST_TIP: &str = msg!("Lists the mainline characters who are enabled and not in another slot. To add someone else, use the empty slot at the end or set their Activation to Enabled.");
const PARTY_SWAP_TIP: &str = msg!("Picking someone from the rest of the party swaps the two.");
const PARTY_ADD_TIP: &str = msg!("Lists the mainline characters and Seymour, if they aren't in the party. Picking one adds and enables them.");
const PARTY_LEAVE_TIP: &str = msg!("A mainline character who leaves the party order is inactivated, and Seymour is disabled. When a slot becomes Nobody, those behind it move up.");

const BONUS_TIP: &str = msg!("The base comes from Yuna's stats and the number of battles, so it can't be edited here. It follows changes to Yuna.\nThe field is what Aeon's Soul has added to this aeon.");
const BASE_TIP: &str = msg!("Worked out from Yuna's stats and the number of battles, as the game does when it loads the save.");
const PARTY_TIP: &str = msg!("The field is the base stat. The total is what the game uses: the base plus the activated sphere grid nodes, up to the game's limit. For HP and MP, the armor they wear counts too.");
const GRID_TIP: &str = msg!("From this character's activated sphere grid nodes, pending ones included");
const TOTAL_TIP: &str = msg!("The base plus the bonus, up to the game's limit.");
const SUMMONED_TIP: &str = msg!("Without the check mark, the game plays the long summoning animation the next time. Summoning the aeon turns it on again.");
const SISTERS_TIP: &str = msg!("Cindy, Sandy and Mindy are summoned together, so they share this one.");
/// The Stats card is as wide for an aeon as for anyone else, so that nothing moves when another character is picked.
const STATS_WIDTH: f32 = 246.0;
/// Its columns: the name with what is added to the field at the end, the field (up to "99999"), and the total.
const NAME_WIDTH: f32 = 121.0;
const FIELD_WIDTH: f32 = 51.0;
const TOTAL_WIDTH: f32 = 41.0;

#[derive(Default)]
pub struct State {
    pub ch: usize,
    /// The kind of ability the Abilities card lists. `None` is all of them.
    ability_kind: Option<abilities::Kind>,
    name_buf: String,
    /// The name in the save that `name_buf` started from. While the two are the same, nothing was typed.
    name_was: String,
    name_for: Option<usize>,
    combo_filter: String,
    pub party_override: bool,
    /// Whether the overdrive gauge's maximum can be changed.
    pub gauge_override: bool,
    /// The counters of overdrive modes marked as learned here.
    pub mode_counts: Counts,
}

impl State {
    /// Read the name again on the next draw, after something else wrote names into the save.
    pub fn reload_name(&mut self) {
        self.name_for = None;
    }
}

/// Why a party-order slot gets a ⚠, if it does.
pub fn party_caution(save: &Save, slot: usize) -> Option<&'static str> {
    let id = edit::party_member(save, slot).ok()?;
    if edit::party_member_repeated(save, slot) {
        return Some(tr("This character is already in an earlier slot. The game never has anyone in the party twice."));
    }
    match id {
        edit::NOBODY => None,
        0..=6 => match edit::activation(save, id as usize) {
            Ok(edit::ENABLED) => None,
            Ok(edit::DISABLED) => Some(tr("This character is disabled. In the game's own saves, everyone in the party is enabled. Set their Activation to Enabled, or take them out of the party order.")),
            _ => Some(tr("This character is inactivated. In the game's own saves, everyone in the party is enabled. Set their Activation to Enabled, or take them out of the party order.")),
        },
        _ if (edit::FIRST_AEON..CHARACTER_COUNT).contains(&(id as usize)) => {
            Some(tr("Aeon in the party: use at own risk."))
        }
        _ => Some(tr("Only the seven mainline characters normally fill the party.")),
    }
}

fn activation_color(v: u8) -> egui::Color32 {
    match v {
        edit::ENABLED => OK,
        edit::DISABLED => WARN,
        _ => MUTED,
    }
}

/// The menu in the party order strip: actions on every character at once.
fn all_characters_menu(ui: &mut Ui, counts: &mut Counts, save: &mut Save, grid: &mut Pending) -> bool {
    let mut dirty = false;
    let everyone: [usize; CHARACTER_COUNT] = std::array::from_fn(|c| c);
    widgets::drop_menu(ui, tr("All Characters"), |ui| {
        if ui.button(tr("Max All Stats")).on_hover_text(tr(MAX_STATS_TIP)).clicked() {
            dirty |= max_stats(save, grid, &everyone);
            ui.close_menu();
        }
        if ui.button(tr("Get All Abilities")).on_hover_text(tr(ABILITIES_TIP)).clicked() {
            dirty |= set_abilities(save, grid, &everyone, abilities::all(), true);
            ui.close_menu();
        }
        if ui.button(tr("Get All Overdrive Modes")).on_hover_text(tr("Stoic to Loner, for the mainline characters and Seymour. Aeons can't use these modes and are left alone.")).clicked() {
            dirty |= actions::get_all_overdrive_modes_everyone(save, counts).is_ok();
            ui.close_menu();
        }
        ui.menu_button(tr("Set Activation"), |ui| {
            for e in tables::ACTIVATION {
                if ui.button(tr(e.name)).on_hover_text(tr(ACTIVATION_ALL_TIP)).clicked() {
                    dirty |= actions::set_activation_everyone(save, e.id()).is_ok();
                    ui.close_menu();
                }
            }
        });
        if ui.button(tr("Only Tidus In Party")).on_hover_text(tr(ONLY_TIDUS_TIP)).clicked() {
            dirty |= actions::only_tidus_in_party(save).is_ok();
            ui.close_menu();
        }
    });
    dirty
}

/// `saved` is the save as last opened or saved. `grid` holds the sphere grid changes that wait for a save. Abilities on the grid are changed there.
pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save, saved: &Save, grid: &mut Pending) -> bool {
    let mut dirty = false;

    // ---------------------------------------------------------------- party order
    // The party order is one list for the whole save (18 bytes from PARTY_ORDER_OFFSET), not
    // per character, so it sits in its own strip above the character list. It scrolls sideways
    // when the window is too narrow for all 18 slots.
    egui::TopBottomPanel::top("party_strip").show_inside(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("PARTY ORDER")).small().color(MUTED));
            ui.add_space(12.0);
            ui.checkbox(&mut st.party_override, RichText::new(tr("Override")).small()).on_hover_text(
                tr("Show all 18 slots and let them hold anyone: disabled and inactivated characters, Seymour, the aeons and the Magus Sisters. \
                 Without it, an empty slot at the end takes the mainline characters and Seymour. Whoever is in another slot changes places when you pick them."),
            );
            ui.add_space(12.0);
            dirty |= all_characters_menu(ui, &mut st.mode_counts, save, grid);
        });
        // Party ids 0..=6 are the mainline characters; 7 is Seymour, 8..=14 the aeons, 15..=17 the
        // Magus Sisters, 0xFF nobody.
        let shown = if st.party_override { CHARACTER_COUNT } else { edit::party_slots_shown(save) };
        // A plain mouse wheel scrolls it too, without Shift.
        ui.style_mut().always_scroll_the_only_direction = true;
        egui::ScrollArea::horizontal().id_salt("party_scroll").show(ui, |ui| {
            ui.horizontal(|ui| {
                for slot in 0..shown {
                    if slot > 0 {
                        // For neighbors. The lists swap any two, if there are more than two.
                        let can_swap = edit::can_swap_party_slots(save, slot - 1, slot);
                        let swap = ui.add_enabled(can_swap, egui::Button::new(RichText::new("↔").color(MUTED)).frame(false));
                        let swap = swap.on_disabled_hover_text(tr("Only two slots that both hold someone can be swapped."));
                        if swap.on_hover_text(tr!("Swap slots {a} and {b}", a = slot, b = slot + 1)).clicked() {
                            dirty |= actions::swap_party_members(save, slot - 1, slot).is_ok();
                        }
                    }
                    let Ok(cur) = edit::party_member(save, slot) else { continue };
                    ui.label(RichText::new(format!("{}", slot + 1)).color(MUTED));
                    let off = edit::PARTY_ORDER_OFFSET + slot;
                    let anyone = st.party_override;
                    let offered: Vec<u8> = tables::PARTY_MEMBERS
                        .iter()
                        .map(Entry::id)
                        .filter(|&id| id == cur || if id == edit::NOBODY { edit::can_empty_party_slot(slot) } else if anyone { !edit::in_other_party_slot(save, slot, id) } else { edit::can_join_party(save, slot, id) })
                        .collect();
                    let tip = format!("{}\n{}", offset_tip(off, 1), match (anyone, cur) {
                        (true, _) => tr("Lists everyone. Whoever is in another slot is under Swap with."),
                        (_, edit::NOBODY) => tr(PARTY_ADD_TIP),
                        _ => tr(PARTY_LIST_TIP),
                    });
                    let tip = format!("{tip}\n{}", tr(PARTY_LEAVE_TIP));
                    let swaps = edit::party_swaps(save, slot);
                    let tip = if swaps.is_empty() { tip } else { format!("{tip}\n{}", tr(PARTY_SWAP_TIP)) };
                    let tip = if edit::can_empty_party_slot(slot) { tip } else { format!("{tip}\n{}", tr("The first slot can't be empty, so Nobody isn't listed.")) };
                    // Without Override, a line sets the rest of the party apart.
                    let titles = if anyone { [tr("Characters"), tr("Swap with"), tr("Aeons (use at own risk)")] } else { [""; 3] };
                    let groups = titles.map(|title| widgets::Group { title, warn: None });
                    let is_aeon = |id: u8| (edit::FIRST_AEON..CHARACTER_COUNT).contains(&(id as usize));
                    let group = |e: &Entry| match e.id() {
                        id if swaps.contains(&id) => 1,
                        id if !offered.contains(&id) => usize::MAX,
                        id if anyone && is_aeon(id) => 2,
                        _ => 0,
                    };
                    // An open list keeps its size, so the long one with Override has an id of its own.
                    let picked = widgets::grouped_combo(ui, ("party", slot, anyone), tables::PARTY_MEMBERS, &[cur], 92.0, &mut st.combo_filter, tip, &groups, group);
                    if let Some(e) = picked {
                        dirty |= actions::pick_for_party_slot(save, slot, e.id()).is_ok();
                    }
                    // The save is kept as it is; flag someone who wouldn't normally be here.
                    if let Some(why) = party_caution(save, slot) {
                        widgets::review(ui, why);
                    }
                    ui.add_space(6.0);
                }
            });
            ui.add_space(6.0);
        });
    });

    // A fixed-width striped list, like the Equipment list.
    egui::SidePanel::left("char_list").resizable(false).exact_width(crate::equipment::LIST_W).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            // One column as wide as the panel, so every stripe and highlight runs full width.
            let row_w = ui.available_width();
            ui.add_space(6.0);
            // Seymour is listed with the characters, as he isn't an aeon.
            for (title, chars) in [(tr("CHARACTERS"), 0..edit::FIRST_AEON), (tr("AEONS"), edit::FIRST_AEON..CHARACTER_COUNT)] {
                if chars.start > 0 {
                    ui.separator();
                }
                ui.label(RichText::new(title).small().color(MUTED));
                ui.separator();
                egui::Grid::new(("char_table", chars.start)).num_columns(1).striped(true).spacing([8.0, 4.0]).show(ui, |ui| {
                    // The status dot is painted in the row's left padding.
                    ui.spacing_mut().button_padding.x = 24.0;
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                    for i in chars {
                        // Always listed by the original name, so a renamed Tidus is still "Tidus" here.
                        let original = edit::CHARACTERS[i];
                        let saved = misc::character_name(save, i).unwrap_or_default();
                        let renamed = !saved.is_empty() && !language::is_default_name(save, i);
                        let act = edit::activation(save, i).unwrap_or(0);
                        let mut text = egui::text::LayoutJob::default();
                        let mut add = |t: &str, space: f32, style: egui::TextStyle, color| {
                            text.append(t, space, egui::TextFormat { valign: egui::Align::Center, ..egui::TextFormat::simple(style.resolve(ui.style()), color) });
                        };
                        // The placeholder takes the row's own color, which changes on hover and selection.
                        add(tr(original), 0.0, egui::TextStyle::Button, egui::Color32::PLACEHOLDER);
                        if renamed {
                            // Gray would be unreadable on the selected row's highlight.
                            let color = if st.ch == i { egui::Color32::PLACEHOLDER } else { MUTED };
                            add(&saved, 14.0, egui::TextStyle::Small, color);
                        }
                        ui.horizontal(|ui| {
                            ui.set_min_width(row_w);
                            ui.set_max_width(row_w);
                            let mut r = widgets::list_row(ui, st.ch == i, text);
                            ui.painter().circle_filled(r.rect.left_center() + egui::vec2(11.0, 0.0), 4.0, activation_color(act));
                            if renamed || language::is_unnamed(save, i) {
                                r = r.on_hover_text(tr!("Named \"{saved}\" in the save", saved));
                            }
                            if r.clicked() {
                                st.ch = i;
                            }
                        });
                        ui.end_row();
                    }
                });
            }
            ui.add_space(8.0);
            for (c, t) in [(OK, tr("enabled")), (WARN, tr("disabled")), (MUTED, tr("inactive"))] {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    widgets::dot(ui, c);
                    ui.label(RichText::new(t).small().color(MUTED));
                });
            }
        });
    });

    let ch = st.ch;
    let name = misc::character_name(save, ch).unwrap_or_default();
    if st.name_for != Some(ch) || st.name_buf == st.name_was || st.name_buf == name {
        st.name_buf.clone_from(&name);
        st.name_was = name;
        st.name_for = Some(ch);
    }

    egui::CentralPanel::default().show_inside(ui, |ui| {
        // Full width, so the scrollbar sits on the window's right edge.
        egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| {
            // Keep the full-width cards clear of the scrollbar, which floats over the content.
            ui.set_max_width(ui.available_width() - 12.0);
            // ---------------------------------------------------------------- header
            ui.horizontal(|ui| {
                ui.heading(RichText::new(tr(edit::CHARACTERS[ch])).strong());
                ui.add_space(12.0);
                ui.label(tr("Name"));
                let r = ui
                    .add(egui::TextEdit::singleline(&mut st.name_buf).char_limit(misc::NAME_MAX_CHARS).desired_width(160.0))
                    .on_hover_text(format!("{}\n{}", offset_tip(misc::name_offset(ch), misc::NAME_SLOT), tr!("Up to {n} characters. Applied when you press Enter or leave the box.", n = misc::NAME_MAX_CHARS)));
                if r.lost_focus() && st.name_buf != misc::character_name(save, ch).unwrap_or_default() {
                    dirty |= misc::set_character_name(save, ch, &st.name_buf).is_ok();
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if let Ok(a) = edit::activation(save, ch) {
                    ui.label(tr("Activation"));
                    let off = edit::char_offset(edit::ACTIVATION_OFFSET, ch);
                    let mut tip = offset_tip(off, 1);
                    if ch <= edit::SEYMOUR {
                        tip = format!("{tip}\n{}", tr(ACTIVATION_TIP));
                    }
                    let allowed: Vec<u8> = tables::ACTIVATION.iter().map(Entry::id).filter(|&v| v == a || actions::can_set_activation(save, ch, v)).collect();
                    if let Some(e) = widgets::table_combo_where(ui, ("act", ch), tables::ACTIVATION, &[a], 120.0, &mut st.combo_filter, tip, |e| allowed.contains(&e.id())) {
                        dirty |= actions::set_activation(save, ch, e.id()).is_ok();
                    }
                }
                // An aeon has only the one mode, so there is nothing to pick unless the save holds another.
                let aeon = ch >= edit::FIRST_AEON;
                if let Some(m) = edit::overdrive_mode(save, ch).ok().filter(|&m| !aeon || m != edit::AEON_OVERDRIVE_MODE) {
                    ui.add_space(10.0);
                    ui.label(tr("Overdrive Mode"));
                    let off = edit::char_offset(edit::OVERDRIVE_MODE_OFFSET, ch);
                    if let Some(e) = widgets::table_combo_where(ui, ("odm", ch), tables::OVERDRIVE_MODES, &[m], 140.0, &mut st.combo_filter, offset_tip(off, 1), |e| edit::can_use_overdrive_mode(ch, e.id())) {
                        dirty |= edit::set_overdrive_mode(save, ch, e.id()).is_ok();
                    }
                }
                dirty |= summoned_checkbox(ui, save, ch);
                ui.add_space(10.0);
                if ui.button(tr("Max Stats")).on_hover_text(tr(MAX_STATS_TIP)).clicked() {
                    dirty |= max_stats(save, grid, &[ch]);
                }
                widgets::drop_menu(ui, tr("More"), |ui| {
                    ui.label(RichText::new(tr(edit::CHARACTERS[ch])).small().color(MUTED));
                    if ui.button(tr("Get All Abilities")).on_hover_text(tr(ABILITIES_TIP)).clicked() {
                        dirty |= set_abilities(save, grid, &[ch], abilities::all(), true);
                        ui.close_menu();
                    }
                    if ui.button(tr("Remove All Abilities")).on_hover_text(tr(REMOVE_TIP)).clicked() {
                        dirty |= set_abilities(save, grid, &[ch], abilities::all(), false);
                        ui.close_menu();
                    }
                    if !aeon && ui.button(tr("Get All Overdrive Modes")).on_hover_text(tr("Stoic to Loner")).clicked() {
                        dirty |= actions::get_all_overdrive_modes(save, &mut st.mode_counts, ch).is_ok();
                        ui.close_menu();
                    }
                });
            });
            ui.add_space(10.0);

            // ---------------------------------------------------------------- stats + party
            // Stats take about 274 px; the other cards fit beside them when at least two
            // ability columns do. Overdrives and their modes come first: abilities can be a long list.
            let beside_w = ui.available_width() - 274.0;
            let beside = beside_w >= 2.0 * ABILITY_CELL + 40.0;
            ui.horizontal_top(|ui| {
                let shown = grid.shown(save);
                let own = &OwnStats::read(&shown);
                card(ui, tr("Stats"), |ui| {
                    let mut dividers = vec![];
                    ui.set_width(STATS_WIDTH);
                    ui.spacing_mut().interact_size.x = FIELD_WIDTH;
                    ui.spacing_mut().button_padding.x = 4.0;
                    let table = egui::Grid::new("stats").num_columns(2).spacing([8.0, 6.0]).min_row_height(0.0).show(ui, |ui| {
                        for (i, group) in edit::STAT_GROUPS.iter().enumerate() {
                            if i > 0 {
                                dividers.push(ui.allocate_exact_size(egui::vec2(1.0, 5.0), egui::Sense::hover()).0.center().y);
                                ui.end_row();
                            }
                            if i == 1 {
                                stats_heading(ui, ch >= edit::FIRST_AEON);
                            }
                            for s in *group {
                                dirty |= stat_row(ui, save, &shown, own, ch, s, st.gauge_override);
                            }
                        }
                        if ch < edit::AFFECTION_CHARACTERS {
                            if let Ok(v) = edit::affection(save, ch) {
                                ui.label(tr("Affection"));
                                if let Some(n) = number(ui, v, u32::MAX, edit::AFFECTION_OFFSET + 4 * ch, 4) {
                                    dirty |= edit::set_affection(save, ch, n).is_ok();
                                }
                                ui.end_row();
                            }
                        }
                    });
                    // Drawn afterwards, once the table's width is known.
                    let line = ui.visuals().widgets.noninteractive.bg_stroke;
                    for y in dividers {
                        ui.painter().hline(table.response.rect.left()..=table.response.rect.left() + STATS_WIDTH, y, line);
                    }
                    dirty |= advanced(ui, &mut st.gauge_override, save, ch);
                });

                if beside {
                    ui.vertical(|ui| {
                        dirty |= overdrives_card(ui, &mut st.combo_filter, save, saved, grid, ch);
                        dirty |= overdrive_modes_card(ui, &mut st.mode_counts, save, ch);
                        dirty |= abilities_card(ui, st, save, saved, grid, ch);
                    });
                }
            });
            ui.add_space(10.0);

            if !beside {
                dirty |= overdrives_card(ui, &mut st.combo_filter, save, saved, grid, ch);
                dirty |= overdrive_modes_card(ui, &mut st.mode_counts, save, ch);
                dirty |= abilities_card(ui, st, save, saved, grid, ch);
                ui.add_space(10.0);
            }
            ui.label(RichText::new(tr("Hover any control to see the exact save offset it writes.")).small().color(ACCENT));
        });
    });
    dirty
}

/// Whether an aeon was summoned before. Nothing for anyone else.
fn summoned_checkbox(ui: &mut Ui, save: &mut Save, ch: usize) -> bool {
    let (Some((offset, bit)), Ok(on)) = (aeon::summoned_flag(ch), aeon::summoned_before(save, ch)) else { return false };
    ui.add_space(10.0);
    let mut tip = format!("{}\n{}", widgets::bit_tip(offset, bit), tr(SUMMONED_TIP));
    if ch >= edit::CINDY {
        tip = format!("{tip}\n{}", tr(SISTERS_TIP));
    }
    let new = widgets::checkbox_with_tip(ui, tr("Summoned before"), on, tip);
    new.is_some_and(|v| aeon::set_summoned_before(save, ch, v).is_ok())
}

/// Minimum width of one cell in the abilities grid and the overdrive modes grid (label + checkbox,
/// and label + counter). The cards fill the window and the columns stretch to fill the cards.
const ABILITY_CELL: f32 = 160.0;
const OD_CELL: f32 = 150.0;
/// Between a mode's checkbox, its name and its counter.
const OD_GAP: f32 = 8.0;

/// One line of the Stats card. `shown` is the save with the pending grid changes in it, `own` what the aeons
/// have without their bonus. With `any_gauge` the overdrive gauge goes up to the stored maximum.
fn stat_row(ui: &mut Ui, save: &mut Save, shown: &Save, own: &OwnStats, ch: usize, s: &edit::Stat, any_gauge: bool) -> bool {
    let off = edit::char_offset(s.offset, ch);
    let Ok(v) = edit::read_stat(save, s, ch) else { return false };
    let mut dirty = false;
    let base_stat = edit::BASE_STATS.contains(s);
    let bonus = ch >= edit::FIRST_AEON && base_stat;
    let name = ui.allocate_exact_size(egui::vec2(NAME_WIDTH, ui.spacing().interact_size.y), egui::Sense::hover()).0;
    in_rect(ui, name, Layout::left_to_right(Align::Center), |ui| ui.label(s.short()));
    // What is added to the field: an aeon's own part, or the sphere grid.
    let added = if bonus { own.base(ch, s) } else { stat_caps::total(shown, ch, s, v).map(|t| t.nodes) };
    if let Some(added) = added {
        let text = RichText::new(thousands(added)).color(MUTED);
        let tip = if bonus { tr(BASE_TIP) } else { tr(GRID_TIP) };
        in_rect(ui, name, Layout::right_to_left(Align::Center), |ui| ui.label(text)).on_hover_text(tip);
    }
    ui.horizontal(|ui| {
        let any_gauge = any_gauge && *s == edit::OVERDRIVE_GAUGE;
        let limit = match any_gauge {
            true => edit::read_stat(save, &edit::OVERDRIVE_GAUGE_MAX, ch).unwrap_or(s.max),
            false if bonus => own.limit(ch, s),
            false => edit::stat_limit(s, ch),
        };
        let now = match number(ui, v, limit, off, s.size) {
            Some(n) => {
                dirty |= if any_gauge { edit::write_gauge(save, ch, n).is_ok() } else { aeon::set_stat(save, own, ch, s, n).is_ok() };
                n
            }
            None => v,
        };
        if base_stat {
            ui.spacing_mut().item_spacing.x = 3.0;
            let party = stat_caps::total(shown, ch, s, now);
            if let Some(total) = party.map(|t| t.value()).or_else(|| own.total(ch, s, now)) {
                let tip = party.map_or(tr(TOTAL_TIP).to_string(), |t| total_tip(s, &t));
                let text = RichText::new(thousands(total)).color(MUTED);
                let at = ui.allocate_exact_size(egui::vec2(TOTAL_WIDTH, ui.spacing().interact_size.y), egui::Sense::hover()).0;
                in_rect(ui, at, Layout::right_to_left(Align::Center), |ui| ui.label(text)).on_hover_text(tip);
            }
            if bonus && aeon::is_wasted(s, now, own.limit(ch, s)) {
                widgets::review(ui, &tr!("Over the game's limit of {max}. The game stops there, so the extra does nothing. The highest bonus that counts is {limit}. The ⚠ list has a Fix.", max = thousands(s.max), limit = thousands(own.limit(ch, s))));
            }
        } else if let Some((_, base)) = [(edit::CURRENT_HP, &edit::BASE_HP), (edit::CURRENT_MP, &edit::BASE_MP)].iter().find(|(now, _)| now == s && ch >= edit::FIRST_AEON) {
            if let Some(most) = edit::read_stat(save, base, ch).ok().and_then(|b| own.total(ch, base, b)) {
                ui.label(RichText::new(format!("/ {}", thousands(most))).color(MUTED)).on_hover_text(tr(TOTAL_TIP));
            }
        }
        if *s == edit::OVERDRIVE_GAUGE {
            gauge_max(ui, save, ch);
        }
        // By the nodes with the pending ones, as after a save. The value is kept as it is.
        if let Some(why) = stat_caps::too_high(shown, ch, s) {
            crate::warnings::mark_stat(ui, shown, ch, s, &why);
        }
    });
    ui.end_row();
    dirty
}

/// Draw something in a space that is already set aside, or over more than one column of a table.
fn in_rect<R>(ui: &mut Ui, rect: egui::Rect, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    add(&mut ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout)))
}

/// How the total of a party member's stat comes about, for the hover text. HP and MP need it, since armor counts there too.
fn total_tip(s: &edit::Stat, t: &stat_caps::Total) -> String {
    let (stat, base, nodes, total) = (s.short(), thousands(t.base), thousands(t.nodes), thousands(t.uncut()));
    let tip = match t.percent {
        0 => tr!("Base {base} + {nodes} from the sphere grid = {total}", base, nodes, total),
        percent => tr!("Base {base} + {nodes} from the sphere grid, and {percent}% more from {stat} +% armor = {total}", base, nodes, percent, stat, total),
    };
    if t.uncut() <= t.limit {
        return tip;
    }
    let stops = if t.limit < s.max { tr!("The game stops at {limit} without Break {stat} Limit armor.", limit = thousands(t.limit), stat) } else { tr!("The game stops at {limit}.", limit = thousands(t.limit)) };
    format!("{tip}\n{stops}")
}

/// The heading of the base stats, which names the three columns. It goes across the whole card without making the first column wider.
fn stats_heading(ui: &mut Ui, aeon: bool) {
    let (text, tip) = match aeon {
        true => (tr("BASE + AEON'S SOUL BONUS = TOTAL"), tr(BONUS_TIP)),
        false => (tr("SPHERE GRID + BASE = TOTAL"), tr(PARTY_TIP)),
    };
    let height = ui.text_style_height(&egui::TextStyle::Small);
    let start = ui.allocate_exact_size(egui::vec2(1.0, height), egui::Sense::hover()).0.min;
    let rect = egui::Rect::from_min_size(start, egui::vec2(STATS_WIDTH, height));
    let text = RichText::new(text).small().color(MUTED);
    in_rect(ui, rect, Layout::left_to_right(Align::Center), |ui| ui.label(text)).on_hover_text(tip);
    ui.end_row();
}

/// Why the overdrive gauge's maximum can't be changed without the override.
const GAUGE_LOCKED: &str = msg!("Every save has 100 here, or 20 for an aeon. An overdrive costs that much, so with a lower maximum it fails and the turn is skipped. A higher one works. Advanced Override lets you change it.");

/// What is folded away under the stats: the overdrive gauge's maximum, which only the override unlocks.
fn advanced(ui: &mut Ui, on: &mut bool, save: &mut Save, ch: usize) -> bool {
    let mut dirty = false;
    egui::CollapsingHeader::new(tr("Advanced")).id_salt("stats_advanced").show(ui, |ui| {
        let stat = &edit::OVERDRIVE_GAUGE_MAX;
        let Ok(max) = edit::read_stat(save, stat, ch) else { return };
        ui.horizontal(|ui| {
            ui.label(tr(stat.label));
            let field = ui.add_enabled_ui(*on, |ui| number(ui, max, stat.max, edit::char_offset(stat.offset, ch), stat.size));
            if let Some(n) = field.inner {
                dirty |= edit::write_gauge_max(save, ch, n).is_ok();
            }
            if !*on {
                field.response.on_hover_text(tr(GAUGE_LOCKED));
            }
        });
        if ui.add(egui::Button::new(tr("Advanced Override")).selected(*on)).on_hover_text(tr(GAUGE_LOCKED)).clicked() {
            *on = !*on;
        }
    });
    dirty
}

/// The "/ 100" after the overdrive gauge. It is edited under Advanced.
fn gauge_max(ui: &mut Ui, save: &Save, ch: usize) {
    let stat = &edit::OVERDRIVE_GAUGE_MAX;
    let Ok(max) = edit::read_stat(save, stat, ch) else { return };
    ui.label(format!("/ {max}")).on_hover_text(offset_tip(edit::char_offset(stat.offset, ch), stat.size));
    if let Some(w) = edit::wrong_gauges(save).iter().find(|w| w.ch == ch) {
        let problem = crate::warnings::gauge_fix(w);
        if w.is_over() {
            widgets::caution(ui, &tr!("The game never uses this gauge. {problem}, in the ⚠ list.", problem));
        } else if w.is_short() {
            widgets::caution(ui, &format!("{}\n{}", tr(crate::warnings::GAUGE_SHORT), tr!("The maximum was edited. {problem}, in the ⚠ list.", problem)));
        } else {
            widgets::review(ui, &tr!("The maximum was edited. {problem}, in the ⚠ list.", problem));
        }
    }
}

/// `actions::max_stats` with the stat nodes as pending grid changes. The stats themselves go into the
/// save, and `grid` remembers the old ones so that Discard takes both back.
pub fn max_stats(save: &mut Save, grid: &mut Pending, chars: &[usize]) -> bool {
    let Ok((maxed, dirty)) = grid.edit_with_stats(save, |s| chars.iter().try_for_each(|&ch| actions::max_stats(s, ch))) else { return false };
    grid.keep_route(save, &maxed, chars);
    dirty
}

/// Teach or take away abilities (Java actions 1, 8 and 10 for all of them). Those with a node on the grid become pending grid changes, which set
/// the ability too when they are saved. The rest (aeons, Seymour, abilities this grid doesn't have) go
/// straight into the save. Returns whether the save itself changed.
pub fn set_abilities(save: &mut Save, grid: &mut Pending, chars: &[usize], list: &[abilities::GridAbility], on: bool) -> bool {
    let mut each = chars.iter().flat_map(|&ch| list.iter().map(move |a| (ch, a)));
    grid.edit(save, |s| each.try_for_each(|(ch, a)| abilities::set(s, ch, a, on))).unwrap_or(false)
}

/// Put what one character knows back to how it was last opened or saved. Returns whether the save itself changed.
pub fn discard_abilities(save: &mut Save, on_disk: &Save, grid: &mut Pending, ch: usize) -> bool {
    let restored = grid.edit(save, |s| {
        let list: Vec<_> = abilities::all().iter().filter(|a| abilities::can_restore(s, on_disk, ch, a)).collect();
        list.into_iter().try_for_each(|a| abilities::restore(s, on_disk, ch, a))
    });
    restored.unwrap_or(false)
}

/// The character's overdrives, with the space below the card. Yojimbo has none in the list, but his compatibility.
fn overdrives_card(ui: &mut Ui, filter: &mut String, save: &mut Save, on_disk: &Save, grid: &Pending, ch: usize) -> bool {
    let mut dirty = false;
    if ch == edit::YOJIMBO {
        card_fill(ui, tr("Compatibility"), |ui| {
            ui.label(RichText::new(tr("Helps decide what he does in battle. It starts at 128.")).small().color(MUTED));
            ui.add_space(2.0);
            dirty |= misc_tab::fields(ui, filter, save, "yojimbo", misc::YOJIMBO.fields);
        });
    } else {
        let list: Vec<usize> = overdrives::of(ch).collect();
        let shown = grid.shown(save);
        card_fill(ui, tr("Overdrives"), |ui| {
            if ch == edit::LULU {
                ui.label(RichText::new(tr("Each Fury is unlocked by the Black Magic spell of the same name.")).small().color(MUTED));
                ui.add_space(2.0);
            }
            widgets::columns_grid_fill(ui, "overdrives", &list, OD_CELL, |ui, &i| dirty |= widgets::overdrive_checkbox(ui, save, &shown, on_disk, i, ""));
        });
    }
    ui.add_space(2.0);
    dirty
}

/// The modes the character can learn, with the space below the card. Nothing for an aeon.
fn overdrive_modes_card(ui: &mut Ui, counts: &mut Counts, save: &mut Save, ch: usize) -> bool {
    let mut dirty = false;
    let rows = edit::listed_overdrive_modes(save, ch);
    if rows.is_empty() {
        return false;
    }
    card_fill(ui, tr("Overdrive Modes"), |ui| {
        ui.label(RichText::new(tr("Values of 0 are learned, other values are tracked in-game")).small().color(MUTED));
        ui.add_space(2.0);
        // The longest name is as wide as the name column, so that the counters line up.
        let font = egui::TextStyle::Button.resolve(ui.style());
        let width = |i: &usize| ui.fonts(|f| f.layout_no_wrap(tr(OVERDRIVE_MODE_FLAGS[*i].label).into(), font.clone(), MUTED).size().x);
        let name_w = rows.iter().map(width).fold(0.0, f32::max);
        widgets::columns_grid_fill(ui, "odmodes", &rows, OD_CELL, |ui, &i| {
            let f = &OVERDRIVE_MODE_FLAGS[i];
            let c = &OVERDRIVE_MODE_COUNTERS[i];
            ui.horizontal(|ui| {
                let sp = ui.spacing_mut();
                (sp.item_spacing.x, sp.icon_spacing) = (0.0, OD_GAP);
                // Wide enough for any counter but a stored 65535.
                sp.interact_size.x = FIELD_WIDTH;
                let count_at = ui.cursor().left() + ui.spacing().icon_width + OD_GAP + name_w + OD_GAP;
                if let Ok(on) = edit::character_flag(save, f, ch) {
                    let off = f.offset + CHARACTER_STRIDE * ch;
                    if let Some(v) = widgets::bit_checkbox(ui, tr(f.label), on, off, f.bit) {
                        dirty |= counts.set_learned(save, ch, i, v).is_ok();
                    }
                    ui.add_space((count_at - ui.cursor().left()).max(0.0));
                }
                let coff = edit::char_offset(c.offset, ch);
                if let Ok(n) = save.uint(coff, c.size) {
                    if let Some(v) = number(ui, n, 65535, coff, c.size) {
                        dirty |= counts.set_count(save, ch, i, v).is_ok();
                    }
                }
            });
        });
    });
    ui.add_space(2.0);
    dirty
}

/// What the character knows, once the pending grid changes are saved: a list of what is there, and a picker with the rest.
fn abilities_card(ui: &mut Ui, st: &mut State, save: &mut Save, on_disk: &Save, grid: &mut Pending, ch: usize) -> bool {
    let shown = grid.shown(save);
    let knows = |a: &abilities::GridAbility| edit::character_flag(&shown, a.flag, ch).unwrap_or(false);
    let saved = |a: &abilities::GridAbility| edit::character_flag(on_disk, a.flag, ch).unwrap_or(false);
    // Seymour and the aeons aren't on the grid.
    let note = if ch < ffx_core::sphere::PARTY { tr("(mapped to sphere grid values)") } else { "" };
    let changed = |on: bool| abilities::all().iter().filter(|a| knows(a) == on && saved(a) != on).map(|a| tr(a.flag.label)).collect();
    let counts = [
        Unsaved { names: changed(true), what: |n| trn!(n, "{n} to add", "{n} to add", n), state: Unlock::TurningOn },
        Unsaved { names: changed(false), what: |n| trn!(n, "{n} to remove", "{n} to remove", n), state: Unlock::TurningOff },
    ];
    // `Some(None)` is Discard.
    let edited: Option<Option<(Vec<_>, bool)>> = widgets::card_fill_with_note(ui, tr("Abilities"), &counts, note, |ui| {
        if edit::has_fixed_abilities(ch) {
            let text = tr!("⚠ Normally, {who}'s abilities can't be changed in the game.", who = tr(edit::CHARACTERS[ch]));
            ui.label(RichText::new(text).small().color(widgets::REVIEW)).on_hover_text(tr(FIXED_ABILITIES_TIP));
            ui.add_space(4.0);
        }
        ui.horizontal_wrapped(|ui| {
            let count = |kind: Option<abilities::Kind>| abilities::all().iter().filter(|a| kind.is_none_or(|k| a.kind == k) && knows(a)).count();
            widgets::kind_tabs(ui, &mut st.ability_kind, &abilities::Kind::ALL, abilities::Kind::name, count);
        });
        ui.add_space(4.0);
        let of_kind: Vec<_> = abilities::all().iter().filter(|a| st.ability_kind.is_none_or(|k| a.kind == k)).copied().collect();
        let known: Vec<_> = of_kind.iter().filter(|a| knows(a)).collect();
        let line = |a: &&abilities::GridAbility| {
            let bit = a.flag.bit;
            let tip = widgets::bit_tip(a.flag.offset + CHARACTER_STRIDE * ch + bit / 8, bit % 8);
            widgets::Listed { name: tr(a.flag.label), tip, added: !saved(a) }
        };
        let list: Vec<_> = known.iter().map(line).collect();
        let all_tip = match st.ability_kind {
            Some(k) => tr!("Every {kind} ability. {tip}.", kind = k.name(), tip = tr(ABILITIES_TIP)),
            None => tr!("Every ability. {tip}.", tip = tr(ABILITIES_TIP)),
        };
        let text = widgets::ListText { add: tr("Add ability…"), none: tr("No match. Abilities on the\nlist aren't offered."), all: tr("Learn all"), all_tip: &all_tip, discard_tip: tr(DISCARD_TIP) };
        let remove_tip = if ch < ffx_core::sphere::PARTY { tr("Remove. Also locks its node on the sphere grid.") } else { tr("Remove") };
        let free = |e: &Entry| of_kind.iter().any(|a| a.node == e.id() && !knows(a));
        let unsaved = abilities::all().iter().any(|a| abilities::can_restore(&shown, on_disk, ch, a));
        let edit = widgets::add_list(ui, "abilities", tables::SPHERE_GRID_NODES, &text, &mut st.combo_filter, &list, remove_tip, unsaved, free)?;
        Some(Some(match edit {
            ListEdit::Discard => return Some(None),
            ListEdit::Add(e) => (of_kind.iter().filter(|a| a.node == e.id()).copied().collect(), true),
            ListEdit::All => (of_kind.clone(), true),
            ListEdit::Remove(i) => (vec![*known[i]], false),
        }))
    });
    match edited {
        Some(Some((changed, on))) => set_abilities(save, grid, &[ch], &changed, on),
        Some(None) => discard_abilities(save, on_disk, grid, ch),
        None => false,
    }
}

/// A name typed into the Name box but not yet applied (it applies on Enter or when the box loses
/// focus, so Ctrl+S while typing would otherwise miss it).
pub fn name_pending(st: &State, save: &Save) -> bool {
    st.name_for.is_some_and(|ch| st.name_buf != st.name_was && st.name_buf != misc::character_name(save, ch).unwrap_or_default())
}

/// Write a typed-but-unapplied name into the save. Returns whether the save changed.
pub fn commit_name(st: &State, save: &mut Save) -> bool {
    match st.name_for {
        Some(ch) if name_pending(st, save) => misc::set_character_name(save, ch, &st.name_buf).is_ok(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use ffx_core::sphere;

    /// The box is there for every aeon and no one else, and the Magus Sisters share Cindy's.
    #[test]
    fn a_click_sets_whether_an_aeon_was_summoned() {
        let mut t = crate::history_tests::Test::new("summoned-before");
        let start = t.app.session.as_ref().unwrap().opened.save.buf.clone();
        for ch in 0..CHARACTER_COUNT {
            t.app.chars.ch = ch;
            t.frame(vec![]);
            let shown = t.frame(vec![]).iter().any(|w| w.label == "Summoned before");
            assert_eq!(shown, ch >= edit::FIRST_AEON);
            if !shown {
                continue;
            }
            t.click("Summoned before");
            let save = &t.app.session.as_ref().unwrap().opened.save;
            let changed: Vec<_> = (0..start.len()).filter(|&i| save.buf[i] != start[i]).collect();
            assert_eq!(changed, [aeon::summoned_flag(ch).unwrap().0]);
            t.undo();
            assert!(t.app.session.as_ref().unwrap().opened.save.buf == start);
        }
    }

    /// Max Stats queues the nodes. Saving gives what the core action writes, and Discard gives back
    /// the stats that counted on those nodes.
    #[test]
    fn max_stats_waits_on_the_grid() {
        let everyone: Vec<usize> = (0..CHARACTER_COUNT).collect();
        for chars in [&[0][..], &[2], &[9], &everyone] {
            let mut start = fixtures::save(fixtures::LATER);
            // An edited gauge maximum, which Max Stats puts back.
            edit::write_stat(&mut start, &edit::OVERDRIVE_GAUGE_MAX, chars[0], 255).unwrap();
            let nodes = |s: &Save| s.buf[sphere::NODES..sphere::NODES + 2 * sphere::NODE_SLOTS].to_vec();
            let (mut save, mut grid) = (start.clone(), Pending::default());
            assert!(max_stats(&mut save, &mut grid, chars));
            assert_eq!(nodes(&save), nodes(&start), "nothing on the grid is written yet");
            assert_eq!(grid.is_empty(), chars == [9], "only aeons have nothing to queue");

            let mut want = start.clone();
            chars.iter().for_each(|&ch| actions::max_stats(&mut want, ch).unwrap());
            let (mut saved, mut g) = (save.clone(), grid.clone());
            g.apply(&mut saved).unwrap();
            assert!(saved.buf == want.buf, "the trails too");

            // A second click, and an ability queued after it, don't lose the old stats.
            max_stats(&mut save, &mut grid, chars);
            set_abilities(&mut save, &mut grid, &[3], &abilities::all()[..1], true);
            // A stat typed in by hand afterwards stays.
            let strength = &edit::STRENGTH;
            edit::write_stat(&mut save, strength, chars[0], 50).unwrap();
            grid.discard(&mut save);
            assert!(grid.is_empty() && nodes(&save) == nodes(&start));
            assert_eq!(edit::read_stat(&save, strength, chars[0]), Ok(50));
            for &ch in chars.iter().filter(|&&ch| ch < sphere::PARTY) {
                for stat in edit::BASE_STATS.iter().filter(|s| ch != chars[0] || s.label != strength.label) {
                    assert_eq!(edit::read_stat(&save, stat, ch), edit::read_stat(&start, stat, ch), "{} of {ch}", stat.label);
                }
            }
            // The aeons count on Yuna's nodes. If she has none pending, theirs stay as maxed.
            let after = |ch| if chars.contains(&1) && ch >= edit::FIRST_AEON { &start } else { &want };
            for &ch in chars.iter().filter(|&&ch| ch >= sphere::PARTY) {
                assert_eq!(edit::read_stat(&save, &edit::BASE_HP, ch), edit::read_stat(after(ch), &edit::BASE_HP, ch));
            }
        }
    }

    /// The route of Max Stats is saved as it was drawn, also with other changes pending: a node, an ability taken
    /// away, a lock opened. A second click keeps it, and so does locking one of its nodes again.
    #[test]
    fn max_stats_keeps_its_route_among_pending_changes() {
        let mut save = fixtures::save(fixtures::LATER);
        let mut grid = Pending::default();
        let find = |s: &Save, ok: &dyn Fn(usize, u8) -> bool| (0..sphere::NODE_SLOTS).find(|&n| ok(n, sphere::node_type(s, n).unwrap())).unwrap();
        for ch in [0, 1] {
            let stat = find(&save, &|n, t| sphere::is_stat(t) && !sphere::activated(&save, n, ch).unwrap());
            let known = find(&save, &|n, t| sphere::is_ability(t) && sphere::activated(&save, n, ch).unwrap());
            grid.toggle(&save, stat, ch);
            grid.toggle(&save, known, ch);
        }
        let lock = find(&save, &|_, t| sphere::is_lock(t));
        assert!(grid.toggle_lock(&save, lock));
        let mut want = grid.applied(&save).unwrap();
        for ch in [0, 1] {
            actions::max_stats(&mut want, ch).unwrap();
        }
        max_stats(&mut save, &mut grid, &[0, 1]);
        let links = |s: &Save| s.buf[sphere::LINKS..][..sphere::LINK_COUNT].to_vec();
        assert!(links(&grid.applied(&save).unwrap()) == links(&want));
        grid.prune(&save);
        max_stats(&mut save, &mut grid, &[0, 1]);
        assert!(links(&grid.applied(&save).unwrap()) == links(&want));

        let node = find(&save, &|n, t| sphere::is_stat(t) && grid.state(&save, n, 0) == crate::sphere_window::Unlock::TurningOn);
        grid.toggle(&save, node, 0);
        assert!(links(&grid.applied(&save).unwrap()) == links(&want));
    }

    /// Once the nodes are saved, a later Discard leaves the stats alone.
    #[test]
    fn saved_max_stats_survive_a_later_discard() {
        let (mut save, mut grid) = (fixtures::save(fixtures::LATER), Pending::default());
        max_stats(&mut save, &mut grid, &[0]);
        grid.apply(&mut save).unwrap();
        let saved = save.buf.clone();
        max_stats(&mut save, &mut grid, &[0]);
        let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::is_stat(sphere::node_type(&save, n).unwrap())).unwrap();
        grid.toggle(&save, node, 0);
        grid.discard(&mut save);
        assert!(save.buf == saved);
        // The same when the nodes got into the save through the grid window's Actions menu.
        let mut save = fixtures::save(fixtures::LATER);
        max_stats(&mut save, &mut grid, &[0]);
        sphere::activate_all(&mut save, Some(0)).unwrap();
        let before = save.buf.clone();
        grid.prune(&save);
        grid.discard(&mut save);
        assert!(save.buf == before);
    }

    /// Lulu's Fury waits with the grid change that teaches its spell, and one always stays.
    #[test]
    fn a_fury_waits_with_its_spell() {
        let mut save = fixtures::save(fixtures::LATER);
        let start = save.buf.clone();
        let mut grid = Pending::default();
        let fury = |s: &Save, name: &str| overdrives::of(edit::LULU).any(|i| ffx_core::flags::OVERDRIVES[i].label == name && overdrives::is_on(s, i));
        let ultima: Vec<_> = abilities::all().iter().filter(|a| a.flag.label == "Ultima").copied().collect();
        set_abilities(&mut save, &mut grid, &[edit::LULU], &ultima, true);
        assert!(save.buf == start && fury(&grid.shown(&save), "Ultima Fury"));
        grid.discard(&mut save);
        assert!(!fury(&grid.shown(&save), "Ultima Fury"));
        // The same from the node itself.
        let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::node_type(&save, n) == Ok(ultima[0].node)).unwrap();
        grid.toggle(&save, node, edit::LULU);
        assert!(fury(&grid.shown(&save), "Ultima Fury"));
        grid.apply(&mut save).unwrap();
        assert!(fury(&save, "Ultima Fury"));
        grid.toggle(&save, node, edit::LULU);
        assert!(!fury(&grid.shown(&save), "Ultima Fury"));

        set_abilities(&mut save, &mut grid, &[edit::LULU], abilities::all(), false);
        grid.apply(&mut save).unwrap();
        let on: Vec<_> = overdrives::of(edit::LULU).filter(|&i| overdrives::is_on(&save, i)).collect();
        assert_eq!(on, [overdrives::of(edit::LULU).start]);
        set_abilities(&mut save, &mut grid, &[edit::LULU], abilities::all(), true);
        grid.apply(&mut save).unwrap();
        assert!(overdrives::of(edit::LULU).all(|i| overdrives::is_on(&save, i)));
    }

    /// Ticking an ability here saves the same as clicking its node on the map: the ability, the node and
    /// Lulu's Fury. So does going back, also among the pending nodes of Max Stats.
    #[test]
    fn an_ability_and_its_node_change_alike() {
        let start = fixtures::save(fixtures::LATER);
        let mut maxed = (start.clone(), Pending::default());
        max_stats(&mut maxed.0, &mut maxed.1, &(0..sphere::PARTY).collect::<Vec<_>>());
        let compare = |(save, pending): &(Save, Pending), ch: usize, a: &abilities::GridAbility| {
            let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::node_type(save, n) == Ok(a.node)).unwrap();
            let had = sphere::activated(save, node, ch).unwrap();
            let (mut save, mut here, mut map) = (save.clone(), pending.clone(), pending.clone());
            for on in [!had, had] {
                let what = format!("{} of {ch}: {on}", a.flag.label);
                assert!(!set_abilities(&mut save, &mut here, &[ch], std::slice::from_ref(a), on), "{what} waits for a save");
                map.toggle(&save, node, ch);
                let (here, map) = (here.applied(&save).unwrap(), map.applied(&save).unwrap());
                assert!(here.buf == map.buf, "{what}");
                assert_eq!(edit::character_flag(&here, a.flag, ch), Ok(on), "{what}");
                assert_eq!(sphere::activated(&here, node, ch), Ok(on), "{what}");
            }
        };
        for (i, a) in abilities::all().iter().enumerate() {
            (0..sphere::PARTY).for_each(|ch| compare(&(start.clone(), Pending::default()), ch, a));
            compare(&maxed, i % sphere::PARTY, a);
        }
    }

    /// Abilities on the grid wait as pending grid changes; the others are written at once.
    #[test]
    fn abilities_wait_on_the_grid() {
        let mut save = fixtures::save(fixtures::EARLY);
        let start = save.buf.clone();
        let mut grid = Pending::default();
        let a = abilities::all().iter().find(|a| a.flag.label == "Ultima").unwrap();
        let one = std::slice::from_ref(a);
        let (lulu, yojimbo) = (5, 14);

        assert!(!set_abilities(&mut save, &mut grid, &[lulu], one, true));
        assert!(save.buf == start && grid.len() == 1);
        let new = grid.applied(&save).unwrap();
        assert!(edit::character_flag(&new, a.flag, lulu).unwrap());
        let node = (0..sphere::NODE_SLOTS).find(|&i| sphere::node_type(&save, i) == Ok(a.node)).unwrap();
        assert_eq!(grid.state(&save, node, lulu), crate::sphere_window::Unlock::TurningOn);
        assert!(!set_abilities(&mut save, &mut grid, &[lulu], one, false));
        assert!(grid.is_empty(), "unticking it again leaves nothing pending");

        assert!(set_abilities(&mut save, &mut grid, &[yojimbo], one, true));
        assert!(grid.is_empty() && edit::character_flag(&save, a.flag, yojimbo).unwrap());

        // Attack, Item, Defend and the like are never touched.
        let fixed = |s: &Save| {
            let listed = |f| abilities::with_flag(f).is_some();
            let fixed = ffx_core::flags::CHARACTER_ABILITIES.iter().filter(|f| !listed(*f));
            fixed.flat_map(|f| (0..CHARACTER_COUNT).map(|c| edit::character_flag(s, f, c).unwrap())).collect::<Vec<_>>()
        };
        let before = fixed(&save);
        let all: Vec<usize> = (0..CHARACTER_COUNT).collect();
        assert!(set_abilities(&mut save, &mut grid, &all, abilities::all(), true));
        grid.apply(&mut save).unwrap();
        assert!(all.iter().all(|&ch| abilities::all().iter().all(|a| edit::character_flag(&save, a.flag, ch).unwrap())));
        assert!(abilities::sync(&mut save).unwrap().is_empty());
        set_abilities(&mut save, &mut grid, &all, abilities::all(), false);
        grid.apply(&mut save).unwrap();
        assert!(all.iter().all(|&ch| abilities::all().iter().all(|a| !edit::character_flag(&save, a.flag, ch).unwrap())));
        assert!(fixed(&save) == before);
    }
}
