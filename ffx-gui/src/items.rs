//! Items tab: the 112 inventory slots listed by position (like the Java editor, whether used or
//! not) and the key-item flags.

use crate::widgets::{self, card, number, offset_tip, MUTED};
use eframe::egui::{self, RichText, Ui};
use ffx_core::edit::{self, INVENTORY_SLOTS, ITEM_CODES_OFFSET, ITEM_QUANTITIES_OFFSET, MAX_QUANTITY};
use ffx_core::misc_flags::KEY_ITEMS;
use ffx_core::save::Save;
use ffx_core::{actions, tables};
use std::collections::HashSet;

/// Why an item belongs on one line, seen in the game with two lines of Power Spheres.
pub const ONE_LINE: &str = "The game keeps one line of up to 99 per item. It shows the wrong count for a second line on the sphere grid, and Sort in the item menu deletes that line.";
pub const COMBINE_TIP: &str = "Combining adds up the quantities. Anything over 99 is lost.";

/// The items on more than one line, such as "Power Sphere: 5 in slot 8, 99 in slot 11".
pub fn duplicate_list(save: &Save) -> Vec<String> {
    let slot = |i: usize| edit::inventory_slot(save, i).ok();
    let line = |g: &Vec<usize>| {
        let lines: Vec<String> = g.iter().filter_map(|&i| Some(format!("{} in slot {}", slot(i)?.quantity, i + 1))).collect();
        format!("{}: {}", slot(g[0]).map(|s| s.name()).unwrap_or_default(), lines.join(", "))
    };
    edit::duplicate_slots(save).unwrap_or_default().iter().map(line).collect()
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
        ui.label(RichText::new("Key Items").strong().size(15.0).color(widgets::ACCENT));
        ui.add(egui::TextEdit::singleline(&mut st.key_filter).hint_text("Filter…").desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            if ui.button("Get All Key Items").on_hover_text("Everything except the Cloudy Mirror, which becomes the Celestial Mirror. The Rusty Sword depends on the save's story flags.").clicked() {
                dirty |= actions::get_all_key_items(save).is_ok();
            }
        });
        ui.separator();
        let q = st.key_filter.to_lowercase();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for f in KEY_ITEMS.iter().filter(|f| q.is_empty() || f.label.to_lowercase().contains(&q)) {
                if widgets::multi_flag(ui, save, f) {
                    // The Java Item dialog's Apply recounts the Al Bhed Primers into byte 3212.
                    dirty |= actions::sync_primer_count(save).is_ok();
                }
            }
        });
    });

    if st.confirm_fill {
        widgets::dialog(ui.ctx(), "Replace the inventory?", |ui| {
            ui.label("This puts item 1 to 112 (Potion onwards) in slots 1 to 112, 99 of each, replacing what's there.");
            ui.horizontal(|ui| {
                if ui.button("Replace inventory").clicked() {
                    dirty |= actions::get_99_of_every_item(save).is_ok();
                    st.confirm_fill = false;
                }
                if ui.button("Cancel").clicked() {
                    st.confirm_fill = false;
                }
            });
        });
    }

    egui::CentralPanel::default().show_inside(ui, |ui| {
        // Filter bar first, the inventory buttons on their own row underneath. Both rows wrap, so
        // nothing is cut off at the window's minimum size.
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.search).hint_text("Find item…").desired_width(200.0));
            ui.checkbox(&mut st.hide_empty, "Hide empty slots");
            let used = (0..INVENTORY_SLOTS).filter(|&i| edit::inventory_slot(save, i).map(|s| !s.is_empty()).unwrap_or(false)).count();
            ui.label(RichText::new(format!("{used} / {INVENTORY_SLOTS} slots used")).color(MUTED));
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Set owned items to 99").clicked() {
                dirty |= edit::max_owned_quantities(save).is_ok();
            }
            if ui.button("Get 99 of Every Item").on_hover_text("Replaces the whole inventory").clicked() {
                st.confirm_fill = true;
            }
        });
        // A save edited elsewhere can hold an item on several lines. They are only pointed out;
        // nothing is combined until the button is pressed.
        let doubles = duplicate_list(save);
        if !doubles.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("⚠ On more than one line: {}", doubles.join("; "))).color(widgets::WARN)).on_hover_text(ONE_LINE);
                if ui.button("Combine duplicates").on_hover_text(COMBINE_TIP).clicked() {
                    dirty |= edit::combine_duplicates(save).is_ok();
                }
            });
        }
        ui.add_space(6.0);
        card(ui, "Inventory", |ui| {
            // Each item goes on one line only, so the lists leave out what other lines hold.
            let slots = edit::inventory(save).unwrap_or_default();
            // Worked out once, as every line's list asks for every item.
            let on_a_line = |e: &&tables::Entry| slots.iter().any(|s| !s.is_empty() && e.matches_memory(&[s.index, s.kind]));
            let taken: HashSet<&[u8]> = tables::ITEMS.iter().filter(on_a_line).map(|e| e.code).collect();
            let held = |e: &tables::Entry| taken.contains(e.code);
            let q = st.search.to_lowercase();
            egui::ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
                egui::Grid::new("inv").num_columns(3).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                    ui.label(RichText::new("Slot").color(MUTED));
                    ui.label(RichText::new("Item").color(MUTED));
                    ui.label(RichText::new("Qty").color(MUTED));
                    ui.end_row();
                    for i in 0..INVENTORY_SLOTS {
                        let Ok(slot) = edit::inventory_slot(save, i) else { continue };
                        if st.hide_empty && slot.is_empty() {
                            continue;
                        }
                        if !q.is_empty() && !slot.name().to_lowercase().contains(&q) {
                            continue;
                        }
                        ui.label(RichText::new(format!("{:>3}", i + 1)).monospace().color(MUTED));
                        let tip = format!(
                            "code {}\nquantity {}\nItems on other lines aren't listed.",
                            offset_tip(ITEM_CODES_OFFSET + 2 * i, 2),
                            offset_tip(ITEM_QUANTITIES_OFFSET + i, 1)
                        );
                        if let Some(e) = widgets::table_combo_where(ui, ("item", i), tables::ITEMS, &[slot.index, slot.kind], 240.0, &mut st.combo_filter, tip, |e| e.matches_memory(&[slot.index, slot.kind]) || !held(e)) {
                            dirty |= edit::set_slot_item(save, i, e).is_ok();
                        }
                        if let Some(v) = number(ui, slot.quantity as u32, MAX_QUANTITY as u32, ITEM_QUANTITIES_OFFSET + i, 1) {
                            dirty |= edit::set_slot_quantity(save, i, v as u8).is_ok();
                        }
                        ui.end_row();
                    }

                    // The "Add item" row: picks an item (type 0x20, the real inventory items) that
                    // isn't in the inventory yet and puts it in the first empty slot.
                    let free = (0..INVENTORY_SLOTS).filter(|&i| edit::inventory_slot(save, i).map_or(false, |s| s.is_empty())).count();
                    ui.label(RichText::new("  +").monospace().color(widgets::ACCENT));
                    ui.add_enabled_ui(free > 0, |ui| {
                        let tip = "Fills the first empty slot. Items you already have aren't listed: change the quantity on their own line.".to_string();
                        if let Some(e) = widgets::table_picker(ui, "add_item", tables::ITEMS, "Add item…", 240.0, &mut st.combo_filter, tip, "No match. Items you already\nhave aren't listed.", |e| e.code.first() == Some(&0x20) && !held(e)) {
                            match edit::add_item(save, e, st.add_qty) {
                                Ok(i) => {
                                    dirty = true;
                                    st.add_msg = format!("{} \u{00d7}{} in slot {}", e.name, st.add_qty, i + 1);
                                }
                                Err(err) => st.add_msg = err,
                            }
                        }
                    })
                    .response
                    .on_disabled_hover_text("All 112 slots are used. Clear a slot first.");
                    ui.horizontal(|ui| {
                        let mut q = st.add_qty as u32;
                        if ui.add(egui::DragValue::new(&mut q).range(1..=MAX_QUANTITY as u32)).on_hover_text("Quantity to add").changed() {
                            st.add_qty = q as u8;
                        }
                        if free == 0 {
                            ui.label(RichText::new("Inventory full").small().color(MUTED));
                        } else if !st.add_msg.is_empty() {
                            ui.label(RichText::new(&st.add_msg).small().color(MUTED));
                        }
                    });
                    ui.end_row();
                });
            });
        });
    });
    dirty
}
