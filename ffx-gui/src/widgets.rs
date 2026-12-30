//! Small reusable widgets. Every editable widget shows the save offset it writes on hover,
//! so it is always clear which bytes a control touches.

use crate::status_bar::OrTell;
use crate::pending::Unlock;
use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{self, text::LayoutJob, Color32, RichText, Ui};
use ffx_core::bits::{FlagState, MultiFlag, SideEffect};
use ffx_core::flags::{Flag, OVERDRIVES};
use ffx_core::overdrives;
use ffx_core::save::Save;
use ffx_core::tables::{self, Entry};
use ffx_core::translate::{self, thousands, tr, trn};
use std::ops::{Range, RangeInclusive};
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

/// Text that explains something, with every "sphere grid" in it in the color of the Sphere Grid button. The rest has this
/// color, or that of the text around it with `Color32::PLACEHOLDER`.
pub fn help_text(ui: &Ui, text: &str, style: egui::TextStyle, color: Color32) -> LayoutJob {
    let format = |color| egui::TextFormat::simple(style.resolve(ui.style()), color);
    let (mut job, mut rest) = (LayoutJob::default(), text);
    while let Some(found) = find_term(rest, tr("sphere grid")) {
        job.append(&rest[..found.start], 0.0, format(color));
        job.append(&rest[found.clone()], 0.0, format(ACCENT));
        rest = &rest[found.end..];
    }
    job.append(rest, 0.0, format(color));
    job
}

/// Where a term is in a text, whatever the capitals, with an ending such as the "s" of a plural.
fn find_term(text: &str, term: &str) -> Option<Range<usize>> {
    let same = |a: char, b: char| a.to_lowercase().eq(b.to_lowercase());
    let start = text.char_indices().map(|(i, _)| i).find(|&i| {
        let mut chars = text[i..].chars();
        !term.is_empty() && term.chars().all(|t| chars.next().is_some_and(|c| same(c, t)))
    })?;
    let after = text[start..].char_indices().skip(term.chars().count());
    let end = after.skip_while(|(_, c)| c.is_ascii_lowercase()).map(|(i, _)| start + i).next();
    Some(start..end.unwrap_or(text.len()))
}

/// Hover text that goes through `help_text`. Use it for every hover text that can name the sphere grid.
pub trait HelpText {
    fn on_hover_help(self, text: impl AsRef<str>) -> Self;
    /// With a text that is only put together once it shows.
    fn on_hover_help_from(self, text: impl FnOnce() -> String) -> Self;
}

impl HelpText for egui::Response {
    fn on_hover_help(self, text: impl AsRef<str>) -> Self {
        self.on_hover_help_from(|| text.as_ref().to_string())
    }

    fn on_hover_help_from(self, text: impl FnOnce() -> String) -> Self {
        self.on_hover_ui(|ui| {
            // As `on_hover_text` does it.
            ui.set_max_width(ui.spacing().tooltip_width);
            ui.label(help_text(ui, &text(), egui::TextStyle::Body, Color32::PLACEHOLDER));
        })
    }
}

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
    /// Set by the main window while it asks whether to save.
    pub locked: bool,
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
        let on = self.unsaved && !self.locked;
        if ui.add_enabled(on, egui::Button::new(RichText::new(tr("Save all")).strong())).on_hover_text(tip).clicked() || ctrl_s && on {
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
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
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

/// The name of a group of choices in a menu: gray and bold, so that it doesn't look like a choice itself.
/// egui has no bold font, so the text is drawn a second time, slightly to the right.
pub fn menu_heading(ui: &mut Ui, text: &str) {
    let r = ui.add(egui::Label::new(RichText::new(text).color(MUTED)).selectable(false));
    let font = egui::TextStyle::Body.resolve(ui.style());
    // Whole pixels, because egui rounds the place of text to them: less could end up exactly on the first copy.
    let scale = ui.ctx().pixels_per_point();
    let right = (0.7 * scale).round().max(1.0) / scale;
    ui.painter().text(r.rect.min + egui::vec2(right, 0.0), egui::Align2::LEFT_TOP, text, font, MUTED);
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
                        ui.label(help_text(ui, note, egui::TextStyle::Body, MUTED));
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

/// `card_fill_with_note` with a button at the right end of its title. Returns whether that was clicked.
pub fn card_fill_with_button(ui: &mut Ui, title: &str, note: &str, button: &str, add: impl FnOnce(&mut Ui)) -> bool {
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
        add(ui);
        head.inner
    })
}

