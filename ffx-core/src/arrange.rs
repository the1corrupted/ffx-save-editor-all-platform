//! Moving the party's equipment to other slots: sorting it, and removing what nobody wears.
//!
//! The game does this too, and an item's place means nothing. Who wears what is stored twice, in the item and as a record
//! number in the character's block, so a worn item takes its number along. The fixed records of Seymour, the aeons and the
//! Magus Sisters stay where they are.

use crate::edit::{CHARACTER_COUNT, NOBODY, TIDUS};
use crate::equipment::{self as eq, Record};
use crate::save::Save;
use std::collections::BTreeMap;

/// What to sort by. Items that tie keep the order they had.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    /// Tidus first, in the game's order.
    Character,
    /// Weapons first.
    Type,
}

/// The new record number of each item that is still there, by the old one.
pub type Moves = BTreeMap<usize, usize>;

/// A slot that never held anything, as the game writes it.
const EMPTY: Record = {
    let mut raw = [0; eq::RECORD_LEN];
    raw[eq::EQUIPPED_ON] = NOBODY;
    Record { raw }
};

/// The records that can move: the party slots, in the order of the list.
fn slots() -> Vec<usize> {
    eq::list().iter().filter(|e| !e.fixed).map(|e| e.record).collect()
}

/// The party slots in use, with their records.
fn items(save: &Save) -> Result<Vec<(usize, Record)>, String> {
    let all = slots().into_iter().map(|i| Ok((i, Record::read(save, i)?)));
    all.filter(|r: &Result<(usize, Record), String>| r.as_ref().map_or(true, |(_, r)| r.occupied())).collect()
}

fn is_worn(save: &Save, i: usize, r: &Record) -> bool {
    r.equipped_on() != NOBODY || (0..CHARACTER_COUNT).any(|c| save.u8(eq::worn_offset(c, r.is_armor())) == Ok(i as u8))
}

/// Tidus's Brotherhood, the second name of his table. The story changes it, so it is kept like a celestial weapon.
fn is_brotherhood(r: &Record) -> bool {
    r.owner() as usize == TIDUS && !r.is_armor() && r.name_code() == [1, 0x50]
}

/// The items that `remove_unequipped` removes.
pub fn unequipped(save: &Save) -> Result<Vec<usize>, String> {
    let removed = |(i, r): &(usize, Record)| !is_worn(save, *i, r) && !r.is_celestial() && !is_brotherhood(r);
    Ok(items(save)?.iter().filter(|x| removed(x)).map(|x| x.0).collect())
}

/// Put these items in the first slots, in this order, and empty the slots of all others. Slots that were empty keep
/// their bytes as long as there is room for them.
fn place(save: &mut Save, order: &[(usize, Record)]) -> Result<Moves, String> {
    let slots = slots();
    let mut empty = Vec::new();
    for &i in &slots {
        let r = Record::read(save, i)?;
        if !r.occupied() {
            empty.push(r);
        }
    }
    let moves: Moves = order.iter().zip(&slots).map(|((old, _), &new)| (*old, new)).collect();
    // Before any item moves: find who wears what by the old numbers.
    let mut worn = Vec::new();
    for ch in 0..CHARACTER_COUNT {
        for armor in [false, true] {
            let at = eq::worn_offset(ch, armor);
            worn.extend(moves.get(&(save.u8(at)? as usize)).map(|&new| (at, new as u8)));
        }
    }
    let records = order.iter().map(|x| x.1).chain(empty).chain(std::iter::repeat(EMPTY));
    for (&i, r) in slots.iter().zip(records) {
        save.set(eq::record_offset(i), &r.raw)?;
    }
    for (at, new) in worn {
        save.set(at, &[new])?;
    }
    Ok(moves)
}

fn sorted(mut items: Vec<(usize, Record)>, by: SortBy, descending: bool) -> Vec<(usize, Record)> {
    let key = |(_, r): &(usize, Record)| match by {
        SortBy::Character => r.owner(),
        SortBy::Type => r.is_armor() as u8,
    };
    items.sort_by(|a, b| if descending { key(b).cmp(&key(a)) } else { key(a).cmp(&key(b)) });
    items
}

/// Sort the party's equipment into the first slots.
pub fn sort(save: &mut Save, by: SortBy, descending: bool) -> Result<Moves, String> {
    let order = sorted(items(save)?, by, descending);
    place(save, &order)
}

/// Remove what nobody wears, except celestial weapons and the Brotherhood. The rest is sorted by character, weapons first.
pub fn remove_unequipped(save: &mut Save) -> Result<Moves, String> {
    let removed = unequipped(save)?;
    let kept = items(save)?.into_iter().filter(|(i, _)| !removed.contains(i)).collect();
    let order = sorted(sorted(kept, SortBy::Type, false), SortBy::Character, false);
    place(save, &order)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{save, EARLY, KEYSPHERE_AFTER, LATER};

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
}
