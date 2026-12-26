//! The unit tests: one file for each file in `src` that has any, and those of the app as a whole, which are listed here.
//! They are part of the crate, so they can test what isn't public.

pub mod app;
pub mod fixtures;
mod history_endurance;
pub mod history_stress;
mod memory;
mod text;
mod translate;
pub mod write;

use super::*;
use app::{draw, Test};
use egui::vec2;

/// Drawing must never change the save: only clicks and typing may write bytes.
#[test]
fn drawing_every_tab_leaves_the_save_untouched() {
    for file in [fixtures::EARLY, fixtures::LATER] {
        let mut t = Test::with(file);
        let before = t.app.opened().clone();
        for tab in Tab::ALL {
            t.app.tab = tab;
            for ch in 0..if tab == Tab::Characters { ffx_core::edit::CHARACTER_COUNT } else { 1 } {
                t.app.chars.ch = ch;
                t.shown();
                assert!(t.app.opened().bytes() == before.bytes() && !t.app.unsaved(), "{} {ch}", tab.name());
            }
        }
    }
}

/// Each grid has its own map.
#[test]
fn drawing_every_sphere_grid_leaves_the_save_untouched() {
    let ctx = egui::Context::default();
    let mut st = sphere_window::State::default();
    for mut save in [fixtures::early(), fixtures::later()] {
        for (standard, expert) in [(true, false), (false, true), (false, false)] {
            save.set_bit(ffx_core::sphere::GRID_FLAGS, 6, standard).unwrap();
            save.set_bit(ffx_core::sphere::GRID_FLAGS, 7, expert).unwrap();
            let before = save.clone();
            for _ in 0..2 {
                draw(&ctx, vec2(1280.0, 860.0), vec![], |ui| sphere_window::show(ui, &mut st, &mut save));
            }
            assert!(save.bytes() == before.bytes(), "standard {standard}, expert {expert}");
        }
    }
}
