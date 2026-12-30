//! The differences between two states, for the undo history. Each kind of patch turns one state into the other with
//! `swap`, which leaves the way back in the patch, so one patch serves to undo and to redo.

use ffx_core::save::SAVE_LEN;
use std::collections::{BTreeMap, BTreeSet};

/// Unchanged bytes up to this many between two changed ones are kept along with them, as a run of its own takes as
/// much. So a patch never takes more than the save itself.
const GAP: usize = size_of::<(u16, u16)>();

// The runs count in u16.
const _: () = assert!(SAVE_LEN <= u16::MAX as usize);

/// The bytes of a save that differ.
#[derive(Clone)]
pub struct Bytes {
    /// (offset, length) of each run of changed bytes, in order.
    runs: Box<[(u16, u16)]>,
    /// What to put there, one run after the other.
    bytes: Box<[u8]>,
}

impl Bytes {
    /// What turns `from` into `to`. Both are whole saves.
    pub fn between(from: &[u8], to: &[u8]) -> Bytes {
        assert!(from.len() == SAVE_LEN && to.len() == SAVE_LEN, "not two whole saves");
        let mut runs: Vec<(usize, usize)> = vec![];
        for i in (0..SAVE_LEN).filter(|&i| from[i] != to[i]) {
            match runs.last_mut() {
                Some((_, end)) if i <= *end + GAP => *end = i + 1,
                _ => runs.push((i, i + 1)),
            }
        }
        Bytes {
            bytes: runs.iter().flat_map(|&(start, end)| &to[start..end]).copied().collect(),
            runs: runs.iter().map(|&(start, end)| (start as u16, (end - start) as u16)).collect(),
        }
    }

    pub fn swap(&mut self, save: &mut [u8]) {
        let mut rest = &mut self.bytes[..];
        for &(start, len) in &self.runs {
            let (run, after) = rest.split_at_mut(len.into());
            save[start.into()..][..run.len()].swap_with_slice(run);
            rest = after;
        }
    }

    pub fn memory(&self) -> usize {
        size_of_val(&*self.runs) + self.bytes.len()
    }
}

/// The entries of a map that differ, with what to put there, or `None` to remove one.
#[derive(Clone)]
pub struct Entries<K, V>(Box<[(K, Option<V>)]>);

impl<K: Ord + Clone, V: PartialEq + Clone> Entries<K, V> {
    pub fn between(from: &BTreeMap<K, V>, to: &BTreeMap<K, V>) -> Entries<K, V> {
        let gone = from.keys().filter(|k| !to.contains_key(k)).map(|k| (k.clone(), None));
        let new = to.iter().filter(|(k, v)| from.get(k) != Some(v)).map(|(k, v)| (k.clone(), Some(v.clone())));
        Entries(gone.chain(new).collect())
    }

    pub fn swap(&mut self, map: &mut BTreeMap<K, V>) {
        for (k, v) in &mut self.0 {
            *v = match v.take() {
                Some(v) => map.insert(k.clone(), v),
                None => map.remove(k),
            };
        }
    }

    /// Without what the values themselves point to.
    pub fn memory(&self) -> usize {
        size_of_val(&*self.0)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.0.iter().filter_map(|(_, v)| v.as_ref())
    }
}

/// What is in one of two sets, but not in both.
#[derive(Clone)]
pub struct Members<T>(Box<[T]>);

impl<T: Ord + Clone> Members<T> {
    pub fn between(from: &BTreeSet<T>, to: &BTreeSet<T>) -> Members<T> {
        Members(from.symmetric_difference(to).cloned().collect())
    }

    /// The way back is the same.
    pub fn swap(&self, set: &mut BTreeSet<T>) {
        for t in &self.0 {
            if !set.remove(t) {
                set.insert(t.clone());
            }
        }
    }

    pub fn memory(&self) -> usize {
        size_of_val(&*self.0)
    }
}

/// The end of a list, from the first item that differs.
#[derive(Clone)]
pub struct Tail<T> {
    start: usize,
    items: Box<[T]>,
}

impl<T: PartialEq + Clone> Tail<T> {
    pub fn between(from: &[T], to: &[T]) -> Tail<T> {
        let start = from.iter().zip(to).take_while(|(a, b)| a == b).count();
        Tail { start, items: to[start..].into() }
    }

    pub fn swap(&mut self, list: &mut Vec<T>) {
        let old = list.split_off(self.start).into_boxed_slice();
        list.extend(std::mem::replace(&mut self.items, old));
    }

    pub fn memory(&self) -> usize {
        size_of_val(&*self.items)
    }
}

#[cfg(test)]
#[path = "../tests/unit/patch.rs"]
mod tests;
