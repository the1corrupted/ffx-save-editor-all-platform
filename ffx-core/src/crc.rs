//! CRC-16 used by the PC, Switch and Vita saves.
//!
//! This is CRC-16/CCITT (poly 0x1021) with init 0xFFFF, final XOR 0xFFFF over bytes
//! 64..=25847, using a table that has one quirk: **entry 255 is 0**, not the standard
//! 0x1EF0. The original editor's table had that gap, and two real Steam saves (see
//! tests/fixtures) only validate with the quirk, so the game itself uses it. Do not
//! "fix" it.
//!
//! Independent corroboration: MemorySumChecker's `msc4.dll` (CRC16 routine at 0x100076b0)
//! builds the same MSB-first table from a caller-supplied polynomial, runs
//! `crc = table[(crc >> 8) ^ byte] ^ (crc << 8)` over an inclusive byte range, and returns
//! `!crc`. It also applies `#CRCTABLE` (index, value) overrides after building the table,
//! which is a natural way for a script to express the entry-255 quirk. Re-implementing
//! that routine reproduces both stored CRCs of the real Steam saves.

const fn make_table() -> [u16; 256] {
    let mut t = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = (i as u16) << 8;
        let mut j = 0;
        while j < 8 {
            c = if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 };
            j += 1;
        }
        t[i] = c;
        i += 1;
    }
    t[255] = 0; // the game's quirk, see module docs
    t
}

static TABLE: [u16; 256] = make_table();

pub const CRC_START: usize = 64;
pub const CRC_END_INCLUSIVE: usize = 25847;

/// Compute the save checksum over `buf[64..=25847]`.
pub fn ffx_crc16(buf: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in &buf[CRC_START..=CRC_END_INCLUSIVE] {
        crc = (crc << 8) ^ TABLE[(((crc >> 8) as u8) ^ b) as usize];
    }
    crc ^ 0xFFFF
}

#[cfg(test)]
mod tests {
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
}
