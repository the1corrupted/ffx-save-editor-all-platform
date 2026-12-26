//! Undo and redo for a long time: every value of every field, long random sequences, and the largest edits until the
//! history is full. A short random sequence runs with the other tests. The rest is slow, so it only runs when asked:
//!
//!     cargo test --release -p ffx-gui endurance -- --ignored --nocapture --test-threads 1
//!
//! `FFX_SECONDS` sets how long each of the random ones goes on, and `FFX_SEED` where they start. The one in a real
//! window needs a display, such as the one from `xvfb-run`.

use crate::history::{Move, Snapshot, MAX_STEPS, MIN_STEPS};
use crate::tests::history_stress::{assert_same, change, difference, every_field, faulty, one_of_each, save, Edit};
use crate::history::tests::Test;
use crate::{characters, details_window, pending::Pending, App, Session, Tab};
use eframe::egui;
use ffx_core::sphere::{self, SplitMix};
use ffx_core::{abilities, actions, chapter, edit, misc, save::Save, save::SAVE_LEN};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// A value from /proc/self/status, in MB.
fn memory(what: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|l| l.strip_prefix(what)?.strip_prefix(':'));
    line.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok()).unwrap_or(0) / 1024
}

fn snapshot(app: &App) -> Snapshot {
    app.snapshot().unwrap()
}

/// Whether both would write the same file.
fn same_file(a: &Snapshot, b: &Snapshot) -> bool {
    a.language == b.language && a.applied().same_content(&b.applied())
}

/// Show something else each time: all tabs, characters and items of equipment, with the extra windows open or not.
pub fn look_around(app: &mut App, n: usize) {
    app.tab = Tab::ALL[n % 4];
    app.chars.ch = n / 4 % edit::CHARACTER_COUNT;
    app.equip.select(n % ffx_core::equipment::RECORDS);
    app.sphere.open = n.is_multiple_of(3);
    app.blitz.open = n.is_multiple_of(5);
    app.chapter.open = n.is_multiple_of(7);
}

thread_local! {
    static PANICKED_IN: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Run an edit that may not be possible right now. That fails an `unwrap` in `history_stress`; a panic anywhere else
/// is a crash of the app.
pub fn attempt(app: &mut App, e: &Edit) {
    static HOOK: std::sync::Once = std::sync::Once::new();
    HOOK.call_once(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let file = info.location().map(|l| l.file().to_string()).unwrap_or_default();
            let expected = file.ends_with("history_stress.rs") && PANICKED_IN.with_borrow(|p| p == "attempt");
            PANICKED_IN.set(file);
            if !expected {
                before(info);
            }
        }));
    });
    PANICKED_IN.set("attempt".into());
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (e.run)(app)));
    let file = PANICKED_IN.take();
    assert!(r.is_ok() || file.ends_with("history_stress.rs"), "{} crashed in {file}", e.name);
}

/// Does random things to the app and keeps its own record of what the open save was after each.
struct Random {
    seed: SplitMix,
    edits: Vec<Edit>,
    files: Vec<PathBuf>,
    /// The states the history should hold, and which of them is open.
    states: VecDeque<Snapshot>,
    at: usize,
    /// How often each thing was done.
    done: [usize; 7],
    slowest_move: Duration,
}

const DONE: [&str; 7] = ["edits", "undo", "redo", "Revert", "Discard", "Save", "open"];

impl Random {
    fn new(seed: u64, app: &App, files: Vec<PathBuf>) -> Random {
        Random { seed: SplitMix(seed), edits: one_of_each(), files, states: [snapshot(app)].into(), at: 0, done: [0; 7], slowest_move: Duration::ZERO }
    }

    /// Something was done that the app has recorded. Work out here whether it is a step, and compare.
    fn recorded(&mut self, app: &App, what: &str) {
        let now = snapshot(app);
        if same_file(&now, &self.states[self.at]) {
            self.states[self.at] = now;
        } else {
            self.states.truncate(self.at + 1);
            self.states.push_back(now);
            self.at += 1;
        }
        let kept = app.history.len(Move::Undo);
        assert!(kept == self.at || (MIN_STEPS..self.at).contains(&kept), "{kept} steps instead of {} after {what}", self.at);
        self.states.drain(..self.at - kept);
        self.at = kept;
        assert!(kept <= MAX_STEPS);
        assert_eq!(app.history.len(Move::Redo), self.states.len() - 1 - self.at, "steps to redo after {what}");
    }

