//! Every text the app shows has to go through a language pack. These tests run the whole app in a made-up language,
//! click and point at everything, and look for text that is still English.

use eframe::egui::epaint::text::ByteRangeExt;
use crate::tests::app::{click, key, Target, Test, SCREEN};
use crate::tests::write::{NOT_CLICKED, VIEWS};
use crate::warnings::tests::odd_save;
use crate::misc_tab::Page;
use crate::tests::fixtures;
use crate::{arena_window, details_window, App, Tab};
use eframe::egui::{self, accesskit, pos2, vec2, Event, Key, Modifiers, Rect, Shape};
use ffx_core::platform::Platform;
use ffx_core::sphere::Grid;
use ffx_core::translate::{self, tr, Pack};
use ffx_core::edit;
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

/// Every mention of the sphere grid in text with the normal color has to stand out (`widgets::help_text`). Names such as
/// "Sphere Grid (Standard)" have capitals.
fn check_highlights(shape: &Shape) {
    match shape {
        Shape::Vec(list) => list.iter().for_each(check_highlights),
        Shape::Text(t) => {
            let job = &t.galley.job;
            for s in job.sections.iter().filter(|s| s.format.color == egui::Color32::PLACEHOLDER) {
                let text = back(s.byte_range.slice(&job.text));
                // Lists aren't help: "485 sphere grid" in the changes, and what Details found in the file.
                if text.starts_with("sphere grid: ") {
                    continue;
                }
                let named = text.match_indices("sphere grid").any(|(i, _)| !text[..i].trim_end().ends_with(|c: char| c.is_ascii_digit()));
                assert!(!named, "use help_text or on_hover_help: {text}");
            }
        }
        _ => {}
    }
}

/// The app with one part of it on screen, and every text it has shown.
struct Crawl {
    t: Test,
    seen: BTreeSet<String>,
}

impl Crawl {
    /// Nothing open yet, in a folder with two of the game's saves and an odd one.
    fn new() -> Crawl {
        let t = Test::nothing_open(&[("ffx_012", fixtures::LATER), ("ffx_000", fixtures::EARLY), ("ffx_013", odd_save().bytes())]);
        // Hover texts come up at once.
        t.ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
        Crawl { t, seen: Default::default() }
    }

    fn open(&mut self, name: &str) {
        self.t.open(name);
        if let Some((s, _)) = self.t.app.suspect.take() {
            self.t.app.show_session(s);
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> Vec<Target> {
        let (targets, shapes) = self.t.frame_with_shapes(events);
        shapes.iter().for_each(|s| {
            texts(&s.shape, &mut self.seen);
            check_highlights(&s.shape);
        });
        targets
    }

    fn shown(&mut self) -> Vec<Target> {
        self.frame(vec![]);
        self.frame(vec![])
    }

    /// Point at something until its hover text is there.
    fn point(&mut self, pos: egui::Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        (0..3).for_each(|_| drop(self.frame(vec![])));
    }

    fn click(&mut self, pos: egui::Pos2) -> Vec<Target> {
        self.point(pos);
        self.frame(click(pos).into());
        if self.t.ctx.egui_wants_keyboard_input() {
            let [down, up] = key(Modifiers::NONE, Key::Enter);
            self.frame(vec![Event::Text("7".into()), down, up]);
        }
        self.shown()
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
                self.frame(vec![Event::PointerMoved(pos2(x as f32, y as f32))]);
            }
        }
    }
}

