//! The app without a window, for the tests: a folder of saves, what is on screen, and a mouse and keyboard.

use crate::history::Snapshot;
use crate::tests::fixtures;
use crate::App;
use eframe::egui::{self, accesskit, pos2, vec2, Event, FullOutput, Id, Key, LayerId, Modifiers, Order, PointerButton, Pos2, RawInput, Rect, Role, Shape, Vec2, ViewportId};
use ffx_core::save::Save;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

pub const SCREEN: Rect = Rect { min: Pos2::ZERO, max: pos2(1600.0, 1400.0) };

/// A folder of saves whose files have an old date, so that writing one shows even if its bytes stay the same.
pub struct Folder {
    pub dir: PathBuf,
    before: BTreeMap<PathBuf, (Vec<u8>, SystemTime)>,
}

impl Folder {
    pub fn new(files: &[(&str, &[u8])]) -> Folder {
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!("ffx-writes-{}-{}", std::process::id(), MADE.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, bytes) in files {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
            file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000)).unwrap();
        }
        let before = Self::read(&dir);
        Folder { dir, before }
    }

    fn read(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
        let entry = |e: std::io::Result<std::fs::DirEntry>| {
            let path = e.unwrap().path();
            let found = (std::fs::read(&path).unwrap(), path.metadata().unwrap().modified().unwrap());
            (path, found)
        };
        std::fs::read_dir(dir).unwrap().map(entry).collect()
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn untouched(&self) -> bool {
        Self::read(&self.dir) == self.before
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl App {
    /// The open save, without what is pending.
    pub fn opened(&self) -> &Save {
        &self.session.as_ref().unwrap().opened.save
    }

    /// Edit the open save, as a field or button does.
    #[track_caller]
    pub fn change<T>(&mut self, edit: impl FnOnce(&mut Save) -> Result<T, String>) {
        let s = self.session.as_mut().unwrap();
        edit(&mut s.opened.save).unwrap();
        s.dirty = true;
    }

    pub fn now(&self) -> Snapshot {
        self.snapshot().unwrap()
    }
}

/// Something on screen that reacts to a click.
pub struct Target {
    pub id: accesskit::NodeId,
    /// Empty for a field, a box with a list or a row of a table.
    pub label: String,
    pub rect: Rect,
}

/// The mouse button going down and up again.
pub fn click(pos: Pos2) -> [Event; 3] {
    [Event::PointerMoved(pos), button(pos, true), button(pos, false)]
}

pub fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

pub fn key(modifiers: Modifiers, key: Key) -> [Event; 2] {
    // As eframe sends it: Ctrl is the command key everywhere but on a Mac.
    let modifiers = Modifiers { ctrl: modifiers.command, ..modifiers };
    [true, false].map(|pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers })
}

/// Every text among some shapes, and where it is.
pub fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, Rect)> {
    let text = |s: &egui::epaint::ClippedShape| if let Shape::Text(t) = &s.shape { Some((t.galley.text().to_string(), t.visual_bounding_rect())) } else { None };
    shapes.iter().filter_map(text).collect()
}

/// Draw a frame. The textures in it are for a window to paint, and egui insists that they aren't just dropped.
pub fn run(ctx: &egui::Context, input: RawInput, add: impl FnMut(&mut egui::Ui)) -> FullOutput {
    let mut out = ctx.run_ui(input, add);
    out.textures_delta.clear();
    out
}

/// Draw one part of the app by itself.
pub fn draw(ctx: &egui::Context, size: Vec2, events: Vec<Event>, mut add: impl FnMut(&mut egui::Ui)) -> FullOutput {
    let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), events, ..Default::default() };
    run(ctx, input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| add(ui));
    })
}

/// The app and the folder it works in.
pub struct Test {
    pub folder: Folder,
    pub ctx: egui::Context,
    pub app: App,
    /// The size of the window.
    pub screen: Rect,
    /// What could be clicked in the last frame if it were scrolled into view.
    pub hidden: Vec<Target>,
}

impl Test {
    /// The later save open, beside the early one.
    pub fn new() -> Test {
        Test::with(fixtures::LATER)
    }

    /// The same with another save open.
    pub fn with(save: &[u8]) -> Test {
        Test::files(&[("ffx_012", save), ("ffx_000", fixtures::EARLY)])
    }

    /// A folder with these files, and the first of them open.
    pub fn files(files: &[(&str, &[u8])]) -> Test {
        let mut t = Test::nothing_open(files);
        t.open(files[0].0);
        t.frame(vec![]);
        t
    }

    pub fn nothing_open(files: &[(&str, &[u8])]) -> Test {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Test { folder: Folder::new(files), ctx, app: App::empty(), screen: SCREEN, hidden: vec![] }
    }

    pub fn open(&mut self, name: &str) {
        self.app.open(&self.folder.path(name));
    }

    /// Draw a frame, whatever it takes in and gives out.
    pub fn run(&mut self, input: RawInput) -> FullOutput {
        run(&self.ctx, input, |ui| self.app.frame(ui))
    }

    /// Draw a frame, and return what can be clicked in it.
    pub fn frame(&mut self, events: Vec<Event>) -> Vec<Target> {
        self.frame_with_shapes(events).0
    }

