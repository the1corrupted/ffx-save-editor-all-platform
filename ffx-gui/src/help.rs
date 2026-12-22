//! The Help window: how the editor behaves, one topic per tab or window, from `help.md`.

use crate::widgets::ACCENT;
use eframe::egui::{self, Color32, RichText, Ui};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

/// The topic shown when no save is open.
pub const FILES: &str = "Files and saving";

pub struct State {
    pub open: bool,
    topic: &'static str,
    cache: CommonMarkCache,
}

impl Default for State {
    fn default() -> Self {
        State { open: false, topic: FILES, cache: Default::default() }
    }
}

impl State {
    /// Open the window at `topic`, or close it if it's open.
    pub fn toggle(&mut self, topic: &'static str) {
        self.open = !self.open;
        self.topic = topic;
    }
}

/// Each `# ` heading in `help.md` with the text under it.
fn topics() -> impl Iterator<Item = (&'static str, &'static str)> {
    include_str!("help.md").split("# ").skip(1).filter_map(|t| t.split_once('\n')).map(|(title, text)| (title.trim(), text.trim()))
}

pub fn show(ui: &mut Ui, st: &mut State) {
    egui::SidePanel::left("help_topics").resizable(false).exact_width(150.0).show_inside(ui, |ui| {
        ui.add_space(4.0);
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            for (title, _) in topics() {
                ui.selectable_value(&mut st.topic, title, title);
            }
        });
    });
    egui::CentralPanel::default().show_inside(ui, |ui| {
        let Some((title, text)) = topics().find(|(t, _)| *t == st.topic) else { return };
        ui.label(RichText::new(title).strong().size(18.0).color(ACCENT));
        ui.add_space(6.0);
        // One scroll position per topic, so a new topic starts at its top.
        egui::ScrollArea::vertical().id_salt(title).auto_shrink([false; 2]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            // Brighter than the default grey, and the same line height for short and wrapped points.
            ui.visuals_mut().widgets.noninteractive.fg_stroke.color = Color32::from_gray(200);
            ui.spacing_mut().interact_size.y = 0.0;
            for point in text.lines() {
                ui.horizontal_top(|ui| {
                    ui.label("•");
                    ui.vertical(|ui| CommonMarkViewer::new().show(ui, &mut st.cache, point.trim_start_matches("- ")));
                });
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tab_has_a_topic() {
        let titles: Vec<_> = topics().map(|(t, _)| t).collect();
        for tab in crate::Tab::ALL {
            assert!(titles.contains(&tab.name()), "no help for {}", tab.name());
        }
        assert_eq!(titles[0], FILES);
        // Each line is drawn as its own point.
        assert!(topics().all(|(_, text)| text.lines().all(|l| l.starts_with("- "))));
    }
}
