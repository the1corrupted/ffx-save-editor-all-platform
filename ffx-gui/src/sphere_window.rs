//! Sphere grid editor, opened as its own window from the top bar.
//!
//! Every grid is drawn the same way, by the app itself: one background, one link style and one set
//! of node icons. The maps come from `sphere::map_text`: map node i is
//! save node i.

use crate::widgets::{self, card, offset_tip, ACCENT, MUTED, WARN};
use eframe::egui::{self, Color32, FontId, PointerButton, Pos2, RichText, Stroke, Ui, Vec2};
use ffx_core::{abilities, actions, aeon};
use ffx_core::auto_build::Build;
use ffx_core::edit::{self, Stat, CHARACTERS, CHARACTER_STATS};
use ffx_core::save::Save;
use ffx_core::trails::{self, Way};
use ffx_core::sphere::{self, Grid, Walked, CATEGORIES, NODE_SLOTS, PARTY};
use ffx_core::stat_caps::{self, Mismatch};
use ffx_core::strength;
use ffx_core::tables;
use ffx_core::translate::{self, msg, tr, tr_in, trn};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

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

/// Shared look for every map (Catppuccin Mocha crust and surface).
const MAP_BG: Color32 = cat::CRUST;
const LINK: Color32 = cat::SURFACE2;
/// How far the mouse can move with the button down and still click, in points: the same on every display and at
/// every zoom. Beyond it the map pans.
const CLICK_ROOM: f32 = 12.0;
/// A click this near to a node's middle is always enough, however small the node is.
const NODE_REACH: f32 = 8.0;
const MIN_ZOOM: f32 = 0.25;
/// What the zoom buttons and the + and - keys multiply or divide the zoom by.
const ZOOM_STEP: f32 = 1.25;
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
            Some(edit::STRENGTH) => (Kind::Red, tr_in("on a sphere grid node", "St")),
            Some(edit::MAGIC) => (Kind::Red, tr_in("on a sphere grid node", "Ma")),
            Some(edit::DEFENSE) => (Kind::Blue, tr_in("on a sphere grid node", "Df")),
            Some(edit::MAGIC_DEFENSE) => (Kind::Blue, tr_in("on a sphere grid node", "MD")),
            Some(edit::AGILITY) => (Kind::Yellow, tr_in("on a sphere grid node", "Ag")),
            Some(edit::LUCK) => (Kind::Yellow, tr_in("on a sphere grid node", "Lk")),
            Some(edit::EVASION) => (Kind::Yellow, tr_in("on a sphere grid node", "Ev")),
            Some(edit::ACCURACY) => (Kind::Yellow, tr_in("on a sphere grid node", "Ac")),
            Some(edit::BASE_HP) => (Kind::Green, tr_in("on a sphere grid node", "H")),
            Some(edit::BASE_MP) => (Kind::Green, tr_in("on a sphere grid node", "M")),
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
    /// By their number in the save.
    links: Vec<Link>,
}

/// A link between two nodes. A curved one is an arc of the circle around a third node, the centre.
struct Link {
    ends: (usize, usize),
    centre: Option<usize>,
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
                Some("link") => m.links.push(Link { ends: (n(1), n(2)), centre: None }),
                Some("arc") => m.links.push(Link { ends: (n(1), n(2)), centre: Some(n(3)) }),
                _ => {}
            }
        }
        m
    }

    /// Where a node is, if this grid uses it.
    fn at(&self, node: usize) -> Option<Pos2> {
        self.nodes.get(node).copied().flatten()
    }

    /// The line of a link, `aside` map units to the side of it, for a map drawn at this zoom.
    fn line(&self, link: &Link, aside: f32, zoom: f32) -> Option<Vec<Pos2>> {
        let (a, b) = (self.at(link.ends.0)?, self.at(link.ends.1)?);
        let Some(centre) = link.centre else {
            let shift = (b - a).normalized().rot90() * aside;
            return Some(vec![a + shift, b + shift]);
        };
        let c = self.at(centre)?;
        let (va, vb) = (a - c, b - c);
        let radius = (va.length() + vb.length()) / 2.0 + aside;
        // The short way round.
        let turn = (vb.angle() - va.angle() + PI).rem_euclid(TAU) - PI;
        let steps = ((turn.abs() * radius * zoom / 6.0).ceil() as usize).clamp(2, 64);
        Some((0..=steps).map(|k| c + Vec2::angled(va.angle() + turn * k as f32 / steps as f32) * radius).collect())
    }

    /// The node nearest to a place on the map, no farther away than `reach`.
    fn nearest(&self, at: Pos2, reach: f32) -> Option<usize> {
        let near = self.nodes.iter().enumerate().filter_map(|(n, p)| Some((n, p.as_ref()?.distance(at)))).filter(|n| n.1 <= reach);
        near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|n| n.0)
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
    /// The nodes were reset, so what becomes empty in `types` stays unlocked for whoever has it.
    reset: bool,
    /// What Auto-build walked, and the route Max Stats drew. The nodes and locks are also in `act` and `types`.
    walked: Walked,
    /// The walks someone took on the map: (character, from, to), in order. Their trails aren't kept, as they depend on
    /// the locks (`trails::walk`).
    walks: Vec<(usize, usize, usize)>,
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
    fn redrawn(&self) -> impl Iterator<Item = usize> + '_ {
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
    fn yield_to(&mut self, old: &Save, new: &Save) {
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

/// A mouse button held down on the map: a click so far, until the mouse has moved `CLICK_ROOM` away.
struct Press {
    button: PointerButton,
    /// What a click would act on. Empty once it is a drag, and moving back doesn't pick the node up again.
    node: Option<usize>,
    from: Pos2,
    /// Up to where the map was panned. `None` as long as it is a click.
    panned: Option<Pos2>,
}

struct Menu {
    node: usize,
    at: Pos2,
    /// Where it was drawn. A click anywhere else closes it.
    rect: Option<egui::Rect>,
}

pub struct State {
    pub open: bool,
    ch: usize,
    node: usize,
    filter: String,
    combo_filter: String,
    zoom: f32,
    /// The part of the window that shows the map.
    view: egui::Rect,
    /// Where the map's top-left corner sits inside the view (screen points).
    pan: Vec2,
    pub pending: Pending,
    /// Which grid's map is loaded below.
    loaded: Option<Grid>,
    grid_map: Map,
    msg: String,
    /// The mouse button held down on the map.
    press: Option<Press>,
    /// The right-click menu of a node.
    menu: Option<Menu>,
    /// The way that a button in the menu under the mouse would draw, and whether it opens the locks.
    preview: Option<(Way, bool)>,
    /// Let the Type list make any node an ability, and change those that are.
    any_type: bool,
    /// Save node to pan the map to on the next frame (set when a character, or a name in the node list, is picked).
    center_on: Option<usize>,
    /// Wheel events the map has acted on (shown in the Zoom tooltip, to help diagnose).
    wheel_events: u32,
    /// The list of pending changes was clicked, which shows them in full in File details.
    pub show_details: bool,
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
            view: egui::Rect::NOTHING,
            pan: Vec2::new(8.0, 8.0),
            pending: Pending::default(),
            loaded: None,
            grid_map: Map::default(),
            msg: String::new(),
            press: None,
            menu: None,
            preview: None,
            any_type: false,
            wheel_events: 0,
            center_on: None,
            show_details: false,
            save_all: Default::default(),
        }
    }
}

