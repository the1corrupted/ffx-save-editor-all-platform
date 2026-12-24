//! Items tab: the 112 inventory slots listed by position (like the Java editor, whether used or
//! not) and the key-item flags. Only the lists to pick an item from are sorted by type.

use crate::widgets::{self, card, number, offset_tip, MUTED};
use eframe::egui::{self, RichText, Ui};
use ffx_core::edit::{self, INVENTORY_SLOTS, ITEM_CODES_OFFSET, ITEM_QUANTITIES_OFFSET, MAX_QUANTITY};
use ffx_core::item_groups::{self, ITEM_GROUPS};
use ffx_core::misc_flags::KEY_ITEMS;
use ffx_core::save::Save;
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
    confirm_fill: bool,
    /// Quantity for the "Add item" row.
    add_qty: u8,
    add_msg: String,
}

impl Default for State {
    fn default() -> Self {
        State {
            hide_empty: true,
            search: String::new(),
            key_filter: String::new(),
            combo_filter: String::new(),
            confirm_fill: false,
            add_qty: 1,
            add_msg: String::new(),
        }
    }
}

impl State {
    /// List only the lines of this item.
    pub fn find(&mut self, name: String) {
        self.search = name;
    }

    /// Undo or redo changed the save: the last edit's message no longer applies.
    pub fn clear_message(&mut self) {
        self.add_msg.clear();
    }
}

pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;

    // A fixed width that fits the longest key item (Al Bhed Primer XXIV) and the scroll bar.
    egui::SidePanel::right("key_items").resizable(false).exact_width(crate::equipment::LIST_W).show_inside(ui, |ui| {
        ui.add_space(6.0);
        ui.label(RichText::new(tr("Key Items")).color(widgets::ACCENT));
        ui.add(egui::TextEdit::singleline(&mut st.key_filter).hint_text(tr("Filter…")).desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            if ui.button(tr("Get All Key Items")).on_hover_text(tr("Everything except the Cloudy Mirror, which becomes the Celestial Mirror. The Rusty Sword depends on the save's story flags.")).clicked() {
                dirty |= actions::get_all_key_items(save).is_ok();
            }
        });
        ui.separator();
        let q = st.key_filter.to_lowercase();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for f in KEY_ITEMS.iter().filter(|f| q.is_empty() || tr(f.label).to_lowercase().contains(&q)) {
                dirty |= widgets::multi_flag(ui, save, f);
            }
        });
    });

    if st.confirm_fill {
        widgets::dialog(ui.ctx(), tr("Replace the inventory?"), |ui| {
            ui.label(tr("This puts item 1 to 112 (Potion onwards) in slots 1 to 112, 99 of each, replacing what's there."));
            ui.horizontal(|ui| {
                if ui.button(tr("Replace inventory")).clicked() {
                    dirty |= actions::get_99_of_every_item(save).is_ok();
                    st.confirm_fill = false;
                }
                if ui.button(tr("Cancel")).clicked() {
                    st.confirm_fill = false;
                }
            });
        });
    }

    egui::CentralPanel::default().show_inside(ui, |ui| {
        // Filter bar first, the inventory buttons on their own row underneath. Both rows wrap, so
        // nothing is cut off at the window's minimum size.
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.search).hint_text(tr("Find item…")).desired_width(200.0));
            ui.checkbox(&mut st.hide_empty, tr("Hide empty slots"));
            let used = (0..INVENTORY_SLOTS).filter(|&i| edit::inventory_slot(save, i).map(|s| !s.is_empty()).unwrap_or(false)).count();
            ui.label(RichText::new(tr!("{used} / {INVENTORY_SLOTS} slots used", used, INVENTORY_SLOTS)).color(MUTED));
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Set owned items to 99")).clicked() {
                dirty |= edit::max_owned_quantities(save).is_ok();
            }
            if ui.button(tr("Get 99 of Every Item")).on_hover_text(tr("Replaces the whole inventory")).clicked() {
                st.confirm_fill = true;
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
