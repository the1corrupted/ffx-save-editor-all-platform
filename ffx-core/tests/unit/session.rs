//! Tests of `ffx-core/src/session.rs`.

use super::*;
use crate::misc::GIL_FIELD;
use crate::save::{crc_status, CrcStatus, SAVE_LEN};
use crate::tests::fixtures::{Folder, AEON_SOUL_BEFORE, EARLY, KEYSPHERE_BEFORE, LATER};

/// This file, open as `ffx_000` in a folder of its own.
fn opened(file: &[u8]) -> (Folder, Session) {
    let dir = Folder::new();
    let p = dir.join("ffx_000");
    std::fs::write(&p, file).unwrap();
    let s = Session::open(&p, None).unwrap();
    (dir, s)
}

fn reopen(s: &Session) -> Session {
    Session::open(&s.path, None).unwrap()
}

fn is_valid(raw: &[u8]) -> bool {
    matches!(crc_status(raw), CrcStatus::Valid(_))
}

/// A mismatched save is matched in memory, shows as unsaved, and reaches the file only on save.
#[test]
fn opening_matches_abilities_and_grid() {
    let (_dir, mut s) = opened(KEYSPHERE_BEFORE);
    assert!(s.dirty);
    assert_eq!(s.opened_note().unwrap(), "Switched on to match abilities and sphere grid: Tidus Cheer, Lulu Focus");
    assert_eq!(std::fs::read(&s.path).unwrap(), KEYSPHERE_BEFORE);
    assert!(s.on_disk.bytes()[..] == KEYSPHERE_BEFORE[..s.on_disk.bytes().len()], "kept as it is in the file");
    s.save().unwrap();
    assert!(s.on_disk.bytes() == s.saved.bytes());
    let again = reopen(&s);
    assert!(!again.dirty && again.opened_note().is_none());
}

/// Nodes unlocked in an editor have no trails, and opening the save adds none.
#[test]
fn opening_adds_no_trails() {
    for file in [AEON_SOUL_BEFORE, LATER] {
        let (_dir, s) = opened(file);
        assert!(!s.dirty && s.opened_note().is_none());
        assert!(s.opened.save.bytes() == s.on_disk.bytes());
    }
}

#[test]
fn open_edit_save_reload_with_backup() {
    let (dir, mut s) = opened(EARLY);
    assert_eq!(s.opened.platform, Platform::Steam);
    GIL_FIELD.write(&mut s.opened.save, 12345).unwrap();
    let msgs = s.save().unwrap();
    assert!(msgs.iter().any(|m| m.starts_with("Backup")));
    assert_eq!(std::fs::read(dir.join("ffx_000.bak")).unwrap(), EARLY);

    let mut again = reopen(&s);
    assert_eq!(GIL_FIELD.read(&again.opened.save).unwrap(), 12345);
    assert!(is_valid(again.opened.save.bytes()));
    // a second save must not replace the first backup
    assert!(!again.save().unwrap().iter().any(|m| m.starts_with("Backup")));
    assert_eq!(std::fs::read(dir.join("ffx_000.bak")).unwrap(), EARLY);
}

/// Whatever something else writes into the file, the backup is what was opened, byte for byte, and reverting gives the
/// save as last opened or saved.
#[test]
fn the_backup_and_revert_dont_come_from_the_disk() {
    let (dir, mut s) = opened(EARLY);
    assert!(!s.changed_on_disk());
    std::fs::write(&s.path, b"junk").unwrap();
    assert!(s.changed_on_disk());
    GIL_FIELD.write(&mut s.opened.save, 12345).unwrap();
    s.save().unwrap();
    assert_eq!(std::fs::read(dir.join("ffx_000.bak")).unwrap(), EARLY);
    assert!(!s.changed_on_disk());

    std::fs::remove_file(&s.path).unwrap();
    assert!(!s.changed_on_disk(), "nothing there to lose");
    GIL_FIELD.write(&mut s.opened.save, 54321).unwrap();
    s.language = Some(Language::Japanese);
    s.revert().unwrap();
    assert_eq!((GIL_FIELD.read(&s.opened.save), s.language, s.dirty), (Ok(12345), Some(Language::English), false));
    s.save().unwrap();
    assert_eq!(GIL_FIELD.read(&reopen(&s).opened.save), Ok(12345));
}

