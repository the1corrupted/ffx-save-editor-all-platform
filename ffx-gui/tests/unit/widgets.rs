//! Tests of `ffx-gui/src/widgets.rs`.

use eframe::egui::epaint::text::ByteRangeExt;
use super::*;
use crate::tests::app::{button, draw, key};
use eframe::egui::{pos2, vec2, Event, Key, Modifiers, Pos2};

#[test]
fn markdown_headings_keep_to_the_font_sizes() {
    assert_eq!(two_headings("# A\n\n## B\ntext # c\n\n### C\n- d"), "# A\n\n# B\ntext # c\n\n**C**\n- d");
}

/// The second copy of a menu heading is what makes it bold, so it has to be whole pixels away from the first.
#[test]
fn menu_headings_are_drawn_twice_a_pixel_apart() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let ctx = egui::Context::default();
        ctx.set_pixels_per_point(scale);
        let heading = || draw(&ctx, vec2(200.0, 100.0), vec![], |ui| menu_heading(ui, "New game"));
        heading();
        let at: Vec<f32> = heading().shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.pos.x * scale) } else { None }).collect();
        assert_eq!(at.len(), 2, "at {scale}");
        let apart = at[1] - at[0];
        assert!(apart > 0.99 && (apart - apart.round()).abs() < 0.01, "{apart} pixels at {scale}");
    }
}

/// Gil above what can be entered, but not above what the game allows, looks like any other number and stays until it is edited.
#[test]
fn high_gil_is_no_warning() {
    let show = |value: u32, typed: Option<&str>| {
        let ctx = egui::Context::default();
        let (mut new, mut warned, mut at) = (None, false, Pos2::ZERO);
        for step in 0..5 {
            let events = match (step, typed) {
                (1, Some(_)) => vec![Event::PointerMoved(at), button(at, true)],
                (2, Some(_)) => vec![button(at, false)],
                (3, Some(text)) => vec![Event::Text(text.into())],
                (4, Some(_)) => key(Modifiers::NONE, Key::Enter).into(),
                _ => vec![],
            };
            let out = draw(&ctx, vec2(400.0, 100.0), events, |ui| {
                at = ui.cursor().min + vec2(8.0, 8.0);
                new = new.or(amount(ui, value, 99_999_999, 999_999_999, 0));
            });
            warned |= out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.override_text_color == Some(WARN) || t.galley.job.sections.iter().any(|s| s.format.color == WARN)));
        }
        (new, warned)
    };
    assert_eq!(show(999_982_003, None), (None, false));
    assert_eq!(show(1_000_000_000, None), (None, true));
    assert_eq!(show(999_982_003, Some("500,000,000")), (Some(99_999_999), false));
    assert_eq!(show(999_982_003, Some("")), (None, false), "a click alone leaves it");
    assert_eq!(show(5, Some("1234567")), (Some(1_234_567), false));
}

/// Clicking a list row far from its text, near the right edge of its cell, still selects it.
#[test]
fn list_rows_are_clickable_across_their_cell() {
    let ctx = egui::Context::default();
    let pos = pos2(190.0, 15.0);
    let mut clicked = false;
    for events in [vec![], vec![Event::PointerMoved(pos), button(pos, true)], vec![button(pos, false)]] {
        draw(&ctx, vec2(400.0, 100.0), events, |ui| {
            ui.horizontal(|ui| {
                ui.set_max_width(200.0);
                let row = list_row(ui, false, "Ifrit");
                assert_eq!(row.rect.width(), 200.0);
                clicked |= row.clicked();
            });
        });
    }
    assert!(clicked);
}

/// The pieces of a help text that are in the color for the sphere grid.
fn highlighted(text: &str) -> Vec<String> {
    let mut found = vec![];
    drop(draw(&egui::Context::default(), vec2(400.0, 100.0), vec![], |ui| {
        let job = help_text(ui, text, egui::TextStyle::Body, Color32::PLACEHOLDER);
        assert_eq!(job.text, text);
        found = job.sections.iter().filter(|s| s.format.color == ACCENT).map(|s| s.byte_range.slice(&job.text).to_string()).collect();
    }));
    found
}

#[test]
fn help_text_highlights_only_the_sphere_grid() {
    assert_eq!(highlighted("Activates all stat-based sphere grids for characters with sphere grids"), ["sphere grids", "sphere grids"]);
    assert_eq!(highlighted("Sphere grid: 3 “é” nodes. On the sphere grid."), ["Sphere grid", "sphere grid"]);
    assert_eq!(highlighted("sphere grid"), ["sphere grid"]);
    for text in ["", "The spheres of a grid", "sphere gri", "Maxes the base stats"] {
        assert!(highlighted(text).is_empty(), "{text}");
    }
}
