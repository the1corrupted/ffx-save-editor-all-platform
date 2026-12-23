//! Sphere grid editor, opened as its own window from the top bar.
//!
//! Every grid is drawn the same way, by the app itself: one background, one link style and one set
//! of node icons. The maps come from `sphere::map_text`: map node i is
//! save node i.

use crate::widgets::{self, card, offset_tip, ACCENT, MUTED, WARN};
use eframe::egui::{self, Color32, FontId, Pos2, RichText, Stroke, Ui, Vec2};
use ffx_core::{abilities, actions, aeon};
use ffx_core::auto_build::Build;
use ffx_core::edit::{self, Stat, CHARACTERS, CHARACTER_STATS};
use ffx_core::save::Save;
use ffx_core::sphere::{self, Grid, CATEGORIES, NODE_SLOTS, PARTY};
use ffx_core::stat_caps::{self, Mismatch};
use ffx_core::strength;
use ffx_core::tables;
use ffx_core::translate::{tr, tr_in, trn};
use std::collections::{BTreeMap, BTreeSet};

/// The party members, who are the only ones on the grid.
const NAMES: &[&str] = CHARACTERS.split_at(PARTY).0;

/// Catppuccin Mocha (https://catppuccin.com/palette), used for the sphere grid window.
pub mod cat {
    use eframe::egui::Color32;
    pub const GREEN: Color32 = Color32::from_rgb(0xa6, 0xe3, 0xa1);
    pub const TEAL: Color32 = Color32::from_rgb(0x94, 0xe2, 0xd5);
    pub const RED: Color32 = Color32::from_rgb(0xf3, 0x8b, 0xa8);
    pub const MAROON: Color32 = Color32::from_rgb(0xeb, 0xa0, 0xac);
    pub const PEACH: Color32 = Color32::from_rgb(0xfa, 0xb3, 0x87);
    pub const YELLOW: Color32 = Color32::from_rgb(0xf9, 0xe2, 0xaf);
    pub const SAPPHIRE: Color32 = Color32::from_rgb(0x74, 0xc7, 0xec);
    pub const MAUVE: Color32 = Color32::from_rgb(0xcb, 0xa6, 0xf7);
    pub const PINK: Color32 = Color32::from_rgb(0xf5, 0xc2, 0xe7);
    pub const FLAMINGO: Color32 = Color32::from_rgb(0xf2, 0xcd, 0xcd);
    pub const TEXT: Color32 = Color32::from_rgb(0xcd, 0xd6, 0xf4);
    pub const OVERLAY0: Color32 = Color32::from_rgb(0x6c, 0x70, 0x86);
    pub const SURFACE2: Color32 = Color32::from_rgb(0x58, 0x5b, 0x70);
    pub const BASE: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x2e);
    pub const CRUST: Color32 = Color32::from_rgb(0x11, 0x11, 0x1b);
}

const CHAR_COLORS: [Color32; 7] = [cat::SAPPHIRE, cat::TEXT, cat::MAROON, cat::MAUVE, cat::PEACH, cat::PINK, cat::FLAMINGO];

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
    pub fn color(self) -> Color32 {
        match self {
            Unlock::Off => cat::OVERLAY0,
            Unlock::On => cat::GREEN,
            Unlock::TurningOn => cat::TEAL,
            Unlock::TurningOff => cat::RED,
        }
    }

    /// Not yet in the save.
    fn pending(self) -> bool {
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

/// Shared look for every map (Catppuccin Mocha crust and surface).
const MAP_BG: Color32 = cat::CRUST;
const LINK: Color32 = cat::SURFACE2;
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 4.0;

/// Every node is drawn at this radius (map units).
const NODE_R: f32 = 10.0;

/// What a node looks like, following the colour code of the printed guides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Empty,
    Lock,
    Ability,
    /// Strength / Magic
    Red,
    /// Defense / Magic Defense
    Blue,
    /// Agility / Accuracy / Evasion / Luck
    Yellow,
    /// HP / MP
    Green,
    /// A type the editor doesn't know.
    Unknown,
}

impl Kind {
    /// Kind and glyph for a node type from the save.
    fn of_type(t: u8) -> (Kind, String) {
        if let Some(level) = sphere::lock_level(t) {
            return (Kind::Lock, level.to_string());
        }
        let (kind, glyph) = match sphere::stat_nodes(t).map(|n| n.stat) {
            Some("Strength") => (Kind::Red, tr_in("on a sphere grid node", "St")),
            Some("Magic") => (Kind::Red, tr_in("on a sphere grid node", "Ma")),
            Some("Defense") => (Kind::Blue, tr_in("on a sphere grid node", "Df")),
            Some("Magic Defense") => (Kind::Blue, tr_in("on a sphere grid node", "MD")),
            Some("Agility") => (Kind::Yellow, tr_in("on a sphere grid node", "Ag")),
            Some("Luck") => (Kind::Yellow, tr_in("on a sphere grid node", "Lk")),
            Some("Evasion") => (Kind::Yellow, tr_in("on a sphere grid node", "Ev")),
            Some("Accuracy") => (Kind::Yellow, tr_in("on a sphere grid node", "Ac")),
            Some("Base HP") => (Kind::Green, tr_in("on a sphere grid node", "H")),
            Some("Base MP") => (Kind::Green, tr_in("on a sphere grid node", "M")),
            _ if t == sphere::EMPTY_NODE => (Kind::Empty, ""),
            _ if sphere::is_ability(t) => (Kind::Ability, "◆"),
            _ => (Kind::Unknown, "?"),
        };
        (kind, glyph.to_string())
    }

    fn fill(self) -> Color32 {
        match self {
            Kind::Empty => Color32::from_rgb(44, 58, 72),
            Kind::Lock => Color32::from_rgb(22, 22, 28),
            Kind::Ability => Color32::from_rgb(196, 84, 206),
            Kind::Red => Color32::from_rgb(214, 58, 58),
            Kind::Blue => Color32::from_rgb(52, 104, 230),
            Kind::Yellow => Color32::from_rgb(234, 196, 40),
            Kind::Green => Color32::from_rgb(52, 186, 104),
            Kind::Unknown => Color32::TRANSPARENT,
        }
    }

    fn rim(self) -> Color32 {
        match self {
            Kind::Lock => Color32::from_rgb(226, 60, 60),
            Kind::Unknown => Color32::from_gray(110),
            _ => Color32::from_gray(225),
        }
    }
}

/// A grid's map, as the game lays it out.
#[derive(Default)]
struct Map {
    size: Vec2,
    /// By save node number; `None` for a slot the grid doesn't use.
    nodes: Vec<Option<Pos2>>,
    /// Straight links: the two nodes.
    links: Vec<(usize, usize)>,
    /// Curved links: (a, b, centre node). The link is an arc of the circle around the centre node.
    arcs: Vec<(usize, usize, usize)>,
}

impl Map {
    fn parse(text: &str) -> Map {
        let mut m = Map::default();
        for l in text.lines() {
            let v: Vec<&str> = l.split_whitespace().collect();
            let f = |i: usize| v.get(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0);
            let n = |i: usize| f(i) as usize;
            match v.first().copied() {
                Some("size") => m.size = Vec2::new(f(1), f(2)),
                Some("node") => m.nodes.push(Some(Pos2::new(f(1), f(2)))),
                Some("unused") => m.nodes.push(None),
                Some("link") => m.links.push((n(1), n(2))),
                Some("arc") => m.arcs.push((n(1), n(2), n(3))),
                _ => {}
            }
        }
        m
    }

