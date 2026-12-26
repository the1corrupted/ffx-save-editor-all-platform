//! Tests of `ffx-gui/src/startup.rs`.

use super::choose_x11;

#[test]
fn x11_is_chosen_only_where_both_are_available() {
    assert!(choose_x11(None, true, true));
    assert!(choose_x11(Some("x11"), true, true));
    assert!(!choose_x11(Some("wayland"), true, true));
    assert!(!choose_x11(None, true, false));
    assert!(!choose_x11(None, false, true));
}
