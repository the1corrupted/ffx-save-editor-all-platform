//! Items tab: the 112 inventory slots listed by position (like the Java editor, whether used or
//! not) and the key-item flags. Only the lists to pick an item from are sorted by type.

use crate::widgets::{self, card, number, offset_tip, MUTED};
use eframe::egui::{self, RichText, Ui};
use ffx_core::bundles::{self, Bundle, BUNDLES, MISC};
use ffx_core::chapter::{self, Chapter};
use ffx_core::edit::{self, INVENTORY_SLOTS, ITEM_CODES_OFFSET, ITEM_QUANTITIES_OFFSET, MAX_QUANTITY};
use ffx_core::item_groups::{self, ITEM_GROUPS};
use ffx_core::misc_flags::KEY_ITEMS;
use ffx_core::save::Save;
use ffx_core::supplies;
use ffx_core::{actions, tables};
use ffx_core::translate::{self, msg, tr};
use std::collections::HashSet;

/// Why an item belongs on one line, seen in the game with two lines of Power Spheres.
pub const ONE_LINE: &str = msg!("The game keeps one line of up to 99 per item. It shows the wrong count for a second line on the sphere grid, and Sort in the item menu deletes that line.");
pub const COMBINE_TIP: &str = msg!("Combining adds up the quantities. Anything over 99 is lost.");

/// An item on more than one line.
pub struct Double {
    pub name: String,
    /// The slot and the quantity of each of its lines.
    lines: Vec<(usize, u8)>,
}

impl Double {
    /// Such as "Power Sphere: 5 in slot 8, 99 in slot 11".
    pub fn text(&self) -> String {
        let lines: Vec<String> = self.lines.iter().map(|&(i, quantity)| tr!("{quantity} in slot {slot}", quantity, slot = i + 1)).collect();
        tr!("{item}: {lines}", item = self.name, lines = translate::list(&lines))
    }
}

pub fn duplicate_list(save: &Save) -> Vec<Double> {
    let slot = |i: usize| edit::inventory_slot(save, i).ok();
    let double = |g: &Vec<usize>| Double { name: slot(g[0]).map(|s| s.name()).unwrap_or_default(), lines: g.iter().filter_map(|&i| Some((i, slot(i)?.quantity))).collect() };
    edit::duplicate_slots(save).unwrap_or_default().iter().map(double).collect()
}

/// What the Actions menu asks about first.
#[derive(Clone, Copy)]
enum Confirm {
    Fill,
    Clear,
}

/// A list of items to pick from, under a heading for each type. "Nothing" comes first and the battle moves last;
/// `keep` can leave entries out.
#[allow(clippy::too_many_arguments)]
fn item_combo(ui: &mut Ui, id: impl std::hash::Hash, mem: &[u8], current: String, width: f32, filter: &mut String, tip: String, none: &str, keep: impl Fn(&tables::Entry) -> bool) -> Option<&'static tables::Entry> {
    let titles = std::iter::once("").chain(ITEM_GROUPS.iter().map(|g| tr(g.title))).chain([tr("Not inventory items")]);
    let groups: Vec<widgets::Group> = titles.map(|title| widgets::Group { title, warn: None }).collect();
    let place = |e: &tables::Entry| match item_groups::place_of_entry(e) {
        _ if !keep(e) => (usize::MAX, 0),
        Some((group, place)) => (group + 1, place),
        None if e.matches_memory(&edit::EMPTY_SLOT) => (0, 0),
        None => (ITEM_GROUPS.len() + 1, 0),
    };
    widgets::grouped_core(ui, id, tables::ITEMS, mem, current, width, filter, tip, none, &groups, place)
}

/// The space at the left of each column of the inventory.
const COLUMN_GAP: f32 = 10.0;
/// The width of the item boxes. They shrink to fit two columns of slots, but not below the first, which is wide enough for
/// the names of the inventory items.
const ITEM_W: std::ops::RangeInclusive<f32> = 180.0..=240.0;
/// What two columns take up besides the item boxes, with a little to spare for the scroll bar.
const TWO_COLUMNS_REST: f32 = 220.0;

