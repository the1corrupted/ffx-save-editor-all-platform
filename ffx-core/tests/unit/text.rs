//! Tests of `ffx-core/src/text.rs`.

use super::*;
use crate::tests::fixtures::LATER;

#[test]
fn decodes_real_character_names() {
    let save = LATER;
    assert_eq!(decode(save, 25484), "Tidus");
    assert_eq!(decode(save, 25490), "Yuna");
    assert_eq!(encode("Tidus"), [0x63, 0x78, 0x73, 0x84, 0x82]);
    assert_eq!(decode(&encode("Kimahri ~09"), 0), "Kimahri ~09");
}
