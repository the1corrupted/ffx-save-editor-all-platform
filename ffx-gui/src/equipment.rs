//! Equipment tab: the Java equipment list (200 fixed records) and a record editor.

use crate::widgets::{self, card, number, offset_tip, ACCENT, MUTED};
use eframe::egui::{self, RichText, Ui};
use ffx_core::ability_types;
use ffx_core::equipment::{self as eq, Record};
use ffx_core::save::Save;
use ffx_core::tables::{self, Entry};

pub struct State {
    list: Vec<eq::ListEntry>,
    selected: usize,
    search: String,
    only_occupied: bool,
    clipboard: Option<(String, Record)>,
    combo_filter: String,
    all_abilities: bool,
}

impl Default for State {
    fn default() -> Self {
        State { list: eq::list(), selected: 0, search: String::new(), only_occupied: false, clipboard: None, combo_filter: String::new(), all_abilities: false }
    }
}

static WEAPON_ARMOR: &[Entry] = &[Entry::new("Weapon", &[0]), Entry::new("Armor", &[1])];
/// Java `objectArray`: the 18 characters, without "Nobody".
fn owners() -> &'static [Entry] {
    &tables::PARTY_MEMBERS[..18]
}

pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save, status: &mut String) -> bool {
    let mut dirty = false;

    egui::SidePanel::left("equip_list").resizable(true).default_width(270.0).show_inside(ui, |ui| {
        ui.add_space(6.0);
        ui.add(egui::TextEdit::singleline(&mut st.search).hint_text("Search equipment…").desired_width(f32::INFINITY));
        ui.checkbox(&mut st.only_occupied, "Only occupied slots");
        ui.separator();
        let q = st.search.to_lowercase();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for (i, e) in st.list.iter().enumerate() {
                let Ok(r) = Record::read(save, e.record) else { continue };
                if st.only_occupied && !r.occupied() {
                    continue;
                }
                let name = if e.fixed { String::new() } else { r.name() };
                if !q.is_empty() && !e.label.to_lowercase().contains(&q) && !name.to_lowercase().contains(&q) {
                    continue;
                }
                let text = if e.fixed { e.label.clone() } else { format!("{}: {}", e.label, name) };
                let mut rt = RichText::new(text);
                if !r.occupied() {
                    rt = rt.color(MUTED);
                }
                if r.equipped_on() != 0xFF {
                    rt = rt.strong();
                }
                if ui.selectable_label(st.selected == i, rt).on_hover_text(offset_tip(eq::record_offset(e.record), eq::RECORD_LEN)).clicked() {
                    st.selected = i;
                }
            }
        });
    });

    egui::CentralPanel::default().show_inside(ui, |ui| {
        let entry = st.list[st.selected].clone();
        let rec = entry.record;
        let Ok(r) = Record::read(save, rec) else { return };
        let base = eq::record_offset(rec);
        egui::ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(RichText::new(r.name()).strong());
                ui.label(RichText::new(format!("{} · record {rec} · offset {base}", entry.label)).color(MUTED));
            });
            ui.horizontal(|ui| {
                if ui.button("Copy").on_hover_text("Copy all 22 bytes of this record").clicked() {
                    st.clipboard = Some((r.name(), r));
                    *status = format!("Copied {}", r.name());
                }
                let paste_label = match &st.clipboard {
                    Some((n, _)) => format!("Paste \"{n}\""),
                    None => "Paste".into(),
                };
                if ui.add_enabled(st.clipboard.is_some(), egui::Button::new(paste_label))
                    .on_hover_text("Java Paste: keeps this slot's byte +3, +7 and wearer; if it's in use also keeps its type, and its owner when +3 is set")
                    .clicked()
                {
                    if let Some((_, c)) = &st.clipboard {
                        dirty |= eq::paste(save, rec, c).is_ok();
                    }
                }
            });
            ui.add_space(8.0);

            // Cards reflow with the width: Record and Combat share one column (same width) and
            // Auto-Abilities sits beside them, or everything stacks when there is no room.
            let left_w = 330.0;
            let right_w = 280.0;
            let side_by_side = ui.available_width() >= left_w + right_w + 2.0 * 26.0 + 12.0 + 12.0;
            if side_by_side {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        dirty |= record_card(ui, st, save, rec, &r, base, left_w);
                        ui.add_space(8.0);
                        dirty |= combat_card(ui, st, save, rec, &r, base, left_w);
                    });
                    ui.add_space(4.0);
                    dirty |= auto_card(ui, st, save, rec, &r, base, right_w);
                });
            } else {
                let w = (ui.available_width() - 40.0).clamp(240.0, left_w);
                dirty |= record_card(ui, st, save, rec, &r, base, w);
                ui.add_space(8.0);
                dirty |= combat_card(ui, st, save, rec, &r, base, w);
                ui.add_space(8.0);
                dirty |= auto_card(ui, st, save, rec, &r, base, w);
            }
            ui.add_space(8.0);
            ui.collapsing("Raw bytes", |ui| {
                let hex: Vec<String> = r.raw.iter().map(|b| format!("{b:02X}")).collect();
                ui.monospace(hex.join(" "));
                ui.label(RichText::new("Bytes +3 and +7 are not edited by the Java editor and are left as they are.").small().color(ACCENT));
            });
        });
    });
    dirty
}

