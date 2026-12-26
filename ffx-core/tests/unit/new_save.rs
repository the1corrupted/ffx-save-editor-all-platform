//! Tests of `ffx-core/src/new_save.rs`.

use super::*;
use crate::detect;
use crate::tests::fixtures::{early, Folder};
use crate::platform::Platform;

/// Counted in the developer saves and the fixtures.
#[test]
fn everyones_head_start() {
    assert_eq!(std::array::from_fn(start_levels), [0, 2, 12, 6, 2, 2, 25] as [u32; sphere::PARTY]);
    assert_eq!(std::array::from_fn(start_nodes), [0, 2, 1, 1, 1, 4, 2] as [u32; sphere::PARTY]);
}

#[test]
fn it_is_a_steam_save_the_editor_finds_nothing_wrong_with() {
    for grid in GRIDS {
        let opened = detect::open(steam_file(grid).unwrap(), "ffx_001", None).unwrap();
        assert!(opened.platform == Platform::Steam && opened.detection.suspect.is_none() && opened.detection.warnings.is_empty());
        let mut s = opened.save;
        assert_eq!(Grid::read(&s).unwrap(), grid);
        assert_eq!(chapter::closest(&chapter::all(), &s), Some(0));
        assert_eq!(chapter::current_place(&s), "Baaj Temple");
        assert!(abilities::sync(&mut s).unwrap().is_empty() && abilities::unexpected(&s).is_empty());
        assert!(stat_caps::mismatched(&s).is_empty() && edit::wrong_gauges(&s).is_empty());
        assert!(edit::duplicate_slots(&s).unwrap().is_empty());
        assert_eq!(misc::character_name(&s, 0).unwrap(), "Tidus");
        assert_eq!(misc::character_name(&s, 11).unwrap(), "????");
        let shown: Vec<_> = edit::inventory(&s).unwrap().iter().filter(|i| !i.is_empty()).map(|i| (i.name(), i.quantity)).collect();
        assert_eq!(shown, ITEMS.map(|(n, q)| (n.to_string(), q)));
    }
    assert!(build(Grid::Original).is_err());
}

/// What doesn't change early in the story is the same in a save the game wrote.
#[test]
fn it_starts_like_a_real_save() {
    let (new, real) = (build(Grid::Standard).unwrap(), early());
    let same = |what: &str, r: std::ops::Range<usize>| assert_eq!(new.buf[r.clone()], real.buf[r], "{what}");
    same("sphere grid nodes, with those of known abilities activated", sphere::NODES..sphere::LINKS);
    same("sphere grid links and positions", sphere::LINKS..sphere::POSITIONS + 2 * sphere::PARTY);
    same("language", LANGUAGE_OFFSET..LANGUAGE_OFFSET + 4);
    same("settings", 15692..15695);
    same("settings", 15716..15752);
    for ch in 0..CHARACTER_COUNT {
        let of = |r: std::ops::Range<usize>| char_offset(r.start, ch)..char_offset(r.start, ch) + r.len();
        same("name in the list", of(22028..22032));
        same("base stats", of(22032..22048));
        same("most HP and MP, and totals", of(22064..22072));
        same("totals, poison and mode", of(22075..22085));
        same("full gauge", of(22086..22087));
        same("spent sphere levels, abilities, effects", of(22088..22108));
        same("overdrive modes", of(22164..22176));
        // A counter goes down until its mode is learned.
        for c in OVERDRIVE_MODE_COUNTERS {
            let at = |s: &Save| s.uint(char_offset(c.offset, ch), c.size).unwrap();
            assert!(at(&new) >= at(&real) && (at(&new) == 0xFFFF) == (at(&real) == 0xFFFF));
        }
    }
    for (record, g) in GEAR.iter().enumerate() {
        let off = eq::record_offset(record);
        same("equipment", off..off + 3);
        same("equipment", off + 4..off + 6);
        same("equipment", off + 7..off + eq::RECORD_LEN);
        // Byte 3 has lost its bit 1 for those who have joined since.
        assert!([0, 2].contains(&(g.waiting ^ real.buf[off + 3])));
    }
}

#[test]
fn chapter_skip_works_from_it() {
    let new = build(Grid::Expert).unwrap();
    for c in chapter::all().iter().step_by(9) {
        let mut s = new.clone();
        c.auto_build(&s).unwrap();
        c.apply(&mut s);
        assert_eq!(chapter::story(&s), c.story());
    }
}

#[test]
fn it_takes_the_first_free_number_and_replaces_nothing() {
    let dir = Folder::new("new-save");
    for name in ["ffx_000", "ffx_001", "ffx_002", "ffx_004"] {
        std::fs::write(dir.join(name), name).unwrap();
    }
    let new = steam_file(Grid::Standard).unwrap();
    let made: Vec<_> = (0..2).map(|_| create_in(&dir, &new).unwrap()).collect();
    assert_eq!(made, ["ffx_003", "ffx_005"].map(|n| dir.join(n)));
    assert_eq!(std::fs::read(&made[0]).unwrap(), new);
    assert!(create(&dir.join("ffx_001"), &new).is_err());
    for name in ["ffx_000", "ffx_001", "ffx_002", "ffx_004"] {
        assert_eq!(std::fs::read(dir.join(name)).unwrap(), name.as_bytes());
    }
    assert!(create_in(&dir.join("missing"), &new).is_err());
}

/// A New Game+ keeps the platform and what the player has, and the save it is from stays as it is.
#[test]
fn new_game_plus_makes_a_copy() {
    let dir = Folder::new("new-game-plus");
    let steam = crate::tests::fixtures::LATER.to_vec();
    std::fs::write(dir.join("ffx_012"), &steam).unwrap();
    let switch = Session::open(&dir.join("ffx_012"), None).unwrap().export(Platform::Switch).unwrap().bytes;
    for (raw, platform) in [(steam.clone(), Platform::Steam), (switch, Platform::Switch), (steam[..SAVE_LEN].to_vec(), Platform::Ps2)] {
        let path = dir.join("ffx_001");
        std::fs::write(&path, &raw).unwrap();
        let from = Session::open(&path, None).unwrap();
        let old = from.opened.save.clone();
        let bytes = plus_file(from).unwrap();
        assert_eq!(bytes.len(), raw.len());
        assert_eq!(std::fs::read(&path).unwrap(), raw);
        let new = detect::open(bytes, "ffx_002", None).unwrap();
        assert!(new.platform == platform && new.detection.suspect.is_none());
        assert_eq!(chapter::story(&new.save), 0);
        // What the note in the app says stays: gil, battles, items, and stats with levels. Primers have a test in `chapter`.
        for (off, len) in [(misc::GIL, 4), (misc::BATTLES_FOUGHT, 4), (edit::ITEM_CODES_OFFSET, 224), (edit::ITEM_QUANTITIES_OFFSET, 112), (22028, 62)] {
            assert_eq!(new.save.buf[off..off + len], old.buf[off..off + len], "{off}");
        }
    }
}

/// The game doesn't list a save with a higher number, so making one would look like nothing happened.
#[test]
fn it_stops_at_the_last_number_the_game_lists() {
    let dir = Folder::new("new-save-full");
    for n in 0..LAST_SLOT {
        std::fs::write(dir.join(slot_name(n)), "").unwrap();
    }
    assert_eq!(create_in(&dir, b"save").unwrap(), dir.join(slot_name(LAST_SLOT)));
    assert!(create_in(&dir, b"save").unwrap_err().contains("ffx_001 to ffx_199"));
    assert!(!dir.join(slot_name(LAST_SLOT + 1)).exists());
}
