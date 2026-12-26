//! Tests of `ffx-gui/src/files.rs`.

use super::*;
use crate::tests::fixtures;
use crate::tests::write::Folder;

/// Saving writes HP, MP, overdrive gauges and overdrives as they are, however odd. Only Fix corrects them.
#[test]
fn saving_corrects_nothing_by_itself() {
    use crate::warnings::{self, Fix};
    use ffx_core::{edit, stat_caps};
    let mut odd = fixtures::save(fixtures::LATER);
    (0..7).for_each(|ch| stat_caps::fill(&mut odd, ch).unwrap());
    let mut want = odd.clone();
    // Tidus is hurt, Yuna has more than her maximum, Auron has a maximum of 255, and Wakka a gauge over his.
    odd.set_uint(edit::char_offset(22056, 0), 4, 1).unwrap();
    odd.set_uint(edit::char_offset(22056, 1), 4, 99_999).unwrap();
    odd.set(edit::char_offset(22085, 2), &[255, 255]).unwrap();
    want.set(edit::char_offset(22085, 2), &[100, 100]).unwrap();
    odd.set(edit::char_offset(22085, 4), &[255, 100]).unwrap();
    want.set(edit::char_offset(22085, 4), &[100, 100]).unwrap();
    // Swordplay, Hellfire and Delta Attack.
    for (off, bit) in [(15811, 1), (15802, 1), (15805, 2)] {
        odd.set_bit(off, bit, false).unwrap();
    }
    odd.finalize(true);
    want.finalize(true);
    let folder = Folder::new("as-it-is", &[("ffx_012", &odd.buf)]);
    let path = folder.dir.join("ffx_012");
    let mut app = App::empty();
    app.open(&path);
    app.save();
    assert!(!app.unsaved(), "{}", app.status);
    app.open(&path);
    assert!(app.session.as_ref().unwrap().opened.save.buf == odd.buf);

    let list = |app: &App| warnings::list(&app.session.as_ref().unwrap().opened.save);
    let found: Vec<_> = list(&app).into_iter().filter_map(|w| Some((w.fix?, w.soft))).collect();
    assert_eq!(found, [(Fix::HpMp, false), (Fix::Gauges, false), (Fix::Overdrives, false), (Fix::HpMp, true), (Fix::Gauges, true)]);
    [Fix::HpMp, Fix::Gauges, Fix::Overdrives].into_iter().for_each(|f| app.fix(f));
    assert!(list(&app).is_empty() && app.unsaved());
    app.save();
    app.open(&path);
    assert!(app.session.as_ref().unwrap().opened.save.buf == want.buf);
}
