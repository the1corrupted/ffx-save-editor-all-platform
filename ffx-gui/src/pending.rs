//! The changes to the sphere grid that wait for a save: made on the map, or by anything else that unlocks or fills nodes.

use crate::sphere_window::cat;
use eframe::egui::Color32;
use ffx_core::{abilities, actions, aeon};
use ffx_core::auto_build::Build;
use ffx_core::edit::{self, Stat, CHARACTER_STATS};
use ffx_core::save::Save;
use ffx_core::sphere::{self, Grid, Walked, NODE_SLOTS, PARTY};
use ffx_core::stat_caps::{self, Mismatch};
use ffx_core::strength;
use ffx_core::trails;
use ffx_core::translate::tr;
use std::collections::BTreeMap;

/// How a node stands for the selected character: saved versus pending.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unlock {
    /// Locked in the save, no change pending.
    Off,
    /// Unlocked in the save, no change pending.
    On,
    /// Locked in the save, will be unlocked on save.
    TurningOn,
    /// Unlocked in the save, will be locked on save.
    TurningOff,
}

impl Unlock {
    pub fn of(saved: bool, now: bool) -> Unlock {
        match (saved, now) {
            (false, false) => Unlock::Off,
            (true, true) => Unlock::On,
            (false, true) => Unlock::TurningOn,
            (true, false) => Unlock::TurningOff,
        }
    }

    pub fn color(self) -> Color32 {
        match self {
            Unlock::Off => cat::OVERLAY0,
            Unlock::On => cat::GREEN,
            Unlock::TurningOn => cat::TEAL,
            Unlock::TurningOff => cat::RED,
        }
    }

    /// Not yet in the save.
    pub fn pending(self) -> bool {
        matches!(self, Unlock::TurningOn | Unlock::TurningOff)
    }

    pub fn label(self) -> &'static str {
        match self {
            Unlock::Off => tr("locked"),
            Unlock::On => tr("unlocked (saved)"),
            Unlock::TurningOn => tr("will unlock"),
            Unlock::TurningOff => tr("will lock"),
        }
    }
}

/// Changes made on the map, held until the file is saved. Several characters can share a node (after a Friend
/// Sphere, for example), so activation is staged per node and character.
#[derive(Clone, Default, PartialEq)]
pub struct Pending {
    /// (save node, character) -> activated
    pub act: BTreeMap<(usize, usize), bool>,
    /// character -> node they stand on
    pub pos: BTreeMap<usize, u32>,
    /// save node -> new node type (for example, a lock removed with a Key Sphere becomes an empty node)
    pub types: BTreeMap<usize, u8>,
    /// The nodes were reset, so what becomes empty in `types` stays unlocked for whoever has it.
    reset: bool,
    /// What Auto-build walked, and the route Max Stats drew. The nodes and locks are also in `act` and `types`.
    walked: Walked,
    /// The walks someone took on the map: (character, from, to), in order. Their trails aren't kept, as they depend on
    /// the locks (`trails::walk`).
    pub walks: Vec<(usize, usize, usize)>,
    /// (link, character) -> whether it gets a trail or loses it: trails that were cleared, and what there is of a walk
    /// that ended at a lock.
    trails: BTreeMap<(usize, usize), bool>,
    /// character -> sphere levels to count as spent, and the change to their unspent ones
    levels: BTreeMap<usize, (u32, i32)>,
    /// character -> stats Max Stats or Auto-build changed in the save because of nodes that are still pending:
    /// (before, after) for each of `kept_stats`. Not a change by itself; `discard` uses it.
    stats: BTreeMap<usize, Vec<(u32, u32)>>,
}

thread_local! {
    /// The last answer of `Pending::shown`, and what it was for.
    static SHOWN: std::cell::RefCell<Option<(Save, Pending, Save)>> = const { std::cell::RefCell::new(None) };
}

/// The stats `Pending` puts back on Discard: the base stats, and the current and most HP and MP that go with them.
fn kept_stats() -> impl Iterator<Item = Stat> {
    CHARACTER_STATS.iter().copied().filter(|s| s.label.starts_with("Current") || edit::BASE_STATS.iter().any(|b| b.label == s.label)).chain(edit::BASE_STATS.iter().map(aeon::total_stat))
}

/// The character whose sphere grid nodes count for `ch`: Yuna for the aeons.
fn whose_nodes(ch: usize) -> usize {
    if ch >= edit::FIRST_AEON { 1 } else { ch }
}

/// Whether a byte of the save is about the grid itself, which `Pending` holds.
fn on_grid(byte: usize) -> bool {
    let len = [2 * NODE_SLOTS, sphere::LINK_COUNT, 2 * PARTY];
    [sphere::NODES, sphere::LINKS, sphere::POSITIONS].into_iter().zip(len).any(|(start, len)| (start..start + len).contains(&byte))
}

impl Pending {
    pub fn is_empty(&self) -> bool {
        self.len() == 0 && self.walked == Walked::default() && self.walks.is_empty() && self.trails.is_empty() && self.levels.is_empty()
    }

    /// Changes to count for the user. Auto-build's links and spent levels go along with its nodes.
    pub fn len(&self) -> usize {
        self.act.len() + self.pos.len() + self.types.len() + self.redrawn().count()
    }

    /// Roughly how much memory it takes. The maps leave some room in between.
    pub fn memory(&self) -> usize {
        fn entries<T>(n: usize) -> usize {
            n * size_of::<T>() * 3 / 2
        }
        let stats: usize = self.stats.values().map(|v| size_of_val(&v[..])).sum();
        entries::<((usize, usize), bool)>(self.act.len()) + entries::<(usize, usize)>(self.walked.links.len() + self.walked.nodes.len()) + entries::<(usize, u8)>(self.types.len()) + entries::<((usize, usize), bool)>(self.trails.len()) + size_of_val(&self.walks[..]) + stats
    }

    /// Node type as it will be after saving.
    pub fn node_type(&self, save: &Save, node: usize) -> Option<u8> {
        self.types.get(&node).copied().or_else(|| sphere::node_type(save, node).ok())
    }

    /// The type a node is staged to change to.
    pub fn new_type(&self, node: usize) -> Option<u8> {
        self.types.get(&node).copied()
    }

    /// True if this node is staged to become empty, as a lock does when it is removed.
    pub fn unlocking(&self, node: usize) -> bool {
        self.types.get(&node) == Some(&sphere::EMPTY_NODE)
    }

    /// Stage new contents for a node, as a sphere that fills or clears one does in the game. Emptying it locks it for
    /// everyone, because there is nothing left to have.
    pub fn set_contents(&mut self, save: &Save, node: usize, t: u8) {
        self.put_back(save, node);
        if sphere::node_type(save, node) == Ok(t) {
            return;
        }
        self.types.insert(node, t);
        if t == sphere::EMPTY_NODE {
            self.act.extend((0..PARTY).filter(|&ch| sphere::activated(save, node, ch) == Ok(true)).map(|ch| ((node, ch), false)));
        }
    }

    /// Stage what each node has in a new game, locks included. Only node types change: whoever has a node still has it.
    pub fn reset(&mut self, save: &Save) -> Result<(), String> {
        let opened: Vec<_> = self.walked.locks.iter().copied().collect();
        self.stage(save, sphere::reset_nodes)?;
        self.reset = !self.types.is_empty();
        for n in opened {
            if !self.walked.locks.contains(&n) {
                self.drop_walked_links(save, n);
            }
        }
        Ok(())
    }

    /// Forget everything staged for a node.
    pub fn put_back(&mut self, save: &Save, node: usize) {
        self.types.remove(&node);
        (0..PARTY).for_each(|ch| self.drop_act(node, ch));
        if self.walked.locks.remove(&node) || sphere::node_type(save, node).is_ok_and(sphere::is_lock) {
            self.drop_walked_links(save, node);
        }
    }

    /// Forget a staged change to who has a node. The trail that was walked past it stays, until the last node
    /// unlocked along the way is gone.
    fn drop_act(&mut self, node: usize, ch: usize) {
        self.act.remove(&(node, ch));
        if self.walked.nodes.remove(&(node, ch)) {
            let last = !self.walked.nodes.iter().any(|n| n.1 == ch);
            self.walked.links.retain(|l| l.1 != ch || !last);
        }
    }

