//! Small reusable widgets. Every editable widget shows the save offset it writes on hover,
//! so it is always clear which bytes a control touches.

use eframe::egui::{self, Color32, RichText, Ui};
use ffx_core::bits::{FlagState, MultiFlag};
use ffx_core::save::Save;
use ffx_core::tables::{self, Entry};

pub const ACCENT: Color32 = Color32::from_rgb(86, 156, 214);
pub const OK: Color32 = Color32::from_rgb(106, 190, 120);
pub const WARN: Color32 = Color32::from_rgb(230, 180, 80);
pub const MUTED: Color32 = Color32::from_rgb(130, 136, 148);

pub fn offset_tip(off: usize, len: usize) -> String {
    if len == 1 {
        format!("offset {off} (0x{off:04X}), 1 byte")
    } else {
        format!("offset {off} (0x{off:04X}), {len} bytes")
    }
}

/// A titled card.
pub fn card<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::group(ui.style())
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).strong().size(15.0).color(ACCENT));
                ui.add_space(4.0);
                add(ui)
            })
            .inner
        })
        .inner
}

/// A card that fills the width it is given (used in the reflowing card layouts).
pub fn card_fill<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let w = ui.available_width();
    egui::Frame::group(ui.style())
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(8.0)
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            // Frame margin (12 each side) plus its 1 px stroke.
            ui.set_width((w - 26.0).max(50.0));
            ui.vertical(|ui| {
                ui.label(RichText::new(title).strong().size(15.0).color(ACCENT));
                ui.add_space(4.0);
                add(ui)
            })
            .inner
        })
        .inner
}

/// Integer drag field. Returns the new value when the user changed it.
/// A stored value above the editor's limit is shown as it is (never clamped just by being drawn);
/// the limit applies only to values the user types or drags.
pub fn number(ui: &mut Ui, value: u32, max: u32, off: usize, len: usize) -> Option<u32> {
    let mut v = value;
    let over = value > max;
    let mut tip = format!("{}\nmax {max}", offset_tip(off, len));
    if over {
        tip.push_str("\nThe stored value is above the editor's limit. It is left as it is unless you change it.");
    }
    let dv = egui::DragValue::new(&mut v).range(0..=max.max(value)).speed(1.0);
    let r = if over {
        ui.scope(|ui| {
            ui.visuals_mut().override_text_color = Some(WARN);
            ui.add(dv)
        })
        .inner
    } else {
        ui.add(dv)
    };
    let r = r.on_hover_text(tip);
    (r.changed() && v != value).then(|| v.min(max))
}

/// An entry's name in a list. When another entry of the same table has the same name (the
/// equipment tables repeat Longsword, Buckler and the like), its code is added in hex, high byte
/// first, so the two can be told apart: "Buckler (0x5050)".
pub fn entry_name(table: &[Entry], e: &Entry) -> String {
    if table.iter().filter(|o| o.name == e.name).nth(1).is_none() {
        return e.name.to_string();
    }
    let hex: String = e.code.iter().map(|b| format!("{b:02X}")).collect();
    format!("{} (0x{hex})", e.name)
}

/// Label for a code that may not be in the table.
pub fn entry_label(table: &'static [Entry], mem: &[u8]) -> String {
    let found = if mem.len() == 1 { tables::find_id(table, mem[0]) } else { tables::find_memory(table, mem) };
    match found {
        Some(e) => entry_name(table, e),
        None => format!("Unknown ({})", mem.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")),
    }
}

/// Combo box over a table, with a search box when the table is long.
/// `mem` is the code as stored in the save (low byte first). Returns the picked entry.
pub fn table_combo(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    table: &'static [Entry],
    mem: &[u8],
    width: f32,
    filter: &mut String,
    tip: String,
) -> Option<&'static Entry> {
    table_combo_where(ui, id, table, mem, width, filter, tip, |_| true)
}

/// `table_combo` listing only the entries `keep` accepts. The closed box still names the stored
/// value from the whole table, so a value outside the filter is shown as it is.
#[allow(clippy::too_many_arguments)]
pub fn table_combo_where(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    table: &'static [Entry],
    mem: &[u8],
    width: f32,
    filter: &mut String,
    tip: String,
    keep: impl Fn(&Entry) -> bool,
) -> Option<&'static Entry> {
    combo_core(ui, id, table, mem, entry_label(table, mem), width, filter, tip, "", keep)
}

