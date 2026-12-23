//! The bar at the bottom: the last message, and what a save would change.

use crate::widgets::{ACCENT, MUTED, WARN};
use crate::{characters, App};
use eframe::egui::{self, RichText};
use ffx_core::changes::Changes;
use ffx_core::translate::tr;

impl App {
    /// Draw the bar. A click on the changes opens the full list.
    pub fn status_bar(&mut self, ui: &mut egui::Ui, changes: &Changes) {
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

/// How many changes of one kind the bar at the bottom names on hover.
const NAMED_ON_HOVER: usize = 12;

/// What a save would change, on one line, cut off where the room ends. Returns true when clicked.
fn changes_line(ui: &mut egui::Ui, changes: &Changes) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Unsaved:")).strong().color(WARN));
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
    let shown = elide_middle(status, |t| ui.fonts(|f| f.layout_no_wrap(t.to_string(), font.clone(), MUTED).size().x) <= room);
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
mod tests {
    use super::*;
    use crate::fixtures;

    /// A long status keeps its start and end, whatever the characters in the path.
    #[test]
    fn a_long_status_loses_its_middle() {
        let within = |n: usize| move |t: &str| t.chars().count() <= n;
        assert_eq!(elide_middle("Opened ffx_012", within(14)), "Opened ffx_012");
        assert_eq!(elide_middle("Opened /a/long/path/ffx_012", within(14)), "Opened …fx_012");
        assert_eq!(elide_middle("ééééゲーム", within(4)), "éé…ム");
        assert_eq!(elide_middle("abc", within(0)), "…");
        assert_eq!(elide_middle("", within(0)), "");
    }

    /// A message stays beside the unsaved changes until the next edit, and the same one can come back.
    #[test]
    fn a_status_message_lasts_until_the_next_edit() {
        let (a, b) = (fixtures::save(fixtures::LATER), fixtures::save(fixtures::EARLY));
        let changes = ffx_core::changes::between(&a, &b, &[]).unwrap();
        let mut app = App::empty();
        for _ in 0..2 {
            app.status = "Save failed".into();
            app.drop_old_status(&Changes::default());
            app.drop_old_status(&Changes::default());
            assert_eq!(app.status, "Save failed");
            app.drop_old_status(&changes);
            assert_eq!(app.status, "");
        }
        app.status = "Save failed".into();
        app.drop_old_status(&changes);
        app.drop_old_status(&changes);
        assert_eq!(app.status, "Save failed");
    }
}
