//! File-level session logic shared by the GUI (and testable without a display):
//! open, edit, save in place (with a one-time backup), save as, and export.

use crate::abilities;
use crate::actions;
use crate::changes::{self, Changes};
use crate::detect::{self, Opened};
use crate::edit::CHARACTERS;
use crate::format::Export;
use crate::language::{self, Language};
use crate::platform::Platform;
use crate::save::Save;
use crate::trails;
use crate::translate::{self, tr};
use std::path::{Path, PathBuf};

/// Copy a file to `<name>.bak` before it is first overwritten. Returns the copy's path, or `None`
/// if there already is one or nothing to copy.
pub fn back_up(path: &Path) -> Result<Option<PathBuf>, String> {
    let mut bak = path.as_os_str().to_owned();
    bak.push(".bak");
    let bak = PathBuf::from(bak);
    if bak.exists() || !path.exists() {
        return Ok(None);
    }
    std::fs::copy(path, &bak).map_err(|e| tr!("backup failed: {why}", why = e))?;
    Ok(Some(bak))
}

/// The highest number the editor gives a save. The game's load screen lists `ffx_199` but not `ffx_200`.
pub(crate) const LAST_SLOT: u16 = 199;

/// What the game calls the file of a save slot: `ffx_003`.
pub(crate) fn slot_name(number: u16) -> String {
    format!("ffx_{number:03}")
}

/// The file name with the next number up, for Save As to suggest: `ffx_003` gives `ffx_004`, whether
/// or not that file exists. `None` if the name isn't `ffx_` and three digits, or if the game
/// wouldn't list the next one (`LAST_SLOT`).
pub fn next_slot(name: &str) -> Option<String> {
    let number = name.strip_prefix("ffx_").filter(|n| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()))?;
    let next = number.parse::<u16>().ok()? + 1;
    (next <= LAST_SLOT).then(|| slot_name(next))
}

pub struct Session {
    pub path: PathBuf,
    pub opened: Opened,
    /// The save exactly as it is in the file, without what `open` matched. For comparing it with another file.
    pub on_disk: Save,
    /// The save as it was last opened or saved, for the Discard buttons to go back to.
    pub saved: Save,
    pub dirty: bool,
    /// Empty inventory slots (0-based) whose stray quantity the last `render` set back to 0.
    pub cleared: Vec<usize>,
    /// Abilities and sphere grid nodes that didn't agree in the file and were matched when it was
    /// opened (see `abilities::sync`). Empty once that is saved.
    pub synced: Vec<(usize, &'static str)>,
    /// Sphere grid trails that were missing in the file and were filled in when it was opened (see
    /// `trails::fill_in`): the character and how many links. Empty once that is saved.
    pub trails: Vec<(usize, usize)>,
    /// The language to write (see `language::default_choice`). `None` leaves it as it is.
    pub language: Option<Language>,
}

impl Session {
    pub fn open(path: &Path, forced: Option<Platform>) -> Result<Session, String> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let mut opened = detect::open(raw, name, forced)?;
        let language = language::default_choice(&opened.save);
        let on_disk = opened.save.clone();
        let synced = abilities::sync(&mut opened.save)?;
        let trails = trails::fill_in(&mut opened.save)?;
        let mut s = Session { path: path.to_path_buf(), on_disk, saved: opened.save.clone(), opened, dirty: false, cleared: vec![], synced, trails, language };
        s.dirty = s.changed_by_opening();
        Ok(s)
    }

    /// `open` matched or filled in something that isn't in the file yet.
    pub fn changed_by_opening(&self) -> bool {
        !self.synced.is_empty() || !self.trails.is_empty()
    }

    /// A language was picked that saving in place would write. For a PS2 save the choice only
    /// matters to an export.
    pub fn language_changed(&self) -> bool {
        self.opened.platform != Platform::Ps2 && self.language.is_some_and(|l| l.byte() != language::stored(&self.opened.save))
    }

