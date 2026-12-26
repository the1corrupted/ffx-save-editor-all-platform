//! Tests of `ffx-gui/src/status_bar.rs`.

use super::*;
use crate::tests::fixtures;

/// A long status keeps its start and end, whatever the characters in the path.
#[test]
fn a_long_status_loses_its_middle() {
    let within = |n: usize| move |t: &str| t.chars().count() <= n;
    assert_eq!(elide_middle("Opened ffx_012", within(14)), "Opened ffx_012");
    assert_eq!(elide_middle("Opened /a/long/path/ffx_012", within(14)), "Opened …fx_012");
    assert_eq!(elide_middle("ééééゲーム", within(4)), "éé…ム");
    assert_eq!(elide_middle("abc", within(0)), "…");
    assert_eq!(elide_middle("", within(0)), "");
}

/// A message stays beside the unsaved changes until the next edit, and the same one can come back.
#[test]
fn a_status_message_lasts_until_the_next_edit() {
    let (a, b) = (fixtures::save(fixtures::LATER), fixtures::save(fixtures::EARLY));
    let changes = ffx_core::changes::between(&a, &b, &[]).unwrap();
    let mut app = App::empty();
    for _ in 0..2 {
        app.status = "Save failed".into();
        app.drop_old_status(&Changes::default());
        app.drop_old_status(&Changes::default());
        assert_eq!(app.status, "Save failed");
        app.drop_old_status(&changes);
        assert_eq!(app.status, "");
    }
    app.status = "Save failed".into();
    app.drop_old_status(&changes);
    app.drop_old_status(&changes);
    assert_eq!(app.status, "Save failed");
}
