//! The decoded 25,848-byte save buffer and typed access to it.

use crate::crc::ffx_crc16;
use crate::layout::SaveData;
use crate::schema;
use crate::text;
use std::ops::{Deref, DerefMut};

pub const SAVE_LEN: usize = size_of::<SaveData>();
pub const CRC_FIELD_A: usize = schema::CRC.offset;
pub const CRC_FIELD_B: usize = schema::CRC_COPY.offset;
pub const MARKER_OFFSET: usize = schema::MARKER.offset;
pub const KEY_OFFSET: usize = schema::DESCRIPTION.offset;
/// 16-byte block written at offset 32 on every save: the save's description text, zero
/// terminated, in the game's encoding. The Java editor wrote "Edited by FFXED"
/// (`SaveDataManager` line 58, written by `c(32, e)` next to the 0xFE marker); in reference to
/// Java source, this port wrote "Edited by FFXSE" instead, the same length. Nothing reads it back.
pub const KEY: [u8; 16] = [84, 115, 120, 0x83, 116, 115, 58, 113, 0x88, 58, 85, 85, 103, 98, 84, 0];

/// Result of checking the two stored CRC slots against a fresh computation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrcStatus {
    /// Both slots hold the correct CRC.
    Valid(u16),
    /// Both slots are zero (PS2 saves written by the Java editor, freshly zeroed buffers).
    Unset,
    Mismatch { stored: (u16, u16), computed: u16 },
}

const CRC_FIELDS: [usize; 2] = [CRC_FIELD_A, CRC_FIELD_B];

fn stored_crc(buf: &[u8]) -> (u16, u16) {
    let r = |o: usize| u16::from_le_bytes([buf[o], buf[o + 1]]);
    (r(CRC_FIELD_A), r(CRC_FIELD_B))
}

/// The save data with both CRC slots zero, as the game hashes it.
fn without_crc(buf: &[u8]) -> Vec<u8> {
    let mut c = buf[..SAVE_LEN].to_vec();
    for o in CRC_FIELDS {
        c[o..o + 2].fill(0);
    }
    c
}

/// Check the CRC of a save buffer found at the start of `buf` (needs at least 25,848 bytes).
pub fn crc_status(buf: &[u8]) -> CrcStatus {
    if buf.len() < SAVE_LEN {
        return CrcStatus::Unset;
    }
    let c = without_crc(buf);
    let (stored, computed) = (stored_crc(buf), ffx_crc16(&c));
    // One save in 65,536 has a CRC that is really 0, so compare before calling it unset.
    if stored == (computed, computed) && c.iter().any(|&b| b != 0) {
        CrcStatus::Valid(computed)
    } else if stored == (0, 0) {
        CrcStatus::Unset
    } else {
        CrcStatus::Mismatch { stored, computed }
    }
}

/// The save in memory. Its fields are those of `SaveData`: `save.gil.get()`.
#[derive(Clone)]
pub struct Save {
    data: Box<SaveData>,
}

impl Deref for Save {
    type Target = SaveData;

    fn deref(&self) -> &SaveData {
        &self.data
    }
}

impl DerefMut for Save {
    fn deref_mut(&mut self) -> &mut SaveData {
        &mut self.data
    }
}

impl Save {
    /// Every byte, as in a file.
    pub fn bytes(&self) -> &[u8] {
        bytemuck::bytes_of(&*self.data)
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        bytemuck::bytes_of_mut(&mut *self.data)
    }

    pub fn from_bytes(b: &[u8]) -> Result<Self, String> {
        if b.len() != SAVE_LEN {
            return Err(format!("save buffer must be {SAVE_LEN} bytes, got {}", b.len()));
        }
        Ok(Save { data: Box::new(bytemuck::pod_read_unaligned(b)) })
    }

    fn check(&self, off: usize, len: usize) -> Result<(), String> {
        if off.checked_add(len).is_none_or(|e| e > self.bytes().len()) {
            Err(format!("range {off}+{len} is outside the save ({} bytes)", self.bytes().len()))
        } else {
            Ok(())
        }
    }

    pub fn get(&self, off: usize, len: usize) -> Result<&[u8], String> {
        self.check(off, len)?;
        Ok(&self.bytes()[off..off + len])
    }

    pub fn set(&mut self, off: usize, data: &[u8]) -> Result<(), String> {
        self.check(off, data.len())?;
        self.bytes_mut()[off..off + data.len()].copy_from_slice(data);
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
        Ok(self.u8(off.saturating_add(bit / 8))? >> (bit % 8) & 1 == 1)
    }

    pub fn set_bit(&mut self, off: usize, bit: usize, on: bool) -> Result<(), String> {
        let o = off.saturating_add(bit / 8);
        let m = 1u8 << (bit % 8);
        let v = self.u8(o)?;
        self.set(o, &[if on { v | m } else { v & !m }])
    }

    pub fn text(&self, off: usize) -> Result<String, String> {
        self.check(off, 1)?;
        Ok(text::decode(self.bytes(), off))
    }

    /// Write an encoded, zero-terminated string.
    pub fn set_text(&mut self, off: usize, s: &str) -> Result<(), String> {
        let mut e = text::encode(s);
        e.push(0);
        self.set(off, &e)
    }

    /// Whether two saves hold the same, byte for byte, apart from what `finalize` puts into every file it writes.
    pub fn same_content(&self, other: &Save) -> bool {
        let content = |s: &Save| {
            let mut data = s.data.clone();
            data.stamp(0, [0; 16], 0);
            data
        };
        content(self) == content(other)
    }

    /// CRC as the game computes it: the two CRC slots are zero while hashing.
    pub fn computed_crc(&self) -> u16 {
        ffx_crc16(&without_crc(self.bytes()))
    }

    pub fn stored_crc(&self) -> (u16, u16) {
        stored_crc(self.bytes())
    }

    /// Mirrors what the original does before every write: clear the CRC slots, set the
    /// marker byte and description text, then store the fresh CRC if `with_crc`
    /// (the original does so for PC/Switch/Vita only; see `Container::writes_crc`).
    pub fn finalize(&mut self, with_crc: bool) {
        self.stamp(0xFE, KEY, 0);
        if with_crc {
            let crc = ffx_crc16(self.bytes());
            self.stamp(0xFE, KEY, crc);
        }
    }
}

impl SaveData {
    /// Set what every written file gets.
    fn stamp(&mut self, marker: u8, description: [u8; 16], crc: u16) {
        self.marker = marker;
        self.description.0 = description;
        self.crc.set(crc);
        self.crc_copy.set(crc);
    }
}

#[cfg(test)]
#[path = "../tests/unit/save.rs"]
mod tests;
