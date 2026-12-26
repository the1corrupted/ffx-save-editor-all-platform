//! Tests of `ffx-gui/src/widgets.rs`.

use super::*;

#[test]
fn markdown_headings_keep_to_the_font_sizes() {
    assert_eq!(two_headings("# A\n\n## B\ntext # c\n\n### C\n- d"), "# A\n\n# B\ntext # c\n\n**C**\n- d");
}

/// Gil above what can be entered, but not above what the game allows, looks like any other number and stays until it is edited.
#[test]
fn high_gil_is_no_warning() {
    let show = |value: u32, typed: Option<&str>| {
        let ctx = egui::Context::default();
        let (mut new, mut warned, mut at) = (None, false, egui::Pos2::ZERO);
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        for step in 0..5 {
            let events = match (step, typed) {
                (1, Some(_)) => vec![egui::Event::PointerMoved(at), button(at, true)],
                (2, Some(_)) => vec![button(at, false)],
                (3, Some(text)) => vec![egui::Event::Text(text.into())],
                (4, Some(_)) => vec![egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }],
                _ => vec![],
            };
            let out = ctx.run(egui::RawInput { events, ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let start = ui.cursor().min;
                    new = new.or(amount(ui, value, 99_999_999, 999_999_999, 0));
                    at = start + egui::vec2(8.0, 8.0);
                });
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
    let click = |pressed, pos| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    let pos = egui::pos2(190.0, 10.0);
    let mut clicked = false;
    for events in [vec![], vec![egui::Event::PointerMoved(pos), click(true, pos)], vec![click(false, pos)]] {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 100.0))), events, ..Default::default() };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_max_width(200.0);
                    let row = list_row(ui, false, "Ifrit");
                    assert_eq!(row.rect.width(), 200.0);
                    clicked |= row.clicked();
                });
            });
        });
    }
    assert!(clicked);
}
