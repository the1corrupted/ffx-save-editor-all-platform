//! File-level session logic shared by the GUI (and testable without a display):
//! open, edit, save in place (with a one-time backup), save as, and export.

use crate::detect::{self, Opened};
use crate::format::Export;
use crate::language::{self, Language};
use crate::platform::Platform;
use std::path::{Path, PathBuf};

pub struct Session {
    pub path: PathBuf,
    pub opened: Opened,
    pub dirty: bool,
    /// Empty inventory slots (0-based) whose stray quantity the last `render` set back to 0.
    pub cleared: Vec<usize>,
    /// The language to write (see `language::default_choice`). `None` leaves it as it is.
    pub language: Option<Language>,
}

impl Session {
    pub fn open(path: &Path, forced: Option<Platform>) -> Result<Session, String> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let opened = detect::open(raw, name, forced)?;
        let language = language::default_choice(&opened.save);
        Ok(Session { path: path.to_path_buf(), opened, dirty: false, cleared: vec![], language })
    }

    /// A language was picked that saving in place would write. For a PS2 save the choice only
    /// matters to an export.
    pub fn language_changed(&self) -> bool {
        self.opened.platform != Platform::Ps2 && self.language.is_some_and(|l| l.byte() != language::stored(&self.opened.save))
    }

    /// Clear any quantity on an empty inventory slot, apply the Java stamp (+ CRC, see
    /// `Container::writes_crc`) and render the file bytes. Every write (Save, Save As, export) goes
    /// through here, so a slot with no item ID is never written with a quantity.
    pub fn render(&mut self) -> Vec<u8> {
        self.cleared = crate::edit::clear_empty_slot_quantities(&mut self.opened.save).unwrap_or_default();
        let platform = self.opened.platform;
        if language::apply(&mut self.opened.save, platform, platform, self.language).is_some() {
            self.dirty = true;
        }
        let with_crc = self.opened.container.writes_crc(self.opened.container.format);
        self.opened.save.finalize(with_crc);
        self.opened.container.render_in_place(&self.opened.save)
    }

    /// Overwrite the opened file, keeping a `.bak` copy of the original the first time.
    pub fn save(&mut self) -> Result<Vec<String>, String> {
        let bytes = self.render();
        let mut msgs = vec![];
        let mut bak = self.path.as_os_str().to_owned();
        bak.push(".bak");
        let bak = PathBuf::from(bak);
        if !bak.exists() {
            std::fs::copy(&self.path, &bak).map_err(|e| format!("backup failed: {e}"))?;
            msgs.push(format!("Backup written to {}", bak.display()));
        }
        std::fs::write(&self.path, bytes).map_err(|e| format!("{}: {e}", self.path.display()))?;
        self.dirty = false;
        msgs.push(format!("Saved {}", self.path.display()));
        msgs.extend(self.cleared_note());
        Ok(msgs)
    }

    pub fn save_as(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let bytes = self.render();
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        self.path = path.to_path_buf();
        self.dirty = false;
        let mut msgs = vec![format!("Saved {}", path.display())];
        msgs.extend(self.cleared_note());
        Ok(msgs)
    }

    /// A status line naming the empty slots the last `render` cleared, if any.
    pub fn cleared_note(&self) -> Option<String> {
        if self.cleared.is_empty() {
            return None;
        }
        let list: Vec<String> = self.cleared.iter().map(|i| (i + 1).to_string()).collect();
        Some(format!("Cleared a quantity on empty inventory slot(s) {}", list.join(", ")))
    }

    /// Build (but do not write) an export for another platform.
    /// Empty inventory slots have their quantity cleared in the exported copy, as on Save.
    pub fn export(&self, target: Platform) -> Result<Export, String> {
        let mut save = self.opened.save.clone();
        let _ = crate::edit::clear_empty_slot_quantities(&mut save);
        let custom = language::apply(&mut save, self.opened.platform, target, self.language);
        let mut ex = self.opened.container.export(&save, target, None)?;
        ex.notes.extend(custom.and_then(|_| self.language).map(language::note));
        Ok(ex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ffx-session-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn open_edit_save_reload_with_backup() {
        let dir = temp("a");
        let p = dir.join("ffx_000");
        let original = include_bytes!("../tests/fixtures/ffx_000.work");
        std::fs::write(&p, original).unwrap();

        let mut s = Session::open(&p, None).unwrap();
        assert_eq!(s.opened.platform, Platform::Steam);
        crate::edit::write_global(&mut s.opened.save, &crate::edit::GLOBALS[0], 12345).unwrap();
        let msgs = s.save().unwrap();
        assert!(msgs.iter().any(|m| m.starts_with("Backup")));
        assert_eq!(std::fs::read(dir.join("ffx_000.bak")).unwrap(), original);

        let again = Session::open(&p, None).unwrap();
        assert_eq!(crate::edit::read_global(&again.opened.save, &crate::edit::GLOBALS[0]).unwrap(), 12345);
        assert!(matches!(again.opened.save.stored_crc(), (a, b) if a == b && a == again.opened.save.computed_crc()));
        // a second save must not replace the first backup
        let mut again = again;
        assert!(!again.save().unwrap().iter().any(|m| m.starts_with("Backup")));
        assert_eq!(std::fs::read(dir.join("ffx_000.bak")).unwrap(), original);
    }

    #[test]
    fn export_to_switch_reopens_as_switch() {
        let dir = temp("b");
        let p = dir.join("ffx_012");
        std::fs::write(&p, include_bytes!("../tests/fixtures/ffx_012")).unwrap();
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
        let dir = temp("ps2");
        let mut with = include_bytes!("../tests/fixtures/ffx_012")[..25848].to_vec();
        let mut without = with.clone();
        for o in [26, 27, 25844, 25845] {
            without[o] = 0;
        }
        for (raw, has) in [(&mut with, true), (&mut without, false)] {
            let p = dir.join(if has { "with" } else { "without" });
            std::fs::write(&p, &raw).unwrap();
            let mut s = Session::open(&p, None).unwrap();
            assert_eq!(s.opened.platform, Platform::Ps2);
            crate::edit::write_global(&mut s.opened.save, &crate::edit::GLOBALS[0], 12345).unwrap();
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
        std::fs::write(&p, include_bytes!("../tests/fixtures/ffx_012")).unwrap();
        let ex = Session::open(&p, None).unwrap().export(Platform::Ps2).unwrap();
        assert_eq!(ex.bytes.len(), 25848);
        assert!(matches!(crate::save::crc_status(&ex.bytes), crate::save::CrcStatus::Valid(_)));
    }

    #[test]
    fn picked_language_is_written() {
        let dir = temp("lang");
        let p = dir.join("x");
        std::fs::write(&p, include_bytes!("../tests/fixtures/ffx_012")).unwrap();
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
        let dir = temp("lang-ps2");
        let p = dir.join("x");
        let mut raw = include_bytes!("../tests/fixtures/ffx_012")[..25848].to_vec();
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
    fn save_as_changes_path() {
        let dir = temp("c");
        let p = dir.join("x");
        std::fs::write(&p, include_bytes!("../tests/fixtures/ffx_000.work")).unwrap();
        let mut s = Session::open(&p, None).unwrap();
        let q = dir.join("y");
        s.save_as(&q).unwrap();
        assert_eq!(s.path, q);
        assert!(Session::open(&q, None).is_ok());
    }

    #[test]
    fn save_as_never_writes_a_quantity_on_an_empty_slot() {
        use crate::edit::{inventory, inventory_slot, ITEM_QUANTITIES_OFFSET};
        let dir = temp("d");
        let p = dir.join("x");
        std::fs::write(&p, include_bytes!("../tests/fixtures/ffx_012")).unwrap();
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
