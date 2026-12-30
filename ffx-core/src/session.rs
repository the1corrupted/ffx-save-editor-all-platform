//! File-level session logic shared by the GUI (and testable without a display):
//! open, edit, save in place (with a one-time backup), save as, and export.

use crate::abilities;
use crate::actions;
use crate::changes::{self, Changes};
use crate::detect::{self, Opened};
use crate::edit::CHARACTERS;
use crate::format::Export;
use crate::language::{self, Language};
use crate::new_save;
use crate::platform::Platform;
use crate::save::Save;
use crate::translate::{self, tr};
use std::path::{Path, PathBuf};

/// Keep what is in a file as `<name>.bak` before it is first overwritten: `known`, or else a copy of the file as it
/// is now. Returns the copy's path, or `None` if there already is one or no file to overwrite. A copy that fails halfway
/// is removed, because the next save would take it for a good one.
pub fn back_up(path: &Path, known: Option<&[u8]>) -> Result<Option<PathBuf>, String> {
    let mut bak = path.as_os_str().to_owned();
    bak.push(".bak");
    let bak = PathBuf::from(bak);
    let failed = |e: String| tr!("backup failed: {why}", why = e);
    let exists = |p: &Path| p.try_exists().map_err(|e| failed(format!("{}: {e}", p.display())));
    if exists(&bak)? || !exists(path)? {
        return Ok(None);
    }
    let copied = match known {
        Some(bytes) => new_save::create(&bak, bytes),
        None => std::fs::read(path).map_err(|e| format!("{}: {e}", path.display())).and_then(|now| new_save::create(&bak, &now)),
    };
    copied.map_err(failed)?;
    Ok(Some(bak))
}

/// The name `write_file` uses until the file is complete.
fn unfinished(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    PathBuf::from(name)
}

/// Write a whole file. One that is already there is only replaced once the new one is complete on the disk, so a full
/// disk or a crash can't leave half a save.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    // A link stays, and the file it leads to is replaced.
    let target = match std::fs::canonicalize(path) {
        Ok(target) => target,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return new_save::create(path, bytes),
        Err(e) => return Err(failed(e)),
    };
    // Replacing a file doesn't need the right to write to it, so this is what refuses a read-only one.
    let old = std::fs::OpenOptions::new().write(true).open(&target).and_then(|f| f.metadata()).map_err(failed)?;
    if !old.is_file() {
        // Such as /dev/stdout.
        return std::fs::write(&target, bytes).map_err(failed);
    }
    let new = unfinished(&target);
    new_save::create(&new, bytes)?;
    std::fs::set_permissions(&new, old.permissions()).and_then(|_| std::fs::rename(&new, &target)).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        failed(e)
    })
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
    /// The whole file, byte for byte, as it was last opened or saved. Revert and the `.bak` copy come from here, so
    /// that whatever happens to the file on disk doesn't get into them.
    file: Vec<u8>,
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
    /// The language to write (see `language::detected`). `None` leaves it as it is.
    pub language: Option<Language>,
}

impl Session {
    pub fn open(path: &Path, forced: Option<Platform>) -> Result<Session, String> {
        let raw = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let opened = detect::open(raw.clone(), name, forced)?;
        let save = opened.save.clone();
        let mut s = Session { path: path.to_path_buf(), file: raw, on_disk: save.clone(), saved: save, opened, dirty: false, cleared: vec![], synced: vec![], language: None };
        s.revert()?;
        Ok(s)
    }

    /// Go back to the save as it was last opened or saved. This doesn't read the file again.
    pub fn revert(&mut self) -> Result<(), String> {
        let mut save = self.on_disk.clone();
        self.synced = abilities::sync(&mut save)?;
        self.language = language::detected(&self.on_disk, self.opened.platform);
        self.saved = save.clone();
        self.opened.save = save;
        self.cleared.clear();
        self.dirty = self.changed_by_opening();
        Ok(())
    }

    /// Something else wrote the file since it was last opened or saved here. One that is gone or can't be read
    /// doesn't count.
    pub fn changed_on_disk(&self) -> bool {
        std::fs::read(&self.path).is_ok_and(|now| now != self.file)
    }

    /// Let `change` edit the open save, and note whether it did. It also gets the save as last opened or saved.
    pub fn edit(&mut self, change: impl FnOnce(&mut Save, &Save)) {
        let before = self.opened.save.clone();
        change(&mut self.opened.save, &self.saved);
        self.dirty |= self.opened.save.bytes() != before.bytes();
    }

    /// `open` matched something that isn't in the file yet.
    pub fn changed_by_opening(&self) -> bool {
        !self.synced.is_empty()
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
    /// first time: of the open file as it was last opened or saved, and of any other as it is on disk.
    pub fn save_as(&mut self, path: &Path) -> Result<Vec<String>, String> {
        let bytes = self.render();
        let mut msgs = vec![];
        if let Some(bak) = back_up(path, (path == self.path).then_some(&self.file[..]))? {
            msgs.push(tr!("Backup written to {path}", path = bak.display()));
        }
        write_file(path, &bytes)?;
        self.path = path.to_path_buf();
        self.file = bytes;
        self.saved = self.opened.save.clone();
        self.on_disk = self.saved.clone();
        self.dirty = false;
        self.synced.clear();
        msgs.push(tr("Saved").to_string());
        msgs.extend(self.cleared_note());
        Ok(msgs)
    }

    /// A status line naming what `open` matched between abilities and the sphere grid, if anything.
    pub fn opened_note(&self) -> Option<String> {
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
#[path = "../tests/unit/session.rs"]
mod tests;