    /// Where a node is, if this grid uses it.
    fn at(&self, node: usize) -> Option<Pos2> {
        self.nodes.get(node).copied().flatten()
    }
}

/// Changes made on the map, held until the file is saved. Several characters can share a node (after a Friend
/// Sphere, for example), so activation is staged per node and character.
#[derive(Clone, Default, PartialEq)]
pub struct Pending {
    /// (save node, character) -> activated
    act: BTreeMap<(usize, usize), bool>,
    /// character -> node they stand on
    pos: BTreeMap<usize, u32>,
    /// save node -> new node type (for example, a lock removed with a Key Sphere becomes an empty node)
    types: BTreeMap<usize, u8>,
    /// (link, character) for links they will have walked along
    links: BTreeSet<(usize, usize)>,
    /// character -> sphere levels to count as spent, and the change to their unspent ones
    levels: BTreeMap<usize, (u32, i32)>,
    /// character -> stats Max Stats or Auto-build changed in the save because of nodes that are still pending:
    /// (before, after) for each of `kept_stats`. Not a change by itself; `discard` uses it.
    stats: BTreeMap<usize, Vec<(u32, u32)>>,
}

/// The stats `Pending` puts back on Discard: the base stats, and the current and most HP and MP that go with them.
fn kept_stats() -> impl Iterator<Item = Stat> {
    CHARACTER_STATS.iter().copied().filter(|s| s.label.starts_with("Current") || edit::BASE_STATS.iter().any(|b| b.label == s.label)).chain(edit::BASE_STATS.iter().map(aeon::total_stat))
}

/// The character whose sphere grid nodes count for `ch`: Yuna for the aeons.
fn whose_nodes(ch: usize) -> usize {
    if ch >= edit::FIRST_AEON { 1 } else { ch }
}

/// Copy one character's `kept_stats` from `new`.
fn copy_stats(save: &mut Save, new: &Save, ch: usize) -> Result<(), String> {
    for stat in kept_stats() {
        edit::write_stat(save, &stat, ch, edit::read_stat(new, &stat, ch)?)?;
    }
    Ok(())
}

impl Pending {
    pub fn is_empty(&self) -> bool {
        self.len() == 0 && self.links.is_empty() && self.levels.is_empty()
    }

    /// Changes to count for the user. Auto-build's links and spent levels go along with its nodes.
    pub fn len(&self) -> usize {
        self.act.len() + self.pos.len() + self.types.len()
    }