/// One section of a `grouped_combo` list.
pub struct Group<'a> {
    pub title: &'a str,
    /// Mark every entry of the group with a warning triangle, explained by this text on hover.
    pub warn: Option<&'a str>,
}

/// `table_combo` with the entries sorted into titled sections: `group` gives each entry's
/// section (an index into `groups`), and entries keep their table order within a section.
#[allow(clippy::too_many_arguments)]
pub fn grouped_combo(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    table: &'static [Entry],
    mem: &[u8],
    width: f32,
    filter: &mut String,
    tip: String,
    groups: &[Group],
    group: impl Fn(&Entry) -> usize,
) -> Option<&'static Entry> {
    let mut picked = None;
    let id = ui.make_persistent_id(id);
    let r = egui::ComboBox::from_id_salt(id)
        .width(width)
        .height(360.0)
        .selected_text(entry_label(table, mem))
        .show_ui(ui, |ui| {
            let te = ui.add(egui::TextEdit::singleline(filter).hint_text("Search…").desired_width(width));
            let key = id.with("search_focused");
            if !ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
                te.request_focus();
                ui.data_mut(|d| d.insert_temp(key, true));
            }
            ui.separator();
            let row_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
            ui.set_min_height(((table.len() + groups.len()) as f32 * row_h).min(360.0));
            let q = filter.to_lowercase();
            for (gi, g) in groups.iter().enumerate() {
                let rows: Vec<&'static Entry> = table
                    .iter()
                    .filter(|e| group(e) == gi)
                    .filter(|e| q.is_empty() || entry_name(table, e).to_lowercase().contains(&q))
                    .collect();
                if rows.is_empty() {
                    continue;
                }
                let head = RichText::new(g.title).small().strong();
                ui.label(if g.warn.is_some() { head.color(WARN) } else { head.color(MUTED) });
                for e in rows {
                    let label = entry_name(table, e);
                    let text = if g.warn.is_some() { RichText::new(format!("⚠ {label}")).color(WARN) } else { RichText::new(label) };
                    let mut resp = ui.selectable_label(e.matches_memory(mem), text);
                    if let Some(w) = g.warn {
                        resp = resp.on_hover_text(w);
                    }
                    if resp.clicked() {
                        picked = Some(e);
                    }
                }
            }
        });
    if r.inner.is_none() {
        let key = id.with("search_focused");
        if ui.data_mut(|d| d.remove_temp::<bool>(key)).is_some() {
            filter.clear();
        }
    }
    r.response.on_hover_text(tip);
    if picked.is_some() {
        filter.clear();
    }
    picked
}

/// A combo that shows `placeholder` instead of a current value, for picking something to add.
/// `none` is shown in the list when nothing matches the search.
#[allow(clippy::too_many_arguments)]
pub fn table_picker(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    table: &'static [Entry],
    placeholder: &str,
    width: f32,
    filter: &mut String,
    tip: String,
    none: &str,
    keep: impl Fn(&Entry) -> bool,
) -> Option<&'static Entry> {
    combo_core(ui, id, table, &[], placeholder.to_owned(), width, filter, tip, none, keep)
}

#[allow(clippy::too_many_arguments)]
fn combo_core(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    table: &'static [Entry],
    mem: &[u8],
    current: String,
    width: f32,
    filter: &mut String,
    tip: String,
    none: &str,
    keep: impl Fn(&Entry) -> bool,
) -> Option<&'static Entry> {
    let mut picked = None;
    let id = ui.make_persistent_id(id);
    let r = egui::ComboBox::from_id_salt(id)
        .width(width)
        .height(360.0)
        .selected_text(current)
        .show_ui(ui, |ui| {
            if table.len() > 12 {
                let te = ui.add(egui::TextEdit::singleline(filter).hint_text("Search…").desired_width(width));
                // Focus the search box once each time the list opens, so typing filters right away.
                let key = id.with("search_focused");
                if !ui.data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
                    te.request_focus();
                    ui.data_mut(|d| d.insert_temp(key, true));
                }
                ui.separator();
            }
            // Keep the list at its unfiltered height. egui remembers a popup's size, so without
            // this, typing a search and clearing it left the list cut down to the few rows the
            // search had matched.
            let rows = table.iter().filter(|e| keep(e)).count() as f32;
            let row_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
            ui.set_min_height((rows * row_h).min(360.0));
            let q = filter.to_lowercase();
            let mut any = false;
            for e in table.iter().filter(|e| keep(e)) {
                let label = entry_name(table, e);
                if !q.is_empty() && !label.to_lowercase().contains(&q) {
                    continue;
                }
                any = true;
                let selected = e.matches_memory(mem);
                if ui.selectable_label(selected, label).clicked() {
                    picked = Some(e);
                }
            }
            if !any && !none.is_empty() {
                ui.label(RichText::new(none).color(MUTED));
            }
        });
    if r.inner.is_none() {
        let key = id.with("search_focused");
        // The search box is shared by the combos on a tab: when this list closes, drop its
        // search so the next list (or this one, reopened) starts unfiltered.
        if ui.data_mut(|d| d.remove_temp::<bool>(key)).is_some() {
            filter.clear();
        }
    }
    r.response.on_hover_text(tip);
    if picked.is_some() {
        filter.clear();
    }
    picked
}

