//! Tests of `ffx-gui/src/misc_tab.rs`.

use super::*;
use crate::tests::app::{bounds, Test};
use crate::tests::fixtures::changed;
use crate::{startup, Tab};
use eframe::egui::vec2;

#[test]
fn pointing_at_an_overdrive_names_its_owner() {
    let mut t = Test::new();
    (t.app.tab, t.app.misc.page) = (Tab::Misc, Page::Commands);
    for (label, tip) in [("Banishing Blade", "Auron\noffset 15788"), ("Energy Blast", "Valefor\noffset")] {
        let at = t.at(label).center();
        assert!(t.pointing_at(at).contains(tip), "{label}");
    }
}

/// The cards of Side Quests share the width of the window the app opens with, so that none on the right is cut off.
#[test]
fn side_quests_fit_the_window() {
    let mut t = Test::new();
    (t.app.tab, t.app.misc.page) = (Tab::Misc, Page::SideQuests);
    startup::style(&t.ctx);
    let nodes = t.nodes(vec2(1180.0, 800.0));
    let right = nodes.iter().filter(|n| n.label().is_some()).filter_map(bounds).map(|r| r.right()).fold(0.0, f32::max);
    assert!(nodes.iter().any(|n| n.label() == Some("Mt. Gagazet")));
    assert!(right <= 1172.0, "{right}");
}

/// The boxes for what a chapter skip leaves alone write the switches the game checks.
#[test]
fn the_optional_aeons_have_a_box_for_each_switch() {
    let mut t = Test::new();
    (t.app.tab, t.app.misc.page) = (Tab::Misc, Page::SideQuests);
    for (label, offset, bit) in [("Yojimbo hired", 697, 6), ("Blossom Crown seal broken", 832, 4), ("Flower Scepter seal broken", 832, 5)] {
        let start = t.app.opened().clone();
        t.click(label);
        assert_eq!(changed(&start, t.app.opened()), [offset], "{label}");
        assert_eq!(t.app.opened().bit(offset, bit), Ok(true), "{label}");
    }
}