    /// Roughly how much memory it takes. The maps leave some room in between.
    pub fn memory(&self) -> usize {
        fn entries<T>(n: usize) -> usize {
            n * size_of::<T>() * 3 / 2
        }
        let stats: usize = self.stats.values().map(|v| size_of_val(&v[..])).sum();
        entries::<((usize, usize), bool)>(self.act.len()) + entries::<(usize, usize)>(self.links.len()) + entries::<(usize, u8)>(self.types.len()) + stats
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

    /// A Key Sphere on a lock node: in the game the lock is removed and an empty node is left in
    /// its place. Only the node type changes; the activation bits are left as saved. Calling it
    /// again on a staged node puts the lock back.
    pub fn toggle_lock(&mut self, save: &Save, node: usize) -> bool {
        if self.unlocking(node) {
            self.types.remove(&node);
            return true;
        }
        if self.node_type(save, node).is_some_and(sphere::is_lock) {
            self.types.insert(node, sphere::EMPTY_NODE);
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
        match (saved, self.act.get(&(node, ch))) {
            (false, Some(true)) => Unlock::TurningOn,
            (true, Some(false)) => Unlock::TurningOff,
            (true, _) => Unlock::On,
            (false, _) => Unlock::Off,
        }
    }

    /// Whether a character's bit on this node can be changed here.
    ///
    /// Lock nodes are opened by a Key Sphere, which changes the node type (see `toggle_lock`),
    /// not by their activation bits. Empty nodes (type 1, or a lock staged to become one) give
    /// nothing when unlocked and the game leaves them without bits, so a bit the save holds can
    /// only be cleared (or put back before saving), never newly set.
    pub fn can_set(&self, save: &Save, node: usize, ch: usize) -> bool {
        match self.node_type(save, node) {
            Some(sphere::EMPTY_NODE) => sphere::activated(save, node, ch).unwrap_or(false),
            Some(t) => !sphere::is_lock(t),
            None => false,
        }
    }

    pub fn set_active(&mut self, save: &Save, node: usize, ch: usize, on: bool) {
        if !self.can_set(save, node, ch) {
            return;
        }
        if sphere::activated(save, node, ch).ok() == Some(on) {
            self.act.remove(&(node, ch));
        } else {
            self.act.insert((node, ch), on);
        }
    }

    /// Stage clearing every character bit on empty nodes (including locks staged to become
    /// empty), the state the game leaves them in. Returns how many bits will be cleared.
    pub fn clean_empty(&mut self, save: &Save) -> usize {
        let mut n = 0;
        for node in 0..sphere::NODE_SLOTS {
            if self.node_type(save, node) != Some(sphere::EMPTY_NODE) {
                continue;
            }
            for ch in 0..PARTY {
                if sphere::activated(save, node, ch).unwrap_or(false) {
                    self.set_active(save, node, ch, false);
                    n += 1;
                }
            }
        }
        n
    }

    pub fn toggle(&mut self, save: &Save, node: usize, ch: usize) {
        let on = self.active(save, node, ch);
        self.set_active(save, node, ch, !on);
    }

    pub fn position(&self, save: &Save, ch: usize) -> Option<u32> {
        self.pos.get(&ch).copied().or_else(|| sphere::position(save, ch).ok())
    }

    pub fn set_position(&mut self, save: &Save, ch: usize, node: u32) {
        if sphere::position(save, ch).ok() == Some(node) {
            self.pos.remove(&ch);
        } else {
            self.pos.insert(ch, node);
        }
    }

    /// Stage a change to the grid made by any `sphere` or `abilities` function, so it shows as pending
    /// in this window and waits for a save. `change` runs on a copy of the save with everything pending
    /// applied; node types, activations, positions, newly travelled links and sphere levels that then
    /// differ from the save are staged.
    /// Anything else it writes is dropped: write that to the save itself. It is in the copy this returns.
    pub fn stage(&mut self, save: &Save, change: impl FnOnce(&mut Save) -> Result<(), String>) -> Result<Save, String> {
        let mut new = self.applied(save)?;
        change(&mut new)?;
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
            for l in 0..sphere::LINK_COUNT {
                if sphere::travelled(&new, l, c)? && !sphere::travelled(save, l, c)? {
                    p.links.insert((l, c));
                }
            }
            let spent = strength::spent(&new, c).saturating_sub(strength::spent(save, c));
            let unspent = strength::unspent(&new, c) as i32 - strength::unspent(save, c) as i32;
            if (spent, unspent) != (0, 0) {
                p.levels.insert(c, (spent, unspent));
            }
        }
        p.stats = std::mem::take(&mut self.stats);
        *self = p;
        Ok(new)
    }

    /// Stage an Auto-build. The HP and MP it fills up go into the save, for Discard to take back.
    /// If it fails, nothing changes.
    pub fn build(&mut self, save: &mut Save, build: &Build) -> Result<(), String> {
        self.stage_with_stats(save, build.built(), |s| build.apply(s))
    }

    /// Fix a stat that is over its limit (`actions::fix_stat`). The nodes it unlocks are staged, and the base
    /// stat goes into the save, for Discard to take back.
    pub fn fix_stat(&mut self, save: &mut Save, ch: usize, stat: &Stat) -> Result<(), String> {
        self.stage_with_stats(save, [ch], |s| actions::fix_stat(s, ch, stat))
    }

    /// `stage` a change that also sets stats of `chars`. The stats go into the save.
    fn stage_with_stats(&mut self, save: &mut Save, chars: impl IntoIterator<Item = usize>, change: impl FnOnce(&mut Save) -> Result<(), String>) -> Result<(), String> {
        let new = self.stage(save, change)?;
        for ch in chars {
            self.keep_stats(save, &new, ch);
            copy_stats(save, &new, ch)?;
        }
        Ok(())
    }

    /// Remember one character's stats before Max Stats or Auto-build replaces them with those in `new`, if nodes it
    /// counts on are only pending. After a second time, the first "before" still holds.
    pub fn keep_stats(&mut self, save: &Save, new: &Save, ch: usize) {
        if !self.act.iter().any(|(&(_, c), &on)| c == whose_nodes(ch) && on) {
            return;
        }
        self.remember(save, new, ch);
    }

    /// Note one character's stats in `save`, about to become those in `new`, for Discard to put back.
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
    /// The main window's warnings menu and every save run this. Discard puts the old values back for those
    /// with pending changes.
    pub fn fix_hp_mp(&mut self, save: &mut Save) -> Result<Vec<Mismatch>, String> {
        let mut new = self.applied(save)?;
        let list = stat_caps::mismatched(&new);
        for ch in list.iter().map(|m| m.ch) {
            stat_caps::fill(&mut new, ch)?;
            if !self.types.is_empty() || self.act.keys().any(|&(_, c)| c == whose_nodes(ch)) {
                self.remember(save, &new, ch);
            }
            copy_stats(save, &new, ch)?;
        }
        Ok(list)
    }

    /// Lower the aeons' bonuses that are over the limit with the pending changes.
    pub fn fix_aeons(&mut self, save: &mut Save) -> Result<(), String> {
        let mut new = self.applied(save)?;
        for t in aeon::fix(&mut new)? {
            for stat in [*t.stat, aeon::total_stat(t.stat)] {
                edit::write_stat(save, &stat, t.ch, edit::read_stat(&new, &stat, t.ch)?)?;
            }
        }
        Ok(())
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

    /// `applied` for showing: the save as it is if the changes don't fit it.
    pub fn shown(&self, save: &Save) -> Save {
        self.applied(save).unwrap_or_else(|_| save.clone())
    }

    /// Drop staged types of nodes whose type was just changed in the save itself.
    fn yield_types(&mut self, old: &Save, new: &Save) {
        self.types.retain(|&n, _| sphere::node_type(old, n) == sphere::node_type(new, n));
    }

    /// Drop entries the save already matches (for example after an Actions menu edit).
    pub fn prune(&mut self, save: &Save) {
        self.act.retain(|&(n, c), v| sphere::activated(save, n, c).ok() != Some(*v));
        self.pos.retain(|&c, v| sphere::position(save, c).ok() != Some(*v));
        self.types.retain(|&n, t| sphere::node_type(save, n).ok() != Some(*t));
        self.links.retain(|&(l, c)| sphere::travelled(save, l, c) == Ok(false));
        // There is nothing to take back once the save holds every stat node and none is being turned off.
        let act = &self.act;
        self.stats.retain(|&c, _| act.keys().any(|&(n, k)| k == c && sphere::node_type(save, n).is_ok_and(sphere::is_stat)) || (0..NODE_SLOTS).any(|n| sphere::node_type(save, n).is_ok_and(sphere::is_stat) && sphere::activated(save, n, c) == Ok(false)));
    }

    /// Write everything to the save. Returns true if anything changed.
    pub fn apply(&mut self, save: &mut Save) -> Result<bool, String> {
        let any = !self.is_empty();
        if !self.types.is_empty() || !self.act.is_empty() {
            sphere::change_nodes(save, &self.types, &self.act)?;
        }
        for (&c, &n) in &self.pos {
            sphere::set_position(save, c, n)?;
        }
        for &(l, c) in &self.links {
            sphere::set_travelled(save, l, c)?;
        }
        for (&c, &(spent, unspent)) in &self.levels {
            strength::change_levels(save, c, spent, unspent);
        }
        *self = Pending::default();
        Ok(any)
    }
}

pub struct State {
    pub open: bool,
    ch: usize,
    node: usize,
    filter: String,
    combo_filter: String,
    zoom: f32,
    /// Where the map's top-left corner sits inside the view (screen points).
    pan: Vec2,
    pub pending: Pending,
    /// Which grid's map is loaded below.
    loaded: Option<Grid>,
    grid_map: Map,
    msg: String,
    /// Save node to pan the map to on the next frame (set when a character, or a name in the node list, is picked).
    center_on: Option<usize>,
    /// Wheel events the map has acted on (shown in the Zoom tooltip, to help diagnose).
    wheel_events: u32,
    pub save_all: widgets::SaveAll,
}

impl Default for State {
    fn default() -> Self {
        State {
            open: false,
            ch: 0,
            node: 0,
            filter: String::new(),
            combo_filter: String::new(),
            zoom: 0.75,
            pan: Vec2::new(8.0, 8.0),
            pending: Pending::default(),
            loaded: None,
            grid_map: Map::default(),
            msg: String::new(),
            wheel_events: 0,
            center_on: None,
            save_all: Default::default(),
        }
    }
}

impl State {
    /// Load the map for `grid` if a different one (or none) is loaded.
    fn ensure_map(&mut self, grid: Grid) {
        if self.loaded == Some(grid) {
            return;
        }
        // Changes can be pending before the window first opens (from the Characters tab), so only a
        // switch to another grid drops them.
        if self.loaded.replace(grid).is_some() {
            self.pending = Pending::default();
        }
        self.pan = Vec2::new(8.0, 8.0);
        self.msg.clear();
        self.node = self.node.min(grid.node_count() - 1);
        self.grid_map = Map::parse(sphere::map_text(grid));
    }

    /// Undo or redo changed `save`; these are the pending changes that go with it.
    pub fn restore(&mut self, save: &Save, pending: Pending) {
        // First, as loading another grid's map drops what is pending.
        self.ensure_map(Grid::of(save));
        self.pending = pending;
        self.msg.clear();
    }
}

fn node_name(t: u8) -> String {
    widgets::entry_label(tables::SPHERE_GRID_NODES, &[t])
}

/// Draw the window contents. Returns true if the save changed.
pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    let grid = Grid::of(save);
    st.ensure_map(grid);
    st.pending.prune(save);

    egui::TopBottomPanel::top("sg_top").show_inside(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr!("{grid} grid", grid = grid.name())).heading().color(ACCENT));
            ui.label(RichText::new(trn!(grid.node_count(), "{n} node", "{n} nodes", n = grid.node_count())).color(MUTED));
            ui.separator();
            ui.label(tr("Character"));
            for (i, n) in NAMES.iter().enumerate() {
                let r = ui
                    .selectable_value(&mut st.ch, i, RichText::new(tr(n)).color(CHAR_COLORS[i]))
                    .on_hover_text(tr("Select, and centre the map on the node this character stands on"));
                if r.clicked() {
                    st.center_on = st.pending.position(save, i).map(|n| n as usize);
                }
            }
            ui.separator();
            widgets::drop_menu(ui, tr("Actions"), |ui| dirty |= actions_menu(ui, st, save));
        });
        if let Ok(e) = sphere::edition(save) {
            ui.label(RichText::new(&e.summary).small().color(MUTED));
            if let Some(w) = e.warning {
                ui.label(RichText::new(w).small().color(widgets::REVIEW));
            }
        }
        if !st.msg.is_empty() {
            ui.label(RichText::new(&st.msg).small().color(WARN));
        }
    });

    egui::TopBottomPanel::bottom("sg_pending").show_inside(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let n = st.pending.len();
            let has = !st.pending.is_empty();
            st.save_all.button(ui);
            let discard_tip = tr("Forget the pending grid changes, including Auto-build, and abilities changed and Max Stats used on the Characters tab. Other edits, and those made with the Actions menu, are kept.");
            if ui.add_enabled(has, egui::Button::new(tr("Discard"))).on_hover_text(discard_tip).clicked() {
                dirty |= st.pending.discard(save);
                st.msg.clear();
                // An ability whose node was only pending may be left without it.
                dirty |= abilities::sync(save).is_ok_and(|fixed| !fixed.is_empty());
            }
            ui.separator();
            if ui.button(tr("Clean empty nodes")).on_hover_text(tr("Clear character bits on empty nodes as the game leaves them")).clicked() {
                let n = st.pending.clean_empty(save);
                st.msg = if n == 0 { tr("No empty node has a character bit set.").into() } else { trn!(n, "{n} bits on empty nodes will be cleared.", "{n} bits on empty nodes will be cleared.", n) };
            }
            st.save_all.message(ui);
            if has {
                ui.separator();
                let on = st.pending.act.values().filter(|v| **v).count();
                let off = st.pending.act.len() - on;
                ui.label(RichText::new(trn!(n, "{n} pending:", "{n} pending:", n)).color(cat::YELLOW));
                if on > 0 {
                    ui.label(RichText::new(trn!(on, "{n} will unlock", "{n} will unlock", n = on)).color(Unlock::TurningOn.color()));
                }
                if off > 0 {
                    ui.label(RichText::new(trn!(off, "{n} will lock", "{n} will lock", n = off)).color(Unlock::TurningOff.color()));
                }
                if !st.pending.types.is_empty() {
                    ui.label(RichText::new(trn!(st.pending.types.len(), "{n} will change", "{n} will change", n = st.pending.types.len())).color(cat::YELLOW));
                }
                for (&c, &n) in &st.pending.pos {
                    ui.label(RichText::new(tr!("{who} moves to node {n}", who = tr(NAMES[c]), n)).color(cat::PEACH));
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for u in [Unlock::TurningOff, Unlock::TurningOn, Unlock::On] {
                    ui.label(RichText::new(u.label()).small().color(u.color()));
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                    ring(ui.painter(), r.center(), 5.0, 2.0, u.color(), u != Unlock::On);
                }
            });
        });
        ui.add_space(4.0);
    });

    egui::SidePanel::right("sg_side").resizable(true).default_width(330.0).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            dirty |= node_editor(ui, st, save, grid);
            ui.add_space(8.0);
            positions_card(ui, st, save);
            ui.add_space(8.0);
            node_list(ui, st, save, grid);
        });
    });

    egui::CentralPanel::default().show_inside(ui, |ui| {
        map_view(ui, st, save);
    });
    dirty
}