/// Reverting gives what opening the same file does, for every layout, also after Save As under a name that says
/// nothing about it.
#[test]
fn revert_is_like_opening_the_file_again() {
    for file in [EARLY, LATER, KEYSPHERE_BEFORE, &LATER[..SAVE_LEN], &LATER[..crate::format::PS_LEN]] {
        let (dir, mut s) = opened(file);
        let state = |s: &Session| (s.opened.save.bytes().to_vec(), s.saved.bytes().to_vec(), s.on_disk.bytes().to_vec(), s.synced.clone(), s.language, s.dirty);
        let start = state(&s);
        GIL_FIELD.write(&mut s.opened.save, 12345).unwrap();
        s.revert().unwrap();
        assert!(state(&s) == start && state(&reopen(&s)) == start);
        s.save_as(&dir.join("other")).unwrap();
        let platform = s.opened.platform;
        s.revert().unwrap();
        assert!(state(&s) == state(&Session::open(&s.path, Some(platform)).unwrap()));
    }
}

/// PS2-size saves written by the game carry a valid checksum; one without any stays without.
#[test]
fn ps2_saves_keep_having_or_not_having_a_checksum() {
    let with = LATER[..SAVE_LEN].to_vec();
    let mut without = with.clone();
    for o in [26, 27, 25844, 25845] {
        without[o] = 0;
    }
    for (raw, has) in [(with, true), (without, false)] {
        let (_dir, mut s) = opened(&raw);
        assert_eq!(s.opened.platform, Platform::Ps2);
        GIL_FIELD.write(&mut s.opened.save, 12345).unwrap();
        s.save().unwrap();
        let back = reopen(&s);
        assert!(back.opened.detection.suspect.is_none());
        let status = crc_status(back.opened.save.bytes());
        assert!(if has { matches!(status, CrcStatus::Valid(_)) } else { status == CrcStatus::Unset }, "{status:?}");
        // Steam always needs one.
        let ex = back.export(Platform::Steam).unwrap();
        assert!(is_valid(&ex.bytes));
    }
    // Converting a Steam save to PS2 keeps a valid checksum too.
    let ex = opened(LATER).1.export(Platform::Ps2).unwrap();
    assert_eq!(ex.bytes.len(), 25848);
    assert!(is_valid(&ex.bytes));
}

#[test]
fn picked_language_is_written() {
    let (_dir, mut s) = opened(LATER);
    assert_eq!((s.language, s.language_changed()), (Some(Language::English), false));
    s.language = Some(Language::Japanese);
    assert!(s.language_changed());
    // An export has it without touching the open save.
    let ex = s.export(Platform::Switch).unwrap();
    assert_eq!(ex.bytes[8 + language::LANGUAGE_OFFSET], 0);
    assert!(s.language_changed());
    s.save().unwrap();
    assert!(!s.dirty && !s.language_changed());
    let back = reopen(&s);
    assert_eq!(back.language, Some(Language::Japanese));
    assert!(is_valid(back.opened.save.bytes()));
}

#[test]
fn ps2_export_has_the_language_of_the_names_unless_another_is_picked() {
    let mut raw = LATER[..SAVE_LEN].to_vec();
    raw[language::LANGUAGE_OFFSET] = 0;
    let (_dir, mut s) = opened(&raw);
    assert_eq!(s.opened.platform, Platform::Ps2);
    assert!(!s.language_changed());
    assert_eq!(s.language, Some(Language::English));
    let ex = s.export(Platform::Steam).unwrap();
    assert_eq!(ex.bytes[language::LANGUAGE_OFFSET], 1);
    assert_eq!(crate::misc::character_name(&Save::from_bytes(&ex.bytes[..SAVE_LEN]).unwrap(), 0).unwrap(), "Tidus");
    s.language = Some(Language::Spanish);
    assert_eq!(s.export(Platform::Steam).unwrap().bytes[language::LANGUAGE_OFFSET], 3);
    s.save().unwrap();
    assert_eq!(std::fs::read(&s.path).unwrap()[language::LANGUAGE_OFFSET], 0, "a PS2 save keeps its own");
}

