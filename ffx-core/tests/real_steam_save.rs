//! Checks against two genuine Steam HD saves: an early-game one and a later one.

use ffx_core::detect;
use ffx_core::format::Format;
use ffx_core::platform::Platform;
use ffx_core::save::{crc_status, CrcStatus};

const RAW: &[u8] = include_bytes!("fixtures/ffx_000.work");
const RAW_LATER: &[u8] = include_bytes!("fixtures/ffx_012");

#[test]
fn game_written_crc_validates() {
    assert_eq!(crc_status(RAW), CrcStatus::Valid(0xD342));
    assert_eq!(crc_status(RAW_LATER), CrcStatus::Valid(0xD14D));
}

#[test]
fn both_detected_as_steam() {
    for (raw, name) in [(RAW, "ffx_000.work"), (RAW_LATER, "ffx_012")] {
        let d = detect::detect(raw, name).unwrap();
        assert_eq!(d.format, Some(Format::Pc));
        assert_eq!(d.platforms, vec![Platform::Steam]);
    }
}

#[test]
fn unmodified_save_roundtrips_after_finalize() {
    let mut op = detect::open(RAW.to_vec(), "ffx_000.work", None).unwrap();
    // The editor rewrites the marker byte and the block at offset 32 on every save.
    op.save.finalize(true);
    assert_eq!(crc_status(&op.save.buf), CrcStatus::Valid(op.save.computed_crc()));
    assert_eq!(op.container.render_in_place(&op.save).len(), 26880);
}

#[test]
fn exports_to_switch_with_valid_crc() {
    let op = detect::open(RAW.to_vec(), "ffx_000.work", None).unwrap();
    let ex = op.container.export(&op.save, Platform::Switch, None).unwrap();
    // Steam is verified, Switch is not: only the target should be flagged.
    assert!(ex.notes.iter().any(|n| n.starts_with("target platform Nintendo Switch")));
    assert!(!ex.notes.iter().any(|n| n.starts_with("source platform")));
    let back = detect::open(ex.bytes, "ffx_001", None).unwrap();
    assert_eq!(back.platform, Platform::Switch);
}

#[test]
fn game_written_saves_share_the_marker_and_block_the_editor_overwrites() {
    // Both genuine saves have 0xFF at 16,384 and the same bytes at offset 32.
    for raw in [RAW, RAW_LATER] {
        assert_eq!(raw[16384], 0xFF);
        assert_eq!(&raw[32..37], &[0x63, 0x78, 0x73, 0x84, 0x82]);
    }
}

fn export_bytes(raw: &[u8], name: &str, to: Platform) -> Vec<u8> {
    let op = detect::open(raw.to_vec(), name, None).unwrap();
    op.container.export(&op.save, to, None).unwrap().bytes
}

/// What the original editor would write for this Steam save: stamp applied, fresh CRC.
fn stamped_steam(raw: &[u8], name: &str) -> Vec<u8> {
    let mut op = detect::open(raw.to_vec(), name, None).unwrap();
    op.save.finalize(true);
    op.container.render_in_place(&op.save)
}

#[test]
fn export_applies_the_java_stamp_and_a_valid_crc() {
    for (raw, name) in [(RAW, "ffx_000.work"), (RAW_LATER, "ffx_012")] {
        let switch = export_bytes(raw, name, Platform::Switch);
        let back = detect::open(switch, "ffx_001", None).unwrap();
        assert_eq!(back.platform, Platform::Switch);
        assert_eq!(back.save.buf[16384], 0xFE);
        assert_eq!(&back.save.buf[32..48], &ffx_core::save::KEY);
        assert_eq!(crc_status(&back.save.buf), CrcStatus::Valid(back.save.computed_crc()));
    }
}

#[test]
fn round_trips_through_other_platforms_only_differ_by_the_stamp() {
    for (raw, name) in [(RAW, "ffx_000.work"), (RAW_LATER, "ffx_012")] {
        for via in [Platform::Switch, Platform::Vita] {
            let other = export_bytes(raw, name, via);
            let back = export_bytes(&other, "SAVES", Platform::Steam);
            assert_eq!(back, stamped_steam(raw, name), "via {via:?}");
        }
    }
}

#[test]
fn table_sizes_match_the_java_source() {
    use ffx_core::{flags, tables};
    assert_eq!(tables::ITEMS.len(), 250);
    assert_eq!(tables::AUTO_ABILITIES.len(), 131);
    assert_eq!(tables::SPHERE_GRID_NODES.len(), 130);
    assert_eq!(tables::PARTY_MEMBERS.len(), 19);
    assert_eq!(tables::EQUIPMENT_BY_CHARACTER.len(), 7);
    assert!(tables::EQUIPMENT_BY_CHARACTER.iter().all(|t| t.len() == 171));
    assert_eq!(flags::CHARACTER_ABILITIES.len(), 95);
    assert_eq!(flags::OVERDRIVE_MODE_FLAGS.len(), flags::OVERDRIVE_MODE_COUNTERS.len());
    assert_eq!(flags::OVERDRIVES.len() + flags::SPECIAL_ABILITIES.len(), 59 + 25);
}
