//! The sphere grid's map: drawing it, panning and zooming, clicks, and the right-click menu of a node.
//!
//! Every grid is drawn the same way, by the app itself: one background, one link style and one set
//! of node icons. The maps come from `sphere::map_text`: map node i is
//! save node i.

use crate::pending::Unlock;
use crate::sphere_window::{cat, contents, no_toggle_why, node_name, State, CHAR_COLORS, MENU_W, NAMES};
use crate::widgets::{self, ACCENT, MUTED};
use eframe::egui::{self, Color32, FontId, PointerButton, Pos2, RichText, Stroke, Ui, Vec2};
use ffx_core::edit;
use ffx_core::save::Save;
use ffx_core::sphere::{self, PARTY};
use ffx_core::trails;
use ffx_core::translate::{tr, tr_in, trn};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};

/// Shared look for every map (Catppuccin Mocha crust and surface).
const MAP_BG: Color32 = cat::CRUST;
const LINK: Color32 = cat::SURFACE2;
/// How far the mouse can move with the button down and still click, in points: the same on every display and at
/// every zoom. Beyond it the map pans.
pub const CLICK_ROOM: f32 = 12.0;
/// A click this near to a node's middle is always enough, however small the node is.
const NODE_REACH: f32 = 8.0;
pub const MIN_ZOOM: f32 = 0.25;
/// What the zoom buttons and the + and - keys multiply or divide the zoom by.
const ZOOM_STEP: f32 = 1.25;
pub const MAX_ZOOM: f32 = 4.0;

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
            _ if sphere::is_ability(t) => (Kind::Ability, ""),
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
pub struct Map {
    pub size: Vec2,
    /// By save node number; `None` for a slot the grid doesn't use.
    pub nodes: Vec<Option<Pos2>>,
    /// By their number in the save.
    pub links: Vec<Link>,
}

/// A link between two nodes. A curved one is an arc of the circle around a third node, the centre.
pub struct Link {
    ends: (usize, usize),
    centre: Option<usize>,
}

impl Map {
    pub fn parse(text: &str) -> Map {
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
    pub fn at(&self, node: usize) -> Option<Pos2> {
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

/// A mouse button held down on the map: a click so far, until the mouse has moved `CLICK_ROOM` away.
pub struct Press {
    button: PointerButton,
    /// What a click would act on. Empty once it is a drag, and moving back doesn't pick the node up again.
    node: Option<usize>,
    from: Pos2,
    /// Up to where the map was panned. `None` as long as it is a click.
    panned: Option<Pos2>,
}

pub struct Menu {
    pub node: usize,
    pub at: Pos2,
    /// Where it was drawn. A click anywhere else closes it.
    pub rect: Option<egui::Rect>,
}

/// The map, with the bar above it.
pub fn show(ui: &mut Ui, st: &mut State, save: &Save) {
    let before = st.zoom;
    let fit = zoom_bar(ui, st);
    // The view: a fixed area the map is panned and zoomed inside.
    let (view, resp) = ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
    let size = st.grid_map.size;
    if fit {
        st.zoom = (view.width() / size.x).min(view.height() / size.y).clamp(MIN_ZOOM, MAX_ZOOM);
        st.pan = (view.size() - size * st.zoom) / 2.0;
    } else if st.zoom != before {
        // Zoom about the middle of the view.
        let mid = view.size() / 2.0;
        st.pan = mid - (mid - st.pan) * (st.zoom / before);
    }
    if resp.dragged_by(PointerButton::Middle) {
        st.pan += resp.drag_delta();
    }
    st.view = view;
    let clicked = mouse_buttons(ui, st);
    wheel(ui, st);
    // Centre on a node picked from the list, or on a character's node after they were picked at the
    // top (zoomed in enough to see it).
    if let Some(pos) = st.center_on.take().and_then(|n| st.grid_map.at(n)) {
        st.zoom = st.zoom.max(1.0);
        st.pan = view.size() / 2.0 - pos.to_vec2() * st.zoom;
    }
    // Keep at least a corner of the map on screen.
    let keep = 120.0;
    st.pan.x = st.pan.x.clamp(keep - size.x * st.zoom, view.width() - keep);
    st.pan.y = st.pan.y.clamp(keep - size.y * st.zoom, view.height() - keep);

    let shown = st.pending.shown(save);
    let mouse = resp.hover_pos();
    // With a button down, only what it would click.
    let hovered = match &st.press {
        Some(press) => press.node,
        None => mouse.filter(|_| st.menu.is_none()).and_then(|at| st.node_at(at)),
    };
    let drawing = Drawing { p: ui.painter_at(view), st, save, shown: &shown, z: st.zoom, r: NODE_R * st.zoom, hovered, stopped_at: st.pending.stopped_at(&shown, st.ch) };
    drawing.draw();
    if let (Some(node), Some(mouse)) = (hovered, mouse) {
        drawing.hover_note(ui, node, mouse);
    }
    if let Some(node) = clicked {
        click(st, save, node);
    }
    node_menu(ui, st, save);
}

/// The zoom controls. Returns whether to fit the grid in the view.
fn zoom_bar(ui: &mut Ui, st: &mut State) -> bool {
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
            let pressed = |keys: &[egui::Key]| ui.input(|i| keys.iter().any(|&k| i.key_pressed(k)));
            if pressed(&[egui::Key::Plus, egui::Key::Equals]) {
                st.zoom_by(ZOOM_STEP);
            }
            if pressed(&[egui::Key::Minus]) {
                st.zoom_by(1.0 / ZOOM_STEP);
            }
        }
        let fit = ui.button(tr("Fit")).on_hover_text(tr("Fit the whole grid in the view")).clicked();
        let hint = tr("Click a node to unlock / lock it for the selected character. Right-click it for more. Drag: pan. Wheel: zoom.");
        ui.label(RichText::new(hint).small().color(MUTED));
        fit
    })
    .inner
}

