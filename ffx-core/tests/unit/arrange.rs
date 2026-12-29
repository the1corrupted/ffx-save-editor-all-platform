//! Tests of `ffx-core/src/arrange.rs`.

use super::*;
use crate::tests::fixtures::{changed, save, EARLY, KEYSPHERE_AFTER, LATER};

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
    assert!(changed(before, after).into_iter().all(|b| ours(b) || pointer(b)));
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
            assert_eq!(s.bytes(), again.bytes());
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

/// Deleting empties the one slot, also of a weapon the game gives only once, and moves nothing.
#[test]
fn deleting_empties_only_the_slot() {
    for f in [EARLY, LATER, KEYSPHERE_AFTER] {
        let mut before = save(f);
        crate::shortcuts::celestials().unwrap()[2].add(&mut before).unwrap();
        let spare: Vec<_> = items(&before).unwrap().into_iter().filter(|(i, r)| !is_worn(&before, *i, r)).collect();
        assert!(spare.iter().any(|x| is_unique(&x.1)) && spare.iter().any(|x| !is_unique(&x.1)));
        for (i, _) in spare {
            let mut s = before.clone();
            delete(&mut s, i).unwrap();
            assert_eq!(Record::read(&s, i).unwrap(), EMPTY);
            assert!(changed(&before, &s).iter().all(|b| (eq::record_offset(i)..eq::record_offset(i + 1)).contains(b)));
            assert_eq!(items(&s).unwrap().len(), items(&before).unwrap().len() - 1);
        }
    }
}

#[test]
fn deleting_worn_armor_takes_it_off() {
    let before = save(LATER);
    let mut tried = 0;
    for ch in 0..CHARACTER_COUNT {
        let i = before.u8(eq::worn_offset(ch, true)).unwrap();
        if !slots().contains(&(i as usize)) {
            continue;
        }
        let mut s = before.clone();
        delete(&mut s, i as usize).unwrap();
        assert!(!Record::read(&s, i as usize).unwrap().occupied());
        let (mut want, now) = (worn(&before), worn(&s));
        want[2 * ch + 1] = None;
        assert_eq!(now, want, "only the armor of {ch} is off");
        tried += 1;
    }
    assert!(tried > 0);
}

#[test]
fn what_cant_be_deleted_stays() {
    let before = save(LATER);
    let weapon = before.u8(eq::worn_offset(TIDUS, false)).unwrap() as usize;
    let empty = slots().into_iter().find(|&i| !Record::read(&before, i).unwrap().occupied()).unwrap();
    let fixed = eq::list().iter().find(|e| e.fixed && Record::read(&before, e.record).unwrap().occupied()).unwrap().record;
    for (i, why) in [(weapon, "Tidus needs a weapon"), (empty, "empty already"), (fixed, "can't be deleted")] {
        let mut s = before.clone();
        let e = delete(&mut s, i).unwrap_err();
        assert!(e.contains(why), "{e}");
        assert!(s.bytes() == before.bytes(), "{why}: nothing is written");
    }
}
