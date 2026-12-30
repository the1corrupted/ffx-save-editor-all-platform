//! The text of the whole app: three font sizes, and no italics on colored text. (egui has no bold font: bold text is only brighter, so text with a color can't be bold.)

use crate::widgets::{BIG, NORMAL, SMALL};
use crate::tests::app::{run, Test};
use crate::tests::write::VIEWS;
use crate::{characters, help, startup, App};
use eframe::egui::epaint::text::ByteRangeExt;
use eframe::egui::{self, Color32, Rect, Shape};

/// Every piece of text in a shape, and the circles.
fn collect(clip: Rect, shape: &Shape, texts: &mut Vec<(Rect, String, egui::TextFormat)>, circles: &mut Vec<Rect>) {
    match shape {
        Shape::Vec(all) => all.iter().for_each(|s| collect(clip, s, texts, circles)),
        Shape::Circle(_) => circles.push(clip),
        Shape::Text(t) => {
            let job = &t.galley.job;
            for s in &job.sections {
                let mut format = s.format.clone();
                if format.color == Color32::PLACEHOLDER {
                    format.color = t.fallback_color;
                }
                texts.push((clip, s.byte_range.slice(&job.text).to_string(), format));
            }
        }
        _ => {}
    }
}

/// The size and style of some text. `free_size` is for text that follows the zoom of the map.
fn check(place: &str, text: &str, format: &egui::TextFormat, free_size: bool) {
    let size = format.font_id.size;
    assert!([SMALL, NORMAL, BIG].contains(&size) || free_size, "{place}: {text:?} has size {size}");
    let [r, g, b, _] = format.color.to_array();
    let colored = r.max(g).max(b) - r.min(g).min(b) > 20;
    assert!(!(format.italics && colored), "{place}: {text:?} is colored and italic");
}

#[test]
fn text_has_three_sizes_and_no_colored_italics() {
    let mut seen = 0;
    for view in VIEWS {
        let mut t = Test::new();
        startup::style(&t.ctx);
        // The windows are drawn over the main one here, and debug builds of egui write on lists that then share an ID.
        t.ctx.options_mut(|o| o.warn_on_id_clash = false);
        // Gives pending sphere grid nodes, unsaved changes and warnings, all of them in color.
        characters::max_stats(&mut t.app.session.as_mut().unwrap().opened.save, &mut t.app.sphere.pending, &[0]).unwrap();
        t.click_start(view);
        for page in ["", "Creations", "Teams", "League & Prizes", "Tournament", "Bosses", "Minigames", "Story & Airship", "Battle Commands", "Records & Settings"] {
            if !page.is_empty() {
                let Some(at) = t.shown().iter().find(|t| t.label.starts_with(page)).map(|t| t.rect.center()) else { continue };
                t.tap(at);
            }
            let (mut texts, mut circles) = (vec![], vec![]);
            for s in &t.frame_with_shapes(vec![]).1 {
                collect(s.clip_rect, &s.shape, &mut texts, &mut circles);
            }
            // The map of the sphere grid is where the circles of its nodes are. Its text follows the zoom.
            let map = |clip: &Rect| t.app.sphere.open && circles.iter().filter(|c| *c == clip).count() > 50;
            for (clip, text, format) in &texts {
                check(&format!("{view} {page}"), text, format, map(clip));
            }
            seen += texts.len();
        }
    }
    assert!(seen > 2000, "{seen}");
}

/// All of Help and About, on a screen so high that nothing is scrolled out of sight.
#[test]
fn long_texts_have_three_sizes_too() {
    let ctx = egui::Context::default();
    startup::style(&ctx);
    let shapes = |app: &mut App| {
        let input = || egui::RawInput { screen_rect: Some(Rect::from_min_size(Default::default(), egui::vec2(1600.0, 40_000.0))), ..Default::default() };
        (0..3).for_each(|_| drop(run(&ctx, input(), |ui| app.frame(ui))));
        run(&ctx, input(), |ui| app.frame(ui)).shapes
    };
    let mut app = App::empty();
    app.show_about = true;
    let mut all = vec![("About", shapes(&mut app))];
    app.show_about = false;
    for title in help::tests::titles() {
        app.help.toggle(title);
        all.push((title, shapes(&mut app)));
        app.help.toggle(title);
    }
    for (place, shapes) in &all {
        let mut texts = vec![];
        shapes.iter().for_each(|s| collect(s.clip_rect, &s.shape, &mut texts, &mut vec![]));
        assert!(texts.len() > 20, "{place}: {}", texts.len());
        texts.iter().for_each(|(_, text, format)| check(place, text, format, false));
    }
}
