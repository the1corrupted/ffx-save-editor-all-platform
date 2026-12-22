//! The decoded 25,848-byte save buffer and typed access to it.

use crate::crc::ffx_crc16;
use crate::text;

pub const SAVE_LEN: usize = 25848;
pub const CRC_FIELD_A: usize = 26;
pub const CRC_FIELD_B: usize = 25844;
pub const MARKER_OFFSET: usize = 16384;
pub const KEY_OFFSET: usize = 32;
/// 16-byte block written at offset 32 on every save: the save's description text, zero
/// terminated, in the game's encoding. The Java editor wrote "Edited by FFXED"
/// (`SaveDataManager` line 58, written by `c(32, e)` next to the 0xFE marker); in reference to
/// Java source, this port wrote "Edited by FFXSE" instead, the same length. Nothing reads it back.
pub const KEY: [u8; 16] = [84, 115, 120, 0x83, 116, 115, 58, 113, 0x88, 58, 85, 85, 103, 98, 84, 0];
/// The Java editor's original block, for reference.
pub const KEY_FFXED: [u8; 16] = [84, 115, 120, 0x83, 116, 115, 58, 113, 0x88, 58, 85, 85, 103, 84, 83, 0];

/// Result of checking the two stored CRC slots against a fresh computation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrcStatus {
    /// Both slots hold the correct CRC.
    Valid(u16),
    /// Both slots are zero (PS2 saves written by the Java editor, freshly zeroed buffers).
    Unset,
    Mismatch { stored: (u16, u16), computed: u16 },
}

/// Check the CRC of a save buffer found at the start of `buf` (needs at least 25,848 bytes).
pub fn crc_status(buf: &[u8]) -> CrcStatus {
    if buf.len() < SAVE_LEN {
        return CrcStatus::Unset;
    }
    let mut c = buf[..SAVE_LEN].to_vec();
    let rd = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let stored = (rd(&c, CRC_FIELD_A), rd(&c, CRC_FIELD_B));
    for o in [CRC_FIELD_A, CRC_FIELD_A + 1, CRC_FIELD_B, CRC_FIELD_B + 1] {
        c[o] = 0;
    }
    let computed = ffx_crc16(&c);
    // One save in 65,536 has a CRC that is really 0, so compare before calling it unset.
    if stored == (computed, computed) && c.iter().any(|&b| b != 0) {
        CrcStatus::Valid(computed)
    } else if stored == (0, 0) {
        CrcStatus::Unset
    } else {
        CrcStatus::Mismatch { stored, computed }
    }
}

#[derive(Clone)]
pub struct Save {
    pub buf: Vec<u8>,
}

impl Save {
    pub fn from_bytes(b: &[u8]) -> Result<Self, String> {
        if b.len() != SAVE_LEN {
            return Err(format!("save buffer must be {SAVE_LEN} bytes, got {}", b.len()));
        }
        Ok(Save { buf: b.to_vec() })
    }

    fn check(&self, off: usize, len: usize) -> Result<(), String> {
        if off.checked_add(len).map_or(true, |e| e > self.buf.len()) {
            Err(format!("range {off}+{len} is outside the save ({} bytes)", self.buf.len()))
        } else {
            Ok(())
        }
    }

    pub fn get(&self, off: usize, len: usize) -> Result<&[u8], String> {
        self.check(off, len)?;
        Ok(&self.buf[off..off + len])
    }

    pub fn set(&mut self, off: usize, data: &[u8]) -> Result<(), String> {
        self.check(off, data.len())?;
        self.buf[off..off + data.len()].copy_from_slice(data);
        Ok(())
    }

    pub fn u8(&self, off: usize) -> Result<u8, String> {
        Ok(self.get(off, 1)?[0])
    }

    /// Little-endian unsigned integer of 1..=4 bytes (the original `b(offset, size)`).
    pub fn uint(&self, off: usize, size: usize) -> Result<u32, String> {
        if !(1..=4).contains(&size) {
            return Err("size must be 1..=4".into());
        }
        let b = self.get(off, size)?;
        Ok(b.iter().enumerate().fold(0u32, |a, (i, &x)| a | (x as u32) << (8 * i)))
    }

    pub fn set_uint(&mut self, off: usize, size: usize, v: u32) -> Result<(), String> {
        if !(1..=4).contains(&size) {
            return Err("size must be 1..=4".into());
        }
        let le = v.to_le_bytes();
        self.set(off, &le[..size])
    }

    /// Bit access; `bit` may exceed 7 and spills into following bytes (as in the original).
    pub fn bit(&self, off: usize, bit: usize) -> Result<bool, String> {
        Ok(self.u8(off + bit / 8)? >> (bit % 8) & 1 == 1)
    }