/// The mouse wheel zooms toward the cursor.
///
/// This reads the raw wheel events instead of egui's smoothed scroll delta: they arrive whatever the platform sends (lines
/// from a wheel on X11/Wayland/Windows, points from a touchpad), with no smoothing that needs extra repaints, and Shift or
/// Ctrl don't divert them. The pointer is tested against the view directly, so a tooltip or the hover label can't swallow
/// the wheel.
fn wheel(ui: &Ui, st: &mut State) {
    let Some(mouse) = ui.input(|i| i.pointer.latest_pos()).filter(|p| st.view.contains(*p)) else { return };
    let (mut steps, mut pinch) = (0.0_f32, 1.0_f32);
    ui.input(|i| {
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
    });
    if steps == 0.0 && pinch == 1.0 {
        return;
    }
    st.wheel_events += 1;
    let old = st.zoom;
    st.zoom_by(1.15f32.powf(steps) * pinch);
    let at = mouse - st.view.min;
    st.pan = at - (at - st.pan) * (st.zoom / old);
    // Keep the map view from also scrolling anything else, and draw the result now.
    ui.input_mut(|i| {
        i.smooth_scroll_delta = Vec2::ZERO;
        i.raw_scroll_delta = Vec2::ZERO;
    });
    ui.ctx().request_repaint();
}

/// A left click on a node: a Key Sphere for a lock, and a switch for the selected character on the others.
fn click(st: &mut State, save: &Save, node: usize) {
    st.node = node;
    if st.pending.toggle_lock(save, node) {
        st.msg = if st.pending.unlocking(node) { tr("Lock removed (like a Key Sphere): it becomes an empty node.") } else { tr("Lock put back.") }.into();
    } else if st.pending.can_set(save, node, st.ch) {
        st.pending.toggle(save, node, st.ch);
    } else {
        st.msg = no_toggle_why(st.pending.node_type(save, node).unwrap_or(sphere::EMPTY_NODE)).into();
    }
}

/// What it takes to draw the map.
struct Drawing<'a> {
    p: egui::Painter,
    st: &'a State,
    save: &'a Save,
    /// The save with the pending changes.
    shown: &'a Save,
    /// The zoom, and how large it makes a node's radius.
    z: f32,
    r: f32,
    hovered: Option<usize>,
    /// The lock where the selected character's walk waits.
    stopped_at: Option<usize>,
}

