//! Small reusable widgets. Every editable widget shows the save offset it writes on hover,
//! so it is always clear which bytes a control touches.

use crate::sphere_window::Unlock;
use eframe::egui::{self, Color32, RichText, Ui};
use ffx_core::bits::{FlagState, MultiFlag};
use ffx_core::flags::{Flag, OVERDRIVES};
use ffx_core::overdrives;
use ffx_core::save::Save;
use ffx_core::tables::{self, Entry};
use ffx_core::translate::{self, msg, thousands, tr, trn};
use std::path::Path;

pub const ACCENT: Color32 = Color32::from_rgb(86, 156, 214);
pub const OK: Color32 = Color32::from_rgb(106, 190, 120);
pub const WARN: Color32 = Color32::from_rgb(230, 180, 80);
/// Like `WARN`, but nothing is broken: worth a look.
pub const REVIEW: Color32 = Color32::from_rgb(170, 175, 185);
pub const MUTED: Color32 = Color32::from_rgb(130, 136, 148);

/// The editor's three font sizes: 8, 10 and 13 points. egui counts in pixels at 96 dpi, of which a point has 4/3.
/// `startup::style` gives them to egui's text styles, so `.small()`, `.heading()` or nothing picks one.
/// Only what is drawn on the sphere grid's map has other sizes, because it grows and shrinks with the zoom.
pub const SMALL: f32 = 8.0 * 4.0 / 3.0;
pub const NORMAL: f32 = 10.0 * 4.0 / 3.0;
pub const BIG: f32 = 13.0 * 4.0 / 3.0;

/// Markdown with its headings in the editor's font sizes. The renderer gives each level below the first a size of its
/// own, so the second level becomes the first, and deeper ones become bold text.
pub fn two_headings(md: &str) -> String {
    let heading = |line: &str| match line.split_once("# ") {
        Some(("#", title)) => format!("# {title}"),
        Some((level, title)) if !level.is_empty() && level.chars().all(|c| c == '#') => format!("**{title}**"),
        _ => line.to_string(),
    };
    md.lines().map(heading).collect::<Vec<_>>().join("\n")
}

pub fn offset_tip(off: usize, len: usize) -> String {
    let hex = format!("0x{off:04X}");
    trn!(len, "offset {offset} ({hex}), {n} byte", "offset {offset} ({hex}), {n} bytes", offset = off, hex, n = len)
}

/// The "Save all" button of an extra window. It only asks: the main window runs its own Save.
#[derive(Default)]
pub struct SaveAll {
    /// Set by the main window each frame: there are edits (in the save or staged) not yet on disk.
    pub unsaved: bool,
    /// Set when the button (or Ctrl+S) wants the main window to save the file.
    pub requested: bool,
    /// The main window's report of the last save asked for here.
    msg: String,
    /// That save didn't reach the disk, so `msg` says why.
    failed: bool,
}

impl SaveAll {
    pub fn button(&mut self, ui: &mut Ui) {
        let ctrl_s = ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
        let tip = tr("Ctrl+S. The same as Save in the main window. A .bak of the original is kept the first time.");
        if ui.add_enabled(self.unsaved, egui::Button::new(RichText::new(tr("Save all")).strong())).on_hover_text(tip).clicked() || ctrl_s && self.unsaved {
            self.requested = true;
        }
    }

    pub fn message(&self, ui: &mut Ui) {
        if self.failed {
            ui.label(RichText::new(&self.msg).small().color(WARN));
        } else if !self.msg.is_empty() && !self.unsaved {
            ui.label(RichText::new(&self.msg).small().color(MUTED));
        }
    }

    /// Note how the save went. The status bar has the details of one that worked.
    pub fn report(&mut self, unsaved: bool, status: &str) {
        self.failed = unsaved;
        self.msg = if unsaved { status.into() } else { tr("Saved").into() };
    }
}

