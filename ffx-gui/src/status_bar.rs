//! The bar at the bottom: the last message, and what a save would change.

use crate::widgets::{ACCENT, MUTED, WARN};
use crate::{characters, App};
use eframe::egui::{self, RichText};
use ffx_core::changes::Changes;
use ffx_core::translate::tr;

impl App {
    /// Draw the bar. A click on the changes opens the full list.
    pub fn status_bar(&mut self, ui: &mut egui::Ui, changes: &Changes) {
        if let Some(why) = ui.data_mut(|d| d.remove_temp::<String>(failed_edit())) {
            self.status = tr!("Could not make that change: {why}", why);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(tr("Saving applies the Editor stamp")).small().color(MUTED));
            if !changes.is_empty() && !self.status.is_empty() {
                // Up to half of the room, so a failed save shows however much has changed.
                status_line(ui, &self.status, ui.available_width() / 2.0);
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if changes.is_empty() {
                    status_line(ui, &self.status, ui.available_width());
                } else if changes_line(ui, changes) {
                    self.details.show_unsaved();
                }
            });
        });
    }

    /// Everything a save would change, for the bar at the bottom.
    pub fn changes(&self) -> Changes {
        let Some(s) = self.session.as_ref().filter(|_| self.unsaved()) else { return Changes::default() };
        let mut after = self.sphere.pending.shown(&s.opened.save);
        characters::commit_name(&self.chars, &mut after);
        s.changes(&after).unwrap_or_default()
    }

    /// Forget the status message once something else is changed, to leave the bar to the unsaved changes.
    pub fn drop_old_status(&mut self, changes: &Changes) {
        if self.status != self.status_seen.0 {
            self.status_seen = (self.status.clone(), changes.clone());
        } else if !changes.is_empty() && *changes != self.status_seen.1 {
            self.status.clear();
            self.status_seen = Default::default();
        }
    }
}

/// Where an edit that failed waits for the bar.
fn failed_edit() -> egui::Id {
    egui::Id::unique("failed edit")
}

/// For the edits behind fields and buttons. What can't work is mostly not offered, so an error here is rare, but a click
/// that does nothing should say why.
pub trait OrTell<T> {
    /// The value, or `None` after passing the error on to the bar at the bottom.
    fn or_tell(self, ctx: &egui::Context) -> Option<T>;
}

impl<T> OrTell<T> for Result<T, String> {
    fn or_tell(self, ctx: &egui::Context) -> Option<T> {
        self.map_err(|why| {
            ctx.data_mut(|d| d.insert_temp(failed_edit(), why));
            // The bar may be drawn already, and in another window.
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        })
        .ok()
    }
}

/// How many changes of one kind the bar at the bottom names on hover.
const NAMED_ON_HOVER: usize = 12;

/// What a save would change, on one line, cut off where the room ends. Returns true when clicked.
fn changes_line(ui: &mut egui::Ui, changes: &Changes) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Unsaved:")).color(WARN));
        let text = egui::WidgetText::from(changes.text()).into_galley(ui, Some(egui::TextWrapMode::Truncate), ui.available_width(), egui::TextStyle::Body);
        let r = ui.add(egui::Label::new(text).selectable(false).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
        r.on_hover_ui(|ui| {
            ui.set_max_width(560.0);
            for (area, names) in changes.names(NAMED_ON_HOVER) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(area).strong());
                    ui.label(RichText::new(names).color(MUTED));
                });
            }
            ui.label(RichText::new(tr("Click for the full list.")).small().color(ACCENT));
        })
        .clicked()
    })
    .inner
}

/// The status message on one line. One that doesn't fit loses its middle, which is where a long path
/// sits, and shows in full on hover.
fn status_line(ui: &mut egui::Ui, status: &str, room: f32) {
    let font = egui::TextStyle::Small.resolve(ui.style());
    let shown = elide_middle(status, |t| ui.fonts_mut(|f| f.layout_no_wrap(t.to_string(), font.clone(), MUTED).size().x) <= room);
    let r = ui.label(RichText::new(&shown).small());
    if shown != status {
        r.on_hover_text(status);
    }
}

/// `text`, or as much of its start and end as `fits`, with "…" between them.
fn elide_middle(text: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(text) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let keep = |n: usize| -> String {
        let end = chars.len() - n / 2;
        chars[..n - n / 2].iter().chain(&['…']).chain(&chars[end..]).collect()
    };
    let (mut lo, mut hi) = (0, chars.len());
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if fits(&keep(mid)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    keep(lo)
}

#[cfg(test)]
#[path = "../tests/unit/status_bar.rs"]
mod tests;
