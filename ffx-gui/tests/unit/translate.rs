//! Every text the app shows has to go through a language pack. These tests run the whole app in a made-up language,
//! click and point at everything, and look for text that is still English.

use crate::tests::write::{frame_with_shapes, Folder, Target, NOT_CLICKED, SCREEN, VIEWS};
use crate::misc_tab::Page;
use crate::tests::fixtures;
use crate::{details_window, App, Tab};
use eframe::egui::{self, accesskit, pos2, vec2, Rect, Shape};
use ffx_core::save::Save;
use ffx_core::translate::{self, tr, Pack};
use ffx_core::{edit, equipment, tables};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write;

/// How often to click in each place, and how far apart to point. A debug build draws slowly, so it takes a shorter look
/// than `cargo test --release`.
const CLICKS: usize = if cfg!(debug_assertions) { 40 } else { 150 };
const STEP: usize = if cfg!(debug_assertions) { 50 } else { 28 };

const PLAIN: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const ACCENTED: &str = "ÄßÇÐËƑĠĤÏĴĶĹΜÑÖÞΩŘŠŦÜѴŴЖŸŽäбçđëƒġĥïĵķĺмñöþωřšŧüνŵжÿž";

/// A text in the made-up language, which has the English words with no letter left as it was: "Šäνë {ñ} name" with a value.
fn made_up(text: &str) -> String {
    let mut value = false;
    let letter = |c: char| {
        value = c == '{' || value && c != '}';
        PLAIN.find(c).filter(|_| !value).and_then(|i| ACCENTED.chars().nth(i)).unwrap_or(c)
    };
    text.chars().map(letter).collect()
}

fn back(text: &str) -> String {
    text.chars().map(|c| ACCENTED.chars().position(|a| a == c).map_or(c, |i| PLAIN.as_bytes()[i] as char)).collect()
}

/// A pack for the made-up language, with every text of the templates.
fn made_up_pack() -> &'static Pack {
    let mut file = String::from("msgid \"\"\nmsgstr \"Plural-Forms: nplurals=2; plural=n != 1;\\n\"\n");
    for template in [include_str!("../../../languages/editor.pot"), include_str!("../../../languages/game.pot")] {
        for m in &translate::messages(template).unwrap()[1..] {
            if !m.context.is_empty() {
                writeln!(file, "msgctxt {:?}", m.context).unwrap();
            }
            writeln!(file, "msgid {:?}", m.text).unwrap();
            if m.plural.is_empty() {
                writeln!(file, "msgstr {:?}", made_up(&m.text)).unwrap();
            } else {
                writeln!(file, "msgid_plural {:?}\nmsgstr[0] {:?}\nmsgstr[1] {:?}", m.plural, made_up(&m.text), made_up(&m.plural)).unwrap();
            }
        }
    }
    let (pack, problems) = Pack::read(&[&file]).unwrap();
    assert!(problems.is_empty(), "{problems:#?}");
    Box::leak(Box::new(pack))
}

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
    let strength = &edit::STRENGTH;
    s.set_uint(edit::char_offset(22056, 5), 4, 1).unwrap();
    for ch in [0, 8] {
        edit::write_stat(&mut s, strength, ch, 255).unwrap();
    }
    edit::write_stat(&mut s, &edit::BASE_HP, 1, 20_000).unwrap();
    s.set_uint(edit::char_offset(22085, 2), 1, 255).unwrap();
    let knight = tables::EQUIPMENT_APPEARANCE.iter().find(|e| e.name.contains("Knight Sword")).unwrap();
    let worn = equipment::list().into_iter().find(|e| equipment::Record::read(&s, e.record).is_ok_and(|r| r.occupied())).unwrap().record;
    equipment::set_appearance(&mut s, worn, knight).unwrap();
    let twice = tables::find_name(tables::AUTO_ABILITIES, "No Encounters").unwrap();
    for slot in [1, 3] {
        equipment::set_auto_ability(&mut s, worn, slot, twice).unwrap();
    }
    equipment::set_critical(&mut s, worn, 50).unwrap();
    equipment::set_damage_formula(&mut s, worn, 17).unwrap();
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
        let start = |t: &str| back(t).split(['(', '⏷']).next().unwrap_or_default().trim().to_string();
        let leave: HashSet<String> = NOT_CLICKED.iter().chain(&VIEWS).map(|t| start(t)).collect();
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
        for y in (8..SCREEN.height() as usize).step_by(STEP) {
            for x in (12..SCREEN.width() as usize).step_by(160) {
                self.frame(vec![egui::Event::PointerMoved(pos2(x as f32, y as f32))]);
            }
        }
    }
}

