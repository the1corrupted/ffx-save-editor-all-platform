//! Every text the app shows has to go through a language pack. These tests run the whole app in a made-up language,
//! click and point at everything, and look for text that is still English.

use crate::write_tests::{frame_with_shapes, Folder, Target, NOT_CLICKED, SCREEN, VIEWS};
use crate::{details_window, fixtures, App, Tab};
use eframe::egui::{self, accesskit, pos2, vec2, Rect, Shape};
use ffx_core::save::Save;
use ffx_core::translate::tr;
use ffx_core::{edit, equipment, tables};
use std::collections::{BTreeSet, HashMap, HashSet};

const CLICKS: usize = 150;

/// The texts in a shape.
fn texts(shape: &Shape, out: &mut BTreeSet<String>) {
    match shape {
        Shape::Vec(list) => list.iter().for_each(|s| texts(s, out)),
        Shape::Text(t) => drop(out.insert(t.galley.text().to_string())),
        _ => {}
    }
}

/// A save with something of every kind to warn about.
fn odd_save() -> Save {
    let mut s = fixtures::save(fixtures::LATER);
    let strength = &edit::BASE_STATS[2];
    s.set_uint(edit::char_offset(22056, 5), 4, 1).unwrap();
    for ch in [0, 8] {
        edit::write_stat(&mut s, strength, ch, 255).unwrap();
    }
    edit::write_stat(&mut s, &edit::BASE_STATS[0], 1, 20_000).unwrap();
    s.set_uint(edit::char_offset(22085, 2), 1, 255).unwrap();
    let knight = tables::EQUIPMENT_APPEARANCE.iter().find(|e| e.name.contains("Knight Sword")).unwrap();
    let worn = equipment::list().into_iter().find(|e| equipment::Record::read(&s, e.record).is_ok_and(|r| r.occupied())).unwrap().record;
    equipment::set_appearance(&mut s, worn, knight).unwrap();
    let twice = tables::find_name(tables::AUTO_ABILITIES, "No Encounters").unwrap();
    for slot in [1, 3] {
        equipment::set_auto_ability(&mut s, worn, slot, twice).unwrap();
    }
    let slots = edit::inventory(&s).unwrap();
    let (have, free) = (slots.iter().position(|s| !s.is_empty()).unwrap(), slots.iter().position(|s| s.is_empty()).unwrap());
    s.set(edit::ITEM_CODES_OFFSET + 2 * free, &[slots[have].index, slots[have].kind]).unwrap();
    edit::set_slot_quantity(&mut s, free, 1).unwrap();
    s.set(ffx_core::blitzball::SLOTS, &[4]).unwrap();
    s.finalize(true);
    s
}

/// The app with one part of it on screen.
struct Crawl {
    ctx: egui::Context,
    app: App,
    seen: BTreeSet<String>,
}

impl Crawl {
    fn new() -> Crawl {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        // Hover texts come up at once.
        ctx.style_mut(|s| s.interaction.tooltip_delay = 0.0);
        Crawl { ctx, app: App::empty(), seen: Default::default() }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> Vec<Target> {
        let (targets, shapes) = frame_with_shapes(&self.ctx, &mut self.app, events);
        shapes.iter().for_each(|s| texts(&s.shape, &mut self.seen));
        targets
    }

    /// Point at something until its hover text is there.
    fn point(&mut self, pos: egui::Pos2) {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        (0..3).for_each(|_| drop(self.frame(vec![])));
    }

    fn click(&mut self, pos: egui::Pos2) -> Vec<Target> {
        self.point(pos);
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![button(true), button(false)]);
        if self.ctx.wants_keyboard_input() {
            let enter = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
            self.frame(vec![egui::Event::Text("7".into()), enter(true), enter(false)]);
        }
        self.frame(vec![]);
        self.frame(vec![])
    }

    /// Click whatever was clicked least, apart from what writes a file or leads elsewhere.
    fn click_around(&mut self, behind: &[Target], clicks: usize) {
        let place = |t: &Target| format!("{} {:?}", t.label, t.rect);
        let behind: HashSet<String> = behind.iter().map(place).collect();
        let start = |t: &str| t.split(['(', '⏷']).next().unwrap_or_default().trim().to_string();
        let leave: HashSet<String> = NOT_CLICKED.iter().chain(&VIEWS).map(|t| start(tr(&start(t)))).collect();
        let mut done: HashMap<accesskit::NodeId, usize> = HashMap::new();
        let mut names: HashMap<String, usize> = HashMap::new();
        let mut shown = self.frame(vec![]);
        for _ in 0..clicks {
            let writes: Vec<Rect> = shown.iter().filter(|t| leave.contains(&start(&t.label))).map(|t| t.rect.expand(8.0)).collect();
            let open = |t: &&Target| !behind.contains(&place(t)) && !leave.contains(&start(&t.label)) && !writes.iter().any(|r| r.contains(t.rect.center()));
            let count = |t: &&Target| (names.get(&t.label).copied().unwrap_or(0), done.get(&t.id).copied().unwrap_or(0));
            let Some((id, label, at)) = shown.iter().filter(open).min_by_key(count).map(|t| (t.id, t.label.clone(), t.rect.center())) else { break };
            *done.entry(id).or_default() += 1;
            // What has no label is a field or a list, each different.
            if !label.is_empty() {
                *names.entry(label).or_default() += 1;
            }
            shown = self.click(at);
        }
    }

