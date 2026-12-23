//! The Details window: what the open file is, what a save would change in it, and how it differs from
//! another save. One tab each, so that only one list shows at a time.

use crate::characters;
use crate::misc_tab::clock;
use crate::sphere_window::{cat, Pending};
use crate::unmapped_view;
use crate::widgets::{card_fill_with_note, file_dialog, ACCENT, MUTED, OK, WARN};
use eframe::egui::{self, RichText, Ui};
use ffx_core::abilities;
use ffx_core::changes::{self, Changes, Comparison, Line, RawChange, Sign};
use ffx_core::copying::{self, Source};
use ffx_core::detect;
use ffx_core::edit;
use ffx_core::misc;
use ffx_core::overdrive_modes::Counts;
use ffx_core::save::Save;
use ffx_core::session::Session;
use ffx_core::translate::{msg, tr};
use std::path::{Path, PathBuf};

#[derive(Default, Clone, Copy, PartialEq)]
enum Tab {
    #[default]
    File,
    Unsaved,
    Compare,
}

#[derive(Default)]
pub struct State {
    pub open: bool,
    tab: Tab,
    compare: Compare,
    /// The line whose Clone button was clicked, until the app takes it.
    pub wanted: Option<Source>,
}

/// The open save as the Characters tab and the sphere grid show it, with what waits outside of it.
pub struct Open {
    pub save: Save,
    pub counts: Counts,
}

impl State {
    pub fn show_unsaved(&mut self) {
        self.open = true;
        self.tab = Tab::Unsaved;
    }

    /// Forget the other save and what was found in it, once the window is closed.
    pub fn unload(&mut self) {
        self.compare = Compare::default();
        self.wanted = None;
    }

    /// Compare with a save that isn't in a file.
    #[cfg(test)]
    pub fn set_other(&mut self, save: Save) {
        self.tab = Tab::Compare;
        self.compare.other = Some(Other { path: PathBuf::new(), save, suspect: None });
    }

    /// The save the open one is being compared with.
    pub fn other(&self) -> Option<&Save> {
        self.compare.other.as_ref().filter(|_| self.tab == Tab::Compare).map(|o| &o.save)
    }
}

/// Give the open save one value of another one, as an edit like any other. Returns whether the save itself
/// changed: what is on the sphere grid waits there.
pub fn clone_value(what: Source, from: &Save, save: &mut Save, grid: &mut Pending, counts: &mut Counts) -> Result<bool, String> {
    let before = grid.applied(save)?;
    let (mut after, mut new_counts) = (before.clone(), counts.clone());
    copying::copy(what, from, &mut after, &mut new_counts)?;
    if let Source::Ability(ch, flag) = what {
        if let Some(a) = abilities::with_flag(flag) {
            let on = edit::character_flag(from, flag, ch)?;
            return Ok(before.buf != after.buf && characters::set_abilities(save, grid, &[ch], std::slice::from_ref(a), on));
        }
    }
    *counts = new_counts;
    let changed: Vec<usize> = (0..after.buf.len()).filter(|&i| after.buf[i] != before.buf[i]).collect();
    changed.iter().for_each(|&i| save.buf[i] = after.buf[i]);
    Ok(!changed.is_empty())
}

/// `open` is only needed while two saves are compared.
pub fn show(ui: &mut Ui, st: &mut State, s: &Session, unsaved: &Changes, open: Option<&Open>) {
    ui.horizontal(|ui| {
        // The same page tabs as in the Blitzball window.
        let mut page = |tab: Tab, name: String| ui.selectable_value(&mut st.tab, tab, RichText::new(name).size(15.0));
        let count: usize = unsaved.groups().iter().map(|(_, lines)| lines.len()).sum();
        page(Tab::File, tr("File").into());
        page(Tab::Unsaved, tr!("Unsaved changes ({n})", n = count));
        page(Tab::Compare, tr("Compare").into());
    });
    ui.separator();
    if st.tab == Tab::Compare {
        st.compare.header(ui, s, !unsaved.is_empty());
    }
    // One scroll position per tab.
    egui::ScrollArea::vertical().id_salt(st.tab as usize).auto_shrink([false; 2]).show(ui, |ui| match st.tab {
        Tab::File => file(ui, s),
        Tab::Unsaved if unsaved.is_empty() => {
            ui.label(RichText::new(tr("Nothing to save.")).color(MUTED));
        }
        Tab::Unsaved => changes_list(ui, unsaved, true, |_, _| {}),
        Tab::Compare => st.compare.list(ui, open, &mut st.wanted),
    });
}