    /// Forget the trails that were walked through a lock that is closed again.
    fn drop_walked_links(&mut self, save: &Save, node: usize) {
        let links = sphere::links(Grid::of(save));
        let elsewhere = |l: usize| links.get(l).is_none_or(|&(a, b)| a != node && b != node);
        self.walked.links.retain(|&(l, _)| elsewhere(l));
        self.trails.retain(|&(l, _), on| !*on || elsewhere(l));
    }

    /// A Key Sphere on a lock node: in the game the lock is removed and an empty node is left in
    /// its place. Calling it
    /// again on a staged node puts the lock back.
    pub fn toggle_lock(&mut self, save: &Save, node: usize) -> bool {
        if self.unlocking(node) && sphere::node_type(save, node).is_ok_and(sphere::is_lock) {
            self.put_back(save, node);
            return true;
        }
        if self.node_type(save, node).is_some_and(sphere::is_lock) {
            self.set_contents(save, node, sphere::EMPTY_NODE);
            return true;
        }
        false
    }

    /// Activation as it will be after saving.
    pub fn active(&self, save: &Save, node: usize, ch: usize) -> bool {
        self.act.get(&(node, ch)).copied().unwrap_or_else(|| sphere::activated(save, node, ch).unwrap_or(false))
    }

    /// Saved versus pending state of a node for one character.
    pub fn state(&self, save: &Save, node: usize, ch: usize) -> Unlock {
        let saved = sphere::activated(save, node, ch).unwrap_or(false);
        Unlock::of(saved, self.act.get(&(node, ch)).copied().unwrap_or(saved))
    }

    /// Whether a character's bit on this node can be changed here.
    ///
    /// Lock nodes are opened by a Key Sphere, which changes the node type (see `toggle_lock`),
    /// not by their activation bits. Empty nodes give nothing when unlocked
    /// and the game leaves them without bits, so a bit the save holds can only be cleared (or put back
    /// before saving), never newly set. A node emptied on the map has none left.
    pub fn can_set(&self, save: &Save, node: usize, ch: usize) -> bool {
        match self.node_type(save, node) {
            Some(sphere::EMPTY_NODE) => sphere::activated(save, node, ch).unwrap_or(false) && (self.new_type(node).is_none() || self.active(save, node, ch)),
            Some(t) => !sphere::is_lock(t),
            None => false,
        }
    }

    /// Switch a node on or off for a character, whichever way the user does it. An ability is changed as a whole, as on
    /// the Characters tab: should an edited grid have it on several nodes, they never differ.
    pub fn switch(&mut self, save: &Save, node: usize, ch: usize, on: bool) {
        let ability = self.node_type(save, node).and_then(|t| abilities::all().iter().find(|a| a.node == t));
        match ability {
            // Fails, without a change, only if what is pending doesn't fit the save.
            Some(a) => _ = self.stage(save, |s| abilities::set(s, ch, a, on)),
            None => self.set_active(save, node, ch, on),
        }
    }

    /// One node's bit alone.
    fn set_active(&mut self, save: &Save, node: usize, ch: usize, on: bool) {
        if !self.can_set(save, node, ch) {
            return;
        }
        if sphere::activated(save, node, ch).ok() == Some(on) {
            self.drop_act(node, ch);
        } else {
            self.act.insert((node, ch), on);
        }
    }

    /// Stage clearing every character bit on empty nodes, the state the game leaves them in. Returns how many bits will be cleared.
    pub fn clean_empty(&mut self, save: &Save) -> usize {
        let mut n = 0;
        for node in 0..sphere::NODE_SLOTS {
            if self.node_type(save, node) != Some(sphere::EMPTY_NODE) {
                continue;
            }
            for ch in 0..PARTY {
                if self.active(save, node, ch) {
                    self.set_active(save, node, ch, false);
                    n += 1;
                }
            }
        }
        n
    }

    pub fn toggle(&mut self, save: &Save, node: usize, ch: usize) {
        let on = self.active(save, node, ch);
        self.switch(save, node, ch, !on);
    }

    pub fn position(&self, save: &Save, ch: usize) -> Option<u32> {
        self.pos.get(&ch).copied().or_else(|| sphere::position(save, ch).ok())
    }

    fn set_position(&mut self, save: &Save, ch: usize, node: u32) {
        if sphere::position(save, ch).ok() == Some(node) {
            self.pos.remove(&ch);
        } else {
            self.pos.insert(ch, node);
        }
    }

    /// Move a character. If they walk, they draw a trail there from where they stand, up to the first closed lock, and
    /// opening that lock carries it on. If they `teleport`, they draw none, and a walk that still waits at a lock ends there.
    pub fn move_to(&mut self, save: &Save, ch: usize, node: u32, teleport: bool) {
        let Some(from) = self.position(save, ch).filter(|&from| from != node) else { return };
        if teleport {
            self.end_walks(save, ch);
        } else if trails::way(&self.shown(save), ch, from as usize, node as usize).is_some_and(|w| !w.links.is_empty()) {
            self.walks.push((ch, from as usize, node as usize));
        }
        self.set_position(save, ch, node);
    }

    /// Walk to a node and open every lock in the way.
    pub fn walk_and_open(&mut self, save: &Save, ch: usize, node: u32) {
        let from = self.position(save, ch).unwrap_or(node) as usize;
        for lock in trails::way(&self.shown(save), ch, from, node as usize).unwrap_or_default().locks {
            self.toggle_lock(save, lock);
        }
        self.move_to(save, ch, node, false);
    }

    /// Keep what a character has drawn of the walks that wait at a lock, without the rest.
    fn end_walks(&mut self, save: &Save, ch: usize) {
        let shown = self.shown(save);
        let waits = |&(c, from, to): &(usize, usize, usize)| c == ch && trails::way(&shown, c, from, to).is_some_and(|w| !w.locks.is_empty());
        if !self.walks.iter().any(waits) {
            return;
        }
        self.walks.retain(|w| !waits(w));
        let without = self.shown(save);
        let drawn = |&l: &usize| sphere::travelled(&shown, l, ch) != sphere::travelled(&without, l, ch);
        self.trails.extend((0..sphere::LINK_COUNT).filter(drawn).map(|l| ((l, ch), true)));
    }

    /// Take away all of a character's trails, the pending ones too.
    pub fn clear_trails(&mut self, save: &Save, ch: usize) {
        self.walks.retain(|w| w.0 != ch);
        self.walked.links.retain(|l| l.1 != ch);
        self.trails.retain(|&(_, c), _| c != ch);
        self.trails.extend((0..sphere::LINK_COUNT).filter(|&l| sphere::travelled(save, l, ch) == Ok(true)).map(|l| ((l, ch), false)));
    }

