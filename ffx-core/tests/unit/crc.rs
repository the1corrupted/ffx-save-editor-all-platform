//! Tests of `ffx-core/src/crc.rs`.

use super::*;

#[test]
fn table_matches_original_java_entries() {
    assert_eq!(TABLE[1], 4129);
    assert_eq!(TABLE[2], 8258);
    assert_eq!(TABLE[16], 4657);
    assert_eq!(TABLE[128], 37256);
    assert_eq!(TABLE[254], 3793);
}

#[test]
fn entry_255_is_the_games_quirk() {
    assert_eq!(TABLE[255], 0);
}
