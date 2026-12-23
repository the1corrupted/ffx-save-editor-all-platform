//! The real Steam saves in `tests/fixtures`, for the unit tests.

use crate::save::{Save, SAVE_LEN};

/// The start of the game.
pub const EARLY: &[u8] = include_bytes!("../tests/fixtures/ffx_000.work");
/// Story 583, in Luca.
pub const LATER: &[u8] = include_bytes!("../tests/fixtures/ffx_012");
/// The same save before and after a Key Sphere was used in the game.
pub const KEYSPHERE_BEFORE: &[u8] = include_bytes!("../tests/fixtures/keysphere_before");
pub const KEYSPHERE_AFTER: &[u8] = include_bytes!("../tests/fixtures/keysphere_after");
/// The same save before and after one Aeon's Soul use on Valefor's Strength.
pub const AEON_SOUL_BEFORE: &[u8] = include_bytes!("../tests/fixtures/aeon_soul_before");
pub const AEON_SOUL_AFTER: &[u8] = include_bytes!("../tests/fixtures/aeon_soul_after");

pub fn save(file: &[u8]) -> Save {
    Save::from_bytes(&file[..SAVE_LEN]).unwrap()
}

pub fn early() -> Save {
    save(EARLY)
}

pub fn later() -> Save {
    save(LATER)
}

/// Switch one node on or off for one character.
pub fn set_activated(s: &mut Save, node: usize, ch: usize, on: bool) {
    crate::sphere::change_nodes(s, &Default::default(), &[((node, ch), on)].into()).unwrap();
}
