//! Tests of `ffx-core/src/save.rs`.

use super::*;
use crate::tests::fixtures::later;

#[test]
fn a_crc_that_is_really_zero_counts_as_valid() {
    let mut b = vec![0u8; SAVE_LEN];
    assert_eq!(crc_status(&b), CrcStatus::Unset, "blank");
    // Two free bytes reach every 16-bit CRC, so one value of them gives 0.
    b[100] = 1;
    let hit = (0..=u16::MAX).find(|v| {
        b[SAVE_LEN - 8..SAVE_LEN - 6].copy_from_slice(&v.to_le_bytes());
        ffx_crc16(&b) == 0
    });
    assert!(hit.is_some());
    assert_eq!(crc_status(&b), CrcStatus::Valid(0));
    b[100] = 2;
    assert_eq!(crc_status(&b), CrcStatus::Unset);
}

#[test]
fn stamp_text_decodes() {
    assert_eq!(text::decode(&KEY, 0), "Edited by FFXSE");
    let mut want = text::encode("Edited by FFXSE");
    want.resize(16, 0);
    assert_eq!(KEY.to_vec(), want);
}

#[test]
fn bits_and_ints_roundtrip() {
    let mut s = Save::from_bytes(&vec![0; SAVE_LEN]).unwrap();
    s.set_bit(100, 9, true).unwrap();
    assert_eq!(s.u8(101).unwrap(), 2);
    assert!(s.bit(100, 9).unwrap());
    s.set_uint(200, 3, 0x0001_0203).unwrap();
    assert_eq!(s.uint(200, 3).unwrap(), 0x0001_0203);
}

#[test]
fn only_what_finalize_writes_is_no_content() {
    let old = Save::from_bytes(&vec![7; SAVE_LEN]).unwrap();
    let mut new = old.clone();
    new.finalize(true);
    assert!(new.bytes() != old.bytes() && new.same_content(&old));
    for i in (0..SAVE_LEN).filter(|&i| new.bytes()[i] == old.bytes()[i]) {
        let mut edited = new.clone();
        edited.bytes_mut()[i] ^= 1;
        assert!(!edited.same_content(&old), "byte {i}");
    }
}

#[test]
fn finalize_makes_crc_self_consistent() {
    let mut s = Save::from_bytes(&vec![7; SAVE_LEN]).unwrap();
    s.finalize(true);
    let (a, b) = s.stored_crc();
    assert_eq!(a, b);
    assert_eq!(a, s.computed_crc());
}

/// A bit so far out that its byte's number doesn't fit in a `usize` isn't the first byte's.
#[test]
fn a_bit_outside_the_save_is_an_error() {
    let mut s = later();
    for (off, bit) in [(SAVE_LEN, 0), (SAVE_LEN - 1, 8), (usize::MAX, 8), (usize::MAX, usize::MAX)] {
        assert!(s.bit(off, bit).is_err() && s.set_bit(off, bit, true).is_err(), "{off} {bit}");
    }
    assert!(s.bytes() == later().bytes());
}
