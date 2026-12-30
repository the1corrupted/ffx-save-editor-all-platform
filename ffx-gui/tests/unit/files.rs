//! Tests of `ffx-gui/src/files.rs`, with the questions the app asks before it goes on and the first screen.

use super::*;
use crate::first_screen::{DROP_OR_OPEN, GENERATE, ONLY_OPEN, OPEN_SAVES_FOLDER};
use crate::history::Move;
use crate::questions::CloseChoice;
use crate::tests::app::{key, Test};
use crate::tests::fixtures::{later, EARLY, LATER};
use eframe::egui;
use ffx_core::{edit, misc::GIL_FIELD};
use std::sync::Arc;

/// An unsaved edit, and a pending sphere grid change.
fn edit_and_toggle(app: &mut App) {
    app.change(|s| edit::set_affection(s, 1, 77));
    app.sphere.pending.toggle(&app.session.as_ref().unwrap().opened.save, 6, 1);
}

/// No save open, and the folder with these files is where the game keeps its saves.
fn in_saves_folder(files: &[(&str, &[u8])]) -> Test {
    let mut t = Test::nothing_open(files);
    t.app.saves_folder = Some(t.folder.dir.clone());
    t
}

fn open_file(t: &Test) -> &Path {
    &t.app.session.as_ref().unwrap().path
}

/// Saving writes HP, MP, overdrive gauges and overdrives as they are, however odd. Only Fix corrects them.
#[test]
fn saving_corrects_nothing_by_itself() {
    use crate::warnings::{self, Fix};
    use ffx_core::stat_caps;
    let mut odd = later();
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
    let mut t = Test::with(odd.bytes());
    t.app.save();
    assert!(!t.app.unsaved(), "{}", t.app.status);
    t.open("ffx_012");
    assert!(t.app.opened().bytes() == odd.bytes());

    let list = |t: &Test| warnings::list(t.app.opened());
    let found: Vec<_> = list(&t).into_iter().filter_map(|w| Some((w.fix?, w.soft))).collect();
    assert_eq!(found, [(Fix::HpMp, false), (Fix::Gauges, false), (Fix::Overdrives, false), (Fix::HpMp, true), (Fix::Gauges, true)]);
    [Fix::HpMp, Fix::Gauges, Fix::Overdrives].into_iter().for_each(|f| t.app.fix(f));
    assert!(list(&t).is_empty() && t.app.unsaved());
    t.app.save();
    t.open("ffx_012");
    assert!(t.app.opened().bytes() == want.bytes());
}

/// Files of random data are refused by Open and by Compare, and what is open stays as it was, unsaved edits and all.
#[test]
fn random_data_is_refused() {
    use crate::details_window::tests::{choose, compare_with, error, result};
    let mut random = ffx_core::sphere::SplitMix(2026);
    let mut noise = |len: usize| (0..len).map(|_| random.below(256) as u8).collect::<Vec<u8>>();
    // A save's sizes, and others.
    let mut files: Vec<(String, Vec<u8>)> = [0, 1, 4096, 25_848, 25_848, 26_872, 26_872, 26_880, 26_880, 30_000].into_iter().enumerate().map(|(i, len)| (format!("random_{i}"), noise(len))).collect();
    // Behind a real header, with a checksum that fits.
    let mut s = later();
    let len = s.bytes().len();
    s.bytes_mut()[64..].copy_from_slice(&noise(len - 64));
    s.finalize(true);
    let mut raw = s.bytes().to_vec();
    files.push(("header_ps2".into(), raw.clone()));
    raw.resize(26_880, 0);
    files.push(("header_steam".into(), raw));
    // A real save where only the checksum is wrong.
    let mut damaged = EARLY.to_vec();
    damaged[300] ^= 1;
    let mut all: Vec<(&str, &[u8])> = vec![("ffx_012", LATER), ("ffx_000", EARLY), ("damaged", &damaged)];
    all.extend(files.iter().map(|(name, raw)| (name.as_str(), raw.as_slice())));

    let mut t = Test::files(&all);
    edit_and_toggle(&mut t.app);
    compare_with(&mut t.app.details, &t.folder.path("ffx_000"));
    t.frame(vec![]);
    let before = t.app.now();
    let compared = result(&t.app.details).unwrap().clone();
    for (name, _) in &files {
        t.open(name);
        assert!(t.app.status.starts_with("Could not open") && t.app.suspect.is_none(), "{name}: {}", t.app.status);
        assert!(!t.app.status.contains("--from"), "{name}: {}", t.app.status);
        choose(&mut t.app.details, &t.folder.path(name));
        t.frame(vec![]);
        assert!(error(&t.app.details).is_some_and(|e| e.starts_with("Could not read")), "{name}");
        assert!(*result(&t.app.details).unwrap() == compared, "{name}: the comparison from before");
        let now = t.app.now();
        assert!(now.save.bytes() == before.save.bytes() && now.pending == before.pending && t.app.unsaved(), "{name}");
        assert!(t.app.session.as_ref().unwrap().path.ends_with("ffx_012"));
        assert!(t.app.history.next(Move::Undo).is_some(), "{name}: the edit can still be undone");
    }
    // Compared as a file to be careful with, and opened only after a question.
    choose(&mut t.app.details, &t.folder.path("damaged"));
    t.frame(vec![]);
    assert!(error(&t.app.details).is_none() && result(&t.app.details).is_some());
    t.open("damaged");
    assert!(t.app.suspect.is_some());
    assert!(t.folder.untouched());
}