/// Runs a change to the save from a button with this label and hover text.
type Run<'a> = dyn FnMut(&mut Ui, &str, &str, &mut dyn FnMut(&mut Save) -> Result<(), String>) + 'a;

fn by_type(ui: &mut Ui, label: &str, ch: Option<usize>, run: &mut Run) {
    ui.menu_button(label, |ui| {
        for (name, lo, hi) in CATEGORIES {
            ui.horizontal(|ui| {
                ui.label(tr(name));
                run(ui, tr("On"), "", &mut |s| sphere::set_category(s, ch, lo, hi, true));
                run(ui, tr("Off"), "", &mut |s| sphere::set_category(s, ch, lo, hi, false));
            });
        }
    });
}

fn actions_menu(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    let ch = st.ch;
    let mut run = |ui: &mut Ui, label: &str, tip: &str, f: &mut dyn FnMut(&mut Save) -> Result<(), String>| {
        let r = ui.button(label);
        let r = if tip.is_empty() { r } else { r.on_hover_text(tip) };
        if r.clicked() {
            let old = save.clone();
            dirty |= f(save).is_ok();
            st.pending.yield_types(&old, save);
            ui.close_menu();
        }
    };
    ui.label(RichText::new(tr!("{who} only", who = tr(NAMES[ch]))).small().color(MUTED));
    run(ui, tr("Activate All Nodes"), tr("Every stat and ability node"), &mut |s| sphere::activate_all(s, Some(ch)));
    run(ui, tr("Deactivate All Nodes"), "", &mut |s| sphere::deactivate_all(s, Some(ch)));
    by_type(ui, tr("Activate / Deactivate by type"), Some(ch), &mut run);
    run(ui, tr("Activate All Links"), "", &mut |s| sphere::set_all_links(s, Some(ch), true));
    run(ui, tr("Deactivate All Links"), "", &mut |s| sphere::set_all_links(s, Some(ch), false));
    ui.separator();
    ui.label(RichText::new(tr("All characters")).small().color(MUTED));
    run(ui, tr("Activate All Nodes (everyone)"), "", &mut |s| sphere::activate_all(s, None));
    run(ui, tr("Deactivate All Nodes (everyone)"), "", &mut |s| sphere::deactivate_all(s, None));
    run(ui, tr("Activate All Links (everyone)"), "", &mut |s| sphere::set_all_links(s, None, true));
    by_type(ui, tr("Activate / Deactivate by type (everyone)"), None, &mut run);
    run(ui, tr("Deactivate All Links (everyone)"), "", &mut |s| sphere::set_all_links(s, None, false));
    ui.separator();
    ui.label(RichText::new(tr("Grid contents")).small().color(MUTED));
    run(ui, tr("Max Sphere Grid"), tr("Fills every node that isn't an ability with +4 stats"), &mut |s| sphere::max_sphere_grid(s));
    run(ui, tr("Maximize All Stat Nodes"), "", &mut |s| sphere::maximize_stat_nodes(s));
    run(ui, tr("Minimize All Stat Nodes"), "", &mut |s| sphere::minimize_stat_nodes(s));
    run(ui, tr("Delete All Nodes"), "", &mut |s| sphere::delete_all_nodes(s));
    run(ui, tr("Delete All Non-Ability Nodes"), "", &mut |s| sphere::delete_non_ability_nodes(s));
    run(ui, tr("Delete All Stat Nodes"), "", &mut |s| sphere::delete_stat_nodes(s));
    run(ui, tr("Delete All Ability Nodes"), "", &mut |s| sphere::delete_ability_nodes(s));
    run(ui, tr("Delete All Lock Nodes"), "", &mut |s| sphere::delete_lock_nodes(s));
    ui.separator();
    ui.label(RichText::new(tr("Scramble (shuffle types among their own nodes)")).small().color(MUTED));
    for (label, (_, lo, hi)) in [(tr("Scramble Stat Nodes"), CATEGORIES[0]), (tr("Scramble Ability Nodes"), CATEGORIES[1])] {
        let tip = if hi == CATEGORIES[1].2 { tr("Unlocks, links and positions stay, so characters know whatever lands on their unlocked nodes.") } else { tr("Unlocks, links and positions stay.") };
        run(ui, label, tip, &mut |s| {
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
            let mut rng = sphere::SplitMix(seed);
            sphere::scramble(s, lo, hi, &mut |n| rng.below(n))
        });
    }
    dirty
}

