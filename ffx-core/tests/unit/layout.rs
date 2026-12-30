//! Tests of `ffx-core/src/layout.rs`.

use super::*;
use crate::save::{Save, SAVE_LEN};
use crate::schema;
use crate::tests::fixtures::{changed, later, real_saves};
use crate::unmapped::{self, Sure};

/// Every byte different from its neighbors, and none as the game would have it.
fn junk() -> Save {
    let bytes: Vec<u8> = (0..SAVE_LEN).map(|i| (i * 7 + i / 256) as u8 | 1).collect();
    Save::from_bytes(&bytes).unwrap()
}

#[test]
fn every_byte_has_one_place() {
    let mut next = 0;
    for p in parts() {
        assert_eq!(p.offset, next, "{}", p.name);
        next += p.size;
    }
    assert_eq!(next, 25848);
}

/// Whatever is in them: bytes that are 0 in every save we have are kept too if they aren't.
#[test]
fn every_byte_is_written_as_it_was_read() {
    for s in real_saves().into_iter().chain([junk()]) {
        let bytes = s.bytes().to_vec();
        assert!(Save::from_bytes(&bytes).unwrap().bytes() == bytes && s.clone().bytes() == bytes);
        let mut written = s.clone();
        written.finalize(true);
        let stamp: Vec<usize> = schema::fields().filter(|f| f.role == schema::Role::Stamp).flat_map(|f| f.span()).collect();
        assert!(changed(&s, &written).iter().all(|i| stamp.contains(i)));
    }
}

/// `schema` and `unmapped` name exactly what is `Known` and `Likely` here.
#[test]
fn it_agrees_with_what_is_known() {
    let covered = schema::covered();
    let gear_zero: Vec<usize> = schema::GEAR_ALWAYS_ZERO.offsets().collect();
    for p in parts() {
        for (i, &by) in covered.iter().enumerate().skip(p.offset).take(p.size) {
            let named = unmapped::at(i).is_some_and(|v| v.sure != Sure::Unknown);
            let fits = match p.state {
                // Two of the captured fiends aren't in the arena, so they are only named.
                State::Known => by != 0 || p.name == "captured" && named,
                State::Likely => named,
                _ => !named && (by == 0 || gear_zero.contains(&i)),
            };
            assert!(fits, "{} at {i} is {:?}", p.name, p.state);
        }
    }
}

#[test]
fn real_saves_have_what_the_types_say() {
    let saves = real_saves();
    for p in parts() {
        let value = |s: &Save| s.bytes()[p.offset..p.offset + p.size].to_vec();
        match p.state {
            State::AlwaysZero => assert!(saves.iter().all(|s| value(s).iter().all(|&b| b == 0)), "{} isn't 0", p.name),
            State::NeverChanges => assert!(saves.iter().all(|s| value(s) == value(&saves[0])), "{} differs", p.name),
            _ => {}
        }
    }
}

#[test]
fn a_path_leads_to_its_byte() {
    let paths: Vec<_> = (0..SAVE_LEN).map(path).collect();
    for p in parts() {
        assert!(paths[p.offset..p.offset + p.size].iter().all(|t| t.split(['.', '[']).any(|w| w == p.name)), "{}", p.name);
    }
    let at = [697, 741, 944, 22102, 22028 + 148 + 77, 24692 + 44 + 4, 14668 + 696].map(|o| paths[o].as_str());
    assert_eq!(at, ["calm_lands_quests", "catcher_2", "unknown_942[2]", "characters[0].worn_effects_1", "characters[1].unknown_77[0]", "moves_used[1][1]", "explored_omega_ruins[696]"]);
}

#[test]
fn a_field_by_its_name() {
    let before = later();
    let mut s = before.clone();
    s.gil.set(12_345);
    s.characters[1].strength = 77;
    s.oaka_gil.set(700.0);
    s.nodes[859].kind = 3;
    assert_eq!([schema::GIL.read(&s, 0), schema::STRENGTH.read(&s, 1), schema::OAKA_GIL.read(&s, 0), schema::NODE_TYPES.read(&s, 859)], [12_345, 77, 700, 3]);
    let places = [&schema::GIL, &schema::STRENGTH, &schema::OAKA_GIL, &schema::NODE_TYPES].map(|f| f.offsets().collect::<Vec<_>>());
    assert!(changed(&before, &s).iter().all(|&i| [places[0][0], places[1][1], places[2][0], places[3][859]].iter().any(|&at| (at..at + 4).contains(&i))));
}
