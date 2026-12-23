//! Misc / Flags › Advanced › Unmapped values: the values no other part of the editor covers. It is a few clicks
//! away on purpose, behind a note that nobody fully knows what they do.

use crate::widgets::{self, list_row, ACCENT, MUTED, OK, REVIEW, WARN};
use eframe::egui::{self, Align, Color32, DragValue, Layout, RichText, Ui};
use ffx_core::save::Save;
use ffx_core::translate::{msg, thousands, tr};
use ffx_core::unmapped::{self, Sure, Value, GROUPS};

#[derive(Default, PartialEq)]
enum Step {
    #[default]
    Closed,
    /// The note is on screen.
    Asking,
    Open,
}

#[derive(Default)]
pub struct State {
    step: Step,
    /// Index into `GROUPS`.
    group: Option<usize>,
    search: String,
    hide_zeros: bool,
}

impl State {
    pub fn is_open(&self) -> bool {
        self.step == Step::Open
    }

    #[cfg(test)]
    pub fn find(&mut self, search: &str) {
        self.search = search.into();
    }
}

/// The section at the bottom of the Misc / Flags tab, and the note its button brings up.
pub fn advanced(ui: &mut Ui, st: &mut State) {
    let section = egui::CollapsingHeader::new(tr("Advanced")).show(ui, |ui| {
        ui.label(RichText::new(tr("Raw values from the save that have no field of their own yet.")).color(MUTED));
        if ui.button(tr("Unmapped values…")).clicked() {
            st.step = Step::Asking;
        }
    });
    // It is the last thing on the tab, so keep it in sight while it slides open.
    if let Some(body) = section.body_response.filter(|_| section.openness < 1.0) {
        body.scroll_to_me(Some(Align::Max));
    }
    if st.step != Step::Asking {
        return;
    }
    widgets::dialog(ui.ctx(), tr("We only kind of know what these do"), |ui| {
        ui.set_max_width(440.0);
        ui.label(
            tr("These are raw values from the save. Some have a name from the game's scripts, some are guesses, and for most nobody knows what they do.\n\n\
             A wrong one can break quests, lock you out of places or stop the save from loading. Use Save As to try a change on a copy.\n\n\
             Nothing is written until you save. Until then, Revert undoes everything since the last save."),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(tr("I understand, show them")).clicked() {
                *st = State { step: Step::Open, ..Default::default() };
            }
            if ui.button(tr("Cancel")).clicked() {
                st.step = Step::Closed;
            }
        });
    });
}

fn color(s: Sure) -> Color32 {
    match s {
        Sure::Partly => OK,
        Sure::Guess => WARN,
        Sure::Unknown => REVIEW,
    }
}

/// The whole view, in place of the Misc / Flags tab. Returns true if the save was changed.
pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(tr("⏴ Back")).on_hover_text(tr("Back to Misc / Flags")).clicked() {
            st.step = Step::Closed;
        }
        ui.label(RichText::new(tr("Unmapped values")).strong().size(15.0).color(ACCENT));
        ui.label(RichText::new(tr("We only kind of know what these do.")).color(WARN));
    });
    ui.add_space(6.0);
    egui::SidePanel::left("unmapped_groups").resizable(false).exact_width(220.0).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| groups(ui, st));
    });
    egui::CentralPanel::default().show_inside(ui, |ui| match st.group {
        Some(g) => table(ui, st, g, save),
        None => {
            ui.label(RichText::new(tr("Pick a group on the left.")).color(MUTED));
            false
        }
    })
    .inner
}

/// The two kinds of values. Details › Compare sorts them the same way.
pub const HAS_IDEA: &str = msg!("Someone has an idea");
pub const NOBODY_KNOWS: &str = msg!("Nobody knows");

fn groups(ui: &mut Ui, st: &mut State) {
    for (title, unknown) in [(tr(HAS_IDEA), false), (tr(NOBODY_KNOWS), true)] {
        ui.label(RichText::new(title).small().strong().color(MUTED));
        for (i, g) in GROUPS.iter().enumerate().filter(|(_, g)| g.is_unknown() == unknown) {
            let count = unmapped::values().iter().filter(|v| v.group == i).count();
            ui.push_id(i, |ui| {
                ui.set_max_height(ui.spacing().interact_size.y);
                if list_row(ui, st.group == Some(i), format!("{} ({count})", tr(g.title))).clicked() {
                    st.group = Some(i);
                }
            });
        }
        ui.add_space(8.0);
    }
}

/// Whether a value fits the search: part of its name or note, or an address inside it, in decimal or as 0x….
fn matches(v: &Value, search: &str) -> bool {
    let q = search.trim().to_lowercase();
    let address = q.strip_prefix("0x").map_or_else(|| q.parse().ok(), |h| usize::from_str_radix(h, 16).ok());
    match address {
        Some(a) => (v.offset..v.offset + v.size).contains(&a),
        None => [&v.name, &v.note].iter().any(|t| t.to_lowercase().contains(&q)),
    }
}

pub const ADDRESS: f32 = 104.0;
const NUMBER: f32 = 92.0;
const BIT: f32 = 24.0;
const SURE: f32 = 116.0;

fn cell<R>(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    let layout = Layout::left_to_right(Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_size(size);
        add(ui)
    })
    .inner
}

