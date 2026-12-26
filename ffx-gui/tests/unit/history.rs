//! Undo and redo in the whole app, run without a window. That they cover every tab and window is tested in
//! `tests::write`, which undoes and redoes everything it clicked.

use crate::history::{History, Move};
use crate::tests::write::{frame, tap, Folder, Target};
use crate::tests::fixtures;
use crate::{widgets, App, Tab};
use eframe::egui::{self, pos2, Event, Key, Modifiers, Pos2, Rect};
use ffx_core::{actions, chapter, misc};

const CTRL_SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::COMMAND };

impl History {
    /// How many steps there are to undo or redo.
    pub fn len(&self, m: Move) -> usize {
        match m {
            Move::Undo => self.undo.len(),
            Move::Redo => self.redo.len(),
        }
    }
}

pub struct Test {
    pub folder: Folder,
    pub ctx: egui::Context,
    pub app: App,
}

impl Test {
    pub fn new(name: &str) -> Test {
        Test::with(name, fixtures::LATER)
    }

    /// Open `file` as `ffx_012`, beside another save.
    pub fn with(name: &str, file: &[u8]) -> Test {
        let folder = Folder::new(name, &[("ffx_012", file), ("ffx_000", fixtures::EARLY)]);
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::empty();
        app.open(&folder.dir.join("ffx_012"));
        let mut t = Test { folder, ctx, app };
        t.frame(vec![]);
        t
    }

    pub fn frame(&mut self, events: Vec<Event>) -> Vec<Target> {
        frame(&self.ctx, &mut self.app, events)
    }

    /// Everything on screen in a window this wide.
    fn nodes(&mut self, width: f32) -> Vec<egui::accesskit::Node> {
        let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 600.0))), ..Default::default() };
        let out = self.ctx.run(input, |ctx| self.app.frame(ctx));
        out.platform_output.accesskit_update.unwrap().nodes.into_iter().map(|(_, n)| n).collect()
    }

    fn at(&mut self, label: &str) -> Option<Rect> {
        self.frame(vec![]).iter().find(|t| t.label == label).map(|t| t.rect)
    }

    pub fn click(&mut self, label: &str) {
        let at = self.at(label).unwrap_or_else(|| panic!("no {label}"));
        tap(&self.ctx, &mut self.app, at.center());
        self.frame(vec![]);
    }

    fn press(&mut self, modifiers: Modifiers, key: Key) {
        // As eframe sends it: Ctrl is the command key everywhere but on a Mac.
        let modifiers = Modifiers { ctrl: modifiers.command, ..modifiers };
        let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![event(true), event(false)]);
        self.frame(vec![]);
        self.frame(vec![]);
    }

    pub fn undo(&mut self) {
        self.press(Modifiers::COMMAND, Key::Z);
    }

    pub fn redo(&mut self) {
        self.press(Modifiers::COMMAND, Key::Y);
    }

    fn gil(&self) -> u32 {
        misc::GIL_FIELD.read(&self.app.session.as_ref().unwrap().opened.save).unwrap()
    }

    fn set_gil(&mut self, v: u32) {
        let s = self.app.session.as_mut().unwrap();
        misc::GIL_FIELD.write(&mut s.opened.save, v).unwrap();
        s.dirty = true;
        self.frame(vec![]);
    }

    /// Where the gil field is.
    fn gil_field(&mut self) -> Pos2 {
        self.app.tab = Tab::Misc;
        self.frame(vec![]);
        let mut shown = self.frame(vec![]);
        // From the top, because a click further down can open a section and move everything.
        shown.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
        let before = self.gil();
        // Fields have no label. It is the first one that the arrow key changes.
        for t in shown.iter().filter(|t| t.label.is_empty()) {
            let at = t.rect.center();
            tap(&self.ctx, &mut self.app, at);
            self.press(Modifiers::NONE, Key::ArrowUp);
            let found = self.gil() != before;
            self.app.revert();
            self.app.tab = Tab::Misc;
            self.press(Modifiers::NONE, Key::Escape);
            if found {
                self.app.history = crate::History::new(self.app.snapshot().unwrap());
                return at;
            }
        }
        panic!("no field for gil");
    }

    fn title(&self, m: Move) -> Option<&str> {
        self.app.history.next(m).map(|n| n.title.as_str())
    }

    fn steps(&mut self) -> usize {
        let mut n = 0;
        while self.app.history.next(Move::Undo).is_some() {
            self.app.go(Move::Undo);
            n += 1;
        }
        n
    }
}

