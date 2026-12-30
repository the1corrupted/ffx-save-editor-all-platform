//! The changes to the sphere grid that wait for a save: made on the map, or by anything else that unlocks or fills nodes.

use crate::patch::{Entries, Members, Tail};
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
        let before = self.applied(save)?;
        let mut new = before.clone();
        let stood: Vec<_> = (0..PARTY).map(|c| sphere::position(&new, c)).collect();
        change(&mut new)?;
        aeon::follow_yuna(&before, &mut new)?;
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

    /// Fix stats of one character that are too high (`actions::fix_stat`), all of them or none. The nodes it unlocks are staged, and the base
    /// stats go into the save, for Discard to take back. The aeons follow Yuna's stats, so HP and MP that end up
    /// over a lower maximum come down with it.
    pub fn fix_stats(&mut self, save: &mut Save, ch: usize, stats: &[&Stat]) -> Result<(), String> {
        let over = |s: &Save| stat_caps::mismatched(s).into_iter().filter(|m| m.over).map(|m| m.ch).collect::<Vec<_>>();
        let change = |s: &mut Save| {
            let before = over(s);
            stats.iter().try_for_each(|stat| actions::fix_stat(s, ch, stat))?;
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
            let differs: Vec<usize> = now.bytes().iter().zip(new.bytes()).enumerate().filter(|&(i, (a, b))| a != b && !on_grid(i)).map(|(i, _)| i).collect();
            if differs.is_empty() {
                break;
            }
            for i in differs {
                // The other bits of the byte can belong to something pending.
                let bits = now.bytes()[i] ^ new.bytes()[i];
                save.bytes_mut()[i] = save.bytes()[i] & !bits | new.bytes()[i] & bits;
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
            Some((s, p, shown)) if s.bytes() == save.bytes() && p == self => shown.clone(),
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
        let before = save.clone();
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
        if any {
            aeon::follow_yuna(&before, save)?;
        }
        *self = Pending::default();
        Ok(any)
    }
}

/// The differences between two states of `Pending`, for the undo history. See `patch`.
#[derive(Clone)]
pub struct Patch {
    act: Entries<(usize, usize), bool>,
    pos: Entries<usize, u32>,
    types: Entries<usize, u8>,
    reset: bool,
    walked_nodes: Members<(usize, usize)>,
    walked_links: Members<(usize, usize)>,
    walked_locks: Members<usize>,
    walks: Tail<(usize, usize, usize)>,
    trails: Entries<(usize, usize), bool>,
    levels: Entries<usize, (u32, i32)>,
    stats: Entries<usize, Vec<(u32, u32)>>,
}

impl Patch {
    /// What turns `from` into `to`.
    pub fn between(from: &Pending, to: &Pending) -> Patch {
        // Taken apart so that something new in `Pending` has to be added here too.
        let Pending { act, pos, types, reset, walked: Walked { nodes, links, locks }, walks, trails, levels, stats } = to;
        Patch {
            act: Entries::between(&from.act, act),
            pos: Entries::between(&from.pos, pos),
            types: Entries::between(&from.types, types),
            reset: *reset,
            walked_nodes: Members::between(&from.walked.nodes, nodes),
            walked_links: Members::between(&from.walked.links, links),
            walked_locks: Members::between(&from.walked.locks, locks),
            walks: Tail::between(&from.walks, walks),
            trails: Entries::between(&from.trails, trails),
            levels: Entries::between(&from.levels, levels),
            stats: Entries::between(&from.stats, stats),
        }
    }

    /// Turn one into the other, and this into the way back.
    pub fn swap(&mut self, p: &mut Pending) {
        self.act.swap(&mut p.act);
        self.pos.swap(&mut p.pos);
        self.types.swap(&mut p.types);
        std::mem::swap(&mut self.reset, &mut p.reset);
        self.walked_nodes.swap(&mut p.walked.nodes);
        self.walked_links.swap(&mut p.walked.links);
        self.walked_locks.swap(&mut p.walked.locks);
        self.walks.swap(&mut p.walks);
        self.trails.swap(&mut p.trails);
        self.levels.swap(&mut p.levels);
        self.stats.swap(&mut p.stats);
    }

    /// How much memory it takes besides its own size.
    pub fn memory(&self) -> usize {
        let grid = self.act.memory() + self.pos.memory() + self.types.memory() + self.trails.memory() + self.levels.memory();
        let walked = self.walked_nodes.memory() + self.walked_links.memory() + self.walked_locks.memory() + self.walks.memory();
        grid + walked + self.stats.memory() + self.stats.values().map(|v| size_of_val(&v[..])).sum::<usize>()
    }
}

#[cfg(test)]
#[path = "../tests/unit/pending.rs"]
pub mod tests;
