//! FFX in-game text encoding (single byte, zero terminated).
//!
//! Ported from the original `charMappingTable`. The decompiler dropped the bodies of two fill
//! loops but kept their bounds and start values, which is enough to rebuild them:
//!   bytes 48..=57  => '0'..'9'           (loop `n3 = 48..=57`, char starting at 48)
//!   bytes 80..=141 => 'A'..'~' in ASCII  (loop `n3 = 80..=141`, char starting at 65)
//! so 0x50 is 'A' and 0x70 is 'a'. Checked against the character names in two real saves.
//! Everything else comes from the original table.

const TABLE_LEN: usize = 234;

/// (byte, char) pairs copied verbatim from the original table.
const SPECIAL: &[(u8, char)] = &[
    (58, '\u{20}'),
    (59, '\u{21}'),
    (60, '\u{22}'),
    (61, '\u{23}'),
    (62, '\u{24}'),
    (63, '\u{25}'),
    (64, '\u{26}'),
    (65, '\u{27}'),
    (66, '\u{28}'),
    (67, '\u{29}'),
    (68, '\u{2A}'),
    (69, '\u{2B}'),
    (70, '\u{2C}'),
    (71, '\u{2D}'),
    (72, '\u{2E}'),
    (73, '\u{2F}'),
    (74, '\u{3A}'),
    (75, '\u{3B}'),
    (76, '\u{3C}'),
    (77, '\u{3D}'),
    (78, '\u{3E}'),
    (79, '\u{3F}'),
    (142, '\u{B7}'),
    (143, '\u{3010}'),
    (144, '\u{3011}'),
    (145, '\u{266A}'),
    (146, '\u{2665}'),
    (148, '\u{201C}'),
    (149, '\u{201D}'),
    (150, '\u{2D}'),
    (152, '\u{A1}'),
    (153, '\u{2191}'),
    (154, '\u{2193}'),
    (155, '\u{2190}'),
    (156, '\u{2192}'),
    (157, '\u{A8}'),
    (158, '\u{AB}'),
    (159, '\u{B0}'),
    (161, '\u{BB}'),
    (162, '\u{BF}'),
    (163, '\u{C0}'),
    (164, '\u{C1}'),
    (165, '\u{C2}'),
    (166, '\u{C4}'),
    (167, '\u{C7}'),
    (168, '\u{C8}'),
    (169, '\u{C9}'),
    (170, '\u{CA}'),
    (171, '\u{CB}'),
    (172, '\u{CC}'),
    (173, '\u{CD}'),
    (174, '\u{CE}'),
    (175, '\u{CF}'),
    (176, '\u{D1}'),
    (177, '\u{D2}'),
    (178, '\u{D3}'),
    (179, '\u{D4}'),
    (180, '\u{D6}'),
    (181, '\u{D9}'),
    (182, '\u{DA}'),
    (183, '\u{DB}'),
    (184, '\u{DC}'),
    (185, '\u{DF}'),
    (186, '\u{E0}'),
    (187, '\u{E1}'),
    (188, '\u{E2}'),
    (189, '\u{E4}'),
    (190, '\u{E7}'),
    (191, '\u{E8}'),
    (192, '\u{E9}'),
    (193, '\u{EA}'),
    (194, '\u{EB}'),
    (195, '\u{EC}'),
    (196, '\u{ED}'),
    (197, '\u{EE}'),
    (198, '\u{EF}'),
    (199, '\u{F1}'),
    (200, '\u{F2}'),
    (201, '\u{F3}'),
    (202, '\u{F4}'),
    (203, '\u{F6}'),
    (204, '\u{F9}'),
    (205, '\u{FA}'),
    (206, '\u{FB}'),
    (207, '\u{FC}'),
    (208, '\u{2C}'),
    (209, '\u{192}'),
    (210, '\u{201E}'),
    (211, '\u{2026}'),
    (212, '\u{2018}'),
    (213, '\u{2019}'),
    (214, '\u{2022}'),
    (215, '\u{2010}'),
    (216, '\u{2DC}'),
    (217, '\u{2122}'),
    (219, '\u{203A}'),
    (220, '\u{A7}'),
    (221, '\u{A9}'),
    (222, '\u{AA}'),
    (223, '\u{AE}'),
    (224, '\u{B1}'),
    (225, '\u{B2}'),
    (226, '\u{B3}'),
    (227, '\u{BC}'),
    (228, '\u{BD}'),
    (229, '\u{BE}'),
    (230, '\u{D7}'),
    (231, '\u{F7}'),
    (232, '\u{2039}'),
    (233, '\u{22EF}'),
];

fn build_table() -> [char; TABLE_LEN] {
    let mut t = ['?'; TABLE_LEN];
    for i in 0..10u8 {
        t[0x30 + i as usize] = (b'0' + i) as char;
    }
    for i in 0..=(141 - 80) {
        t[80 + i] = (b'A' + i as u8) as char;
    }
    for &(b, c) in SPECIAL {
        t[b as usize] = c;
    }
    t
}

/// Decode a zero-terminated FFX string starting at `off`.
pub fn decode(buf: &[u8], off: usize) -> String {
    let t = build_table();
    let mut s = String::new();
    for &b in buf[off..].iter().take_while(|&&b| b != 0) {
        s.push(*t.get(b as usize).unwrap_or(&'?'));
    }
    s
}

/// Encode `s` to FFX bytes (no terminator). Unknown characters become byte 79 ('?'),
/// matching the original editor. Lookup starts at index 48 like the original.
pub fn encode(s: &str) -> Vec<u8> {
    let t = build_table();
    s.chars()
        .map(|c| (48..TABLE_LEN).find(|&i| t[i] == c).map(|i| i as u8).unwrap_or(79))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_real_character_names() {
        let save = include_bytes!("../tests/fixtures/ffx_012");
        assert_eq!(decode(save, 25484), "Tidus");
        assert_eq!(decode(save, 25490), "Yuna");
        assert_eq!(encode("Tidus"), [0x63, 0x78, 0x73, 0x84, 0x82]);
        assert_eq!(decode(&encode("Kimahri ~09"), 0), "Kimahri ~09");
    }
}