fn record_card(ui: &mut Ui, st: &mut State, save: &mut Save, rec: usize, r: &Record, base: usize, min_w: f32) -> bool {
    let mut dirty = false;
    card(ui, "Record", |ui| {
        ui.set_min_width(min_w);
        egui::Grid::new("equip").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Slot Occupied");
            let mut occ = r.occupied();
            let can = eq::can_toggle_occupied(&r);
            let tip = if can {
                format!("{} bit 0", offset_tip(base + eq::OCCUPIED, 1))
            } else {
                "Locked, as in the Java editor: only changeable when the item isn't equipped and byte +3 is 0".to_string()
            };
            if ui.add_enabled(can, egui::Checkbox::without_text(&mut occ)).on_hover_text(tip).on_disabled_hover_text(
                "Locked, as in the Java editor: only changeable when the item isn't equipped and byte +3 is 0",
            ).changed() {
                dirty |= eq::set_occupied(save, rec, occ).is_ok();
            }
            ui.end_row();

            ui.label("Equip Character");
            if let Some(e) = widgets::table_combo(ui, "owner", owners(), &[r.owner()], 160.0, &mut st.combo_filter, offset_tip(base + eq::OWNER, 1)) {
                dirty |= eq::set_owner(save, rec, e.id()).is_ok();
            }
            ui.end_row();

            ui.label("Type");
            if let Some(e) = widgets::table_combo(ui, "kind", WEAPON_ARMOR, &[r.raw[eq::KIND]], 160.0, &mut st.combo_filter, offset_tip(base + eq::KIND, 1)) {
                dirty |= eq::set_armor(save, rec, e.id() == 1).is_ok();
            }
            ui.end_row();

            ui.label("Name");
            match r.name_table() {
                Some(t) => {
                    if let Some(e) = widgets::table_combo(ui, ("name", r.owner()), t, &r.name_code(), 220.0, &mut st.combo_filter, offset_tip(base + eq::NAME, 2)) {
                        dirty |= eq::set_name(save, rec, e).is_ok();
                    }
                }
                None => {
                    ui.label(RichText::new(r.name()).color(MUTED))
                        .on_hover_text("Gear for aeons, Seymour and the Magus Sisters is named after its owner");
                }
            }
            ui.end_row();

            ui.label("Appearance");
            if let Some(e) = widgets::table_combo(ui, "look", tables::EQUIPMENT_APPEARANCE, &r.appearance_code(), 220.0, &mut st.combo_filter, offset_tip(base + eq::APPEARANCE, 2)) {
                dirty |= eq::set_appearance(save, rec, e).is_ok();
            }
            ui.end_row();

            ui.label("Equipped On");
            if let Some(e) = widgets::table_combo(ui, "on", tables::PARTY_MEMBERS, &[r.equipped_on()], 160.0, &mut st.combo_filter, offset_tip(base + eq::EQUIPPED_ON, 1)) {
                dirty |= eq::set_equipped_on(save, rec, e.id()).is_ok();
            }
            ui.end_row();
        });
    });
    dirty
}