/// A question or warning in the middle of the window, over the tabs.
pub fn dialog(ctx: &egui::Context, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, add);
}

/// A `dialog` with a button for each answer under the text that `add` draws. Returns the answer that was clicked.
pub fn ask<T: Copy>(ctx: &egui::Context, title: &str, answers: &[(&str, T)], add: impl FnOnce(&mut Ui)) -> Option<T> {
    let mut picked = None;
    dialog(ctx, title, |ui| {
        add(ui);
        ui.horizontal(|ui| {
            for (label, answer) in answers {
                if ui.button(*label).clicked() {
                    picked = Some(*answer);
                }
            }
        });
    });
    picked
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
    number_from(ui, value, 0, max, off, len)
}

/// `number` with a lowest value. Someone typing a lower one keeps their text, but gets `min`: the field drops the text when
/// the value it gets back isn't the one it gave.
pub fn number_from(ui: &mut Ui, value: u32, min: u32, max: u32, off: usize, len: usize) -> Option<u32> {
    number_field(ui, value, min..=max, max, off, len, |field| field)
}

/// `number` for 4 bytes, with separators, for amounts that get long, such as gil. A stored value from `max` to `highest`
/// can't be entered, but nothing is wrong with it.
pub fn amount(ui: &mut Ui, value: u32, max: u32, highest: u32, off: usize) -> Option<u32> {
    let digits = |text: &str| text.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok();
    number_field(ui, value, 0..=max, highest, off, 4, |field| field.custom_formatter(|n, _| thousands(n as u32)).custom_parser(digits))
}

fn number_field(
    ui: &mut Ui,
    value: u32,
    limits: RangeInclusive<u32>,
    highest: u32,
    off: usize,
    len: usize,
    style: impl FnOnce(egui::DragValue) -> egui::DragValue,
) -> Option<u32> {
    let (min, max) = limits.into_inner();
    let mut v = value;
    let over = value > highest;
    let mut tip = format!("{}\n{}", offset_tip(off, len), tr!("max {max}", max));
    if over {
        tip.push('\n');
        tip.push_str(tr("The stored value is above the editor's limit. Unless a ⚠ beside it says otherwise, it is left as it is until you change it."));
    }
    let dv = style(egui::DragValue::new(&mut v).range(min.min(value)..=max.max(value)).speed(1.0));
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

/// One section of a `Combo`'s list.
pub struct Group<'a> {
    /// If it is empty, only a line sets the group apart from the one above it.
    pub title: &'a str,
    /// Mark every entry of the group with a warning triangle, explained by this text on hover.
    pub warn: Option<&'static str>,
}

/// A box that opens a list of a table's entries to pick from, with a search box when the list is long.
pub struct Combo<'a> {
    table: &'static [Entry],
    mem: &'a [u8],
    width: f32,
    tip: String,
    text: String,
    none: &'a str,
    keep: &'a dyn Fn(&Entry) -> bool,
    groups: &'a [Group<'a>],
    place: &'a dyn Fn(&Entry) -> (usize, usize),
    about: &'a dyn Fn(&Entry) -> Option<&'static str>,
}

