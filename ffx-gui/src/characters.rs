//! Characters tab: per-character stats, name, activation, abilities, overdrives and their modes, plus party order.

use crate::misc_tab;
use crate::pending::{Pending, Unlock};
use crate::status_bar::OrTell;
use crate::widgets::{self, card, card_fill, number, offset_tip, Combo, Group, ListEdit, HelpText, Unsaved, MUTED, OK, WARN};
use eframe::egui::{self, Align, Layout, RichText, Ui};
use ffx_core::edit::{self, CHARACTER_COUNT};
use ffx_core::aeon::{self, Origin, OwnStats, Share};
use ffx_core::stat_caps;
use ffx_core::overdrive_modes::{self, Counts};
use ffx_core::flags::{CHARACTER_STRIDE, OVERDRIVE_MODE_COUNTERS, OVERDRIVE_MODE_FLAGS};
use ffx_core::save::Save;
use ffx_core::tables::Entry;
use ffx_core::{abilities, actions, language, misc, overdrives, schema, tables};
use ffx_core::translate::{self, msg, thousands, tr, trn};

const MAX_STATS_TIP: &str = msg!("Activates all stat-based sphere grids for characters with sphere grids");
const AEON_MAX_STATS_TIP: &str = msg!("Gives every stat the highest Aeon's Soul bonus that counts");
const MAX_BASE_STATS_TIP: &str = msg!("Maxes the base stats without touching the sphere grid");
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

const BONUS_TIP: &str = msg!("The field is what Aeon's Soul has added to this aeon. The total is that plus a base from Yuna's stats and the number of battles.\nThe base follows changes to Yuna. Point at the question mark beside a stat for the numbers, and see Characters in Help for how it works. Advanced Override lets you edit it.");
const PARTY_TIP: &str = msg!("The field is the base stat. The total is what the game uses: the base plus the activated sphere grid nodes, up to the game's limit. For HP and MP, the armor they wear counts too. Point at a total to see the sum and what their gear adds.");
const GRID_TIP: &str = msg!("From this character's activated sphere grid nodes, pending ones included");
const TOTAL_TIP: &str = msg!("The base plus the bonus, up to the game's limit.");
const CURRENT_TIP: &str = msg!("The maximum the game works out: base, sphere grid and armor, or an aeon's base and bonus. The current value can't be higher. It comes down with the maximum, and when it is full it goes up with it too.");
const SUMMONED_TIP: &str = msg!("Without the check mark, the game plays the long summoning animation the next time. Summoning the aeon turns it on again.");
const SISTERS_TIP: &str = msg!("Cindy, Sandy and Mindy are summoned together, so they share this one.");
const UNUSUAL_MODE: &str = msg!("The game never gives this mode to a character. What it does for one is untested, so use it at your own risk.");
/// The Stats card is as wide for an aeon as for anyone else, so that nothing moves when another character is picked.
const STATS_WIDTH: f32 = 254.0;
/// Its columns: the name with what is added to the field at the end, the field (up to "99999"), and the total.
const NAME_WIDTH: f32 = 121.0;
const FIELD_WIDTH: f32 = 51.0;
const TOTAL_WIDTH: f32 = 41.0;
/// The base of an aeon is a field with Advanced Override: up to "255", or as wide as the others for HP and MP.
const SMALL_FIELD_WIDTH: f32 = 34.0;
/// How much wider the first column is for an aeon, with the question mark and room for that field.
const BASE_EXTRA: f32 = 22.0;

