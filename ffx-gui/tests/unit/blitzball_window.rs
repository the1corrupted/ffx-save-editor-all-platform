//! Tests of `ffx-gui/src/blitzball_window.rs`.

use super::*;
use crate::tests::fixtures::{save, EARLY, LATER};

/// Every page draws both real saves and every point of the chapter table without changing them.
#[test]
fn drawing_changes_nothing() {
    let ctx = egui::Context::default();
    let mut states = vec![save(EARLY), save(LATER)];
    for c in ffx_core::chapter::all() {
        let mut s = save(EARLY);
        c.apply(&mut s);
        states.push(s);
    }
    for s in states {
        for (page, _) in PAGES {
            let mut st = State { page, ..Default::default() };
            let mut now = s.clone();
            for _ in 0..2 {
                let _ = ctx.run(Default::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| show(ui, &mut st, &mut now, &s));
                });
            }
            assert_eq!(now.buf, s.buf);
        }
    }
}