    fn go(&mut self, app: &mut App, m: Move, times: usize) {
        for _ in 0..times {
            let next = match m {
                Move::Undo => self.at.checked_sub(1),
                Move::Redo => Some(self.at + 1).filter(|&i| i < self.states.len()),
            };
            let time = Instant::now();
            app.go(m);
            self.slowest_move = self.slowest_move.max(time.elapsed());
            let Some(next) = next else {
                assert!(app.history.next(m).is_none());
                break;
            };
            self.at = next;
            assert_same(&snapshot(app), &self.states[self.at], &format!("{m:?}"));
            self.done[if m == Move::Undo { 1 } else { 2 }] += 1;
        }
    }

    /// Any edit: one of each kind, any byte the editor can change to any value, or a node on the grid.
    fn edit(&mut self, app: &mut App) -> String {
        match self.seed.below(10) {
            0..=4 => {
                let e = &self.edits[self.seed.below(self.edits.len())];
                attempt(app, e);
                e.name.clone()
            }
            5..=7 => {
                let (off, v) = (self.seed.below(SAVE_LEN), self.seed.below(256) as u8);
                // Which grid the save has is the one thing nothing in the editor changes.
                if off != sphere::GRID_FLAGS {
                    change(app, |s| s.set(off, &[v]));
                }
                format!("byte {off} = {v}")
            }
            _ => {
                let (node, ch) = (self.seed.below(sphere::NODE_SLOTS), self.seed.below(sphere::PARTY));
                let s = &app.session.as_ref().unwrap().opened.save;
                if self.seed.below(12) == 0 {
                    app.sphere.pending.set_contents(s, node, if sphere::node_type(s, node) == Ok(sphere::EMPTY_NODE) { 35 } else { sphere::EMPTY_NODE });
                } else if self.seed.below(4) == 0 {
                    app.sphere.pending.move_to(s, ch, node as u32, self.seed.below(2) == 0);
                } else if !app.sphere.pending.toggle_lock(s, node) {
                    app.sphere.pending.toggle(s, node, ch);
                }
                format!("node {node}")
            }
        }
    }

    fn turn(&mut self, app: &mut App) {
        match self.seed.below(1000) {
            0..=799 => {
                let what = self.edit(app);
                app.record(Default::default());
                self.recorded(app, &what);
                self.done[0] += 1;
            }
            800..=899 => {
                let times = 1 + self.seed.below(12);
                self.go(app, Move::Undo, times);
            }
            900..=979 => {
                let times = 1 + self.seed.below(10);
                self.go(app, Move::Redo, times);
            }
            980..=985 => {
                app.revert();
                self.recorded(app, "Revert");
                assert!(!app.unsaved() || app.session.as_ref().unwrap().changed_by_opening());
                self.done[3] += 1;
            }
            986..=992 => {
                let s = &mut app.session.as_mut().unwrap().opened.save;
                app.sphere.pending.discard(s);
                abilities::sync(s).unwrap();
                app.record(Default::default());
                self.recorded(app, "Discard");
                self.done[4] += 1;
            }
            993..=996 => {
                app.save();
                assert!(!app.unsaved(), "{}", app.status);
                // Not a step, but what is open is what was written.
                self.states[self.at] = snapshot(app);
                let s = app.session.as_ref().unwrap();
                let file = Session::open(&s.path, None).unwrap();
                assert!(file.on_disk.buf == s.opened.save.buf, "what is in the file");
                self.done[5] += 1;
            }
            997 => {
                let file = self.files[self.seed.below(self.files.len())].clone();
                app.open(&file);
                self.states = [snapshot(app)].into();
                self.at = 0;
                assert!(app.history.next(Move::Undo).is_none() && app.history.next(Move::Redo).is_none());
                self.done[6] += 1;
            }
            // All the way, both ways.
            _ => {
                self.go(app, Move::Undo, usize::MAX);
                self.go(app, Move::Redo, usize::MAX);
            }
        }
    }