/// What the file is, and how that was found out.
fn file(ui: &mut Ui, s: &Session) {
    let o = &s.opened;
    ui.label(tr!("Platform: {platform}", platform = o.platform.name()));
    ui.label(tr!("Layout: {layout}", layout = format!("{:?}", o.container.format)));
    if !o.platform.verified() {
        ui.colored_label(WARN, o.platform.verification_note());
    }
    ui.separator();
    ui.label(RichText::new(tr("Detection checks")).strong());
    for c in &o.detection.checks {
        let (m, col) = if c.ok { ("✔", OK) } else { ("–", MUTED) };
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(col, m);
            ui.label(tr!("{name}: {detail}", name = c.name, detail = c.detail));
        });
    }
    for w in &o.detection.warnings {
        ui.colored_label(WARN, w);
    }
}

/// The height a list may take before it scrolls by itself.
const LIST_HEIGHT: f32 = 280.0;

/// A titled list that can be folded. Learning everything makes thousands of lines, so a long list scrolls by
/// itself and only draws what is in view.
fn folding_list(ui: &mut Ui, title: &str, count: usize, unfolded: bool, row_height: f32, mut row: impl FnMut(&mut Ui, usize)) {
    egui::CollapsingHeader::new(RichText::new(format!("{title} ({count})")).strong()).id_salt((title, unfolded)).default_open(unfolded).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt(title).max_height(LIST_HEIGHT).min_scrolled_height(LIST_HEIGHT).auto_shrink([false, true]).show_rows(ui, row_height, count, |ui, rows| {
            for i in rows {
                row(ui, i);
            }
        });
    });
}

/// The app's font has no "→".
fn arrows(text: &str) -> String {
    text.replace('→', "➡")
}

/// `end` draws what belongs at the end of a line, and takes its room first.
fn changes_list(ui: &mut Ui, changes: &Changes, unfolded: bool, mut end: impl FnMut(&mut Ui, &Line)) {
    for (title, lines) in changes.groups() {
        let height = ui.text_style_height(&egui::TextStyle::Body);
        folding_list(ui, &title, lines.len(), unfolded, height, |ui, i| {
            let size = egui::vec2(ui.available_width(), height);
            ui.push_id(i, |ui| ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                end(ui, lines[i]);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| line(ui, lines[i]));
            }));
        });
    }
}

fn line(ui: &mut Ui, l: &Line) {
    let color = match l.sign {
        Sign::Up => OK,
        Sign::Down => cat::RED,
        Sign::Other => MUTED,
    };
    ui.add(egui::Label::new(RichText::new(format!("{} {}", l.sign.mark(), arrows(&l.text))).color(color)).truncate());
}

// ------------------------------------------------------------------ comparing two files

pub const CHOOSE: &str = msg!("Choose a save…");
pub const CLONE: &str = msg!("Clone");
/// The room for the button, and clear of the scroll bar.
const CLONE_WIDTH: f32 = 64.0;

/// The Clone button of a line. It only shows for the line under the pointer, or with the keyboard on it, so that the
/// list stays a list. A line the open save agrees with gets a check mark instead.
fn clone_button(ui: &mut Ui, what: Source, from: &Save, open: &Open, wanted: &mut Option<Source>) {
    let row = ui.max_rect();
    ui.allocate_ui_with_layout(egui::vec2(CLONE_WIDTH, row.height()), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(CLONE_WIDTH);
        ui.spacing_mut().interact_size.y = row.height();
        let mut new = open.save.clone();
        let copied = copying::copy(what, from, &mut new, &mut open.counts.clone());
        if copied.is_ok() && new.buf == open.save.buf {
            ui.label(RichText::new("✔").color(MUTED)).on_hover_text(tr("The open save has the other save's value."));
            return;
        }
        let id = ui.next_auto_id();
        if !ui.rect_contains_pointer(row) && !ui.memory(|m| m.has_focus(id)) {
            ui.set_opacity(0.0);
        }
        let r = ui.add_enabled(copied.is_ok(), egui::Button::new(tr(CLONE)).small());
        if r.gained_focus() {
            r.scroll_to_me(None);
        }
        let r = r.on_disabled_hover_text(copied.err().unwrap_or_default()).on_hover_ui(|ui| {
            ui.label(tr("Take the other save's value, as an unsaved change:"));
            for (title, lines) in changes::between(&open.save, &new, &[]).unwrap_or_default().groups() {
                ui.label(RichText::new(title).strong());
                lines.iter().for_each(|l| line(ui, l));
            }
        });
        if r.clicked() {
            *wanted = Some(what);
        }
    });
}

/// A comparison with more lines than this starts out folded, so that it reads as an overview.
const MOST_UNFOLDED: usize = 60;