/// How many columns of slots fit in a width, and how wide their item boxes are.
fn columns(width: f32) -> (usize, f32) {
    let item_w = (width - TWO_COLUMNS_REST) / 2.0;
    if item_w < *ITEM_W.start() {
        return (1, *ITEM_W.end());
    }
    (2, item_w.min(*ITEM_W.end()))
}

pub struct State {
    hide_empty: bool,
    search: String,
    key_filter: String,
    combo_filter: String,
    confirm: Option<Confirm>,
    /// Quantity for the "Add item" row.
    add_qty: u8,
    add_msg: String,
    /// What the Actions menu did, or why it couldn't.
    action_msg: Option<Result<String, String>>,
    /// The Chapter Skip table, read when the menu is first opened.
    chapters: Vec<Chapter>,
}

impl Default for State {
    fn default() -> Self {
        State {
            hide_empty: true,
            search: String::new(),
            key_filter: String::new(),
            combo_filter: String::new(),
            confirm: None,
            add_qty: 1,
            add_msg: String::new(),
            action_msg: None,
            chapters: vec![],
        }
    }
}

impl State {
    /// List only the lines of this item.
    pub fn find(&mut self, name: String) {
        self.search = name;
    }

    /// Note the result of an action. True if it changed the save.
    fn did(&mut self, r: Result<(), String>, done: String) -> bool {
        let changed = r.is_ok();
        self.action_msg = Some(r.map(|()| done));
        changed
    }

    /// Undo or redo changed the save: the last edit's message no longer applies.
    pub fn clear_message(&mut self) {
        self.add_msg.clear();
        self.action_msg = None;
    }
}

const ADDS: &str = msg!("Adds to what you have, up to 99 of each.");

/// Such as "10 × Potion".
fn amount(name: &str, n: u32) -> String {
    tr!("{n} × {item}", n, item = tr(name))
}

/// A bundle in its submenu: all of it, then each item, from left to right and then down, like the inventory. There are up to
/// three columns, which fit in the smallest window, and one is enough for `rows` items. Returns true if the save was changed.
fn bundle_menu(ui: &mut Ui, st: &mut State, save: &mut Save, bundle: &Bundle, rows: usize) -> bool {
    const COLUMN_W: f32 = 160.0;
    let columns = bundle.items.len().div_ceil(rows).min(3);
    let mut dirty = false;
    if widgets::menu_action(ui, tr("All of these"), tr(bundle.about), vec![], tr(ADDS), bundles::blocked(save, bundle.items)) {
        dirty |= st.did(bundles::add(save, bundle.items), tr!("Added: {what}", what = tr(bundle.name)));
    }
    ui.separator();
    ui.horizontal_top(|ui| {
        for column in 0..columns {
            ui.allocate_ui_with_layout(egui::vec2(COLUMN_W, 0.0), egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                for item in bundle.items.iter().skip(column).step_by(columns) {
                    let (name, one) = (item.0, std::slice::from_ref(item));
                    let label = amount(name, item.1.into());
                    let have = tr!("You have {n}", n = supplies::held(save, name));
                    if widgets::menu_action(ui, &label, &have, vec![], tr("Adds to what you have, up to 99."), bundles::blocked(save, one)) {
                        dirty |= st.did(bundles::add(save, one), tr!("Added: {what}", what = label));
                    }
                }
            });
        }
    });
    dirty
}

