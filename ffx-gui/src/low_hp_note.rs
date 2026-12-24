//! The note under the ⚠ button when a save is opened with something that saving will correct.

use crate::warnings::OnSave;
use crate::widgets::REVIEW;
use eframe::egui::{self, RichText};
use ffx_core::save::Save;

/// A note under the ⚠ button, shown once when a save is opened with something in `OnSave`. It goes away by itself, or when it or the button is clicked.
pub struct Bubble {
    pub text: String,
    /// When it first showed, in egui's time.
    since: Option<f64>,
}

impl Bubble {
    const SECONDS: f64 = 20.0;

    pub fn new(save: &Save) -> Option<Bubble> {
        let notes: Vec<_> = OnSave::ALL.into_iter().filter_map(|fix| fix.note(save)).collect();
        (!notes.is_empty()).then(|| Bubble { text: notes.join("\n\n"), since: None })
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
