//! The real Steam saves in `tests/fixtures`, for the unit tests.

use crate::abilities::{self, GridAbility};
use crate::edit::{self, Stat};
use crate::save::{Save, SAVE_LEN};
use crate::tables::{self, Entry};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The start of the game.
pub const EARLY: &[u8] = include_bytes!("../fixtures/ffx_000.work");
/// Story 583, in Luca.
pub const LATER: &[u8] = include_bytes!("../fixtures/ffx_012");
/// The same save before and after a Key Sphere was used in the game.
pub const KEYSPHERE_BEFORE: &[u8] = include_bytes!("../fixtures/keysphere_before");
pub const KEYSPHERE_AFTER: &[u8] = include_bytes!("../fixtures/keysphere_after");
/// The same save before and after one Aeon's Soul use on Valefor's Strength.
pub const AEON_SOUL_BEFORE: &[u8] = include_bytes!("../fixtures/aeon_soul_before");
pub const AEON_SOUL_AFTER: &[u8] = include_bytes!("../fixtures/aeon_soul_after");

pub fn save(file: &[u8]) -> Save {
    Save::from_bytes(&file[..SAVE_LEN]).unwrap()
}

pub fn early() -> Save {
    save(EARLY)
}

pub fn later() -> Save {
    save(LATER)
}

/// All of the above.
pub fn real_saves() -> [Save; 6] {
    [EARLY, LATER, KEYSPHERE_BEFORE, KEYSPHERE_AFTER, AEON_SOUL_BEFORE, AEON_SOUL_AFTER].map(save)
}

/// Where two saves have different bytes.
pub fn changed(before: &Save, after: &Save) -> Vec<usize> {
    let (before, after) = (before.bytes(), after.bytes());
    (0..SAVE_LEN).filter(|&i| before[i] != after[i]).collect()
}

pub fn item(name: &str) -> &'static Entry {
    tables::find_name(tables::ITEMS, name).unwrap()
}

pub fn auto_ability(name: &str) -> &'static Entry {
    tables::find_name(tables::AUTO_ABILITIES, name).unwrap()
}

/// One of the `CHARACTER_STATS`, by its label.
pub fn stat(label: &str) -> &'static Stat {
    edit::CHARACTER_STATS.iter().find(|s| s.label == label).unwrap()
}

/// The ability with this name that has a node on the sphere grid.
pub fn grid_ability(name: &str) -> &'static GridAbility {
    abilities::all().iter().find(|a| a.flag.label == name).unwrap()
}

/// One of a different item in every slot, and none of `left_out`.
pub fn fill_inventory(s: &mut Save, left_out: &[&str]) {
    (0..edit::INVENTORY_SLOTS).for_each(|i| edit::empty_slot(s, i).unwrap());
    let others = tables::ITEMS.iter().filter(|e| e.code.len() == 2 && e.memory_bytes()[..] != edit::EMPTY_SLOT && !left_out.contains(&e.name));
    for (i, e) in others.take(edit::INVENTORY_SLOTS).enumerate() {
        edit::set_slot_item(s, i, e).unwrap();
        edit::set_slot_quantity(s, i, 1).unwrap();
    }
    assert!(edit::inventory(s).unwrap().iter().all(|slot| !slot.is_empty()));
}

/// A new folder for the files of one test, deleted when the test ends.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new() -> Folder {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("ffx-core-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        Folder(dir)
    }
}

impl Deref for Folder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Switch one node on or off for one character.
pub fn set_activated(s: &mut Save, node: usize, ch: usize, on: bool) {
    crate::sphere::change_nodes(s, &Default::default(), &[((node, ch), on)].into()).unwrap();
}