#[test]
fn the_buttons_and_shortcuts_undo_and_redo() {
    let mut t = Test::new("undo-buttons");
    let gil = t.gil();
    assert!(t.at("Undo").is_none() && t.at("Redo").is_none(), "both are disabled");
    t.set_gil(1);
    t.set_gil(2);
    assert_eq!(t.title(Move::Undo).unwrap(), "Misc: Gil 1 ➡ 2");
    t.click("Undo");
    assert_eq!(t.gil(), 1);
    t.undo();
    assert_eq!(t.gil(), gil);
    assert!(!t.app.unsaved() && t.at("Undo").is_none());
    t.click("Redo");
    assert_eq!((t.gil(), t.app.unsaved()), (1, true));
    t.press(CTRL_SHIFT, Key::Z);
    assert_eq!(t.gil(), 2);
    t.undo();
    t.redo();
    assert_eq!(t.gil(), 2);
    t.undo();
    t.set_gil(3);
    assert!(t.at("Redo").is_none(), "a new edit ends what could be redone");
    assert!(t.folder.untouched());
}

#[test]
fn typing_a_number_is_one_step() {
    let mut t = Test::new("undo-typing");
    let gil = t.gil();
    let field = t.gil_field();
    tap(&t.ctx, &mut t.app, field);
    for c in ["1", "2", "3"] {
        t.frame(vec![Event::Text(c.into())]);
    }
    assert_eq!(t.gil(), 123);
    // In the field, the shortcut takes back the typing.
    t.undo();
    assert_ne!(t.gil(), 123);
    assert!(t.title(Move::Redo).is_none(), "the history wasn't used");
    t.redo();
    assert_eq!(t.gil(), 123);
    // The button ends typing and undoes the number.
    t.click("Undo");
    t.frame(vec![]);
    assert_eq!(t.gil(), gil);
    t.redo();
    assert_eq!(t.gil(), 123);
    t.press(Modifiers::NONE, Key::Enter);
    t.undo();
    assert_eq!((t.gil(), t.steps()), (gil, 0));
}

/// A field that was only clicked, such as the next one after Tab, leaves the shortcut to the history.
#[test]
fn a_field_without_typing_leaves_the_shortcut_alone() {
    let mut t = Test::new("undo-field");
    let field = t.gil_field();
    let gil = t.gil();
    t.set_gil(5);
    tap(&t.ctx, &mut t.app, field);
    t.undo();
    assert_eq!(t.gil(), gil, "and the field doesn't write its old text back");
}

#[test]
fn every_drag_is_one_step() {
    let mut t = Test::new("undo-drag");
    let field = t.gil_field();
    // Below the most that can be entered, or there is no way up.
    t.set_gil(1000);
    t.app.history = crate::History::new(t.app.snapshot().unwrap());
    let gil = t.gil();
    let button = |pos, pressed| Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    let mut after = vec![];
    for _ in 0..2 {
        t.frame(vec![Event::PointerMoved(field)]);
        t.frame(vec![button(field, true)]);
        for x in [20.0, 40.0, 60.0] {
            t.frame(vec![Event::PointerMoved(field + egui::vec2(x, 0.0))]);
        }
        t.frame(vec![button(field + egui::vec2(60.0, 0.0), false)]);
        t.frame(vec![]);
        after.push(t.gil());
    }
    assert!(gil < after[0] && after[0] < after[1], "{gil} {after:?}");
    t.undo();
    assert_eq!(t.gil(), after[0]);
    t.undo();
    assert_eq!((t.gil(), t.steps()), (gil, 0));
}