impl State {
    /// Load the map for `grid` if a different one (or none) is loaded.
    fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
    }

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
        self.menu = None;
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
        ui.scope(|ui| {
            // As high as its small text.
            ui.spacing_mut().interact_size.y = 0.0;
            ui.horizontal_wrapped(|ui| {
                for u in [Unlock::On, Unlock::TurningOn, Unlock::TurningOff] {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                    ring(ui.painter(), r.center(), 5.0, 2.0, u.color(), u != Unlock::On);
                    ui.label(RichText::new(u.label()).small().color(u.color()));
                }
            });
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
                st.show_details |= pending_line(ui, &st.pending);
            }
        });
        ui.add_space(4.0);
    });

    egui::SidePanel::right("sg_side").resizable(true).default_width(330.0).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            positions_card(ui, st, save);
            ui.add_space(8.0);
            node_editor(ui, st, save, grid);
            ui.add_space(8.0);
            node_list(ui, st, save, grid);
        });
    });

    egui::CentralPanel::default().show_inside(ui, |ui| {
        map_view(ui, st, save);
    });
    dirty
}

/// What is pending, on one line that is cut off where the room ends. Returns whether it was clicked.
fn pending_line(ui: &mut Ui, p: &Pending) -> bool {
    let mut line = egui::text::LayoutJob::default();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut say = |text: String, color| {
        let space = if line.is_empty() { 0.0 } else { ui.spacing().item_spacing.x };
        line.append(&text, space, egui::TextFormat::simple(font.clone(), color));
    };
    let n = p.len();
    say(trn!(n, "{n} pending:", "{n} pending:", n), cat::YELLOW);
    let on = p.act.values().filter(|v| **v).count();
    let off = p.act.len() - on;
    if on > 0 {
        say(trn!(on, "{n} will unlock", "{n} will unlock", n = on), Unlock::TurningOn.color());
    }
    if off > 0 {
        say(trn!(off, "{n} will lock", "{n} will lock", n = off), Unlock::TurningOff.color());
    }
    if !p.types.is_empty() {
        say(trn!(p.types.len(), "{n} will change", "{n} will change", n = p.types.len()), cat::YELLOW);
    }
    for c in p.redrawn() {
        say(tr!("{who}'s trails will change", who = tr(NAMES[c])), cat::PEACH);
    }
    for (&c, &n) in &p.pos {
        say(tr!("{who} moves to node {n}", who = tr(NAMES[c]), n), cat::PEACH);
    }
    let text = egui::WidgetText::from(line).into_galley(ui, Some(egui::TextWrapMode::Truncate), ui.available_width(), egui::TextStyle::Body);
    let r = ui.add(egui::Label::new(text).selectable(false).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
    r.on_hover_text(tr("Click to see the changes in File details.")).clicked()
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
    let changed = sphere::changed_nodes(&st.pending.shown(save)).is_ok_and(|c| !c.is_empty());
    let mut run = |ui: &mut Ui, label: &str, tip: &str, f: &mut dyn FnMut(&mut Save) -> Result<(), String>| {
        let r = ui.button(label);
        let r = if tip.is_empty() { r } else { r.on_hover_text(tip) };
        if r.clicked() {
            let old = save.clone();
            dirty |= f(save).is_ok();
            st.pending.yield_to(&old, save);
            ui.close_menu();
        }
    };
    ui.label(RichText::new(tr!("{who} only", who = tr(NAMES[ch]))).small().color(MUTED));
    run(ui, tr("Activate All Nodes"), tr("Every stat and ability node"), &mut |s| sphere::activate_all(s, Some(ch)));
    run(ui, tr("Deactivate All Nodes"), "", &mut |s| sphere::deactivate_all(s, Some(ch)));
    by_type(ui, tr("Activate / Deactivate by type"), Some(ch), &mut run);
    run(ui, tr("Activate All Links"), "", &mut |s| sphere::set_all_links(s, Some(ch), true));
    let mut clear = ui.button(tr!("Clear {who}'s trails", who = tr(NAMES[ch]))).clicked().then_some(ch..ch + 1);
    ui.separator();
    ui.label(RichText::new(tr("All characters")).small().color(MUTED));
    run(ui, tr("Activate All Nodes (everyone)"), "", &mut |s| sphere::activate_all(s, None));
    run(ui, tr("Deactivate All Nodes (everyone)"), "", &mut |s| sphere::deactivate_all(s, None));
    run(ui, tr("Activate All Links (everyone)"), "", &mut |s| sphere::set_all_links(s, None, true));
    by_type(ui, tr("Activate / Deactivate by type (everyone)"), None, &mut run);
    if ui.button(tr("Clear everyone's trails")).clicked() {
        clear = Some(0..PARTY);
    }
    ui.separator();
    ui.label(RichText::new(tr("Grid contents")).small().color(MUTED));
    let reset = ui.add_enabled(changed, egui::Button::new(tr("Reset All Nodes")));
    let reset = reset.on_hover_text(tr("Puts every node type back to the starting sphere grid, including the level sphere locks. Who has unlocked which node stays the same."));
    let reset = reset.on_disabled_hover_text(tr("Every node already has what it starts the game with.")).clicked();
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
    if reset {
        st.msg = st.pending.reset(save).err().unwrap_or_default();
        ui.close_menu();
    }
    if let Some(chars) = clear {
        chars.for_each(|c| st.pending.clear_trails(save, c));
        ui.close_menu();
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

fn node_editor(ui: &mut Ui, st: &mut State, save: &Save, grid: Grid) {
    let i = st.node;
    card(ui, &tr!("Node {i}", i), |ui| {
        ui.set_min_width(ui.available_width());
        let Some(t) = st.pending.node_type(save, i) else { return };
        let off = sphere::node_offset(i);
        match st.pending.new_type(i) {
            Some(new) => ui.label(RichText::new(format!("{} ➡ {}", node_name(sphere::node_type(save, i).unwrap_or(new)), node_name(new))).color(cat::YELLOW)),
            None => ui.label(node_name(t)),
        };
        contents(ui, st, save, i, t);
        // Nobody can have an empty node or a lock.
        if (0..PARTY).any(|c| st.pending.can_set(save, i, c)) {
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
                        st.pending.switch(save, i, c, v);
                    }
                }
            });
        }
        egui::CollapsingHeader::new(tr("Advanced")).id_salt("sg_advanced").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Type"));
                let any = st.any_type;
                ui.add_enabled_ui(any || !sphere::is_ability(t), |ui| {
                    let keep = |e: &tables::Entry| any || !sphere::is_ability(e.id());
                    if let Some(e) = widgets::table_combo_where(ui, ("sg_type", i, any), tables::SPHERE_GRID_NODES, &[t], 200.0, &mut st.combo_filter, offset_tip(off, 1), keep) {
                        st.pending.set_contents(save, i, e.id());
                    }
                });
                let tip = tr("Shows every type, and lets you change ability nodes. The game has each ability in one place, and characters know the abilities on the nodes they have unlocked.");
                if ui.add(egui::Button::new(tr("Advanced Override")).selected(any)).on_hover_text(tip).clicked() {
                    st.any_type = !any;
                }
            });
        });
        if i >= grid.node_count() {
            ui.label(RichText::new(tr!("Beyond the {grid} grid's {n} nodes.", grid = grid.name(), n = grid.node_count())).small().color(WARN));
        }
        if st.grid_map.at(i).is_none() {
            ui.separator();
            ui.label(RichText::new(tr("Not a node on this grid (unused slot)")).color(MUTED));
        }
    });
}

