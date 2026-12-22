//! Sphere grid editor, opened as its own window from the top bar.
//!
//! Every grid is drawn the same way, by the app itself: one background, one link style and one set
//! of node icons. The maps come from `assets/<grid>_map.txt`, which
//! `assets/source/game_layout_to_map.py` builds from the game's own layout tables (see
//! `assets/source/game_layout/`). They are "indexed": map node i is save node i, so no node needs
//! to be placed or assigned by hand.

use crate::widgets::{self, card, offset_tip, ACCENT, MUTED, OK, WARN};
use eframe::egui::{self, epaint::QuadraticBezierShape, Color32, FontId, Pos2, RichText, Stroke, Ui, Vec2};
use ffx_core::save::Save;
use ffx_core::sphere::{self, Grid, CATEGORIES, NODE_SLOTS, PARTY};
use ffx_core::tables;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const NAMES: [&str; 7] = ["Tidus", "Yuna", "Auron", "Kimahri", "Wakka", "Lulu", "Rikku"];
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

    pub fn label(self) -> &'static str {
        match self {
            Unlock::Off => "locked",
            Unlock::On => "unlocked (saved)",
            Unlock::TurningOn => "will unlock",
            Unlock::TurningOff => "will lock",
        }
    }
}

/// Shared look for every map (Catppuccin Mocha crust and surface).
const MAP_BG: Color32 = cat::CRUST;
const LINK: Color32 = cat::SURFACE2;
const MIN_ZOOM: f32 = 0.25;
const MAX_ZOOM: f32 = 4.0;

/// Every node is drawn at this radius (map units), whatever the source picture's size was.
const NODE_R: f32 = 10.0;

static ORIGINAL_MAP: &str = include_str!("../assets/original_map.txt");
static EXPERT_MAP: &str = include_str!("../assets/expert_map.txt");
static STANDARD_MAP: &str = include_str!("../assets/standard_map.txt");

/// The built-in map for a grid (from the game's layout tables), if there is one.
pub fn map_text(grid: Grid) -> Option<&'static str> {
    match grid {
        Grid::Original => Some(ORIGINAL_MAP),
        Grid::Expert => Some(EXPERT_MAP),
        Grid::Standard => Some(STANDARD_MAP),
    }
}

/// What a map node looks like before a save node number is assigned to it, read from the colour
/// code both source pictures share.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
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
    /// Detected circle the tracer couldn't read (often not a node at all).
    Unknown,
    /// A slot the grid doesn't use (no node in the game's layout): not drawn.
    None,
}

impl Kind {
    fn parse(s: &str) -> Kind {
        match s {
            "empty" => Kind::Empty,
            "lock" => Kind::Lock,
            "ability" => Kind::Ability,
            "red" => Kind::Red,
            "blue" => Kind::Blue,
            "yellow" => Kind::Yellow,
            "green" => Kind::Green,
            "none" => Kind::None,
            _ => Kind::Unknown,
        }
    }