impl<'a> Combo<'a> {
    /// `mem` is the code as stored in the save (low byte first). The closed box names it from the whole table, so a value
    /// that isn't in the list is shown as it is.
    pub fn new(table: &'static [Entry], mem: &'a [u8], width: f32, tip: String) -> Self {
        Combo { table, mem, width, tip, text: entry_label(table, mem), none: "", keep: &|_| true, groups: &[Group { title: "", warn: None }], place: &|_| (0, 0), about: &|_| None }
    }

    /// For picking something to add: the closed box says `text`, and the list says `none` when nothing matches the search.
    pub fn adding(table: &'static [Entry], text: &str, none: &'a str, width: f32, tip: String) -> Self {
        Combo { text: text.to_owned(), none, ..Combo::new(table, &[], width, tip) }
    }

    /// List only the entries that `keep` accepts.
    pub fn keep(self, keep: &'a dyn Fn(&Entry) -> bool) -> Self {
        Combo { keep, ..self }
    }

    /// Sort the entries into sections. `place` gives each one its section, an index into `groups`, and its place in it.
    /// Entries with the same place keep the table's order.
    pub fn grouped(self, groups: &'a [Group<'a>], place: &'a dyn Fn(&Entry) -> (usize, usize)) -> Self {
        Combo { groups, place, ..self }
    }

    /// Explain entries of the list on hover, unless their group has a warning.
    pub fn explained(self, about: &'a dyn Fn(&Entry) -> Option<&'static str>) -> Self {
        Combo { about, ..self }
    }

    /// Draws the box, and the list if it is open. Returns the entry that was picked.
    pub fn show(self, ui: &mut Ui, id: impl egui::AsIdSalt) -> Option<&'static Entry> {
        let id = ui.make_persistent_id(id);
        // What was typed in the search box, kept while the list is open.
        let search_id = id.with("search");
        let mut search = ui.data(|d| d.get_temp::<String>(search_id));
        let size = self.table.iter().filter(|e| (self.keep)(e)).count();
        let titles = self.groups.iter().filter(|g| !g.title.is_empty()).count();
        let r = egui::ComboBox::from_id_salt(id).width(self.width).height(360.0).selected_text(&self.text).show_ui(ui, |ui| {
            let just_opened = search.is_none();
            let search = search.get_or_insert_default();
            if size + titles > 12 {
                let field = ui.add(egui::TextEdit::singleline(search).hint_text(tr("Search…")).desired_width(self.width));
                // So that typing filters right away.
                if just_opened {
                    field.request_focus();
                }
                ui.separator();
            }
            // Keep the list at its unfiltered height. egui remembers a popup's size, so without
            // this, typing a search and clearing it left the list cut down to the few rows the
            // search had matched.
            let row_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
            ui.set_min_height(((size + titles) as f32 * row_h).min(360.0));
            self.list(ui, &search.to_lowercase())
        });
        r.response.on_hover_help(self.tip);
        let picked = r.inner.flatten();
        ui.data_mut(|d| match search {
            Some(text) if r.inner.is_some() && picked.is_none() => drop(d.insert_temp(search_id, text)),
            _ => d.remove::<String>(search_id),
        });
        picked
    }

    /// The rows that match the (lowercase) search. Returns the one that was clicked.
    fn list(&self, ui: &mut Ui, search: &str) -> Option<&'static Entry> {
        let matches = |e: &&Entry| (self.keep)(e) && (search.is_empty() || entry_name(self.table, e).to_lowercase().contains(search));
        let mut rows: Vec<_> = self.table.iter().filter(matches).collect();
        rows.sort_by_key(|e| (self.place)(e));
        if rows.is_empty() && !self.none.is_empty() {
            ui.label(RichText::new(self.none).color(MUTED));
        }
        let mut picked = None;
        let mut last = None;
        for e in rows {
            let group = (self.place)(e).0;
            let Group { title, warn } = self.groups[group];
            if last != Some(group) {
                if !title.is_empty() {
                    ui.label(RichText::new(title).small().color(if warn.is_some() { WARN } else { MUTED }));
                } else if last.is_some() {
                    ui.separator();
                }
                last = Some(group);
            }
            let name = entry_name(self.table, e);
            let row = match warn {
                Some(why) => ui.selectable_label(e.matches_memory(self.mem), RichText::new(format!("⚠ {name}")).color(WARN)).on_hover_text(why),
                None => {
                    let row = ui.selectable_label(e.matches_memory(self.mem), name);
                    match (self.about)(e) {
                        Some(about) => row.on_hover_help(about),
                        None => row,
                    }
                }
            };
            if row.clicked() {
                picked = Some(e);
            }
        }
        picked
    }
}