    fn report(&self) -> String {
        DONE.iter().zip(self.done).map(|(what, n)| format!("{n} {what}")).collect::<Vec<_>>().join(", ") + &format!(", slowest undo or redo {:?}", self.slowest_move)
    }
}

fn random(seed: u64, mut go_on: impl FnMut(usize) -> bool) {
    let mut t = Test::with(&format!("endurance-{seed}"), &faulty());
    let files = ["ffx_012", "ffx_000"].map(|f| t.folder.dir.join(f)).to_vec();
    let mut r = Random::new(seed, &t.app, files);
    let mut n = 0;
    while go_on(n) {
        r.turn(&mut t.app);
        n += 1;
        if r.seed.below(20) == 0 {
            look_around(&mut t.app, n);
            t.frame(vec![]);
            r.recorded(&t.app, "drawing");
        }
    }
    eprintln!("seed {seed}: {}", r.report());
}

#[test]
fn a_short_random_sequence_keeps_the_record() {
    random(1, |n| n < 1500);
}

/// The same with other seeds, for longer.
#[test]
#[ignore = "takes minutes"]
fn endurance_random_sequences() {
    let (seed, time) = (setting("FFX_SEED", 100), Duration::from_secs(setting("FFX_SECONDS", 60)));
    let start = Instant::now();
    std::thread::scope(|s| {
        for i in 0..4 {
            s.spawn(move || random(seed + i, |_| start.elapsed() < time));
        }
    });
}

/// Every value of every field, each a step of its own.
#[test]
#[ignore = "takes minutes"]
fn endurance_every_value() {
    const WORKERS: usize = 4;
    std::thread::scope(|scope| {
        for worker in 0..WORKERS {
            scope.spawn(move || every_value(worker, WORKERS));
        }
    });
}

fn every_value(worker: usize, workers: usize) {
    let mut t = Test::new(&format!("endurance-values-{worker}"));
    let start = snapshot(&t.app);
    let mut kept: VecDeque<Vec<u8>> = [start.save.buf.clone()].into();
    let (mut seen, mut steps, mut drawn) = (0, 0, 0);
    let (time, mut slowest) = (Instant::now(), Duration::ZERO);
    let mut s = start.save.clone();
    every_field(&mut s, true, |s, _, run| {
        seen += 1;
        // In blocks, so that each worker goes through all values of a field.
        if seen / 512 % workers != worker {
            return;
        }
        run(s);
        if *kept.back().unwrap() == s.buf {
            return;
        }
        change(&mut t.app, |open| {
            open.buf.copy_from_slice(&s.buf);
            Ok(())
        });
        let one = Instant::now();
        t.app.record(Default::default());
        slowest = slowest.max(one.elapsed());
        steps += 1;
        kept.push_back(s.buf.clone());
        if kept.len() > MAX_STEPS + 1 {
            kept.pop_front();
        }
        assert_eq!(t.app.history.len(Move::Undo), kept.len() - 1);
        if steps % 200 == 0 {
            look_around(&mut t.app, drawn);
            t.frame(vec![]);
            drawn += 1;
            assert_eq!(t.app.history.len(Move::Undo), kept.len() - 1, "drawing is no edit");
        }
        if steps % 20_000 == 0 {
            check(&mut t, &mut kept, &start);
        }
    });
    check(&mut t, &mut kept, &start);
    eprintln!("worker {worker}: {steps} steps, {drawn} frames in {:?}, slowest record {slowest:?}", time.elapsed());
}

/// Revert, undo it, then all the way back and forward.
fn check(t: &mut Test, kept: &mut VecDeque<Vec<u8>>, start: &Snapshot) {
    let end = snapshot(&t.app);
    t.app.revert();
    assert_same(&snapshot(&t.app), start, "after Revert");
    t.app.go(Move::Undo);
    assert_same(&snapshot(&t.app), &end, "after undoing Revert");
    // Revert was a step too, so the oldest one may be gone.
    let left = t.app.history.len(Move::Undo);
    assert!(left + 2 >= kept.len());
    for want in kept.iter().rev().skip(1).take(left) {
        t.app.go(Move::Undo);
        assert!(save(&t.app).buf == *want);
    }
    assert!(t.app.history.next(Move::Undo).is_none());
    for want in kept.iter().skip(kept.len() - left) {
        t.app.go(Move::Redo);
        assert!(save(&t.app).buf == *want);
    }
    // Start over from here, without the Revert that could be redone.
    t.app.history = crate::History::new(snapshot(&t.app));
    kept.drain(..kept.len() - 1);
}

