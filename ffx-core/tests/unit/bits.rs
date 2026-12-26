//! Tests of `ffx-core/src/bits.rs`.

use super::*;
use crate::tests::fixtures::later;
use crate::misc_flags::OPTIONAL_BOSSES;

#[test]
fn multi_bit_flags_write_every_bit_and_nothing_else() {
    let mut s = later();
    let before = s.buf.clone();
    let primer = KEY_ITEMS.iter().find(|f| f.label == "Al Bhed Primer X").unwrap();
    assert_eq!(primer.bits.len(), 2);
    let was = primer.state(&s).unwrap();
    primer.write(&mut s, was != FlagState::On).unwrap();
    let changed: Vec<usize> = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).collect();
    assert!(!changed.is_empty());
    assert!(changed.iter().all(|&i| primer.bits.iter().any(|b| b.offset == i)));
    primer.write(&mut s, was == FlagState::On).unwrap();
    if was != FlagState::Mixed {
        assert_eq!(s.buf, before);
    }
}

#[test]
fn inverted_bits_read_ticked_when_clear() {
    let mut s = later();
    let pen = OPTIONAL_BOSSES.iter().find(|f| f.label == "Penance Disabled").unwrap();
    assert!(!pen.bits[0].set_when_on);
    pen.write(&mut s, true).unwrap();
    assert!(!s.bit(pen.bits[0].offset, pen.bits[0].bit as usize).unwrap());
    assert_eq!(pen.state(&s).unwrap(), FlagState::On);
}

#[test]
fn handlers_match_conditional_checkbox_panel() {
    let mut s = later();
    let by = |n: &str| KEY_ITEMS.iter().chain(OPTIONAL_BOSSES).find(|f| f.label == n).unwrap();

    // 2: Dark Ifrit; ticking zeroes byte 3274 then sets bit 7.
    s.set(3274, &[0x5A]).unwrap();
    assert!(by("Dark Ifrit Defeated").write(&mut s, true).unwrap());
    assert_eq!(s.u8(3274).unwrap(), 0x80);
    // 1: Dark Magus Sisters; unticking zeroes byte 3280.
    s.set(3280, &[0xFF]).unwrap();
    assert!(by("Dark Magus Sisters Defeated").write(&mut s, false).unwrap());
    assert_eq!(s.u8(3280).unwrap(), 0);
    // 4: Geosgaeno also writes 961.0.
    let g = by("Geosgaeno Defeated");
    let now = g.is_on(&s).unwrap();
    g.write(&mut s, !now).unwrap();
    assert_eq!(s.bit(961, 0).unwrap(), s.bit(954, 0).unwrap());
    // 7 then 6: mirrors share 3271.1.
    let (cloudy, celestial) = (by("Cloudy Mirror"), by("Celestial Mirror"));
    celestial.write(&mut s, false).unwrap();
    cloudy.write(&mut s, false).unwrap();
    s.set_bit(3271, 1, false).unwrap();
    cloudy.write(&mut s, true).unwrap();
    assert!(s.bit(3271, 1).unwrap());
    celestial.write(&mut s, true).unwrap();
    assert!(s.bit(710, 2).unwrap() && s.bit(710, 3).unwrap() && s.bit(710, 4).unwrap());
    cloudy.write(&mut s, false).unwrap();
    assert!(s.bit(3271, 1).unwrap(), "kept: Celestial Mirror still held");
    // 3: Rusty Sword.
    let rusty = by("Rusty Sword");
    rusty.write(&mut s, false).unwrap();
    rusty.write(&mut s, true).unwrap();
    assert!(s.bit(698, 3).unwrap() && !s.bit(694, 3).unwrap());
}

#[test]
fn unchanged_box_writes_nothing() {
    let mut s = later();
    let before = s.buf.clone();
    for f in KEY_ITEMS.iter().chain(OPTIONAL_BOSSES) {
        let cur = f.is_on(&s).unwrap();
        assert!(!f.write(&mut s, cur).unwrap());
    }
    assert_eq!(s.buf, before);
}

#[test]
fn bits_above_seven_were_normalised() {
    let sigil = KEY_ITEMS.iter().find(|f| f.label == "Mercury Sigil (Rikku)").unwrap();
    // Java: BitFieldAccessor(17612, 49) -> byte 17618, bit 1
    assert_eq!(sigil.bits[0], Bit::new(17618, 1, true));
}

/// Key item n of the game is bit n from byte 17612. Crests and sigils have the game's names, here and as blitzball prizes.
#[test]
fn crests_and_sigils_are_named_as_in_the_game() {
    let signs = [
        (35, "Sun", "Tidus"),
        (37, "Moon", "Yuna"),
        (39, "Mars", "Auron"),
        (42, "Saturn", "Kimahri"),
        (44, "Jupiter", "Wakka"),
        (46, "Venus", "Lulu"),
        (48, "Mercury", "Rikku"),
    ];
    for (n, sign, who) in signs {
        for (n, kind) in [(n, "Crest"), (n + 1, "Sigil")] {
            let name = format!("{sign} {kind} ({who})");
            let item = KEY_ITEMS.iter().find(|f| f.bits[0] == Bit::new(17612 + n / 8, (n % 8) as u8, true)).unwrap();
            assert_eq!(item.label, name);
            assert!(crate::tables::BLITZ_PRIZES.iter().any(|e| e.name == name), "{name}");
        }
    }
}
