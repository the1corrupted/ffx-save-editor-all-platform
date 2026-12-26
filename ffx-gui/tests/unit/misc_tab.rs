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