/// The Actions menu: what changes the whole inventory, sorting, the bundles, then what the party lacks at its point of the
/// story. Returns true if the save was changed.
fn actions_menu(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    let mut item = |ui: &mut Ui, label: &str, tip: &str| {
        let clicked = ui.button(label).on_hover_text(tip).clicked();
        if clicked {
            st.action_msg = None;
            ui.close_menu();
        }
        clicked
    };
    if item(ui, tr("Get 99 of Every Item"), tr("Replaces the whole inventory")) {
        st.confirm = Some(Confirm::Fill);
    }
    if item(ui, tr("Set owned items to 99"), tr("Fills up what you have, without adding anything new")) {
        dirty |= edit::max_owned_quantities(save).is_ok();
    }
    if item(ui, tr("Clear Inventory"), tr("Empties all 112 slots. Key items stay.")) {
        st.confirm = Some(Confirm::Clear);
    }
    ui.separator();
    ui.menu_button(tr("Sort by"), |ui| {
        let ways = [
            (tr("Type, ascending"), tr("Medicine first, then attack items, support items, distillers, spheres and the rest, each from weak to strong"), false),
            (tr("Type, descending"), tr("The same order backwards"), true),
        ];
        for (label, about, descending) in ways {
            let blocked = edit::is_sorted_by_type(save, descending).then(|| tr("It is in this order already.").to_string());
            if widgets::menu_action(ui, label, about, vec![], tr("Moves the items to other slots in the save. Empty slots go last."), blocked) {
                dirty |= st.did(edit::sort_by_type(save, descending), tr("Sorted the inventory by type").into());
            }
        }
    });
    ui.separator();
    for bundle in &BUNDLES {
        ui.menu_button(tr(bundle.name), |ui| dirty |= bundle_menu(ui, st, save, bundle, 10));
    }
    ui.menu_button(tr("Misc"), |ui| {
        for (i, bundle) in MISC.iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            ui.label(RichText::new(tr(bundle.name)).color(widgets::ACCENT));
            dirty |= bundle_menu(ui, st, save, bundle, 5);
        }
    });
    ui.separator();
    if st.chapters.is_empty() {
        st.chapters = chapter::all();
    }
    if let Some(c) = chapter::closest(&st.chapters, save).map(|i| &st.chapters[i]) {
        let missing = c.missing_items(save);
        let items = missing.items.iter().chain(&missing.no_room).map(|&(name, n)| amount(name, n)).collect();
        let about = tr!("What you lack at chapter {number}, {place}, by the Chapter Skip table", number = c.number, place = c.place());
        if widgets::menu_action(ui, tr("Add suggested missing items"), &about, items, tr(ADDS), missing.items_blocked(save)) {
            let done = tr!("Added what was missing at {place}", place = c.place());
            dirty |= st.did(missing.give(save), done);
        }
    }
    dirty
}

/// The Actions menu of the key items. Returns true if the save was changed.
fn key_items_menu(ui: &mut Ui, save: &mut Save) -> bool {
    let mut dirty = false;
    let about = tr("Everything except the Cloudy Mirror, which becomes the Celestial Mirror.");
    if widgets::menu_action(ui, tr("Get All Key Items"), about, vec![], tr("The Rusty Sword depends on the save's story flags."), None) {
        dirty |= actions::get_all_key_items(save).is_ok();
    }
    let groups = [
        (tr("Get All Al Bhed Primers"), tr("All 26, so the game translates all Al Bhed."), actions::PRIMERS),
        (tr("Get All Crests and Sigils"), tr("All 14, to power up the celestial weapons in the game. You need the Celestial Mirror to use them."), actions::CRESTS_AND_SIGILS),
    ];
    for (label, about, items) in groups {
        let blocked = actions::has_key_items(save, items).unwrap_or(true).then(|| tr("You have all of them already.").to_string());
        if widgets::menu_action(ui, label, about, vec![], tr("Other key items stay as they are."), blocked) {
            dirty |= actions::get_key_items(save, items).is_ok();
        }
    }
    dirty
}

pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;

    // A fixed width that fits the longest key item (Al Bhed Primer XXIV) and the scroll bar.
    egui::SidePanel::right("key_items").resizable(false).exact_width(crate::equipment::LIST_W).show_inside(ui, |ui| {
        ui.add_space(6.0);
        ui.label(RichText::new(tr("Key Items")).color(widgets::ACCENT));
        ui.add(egui::TextEdit::singleline(&mut st.key_filter).hint_text(tr("Filter…")).desired_width(f32::INFINITY));
        widgets::drop_menu(ui, tr("Actions"), |ui| dirty |= key_items_menu(ui, save));
        ui.separator();
        let q = st.key_filter.to_lowercase();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for f in KEY_ITEMS.iter().filter(|f| q.is_empty() || tr(f.label).to_lowercase().contains(&q)) {
                dirty |= widgets::multi_flag(ui, save, f);
            }
        });
    });

    if let Some(what) = st.confirm {
        let (title, text, yes) = match what {
            Confirm::Fill => (tr("Replace the inventory?"), tr("This puts item 1 to 112 (Potion onwards) in slots 1 to 112, 99 of each, replacing what's there."), tr("Replace inventory")),
            Confirm::Clear => (tr("Clear the inventory?"), tr("This removes every item. Key items stay."), tr("Clear Inventory")),
        };
        widgets::dialog(ui.ctx(), title, |ui| {
            ui.label(text);
            ui.horizontal(|ui| {
                if ui.button(yes).clicked() {
                    let r = match what {
                        Confirm::Fill => actions::get_99_of_every_item(save),
                        Confirm::Clear => edit::clear_inventory(save),
                    };
                    dirty |= r.is_ok();
                    st.confirm = None;
                }
                if ui.button(tr("Cancel")).clicked() {
                    st.confirm = None;
                }
            });
        });
    }

    egui::CentralPanel::default().show_inside(ui, |ui| {
        // Filter bar first, the Actions menu on their own row underneath. Both rows wrap, so
        // nothing is cut off at the window's minimum size.
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.search).hint_text(tr("Find item…")).desired_width(200.0));
            ui.checkbox(&mut st.hide_empty, tr("Hide empty slots"));
            let used = (0..INVENTORY_SLOTS).filter(|&i| edit::inventory_slot(save, i).map(|s| !s.is_empty()).unwrap_or(false)).count();
            ui.label(RichText::new(tr!("{used} / {INVENTORY_SLOTS} slots used", used, INVENTORY_SLOTS)).color(MUTED));
        });
        ui.horizontal_wrapped(|ui| {
            widgets::drop_menu(ui, tr("Actions"), |ui| dirty |= actions_menu(ui, st, save));
            match &st.action_msg {
                Some(Ok(done)) => drop(ui.colored_label(widgets::ACCENT, done)),
                Some(Err(why)) => drop(ui.colored_label(widgets::WARN, why)),
                None => {}
            }
        });
        // A save edited elsewhere can hold an item on several lines. They are only pointed out;
        // nothing is combined until the button is pressed.
        let doubles = duplicate_list(save);
        if !doubles.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr!("⚠ On more than one line: {items}", items = doubles.iter().map(Double::text).collect::<Vec<_>>().join("; "))).color(widgets::WARN)).on_hover_text(tr(ONE_LINE));
                if ui.button(tr("Combine duplicates")).on_hover_text(tr(COMBINE_TIP)).clicked() {
                    dirty |= edit::combine_duplicates(save).is_ok();
                }
            });
        }
        ui.add_space(6.0);
        card(ui, tr("Inventory"), |ui| {
            // Each item goes on one line only, so the lists leave out what other lines hold.
            let slots = edit::inventory(save).unwrap_or_default();
            // Worked out once, as every line's list asks for every item.
            let on_a_line = |e: &&tables::Entry| slots.iter().any(|s| !s.is_empty() && e.matches_memory(&[s.index, s.kind]));
            let taken: HashSet<&[u8]> = tables::ITEMS.iter().filter(on_a_line).map(|e| e.code).collect();
            let held = |e: &tables::Entry| taken.contains(e.code);
            let q = st.search.to_lowercase();
            // Two columns go from left to right, then down, like the item menu in the game: odd slots left, even right.
            let (columns, item_w) = columns(ui.available_width());
            egui::ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
                // Each layout has an id of its own, as egui remembers the widths of a grid's columns.
                egui::Grid::new(("inv", columns)).striped(true).spacing([COLUMN_GAP, 4.0]).show(ui, |ui| {
                    for _ in 0..columns {
                        ui.label(RichText::new(tr("Slot")).color(MUTED));
                        ui.label(RichText::new(tr("Item")).color(MUTED));
                        ui.label(RichText::new(tr("Qty")).color(MUTED));
                    }
                    ui.end_row();
                    let mut column = 0;
                    for i in 0..INVENTORY_SLOTS {
                        let Ok(slot) = edit::inventory_slot(save, i) else { continue };
                        if st.hide_empty && slot.is_empty() {
                            continue;
                        }
                        if !q.is_empty() && !slot.name().to_lowercase().contains(&q) {
                            continue;
                        }
                        ui.label(RichText::new(format!("{:>3}", i + 1)).monospace().color(MUTED));
                        let tip = [
                            tr!("code {offset}", offset = offset_tip(ITEM_CODES_OFFSET + 2 * i, 2)),
                            tr!("quantity {offset}", offset = offset_tip(ITEM_QUANTITIES_OFFSET + i, 1)),
                            tr("Items on other lines aren't listed.").to_string(),
                        ]
                        .join("\n");
                        if let Some(e) = item_combo(ui, ("item", i), &[slot.index, slot.kind], widgets::entry_label(tables::ITEMS, &[slot.index, slot.kind]), item_w, &mut st.combo_filter, tip, "", |e| e.matches_memory(&[slot.index, slot.kind]) || !held(e)) {
                            dirty |= edit::set_slot_item(save, i, e).is_ok();
                        }
                        if let Some(v) = number(ui, slot.quantity as u32, MAX_QUANTITY as u32, ITEM_QUANTITIES_OFFSET + i, 1) {
                            dirty |= edit::set_slot_quantity(save, i, v as u8).is_ok();
                        }
                        column = (column + 1) % columns;
                        if column == 0 {
                            ui.end_row();
                        }
                    }
                    if column > 0 {
                        ui.end_row();
                    }

                    // The "Add item" row: picks an item (type 0x20, the real inventory items) that
                    // isn't in the inventory yet and puts it in the first empty slot.
                    let free = (0..INVENTORY_SLOTS).filter(|&i| edit::inventory_slot(save, i).is_ok_and(|s| s.is_empty())).count();
                    ui.label(RichText::new("  +").monospace().color(widgets::ACCENT));
                    ui.add_enabled_ui(free > 0, |ui| {
                        let tip = tr("Fills the first empty slot. Items you already have aren't listed: change the quantity on their own line.").to_string();
                        if let Some(e) = item_combo(ui, "add_item", &[], tr("Add item…").to_owned(), item_w, &mut st.combo_filter, tip, tr("No match. Items you already\nhave aren't listed."), |e| e.code.first() == Some(&0x20) && !held(e)) {
                            match edit::add_item(save, e, st.add_qty) {
                                Ok(i) => {
                                    dirty = true;
                                    st.add_msg = tr!("{item} ×{quantity} in slot {slot}", item = tr(e.name), quantity = st.add_qty, slot = i + 1);
                                }
                                Err(err) => st.add_msg = err,
                            }
                        }
                    })
                    .response
                    .on_disabled_hover_text(tr("All 112 slots are used. Clear a slot first."));
                    let note = RichText::new(if free == 0 { tr("Inventory full") } else { &st.add_msg }).small().color(MUTED);
                    ui.horizontal(|ui| {
                        let mut q = st.add_qty as u32;
                        if ui.add(egui::DragValue::new(&mut q).range(1..=MAX_QUANTITY as u32)).on_hover_text(tr("Quantity to add")).changed() {
                            st.add_qty = q as u8;
                        }
                        if columns == 1 {
                            ui.label(note.clone());
                        }
                    });
                    // Beside the quantity it would push the second column away.
                    if columns == 2 {
                        ui.label("");
                        ui.label(note);
                    }
                    ui.end_row();
                });
            });
        });
    });
    dirty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_columns_fit_in_the_smallest_window() {
        // What the inventory gets in a window of 900 (the least the window allows) and of 1180 pixels (its first size).
        assert_eq!(columns(626.0), (2, 203.0));
        assert_eq!(columns(906.0), (2, 240.0));
        assert_eq!(columns(500.0), (1, 240.0));
    }
}
