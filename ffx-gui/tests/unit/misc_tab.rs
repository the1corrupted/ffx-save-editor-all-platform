//! Tests of `ffx-gui/src/misc_tab.rs`.

use super::*;
use crate::tests::app::Test;
use crate::Tab;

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