/// The other file. It is only ever read.
struct Other {
    path: PathBuf,
    save: Save,
    /// Why it may be damaged.
    suspect: Option<String>,
}

/// One of the two files, as the header names it.
struct Side<'a> {
    path: &'a Path,
    save: &'a Save,
    open: bool,
}

impl Side<'_> {
    fn seconds(&self) -> u32 {
        misc::game_time(self.save)
    }

    fn name(&self) -> String {
        let name = self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if self.open { tr!("{name} (open)", name) } else { name }
    }

    fn label(&self, ui: &mut Ui) {
        ui.label(RichText::new(self.name()).strong()).on_hover_text(self.path.display().to_string());
        ui.label(RichText::new(clock(self.seconds())).color(MUTED)).on_hover_text(tr("Game time"));
    }
}

/// A comparison, and the two saves it was made from.
struct Made {
    before: Save,
    after: Save,
    result: Result<Comparison, String>,
}

#[derive(Default)]
struct Compare {
    other: Option<Other>,
    /// Why the file last chosen couldn't be read.
    error: Option<String>,
    /// Compare in the direction opposite to game time.
    swapped: bool,
    made: Option<Made>,
}

impl Compare {
    fn choose(&mut self, path: &Path) {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let read = std::fs::read(path).map_err(|e| e.to_string()).and_then(|raw| detect::open(raw, name, None));
        match read {
            Ok(o) => *self = Compare { other: Some(Other { path: path.to_path_buf(), save: o.save, suspect: o.detection.suspect }), ..Default::default() },
            Err(e) => self.error = Some(tr!("Could not read {path}: {why}", path = path.display(), why = e)),
        }
    }

    fn choose_button(&mut self, ui: &mut Ui, s: &Session) {
        if ui.button(tr(CHOOSE)).on_hover_text(tr("It is only read, never changed.")).clicked() {
            let beside = self.other.as_ref().map_or(&s.path, |o| &o.path);
            if let Some(p) = file_dialog(tr("Compare with"), beside.parent()).pick_file() {
                self.choose(&p);
            }
        }
    }

