//! Tests of `ffx-core/src/detect.rs`.

use super::*;
use crate::tests::fixtures::{EARLY, LATER};
use crate::format::SWITCH_HEADER_FFXED;

fn finalized() -> Save {
    let mut s = Save::from_bytes(&LATER[..SAVE_LEN]).unwrap();
    s.finalize(true);
    s
}

fn steam_file(s: &Save) -> Vec<u8> {
    let mut r = s.bytes().to_vec();
    r.extend_from_slice(&[0u8; 1032]);
    r
}

fn switch_file(s: &Save) -> Vec<u8> {
    let mut r = SWITCH_HEADER_FFXED.to_vec();
    r.extend_from_slice(s.bytes());
    r.push(0xFF);
    r.extend_from_slice(&[0u8; 1023]);
    r
}

/// Random bytes, the same ones for the same seed.
fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut random = crate::sphere::SplitMix(seed);
    (0..len).map(|_| random.below(256) as u8).collect()
}

const EACH_LAYOUT: [(usize, &str); 5] = [(SAVE_LEN, "ffx_001"), (PS_LEN, "SAVES"), (PS_LEN, "data0001.bin"), (PS_LEN, "x"), (HD_LEN, "ffx_001")];

#[test]
fn random_data_is_refused() {
    let others = [(0, "ffx_001"), (1, "ffx_001"), (SAVE_LEN - 1, "ffx_001"), (SAVE_LEN + 1, "ffx_001"), (HD_LEN + 1, "ffx_001"), (1000, "x"), (30_000, "x"), (PSU_LEN, "ffx_001"), (PSU_LEN, "save.psu"), (0x840000, "card.ps2")];
    for seed in 1..=10 {
        for (len, name) in EACH_LAYOUT.into_iter().chain(others) {
            assert!(open(noise(seed, len), name, None).is_err(), "{len} bytes of seed {seed} as {name}");
        }
        for (len, name) in EACH_LAYOUT {
            // Behind the header of a real save, and with everything around the save as it should be.
            let mut s = Save::from_bytes(&noise(seed, SAVE_LEN)).unwrap();
            s.bytes_mut()[..64].copy_from_slice(&LATER[..64]);
            let bad = s.bytes().to_vec();
            s.finalize(true);
            let good = s.bytes().to_vec();
            s.finalize(false);
            for (crc, data) in [("wrong", bad), ("right", good), ("no", s.bytes().to_vec())] {
                let mut raw = data;
                raw.resize(len, 0);
                for forced in [None, Some(Platform::Steam), Some(Platform::Ps2)] {
                    let e = open(raw.clone(), name, forced).err().unwrap_or_else(|| panic!("{len} bytes of seed {seed} as {name} with {crc} checksum"));
                    assert!(e.contains("isn't a Final Fantasy X save") || forced.is_some(), "{e}");
                }
            }
        }
    }
    for (len, name) in EACH_LAYOUT {
        for b in [0, 5, 0xFF] {
            assert!(open(vec![b; len], name, None).is_err(), "blank");
        }
    }
}

/// Damage leaves most of a save in place, so it opens, with the question or warning that `suspect` brings.
#[test]
fn a_damaged_save_still_opens() {
    let mut noticed = 0;
    for real in [EARLY, LATER] {
        let s = Save::from_bytes(&real[..SAVE_LEN]).unwrap();
        assert_eq!(sense(s.bytes()), [100, 100]);
        assert_eq!(sense(&s.bytes()[1..]), [0, 0]);
        let blocks = (64..SAVE_LEN - 1000).step_by(500).map(|at| at..at + 1000);
        let one_byte = 16000..16001;
        for damage in blocks.chain(std::iter::once(one_byte)) {
            let mut s = Save::from_bytes(s.bytes()).unwrap();
            s.bytes_mut()[damage.clone()].copy_from_slice(&noise(4, damage.len()));
            let ps = [s.bytes(), &[0; 1024]].concat();
            for (raw, name, platform) in [(steam_file(&s), "ffx_001", Platform::Steam), (switch_file(&s), "ffx_001", Platform::Switch), (s.bytes().to_vec(), "ffx_001", Platform::Ps2), (ps, "SAVES", Platform::Ps3)] {
                let op = open(raw, name, None).unwrap();
                assert_eq!(op.platform, platform, "{damage:?}");
                // The game's checksum is weak and misses some of the damage.
                let missed = is_valid(crc_status(s.bytes()));
                noticed += usize::from(!missed);
                assert_eq!(op.detection.suspect.is_none(), missed, "{damage:?}");
                assert!(op.save.bytes() == s.bytes());
            }
        }
        // Fine, and so is a PS2 save without a checksum.
        assert_eq!(open(real.to_vec(), "ffx_001", None).unwrap().detection.suspect, None);
        let mut s = s;
        s.finalize(false);
        assert_eq!(open(s.bytes().to_vec(), "ffx_001", None).unwrap().detection.suspect, None);
    }
    assert!(noticed > 300, "{noticed}");
}

#[test]
fn detects_steam_and_switch_by_crc() {
    let s = finalized();
    let d = detect(&steam_file(&s), "ffx_001").unwrap();
    assert_eq!((d.format, d.platforms.clone()), (Some(Format::Pc), vec![Platform::Steam]));
    let d = detect(&switch_file(&s), "ffx_001").unwrap();
    assert_eq!((d.format, d.platforms.clone()), (Some(Format::Switch), vec![Platform::Switch]));
}

#[test]
fn unverifiable_26880_file_is_ambiguous_and_needs_from() {
    let raw = vec![5u8; 26880];
    let d = detect(&raw, "ffx_001").unwrap();
    assert!(d.format.is_none());
    assert!(d.resolve(None).is_err());
    assert_eq!(d.resolve(Some(Platform::Switch)).unwrap(), (Format::Switch, Platform::Switch));
}

#[test]
fn ps_decrypted_uses_file_name_and_flags_encryption() {
    let s = finalized();
    let mut raw = s.bytes().to_vec();
    raw.extend_from_slice(&[0u8; 1024]);
    assert_eq!(detect(&raw, "SAVES").unwrap().platforms, vec![Platform::Ps3]);
    assert_eq!(detect(&raw, "data0001.bin").unwrap().platforms, vec![Platform::Vita]);
    assert_eq!(detect(&raw, "mystery").unwrap().platforms.len(), 2);
    assert!(detect(&raw, "SAVES").unwrap().warnings.is_empty());
    let n = raw.len();
    raw[n - 1] = 0x42;
    assert!(!detect(&raw, "SAVES").unwrap().warnings.is_empty());
}
