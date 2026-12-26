//! Tests of `ffx-core/src/shortcuts.rs`.

use super::*;
use crate::edit::NOBODY;
use crate::tests::fixtures::later;

fn everything() -> Vec<Piece> {
    (0..PARTY).flat_map(|c| pieces(c).unwrap()).chain(celestials().unwrap()).collect()
}

#[test]
fn every_piece_is_one_the_game_could_have() {
    assert_eq!(everything().len(), 7 * 9 + 14);
    for p in everything() {
        let r = &p.record;
        let at = format!("{} {}", p.owner(), p.label);
        assert!(r.occupied() && r.equipped_on() == NOBODY && r.capacity() == 4, "{at}");
        // Only these have free slots, on purpose.
        let filled = match p.label.as_str() {
            "Blank weapon" | "Blank armor" => 0,
            _ if r.is_celestial() && !p.full_power => 1,
            _ => 4,
        };
        assert_eq!(r.filled_abilities(), filled, "{at}");
        assert!((0..4).all(|i| !r.ability_mismatch(i) && !r.ability_repeated(i)), "{at}");
        let look = tables::find_memory(tables::EQUIPMENT_APPEARANCE, &r.appearance_code()).unwrap();
        assert_eq!(eq::look_fit(r.owner(), r.is_armor(), look), eq::LookFit::Own, "{at}");
        let name = tables::find_memory(r.name_table().unwrap(), &r.name_code()).unwrap();
        assert_eq!(eq::name_entry_is_armor(name), Some(r.is_armor()), "{at}");
        // Only a celestial weapon looks like one, and nothing looks like the Brotherhood.
        assert_eq!(look.name == r.name(), r.is_celestial(), "{at}");
        assert_ne!(look.name, "Brotherhood");
        assert!(!r.odd_attack_or_critical() && !r.odd_formula(), "{at}");
        assert_eq!(p.spec().len(), 9);
    }
}

#[test]
fn each_piece_has_its_own_look() {
    for owner in 0..PARTY {
        for armor in [false, true] {
            let looks: Vec<_> = pieces(owner).unwrap().iter().filter(|p| p.record.is_armor() == armor).map(|p| p.record.appearance_code()).collect();
            let standard = eq::standard_looks(owner as u8, armor).len();
            assert_eq!((looks.len(), standard), (if armor { 4 } else { 5 }, if [2, 6].contains(&owner) { 4 } else { 5 }));
            let shared: Vec<_> = (0..looks.len()).filter(|&i| looks[..i].contains(&looks[i])).collect();
            // The blank item is the last one.
            assert_eq!(shared, if looks.len() > standard { vec![4] } else { vec![] }, "{owner} {armor}");
        }
    }
}

#[test]
fn celestials_match_the_games_own() {
    // Records of Tidus's and Yuna's weapons at full power in developer save 106, and of Auron's with only the crest.
    // The rest of a record is the same at every stage.
    let all = celestials().unwrap();
    assert_eq!(all[1].record.raw, [0, 0x50, 1, 4, 0, 0, 0xFF, 0, 17, 16, 3, 4, 7, 0x40, 0x19, 0x80, 0x0F, 0x80, 4, 0x80, 5, 0x80]);
    assert_eq!(all[3].record.raw, [0, 0x50, 1, 4, 1, 0, 0xFF, 0, 18, 16, 3, 4, 0x10, 0x40, 0x19, 0x80, 0x0F, 0x80, 0x12, 0x80, 0x0D, 0x80]);
    assert_eq!(all[4].record.raw[..14], [0, 0x50, 1, 4, 2, 0, 0xFF, 0, 19, 16, 3, 4, 0x19, 0x40]);
    assert_eq!(all[4].record.raw[14..], [0x14, 0x80, 0xFF, 0, 0xFF, 0, 0xFF, 0]);
    let looks: Vec<u8> = all.iter().step_by(2).map(|p| p.record.raw[eq::APPEARANCE]).collect();
    assert_eq!(looks, [0x07, 0x10, 0x19, 0x24, 0x2E, 0x38, 0x41]);
}

#[test]
fn a_piece_goes_into_a_free_slot_and_changes_nothing_else() {
    for p in everything() {
        let mut s = later();
        let before = s.buf.clone();
        let record = p.add(&mut s).unwrap();
        assert_eq!(Record::read(&s, record).unwrap(), p.record, "{} {}", p.owner(), p.label);
        let o = eq::record_offset(record);
        assert!(!Record { raw: before[o..o + eq::RECORD_LEN].try_into().unwrap() }.occupied());
        assert!((0..s.buf.len()).filter(|&b| s.buf[b] != before[b]).all(|b| (o..o + eq::RECORD_LEN).contains(&b)));
    }
}

#[test]
fn no_second_celestial_and_nothing_without_room() {
    let mut s = later();
    let all = celestials().unwrap();
    all[0].add(&mut s).unwrap();
    assert!(all[0].blocked(&s).is_some() && all[1].blocked(&s).is_some() && all[2].blocked(&s).is_none());
    let blank = pieces(0).unwrap().remove(4);
    while blank.add(&mut s).is_ok() {}
    let before = s.buf.clone();
    assert!(everything().iter().all(|p| p.blocked(&s).is_some() && p.add(&mut s).is_err()));
    assert_eq!(s.buf, before);
}