#[derive(Default)]
pub struct State {
    pub ch: usize,
    /// The kind of ability the Abilities card lists. `None` is all of them.
    ability_kind: Option<abilities::Kind>,
    name_buf: String,
    /// The name in the save that `name_buf` started from. While the two are the same, nothing was typed.
    name_was: String,
    name_for: Option<usize>,
    pub party_override: bool,
    /// Whether values that are normally locked, such as the overdrive gauge's maximum, can be changed, and fields that
    /// normally don't matter are shown.
    pub advanced_override: bool,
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
fn all_characters_menu(ui: &mut Ui, counts: &mut Counts, save: &mut Save, grid: &mut Pending) {
    let everyone: [usize; CHARACTER_COUNT] = std::array::from_fn(|c| c);
    widgets::drop_menu(ui, tr("All Characters"), |ui| {
        if widgets::menu_item(ui, tr("Max All Stats"), tr(MAX_STATS_TIP)) {
            max_stats(save, grid, &everyone).or_tell(ui.ctx());
        }
        if widgets::menu_item(ui, tr("Get All Abilities"), tr(ABILITIES_TIP)) {
            set_abilities(save, grid, &everyone, abilities::all(), true).or_tell(ui.ctx());
        }
        if widgets::menu_item(ui, tr("Get All Overdrive Modes"), tr("Stoic to Loner, for the mainline characters and Seymour. Aeons can't use these modes and are left alone.")) {
            actions::get_all_overdrive_modes_everyone(save, counts).or_tell(ui.ctx());
        }
        ui.menu_button(tr("Set Activation"), |ui| {
            for e in tables::ACTIVATION {
                if widgets::menu_item(ui, tr(e.name), tr(ACTIVATION_ALL_TIP)) {
                    actions::set_activation_everyone(save, e.id()).or_tell(ui.ctx());
                }
            }
        });
        if widgets::menu_item(ui, tr("Only Tidus In Party"), tr(ONLY_TIDUS_TIP)) {
            actions::only_tidus_in_party(save).or_tell(ui.ctx());
        }
    });
}

/// `saved` is the save as last opened or saved. `grid` holds the sphere grid changes that wait for a save. Abilities on the grid are changed there.
pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save, saved: &Save, grid: &mut Pending) {
    // ---------------------------------------------------------------- party order
    // The party order is one list for the whole save (18 bytes from PARTY_ORDER_OFFSET), not
    // per character, so it sits in its own strip above the character list. It scrolls sideways
    // when the window is too narrow for all 18 slots.
    egui::Panel::top("party_strip").show(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("PARTY ORDER")).small().color(MUTED));
            ui.add_space(12.0);
            ui.checkbox(&mut st.party_override, RichText::new(tr("Override")).small()).on_hover_text(
                tr("Show all 18 slots and let them hold anyone: disabled and inactivated characters, Seymour, the aeons and the Magus Sisters. \
                 Without it, an empty slot at the end takes the mainline characters and Seymour. Whoever is in another slot changes places when you pick them."),
            );
            ui.add_space(12.0);
            all_characters_menu(ui, &mut st.mode_counts, save, grid);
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
                            actions::swap_party_members(save, slot - 1, slot).or_tell(ui.ctx());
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
                    let groups = titles.map(|title| Group { title, warn: None });
                    let is_aeon = |id: u8| (edit::FIRST_AEON..CHARACTER_COUNT).contains(&(id as usize));
                    let keep = |e: &Entry| swaps.contains(&e.id()) || offered.contains(&e.id());
                    let place = |e: &Entry| match e.id() {
                        id if swaps.contains(&id) => (1, 0),
                        id if anyone && is_aeon(id) => (2, 0),
                        _ => (0, 0),
                    };
                    // An open list keeps its size, so the long one with Override has an id of its own.
                    let picked = Combo::new(tables::PARTY_MEMBERS, &[cur], 92.0, tip).keep(&keep).grouped(&groups, &place).show(ui, ("party", slot, anyone));
                    if let Some(e) = picked {
                        actions::pick_for_party_slot(save, slot, e.id()).or_tell(ui.ctx());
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
    egui::Panel::left("char_list").resizable(false).exact_size(crate::equipment::LIST_W).show(ui, |ui| {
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

    egui::CentralPanel::default().show(ui, |ui| {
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
                    misc::set_character_name(save, ch, &st.name_buf).or_tell(ui.ctx());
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
                    if let Some(e) = Combo::new(tables::ACTIVATION, &[a], 120.0, tip).keep(&|e| allowed.contains(&e.id())).show(ui, ("act", ch)) {
                        actions::set_activation(save, ch, e.id()).or_tell(ui.ctx());
                    }
                }
                // An aeon has only the one mode, so there is nothing to pick unless the save holds another.
                let aeon = ch >= edit::FIRST_AEON;
                if let Some(m) = edit::overdrive_mode(save, ch).ok().filter(|&m| !aeon || m != edit::AEON_OVERDRIVE_MODE) {
                    ui.add_space(10.0);
                    ui.label(tr("Overdrive Mode"));
                    let off = edit::char_offset(edit::OVERDRIVE_MODE_OFFSET, ch);
                    let mode_tip = with_mode_help(m, offset_tip(off, 1));
                    let tip = format!("{mode_tip}\n{}", tr("Picking a mode also learns it. Picking another one undoes that."));
                    let usual = |e: &Entry| edit::can_use_overdrive_mode(ch, e.id());
                    let all = st.advanced_override && !aeon;
                    let groups = [Group { title: "", warn: None }, Group { title: tr("Not for this character"), warn: Some(tr(UNUSUAL_MODE)) }];
                    let (keep, place) = (|e: &Entry| all || usual(e), |e: &Entry| (usize::from(!usual(e)), 0));
                    if let Some(e) = Combo::new(tables::OVERDRIVE_MODES, &[m], 140.0, tip).keep(&keep).grouped(&groups, &place).explained(&|e| overdrive_modes::about(e.id()).map(tr)).show(ui, ("odm", ch)) {
                        st.mode_counts.pick(save, ch, e.id()).or_tell(ui.ctx());
                    }
                }
                summoned_checkbox(ui, save, ch);
                ui.add_space(10.0);
                if widgets::menu_item(ui, tr("Max Stats"), tr(if aeon { AEON_MAX_STATS_TIP } else { MAX_STATS_TIP })) {
                    max_stats(save, grid, &[ch]).or_tell(ui.ctx());
                }
                widgets::drop_menu(ui, tr("More"), |ui| {
                    ui.label(RichText::new(tr(edit::CHARACTERS[ch])).small().color(MUTED));
                    if widgets::menu_item(ui, tr("Max Base Stats"), tr(MAX_BASE_STATS_TIP)) {
                        grid.edit_with_stats(save, |s| actions::max_base_stats(s, ch)).or_tell(ui.ctx());
                    }
                    if ui.button(tr("Get All Abilities")).on_hover_help(tr(ABILITIES_TIP)).clicked() {
                        set_abilities(save, grid, &[ch], abilities::all(), true).or_tell(ui.ctx());
                    }
                    if widgets::menu_item(ui, tr("Remove All Abilities"), tr(REMOVE_TIP)) {
                        set_abilities(save, grid, &[ch], abilities::all(), false).or_tell(ui.ctx());
                    }
                    if !aeon && ui.button(tr("Get All Overdrive Modes")).on_hover_text(tr("Stoic to Loner")).clicked() {
                        actions::get_all_overdrive_modes(save, &mut st.mode_counts, ch).or_tell(ui.ctx());
                        ui.close();
                    }
                    ui.separator();
                    ui.checkbox(&mut st.advanced_override, tr("Advanced Override")).on_hover_help(tr(OVERRIDE_TIP));
                });
            });
            ui.add_space(10.0);

            // ---------------------------------------------------------------- stats + party
            // Stats take about 282 px; the other cards fit beside them when at least two
            // ability columns do. Overdrives and their modes come first: abilities can be a long list.
            let beside_w = ui.available_width() - 282.0;
            let beside = beside_w >= 2.0 * ABILITY_CELL + 40.0;
            ui.horizontal_top(|ui| {
                let shown = grid.shown(save);
                let own = &if st.advanced_override { OwnStats::as_stored(&shown) } else { OwnStats::read(&shown) };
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
                            for s in group.iter().filter(|s| st.advanced_override || edit::is_useful_stat(ch, s)) {
                                stat_row(ui, save, &shown, own, ch, s, st.advanced_override);
                            }
                        }
                        if ch < edit::AFFECTION_CHARACTERS {
                            if let Ok(v) = edit::affection(save, ch) {
                                ui.label(tr("Affection"));
                                if let Some(n) = number(ui, v, u32::MAX, edit::AFFECTION_OFFSET + 4 * ch, 4) {
                                    edit::set_affection(save, ch, n).or_tell(ui.ctx());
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
                });

                if beside {
                    ui.vertical(|ui| {
                        overdrives_card(ui, save, saved, grid, ch);
                        overdrive_modes_card(ui, &mut st.mode_counts, save, ch);
                        abilities_card(ui, st, save, saved, grid, ch);
                    });
                }
            });
            ui.add_space(10.0);

            if !beside {
                overdrives_card(ui, save, saved, grid, ch);
                overdrive_modes_card(ui, &mut st.mode_counts, save, ch);
                abilities_card(ui, st, save, saved, grid, ch);
                ui.add_space(10.0);
            }
            ui.label(RichText::new(tr("Hover any control to see the exact save offset it writes.")).small());
        });
    });
}

