//! Tests of `ffx-gui/src/chapter_window.rs`.

use super::*;
use crate::history::Move;
use crate::tests::app::{click, draw, texts, Test};
use crate::tests::fixtures::later;
use eframe::egui::{vec2, Event};
use ffx_core::misc;

#[test]
fn auto_build_leaves_the_grid_for_the_pending_changes() {
    let save = later();
    let mut st = State { chapters: chapter::all(), selected: Some(64), ..State::default() };
    let skip = st.skip(&save, Extra::Build).unwrap();
    let build = skip.build.unwrap();
    assert!(!build.is_empty());
    let mut plain = save.clone();
    skip.chapter.apply(&mut plain);
    assert!(skip.save.bytes() != plain.bytes());
    skip.chapter.shortfall(&save).give(&mut plain).unwrap();
    assert!(skip.save.bytes() == plain.bytes(), "only the supplies are added; grid and levels stay as they are");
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
        let mut save = later();
        (0..7).for_each(|c| strength::change_levels(&mut save, c, 0, levels));
        let mut st = State { chapters: chapter::all(), selected: Some(55), ..State::default() };
        if supplied {
            st.chapters[55].shortfall(&save).give(&mut save).unwrap();
        }
        assert_eq!(st.chapters[55].catch_up(&save).is_empty(), levels > 0);
        assert_eq!(st.chapters[55].shortfall(&save).is_empty(), supplied);
        let mut moved = false;
        let mut frame = |events| texts(&draw(&ctx, vec2(860.0, 640.0), events, |ui| moved |= show(ui, &mut st, &save).is_some()).shapes);
        frame(vec![]);
        let button = frame(vec![]).into_iter().find(|t| t.0.starts_with("Chapter skip to")).unwrap().1;
        frame(click(button.center()).into());
        let shown = frame(vec![]);
        let choices: Vec<&str> = shown.iter().map(|t| t.0.as_str()).filter(|t| ["Do it yourself", "Add levels and spheres", "Auto-build"].contains(t)).collect();
        assert_eq!(moved, !asks);
        // "Auto-build" is also the heading of two columns.
        assert_eq!(choices, if asks { vec!["Auto-build", "Auto-build", "Do it yourself", "Add levels and spheres", "Auto-build"] } else { vec![] });
    }
}

/// Auto-build puts nodes in the pending changes and gil, items and battles in the save. Undo takes both back.
#[test]
fn a_skip_with_auto_build_is_one_step() {
    let mut t = Test::new();
    t.app.change(|s| misc::GIL_FIELD.write(s, 100));
    t.frame(vec![]);
    let before = t.app.opened().clone();
    t.click("Chapter Skip");
    // Neither the filter nor the rows have a label. Rows ahead of the save's own are at the bottom.
    let find = |t: &mut Test, wide: std::ops::Range<f32>| t.shown().iter().filter(|t| t.label.is_empty() && wide.contains(&t.rect.width())).map(|t| t.rect.center()).collect::<Vec<_>>();
    let filter = find(&mut t, 219.0..221.0)[0];
    t.tap(filter);
    t.frame(vec![Event::Text("Highroad".into())]);
    let rows = find(&mut t, 800.0..830.0);
    let go = rows.iter().rev().find_map(|&at| t.tap(at).into_iter().find(|t| t.label.starts_with("Chapter skip to") && t.label.ends_with("Mi'ihen Highroad")));
    t.tap(go.expect("a row for the highroad").rect.center());
    assert!(t.app.opened().bytes() == before.bytes(), "it asks first");
    let button = t.shown().into_iter().rfind(|t| t.label == "Auto-build").unwrap();
    t.tap(button.rect.center());
    let place = chapter::current_place(t.app.opened());
    assert_eq!(place, "Mi'ihen Highroad");
    let gil = misc::GIL_FIELD.read(t.app.opened()).unwrap();
    assert!(chapter::all().iter().any(|c| c.place() == place && c.goal.supplies.gil == gil), "{gil}");
    assert!(!t.app.sphere.pending.is_empty());
    assert_eq!(t.app.sphere.pending.mismatched(t.app.opened()), [], "full HP and MP, the aeons too");
    assert_eq!(t.app.history.next(Move::Undo).unwrap().title, "Chapter Skip");
    t.undo();
    assert!(t.app.opened().bytes() == before.bytes() && t.app.sphere.pending.is_empty());
}

/// The name box is on screen while the skip renames that character, and saving must not write its old text back.
#[test]
fn a_skip_renames_the_character_who_is_open() {
    let mut t = Test::new();
    let name = |t: &Test, ch| misc::character_name(t.app.opened(), ch).unwrap();
    t.app.chars.ch = 11;
    t.frame(vec![]);
    assert_eq!(name(&t, 11), "????");
    t.click("Chapter Skip");
    // The filter has no label. With it, the row doesn't need scrolling to.
    let filter = t.shown().iter().find(|t| t.label.is_empty() && (219.0..221.0).contains(&t.rect.width())).unwrap().rect.center();
    t.tap(filter);
    t.frame(vec![Event::Text("Macalania Temple".into())]);
    let row = t.places("58")[0].center();
    t.tap(row);
    t.click("Chapter skip to 58: Macalania Temple");
    t.click("Do it yourself");
    assert_eq!(name(&t, 11), "Shiva");
    t.app.save();
    t.frame(vec![]);
    assert_eq!(name(&t, 11), "Shiva");

    t.app.chars.ch = 6;
    t.frame(vec![]);
    t.app.chapter.open = false;
    t.app.change(chapter::new_game_plus);
    t.frame(vec![]);
    assert_eq!(name(&t, 6), "????");
    t.app.save();
    t.frame(vec![]);
    assert_eq!(name(&t, 6), "????");
}
