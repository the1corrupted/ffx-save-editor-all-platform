//! Tests of `ffx-gui/src/about.rs`.

use super::*;

#[test]
fn tables_become_lists() {
    let md = "Intro\n\n| A | B |\n|---|---|\n| one | `x` |\n| two | y |\n\nAfter\n";
    assert_eq!(tables_to_lists(md), "Intro\n\n- **one**  \n  *B:* `x`\n- **two**  \n  *B:* y\n\nAfter\n");
    assert!(!notices().lines().any(|l| l.starts_with('|')));
}