/// The space between the buttons of the top bar, wide enough that a click just beside one doesn't hit the next.
pub const BAR_GAP: f32 = 12.0;

/// A line with the wider space that sets groups of buttons apart.
pub fn divider(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(BAR_GAP, 16.0), egui::Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), egui::Stroke::new(1.0_f32, Color32::from_gray(70)));
}

/// A button with a curved arrow: to the left for undo, or to the right for redo. As high as the buttons with text.
pub fn arrow_button(ui: &mut Ui, enabled: bool, name: &str, right: bool) -> egui::Response {
    ui.add_enabled_ui(enabled, |ui| {
        let size = egui::vec2(36.0, ui.spacing().interact_size.y);
        let r = ui.add(egui::Button::new("").min_size(size));
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
        let color = ui.style().interact(&r).fg_stroke.color;
        let at = |x: f32, y: f32| r.rect.center() + egui::vec2(if right { -x } else { x }, y);
        let stroke = egui::Stroke::new(1.75_f32, color);
        // From the tip along the top, round the bend and a little way back.
        let bend = [at(-6.0, -2.5), at(8.5, -5.0), at(8.5, 6.5), at(-1.5, 5.5)];
        ui.painter().add(egui::epaint::CubicBezierShape::from_points_stroke(bend, false, Color32::TRANSPARENT, stroke));
        ui.painter().add(egui::Shape::line(vec![at(-2.5, -6.5), at(-6.5, -2.5), at(-2.5, 1.5)], stroke));
        r
    })
    .inner
}

/// A titled card.
pub fn card<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_with_note(ui, title, &[], "", add)
}

/// A card with counts of unsaved changes and a small text beside its title.
fn card_with_note<R>(ui: &mut Ui, title: &str, unsaved: &[Unsaved], note: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame(ui, |ui| {
        let title = RichText::new(title).color(ACCENT);
        if note.is_empty() && unsaved.iter().all(|c| c.names.is_empty()) {
            ui.label(title);
        } else {
            ui.scope(|ui| {
                // As high as a title without a note.
                ui.spacing_mut().interact_size.y = 0.0;
                ui.horizontal_wrapped(|ui| {
                    ui.label(title);
                    unsaved_counts(ui, unsaved);
                    if !note.is_empty() {
                        ui.label(RichText::new(note).color(MUTED));
                    }
                });
            });
        }
        ui.add_space(4.0);
        add(ui)
    })
}

fn card_frame<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = egui::Frame::group(ui.style()).fill(ui.visuals().faint_bg_color).corner_radius(8.0).inner_margin(egui::Margin::same(12));
    frame.show(ui, |ui| ui.vertical(add).inner).inner
}

/// A card that fills the width it is given (used in the reflowing card layouts).
pub fn card_fill<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_fill_with_note(ui, title, &[], "", add)
}

/// The width inside a card that fills the space: less the frame's margin (12 each side) and its 1 px stroke.
fn card_width(ui: &Ui) -> f32 {
    (ui.available_width() - 26.0).max(50.0)
}

/// `card_fill` with counts of unsaved changes and a small text beside its title.
pub fn card_fill_with_note<R>(ui: &mut Ui, title: &str, unsaved: &[Unsaved], note: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let w = card_width(ui);
    card_with_note(ui, title, unsaved, note, |ui| {
        ui.set_width(w);
        add(ui)
    })
}

/// `card_fill_with_note` with a button at the right end of its title. Returns whether that was clicked, and what `add` returned.
pub fn card_fill_with_button<R>(ui: &mut Ui, title: &str, note: &str, button: &str, add: impl FnOnce(&mut Ui) -> R) -> (bool, R) {
    let w = card_width(ui);
    card_frame(ui, |ui| {
        ui.set_width(w);
        let head = ui.horizontal(|ui| {
            ui.label(RichText::new(title).color(ACCENT));
            if !note.is_empty() {
                ui.label(RichText::new(note).color(MUTED));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.button(button).clicked()).inner
        });
        ui.add_space(4.0);
        (head.inner, add(ui))
    })
}