#[test]
fn next_slot_counts_up_by_one() {
    for (name, next) in [("ffx_003", "ffx_004"), ("ffx_009", "ffx_010"), ("ffx_099", "ffx_100"), ("ffx_198", "ffx_199")] {
        assert_eq!(next_slot(name).as_deref(), Some(next));
    }
    for name in ["ffx_199", "ffx_212", "ffx_999", "ffx_XXX", "ffx_000.work", "ffx_12", "ffx_+12", "ffx2_003", "SAVES", "data0003.bin", ""] {
        assert_eq!(next_slot(name), None, "{name}");
    }
}

/// Save As follows the same backup rule as Save, for the open file and for any other.
#[test]
fn save_as_backs_up_a_file_it_overwrites() {
    let dir = Folder::new();
    let (p, other, new) = (dir.join("x"), dir.join("other"), dir.join("new"));
    std::fs::write(&p, EARLY).unwrap();
    std::fs::write(&other, LATER).unwrap();
    for (path, original) in [(&p, EARLY), (&other, LATER)] {
        let bak = path.with_extension("bak");
        let mut s = Session::open(&p, None).unwrap();
        GIL_FIELD.write(&mut s.opened.save, 12345).unwrap();
        assert!(s.save_as(path).unwrap().iter().any(|m| m.starts_with("Backup")));
        assert_eq!(std::fs::read(&bak).unwrap(), original);
        // The first backup stays.
        GIL_FIELD.write(&mut s.opened.save, 54321).unwrap();
        assert!(!s.save_as(path).unwrap().iter().any(|m| m.starts_with("Backup")));
        assert_eq!(std::fs::read(&bak).unwrap(), original);
    }
    let mut s = Session::open(&p, None).unwrap();
    s.save_as(&new).unwrap();
    assert_eq!(s.path, new);
    assert!(new.exists() && !new.with_extension("bak").exists(), "nothing to back up");
}

/// Whatever changed the originals, every file has the copies right.
#[test]
fn every_file_has_the_right_gil_time_and_primer_count_twice() {
    use crate::actions::PRIMERS;
    use crate::{chapter, misc};
    let check = |s: &Save, primers: u8| {
        assert_eq!((s.uint(20, 4), s.uint(16, 4), s.u8(3212)), (GIL_FIELD.read(s), Ok(misc::game_time(s)), Ok(primers)));
    };
    for (file, chapter, primers) in [(EARLY, 109, None), (LATER, 0, None), (LATER, 60, Some(3))] {
        let (_dir, mut s) = opened(file);
        chapter::all()[chapter].apply(&mut s.opened.save);
        GIL_FIELD.write(&mut s.opened.save, 123_456).unwrap();
        misc::PLAY_TIME_FIELD.write(&mut s.opened.save, 654_321).unwrap();
        if let Some(n) = primers {
            PRIMERS.iter().enumerate().try_for_each(|(i, f)| f.write(&mut s.opened.save, i < n).map(|_| ())).unwrap();
        }
        let held = PRIMERS.iter().filter(|f| f.is_on(&s.opened.save).unwrap()).count();
        assert!(primers.is_none_or(|n| n == held));
        let ex = s.export(Platform::Switch).unwrap();
        let exported = detect::open(ex.bytes, ex.file_name, None).unwrap();
        assert_eq!(exported.platform, Platform::Switch);
        check(&exported.save, held as u8);
        s.save().unwrap();
        check(&s.on_disk, held as u8);
        check(&reopen(&s).opened.save, held as u8);
    }
}

