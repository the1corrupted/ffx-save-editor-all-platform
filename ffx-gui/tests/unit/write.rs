//! Only a save may write to disk. These tests run the whole app without a window, click everything
//! that isn't a save button, and check that the file and its folder stay exactly as they were.

use crate::first_screen::{FROM_ANOTHER, FROM_A_SAVE, GENERATE, OPEN_SAVES_FOLDER};
use crate::history::Move;
use crate::questions::CloseChoice;
use crate::tests::fixtures;
use crate::{details_window, misc_tab, App, Tab, ToOpen};
use eframe::egui::{self, accesskit, pos2, vec2, Pos2, Rect};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The buttons that write a file, and those that only open the system's file dialog.
pub const NOT_CLICKED: [&str; 10] = ["Save", "Save As…", "Save all", "Export", "Open…", "New ⏷", FROM_A_SAVE, FROM_ANOTHER, "Import players from another save…", details_window::CHOOSE];
const SPHERE_GRID: &str = "Sphere Grid (";
/// How the buttons that open the tabs and windows start. A new one belongs here, with a test below.
pub const VIEWS: [&str; 11] = ["Characters", "Equipment", "Items", "Misc / Flags", SPHERE_GRID, "Blitzball", "Chapter Skip", "About", "Help", "Details", "⚠ ⏷"];
pub const SCREEN: Rect = Rect { min: Pos2::ZERO, max: pos2(1600.0, 1400.0) };
const CLICKS_PER_VIEW: usize = 200;

/// A folder of saves whose files have an old date, so that writing one shows even if its bytes stay the same.
pub struct Folder {
    pub dir: PathBuf,
    before: BTreeMap<PathBuf, (Vec<u8>, SystemTime)>,
}