impl Drawing<'_> {
    fn draw(&self) {
        let view = self.st.view;
        self.p.rect_filled(view, 0.0, cat::BASE);
        self.p.rect_filled(egui::Rect::from_min_size(view.min + self.st.pan, self.st.grid_map.size * self.z), 6.0, MAP_BG);
        self.links();
        for n in 0..self.st.grid_map.nodes.len() {
            if let Some(at) = self.at(n).filter(|&at| view.expand(self.r * 3.0).contains(at)) {
                self.node(n, at);
            }
        }
        self.pins();
    }

    fn to_screen(&self, on_map: Pos2) -> Pos2 {
        self.st.view.min + self.st.pan + on_map.to_vec2() * self.z
    }

    /// Where a node is on the screen, if this grid uses it.
    fn at(&self, node: usize) -> Option<Pos2> {
        self.st.grid_map.at(node).map(|at| self.to_screen(at))
    }

    /// The selected character's color.
    fn color(&self) -> Color32 {
        CHAR_COLORS[self.st.ch]
    }

    /// The links, and over them the trails of those who walked along them, each in their own color. The selected character's
    /// is the wide one, dashed while it waits for a save.
    fn links(&self) {
        let Drawing { ref p, st, z, .. } = *self;
        let line = |link: &Link, aside: f32| st.grid_map.line(link, aside, z).map(|l| l.into_iter().map(|q| self.to_screen(q)).collect::<Vec<_>>());
        let has = |s: &Save, l: usize, ch: usize| sphere::travelled(s, l, ch) == Ok(true);
        let thin = (2.2 * z).max(1.0);
        let wide = Stroke::new((4.2 * z).max(2.0), self.color());
        // Shorter ones can't be told apart when the map is small, and take long to draw.
        let dash = (6.0 * z).max(6.0);
        for (l, link) in st.grid_map.links.iter().enumerate() {
            let Some(middle) = line(link, 0.0) else { continue };
            if !p.clip_rect().expand(20.0).intersects(egui::Rect::from_points(&middle)) {
                continue;
            }
            p.add(egui::Shape::line(middle.clone(), Stroke::new(thin, LINK)));
            if z >= 0.6 {
                // The others side by side along the link, always in the same place.
                for ch in (0..PARTY).filter(|&ch| ch != st.ch && has(self.shown, l, ch)) {
                    let aside = [-7.0, -5.4, -3.8, 3.8, 5.4, 7.0][if ch > st.ch { ch - 1 } else { ch }];
                    p.extend(line(link, aside).map(|l| egui::Shape::line(l, Stroke::new(1.1 * z, CHAR_COLORS[ch].gamma_multiply(0.7)))));
                }
            }
            match (has(self.save, l, st.ch), has(self.shown, l, st.ch)) {
                (true, true) => _ = p.add(egui::Shape::line(middle, wide)),
                (false, true) => p.extend(egui::Shape::dashed_line(&middle, wide, dash, dash * 0.7)),
                (true, false) => p.extend(egui::Shape::dashed_line(&middle, Stroke::new(thin, Unlock::TurningOff.color()), dash, dash)),
                (false, false) => {
                    let Some((way, opens)) = &st.preview else { continue };
                    if let Some(i) = way.links.iter().position(|&x| x == l) {
                        // Fainter past a lock that stays closed.
                        let color = wide.color.gamma_multiply(if *opens || i < way.open { 0.6 } else { 0.25 });
                        p.add(egui::Shape::line(middle, Stroke::new(wide.width, color)));
                    }
                }
            }
        }
    }

    /// One node, at one size and in one style whatever is on it.
    fn node(&self, n: usize, c: Pos2) {
        let Drawing { ref p, st, save, z, r, .. } = *self;
        let t = st.pending.node_type(save, n).unwrap_or(sphere::EMPTY_NODE);
        let (kind, glyph) = Kind::of_type(t);
        if self.stopped_at == Some(n) || st.preview.as_ref().is_some_and(|w| w.0.locks.contains(&n)) {
            // A glowing disc behind it, which nothing else on the map has.
            p.circle(c, r + 9.0 * z, self.color().gamma_multiply(0.45), Stroke::new((3.0 * z).max(2.0), self.color()));
        }
        p.circle(c, r, kind.fill(), Stroke::new((1.4 * z).max(1.0), kind.rim()));
        if r >= 6.0 {
            if kind == Kind::Ability {
                // A white diamond, drawn because the UI font has none.
                let d = r * 0.5;
                let pts = vec![c + Vec2::new(0.0, -d), c + Vec2::new(d, 0.0), c + Vec2::new(0.0, d), c + Vec2::new(-d, 0.0)];
                p.add(egui::Shape::convex_polygon(pts, Color32::TRANSPARENT, Stroke::new((1.5 * z).max(1.0), Color32::WHITE)));
            } else if !glyph.is_empty() {
                let col = if kind == Kind::Yellow { Color32::from_rgb(40, 30, 0) } else { Color32::WHITE };
                let size = if glyph.chars().count() > 1 { r * 0.95 } else { r * 1.25 };
                p.text(c, egui::Align2::CENTER_CENTER, &glyph, FontId::proportional(size), col);
            }
        }
        self.state(n, c);
        // Other characters who have this node: small dots around the rim.
        if z >= 0.6 {
            for o in (0..PARTY).filter(|&o| o != st.ch && st.pending.active(save, n, o)) {
                let a = TAU * o as f32 / PARTY as f32 - PI / 2.0;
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
        if self.hovered == Some(n) {
            let (fill, width) = if st.press.is_some() { (60, 3.0_f32) } else { (0, 1.5) };
            p.circle(c, r + 2.0, Color32::from_white_alpha(fill), Stroke::new(width, Color32::WHITE));
        }
    }

    /// Whether the selected character has a node. In the save: a solid ring. A pending change: a dashed ring plus a +/- badge.
    fn state(&self, n: usize, c: Pos2) {
        let Drawing { ref p, st, z, r, .. } = *self;
        let unlocking = st.pending.unlocking(n);
        let u = if unlocking { Unlock::TurningOn } else { st.pending.state(self.save, n, st.ch) };
        let w = (2.4 * z).max(1.5);
        if st.pending.new_type(n).is_some() && !u.pending() {
            ring(p, c, r + 6.0 * z, w, cat::YELLOW, true);
        }
        if u == Unlock::Off {
            return;
        }
        // The light around a node they have.
        if u != Unlock::TurningOff && !unlocking {
            p.circle_stroke(c, r + 5.0 * z, Stroke::new((4.0 * z).max(2.0), self.color().linear_multiply(0.45)));
        }
        if u == Unlock::On {
            return ring(p, c, r + 2.4 * z, w, u.color(), false);
        }
        ring(p, c, r + 2.8 * z, w, u.color(), true);
        let badge = c + Vec2::new(r * 0.85, -r * 0.85);
        let badge_r = (4.5 * z).max(3.5);
        p.circle(badge, badge_r, cat::BASE, Stroke::new(1.2_f32, u.color()));
        let sign = if u == Unlock::TurningOn { "+" } else { "-" };
        p.text(badge, egui::Align2::CENTER_CENTER, sign, FontId::monospace(badge_r * 1.7), u.color());
    }

    /// Where everyone stands: a pin with the character's initial above the node (side by side when several share a node),
    /// and for the selected character a thick ring in their colour plus a name tag, so it's obvious where they are.
    fn pins(&self) {
        let Drawing { ref p, r, .. } = *self;
        let mut pins: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for ch in 0..PARTY {
            if let Some(n) = self.st.pending.position(self.save, ch) {
                pins.entry(n as usize).or_default().push(ch);
            }
        }
        for (n, chars) in pins {
            let Some(c) = self.at(n) else { continue };
            let pr = (6.0 * self.z).max(6.0);
            for (k, &ch) in chars.iter().enumerate() {
                let dx = (k as f32 - (chars.len() as f32 - 1.0) / 2.0) * (pr * 2.0 + 2.0);
                let pin = c + Vec2::new(dx, -(r + pr + 4.0));
                p.line_segment([pin + Vec2::new(0.0, pr), c - Vec2::new(0.0, r)], Stroke::new(1.5_f32, CHAR_COLORS[ch]));
                p.circle(pin, pr, CHAR_COLORS[ch], Stroke::new(1.5_f32, cat::CRUST));
                let initial: String = tr(NAMES[ch]).chars().take(1).collect();
                p.text(pin, egui::Align2::CENTER_CENTER, initial, FontId::proportional(pr * 1.3), cat::CRUST);
                if ch == self.st.ch {
                    p.circle_stroke(c, r + 6.0, Stroke::new(3.5_f32, CHAR_COLORS[ch]));
                    let tag = p.layout_no_wrap(tr!("{who} is here", who = tr(NAMES[ch])), FontId::proportional(widgets::NORMAL), cat::CRUST);
                    let at = c + Vec2::new(r + 10.0, -tag.size().y / 2.0);
                    p.rect_filled(egui::Rect::from_min_size(at - Vec2::new(4.0, 2.0), tag.size() + Vec2::new(8.0, 4.0)), 4.0, CHAR_COLORS[ch]);
                    p.galley(at, tag, cat::CRUST);
                }
            }
        }
    }

    /// What the node under the mouse is, right away and next to the cursor.
    fn hover_note(&self, ui: &Ui, n: usize, mouse: Pos2) {
        let name = node_name(sphere::node_type(self.save, n).unwrap_or(sphere::EMPTY_NODE));
        let name = self.st.pending.new_type(n).map_or(name.clone(), |new| format!("{name} ➡ {}", node_name(new)));
        let mut sub = tr!("{name}  ·  map node {n}", name, n);
        if self.stopped_at == Some(n) {
            sub = format!("{sub}\n{}", tr!("The path to {who} stops here. Click to open the lock.", who = tr(NAMES[self.st.ch])));
        }
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("sg_hover")));
        let title = p.layout_no_wrap(tr!("Node {n}", n), FontId::proportional(widgets::NORMAL), cat::TEXT);
        let sub = p.layout_no_wrap(sub, FontId::proportional(widgets::SMALL), cat::OVERLAY0.gamma_multiply(1.6));
        let title_h = title.size().y;
        let size = Vec2::new(title.size().x.max(sub.size().x) + 16.0, title_h + sub.size().y + 12.0);
        // Below and to the right, or on the other side where that runs out of the map.
        let mut at = mouse + Vec2::new(16.0, 14.0);
        if at.x + size.x > self.st.view.max.x {
            at.x = mouse.x - 16.0 - size.x;
        }
        if at.y + size.y > self.st.view.max.y {
            at.y = mouse.y - 14.0 - size.y;
        }
        p.rect(egui::Rect::from_min_size(at, size), 6.0, cat::CRUST, Stroke::new(1.0_f32, cat::SURFACE2), egui::StrokeKind::Inside);
        p.galley(at + Vec2::new(8.0, 6.0), title, cat::TEXT);
        p.galley(at + Vec2::new(8.0, 6.0 + title_h), sub, cat::TEXT);
    }
}

/// A ring, solid or dashed (dashed marks a pending change).
pub fn ring(p: &egui::Painter, c: Pos2, r: f32, w: f32, col: Color32, dashed: bool) {
    if !dashed {
        p.circle_stroke(c, r, Stroke::new(w, col));
        return;
    }
    // One straight piece per dash: a full grid has hundreds of rings, and pieces this short look round.
    let at = |turn: f32| c + Vec2::angled(TAU * turn) * r;
    p.extend((0..12).map(|k| egui::Shape::line_segment([at(k as f32 / 12.0), at((k as f32 + 0.6) / 12.0)], Stroke::new(w, col))));
}

impl State {
    fn zoom_by(&mut self, factor: f32) {
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// The node at a place on the screen, with some room around it.
    pub fn node_at(&self, at: Pos2) -> Option<usize> {
        let on_map = (at - self.view.min - self.pan) / self.zoom;
        self.grid_map.nearest(on_map.to_pos2(), (NODE_R * self.zoom + 2.0).max(NODE_REACH) / self.zoom)
    }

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
            ui.label(RichText::new(tr!("Node {n}", n = node)).color(ACCENT));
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

#[cfg(test)]
mod tests {
    use super::*;
    use ffx_core::sphere::Grid;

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
}