/// The tabs over an `AddList`: everything, and each kind, with how many `count` finds of it.
pub fn kind_tabs<K: Copy + PartialEq>(ui: &mut Ui, picked: &mut Option<K>, kinds: &[K], name: impl Fn(K) -> &'static str, count: impl Fn(Option<K>) -> usize) {
    for kind in std::iter::once(None).chain(kinds.iter().copied().map(Some)) {
        ui.selectable_value(picked, kind, format!("{} ({})", kind.map_or(tr("All"), &name), count(kind)));
    }
}

/// How many entries of an `AddList` changed since the last save, for the title of its card.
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
        ui.label(text).on_hover_text(translate::list(&c.names));
    }
}

/// One line of an `AddList`.
pub struct Listed<'a> {
    pub name: &'a str,
    pub tip: String,
    /// Added since the last save, which gives it a color.
    pub added: bool,
}

/// What was clicked in an `AddList`.
pub enum ListEdit {
    Add(&'static Entry),
    All,
    Discard,
    /// The line with this index.
    Remove(usize),
}

/// A list of what someone has, each with an × to remove it. Above it are a picker with the entries that can be added, a
/// button that adds everything, and Discard.
pub struct AddList<'a> {
    pub list: &'a [Listed<'a>],
    /// The entries that can be added: those of `table` that `free` accepts.
    pub table: &'static [Entry],
    pub free: &'a dyn Fn(&Entry) -> bool,
    /// Discard works if there is something unsaved.
    pub unsaved: bool,
    /// What the closed picker shows, such as "Add technique…".
    pub add: &'a str,
    /// What the open picker shows when the search finds nothing.
    pub none: &'a str,
    /// The button that adds everything.
    pub all: &'a str,
    pub all_tip: &'a str,
    pub discard_tip: &'a str,
    pub remove_tip: &'a str,
}

impl AddList<'_> {
    pub fn show(&self, ui: &mut Ui, id: &str) -> Option<ListEdit> {
        let mut edit = None;
        ui.horizontal_wrapped(|ui| {
            let any = self.table.iter().any(self.free);
            let pick = ui.add_enabled_ui(any, |ui| Combo::adding(self.table, self.add, self.none, 170.0, String::new()).keep(self.free).show(ui, (id, "add")));
            if let Some(e) = pick.inner {
                edit = Some(ListEdit::Add(e));
            }
            if ui.add_enabled(any, egui::Button::new(self.all)).on_hover_help(self.all_tip).clicked() {
                edit = Some(ListEdit::All);
            }
            if ui.add_enabled(self.unsaved, egui::Button::new(tr("Discard"))).on_hover_help(self.discard_tip).clicked() {
                edit = Some(ListEdit::Discard);
            }
        });
        ui.add_space(4.0);
        if self.list.is_empty() {
            ui.label(RichText::new(tr("None")).color(MUTED));
        }
        let rows: Vec<_> = self.list.iter().enumerate().collect();
        columns_grid_fill(ui, id, &rows, 150.0, |ui, (i, l)| {
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new("×").small()).on_hover_help(self.remove_tip).clicked() {
                    edit = Some(ListEdit::Remove(*i));
                }
                let name = RichText::new(l.name);
                let name = if l.added { name.color(Unlock::TurningOn.color()) } else { name };
                ui.label(name).on_hover_text(&l.tip);
            });
        });
        edit
    }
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
/// An entry closes the menu itself, as some, such as checkboxes, leave it open. Submenus do the same.
pub fn drop_menu(ui: &mut Ui, label: &str, contents: impl FnOnce(&mut Ui)) {
    let config = MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    MenuButton::new(format!("{label} ⏷")).config(config).ui(ui, contents);
}