    pub fn set_bit(&mut self, off: usize, bit: usize, on: bool) -> Result<(), String> {
        let o = off + bit / 8;
        let m = 1u8 << (bit % 8);
        let v = self.u8(o)?;
        self.set(o, &[if on { v | m } else { v & !m }])
    }

    pub fn text(&self, off: usize) -> Result<String, String> {
        self.check(off, 1)?;
        Ok(text::decode(&self.buf, off))
    }

    /// Write an encoded, zero-terminated string.
    pub fn set_text(&mut self, off: usize, s: &str) -> Result<(), String> {
        let mut e = text::encode(s);
        e.push(0);
        self.set(off, &e)
    }

    /// CRC as the game computes it: the two CRC slots are zero while hashing.
    pub fn computed_crc(&self) -> u16 {
        let mut c = self.buf.clone();
        c[CRC_FIELD_A] = 0;
        c[CRC_FIELD_A + 1] = 0;
        c[CRC_FIELD_B] = 0;
        c[CRC_FIELD_B + 1] = 0;
        ffx_crc16(&c)
    }

    pub fn stored_crc(&self) -> (u16, u16) {
        let r = |o: usize| u16::from_le_bytes([self.buf[o], self.buf[o + 1]]);
        (r(CRC_FIELD_A), r(CRC_FIELD_B))
    }

    /// Recompute only the CRC. Unlike `finalize` this leaves every other byte untouched (the
    /// cross-platform converter script's behaviour). Not used by `export`, which follows the Java editor. With `with_crc == false` the CRC
    /// slots are cleared instead (a PS2 save that came without one).
    pub fn refresh_crc(&mut self, with_crc: bool) {
        for o in [CRC_FIELD_A, CRC_FIELD_A + 1, CRC_FIELD_B, CRC_FIELD_B + 1] {
            self.buf[o] = 0;
        }
        if with_crc {
            let crc = ffx_crc16(&self.buf).to_le_bytes();
            self.buf[CRC_FIELD_A..CRC_FIELD_A + 2].copy_from_slice(&crc);
            self.buf[CRC_FIELD_B..CRC_FIELD_B + 2].copy_from_slice(&crc);
        }
    }

    /// Mirrors what the original does before every write: clear the CRC slots, set the
    /// marker byte and description text, then store the fresh CRC if `with_crc`
    /// (the original does so for PC/Switch/Vita only; see `Container::writes_crc`).
    pub fn finalize(&mut self, with_crc: bool) {
        for o in [CRC_FIELD_A, CRC_FIELD_A + 1, CRC_FIELD_B, CRC_FIELD_B + 1] {
            self.buf[o] = 0;
        }
        self.buf[MARKER_OFFSET] = 0xFE;
        self.buf[KEY_OFFSET..KEY_OFFSET + 16].copy_from_slice(&KEY);
        if with_crc {
            let crc = ffx_crc16(&self.buf).to_le_bytes();
            self.buf[CRC_FIELD_A..CRC_FIELD_A + 2].copy_from_slice(&crc);
            self.buf[CRC_FIELD_B..CRC_FIELD_B + 2].copy_from_slice(&crc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(text::decode(&KEY_FFXED, 0), "Edited by FFXED");
        let mut want = text::encode("Edited by FFXSE");
        want.resize(16, 0);
        assert_eq!(KEY.to_vec(), want);
    }

    #[test]
    fn bits_and_ints_roundtrip() {
        let mut s = Save { buf: vec![0; SAVE_LEN] };
        s.set_bit(100, 9, true).unwrap();
        assert_eq!(s.u8(101).unwrap(), 2);
        assert!(s.bit(100, 9).unwrap());
        s.set_uint(200, 3, 0x0001_0203).unwrap();
        assert_eq!(s.uint(200, 3).unwrap(), 0x0001_0203);
    }

    #[test]
    fn refresh_crc_changes_nothing_but_the_crc_slots() {
        let mut s = Save { buf: (0..SAVE_LEN).map(|i| (i % 241) as u8).collect() };
        let before = s.buf.clone();
        s.refresh_crc(true);
        let changed: Vec<usize> = (0..SAVE_LEN).filter(|&i| s.buf[i] != before[i]).collect();
        assert!(changed.iter().all(|i| [CRC_FIELD_A, CRC_FIELD_A + 1, CRC_FIELD_B, CRC_FIELD_B + 1].contains(i)));
        assert_eq!(s.stored_crc().0, s.computed_crc());
    }

    #[test]
    fn finalize_makes_crc_self_consistent() {
        let mut s = Save { buf: vec![7; SAVE_LEN] };
        s.finalize(true);
        let (a, b) = s.stored_crc();
        assert_eq!(a, b);
        assert_eq!(a, s.computed_crc());
    }
}