/// A question or warning in the middle of the window, over the tabs.
pub fn dialog(ctx: &egui::Context, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, add);
}

/// A system dialog to pick a file, starting in `folder` or wherever the system likes.
pub fn file_dialog(title: impl Into<String>, folder: Option<&Path>) -> rfd::FileDialog {
    let d = rfd::FileDialog::new().set_title(title);
    match folder {
        Some(f) => d.set_directory(f),
        None => d,
    }
}

/// Integer drag field. Returns the new value when the user changed it.
/// A stored value above the editor's limit is shown as it is (never clamped just by being drawn);
/// the limit applies only to values the user types or drags.
pub fn number(ui: &mut Ui, value: u32, max: u32, off: usize, len: usize) -> Option<u32> {
    number_field(ui, value, max, max, off, len, |field| field)
}

/// `number` for 4 bytes, with separators, for amounts that get long, such as gil. A stored value from `max` to `highest`
/// can't be entered, but nothing is wrong with it.
pub fn amount(ui: &mut Ui, value: u32, max: u32, highest: u32, off: usize) -> Option<u32> {
    let digits = |text: &str| text.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok();
    number_field(ui, value, max, highest, off, 4, |field| field.custom_formatter(|n, _| thousands(n as u32)).custom_parser(digits))
}

fn number_field(
    ui: &mut Ui,
    value: u32,
    max: u32,
    highest: u32,
    off: usize,
    len: usize,
    style: impl FnOnce(egui::DragValue) -> egui::DragValue,
) -> Option<u32> {
    let mut v = value;
    let over = value > highest;
    let mut tip = format!("{}\n{}", offset_tip(off, len), tr!("max {max}", max));
    if over {
        tip.push('\n');
        tip.push_str(tr("The stored value is above the editor's limit. Unless a ⚠ beside it says otherwise, it is left as it is until you change it."));
    }
    let dv = style(egui::DragValue::new(&mut v).range(0..=max.max(value)).speed(1.0));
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
        return tr(e.name).to_string();
    }
    let hex: String = e.code.iter().map(|b| format!("{b:02X}")).collect();
    format!("{} (0x{hex})", tr(e.name))
}

