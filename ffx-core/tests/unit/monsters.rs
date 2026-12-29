//! Tests of `ffx-core/src/monsters.rs`.

use super::*;
use std::collections::HashSet;

#[test]
fn every_fiend_has_its_own_byte() {
    let offsets: HashSet<usize> = ARENA.iter().flat_map(|g| g.fields).map(|f| f.offset - schema::CAPTURED.offset).collect();
    assert_eq!(offsets.len(), ARENA.iter().map(|g| g.fields.len()).sum::<usize>());
    let missing: Vec<usize> = (0..FIENDS).filter(|n| !offsets.contains(n)).collect();
    assert_eq!(missing, [43, 59]);
    assert!(offsets.iter().all(|&n| n < FIENDS));
}

#[test]
fn bits_have_names() {
    assert_eq!(names_of_bits(0), "1 Raldo, 2 Bunyip, 3 Murussu, 4 Mafdet, 5 Shred, 6 Gandarewa, 7 Aerouge");
    assert_eq!(names_of_bits(63), "");
}