    /// What a save would change in the file. `after` is the open save with everything in it that still waits for
    /// a save, such as pending sphere grid changes.
    pub fn changes(&self, after: &Save) -> Result<Changes, String> {
        let mut c = changes::between(&self.saved, after, &self.synced)?;
        c.add_trails(&self.trails);
        if let Some(l) = self.language.filter(|_| self.language_changed()) {
            c.add_language(&language::stored_name(&self.opened.save), l.name());
        }
        Ok(c)
    }

    /// Clear any quantity on an empty inventory slot, update what the save holds twice (`actions::sync_copies`), apply the Java stamp (+ CRC, see
    /// `Container::writes_crc`) and render the file bytes. Every write (Save, Save As, export) goes
    /// through here, so a slot with no item ID is never written with a quantity.
    pub fn render(&mut self) -> Vec<u8> {
        self.cleared = crate::edit::clear_empty_slot_quantities(&mut self.opened.save).unwrap_or_default();
        let _ = actions::sync_copies(&mut self.opened.save);
        let platform = self.opened.platform;
        if language::apply(&mut self.opened.save, platform, platform, self.language).is_some() {
            self.dirty = true;
        }
        self.opened.render()
    }

    /// Overwrite the opened file, keeping a `.bak` copy of the original the first time.
    pub fn save(&mut self) -> Result<Vec<String>, String> {
        self.save_as(&self.path.clone())
    }

    /// Write to `path` and carry on editing that file. One that is already there gets a `.bak` copy the
    /// first time.
    pub fn save_as(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let bytes = self.render();
        let mut msgs = vec![];
        if let Some(bak) = back_up(path)? {
            msgs.push(tr!("Backup written to {path}", path = bak.display()));
        }
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        self.path = path.to_path_buf();
        self.saved = self.opened.save.clone();
        self.on_disk = self.saved.clone();
        self.dirty = false;
        self.synced.clear();
        self.trails.clear();
        msgs.push(tr("Saved").to_string());
        msgs.extend(self.cleared_note());
        Ok(msgs)
    }

    /// A status line saying what `open` changed, if anything.
    pub fn opened_note(&self) -> Option<String> {
        let names: Vec<_> = self.trails.iter().map(|&(ch, _)| tr(CHARACTERS[ch])).collect();
        let trails = (!names.is_empty()).then(|| tr!("Filled in missing sphere grid trails for {names}", names = translate::list(&names)));
        let notes: Vec<_> = self.synced_note().into_iter().chain(trails).collect();
        (!notes.is_empty()).then(|| notes.join(" · "))
    }

    /// A status line naming what `open` matched between abilities and the sphere grid, if anything.
    fn synced_note(&self) -> Option<String> {
        if self.synced.is_empty() {
            return None;
        }
        let list: Vec<String> = self.synced.iter().map(|&(ch, name)| tr!("{who} {ability}", who = tr(CHARACTERS[ch]), ability = tr(name))).collect();
        Some(tr!("Switched on to match abilities and sphere grid: {abilities}", abilities = translate::list(&list)))
    }

    /// A status line naming the empty slots the last `render` cleared, if any.
    fn cleared_note(&self) -> Option<String> {
        if self.cleared.is_empty() {
            return None;
        }
        let list: Vec<String> = self.cleared.iter().map(|i| (i + 1).to_string()).collect();
        Some(tr!("Cleared a quantity on empty inventory slot(s) {slots}", slots = translate::list(&list)))
    }