/// Small yellow warning triangle for a value the save holds that isn't what the game expects.
/// The value itself is left as it is.
pub fn caution(ui: &mut Ui, why: &str) {
    ui.label(RichText::new("⚠").color(WARN)).on_hover_text(format!("This is not an expected value. {why}"));
}

/// Checkbox for a single bit. Returns the new state when toggled.
pub fn bit_checkbox(ui: &mut Ui, label: &str, on: bool, off: usize, bit: usize) -> Option<bool> {
    let mut v = on;
    let byte = off + bit / 8;
    let r = ui.checkbox(&mut v, label).on_hover_text(format!("{} bit {}", offset_tip(byte, 1), bit % 8));
    (r.changed()).then_some(v)
}

/// Checkbox for a Java multi-bit flag; shows a mixed state and a marker for Java special handlers.
/// Returns true if the save was changed.
pub fn multi_flag(ui: &mut Ui, save: &mut Save, f: &MultiFlag) -> bool {
    let Ok(state) = f.state(save) else { return false };
    let mut on = state == FlagState::On;
    let mut tip: Vec<String> = f
        .bits
        .iter()
        .map(|b| format!("{} bit {}{}", offset_tip(b.offset, 1), b.bit, if b.set_when_on { "" } else { " (ticked when 0)" }))
        .collect();
    if state == FlagState::Mixed {
        tip.push("Mixed: these bits currently disagree. Ticking sets all of them.".into());
    }
    if let Some(note) = f.handler_note() {
        tip.push(format!("Side effect ported from the Java editor: {note}"));
    }
    let mut changed = false;
    ui.horizontal(|ui| {
        let r = ui.add(egui::Checkbox::new(&mut on, f.label).indeterminate(state == FlagState::Mixed));
        let r = r.on_hover_text(tip.join("\n"));
        if let Some(note) = f.handler_note() {
            ui.label(RichText::new("+").color(ACCENT).strong()).on_hover_text(format!("Also changes other bytes. {note}"));
        }
        if r.changed() {
            changed = f.write(save, on).unwrap_or(false);
        }
    });
    changed
}

/// Lay items out in `cols` columns.
pub fn columns_grid<T>(ui: &mut Ui, id: &str, items: &[T], cols: usize, mut cell: impl FnMut(&mut Ui, &T)) {
    egui::Grid::new(id).num_columns(cols).spacing([18.0, 4.0]).show(ui, |ui| {
        for row in items.chunks(cols) {
            for it in row {
                cell(ui, it);
            }
            ui.end_row();
        }
    });
}

/// Lay items out in as many columns as fit the available width (each at least `min_cell` wide),
/// stretching the columns so the grid fills the width instead of leaving a gap on the right.
pub fn columns_grid_fill<T>(ui: &mut Ui, id: &str, items: &[T], min_cell: f32, cell: impl FnMut(&mut Ui, &T)) {
    const GAP: f32 = 18.0;
    let w = ui.available_width();
    let cols = (((w + GAP) / (min_cell + GAP)).floor() as usize).clamp(1, 8);
    let col_w = ((w - GAP * (cols as f32 - 1.0)) / cols as f32).max(0.0);
    egui::Grid::new(id).num_columns(cols).spacing([GAP, 4.0]).min_col_width(col_w).show(ui, |ui| {
        let mut cell = cell;
        for row in items.chunks(cols) {
            for it in row {
                cell(ui, it);
            }
            ui.end_row();
        }
    });
}

/// A small filled status dot.
pub fn dot(ui: &mut Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, c);
}
