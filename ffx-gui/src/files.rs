//! Opening, saving and exporting.

use crate::history::{self, History};
use crate::low_hp_note::Bubble;
use crate::warnings::OnSave;
use crate::{characters, items, widgets, App, FullFolder, ToOpen};
use ffx_core::new_save;
use ffx_core::platform::Platform;
use ffx_core::session::{self, Session};
use ffx_core::translate::tr;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct ExportResult {
    pub path: String,
    pub notes: Vec<String>,
}

impl App {
    pub fn request_open(&mut self, p: PathBuf) {
        if self.unsaved() {
            self.pending_open = Some(ToOpen::File(p));
        } else {
            self.open(&p);
        }
    }

    /// Ask for a file to open. The dialog starts in `folder`, or wherever the system likes.
    pub fn pick_file(&mut self, folder: Option<&Path>) {
        if let Some(p) = widgets::file_dialog(tr("Open FFX save"), folder).pick_file() {
            self.request_open(p);
        }
    }

    pub fn open(&mut self, p: &Path) {
        match Session::open(p, None) {
            Ok(s) => match s.opened.detection.suspect.clone() {
                Some(why) => {
                    self.status = tr!("{path} may be damaged", path = p.display());
                    self.suspect = Some((s, why));
                }
                None => self.show_session(s),
            },
            Err(e) => self.status = tr!("Could not open {path}: {why}", path = p.display(), why = e),
        }
    }

    pub fn show_session(&mut self, s: Session) {
        self.status = s.opened_note().unwrap_or_default();
        self.warn_duplicates = !items::duplicate_list(&s.opened.save).is_empty();
        self.low_hp = Bubble::new(&s.opened.save);
        self.chars = characters::State::default();
        self.session = Some(s);
        self.equip = Default::default();
        self.items = Default::default();
        let open = self.sphere.open;
        self.sphere = Default::default();
        self.sphere.open = open;
        self.chapter.new_save();
        self.blitz.new_save();
        self.moves.clear();
        self.history = self.snapshot().map(History::new).unwrap_or_default();
    }

    /// Read the open file again, dropping unsaved edits. That is a step to undo like any other.
    pub fn revert(&mut self) {
        // A name still being typed is part of what Undo brings back.
        self.apply_name();
        self.record(history::Input::default());
        let Some((path, platform, layout, odd)) = self.session.as_ref().map(|s| (s.path.clone(), s.opened.platform, s.opened.container.format, s.opened.detection.suspect.is_some())) else { return };
        match Session::open(&path, None) {
            // Still the kind of file the history is about, and no reason to ask again.
            Ok(s) if s.opened.platform == platform && s.opened.container.format == layout && (odd || s.opened.detection.suspect.is_none()) => {
                let history = std::mem::take(&mut self.history);
                let gauge_override = self.chars.gauge_override;
                self.show_session(s);
                self.history = history;
                // Undo can bring back a maximum that saving would correct without it.
                self.chars.gauge_override = gauge_override;
                self.edit_name = Some(tr("Revert").into());
                self.record(history::Input::default());
            }
            _ => self.open(&path),
        }
    }

    /// Put every staged edit into the save, so Save, Save As and Export write all of it, and correct what
    /// saving corrects (`OnSave`).
    /// On failure nothing is written and the reason is returned.
    fn commit_staged(&mut self) -> Result<(), String> {
        self.apply_name();
        // A step of its own, where what follows only belongs to the save or export.
        self.record(history::Input::default());
        let Some(s) = self.session.as_mut() else { return Ok(()) };
        match self.sphere.pending.apply(&mut s.opened.save) {
            Ok(changed) => s.dirty |= changed,
            Err(e) => return Err(tr!("could not apply the pending sphere grid changes: {why}", why = e)),
        }
        for fix in OnSave::ALL {
            s.dirty |= fix.run(&mut self.sphere.pending, &mut s.opened.save, self.chars.gauge_override)?;
        }
        Ok(())
    }

    pub fn save(&mut self) {
        self.write(Session::save);
    }