/// Why a node's activation can't be toggled here.
fn no_toggle_why(t: u8) -> &'static str {
    if sphere::is_lock(t) {
        tr("Locks are removed with a Key Sphere, which turns them into empty nodes, not by unlocking them.")
    } else {
        tr("Empty nodes can't be unlocked. A bit the save already holds can be cleared.")
    }
}

fn node_editor(ui: &mut Ui, st: &mut State, save: &mut Save, grid: Grid) -> bool {
    let mut dirty = false;
    let i = st.node;
    card(ui, &tr!("Node {i}", i), |ui| {
        ui.set_min_width(ui.available_width());
        let Some(t) = st.pending.node_type(save, i) else { return };
        let off = sphere::node_offset(i);
        ui.horizontal(|ui| {
            ui.label(tr("Type"));
            if let Some(e) = widgets::table_combo(ui, ("sg_type", i), tables::SPHERE_GRID_NODES, &[t], 200.0, &mut st.combo_filter, offset_tip(off, 1)) {
                dirty |= sphere::set_node_type(save, i, e.id()).is_ok();
                st.pending.types.remove(&i);
            }
        });
        if sphere::is_lock(t) || st.pending.unlocking(i) {
            ui.horizontal(|ui| {
                let staged = st.pending.unlocking(i);
                let label = if staged { tr("Keep the lock") } else { tr("Remove lock (Key Sphere)") };
                if ui.button(label).on_hover_text(tr("Like using a Key Sphere in the game: the lock becomes an empty node.")).clicked() {
                    st.pending.toggle_lock(save, i);
                }
                if staged {
                    ui.label(RichText::new(tr("Becomes an empty node")).small().color(Unlock::TurningOn.color()));
                }
            });
        }
        ui.label(RichText::new(tr("Unlocked by (green = saved, teal = will unlock, red = will lock)")).small().color(MUTED));
        ui.horizontal_wrapped(|ui| {
            for (c, who) in NAMES.iter().enumerate() {
                let who = tr(who);
                let on = st.pending.active(save, i, c);
                let u = st.pending.state(save, i, c);
                let mut v = on;
                let text = RichText::new(who).color(u.color());
                let text = if u == Unlock::TurningOff { text.strikethrough() } else { text };
                let tip = tr!("{who}: {state}. {offset}", who, state = u.label(), offset = widgets::bit_tip(off + 1, c));
                let can = st.pending.can_set(save, i, c);
                let tip = if can { tip } else { format!("{tip}\n{}", no_toggle_why(t)) };
                if ui.add_enabled(can, egui::Checkbox::new(&mut v, text)).on_hover_text(tip).on_disabled_hover_text(no_toggle_why(t)).changed() {
                    st.pending.set_active(save, i, c, v);
                }
            }
        });
        if i >= grid.node_count() {
            ui.label(RichText::new(tr!("Beyond the {grid} grid's {n} nodes.", grid = grid.name(), n = grid.node_count())).small().color(WARN));
        }
        if st.grid_map.at(i).is_none() {
            ui.separator();
            ui.label(RichText::new(tr("Not a node on this grid (unused slot)")).color(MUTED));
        }
    });
    dirty
}

fn positions_card(ui: &mut Ui, st: &mut State, save: &Save) {
    card(ui, tr("Standing on node"), |ui| {
        egui::Grid::new("sg_pos").num_columns(2).show(ui, |ui| {
            for c in 0..PARTY {
                if let Some(v) = st.pending.position(save, c) {
                    let staged = st.pending.pos.contains_key(&c);
                    let who = tr(NAMES[c]);
                    ui.label(RichText::new(if staged { format!("{who}*") } else { who.to_string() }).color(CHAR_COLORS[c]));
                    if let Some(n) = widgets::number(ui, v, (NODE_SLOTS - 1) as u32, sphere::POSITIONS + 2 * c, 2) {
                        st.pending.set_position(save, c, n);
                    }
                    ui.end_row();
                }
            }
        });
    });
}

fn node_list(ui: &mut Ui, st: &mut State, save: &Save, grid: Grid) {
    card(ui, tr("Nodes"), |ui| {
        ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter by number or type…")).desired_width(f32::INFINITY));
        let q = st.filter.to_lowercase();
        egui::ScrollArea::vertical().id_salt("sg_list").max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
            // Fill the card so the scrollbar sits on its right edge.
            ui.set_min_width(ui.available_width());
            for i in 0..grid.node_count() {
                let Ok(t) = sphere::node_type(save, i) else { continue };
                let name = node_name(t);
                if !q.is_empty() && !name.to_lowercase().contains(&q) && !i.to_string().starts_with(&q) {
                    continue;
                }
                let on = st.pending.active(save, i, st.ch);
                let placed = st.grid_map.at(i).is_some();
                let u = st.pending.state(save, i, st.ch);
                let unlocking = st.pending.unlocking(i);
                let new_type = st.pending.new_type(i);
                let mut rt = RichText::new(match new_type {
                    Some(new) => format!("{i:>3}  {name} ➡ {}", node_name(new)),
                    None => format!("{i:>3}  {name}"),
                });
                if unlocking {
                    rt = rt.color(Unlock::TurningOn.color());
                } else if new_type.is_some() && !u.pending() {
                    rt = rt.color(cat::YELLOW);
                } else if u != Unlock::Off {
                    rt = rt.color(u.color());
                } else if !placed {
                    rt = rt.italics();
                }
                if u == Unlock::TurningOff {
                    rt = rt.strikethrough();
                }
                ui.horizontal(|ui| {
                    // Light switch for the selected character: works on every node, with no check of
                    // position or reachability.
                    let mut v = on;
                    let tip = tr!("Unlock / lock for {who}", who = tr(NAMES[st.ch]));
                    if unlocking || st.pending.node_type(save, i).is_some_and(sphere::is_lock) {
                        // For a lock the box is the Key Sphere: ticked = the lock will be removed.
                        let mut key = st.pending.unlocking(i);
                        if ui.checkbox(&mut key, "").on_hover_text(tr("Remove this lock, like a Key Sphere. It becomes an empty node.")).changed() {
                            st.pending.toggle_lock(save, i);
                        }
                    } else if ui.add_enabled(st.pending.can_set(save, i, st.ch), egui::Checkbox::new(&mut v, "")).on_hover_text(tip).on_disabled_hover_text(no_toggle_why(t)).changed() {
                        st.pending.set_active(save, i, st.ch, v);
                    }
                    // The name never changes the save: it selects the node and shows it on the map.
                    let r = ui.selectable_label(st.node == i, rt);
                    let r = if placed { r.on_hover_text(tr("Show this node on the map")) } else { r };
                    if r.clicked() {
                        st.node = i;
                        st.center_on = Some(i);
                    }
                });
            }
        });
    });
}