/// The largest edits there are.
pub const LARGEST: [&str; 10] =
    ["Max All Stats", "99 of Every Item", "Whole grid", "Auto-build", "Chapter Skip", "All abilities", "All overdrive modes", "Gil", "Grid off", "Whole grid again"];

/// Do one of them, as a step.
pub fn large_edit(app: &mut App, which: usize, round: usize) {
    fn grid(app: &mut App, edit: impl FnOnce(&mut Pending, &mut Save)) {
        edit(&mut app.sphere.pending, &mut app.session.as_mut().unwrap().opened.save);
    }
    let everyone: Vec<usize> = (0..edit::CHARACTER_COUNT).collect();
    let chapters = chapter::all();
    match which {
        0 => grid(app, |p, s| _ = characters::max_stats(s, p, &everyone)),
        1 => change(app, actions::get_99_of_every_item),
        3 => grid(app, |p, s| {
            let b = chapters[round % chapters.len()].auto_build(s).unwrap();
            p.build(s, &b).unwrap();
        }),
        4 => change(app, |s| {
            chapters[(37 * round) % chapters.len()].apply(s);
            Ok(())
        }),
        5 => grid(app, |p, s| _ = characters::set_abilities(s, p, &everyone, abilities::all(), round.is_multiple_of(2))),
        6 => change(app, |s| actions::get_all_overdrive_modes_everyone(s, &mut Default::default())),
        7 => change(app, |s| misc::GIL_FIELD.write(s, round as u32)),
        8 => grid(app, |p, s| drop(p.stage(s, |s| sphere::deactivate_all(s, None)).unwrap())),
        _ => grid(app, whole_grid),
    }
    app.record(Default::default());
}

/// Every node of everyone, every link and every node's content, none of it in the save yet. No other step takes more.
fn whole_grid(p: &mut Pending, s: &mut Save) {
    p.stage(s, |s| {
        sphere::max_sphere_grid(s)?;
        sphere::activate_all(s, None)?;
        sphere::set_all_links(s, None, true)
    })
    .unwrap();
}

/// The most memory the history can take: as many of the heaviest steps as it keeps. Returns how many that is.
fn fill(app: &mut App) -> usize {
    large_edit(app, 9, 0);
    for round in 0..MAX_STEPS {
        large_edit(app, 7, round);
    }
    app.history.len(Move::Undo)
}

/// The largest edits there are, over and over, until the history holds all the memory it may take.
#[test]
#[ignore = "takes minutes"]
fn endurance_the_largest_edits() {
    let mut t = Test::new("endurance-largest");
    let before = memory("VmRSS");
    let mut slowest = [Duration::ZERO; LARGEST.len()];
    let mut heaviest = 0;
    let rounds = setting("FFX_ROUNDS", 150) as usize;
    for round in 0..rounds {
        for (which, slot) in slowest.iter_mut().enumerate() {
            let start = Instant::now();
            large_edit(&mut t.app, which, round);
            *slot = (*slot).max(start.elapsed());
            heaviest = heaviest.max(snapshot(&t.app).memory());
        }
        if round % 10 == 0 {
            look_around(&mut t.app, round / 10);
            t.frame(vec![]);
        }
    }
    let steps = t.app.history.len(Move::Undo);
    let end = snapshot(&t.app);
    let mut moves = [Duration::ZERO; 2];
    for (m, slot) in [Move::Undo, Move::Redo].into_iter().zip(&mut moves) {
        while t.app.history.next(m).is_some() {
            let start = Instant::now();
            t.app.go(m);
            *slot = (*slot).max(start.elapsed());
        }
    }
    assert!(difference(&snapshot(&t.app), &end).is_none());
    assert!((MIN_STEPS..=MAX_STEPS).contains(&steps));
    for (name, time) in LARGEST.iter().zip(slowest) {
        eprintln!("{name}: slowest {time:?}");
    }
    eprintln!("{} edits, {steps} steps kept, the heaviest {} KB, slowest undo {:?}, slowest redo {:?}", LARGEST.len() * rounds, heaviest / 1000, moves[0], moves[1]);
    eprintln!("memory: {before} MB before, {} MB with a full history, {} MB at most", memory("VmRSS"), memory("VmHWM"));
}

