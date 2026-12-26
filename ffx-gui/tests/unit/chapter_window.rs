//! Tests of `ffx-gui/src/chapter_window.rs`.

use super::*;
use crate::tests::fixtures;

#[test]
fn auto_build_leaves_the_grid_for_the_pending_changes() {
    let save = fixtures::save(fixtures::LATER);
    let mut st = State { chapters: chapter::all(), selected: Some(64), ..State::default() };
    let skip = st.skip(&save, Extra::Build).unwrap();
    let build = skip.build.unwrap();
    assert!(!build.is_empty());
    let mut plain = save.clone();
    skip.chapter.apply(&mut plain);
    assert!(skip.save.buf != plain.buf);
    skip.chapter.shortfall(&save).give(&mut plain).unwrap();
    assert!(skip.save.buf == plain.buf, "only the supplies are added; grid and levels stay as they are");
    // With the grid changes, everyone who has joined is where the chapter expects them. Kimahri ends one
    // short: he has a node more than the levels he spent, which stops counting once he spends more.
    let mut built = skip.save.clone();
    build.apply(&mut built).unwrap();
    for (c, s) in strength::player(&built).iter().enumerate().filter(|(c, _)| skip.chapter.goal.joined[*c]) {
        assert_eq!(s.unspent, 0, "levels saved up are spent too");
        assert_eq!(s.level() + (CHARACTERS[c] == "Kimahri") as u32, skip.chapter.goal.level, "{}", CHARACTERS[c]);
    }
    assert_eq!(st.done.as_deref(), Some(DONE_BUILT));
}

#[test]
fn asks_only_if_the_party_is_behind() {
    let ctx = egui::Context::default();
    // Behind in levels, only in supplies, and in neither.
    for (levels, supplied) in [(0, true), (99, false), (99, true)] {
        let asks = levels == 0 || !supplied;
        let mut save = fixtures::save(fixtures::LATER);
        (0..7).for_each(|c| strength::change_levels(&mut save, c, 0, levels));
        let mut st = State { chapters: chapter::all(), selected: Some(55), ..State::default() };
        if supplied {
            st.chapters[55].shortfall(&save).give(&mut save).unwrap();
        }
        assert_eq!(st.chapters[55].catch_up(&save).is_empty(), levels > 0);
        assert_eq!(st.chapters[55].shortfall(&save).is_empty(), supplied);
        let mut moved = false;
        let mut frame = |events| {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(860.0, 640.0))), events, ..Default::default() };
            let out = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| moved |= show(ui, &mut st, &save).is_some());
            });
            out.shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect().center())) } else { None }).collect::<Vec<_>>()
        };
        frame(vec![]);
        let pos = frame(vec![]).into_iter().find(|t| t.0.starts_with("Chapter skip to")).unwrap().1;
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![button(true)]);
        frame(vec![button(false)]);
        let texts: Vec<String> = frame(vec![]).into_iter().map(|t| t.0).collect();
        let choices: Vec<&str> = texts.iter().map(|t| t.as_str()).filter(|t| ["Do it yourself", "Add levels and spheres", "Auto-build"].contains(t)).collect();
        assert_eq!(moved, !asks);
        // "Auto-build" is also the heading of two columns.
        assert_eq!(choices, if asks { vec!["Auto-build", "Auto-build", "Do it yourself", "Add levels and spheres", "Auto-build"] } else { vec![] });
    }
}