/// An entry of a menu, with a hover text unless `tip` is empty. Returns true if it was clicked, and closes the menu.
pub fn menu_item(ui: &mut Ui, label: &str, tip: &str) -> bool {
    let r = ui.button(label);
    let r = if tip.is_empty() { r } else { r.on_hover_help(tip) };
    if r.clicked() {
        ui.close();
    }
    r.clicked()
}

/// An entry of an Actions menu that adds several things, grayed out if `blocked` says why it can't. The hover text says
/// what it is for, lists what it adds, in columns (left to right, then down) if there is much, and ends with `note` or the
/// reason. Returns true if it was clicked, and closes the menu.
pub fn menu_action(ui: &mut Ui, label: impl Into<egui::WidgetText>, about: &str, adds: Vec<String>, note: &str, blocked: Option<String>) -> bool {
    const ROWS: usize = 10;
    let tip = |ui: &mut Ui| {
        ui.label(help_text(ui, about, egui::TextStyle::Body, Color32::PLACEHOLDER));
        ui.horizontal_top(|ui| {
            let columns = adds.len().div_ceil(ROWS);
            for column in 0..columns {
                let lines: Vec<&str> = adds.iter().skip(column).step_by(columns).map(String::as_str).collect();
                ui.label(lines.join("\n"));
            }
        });
        match &blocked {
            Some(why) => ui.label(RichText::new(why).color(WARN)),
            None => ui.label(RichText::new(note).color(MUTED)),
        };
    };
    let clicked = ui.add_enabled(blocked.is_none(), egui::Button::new(label)).on_hover_ui(tip).on_disabled_hover_ui(tip).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// Small yellow warning triangle for a value the save holds that isn't what the game expects.
/// The value itself is left as it is.
pub fn caution(ui: &mut Ui, why: &str) {
    let text = tr!("This is not an expected value. {why}", why);
    ui.label(RichText::new("⚠").color(WARN)).on_hover_help(text);
}

/// The grey version of `caution`, for something that won't break anything as it is.
pub fn review(ui: &mut Ui, why: &str) {
    ui.label(RichText::new("⚠").color(REVIEW)).on_hover_help(why);
}

/// A small question mark in a circle, for a hover text about the thing beside it. Unicode has no such character, so it is drawn.
pub fn question_mark(ui: &mut Ui) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(QUESTION_MARK), egui::Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "?"));
    ui.painter().circle_filled(rect.center(), QUESTION_MARK / 2.0, QUESTION_FILL);
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "?", egui::TextStyle::Small.resolve(ui.style()), crate::sphere_window::cat::TEXT);
    r
}

/// How wide `question_mark` is.
const QUESTION_MARK: f32 = 15.0;
/// The background of the cards (#20232b), a little shifted to blue. The one color that is in no palette on purpose: a column of these is to stay in
/// the background.
const QUESTION_FILL: Color32 = Color32::from_rgb(0x26, 0x30, 0x4b);

/// A `question_mark` that shows what the thing beside it does, only while the pointer is on it.
pub fn explain(ui: &mut Ui, about: &str) {
    question_mark(ui).on_hover_help(about);
}

/// Where a single bit is.
pub fn bit_tip(byte: usize, bit: usize) -> String {
    tr!("{offset} bit {bit}", offset = offset_tip(byte, 1), bit)
}

/// Checkbox for a single bit. Returns the new state when toggled.
pub fn bit_checkbox(ui: &mut Ui, label: &str, on: bool, off: usize, bit: usize) -> Option<bool> {
    checkbox_with_tip(ui, label, on, bit_tip(off + bit / 8, bit % 8))
}