    /// Which files are compared, and the buttons.
    fn header(&mut self, ui: &mut Ui, s: &Session, unsaved: bool) {
        if self.other.is_none() {
            ui.label(tr("See what differs between the open file and another save."));
            ui.label(RichText::new(tr("To find out what a value does: save in the game, do one thing, save in another slot, and compare the two.")).color(MUTED));
        }
        let mut swap = false;
        if let Some(other) = &self.other {
            let (a, b) = (Side { path: &other.path, save: &other.save, open: false }, Side { path: &s.path, save: &s.on_disk, open: true });
            // From the earlier one to the later one, so that "+" is what was gained in between.
            let (from, to) = if (a.seconds() <= b.seconds()) != self.swapped { (a, b) } else { (b, a) };
            if self.made.as_ref().is_none_or(|m| m.before.buf != from.save.buf || m.after.buf != to.save.buf) {
                self.made = Some(Made { before: from.save.clone(), after: to.save.clone(), result: changes::compare(from.save, to.save) });
            }
            ui.horizontal_wrapped(|ui| {
                from.label(ui);
                ui.label(RichText::new("➡").color(ACCENT));
                to.label(ui);
            });
            if let Some(why) = &other.suspect {
                ui.colored_label(WARN, why);
            }
            // One line either way, so that the list doesn't move under the pointer after the first Clone.
            let hint = match (self.can_clone(), unsaved) {
                (true, false) => tr("Point at a stat, an item, a name and the like to clone it into the open save."),
                (true, true) => tr("This compares the files. ✔ marks what the open save has by now with your unsaved changes."),
                (false, true) => tr("This compares the files, so your unsaved changes aren't in it."),
                (false, false) => "",
            };
            if !hint.is_empty() {
                ui.add(egui::Label::new(RichText::new(hint).color(MUTED)).truncate());
            }
        }
        ui.horizontal_wrapped(|ui| {
            self.choose_button(ui, s);
            if let Some(Made { result: Ok(c), .. }) = &self.made {
                swap = ui.button(tr("Swap")).on_hover_text(tr("Compare in the other direction")).clicked();
                if ui.add_enabled(!c.is_empty(), egui::Button::new(tr("Copy list"))).on_hover_text(tr("Copy every difference as text")).clicked() {
                    ui.ctx().copy_text(c.text());
                }
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(WARN, e);
        }
        self.swapped ^= swap;
        ui.add_space(4.0);
    }

    /// Whether any line has a value that can be copied.
    fn can_clone(&self) -> bool {
        let Some(Ok(c)) = self.made.as_ref().map(|m| &m.result) else { return false };
        c.changes.groups().iter().any(|(_, lines)| lines.iter().any(|l| l.source.is_some()))
    }

    fn list(&self, ui: &mut Ui, open: Option<&Open>, wanted: &mut Option<Source>) {
        let c = match self.made.as_ref().map(|m| &m.result) {
            None => return,
            Some(Err(e)) => {
                ui.colored_label(WARN, e);
                return;
            }
            Some(Ok(c)) => c,
        };
        if c.is_empty() {
            ui.label(tr("These two saves are the same."));
            return;
        }
        let lines: usize = c.changes.groups().iter().map(|(_, lines)| lines.len()).sum();
        let unfolded = lines + c.unmapped.len() <= MOST_UNFOLDED;
        if !c.changes.is_empty() {
            card_fill_with_note(ui, tr("Differences"), &[], "", |ui| {
                changes_list(ui, &c.changes, unfolded, |ui, l| {
                    if let (Some(what), Some(other), Some(open)) = (l.source, &self.other, open) {
                        clone_button(ui, what, &other.save, open, wanted);
                    }
                });
            });
        }
        if !c.unmapped.is_empty() {
            card_fill_with_note(ui, tr("Unmapped values"), &[], tr("What the editor has no field for"), |ui| {
                let (named, unknown): (Vec<_>, Vec<_>) = c.unmapped.iter().partition(|r| !r.name().is_empty());
                for (title, rows) in [(tr(unmapped_view::HAS_IDEA), named), (tr(unmapped_view::NOBODY_KNOWS), unknown)] {
                    if !rows.is_empty() {
                        raw_list(ui, title, &rows, unfolded);
                    }
                }
            });
        }
    }
}

/// Addresses as Misc / Flags › Advanced shows them, the numbers, then what is known.
fn raw_list(ui: &mut Ui, title: &str, rows: &[&RawChange], unfolded: bool) {
    let height = ui.text_style_height(&egui::TextStyle::Body).max(ui.text_style_height(&egui::TextStyle::Monospace));
    let number = |r: &RawChange, v: u32| if r.value.is_some_and(|k| k.float) { r.text(v) } else { v.to_string() };
    let width = rows.iter().map(|r| number(r, r.old).len()).max().unwrap_or(0);
    folding_list(ui, title, rows.len(), unfolded, height, |ui, i| {
        let r = rows[i];
        let row = ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = height;
            ui.horizontal(|ui| {
                ui.allocate_ui(egui::vec2(unmapped_view::ADDRESS, height), |ui| {
                    ui.set_min_width(unmapped_view::ADDRESS);
                    ui.label(RichText::new(r.address()).monospace().size(12.0));
                });
                ui.label(RichText::new(format!("{:>width$} ➡ {}", number(r, r.old), number(r, r.new))).monospace().color(cat::TEXT));
                // One bit alone is most likely a switch.
                let mut about = vec![r.name().to_string()];
                if r.bits.count_ones() == 1 {
                    about.push(r.switches());
                }
                about.retain(|t| !t.is_empty());
                ui.add(egui::Label::new(RichText::new(about.join(" · ")).color(MUTED)).truncate());
            });
        });
        row.response.on_hover_ui(|ui| raw_tip(ui, r));
    });
}

fn raw_tip(ui: &mut Ui, r: &RawChange) {
    let name = if r.name().is_empty() { tr("Unknown value") } else { r.name() };
    ui.label(RichText::new(name).strong());
    ui.label(crate::widgets::offset_tip(r.offset, r.size));
    ui.label(format!("{} ➡ {}", r.text(r.old), r.text(r.new)));
    ui.label(r.switches());
    if let Some(v) = r.value.filter(|v| !v.note.is_empty()) {
        ui.label(RichText::new(&v.note).color(MUTED));
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Open the window at the comparison with `path`.
    pub fn compare_with(st: &mut State, path: &Path) {
        *st = State { open: true, tab: Tab::Compare, ..Default::default() };
        st.compare.choose(path);
    }

    /// Choose another file to compare with, as in the file dialog.
    pub fn choose(st: &mut State, path: &Path) {
        st.compare.choose(path);
    }

    pub fn result(st: &State) -> Option<&Comparison> {
        st.compare.made.as_ref()?.result.as_ref().ok()
    }

    /// Whether anything of the other save is in memory.
    pub fn loaded(st: &State) -> bool {
        let c = &st.compare;
        c.other.is_some() || c.made.is_some() || c.error.is_some()
    }

    pub fn error(st: &State) -> Option<&str> {
        st.compare.error.as_deref()
    }
}