fn positions_card(ui: &mut Ui, st: &mut State, save: &Save) {
    widgets::card_fill(ui, tr("Standing on node"), |ui| {
        // In the party's order, down the first column and then the second.
        let rows = PARTY.div_ceil(2);
        ui.columns(2, |columns| {
            for (i, ui) in columns.iter_mut().enumerate() {
                egui::Grid::new(("sg_pos", i)).num_columns(2).show(ui, |ui| {
                    for c in (0..PARTY).skip(i * rows).take(rows) {
                        let Some(v) = st.pending.position(save, c) else { continue };
                        let staged = st.pending.pos.contains_key(&c);
                        let who = tr(NAMES[c]);
                        ui.label(RichText::new(if staged { format!("{who}*") } else { who.to_string() }).color(CHAR_COLORS[c]));
                        if let Some(n) = widgets::number(ui, v, (NODE_SLOTS - 1) as u32, sphere::POSITIONS + 2 * c, 2) {
                            st.pending.move_to(save, c, n, true);
                        }
                        ui.end_row();
                    }
                });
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
                        st.pending.switch(save, i, st.ch, v);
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
            st.zoom_by(1.0 / ZOOM_STEP);
        }
        ui.add(egui::Slider::new(&mut st.zoom, MIN_ZOOM..=MAX_ZOOM).step_by(0.05));
        if ui.small_button("+").on_hover_text(tr("Zoom in (+ key)")).clicked() {
            st.zoom_by(ZOOM_STEP);
        }
        if !ui.ctx().wants_keyboard_input() {
            let (zin, zout) = ui.input(|i| (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals), i.key_pressed(egui::Key::Minus)));
            if zin {
                st.zoom_by(ZOOM_STEP);
            }
            if zout {
                st.zoom_by(1.0 / ZOOM_STEP);
            }
        }
        if ui.button(tr("Fit")).on_hover_text(tr("Fit the whole grid in the view")).clicked() {
            st.zoom = 0.0; // fitted below, once the view size is known
        }
        let hint = tr("Click a node to unlock / lock it for the selected character. Right-click it for more. Drag: pan. Wheel: zoom.");
        ui.label(RichText::new(hint).small().color(MUTED));
    });

    let shown = st.pending.shown(save);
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
    if resp.dragged_by(PointerButton::Middle) {
        st.pan += resp.drag_delta();
    }
    st.view = view;
    let clicked = mouse_buttons(ui, st);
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
        draw_links(&p, st, save, &shown, &to_screen);
        let stopped_at = st.pending.stopped_at(&shown, st.ch);
        // Nodes, all at one size and in one style.
        let hover = resp.hover_pos();
        // With a button down, only what it would click.
        let hovered = match &st.press {
            Some(press) => press.node,
            None => hover.filter(|_| st.menu.is_none()).and_then(|h| st.node_at(h)),
        };
        let r = NODE_R * z;
        let show_glyph = r >= 6.0;
        for (n, pos) in m.nodes.iter().enumerate() {
            let Some(pos) = *pos else { continue };
            let c = to_screen(pos);
            if !view.expand(r * 3.0).contains(c) {
                continue;
            }
            let t = st.pending.node_type(save, n).unwrap_or(sphere::EMPTY_NODE);
            let (kind, glyph) = Kind::of_type(t);
            if stopped_at == Some(n) || st.preview.as_ref().is_some_and(|w| w.0.locks.contains(&n)) {
                // A glowing disc behind it, which nothing else on the map has.
                p.circle(c, r + 9.0 * z, CHAR_COLORS[st.ch].gamma_multiply(0.45), Stroke::new((3.0 * z).max(2.0), CHAR_COLORS[st.ch]));
            }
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
                    light(&p, c, r, z, CHAR_COLORS[st.ch]);
                    ring(&p, c, r + 2.4 * z, w, u.color(), false);
                }
                Unlock::TurningOn | Unlock::TurningOff => {
                    if u == Unlock::TurningOn && !st.pending.unlocking(n) {
                        light(&p, c, r, z, CHAR_COLORS[st.ch]);
                    }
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
            if hovered == Some(n) {
                let held = st.press.is_some();
                p.circle(c, r + 2.0, Color32::from_white_alpha(if held { 60 } else { 0 }), Stroke::new(if held { 3.0_f32 } else { 1.5 }, Color32::WHITE));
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
            let mut sub = tr!("{name}  ·  map node {n}", name, n);
            if stopped_at == Some(n) {
                sub = format!("{sub}\n{}", tr!("The path to {who} stops here. Click to open the lock.", who = tr(NAMES[st.ch])));
            }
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
        if let Some(n) = clicked {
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
    node_menu(ui, st, save);
}

impl State {
    /// The node at a place on the screen, with some room around it.
    fn node_at(&self, at: Pos2) -> Option<usize> {
        let on_map = (at - self.view.min - self.pan) / self.zoom;
        self.grid_map.nearest(on_map.to_pos2(), (NODE_R * self.zoom + 2.0).max(NODE_REACH) / self.zoom)
    }
}

/// Tell clicks on the map from drags, by how far the mouse goes and never by how long it takes (egui has limits for
/// both). A left drag pans. Returns the node that was clicked; a right click opens its menu.
///
/// It goes through the events one by one, because a quick click can begin and end within one frame.
fn mouse_buttons(ui: &Ui, st: &mut State) -> Option<usize> {
    let mut clicked = None;
    let on_top = |at: Pos2| ui.ctx().layer_id_at(at).is_none_or(|l| l == ui.layer_id() || l.order == egui::Order::Background);
    for e in ui.input(|i| i.events.clone()) {
        match e {
            egui::Event::PointerButton { pos, button, pressed: true, .. } => {
                // Clicking away from a menu only closes it.
                let closed = st.menu.take_if(|m| m.rect.is_some_and(|r| !r.contains(pos))).is_some();
                let ours = [PointerButton::Primary, PointerButton::Secondary].contains(&button);
                if ours && st.press.is_none() && st.menu.is_none() && st.view.contains(pos) && on_top(pos) {
                    let node = st.node_at(pos).filter(|_| !closed || button == PointerButton::Secondary);
                    st.press = Some(Press { button, node, from: pos, panned: None });
                }
            }
            egui::Event::PointerMoved(pos) => st.drag(pos),
            egui::Event::PointerButton { pos, button, pressed: false, .. } if st.press.as_ref().is_some_and(|p| p.button == button) => {
                st.drag(pos);
                let Some(node) = st.press.take().and_then(|p| p.node) else { continue };
                if button == PointerButton::Primary {
                    clicked = Some(node);
                } else {
                    st.node = node;
                    st.menu = Some(Menu { node, at: pos, rect: None });
                }
            }
            _ => {}
        }
    }
    // Let go where the window didn't see it.
    st.press.take_if(|p| !ui.input(|i| i.pointer.button_down(p.button)));
    clicked
}

impl State {
    /// The mouse moved with a button down.
    fn drag(&mut self, to: Pos2) {
        let Some(p) = self.press.as_mut() else { return };
        let way = to - p.from;
        if p.panned.is_none() && way.length() > CLICK_ROOM {
            p.node = None;
            // The map starts moving from here, without a jump.
            p.panned = Some(p.from + way.normalized() * CLICK_ROOM);
        }
        if let (Some(at), PointerButton::Primary) = (p.panned.as_mut(), p.button) {
            self.pan += to - *at;
            *at = to;
        }
    }
}

/// Everything that can be done with one node.
fn node_menu(ui: &Ui, st: &mut State, save: &Save) {
    let Some((node, at)) = st.menu.as_ref().map(|m| (m.node, m.at)) else {
        st.preview = None;
        return;
    };
    let mut close = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let t = st.pending.node_type(save, node).unwrap_or(sphere::EMPTY_NODE);
    let mut preview = None;
    let area = egui::Area::new(ui.id().with("sg_menu")).order(egui::Order::Foreground).fixed_pos(at + Vec2::new(18.0, 0.0)).constrain_to(ui.ctx().screen_rect());
    let r = area.show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_width(MENU_W);
            ui.label(RichText::new(tr!("Node {n}", n = node)).color(ACCENT).strong());
            ui.label(node_name(t));
            ui.separator();
            let who = tr(NAMES[st.ch]);
            let here = st.pending.position(save, st.ch) == Some(node as u32);
            let why = if here { tr!("{who} is here", who) } else { tr("Nobody can stand on a lock.").into() };
            let can = !here && !sphere::is_lock(t);
            let way = st.pending.position(save, st.ch).filter(|_| can).and_then(|from| trails::way(&st.pending.shown(save), st.ch, from as usize, node));
            let walk = ui.add_enabled(way.is_some(), egui::Button::new(tr!("Walk {who} here", who)));
            let walk = walk.on_disabled_hover_text(if can { tr("No path leads here.") } else { &why });
            if walk.clicked() {
                st.pending.move_to(save, st.ch, node as u32, false);
                close = true;
            }
            if let Some(way) = way {
                let locks = way.locks.len();
                let open = (locks > 0).then(|| ui.button(trn!(locks, "Walk here and open {n} lock", "Walk here and open {n} locks", n = locks)));
                if open.as_ref().is_some_and(|r| r.clicked()) {
                    st.pending.walk_and_open(save, st.ch, node as u32);
                    close = true;
                }
                let opens = open.is_some_and(|r| r.hovered());
                if !close && (opens || walk.hovered()) {
                    preview = Some((way, opens));
                }
            }
            let teleport = ui.add_enabled(can, egui::Button::new(tr!("Teleport {who} here", who)));
            if teleport.on_hover_text(tr("Like the game's Teleport Sphere: no trail, and locks don't matter. The next walk starts here.")).on_disabled_hover_text(&why).clicked() {
                st.pending.move_to(save, st.ch, node as u32, true);
                close = true;
            }
            if sphere::is_stat(t) || sphere::is_ability(t) {
                ui.separator();
                ui.label(tr("Unlock for:"));
                for (c, who) in NAMES.iter().enumerate() {
                    let mut on = st.pending.active(save, node, c);
                    if ui.checkbox(&mut on, RichText::new(tr(who)).color(CHAR_COLORS[c])).changed() {
                        st.pending.switch(save, node, c, on);
                    }
                }
            }
            if !sphere::is_ability(t) || st.pending.new_type(node).is_some() {
                ui.separator();
                close |= contents(ui, st, save, node, t);
            }
        });
    });
    if st.preview != preview {
        // The map is drawn before the menu.
        st.preview = preview;
        ui.ctx().request_repaint();
    }
    if let Some(m) = st.menu.as_mut() {
        if m.rect.is_none() {
            // Its size, and so where it fits, is known from the second frame on.
            ui.ctx().request_repaint();
        }
        m.rect = Some(r.response.rect);
    }
    if close {
        st.menu = None;
    }
}

