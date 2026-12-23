//! Finding the folder where the Steam version keeps its FFX saves, for the shortcuts on the first screen.
//! The README lists the same places for people who look for it themselves.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// From the Windows user's Documents folder to the saves.
const FROM_DOCUMENTS: [&str; 3] = ["SQUARE ENIX", "FINAL FANTASY X&X-2 HD Remaster", "FINAL FANTASY X"];
/// From a Steam library to the Documents folder Proton makes for the game.
const PROTON_DOCUMENTS: &str = "steamapps/compatdata/359870/pfx/drive_c/users/steamuser/Documents";
/// Where Steam keeps its files on Linux, from the home folder: installed normally, and as a Flatpak.
const STEAM: [&str; 2] = [".local/share/Steam", ".var/app/com.valvesoftware.Steam/data/Steam"];

/// The saves folder of the Steam version, if there is one on this computer. If there are several, the one with
/// the latest save.
pub fn find() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let places = if cfg!(windows) {
        windows(var("USERPROFILE").as_deref(), var("OneDrive").as_deref())
    } else {
        var("HOME").map(|h| linux(&h)).unwrap_or_default()
    };
    latest(places)
}

/// Documents, also where OneDrive has taken it over. `one_drive` is where Windows says OneDrive is.
fn windows(profile: Option<&Path>, one_drive: Option<&Path>) -> Vec<PathBuf> {
    let one_drives = one_drive.map(Path::to_path_buf).into_iter().chain(profile.map(|p| p.join("OneDrive")));
    profile.map(Path::to_path_buf).into_iter().chain(one_drives).map(|d| in_documents(&d.join("Documents"))).collect()
}

/// Proton's folder for the game, in Steam's own folder and in the other libraries it knows, such as one on an SD card.
fn linux(home: &Path) -> Vec<PathBuf> {
    let mut places = vec![];
    for steam in STEAM.map(|s| home.join(s)) {
        let listed = std::fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        for library in std::iter::once(steam).chain(libraries(&listed)) {
            places.push(in_documents(&library.join(PROTON_DOCUMENTS)));
        }
    }
    places
}

fn in_documents(documents: &Path) -> PathBuf {
    FROM_DOCUMENTS.iter().fold(documents.to_path_buf(), |p, d| p.join(d))
}

/// The folders in Steam's `libraryfolders.vdf`, from its lines like `"path"  "/run/media/deck/games"`.
fn libraries(vdf: &str) -> Vec<PathBuf> {
    let path = |line: &str| Some(PathBuf::from(line.trim().strip_prefix("\"path\"")?.trim().strip_prefix('"')?.strip_suffix('"')?));
    vdf.lines().filter_map(path).collect()
}

/// The folder that exists and has the latest save. One without saves counts too, if there is no better one.
fn latest(places: Vec<PathBuf>) -> Option<PathBuf> {
    let mut best: Option<(Option<SystemTime>, PathBuf)> = None;
    for dir in places.into_iter().filter(|p| p.is_dir()) {
        let time = last_saved(&dir);
        if best.as_ref().is_none_or(|(t, _)| time > *t) {
            best = Some((time, dir));
        }
    }
    best.map(|(_, dir)| dir)
}

fn last_saved(dir: &Path) -> Option<SystemTime> {
    let is_save = |e: &std::fs::DirEntry| e.file_name().to_str().is_some_and(|n| n.starts_with("ffx_"));
    std::fs::read_dir(dir).ok()?.flatten().filter(is_save).filter_map(|e| e.metadata().ok()?.modified().ok()).max()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!("ffx-saves-folder-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Make a saves folder, with a file in it that was written `age` after 1970.
    fn make(dir: &Path, file: Option<(&str, u64)>) -> PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        if let Some((name, age)) = file {
            let f = std::fs::File::create(dir.join(name)).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(age)).unwrap();
        }
        dir.to_path_buf()
    }

    /// The table in the README, which people follow by hand.
    #[test]
    fn looks_where_the_readme_says() {
        let readme = include_str!("../../README.md");
        let home = Path::new("/home/x");
        for p in linux(home) {
            let shown = format!("`~/{}`", p.strip_prefix(home).unwrap().display());
            assert!(readme.contains(&shown), "{shown}");
        }
        let profile = Path::new("PROFILE");
        for p in windows(Some(profile), None) {
            let shown = format!("`%USERPROFILE%\\{}`", p.strip_prefix(profile).unwrap().display().to_string().replace('/', "\\"));
            assert!(readme.contains(&shown), "{shown}");
        }
    }

    #[test]
    fn nothing_is_found_without_the_game() {
        let home = Temp::new("none");
        std::fs::create_dir_all(home.0.join("Documents/SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster")).unwrap();
        assert_eq!(latest(linux(&home.0)), None);
        assert_eq!(latest(windows(Some(&home.0), None)), None);
        assert!(windows(None, None).is_empty());
    }

    #[test]
    fn the_folder_with_the_latest_save_wins() {
        let home = Temp::new("latest");
        let places = linux(&home.0);
        let [normal, flatpak] = &places[..] else { panic!("{places:?}") };
        make(flatpak, None);
        assert_eq!(latest(places.clone()).as_ref(), Some(flatpak), "an empty one will do");
        make(normal, Some(("ffx_001", 1000)));
        assert_eq!(latest(places.clone()).as_ref(), Some(normal));
        make(flatpak, Some(("notes.txt", 9000)));
        assert_eq!(latest(places.clone()).as_ref(), Some(normal), "only saves count");
        make(flatpak, Some(("ffx_000", 2000)));
        assert_eq!(latest(places.clone()).as_ref(), Some(flatpak));
    }

    #[test]
    fn finds_documents_that_onedrive_has_moved() {
        let (home, drive) = (Temp::new("profile"), Temp::new("onedrive"));
        let there = make(&in_documents(&drive.0.join("Documents")), None);
        assert_eq!(latest(windows(Some(&home.0), None)), None);
        assert_eq!(latest(windows(Some(&home.0), Some(&drive.0))), Some(there));
    }

    #[test]
    fn finds_another_steam_library() {
        let (home, card) = (Temp::new("library"), Temp::new("sd-card"));
        let there = make(&in_documents(&card.0.join(PROTON_DOCUMENTS)), None);
        let steam = make(&home.0.join(STEAM[0]).join("steamapps"), None);
        let list = format!("\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t\t\"label\"\t\t\"\"\n\t}}\n}}\n", card.0.display());
        std::fs::write(steam.join("libraryfolders.vdf"), list).unwrap();
        assert_eq!(latest(linux(&home.0)), Some(there));
    }
}