/// Label for a code that may not be in the table.
pub fn entry_label(table: &'static [Entry], mem: &[u8]) -> String {
    match tables::find_memory(table, mem) {
        Some(e) => entry_name(table, e),
        None => tr!("Unknown ({code})", code = mem.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")),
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
    /// If it is empty, only a line sets the group apart from the one above it.
    pub title: &'a str,
    /// Mark every entry of the group with a warning triangle, explained by this text on hover.
    pub warn: Option<&'a str>,
}

/// `table_combo` with the entries sorted into titled sections: `group` gives each entry's
/// section (an index into `groups`, or anything higher to leave it out), and entries keep their table order within a section.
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
    grouped_core(ui, id, table, mem, entry_label(table, mem), width, filter, tip, "", groups, |e| (group(e), 0))
}

/// `grouped_combo` with its own order: `place` gives each entry's section and its place in it. The closed box shows
/// `current`, and `none` is shown in the list when nothing matches the search.
#[allow(clippy::too_many_arguments)]
pub fn grouped_core(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    table: &'static [Entry],
    mem: &[u8],
    current: String,
    width: f32,
    filter: &mut String,
    tip: String,
    none: &str,
    groups: &[Group],
    place: impl Fn(&Entry) -> (usize, usize),
) -> Option<&'static Entry> {
    let group = |e: &Entry| place(e).0;
    let size = table.iter().filter(|e| group(e) < groups.len()).count() + groups.iter().filter(|g| !g.title.is_empty()).count();
    search_combo(ui, id, current, width, filter, tip, size, size > 12, |ui, q| {
        let mut picked = None;
        let mut any = false;
        for (gi, g) in groups.iter().enumerate() {
            let mut rows: Vec<&'static Entry> = table
                .iter()
                .filter(|e| group(e) == gi)
                .filter(|e| q.is_empty() || entry_name(table, e).to_lowercase().contains(q))
                .collect();
            if rows.is_empty() {
                continue;
            }
            rows.sort_by_key(|e| place(e).1);
            if !g.title.is_empty() {
                let head = RichText::new(g.title).small();
                ui.label(if g.warn.is_some() { head.color(WARN) } else { head.color(MUTED) });
            } else if any {
                ui.separator();
            }
            any = true;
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
        if !any && !none.is_empty() {
            ui.label(RichText::new(none).color(MUTED));
        }
        picked
    })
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
    let size = table.iter().filter(|e| keep(e)).count();
    search_combo(ui, id, current, width, filter, tip, size, size > 12, |ui, q| {
        let mut picked = None;
        let mut any = false;
        for e in table.iter().filter(|e| keep(e)) {
            let label = entry_name(table, e);
            if !q.is_empty() && !label.to_lowercase().contains(q) {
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
        picked
    })
}

/// The box and pop-up every combo above shares, with a search box if `search` is set. `rows` is
/// the number of rows without a search. `list` draws the rows that match the (lowercase) search
/// and returns the one clicked.
#[allow(clippy::too_many_arguments)]
fn search_combo(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    current: String,
    width: f32,
    filter: &mut String,
    tip: String,
    rows: usize,
    search: bool,
    list: impl FnOnce(&mut Ui, &str) -> Option<&'static Entry>,
) -> Option<&'static Entry> {
    let id = ui.make_persistent_id(id);
    let focused = id.with("search_focused");
    let r = egui::ComboBox::from_id_salt(id)
        .width(width)
        .height(360.0)
        .selected_text(current)
        .show_ui(ui, |ui| {
            if search {
                let te = ui.add(egui::TextEdit::singleline(filter).hint_text(tr("Search…")).desired_width(width));
                // Focus the search box once each time the list opens, so typing filters right away.
                if !ui.data(|d| d.get_temp::<bool>(focused).unwrap_or(false)) {
                    te.request_focus();
                    ui.data_mut(|d| d.insert_temp(focused, true));
                }
                ui.separator();
            }
            // Keep the list at its unfiltered height. egui remembers a popup's size, so without
            // this, typing a search and clearing it left the list cut down to the few rows the
            // search had matched.
            let row_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
            ui.set_min_height((rows as f32 * row_h).min(360.0));
            list(ui, &filter.to_lowercase())
        });
    // The search box is shared by the combos on a tab: when this list closes, drop its search so
    // the next list (or this one, reopened) starts unfiltered.
    if r.inner.is_none() && ui.data_mut(|d| d.remove_temp::<bool>(focused)).is_some() {
        filter.clear();
    }
    let picked = r.inner.flatten();
    r.response.on_hover_text(tip);
    if picked.is_some() {
        filter.clear();
    }
    picked
}

/// The tabs over an `add_list`: everything, and each kind, with how many `count` finds of it.
pub fn kind_tabs<K: Copy + PartialEq>(ui: &mut Ui, picked: &mut Option<K>, kinds: &[K], name: impl Fn(K) -> &'static str, count: impl Fn(Option<K>) -> usize) {
    for kind in std::iter::once(None).chain(kinds.iter().copied().map(Some)) {
        ui.selectable_value(picked, kind, format!("{} ({})", kind.map_or(tr("All"), &name), count(kind)));
    }
}

/// How many entries of an `add_list` changed since the last save, for the title of its card.
pub struct Unsaved {
    /// In the user's language.
    pub names: Vec<&'static str>,
    /// Says how many there are, such as "3 to add".
    pub what: fn(usize) -> String,
    pub state: Unlock,
}

fn unsaved_counts(ui: &mut Ui, counts: &[Unsaved]) {
    for c in counts.iter().filter(|c| !c.names.is_empty()) {
        let text = RichText::new((c.what)(c.names.len())).color(c.state.color());
        ui.label(text).on_hover_text(format!("{}\n\n{}", translate::list(&c.names), tr(NOT_SAVED)));
    }
}

const NOT_SAVED: &str = msg!("Not saved yet.");

/// The words of an `add_list`.
pub struct ListText<'a> {
    /// What the closed picker shows, such as "Add technique…".
    pub add: &'a str,
    /// What the open picker shows when the search finds nothing.
    pub none: &'a str,
    /// The button that adds everything, and its hover text.
    pub all: &'a str,
    pub all_tip: &'a str,
    pub discard_tip: &'a str,
}

/// One line of an `add_list`.
pub struct Listed<'a> {
    pub name: &'a str,
    pub tip: String,
    /// Added since the last save, which gives it a color.
    pub added: bool,
}

