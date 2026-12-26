//! Tests of `ffx-core/src/format.rs`.

use super::*;

fn sample() -> Vec<u8> {
    (0..SAVE_LEN).map(|i| (i % 251) as u8).collect()
}

fn ps2_container() -> Container {
    Container { format: Format::Ps2Raw, platform: Platform::Ps2, raw: sample(), data_off: 0, had_crc: false }
}

#[test]
fn pc_roundtrip() {
    let s = Save::from_bytes(&sample()).unwrap();
    let pc = ps2_container().render_as(Format::Pc, &s, None).unwrap();
    assert_eq!(pc.len(), 26880);
    let (c2, s2) = Container::open(pc, Format::Pc, Platform::Steam).unwrap();
    assert_eq!(c2.format, Format::Pc);
    assert_eq!(s2.buf, s.buf);
}

#[test]
fn switch_and_ps_sizes() {
    let s = Save::from_bytes(&sample()).unwrap();
    let c = ps2_container();
    let sw = c.render_as(Format::Switch, &s, None).unwrap();
    assert_eq!(sw.len(), 26880);
    assert_eq!(sw[8 + SAVE_LEN], 0xFF);
    assert_eq!(&sw[..8], &SWITCH_HEADER_FFXED);
    let (_, s2) = Container::open(sw, Format::Switch, Platform::Switch).unwrap();
    assert_eq!(s2.buf, s.buf);
    assert_eq!(c.render_as(Format::PsDecrypted, &s, None).unwrap().len(), 26872);
}

#[test]
fn explicit_switch_header_wins() {
    let s = Save::from_bytes(&sample()).unwrap();
    let sw = ps2_container().render_as(Format::Switch, &s, Some(SWITCH_HEADER_CONVERTER)).unwrap();
    assert_eq!(&sw[..8], &SWITCH_HEADER_CONVERTER);
}

#[test]
fn psu_entry_is_found() {
    let mut raw = vec![0u8; 64512];
    raw[0] = 0x27;
    raw[1] = 0x84;
    raw[512] = 0x27;
    raw[513] = 0x84;
    raw[1024 + 4..1024 + 8].copy_from_slice(&(SAVE_LEN as u32).to_le_bytes());
    raw[1536] = 0xAB;
    let (c, s) = Container::open(raw, Format::Psu, Platform::Ps2).unwrap();
    assert_eq!(c.format, Format::Psu);
    assert_eq!(s.buf[0], 0xAB);
}

#[test]
fn export_flags_unverified_platforms_only() {
    let s = Save::from_bytes(&sample()).unwrap();
    let ex = ps2_container().export(&s, Platform::Steam, None).unwrap();
    // PS2 and Steam are both verified, Switch is not.
    assert!(!ex.notes.iter().any(|n| n.starts_with("source platform")));
    assert!(!ex.notes.iter().any(|n| n.starts_with("target platform")));
    let ex = ps2_container().export(&s, Platform::Switch, None).unwrap();
    assert!(ex.notes.iter().any(|n| n.starts_with("target platform Nintendo Switch")));
}

#[test]
fn export_rejects_same_platform_and_ps4() {
    let s = Save::from_bytes(&sample()).unwrap();
    let c = ps2_container();
    assert!(c.export(&s, Platform::Ps2, None).is_err());
    assert!(c.export(&s, Platform::Ps4, None).is_err());
}