    /// `frame`, with everything it drew.
    pub fn frame_with_shapes(&mut self, events: Vec<Event>) -> (Vec<Target>, Vec<egui::epaint::ClippedShape>) {
        let out = self.run(RawInput { screen_rect: Some(self.screen), events, focused: true, ..Default::default() });
        let nodes = out.platform_output.accesskit_update.map(|u| u.nodes).unwrap_or_default();
        let visible: HashMap<_, _> = self.ctx.viewport(|v| v.prev_pass.widgets.layers().flat_map(|(_, all)| all).map(|w| (w.id.accesskit_id(), w.interact_rect)).collect());
        let target = |(id, n): (accesskit::NodeId, accesskit::Node)| {
            let rect = bounds(&n).filter(|_| n.supports_action(accesskit::Action::Click) && !n.is_disabled())?;
            // egui names a field after its hover text. Here only what shows its own name has one.
            let named = matches!(n.role(), Role::Button | Role::CheckBox | Role::RadioButton | Role::Link);
            Some(Target { id, label: n.label().filter(|_| named).unwrap_or_default().to_string(), rect })
        };
        let mut targets: Vec<Target> = nodes.into_iter().filter_map(target).filter(|t| self.screen.contains(t.rect.center())).collect();
        // From the top, then from the left. egui lists them in any order.
        // What is scrolled out of sight can be under something else.
        self.hidden = targets.extract_if(.., |t| !visible.get(&t.id).is_some_and(|r| r.contains(t.rect.center()))).collect();
        targets.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()).then(a.rect.left().total_cmp(&b.rect.left())));
        (targets, out.shapes)
    }

    /// What can be clicked, once egui has laid out what is new on screen.
    pub fn shown(&mut self) -> Vec<Target> {
        self.frame(vec![]);
        self.frame(vec![])
    }

    /// Bring one of the extra windows to the front. They are drawn inside the main one here.
    pub fn raise(&mut self, window: &str) {
        let id = Id::unique(ViewportId::from_hash_of(window));
        self.ctx.move_to_top(LayerId::new(Order::Middle, id));
    }

    /// Every text on screen.
    pub fn texts(&mut self) -> Vec<String> {
        self.frame(vec![]);
        texts(&self.frame_with_shapes(vec![]).1).into_iter().map(|t| t.0).collect()
    }

    /// Everything on screen in a window of this size, also what is grayed out.
    pub fn nodes(&mut self, size: Vec2) -> Vec<accesskit::Node> {
        let mut input = || self.run(RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), ..Default::default() });
        (0..2).for_each(|_| drop(input()));
        input().platform_output.accesskit_update.unwrap().nodes.into_iter().map(|(_, n)| n).collect()
    }

    /// Whether there is something to click with this label.
    pub fn has(&mut self, label: &str) -> bool {
        self.shown().iter().any(|t| t.label == label)
    }

    pub fn at(&mut self, label: &str) -> Rect {
        self.find(label, |l| l == label)
    }

    /// Where something is whose label starts like this, such as "Learned (3)".
    pub fn at_start(&mut self, start: &str) -> Rect {
        self.find(start, |l| l.starts_with(start))
    }

    fn find(&mut self, wanted: &str, fits: impl Fn(&str) -> bool) -> Rect {
        let shown = self.shown();
        let labels = || shown.iter().map(|t| &t.label).collect::<Vec<_>>();
        shown.iter().find(|t| fits(&t.label)).unwrap_or_else(|| panic!("no {wanted} among {:?}", labels())).rect
    }

    /// Where each copy of a text is on screen.
    pub fn places(&mut self, text: &str) -> Vec<Rect> {
        self.frame(vec![]);
        texts(&self.frame_with_shapes(vec![]).1).into_iter().filter(|t| t.0 == text).map(|t| t.1).collect()
    }

    /// The middle of the field or box right after a text, in the same line.
    #[track_caller]
    pub fn beside(&mut self, text: &str) -> Pos2 {
        let at = *self.places(text).first().unwrap_or_else(|| panic!("no {text}"));
        let line = |t: &Target| t.rect.y_range().contains(at.center().y) && t.rect.left() >= at.right();
        let found = self.shown().into_iter().filter(line).min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()));
        found.unwrap_or_else(|| panic!("nothing beside {text}")).rect.center()
    }

    /// Click somewhere, and return what can be clicked after that.
    pub fn tap(&mut self, pos: Pos2) -> Vec<Target> {
        self.frame(click(pos).into());
        self.frame(vec![])
    }

    pub fn click(&mut self, label: &str) {
        let at = self.at(label);
        self.tap(at.center());
    }

    pub fn click_start(&mut self, start: &str) {
        let at = self.at_start(start);
        self.tap(at.center());
    }

    pub fn press(&mut self, modifiers: Modifiers, k: Key) {
        self.frame(key(modifiers, k).into());
        self.shown();
    }

    pub fn undo(&mut self) {
        self.press(Modifiers::COMMAND, Key::Z);
    }

    pub fn redo(&mut self) {
        self.press(Modifiers::COMMAND, Key::Y);
    }

    /// Every text on screen while the mouse rests here.
    pub fn pointing_at(&mut self, at: Pos2) -> String {
        let delay = self.ctx.global_style().interaction.tooltip_delay;
        self.ctx.global_style_mut(|s| s.interaction.tooltip_delay = 0.0);
        // As a mouse moves: egui waits until it has, and then until it rests.
        (0..5).for_each(|i| drop(self.frame(vec![Event::PointerMoved(at + vec2(i as f32 - 4.0, 0.0))])));
        (0..20).for_each(|_| drop(self.frame(vec![])));
        let texts = self.texts().join("\n");
        self.ctx.global_style_mut(|s| s.interaction.tooltip_delay = delay);
        texts
    }
}

pub fn bounds(n: &accesskit::Node) -> Option<Rect> {
    let b = n.bounds()?;
    Some(Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32)))
}