/// What was clicked in an `add_list`.
pub enum ListEdit {
    Add(&'static Entry),
    All,
    Discard,
    /// The line with this index.
    Remove(usize),
}

/// A list of what someone has, each with an × to remove it. Above it are a picker with the entries of
/// `table` that can be added (those `free` accepts), a button that adds everything, and Discard, which works if there
/// is something `unsaved`.
#[allow(clippy::too_many_arguments)]
pub fn add_list(
    ui: &mut Ui,
    id: &str,
    table: &'static [Entry],
    text: &ListText,
    filter: &mut String,
    list: &[Listed],
    remove_tip: &str,
    unsaved: bool,
    free: impl Fn(&Entry) -> bool,
) -> Option<ListEdit> {
    let mut edit = None;
    ui.horizontal_wrapped(|ui| {
        let any = table.iter().any(&free);
        let pick = ui.add_enabled_ui(any, |ui| table_picker(ui, (id, "add"), table, text.add, 170.0, filter, String::new(), text.none, &free));
        if let Some(e) = pick.inner {
            edit = Some(ListEdit::Add(e));
        }
        if ui.add_enabled(any, egui::Button::new(text.all)).on_hover_text(text.all_tip).clicked() {
            edit = Some(ListEdit::All);
        }
        if ui.add_enabled(unsaved, egui::Button::new(tr("Discard"))).on_hover_text(text.discard_tip).clicked() {
            edit = Some(ListEdit::Discard);
        }
    });
    ui.add_space(4.0);
    if list.is_empty() {
        ui.label(RichText::new(tr("None")).color(MUTED));
    }
    let rows: Vec<_> = list.iter().enumerate().collect();
    columns_grid_fill(ui, id, &rows, 150.0, |ui, (i, l)| {
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new("×").small()).on_hover_text(remove_tip).clicked() {
                edit = Some(ListEdit::Remove(*i));
            }
            let name = RichText::new(l.name);
            if l.added {
                ui.label(name.color(Unlock::TurningOn.color())).on_hover_text(format!("{}\n{}", tr(NOT_SAVED), l.tip));
            } else {
                ui.label(name).on_hover_text(&l.tip);
            }
        });
    });
    edit
}

/// One cell of a table's row, always this wide.
pub fn cell(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_width(width);
        ui.set_max_width(width);
        add(ui);
    });
}

/// A button that opens a menu, marked with a down arrow. (Submenus get egui's own right arrow.)
pub fn drop_menu(ui: &mut Ui, label: &str, contents: impl FnOnce(&mut Ui)) {
    ui.menu_button(format!("{label} ⏷"), contents);
}