/// The first screen offers the saves folder only if there is one, and never once a save is open.
#[test]
fn the_saves_folder_is_offered_when_there_is_one() {
    assert!(!Test::nothing_open(&[]).has(OPEN_SAVES_FOLDER));
    let mut t = in_saves_folder(&[("ffx_012", LATER)]);
    assert!(t.has(OPEN_SAVES_FOLDER));
    t.open("ffx_012");
    assert!(!t.has(OPEN_SAVES_FOLDER));
}

/// Generating a save takes two clicks, adds one file and leaves the others alone. The new save opens without edits
/// or warnings.
#[test]
fn generating_a_save_adds_one_file() {
    use ffx_core::sphere::Grid;
    let mut t = in_saves_folder(&[("ffx_000", EARLY), ("ffx_001", LATER)]);
    for label in [GENERATE, "Expert"] {
        assert!(t.folder.untouched() && t.app.session.is_none());
        t.click_start(label);
    }
    let made = t.folder.path("ffx_002");
    assert_eq!(open_file(&t), made);
    assert_eq!(Grid::read(t.app.opened()), Ok(Grid::Expert));
    assert!(crate::warnings::list(t.app.opened()).is_empty());
    assert!(!t.app.unsaved() && t.app.status.starts_with("Created"), "{}", t.app.status);
    assert!(!t.folder.untouched());
    std::fs::remove_file(made).unwrap();
    assert!(t.folder.untouched(), "the other files");
}

/// New is only there while a save is open. With unsaved edits it asks first, and nothing is written before the answer.
#[test]
fn new_asks_before_it_discards_edits() {
    let mut t = in_saves_folder(&[("ffx_001", LATER)]);
    assert!(!t.has("New ⏷"), "the first screen has its own button");
    t.open("ffx_001");
    edit_and_toggle(&mut t.app);
    for answer in ["Cancel", "Discard and continue"] {
        t.click("New ⏷");
        t.click_start("Standard");
        assert!(!t.shown().iter().any(|t| t.label.starts_with("Expert Sphere")), "the menu closes");
        assert!(t.folder.untouched() && t.app.unsaved() && open_file(&t).ends_with("ffx_001"), "before {answer}");
        t.click(answer);
        assert!(t.app.pending_open.is_none());
        assert_eq!(t.folder.untouched(), answer == "Cancel");
        assert_eq!(t.app.unsaved(), answer == "Cancel");
    }
    assert!(open_file(&t).ends_with("ffx_002"));
    // Without edits there is nothing to ask.
    t.click("New ⏷");
    t.click_start("Expert");
    assert!(open_file(&t).ends_with("ffx_003"));
    for made in ["ffx_002", "ffx_003"] {
        std::fs::remove_file(t.folder.path(made)).unwrap();
    }
    assert!(t.folder.untouched(), "the save that was open");
}