    /// Whose trails change although they stay where they are, or because they were cleared.
    pub fn redrawn(&self) -> impl Iterator<Item = usize> + '_ {
        let drawn = |ch| self.walks.iter().any(|w| w.0 == ch) || self.trails.keys().any(|k| k.1 == ch);
        let cleared = |ch| self.trails.iter().any(|(k, on)| k.1 == ch && !on);
        (0..PARTY).filter(move |&ch| cleared(ch) || !self.pos.contains_key(&ch) && drawn(ch))
    }

    /// Stage a change to the grid made by any `sphere` or `abilities` function, so it shows as pending
    /// in this window and waits for a save. `change` runs on a copy of the save with everything pending
    /// applied; node types, activations, positions and sphere levels that then differ from the save are
    /// staged.
    /// Anything else it writes is dropped, but is in the copy this returns. `edit` writes it to the save.
    pub fn stage(&mut self, save: &Save, change: impl FnOnce(&mut Save) -> Result<(), String>) -> Result<Save, String> {
        let mut new = self.applied(save)?;
        let stood: Vec<_> = (0..PARTY).map(|c| sphere::position(&new, c)).collect();
        change(&mut new)?;
        for c in (0..PARTY).filter(|&c| sphere::position(&new, c) != stood[c]) {
            self.end_walks(save, c);
        }
        let mut p = Pending::default();
        for n in 0..NODE_SLOTS {
            let t = sphere::node_type(&new, n)?;
            if t != sphere::node_type(save, n)? {
                p.types.insert(n, t);
            }
            for c in 0..PARTY {
                let on = sphere::activated(&new, n, c)?;
                if on != sphere::activated(save, n, c)? {
                    p.act.insert((n, c), on);
                }
            }
        }
        for c in 0..PARTY {
            p.set_position(save, c, sphere::position(&new, c)?);
            let spent = strength::spent(&new, c).saturating_sub(strength::spent(save, c));
            let unspent = strength::unspent(&new, c) as i32 - strength::unspent(save, c) as i32;
            if (spent, unspent) != (0, 0) {
                p.levels.insert(c, (spent, unspent));
            }
        }
        p.stats = std::mem::take(&mut self.stats);
        p.walked = std::mem::take(&mut self.walked);
        p.walks = std::mem::take(&mut self.walks);
        p.trails = std::mem::take(&mut self.trails);
        p.reset = self.reset && !p.types.is_empty();
        let gone: Vec<_> = p.walked.nodes.iter().copied().filter(|n| p.act.get(n) != Some(&true)).collect();
        gone.into_iter().for_each(|(n, c)| p.drop_act(n, c));
        p.walked.locks.retain(|n| p.types.get(n) == Some(&sphere::EMPTY_NODE));
        *self = p;
        Ok(new)
    }

    /// Stage an Auto-build. The HP and MP it fills up go into the save, for Discard to take back.
    /// If it fails, nothing changes.
    pub fn build(&mut self, save: &mut Save, build: &Build) -> Result<(), String> {
        self.split(save, true, Pending::unlocks_for, |s| build.apply(s))?;
        let new = build.walked();
        self.walked.nodes.extend(new.nodes);
        self.walked.links.extend(new.links);
        self.walked.locks.extend(new.locks);
        Ok(())
    }

    /// Keep the trails that Max Stats drew for `chars`, which `new` from `stage` has.
    pub fn keep_route(&mut self, save: &Save, new: &Save, chars: &[usize]) {
        let party = || chars.iter().copied().filter(|&c| c < PARTY);
        self.walked.nodes.extend(self.act.iter().filter(|(k, on)| **on && chars.contains(&k.1)).map(|(&k, _)| k));
        let on = |s: &Save, l, c| sphere::travelled(s, l, c) == Ok(true);
        let trails = &self.trails;
        let cleared = move |l, c| trails.get(&(l, c)) == Some(&false);
        self.walked.links.retain(|l| !chars.contains(&l.1));
        self.walked.links.extend(party().flat_map(|c| (0..sphere::LINK_COUNT).filter(move |&l| on(new, l, c) && (!on(save, l, c) || cleared(l, c))).map(move |l| (l, c))));
    }

    /// Fix a stat that is over its limit (`actions::fix_stat`). The nodes it unlocks are staged, and the base
    /// stat goes into the save, for Discard to take back. The aeons follow Yuna's stats, so HP and MP that end up
    /// over a lower maximum come down with it.
    pub fn fix_stat(&mut self, save: &mut Save, ch: usize, stat: &Stat) -> Result<(), String> {
        let over = |s: &Save| stat_caps::mismatched(s).into_iter().filter(|m| m.over).map(|m| m.ch).collect::<Vec<_>>();
        let change = |s: &mut Save| {
            let before = over(s);
            actions::fix_stat(s, ch, stat)?;
            over(s).into_iter().filter(|c| !before.contains(c)).try_for_each(|c| stat_caps::fill(s, c))
        };
        self.edit_with_stats(save, change).map(drop)
    }

    /// Make any change to what the user sees, which is the save with everything pending in it. What it does to the grid,
    /// and the abilities that go with nodes, become pending. The rest goes into the save, so that saving gives what the change made.
    /// Returns whether the save itself changed.
    ///
    /// Whatever can touch both comes through here: learning abilities, Max Stats, Auto-build, the fixes and Clone.
    pub fn edit(&mut self, save: &mut Save, change: impl FnOnce(&mut Save) -> Result<(), String>) -> Result<bool, String> {
        self.split(save, false, |_, _| false, change).map(|(_, changed)| changed)
    }

    /// `edit` for a change that works stats out from the grid, such as Max Stats: Discard puts them back along with the nodes they count on.
    /// Also returns the save as the change left it.
    pub fn edit_with_stats(&mut self, save: &mut Save, change: impl FnOnce(&mut Save) -> Result<(), String>) -> Result<(Save, bool), String> {
        self.split(save, false, Pending::unlocks_for, change)
    }

    /// What `edit` and the like have in common. `levels_wait` keeps sphere levels pending, as Auto-build spends them on its nodes, and
    /// `remember` says for whom Discard should put the stats back.
    fn split(&mut self, save: &mut Save, levels_wait: bool, remember: fn(&Pending, usize) -> bool, change: impl FnOnce(&mut Save) -> Result<(), String>) -> Result<(Save, bool), String> {
        let before = self.applied(save)?;
        let new = self.stage(save, change)?;
        if !levels_wait {
            for (c, (spent, unspent)) in self.levels.iter_mut() {
                // A level count set by hand or by Max Stats replaces what was pending.
                *spent = if strength::spent(&new, *c) == strength::spent(&before, *c) { *spent } else { 0 };
                *unspent = if strength::unspent(&new, *c) == strength::unspent(&before, *c) { *unspent } else { 0 };
            }
            self.levels.retain(|_, l| *l != (0, 0));
        }
        for ch in 0..edit::CHARACTER_COUNT {
            if remember(self, ch) && kept_stats().any(|st| edit::read_stat(save, &st, ch) != edit::read_stat(&new, &st, ch)) {
                self.remember(save, &new, ch);
            }
        }
        let mut changed = false;
        // What goes into the save can change what the pending nodes do: with another spell known, Lulu's Fire Fury no
        // longer has to stand in. So look again.
        for _ in 0..3 {
            let now = self.applied(save)?;
            let differs: Vec<usize> = (0..now.buf.len()).filter(|&i| now.buf[i] != new.buf[i] && !on_grid(i)).collect();
            if differs.is_empty() {
                break;
            }
            for i in differs {
                // The other bits of the byte can belong to something pending.
                let bits = now.buf[i] ^ new.buf[i];
                save.buf[i] = save.buf[i] & !bits | new.buf[i] & bits;
            }
            changed = true;
        }
        Ok((new, changed))
    }

    /// Whether nodes that count for this character's stats are waiting to be unlocked.
    fn unlocks_for(&self, ch: usize) -> bool {
        self.act.iter().any(|(&(_, c), &on)| c == whose_nodes(ch) && on)
    }

    /// Whether anything pending can change this character's stats.
    fn matters_to(&self, ch: usize) -> bool {
        !self.types.is_empty() || self.act.keys().any(|&(_, c)| c == whose_nodes(ch))
    }

    /// Note one character's stats in `save`, about to become those in `new`, for Discard to put back. After a second time,
    /// the first "before" still holds.
    fn remember(&mut self, save: &Save, new: &Save, ch: usize) {
        let read = |s: &Save| kept_stats().map(|st| edit::read_stat(s, &st, ch).unwrap_or(0)).collect::<Vec<_>>();
        let (old, new) = (read(save), read(new));
        let kept = self.stats.entry(ch).or_insert_with(|| old.iter().map(|&v| (v, v)).collect());
        for (k, (old, new)) in kept.iter_mut().zip(old.into_iter().zip(new)) {
            // A value typed in since the last time is the one to go back to.
            *k = (if k.1 == old { k.0 } else { old }, new);
        }
    }

    /// The characters whose current HP or MP isn't at the maximum they have with the pending changes.
    #[cfg(test)]
    pub fn mismatched(&self, save: &Save) -> Vec<Mismatch> {
        self.applied(save).map(|new| stat_caps::mismatched(&new)).unwrap_or_default()
    }

    /// Set current HP and MP in the save to the maximum with the pending changes, for everyone `stat_caps::mismatched`, and return them.
    /// The main window's warnings menu and Auto-build run this. Discard puts the old values back for those
    /// with pending changes.
    pub fn fix_hp_mp(&mut self, save: &mut Save) -> Result<Vec<Mismatch>, String> {
        let list = stat_caps::mismatched(&self.applied(save)?);
        if !list.is_empty() {
            self.split(save, false, Pending::matters_to, |s| list.iter().try_for_each(|m| stat_caps::fill(s, m.ch)))?;
        }
        Ok(list)
    }

    /// Lower the aeons' bonuses that are over the limit with the pending changes.
    pub fn fix_aeons(&mut self, save: &mut Save) -> Result<(), String> {
        self.edit(save, |s| aeon::fix(s).map(drop)).map(drop)
    }

    /// Drop everything pending. Stats worked out from the pending nodes go back to what
    /// they were, except those changed again since. Returns true if the save changed.
    pub fn discard(&mut self, save: &mut Save) -> bool {
        let mut changed = false;
        for (ch, kept) in std::mem::take(self).stats {
            for (stat, (before, after)) in kept_stats().zip(kept) {
                if before != after && edit::read_stat(save, &stat, ch) == Ok(after) {
                    changed |= edit::write_stat(save, &stat, ch, before).is_ok();
                }
            }
        }
        changed
    }

    /// A copy of the save with the pending changes in it.
    pub fn applied(&self, save: &Save) -> Result<Save, String> {
        let mut new = save.clone();
        self.clone().apply(&mut new).map_err(|_| tr("could not apply the pending sphere grid changes"))?;
        Ok(new)
    }

    /// The closed lock that a character's walk waits at. `shown` is the save with the pending changes.
    pub fn stopped_at(&self, shown: &Save, ch: usize) -> Option<usize> {
        self.walks.iter().filter(|w| w.0 == ch).find_map(|&(_, from, to)| trails::way(shown, ch, from, to)?.locks.first().copied())
    }

    /// `applied` for showing: the save as it is if the changes don't fit it. Each frame needs it in several places, so
    /// the last answer is kept.
    pub fn shown(&self, save: &Save) -> Save {
        if self.is_empty() {
            return save.clone();
        }
        SHOWN.with_borrow_mut(|last| match last {
            Some((s, p, shown)) if s.buf == save.buf && p == self => shown.clone(),
            _ => {
                let shown = self.applied(save).unwrap_or_else(|_| save.clone());
                *last = Some((save.clone(), self.clone(), shown.clone()));
                shown
            }
        })
    }

    /// Drop staged types of nodes whose type was just changed in the save itself, and the clearing of trails that were
    /// just added to there.
    pub fn yield_to(&mut self, old: &Save, new: &Save) {
        let added = |c| (0..sphere::LINK_COUNT).any(|l| sphere::travelled(old, l, c) == Ok(false) && sphere::travelled(new, l, c) == Ok(true));
        let added: Vec<_> = (0..PARTY).map(added).collect();
        self.trails.retain(|&(_, c), on| *on || !added[c]);
        self.types.retain(|&n, _| sphere::node_type(old, n) == sphere::node_type(new, n));
    }

    /// Drop entries the save already matches (for example after an Actions menu edit).
    pub fn prune(&mut self, save: &Save) {
        self.act.retain(|&(n, c), v| sphere::activated(save, n, c).ok() != Some(*v));
        self.pos.retain(|&c, v| sphere::position(save, c).ok() != Some(*v));
        self.types.retain(|&n, t| sphere::node_type(save, n).ok() != Some(*t));
        self.reset &= !self.types.is_empty();
        self.walked.nodes.retain(|n| self.act.get(n) == Some(&true));
        self.walked.locks.retain(|n| self.types.contains_key(n));
        self.trails.retain(|&(l, c), on| sphere::travelled(save, l, c) != Ok(*on));
        self.walked.links.retain(|&(l, c)| sphere::travelled(save, l, c) == Ok(false) || self.trails.get(&(l, c)) == Some(&false));
        // There is nothing to take back once the save holds every stat node and none is being turned off.
        let act = &self.act;
        self.stats.retain(|&c, _| act.keys().any(|&(n, k)| k == c && sphere::node_type(save, n).is_ok_and(sphere::is_stat)) || (0..NODE_SLOTS).any(|n| sphere::node_type(save, n).is_ok_and(sphere::is_stat) && sphere::activated(save, n, c) == Ok(false)));
    }

    /// Write everything to the save. Returns true if anything changed.
    pub fn apply(&mut self, save: &mut Save) -> Result<bool, String> {
        let any = !self.is_empty();
        if any {
            (if self.reset { sphere::change_types } else { sphere::change_nodes })(save, &self.types, &self.act)?;
            // Cleared trails go first, because someone may have walked there again since.
            for on in [false, true] {
                self.trails.iter().filter(|t| *t.1 == on).try_for_each(|(&(l, c), _)| sphere::set_travelled(save, l, c, on))?;
            }
            sphere::walk(save, &self.walked)?;
        }
        self.pos.iter().try_for_each(|(&c, &n)| sphere::set_position(save, c, n))?;
        self.walks.iter().try_for_each(|&(c, from, to)| trails::walk(save, c, from, to))?;
        for (&c, &(spent, unspent)) in &self.levels {
            strength::change_levels(save, c, spent, unspent);
        }
        *self = Pending::default();
        Ok(any)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::fixtures;
    use ffx_core::trails::Way;
    use std::collections::BTreeSet;

    /// The links a character has with these changes.
    fn trail(p: &Pending, save: &Save, ch: usize) -> BTreeSet<usize> {
        let new = p.applied(save).unwrap();
        (0..sphere::LINK_COUNT).filter(|&l| sphere::travelled(&new, l, ch).unwrap()).collect()
    }

    /// Somewhere Tidus can walk to with this many locks and some new links before the first.
    fn behind(save: &Save, locks: usize) -> (u32, Way) {
        let from = sphere::position(save, 0).unwrap() as usize;
        let free = |&n: &usize| !sphere::is_lock(sphere::node_type(save, n).unwrap());
        let ways = (0..NODE_SLOTS).filter(free).filter_map(|n| Some((n as u32, trails::way(save, 0, from, n)?)));
        ways.into_iter().find(|(_, w)| w.locks.len() == locks && w.open > 0 && w.links.len() > w.open).unwrap()
    }

    /// Walking past a lock draws the way up to it. Opening the lock carries it on, and closing it takes that back.
    #[test]
    fn opening_the_lock_completes_the_walk() {
        let save = fixtures::save(fixtures::LATER);
        let stop = |p: &Pending| p.stopped_at(&p.applied(&save).unwrap(), 0);
        let old = trail(&Pending::default(), &save, 0);
        let (to, way) = behind(&save, 1);
        let mut p = Pending::default();
        assert_eq!(stop(&p), None);
        p.move_to(&save, 0, to, false);
        let short: BTreeSet<_> = old.iter().chain(&way.links[..way.open]).copied().collect();
        let long: BTreeSet<_> = old.iter().chain(&way.links).copied().collect();
        assert_eq!((trail(&p, &save, 0), stop(&p)), (short.clone(), Some(way.locks[0])));
        p.toggle_lock(&save, way.locks[0]);
        assert_eq!((trail(&p, &save, 0), stop(&p)), (long.clone(), None));
        p.toggle_lock(&save, way.locks[0]);
        assert_eq!((trail(&p, &save, 0), stop(&p)), (short, Some(way.locks[0])));

        // Or all locks at once.
        let (to, way) = behind(&save, 2);
        let mut p = Pending::default();
        p.walk_and_open(&save, 0, to);
        assert_eq!((trail(&p, &save, 0), stop(&p)), (old.iter().chain(&way.links).copied().collect(), None));
        assert!(way.locks.iter().all(|&n| p.unlocking(n)) && p.position(&save, 0) == Some(to));
    }

    /// Teleporting draws nothing and ends a walk that waits at a lock, but keeps what was drawn. The next walk starts there.
    #[test]
    fn a_teleport_leaves_a_gap() {
        let save = fixtures::save(fixtures::LATER);
        let old = trail(&Pending::default(), &save, 0);
        let (to, way) = behind(&save, 1);
        let mut p = Pending::default();
        p.move_to(&save, 0, to, true);
        assert_eq!((trail(&p, &save, 0), p.position(&save, 0)), (old.clone(), Some(to)));

        let mut p = Pending::default();
        p.move_to(&save, 0, to, false);
        let short = trail(&p, &save, 0);
        assert!(short.len() > old.len());
        p.move_to(&save, 0, to + 1, true);
        assert_eq!((trail(&p, &save, 0), p.stopped_at(&p.applied(&save).unwrap(), 0)), (short.clone(), None));
        p.toggle_lock(&save, way.locks[0]);
        assert_eq!(trail(&p, &save, 0), short, "opening the lock draws nothing any more");

        // One link on from where they landed.
        let near = |&&(a, b): &&(usize, usize)| [a, b].contains(&(to as usize + 1)) && [a, b].iter().all(|&n| !sphere::is_lock(p.node_type(&save, n).unwrap()));
        let links = sphere::links(Grid::of(&save));
        let link = links.iter().find(near).unwrap();
        let next = if link.0 == to as usize + 1 { link.1 } else { link.0 };
        p.move_to(&save, 0, next as u32, false);
        let new: Vec<_> = trail(&p, &save, 0).difference(&short).copied().collect();
        assert!(new.len() <= 1 && new.iter().all(|&l| links[l] == *link), "{new:?}");
    }

    /// Clearing takes all of one character's trails, those not saved yet too. They can walk again after it.
    #[test]
    fn trails_can_be_cleared() {
        let mut save = fixtures::save(fixtures::LATER);
        let before = save.clone();
        let (to, way) = behind(&save, 1);
        let mut p = Pending::default();
        p.move_to(&save, 0, to, false);
        p.clear_trails(&save, 0);
        assert!(trail(&p, &save, 0).is_empty());
        assert!((1..PARTY).all(|c| trail(&p, &save, c) == trail(&Pending::default(), &before, c)));
        assert_eq!((p.position(&save, 0), p.redrawn().collect::<Vec<_>>()), (Some(to), vec![0]));
        // Back over the same links, into a lock, and away from there.
        p.move_to(&save, 0, sphere::position(&save, 0).unwrap(), true);
        p.move_to(&save, 0, to, false);
        let again = trail(&p, &save, 0);
        assert!(!again.is_empty() && way.links[..way.open].iter().all(|l| again.contains(l)));
        p.move_to(&save, 0, 0, true);
        p.prune(&save);
        assert_eq!(trail(&p, &save, 0), again);
        // Another change to the grid keeps it.
        p.stage(&save, |s| sphere::activate_all(s, Some(3))).unwrap();
        assert_eq!(trail(&p, &save, 0), again);
        assert!(save.buf == before.buf);
        p.apply(&mut save).unwrap();
        assert_eq!(trail(&p, &save, 0), again);
        assert!(p.is_empty());
    }

    /// The kept answer never outlives a change to the save or to what is pending.
    #[test]
    fn what_is_shown_follows_every_change() {
        let mut save = fixtures::save(fixtures::LATER);
        let mut p = Pending::default();
        let check = |p: &Pending, s: &Save| (0..2).for_each(|_| assert!(p.shown(s).buf == p.applied(s).unwrap().buf));
        check(&p, &save);
        p.move_to(&save, 0, 100, false);
        check(&p, &save);
        let before = (save.clone(), p.clone());
        edit::write_stat(&mut save, &edit::STRENGTH, 0, 77).unwrap();
        check(&p, &save);
        crate::characters::max_stats(&mut save, &mut p, &[0, 1]);
        check(&p, &save);
        check(&before.1, &before.0);
        p.discard(&mut save);
        check(&p, &save);
    }

    /// Resetting the nodes and saving changes no activation byte, not even of nodes that become empty or a lock again.
    /// It waits for the save, and with it everything else that is pending.
    #[test]
    fn a_reset_leaves_who_has_a_node_alone() {
        let mut save = fixtures::save(fixtures::LATER);
        let start = sphere::new_game_types(Grid::of(&save));
        let lock = start.iter().position(|&t| sphere::is_lock(t)).unwrap();
        let empty = start.iter().rposition(|&t| t == sphere::EMPTY_NODE).unwrap();
        sphere::max_sphere_grid(&mut save).unwrap();
        sphere::activate_all(&mut save, Some(4)).unwrap();
        sphere::change_nodes(&mut save, &BTreeMap::new(), &[((lock, 4), true), ((empty, 4), true)].into()).unwrap();
        sphere::delete_ability_nodes(&mut save).unwrap();
        // Known without a node.
        abilities::all().iter().try_for_each(|a| abilities::set(&mut save, 2, a, true)).unwrap();
        let before = save.clone();
        let bits = |s: &Save| s.buf[sphere::NODES..][..2 * NODE_SLOTS].iter().skip(1).step_by(2).copied().collect::<Vec<_>>();
        assert!([lock, empty].iter().all(|&n| sphere::activated(&save, n, 4) == Ok(true)));

        let mut p = Pending::default();
        p.reset(&save).unwrap();
        assert!(save.buf == before.buf && p.act.is_empty());
        p.prune(&save);
        let once = p.clone();
        p.reset(&save).unwrap();
        assert!(p == once, "nothing left to do");
        let mut saved = save.clone();
        p.clone().apply(&mut saved).unwrap();
        assert_eq!(sphere::changed_nodes(&saved), Ok(BTreeMap::new()));
        assert!(bits(&saved) == bits(&before));

        // The bits left on empty nodes can still be cleaned.
        assert!(p.clean_empty(&save) > 0);
        p.apply(&mut save).unwrap();
        assert!(sphere::activated(&save, empty, 4) == Ok(false) && sphere::activated(&save, lock, 4) == Ok(true));
    }

    /// Resetting closes locks that were opened but not saved, and with that ends the way through them.
    #[test]
    fn a_reset_takes_back_pending_types() {
        let save = fixtures::save(fixtures::LATER);
        let (to, way) = behind(&save, 1);
        let mut p = Pending::default();
        p.walk_and_open(&save, 0, to);
        p.reset(&save).unwrap();
        assert_eq!(p.stopped_at(&p.applied(&save).unwrap(), 0), Some(way.locks[0]));
        assert_eq!(p.position(&save, 0), Some(to));
    }

    /// Nobody keeps a node that becomes empty, whichever way it does.
    #[test]
    fn an_emptied_node_is_locked_for_everyone() {
        let mut save = fixtures::save(fixtures::LATER);
        // An edited save can have ticks on a lock.
        let lock = (0..NODE_SLOTS).find(|&n| sphere::node_type(&save, n).is_ok_and(sphere::is_lock)).unwrap();
        let stat = free_node(&save);
        sphere::change_nodes(&mut save, &BTreeMap::new(), &(0..PARTY).flat_map(|c| [((lock, c), true), ((stat, c), true)]).collect()).unwrap();
        let empty = |s: &Save, n: usize| sphere::node_type(s, n) == Ok(sphere::EMPTY_NODE) && (0..PARTY).all(|c| sphere::activated(s, n, c) == Ok(false));
        let mut p = Pending::default();
        assert!(p.toggle_lock(&save, lock));
        p.set_contents(&save, stat, sphere::EMPTY_NODE);
        assert!((0..PARTY).all(|c| [lock, stat].iter().all(|&n| !p.active(&save, n, c) && !p.can_set(&save, n, c))));
        let new = p.applied(&save).unwrap();
        assert!(empty(&new, lock) && empty(&new, stat));
        assert!(p.toggle_lock(&save, lock));
        p.put_back(&save, stat);
        assert!(p.is_empty());
        for n in [lock, stat] {
            sphere::set_node_type(&mut save, n, sphere::EMPTY_NODE).unwrap();
            assert!(empty(&save, n));
        }
    }

    /// `edit` shares a change out between the save and what is pending, and together they give what the change made.
    #[test]
    fn an_edit_is_split_between_the_grid_and_the_save() {
        let mut save = fixtures::save(fixtures::LATER);
        let spell = |name: &str| *abilities::all().iter().find(|a| a.flag.label == name).unwrap();
        let (holy, flare, ultima) = (spell("Holy"), spell("Flare"), spell("Ultima"));
        for a in abilities::all() {
            abilities::set(&mut save, edit::LULU, a, false).unwrap();
        }
        // No node teaches Flare here.
        for n in (0..NODE_SLOTS).filter(|&n| sphere::node_type(&save, n) == Ok(flare.node)).collect::<Vec<_>>() {
            sphere::set_node_type(&mut save, n, sphere::EMPTY_NODE).unwrap();
        }
        let start = save.clone();
        let mut p = Pending::default();
        let mut made = None;
        let changed = p.edit(&mut save, |s| {
            abilities::set(s, edit::LULU, &ultima, true)?;
            abilities::set(s, edit::LULU, &flare, true)?;
            abilities::set(s, 0, &holy, true)?;
            edit::write_stat(s, &edit::STRENGTH, 0, 77)?;
            edit::write_stat(s, &edit::SPHERE_LEVEL, 0, 55)?;
            made = Some(s.clone());
            Ok(())
        });
        assert_eq!(changed, Ok(true));
        let new = p.applied(&save).unwrap();
        assert!((0..new.buf.len()).all(|i| on_grid(i) || new.buf[i] == made.as_ref().unwrap().buf[i]));
        let knows = |s: &Save, a: &abilities::GridAbility, ch| edit::character_flag(s, a.flag, ch).unwrap();
        assert!(knows(&save, &flare, edit::LULU) && !knows(&save, &ultima, edit::LULU) && !knows(&save, &holy, 0), "only Flare can't wait");
        // Discard leaves what was written to the save, as if it had been typed in.
        p.discard(&mut save);
        assert_eq!([&edit::STRENGTH, &edit::SPHERE_LEVEL].map(|s| edit::read_stat(&save, s, 0)), [Ok(77), Ok(55)]);
        assert!(p.is_empty() && !on_grid(edit::char_offset(edit::SPHERE_LEVEL.offset, 0)));
        assert!((0..save.buf.len()).filter(|&i| on_grid(i)).all(|i| save.buf[i] == start.buf[i]));
        // An error changes nothing.
        let before = (save.clone(), p.clone());
        assert!(p.edit(&mut save, |s| edit::write_stat(s, &edit::STRENGTH, 0, 1).and(Err("no".into()))).is_err());
        assert!(save.buf == before.0.buf && p == before.1);
    }

    /// The same as in the game: an MP Sphere on empty node 69 changes its type and nothing else.
    #[test]
    fn filling_and_clearing_a_node() {
        let save = fixtures::save(fixtures::LATER);
        let mut p = Pending::default();
        let empty = (0..NODE_SLOTS).find(|&n| sphere::node_type(&save, n) == Ok(sphere::EMPTY_NODE)).unwrap();
        p.set_contents(&save, empty, 36);
        let new = p.applied(&save).unwrap();
        assert_eq!((0..save.buf.len()).filter(|&i| save.buf[i] != new.buf[i]).collect::<Vec<_>>(), [sphere::node_offset(empty)]);
        p.toggle(&save, empty, 4);
        assert!(p.active(&save, empty, 4), "a filled node can be unlocked");
        p.put_back(&save, empty);
        assert!(p.is_empty());

        // Clearing a node locks it for everyone who has it, and changing it back gives it to them again.
        let had = |n: usize| (0..PARTY).filter(|&c| sphere::activated(&save, n, c).unwrap()).count();
        let n = (0..NODE_SLOTS).find(|&n| sphere::node_type(&save, n).is_ok_and(sphere::is_stat) && had(n) > 0).unwrap();
        p.set_contents(&save, n, sphere::EMPTY_NODE);
        let new = p.applied(&save).unwrap();
        assert_eq!(new.buf[sphere::node_offset(n)..][..2], [sphere::EMPTY_NODE, 0]);
        p.put_back(&save, n);
        assert!(p.is_empty());
    }

    fn p_can(save: &Save, n: usize, ch: usize) -> bool {
        Pending::default().can_set(save, n, ch)
    }

    /// Moving someone draws their way there, also past nodes they haven't unlocked, and unlocks nothing.
    #[test]
    fn a_move_draws_the_way_and_unlocks_nothing() {
        let save = fixtures::save(fixtures::LATER);
        let nodes = |s: &Save| s.buf[sphere::NODES..][..2 * NODE_SLOTS].to_vec();
        let mut passed = 0;
        for to in (0..NODE_SLOTS).step_by(7).filter(|&n| sphere::node_type(&save, n).is_ok_and(|t| t != 0xFF && !sphere::is_lock(t))) {
            let mut p = Pending::default();
            p.move_to(&save, 0, to as u32, false);
            let new = p.applied(&save).unwrap();
            assert!(nodes(&new) == nodes(&save));
            let on = |s: &Save, l| sphere::travelled(s, l, 0).unwrap();
            let drawn = sphere::links(Grid::of(&save)).into_iter().enumerate().filter(|&(l, _)| on(&new, l) && !on(&save, l));
            passed += drawn.filter(|(_, (a, b))| [*a, *b].iter().all(|&n| sphere::node_type(&save, n).unwrap() != sphere::EMPTY_NODE && !sphere::activated(&save, n, 0).unwrap())).count();
        }
        assert!(passed > 50, "{passed}");
    }

    /// Unlocking or locking a node draws no trail and takes none away. Taking it back leaves the save as it was.
    #[test]
    fn a_click_on_a_node_leaves_the_trails_alone() {
        let save = fixtures::save(fixtures::LATER);
        let trails = |s: &Save| s.buf[sphere::LINKS..][..sphere::LINK_COUNT].to_vec();
        let mut p = Pending::default();
        for (n, ch) in (0..NODE_SLOTS).flat_map(|n| (0..PARTY).map(move |ch| (n, ch))).filter(|&(n, ch)| p_can(&save, n, ch)) {
            // Every node they have, and some of the others.
            if !sphere::activated(&save, n, ch).unwrap() && n % 9 != 0 {
                continue;
            }
            p.toggle(&save, n, ch);
            let new = p.applied(&save).unwrap();
            assert!(new.buf != save.buf && trails(&new) == trails(&save));
            p.toggle(&save, n, ch);
            assert!(p.is_empty() && p.applied(&save).unwrap().buf == save.buf);
        }
    }

    #[test]
    fn pending_changes_wait_for_save() {
        let mut save = fixtures::save(fixtures::LATER);
        let before = save.buf.clone();
        let mut p = Pending::default();
        // Node 6 (Flee): Tidus has it in this save.
        let (n, tidus, yuna) = (6, 0, 1);
        let t0 = sphere::activated(&save, n, tidus).unwrap();
        let y0 = sphere::activated(&save, n, yuna).unwrap();
        p.toggle(&save, n, yuna);
        p.toggle(&save, n, tidus);
        assert_eq!(p.len(), 2);
        assert_eq!(p.active(&save, n, yuna), !y0);
        assert_eq!(p.state(&save, n, yuna), if y0 { Unlock::TurningOff } else { Unlock::TurningOn });
        assert_eq!(p.state(&save, n, tidus), if t0 { Unlock::TurningOff } else { Unlock::TurningOn });
        assert_eq!(p.state(&save, n, 2), if sphere::activated(&save, n, 2).unwrap() { Unlock::On } else { Unlock::Off });
        assert!(save.buf == before, "staging must not touch the save");
        p.toggle(&save, n, tidus);
        assert_eq!(p.len(), 1, "toggling back drops the change");
        p.move_to(&save, yuna, 6, true);
        assert!(p.apply(&mut save).unwrap());
        assert!(p.is_empty());
        assert_eq!(sphere::activated(&save, n, yuna).unwrap(), !y0);
        assert_eq!(sphere::activated(&save, n, tidus).unwrap(), t0, "other characters keep their bit");
        assert_eq!(sphere::position(&save, yuna).unwrap(), 6);
        // Only node 6's activation byte, Yuna's Flee and her position changed.
        let flee = 22090 + 148 + 3;
        let diff: Vec<usize> = (0..save.buf.len()).filter(|&i| save.buf[i] != before[i]).collect();
        let pos = sphere::POSITIONS + 2;
        assert!(diff.iter().all(|&i| i == sphere::node_offset(n) + 1 || i == flee || i == pos || i == pos + 1), "{diff:?}");
    }

    /// `stage` leads to the same grid and abilities as editing the save directly, without touching it.
    #[test]
    fn staging_a_change_ends_up_as_the_change() {
        type Op = fn(&mut Save) -> Result<(), String>;
        let ops: [Op; 6] = [
            |s| abilities::all().iter().try_for_each(|a| abilities::set(s, 5, a, true)),
            sphere::max_sphere_grid,
            |s| sphere::activate_all(s, Some(2)),
            sphere::delete_ability_nodes,
            |s| sphere::set_position(s, 1, 40),
            |s| sphere::set_node_type(s, 300, abilities::all()[60].node).and_then(|_| sphere::change_nodes(s, &BTreeMap::new(), &[((300, 4), true)].into())),
        ];
        let save = fixtures::save(fixtures::LATER);
        let start = save.buf.clone();
        let (mut p, mut direct) = (Pending::default(), save.clone());
        for op in ops {
            p.stage(&save, op).unwrap();
            op(&mut direct).unwrap();
            p.prune(&save);
            assert!(save.buf == start);
            assert!(p.applied(&save).unwrap().buf == direct.buf);
            assert_eq!(abilities::sync(&mut direct.clone()).unwrap(), []);
        }
        // Staging the way back leaves nothing pending.
        p.stage(&save, |s| { *s = save.clone(); Ok(()) }).unwrap();
        assert!(p.is_empty());
    }

    #[test]
    fn empty_nodes_cannot_be_toggled() {
        let save = fixtures::save(fixtures::LATER);
        let n = (0..sphere::NODE_SLOTS).find(|&i| sphere::node_type(&save, i).unwrap() == sphere::EMPTY_NODE).unwrap();
        let mut p = Pending::default();
        p.toggle(&save, n, 0);
        p.set_active(&save, n, 1, !sphere::activated(&save, n, 1).unwrap());
        assert!(p.is_empty());
        assert_eq!(p.active(&save, n, 0), sphere::activated(&save, n, 0).unwrap(), "shows the saved bit");
    }

    #[test]
    fn key_sphere_turns_a_lock_into_an_empty_node() {
        let mut save = fixtures::save(fixtures::LATER);
        let before = save.buf.clone();
        let n = (0..sphere::NODE_SLOTS).find(|&i| sphere::node_type(&save, i).unwrap() == 39).expect("a Lv. 1 Lock");
        let mut p = Pending::default();
        // The activation bits of a lock aren't the lock: they can't be toggled.
        p.toggle(&save, n, 0);
        assert!(p.is_empty());
        assert!(p.toggle_lock(&save, n));
        assert!(p.unlocking(n));
        assert_eq!(p.node_type(&save, n), Some(sphere::EMPTY_NODE));
        assert!(save.buf == before, "staging must not touch the save");
        p.toggle_lock(&save, n);
        assert!(p.is_empty(), "clicking again keeps the lock");
        p.toggle_lock(&save, n);
        assert!(p.apply(&mut save).unwrap());
        assert_eq!(sphere::node_type(&save, n).unwrap(), sphere::EMPTY_NODE);
        // Only the type byte changed; the activation byte is as saved.
        let diff: Vec<usize> = (0..save.buf.len()).filter(|&i| save.buf[i] != before[i]).collect();
        assert_eq!(diff, vec![sphere::node_offset(n)]);
        // Not a lock any more: nothing to convert.
        assert!(!p.toggle_lock(&save, n));
    }

    #[test]
    fn key_sphere_matches_the_game() {
        // The same save before and after Tidus used a Lv. 1 Key Sphere on node 1 in the game.
        let mut save = fixtures::save(fixtures::KEYSPHERE_BEFORE);
        let game = fixtures::save(fixtures::KEYSPHERE_AFTER);
        assert_eq!(sphere::node_type(&save, 1).unwrap(), 39, "Lv. 1 Lock before");
        let mut p = Pending::default();
        assert!(p.toggle_lock(&save, 1));
        p.apply(&mut save).unwrap();
        // Every node now matches the game's save. The game leaves the bit Tidus has on the lock, which was set by hand.
        let mut want = game.clone();
        sphere::change_nodes(&mut want, &BTreeMap::new(), &[((1, 0), false)].into()).unwrap();
        let nodes = sphere::NODES..sphere::NODES + 2 * sphere::NODE_SLOTS;
        assert!(game.buf[nodes.clone()] != want.buf[nodes.clone()] && save.buf[nodes.clone()] == want.buf[nodes]);
    }

    #[test]
    fn empty_node_bits_can_only_be_cleared() {
        // In the before save, node 1 is a Lv. 1 Lock with Tidus's bit set by hand.
        let before = fixtures::save(fixtures::KEYSPHERE_BEFORE);
        let mut p = Pending::default();
        assert!(!p.can_set(&before, 1, 0), "a lock's bits aren't the lock");
        // The game opened it and left the bit.
        let mut save = fixtures::save(fixtures::KEYSPHERE_AFTER);
        // Empty: Tidus's bit can be cleared, Yuna's can't be set.
        assert!(p.can_set(&save, 1, 0));
        assert!(!p.can_set(&save, 1, 1));
        p.set_active(&save, 1, 1, true);
        assert!(!p.active(&save, 1, 1));
        let other = (0..sphere::NODE_SLOTS)
            .filter(|&n| n != 1 && sphere::node_type(&save, n).unwrap() == sphere::EMPTY_NODE)
            .map(|n| (0..PARTY).filter(|&c| sphere::activated(&save, n, c).unwrap()).count())
            .sum::<usize>();
        assert_eq!(p.clean_empty(&save), 1 + other);
        p.apply(&mut save).unwrap();
        assert_eq!(sphere::node_type(&save, 1).unwrap(), sphere::EMPTY_NODE);
        for n in (0..sphere::NODE_SLOTS).filter(|&n| sphere::node_type(&save, n).unwrap() == sphere::EMPTY_NODE) {
            assert!((0..PARTY).all(|c| !sphere::activated(&save, n, c).unwrap()), "node {n}");
        }
        assert_eq!(p.clean_empty(&save), 0);
    }
    /// Auto-build's nodes, links, positions and levels wait together, and are saved or dropped together.
    #[test]
    fn auto_build_waits_for_save() {
        let save = fixtures::save(fixtures::LATER);
        let build = ffx_core::chapter::all()[84].auto_build(&save).unwrap();
        let mut built = save.clone();
        build.apply(&mut built).unwrap();
        let mut pending = Pending::default();
        pending.toggle(&save, 300, 0);
        let mut open = save.clone();
        pending.build(&mut open, &build).unwrap();
        // Current HP is full right away: Kimahri has HP +5% armor.
        let hp = |s: &Save| s.uint(22056 + 3 * 148, 4).unwrap();
        assert!(hp(&open) > hp(&save));
        assert_eq!(hp(&open), stat_caps::maximum(&built, 3).unwrap().0);
        assert!(pending.active(&save, 300, 0), "what was pending before stays");
        assert!(!build.locks.is_empty() && build.locks.iter().all(|&n| pending.unlocking(n)));
        // More pending changes on top don't lose or double anything.
        pending.stage(&open, |_| Ok(())).unwrap();
        pending.toggle(&open, 300, 0);
        pending.prune(&open);
        let mut saved = open.clone();
        assert_eq!(pending.clone().apply(&mut saved), Ok(true));
        assert!(saved.buf == built.buf);
        assert!(pending.discard(&mut open) && pending.is_empty());
        assert!(open.buf == save.buf, "Discard takes back HP and MP too");
    }

    /// The warning counts pending changes, and filling HP and MP is undone with them.
    #[test]
    fn current_hp_mismatch_follows_the_grid() {
        let start = fixtures::save(fixtures::LATER);
        let names = |p: &Pending, s: &Save| p.mismatched(s).iter().map(|m| (m.ch, m.hp, m.mp)).collect::<Vec<_>>();
        let node = |kind: u8, ch, on| (0..NODE_SLOTS).find(|&n| sphere::node_type(&start, n) == Ok(kind) && sphere::activated(&start, n, ch) == Ok(on)).unwrap();
        let (hp, mp) = (node(34, 3, false), node(36, 1, false));
        let (mut save, mut p) = (start.clone(), Pending::default());
        assert!(names(&p, &save).is_empty());
        p.toggle(&save, hp, 3);
        p.toggle(&save, mp, 1);
        assert_eq!(names(&p, &save), [(1, false, true), (3, true, false)]);
        p.fix_hp_mp(&mut save).unwrap();
        assert!(names(&p, &save).is_empty());
        // Taking the node back leaves HP too high.
        p.toggle(&save, hp, 3);
        assert_eq!(names(&p, &save), [(3, true, false)]);
        p.toggle(&save, hp, 3);
        p.discard(&mut save);
        assert!(save.buf == start.buf);

        // Turning a node off.
        p.toggle(&save, node(34, 0, true), 0);
        assert_eq!(names(&p, &save), [(0, true, false)]);
        p.fix_hp_mp(&mut save).unwrap();
        p.discard(&mut save);
        assert!(save.buf == start.buf);

        // Without pending changes there is nothing for Discard to take back.
        save.set_uint(22056, 4, 1).unwrap();
        p.fix_hp_mp(&mut save).unwrap();
        assert!(names(&p, &save).is_empty());
        assert!(!p.discard(&mut save) && names(&p, &save).is_empty());
    }

    /// Both Fix buttons go by the same maximum: resetting a base fills HP and MP to what is left, pending nodes included.
    #[test]
    fn a_reset_base_and_low_hp_use_the_same_maximum() {
        let mut save = fixtures::save(fixtures::LATER);
        let (hp, mp) = (&edit::BASE_HP, &edit::BASE_MP);
        let mut p = Pending::default();
        for kind in [34, 36] {
            let node = (0..NODE_SLOTS).find(|&n| sphere::node_type(&save, n) == Ok(kind) && sphere::activated(&save, n, 0) == Ok(false)).unwrap();
            p.toggle(&save, node, 0);
        }
        edit::write_stat(&mut save, hp, 0, 20_000).unwrap();
        edit::write_stat(&mut save, mp, 0, 1_500).unwrap();
        p.fix_hp_mp(&mut save).unwrap();
        let now = |s: &Save| (s.uint(22056, 4).unwrap(), s.uint(22060, 4).unwrap());
        assert_eq!(now(&save), (9999, 999));
        for stat in [hp, mp] {
            p.fix_stat(&mut save, 0, stat).unwrap();
            assert!(p.mismatched(&save).is_empty(), "{} doesn't leave the other warning behind", stat.label);
        }
        let new = p.applied(&save).unwrap();
        let bonus = |s: &Stat| stat_caps::sphere_bonus(&new, 0, s);
        assert!(bonus(hp) > 400 && bonus(mp) > 120, "the pending nodes count");
        let full = (520 + bonus(hp), 12 + bonus(mp));
        assert_eq!(now(&save), full);
        save.set_uint(22056, 4, 1).unwrap();
        save.set_uint(22060, 4, 1).unwrap();
        p.fix_hp_mp(&mut save).unwrap();
        assert_eq!((now(&save), stat_caps::maximum(&new, 0).unwrap()), (full, full));
    }

    /// A pending node of Yuna's raises the aeons' maximum: the check, Fix, Max Stats and Discard all go along.
    #[test]
    fn aeons_follow_yunas_pending_nodes() {
        use ffx_core::edit::VALEFOR;
        let start = fixtures::save(fixtures::LATER);
        let (mut save, mut p) = (start.clone(), Pending::default());
        // With 420 battles done, her stats count only once they are higher than in this save.
        let hp = &edit::BASE_HP;
        edit::write_stat(&mut save, hp, 1, 8000).unwrap();
        p.fix_hp_mp(&mut save).unwrap();
        assert!(p.mismatched(&save).is_empty());
        let before = save.clone();
        let most = |s: &Save, p: &Pending| stat_caps::maximum(&p.applied(s).unwrap(), VALEFOR).unwrap().0;
        let was = most(&save, &p);
        let node = (0..NODE_SLOTS).find(|&n| sphere::node_type(&save, n) == Ok(34) && sphere::activated(&save, n, 1) == Ok(false)).unwrap();
        p.toggle(&save, node, 1);
        assert!(most(&save, &p) > was);
        assert!(p.mismatched(&save).iter().any(|m| m.ch == VALEFOR && m.hp && !m.over));
        p.fix_hp_mp(&mut save).unwrap();
        assert!(p.mismatched(&save).is_empty());
        assert_eq!(save.uint(edit::char_offset(22056, VALEFOR), 4), Ok(most(&save, &p)));
        assert!(crate::characters::max_stats(&mut save, &mut p, &[VALEFOR]));
        let own = aeon::OwnStats::read(&p.applied(&save).unwrap());
        assert_eq!(edit::read_stat(&save, hp, VALEFOR), Ok(99999 - own.base(VALEFOR, hp).unwrap()));

        // A whole use of Aeon's Soul more is too much, and Fix takes just that off.
        let full = edit::read_stat(&save, hp, VALEFOR).unwrap();
        edit::write_stat(&mut save, hp, VALEFOR, full + 100).unwrap();
        p.fix_aeons(&mut save).unwrap();
        assert_eq!(edit::read_stat(&save, hp, VALEFOR), Ok(full));
        p.discard(&mut save);
        for stat in &edit::BASE_STATS[..2] {
            assert_eq!(edit::read_stat(&save, stat, VALEFOR), edit::read_stat(&before, stat, VALEFOR));
        }
        assert_eq!(save.uint(edit::char_offset(22056, VALEFOR), 4), before.uint(edit::char_offset(22056, VALEFOR), 4));
        assert!(p.mismatched(&save).is_empty());
    }

    /// Break Limit armor put on or taken off, with nodes still pending: current HP and MP are flagged as under or over
    /// the new maximum, and Fix brings them to it.
    #[test]
    fn current_hp_and_mp_follow_the_break_limit_armor() {
        use ffx_core::equipment::{self as eq, Record};
        let mut save = fixtures::save(fixtures::LATER);
        let mut p = Pending::default();
        assert!(crate::characters::max_stats(&mut save, &mut p, &[0]));
        let worn = (0..eq::RECORDS).find(|&r| Record::read(&save, r).is_ok_and(|r| r.occupied() && r.is_armor() && r.equipped_on() == 0)).unwrap();
        let ability = |name: &str| ffx_core::tables::find_name(ffx_core::tables::AUTO_ABILITIES, name).unwrap();
        let now = |s: &Save| (s.uint(22056, 4).unwrap(), s.uint(22060, 4).unwrap());
        let stops = |s: &Save, p: &Pending| {
            let new = p.applied(s).unwrap();
            edit::BASE_STATS[..2].iter().filter(|st| stat_caps::over_now(&new, 0, st).is_some_and(|o| o.needs_armor())).count()
        };
        assert_eq!((now(&save), p.mismatched(&save).len(), stops(&save, &p)), ((9999, 999), 0, 2));

        let old = save.clone();
        eq::set_auto_ability(&mut save, worn, 0, ability("Break HP Limit")).unwrap();
        eq::set_auto_ability(&mut save, worn, 1, ability("Break MP Limit")).unwrap();
        let m = p.mismatched(&save);
        assert!(m.len() == 1 && m[0].hp && m[0].mp && !m[0].over, "{m:?}");
        p.fix_hp_mp(&mut save).unwrap();
        assert_eq!((now(&save), p.mismatched(&save).len(), stops(&save, &p)), ((99999, 9999), 0, 0));

        // Off again: the save from before, with the high HP and MP kept.
        let high = std::mem::replace(&mut save, old);
        for stat in kept_stats().filter(|s| s.label.ends_with(" HP") || s.label.ends_with(" MP")) {
            edit::write_stat(&mut save, &stat, 0, edit::read_stat(&high, &stat, 0).unwrap()).unwrap();
        }
        let m = p.mismatched(&save);
        assert!(m.len() == 1 && m[0].hp && m[0].mp && m[0].over, "{m:?}");
        p.fix_hp_mp(&mut save).unwrap();
        assert_eq!((now(&save), p.mismatched(&save).len(), stops(&save, &p)), ((9999, 999), 0, 2));
    }

    /// A stat node that nobody has, with neither the map's edge nor a character near it.
    pub fn free_node(save: &Save) -> usize {
        (200..NODE_SLOTS).find(|&n| sphere::node_type(save, n).is_ok_and(sphere::is_stat) && (0..PARTY).all(|c| !sphere::activated(save, n, c).unwrap())).unwrap()
    }
}