/// What each kind of edit costs, and that nothing takes more and more memory, however long it goes on.
#[test]
#[ignore = "takes minutes"]
fn endurance_memory() {
    let mut costs: Vec<(usize, String)> = one_of_each()
        .iter()
        .map(|e| {
            let mut t = Test::with("endurance-costs", &faulty());
            attempt(&mut t.app, e);
            (snapshot(&t.app).memory(), e.name.clone())
        })
        .collect();
    let mut t = Test::new("endurance-memory");
    let file = t.folder.dir.join("ffx_012");
    let other = t.folder.dir.join("ffx_000");
    for (which, name) in LARGEST.iter().enumerate() {
        t.app.open(&file);
        large_edit(&mut t.app, which, 0);
        costs.push((snapshot(&t.app).memory(), format!("{name} (all)")));
    }
    costs.sort_by(|a, b| b.cmp(a));
    for (bytes, name) in costs.iter().take(12).chain(costs.last()) {
        eprintln!("{:>7.1} KB a step: {name}", *bytes as f64 / 1000.0);
    }

    // Each goes on for five equal parts. Whatever grows shows from the second part on, once everything has been used.
    let rounds = setting("FFX_ROUNDS", 100) as usize;
    let mut goes_on = |what: &str, act: &mut dyn FnMut(&mut Test, usize)| {
        let parts: Vec<u64> = (0..5)
            .map(|part| {
                (0..rounds).for_each(|i| act(&mut t, part * rounds + i));
                memory("VmRSS")
            })
            .collect();
        eprintln!("{what}, {} times: {parts:?} MB", 5 * rounds);
        assert!(parts[4] <= parts[1] + 5, "{what} takes more and more memory");
    };
    goes_on("opening another save", &mut |t, i| t.app.open(if i % 2 == 0 { &other } else { &file }));
    goes_on("comparing with another save", &mut |t, _| {
        details_window::tests::compare_with(&mut t.app.details, &other);
        t.frame(vec![]);
        assert!(details_window::tests::result(&t.app.details).is_some());
    });
    goes_on("closing the windows", &mut |t, _| t.app.details = Default::default());
    goes_on("drawing every tab and window", &mut |t, i| {
        look_around(&mut t.app, i);
        t.frame(vec![]);
    });
    goes_on("undoing, then editing", &mut |t, i| {
        large_edit(&mut t.app, i % LARGEST.len(), i);
        if i % 50 == 49 {
            (0..40).for_each(|_| t.app.go(Move::Undo));
        }
    });
    goes_on("saving", &mut |t, i| {
        large_edit(&mut t.app, 7, i);
        t.app.save();
    });
    goes_on("filling the history, then opening another save", &mut |t, i| {
        if i % 25 == 0 {
            fill(&mut t.app);
            t.app.open(&other);
        }
    });
    let steps = fill(&mut t.app);
    let full = memory("VmRSS");
    while t.app.history.next(Move::Undo).is_some() {
        t.app.go(Move::Undo);
    }
    eprintln!("full with {steps} steps: {full} MB, all of them undone: {} MB, at most {} MB", memory("VmRSS"), memory("VmHWM"));
}

