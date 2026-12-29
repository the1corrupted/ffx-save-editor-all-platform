//! Tests of `ffx-gui/src/unmapped_view.rs`.

use super::*;
use crate::tests::app::{draw, Test};
use crate::tests::fixtures::later;
use crate::Tab;
use eframe::egui::vec2;

#[test]
fn search_finds_names_and_addresses() {
    let v = unmapped::at(3196).unwrap();
    for q in ["", "chocobo", "3196", "3199", "0xC7C", " 0xc7f "] {
        assert!(matches(v, q), "{q}");
    }
    for q in ["3195", "3200", "0xC80", "0x", "moonflow"] {
        assert!(!matches(v, q), "{q}");
    }
    assert!(matches(v, "chocobo_"), "its field");
    assert!(matches(unmapped::at(17485).unwrap(), "dingo"), "its note");
    assert!(!matches(unmapped::at(14668 + 696).unwrap(), "697"), "a number in the name is not an address");
}

/// Drawing a group changes nothing.
#[test]
fn drawing_every_group_leaves_the_save_untouched() {
    let mut save = later();
    let before = save.bytes().to_vec();
    let ctx = egui::Context::default();
    let mut st = State { step: Step::Open, ..Default::default() };
    for g in 0..GROUPS.len() {
        st.group = Some(g);
        for _ in 0..2 {
            draw(&ctx, vec2(1280.0, 860.0), vec![], |ui| show(ui, &mut st, &mut save));
        }
    }
    assert!(save.bytes() == before);
}

/// It takes four clicks from the Misc / Flags tab to reach an unmapped value. Editing one shows as unsaved, and
/// opening the file again takes it back.
#[test]
fn unmapped_values_are_four_clicks_away_and_can_be_reverted() {
    let mut t = Test::new();
    t.app.tab = Tab::Misc;
    for label in ["Advanced", "Show them…", "I understand, show them", "Side quests and minigames ("] {
        t.click_start(label);
    }
    assert!(!t.app.unsaved());

    let v = unmapped::at(697).unwrap();
    let old = v.read(t.app.opened());
    t.app.misc.unmapped.search = "697".into();
    // One row is left. Its bits are the only square things on screen, with bit 0 on the right.
    let shown = t.shown();
    let bits = shown.iter().map(|t| t.rect).filter(|r| (r.width() - r.height()).abs() < 0.1);
    let last = bits.max_by(|a, b| a.left().total_cmp(&b.left())).unwrap().center();
    // The field's name is at the left, beside the list of groups.
    let texts = t.pointing_at(egui::pos2(270.0, last.y));
    assert!(texts.contains("calm_lands_quests") && texts.contains("offset 697 (0x02B9)"), "{texts}");
    t.tap(last);
    assert_eq!(v.read(t.app.opened()), old ^ 1);
    assert!(t.app.unsaved());
    assert_eq!(t.app.changes().text(), "1 unmapped value");
    t.open("ffx_012");
    assert_eq!(v.read(t.app.opened()), old);
    assert!(!t.app.unsaved());
}