/// New Game+ from the open save: a note first, then the question about unsaved edits. They only get into the copy if
/// they are saved, and the save it is from is never changed otherwise.
#[test]
fn new_game_plus_makes_a_new_file() {
    let mut t = in_saves_folder(&[("ffx_001", LATER)]);
    let gil = |t: &Test| GIL_FIELD.read(t.app.opened()).unwrap();
    let mut made = 1;
    for answer in [None, Some("Cancel"), Some("Discard and continue"), Some("Save and continue")] {
        t.open("ffx_001");
        let before = gil(&t);
        if answer.is_some() {
            t.app.change(|s| GIL_FIELD.write(s, 4321));
        }
        t.click("New ⏷");
        t.click_start("From ffx_001");
        t.click("Cancel");
        assert!(t.app.plus_note.is_none() && open_file(&t).ends_with("ffx_001") && !t.folder.path(&format!("ffx_{:03}", made + 1)).exists());
        t.click("New ⏷");
        t.click_start("From ffx_001");
        t.click("Create New Game+");
        if let Some(answer) = answer {
            assert!(open_file(&t).ends_with("ffx_001"), "it asks first");
            t.click(answer);
        }
        if answer == Some("Cancel") {
            assert!(open_file(&t).ends_with("ffx_001") && t.app.unsaved());
            continue;
        }
        made += 1;
        assert!(open_file(&t).ends_with(format!("ffx_{made:03}")), "{answer:?}: {}", t.app.status);
        assert_eq!(ffx_core::chapter::story(t.app.opened()), 0);
        let saved = answer == Some("Save and continue");
        assert_eq!(gil(&t), if saved { 4321 } else { before });
        assert!(!t.app.unsaved());
        assert_eq!(std::fs::read(t.folder.path("ffx_001")).unwrap() == LATER, !saved, "{answer:?}");
    }
}

/// With every number up to 199 taken, a new save and Save As both warn first, and nothing is written.
#[test]
fn a_full_folder_gives_a_warning() {
    let names: Vec<_> = (1..=199).map(|n| format!("ffx_{n:03}")).collect();
    let mut t = in_saves_folder(&names.iter().map(|n| (n.as_str(), LATER)).collect::<Vec<_>>());
    let warned = |t: &Test| t.app.full_folder.as_ref().map(|f| f.save_as);
    t.click_start(GENERATE);
    t.click_start("Expert");
    assert!(warned(&t) == Some(false) && t.app.session.is_none());
    t.click("OK");
    assert_eq!(warned(&t), None);
    t.open("ffx_199");
    // New says so at once, without asking to discard edits for nothing.
    edit_and_toggle(&mut t.app);
    t.click("New ⏷");
    t.click_start("Expert");
    assert!(warned(&t) == Some(false) && t.app.pending_open.is_none() && t.app.unsaved());
    t.click("OK");
    t.click("New ⏷");
    t.click_start("From ffx_199");
    assert!(warned(&t).is_some() && t.app.plus_note.is_none());
    t.click("OK");
    t.click("Save As…");
    assert_eq!(warned(&t), Some(true));
    t.click("Cancel");
    assert_eq!(warned(&t), None);
    assert!(t.folder.untouched());
}

/// What something else may leave in the open file: junk, damage, and other saves, also for other platforms.
/// `None` is no file at all.
fn changed_files() -> Vec<(&'static str, Option<Vec<u8>>)> {
    let mut random = ffx_core::sphere::SplitMix(2027);
    let mut noise = |len: usize| (0..len).map(|_| random.below(256) as u8).collect::<Vec<u8>>();
    let with_checksum = |mut raw: Vec<u8>| {
        let mut s = crate::tests::fixtures::save(&raw);
        s.finalize(true);
        raw[..s.bytes().len()].copy_from_slice(s.bytes());
        raw
    };
    let mut wrong_checksum = LATER.to_vec();
    wrong_checksum[300] ^= 1;
    let mut block = LATER.to_vec();
    block[8000..12_000].copy_from_slice(&noise(4000));
    let mut half = LATER.to_vec();
    half[..13_000].fill(0);
    let switch = {
        let t = Test::new();
        t.app.session.as_ref().unwrap().export(Platform::Switch).unwrap().bytes
    };
    vec![
        ("missing", None),
        ("empty", Some(vec![])),
        ("truncated", Some(LATER[..13_000].to_vec())),
        ("truncated to a PS2 save", Some(LATER[..25_848].to_vec())),
        ("truncated to a PS3 save", Some(LATER[..26_872].to_vec())),
        ("zeros", Some(vec![0; 26_880])),
        ("random", Some(noise(26_880))),
        ("random with a checksum", Some(with_checksum(noise(26_880)))),
        ("wrong checksum", Some(wrong_checksum)),
        ("half of it zeros", Some(half)),
        ("partly random", Some(block.clone())),
        ("partly random with a checksum", Some(with_checksum(block))),
        ("another save", Some(EARLY.to_vec())),
        ("a Switch save", Some(switch)),
    ]
}