    /// Build (but do not write) an export for another platform.
    /// Empty inventory slots have their quantity cleared in the exported copy, as on Save.
    pub fn export(&self, target: Platform) -> Result<Export, String> {
        let mut save = self.opened.save.clone();
        let _ = crate::edit::clear_empty_slot_quantities(&mut save);
        let _ = actions::sync_copies(&mut save);
        let custom = language::apply(&mut save, self.opened.platform, target, self.language);
        let mut ex = self.opened.container.export(&save, target, None)?;
        ex.notes.extend(custom.and(self.language).map(language::note));
        Ok(ex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{Folder, EARLY, LATER};
    use crate::misc::GIL_FIELD;

    /// A mismatched save is matched in memory, shows as unsaved, and reaches the file only on save.
    #[test]
    fn opening_matches_abilities_and_grid() {
        let dir = Folder::new("session-sync");
        let p = dir.join("ffx_000");
        std::fs::write(&p, crate::fixtures::KEYSPHERE_BEFORE).unwrap();
        let mut s = Session::open(&p, None).unwrap();
        assert!(s.dirty);
        assert_eq!(s.synced_note().unwrap(), "Switched on to match abilities and sphere grid: Tidus Cheer, Lulu Focus");
        assert_eq!(std::fs::read(&p).unwrap(), crate::fixtures::KEYSPHERE_BEFORE);
        assert!(s.on_disk.buf[..] == crate::fixtures::KEYSPHERE_BEFORE[..s.on_disk.buf.len()], "kept as it is in the file");
        s.save().unwrap();
        assert!(s.on_disk.buf == s.saved.buf);
        let again = Session::open(&p, None).unwrap();
        assert!(!again.dirty && again.synced_note().is_none());
    }

    /// Nodes unlocked in an editor, without the trails: they are filled in in memory, show as unsaved, and reach the file
    /// only on save.
    #[test]
    fn opening_fills_in_missing_trails() {
        let dir = Folder::new("session-trails");
        let p = dir.join("ffx_000");
        std::fs::write(&p, crate::fixtures::AEON_SOUL_BEFORE).unwrap();
        let mut s = Session::open(&p, None).unwrap();
        assert!(s.dirty && s.synced.is_empty());
        assert_eq!(s.opened_note().unwrap(), "Filled in missing sphere grid trails for Tidus, Kimahri, Wakka, Lulu");
        assert_eq!(s.changes(&s.opened.save).unwrap().text(), "4 sphere grid");
        assert_eq!(std::fs::read(&p).unwrap(), crate::fixtures::AEON_SOUL_BEFORE);
        s.save().unwrap();
        assert!(!s.changed_by_opening() && s.changes(&s.opened.save).unwrap().is_empty());
        let again = Session::open(&p, None).unwrap();
        assert!(!again.dirty && again.opened_note().is_none());
    }

    #[test]
    fn open_edit_save_reload_with_backup() {
        let dir = Folder::new("session-a");
        let p = dir.join("ffx_000");
        let original = EARLY;
        std::fs::write(&p, original).unwrap();

        let mut s = Session::open(&p, None).unwrap();
        assert_eq!(s.opened.platform, Platform::Steam);
        GIL_FIELD.write(&mut s.opened.save, 12345).unwrap();
        let msgs = s.save().unwrap();
        assert!(msgs.iter().any(|m| m.starts_with("Backup")));
        assert_eq!(std::fs::read(dir.join("ffx_000.bak")).unwrap(), original);

        let again = Session::open(&p, None).unwrap();
        assert_eq!(GIL_FIELD.read(&again.opened.save).unwrap(), 12345);
        assert!(matches!(again.opened.save.stored_crc(), (a, b) if a == b && a == again.opened.save.computed_crc()));
        // a second save must not replace the first backup
        let mut again = again;
        assert!(!again.save().unwrap().iter().any(|m| m.starts_with("Backup")));
        assert_eq!(std::fs::read(dir.join("ffx_000.bak")).unwrap(), original);
    }

    #[test]
    fn export_to_switch_reopens_as_switch() {
        let dir = Folder::new("session-b");
        let p = dir.join("ffx_012");
        std::fs::write(&p, LATER).unwrap();
        let s = Session::open(&p, None).unwrap();
        let ex = s.export(Platform::Switch).unwrap();
        let out = dir.join(ex.file_name);
        std::fs::write(&out, &ex.bytes).unwrap();
        let back = Session::open(&out, None).unwrap();
        assert_eq!(back.opened.platform, Platform::Switch);
        assert!(!ex.notes.is_empty());
    }

    /// PS2-size saves written by the game carry a valid checksum; one without any stays without.
    #[test]
    fn ps2_saves_keep_having_or_not_having_a_checksum() {
        let dir = Folder::new("session-ps2");
        let mut with = LATER[..crate::save::SAVE_LEN].to_vec();
        let mut without = with.clone();
        for o in [26, 27, 25844, 25845] {
            without[o] = 0;
        }
        for (raw, has) in [(&mut with, true), (&mut without, false)] {
            let p = dir.join(if has { "with" } else { "without" });
            std::fs::write(&p, &raw).unwrap();
            let mut s = Session::open(&p, None).unwrap();
            assert_eq!(s.opened.platform, Platform::Ps2);
            GIL_FIELD.write(&mut s.opened.save, 12345).unwrap();
            s.save().unwrap();
            let back = Session::open(&p, None).unwrap();
            assert!(back.opened.detection.suspect.is_none());
            let status = crate::save::crc_status(&back.opened.save.buf);
            assert_eq!(matches!(status, crate::save::CrcStatus::Valid(_)), has, "{status:?}");
            assert_eq!(matches!(status, crate::save::CrcStatus::Unset), !has, "{status:?}");
            // Steam always needs one.
            let ex = back.export(Platform::Steam).unwrap();
            assert!(matches!(crate::save::crc_status(&ex.bytes), crate::save::CrcStatus::Valid(_)));
        }
        // Converting a Steam save to PS2 keeps a valid checksum too.
        let p = dir.join("steam");
        std::fs::write(&p, LATER).unwrap();
        let ex = Session::open(&p, None).unwrap().export(Platform::Ps2).unwrap();
        assert_eq!(ex.bytes.len(), 25848);
        assert!(matches!(crate::save::crc_status(&ex.bytes), crate::save::CrcStatus::Valid(_)));
    }

    #[test]
    fn picked_language_is_written() {
        let dir = Folder::new("session-lang");
        let p = dir.join("x");
        std::fs::write(&p, LATER).unwrap();
        let mut s = Session::open(&p, None).unwrap();
        assert_eq!((s.language, s.language_changed()), (Some(Language::English), false));
        s.language = Some(Language::Japanese);
        assert!(s.language_changed());
        // An export has it without touching the open save.
        let ex = s.export(Platform::Switch).unwrap();
        assert_eq!(ex.bytes[8 + language::LANGUAGE_OFFSET], 0);
        assert!(s.language_changed());
        s.save().unwrap();
        assert!(!s.dirty && !s.language_changed());
        let back = Session::open(&p, None).unwrap();
        assert_eq!(back.language, Some(Language::Japanese));
        assert!(matches!(crate::save::crc_status(&back.opened.save.buf), crate::save::CrcStatus::Valid(_)));
    }

    #[test]
    fn ps2_export_keeps_the_detected_language_unless_another_is_picked() {
        let dir = Folder::new("session-lang-ps2");
        let p = dir.join("x");
        let mut raw = LATER[..crate::save::SAVE_LEN].to_vec();
        raw[language::LANGUAGE_OFFSET] = 0;
        std::fs::write(&p, raw).unwrap();
        let mut s = Session::open(&p, None).unwrap();
        assert_eq!(s.opened.platform, Platform::Ps2);
        assert!(!s.language_changed());
        assert_eq!(s.language, Some(Language::Japanese));
        assert_eq!(s.export(Platform::Steam).unwrap().bytes[language::LANGUAGE_OFFSET], 0);
        s.language = Some(Language::Spanish);
        assert_eq!(s.export(Platform::Steam).unwrap().bytes[language::LANGUAGE_OFFSET], 3);
        s.save().unwrap();
        assert_eq!(std::fs::read(&p).unwrap()[language::LANGUAGE_OFFSET], 0, "a PS2 save keeps its own");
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

    #[test]
    fn save_as_changes_path() {
        let dir = Folder::new("session-c");
        let p = dir.join("x");
        std::fs::write(&p, EARLY).unwrap();
        let mut s = Session::open(&p, None).unwrap();
        let q = dir.join("y");
        s.save_as(&q).unwrap();
        assert_eq!(s.path, q);
        assert!(Session::open(&q, None).is_ok());
    }

    /// Save As follows the same backup rule as Save, for the open file and for any other.
    #[test]
    fn save_as_backs_up_a_file_it_overwrites() {
        let dir = Folder::new("session-save-as-bak");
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
        assert!(new.exists() && !new.with_extension("bak").exists(), "nothing to back up");
    }

    /// Whatever changed the originals, every file has the copies right.
    #[test]
    fn every_file_has_the_right_gil_time_and_primer_count_twice() {
        use crate::actions::PRIMERS;
        use crate::{chapter, misc};
        let dir = Folder::new("session-copies");
        let p = dir.join("x");
        let check = |s: &Save, primers: u8| {
            assert_eq!((s.uint(20, 4), s.uint(16, 4), s.u8(3212)), (GIL_FIELD.read(s), Ok(misc::game_time(s)), Ok(primers)));
        };
        for (file, chapter, primers) in [(EARLY, 109, None), (LATER, 0, None), (LATER, 60, Some(3))] {
            std::fs::write(&p, file).unwrap();
            let mut s = Session::open(&p, None).unwrap();
            chapter::all()[chapter].apply(&mut s.opened.save);
            GIL_FIELD.write(&mut s.opened.save, 123_456).unwrap();
            misc::PLAY_TIME_FIELD.write(&mut s.opened.save, 654_321).unwrap();
            if let Some(n) = primers {
                PRIMERS.iter().enumerate().try_for_each(|(i, f)| f.write(&mut s.opened.save, i < n).map(|_| ())).unwrap();
            }
            let held = PRIMERS.iter().filter(|f| f.java_checked(&s.opened.save).unwrap()).count();
            assert!(primers.is_none_or(|n| n == held));
            let ex = s.export(Platform::Switch).unwrap();
            check(&detect::open(ex.bytes, ex.file_name, Some(Platform::Switch)).unwrap().save, held as u8);
            s.save().unwrap();
            check(&s.on_disk, held as u8);
            check(&Session::open(&p, None).unwrap().opened.save, held as u8);
        }
    }

    #[test]
    fn save_as_never_writes_a_quantity_on_an_empty_slot() {
        use crate::edit::{inventory, inventory_slot, ITEM_QUANTITIES_OFFSET};
        let dir = Folder::new("session-d");
        let p = dir.join("x");
        std::fs::write(&p, LATER).unwrap();
        let mut s = Session::open(&p, None).unwrap();
        let empty = inventory(&s.opened.save).unwrap().iter().position(|x| x.is_empty()).unwrap();
        s.opened.save.buf[ITEM_QUANTITIES_OFFSET + empty] = 99;
        let q = dir.join("y");
        // Export clears it in its copy too.
        let ex = s.export(Platform::Switch).unwrap();
        let reopened = detect::open(ex.bytes, ex.file_name, Some(Platform::Switch)).unwrap();
        assert_eq!(inventory_slot(&reopened.save, empty).unwrap().quantity, 0);
        let msgs = s.save_as(&q).unwrap();
        assert!(msgs.iter().any(|m| m.contains(&format!("slot(s) {}", empty + 1))), "{msgs:?}");
        let back = Session::open(&q, None).unwrap();
        assert_eq!(inventory_slot(&back.opened.save, empty).unwrap().quantity, 0);
        assert!(matches!(back.opened.save.stored_crc(), (a, b) if a == b && a == back.opened.save.computed_crc()));
    }
}