/// Whether an aeon was summoned before. Nothing for anyone else.
fn summoned_checkbox(ui: &mut Ui, save: &mut Save, ch: usize) {
    let (Some((offset, bit)), Ok(on)) = (aeon::summoned_flag(ch), aeon::summoned_before(save, ch)) else { return };
    ui.add_space(10.0);
    let mut tip = format!("{}\n{}", widgets::bit_tip(offset, bit), tr(SUMMONED_TIP));
    if ch >= edit::CINDY {
        tip = format!("{tip}\n{}", tr(SISTERS_TIP));
    }
    if let Some(v) = widgets::checkbox_with_tip(ui, tr("Summoned before"), on, tip) {
        aeon::set_summoned_before(save, ch, v).or_tell(ui.ctx());
    }
}

/// Minimum width of one cell in the abilities grid and the overdrive modes grid (label + checkbox,
/// and label + counter). The cards fill the window and the columns stretch to fill the cards.
const ABILITY_CELL: f32 = 160.0;
const OD_CELL: f32 = 150.0;
/// Between a mode's checkbox, its name and its counter.
const OD_GAP: f32 = 8.0;

/// One line of the Stats card. `shown` is the save with the pending grid changes in it, `own` what the aeons
/// have without their bonus. `unlocked` is Advanced Override.
fn stat_row(ui: &mut Ui, save: &mut Save, shown: &Save, own: &OwnStats, ch: usize, s: &edit::Stat, unlocked: bool) {
    let off = edit::char_offset(s.offset, ch);
    let Ok(v) = edit::read_stat(save, s, ch) else { return };
    let base_stat = edit::BASE_STATS.contains(s);
    let bonus = ch >= edit::FIRST_AEON && base_stat;
    let width = if bonus { NAME_WIDTH + BASE_EXTRA } else { NAME_WIDTH };
    let name = ui.allocate_exact_size(egui::vec2(width, ui.spacing().interact_size.y), egui::Sense::hover()).0;
    in_rect(ui, name, Layout::left_to_right(Align::Center), |ui| ui.label(s.short()));
    // What is added to the field: an aeon's own part, or the sphere grid.
    let added = if bonus { own.base(ch, s) } else { stat_caps::total(shown, ch, s, v).map(|t| t.nodes) };
    if let Some(added) = added {
        in_rect(ui, name, Layout::right_to_left(Align::Center), |ui| {
            let number = RichText::new(thousands(added)).color(MUTED);
            if !bonus {
                ui.label(number).on_hover_help(tr(GRID_TIP));
                return;
            }
            ui.spacing_mut().item_spacing.x = 3.0;
            widgets::question_mark(ui).on_hover_help_from(|| base_tip(shown, ch, s));
            if unlocked {
                base_field(ui, save, shown, own, ch, s);
            } else {
                ui.label(number).on_hover_help_from(|| base_tip(shown, ch, s));
            }
        });
    }
    ui.horizontal(|ui| {
        // The highest current HP or MP, by the nodes with the pending ones, as after a save.
        let most = match *s {
            edit::CURRENT_HP => stat_caps::maximum(shown, ch).ok().map(|m| m.0),
            edit::CURRENT_MP => stat_caps::maximum(shown, ch).ok().map(|m| m.1),
            _ => None,
        };
        let limit = if bonus { own.limit(ch, s) } else { most.or(edit::stat_limit(save, s, ch).ok()).unwrap_or(s.max) };
        let now = match number(ui, v, limit, off, s.size) {
            Some(n) => {
                aeon::set_stat(save, own, ch, s, n).or_tell(ui.ctx());
                n
            }
            None => v,
        };
        if base_stat {
            ui.spacing_mut().item_spacing.x = 3.0;
            let party = stat_caps::total(shown, ch, s, now);
            if let Some(total) = party.map(|t| t.value()).or_else(|| own.total(ch, s, now)) {
                let tip = party.map_or(tr(TOTAL_TIP).to_string(), |t| total_tip(s, &t, stat_caps::gear_bonus(shown, ch, s).as_ref()));
                let text = RichText::new(thousands(total)).color(MUTED);
                let at = ui.allocate_exact_size(egui::vec2(TOTAL_WIDTH, ui.spacing().interact_size.y), egui::Sense::hover()).0;
                in_rect(ui, at, Layout::right_to_left(Align::Center), |ui| ui.label(text)).on_hover_help(tip);
            }
            if bonus && aeon::is_wasted(s, now, own.limit(ch, s)) {
                widgets::review(ui, &tr!("Over the game's limit of {max}. The game stops there, so the extra does nothing. The highest bonus that counts is {limit}. The ⚠ list has a Fix.", max = thousands(s.max), limit = thousands(own.limit(ch, s))));
            }
        } else if let Some(most) = most {
            ui.label(RichText::new(format!("/ {}", thousands(most))).color(MUTED)).on_hover_text(tr(CURRENT_TIP));
        }
        if *s == edit::OVERDRIVE_GAUGE {
            gauge_max(ui, save, ch, unlocked);
        }
        // By the nodes with the pending ones, as after a save. The value is kept as it is.
        if let Some(why) = stat_caps::too_high(shown, ch, s) {
            crate::warnings::mark_stat(ui, shown, ch, s, &why);
        }
    });
    ui.end_row();
}

