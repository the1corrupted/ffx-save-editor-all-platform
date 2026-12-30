//! What stays in memory after Revert and after opening another save. Counts every byte the test's own thread holds.

// The one place with `unsafe`, as an allocator can't do without. No part of the app.
#![allow(unsafe_code)]

use crate::history::{History, Move};
use crate::tests::history_endurance::{attempt, large_edit, look_around, LARGEST};
use crate::tests::history_stress::one_of_each;
use crate::tests::app::Test;
use crate::{characters, details_window, App, Changes};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

struct Counting;

thread_local! {
    static HELD: Cell<isize> = const { Cell::new(0) };
}

fn count(bytes: isize) {
    // Fails only while the thread ends.
    let _ = HELD.try_with(|h| h.set(h.get() + bytes));
}

// SAFETY: everything is passed on to the system's allocator as it came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count(l.size() as isize);
        unsafe { System.alloc(l) }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        count(-(l.size() as isize));
        unsafe { System.dealloc(p, l) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

fn held() -> isize {
    HELD.get()
}

/// Less than a copy of the save (26 KB), so that not even one can be left over.
const NOTHING: isize = 8_000;

/// Run a test again in a process of its own and return true there. Debug builds of egui keep the names of all ids in one
/// list for the whole process, so that other tests running at the same time would count here.
fn alone(test: &str) -> bool {
    const ALONE: &str = "FFX_TEST_ALONE";
    if std::env::var_os(ALONE).is_some() {
        return true;
    }
    let exe = std::env::current_exe().unwrap();
    let out = std::process::Command::new(exe).args(["--exact", &format!("tests::memory::{test}")]).env(ALONE, "1").output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && text.contains("1 passed"), "{text}{}", String::from_utf8_lossy(&out.stderr));
    false
}

/// One edit of every kind and the largest ones, looking at every tab and window in between.
fn edit_everything(t: &mut Test) {
    for (i, e) in one_of_each().iter().enumerate() {
        attempt(&mut t.app, e);
        t.app.record(Default::default());
        if i % 8 == 0 {
            look_around(&mut t.app, i);
            t.frame(vec![]);
        }
    }
    (0..LARGEST.len()).for_each(|which| large_edit(&mut t.app, which, 0));
    t.frame(vec![]);
}

/// The same view each time, for the same things to be loaded and laid out.
fn settle(t: &mut Test) {
    look_around(&mut t.app, 0);
    (0..5).for_each(|_| drop(t.frame(vec![])));
}

/// The save open and nothing ever edited, once every tab and window has been shown.
fn at_the_start() -> Test {
    let mut t = Test::new();
    for i in 0..128 {
        look_around(&mut t.app, i);
        t.frame(vec![]);
    }
    settle(&mut t);
    t
}

/// How many bytes something frees when it is dropped.
fn freed(what: impl Sized) -> isize {
    let before = held();
    drop(what);
    before - held()
}

/// The bytes the app holds, without what egui keeps for drawing.
fn size(app: &mut App) -> isize {
    freed(std::mem::replace(app, App::empty()))
}

fn revert_and_look(t: &mut Test) {
    edit_everything(t);
    settle(t);
    t.app.revert();
    settle(t);
}

#[test]
fn revert_leaves_only_the_history_in_memory() {
    if !alone("revert_leaves_only_the_history_in_memory") {
        return;
    }
    let start = size(&mut at_the_start().app);
    let mut t = at_the_start();
    revert_and_look(&mut t);

    assert!(t.app.sphere.pending.is_empty(), "pending sphere grid changes");
    assert!(t.app.chars.mode_counts == Default::default(), "remembered overdrive mode counts");
    assert!(!characters::name_pending(&t.app.chars, t.app.opened()), "a name being typed");
    assert!(t.app.status_seen.1 == Changes::default(), "the list of unsaved changes");
    assert!(!t.app.unsaved());

    // Everything can still be undone. Without that, the app is as it was.
    let steps = t.app.history.len(Move::Undo);
    assert!(steps > 100);
    let counted = t.app.history.costs().iter().sum::<usize>() as isize;
    let now = t.app.now();
    let history = freed(std::mem::replace(&mut t.app.history, History::new(now)));
    assert!(history < steps as isize * 25_000, "less than a copy of the save for each step: {history} bytes in {steps} steps");
    // `History` limits itself by its own count.
    assert!((history - counted).abs() < history / 10, "{history} bytes, counted as {counted}");
    let left = size(&mut t.app) - start;
    eprintln!("the app: {start} bytes, the history: {history} bytes in {steps} steps, left over: {left} bytes");
    assert!(left.abs() < NOTHING, "{left} bytes are left over");
}

#[test]
fn opening_another_save_clears_the_history_from_memory() {
    if !alone("opening_another_save_clears_the_history_from_memory") {
        return;
    }
    let start = size(&mut at_the_start().app);
    let mut t = at_the_start();
    edit_everything(&mut t);
    // Some to redo as well.
    (0..20).for_each(|_| t.app.go(Move::Undo));
    t.open("ffx_000");
    assert!(t.app.history.next(Move::Undo).is_none() && t.app.history.next(Move::Redo).is_none());
    // The first one again, as the names in another save take more or less room.
    t.open("ffx_012");
    settle(&mut t);
    let left = size(&mut t.app) - start;
    eprintln!("the app: {start} bytes, left over: {left} bytes");
    assert!(left.abs() < NOTHING, "{left} bytes are left over");
}

/// egui keeps its buffers for the next frame. They count here too, and none of it adds up.
#[test]
fn editing_and_reverting_again_takes_no_more_memory() {
    if !alone("editing_and_reverting_again_takes_no_more_memory") {
        return;
    }
    let mut t = at_the_start();
    let mut round = || {
        revert_and_look(&mut t);
        t.open("ffx_012");
        settle(&mut t);
        held()
    };
    // egui's buffers are as large as they get after the first.
    let first = round();
    let more = round().max(round()) - first;
    assert!(more < NOTHING, "{more} bytes more");
}

/// The save chosen in Compare stays on purpose: it is no edit, and Revert is about the open file, not that one.
#[test]
fn revert_keeps_the_save_chosen_to_compare_with() {
    if !alone("revert_keeps_the_save_chosen_to_compare_with") {
        return;
    }
    let mut t = Test::new();
    details_window::tests::compare_with(&mut t.app.details, &t.folder.path("ffx_000"));
    t.frame(vec![]);
    large_edit(&mut t.app, 1, 0);
    t.app.revert();
    t.frame(vec![]);
    assert!(details_window::tests::result(&t.app.details).is_some());
}
