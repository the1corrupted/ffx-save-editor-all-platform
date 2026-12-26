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
#[path = "../tests/unit/saves_folder.rs"]
mod tests;