/// Draw something in a space that is already set aside, or over more than one column of a table.
fn in_rect<R>(ui: &mut Ui, rect: egui::Rect, layout: Layout, add: impl FnOnce(&mut Ui) -> R) -> R {
    add(&mut ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout)))
}

/// An aeon's stat without the bonus, as a field. What is typed goes into the save as it is (`aeon::set_base`).
fn base_field(ui: &mut Ui, save: &mut Save, shown: &Save, own: &OwnStats, ch: usize, s: &edit::Stat) {
    let Some((base, highest)) = own.base(ch, s).zip(aeon::highest_base(save, ch, s)) else { return };
    ui.spacing_mut().interact_size.x = if s.max > 999 { FIELD_WIDTH } else { SMALL_FIELD_WIDTH };
    let mut wanted = base;
    // Only once the number is complete, so that a digit on the way doesn't pass for the one the game works out.
    let field = egui::DragValue::new(&mut wanted).range(0..=highest.max(base)).speed(1.0).update_while_editing(false);
    let r = ui.add(field).on_hover_help_from(|| base_tip(shown, ch, s));
    if r.changed() && wanted != base {
        aeon::set_base(save, ch, s, wanted).or_tell(ui.ctx());
    }
}

/// The numbers of this save that make up an aeon's stat without the bonus. Help explains how the game gets there. `shown` has the pending grid changes in it.
fn base_tip(shown: &Save, ch: usize, s: &edit::Stat) -> String {
    let mut lines = vec![];
    match Origin::read(shown, ch, s) {
        None => {}
        Some(Origin::Luck(luck)) => lines.push(tr!("Yuna's Luck: {luck}", luck)),
        Some(Origin::Formula { yuna, percent, sum, share, least, battles }) => {
            let (own, part) = (yuna * percent / 100, share.amount(sum));
            lines.push(tr!("Yuna's {stat}: {yuna} × {percent}% = {own}", stat = s.short(), yuna = thousands(yuna), percent, own = thousands(own)));
            let (sum, part_text) = (thousands(sum), thousands(part));
            lines.push(match share {
                Share::Times(n) => tr!("Her stats added up: {sum} × {n} = {part}", sum, n, part = part_text),
                Share::Tenths(n) => tr!("Her stats added up: {sum} × {n} ÷ 10 = {part}", sum, n, part = part_text),
                Share::DividedBy(n) => tr!("Her stats added up: {sum} ÷ {n} = {part}", sum, n, part = part_text),
            });
            let total = own + part;
            lines.push(tr!("Together: {total}", total = thousands(total)));
            if least > total {
                lines.push(match battles {
                    0 => tr!("Minimum: {least}", least = thousands(least)),
                    _ => tr!("Minimum from {battles} battles on: {least}", battles, least = thousands(least)),
                });
            }
            if total.max(least) > s.max {
                lines.push(tr!("Limit: {limit}", limit = thousands(s.max)));
            }
        }
    }
    lines.join("\n")
}

