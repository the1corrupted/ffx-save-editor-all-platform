//! The Help window: how the editor behaves, one topic per tab or window, from `help.md`.

use crate::languages;
use crate::widgets::{self, ACCENT};
use eframe::egui::{self, Color32, RichText, Ui};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};

/// The topic shown when no save is open, by its title in the English help.
pub const FILES: &str = "Files and saving";

#[derive(Default)]
pub struct State {
    pub open: bool,
    topic: usize,
    cache: CommonMarkCache,
}

impl State {
    /// Open the window at `topic`, or close it if it's open. Topics go by their titles in the English help.
    pub fn toggle(&mut self, topic: &str) {
        self.open = !self.open;
        self.topic = split_topics(ENGLISH).position(|(title, _)| title == topic).unwrap_or(0);
    }
}

pub const ENGLISH: &str = include_str!("help.md");

/// Each `# ` heading of the help with the text under it. Deeper headings stay in the text. Every language has the same
/// topics in the same order.
fn topics() -> impl Iterator<Item = (&'static str, &'static str)> {
    split_topics(languages::help())
}

/// The titles of the topics in the English help.
#[cfg(test)]
pub fn titles() -> impl Iterator<Item = &'static str> {
    split_topics(ENGLISH).map(|(title, _)| title)
}

fn split_topics(md: &str) -> impl Iterator<Item = (&str, &str)> {
    md.trim_start().trim_start_matches("# ").split("\n# ").filter_map(|t| t.split_once('\n')).map(|(title, text)| (title.trim(), text.trim()))
}

/// A top-level bullet point without its "- ", or any other Markdown between two of them.
#[derive(Debug, PartialEq)]
struct Block {
    bullet: bool,
    md: String,
}

/// Split a topic at its top-level bullets, which the window spaces out itself. A bullet keeps the
/// indented lines under it (more text, nested lists); the rest goes to the renderer as it is.
fn blocks(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let (mut fenced, mut after_blank) = (false, true);
    for line in text.lines() {
        let in_bullet = out.last().is_some_and(|b| b.bullet);
        let point = line.strip_prefix("- ").filter(|_| !fenced);
        let leaves_bullet = in_bullet && !line.trim().is_empty() && !line.starts_with(' ') && (after_blank || line.starts_with('#'));
        if point.is_some() || leaves_bullet || out.is_empty() {
            out.push(Block { bullet: point.is_some(), md: point.unwrap_or(line).to_string() });
        } else if let Some(b) = out.last_mut() {
            b.md.push('\n');
            b.md.push_str(if b.bullet { line.strip_prefix("  ").unwrap_or(line) } else { line });
        }
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        after_blank = line.trim().is_empty();
    }
    for b in &mut out {
        b.md.truncate(b.md.trim_end().len());
    }
    out
}

pub fn show(ui: &mut Ui, st: &mut State) {
    egui::SidePanel::left("help_topics").resizable(false).exact_width(150.0).show_inside(ui, |ui| {
        ui.add_space(4.0);
        ui.with_layout(egui::Layout::top_down_justified(egui::Align::Min), |ui| {
            for (i, (title, _)) in topics().enumerate() {
                ui.selectable_value(&mut st.topic, i, title);
            }
        });
    });
    egui::CentralPanel::default().show_inside(ui, |ui| {
        let Some((title, text)) = topics().nth(st.topic) else { return };
        ui.label(RichText::new(title).heading().color(ACCENT));
        ui.add_space(6.0);
        // One scroll position per topic, so a new topic starts at its top.
        egui::ScrollArea::vertical().id_salt(st.topic).auto_shrink([false; 2]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            // Brighter than the default grey.
            ui.visuals_mut().widgets.noninteractive.fg_stroke.color = Color32::from_gray(200);
            for b in blocks(text) {
                if !b.bullet {
                    CommonMarkViewer::new().show(ui, &mut st.cache, &widgets::two_headings(&b.md));
                    continue;
                }
                ui.horizontal_top(|ui| {
                    if !b.md.contains('\n') {
                        // The same line height for short and wrapped points.
                        ui.spacing_mut().interact_size.y = 0.0;
                    }
                    ui.label("•");
                    ui.vertical(|ui| CommonMarkViewer::new().show(ui, &mut st.cache, &widgets::two_headings(&b.md)));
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
        assert!(topics().all(|(_, text)| !text.is_empty()));
    }

    #[test]
    fn sub_headings_stay_in_their_topic() {
        let t: Vec<_> = split_topics("# A\n\n## Part\n\ntext\n\n# B\n\n- b\n").collect();
        assert_eq!(t, [("A", "## Part\n\ntext"), ("B", "- b")]);
    }

    #[test]
    fn bullets_keep_what_belongs_to_them() {
        let b = |bullet, md: &str| Block { bullet, md: md.into() };
        let md = "Intro\n\n- one\n  more\n  - nested\n- two\n\n## Part\n\n1. first\n2. second\n\n```\n- code\n```\n";
        assert_eq!(blocks(md), [b(false, "Intro"), b(true, "one\nmore\n- nested"), b(true, "two"), b(false, "## Part\n\n1. first\n2. second\n\n```\n- code\n```")]);
    }
}
