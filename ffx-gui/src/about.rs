//! The About window's text: the third-party notices (Markdown) and the Apache-2.0 licence
//! (plain text with hard line breaks), shown as formatted text rather than raw source.

use crate::widgets;
use eframe::egui::{self, RichText, Ui};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use ffx_core::translate::tr;

const REPO: &str = "https://github.com/the1corrupted/ffx-save-editor-all-platform";

/// The notices with links to repository files pointed at GitHub, since the window has no
/// files to open, and tables turned into lists, since table cells don't wrap and the long
/// rows would run off the side of the window.
fn notices() -> String {
    let md = include_str!("../../THIRD_PARTY_NOTICES.md").replace("](LICENSE)", &format!("]({REPO}/blob/main/LICENSE)"));
    widgets::two_headings(&tables_to_lists(&md))
}

/// Rewrite each Markdown table as a bullet list: the first cell in bold, then each other cell
/// on its own line after its column's header.
fn tables_to_lists(md: &str) -> String {
    let cells = |l: &str| l.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect::<Vec<_>>();
    let mut out = String::new();
    let mut header: Option<Vec<String>> = None;
    for line in md.lines() {
        if !line.trim_start().starts_with('|') {
            header = None;
            out.push_str(line);
            out.push('\n');
            continue;
        }
        let row = cells(line);
        if row.iter().all(|c| c.chars().all(|ch| ch == '-' || ch == ':')) {
            continue; // the |---|---| rule
        }
        match &header {
            None => header = Some(row),
            Some(h) => {
                out.push_str(&format!("- **{}**", row[0]));
                for (name, cell) in h.iter().zip(&row).skip(1) {
                    out.push_str(&format!("  \n  *{name}:* {cell}"));
                }
                out.push('\n');
            }
        }
    }
    out
}

#[derive(Default)]
pub struct State {
    cache: CommonMarkCache,
    notices: Option<String>,
}

pub fn show(ui: &mut Ui, st: &mut State) {
    ui.label(RichText::new(concat!("FFX Save Editor ", env!("CARGO_PKG_VERSION"))).heading().strong());
    ui.hyperlink(REPO);
    ui.separator();
    egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
        let text = st.notices.get_or_insert_with(notices);
        CommonMarkViewer::new().show(ui, &mut st.cache, text);
        ui.add_space(12.0);
        ui.separator();
        ui.heading(tr("Licence"));
        licence(ui, include_str!("../../LICENSE"));
    });
}

/// Show plain licence text as wrapped paragraphs: lines inside a paragraph are joined, the
/// centred title lines stay as headings, and indented paragraphs keep a small indent.
fn licence(ui: &mut Ui, text: &str) {
    for para in text.split("\n\n") {
        let lines: Vec<&str> = para.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(first) = lines.first() else { continue };
        let indent = first.len() - first.trim_start().len();
        if indent > 12 {
            // The centred title block at the top.
            for l in &lines {
                ui.vertical_centered(|ui| ui.label(RichText::new(l.trim()).strong()));
            }
            continue;
        }
        let joined = lines.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
        let heading = lines.len() == 1 && (joined.ends_with('.') && joined.len() < 40 || joined == joined.to_uppercase());
        ui.add_space(4.0);
        let label = if heading { RichText::new(joined).strong() } else { RichText::new(joined) };
        if indent > 0 && !heading {
            ui.indent(first.as_ptr(), |ui| ui.label(label));
        } else {
            ui.label(label);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_become_lists() {
        let md = "Intro\n\n| A | B |\n|---|---|\n| one | `x` |\n| two | y |\n\nAfter\n";
        assert_eq!(tables_to_lists(md), "Intro\n\n- **one**  \n  *B:* `x`\n- **two**  \n  *B:* y\n\nAfter\n");
        assert!(!notices().lines().any(|l| l.starts_with('|')));
    }
}