    /// Point at a net of places, for what shows a hover text but takes no click.
    fn sweep(&mut self) {
        for y in (8..SCREEN.height() as usize).step_by(28) {
            for x in (12..SCREEN.width() as usize).step_by(160) {
                self.frame(vec![egui::Event::PointerMoved(pos2(x as f32, y as f32))]);
            }
        }
    }
}

/// Every text the app shows while it is clicked through, except for its own notices, licence and Help guide.
fn everything_shown() -> BTreeSet<String> {
    let odd = odd_save();
    let folder = || Folder::new("translate", &[("ffx_012", fixtures::LATER), ("ffx_000", fixtures::EARLY), ("ffx_013", &odd.buf)]);
    let files = folder();
    let path = |name: &str| files.dir.join(name);
    type Open = fn(&mut App);
    let places: [(&str, bool, Open); 13] = [
        ("ffx_012", false, |a| a.tab = Tab::Characters),
        ("ffx_013", false, |a| a.tab = Tab::Characters),
        ("ffx_012", false, |a| (a.tab, a.chars.ch) = (Tab::Characters, 13)),
        ("ffx_013", false, |a| a.tab = Tab::Equipment),
        ("ffx_013", false, |a| a.tab = Tab::Items),
        ("ffx_012", false, |a| a.tab = Tab::Misc),
        ("ffx_012", true, |a| a.sphere.open = true),
        ("ffx_012", true, |a| a.blitz.open = true),
        ("ffx_000", true, |a| a.blitz.open = true),
        ("ffx_012", true, |a| a.chapter.toggle()),
        ("ffx_000", true, |a| a.chapter.toggle()),
        ("ffx_012", true, |a| a.details.open = true),
        ("ffx_012", true, |a| {
            let other = a.session.as_ref().unwrap().path.with_file_name("ffx_000");
            details_window::tests::compare_with(&mut a.details, &other);
        }),
    ];
    let one = &|i: usize| {
        let (file, window, open) = places[i];
        let mut c = Crawl::new();
        // The dialog about repeated items has its own turn below.
        c.app.open(&path(file));
        if let Some((s, _)) = c.app.suspect.take() {
            c.app.show_session(s);
        }
        c.app.warn_duplicates = false;
        c.frame(vec![]);
        let behind = c.frame(vec![]);
        open(&mut c.app);
        c.frame(vec![]);
        c.sweep();
        c.click_around(if window { &behind } else { &[] }, CLICKS);
        c.sweep();
        c.app.undo_names(&mut c.seen);
        c.seen
    };
    let mut seen: BTreeSet<String> = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..places.len()).map(|i| (i, scope.spawn(move || { let t = std::time::Instant::now(); let r = one(i); eprintln!("{i} {:?}", t.elapsed()); r }))).collect();
        runs.into_iter().flat_map(|(_, r)| r.join().unwrap()).collect()
    });

    // The first screen, and the questions.
    let mut c = Crawl::new();
    c.app.saves_folder = Some(files.dir.clone());
    c.sweep();
    c.frame(vec![]);
    c.click(SCREEN.center() + vec2(0.0, 30.0));
    c.app.open(&path("ffx_013"));
    c.app.suspect.take().into_iter().for_each(|(s, _)| c.app.show_session(s));
    c.app.warn_duplicates = true;
    (0..3).for_each(|_| drop(c.frame(vec![])));
    c.app.warn_duplicates = false;
    c.app.confirm_close = true;
    c.frame(vec![]);
    c.frame(vec![]);
    c.app.confirm_close = false;
    c.app.pending_open = Some(path("ffx_012"));
    c.frame(vec![]);
    c.frame(vec![]);
    c.app.pending_open = None;
    // The list of warnings, and what each button does.
    let menu = |c: &mut Crawl| {
        let at = c.frame(vec![]).iter().find(|t| t.label == "⚠ ⏷").map(|t| t.rect.center());
        at.map(|at| c.click(at))
    };
    while let Some(shown) = menu(&mut c) {
        let behind = c.app.tab;
        shown.iter().filter(|t| t.rect.left() > 900.0).for_each(|t| c.point(t.rect.center()));
        let fix = shown.iter().filter(|t| t.label == tr("Fix") || t.label == tr("Combine")).map(|t| t.rect.center()).next();
        let Some(fix) = fix else { break };
        c.click(fix);
        c.app.tab = behind;
        c.seen.insert(c.app.status.clone());
        c.point(pos2(10.0, 900.0));
        c.click(pos2(10.0, 900.0));
    }
    seen.append(&mut c.seen);
    seen
}

impl App {
    /// The names of the steps to undo, which show one at a time.
    fn undo_names(&mut self, seen: &mut BTreeSet<String>) {
        while let Some(name) = self.history.next(crate::history::Move::Undo).cloned() {
            seen.extend([name.title, name.detail, self.status.clone()]);
            self.go(crate::history::Move::Undo);
        }
    }
}

#[test]
fn dump() {
    let seen = everything_shown();
    let list: Vec<_> = seen.iter().map(|s| format!("{s:?}")).collect();
    std::fs::write(std::env::var("DUMP").unwrap(), list.join("\n")).unwrap();
}