/// An entry of an Actions menu that adds several things, grayed out if `blocked` says why it can't. The hover text says
/// what it is for, lists what it adds, in columns (left to right, then down) if there is much, and ends with `note` or the
/// reason. Returns true if it was clicked, and closes the menu.
pub fn menu_action(ui: &mut Ui, label: impl Into<egui::WidgetText>, about: &str, adds: Vec<String>, note: &str, blocked: Option<String>) -> bool {
    const ROWS: usize = 10;
    let tip = |ui: &mut Ui| {
        ui.label(about);
        ui.horizontal_top(|ui| {
            let columns = adds.len().div_ceil(ROWS);
            for column in 0..columns {
                let lines: Vec<&str> = adds.iter().skip(column).step_by(columns).map(String::as_str).collect();
                ui.label(RichText::new(lines.join("\n")).color(ACCENT));
            }
        });
        match &blocked {
            Some(why) => ui.label(RichText::new(why).color(WARN)),
            None => ui.label(RichText::new(note).color(MUTED)),
        };
    };
    let clicked = ui.add_enabled(blocked.is_none(), egui::Button::new(label)).on_hover_ui(tip).on_disabled_hover_ui(tip).clicked();
    if clicked {
        ui.close_menu();
    }
    clicked
}

/// Small yellow warning triangle for a value the save holds that isn't what the game expects.
/// The value itself is left as it is.
pub fn caution(ui: &mut Ui, why: &str) {
    let text = tr!("This is not an expected value. {why}", why);
    ui.label(RichText::new("⚠").color(WARN)).on_hover_text(text);
}

/// The grey version of `caution`, for something that won't break anything as it is.
pub fn review(ui: &mut Ui, why: &str) {
    ui.label(RichText::new("⚠").color(REVIEW)).on_hover_text(why);
}

/// Where a single bit is.
pub fn bit_tip(byte: usize, bit: usize) -> String {
    tr!("{offset} bit {bit}", offset = offset_tip(byte, 1), bit)
}

/// Checkbox for a single bit. Returns the new state when toggled.
pub fn bit_checkbox(ui: &mut Ui, label: &str, on: bool, off: usize, bit: usize) -> Option<bool> {
    checkbox_with_tip(ui, label, on, bit_tip(off + bit / 8, bit % 8))
}

fn checkbox_with_tip(ui: &mut Ui, label: &str, on: bool, tip: String) -> Option<bool> {
    let mut v = on;
    ui.checkbox(&mut v, label).on_hover_text(tip).changed().then_some(v)
}

/// Checkbox for one of `OVERDRIVES`, by its place in the list. It can't be unticked while its owner would be left without.
/// Lulu's Furies follow her spells, so they are only shown: as they will be after saving (`shown`, the save with the pending
/// grid changes), against `saved`. `owner` goes at the top of the hover text, unless it is empty. Returns true if the save
/// was changed.
pub fn overdrive_checkbox(ui: &mut Ui, save: &mut Save, shown: &Save, saved: &Save, i: usize, owner: &str) -> bool {
    let f = &OVERDRIVES[i];
    let owner = if owner.is_empty() { String::new() } else { format!("{owner}\n") };
    if let Some(spell) = overdrives::spell_of(i) {
        fury(ui, shown, saved, i, spell, &owner);
        return false;
    }
    let Ok(on) = save.bit(f.offset, f.bit) else { return false };
    if overdrives::must_stay(save, i) {
        always_on(ui, f, &owner);
        return false;
    }
    checkbox_with_tip(ui, tr(f.label), on, format!("{owner}{}", bit_tip(f.offset, f.bit))).is_some_and(|v| overdrives::set_on(save, f, v).is_ok())
}

/// The grayed-out checkbox of an overdrive that has to stay.
fn always_on(ui: &mut Ui, f: &Flag, owner: &str) {
    let tip = format!("{owner}{}\n{}", tr("Always on. In the game, nobody is ever without an overdrive."), bit_tip(f.offset, f.bit));
    ui.add_enabled(false, egui::Checkbox::new(&mut true, tr(f.label))).on_disabled_hover_text(tip);
}

