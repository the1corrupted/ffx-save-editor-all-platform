//! Moving the party's equipment to other slots, and removing it: sorting, deleting one item, removing what nobody wears.
//!
//! The game does this too, and an item's place means nothing. Who wears what is stored twice, in the item and as a record
//! number in the character's block, so a worn item takes its number along. The fixed records of Seymour, the aeons and the
//! Magus Sisters stay where they are.

use crate::edit::{CHARACTER_COUNT, NOBODY, TIDUS};
use crate::equipment::{self as eq, Record};
use crate::save::Save;
use crate::translate::tr;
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

/// Whether the game gives this item only once, so that `remove_unequipped` keeps it.
pub fn is_unique(r: &Record) -> bool {
    r.is_celestial() || is_brotherhood(r)
}

/// The items that `remove_unequipped` removes.
pub fn unequipped(save: &Save) -> Result<Vec<usize>, String> {
    let removed = |(i, r): &(usize, Record)| !is_worn(save, *i, r) && !is_unique(r);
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

/// Make the slot of a party item an empty one. The other items stay where they are. Worn armor comes off first.
///
/// Fails without writing anything if the slot is empty already, if the item is fixed gear of Seymour, the aeons or the
/// Magus Sisters, or if it is a weapon someone wears (see `equipment::set_equipped_on`).
pub fn delete(save: &mut Save, record: usize) -> Result<(), String> {
    if !Record::read(save, record)?.occupied() {
        return Err(tr("This slot is empty already.").into());
    }
    if !slots().contains(&record) {
        return Err(tr("The gear of Seymour, the aeons and the Magus Sisters can't be deleted.").into());
    }
    eq::set_equipped_on(save, record, NOBODY)?;
    save.set(eq::record_offset(record), &EMPTY.raw)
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
#[path = "../tests/unit/arrange.rs"]
mod tests;
