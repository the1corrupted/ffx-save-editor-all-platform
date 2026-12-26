//! Tests of `ffx-gui/src/patch.rs`.

use super::*;
use std::fmt::Debug;

/// There, back, and there again.
fn both_ways<S: Clone + PartialEq + Debug>(from: &S, to: &S, mut swap: impl FnMut(&mut S)) {
    let mut s = from.clone();
    for want in [to, from, to] {
        swap(&mut s);
        assert!(s == *want);
    }
}

fn bytes(from: &[u8], to: &[u8]) -> Bytes {
    let mut patch = Bytes::between(from, to);
    both_ways(&from.to_vec(), &to.to_vec(), |s| patch.swap(s));
    patch
}

#[test]
fn bytes_that_differ_are_swapped() {
    let from = vec![0; SAVE_LEN];
    let changed = |at: &[usize]| {
        let mut to = from.clone();
        at.iter().for_each(|&i| to[i] = 1);
        to
    };
    assert_eq!(bytes(&from, &from).memory(), 0);
    // The first and the last byte, each a run of its own.
    assert_eq!(bytes(&from, &changed(&[0, SAVE_LEN - 1])).runs[..], [(0, 1), (SAVE_LEN as u16 - 1, 1)]);
    // Close together they are one run.
    assert_eq!(bytes(&from, &changed(&[10, 11 + GAP])).runs[..], [(10, 2 + GAP as u16)]);
    assert_eq!(bytes(&from, &changed(&[10, 12 + GAP])).runs[..], [(10, 1), (12 + GAP as u16, 1)]);
}

/// Whatever differs, a patch takes no more than a copy, give or take one run.
#[test]
fn a_patch_is_never_larger_than_the_save() {
    let from = vec![0; SAVE_LEN];
    for every in 1..=2 * GAP + 2 {
        let to: Vec<u8> = (0..SAVE_LEN).map(|i| i.is_multiple_of(every).into()).collect();
        let memory = bytes(&from, &to).memory();
        assert!(memory <= SAVE_LEN + GAP, "{memory} bytes with every {every}th changed");
    }
}

#[test]
fn entries_members_and_tails_are_swapped() {
    // One entry gone, one changed, one new and one the same.
    let (from, to) = (BTreeMap::from([(1, 'a'), (2, 'b'), (3, 'c')]), BTreeMap::from([(2, 'x'), (3, 'c'), (4, 'd')]));
    let mut patch = Entries::between(&from, &to);
    assert_eq!(patch.0.len(), 3);
    both_ways(&from, &to, |s| patch.swap(s));

    let (from, to) = (BTreeSet::from([1, 2, 3]), BTreeSet::from([3, 4]));
    let patch = Members::between(&from, &to);
    assert_eq!(patch.0[..], [1, 2, 4]);
    both_ways(&from, &to, |s| patch.swap(s));

    for (from, to) in [(vec![1, 2, 3], vec![1, 5]), (vec![1], vec![1, 2, 3]), (vec![], vec![1]), (vec![1, 2], vec![])] {
        let mut patch = Tail::between(&from, &to);
        both_ways(&from, &to, |s| patch.swap(s));
    }
}
