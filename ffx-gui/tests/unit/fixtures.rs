//! The real Steam saves in `ffx-core/tests/fixtures`, for the tests.

use ffx_core::save::{Save, SAVE_LEN};

pub const EARLY: &[u8] = include_bytes!("../../../ffx-core/tests/fixtures/ffx_000.work");
pub const LATER: &[u8] = include_bytes!("../../../ffx-core/tests/fixtures/ffx_012");
/// The same save before and after a Key Sphere was used in the game.
pub const KEYSPHERE_BEFORE: &[u8] = include_bytes!("../../../ffx-core/tests/fixtures/keysphere_before");
pub const KEYSPHERE_AFTER: &[u8] = include_bytes!("../../../ffx-core/tests/fixtures/keysphere_after");

pub fn save(file: &[u8]) -> Save {
    Save::from_bytes(&file[..SAVE_LEN]).unwrap()
}