fn write_or_remove(path: &Path, file: &Option<Vec<u8>>) {
    match file {
        Some(raw) => std::fs::write(path, raw).unwrap(),
        None => std::fs::remove_file(path).unwrap(),
    }
}

/// Whatever something else did to the open file, Revert gives the save as it was opened, and Undo the edits.
#[test]
fn revert_takes_nothing_from_a_changed_file() {
    for (name, file) in changed_files() {
        let mut t = Test::new();
        let start = t.app.now();
        edit_and_toggle(&mut t.app);
        t.frame(vec![]);
        let edited = t.app.now();
        let path = t.folder.path("ffx_012");
        write_or_remove(&path, &file);
        t.click("Revert");
        let now = t.app.now();
        assert!(now.save.bytes() == start.save.bytes() && now.pending == start.pending && !t.app.unsaved(), "{name}");
        assert!(t.app.suspect.is_none() && t.app.session.as_ref().unwrap().opened.platform == Platform::Steam, "{name}");
        t.undo();
        let now = t.app.now();
        assert!(now.save.bytes() == edited.save.bytes() && now.pending == edited.pending && t.app.unsaved(), "{name}");
        assert!(std::fs::read(&path).ok() == file, "{name}: Revert and Undo write nothing");
    }
}

/// After a save, Revert goes back to that and not to what was opened.
#[test]
fn revert_goes_back_to_the_last_save() {
    let mut t = Test::new();
    edit_and_toggle(&mut t.app);
    t.app.save();
    let saved = t.app.now();
    std::fs::write(t.folder.path("ffx_012"), b"junk").unwrap();
    t.app.change(|s| GIL_FIELD.write(s, 4321));
    t.click("Revert");
    assert!(t.app.now().save.bytes() == saved.save.bytes() && !t.app.unsaved());
}

/// Save asks before it replaces what something else wrote. The first backup is the save as it was opened, and one that
/// is already there stays.
#[test]
fn saving_over_a_changed_file_asks_first() {
    for had_backup in [false, true] {
        for (name, file) in changed_files() {
            let mut t = Test::new();
            let (path, bak) = (t.folder.path("ffx_012"), t.folder.path("ffx_012.bak"));
            if had_backup {
                t.app.change(|s| GIL_FIELD.write(s, 1));
                t.app.save();
            }
            t.app.change(|s| GIL_FIELD.write(s, 4321));
            write_or_remove(&path, &file);
            t.click("Save");
            assert_eq!(t.has("Save anyway"), file.is_some(), "{name}");
            if file.is_some() {
                t.click("Cancel");
                assert!(std::fs::read(&path).ok() == file && t.app.unsaved() && bak.exists() == had_backup, "{name}");
                t.click("Save");
                t.click("Save anyway");
            }
            assert!(!t.app.unsaved(), "{name}: {}", t.app.status);
            assert!(had_backup || file.is_some() || !bak.exists(), "{name}: nothing was replaced");
            if bak.exists() {
                assert!(std::fs::read(&bak).unwrap() == LATER, "{name}");
            }
            // The next save has nothing to ask.
            t.app.change(|s| GIL_FIELD.write(s, 1234));
            t.click("Save");
            assert!(!t.has("Save anyway") && !t.app.unsaved(), "{name}");
            t.open("ffx_012");
            assert_eq!(GIL_FIELD.read(t.app.opened()), Ok(1234), "{name}");
        }
    }
}

