//! Tests of `ffx-gui/src/unmapped_view.rs`.

use super::*;

impl State {
    pub fn find(&mut self, search: &str) {
        self.search = search.into();
    }
}

#[test]
fn search_finds_names_and_addresses() {
    let v = unmapped::at(3196).unwrap();
    for q in ["", "chocobo", "3196", "3199", "0xC7C", " 0xc7f "] {
        assert!(matches(v, q), "{q}");
    }
    for q in ["3195", "3200", "0xC80", "0x", "moonflow"] {
        assert!(!matches(v, q), "{q}");
    }
    assert!(matches(unmapped::at(17485).unwrap(), "dingo"), "its note");
    assert!(!matches(unmapped::at(14668 + 696).unwrap(), "697"), "a number in the name is not an address");
}

/// Drawing a group changes nothing.
#[test]
fn drawing_every_group_leaves_the_save_untouched() {
    let mut save = crate::tests::fixtures::save(crate::tests::fixtures::LATER);
    let before = save.buf.clone();
    let ctx = egui::Context::default();
    let mut st = State { step: Step::Open, ..Default::default() };
    for g in 0..GROUPS.len() {
        st.group = Some(g);
        for _ in 0..2 {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| show(ui, &mut st, &mut save));
            });
        }
    }
    assert!(save.buf == before);
}
