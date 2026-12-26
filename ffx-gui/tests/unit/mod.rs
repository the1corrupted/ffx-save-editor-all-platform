//! The unit tests: one file for each file in `src` that has any, and those of the app as a whole, which are listed here.
//! They are part of the crate, so they can test what isn't public.

pub mod fixtures;
mod history_endurance;
pub mod history_stress;
mod memory;
mod text;
mod translate;
pub mod write;

use super::*;

/// Drawing a tab must never change the save: only clicks and typing may write bytes.
#[test]
fn drawing_every_tab_leaves_the_save_untouched() {
    for fixture in [fixtures::EARLY, fixtures::LATER] {
        let mut save = fixtures::save(fixture);
        let before = save.buf.clone();
        let ctx = egui::Context::default();
        let mut chars = characters::State::default();
        let saved = save.clone();
        let mut equip = equipment::State::default();
        let mut items_st = items::State::default();
        let mut misc_st = misc_tab::State::default();
        let mut status = String::new();
        let mut sphere_st = sphere_window::State::default();
        // Each grid (the save's own, then Standard, Expert and Original flags) has its own map path.
        for flags in [None, Some((true, false)), Some((false, true)), Some((false, false))] {
            let mut copy = save.clone();
            if let Some((std_bit, exp_bit)) = flags {
                copy.set_bit(ffx_core::sphere::GRID_FLAGS, 6, std_bit).unwrap();
                copy.set_bit(ffx_core::sphere::GRID_FLAGS, 7, exp_bit).unwrap();
            }
            let shown = copy.buf.clone();
            for _ in 0..2 {
                let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 860.0))), ..Default::default() };
                let _ = ctx.run(raw, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| sphere_window::show(ui, &mut sphere_st, &mut copy));
                });
            }
            assert!(copy.buf == shown, "sphere grid window changed bytes just by being drawn ({flags:?})");
        }
        assert!(save.buf == before);
        for tab in 0..4 {
            for ch in 0..18 {
                chars.ch = ch;
                for _ in 0..2 {
                    let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 860.0))), ..Default::default() };
                    let _ = ctx.run(raw, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| match tab {
                            0 => characters::show(ui, &mut chars, &mut save, &saved, &mut Default::default()),
                            1 => equipment::show(ui, &mut equip, &mut save, &mut status),
                            2 => items::show(ui, &mut items_st, &mut save),
                            _ => misc_tab::show(ui, &mut misc_st, &mut save, &saved, &saved),
                        });
                    });
                }
                if tab != 0 {
                    break;
                }
            }
            assert!(save.buf == before, "tab {tab} changed bytes just by being drawn");
        }
    }
}