/// One of Lulu's Furies: a check mark if it is unlocked, and nothing to click.
fn fury(ui: &mut Ui, shown: &Save, saved: &Save, i: usize, spell: &Flag, owner: &str) {
    let f = &OVERDRIVES[i];
    if overdrives::is_stand_in(shown, i) {
        return always_on(ui, f, owner);
    }
    let on = overdrives::is_on(shown, i);
    let state = Unlock::of(overdrives::is_on(saved, i), on);
    let color = match state {
        Unlock::On => ui.visuals().strong_text_color(),
        Unlock::Off => MUTED,
        _ => state.color(),
    };
    let earned = overdrives::is_earned(shown, i);
    let why = match (on, earned) {
        (true, true) => tr!("Unlocked, because Lulu knows {spell}.", spell = tr(spell.label)),
        (true, false) => tr!("Lulu doesn't know {spell}, but the save has this Fury. The ⚠ list has a Fix.", spell = tr(spell.label)),
        (false, _) => tr!("Lulu unlocks this with {spell}, on the sphere grid or under Abilities.", spell = tr(spell.label)),
    };
    let mut tip = format!("{owner}{why}\n{}", bit_tip(f.offset, f.bit));
    if state.pending() {
        tip = format!("{}\n{tip}", tr(NOT_SAVED));
    }
    ui.horizontal(|ui| {
        // The mark is where the other overdrives have their checkbox.
        ui.spacing_mut().item_spacing.x = ui.spacing().icon_spacing;
        let size = egui::vec2(ui.spacing().icon_width, ui.spacing().interact_size.y);
        let r = ui.allocate_exact_size(size, egui::Sense::hover()).0;
        if on {
            let at = |x: f32, y: f32| r.center() + egui::vec2(x, y);
            ui.painter().add(egui::Shape::line(vec![at(-4.0, 0.0), at(-1.0, 3.5), at(4.0, -3.5)], egui::Stroke::new(1.5_f32, color)));
        }
        ui.label(RichText::new(tr(f.label)).color(color)).on_hover_text(tip);
        if on && !earned {
            review(ui, &why);
        }
    });
}

/// Checkbox for a Java multi-bit flag; shows a mixed state and a marker for Java special handlers.
/// Returns true if the save was changed.
pub fn multi_flag(ui: &mut Ui, save: &mut Save, f: &MultiFlag) -> bool {
    multi_flag_as(ui, save, f, tr(f.label))
}

/// `multi_flag` with another label, for where a heading says the rest. The full one is in the hover text.
pub fn multi_flag_as(ui: &mut Ui, save: &mut Save, f: &MultiFlag, label: &str) -> bool {
    let Ok(state) = f.state(save) else { return false };
    let mut on = state == FlagState::On;
    let mut tip: Vec<String> = f
        .bits
        .iter()
        .map(|b| {
            let offset = offset_tip(b.offset, 1);
            if b.set_when_on { tr!("{offset} bit {bit}", offset, bit = b.bit) } else { tr!("{offset} bit {bit} (ticked when 0)", offset, bit = b.bit) }
        })
        .collect();
    if label != tr(f.label) {
        tip.insert(0, tr(f.label).into());
    }
    if state == FlagState::Mixed {
        tip.push(tr("Mixed: these bits currently disagree. Ticking sets all of them.").into());
    }
    if let Some(note) = f.handler_note() {
        tip.push(note.to_string());
    }
    let mut changed = false;
    ui.horizontal(|ui| {
        let r = ui.add(egui::Checkbox::new(&mut on, label).indeterminate(state == FlagState::Mixed));
        let r = r.on_hover_text(tip.join("\n"));
        if let Some(note) = f.handler_note() {
            ui.label(RichText::new("+").color(ACCENT)).on_hover_text(note);
        }
        if r.changed() {
            changed = f.write(save, on).unwrap_or(false);
        }
    });
    changed
}

/// Lay items out in `cols` columns, each at least `min_col` wide.
pub fn columns_grid<T>(ui: &mut Ui, id: &str, items: &[T], cols: usize, min_col: f32, mut cell: impl FnMut(&mut Ui, &T)) {
    egui::Grid::new(id).num_columns(cols).spacing([COLUMN_GAP, 4.0]).min_col_width(min_col).show(ui, |ui| {
        for row in items.chunks(cols) {
            for it in row {
                cell(ui, it);
            }
            ui.end_row();
        }
    });
}