#[test]
fn save_as_never_writes_a_quantity_on_an_empty_slot() {
    use crate::edit::{inventory, inventory_slot, ITEM_QUANTITIES_OFFSET};
    let (dir, mut s) = opened(LATER);
    let empty = inventory(&s.opened.save).unwrap().iter().position(|x| x.is_empty()).unwrap();
    s.opened.save.bytes_mut()[ITEM_QUANTITIES_OFFSET + empty] = 99;
    // Export clears it in its copy too.
    let ex = s.export(Platform::Switch).unwrap();
    let reopened = detect::open(ex.bytes, ex.file_name, Some(Platform::Switch)).unwrap();
    assert_eq!(inventory_slot(&reopened.save, empty).unwrap().quantity, 0);
    let msgs = s.save_as(&dir.join("y")).unwrap();
    assert!(msgs.iter().any(|m| m.contains(&format!("slot(s) {}", empty + 1))), "{msgs:?}");
    let back = reopen(&s);
    assert_eq!(inventory_slot(&back.opened.save, empty).unwrap().quantity, 0);
    assert!(is_valid(back.opened.save.bytes()));
}

/// The files in a folder, by name.
fn files(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// The new file can't be made, as on a full disk. The old one is still whole, and the edit can be saved later.
#[test]
fn a_save_that_fails_leaves_the_file_alone() {
    let (dir, mut s) = opened(EARLY);
    let in_the_way = unfinished(&std::fs::canonicalize(&s.path).unwrap());
    std::fs::create_dir(&in_the_way).unwrap();
    GIL_FIELD.write(&mut s.opened.save, 12345).unwrap();
    s.dirty = true;
    let why = s.save().unwrap_err();
    assert!(why.contains("ffx_000"), "{why}");
    assert!(std::fs::read(&s.path).unwrap() == EARLY && s.dirty && !s.changed_on_disk());

    std::fs::remove_dir(&in_the_way).unwrap();
    s.save().unwrap();
    assert_eq!(GIL_FIELD.read(&reopen(&s).opened.save), Ok(12345));
    assert_eq!(files(&dir), ["ffx_000", "ffx_000.bak"], "nothing left over");
}

#[test]
fn writing_makes_or_replaces_a_file_and_nothing_else() {
    let dir = Folder::new();
    let p = dir.join("a");
    for bytes in [&b"first"[..], b"2nd"] {
        write_file(&p, bytes).unwrap();
        assert_eq!((std::fs::read(&p).unwrap(), files(&dir)), (bytes.to_vec(), vec!["a".to_string()]));
    }
    std::fs::create_dir(dir.join("folder")).unwrap();
    assert!(write_file(&dir.join("folder"), b"x").is_err());
    assert!(write_file(&dir.join("missing").join("a"), b"x").is_err());
    assert_eq!(files(&dir), ["a", "folder"]);
}

#[cfg(unix)]
#[test]
fn a_replaced_file_keeps_its_link_and_permissions() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let dir = Folder::new();
    let (file, link) = (dir.join("file"), dir.join("link"));
    std::fs::write(&file, b"old").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    symlink(&file, &link).unwrap();
    write_file(&link, b"new").unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(std::fs::read(&file).unwrap(), b"new");
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
}

/// Without a backup, the file isn't overwritten either. The backup's name is too long here.
#[cfg(unix)]
#[test]
fn a_backup_that_fails_stops_the_save() {
    let (dir, mut s) = opened(EARLY);
    let long = dir.join("x".repeat(253));
    std::fs::write(&long, EARLY).unwrap();
    GIL_FIELD.write(&mut s.opened.save, 12345).unwrap();
    let why = s.save_as(&long).unwrap_err();
    assert!(why.starts_with("backup failed"), "{why}");
    assert!(std::fs::read(&long).unwrap() == EARLY);
    assert!(back_up(&long, None).is_err());
}