    /// Put the staged edits into the save and write it.
    fn write(&mut self, to: impl FnOnce(&mut Session) -> Result<Vec<String>, String>) {
        if let Err(e) = self.commit_staged() {
            self.status = tr!("Save failed, nothing written: {why}", why = e);
            return;
        }
        let Some(s) = self.session.as_mut() else { return };
        self.status = match to(s) {
            Ok(m) => m.join(" · "),
            Err(e) => tr!("Save failed: {why}", why = e),
        };
        self.after_save();
    }

    /// Save As. In a full saves folder a warning comes before the file dialog.
    pub fn save_as(&mut self) {
        let folder = self.session.as_ref().and_then(|s| s.path.parent());
        match folder.filter(|f| new_save::free_name(f).is_none()) {
            Some(folder) => self.full_folder = Some(FullFolder { path: folder.to_path_buf(), save_as: true }),
            None => self.pick_save_as(),
        }
    }

    /// Ask where to save, and write the save there.
    pub fn pick_save_as(&mut self) {
        let Some(s) = self.session.as_ref() else { return };
        let mut d = widgets::file_dialog(tr("Save as"), s.path.parent());
        if let Some(name) = s.path.file_name().and_then(|n| n.to_str()) {
            // The next number up. If that file exists, the system's dialog asks before replacing it. After the last
            // number the game lists, one that is free. In a full folder the save's own name, not another save's.
            let free = s.path.parent().and_then(new_save::free_name);
            let suggested = free.map(|free| session::next_slot(name).unwrap_or(free));
            d = d.set_file_name(suggested.unwrap_or_else(|| name.to_string()));
        }
        // Staged edits only go into the save once there is a file to write, so that they can still be
        // discarded after the dialog is cancelled.
        let Some(p) = d.save_file() else { return };
        self.write(|s| s.save_as(&p));
    }

    fn after_save(&mut self) {
        self.chars.reload_name();
        // After a failed save, what it corrected in the open save is an edit like any other.
        if self.session.as_ref().is_some_and(|s| s.dirty) {
            return;
        }
        if let Some(now) = self.snapshot() {
            self.history.saved(now);
        }
    }

