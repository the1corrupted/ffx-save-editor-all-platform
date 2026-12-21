//! File-level session logic shared by the GUI (and testable without a display):
//! open, edit, save in place (with a one-time backup), save as, and export.

use crate::detect::{self, Opened};
use crate::format::Export;
use crate::platform::Platform;
use std::path::{Path, PathBuf};

pub struct Session {
    pub path: PathBuf,
    pub opened: Opened,
    pub dirty: bool,
}

impl Session {
    pub fn open(path: &Path, forced: Option<Platform>) -> Result<Session, String> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let opened = detect::open(raw, name, forced)?;
        Ok(Session { path: path.to_path_buf(), opened, dirty: false })
    }

    /// Apply the Java stamp (+ CRC where the layout has one) and render the file bytes.
    pub fn render(&mut self) -> Vec<u8> {
        let has_crc = self.opened.container.format.has_crc();
        self.opened.save.finalize(has_crc);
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
        Ok(msgs)
    }

    pub fn save_as(&mut self, path: &Path) -> Result<(), String> {
        let bytes = self.render();
        std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        self.path = path.to_path_buf();
        self.dirty = false;
        Ok(())
    }

    /// Build (but do not write) an export for another platform.
    pub fn export(&self, target: Platform) -> Result<Export, String> {
        self.opened.container.export(&self.opened.save, target, None)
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
}
