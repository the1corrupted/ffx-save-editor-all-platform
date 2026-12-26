//! FFX in-game text encoding (single byte, zero terminated).
//!
//! Ported from the original `charMappingTable`. The decompiler dropped the bodies of two fill
//! loops but kept their bounds and start values, which is enough to rebuild them:
//!   bytes 48..=57  => '0'..'9'           (loop `n3 = 48..=57`, char starting at 48)
//!   bytes 80..=141 => 'A'..'~' in ASCII  (loop `n3 = 80..=141`, char starting at 65)
//! so 0x50 is 'A' and 0x70 is 'a'. Checked against the character names in two real saves.
//! Everything else comes from the original table.

use std::sync::OnceLock;

/// The characters of the bytes from the given one on, run by run.
const RUNS: &[(usize, &str)] = &[
    (48, "0123456789"),
    (58, " !\"#$%&'()*+,-./:;<=>?"),
    (142, "·【】♪♥"),
    (148, "“”-"),
    (152, "¡↑↓←→¨«°"),
    (161, "»¿ÀÁÂÄÇÈÉÊËÌÍÎÏÑÒÓÔÖÙÚÛÜßàáâäçèéêëìíîïñòóôöùúûü,ƒ„…‘’•‐˜™"),
    (219, "›§©ª®±²³¼½¾×÷‹⋯"),
];

/// Which character each byte stands for. Bytes without one read as '?'.
fn table() -> &'static [char] {
    static TABLE: OnceLock<Vec<char>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = vec!['?'; 234];
        t[80..=141].iter_mut().zip('A'..).for_each(|(slot, c)| *slot = c);
        for (first, run) in RUNS {
            t[*first..].iter_mut().zip(run.chars()).for_each(|(slot, c)| *slot = c);
        }
        t
    })
}

/// Decode a zero-terminated FFX string starting at `off`.
pub fn decode(buf: &[u8], off: usize) -> String {
    buf[off..].iter().take_while(|&&b| b != 0).map(|&b| *table().get(b as usize).unwrap_or(&'?')).collect()
}

/// Encode `s` to FFX bytes (no terminator). Unknown characters become byte 79 ('?'),
/// matching the original editor. Lookup starts at index 48 like the original.
pub fn encode(s: &str) -> Vec<u8> {
    s.chars().map(|c| (48..table().len()).find(|&i| table()[i] == c).unwrap_or(79) as u8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::LATER;

    #[test]
    fn decodes_real_character_names() {
        let save = LATER;
        assert_eq!(decode(save, 25484), "Tidus");
        assert_eq!(decode(save, 25490), "Yuna");
        assert_eq!(encode("Tidus"), [0x63, 0x78, 0x73, 0x84, 0x82]);
        assert_eq!(decode(&encode("Kimahri ~09"), 0), "Kimahri ~09");
    }
}
