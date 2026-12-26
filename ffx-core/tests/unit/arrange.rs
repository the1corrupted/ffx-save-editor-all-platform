//! Tests of `ffx-core/src/arrange.rs`.

use super::*;
use crate::tests::fixtures::{save, EARLY, KEYSPHERE_AFTER, LATER};

/// What each character wears, by both of the places that say so.
fn worn(s: &Save) -> Vec<Option<[u8; eq::RECORD_LEN]>> {
    let mut v = vec![];
    for ch in 0..CHARACTER_COUNT {
        for armor in [false, true] {
            let i = s.u8(eq::worn_offset(ch, armor)).unwrap();
            let r = (i != NOBODY).then(|| Record::read(s, i as usize).unwrap());
            assert!(r.is_none_or(|r| r.occupied() && r.equipped_on() as usize == ch && r.is_armor() == armor));
            v.push(r.map(|r| r.raw));
        }
    }
    v
}

fn contents(s: &Save) -> Vec<[u8; eq::RECORD_LEN]> {
    let mut v: Vec<_> = items(s).unwrap().iter().map(|x| x.1.raw).collect();
    v.sort();
    v
}

fn check(before: &Save, after: &Save) {
    assert_eq!(worn(after), worn(before), "everyone wears the same");
    // The items are in the first slots, and nothing else in the save changed.
    let used = items(after).unwrap().len();
    assert_eq!(items(after).unwrap().iter().map(|x| x.0).collect::<Vec<_>>(), slots()[..used]);
    let ours = |b: usize| slots().iter().any(|&i| (eq::record_offset(i)..eq::record_offset(i + 1)).contains(&b));
    let pointer = |b: usize| (0..CHARACTER_COUNT).any(|c| (0..2).any(|a| eq::worn_offset(c, a == 1) == b));
    assert!((0..after.buf.len()).filter(|&b| after.buf[b] != before.buf[b]).all(|b| ours(b) || pointer(b)));
}

#[test]
fn sorting_keeps_every_item_and_who_wears_it() {
    for f in [EARLY, LATER, KEYSPHERE_AFTER] {
        for descending in [false, true] {
            let before = save(f);
            let mut s = before.clone();
            let moves = sort(&mut s, SortBy::Character, descending).unwrap();
            check(&before, &s);
            assert_eq!(contents(&s), contents(&before));
            assert!(moves.iter().all(|(&old, &new)| Record::read(&before, old) == Record::read(&s, new)));
            let owners: Vec<_> = items(&s).unwrap().iter().map(|x| x.1.owner()).collect();
            assert!(owners.windows(2).all(|w| if descending { w[0] >= w[1] } else { w[0] <= w[1] }));
            // Sorted by type after that, each half is still in the characters' order.
            sort(&mut s, SortBy::Type, descending).unwrap();
            check(&before, &s);
            let kinds: Vec<_> = items(&s).unwrap().iter().map(|x| (x.1.is_armor(), x.1.owner())).collect();
            assert!(kinds.windows(2).all(|w| if descending { w[0] >= w[1] } else { w[0] <= w[1] }), "{kinds:?}");
            // Once more changes nothing.
            let again = s.clone();
            sort(&mut s, SortBy::Type, descending).unwrap();
            assert_eq!(s.buf, again.buf);
        }
    }
}

#[test]
fn removing_keeps_what_is_worn_and_special() {
    for f in [EARLY, LATER, KEYSPHERE_AFTER] {
        let mut before = save(f);
        for i in [2, 5] {
            crate::shortcuts::celestials().unwrap()[i].add(&mut before).unwrap();
        }
        let mut s = before.clone();
        let gone = unequipped(&s).unwrap();
        assert!(!gone.is_empty());
        remove_unequipped(&mut s).unwrap();
        check(&before, &s);
        let left = items(&s).unwrap();
        assert_eq!(left.len(), items(&before).unwrap().len() - gone.len());
        assert_eq!(left.iter().filter(|x| x.1.is_celestial()).count(), 2);
        assert!(left.iter().any(|x| is_brotherhood(&x.1)));
        let order: Vec<_> = left.iter().map(|x| (x.1.owner(), x.1.is_armor())).collect();
        assert!(order.is_sorted(), "{order:?}");
        assert!(unequipped(&s).unwrap().is_empty());
    }
}