const MENU_W: f32 = 270.0;

/// What changes the contents of a node the way the game's spheres do, for the menu and the card beside the map. Abilities
/// stay as they are.
/// Returns whether something was picked.
fn contents(ui: &mut Ui, st: &mut State, save: &Save, node: usize, t: u8) -> bool {
    let mut done = false;
    if st.pending.new_type(node).is_some() {
        let old = node_name(sphere::node_type(save, node).unwrap_or(sphere::EMPTY_NODE));
        if ui.button(tr!("Change back to {node}", node = old)).clicked() {
            st.pending.put_back(save, node);
            done = true;
        }
    }
    if sphere::is_lock(t) && ui.button(tr("Open lock")).on_hover_text(tr("Like using a Key Sphere in the game: the lock becomes an empty node.")).clicked() {
        st.pending.toggle_lock(save, node);
        done = true;
    }
    if sphere::is_stat(t) {
        let have: Vec<_> = (0..PARTY).filter(|&c| st.pending.active(save, node, c)).map(|c| tr(NAMES[c])).collect();
        let mut tip = tr("Like a Clear Sphere in the game: the node becomes empty for the whole party.").to_string();
        if !have.is_empty() {
            tip = format!("{tip}\n{}", tr!("Loses it: {names}", names = translate::list(&have)));
        }
        if ui.button(tr("Clear node")).on_hover_text(tip).clicked() {
            st.pending.set_contents(save, node, sphere::EMPTY_NODE);
            done = true;
        }
    }
    if t == sphere::EMPTY_NODE {
        ui.label(tr("Fill with:")).on_hover_text(tr(FILL_TIP));
        egui::Grid::new("sg_fill").num_columns(2).show(ui, |ui| {
            for (i, stat) in edit::BASE_STATS.iter().enumerate() {
                let Some(new) = sphere::nodes_for(stat).map(sphere::StatNodes::strongest) else { continue };
                if ui.add_sized([MENU_W / 2.0 - 6.0, 24.0], egui::Button::new(node_name(new))).on_hover_text(tr(FILL_TIP)).clicked() {
                    st.pending.set_contents(save, node, new);
                    done = true;
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    }
    done
}

const FILL_TIP: &str = msg!("Like the game's spheres: the node changes for the whole party, and each character still has to unlock it.");

/// The light around a node the selected character has.
fn light(p: &egui::Painter, c: Pos2, r: f32, z: f32, color: Color32) {
    p.circle_stroke(c, r + 5.0 * z, Stroke::new((4.0 * z).max(2.0), color.linear_multiply(0.45)));
}

/// The links, and over them the trails of those who walked along them, each in their own color. The selected character's
/// is the wide one, dashed while it waits for a save.
fn draw_links(p: &egui::Painter, st: &State, save: &Save, shown: &Save, to_screen: &impl Fn(Pos2) -> Pos2) {
    let z = st.zoom;
    let line = |link: &Link, aside: f32| st.grid_map.line(link, aside, z).map(|l| l.into_iter().map(to_screen).collect::<Vec<_>>());
    let has = |s: &Save, l: usize, ch: usize| sphere::travelled(s, l, ch) == Ok(true);
    for (l, link) in st.grid_map.links.iter().enumerate() {
        let Some(middle) = line(link, 0.0) else { continue };
        if !p.clip_rect().expand(20.0).intersects(egui::Rect::from_points(&middle)) {
            continue;
        }
        p.add(egui::Shape::line(middle.clone(), Stroke::new((2.2 * z).max(1.0), LINK)));
        if z >= 0.6 {
            // The others side by side along the link, always in the same place.
            for ch in (0..PARTY).filter(|&ch| ch != st.ch && has(shown, l, ch)) {
                let aside = [-7.0, -5.4, -3.8, 3.8, 5.4, 7.0][if ch > st.ch { ch - 1 } else { ch }];
                p.extend(line(link, aside).map(|l| egui::Shape::line(l, Stroke::new(1.1 * z, CHAR_COLORS[ch].gamma_multiply(0.7)))));
            }
        }
        let wide = Stroke::new((4.2 * z).max(2.0), CHAR_COLORS[st.ch]);
        // Shorter ones can't be told apart when the map is small, and take long to draw.
        let dash = (6.0 * z).max(6.0);
        match (has(save, l, st.ch), has(shown, l, st.ch)) {
            (true, true) => _ = p.add(egui::Shape::line(middle, wide)),
            (false, true) => p.extend(egui::Shape::dashed_line(&middle, wide, dash, dash * 0.7)),
            (true, false) => p.extend(egui::Shape::dashed_line(&middle, Stroke::new((2.2 * z).max(1.0), Unlock::TurningOff.color()), dash, dash)),
            (false, false) => {
                let at = st.preview.as_ref().and_then(|(way, opens)| Some((way.links.iter().position(|&x| x == l)?, way.open, *opens)));
                if let Some((i, open, opens)) = at {
                    // Fainter past a lock that stays closed.
                    let color = wide.color.gamma_multiply(if opens || i < open { 0.6 } else { 0.25 });
                    p.add(egui::Shape::line(middle, Stroke::new(wide.width, color)));
                }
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
    // One straight piece per dash: a full grid has hundreds of rings, and pieces this short look round.
    let at = |turn: f32| c + Vec2::angled(TAU * turn) * r;
    p.extend((0..12).map(|k| egui::Shape::line_segment([at(k as f32 / 12.0), at((k as f32 + 0.6) / 12.0)], Stroke::new(w, col))));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use std::collections::BTreeSet;

    #[test]
    fn maps_are_the_games_own_layouts() {
        // (grid, layout rows, links incl. arcs, used nodes)
        for (g, rows, links, used) in [(Grid::Original, 828, 848, 828), (Grid::Standard, 860, 881, 860), (Grid::Expert, 828, 834, 805)] {
            let m = Map::parse(sphere::map_text(g));
            assert_eq!(m.nodes.len(), rows, "{g:?}");
            assert_eq!(m.links.len(), links, "{g:?}");
            assert!(m.links.iter().all(|l| m.line(l, 0.0, 1.0).is_some()));
            assert_eq!(m.links.iter().map(|l| l.ends).collect::<Vec<_>>(), sphere::links(g), "in the save's order");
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

    /// The list of pending changes takes one line, however long it gets, and stays clear of the legend at the top. A click
    /// on it asks for File details.
    #[test]
    fn a_long_pending_list_is_cut_off() {
        let mut s = Screen::new(300, 1.0, 1.0);
        for who in [1, PARTY] {
            for c in 0..who {
                s.st.pending.clear_trails(&s.save, c);
                s.st.pending.move_to(&s.save, c, 100 + c as u32, true);
            }
            (0..3).for_each(|_| s.frame(vec![]));
            let texts: Vec<_> = s.shapes.iter().filter_map(|x| if let egui::Shape::Text(t) = &x.shape { Some((t.galley.clone(), t.visual_bounding_rect())) } else { None }).collect();
            let find = |start: &str| texts.iter().find(|t| t.0.text().contains(start)).unwrap();
            let (list, place) = find("pending:");
            assert_eq!((list.rows.len(), list.elided), (1, who == PARTY), "{}", list.text());
            assert!(place.max.x <= 1400.0 && find("Clean empty nodes").1.max.x < place.min.x);
            assert!(find("unlocked (saved)").1.max.y < find("Standard sphere grid").1.min.y + 1.0);
            let at = place.center();
            s.drag(PointerButton::Primary, at, &[]);
            assert!(std::mem::take(&mut s.st.show_details));
        }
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

    /// The window with a save in it, on a screen of its own.
    struct Screen {
        ctx: egui::Context,
        st: State,
        save: Save,
        scale: f32,
        time: f64,
        shapes: Vec<egui::epaint::ClippedShape>,
    }

    fn button(pos: Pos2, button: PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button, pressed, modifiers: Default::default() }
    }

    impl Screen {
        /// With the map centered on a node at this zoom, on a display with this scale.
        fn new(node: usize, zoom: f32, scale: f32) -> Screen {
            let mut s = Screen { ctx: Default::default(), st: State::default(), save: fixtures::save(fixtures::LATER), scale, time: 0.0, shapes: vec![] };
            s.frame(vec![]);
            s.st.zoom = zoom;
            s.st.pan = s.st.view.size() / 2.0 - s.st.grid_map.at(node).unwrap().to_vec2() * zoom;
            s.frame(vec![]);
            s
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 0.02;
            let rect = egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1400.0, 1000.0));
            let mut input = egui::RawInput { screen_rect: Some(rect), events, time: Some(self.time), ..Default::default() };
            input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().native_pixels_per_point = Some(self.scale);
            let (st, save) = (&mut self.st, &mut self.save);
            self.shapes = self.ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| assert!(!show(ui, st, save)));
            }).shapes;
        }

        fn at(&self, node: usize) -> Pos2 {
            self.st.view.min + self.st.pan + self.st.grid_map.at(node).unwrap().to_vec2() * self.st.zoom
        }

        /// Press, go through these places and let go at the last, a frame each.
        fn drag(&mut self, b: PointerButton, from: Pos2, through: &[Pos2]) {
            self.frame(vec![egui::Event::PointerMoved(from), button(from, b, true)]);
            through.iter().for_each(|&p| self.frame(vec![egui::Event::PointerMoved(p)]));
            self.frame(vec![button(*through.last().unwrap_or(&from), b, false)]);
            self.frame(vec![]);
        }

        /// Where a text is, if it is on screen.
        fn text(&self, text: &str) -> Option<Pos2> {
            let found = |s: &egui::Shape| matches!(s, egui::Shape::Text(t) if t.galley.text() == text).then(|| s.visual_bounding_rect().center());
            // The menu is drawn last.
            self.shapes.iter().rev().find_map(|s| found(&s.shape))
        }

        fn open_advanced(&mut self) {
            self.click_text("Advanced");
            // It unfolds over a few frames.
            (0..20).for_each(|_| self.frame(vec![]));
        }

        fn click_text(&mut self, text: &str) {
            let at = self.text(text).unwrap_or_else(|| panic!("no {text:?} on screen"));
            self.drag(PointerButton::Primary, at, &[]);
        }
    }

    /// A stat node that nobody has, with neither the map's edge nor a character near it.
    fn free_node(save: &Save) -> usize {
        (200..NODE_SLOTS).find(|&n| sphere::node_type(save, n).is_ok_and(sphere::is_stat) && (0..PARTY).all(|c| !sphere::activated(save, n, c).unwrap())).unwrap()
    }

    /// The Type list waits for a save like the map's own menu, and an emptied node is locked for everyone. Discard undoes both.
    #[test]
    fn a_type_picked_in_the_list_waits_for_a_save() {
        let save = fixtures::save(fixtures::LATER);
        let who = |s: &Save, n: usize| (0..PARTY).filter(|&c| sphere::activated(s, n, c).unwrap()).count();
        let n = (0..NODE_SLOTS).find(|&n| sphere::node_type(&save, n).is_ok_and(sphere::is_stat) && who(&save, n) > 0).unwrap();
        let mut s = Screen::new(n, 1.0, 1.0);
        s.st.node = n;
        s.frame(vec![]);
        let name = |t: u8| tables::find_id(tables::SPHERE_GRID_NODES, t).unwrap().name;
        assert!(s.text("Type").is_none(), "hidden at first");
        s.open_advanced();
        // `frame` checks that the save isn't marked as changed.
        s.click_text(name(sphere::node_type(&save, n).unwrap()));
        s.click_text(name(sphere::EMPTY_NODE));
        assert!(s.save.buf == save.buf && s.st.pending.new_type(n) == Some(sphere::EMPTY_NODE));
        let new = s.st.pending.applied(&s.save).unwrap();
        assert_eq!((sphere::node_type(&new, n), who(&new, n)), (Ok(sphere::EMPTY_NODE), 0));
        s.st.pending.discard(&mut s.save);
        assert!(s.st.pending.is_empty() && s.save.buf == save.buf);
    }

    /// An empty node offers what the game's spheres make of it, HP and MP first, beside the map as in the menu. The list
    /// under Advanced has abilities only with Advanced Override.
    #[test]
    fn an_empty_node_offers_the_spheres_of_the_game() {
        let save = fixtures::save(fixtures::LATER);
        let n = (200..NODE_SLOTS).find(|&n| sphere::node_type(&save, n) == Ok(sphere::EMPTY_NODE)).unwrap();
        let mut s = Screen::new(n, 1.0, 1.0);
        s.st.node = n;
        s.frame(vec![]);
        let all = ["HP +300", "MP +40", "Strength +4", "Defense +4", "Magic +4", "Magic Defense +4", "Agility +4", "Luck +4", "Evasion +4", "Accuracy +4"];
        let places: Vec<_> = all.iter().map(|t| s.text(t).unwrap_or_else(|| panic!("no {t}"))).collect();
        // In rows of two.
        assert!(places.chunks(2).all(|r| r[0].x < r[1].x && (r[0].y - r[1].y).abs() < 5.0) && places.windows(3).all(|p| p[0].y + 10.0 < p[2].y), "{places:?}");
        s.click_text("MP +40");
        assert_eq!(s.st.pending.new_type(n), Some(36));
        s.click_text("Clear node");
        assert!(s.st.pending.is_empty());

        // The card has another height now, which moves what is below it a frame later.
        s.frame(vec![]);
        s.open_advanced();
        for any in [false, true] {
            // The name in the list's own field, below the one at the top of the card.
            s.click_text("Empty");
            s.st.combo_filter = "ultim".into();
            s.frame(vec![]);
            assert_eq!(s.text("Ultima").is_some(), any);
            s.frame(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            s.frame(vec![]);
            s.click_text("Advanced Override");
        }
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

    const SHAKE: [Vec2; 3] = [Vec2::new(6.0, -5.0), Vec2::new(-8.0, 8.0), Vec2::new(11.5, 0.0)];

    /// However shaky, slow or fast, at any zoom and display scale: a click is a click.
    #[test]
    fn a_shaky_click_still_counts() {
        let n = free_node(&fixtures::save(fixtures::LATER));
        for (zoom, scale) in [MIN_ZOOM, 1.0, MAX_ZOOM].into_iter().flat_map(|z| [1.0, 1.25, 1.5, 2.0].map(|s| (z, s))) {
            let mut s = Screen::new(n, zoom, scale);
            let (at, pan) = (s.at(n), s.st.pan);
            let on = |s: &Screen| s.st.pending.active(&s.save, n, 0);
            s.drag(PointerButton::Primary, at, &SHAKE.map(|v| at + v));
            assert!(on(&s), "shaky at zoom {zoom}, scale {scale}");
            // Slow: held for five seconds.
            s.frame(vec![egui::Event::PointerMoved(at), button(at, PointerButton::Primary, true)]);
            s.time += 5.0;
            s.frame(vec![]);
            assert!(on(&s), "nothing happens before the button is up");
            s.frame(vec![button(at, PointerButton::Primary, false)]);
            assert!(!on(&s), "slow at zoom {zoom}, scale {scale}");
            // Fast: everything within one frame.
            s.frame(vec![egui::Event::PointerMoved(at), button(at, PointerButton::Primary, true), button(at, PointerButton::Primary, false)]);
            assert!(on(&s), "fast at zoom {zoom}, scale {scale}");
            assert_eq!(s.st.pan, pan, "the map stays where it is");
            assert_eq!(s.st.pending.len(), 1);
        }
    }

    /// Farther than that it is a drag, which activates nothing, also after moving back or on a node drawn large.
    #[test]
    fn a_drag_pans_and_activates_nothing() {
        let n = free_node(&fixtures::save(fixtures::LATER));
        for zoom in [MIN_ZOOM, 1.0, MAX_ZOOM] {
            let mut s = Screen::new(n, zoom, 1.0);
            let (at, pan) = (s.at(n), s.st.pan);
            let right = |x: f32| at + Vec2::new(x, 0.0);
            s.frame(vec![egui::Event::PointerMoved(at), button(at, PointerButton::Primary, true)]);
            s.frame(vec![egui::Event::PointerMoved(right(CLICK_ROOM))]);
            assert_eq!(s.st.pan, pan, "not yet");
            s.frame(vec![egui::Event::PointerMoved(right(CLICK_ROOM + 1.0))]);
            assert!((s.st.pan - pan - Vec2::new(1.0, 0.0)).length() < 0.01, "no jump at the start: {:?}", s.st.pan - pan);
            s.frame(vec![egui::Event::PointerMoved(right(40.0))]);
            assert!((s.st.pan - pan - Vec2::new(40.0 - CLICK_ROOM, 0.0)).length() < 0.01);
            s.frame(vec![egui::Event::PointerMoved(at)]);
            s.frame(vec![button(at, PointerButton::Primary, false)]);
            s.frame(vec![]);
            assert!(s.st.pending.is_empty() && s.st.press.is_none());
            // The right button neither pans nor opens a menu then.
            let (at, pan) = (s.at(n), s.st.pan);
            s.drag(PointerButton::Secondary, at, &[at + Vec2::new(60.0, 0.0), at]);
            assert!(s.st.menu.is_none() && s.st.pan == pan);
        }
    }

    /// The menu opens on a node only, stays open while characters are ticked, and a click beside it just closes it.
    #[test]
    fn the_right_click_menu() {
        let n = free_node(&fixtures::save(fixtures::LATER));
        let mut s = Screen::new(n, 1.0, 1.0);
        let at = s.at(n);
        let beside = (1..60).map(|i| at - Vec2::new(4.0 * i as f32, 0.0)).find(|&p| s.st.node_at(p).is_none()).unwrap();
        s.drag(PointerButton::Secondary, beside, &[]);
        assert!(s.st.menu.is_none(), "not beside a node");
        s.drag(PointerButton::Secondary, at, &SHAKE.map(|v| at + v));
        assert_eq!(s.st.menu.as_ref().map(|m| m.node), Some(n));
        assert!(s.st.pending.is_empty());
        for (i, who) in [(1, "Yuna"), (5, "Lulu")] {
            s.click_text(who);
            assert!(s.st.menu.is_some() && s.st.pending.active(&s.save, n, i), "{who}");
        }
        assert_eq!(s.st.pending.len(), 2);
        s.click_text("Clear node");
        assert!(s.st.menu.is_none() && s.st.pending.len() == 1, "empty, and with that locked for both");
        let at = s.at(n);
        s.drag(PointerButton::Secondary, at, &[]);
        s.click_text(&node_name(35));
        assert_eq!(s.st.pending.new_type(n), Some(35));

        s.drag(PointerButton::Secondary, at, &[]);
        let start = s.st.pending.clone();
        let over = s.text("Walk Tidus here").unwrap();
        s.frame(vec![egui::Event::PointerMoved(over)]);
        s.frame(vec![]);
        assert!(s.st.preview.as_ref().is_some_and(|(way, opens)| !way.links.is_empty() && !opens) && s.st.pending == start);
        s.click_text("Walk Tidus here");
        assert!(s.st.pending.position(&s.save, 0) == Some(n as u32) && !s.st.pending.walks.is_empty());
        s.frame(vec![]);
        assert!(s.st.preview.is_none());
        s.st.pending = start;
        s.drag(PointerButton::Secondary, at, &[]);
        s.click_text("Teleport Tidus here");
        assert!(s.st.pending.position(&s.save, 0) == Some(n as u32) && s.st.pending.walks.is_empty());
        s.drag(PointerButton::Secondary, at, &[]);
        let old = node_name(sphere::node_type(&s.save, n).unwrap());
        s.click_text(&format!("Change back to {old}"));
        assert_eq!(s.st.pending.new_type(n), None);

        // Another node, away from the menu.
        let staged = s.st.pending.clone();
        s.drag(PointerButton::Secondary, at, &[]);
        let menu = s.st.menu.as_ref().unwrap().rect.unwrap();
        let other = (0..NODE_SLOTS).filter(|&o| s.st.grid_map.at(o).is_some()).map(|o| s.at(o)).find(|&p| s.st.view.shrink(30.0).contains(p) && !menu.expand(20.0).contains(p) && p.distance(at) > 60.0).unwrap();
        s.drag(PointerButton::Primary, other, &[]);
        assert!(s.st.menu.is_none() && s.st.pending == staged);
        s.drag(PointerButton::Secondary, other, &[]);
        s.drag(PointerButton::Secondary, at, &[]);
        assert_eq!(s.st.menu.as_ref().map(|m| m.node), Some(n), "a right click on another node opens its menu");
        s.frame(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        assert!(s.st.menu.is_none());
        assert!(s.save.buf == fixtures::save(fixtures::LATER).buf, "everything waits for a save");
    }

    /// The menu never places, moves or clears an ability.
    #[test]
    fn the_menu_leaves_abilities_alone() {
        let save = fixtures::save(fixtures::LATER);
        let n = (200..NODE_SLOTS).find(|&n| sphere::node_type(&save, n).is_ok_and(sphere::is_ability)).unwrap();
        let mut s = Screen::new(n, 1.0, 1.0);
        let at = s.at(n);
        s.drag(PointerButton::Secondary, at, &[]);
        assert!(s.text("Unlock for:").is_some());
        assert!(s.text("Clear node").is_none() && s.text("Fill with:").is_none());
    }

    /// Clicking an ability's node, or ticking someone in its menu, is what ticking the ability on the Characters tab is.
    /// If the grid has it on two nodes, both change, also where only one was on.
    #[test]
    fn an_ability_changes_as_a_whole_from_the_map_too() {
        let start = fixtures::save(fixtures::LATER);
        let unknown = |n: usize| sphere::node_type(&start, n).is_ok_and(sphere::is_ability) && sphere::activated(&start, n, 0) == Ok(false);
        let n = (200..NODE_SLOTS).find(|&n| unknown(n)).unwrap();
        let t = sphere::node_type(&start, n).unwrap();
        let a = abilities::all().iter().find(|a| a.node == t).unwrap();
        let other = free_node(&start);
        let mut twice = start.clone();
        sphere::set_node_type(&mut twice, other, t).unwrap();
        let mut half = twice.clone();
        sphere::change_nodes(&mut half, &BTreeMap::new(), &[((other, 0), true)].into()).unwrap();
        for (save, nodes) in [(start, vec![n]), (twice, vec![n, other]), (half, vec![n, other])] {
            for by_menu in [false, true] {
                let mut s = Screen::new(n, 1.0, 1.0);
                s.save = save.clone();
                let mut page = (save.clone(), Pending::default());
                for on in [true, false, true] {
                    let at = s.at(n);
                    if by_menu {
                        s.drag(PointerButton::Secondary, at, &[]);
                        s.click_text("Tidus");
                        s.frame(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
                    } else {
                        s.drag(PointerButton::Primary, at, &[]);
                    }
                    crate::characters::set_abilities(&mut page.0, &mut page.1, &[0], std::slice::from_ref(a), on);
                    assert!(s.st.pending == page.1 && page.0.buf == save.buf, "{nodes:?}, menu {by_menu}: {on}");
                    assert!(nodes.iter().all(|&n| s.st.pending.active(&save, n, 0) == on), "{nodes:?}, menu {by_menu}: {on}");
                }
            }
        }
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
}
