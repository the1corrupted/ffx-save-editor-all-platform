//! Items tab: the 112 inventory slots listed by position (like the Java editor, whether used or
//! not) and the key-item flags.

use crate::widgets::{self, card, number, offset_tip, MUTED};
use eframe::egui::{self, RichText, Ui};
use ffx_core::edit::{self, INVENTORY_SLOTS, ITEM_CODES_OFFSET, ITEM_QUANTITIES_OFFSET, MAX_QUANTITY};
use ffx_core::misc_flags::KEY_ITEMS;
use ffx_core::save::Save;
use ffx_core::{actions, tables};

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

pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;

    // A fixed width that fits the longest key item (Al Bhed Primer XXIV) and the scroll bar.
    egui::SidePanel::right("key_items").resizable(false).exact_width(crate::equipment::LIST_W).show_inside(ui, |ui| {
        ui.add_space(6.0);
        ui.label(RichText::new("Key Items").strong().size(15.0).color(widgets::ACCENT));
        ui.add(egui::TextEdit::singleline(&mut st.key_filter).hint_text("Filter…").desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            if ui.button("Get All Key Items").on_hover_text("Java \"Get All Key Items\": everything except the Cloudy Mirror (it becomes the Celestial Mirror) and the \"-\" entry; the Rusty Sword only if bit 694.3 is clear").clicked() {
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
        egui::Window::new("Replace the inventory?").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ui.ctx(), |ui| {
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
            if ui.button("Set owned items to 99").on_hover_text("Only raises the quantity of slots that already hold something").clicked() {
                dirty |= edit::max_owned_quantities(save).is_ok();
            }
            if ui.button("Get 99 of Every Item").on_hover_text("Java \"Get 99 of Every Item\": replaces the whole inventory with items 1-112 in order, 99 each").clicked() {
                st.confirm_fill = true;
            }
        });
        ui.add_space(6.0);
        card(ui, "Inventory", |ui| {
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
                            "code {}\nquantity {}",
                            offset_tip(ITEM_CODES_OFFSET + 2 * i, 2),
                            offset_tip(ITEM_QUANTITIES_OFFSET + i, 1)
                        );
                        if let Some(e) = widgets::table_combo(ui, ("item", i), tables::ITEMS, &[slot.index, slot.kind], 240.0, &mut st.combo_filter, tip) {
                            dirty |= edit::set_slot_item(save, i, e).is_ok();
                        }
                        if let Some(v) = number(ui, slot.quantity as u32, MAX_QUANTITY as u32, ITEM_QUANTITIES_OFFSET + i, 1) {
                            dirty |= edit::set_slot_quantity(save, i, v as u8).is_ok();
                        }
                        ui.end_row();
                    }

                    // The "Add item" row: picks an item (type 0x20, the real inventory items) and
                    // adds it like a pickup: onto its own stack if it's there, else into the
                    // first empty slot.
                    let free = (0..INVENTORY_SLOTS).filter(|&i| edit::inventory_slot(save, i).map_or(false, |s| s.is_empty())).count();
                    ui.label(RichText::new("  +").monospace().color(widgets::ACCENT));
                    ui.add_enabled_ui(free > 0, |ui| {
                        let tip = "Adds to the item's stack if you already have it, otherwise fills the first empty slot.".to_string();
                        if let Some(e) = widgets::table_picker(ui, "add_item", tables::ITEMS, "Add item…", 240.0, &mut st.combo_filter, tip, |e| e.code.first() == Some(&0x20)) {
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