    pub fn export(&mut self, target: Platform) {
        let Some(s) = self.session.as_ref() else { return };
        if target == s.opened.platform {
            self.status = tr("That is the platform this save is already in. Use Save instead.").into();
            return;
        }
        // Only for the file name to suggest.
        let name = match s.export(target) {
            Ok(ex) => ex.file_name,
            Err(e) => {
                self.status = tr!("Export failed: {why}", why = e);
                return;
            }
        };
        let d = widgets::file_dialog(tr!("Export for {platform}", platform = target.name()), s.path.parent()).set_file_name(name);
        let Some(out) = d.save_file() else { return };
        if out == s.path {
            self.status = tr("Refusing to overwrite the open file with an export.").into();
            return;
        }
        // As in `save_as`, not before there is a file to write.
        if let Err(e) = self.commit_staged() {
            self.status = tr!("Export failed, nothing written: {why}", why = e);
            return;
        }
        let Some(s) = self.session.as_mut() else { return };
        // Apply the Java stamp first so the export carries the current edits (same as Save).
        let _ = s.render();
        self.chars.reload_name();
        self.edit_name = Some(tr("Corrections made by Export").into());
        let ex = match s.export(target) {
            Ok(ex) => ex,
            Err(e) => {
                self.status = tr!("Export failed: {why}", why = e);
                return;
            }
        };
        match std::fs::write(&out, &ex.bytes) {
            Ok(()) => {
                self.status = tr!("Exported for {platform} to {path}", platform = target.name(), path = out.display());
                let mut notes = ex.notes.clone();
                notes.push(ex.instructions.to_string());
                self.export_result = Some(ExportResult { path: out.display().to_string(), notes });
            }
            Err(e) => self.status = tr!("Export failed: {why}", why = e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use crate::write_tests::Folder;
    use ffx_core::stat_caps;

    /// Every save path fills HP and MP, for pending nodes and for damage. Looking at a hurt party
    /// doesn't make the save unsaved.
    #[test]
    fn saving_sets_hp_and_mp_to_the_maximum() {
        use ffx_core::sphere;
        let mut hurt = fixtures::save(fixtures::LATER);
        hurt.set_uint(22056, 4, 1).unwrap();
        hurt.finalize(true);
        let folder = Folder::new("hp", &[("ffx_012", &hurt.buf)]);
        let path = folder.dir.join("ffx_012");
        let mut app = App::empty();
        app.open(&path);
        assert!(app.session.is_some() && !app.unsaved());
        assert_eq!(app.low_hp.as_ref().map(|b| b.text.as_str()), Some("Tidus is low on HP. Saving or exporting this will restore them to their maximum values."));
        let save = &app.session.as_ref().unwrap().opened.save;
        assert_eq!(app.sphere.pending.mismatched(save).len(), 1);
        let node = (0..sphere::NODE_SLOTS).find(|&n| sphere::node_type(save, n) == Ok(34) && sphere::activated(save, n, 3) == Ok(false)).unwrap();
        app.sphere.pending.toggle(save, node, 3);
        app.save();
        assert!(!app.unsaved(), "{}", app.status);
        app.open(&path);
        assert!(app.low_hp.is_none(), "nobody is hurt any more");
        let new = &app.session.as_ref().unwrap().opened.save;
        assert_eq!(stat_caps::mismatched(new), []);
        // Nobody else's HP or MP is touched, and nothing but HP, MP, the node and the stamp changes.
        let allowed = |i: usize| (22056..22072).contains(&i) || (22056 + 3 * 148..22072 + 3 * 148).contains(&i) || i == sphere::node_offset(node) + 1;
        let mut want = hurt.clone();
        (0..want.buf.len()).filter(|&i| allowed(i)).for_each(|i| want.buf[i] = new.buf[i]);
        want.finalize(true);
        assert!(want.buf == new.buf);
    }

    /// An overdrive that is always on in the game is announced when it is off, and turned on by saving.
    #[test]
    fn saving_turns_missing_overdrives_on() {
        let mut want = fixtures::save(fixtures::LATER);
        (0..7).for_each(|ch| stat_caps::fill(&mut want, ch).unwrap());
        let mut odd = want.clone();
        // Swordplay, Hellfire and Delta Attack.
        for (off, bit) in [(15811, 1), (15802, 1), (15805, 2)] {
            odd.set_bit(off, bit, false).unwrap();
        }
        odd.finalize(true);
        want.finalize(true);
        let folder = Folder::new("overdrives", &[("ffx_012", &odd.buf)]);
        let path = folder.dir.join("ffx_012");
        let mut app = App::empty();
        app.open(&path);
        assert!(app.session.is_some() && !app.unsaved(), "opening changes nothing");
        let note = "Tidus, Ifrit and 3 others are missing an overdrive that is always on in the game. Saving or exporting this will turn it back on.";
        assert_eq!(app.low_hp.as_ref().map(|b| b.text.as_str()), Some(note));
        app.save();
        assert!(!app.unsaved(), "{}", app.status);
        app.open(&path);
        assert!(app.low_hp.is_none());
        assert!(app.session.as_ref().unwrap().opened.save.buf == want.buf);
    }

    /// A gauge of 255, as Max Stats used to write, and an edited maximum are announced and go away on save.
    #[test]
    fn saving_corrects_wrong_overdrive_gauges() {
        let clean = fixtures::save(fixtures::LATER);
        let mut odd = clean.clone();
        (0..7).for_each(|ch| stat_caps::fill(&mut odd, ch).unwrap());
        let mut want = odd.clone();
        odd.set(22085, &[255, 100]).unwrap();
        want.set(22085, &[100, 100]).unwrap();
        odd.set(22085 + 8 * 148, &[5, 255]).unwrap();
        want.set(22085 + 8 * 148, &[5, 20]).unwrap();
        odd.finalize(true);
        want.finalize(true);
        let folder = Folder::new("gauge", &[("ffx_012", &odd.buf)]);
        let path = folder.dir.join("ffx_012");
        let mut app = App::empty();
        app.open(&path);
        assert!(app.session.is_some() && !app.unsaved(), "opening changes nothing");
        let note = "Tidus and Valefor have an overdrive gauge the game never uses. Saving or exporting this will correct them to known safe values.";
        assert_eq!(app.low_hp.as_ref().map(|b| b.text.as_str()), Some(note));
        app.save();
        assert!(!app.unsaved(), "{}", app.status);
        app.open(&path);
        assert!(app.low_hp.is_none());
        assert!(app.session.as_ref().unwrap().opened.save.buf == want.buf);
    }
}