#[test]
fn a_button_that_does_a_lot_is_one_step() {
    let mut t = Test::new("undo-max");
    let start = t.app.snapshot().unwrap();
    t.click("Max Stats");
    let name = t.app.history.next(Move::Undo).unwrap().clone();
    assert_eq!(name.title, "Max Stats");
    assert!(name.detail.starts_with("Tidus: ") && name.detail.contains("sphere grid"), "{}", name.detail);
    assert!(!t.app.sphere.pending.is_empty());
    t.undo();
    assert!(t.app.sphere.pending.is_empty() && t.app.snapshot().unwrap().save.buf == start.save.buf);
    assert!(!t.app.unsaved());
    assert_eq!(t.app.status, "Undone: Max Stats");
    t.redo();
    assert!(!t.app.sphere.pending.is_empty());
}

#[test]
fn a_name_still_being_typed_can_be_undone() {
    let mut t = Test::new("undo-name");
    let name = |t: &Test| misc::character_name(&t.app.session.as_ref().unwrap().opened.save, 0).unwrap();
    let old = name(&t);
    let heading = t.at("Max Stats").unwrap();
    // The name's box is in the row above.
    let found = (0..60).map(|i| pos2(heading.left() - 200.0 + 10.0 * i as f32, heading.top() - 24.0)).find(|&at| {
        tap(&t.ctx, &mut t.app, at);
        t.ctx.wants_keyboard_input()
    });
    assert!(found.is_some(), "the box");
    t.frame(vec![Event::Text("X".into())]);
    assert!(t.app.unsaved() && name(&t) == old);
    t.click("Undo");
    t.frame(vec![]);
    assert!(!t.app.unsaved() && name(&t) == old);
    assert!(t.title(Move::Undo).is_none());
    t.redo();
    assert!(name(&t).contains('X'), "{}", name(&t));
}

/// An overdrive mode's remembered count can change without the save. That is no step, but undoing the next one keeps it.
#[test]
fn a_remembered_count_is_no_step_and_stays() {
    let mut t = Test::new("undo-counts");
    let mut s = t.app.session.as_ref().unwrap().opened.save.clone();
    actions::get_all_overdrive_modes_everyone(&mut s, &mut t.app.chars.mode_counts).unwrap();
    let counts = t.app.chars.mode_counts.clone();
    assert!(counts != Default::default());
    t.app.record(Default::default());
    assert!(t.app.history.next(Move::Undo).is_none());
    misc::set_character_name(&mut t.app.session.as_mut().unwrap().opened.save, 0, "Jecht").unwrap();
    t.app.record(Default::default());
    t.app.go(Move::Undo);
    assert!(t.app.chars.mode_counts == counts);
}

/// The Name box still holds the old name when something else writes one. That isn't typing, so Revert and Save leave it.
#[test]
fn a_name_changed_elsewhere_stays() {
    let mut t = Test::new("undo-name-elsewhere");
    let name = |t: &Test| misc::character_name(&t.app.session.as_ref().unwrap().opened.save, 0).unwrap();
    let old = name(&t);
    let s = t.app.session.as_mut().unwrap();
    misc::set_character_name(&mut s.opened.save, 0, "Shuyin").unwrap();
    s.dirty = true;
    t.app.revert();
    assert_eq!(name(&t), old);
    t.app.go(Move::Undo);
    assert_eq!(name(&t), "Shuyin");
    t.frame(vec![]);
    let s = t.app.session.as_mut().unwrap();
    misc::set_character_name(&mut s.opened.save, 0, "Jecht").unwrap();
    s.dirty = true;
    t.app.save();
    assert_eq!(name(&t), "Jecht");
}