/// A file dropped on the window.
#[derive(Debug)]
struct Dropped(PathBuf);

impl egui::DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

/// Everything else that handles files: opening, dropping a file on the window, reverting, and quitting
/// without saving.
#[test]
fn opening_reverting_and_quitting_write_nothing() {
    let mut damaged = EARLY.to_vec();
    damaged[300] ^= 1;
    let mut t = Test::nothing_open(&[("ffx_012", LATER), ("ffx_000", EARLY), ("other", &damaged)]);
    let drop_file = |t: &mut Test, name: &str| {
        let file = Dropped(t.folder.path(name));
        t.run(egui::RawInput { dropped_files: vec![Arc::new(file)], ..Default::default() });
        assert!(t.folder.untouched(), "dropping {name}");
    };

    drop_file(&mut t, "ffx_012");
    assert!(t.app.session.is_some());
    edit_and_toggle(&mut t.app);
    drop_file(&mut t, "ffx_000");
    let Some(ToOpen::File(waiting)) = t.app.pending_open.take() else { panic!("asks before it discards the edits") };
    t.app.open(&waiting);
    assert!(t.folder.untouched(), "discarding the edits for another file");

    edit_and_toggle(&mut t.app);
    t.open("ffx_000");
    assert!(!t.app.unsaved() && t.folder.untouched(), "reverting");

    drop_file(&mut t, "other");
    let (odd, _) = t.app.suspect.take().expect("asks about a damaged save");
    t.app.show_session(odd);
    t.frame(vec![]);
    assert!(t.folder.untouched(), "opening it anyway");

    t.open("ffx_000");
    edit_and_toggle(&mut t.app);
    t.app.close_choice(&t.ctx, CloseChoice::Cancel);
    assert!(!t.app.allow_close && t.folder.untouched(), "staying after all");
    t.app.close_choice(&t.ctx, CloseChoice::Discard);
    assert!(t.app.allow_close);
    drop(t.app);
    assert!(t.folder.untouched(), "quitting without saving");
}

/// Ctrl+Q closes the window, which asks about unsaved edits as its close button does.
#[test]
fn ctrl_q_asks_to_close() {
    let mut t = Test::new();
    let input = egui::RawInput { events: key(egui::Modifiers::COMMAND, egui::Key::Q).into(), ..Default::default() };
    let out = t.run(input);
    let commands = &out.viewport_output[&egui::ViewportId::ROOT].commands;
    assert!(commands.contains(&egui::ViewportCommand::Close), "{commands:?}");
}

/// The list under the button on the first screen is as wide as the button.
#[test]
fn the_new_save_menu_is_as_wide_as_its_button() {
    let mut t = Test::nothing_open(&[]);
    let button = format!("{} ⏷", tr(GENERATE));
    let at = t.at(&button);
    t.click(&button);
    let grid = t.at("Standard Sphere Grid");
    assert!(grid.width() > at.width() - 40.0 && grid.width() <= at.width(), "{grid} {at}");
}

/// Advanced Override is a tick box in a menu: the menu stays open for it, and closes for a button.
#[test]
fn a_tick_box_leaves_its_menu_open() {
    let mut t = Test::new();
    t.click("More ⏷");
    t.click("Advanced Override");
    assert!(t.app.chars.advanced_override && t.has("Remove All Abilities"));
    t.click("Remove All Abilities");
    assert!(!t.has("Advanced Override"));
}

/// The first screen offers drag and drop only where the window can take it.
#[test]
fn the_first_screen_says_how_to_open_a_save() {
    let mut t = Test::nothing_open(&[]);
    for (takes_drops, says) in [(true, DROP_OR_OPEN), (false, ONLY_OPEN)] {
        t.app.takes_drops = takes_drops;
        let texts = t.texts();
        let shown = [DROP_OR_OPEN, ONLY_OPEN].map(|text| texts.iter().any(|shown| *shown == tr(text)));
        assert_eq!(shown, [says == DROP_OR_OPEN, says == ONLY_OPEN], "{texts:?}");
    }
}