fn combat_card(ui: &mut Ui, st: &mut State, save: &mut Save, rec: usize, r: &Record, base: usize, min_w: f32) -> bool {
    let mut dirty = false;
    card(ui, "Combat", |ui| {
        ui.set_min_width(min_w);
        egui::Grid::new("combat").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label("Damage Formula");
            if let Some(e) = widgets::table_combo(ui, "dmg", tables::DAMAGE_FORMULAS, &[r.raw[eq::DAMAGE_FORMULA]], 180.0, &mut st.combo_filter, offset_tip(base + eq::DAMAGE_FORMULA, 1)) {
                dirty |= eq::set_damage_formula(save, rec, e.id()).is_ok();
            }
            ui.end_row();
            ui.label("Attack Power");
            if let Some(v) = number(ui, r.raw[eq::ATTACK_POWER] as u32, 255, base + eq::ATTACK_POWER, 1) {
                dirty |= eq::set_attack_power(save, rec, v as u8).is_ok();
            }
            ui.end_row();
            ui.label("Critical Hit +%");
            if let Some(v) = number(ui, r.raw[eq::CRITICAL] as u32, 255, base + eq::CRITICAL, 1) {
                dirty |= eq::set_critical(save, rec, v as u8).is_ok();
            }
            ui.end_row();
        });
    });
    dirty
}

fn auto_card(ui: &mut Ui, st: &mut State, save: &mut Save, rec: usize, r: &Record, base: usize, min_w: f32) -> bool {
    let mut dirty = false;
    card(ui, "Auto-Abilities", |ui| {
        ui.set_min_width(min_w);
        egui::Grid::new("aa").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            // Capacity is its own byte (Java line 1229, offset 17639): the number of slots the
            // game gives the item, filled or empty. It can't be worked out from the abilities.
            let (cap, filled) = (r.capacity() as usize, r.filled_abilities());
            ui.label("Capacity");
            ui.horizontal(|ui| {
                if let Some(e) = widgets::table_combo(ui, "cap", tables::AUTO_ABILITY_SLOTS, &[r.raw[eq::CAPACITY]], 80.0, &mut st.combo_filter, offset_tip(base + eq::CAPACITY, 1)) {
                    dirty |= eq::set_capacity(save, rec, e.id()).is_ok();
                }
                ui.label(RichText::new(format!("{} used, {} empty", filled, cap.saturating_sub(filled))).color(MUTED))
                    .on_hover_text("Empty slots are the ones the game lets you fill later with Customize.");
                if filled > cap {
                    widgets::caution(ui, "This item has more abilities than slots. Editing Capacity or an ability brings Capacity up to the number of abilities.");
                }
            });
            ui.end_row();
            for i in 0..eq::AUTO_ABILITY_SLOTS {
                let label = format!("Ability {}", i + 1);
                if i < cap {
                    ui.label(label);
                } else {
                    ui.label(RichText::new(label).color(egui::Color32::from_gray(85))).on_hover_text("Past this item's capacity");
                }
                let off = base + eq::AUTO_ABILITY + 2 * i;
                ui.horizontal(|ui| {
                    // Lists only abilities for this item's type unless "Show all" is ticked;
                    // Seymour's, the aeons' and the Magus Sisters' gear always lists all.
                    let armor = r.is_armor();
                    let filter = !st.all_abilities && r.owner() < 7;
                    let keep = |e: &Entry| !filter || ability_types::fits(ability_types::kind_of_entry(e), armor);
                    if let Some(e) = widgets::table_combo_where(ui, ("aa", i), tables::AUTO_ABILITIES, &r.auto_ability_code(i), 200.0, &mut st.combo_filter, offset_tip(off, 2), keep) {
                        dirty |= eq::set_auto_ability(save, rec, i, e).is_ok();
                    }
                    if r.ability_mismatch(i) {
                        widgets::caution(ui, if armor { "This is a weapon ability on armor." } else { "This is an armor ability on a weapon." });
                    } else if tables::find_memory(tables::AUTO_ABILITIES, &r.auto_ability_code(i)).is_none() {
                        widgets::caution(ui, "The code isn't in the ability list.");
                    }
                });
                ui.end_row();
            }
        });
        ui.checkbox(&mut st.all_abilities, "Show all abilities")
            .on_hover_text("List weapon and armor abilities on every item, not just the ones for this item's type.");
    });
    dirty
}
