//! Tests of `ffx-core/src/unmapped.rs`.

use super::*;
use crate::tests::fixtures::later;

/// Every bit of a save is covered by the editor, managed by it, or listed here once.
#[test]
fn nothing_is_missing_or_listed_twice() {
    let all = values();
    assert!(all.windows(2).all(|w| w[0].offset + w[0].size <= w[1].offset), "two values overlap");
    let mapped = changes::mapped_bits();
    let managed = |o: usize| {
        let own = (FIRST_CHARACTER..CHARACTERS_END).contains(&o).then(|| FIRST_CHARACTER + (o - FIRST_CHARACTER) % CHARACTER_STRIDE);
        MANAGED.iter().any(|r| r.contains(&o)) || own.is_some_and(|o| MANAGED_PER_CHARACTER.iter().any(|r| r.contains(&o)))
    };
    for (o, &bits) in mapped.iter().enumerate() {
        assert_eq!(at(o).is_some(), bits != 0xFF && !managed(o), "byte {o}");
    }
    for v in all {
        assert_ne!(v.mapped, v.max(), "{}: the editor covers all of it", v.title());
        assert_eq!(v.sure == Sure::Unknown, v.name.is_empty(), "{}", v.title());
        assert_eq!(v.sure == Sure::Unknown, GROUPS[v.group].is_unknown(), "{}", v.title());
    }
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