impl Folder {
    pub fn new(name: &str, files: &[(&str, &[u8])]) -> Folder {
        let dir = std::env::temp_dir().join(format!("ffx-writes-{}-{name}", std::process::id()));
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

    pub fn untouched(&self) -> bool {
        Self::read(&self.dir) == self.before
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Something on screen that reacts to a click.
pub struct Target {
    pub id: accesskit::NodeId,
    pub label: String,
    pub rect: Rect,
}

pub fn frame(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> Vec<Target> {
    frame_with_shapes(ctx, app, events).0
}

/// `frame`, with everything it drew.
pub fn frame_with_shapes(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> (Vec<Target>, Vec<egui::epaint::ClippedShape>) {
    let input = egui::RawInput { screen_rect: Some(SCREEN), events, focused: true, ..Default::default() };
    let out = ctx.run(input, |ctx| app.frame(ctx));
    let nodes = out.platform_output.accesskit_update.map(|u| u.nodes).unwrap_or_default();
    let target = |(id, n): (accesskit::NodeId, accesskit::Node)| {
        let b = n.bounds().filter(|_| n.supports_action(accesskit::Action::Click) && !n.is_disabled())?;
        let rect = Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32));
        Some(Target { id, label: n.label().unwrap_or_default().to_string(), rect })
    };
    let targets = nodes.into_iter().filter_map(target).filter(|t| SCREEN.contains(t.rect.center())).collect();
    (targets, out.shapes)
}

/// Click, and return what is on screen after that.
pub fn tap(ctx: &egui::Context, app: &mut App, pos: Pos2) -> Vec<Target> {
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
    frame(ctx, app, vec![egui::Event::PointerMoved(pos), button(true), button(false)]);
    frame(ctx, app, vec![])
}

/// Click, then type a digit and Enter if that put the cursor in a field. Returns what is on screen after that.
fn click(ctx: &egui::Context, app: &mut App, pos: Pos2) -> Vec<Target> {
    let enter = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
    let shown = tap(ctx, app, pos);
    if !ctx.wants_keyboard_input() {
        return shown;
    }
    frame(ctx, app, vec![egui::Event::Text("7".into()), enter(true), enter(false)]);
    frame(ctx, app, vec![])
}

/// Click the button that opens `view`, then click around in there. What was clicked least comes first,
/// and a button that opens a menu is clicked again until the menu's items have had their turn. Every
/// fourth click in the sphere grid is anywhere at all, which reaches its map.
fn click_everything(view: &str) {
    click_everything_in(view, view, |_| {});
}

/// The same in one part of the view, which `prepare` turns to. `name` is for the folder.
fn click_everything_in(view: &str, name: &str, prepare: impl FnOnce(&mut App)) {
    let folder = Folder::new(&name.replace(['/', ' ', '('], ""), &[("ffx_012", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    prepare(&mut app);

    frame(&ctx, &mut app, vec![]);
    let behind = frame(&ctx, &mut app, vec![]);
    let opener = behind.iter().find(|t| t.label.starts_with(view)).unwrap_or_else(|| panic!("no {view} button"));
    let is_tab = Tab::ALL.iter().any(|t| t.name() == view);
    // The extra windows are drawn over the main one here, so leave alone what is behind them.
    let place = |t: &Target| format!("{} {:?}", t.label, t.rect);
    let behind: HashSet<_> = if is_tab { HashSet::new() } else { behind.iter().map(place).collect() };
    let skipped = |t: &Target| behind.contains(&place(t)) || NOT_CLICKED.contains(&t.label.as_str()) || VIEWS.iter().any(|v| t.label.starts_with(v));
    let start = app.snapshot().unwrap();
    let mut on_screen = click(&ctx, &mut app, opener.rect.center());

    // Clicks on each label, and on each thing. Many have no label, such as number fields.
    let (mut labels, mut things) = (HashMap::<String, usize>::new(), HashMap::<accesskit::NodeId, usize>::new());
    let mut reopened = HashMap::<accesskit::NodeId, usize>::new();
    let mut edited = false;
    let mut random = 12345_u32;
    for n in 0..CLICKS_PER_VIEW {
        let writes: Vec<Rect> = on_screen.iter().filter(|t| NOT_CLICKED.contains(&t.label.as_str())).map(|t| t.rect).collect();
        on_screen.retain(|t| !skipped(t));
        let count = |t: &Target| (things.get(&t.id).copied().unwrap_or(0), labels.get(&t.label).copied().unwrap_or(0));
        let anywhere = view == SPHERE_GRID && n % 4 == 3;
        let target = on_screen.iter().min_by_key(|t| count(t)).filter(|_| !anywhere);
        let pos = match target {
            Some(t) => t.rect.center(),
            None if anywhere => {
                let mut next = || {
                    random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (random >> 16) as f32 / 65536.0
                };
                SCREEN.min + vec2(next(), next()) * SCREEN.size()
            }
            None => break,
        };
        // A row scrolled out of sight can lie under a save button, and egui also takes clicks just beside one.
        if writes.iter().any(|r| r.expand(8.0).contains(pos)) {
            if let Some(t) = target {
                *things.entry(t.id).or_default() += 1;
            }
            continue;
        }
        let after = click(&ctx, &mut app, pos);
        edited |= app.unsaved();
        assert!(folder.untouched(), "{view}: clicking {:?} at {pos:?} wrote to disk without a save", target.map(|t| &t.label));
        if let Some(t) = target {
            *labels.entry(t.label.clone()).or_default() += 1;
            *things.entry(t.id).or_default() += 1;
            let was: HashSet<_> = on_screen.iter().map(|t| t.id).collect();
            let more = after.iter().any(|a| !was.contains(&a.id) && !skipped(a) && !a.label.is_empty() && !labels.contains_key(&a.label));
            let again = reopened.entry(t.id).or_default();
            // A box with a list has no label. One look at each list is enough.
            if more && *again < if t.label.is_empty() { 1 } else { 25 } {
                *again += 1;
                things.remove(&t.id);
                labels.remove(&t.label);
            }
        }
        on_screen = after;
    }
    // About, Help and Details only show text.
    assert!(edited || ["About", "Help", "Details"].contains(&view), "{view}: the clicks edited nothing");

    // Whatever the clicks edited can be undone, step by step, and redone.
    let end = app.snapshot().unwrap();
    for (m, goal, word) in [(Move::Undo, &start, "undoing"), (Move::Redo, &end, "redoing")] {
        for n in 0.. {
            if app.history.next(m).is_none() {
                break;
            }
            app.go(m);
            // Drawing must not get in the way, but is too slow to do after each step.
            if n % 10 == 0 {
                frame(&ctx, &mut app, vec![]);
            }
        }
        let (goal_save, now) = (goal.applied(), app.snapshot().unwrap().applied());
        let left = ffx_core::changes::between(&goal_save, &now, &[]).unwrap();
        assert!(goal_save.same_content(&now), "{view}: {word} everything leaves {}", left.text());
        assert!(app.snapshot().unwrap().language == goal.language, "{view}: {word} the language");
    }
    assert!(folder.untouched(), "{view}: undo or redo wrote to disk");

    // The check does notice a save.
    app.save();
    assert!(!folder.untouched(), "{view}: {}", app.status);
}

#[test]
fn clicking_in_characters_writes_nothing() {
    click_everything("Characters");
}

#[test]
fn clicking_in_equipment_writes_nothing() {
    click_everything("Equipment");
}

/// Many items with odd combat values still take one line each kind, and one Fix.
#[test]
fn odd_combat_values_take_one_line() {
    use crate::warnings::{self, Fix};
    use ffx_core::equipment as eq;
    let mut s = fixtures::save(fixtures::LATER);
    let before = warnings::list(&s).len();
    let used: Vec<_> = eq::list().into_iter().filter(|e| eq::Record::read(&s, e.record).is_ok_and(|r| r.occupied())).collect();
    let zeros = ffx_core::tables::find_name(ffx_core::tables::AUTO_ABILITIES, "Nothing").unwrap();
    for e in &used {
        eq::set_attack_power(&mut s, e.record, 99).unwrap();
        eq::set_damage_formula(&mut s, e.record, 18).unwrap();
        eq::set_auto_ability(&mut s, e.record, 3, zeros).unwrap();
    }
    let new = warnings::list(&s);
    assert_eq!(new.len(), before + 3);
    let attack = new.iter().find(|w| w.fix == Some(Fix::AttackAndCritical)).unwrap();
    assert_eq!(attack.text, format!("{} items have an attack power or critical hit not normally in the game", used.len()));
    assert!(attack.soft && attack.tip.contains(&format!("and {} more", used.len() - 12)), "{}", attack.tip);
    let formula = new.iter().find(|w| w.fix == Some(Fix::DamageFormula)).unwrap();
    assert_eq!(formula.text, format!("{} items have an unexpected damage formula", used.len()));
    let zeros = new.iter().find(|w| w.fix == Some(Fix::ZeroAbilities)).unwrap();
    assert_eq!(zeros.text, format!("{} items have zeros in an ability slot", used.len()));
}

/// From 200 on, attack power has a yellow line of its own.
#[test]
fn a_risky_attack_power_is_yellow() {
    use crate::warnings::{self, Fix, Warning};
    use ffx_core::equipment as eq;
    let mut s = fixtures::save(fixtures::LATER);
    let first = eq::list().into_iter().find(|e| eq::Record::read(&s, e.record).is_ok_and(|r| r.occupied())).unwrap().record;
    let about = |s: &ffx_core::save::Save| -> Vec<Warning> {
        warnings::list(s).into_iter().filter(|w| matches!(w.fix, Some(Fix::AttackAndCritical | Fix::RiskyAttack))).collect()
    };
    let mut kinds = |attack: u8, critical: u8| -> Vec<_> {
        eq::set_attack_power(&mut s, first, attack).unwrap();
        eq::set_critical(&mut s, first, critical).unwrap();
        about(&s).iter().map(|w| (w.soft, w.fix.unwrap())).collect()
    };
    assert_eq!(kinds(18, 6), []);
    assert_eq!(kinds(199, 3), [(true, Fix::AttackAndCritical)]);
    assert_eq!(kinds(200, 3), [(false, Fix::RiskyAttack)]);
    assert_eq!(kinds(16, 255), [(true, Fix::AttackAndCritical)]);
    assert_eq!(kinds(255, 255), [(false, Fix::RiskyAttack), (true, Fix::AttackAndCritical)]);
}

/// The Actions menu adds one item as one undo step, and the combat values stay locked without the override.
#[test]
fn the_equipment_menu_adds_an_item() {
    use ffx_core::equipment::{self as eq, Record};
    let folder = Folder::new("equipment-menu", &[("ffx_012", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    let mut shown = vec![];
    let mut press = |app: &mut App, label: &str| {
        let at = |ts: &[Target]| ts.iter().find(|t| t.label == label).map(|t| t.rect.center());
        for _ in 0..3 {
            shown = frame(&ctx, app, vec![]);
        }
        let pos = at(&shown).unwrap_or_else(|| panic!("no {label}: {:?}", shown.iter().map(|t| &t.label).collect::<Vec<_>>()));
        shown = tap(&ctx, app, pos);
        shown.iter().map(|t| t.label.clone()).collect::<Vec<_>>()
    };
    let gear = |app: &App| {
        let save = &app.session.as_ref().unwrap().opened.save;
        (0..eq::RECORDS).map(|i| Record::read(save, i).unwrap()).filter(|r| r.occupied()).map(|r| r.name()).collect::<Vec<_>>()
    };
    press(&mut app, "Equipment");
    let before = gear(&app);
    press(&mut app, "Actions ⏷");
    press(&mut app, "Celestial Weapons");
    // Resting on an entry shows the whole item.
    let at = frame(&ctx, &mut app, vec![]).iter().find(|t| t.label == "Nirvana+").unwrap().rect.center();
    let mut hover = String::new();
    for i in 0..90 {
        let events = if i == 20 { vec![egui::Event::PointerMoved(at)] } else { vec![] };
        let input = egui::RawInput { screen_rect: Some(SCREEN), events, focused: true, ..Default::default() };
        hover = format!("{:?}", ctx.run(input, |ctx| app.frame(ctx)).platform_output.accesskit_update);
    }
    for want in ["Nirvana, Yuna's weapon", "Damage Formula: Celestial High MP", "Attack Power: 16", "Critical Hit: +3%", "Appearance: Nirvana", "4. One MP Cost"] {
        assert!(hover.contains(want), "{want}");
    }
    press(&mut app, "Nirvana+");
    let after = gear(&app);
    assert_eq!(after.len(), before.len() + 1);
    assert!(after.contains(&"Nirvana".to_string()) && app.unsaved());
    let sign = &app.status;
    assert_eq!(sign, "Added Nirvana for Yuna");
    // Now she has one, so both versions are grayed out.
    press(&mut app, "Actions ⏷");
    let menu = press(&mut app, "Celestial Weapons");
    assert!(!menu.iter().any(|l| l.starts_with("Nirvana") && l.len() <= 8 && l != "Nirvana") && menu.iter().any(|l| l == "Caladbolg+"), "{menu:?}");
    let modifiers = egui::Modifiers { ctrl: true, command: true, ..Default::default() };
    let undo = |pressed| egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed, repeat: false, modifiers };
    frame(&ctx, &mut app, vec![undo(true), undo(false)]);
    frame(&ctx, &mut app, vec![]);
    assert_eq!(gear(&app), before);
    assert!(!app.unsaved() && folder.untouched());
    // Removing asks first. The menu is still open.
    press(&mut app, "Remove Unequipped");
    assert_eq!(gear(&app), before);
    press(&mut app, "Remove Unequipped");
    assert!(gear(&app).len() < before.len() && app.status.starts_with("Removed "), "{}", app.status);
}

#[test]
fn clicking_in_items_writes_nothing() {
    click_everything("Items");
}

#[test]
fn clicking_in_misc_writes_nothing() {
    std::thread::scope(|scope| {
        for (i, page) in misc_tab::Page::ALL.into_iter().enumerate() {
            scope.spawn(move || click_everything_in("Misc / Flags", &format!("misc{i}"), |app| app.misc.page = page));
        }
    });
}

#[test]
fn clicking_in_the_sphere_grid_writes_nothing() {
    click_everything(SPHERE_GRID);
}

#[test]
fn clicking_in_blitzball_writes_nothing() {
    click_everything("Blitzball");
}

#[test]
fn clicking_in_chapter_skip_writes_nothing() {
    click_everything("Chapter Skip");
}

#[test]
fn clicking_in_about_writes_nothing() {
    click_everything("About");
}

#[test]
fn clicking_in_help_writes_nothing() {
    click_everything("Help");
}

#[test]
fn clicking_in_file_details_writes_nothing() {
    click_everything("Details");
}

/// Comparing with another save lists what differs from the earlier one to the later one, and changes neither.
#[test]
fn comparing_two_saves_writes_nothing() {
    use details_window::tests::{compare_with, error, result};
    let folder = Folder::new("compare", &[("ffx_001", fixtures::KEYSPHERE_BEFORE), ("ffx_002", fixtures::KEYSPHERE_AFTER), ("notes.txt", b"no save")]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    let gained = |app: &App| {
        let c = result(&app.details).expect("a comparison");
        // The Key Sphere was used between the two.
        (c.text().contains("− Lv. 1 Key Sphere 2 → 1"), c.unmapped.len(), c.text().contains("Cheer"))
    };
    let mut lengths = vec![];
    // The earlier save comes first whichever of them is open.
    for (open, other) in [("ffx_001", "ffx_002"), ("ffx_002", "ffx_001")] {
        app.open(&folder.dir.join(open));
        let save = app.session.as_ref().unwrap().opened.save.buf.clone();
        let unsaved = app.unsaved();
        compare_with(&mut app.details, &folder.dir.join(other));
        frame(&ctx, &mut app, vec![]);
        let shown = frame(&ctx, &mut app, vec![]);
        let (spent, unmapped, matched) = gained(&app);
        assert!(spent && !matched, "abilities matched on opening aren't differences between the files");
        lengths.push(unmapped);
        let swap = shown.iter().find(|t| t.label == "Swap").expect("the button").rect.center();
        tap(&ctx, &mut app, swap);
        assert!(!gained(&app).0, "the other direction");
        tap(&ctx, &mut app, swap);
        assert!(gained(&app).0);
        assert!(app.session.as_ref().unwrap().opened.save.buf == save && app.unsaved() == unsaved);
    }
    assert!(lengths[0] > 0 && lengths[0] == lengths[1]);

    compare_with(&mut app.details, &folder.dir.join("ffx_002"));
    frame(&ctx, &mut app, vec![]);
    assert!(result(&app.details).unwrap().is_empty(), "a file and itself");
    compare_with(&mut app.details, &folder.dir.join("notes.txt"));
    frame(&ctx, &mut app, vec![]);
    assert!(error(&app.details).is_some() && result(&app.details).is_none());
    assert!(folder.untouched());
}

/// Closing Details drops the other save, whichever way it is closed. Its tabs keep it.
#[test]
fn closing_details_unloads_the_other_save() {
    use details_window::tests::{compare_with, loaded};
    let folder = Folder::new("unload", &[("ffx_001", fixtures::KEYSPHERE_BEFORE), ("ffx_002", fixtures::KEYSPHERE_AFTER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    let start = |app: &mut App| {
        app.open(&folder.dir.join("ffx_002"));
        compare_with(&mut app.details, &folder.dir.join("ffx_001"));
        frame(&ctx, app, vec![]);
        frame(&ctx, app, vec![])
    };
    let at = |ts: &[Target], label: &str| ts.iter().find(|t| t.label == label).unwrap_or_else(|| panic!("no {label}")).rect.center();

    let shown = start(&mut app);
    let shown = tap(&ctx, &mut app, at(&shown, "File"));
    assert!(loaded(&app.details), "another tab");
    let shown = tap(&ctx, &mut app, at(&shown, "Compare"));
    assert!(shown.iter().any(|t| t.label == "Swap"), "still there");

    let close = |app: &mut App| {
        let mut input = egui::RawInput { screen_rect: Some(SCREEN), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
        let _ = ctx.run(input, |ctx| app.frame(ctx));
    };
    type Close<'a> = &'a dyn Fn(&mut App);
    let ways: [(&str, Close); 3] = [
        ("the window's own button", &close),
        ("the Details button", &|app| app.details.open = false),
        ("no save open any more", &|app| app.session = None),
    ];
    for (way, close) in ways {
        start(&mut app);
        assert!(loaded(&app.details));
        close(&mut app);
        frame(&ctx, &mut app, vec![]);
        assert!(!app.details.open && !loaded(&app.details), "{way}");
    }
    // Opened again, it starts empty.
    app.open(&folder.dir.join("ffx_002"));
    app.details.open = true;
    frame(&ctx, &mut app, vec![]);
    let shown = frame(&ctx, &mut app, vec![]);
    assert!(shown.iter().any(|t| t.label == details_window::CHOOSE) && shown.iter().all(|t| t.label != "Swap"));
    assert!(folder.untouched());
}

/// The tab about the open file also lists its unsaved changes, and the bar at the bottom leads there from any tab.
#[test]
fn unsaved_changes_are_listed_under_the_file_details() {
    let folder = Folder::new("unsaved_list", &[("ffx_001", fixtures::KEYSPHERE_BEFORE), ("ffx_002", fixtures::KEYSPHERE_AFTER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_002"));
    let texts = |app: &mut App| {
        frame(&ctx, app, vec![]);
        let shapes = frame_with_shapes(&ctx, app, vec![]).1;
        shapes.iter().filter_map(|s| if let egui::Shape::Text(t) = &s.shape { Some(t.galley.text().to_string()) } else { None }).collect::<Vec<_>>()
    };
    let has = |texts: &[String], start: &str| texts.iter().any(|t| t.starts_with(start));

    app.details.open = true;
    let shown = texts(&mut app);
    assert!(has(&shown, "Detection checks") && !has(&shown, "Unsaved changes ("), "{shown:?}");

    details_window::tests::compare_with(&mut app.details, &folder.dir.join("ffx_001"));
    let s = app.session.as_mut().unwrap();
    ffx_core::misc::GIL_FIELD.write(&mut s.opened.save, 12345).unwrap();
    s.dirty = true;
    let shown = texts(&mut app);
    assert!(!has(&shown, "Unsaved changes ("), "{shown:?}");
    app.details.show_unsaved();
    let shown = texts(&mut app);
    assert!(has(&shown, "Unsaved changes (1)"), "{shown:?}");
    assert!(folder.untouched());
}

/// Clone puts one value of the other save into the open one: a step to undo, dropped by Revert, and in no file.
#[test]
fn cloning_a_value_is_an_unsaved_edit() {
    use details_window::{tests::compare_with, CLONE};
    let folder = Folder::new("clone", &[("ffx_000", fixtures::EARLY), ("ffx_012", fixtures::LATER)]);
    let other = fixtures::save(fixtures::EARLY);
    let ctx = egui::Context::default();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    compare_with(&mut app.details, &folder.dir.join("ffx_000"));
    frame(&ctx, &mut app, vec![]);
    let start = app.snapshot().unwrap().applied();
    let unsaved = app.unsaved();

    let sources: Vec<_> = details_window::tests::result(&app.details).unwrap().changes.groups().iter().flat_map(|(_, lines)| lines.iter().filter_map(|l| l.source)).collect();
    let mut steps = 0;
    // A few of each kind, abilities on the grid among them.
    for what in sources.iter().copied().step_by(9) {
        let before = app.snapshot().unwrap().applied();
        let mut wanted = before.clone();
        let can = ffx_core::copying::copy(what, &other, &mut wanted, &mut app.chars.mode_counts.clone());
        app.details.wanted = Some(what);
        frame(&ctx, &mut app, vec![]);
        let after = app.snapshot().unwrap().applied();
        if let Err(why) = can {
            assert!(after.buf == before.buf && app.status.contains(&why), "{what:?}");
            continue;
        }
        assert!(after.buf == wanted.buf, "{what:?}");
        if after.buf == before.buf {
            continue;
        }
        steps += 1;
        assert!(app.unsaved() && app.history.next(Move::Undo).is_some());
        app.go(Move::Undo);
        assert!(app.snapshot().unwrap().applied().buf == before.buf, "{what:?}: one step");
        app.go(Move::Redo);
        assert!(app.snapshot().unwrap().applied().buf == wanted.buf, "{what:?}: again");
    }
    assert!(steps > 20, "{steps}");
    app.revert();
    assert!(app.snapshot().unwrap().applied().buf == start.buf && app.unsaved() == unsaved);
    assert!(folder.untouched());

    // The button itself, by mouse and by keyboard.
    let folder = Folder::new("clone-button", &[("ffx_001", fixtures::KEYSPHERE_BEFORE), ("ffx_002", fixtures::KEYSPHERE_AFTER)]);
    for keyboard in [false, true] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::empty();
        app.open(&folder.dir.join("ffx_002"));
        compare_with(&mut app.details, &folder.dir.join("ffx_001"));
        frame(&ctx, &mut app, vec![]);
        let shown = frame(&ctx, &mut app, vec![]);
        let buttons: Vec<_> = shown.iter().filter(|t| t.label == CLONE).collect();
        assert!(!buttons.is_empty());
        let key = |key| [true, false].map(|pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() }).to_vec();
        let mut left = shown.len();
        if keyboard {
            let has_focus = |id: accesskit::NodeId| ctx.memory(|m| m.focused()).is_some_and(|f| f.value() == id.0);
            while !buttons.iter().any(|b| has_focus(b.id)) {
                left = left.checked_sub(1).expect("Tab reaches the button");
                frame(&ctx, &mut app, key(egui::Key::Tab));
            }
            frame(&ctx, &mut app, key(egui::Key::Enter));
        } else {
            tap(&ctx, &mut app, buttons[0].rect.center());
        }
        let shown = frame(&ctx, &mut app, vec![]);
        assert_eq!(shown.iter().filter(|t| t.label == CLONE).count(), buttons.len() - 1, "a check mark in its place");
        assert!(app.history.next(Move::Undo).is_some());
        app.go(Move::Undo);
        let shown = frame(&ctx, &mut app, vec![]);
        assert_eq!(shown.iter().filter(|t| t.label == CLONE).count(), buttons.len());
    }
    assert!(folder.untouched());
}

/// Files of random data are refused by Open and by Compare, and what is open stays as it was, unsaved edits and all.
#[test]
fn random_data_is_refused() {
    use details_window::tests::{choose, compare_with, error, result};
    let mut random = ffx_core::sphere::SplitMix(2026);
    let mut noise = |len: usize| (0..len).map(|_| random.below(256) as u8).collect::<Vec<u8>>();
    // A save's sizes, and others.
    let mut files: Vec<(String, Vec<u8>)> = [0, 1, 4096, 25_848, 25_848, 26_872, 26_872, 26_880, 26_880, 30_000].into_iter().enumerate().map(|(i, len)| (format!("random_{i}"), noise(len))).collect();
    // Behind a real header, with a checksum that fits.
    let mut s = fixtures::save(fixtures::LATER);
    let len = s.buf.len();
    s.buf[64..].copy_from_slice(&noise(len - 64));
    s.finalize(true);
    let mut raw = s.buf;
    files.push(("header_ps2".into(), raw.clone()));
    raw.resize(26_880, 0);
    files.push(("header_steam".into(), raw));
    // A real save where only the checksum is wrong.
    let mut damaged = fixtures::EARLY.to_vec();
    damaged[300] ^= 1;
    let mut all: Vec<(&str, &[u8])> = files.iter().map(|(name, raw)| (name.as_str(), raw.as_slice())).collect();
    all.extend([("ffx_012", fixtures::LATER), ("ffx_000", fixtures::EARLY), ("damaged", &damaged)]);
    let folder = Folder::new("random", &all);

    let ctx = egui::Context::default();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    ffx_core::edit::set_affection(&mut app.session.as_mut().unwrap().opened.save, 1, 77).unwrap();
    app.session.as_mut().unwrap().dirty = true;
    compare_with(&mut app.details, &folder.dir.join("ffx_000"));
    frame(&ctx, &mut app, vec![]);
    let before = app.snapshot().unwrap();
    let compared = result(&app.details).unwrap().clone();
    for (name, _) in &files {
        let path = folder.dir.join(name);
        app.open(&path);
        assert!(app.status.starts_with("Could not open") && app.suspect.is_none(), "{name}: {}", app.status);
        assert!(!app.status.contains("--from"), "{name}: {}", app.status);
        choose(&mut app.details, &path);
        frame(&ctx, &mut app, vec![]);
        assert!(error(&app.details).is_some_and(|e| e.starts_with("Could not read")), "{name}");
        assert!(*result(&app.details).unwrap() == compared, "{name}: the comparison from before");
        let now = app.snapshot().unwrap();
        assert!(now.save.buf == before.save.buf && now.pending == before.pending && app.unsaved(), "{name}");
        assert!(app.session.as_ref().unwrap().path.ends_with("ffx_012"));
        assert!(app.history.next(Move::Undo).is_some(), "{name}: the edit can still be undone");
    }
    // Compared as a file to be careful with, and opened only after a question.
    choose(&mut app.details, &folder.dir.join("damaged"));
    frame(&ctx, &mut app, vec![]);
    assert!(error(&app.details).is_none() && result(&app.details).is_some());
    app.open(&folder.dir.join("damaged"));
    assert!(app.suspect.is_some());
    assert!(folder.untouched());
}

/// The first screen offers the saves folder only if there is one, and never once a save is open.
#[test]
fn the_saves_folder_is_offered_when_there_is_one() {
    let folder = Folder::new("first-screen", &[("ffx_012", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    let offered = |app: &mut App| {
        frame(&ctx, app, vec![]);
        frame(&ctx, app, vec![]).iter().any(|t| t.label == OPEN_SAVES_FOLDER)
    };
    assert!(!offered(&mut app));
    app.saves_folder = Some(folder.dir.clone());
    assert!(offered(&mut app));
    app.open(&folder.dir.join("ffx_012"));
    assert!(!offered(&mut app));
    assert!(folder.untouched());
}

/// Generating a save takes two clicks, adds one file and leaves the others alone. The new save opens without edits
/// or warnings.
#[test]
fn generating_a_save_adds_one_file() {
    let folder = Folder::new("generate", &[("ffx_000", fixtures::EARLY), ("ffx_001", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.saves_folder = Some(folder.dir.clone());
    frame(&ctx, &mut app, vec![]);
    let mut shown = frame(&ctx, &mut app, vec![]);
    for label in [GENERATE, "Expert"] {
        assert!(folder.untouched() && app.session.is_none());
        let at = shown.iter().find(|t| t.label.starts_with(label)).unwrap_or_else(|| panic!("no {label}")).rect.center();
        tap(&ctx, &mut app, at);
        shown = frame(&ctx, &mut app, vec![]);
    }
    let s = app.session.as_ref().expect("the new save is open");
    let path = folder.dir.join("ffx_002");
    assert_eq!(s.path, path);
    assert_eq!(ffx_core::sphere::Grid::read(&s.opened.save).unwrap(), ffx_core::sphere::Grid::Expert);
    assert!(crate::warnings::list(&s.opened.save).is_empty());
    assert!(!app.unsaved() && app.status.starts_with("Created"), "{}", app.status);
    assert!(!folder.untouched());
    std::fs::remove_file(path).unwrap();
    assert!(folder.untouched(), "the other files");
}

/// New is only there while a save is open. With unsaved edits it asks first, and nothing is written before the answer.
#[test]
fn new_asks_before_it_discards_edits() {
    let folder = Folder::new("new", &[("ffx_001", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.saves_folder = Some(folder.dir.clone());
    let show = |app: &mut App| {
        frame(&ctx, app, vec![]);
        frame(&ctx, app, vec![])
    };
    let press = |app: &mut App, label: &str| {
        let at = show(app).iter().find(|t| t.label.starts_with(label)).unwrap_or_else(|| panic!("no {label}")).rect.center();
        tap(&ctx, app, at);
    };
    assert!(!show(&mut app).iter().any(|t| t.label == "New ⏷"), "the first screen has its own button");
    let old = folder.dir.join("ffx_001");
    app.open(&old);
    app.sphere.pending.toggle(&app.session.as_ref().unwrap().opened.save, 6, 1);
    for answer in ["Cancel", "Discard and continue"] {
        press(&mut app, "New ⏷");
        press(&mut app, "Standard");
        assert!(!show(&mut app).iter().any(|t| t.label.starts_with("Expert Sphere")), "the menu closes");
        assert!(folder.untouched() && app.unsaved() && app.session.as_ref().unwrap().path == old, "before {answer}");
        press(&mut app, answer);
        assert!(app.pending_open.is_none());
        assert_eq!(folder.untouched(), answer == "Cancel");
        assert_eq!(app.unsaved(), answer == "Cancel");
    }
    assert_eq!(app.session.as_ref().unwrap().path, folder.dir.join("ffx_002"));
    // Without edits there is nothing to ask.
    press(&mut app, "New ⏷");
    press(&mut app, "Expert");
    assert_eq!(app.session.as_ref().unwrap().path, folder.dir.join("ffx_003"));
    for made in ["ffx_002", "ffx_003"] {
        std::fs::remove_file(folder.dir.join(made)).unwrap();
    }
    assert!(folder.untouched(), "the save that was open");
}

/// New Game+ from the open save: a note first, then the question about unsaved edits. They only get into the copy if
/// they are saved, and the save it is from is never changed otherwise.
#[test]
fn new_game_plus_makes_a_new_file() {
    use ffx_core::misc::GIL_FIELD;
    let folder = Folder::new("plus", &[("ffx_001", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.saves_folder = Some(folder.dir.clone());
    let press = |app: &mut App, label: &str| {
        frame(&ctx, app, vec![]);
        let shown = frame(&ctx, app, vec![]);
        let at = shown.iter().find(|t| t.label.starts_with(label)).unwrap_or_else(|| panic!("no {label}")).rect.center();
        tap(&ctx, app, at);
    };
    let gil = |app: &App| GIL_FIELD.read(&app.session.as_ref().unwrap().opened.save).unwrap();
    let old = folder.dir.join("ffx_001");
    let mut made = 1;
    for answer in [None, Some("Cancel"), Some("Discard and continue"), Some("Save and continue")] {
        app.open(&old);
        let before = gil(&app);
        if answer.is_some() {
            let s = app.session.as_mut().unwrap();
            GIL_FIELD.write(&mut s.opened.save, 4321).unwrap();
            s.dirty = true;
        }
        press(&mut app, "New ⏷");
        press(&mut app, "From ffx_001");
        press(&mut app, "Cancel");
        assert!(app.plus_note.is_none() && app.session.as_ref().unwrap().path == old && !folder.dir.join(format!("ffx_{:03}", made + 1)).exists());
        press(&mut app, "New ⏷");
        press(&mut app, "From ffx_001");
        press(&mut app, "Create New Game+");
        if let Some(answer) = answer {
            assert_eq!(app.session.as_ref().unwrap().path, old, "it asks first");
            press(&mut app, answer);
        }
        let s = app.session.as_ref().unwrap();
        if answer == Some("Cancel") {
            assert!(s.path == old && app.unsaved());
            continue;
        }
        made += 1;
        assert_eq!(s.path, folder.dir.join(format!("ffx_{made:03}")), "{answer:?}: {}", app.status);
        assert_eq!(ffx_core::chapter::story(&s.opened.save), 0);
        let saved = answer == Some("Save and continue");
        assert_eq!(gil(&app), if saved { 4321 } else { before });
        assert!(!app.unsaved());
        assert_eq!(std::fs::read(&old).unwrap() == fixtures::LATER, !saved, "{answer:?}");
    }
}

/// With every number up to 199 taken, a new save and Save As both warn first, and nothing is written.
#[test]
fn a_full_folder_gives_a_warning() {
    let names: Vec<_> = (1..=199).map(|n| format!("ffx_{n:03}")).collect();
    let files: Vec<_> = names.iter().map(|n| (n.as_str(), fixtures::LATER)).collect();
    let folder = Folder::new("full", &files);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.saves_folder = Some(folder.dir.clone());
    let press = |app: &mut App, label: &str| {
        frame(&ctx, app, vec![]);
        let shown = frame(&ctx, app, vec![]);
        let at = shown.iter().find(|t| t.label.starts_with(label)).unwrap_or_else(|| panic!("no {label}")).rect.center();
        tap(&ctx, app, at);
    };
    press(&mut app, GENERATE);
    press(&mut app, "Expert");
    assert!(app.full_folder.as_ref().is_some_and(|f| !f.save_as) && app.session.is_none());
    press(&mut app, "OK");
    assert!(app.full_folder.is_none());
    app.open(&folder.dir.join("ffx_199"));
    // New says so at once, without asking to discard edits for nothing.
    app.sphere.pending.toggle(&app.session.as_ref().unwrap().opened.save, 6, 1);
    press(&mut app, "New ⏷");
    press(&mut app, "Expert");
    assert!(app.full_folder.as_ref().is_some_and(|f| !f.save_as) && app.pending_open.is_none() && app.unsaved());
    press(&mut app, "OK");
    press(&mut app, "New ⏷");
    press(&mut app, "From ffx_199");
    assert!(app.full_folder.is_some() && app.plus_note.is_none());
    press(&mut app, "OK");
    press(&mut app, "Save As…");
    assert!(app.full_folder.as_ref().is_some_and(|f| f.save_as));
    press(&mut app, "Cancel");
    assert!(app.full_folder.is_none());
    assert!(folder.untouched());
}

/// Everything else that handles files: opening, dropping a file on the window, reverting, and quitting
/// without saving.
#[test]
fn opening_reverting_and_quitting_write_nothing() {
    let mut damaged = fixtures::EARLY.to_vec();
    damaged[300] ^= 1;
    let folder = Folder::new("files", &[("ffx_012", fixtures::LATER), ("ffx_000", fixtures::EARLY), ("other", &damaged)]);
    let ctx = egui::Context::default();
    let mut app = App::empty();
    let edit = |app: &mut App| {
        let s = app.session.as_mut().unwrap();
        ffx_core::edit::set_affection(&mut s.opened.save, 1, 77).unwrap();
        s.dirty = true;
        app.sphere.pending.toggle(&s.opened.save, 6, 1);
    };
    let drop_file = |app: &mut App, name: &str| {
        let file = egui::DroppedFile { path: Some(folder.dir.join(name)), ..Default::default() };
        let _ = ctx.run(egui::RawInput { dropped_files: vec![file], ..Default::default() }, |ctx| app.frame(ctx));
        assert!(folder.untouched(), "dropping {name}");
    };

    drop_file(&mut app, "ffx_012");
    assert!(app.session.is_some());
    edit(&mut app);
    drop_file(&mut app, "ffx_000");
    let Some(ToOpen::File(waiting)) = app.pending_open.take() else { panic!("asks before it discards the edits") };
    app.open(&waiting);
    assert!(folder.untouched(), "discarding the edits for another file");

    edit(&mut app);
    let path = app.session.as_ref().unwrap().path.clone();
    app.open(&path);
    assert!(!app.unsaved() && folder.untouched(), "reverting");

    drop_file(&mut app, "other");
    let (odd, _) = app.suspect.take().expect("asks about a damaged save");
    app.show_session(odd);
    frame(&ctx, &mut app, vec![]);
    assert!(folder.untouched(), "opening it anyway");

    app.open(&path);
    edit(&mut app);
    app.close_choice(&ctx, CloseChoice::Cancel);
    assert!(!app.allow_close && folder.untouched(), "staying after all");
    app.close_choice(&ctx, CloseChoice::Discard);
    assert!(app.allow_close);
    drop(app);
    assert!(folder.untouched(), "quitting without saving");
}

/// It takes four clicks from the Misc / Flags tab to reach an unmapped value. Editing one shows as unsaved, and
/// reverting takes it back.
#[test]
fn unmapped_values_are_four_clicks_away_and_can_be_reverted() {
    let folder = Folder::new("unmapped", &[("ffx_012", fixtures::LATER)]);
    let path = folder.dir.join("ffx_012");
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&path);
    app.tab = Tab::Misc;
    frame(&ctx, &mut app, vec![]);
    let mut shown = vec![];
    (0..2).for_each(|_| shown = frame(&ctx, &mut app, vec![]));
    for label in ["Advanced", "Show them…", "I understand, show them", "Side quests and minigames ("] {
        let at = shown.iter().find(|t| t.label.starts_with(label)).unwrap_or_else(|| panic!("no {label}")).rect.center();
        click(&ctx, &mut app, at);
        (0..2).for_each(|_| shown = frame(&ctx, &mut app, vec![]));
    }
    assert!(!app.unsaved());

    let v = ffx_core::unmapped::at(697).unwrap();
    let value = |app: &App| v.read(&app.session.as_ref().unwrap().opened.save);
    let old = value(&app);
    app.misc.unmapped.find("697");
    frame(&ctx, &mut app, vec![]);
    let shown = frame(&ctx, &mut app, vec![]);
    // One row is left. Its bits are the only square things on screen, with bit 0 on the right.
    let bits = shown.iter().map(|t| t.rect).filter(|r| (r.width() - r.height()).abs() < 0.1);
    let bit_0 = bits.max_by(|a, b| a.left().total_cmp(&b.left())).unwrap();
    click(&ctx, &mut app, bit_0.center());
    assert_eq!(value(&app), old ^ 1);
    assert!(app.unsaved() && folder.untouched());
    assert_eq!(app.changes().text(), "1 unmapped value");
    app.open(&path);
    assert_eq!(value(&app), old);
    assert!(!app.unsaved());
}

/// The overdrive gauge's maximum is folded away and locked. With Advanced Override it can be changed, and saving keeps it,
/// also after the save is opened again. Fix puts it back.
#[test]
fn saving_keeps_a_gauge_maximum_with_the_override() {
    use ffx_core::edit;
    let folder = Folder::new("gauge-max", &[("ffx_012", fixtures::LATER)]);
    let path = folder.dir.join("ffx_012");
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&path);
    app.tab = Tab::Characters;
    let show = |app: &mut App| {
        (0..3).for_each(|_| drop(frame(&ctx, app, vec![])));
        frame(&ctx, app, vec![])
    };
    let press = |app: &mut App, label: &str| {
        let shown = show(app);
        let at = shown.iter().find(|t| t.label == label).unwrap_or_else(|| panic!("no {label}")).rect.center();
        click(&ctx, app, at);
    };
    let max = |app: &App| edit::read_stat(&app.session.as_ref().unwrap().opened.save, &edit::OVERDRIVE_GAUGE_MAX, 0).unwrap();
    assert!(show(&mut app).iter().all(|t| t.label != "Advanced Override"), "folded away");
    press(&mut app, "Advanced");
    assert!(!app.chars.gauge_override);
    press(&mut app, "Advanced Override");
    assert!(app.chars.gauge_override && !app.unsaved());

    let set = |app: &mut App, v| {
        let s = app.session.as_mut().unwrap();
        edit::write_gauge_max(&mut s.opened.save, 0, v).unwrap();
        s.dirty = true;
    };
    set(&mut app, 200);
    app.save();
    assert!(!app.unsaved(), "{}", app.status);
    assert_eq!(max(&app), 200);
    app.open(&path);
    assert!(!app.chars.gauge_override && !app.unsaved());
    let found = crate::warnings::list(&app.session.as_ref().unwrap().opened.save);
    assert!(found.iter().any(|w| w.soft && w.text == "Tidus has an edited overdrive gauge maximum"), "{found:#?}");
    app.save();
    assert_eq!(max(&app), 200, "saving again without the override");
    app.fix(crate::warnings::Fix::Gauges);
    assert_eq!(max(&app), 100);

    set(&mut app, 50);
    edit::write_gauge(&mut app.session.as_mut().unwrap().opened.save, 0, 50).unwrap();
    let found = crate::warnings::list(&app.session.as_ref().unwrap().opened.save);
    let short = found.iter().find(|w| w.fix == Some(crate::warnings::Fix::Gauges)).unwrap();
    assert!(!short.soft && short.text == "Tidus's overdrives will fail, the gauge maximum is too low", "{found:#?}");
    show(&mut app);
}

/// Save all in the Blitzball window is the main window's Save: it writes the edits made elsewhere too.
#[test]
fn save_all_in_blitzball_saves_everything() {
    use ffx_core::blitzball as blitz;
    let folder = Folder::new("blitz-save", &[("ffx_012", fixtures::LATER)]);
    let path = folder.dir.join("ffx_012");
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&path);
    app.blitz.open = true;
    let button = |ts: &[Target]| ts.iter().find(|t| t.label == "Save all").map(|t| t.rect.center());
    frame(&ctx, &mut app, vec![]);
    assert!(button(&frame(&ctx, &mut app, vec![])).is_none(), "nothing to save yet");

    let s = app.session.as_mut().unwrap();
    blitz::set_level(&mut s.opened.save, 5, 42).unwrap();
    s.dirty = true;
    app.sphere.pending.move_to(&app.session.as_ref().unwrap().opened.save, 0, 3, true);
    frame(&ctx, &mut app, vec![]);
    let at = button(&frame(&ctx, &mut app, vec![])).expect("the button");
    assert!(folder.untouched());
    click(&ctx, &mut app, at);
    assert!(!app.unsaved(), "{}", app.status);
    assert!(folder.dir.read_dir().unwrap().count() > 1, "a backup is kept");
    app.open(&path);
    let saved = &app.session.as_ref().unwrap().opened.save;
    assert_eq!(blitz::LEVEL.read(saved, 5), 42);
    assert_eq!(app.sphere.pending.position(saved, 0), Some(3));
}

/// The techniques card adds and removes what its tab says, and nothing else.
#[test]
fn the_technique_tabs_edit_their_own_list() {
    use ffx_core::blitzball as blitz;
    let folder = Folder::new("blitz-techs", &[("ffx_012", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    app.blitz.open = true;
    // The Abilities card on the Characters tab, behind the window, has the same buttons.
    app.tab = Tab::Items;
    frame(&ctx, &mut app, vec![]);
    let at = |ts: &[Target], label: &str| ts.iter().find(|t| t.label.starts_with(label)).unwrap_or_else(|| panic!("no {label}")).rect;
    let bytes = |app: &App| app.session.as_ref().unwrap().opened.save.buf.clone();
    let lists = |app: &App| {
        let save = &app.session.as_ref().unwrap().opened.save;
        [false, true].map(|f| (1..=blitz::TECHS).filter(|&t| if f { blitz::found(save, blitz::TIDUS, t) } else { blitz::knows(save, blitz::TIDUS, t) }).collect::<Vec<_>>())
    };
    // Tidus knows the Jecht Shot and the Sphere Shot.
    let start = bytes(&app);
    assert_eq!(lists(&app), [vec![1, 3], vec![]]);
    let mut shown = frame(&ctx, &mut app, vec![]);
    for (tab, all, add, want) in [("Learned (", "Learn all", 1, [vec![1, 3], vec![]]), ("Tech Find (", "Get all", 3, [vec![1, 3], vec![3]])] {
        click(&ctx, &mut app, at(&shown, tab).center());
        shown = frame(&ctx, &mut app, vec![]);
        if add == 1 {
            click(&ctx, &mut app, at(&shown, "×").center());
            assert_eq!(lists(&app), [vec![3], vec![]]);
            assert_eq!(blitz::equipped(&app.session.as_ref().unwrap().opened.save, blitz::TIDUS, 0), 0, "it was equipped");
            shown = frame(&ctx, &mut app, vec![]);
        }
        // The picker is left of the button. Its first entry is the first technique not on the list.
        let picker = at(&shown, all).left_center() - vec2(40.0, 0.0);
        tap(&ctx, &mut app, picker);
        let open = frame(&ctx, &mut app, vec![]);
        // The list on the page may have the same name further up, so take the last.
        let entry = open.iter().rfind(|t| t.label == blitz::tech_name(add)).expect("an entry in the picker").rect.center();
        tap(&ctx, &mut app, entry);
        assert_eq!(lists(&app), want);
        shown = frame(&ctx, &mut app, vec![]);
    }
    click(&ctx, &mut app, at(&shown, "×").center());
    let mut end = bytes(&app);
    end[blitz::equipped_offset(blitz::TIDUS, 0)] = 1;
    assert!(end == start, "back where it began, but for the slot");
    assert!(folder.untouched());
}

/// The Jecht Shot without its story flag is pointed out in the list and the window, and Fix turns on the flag only.
#[test]
fn the_jecht_shot_without_its_flag_gets_a_gray_warning() {
    use crate::warnings::{self, Fix};
    use ffx_core::misc_flags::JECHT_SHOT_CHALLENGE;
    let folder = Folder::new("jecht-shot", &[("ffx_012", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    app.blitz.open = true;
    let shown = |app: &mut App| {
        frame(&ctx, app, vec![]);
        let shapes = frame_with_shapes(&ctx, app, vec![]).1;
        let in_window = shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains(warnings::JECHT_SHOT)));
        let all = warnings::list(&app.session.as_ref().unwrap().opened.save);
        (in_window, all.into_iter().find(|w| w.fix == Some(Fix::JechtShot)))
    };
    let start = app.session.as_ref().unwrap().opened.save.buf.clone();
    assert_eq!(shown(&mut app), (false, None));
    JECHT_SHOT_CHALLENGE.write(&mut app.session.as_mut().unwrap().opened.save, false).unwrap();
    let (in_window, warning) = shown(&mut app);
    assert!(in_window && warning.is_some_and(|w| w.soft));
    app.fix(Fix::JechtShot);
    assert_eq!(shown(&mut app), (false, None));
    assert!(app.session.as_ref().unwrap().opened.save.buf == start);
    assert!(folder.untouched());
}

/// A celestial weapon from the Actions menu has none of its story flags, so the list offers to turn them on.
#[test]
fn celestial_weapons_without_their_flags_get_a_gray_warning() {
    use crate::warnings::{self, Fix};
    use ffx_core::{celestial, shortcuts};
    let folder = Folder::new("celestial", &[("ffx_012", fixtures::LATER)]);
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    fn save(app: &mut App) -> &mut ffx_core::save::Save {
        &mut app.session.as_mut().unwrap().opened.save
    }
    let warning = |app: &mut App| warnings::list(save(app)).into_iter().find(|w| w.fix == Some(Fix::Celestials));
    assert_eq!(warning(&mut app), None);
    let all = shortcuts::celestials().unwrap();
    // Tidus's at full power, then Wakka's as found.
    all[1].add(save(&mut app)).unwrap();
    let one = warning(&mut app).unwrap();
    assert!(one.soft && one.text == "There's a celestial weapon without all the flags marked");
    assert_eq!(one.tip, "Tidus: weapon found\nTidus: crest used\nTidus: crest and sigil used");
    all[8].add(save(&mut app)).unwrap();
    let two = warning(&mut app).unwrap();
    assert!(two.text.starts_with("There are 2 ") && two.tip.ends_with("\nWakka: weapon found"));
    app.fix(Fix::Celestials);
    assert_eq!(warning(&mut app), None);
    assert!(celestial::unmarked(save(&mut app)).is_empty() && app.unsaved() && folder.untouched());
}

/// The Abilities card adds and removes what its tab says. For a party member that waits on the grid; an aeon's goes into the save.
#[test]
fn the_ability_tabs_edit_their_own_kind() {
    use ffx_core::{abilities::{self, Kind}, edit};
    let folder = Folder::new("abilities", &[("ffx_012", fixtures::LATER)]);
    let (tidus, valefor) = (0, edit::FIRST_AEON);
    let at = |ts: &[Target], label: &str| ts.iter().find(|t| t.label.starts_with(label)).unwrap_or_else(|| panic!("no {label}")).rect;
    for ch in [tidus, valefor] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::empty();
        app.open(&folder.dir.join("ffx_012"));
        app.chars.ch = ch;
        let bytes = |app: &App| app.session.as_ref().unwrap().opened.save.buf.clone();
        let known = |app: &App| {
            let save = app.sphere.pending.applied(&app.session.as_ref().unwrap().opened.save).unwrap();
            abilities::all().iter().filter(|a| edit::character_flag(&save, a.flag, ch).unwrap()).map(|a| a.flag.label).collect::<Vec<_>>()
        };
        let of = |kind| abilities::all().iter().filter(move |a| a.kind == kind).map(|a| a.flag.label);
        let (start, before) = (bytes(&app), known(&app));
        frame(&ctx, &mut app, vec![]);
        let mut shown = frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, at(&shown, "Black Magic (").center());
        shown = frame(&ctx, &mut app, vec![]);

        // The picker is left of the button. Take its last entry that is on screen.
        let picker = at(&shown, "Learn all").left_center() - vec2(40.0, 0.0);
        tap(&ctx, &mut app, picker);
        let open = frame(&ctx, &mut app, vec![]);
        let new = of(Kind::BlackMagic).find(|n| !before.contains(n)).unwrap();
        assert!(open.iter().all(|t| t.label != "Holy"), "only black magic is offered");
        tap(&ctx, &mut app, open.iter().rfind(|t| t.label == new).expect("an entry in the picker").rect.center());
        let now = known(&app);
        assert!(now.contains(&new) && now.len() == before.len() + 1);
        assert_eq!(bytes(&app) == start, ch == tidus, "only the grid's wait");
        assert_eq!(app.sphere.pending.is_empty(), ch != tidus);

        shown = frame(&ctx, &mut app, vec![]);
        click(&ctx, &mut app, at(&shown, "Learn all").center());
        let now = known(&app);
        assert!(of(Kind::BlackMagic).all(|n| now.contains(&n)));
        assert!(now.iter().all(|n| before.contains(n) || of(Kind::BlackMagic).any(|b| b == *n)), "the other tabs stay");

        // Take off everything that was added.
        while known(&app).len() > before.len() {
            shown = frame(&ctx, &mut app, vec![]);
            let list: Vec<_> = known(&app).into_iter().filter(|n| of(Kind::BlackMagic).any(|b| b == *n)).collect();
            let i = list.iter().position(|n| !before.contains(n)).unwrap();
            let mut removers: Vec<_> = shown.iter().filter(|t| t.label == "×").map(|t| t.rect.center()).collect();
            removers.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
            assert_eq!(removers.len(), list.len(), "a × per line");
            click(&ctx, &mut app, removers[i]);
            assert!(!known(&app).contains(&list[i]));
        }
        assert_eq!(known(&app), before);
        assert!(bytes(&app) == start && app.sphere.pending.is_empty(), "back where it began");
    }
    assert!(folder.untouched());
}

/// An ability picker on the Equipment tab offers its own ability but not those of the item's other slots.
#[test]
fn an_item_is_not_offered_an_ability_it_has() {
    use ffx_core::{equipment as eq, tables::AUTO_ABILITIES};
    let mut save = fixtures::save(fixtures::LATER);
    // The first item in the list is armor.
    let entry = |name: &str| ffx_core::tables::find_name(AUTO_ABILITIES, name).unwrap();
    for (slot, name) in ["Auto-Haste", "Empty", "Auto-Med", "Auto-Phoenix"].into_iter().enumerate() {
        eq::set_auto_ability(&mut save, 0, slot, entry(name)).unwrap();
    }
    save.finalize(true);
    let folder = Folder::new("equipment-picker", &[("ffx_012", &save.buf)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    app.tab = Tab::Equipment;
    let at = |ts: &[Target], label: &str| ts.iter().find(|t| t.label == label).unwrap_or_else(|| panic!("no {label}")).rect;
    frame(&ctx, &mut app, vec![]);
    let shown = frame(&ctx, &mut app, vec![]);
    for all in [false, true] {
        let check = at(&shown, "Show all abilities");
        if all {
            tap(&ctx, &mut app, check.center());
        }
        // The picker of the fourth slot is right above the checkbox.
        let picker = check.right_top() - vec2(10.0, 18.0);
        tap(&ctx, &mut app, picker);
        let open = frame(&ctx, &mut app, vec![]);
        let offered = |name: &str| open.iter().any(|t| t.label == name);
        for (name, want) in [("Empty", true), ("Auto-Phoenix", true), ("Auto-Potion", true), ("Auto-Haste", false), ("Auto-Med", false), ("Alchemy", all), ("Nothing", false)] {
            assert_eq!(offered(name), want, "{name}, all: {all}");
        }
        tap(&ctx, &mut app, at(&open, "Auto-Potion").center());
        let r = eq::Record::read(&app.session.as_ref().unwrap().opened.save, 0).unwrap();
        assert_eq!(r.auto_ability_code(3), entry("Auto-Potion").memory_bytes()[..]);
        // Back, for the next round.
        eq::set_auto_ability(&mut app.session.as_mut().unwrap().opened.save, 0, 3, entry("Auto-Phoenix")).unwrap();
        frame(&ctx, &mut app, vec![]);
    }
    assert!(folder.untouched());
}

/// A party slot offers the enabled main characters who aren't in another slot, and Override everyone who isn't.
#[test]
fn the_party_order_offers_only_who_can_join() {
    use ffx_core::{actions, edit};
    let folder = Folder::new("party-picker", &[("ffx_012", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    app.tab = Tab::Characters;
    let save = |app: &mut App, edit: &dyn Fn(&mut ffx_core::save::Save)| edit(&mut app.session.as_mut().unwrap().opened.save);
    // The ↔ that can be clicked, from the left.
    let swaps = |app: &mut App| -> Vec<Rect> {
        frame(&ctx, app, vec![]);
        let mut all: Vec<_> = frame(&ctx, app, vec![]).iter().filter(|t| t.label == "↔").map(|t| t.rect).collect();
        all.sort_by(|a, b| a.left().total_cmp(&b.left()));
        all
    };
    // Slots 1 to 3 hold someone, the rest nobody.
    let first = swaps(&mut app);
    assert_eq!(first.len(), 2, "nobody swaps with an empty slot");
    let first = first[0];
    let (slot_1, slot_2) = (first.left_center() - vec2(60.0, 0.0), first.right_center() + vec2(60.0, 0.0));
    tap(&ctx, &mut app, first.center());
    let order = app.session.as_ref().unwrap().opened.save.get(edit::PARTY_ORDER_OFFSET, 3).unwrap().to_vec();
    let start = fixtures::save(fixtures::LATER).get(edit::PARTY_ORDER_OFFSET, 3).unwrap().to_vec();
    assert_eq!(order, [start[1], start[0], start[2]]);
    // The names in the list of a slot.
    let offered = |app: &mut App, slot: Pos2| -> Vec<String> {
        frame(&ctx, app, vec![]);
        let before: Vec<_> = frame(&ctx, app, vec![]).iter().map(|t| t.id).collect();
        tap(&ctx, app, slot);
        let open = frame(&ctx, app, vec![]);
        let mut new: Vec<_> = open.iter().filter(|t| !before.contains(&t.id) && !t.label.is_empty()).collect();
        new.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
        tap(&ctx, app, slot);
        new.iter().map(|t| t.label.clone()).collect()
    };
    // Tidus is in slot 1 now, Lulu in slot 2 and Kimahri in slot 3. The rest of the party comes last, to swap with.
    assert_eq!(offered(&mut app, slot_2), ["Lulu", "Nobody", "Tidus", "Kimahri"]);
    // An aeon in the party is like anyone else there, also without Override.
    save(&mut app, &|s| s.set(edit::PARTY_ORDER_OFFSET + 3, &[8]).unwrap());
    assert_eq!(offered(&mut app, slot_2), ["Lulu", "Nobody", "Tidus", "Kimahri", "Valefor"]);
    save(&mut app, &|s| actions::only_tidus_in_party(s).unwrap());
    let characters = ["Yuna", "Auron", "Kimahri", "Wakka", "Lulu", "Rikku", "Seymour", "Nobody"];
    assert_eq!(offered(&mut app, slot_2), characters, "the empty slot after Tidus takes anyone but aeons");
    assert_eq!(offered(&mut app, slot_1), ["Tidus"], "the first slot can't be emptied");
    assert!(swaps(&mut app).is_empty(), "Tidus can't swap with nobody");
    // The same in the Activation list of Tidus, until someone else is there. It is under the party order.
    app.chars.ch = 0;
    let shown = frame(&ctx, &mut app, vec![]);
    let activation = shown.iter().find(|t| t.label == "Max Stats").unwrap().rect.left_center() - vec2(335.0, 0.0);
    assert_eq!(offered(&mut app, activation), ["Enabled"]);
    save(&mut app, &|s| actions::set_activation(s, 1, edit::ENABLED).unwrap());
    assert_eq!(offered(&mut app, activation), ["Enabled", "Disabled", "Inactivated"]);
    assert_eq!(offered(&mut app, slot_2), ["Yuna", "Nobody"], "only the empty slot takes someone who isn't enabled");
    // Choosing Nobody for her inactivates her, and picking her again brings her back.
    let pick = |app: &mut App, name: &str| {
        tap(&ctx, app, slot_2);
        let open = frame(&ctx, app, vec![]);
        // The list is right under its slot.
        let far = |t: &&Target| (t.rect.center() - slot_2).length();
        let row = open.iter().filter(|t| t.label == name).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap().rect.center();
        tap(&ctx, app, row);
    };
    pick(&mut app, "Nobody");
    let yuna = |app: &App| {
        let s = &app.session.as_ref().unwrap().opened.save;
        (edit::party_member(s, 1).unwrap(), edit::activation(s, 1).unwrap())
    };
    assert_eq!(yuna(&app), (edit::NOBODY, edit::INACTIVATED));
    pick(&mut app, "Yuna");
    assert_eq!(yuna(&app), (1, edit::ENABLED));
    pick(&mut app, "Nobody");
    save(&mut app, &|s| edit::set_activation(s, 2, edit::DISABLED).unwrap());
    app.chars.party_override = true;
    assert!(!offered(&mut app, slot_1).contains(&"Nobody".into()));
    let all = offered(&mut app, slot_2);
    assert_eq!(all[..8], characters, "everyone but Tidus, who is in slot 1");
    assert_eq!(all[8..], edit::CHARACTERS[edit::FIRST_AEON..], "the aeons are apart");

    // What the save holds already is pointed out, and only someone's second slot has a fix.
    use crate::warnings::{self, Fix};
    let warned = |app: &App| -> Vec<(String, Option<Fix>)> {
        let all = warnings::list(&app.session.as_ref().unwrap().opened.save);
        all.into_iter().filter(|w| w.text.to_lowercase().contains("party")).map(|w| (w.text, w.fix)).collect()
    };
    assert_eq!(warned(&app), []);
    save(&mut app, &|s| [2, 0].into_iter().enumerate().for_each(|(i, id)| s.set(edit::PARTY_ORDER_OFFSET + i + 1, &[id]).unwrap()));
    assert_eq!(warned(&app), [("Auron is in party slot 2".into(), None), ("Tidus is in the party again in slot 3".into(), Some(Fix::RepeatedMembers))]);
    app.fix(Fix::RepeatedMembers);
    save(&mut app, &|s| s.set(edit::PARTY_ORDER_OFFSET + 2, &[8]).unwrap());
    assert_eq!(warned(&app)[1], ("Valefor is in party slot 3".into(), None), "an aeon only gets a note");
    save(&mut app, &|s| s.set(edit::PARTY_ORDER_OFFSET + 2, &[edit::NOBODY]).unwrap());
    assert_eq!(warned(&app), [("Auron is in party slot 2".into(), None)]);
    save(&mut app, &|s| s.set(edit::PARTY_ORDER_OFFSET, &[edit::NOBODY]).unwrap());
    assert_eq!(warned(&app)[0], ("Party slot 1 is empty, but a later one isn't".into(), None));
    save(&mut app, &|s| (0..2).for_each(|i| s.set(edit::PARTY_ORDER_OFFSET + i, &[edit::NOBODY]).unwrap()));
    assert_eq!(warned(&app), [("Nobody is in the party".into(), None)]);
    assert!(folder.untouched());
}

/// The party order scrolls sideways with a plain mouse wheel when it doesn't fit.
#[test]
fn the_mouse_wheel_scrolls_the_party_order() {
    let folder = Folder::new("party-wheel", &[("ffx_012", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    app.tab = Tab::Characters;
    app.chars.party_override = true;
    frame(&ctx, &mut app, vec![]);
    let first = |ts: &[Target]| ts.iter().filter(|t| t.label == "↔").map(|t| t.rect.center()).min_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
    let second_slot = first(&frame(&ctx, &mut app, vec![])) + vec2(60.0, 0.0);
    // The slots that hold someone are the first three, so their ↔ leave on the left.
    let wheel = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -100.0), modifiers: Default::default() };
    let before = first(&frame(&ctx, &mut app, vec![])).x;
    frame(&ctx, &mut app, vec![egui::Event::PointerMoved(second_slot), wheel]);
    let mut after = before;
    for _ in 0..30 {
        after = first(&frame(&ctx, &mut app, vec![])).x;
    }
    assert!(after < before - 50.0, "{before} {after}");
    assert!(folder.untouched());
}

/// Tidus starts with Sphere Shot in a slot that isn't open yet. It has to be there when the slot opens,
/// also after typing a level like 12 over another, which passes through level 1.
#[test]
fn a_technique_stays_in_its_slot_while_the_slot_is_closed() {
    use ffx_core::blitzball as blitz;
    const SPHERE_SHOT: u8 = 3;
    let folder = Folder::new("blitz-slot", &[("ffx_000", fixtures::EARLY)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_000"));
    app.blitz.open = true;
    let now = |app: &App| {
        let save = &app.session.as_ref().unwrap().opened.save;
        (blitz::slots(save, blitz::TIDUS), blitz::equipped(save, blitz::TIDUS, 0))
    };
    assert_eq!(now(&app), (0, SPHERE_SHOT));
    let shown = tap(&ctx, &mut app, pos2(1500.0, 1300.0));
    // The number fields have no label. The level is the top one of those above and right of this button.
    let below = shown.iter().find(|t| t.label == "Max level").expect("the player page").rect;
    let is_field = |t: &&Target| t.label.is_empty() && t.rect.width() < 50.0 && t.rect.left() > below.right() && t.rect.left() < below.right() + 100.0;
    let fields = shown.iter().filter(is_field).filter(|t| (below.top() - 150.0..below.top()).contains(&t.rect.top()));
    let level = fields.map(|t| t.rect.center()).min_by(|a, b| a.y.total_cmp(&b.y)).expect("the level");
    let enter = |app: &mut App, text: &str| {
        let key = |pressed| egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
        tap(&ctx, app, level);
        for c in text.chars() {
            frame(&ctx, app, vec![egui::Event::Text(c.into())]);
        }
        frame(&ctx, app, vec![key(true), key(false)]);
        frame(&ctx, app, vec![]);
        now(app)
    };
    assert_eq!(enter(&mut app, "3"), (1, SPHERE_SHOT), "opened");
    assert_eq!(enter(&mut app, "2"), (0, SPHERE_SHOT), "closed");
    assert_eq!(enter(&mut app, "12"), (3, SPHERE_SHOT), "past level 1");
    assert_eq!(enter(&mut app, "20"), (4, SPHERE_SHOT), "past level 2");
}

/// Checking an overdrive mode zeroes its count, and unchecking it brings the count back, also after a
/// look at someone else and after Get All Overdrive Modes.
#[test]
fn an_overdrive_mode_gets_its_count_back() {
    let folder = Folder::new("modes", &[("ffx_012", fixtures::LATER)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.open(&folder.dir.join("ffx_012"));
    let bytes = |app: &App| app.session.as_ref().unwrap().opened.save.buf.clone();
    // Tidus's Healer: the count and the learned bit.
    let healer = |app: &App| {
        let save = &app.session.as_ref().unwrap().opened.save;
        (save.uint(22130, 2).unwrap(), save.bit(22164, 3).unwrap())
    };
    let press = |app: &mut App, label: &str| {
        frame(&ctx, app, vec![]);
        let shown = frame(&ctx, app, vec![]);
        let at = shown.iter().find(|t| t.label.starts_with(label)).unwrap_or_else(|| panic!("no {label}")).rect;
        tap(&ctx, app, at.center());
    };
    let start = bytes(&app);
    assert_eq!(healer(&app), (80, false));
    press(&mut app, "Healer");
    assert_eq!(healer(&app), (0, true));
    app.chars.ch = 1;
    frame(&ctx, &mut app, vec![]);
    app.chars.ch = 0;
    press(&mut app, "Healer");
    assert!(bytes(&app) == start);

    press(&mut app, "More");
    press(&mut app, "Get All Overdrive Modes");
    assert_eq!(healer(&app), (0, true));
    press(&mut app, "Healer");
    assert_eq!(healer(&app), (80, false));
    assert!(folder.untouched());
}

/// Discard on the Abilities card takes back one character's ability changes, those on the grid and those in the
/// save, and leaves everything else pending.
#[test]
fn discarding_abilities_leaves_other_changes() {
    use ffx_core::{abilities, edit, sphere};
    let folder = Folder::new("ability-discard", &[("ffx_012", fixtures::LATER)]);
    for ch in [0, edit::FIRST_AEON] {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut app = App::empty();
        app.open(&folder.dir.join("ffx_012"));
        app.chars.ch = ch;
        let press = |app: &mut App, label: &str| {
            frame(&ctx, app, vec![]);
            let shown = frame(&ctx, app, vec![]);
            let at = shown.iter().find(|t| t.label == label).map(|t| t.rect.center());
            if let Some(at) = at {
                tap(&ctx, app, at);
            }
            at.is_some()
        };
        assert!(!press(&mut app, "Discard"), "nothing to discard yet");
        // A stat node of Tidus's and an ability of Yuna's, which stay.
        let save = app.session.as_ref().unwrap().opened.save.clone();
        let stat = (0..sphere::NODE_SLOTS).find(|&n| sphere::is_stat(sphere::node_type(&save, n).unwrap()) && !sphere::activated(&save, n, 0).unwrap()).unwrap();
        app.sphere.pending.toggle(&save, stat, 0);
        app.sphere.pending.stage(&save, |s| abilities::set(s, 1, &abilities::all()[0], true)).unwrap();
        assert_eq!(app.sphere.pending.len(), 2);
        // And Kimahri's defeated enemies.
        app.session.as_mut().unwrap().opened.save.set_uint(edit::char_offset(22112, 3), 4, 777).unwrap();
        let want = app.session.as_ref().unwrap().opened.save.buf.clone();

        assert!(press(&mut app, "×") && press(&mut app, "Learn all"));
        assert!(press(&mut app, "×") && press(&mut app, "Discard"));
        assert_eq!(app.sphere.pending.len(), 2);
        assert!(app.session.as_ref().unwrap().opened.save.buf == want);
        assert!(!press(&mut app, "Discard"));

        // After a save, that is what Discard goes back to.
        let s = app.session.as_mut().unwrap();
        s.path = folder.dir.join("ffx_013");
        assert!(press(&mut app, "Learn all"));
        app.save();
        std::fs::remove_file(folder.dir.join("ffx_013")).unwrap();
        assert!(!press(&mut app, "Discard"), "{}", app.status);
    }
    assert!(folder.untouched());
}

/// Every kind of warning shows up in the ⚠ menu, its button makes it go away, and none of that writes to disk.
#[test]
fn the_warnings_menu_fixes_what_it_lists_and_writes_nothing() {
    use crate::{warnings, Session};
    use ffx_core::{edit, equipment as eq, stat_caps, tables};
    let mut odd = fixtures::save(fixtures::LATER);
    let strength = &edit::STRENGTH;
    odd.set_uint(edit::char_offset(22056, 5), 4, 1).unwrap();
    edit::write_stat(&mut odd, strength, 0, 255).unwrap();
    odd.set_uint(edit::char_offset(22085, 2), 1, 255).unwrap();
    // What Max Stats used to give Valefor. Yuna's HP below raises the aeons' too.
    edit::write_stat(&mut odd, strength, 8, 255).unwrap();
    // Tidus's Defense is fine for now, but not with every node.
    let soft = &edit::DEFENSE;
    let top = soft.max - stat_caps::grid_total(&odd, soft);
    edit::write_stat(&mut odd, soft, 0, top + 1).unwrap();
    edit::write_stat(&mut odd, &edit::BASE_HP, 1, 20_000).unwrap();
    stat_caps::fill(&mut odd, 1).unwrap();
    let worn = eq::list().into_iter().find(|e| eq::Record::read(&odd, e.record).is_ok_and(|r| r.occupied() && r.owner() < 7)).unwrap().record;
    let knight = tables::EQUIPMENT_APPEARANCE.iter().find(|e| e.name.contains("Knight Sword")).unwrap();
    eq::set_appearance(&mut odd, worn, knight).unwrap();
    // On weapons and armor alike.
    let twice = tables::find_name(tables::AUTO_ABILITIES, "No Encounters").unwrap();
    for slot in [1, 3] {
        eq::set_auto_ability(&mut odd, worn, slot, twice).unwrap();
    }
    eq::set_critical(&mut odd, worn, 50).unwrap();
    eq::set_damage_formula(&mut odd, worn, 17).unwrap();
    let slots = edit::inventory(&odd).unwrap();
    let (have, free) = (slots.iter().position(|s| !s.is_empty()).unwrap(), slots.iter().position(|s| s.is_empty()).unwrap());
    odd.set(edit::ITEM_CODES_OFFSET + 2 * free, &[slots[have].index, slots[have].kind]).unwrap();
    edit::set_slot_quantity(&mut odd, free, 1).unwrap();
    // Tidus is at level 3, which opens one slot.
    odd.set(ffx_core::blitzball::SLOTS, &[4]).unwrap();
    // Cindy can't learn Cure in the game.
    let cure = ffx_core::abilities::all().iter().find(|a| a.flag.label == "Cure").unwrap();
    ffx_core::abilities::set(&mut odd, 15, cure, true).unwrap();
    // Ultima on a second node, and Flare gone from the grid.
    let on_node = |s: &ffx_core::save::Save, name: &str| {
        let a = ffx_core::abilities::all().iter().find(|a| a.flag.label == name).unwrap();
        (a.node, (0..860).find(|&n| ffx_core::sphere::node_type(s, n) == Ok(a.node)).unwrap())
    };
    let ((ultima, _), (_, flare)) = (on_node(&odd, "Ultima"), on_node(&odd, "Flare"));
    ffx_core::sphere::set_node_type(&mut odd, flare, ultima).unwrap();
    odd.finalize(true);

    let folder = Folder::new("warnings", &[("ffx_012", &odd.buf)]);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut app = App::empty();
    app.show_session(Session::open(&folder.dir.join("ffx_012"), None).unwrap());
    app.warn_duplicates = false;
    let warned = |app: &App| {
        let save = &app.session.as_ref().unwrap().opened.save;
        warnings::list(&app.sphere.pending.applied(save).unwrap())
    };
    let first = warned(&app);
    let texts: Vec<_> = first.iter().map(|w| w.text.clone()).collect();
    for want in ["Lulu, Valefor and Ifrit are low on HP", "Auron has an overdrive gauge", "Valefor has an Aeon's Soul bonus that goes over the maximum", "Tidus: Strength 261, maximum 255", "Yuna: base HP 20,000 goes over 9,999", "can freeze a battle", "Sphere grid: Flare and Ultima not where the game has it", "Blitzball: Tidus's technique slots don't match the level", "Item on more than one line"] {
        assert!(texts.iter().any(|t| t.contains(want)), "{want}: {texts:#?}");
    }
    let soft_text = format!("Tidus: base Defense {}. {top} is the recommended maximum. See Help.", top + 1);
    let grey: Vec<_> = first.iter().skip_while(|w| !w.soft).map(|w| w.text.as_str()).collect();
    assert_eq!(grey, ["Lulu, Valefor and Ifrit are low on HP", &soft_text, "Yuna: base HP 20,000 goes over 9,999. Equip Break HP Limit armor, or lower it to 9,123.", "Valefor has an Aeon's Soul bonus that goes over the maximum. The extra does nothing", "Cindy has abilities the game normally doesn't give", "Guardian Armguard in equipment slot 1: No Encounters more than once", "Guardian Armguard in equipment slot 1: attack power or critical hit not normally in the game", "Guardian Armguard in equipment slot 1: unexpected damage formula", "Blitzball: Tidus's technique slots don't match the level"], "last, and all of them");
    assert!(!app.unsaved() && folder.untouched(), "looking changes nothing");
    // The hover text gives the numbers the fix arrives at.
    let tip = warnings::Fix::Stat { ch: 0, stat: strength }.tip(&odd);
    assert!(tip.starts_with("Activates every Strength node on the sphere grid for Tidus (+172) and lowers base Strength from 255 to 83, for a total of 255."), "{tip}");
    let mut fixed = odd.clone();
    ffx_core::actions::fix_stat(&mut fixed, 0, strength).unwrap();
    assert_eq!((edit::read_stat(&fixed, strength, 0), stat_caps::sphere_bonus(&fixed, 0, strength)), (Ok(83), 172));

    frame(&ctx, &mut app, vec![]);
    let button = |ts: &[Target]| ts.iter().find(|t| t.label == "⚠ ⏷").map(|t| t.rect.center());
    let at = button(&frame(&ctx, &mut app, vec![])).expect("the ⚠ button");
    click(&ctx, &mut app, at);
    let mut shown = frame(&ctx, &mut app, vec![]);
    // Resting on the first Fix shows what it will do.
    let fix = shown.iter().filter(|t| t.label == "Fix").min_by(|a, b| a.rect.top().total_cmp(&b.rect.top())).expect("a button").rect.center();
    frame(&ctx, &mut app, vec![egui::Event::PointerMoved(fix + vec2(1.0, 0.0))]);
    let mut hover = String::new();
    for i in 0..60 {
        let events = if i == 20 { vec![egui::Event::PointerMoved(fix)] } else { vec![] };
        let input = egui::RawInput { screen_rect: Some(SCREEN), events, focused: true, ..Default::default() };
        hover = format!("{:?}", ctx.run(input, |ctx| app.frame(ctx)).platform_output.accesskit_update);
    }
    assert!(hover.contains("Sets the maximum to what the game uses"), "no hover text over the menu");
    // Moving off it takes the hover text away again, so it doesn't cover the buttons below.
    for _ in 0..3 {
        frame(&ctx, &mut app, vec![egui::Event::PointerMoved(pos2(10.0, 700.0))]);
    }
    // The menu stays open from one fix to the next.
    // HP over the maximum and under it are two lines with the same fix, and Yuna's base HP decides which one an aeon is on.
    let kinds = |list: &[warnings::Warning]| {
        let fixes: Vec<_> = list.iter().filter_map(|w| w.fix).collect();
        (0..fixes.len()).filter(|&i| !fixes[..i].contains(&fixes[i])).count()
    };
    let fixable = kinds(&first);
    for left in (0..fixable).rev() {
        let fix = shown.iter().find(|t| t.label == "Fix" || t.label == "Combine").expect("a button").rect.center();
        click(&ctx, &mut app, fix);
        shown = frame(&ctx, &mut app, vec![]);
        let now = warned(&app);
        assert_eq!(kinds(&now), left, "{}: {now:#?}", app.status);
        assert!(app.unsaved() && folder.untouched());
    }
    let look = shown.iter().find(|t| t.label.contains("freeze")).expect("the look has no fix").rect.center();
    click(&ctx, &mut app, look);
    assert!(app.tab == Tab::Equipment && folder.untouched());

    // Discard takes the fixed stats back along with their nodes, but not HP and items.
    let save = &mut app.session.as_mut().unwrap().opened.save;
    app.sphere.pending.discard(save);
    assert_eq!((edit::read_stat(save, strength, 0), edit::read_stat(save, soft, 0)), (Ok(255), Ok(top + 1)));
}

/// Real saves have nothing to warn about, and then there is no button.
#[test]
fn no_warnings_for_the_games_own_saves() {
    for file in [fixtures::EARLY, fixtures::LATER, fixtures::KEYSPHERE_BEFORE, fixtures::KEYSPHERE_AFTER] {
        let found = crate::warnings::list(&fixtures::save(file));
        assert!(found.iter().all(|w| w.fix == Some(crate::warnings::Fix::HpMp)), "{found:#?}");
    }
}