fn map_view(ui: &mut Ui, st: &mut State, save: &Save) {
    let before = st.zoom;
    ui.horizontal(|ui| {
        let zoom_tip = tr("Mouse wheel over the map zooms toward the cursor; + and - keys and these buttons zoom too.");
        ui.label(tr("Zoom")).on_hover_text(format!("{zoom_tip}\n{}", tr!("Wheel events seen by the map: {n}", n = st.wheel_events)));
        if ui.small_button("-").on_hover_text(tr("Zoom out (- key)")).clicked() {
            st.zoom = (st.zoom / 1.25).clamp(MIN_ZOOM, MAX_ZOOM);
        }
        ui.add(egui::Slider::new(&mut st.zoom, MIN_ZOOM..=MAX_ZOOM).step_by(0.05));
        if ui.small_button("+").on_hover_text(tr("Zoom in (+ key)")).clicked() {
            st.zoom = (st.zoom * 1.25).clamp(MIN_ZOOM, MAX_ZOOM);
        }
        if !ui.ctx().wants_keyboard_input() {
            let (zin, zout) = ui.input(|i| (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals), i.key_pressed(egui::Key::Minus)));
            if zin {
                st.zoom = (st.zoom * 1.25).clamp(MIN_ZOOM, MAX_ZOOM);
            }
            if zout {
                st.zoom = (st.zoom / 1.25).clamp(MIN_ZOOM, MAX_ZOOM);
            }
        }
        if ui.button(tr("Fit")).on_hover_text(tr("Fit the whole grid in the view")).clicked() {
            st.zoom = 0.0; // fitted below, once the view size is known
        }
        let hint = tr("Click a node to unlock / lock it for the selected character. Wheel: zoom. Right- or middle-drag: pan.");
        ui.label(RichText::new(hint).small().color(MUTED));
    });

    // The view: a fixed area the map is panned and zoomed inside.
    let (view, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
    let size = st.grid_map.size;
    if st.zoom == 0.0 {
        st.zoom = (view.width() / size.x).min(view.height() / size.y).clamp(MIN_ZOOM, MAX_ZOOM);
        st.pan = (view.size() - size * st.zoom) / 2.0;
    } else if st.zoom != before {
        // Slider: zoom about the middle of the view.
        let mid = view.size() / 2.0;
        st.pan = mid - (mid - st.pan) * (st.zoom / before);
    }
    // Pan with the right or middle button held down.
    if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
        st.pan += resp.drag_delta();
    }
    // Wheel: zoom toward the cursor. Read the raw wheel events instead of egui's smoothed scroll
    // delta: they arrive whatever the platform sends (lines from a wheel on X11/Wayland/Windows,
    // points from a touchpad), with no smoothing that needs extra repaints, and Shift or Ctrl
    // don't divert them. The pointer is tested against the view directly, so a tooltip or the
    // hover label can't swallow the wheel.
    let pointer = ui.input(|i| i.pointer.latest_pos()).filter(|p| view.contains(*p));
    if let Some(h) = pointer {
        let (steps, pinch) = ui.input(|i| {
            let mut steps = 0.0f32;
            let mut pinch = 1.0f32;
            for e in &i.events {
                match e {
                    egui::Event::MouseWheel { unit, delta, .. } => {
                        // Vertical wheel, or horizontal when Shift turned it sideways.
                        let d = if delta.y != 0.0 { delta.y } else { delta.x };
                        steps += match unit {
                            egui::MouseWheelUnit::Point => d / 50.0,
                            egui::MouseWheelUnit::Line => d,
                            egui::MouseWheelUnit::Page => d * 3.0,
                        };
                    }
                    egui::Event::Zoom(f) => pinch *= *f,
                    _ => {}
                }
            }
            (steps, pinch)
        });
        if steps != 0.0 || pinch != 1.0 {
            st.wheel_events += 1;
            let old = st.zoom;
            let new = (old * 1.15f32.powf(steps) * pinch).clamp(MIN_ZOOM, MAX_ZOOM);
            let at = h - view.min;
            st.pan = at - (at - st.pan) * (new / old);
            st.zoom = new;
            // Keep the map view from also scrolling anything else, and draw the result now.
            ui.input_mut(|i| {
                i.smooth_scroll_delta = Vec2::ZERO;
                i.raw_scroll_delta = Vec2::ZERO;
            });
            ui.ctx().request_repaint();
        }
    }
    // Centre on a node picked from the list, or on a character's node after they were picked at the
    // top (zoomed in enough to see it).
    if let Some(n) = st.center_on.take() {
        if let Some(pos) = st.grid_map.at(n) {
            st.zoom = st.zoom.max(1.0);
            st.pan = view.size() / 2.0 - pos.to_vec2() * st.zoom;
        }
    }
    // Keep at least a corner of the map on screen.
    let z = st.zoom;
    let keep = 120.0;
    st.pan.x = st.pan.x.clamp(keep - size.x * z, view.width() - keep);
    st.pan.y = st.pan.y.clamp(keep - size.y * z, view.height() - keep);

    {
        let rect = egui::Rect::from_min_size(view.min + st.pan, size * z);
        let p = ui.painter_at(view);
        p.rect_filled(view, 0.0, cat::BASE);
        p.rect_filled(rect, 6.0, MAP_BG);
        let to_screen = |q: Pos2| rect.min + q.to_vec2() * z;
        let m = &st.grid_map;
        let link_stroke = Stroke::new((2.2 * z).max(1.0), LINK);
        for &(a, b) in &m.links {
            let (Some(pa), Some(pb)) = (m.at(a), m.at(b)) else { continue };
            p.line_segment([to_screen(pa), to_screen(pb)], link_stroke);
        }
        // Arcs: part of the circle around the centre node, the short way round.
        for &(a, b, c) in &m.arcs {
            let (Some(pa), Some(pb), Some(pc)) = (m.at(a), m.at(b), m.at(c)) else { continue };
            let (va, vb) = (pa - pc, pb - pc);
            let radius = (va.length() + vb.length()) / 2.0;
            let a0 = va.y.atan2(va.x);
            let mut sweep = vb.y.atan2(vb.x) - a0;
            while sweep > std::f32::consts::PI {
                sweep -= std::f32::consts::TAU;
            }
            while sweep < -std::f32::consts::PI {
                sweep += std::f32::consts::TAU;
            }
            let steps = ((sweep.abs() * radius * z / 6.0).ceil() as usize).clamp(2, 64);
            let pts: Vec<Pos2> = (0..=steps)
                .map(|k| {
                    let t = a0 + sweep * k as f32 / steps as f32;
                    to_screen(pc + Vec2::new(t.cos(), t.sin()) * radius)
                })
                .collect();
            p.add(egui::Shape::line(pts, link_stroke));
        }

        // Nodes, all at one size and in one style.
        let hover = resp.hover_pos();
        let mut hovered: Option<usize> = None;
        let r = NODE_R * z;
        let show_glyph = r >= 6.0;
        for (n, pos) in m.nodes.iter().enumerate() {
            let Some(pos) = *pos else { continue };
            let c = to_screen(pos);
            if !view.expand(r * 3.0).contains(c) {
                continue;
            }
            if hover.is_some_and(|h| h.distance(c) <= r + 2.0) {
                hovered = Some(n);
            }
            let t = st.pending.node_type(save, n).unwrap_or(sphere::EMPTY_NODE);
            let (kind, glyph) = Kind::of_type(t);
            p.circle(c, r, kind.fill(), Stroke::new((1.4 * z).max(1.0), kind.rim()));
            if show_glyph && glyph == "◆" {
                // Abilities: a white diamond (drawn, since the UI font has no such glyph).
                let d = r * 0.5;
                let pts = vec![c + Vec2::new(0.0, -d), c + Vec2::new(d, 0.0), c + Vec2::new(0.0, d), c + Vec2::new(-d, 0.0)];
                p.add(egui::Shape::convex_polygon(pts, Color32::TRANSPARENT, Stroke::new((1.5 * z).max(1.0), Color32::WHITE)));
            } else if show_glyph && !glyph.is_empty() {
                let col = if kind == Kind::Yellow { Color32::from_rgb(40, 30, 0) } else { Color32::WHITE };
                let size = if glyph.chars().count() > 1 { r * 0.95 } else { r * 1.25 };
                p.text(c, egui::Align2::CENTER_CENTER, &glyph, FontId::proportional(size), col);
            }
            // Saved state: solid ring. Pending change: dashed ring plus a +/- badge.
            let u = if st.pending.unlocking(n) { Unlock::TurningOn } else { st.pending.state(save, n, st.ch) };
            let w = (2.4 * z).max(1.5);
            if st.pending.new_type(n).is_some() && !u.pending() {
                ring(&p, c, r + 6.0 * z, w, cat::YELLOW, true);
            }
            match u {
                Unlock::Off => {}
                Unlock::On => {
                    p.circle_stroke(c, r + 4.5 * z, Stroke::new((3.0 * z).max(1.5), u.color().linear_multiply(0.3)));
                    ring(&p, c, r + 2.4 * z, w, u.color(), false);
                }
                Unlock::TurningOn | Unlock::TurningOff => {
                    ring(&p, c, r + 2.8 * z, w, u.color(), true);
                    let b = c + Vec2::new(r * 0.85, -r * 0.85);
                    let br = (4.5 * z).max(3.5);
                    p.circle(b, br, cat::BASE, Stroke::new(1.2_f32, u.color()));
                    let sign = if u == Unlock::TurningOn { "+" } else { "-" };
                    p.text(b, egui::Align2::CENTER_CENTER, sign, FontId::monospace(br * 1.7), u.color());
                }
            }
            // Other characters who have this node: small dots around the rim.
            if z >= 0.6 {
                for o in (0..PARTY).filter(|&o| o != st.ch && st.pending.active(save, n, o)) {
                    let a = std::f32::consts::TAU * o as f32 / PARTY as f32 - std::f32::consts::FRAC_PI_2;
                    p.circle_filled(c + Vec2::angled(a) * (r + 1.5 * z), (1.8 * z).max(1.2), CHAR_COLORS[o]);
                }
            }
            // Ability names, like the guide maps, but from the save.
            if kind == Kind::Ability && z >= 0.9 {
                p.text(c + Vec2::new(r + 3.0, 0.0), egui::Align2::LEFT_CENTER, node_name(t), FontId::proportional(10.0 * z), Color32::from_rgb(235, 200, 245));
            }
            if st.node == n {
                p.circle_stroke(c, r + 5.0 * z, Stroke::new(2.0_f32, ACCENT));
            }
        }
        // Character markers: a pin with the character's initial above the node they stand on
        // (pins side by side when several share a node), and for the selected character a thick
        // ring in their colour plus a name tag, so it's obvious where they are.
        let mut pins: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for ch in 0..PARTY {
            if let Some(n) = st.pending.position(save, ch) {
                pins.entry(n as usize).or_default().push(ch);
            }
        }
        for (&n, chars) in &pins {
            let Some(pos) = m.at(n) else { continue };
            let c = to_screen(pos);
            let pr = (6.0 * z).max(6.0);
            for (k, &ch) in chars.iter().enumerate() {
                let dx = (k as f32 - (chars.len() as f32 - 1.0) / 2.0) * (pr * 2.0 + 2.0);
                let pc = c + Vec2::new(dx, -(NODE_R * z + pr + 4.0));
                p.line_segment([pc + Vec2::new(0.0, pr), c - Vec2::new(0.0, NODE_R * z)], Stroke::new(1.5_f32, CHAR_COLORS[ch]));
                p.circle(pc, pr, CHAR_COLORS[ch], Stroke::new(1.5_f32, cat::CRUST));
                let initial: String = tr(NAMES[ch]).chars().take(1).collect();
                p.text(pc, egui::Align2::CENTER_CENTER, initial, FontId::proportional(pr * 1.3), cat::CRUST);
                if ch == st.ch {
                    p.circle_stroke(c, NODE_R * z + 6.0, Stroke::new(3.5_f32, CHAR_COLORS[ch]));
                    let tag = p.layout_no_wrap(tr!("{who} is here", who = tr(NAMES[ch])), FontId::proportional(widgets::NORMAL), cat::CRUST);
                    let at = c + Vec2::new(NODE_R * z + 10.0, -tag.size().y / 2.0);
                    p.rect_filled(egui::Rect::from_min_size(at - Vec2::new(4.0, 2.0), tag.size() + Vec2::new(8.0, 4.0)), 4.0, CHAR_COLORS[ch]);
                    p.galley(at, tag, cat::CRUST);
                }
            }
        }
        // Hover: show the node's ID right away, next to the cursor.
        if let (Some(n), Some(h)) = (hovered, hover) {
            let title = tr!("Node {n}", n);
            let name = node_name(sphere::node_type(save, n).unwrap_or(sphere::EMPTY_NODE));
            let name = st.pending.new_type(n).map_or(name.clone(), |new| format!("{name} ➡ {}", node_name(new)));
            let sub = tr!("{name}  ·  map node {n}", name, n);
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("sg_hover")));
            let g1 = painter.layout_no_wrap(title, FontId::proportional(widgets::NORMAL), cat::TEXT);
            let g2 = painter.layout_no_wrap(sub, FontId::proportional(widgets::SMALL), cat::OVERLAY0.gamma_multiply(1.6));
            let w = g1.size().x.max(g2.size().x) + 16.0;
            let title_h = g1.size().y;
            let hgt = title_h + g2.size().y + 12.0;
            let mut at = h + Vec2::new(16.0, 14.0);
            if at.x + w > view.max.x {
                at.x = h.x - 16.0 - w;
            }
            if at.y + hgt > view.max.y {
                at.y = h.y - 14.0 - hgt;
            }
            let bx = egui::Rect::from_min_size(at, Vec2::new(w, hgt));
            painter.rect(bx, 6.0, cat::CRUST, Stroke::new(1.0_f32, cat::SURFACE2), egui::StrokeKind::Inside);
            painter.galley(at + Vec2::new(8.0, 6.0), g1, cat::TEXT);
            painter.galley(at + Vec2::new(8.0, 6.0 + title_h), g2, cat::TEXT);
        }
        if let Some(n) = hovered.filter(|_| resp.clicked()) {
            st.node = n;
            if st.pending.toggle_lock(save, n) {
                st.msg = if st.pending.unlocking(n) { tr("Lock removed (like a Key Sphere): it becomes an empty node.") } else { tr("Lock put back.") }.into();
            } else if st.pending.can_set(save, n, st.ch) {
                st.pending.toggle(save, n, st.ch);
            } else {
                st.msg = no_toggle_why(st.pending.node_type(save, n).unwrap_or(sphere::EMPTY_NODE)).into();
            }
        }
    }
}

