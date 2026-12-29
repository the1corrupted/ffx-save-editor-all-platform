//! Tests of `ffx-core/src/unmapped.rs`.

use super::*;
use crate::tests::fixtures::later;

/// Every bit of a save is covered by the editor, managed by it, or listed here once.
#[test]
fn nothing_is_missing_or_listed_twice() {
    let all = values();
    assert!(all.windows(2).all(|w| w[0].offset + w[0].size <= w[1].offset), "two values overlap");
    for (o, &bits) in schema::covered().iter().enumerate() {
        assert_eq!(at(o).is_some(), bits != 0xFF, "byte {o}");
    }
    for v in all {
        assert_ne!(v.mapped, v.max(), "{}: the editor covers all of it", v.title());
        assert_eq!(v.sure == Sure::Unknown, v.name.is_empty(), "{}", v.title());
        assert_eq!(v.sure == Sure::Unknown, GROUPS[v.group].is_unknown(), "{}", v.title());
    }
    let fields: std::collections::HashSet<_> = all.iter().map(|v| &v.field).collect();
    assert_eq!(fields.len(), all.len(), "each has a field of its own");
    assert!(GROUPS.iter().enumerate().all(|(i, _)| all.iter().any(|v| v.group == i)));
}

#[test]
fn known_places() {
    for managed in [12, 26, 32, 16384, 25845, 3116, 15752, 17628, 22040, 25484] {
        assert_eq!(at(managed), None, "{managed}");
    }
    assert_eq!(at(697).unwrap().title(), "Calm Lands quests at 697 (0x02B9)");
    assert_eq!(at(5197).unwrap().offset, 5196);
    // The scores that docs/DEVELOPMENT.md gives for this save.
    assert_eq!([5758, 5759].map(|o| at(o).unwrap().read(&later())), [2, 1]);
    assert_eq!(at(22102).unwrap().name, "Tidus: Effects of worn abilities, part 1");
    assert!(at(17485).unwrap().note.contains("Dingo"));
    assert_eq!(at(15693).unwrap().mapped, 0b1100_0110, "subtitles, help and the two grid bits");
}

/// The chests and the switch in the Omega Ruins are the bits there that no checkbox has.
#[test]
fn omega_ruins_switches() {
    let named: Vec<_> = [1022, 1023].into_iter().flat_map(|o| (0..8).filter(move |&bit| switch(o, bit).is_some()).map(move |bit| (o, bit))).collect();
    assert_eq!(named, [(1022, 0), (1022, 3), (1022, 4), (1022, 5), (1022, 6), (1022, 7), (1023, 0), (1023, 1)]);
    assert!(named.iter().all(|&(o, bit)| schema::covered()[o] >> bit & 1 == 0));
}

#[test]
fn a_write_leaves_the_bits_of_other_fields() {
    // Bits 1 and 2 are the Ultima and Omega Weapon.
    let v = at(1022).unwrap();
    assert_eq!(v.mapped, 0b110);
    let mut s = later();
    s.set(1022, &[0b010]).unwrap();
    v.write(&mut s, 0xFF).unwrap();
    assert_eq!(v.read(&s), 0b1111_1011);
    v.write(&mut s, 0).unwrap();
    assert_eq!(v.read(&s), 0b010);
}