/// How the total of a party member's stat comes about, for the hover text, with what their gear does for the stat.
fn total_tip(s: &edit::Stat, t: &stat_caps::Total, gear: Option<&stat_caps::GearBonus>) -> String {
    let (stat, sum) = (s.short(), thousands(t.without_gear()));
    let mut lines = vec![tr!("Base {base} + {nodes} from the sphere grid = {total}", base = thousands(t.base), nodes = thousands(t.nodes), total = sum)];
    if let Some(gear) = gear {
        let abilities = translate::list(&gear.abilities.iter().map(|&a| tr(a)).collect::<Vec<_>>());
        let percent = gear.percent;
        lines.push(match *s {
            _ if gear.abilities.is_empty() => tr!("Gear: no {stat} +% on what they wear", stat),
            edit::BASE_HP | edit::BASE_MP => tr!("Gear: {abilities} = {percent}% of {sum} = {added}", abilities, percent, sum, added = thousands(t.from_gear())),
            edit::STRENGTH => tr!("Gear: {abilities} = {percent}% more physical damage dealt", abilities, percent),
            edit::MAGIC => tr!("Gear: {abilities} = {percent}% more magic damage dealt", abilities, percent),
            edit::DEFENSE => tr!("Gear: {abilities} = {percent}% less physical damage taken", abilities, percent),
            _ => tr!("Gear: {abilities} = {percent}% less magic damage taken", abilities, percent),
        });
        if t.percent > 0 {
            lines.push(tr!("Total: {sum} + {added} = {total}", sum, added = thousands(t.from_gear()), total = thousands(t.uncut())));
        } else if percent > 0 {
            lines.push(tr("The game counts this in battle and leaves the stat as it is, so it isn't in the total.").to_string());
        }
    }
    if t.uncut() > t.limit {
        lines.push(if t.limit < s.max { tr!("The game stops at {limit} without Break {stat} Limit armor.", limit = thousands(t.limit), stat) } else { tr!("The game stops at {limit}.", limit = thousands(t.limit)) });
    }
    lines.join("\n")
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
    in_rect(ui, rect, Layout::left_to_right(Align::Center), |ui| ui.label(text)).on_hover_help(tip);
    ui.end_row();
}