#[test]
fn revert_can_be_undone() {
    let mut t = Test::new("undo-revert");
    let gil = t.gil();
    t.set_gil(1);
    let save = t.app.session.as_ref().unwrap().opened.save.clone();
    t.app.sphere.pending.toggle(&save, 6, 1);
    t.frame(vec![]);
    let pending = t.app.sphere.pending.clone();
    assert!(!pending.is_empty());
    t.click("Revert");
    assert!(t.gil() == gil && !t.app.unsaved());
    assert_eq!(t.title(Move::Undo), Some("Revert"));
    t.undo();
    assert!(t.gil() == 1 && t.app.sphere.pending == pending && t.app.unsaved());
    t.undo();
    t.undo();
    assert!(!t.app.unsaved());
    // Reverting nothing isn't a step, and keeps what can be redone.
    t.click("Revert");
    assert!(t.title(Move::Undo).is_none() && t.title(Move::Redo).is_some());
    assert!(t.folder.untouched());
}

#[test]
fn undo_goes_back_past_a_save_but_not_past_opening() {
    let mut t = Test::new("undo-save");
    let gil = t.gil();
    t.set_gil(1);
    let save = t.app.session.as_ref().unwrap().opened.save.clone();
    t.app.sphere.pending.toggle(&save, 6, 1);
    t.frame(vec![]);
    t.app.save();
    t.frame(vec![]);
    let file = std::fs::read(t.folder.dir.join("ffx_012")).unwrap();
    assert!(!t.app.unsaved());
    // Saving isn't a step. The first undo takes back the node, which is in the file now.
    t.undo();
    assert!(t.app.unsaved() && t.gil() == 1);
    assert!(t.app.changes().text().contains("1 sphere grid"), "{}", t.app.changes().text());
    t.undo();
    assert!(t.app.unsaved() && t.gil() == gil);
    t.redo();
    t.redo();
    assert!(!t.app.unsaved(), "the same as the file again: {}", t.app.changes().text());
    assert_eq!(std::fs::read(t.folder.dir.join("ffx_012")).unwrap(), file);

    let other = t.folder.dir.join("ffx_000");
    t.app.open(&other);
    t.frame(vec![]);
    assert!(t.title(Move::Undo).is_none() && t.title(Move::Redo).is_none());
}

/// A click just beside a button doesn't reach the next one, and Revert is well away from everything else, also in
/// the smallest window.
#[test]
fn the_top_bar_leaves_room_between_its_buttons() {
    let mut t = Test::new("undo-room");
    t.set_gil(1);
    t.set_gil(2);
    t.undo();
    for width in [900.0, 1180.0] {
        let mut row = vec![];
        for _ in 0..3 {
            row = t.nodes(width).iter().filter_map(|n| Some((n.label()?.to_string(), n.bounds()?))).collect();
        }
        let x = |label: &str| row.iter().find(|(l, _)| l == label).map(|(_, b)| (b.x0 as f32, b.x1 as f32)).unwrap_or_else(|| panic!("no {label}"));
        let names = ["Open…", "New ⏷", "Save", "Save As…", "Export ⏷", "Undo", "Redo", "Revert", "Help", "About"].map(|l| (l, x(l)));
        for w in names.windows(2) {
            let ((a, (_, end)), (b, (start, _))) = (w[0], w[1]);
            let least = if a == "Revert" || b == "Revert" { 3.0 * widgets::BAR_GAP } else { widgets::BAR_GAP };
            assert!(start - end >= least - 0.5, "{width}: only {} between {a} and {b}", start - end);
        }
        let undo = names[5].1;
        assert!(undo.1 - undo.0 >= 36.0);
        assert!(names[9].1 .1 <= width);
    }
}