    /// Kind and glyph for a node type from the save.
    fn of_type(t: u8) -> (Kind, String) {
        let g = |s: &str| s.to_string();
        match t {
            1 => (Kind::Empty, g("")),
            2..=5 => (Kind::Red, g("St")),
            10..=13 => (Kind::Red, g("Ma")),
            6..=9 => (Kind::Blue, g("Df")),
            14..=17 => (Kind::Blue, g("MD")),
            18..=21 => (Kind::Yellow, g("Ag")),
            22..=25 => (Kind::Yellow, g("Lk")),
            26..=29 => (Kind::Yellow, g("Ev")),
            30..=33 => (Kind::Yellow, g("Ac")),
            34 | 35 => (Kind::Green, g("H")),
            36..=38 => (Kind::Green, g("M")),
            39 => (Kind::Lock, g("1")),
            40 => (Kind::Lock, g("2")),
            0 | 127 | 0x81 => (Kind::Lock, g("3")),
            41 => (Kind::Lock, g("4")),
            _ if sphere::is_ability(t) => (Kind::Ability, g("◆")),
            _ => (Kind::Unknown, g("?")),
        }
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
            Kind::Unknown | Kind::None => Color32::TRANSPARENT,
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

/// A grid's map: the built-in one, plus the user's own changes for maps that aren't indexed.
#[derive(Default)]
struct Map {
    size: Vec2,
    /// source picture pixel -> map: (p - origin) * scale (for old user files)
    origin: Vec2,
    scale: f32,
    nodes: Vec<(Pos2, Kind)>,
    /// Nodes the user added; they are the last `added` entries of `nodes`.
    added: usize,
    /// (a, b, bend) with a < b
    links: Vec<(usize, usize, f32)>,
    /// Curved links from the game's layout: (a, b, centre node). The link is an arc of the
    /// circle around the centre node.
    arcs: Vec<(usize, usize, usize)>,
    /// The map comes from the game's layout data: map node i is save node i, so nothing has to
    /// be placed by hand.
    indexed: bool,
    /// User's link edits, kept apart so they survive a rebuilt map.
    user_links: BTreeSet<(usize, usize)>,
    removed_links: BTreeSet<(usize, usize)>,
}

impl Map {
    fn parse(text: &str) -> Map {
        let mut m = Map { scale: 1.0, ..Default::default() };
        for l in text.lines() {
            let v: Vec<&str> = l.split_whitespace().collect();
            let f = |i: usize| v.get(i).and_then(|x| x.parse::<f32>().ok()).unwrap_or(0.0);
            match v.first().copied() {
                Some("size") => m.size = Vec2::new(f(1), f(2)),
                Some("source") => {
                    m.origin = Vec2::new(f(1), f(2));
                    m.scale = f(3);
                }
                Some("node") => m.nodes.push((Pos2::new(f(1), f(2)), Kind::parse(v.get(4).copied().unwrap_or("")))),
                Some("link") => m.links.push((f(1) as usize, f(2) as usize, f(3))),
                Some("arc") => m.arcs.push((f(1) as usize, f(2) as usize, f(3) as usize)),
                Some("indexed") => m.indexed = true,
                _ => {}
            }
        }
        m
    }

    fn has_link(&self, a: usize, b: usize) -> bool {
        let k = (a.min(b), a.max(b));
        !self.removed_links.contains(&k)
            && (self.user_links.contains(&k)
                || self.links.iter().any(|l| (l.0.min(l.1), l.0.max(l.1)) == k)
                || self.arcs.iter().any(|l| (l.0.min(l.1), l.0.max(l.1)) == k))
    }

    fn toggle_link(&mut self, a: usize, b: usize) {
        let k = (a.min(b), a.max(b));
        if self.has_link(a, b) {
            if !self.user_links.remove(&k) {
                self.removed_links.insert(k);
            }
        } else if !self.removed_links.remove(&k) {
            self.user_links.insert(k);
        }
    }
}

/// Changes made on the map, held until the file is saved. Several characters can share a node (after a Friend
/// Sphere, for example), so activation is staged per node and character.
#[derive(Clone, Default)]
pub struct Pending {
    /// (save node, character) -> activated
    act: BTreeMap<(usize, usize), bool>,
    /// character -> node they stand on
    pos: BTreeMap<usize, u32>,
    /// save node -> new node type (a lock removed with a Key Sphere becomes an empty node)
    types: BTreeMap<usize, u8>,
}

impl Pending {
    pub fn is_empty(&self) -> bool {
        self.act.is_empty() && self.pos.is_empty() && self.types.is_empty()
    }

    pub fn len(&self) -> usize {
        self.act.len() + self.pos.len() + self.types.len()
    }

    /// Node type as it will be after saving.
    pub fn node_type(&self, save: &Save, node: usize) -> Option<u8> {
        self.types.get(&node).copied().or_else(|| sphere::node_type(save, node).ok())
    }

    /// True if this lock node is staged to be removed.
    pub fn unlocking(&self, node: usize) -> bool {
        self.types.get(&node) == Some(&sphere::EMPTY_NODE)
    }

    /// A Key Sphere on a lock node: in the game the lock is removed and an empty node is left in
    /// its place. Only the node type changes; the activation bits are left as saved. Calling it
    /// again on a staged node puts the lock back.
    pub fn toggle_lock(&mut self, save: &Save, node: usize) -> bool {
        if self.types.remove(&node).is_some() {
            return true;
        }
        if sphere::node_type(save, node).is_ok_and(sphere::is_lock) {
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

    /// Drop entries the save already matches (for example after an Actions menu edit).
    pub fn prune(&mut self, save: &Save) {
        self.act.retain(|&(n, c), v| sphere::activated(save, n, c).ok() != Some(*v));
        self.pos.retain(|&c, v| sphere::position(save, c).ok() != Some(*v));
        // A staged lock removal is dropped once the node is no longer a lock.
        self.types.retain(|&n, _| sphere::node_type(save, n).is_ok_and(sphere::is_lock));
    }

    /// Write everything to the save. Returns true if anything changed.
    pub fn apply(&mut self, save: &mut Save) -> Result<bool, String> {
        let any = !self.is_empty();
        for (&(n, c), &v) in &self.act {
            sphere::set_activated(save, n, c, v)?;
        }
        for (&c, &n) in &self.pos {
            sphere::set_position(save, c, n)?;
        }
        for (&n, &t) in &self.types {
            sphere::set_node_type(save, n, t)?;
        }
        self.act.clear();
        self.pos.clear();
        self.types.clear();
        Ok(any)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Unlock,
    Assign,
    Links,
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
    mode: Mode,
    pub pending: Pending,
    /// First end of a link being edited.
    link_from: Option<usize>,
    /// Which grid's map is loaded below.
    loaded: Option<Grid>,
    grid_map: Map,
    /// save node number -> map node index
    map: BTreeMap<usize, usize>,
    msg: String,
    /// Save node to pan the map to on the next frame (set when a character, or a name in the node list, is picked).
    center_on: Option<usize>,
    /// Wheel events the map has acted on (shown in the Zoom tooltip, to help diagnose).
    wheel_events: u32,
    /// Set by the main window each frame: there are edits (in the save or staged) not yet on disk.
    pub unsaved: bool,
    /// Set here when Save all (or Ctrl+S) wants the main window to save the file.
    pub save_requested: bool,
    /// The main window's report of the last save, shown in the bottom bar.
    pub save_msg: String,
    /// The last save asked for here didn't reach the disk, so `save_msg` says why.
    pub save_failed: bool,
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
            mode: Mode::Unlock,
            pending: Pending::default(),
            link_from: None,
            loaded: None,
            grid_map: Map::default(),
            map: BTreeMap::new(),
            msg: String::new(),
            wheel_events: 0,
            center_on: None,
            unsaved: false,
            save_requested: false,
            save_msg: String::new(),
            save_failed: false,
        }
    }
}

/// Where a grid's node assignments and map edits are kept.
pub fn map_path(grid: Grid) -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ffx-save-editor").join(format!("sphere_map_{}.txt", grid.name().to_lowercase()))
}

impl State {
    /// Load the map for `grid` if a different one (or none) is loaded.
    fn ensure_map(&mut self, grid: Grid) {
        if self.loaded == Some(grid) {
            return;
        }
        self.loaded = Some(grid);
        self.pan = Vec2::new(8.0, 8.0);
        self.pending = Pending::default();
        self.map.clear();
        self.msg.clear();
        self.link_from = None;
        self.node = self.node.min(grid.node_count() - 1);
        let Some(text) = map_text(grid) else {
            self.grid_map = Map::default();
            return;
        };
        self.grid_map = Map::parse(text);
        if self.grid_map.indexed {
            // Exact layout from the game: map node i is save node i. No user file is needed.
            self.mode = Mode::Unlock;
            for (i, (_, k)) in self.grid_map.nodes.iter().enumerate().take(NODE_SLOTS) {
                if *k != Kind::None {
                    self.map.insert(i, i);
                }
            }
            return;
        }
        let Ok(t) = std::fs::read_to_string(map_path(grid)) else { return };
        let m = &mut self.grid_map;
        // Added nodes first, so the assignment lines can refer to them. "add" lines are from the
        // first version, in source picture pixels; "addm" lines are in map units.
        for l in t.lines() {
            let v: Vec<&str> = l.split_whitespace().collect();
            let f = |i: usize| v.get(i).and_then(|x| x.parse::<f32>().ok());
            let at = match (v.first().copied(), f(1), f(2)) {
                (Some("add"), Some(x), Some(y)) => (Vec2::new(x, y) - m.origin) * m.scale,
                (Some("addm"), Some(x), Some(y)) => Vec2::new(x, y),
                _ => continue,
            };
            m.nodes.push((at.to_pos2(), Kind::Unknown));
            m.added += 1;
        }
        for l in t.lines().filter(|l| !l.starts_with('#')) {
            let v: Vec<&str> = l.split_whitespace().collect();
            let n = |i: usize| v.get(i).and_then(|x| x.parse::<usize>().ok());
            match (v.first().copied(), n(1), n(2)) {
                (Some("link"), Some(a), Some(b)) if a < m.nodes.len() && b < m.nodes.len() => {
                    m.user_links.insert((a.min(b), a.max(b)));
                }
                (Some("unlink"), Some(a), Some(b)) => {
                    m.removed_links.insert((a.min(b), a.max(b)));
                }
                _ => {
                    if let (Some(a), Some(b), None) = (v.first().and_then(|x| x.parse::<usize>().ok()), n(1), v.get(2)) {
                        if a < NODE_SLOTS && b < m.nodes.len() {
                            self.map.insert(a, b);
                        }
                    }
                }
            }
        }
    }

    fn save_map(&mut self) {
        let Some(grid) = self.loaded else { return };
        let p = map_path(grid);
        let m = &self.grid_map;
        let first_added = m.nodes.len() - m.added;
        let mut out = format!(
            "# {} grid.\n\
             # \"N M\" lines: save node number N is map node M (node lines of {}_map.txt, in order).\n\
             # \"addm x y\": nodes added by hand, numbered from {first_added} in the order listed.\n\
             # \"link a b\" / \"unlink a b\": links added or removed by hand.\n",
            grid.name(),
            grid.name().to_lowercase()
        );
        for (pos, _) in &m.nodes[first_added..] {
            out.push_str(&format!("addm {:.1} {:.1}\n", pos.x, pos.y));
        }
        for (a, b) in &m.user_links {
            out.push_str(&format!("link {a} {b}\n"));
        }
        for (a, b) in &m.removed_links {
            out.push_str(&format!("unlink {a} {b}\n"));
        }
        for (n, c) in &self.map {
            out.push_str(&format!("{n} {c}\n"));
        }
        let r = p.parent().map(std::fs::create_dir_all).transpose().and_then(|_| std::fs::write(&p, out));
        if let Err(e) = r {
            self.msg = format!("Could not save the node map to {}: {e}", p.display());
        }
    }

    fn circle_of(&self, node: usize) -> Option<usize> {
        self.map.get(&node).copied()
    }

    fn node_of(&self, circle: usize) -> Option<usize> {
        self.map.iter().find(|(_, c)| **c == circle).map(|(n, _)| *n)
    }

    /// Put the current node on map node `ci` and move on to the next unplaced node.
    fn assign(&mut self, ci: usize, grid: Grid) {
        self.map.retain(|_, c| *c != ci);
        self.map.insert(self.node, ci);
        self.save_map();
        if let Some(next) = (self.node + 1..grid.node_count()).find(|n| !self.map.contains_key(n)) {
            self.node = next;
        }
    }
}

fn node_name(t: u8) -> String {
    widgets::entry_label(tables::SPHERE_GRID_NODES, &[t])
}

/// Shown under the Save all button.
const SAVE_ALL_NOTE: &str = "Save all writes the whole file, so it also saves pending changes from the other tabs. Closing this window keeps pending grid changes until you save or discard them.";

/// Draw the window contents. Returns true if the save changed.
pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save) -> bool {
    let mut dirty = false;
    let grid = Grid::read(save).unwrap_or(Grid::Original);
    st.ensure_map(grid);
    st.pending.prune(save);
    let has_map = map_text(grid).is_some();

    egui::TopBottomPanel::top("sg_top").show_inside(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{} grid", grid.name())).strong().size(16.0).color(ACCENT));
            ui.label(RichText::new(format!("{} nodes", grid.node_count())).color(MUTED));
            ui.separator();
            ui.label("Character");
            for (i, n) in NAMES.iter().enumerate() {
                let r = ui
                    .selectable_value(&mut st.ch, i, RichText::new(*n).color(CHAR_COLORS[i]))
                    .on_hover_text("Select, and centre the map on the node this character stands on");
                if r.clicked() {
                    st.center_on = st.pending.position(save, i).map(|n| n as usize);
                }
            }
            ui.separator();
            ui.menu_button("Actions", |ui| dirty |= actions_menu(ui, st, save, grid));
        });
        if let Ok(e) = sphere::edition(save) {
            ui.label(RichText::new(&e.summary).small().color(MUTED));
            if let Some(w) = e.warning {
                ui.label(RichText::new(w).small().color(WARN));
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
            let has = n > 0;
            let ctrl_s = ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
            let save_tip = "Ctrl+S. The same as Save in the main window. A .bak of the original is kept the first time.";
            if ui.add_enabled(st.unsaved, egui::Button::new(RichText::new("Save all").strong())).on_hover_text(save_tip).clicked() || ctrl_s && st.unsaved {
                st.save_requested = true;
            }
            let discard_tip = "Forget the pending grid changes. Edits made in the other tabs or with the Actions menu are kept.";
            if ui.add_enabled(has, egui::Button::new("Discard")).on_hover_text(discard_tip).clicked() {
                st.pending = Pending::default();
                st.msg.clear();
            }
            ui.separator();
            if ui.button("Clean empty nodes").on_hover_text("Clear every character's bit on empty nodes, as the game leaves them. Waits for Save all. Links are left alone.").clicked() {
                let n = st.pending.clean_empty(save);
                st.msg = if n == 0 { "No empty node has a character bit set.".into() } else { format!("{n} bits on empty nodes will be cleared when you save.") };
            }
            if st.save_failed {
                ui.label(RichText::new(&st.save_msg).small().color(WARN));
            } else if !st.save_msg.is_empty() && !st.unsaved {
                ui.label(RichText::new(&st.save_msg).small().color(MUTED));
            }
            ui.separator();
            if has {
                let on = st.pending.act.values().filter(|v| **v).count();
                let off = st.pending.act.len() - on;
                ui.label(RichText::new(format!("{n} pending, not saved yet:")).color(cat::YELLOW));
                if on > 0 {
                    ui.label(RichText::new(format!("{on} will unlock")).color(Unlock::TurningOn.color()).strong());
                }
                if off > 0 {
                    ui.label(RichText::new(format!("{off} will lock")).color(Unlock::TurningOff.color()).strong());
                }
                for (&c, &n) in &st.pending.pos {
                    ui.label(RichText::new(format!("{} moves to node {n}", NAMES[c])).color(cat::PEACH));
                }
            } else {
                ui.label(RichText::new("No pending changes. Everything shown is what the save holds.").color(MUTED));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for u in [Unlock::TurningOff, Unlock::TurningOn, Unlock::On] {
                    ui.label(RichText::new(u.label()).small().color(u.color()));
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                    ring(ui.painter(), r.center(), 5.0, 2.0, u.color(), u != Unlock::On);
                }
            });
        });
        ui.label(RichText::new(SAVE_ALL_NOTE).color(MUTED));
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
        if has_map {
            map_view(ui, st, save, grid);
        } else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new(format!(
                        "No map for the {} grid.\nEdit nodes from the list on the right.",
                        grid.name()
                    ))
                    .color(MUTED),
                );
            });
        }
    });
    dirty
}