/// The random sequence and random clicking and typing, in a real window that draws every frame.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs a display"]
fn endurance_in_a_real_window() {
    use winit::platform::x11::EventLoopBuilderExtX11;

    struct Driven {
        app: App,
        random: Random,
        start: Instant,
        time: Duration,
        frames: usize,
        slowest: Duration,
        pointer: egui::Pos2,
        memory: Vec<u64>,
        finished: std::sync::Arc<std::sync::atomic::AtomicBool>,
    }

    impl Driven {
        fn clicking(&self) -> bool {
            self.start.elapsed() > self.time / 2
        }
    }

    impl eframe::App for Driven {
        fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
            if !self.clicking() {
                return;
            }
            let mut below = |n| self.random.seed.below(n);
            let size = raw.screen_rect.map_or(egui::vec2(1180.0, 800.0), |r| r.size());
            // Not on the buttons at the top left, which open the system's file dialogs.
            let to = egui::pos2(below(size.x as usize) as f32, 45.0 + below(size.y as usize - 45) as f32);
            let modifiers = egui::Modifiers::NONE;
            let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers };
            let press = |key, modifiers| [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers });
            let command = egui::Modifiers { ctrl: true, command: true, ..modifiers };
            raw.focused = true;
            match below(12) {
                0..=6 => raw.events.extend([egui::Event::PointerMoved(to), button(to, true), button(to, false)]),
                7 => raw.events.extend([button(self.pointer, true), egui::Event::PointerMoved(to), button(to, false)]),
                8 => raw.events.push(egui::Event::Text(below(100).to_string())),
                9 => raw.events.extend(press(egui::Key::Enter, modifiers)),
                10 => raw.events.extend(press(egui::Key::Z, command)),
                _ => raw.events.extend(press(egui::Key::Y, command)),
            }
            self.pointer = to;
        }

        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            self.frames += 1;
            if self.start.elapsed() > self.time / 10 * self.memory.len() as u32 {
                self.memory.push(memory("VmRSS"));
            }
            if !self.clicking() {
                (0..20).for_each(|_| self.random.turn(&mut self.app));
                look_around(&mut self.app, self.frames / 20);
            } else if self.frames.is_multiple_of(50) {
                look_around(&mut self.app, self.random.seed.below(1000));
            }
            let start = Instant::now();
            self.app.frame(ctx);
            self.slowest = self.slowest.max(start.elapsed());
            if !self.clicking() {
                self.random.recorded(&self.app, "drawing");
            }
            if self.start.elapsed() > self.time && !self.app.allow_close {
                // Whatever the clicks did goes back and forward as well, and so does a history with no room left.
                let used = memory("VmRSS");
                let steps = self.app.history.len(Move::Undo) + self.app.history.len(Move::Redo);
                while self.app.history.next(Move::Redo).is_some() {
                    self.app.go(Move::Redo);
                }
                let end = snapshot(&self.app);
                while self.app.history.next(Move::Undo).is_some() {
                    self.app.go(Move::Undo);
                }
                while self.app.history.next(Move::Redo).is_some() {
                    self.app.go(Move::Redo);
                }
                assert_same(&snapshot(&self.app), &end, "all the way back and forward");
                let full = fill(&mut self.app);
                self.app.frame(ctx);
                eprintln!("window: {} frames, the slowest took the app {:?}, {steps} steps left by clicking, {}", self.frames, self.slowest, self.random.report());
                eprintln!("memory every tenth of the time: {:?} MB", self.memory);
                eprintln!("memory: {used} MB after all that, {} MB with {full} of the heaviest steps, {} MB at most", memory("VmRSS"), memory("VmHWM"));
                self.finished.store(true, std::sync::atomic::Ordering::SeqCst);
                self.app.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
    }

    let t = Test::with("endurance-window", &faulty());
    let files = ["ffx_012", "ffx_000"].map(|f| t.folder.dir.join(f)).to_vec();
    let random = Random::new(setting("FFX_SEED", 7), &t.app, files);
    let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let driven = Driven {
        app: t.app,
        random,
        start: Instant::now(),
        time: Duration::from_secs(setting("FFX_SECONDS", 60)),
        frames: 0,
        slowest: Duration::ZERO,
        pointer: egui::Pos2::ZERO,
        memory: vec![],
        finished: finished.clone(),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 800.0]),
        renderer: crate::startup::pick_renderer(),
        event_loop_builder: Some(Box::new(|b| {
            b.with_any_thread(true);
        })),
        ..Default::default()
    };
    eframe::run_native(
        "FFX Save Editor",
        options,
        Box::new(|cc| {
            crate::startup::style(&cc.egui_ctx);
            Ok(Box::new(driven))
        }),
    )
    .unwrap();
    assert!(finished.load(std::sync::atomic::Ordering::SeqCst), "the window closed early");
}