/// Auto-build puts nodes in the pending changes and gil, items and battles in the save. Undo takes both back.
#[test]
fn a_skip_with_auto_build_is_one_step() {
    let mut t = Test::new("undo-auto-build");
    let save = |t: &Test| t.app.session.as_ref().unwrap().opened.save.clone();
    t.set_gil(100);
    let before = save(&t);
    t.click("Chapter Skip");
    // The rows have no label. Rows ahead of the save's own are at the bottom.
    let rows: Vec<Pos2> = t.frame(vec![]).iter().filter(|t| t.label.is_empty() && t.rect.width() > 400.0).map(|t| t.rect.center()).collect();
    let go = rows.iter().rev().find_map(|&at| {
        let shown = tap(&t.ctx, &mut t.app, at);
        shown.into_iter().find(|t| t.label.starts_with("Chapter skip to") && t.label.ends_with("Mi'ihen Highroad"))
    });
    tap(&t.ctx, &mut t.app, go.expect("a row for the highroad").rect.center());
    assert!(save(&t).buf == before.buf, "it asks first");
    let button = t.frame(vec![]).into_iter().rfind(|t| t.label == "Auto-build").unwrap();
    tap(&t.ctx, &mut t.app, button.rect.center());
    t.frame(vec![]);
    let place = chapter::current_place(&save(&t));
    assert_eq!(place, "Mi'ihen Highroad");
    assert!(chapter::all().iter().any(|c| c.place() == place && c.goal.supplies.gil == t.gil()), "{}", t.gil());
    assert!(!t.app.sphere.pending.is_empty());
    assert_eq!(t.app.sphere.pending.mismatched(&save(&t)), [], "full HP and MP, the aeons too");
    assert_eq!(t.title(Move::Undo), Some("Chapter Skip"));
    t.undo();
    assert!(save(&t).buf == before.buf && t.app.sphere.pending.is_empty());
}