/// Every text the app shows while it is clicked through, except for its own notices, licence and Help guide.
fn everything_shown(pack: &'static Pack) -> BTreeSet<String> {
    translate::set(Some(pack));
    type Open = fn(&mut App);
    let places: [(&str, bool, Open); 22] = [
        ("ffx_012", false, |a| a.tab = Tab::Characters),
        ("ffx_013", false, |a| a.tab = Tab::Characters),
        ("ffx_012", false, |a| (a.tab, a.chars.ch) = (Tab::Characters, 13)),
        ("ffx_013", false, |a| a.tab = Tab::Equipment),
        ("ffx_013", false, |a| a.tab = Tab::Items),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::SideQuests)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Bosses)),
        ("ffx_012", true, |a| a.arena.open = true),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Minigames)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Story)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Commands)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Records)),
        ("ffx_012", false, |a| (a.tab, a.misc.page) = (Tab::Misc, Page::Advanced)),
        ("ffx_012", true, |a| a.sphere.open = true),
        ("ffx_012", true, |a| a.blitz.open = true),
        ("ffx_000", true, |a| a.blitz.open = true),
        ("ffx_012", true, |a| a.arena.open = true),
        ("ffx_012", true, |a| arena_window::tests::open_with_a_fix(a)),
        ("ffx_012", true, |a| a.chapter.toggle()),
        ("ffx_000", true, |a| a.chapter.toggle()),
        ("ffx_012", true, |a| a.details.open = true),
        ("ffx_012", true, |a| {
            let other = a.session.as_ref().unwrap().path.with_file_name("ffx_000");
            details_window::tests::compare_with(&mut a.details, &other);
        }),
    ];
    let one = |(file, window, open): (&str, bool, Open)| {
        let mut c = Crawl::new();
        c.open(file);
        // The dialog about repeated items has its own turn below.
        c.t.app.warn_duplicates = false;
        let behind = c.shown();
        open(&mut c.t.app);
        c.frame(vec![]);
        c.click_around(if window { &behind } else { &[] }, CLICKS);
        c.sweep();
        c.t.app.undo_names(&mut c.seen);
        c.seen
    };
    let mut seen: BTreeSet<String> = std::thread::scope(|scope| {
        let run = |place| scope.spawn(move || {
            translate::set(Some(pack));
            one(place)
        });
        let runs: Vec<_> = places.into_iter().map(run).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });

    // The first screen, and the questions.
    let mut c = Crawl::new();
    let folder = c.t.folder.dir.clone();
    c.t.app.saves_folder = Some(folder.clone());
    c.sweep();
    c.frame(vec![]);
    c.click(SCREEN.center() + vec2(0.0, 30.0));
    c.open("ffx_013");
    c.t.app.warn_duplicates = true;
    c.shown();
    c.t.app.warn_duplicates = false;
    for save_as in [true, false] {
        c.t.app.full_folder = Some(crate::FullFolder { path: folder.clone(), save_as });
        c.shown();
    }
    c.t.app.full_folder = None;
    c.t.app.confirm_close = true;
    c.shown();
    c.t.app.confirm_close = false;
    for next in [crate::ToOpen::File(folder.join("ffx_012")), crate::ToOpen::New(crate::NewSave::Game(Grid::Standard))] {
        c.t.app.pending_open = Some(next);
        c.shown();
    }
    c.t.app.pending_open = None;
    c.t.app.plus_note = Some(crate::NewSave::Plus(folder.join("ffx_012"), Platform::Steam));
    c.shown();
    c.t.app.plus_note = None;
    for what in [crate::Write::Save, crate::Write::Export(Platform::Switch)] {
        c.t.app.save_check.asking = Some(what);
        c.shown();
    }
    c.t.app.ask_changed(crate::Write::Save);
    c.shown();
    c.t.app.save_check = Default::default();
    // The list of warnings, and what each button does.
    let menu = |c: &mut Crawl| {
        let at = c.frame(vec![]).iter().find(|t| t.label == "⚠ ⏷").map(|t| t.rect.center());
        at.map(|at| c.click(at))
    };
    while let Some(shown) = menu(&mut c) {
        let behind = c.t.app.tab;
        shown.iter().filter(|t| t.rect.left() > 900.0).for_each(|t| c.point(t.rect.center()));
        let fix = shown.iter().filter(|t| t.label == tr("Fix") || t.label == tr("Combine")).map(|t| t.rect.center()).next();
        let Some(fix) = fix else { break };
        c.click(fix);
        c.t.app.tab = behind;
        c.seen.insert(c.t.app.status.clone());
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

/// What stays as it is in every language: names of files and keys, numbers in hex, and names that come from the save.
fn stays(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    word.starts_with("0x") || word.starts_with("Ctrl+") || word.starts_with("ffx_0") || word == "ffx_199" || word.contains("ffx-writes") || ["Pc", "Ps2Raw"].contains(&word) || edit::CHARACTERS.contains(&word)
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