/// Every text the app shows while it is clicked through, except for its own notices, licence and Help guide.
fn everything_shown(pack: &'static Pack) -> BTreeSet<String> {
    translate::set(Some(pack));
    let odd = odd_save();
    let folder = || Folder::new("translate", &[("ffx_012", fixtures::LATER), ("ffx_000", fixtures::EARLY), ("ffx_013", &odd.buf)]);
    let files = folder();
    let path = |name: &str| files.dir.join(name);
    type Open = fn(&mut App);
    let places: [(&str, bool, Open); 20] = [
        ("ffx_012", false, |a| a.tab = Tab::Characters),
        ("ffx_013", false, |a| a.tab = Tab::Characters),
        ("ffx_012", false, |a| (a.tab, a.chars.ch) = (Tab::Characters, 13)),
        ("ffx_013", false, |a| a.tab = Tab::Equipment),
        ("ffx_013", false, |a| a.tab = Tab::Items),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::SideQuests)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Bosses)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::MonsterArena)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Minigames)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Story)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Commands)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Records)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Advanced)),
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
        c.click_around(if window { &behind } else { &[] }, CLICKS);
        c.sweep();
        c.app.undo_names(&mut c.seen);
        c.seen
    };
    let mut seen: BTreeSet<String> = std::thread::scope(|scope| {
        let run = |i| scope.spawn(move || {
            translate::set(Some(pack));
            one(i)
        });
        let runs: Vec<_> = (0..places.len()).map(run).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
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
    for save_as in [true, false] {
        c.app.full_folder = Some(crate::FullFolder { path: files.dir.clone(), save_as });
        c.frame(vec![]);
        c.frame(vec![]);
    }
    c.app.full_folder = None;
    c.app.confirm_close = true;
    c.frame(vec![]);
    c.frame(vec![]);
    c.app.confirm_close = false;
    for next in [crate::ToOpen::File(path("ffx_012")), crate::ToOpen::New(crate::NewSave::Game(ffx_core::sphere::Grid::Standard))] {
        c.app.pending_open = Some(next);
        c.frame(vec![]);
        c.frame(vec![]);
    }
    c.app.pending_open = None;
    c.app.plus_note = Some(crate::NewSave::Plus(path("ffx_012"), ffx_core::platform::Platform::Steam));
    c.frame(vec![]);
    c.frame(vec![]);
    c.app.plus_note = None;
    for what in [crate::Write::Save, crate::Write::Export(ffx_core::platform::Platform::Switch)] {
        c.app.save_check.asking = Some(what);
        c.frame(vec![]);
        c.frame(vec![]);
    }
    c.app.save_check.asking = None;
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

/// What stays as it is in every language: names of files, numbers in hex, and names that come from the save.
fn stays(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    word.starts_with("0x") || word.starts_with("ffx_0") || word == "ffx_199" || word.contains("ffx-writes") || ["Pc", "Ps2Raw"].contains(&word) || edit::CHARACTERS.contains(&word)
}

/// If this fails, the text it lists doesn't go through `tr`, or the templates don't have it. The names of characters
/// aren't checked, because the save has them too.
#[test]
fn no_text_stays_english() {
    let seen = everything_shown(made_up_pack());
    assert!(seen.len() > 1500, "the clicks missed most of the app: {} texts", seen.len());
    let english = |text: &&String| text.split_whitespace().any(|w| w.contains(|c: char| c.is_ascii_alphabetic()) && !stays(w));
    // egui marks clashing ids in debug builds.
    let left: Vec<_> = seen.iter().filter(|t| !t.starts_with('🔥')).filter(english).collect();
    assert!(left.is_empty(), "{left:#?}");
}