/// The name box is on screen while the skip renames that character, and saving must not write its old text back.
#[test]
fn a_skip_renames_the_character_who_is_open() {
    let name = |t: &Test, ch| misc::character_name(&t.app.session.as_ref().unwrap().opened.save, ch).unwrap();
    let mut t = Test::new("skip-name");
    t.app.chars.ch = 11;
    t.frame(vec![]);
    assert_eq!(name(&t, 11), "????");
    t.click("Chapter Skip");
    // Neither the filter nor the rows have a label.
    let find = |t: &mut Test, wide: std::ops::Range<f32>| t.frame(vec![]).iter().filter(|t| t.label.is_empty() && wide.contains(&t.rect.width())).map(|t| t.rect.center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    let filter = find(&mut t, 225.0..230.0);
    tap(&t.ctx, &mut t.app, filter);
    t.frame(vec![Event::Text("Shiva".into())]);
    let first_with_shiva = find(&mut t, 1000.0..f32::MAX);
    tap(&t.ctx, &mut t.app, first_with_shiva);
    t.click("Chapter skip to 58: Macalania Temple");
    t.click("Do it yourself");
    assert_eq!(name(&t, 11), "Shiva");
    t.app.save();
    t.frame(vec![]);
    assert_eq!(name(&t, 11), "Shiva");

    t.app.chars.ch = 6;
    t.frame(vec![]);
    t.app.chapter.open = false;
    let s = t.app.session.as_mut().unwrap();
    chapter::new_game_plus(&mut s.opened.save).unwrap();
    s.dirty = true;
    t.frame(vec![]);
    assert_eq!(name(&t, 6), "????");
    t.app.save();
    t.frame(vec![]);
    assert_eq!(name(&t, 6), "????");
}

/// The play time in the file's row follows unsaved edits, and stays in the row and clear of the rest of it, also in
/// the smallest window and with the longest text.
#[test]
fn the_play_time_follows_edits_and_undo() {
    let mut t = Test::new("undo-play-time");
    let shown = |t: &mut Test, width: f32| {
        let mut texts = vec![];
        for _ in 0..3 {
            texts = t.nodes(width).iter().filter_map(|n| Some((n.value().or(n.label())?.to_string(), n.bounds()?))).collect::<Vec<_>>();
        }
        let find = |start: &str| texts.iter().find(|(l, _)| l.starts_with(start)).unwrap_or_else(|| panic!("no {start}")).clone();
        let ((time, at), (_, details), (_, language)) = (find("Play time: "), find("Details"), find("Detected language: "));
        assert!(at.x0 > details.x1 && at.y0 < details.y1 && at.y1 > details.y0, "{width}: beside Details");
        assert!(at.x1 <= width as f64 && (language.x0 > at.x1 || language.y0 >= at.y1), "{width}: clear of the language");
        time
    };
    let secs = t.app.session.as_ref().unwrap().opened.save.uint(misc::PLAY_TIME_FIELD.offset, 4).unwrap();
    let old = shown(&mut t, 1180.0);
    assert_eq!(old, format!("Play time: {}", crate::misc_tab::clock(secs)));
    for (value, text) in [(3_661, "Play time: 1:01:01"), (u32::MAX, "Play time: 1193046:28:15")] {
        let s = t.app.session.as_mut().unwrap();
        misc::PLAY_TIME_FIELD.write(&mut s.opened.save, value).unwrap();
        s.dirty = true;
        t.frame(vec![]);
        for width in [900.0, 1180.0] {
            assert_eq!(shown(&mut t, width), text);
        }
        t.undo();
        assert_eq!(shown(&mut t, 1180.0), old);
        t.redo();
        assert_eq!(shown(&mut t, 1180.0), text);
        t.undo();
    }
}

/// Bundles add to the lines that are there, and each is one step to undo.
#[test]
fn an_item_bundle_is_one_step() {
    use ffx_core::bundles::{BUNDLES, MISC};
    use ffx_core::edit;
    let mut t = Test::new("bundle");
    t.app.tab = Tab::Items;
    // The file has 97, with little room for more.
    edit::set_slot_quantity(&mut t.app.session.as_mut().unwrap().opened.save, 0, 50).unwrap();
    t.frame(vec![]);
    let save = |t: &Test| t.app.session.as_ref().unwrap().opened.save.clone();
    let potions = |t: &Test| edit::inventory(&save(t)).unwrap().iter().filter(|s| s.name() == "Potion").map(|s| s.quantity).collect::<Vec<_>>();
    let (start, had) = (save(&t), potions(&t));
    assert_eq!(had, [50]);
    for n in 1..=2 {
        t.click("Actions ⏷");
        t.click("Healing");
        t.click(if n == 1 { "All of these" } else { "10 × Potion" });
        assert_eq!(potions(&t), [(had[0] + 10 * n).min(99)]);
    }
    t.app.go(Move::Undo);
    assert_eq!(potions(&t), [(had[0] + 10).min(99)]);
    t.app.go(Move::Undo);
    assert!(save(&t).same_content(&start));

    // Sorting is one step too, and its button is off when there is nothing to move.
    t.click("Actions ⏷");
    t.click("Sort by");
    t.click("Type, ascending");
    assert!(edit::is_sorted_by_type(&save(&t), false) && !save(&t).same_content(&start));
    t.click("Actions ⏷");
    t.click("Sort by");
    assert!(t.at("Type, ascending").is_none() && t.at("Type, descending").is_some());
    t.click("Actions ⏷");
    t.app.go(Move::Undo);
    assert!(save(&t).same_content(&start));

    // What this point of the story calls for, and no gil.
    let gil = t.gil();
    t.click("Actions ⏷");
    t.click("Add suggested missing items");
    assert!(!save(&t).same_content(&start) && t.gil() == gil);
    t.click("Actions ⏷");
    assert!(t.at("Add suggested missing items").is_none(), "nothing is missing any more");
    t.click("Actions ⏷");
    t.app.go(Move::Undo);
    assert!(save(&t).same_content(&start));

    // Without room for what is new in it, the button is off.
    let s = &mut t.app.session.as_mut().unwrap().opened.save;
    ffx_core::actions::get_99_of_every_item(s).unwrap();
    s.set(edit::ITEM_CODES_OFFSET, &edit::EMPTY_SLOT).unwrap();
    s.set(edit::ITEM_QUANTITIES_OFFSET, &[0]).unwrap();
    t.click("Actions ⏷");
    t.click("Healing");
    assert!(t.at("All of these").is_some() && t.at("10 × Potion").is_some(), "Potion is new, and has a slot");
    assert!(t.at("10 × Ether").is_none(), "at 99");
    // In the smallest window, each list is on the screen as a whole.
    let lists = BUNDLES.iter().map(|b| (b.name, b)).chain(MISC.iter().map(|b| ("Misc", b)));
    for (menu, bundle) in lists {
        t.click(menu);
        (0..2).for_each(|_| drop(t.nodes(900.0)));
        let nodes = t.nodes(900.0);
        let places: Vec<_> = bundle.items.iter().map(|(name, n)| {
            let b = nodes.iter().find(|x| x.label() == Some(&format!("{n} × {name}"))).unwrap().bounds().unwrap();
            assert!(b.x0 >= 0.0 && b.x1 <= 900.0 && b.y0 >= 0.0 && b.y1 <= 600.0, "{name}: {b:?}");
            (b.y0, b.x0)
        }).collect();
        // From left to right, then down.
        assert!(places.is_sorted(), "{}: {places:?}", bundle.name);
    }
    t.click("Remedies");
    assert!(t.at("All of these").is_none() && t.at("10 × Remedy").is_none(), "all at 99");
    t.click("Actions ⏷");
    t.app.session.as_mut().unwrap().opened.save = start.clone();

    t.click("Actions ⏷");
    t.click("Clear Inventory");
    assert_eq!(potions(&t), had, "it asks first");
    t.click("Clear Inventory");
    assert!(edit::inventory(&save(&t)).unwrap().iter().all(|s| s.is_empty()));
    t.app.go(Move::Undo);
    assert!(save(&t).same_content(&start));
}

/// The hover text of a bundle lists what is in it, and says why when it is grayed out.
#[test]
fn a_bundle_says_what_is_in_it_and_why_it_is_off() {
    use crate::tests::write::frame_with_shapes;
    use egui::Shape;
    let mut t = Test::new("bundle-tip");
    t.app.tab = Tab::Items;
    let pointing_at = |t: &mut Test, menu: Option<&str>, label: &str| {
        t.ctx.style_mut(|s| s.interaction.tooltip_delay = 0.0);
        t.click("Actions ⏷");
        menu.into_iter().for_each(|m| t.click(m));
        // Also finds what is grayed out.
        let nodes = t.nodes(1600.0);
        let bounds = nodes.iter().find(|n| n.label() == Some(label)).unwrap().bounds().unwrap();
        let at = pos2((bounds.x0 + bounds.x1) as f32 / 2.0, (bounds.y0 + bounds.y1) as f32 / 2.0);
        // As a mouse moves: egui waits until it has, and then until it rests.
        (0..5).for_each(|i| drop(t.frame(vec![Event::PointerMoved(pos2(at.x - 5.0 + i as f32, at.y))])));
        (0..20).for_each(|_| drop(t.frame(vec![])));
        let shapes = frame_with_shapes(&t.ctx, &mut t.app, vec![]).1;
        t.click("Actions ⏷");
        let text = |s: &Shape| if let Shape::Text(t) = s { t.galley.text().to_string() } else { String::new() };
        shapes.iter().map(|s| text(&s.shape) + "\n").collect::<String>()
    };
    let shown = pointing_at(&mut t, Some("Spheres"), "All of these");
    assert!(shown.contains("20 × Power Sphere") && shown.contains("10 × Warp Sphere"), "{shown}");
    actions::get_99_of_every_item(&mut t.app.session.as_mut().unwrap().opened.save).unwrap();
    let shown = pointing_at(&mut t, Some("Spheres"), "All of these");
    assert!(shown.contains("You already have 99 of each."), "{shown}");
    let shown = pointing_at(&mut t, None, "Add suggested missing items");
    assert!(shown.contains("Nothing is missing."), "{shown}");
}
