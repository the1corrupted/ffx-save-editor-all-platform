//! Tests of `ffx-gui/src/items.rs`.

use super::*;

#[test]
fn two_columns_fit_in_the_smallest_window() {
    // What the inventory gets in a window of 900 (the least the window allows) and of 1180 pixels (its first size).
    assert_eq!(columns(626.0), (2, 203.0));
    assert_eq!(columns(906.0), (2, 240.0));
    assert_eq!(columns(500.0), (1, 240.0));
}