fn actions_menu(ui: &mut Ui, st: &mut State, save: &mut Save, grid: Grid) -> bool {
    let mut dirty = false;
    let ch = st.ch;
    let mut run = |ui: &mut Ui, label: &str, tip: &str, f: &mut dyn FnMut(&mut Save) -> Result<(), String>| {
        if ui.button(label).on_hover_text(tip).clicked() {
            dirty |= f(save).is_ok();
            ui.close_menu();
        }
    };
    ui.label(RichText::new(format!("{} only", NAMES[ch])).small().color(MUTED));
    run(ui, "Activate All Nodes", "Java 22: this character's bit on every stat and ability node", &mut |s| sphere::activate_all(s, ch));
    run(ui, "Deactivate All Nodes", "Java 23", &mut |s| sphere::deactivate_all(s, ch));
    ui.menu_button("Activate / Deactivate by type", |ui| {
        for (name, lo, hi) in CATEGORIES {
            ui.horizontal(|ui| {
                ui.label(name);
                run(ui, "On", "", &mut |s| sphere::set_category(s, Some(ch), lo, hi, true));
                run(ui, "Off", "", &mut |s| sphere::set_category(s, Some(ch), lo, hi, false));
            });
        }
    });
    run(ui, "Activate All Links", "Java 37", &mut |s| sphere::set_all_links(s, Some(ch), true));
    run(ui, "Deactivate All Links", "Java 38", &mut |s| sphere::set_all_links(s, Some(ch), false));
    ui.separator();
    ui.label(RichText::new("All characters").small().color(MUTED));
    run(ui, "Activate All Nodes (everyone)", "Java 15", &mut |s| sphere::activate_all_everyone(s));
    run(ui, "Deactivate All Nodes (everyone)", "Java 16", &mut |s| sphere::deactivate_all_everyone(s));
    run(ui, "Activate All Links (everyone)", "Java 35", &mut |s| sphere::set_all_links(s, None, true));
    ui.menu_button("Activate / Deactivate by type (everyone)", |ui| {
        for (name, lo, hi) in CATEGORIES {
            ui.horizontal(|ui| {
                ui.label(name);
                run(ui, "On", "Java type 1: activation byte 127", &mut |s| sphere::set_category(s, None, lo, hi, true));
                run(ui, "Off", "Java type 2: activation byte 0", &mut |s| sphere::set_category(s, None, lo, hi, false));
            });
        }
    });
    run(ui, "Deactivate All Links (everyone)", "Java 36", &mut |s| sphere::set_all_links(s, None, false));
    ui.separator();
    ui.label(RichText::new("Grid contents").small().color(MUTED));
    run(ui, "Max Sphere Grid", &format!("Java 19: fill non-ability nodes with +4 stats ({} grid counts)", grid.name()), &mut |s| sphere::max_sphere_grid(s));
    run(ui, "Maximize All Stat Nodes", "Java 17", &mut |s| sphere::maximize_stat_nodes(s));
    run(ui, "Minimize All Stat Nodes", "Java 33", &mut |s| sphere::minimize_stat_nodes(s));
    run(ui, "Delete All Nodes", "Java 11", &mut |s| sphere::delete_all_nodes(s));
    run(ui, "Delete All Non-Ability Nodes", "Java 12", &mut |s| sphere::delete_non_ability_nodes(s));
    run(ui, "Delete All Stat Nodes", "Java 14", &mut |s| sphere::delete_stat_nodes(s));
    run(ui, "Delete All Ability Nodes", "Java 32", &mut |s| sphere::delete_ability_nodes(s));
    run(ui, "Delete All Lock Nodes", "Java 13", &mut |s| sphere::delete_lock_nodes(s));
    ui.separator();
    ui.label(RichText::new("Scramble (shuffle types among their own nodes)").small().color(MUTED));
    for (label, (_, lo, hi)) in [("Scramble Stat Nodes", CATEGORIES[0]), ("Scramble Ability Nodes", CATEGORIES[1])] {
        let tip = format!(
            "Java Scramble: types {lo}..={hi} are shuffled among the nodes that already hold them. \
             Only node type bytes change; unlocks, links and positions stay. Like the other Actions it edits the loaded save at once; nothing reaches disk until you save."
        );
        run(ui, label, &tip, &mut |s| {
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
        "Locks are removed with a Key Sphere, which turns them into empty nodes, not by unlocking them."
    } else {
        "Empty nodes can't be unlocked. A bit the save already holds can be cleared."
    }
}

fn node_editor(ui: &mut Ui, st: &mut State, save: &mut Save, grid: Grid) -> bool {
    let mut dirty = false;
    let i = st.node;
    card(ui, &format!("Node {i}"), |ui| {
        let Ok(t) = sphere::node_type(save, i) else { return };
        let off = sphere::node_offset(i);
        ui.horizontal(|ui| {
            ui.label("Type");
            if let Some(e) = widgets::table_combo(ui, ("sg_type", i), tables::SPHERE_GRID_NODES, &[t], 200.0, &mut st.combo_filter, offset_tip(off, 1)) {
                dirty |= sphere::set_node_type(save, i, e.id()).is_ok();
            }
        });
        if sphere::is_lock(t) {
            ui.horizontal(|ui| {
                let staged = st.pending.unlocking(i);
                let label = if staged { "Keep the lock" } else { "Remove lock (Key Sphere)" };
                if ui.button(label).on_hover_text("Like using a Key Sphere in the game: the lock becomes an empty node. Waits for Save all. The activation bits stay as saved.").clicked() {
                    st.pending.toggle_lock(save, i);
                }
                if staged {
                    ui.label(RichText::new("Becomes an empty node when you save").small().color(Unlock::TurningOn.color()));
                }
            });
        }
        ui.label(RichText::new("Unlocked by (green = saved, teal = will unlock, red = will lock)").small().color(MUTED));
        ui.horizontal_wrapped(|ui| {
            for c in 0..PARTY {
                let on = st.pending.active(save, i, c);
                let u = st.pending.state(save, i, c);
                let mut v = on;
                let text = RichText::new(NAMES[c]).color(u.color());
                let text = if u == Unlock::TurningOff { text.strikethrough() } else { text };
                let tip = format!("{}: {}. {} bit {}", NAMES[c], u.label(), offset_tip(off + 1, 1), c);
                let can = st.pending.can_set(save, i, c);
                let tip = if can { tip } else { format!("{tip}\n{}", no_toggle_why(t)) };
                if ui.add_enabled(can, egui::Checkbox::new(&mut v, text)).on_hover_text(tip).on_disabled_hover_text(no_toggle_why(t)).changed() {
                    st.pending.set_active(save, i, c, v);
                }
            }
        });
        if i >= grid.node_count() {
            ui.label(RichText::new(format!("Beyond the {} grid's {} nodes.", grid.name(), grid.node_count())).small().color(WARN));
        }
        if map_text(grid).is_some() {
            ui.separator();
            match st.circle_of(i) {
                Some(_) if st.grid_map.indexed => {
                    ui.label(RichText::new("On the map at its place in the game's grid").color(OK));
                }
                Some(c) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("On the map (map node {c})")).color(OK));
                        if ui.small_button("Unassign").clicked() {
                            st.map.remove(&i);
                            st.save_map();
                        }
                    });
                }
                None if st.grid_map.indexed => {
                    ui.label(RichText::new("Not a node on this grid (unused slot)").color(MUTED));
                }
                None => {
                    ui.label(RichText::new("Not placed on the map yet").color(MUTED));
                }
            }
            if st.grid_map.indexed {
                ui.label(
                    RichText::new("Node positions and links come from the game's own grid data, so every node is already in place.")
                        .small()
                        .color(MUTED),
                );
                return;
            }
            ui.label(RichText::new("Map clicks").small().color(MUTED));
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut st.mode, Mode::Unlock, "Unlock / lock").on_hover_text(
                    "Click a node to unlock or lock it for the selected character. \
                     Nothing is written until you save. To move a character, type the node number under Standing on node.",
                );
                ui.selectable_value(&mut st.mode, Mode::Assign, "Place nodes").on_hover_text(
                    "Click a map node to make it this save node, then the next unplaced one is selected. \
                     Clicking an empty spot adds a node there.",
                );
                ui.selectable_value(&mut st.mode, Mode::Links, "Edit links")
                    .on_hover_text("Click two map nodes to add or remove the link between them");
            });
            ui.label(RichText::new(format!("Saved to {}", map_path(grid).display())).small().color(MUTED));
        }
    });
    dirty
}

