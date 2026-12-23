//! The note under the ⚠ button when a save is opened with something that saving will correct.

use crate::warnings;
use crate::widgets::REVIEW;
use eframe::egui::{self, RichText};
use ffx_core::edit::{self, WrongGauge};
use ffx_core::overdrives::{self, Missing};
use ffx_core::save::Save;
use ffx_core::stat_caps::{self, Mismatch};
use ffx_core::translate::tr;

/// A note under the ⚠ button, shown once when a save is opened with someone's HP or MP over
/// or under the maximum, with a wrong overdrive gauge, or without an overdrive that is always on. It goes away by itself, or when it or the button is clicked.
pub struct Bubble {
    pub text: String,
    /// When it first showed, in egui's time.
    since: Option<f64>,
}

impl Bubble {
    const SECONDS: f64 = 20.0;

    pub fn new(save: &Save) -> Option<Bubble> {
        let notes: Vec<_> = [Self::text(&stat_caps::mismatched(save)), Self::gauges(&edit::wrong_gauges(save)), Self::overdrives(&overdrives::missing(save))].into_iter().flatten().collect();
        (!notes.is_empty()).then(|| Bubble { text: notes.join("\n\n"), since: None })
    }

    fn text(off: &[Mismatch]) -> Option<String> {
        Some(tr!("{problem}. Saving or exporting this will restore them to their maximum values.", problem = warnings::hp_mp_text(off)?))
    }

    fn gauges(wrong: &[WrongGauge]) -> Option<String> {
        Some(tr!("{problem}. Saving or exporting this will correct them to known safe values.", problem = warnings::gauge_text(wrong)?))
    }

    fn overdrives(missing: &[Missing]) -> Option<String> {
        Some(tr!("{problem}. Saving or exporting this will turn it back on.", problem = warnings::overdrive_text(missing)?))
    }

    /// Draw it with its tip on `target`. Returns true once it is over.
    pub fn show(&mut self, ctx: &egui::Context, target: egui::Rect) -> bool {
        let now = ctx.input(|i| i.time);
        let age = now - *self.since.get_or_insert(now);
        if age >= Self::SECONDS {
            return true;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(Self::SECONDS - age));
        let tip = target.center_bottom() + egui::vec2(0.0, 2.0);
        let fill = ctx.style().visuals.window_fill;
        let area = egui::Area::new("low_hp".into()).order(egui::Order::Foreground).sense(egui::Sense::click()).pivot(egui::Align2::CENTER_TOP).fixed_pos(tip + egui::vec2(0.0, 7.0)).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(fill).stroke(egui::Stroke::new(1.0_f32, REVIEW)).show(ui, |ui| {
                ui.set_max_width(360.0);
                ui.add(egui::Label::new(RichText::new(&self.text).color(REVIEW)).selectable(false).wrap());
            });
            let base = tip.y + 8.0;
            let (left, right) = (egui::pos2(tip.x - 7.0, base), egui::pos2(tip.x + 7.0, base));
            let p = ui.ctx().layer_painter(ui.layer_id());
            p.add(egui::Shape::convex_polygon(vec![tip, right, left], fill, egui::Stroke::NONE));
            p.line_segment([left, tip], egui::Stroke::new(1.0_f32, REVIEW));
            p.line_segment([tip, right], egui::Stroke::new(1.0_f32, REVIEW));
        });
        area.response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bubble_fits_the_case() {
        let m = |ch, hp, mp, over| Mismatch { ch, hp, mp, over };
        let first = |off: &[Mismatch]| Bubble::text(off).map(|t| t.split(". ").next().unwrap().to_string());
        assert_eq!(first(&[]), None);
        assert_eq!(first(&[m(0, true, false, false), m(5, true, false, false)]).unwrap(), "Tidus and Lulu are low on HP");
        assert_eq!(first(&[m(1, true, false, false), m(0, false, true, false), m(5, true, false, false)]).unwrap(), "Yuna, Tidus and Lulu are low on HP and MP");
        assert_eq!(first(&[m(0, false, true, true)]).unwrap(), "Tidus has MP that doesn't match the maximum");
        let all: Vec<_> = (0..7).map(|c| m(c, true, true, c == 3)).collect();
        assert_eq!(first(&all).unwrap(), "Tidus, Yuna and 5 others have HP and MP that don't match the maximum");
    }
}