const OVERRIDE_TIP: &str = msg!("Lets you edit an aeon's base stats, and shows the fields that normally don't matter, such as Poison Damage %. It also lets you edit values that are normally locked, such as the overdrive gauge's maximum, and pick any overdrive mode.");
/// Why the overdrive gauge's maximum can't be changed without the override.
const GAUGE_LOCKED: &str = msg!("Every save has 100 here, or 20 for an aeon. An overdrive costs that much, so with a lower maximum it fails and the turn is skipped. A higher one works. Advanced Override, under More, lets you change it.");

/// The "/ 100" after the overdrive gauge, which Advanced Override turns into a field.
fn gauge_max(ui: &mut Ui, save: &mut Save, ch: usize, unlocked: bool) {
    let stat = &edit::OVERDRIVE_GAUGE_MAX;
    let Ok(max) = edit::read_stat(save, stat, ch) else { return };
    let offset = edit::char_offset(stat.offset, ch);
    if unlocked {
        ui.label("/");
        if let Some(n) = number(ui, max, stat.max, offset, stat.size) {
            edit::write_gauge_max(save, ch, n).or_tell(ui.ctx());
        }
    } else {
        ui.label(format!("/ {max}")).on_hover_text(format!("{}\n{}", offset_tip(offset, stat.size), tr(GAUGE_LOCKED)));
    }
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
pub fn max_stats(save: &mut Save, grid: &mut Pending, chars: &[usize]) -> Result<bool, String> {
    let (maxed, changed) = grid.edit_with_stats(save, |s| chars.iter().try_for_each(|&ch| actions::max_stats(s, ch)))?;
    grid.keep_route(save, &maxed, chars);
    Ok(changed)
}

/// Teach or take away abilities (Java actions 1, 8 and 10 for all of them). Those with a node on the grid become pending grid changes, which set
/// the ability too when they are saved. The rest (aeons, Seymour, abilities this grid doesn't have) go
/// straight into the save. Returns whether the save itself changed.
pub fn set_abilities(save: &mut Save, grid: &mut Pending, chars: &[usize], list: &[abilities::GridAbility], on: bool) -> Result<bool, String> {
    let mut each = chars.iter().flat_map(|&ch| list.iter().map(move |a| (ch, a)));
    grid.edit(save, |s| each.try_for_each(|(ch, a)| abilities::set(s, ch, a, on)))
}

/// Put what one character knows back to how it was last opened or saved. Returns whether the save itself changed.
pub fn discard_abilities(save: &mut Save, on_disk: &Save, grid: &mut Pending, ch: usize) -> Result<bool, String> {
    grid.edit(save, |s| {
        let list: Vec<_> = abilities::all().iter().filter(|a| abilities::can_restore(s, on_disk, ch, a)).collect();
        list.into_iter().try_for_each(|a| abilities::restore(s, on_disk, ch, a))
    })
}

/// The character's overdrives, with the space below the card. Yojimbo has none in the list, but his compatibility.
fn overdrives_card(ui: &mut Ui, save: &mut Save, on_disk: &Save, grid: &Pending, ch: usize) {
    if ch == edit::YOJIMBO {
        card_fill(ui, tr("Compatibility"), |ui| {
            ui.label(RichText::new(tr("Helps decide what he does in battle. It starts at 128.")).small().color(MUTED));
            ui.add_space(2.0);
            misc_tab::fields(ui, save, "yojimbo", misc::YOJIMBO.fields);
            let tip = format!("{}\n{}", tr("On once he has asked what you want of him and you chose an answer, hired or not. The mode is that answer."), offset_tip(schema::YOJIMBO_ANSWER.offset, 1));
            if let Some(on) = widgets::checkbox_with_tip(ui, tr("Answered his question"), misc::yojimbo_answered(save), tip) {
                misc::set_yojimbo_answered(save, on).or_tell(ui.ctx());
            }
        });
    } else {
        let list: Vec<usize> = overdrives::of(ch).collect();
        let shown = grid.shown(save);
        card_fill(ui, tr("Overdrives"), |ui| {
            if ch == edit::LULU {
                ui.label(RichText::new(tr("Each Fury is unlocked by the Black Magic spell of the same name.")).small().color(MUTED));
                ui.add_space(2.0);
            }
            widgets::columns_grid_fill(ui, "overdrives", &list, OD_CELL, |ui, &i| widgets::overdrive_checkbox(ui, save, &shown, on_disk, i, ""));
        });
    }
    ui.add_space(2.0);
}

/// A hover text with how the overdrive mode fills the gauge above it.
fn with_mode_help(id: u8, tip: String) -> String {
    match overdrive_modes::about(id) {
        Some(about) => format!("{}\n{tip}", tr(about)),
        None => tip,
    }
}

/// The modes the character can learn, with the space below the card. Nothing for an aeon.
fn overdrive_modes_card(ui: &mut Ui, counts: &mut Counts, save: &mut Save, ch: usize) {
    let rows = edit::listed_overdrive_modes(save, ch);
    if rows.is_empty() {
        return;
    }
    card_fill(ui, tr("Overdrive Modes"), |ui| {
        ui.label(RichText::new(tr("Values of 0 are learned, other values are tracked in-game")).small().color(MUTED));
        ui.add_space(2.0);
        // The longest name is as wide as the name column, so that the counters line up.
        let font = egui::TextStyle::Button.resolve(ui.style());
        let width = |i: &usize| ui.fonts_mut(|f| f.layout_no_wrap(tr(OVERDRIVE_MODE_FLAGS[*i].label).into(), font.clone(), MUTED).size().x);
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
                    let tip = with_mode_help(edit::overdrive_mode_id(f), widgets::bit_tip(off, f.bit));
                    if let Some(v) = widgets::checkbox_with_tip(ui, tr(f.label), on, tip) {
                        counts.set_learned(save, ch, i, v).or_tell(ui.ctx());
                    }
                    ui.add_space((count_at - ui.cursor().left()).max(0.0));
                }
                let coff = edit::char_offset(c.offset, ch);
                if let Ok(n) = save.uint(coff, c.size) {
                    if let Some(v) = number(ui, n, 65535, coff, c.size) {
                        counts.set_count(save, ch, i, v).or_tell(ui.ctx());
                    }
                }
            });
        });
    });
    ui.add_space(2.0);
}

