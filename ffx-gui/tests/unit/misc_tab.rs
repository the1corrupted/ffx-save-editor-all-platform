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

/// A digit on the way to a total never takes the consecutive dodges with it.
#[test]
fn typing_fewer_dodges_keeps_the_consecutive_ones() {
    let [_, all, row] = misc::LIGHTNING_DODGING.fields else { panic!() };
    let mut t = Test::new();
    (t.app.tab, t.app.misc.page) = (Tab::Misc, Page::Minigames);
    t.app.change(|s| all.write(s, 250).and_then(|_| row.write(s, 203)));
    t.frame(vec![]);
    let at = t.beside("Total Dodges");
    for (typed, want) in [("240", 240), ("15", 203)] {
        t.tap(at);
        for d in typed.chars() {
            t.frame(vec![egui::Event::Text(d.into())]);
        }
        t.press(egui::Modifiers::NONE, egui::Key::Enter);
        assert_eq!((all.read(t.app.opened()), row.read(t.app.opened())), (Ok(want), Ok(203)), "{typed}");
    }
}

#[test]
fn spheres_show_their_number() {
    let mut t = Test::new();
    (t.app.tab, t.app.misc.page) = (Tab::Misc, Page::SideQuests);
    t.app.change(|s| misc::JECHT_SPHERES.flags.iter().try_for_each(|f| f.write(s, false).map(drop)));
    assert!(t.texts().iter().any(|l| l == "0 of 9 found"));
    t.click("Moonflow");
    assert!(t.texts().iter().any(|l| l == "1 of 9 found"));
    t.undo();
    assert!(t.texts().iter().any(|l| l == "0 of 9 found"));
}

/// The box and what goes with it are one step to undo.
#[test]
fn an_obtained_aeon_is_one_step() {
    use ffx_core::edit;
    let mut t = Test::new();
    (t.app.tab, t.app.misc.page) = (Tab::Misc, Page::SideQuests);
    let start = t.app.opened().clone();
    let was = edit::activation(&start, 15).unwrap();
    t.click("Magus Sisters");
    let now: Vec<_> = (15..18).map(|ch| edit::activation(t.app.opened(), ch).unwrap()).collect();
    assert_eq!(now, [if was == 0 { edit::ENABLED } else { 0 }; 3]);
    t.undo();
    assert!(t.app.opened().bytes() == start.bytes());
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