pub fn checkbox_with_tip(ui: &mut Ui, label: &str, on: bool, tip: String) -> Option<bool> {
    let mut v = on;
    ui.checkbox(&mut v, label).on_hover_help(tip).changed().then_some(v)
}

/// Checkbox for one of `OVERDRIVES`, by its place in the list. It can't be unticked while its owner would be left without.
/// Lulu's Furies follow her spells, so they are only shown: as they will be after saving (`shown`, the save with the pending
/// grid changes), against `saved`. `owner` goes at the top of the hover text, unless it is empty.
pub fn overdrive_checkbox(ui: &mut Ui, save: &mut Save, shown: &Save, saved: &Save, i: usize, owner: &str) {
    let f = &OVERDRIVES[i];
    let owner = if owner.is_empty() { String::new() } else { format!("{owner}\n") };
    if let Some(spell) = overdrives::spell_of(i) {
        return fury(ui, shown, saved, i, spell, &owner);
    }
    let Ok(on) = save.bit(f.offset, f.bit) else { return };
    if overdrives::must_stay(save, i) {
        return always_on(ui, f, &owner);
    }
    let uses = overdrives::uses_needed(i).map_or(String::new(), |n| format!("{}\n", tr!("Learned after {n} uses. Tidus's Overdrive Count under Misc / Flags, Records & Settings changes with this.", n)));
    if let Some(v) = checkbox_with_tip(ui, tr(f.label), on, format!("{owner}{uses}{}", bit_tip(f.offset, f.bit))) {
        overdrives::set_on(save, f, v).or_tell(ui.ctx());
    }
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
    let tip = format!("{owner}{why}\n{}", bit_tip(f.offset, f.bit));
    ui.horizontal(|ui| {
        // The mark is where the other overdrives have their checkbox.
        ui.spacing_mut().item_spacing.x = ui.spacing().icon_spacing;
        let size = egui::vec2(ui.spacing().icon_width, ui.spacing().interact_size.y);
        let r = ui.allocate_exact_size(size, egui::Sense::hover()).0;
        if on {
            let at = |x: f32, y: f32| r.center() + egui::vec2(x, y);
            ui.painter().add(egui::Shape::line(vec![at(-4.0, 0.0), at(-1.0, 3.5), at(4.0, -3.5)], egui::Stroke::new(1.5_f32, color)));
        }
        ui.label(RichText::new(tr(f.label)).color(color)).on_hover_help(tip);
        if on && !earned {
            review(ui, &why);
        }
    });
}

/// Checkbox for a Java multi-bit flag; shows a mixed state and a marker for Java special handlers.
pub fn multi_flag(ui: &mut Ui, save: &mut Save, f: &MultiFlag) {
    multi_flag_as(ui, save, f, tr(f.label));
}

/// The mark beside something that changes other values too.
pub fn also_changes(ui: &mut Ui, note: &str) {
    ui.label(RichText::new("+").color(ACCENT)).on_hover_text(note);
}

/// `multi_flag` with another label, for where a heading says the rest. The full one is in the hover text.
pub fn multi_flag_as(ui: &mut Ui, save: &mut Save, f: &MultiFlag, label: &str) {
    let Ok(state) = f.state(save) else { return };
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
    if let Some(note) = f.side_effect.map(SideEffect::note) {
        tip.push(note.to_string());
    }
    ui.horizontal(|ui| {
        let r = ui.add(egui::Checkbox::new(&mut on, label).indeterminate(state == FlagState::Mixed));
        let r = r.on_hover_text(tip.join("\n"));
        if let Some(effect) = f.side_effect.filter(|e| !e.is_beside()) {
            also_changes(ui, effect.note());
        }
        if r.changed() {
            f.write(save, on).or_tell(ui.ctx());
        }
    });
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
#[path = "../tests/unit/widgets.rs"]
mod tests;