/// A ring, solid or dashed (dashed marks a pending change).
fn ring(p: &egui::Painter, c: Pos2, r: f32, w: f32, col: Color32, dashed: bool) {
    if !dashed {
        p.circle_stroke(c, r, Stroke::new(w, col));
        return;
    }
    let n = 40;
    let pts: Vec<Pos2> = (0..=n).map(|i| c + Vec2::angled(std::f32::consts::TAU * i as f32 / n as f32) * r).collect();
    let dash = (std::f32::consts::TAU * r / 12.0).max(2.0);
    p.extend(egui::Shape::dashed_line(&pts, Stroke::new(w, col), dash * 0.6, dash * 0.4));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    #[test]
    fn maps_are_the_games_own_layouts() {
        // (grid, layout rows, links incl. arcs, used nodes)
        for (g, rows, links, used) in [(Grid::Original, 828, 848, 828), (Grid::Standard, 860, 881, 860), (Grid::Expert, 828, 834, 805)] {
            let m = Map::parse(sphere::map_text(g));
            assert_eq!(m.nodes.len(), rows, "{g:?}");
            assert_eq!(m.links.len() + m.arcs.len(), links, "{g:?}");
            assert!(m.links.iter().all(|&(a, b)| m.at(a).is_some() && m.at(b).is_some()));
            assert!(m.arcs.iter().all(|&(a, b, c)| m.at(a).is_some() && m.at(b).is_some() && m.at(c).is_some()));
            let pts: Vec<Pos2> = m.nodes.iter().copied().flatten().collect();
            assert_eq!(pts.len(), used, "{g:?}");
            assert!(pts.iter().all(|p| p.x > 0.0 && p.y > 0.0 && p.x < m.size.x && p.y < m.size.y));
            // Icons never touch: at least 4 map units (4 px at zoom 1) between any two.
            for (a, pa) in pts.iter().enumerate() {
                for pb in &pts[a + 1..] {
                    assert!(pa.distance(*pb) >= 2.0 * NODE_R + 4.0, "{g:?}: nodes too close");
                }
            }
        }
        // The Standard grid has as many links as the save has link bytes.
        assert_eq!(881, sphere::LINK_COUNT);
    }

    /// Clicking a filtered node's name centres the map on it and changes nothing; the tick box
    /// next to it stages the unlock and leaves the view alone.
    #[test]
    fn list_name_shows_the_node_and_tick_box_toggles_it() {
        let mut save = fixtures::save(fixtures::LATER);
        let before = save.buf.clone();
        let mut st = State::default();
        st.ensure_map(Grid::read(&save).unwrap());
        let n = (300..).find(|&i| st.grid_map.at(i).is_some() && st.pending.can_set(&save, i, 0) && !st.pending.active(&save, i, 0)).unwrap();
        st.filter = n.to_string();
        let row = format!("{n:>3}  {}", node_name(sphere::node_type(&save, n).unwrap()));

        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 1400.0));
        let frame = |save: &mut Save, st: &mut State, events: Vec<egui::Event>| {
            let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| assert!(!show(ui, st, save)));
            })
        };
        let click = |pos: Pos2| {
            let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            [vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)], vec![]]
        };
        frame(&mut save, &mut st, vec![]);
        let out = frame(&mut save, &mut st, vec![]);
        let name = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == row => Some(t.visual_bounding_rect()),
                _ => None,
            })
            .expect("the filtered row is drawn");

        let start = (st.pan, st.zoom);
        for e in click(Pos2::new(name.left() - 18.0, name.center().y)) {
            frame(&mut save, &mut st, e);
        }
        assert!(st.pending.active(&save, n, 0), "the tick box stages the unlock");
        assert_eq!((st.pan, st.zoom), start, "the tick box leaves the view alone");

        let staged = st.pending.len();
        for e in click(name.center()) {
            frame(&mut save, &mut st, e);
        }
        assert_eq!(st.node, n);
        assert_eq!(st.pending.len(), staged, "the name toggles nothing");
        assert!(st.pending.active(&save, n, 0));
        assert_eq!(st.zoom, 1.0);
        // `mid` is where the node sits in the view: its middle, so twice that is the view's size.
        let mid = st.pan + st.grid_map.at(n).unwrap().to_vec2() * st.zoom;
        let view = mid * 2.0;
        assert!(view.x > 600.0 && view.x < screen.width() && view.y > 600.0 && view.y < screen.height(), "node is not in the middle: {mid:?}");
        assert!(save.buf == before);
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
        p.set_position(&save, yuna, 6);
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
        // Every node's type and activation byte now matches the game's save.
        let nodes = sphere::NODES..sphere::NODES + 2 * sphere::NODE_SLOTS;
        assert_eq!(save.buf[nodes.clone()], game.buf[nodes]);
    }

    #[test]
    fn empty_node_bits_can_only_be_cleared() {
        // In the before save, node 1 is a Lv. 1 Lock with Tidus's bit set by hand.
        let mut save = fixtures::save(fixtures::KEYSPHERE_BEFORE);
        let mut p = Pending::default();
        assert!(!p.can_set(&save, 1, 0), "a lock's bits aren't the lock");
        p.toggle_lock(&save, 1);
        // Staged to become empty: Tidus's bit can be cleared, Yuna's can't be set.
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
        let (hp, mp) = (&edit::BASE_STATS[0], &edit::BASE_STATS[1]);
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
        let bonus = |s: &Stat| stat_caps::sphere_bonus(&new, 0, s.label);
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
        let hp = &edit::BASE_STATS[0];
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

        // One point more is too much, and Fix takes just that off.
        let full = edit::read_stat(&save, hp, VALEFOR).unwrap();
        edit::write_stat(&mut save, hp, VALEFOR, full + 1).unwrap();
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
}
