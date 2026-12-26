//! Tests of `ffx-core/src/saves_folder.rs`.

use super::*;
use crate::tests::fixtures::Folder;
use std::time::Duration;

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
    let readme = include_str!("../../../README.md");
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
    let home = Folder::new("saves-none");
    std::fs::create_dir_all(home.join("Documents/SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster")).unwrap();
    assert_eq!(latest(linux(&home)), None);
    assert_eq!(latest(windows(Some(&home), None)), None);
    assert!(windows(None, None).is_empty());
}

#[test]
fn the_folder_with_the_latest_save_wins() {
    let home = Folder::new("saves-latest");
    let places = linux(&home);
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
    let (home, drive) = (Folder::new("saves-profile"), Folder::new("saves-onedrive"));
    let there = make(&in_documents(&drive.join("Documents")), None);
    assert_eq!(latest(windows(Some(&home), None)), None);
    assert_eq!(latest(windows(Some(&home), Some(&drive))), Some(there));
}

#[test]
fn finds_another_steam_library() {
    let (home, card) = (Folder::new("saves-library"), Folder::new("saves-sd-card"));
    let there = make(&in_documents(&card.join(PROTON_DOCUMENTS)), None);
    let steam = make(&home.join(STEAM[0]).join("steamapps"), None);
    let list = format!("\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t\t\"label\"\t\t\"\"\n\t}}\n}}\n", card.display());
    std::fs::write(steam.join("libraryfolders.vdf"), list).unwrap();
    assert_eq!(latest(linux(&home)), Some(there));
}