fn table(ui: &mut Ui, st: &mut State, group: usize, save: &mut Save) -> bool {
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut st.search).hint_text(tr("Search every group: name, 697 or 0x2B9")).desired_width(270.0));
        ui.checkbox(&mut st.hide_zeros, tr("Hide values that are 0"));
    });
    let in_view = |v: &Value| if st.search.trim().is_empty() { v.group == group } else { matches(v, &st.search) };
    let rows: Vec<&Value> = unmapped::values().iter().filter(|v| in_view(v) && !(st.hide_zeros && v.read(save) == 0)).collect();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        for (width, title) in [(ADDRESS, tr("Address")), (NUMBER, tr("Decimal")), (NUMBER, tr("Hex")), (8.0 * BIT, tr("Bits 7 to 0")), (SURE, tr("How sure")), (0.0, tr("What we think it is"))] {
            cell(ui, width, |ui| ui.label(RichText::new(title).small().strong().color(MUTED)));
        }
    });
    ui.separator();
    if rows.is_empty() {
        ui.label(RichText::new(tr("Nothing here fits.")).color(MUTED));
        return false;
    }
    let mut dirty = false;
    let height = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().id_salt(group).auto_shrink([false; 2]).show_rows(ui, height, rows.len(), |ui, shown| {
        for v in &rows[shown] {
            ui.push_id(v.offset, |ui| dirty |= row(ui, v, save));
        }
    });
    dirty
}

const SHARED: &str = msg!("Some of its bits have a field elsewhere in the editor, so only the other bits can be changed here.");

fn row(ui: &mut Ui, v: &Value, save: &mut Save) -> bool {
    let old = v.read(save);
    let mut new = old;
    let tip = widgets::offset_tip(v.offset, v.size);
    ui.horizontal(|ui| {
        cell(ui, ADDRESS, |ui| ui.label(RichText::new(v.address()).monospace().size(12.0)).on_hover_text(&tip));
        let width = 2 * v.size;
        cell(ui, NUMBER, |ui| {
            if v.mapped != 0 {
                ui.label(old.to_string()).on_hover_text(tr(SHARED));
            } else if v.float {
                let mut f = f32::from_bits(old);
                if ui.add(DragValue::new(&mut f).speed(0.1)).on_hover_text(&tip).changed() {
                    new = f.to_bits();
                }
            } else if ui.add(DragValue::new(&mut new).range(0..=v.max())).on_hover_text(format!("{tip}\n{}", tr!("max {max}", max = thousands(v.max())))).changed() {
                new = new.min(v.max());
            }
        });
        cell(ui, NUMBER, |ui| {
            if v.mapped != 0 {
                ui.label(format!("0x{old:0width$X}")).on_hover_text(tr(SHARED));
            } else {
                let mut hex = new;
                if ui.add(DragValue::new(&mut hex).range(0..=v.max()).hexadecimal(width, false, true).prefix("0x")).on_hover_text(&tip).changed() {
                    new = hex;
                }
            }
        });
        cell(ui, 8.0 * BIT, |ui| {
            if v.size > 1 {
                return;
            }
            ui.spacing_mut().item_spacing.x = 0.0;
            for bit in (0..8).rev() {
                cell(ui, BIT, |ui| {
                    let mut on = old >> bit & 1 == 1;
                    let mapped = v.mapped >> bit & 1 == 1;
                    let r = ui.add_enabled(!mapped, egui::Checkbox::without_text(&mut on));
                    let r = r.on_hover_text(widgets::bit_tip(v.offset, bit)).on_disabled_hover_text(tr("This bit has a field elsewhere in the editor."));
                    if r.changed() {
                        new ^= 1 << bit;
                    }
                });
            }
        });
        cell(ui, SURE, |ui| ui.label(RichText::new(v.sure.name()).color(color(v.sure))));
        let text = match (v.name.is_empty(), v.note.is_empty()) {
            (true, true) => RichText::new(tr("No idea")).color(MUTED),
            (true, false) => RichText::new(&v.note).color(MUTED),
            (false, _) => RichText::new(&v.name),
        };
        ui.add(egui::Label::new(text).truncate());
        if !v.name.is_empty() && !v.note.is_empty() {
            ui.add(egui::Label::new(RichText::new(&v.note).small().color(MUTED)).truncate());
        }
    });
    new != old && v.write(save, new).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_finds_names_and_addresses() {
        let v = unmapped::at(3196).unwrap();
        for q in ["", "chocobo", "3196", "3199", "0xC7C", " 0xc7f "] {
            assert!(matches(v, q), "{q}");
        }
        for q in ["3195", "3200", "0xC80", "0x", "moonflow"] {
            assert!(!matches(v, q), "{q}");
        }
        assert!(matches(unmapped::at(17485).unwrap(), "dingo"), "its note");
        assert!(!matches(unmapped::at(14668 + 696).unwrap(), "697"), "a number in the name is not an address");
    }

    /// Drawing a group changes nothing.
    #[test]
    fn drawing_every_group_leaves_the_save_untouched() {
        let mut save = crate::fixtures::save(crate::fixtures::LATER);
        let before = save.buf.clone();
        let ctx = egui::Context::default();
        let mut st = State { step: Step::Open, ..Default::default() };
        for g in 0..GROUPS.len() {
            st.group = Some(g);
            for _ in 0..2 {
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| assert!(!show(ui, &mut st, &mut save)));
                });
            }
        }
        assert!(save.buf == before);
    }
}