/// What the character knows, once the pending grid changes are saved: a list of what is there, and a picker with the rest.
fn abilities_card(ui: &mut Ui, st: &mut State, save: &mut Save, on_disk: &Save, grid: &mut Pending, ch: usize) {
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
        let add_list = widgets::AddList {
            list: &list,
            table: tables::SPHERE_GRID_NODES,
            free: &|e| of_kind.iter().any(|a| a.node == e.id() && !knows(a)),
            unsaved: abilities::all().iter().any(|a| abilities::can_restore(&shown, on_disk, ch, a)),
            add: tr("Add ability…"),
            none: tr("No match. Abilities on the\nlist aren't offered."),
            all: tr("Learn all"),
            all_tip: &all_tip,
            discard_tip: tr(DISCARD_TIP),
            remove_tip: if ch < ffx_core::sphere::PARTY { tr("Remove. Also locks its node on the sphere grid.") } else { tr("Remove") },
        };
        Some(Some(match add_list.show(ui, "abilities")? {
            ListEdit::Discard => return Some(None),
            ListEdit::Add(e) => (of_kind.iter().filter(|a| a.node == e.id()).copied().collect(), true),
            ListEdit::All => (of_kind.clone(), true),
            ListEdit::Remove(i) => (vec![*known[i]], false),
        }))
    });
    match edited {
        Some(Some((changed, on))) => _ = set_abilities(save, grid, &[ch], &changed, on).or_tell(ui.ctx()),
        Some(None) => _ = discard_abilities(save, on_disk, grid, ch).or_tell(ui.ctx()),
        None => {}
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
#[path = "../tests/unit/characters.rs"]
mod tests;