const COLUMN_GAP: f32 = 18.0;

/// Lay items out in as many columns as fit the available width (each at least `min_cell` wide),
/// stretching the columns so the grid fills the width instead of leaving a gap on the right.
pub fn columns_grid_fill<T>(ui: &mut Ui, id: &str, items: &[T], min_cell: f32, cell: impl FnMut(&mut Ui, &T)) {
    let w = ui.available_width();
    let cols = (((w + COLUMN_GAP) / (min_cell + COLUMN_GAP)).floor() as usize).clamp(1, 8);
    let col_w = ((w - COLUMN_GAP * (cols as f32 - 1.0)) / cols as f32).max(0.0);
    columns_grid(ui, id, items, cols, col_w, cell);
}

/// A selectable list row: its highlight and click area fill the rest of the cell, not just the text.
pub fn list_row(ui: &mut Ui, selected: bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    let layout = egui::Layout::left_to_right(egui::Align::Center).with_main_align(egui::Align::Min).with_main_justify(true);
    ui.with_layout(layout, |ui| ui.selectable_label(selected, text)).inner
}

/// A small filled status dot.
pub fn dot(ui: &mut Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, c);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_headings_keep_to_the_font_sizes() {
        assert_eq!(two_headings("# A\n\n## B\ntext # c\n\n### C\n- d"), "# A\n\n# B\ntext # c\n\n**C**\n- d");
    }

    /// Gil above what can be entered, but not above what the game allows, looks like any other number and stays until it is edited.
    #[test]
    fn high_gil_is_no_warning() {
        let show = |value: u32, typed: Option<&str>| {
            let ctx = egui::Context::default();
            let (mut new, mut warned, mut at) = (None, false, egui::Pos2::ZERO);
            let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            for step in 0..5 {
                let events = match (step, typed) {
                    (1, Some(_)) => vec![egui::Event::PointerMoved(at), button(at, true)],
                    (2, Some(_)) => vec![button(at, false)],
                    (3, Some(text)) => vec![egui::Event::Text(text.into())],
                    (4, Some(_)) => vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }],
                    _ => vec![],
                };
                let out = ctx.run(egui::RawInput { events, ..Default::default() }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let start = ui.cursor().min;
                        new = new.or(amount(ui, value, 99_999_999, 999_999_999, 0));
                        at = start + egui::vec2(8.0, 8.0);
                    });
                });
                warned |= out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.override_text_color == Some(WARN) || t.galley.job.sections.iter().any(|s| s.format.color == WARN)));
            }
            (new, warned)
        };
        assert_eq!(show(999_982_003, None), (None, false));
        assert_eq!(show(1_000_000_000, None), (None, true));
        assert_eq!(show(999_982_003, Some("500,000,000")), (Some(99_999_999), false));
        assert_eq!(show(999_982_003, Some("")), (None, false), "a click alone leaves it");
        assert_eq!(show(5, Some("1234567")), (Some(1_234_567), false));
    }

    /// Clicking a list row far from its text, near the right edge of its cell, still selects it.
    #[test]
    fn list_rows_are_clickable_across_their_cell() {
        let ctx = egui::Context::default();
        let click = |pressed, pos| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let pos = egui::pos2(190.0, 10.0);
        let mut clicked = false;
        for events in [vec![], vec![egui::Event::PointerMoved(pos), click(true, pos)], vec![click(false, pos)]] {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 100.0))), events, ..Default::default() };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_max_width(200.0);
                        let row = list_row(ui, false, "Ifrit");
                        assert_eq!(row.rect.width(), 200.0);
                        clicked |= row.clicked();
                    });
                });
            });
        }
        assert!(clicked);
    }
}