fn positions_card(ui: &mut Ui, st: &mut State, save: &Save) {
    card(ui, "Standing on node", |ui| {
        egui::Grid::new("sg_pos").num_columns(2).show(ui, |ui| {
            for c in 0..PARTY {
                if let Some(v) = st.pending.position(save, c) {
                    let staged = st.pending.pos.contains_key(&c);
                    ui.label(RichText::new(if staged { format!("{}*", NAMES[c]) } else { NAMES[c].to_string() }).color(CHAR_COLORS[c]));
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
    card(ui, "Nodes", |ui| {
        ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text("Filter by number or type…").desired_width(f32::INFINITY));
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
                let placed = map_text(grid).is_none() || st.circle_of(i).is_some();
                let u = st.pending.state(save, i, st.ch);
                let unlocking = st.pending.unlocking(i);
                let mut rt = RichText::new(if unlocking { format!("{i:>3}  {name} → {}", node_name(sphere::EMPTY_NODE)) } else { format!("{i:>3}  {name}") });
                if unlocking {
                    rt = rt.color(Unlock::TurningOn.color());
                } else if u != Unlock::Off {
                    rt = rt.color(u.color());
                }
                if u == Unlock::TurningOff {
                    rt = rt.strikethrough();
                }
                if !placed {
                    rt = rt.italics();
                }
                ui.horizontal(|ui| {
                    // Light switch for the selected character: works on every node, placed on the
                    // map or not, with no check of position or reachability.
                    let mut v = on;
                    let tip = format!("Unlock / lock for {} (waits for Save all)", NAMES[st.ch]);
                    if sphere::is_lock(t) {
                        // For a lock the box is the Key Sphere: ticked = the lock will be removed.
                        let mut key = st.pending.unlocking(i);
                        if ui.checkbox(&mut key, "").on_hover_text("Remove this lock, like a Key Sphere (waits for Save all). It becomes an empty node.").changed() {
                            st.pending.toggle_lock(save, i);
                        }
                    } else if ui.add_enabled(st.pending.can_set(save, i, st.ch), egui::Checkbox::new(&mut v, "")).on_hover_text(tip).on_disabled_hover_text(no_toggle_why(t)).changed() {
                        st.pending.set_active(save, i, st.ch, v);
                    }
                    // The name never changes the save: it selects the node and shows it on the map.
                    let r = ui.selectable_label(st.node == i, rt);
                    let r = if st.circle_of(i).is_some() { r.on_hover_text("Show this node on the map") } else { r };
                    if r.clicked() {
                        st.node = i;
                        st.center_on = Some(i);
                    }
                });
            }
        });
        if map_text(grid).is_some() && !st.grid_map.indexed {
            ui.label(RichText::new(format!("{} of {} nodes placed on the map (italic = not placed). The boxes unlock / lock any node, placed or not.", st.map.len(), grid.node_count())).small().color(MUTED));
        }
    });
}

fn map_view(ui: &mut Ui, st: &mut State, save: &Save, grid: Grid) {
    let before = st.zoom;
    ui.horizontal(|ui| {
        ui.label("Zoom").on_hover_text(format!(
            "Mouse wheel over the map zooms toward the cursor; + and - keys and these buttons zoom too.\nWheel events seen by the map: {}",
            st.wheel_events
        ));
        if ui.small_button("-").on_hover_text("Zoom out (- key)").clicked() {
            st.zoom = (st.zoom / 1.25).clamp(MIN_ZOOM, MAX_ZOOM);
        }
        ui.add(egui::Slider::new(&mut st.zoom, MIN_ZOOM..=MAX_ZOOM).step_by(0.05));
        if ui.small_button("+").on_hover_text("Zoom in (+ key)").clicked() {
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
        if ui.button("Fit").on_hover_text("Fit the whole grid in the view").clicked() {
            st.zoom = 0.0; // fitted below, once the view size is known
        }
        let hint = match st.mode {
            Mode::Unlock => "Click a node to unlock / lock it for the selected character. Wheel: zoom. Right- or middle-drag: pan.",
            Mode::Assign => "Placing nodes: click a map node for the selected save node, or an empty spot to add one.",
            Mode::Links => "Editing links: click two nodes to add or remove the link between them.",
        };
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
        if let Some(&(pos, _)) = st.circle_of(n).and_then(|ci| st.grid_map.nodes.get(ci)) {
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
        // Links: the built-in ones, then the user's.
        let draw_link = |a: usize, b: usize, bend: f32| {
            let (Some(&(pa, _)), Some(&(pb, _))) = (m.nodes.get(a), m.nodes.get(b)) else { return };
            let (sa, sb) = (to_screen(pa), to_screen(pb));
            let d = sb - sa;
            let n = Vec2::new(-d.y, d.x) / d.length().max(1e-3);
            let ctrl = sa + d / 2.0 + n * 2.0 * bend * z;
            p.add(QuadraticBezierShape::from_points_stroke([sa, ctrl, sb], false, Color32::TRANSPARENT, link_stroke));
        };
        for &(a, b, bend) in &m.links {
            if !m.removed_links.contains(&(a, b)) {
                draw_link(a, b, bend);
            }
        }
        for &(a, b) in &m.user_links {
            draw_link(a, b, 0.0);
        }
        // Arcs: part of the circle around the centre node, the short way round.
        for &(a, b, c) in &m.arcs {
            let (Some(&(pa, _)), Some(&(pb, _)), Some(&(pc, _))) = (m.nodes.get(a), m.nodes.get(b), m.nodes.get(c)) else { continue };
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
        for (ci, &(pos, traced)) in m.nodes.iter().enumerate() {
            if traced == Kind::None {
                continue;
            }
            let c = to_screen(pos);
            if !view.expand(r * 3.0).contains(c) {
                continue;
            }
            if hover.is_some_and(|h| h.distance(c) <= r + 2.0) {
                hovered = Some(ci);
            }
            let save_node = st.node_of(ci);
            let (kind, glyph) = match save_node.and_then(|n| st.pending.node_type(save, n)) {
                Some(t) => Kind::of_type(t),
                None => (traced, String::new()),
            };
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
            if let Some(n) = save_node {
                // Saved state: solid ring. Pending change: dashed ring plus a +/- badge.
                let u = if st.pending.unlocking(n) { Unlock::TurningOn } else { st.pending.state(save, n, st.ch) };
                let w = (2.4 * z).max(1.5);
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
                    let t = sphere::node_type(save, n).unwrap_or(1);
                    p.text(c + Vec2::new(r + 3.0, 0.0), egui::Align2::LEFT_CENTER, node_name(t), FontId::proportional(10.0 * z), Color32::from_rgb(235, 200, 245));
                }
            } else if st.mode == Mode::Assign {
                p.circle_stroke(c, r + 2.0 * z, Stroke::new(1.0_f32, Color32::from_gray(150)));
            }
            if st.circle_of(st.node) == Some(ci) || st.link_from == Some(ci) {
                p.circle_stroke(c, r + 5.0 * z, Stroke::new(2.0_f32, ACCENT));
            }
        }
        // Character markers: a pin with the character's initial above the node they stand on
        // (pins side by side when several share a node), and for the selected character a thick
        // ring in their colour plus a name tag, so it's obvious where they are.
        let mut pins: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for ch in 0..PARTY {
            if let Some(ci) = st.pending.position(save, ch).and_then(|n| st.circle_of(n as usize)) {
                pins.entry(ci).or_default().push(ch);
            }
        }
        for (&ci, chars) in &pins {
            let Some(&(pos, _)) = m.nodes.get(ci) else { continue };
            let c = to_screen(pos);
            let pr = (6.0 * z).max(6.0);
            for (k, &ch) in chars.iter().enumerate() {
                let dx = (k as f32 - (chars.len() as f32 - 1.0) / 2.0) * (pr * 2.0 + 2.0);
                let pc = c + Vec2::new(dx, -(NODE_R * z + pr + 4.0));
                p.line_segment([pc + Vec2::new(0.0, pr), c - Vec2::new(0.0, NODE_R * z)], Stroke::new(1.5_f32, CHAR_COLORS[ch]));
                p.circle(pc, pr, CHAR_COLORS[ch], Stroke::new(1.5_f32, cat::CRUST));
                let initial: String = NAMES[ch].chars().take(1).collect();
                p.text(pc, egui::Align2::CENTER_CENTER, initial, FontId::proportional(pr * 1.3), cat::CRUST);
                if ch == st.ch {
                    p.circle_stroke(c, NODE_R * z + 6.0, Stroke::new(3.5_f32, CHAR_COLORS[ch]));
                    let tag = p.layout_no_wrap(format!("{} is here", NAMES[ch]), FontId::proportional(13.0), cat::CRUST);
                    let at = c + Vec2::new(NODE_R * z + 10.0, -tag.size().y / 2.0);
                    p.rect_filled(egui::Rect::from_min_size(at - Vec2::new(4.0, 2.0), tag.size() + Vec2::new(8.0, 4.0)), 4.0, CHAR_COLORS[ch]);
                    p.galley(at, tag, cat::CRUST);
                }
            }
        }
        // Hover: show the node's ID right away, next to the cursor.
        if let (Some(ci), Some(h)) = (hovered, hover) {
            let (title, sub) = match st.node_of(ci) {
                Some(n) => (format!("Node {n}"), format!("{}  ·  map node {ci}", node_name(sphere::node_type(save, n).unwrap_or(1)))),
                None if st.mode == Mode::Assign => (format!("Map node {ci}"), format!("click to place save node {} here", st.node)),
                None => (format!("Map node {ci}"), "not linked to a save node yet (Place nodes)".to_string()),
            };
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("sg_hover")));
            let g1 = painter.layout_no_wrap(title, FontId::proportional(15.0), cat::TEXT);
            let g2 = painter.layout_no_wrap(sub, FontId::proportional(11.5), cat::OVERLAY0.gamma_multiply(1.6));
            let w = g1.size().x.max(g2.size().x) + 16.0;
            let hgt = g1.size().y + g2.size().y + 12.0;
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
            painter.galley(at + Vec2::new(8.0, 6.0 + 15.0 * 1.25), g2, cat::TEXT);
        }
        if resp.clicked() {
            match (st.mode, hovered) {
                (Mode::Assign, Some(ci)) => st.assign(ci, grid),
                (Mode::Assign, None) => {
                    // A node the tracing missed: add one here.
                    if let Some(h) = resp.interact_pointer_pos() {
                        let at = ((h - rect.min) / z).to_pos2();
                        st.grid_map.nodes.push((at, Kind::Unknown));
                        st.grid_map.added += 1;
                        let ci = st.grid_map.nodes.len() - 1;
                        st.assign(ci, grid);
                    }
                }
                (Mode::Links, Some(ci)) => match st.link_from.take() {
                    Some(a) if a != ci => {
                        st.grid_map.toggle_link(a, ci);
                        st.save_map();
                    }
                    Some(_) => {}
                    None => st.link_from = Some(ci),
                },
                (Mode::Links, None) => st.link_from = None,
                (Mode::Unlock, Some(ci)) => match st.node_of(ci) {
                    Some(n) => {
                        st.node = n;
                        if st.pending.toggle_lock(save, n) {
                            st.msg = if st.pending.unlocking(n) { "Lock removed (like a Key Sphere): it becomes an empty node when you save." } else { "Lock put back." }.into();
                        } else if st.pending.can_set(save, n, st.ch) {
                            st.pending.toggle(save, n, st.ch);
                        } else {
                            st.msg = no_toggle_why(sphere::node_type(save, n).unwrap_or(sphere::EMPTY_NODE)).into();
                        }
                    }
                    None => st.msg = "That map node isn't linked to a save node yet: use Place nodes first.".into(),
                },
                (Mode::Unlock, None) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_are_the_games_own_layouts() {
        // (grid, layout rows, links incl. arcs, used nodes)
        for (g, rows, links, used) in [(Grid::Original, 828, 848, 828), (Grid::Standard, 860, 881, 860), (Grid::Expert, 828, 834, 805)] {
            let m = Map::parse(map_text(g).unwrap());
            assert!(m.indexed, "{g:?}");
            assert_eq!(m.nodes.len(), rows, "{g:?}");
            assert_eq!(m.links.len() + m.arcs.len(), links, "{g:?}");
            assert!(m.links.iter().all(|&(a, b, _)| a < rows && b < rows));
            assert!(m.arcs.iter().all(|&(a, b, c)| a < rows && b < rows && c < rows));
            let pts: Vec<Pos2> = m.nodes.iter().filter(|(_, k)| *k != Kind::None).map(|(p, _)| *p).collect();
            assert_eq!(pts.len(), used, "{g:?}");
            assert!(pts.iter().all(|p| p.x > 0.0 && p.y > 0.0 && p.x < m.size.x && p.y < m.size.y));
            // Icons never touch: at least 4 map units (4 px at zoom 1) between any two.
            for (a, pa) in pts.iter().enumerate() {
                for pb in &pts[a + 1..] {
                    assert!(pa.distance(*pb) >= 2.0 * NODE_R + 4.0, "{g:?}: nodes too close");
                }
            }
            // Every used slot is on the map as itself.
            let mut st = State::default();
            st.ensure_map(g);
            assert_eq!(st.map.len(), used);
            assert!(st.map.iter().all(|(n, c)| n == c));
        }
        // The Standard grid has as many links as the save has link bytes.
        assert_eq!(881, sphere::LINK_COUNT);
    }

    /// Clicking a filtered node's name centres the map on it and changes nothing; the tick box
    /// next to it stages the unlock and leaves the view alone.
    #[test]
    fn list_name_shows_the_node_and_tick_box_toggles_it() {
        let bytes = include_bytes!("../../ffx-core/tests/fixtures/ffx_012");
        let mut save = Save::from_bytes(&bytes[..25848]).unwrap();
        let before = save.buf.clone();
        let mut st = State::default();
        st.ensure_map(Grid::read(&save).unwrap());
        let n = (300..).find(|&i| st.circle_of(i).is_some() && st.pending.can_set(&save, i, 0) && !st.pending.active(&save, i, 0)).unwrap();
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
        let mid = st.pan + st.grid_map.nodes[st.circle_of(n).unwrap()].0.to_vec2() * st.zoom;
        let view = mid * 2.0;
        assert!(view.x > 600.0 && view.x < screen.width() && view.y > 600.0 && view.y < screen.height(), "node is not in the middle: {mid:?}");
        assert!(save.buf == before);
    }

    #[test]
    fn pending_changes_wait_for_save() {
        let bytes = include_bytes!("../../ffx-core/tests/fixtures/ffx_012");
        let mut save = Save::from_bytes(&bytes[..25848]).unwrap();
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
        // Only node 6's activation byte and Yuna's position changed.
        let diff: Vec<usize> = (0..save.buf.len()).filter(|&i| save.buf[i] != before[i]).collect();
        let pos = sphere::POSITIONS + 2;
        assert!(diff.iter().all(|&i| i == sphere::node_offset(n) + 1 || i == pos || i == pos + 1), "{diff:?}");
    }

    #[test]
    fn empty_nodes_cannot_be_toggled() {
        let bytes = include_bytes!("../../ffx-core/tests/fixtures/ffx_012");
        let save = Save::from_bytes(&bytes[..25848]).unwrap();
        let n = (0..sphere::NODE_SLOTS).find(|&i| sphere::node_type(&save, i).unwrap() == sphere::EMPTY_NODE).unwrap();
        let mut p = Pending::default();
        p.toggle(&save, n, 0);
        p.set_active(&save, n, 1, !sphere::activated(&save, n, 1).unwrap());
        assert!(p.is_empty());
        assert_eq!(p.active(&save, n, 0), sphere::activated(&save, n, 0).unwrap(), "shows the saved bit");
    }

    #[test]
    fn key_sphere_turns_a_lock_into_an_empty_node() {
        let bytes = include_bytes!("../../ffx-core/tests/fixtures/ffx_012");
        let mut save = Save::from_bytes(&bytes[..25848]).unwrap();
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
        let before = include_bytes!("../../ffx-core/tests/fixtures/keysphere_before");
        let after = include_bytes!("../../ffx-core/tests/fixtures/keysphere_after");
        let mut save = Save::from_bytes(&before[..25848]).unwrap();
        let game = Save::from_bytes(&after[..25848]).unwrap();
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
        let before = include_bytes!("../../ffx-core/tests/fixtures/keysphere_before");
        let mut save = Save::from_bytes(&before[..25848]).unwrap();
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

    #[test]
    fn link_edits_round_trip() {
        let mut m = Map::parse("size 100 100\nnode 10 10 10 empty\nnode 50 10 10 red\nnode 90 10 10 blue\nlink 0 1 0\n");
        assert!(m.has_link(1, 0));
        m.toggle_link(1, 0);
        assert!(!m.has_link(0, 1) && m.removed_links.contains(&(0, 1)));
        m.toggle_link(0, 1);
        assert!(m.has_link(0, 1) && m.removed_links.is_empty());
        m.toggle_link(2, 1);
        assert!(m.user_links.contains(&(1, 2)));
        m.toggle_link(1, 2);
        assert!(m.user_links.is_empty() && !m.has_link(1, 2));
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
