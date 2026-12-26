//! Tests of `ffx-gui/src/sphere_window.rs`.

use super::*;
use crate::tests::fixtures;
use crate::pending::tests::free_node;
use crate::sphere_map::{CLICK_ROOM, MAX_ZOOM, MIN_ZOOM};
use eframe::egui::{PointerButton, Pos2};
use std::collections::BTreeMap;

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
            egui::CentralPanel::default().show(ctx, |ui| show(ui, st, save));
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
        let before = save.buf.clone();
        self.shapes = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| show(ui, st, save));
        }).shapes;
        assert!(self.save.buf == before, "the map changed the save itself");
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
        s.frame(vec![egui::Event::Text("ultim".into())]);
        s.frame(vec![]);
        assert_eq!(s.text("Ultima").is_some(), any);
        s.frame(vec![egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        s.frame(vec![]);
        s.click_text("Advanced Override");
    }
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
