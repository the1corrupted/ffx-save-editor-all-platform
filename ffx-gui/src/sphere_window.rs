//! Sphere grid editor, opened as its own window from the top bar.

use crate::pending::{Pending, Unlock};
use crate::sphere_map::{self, ring, Map, Menu, Press};
use crate::widgets::{self, card, offset_tip, Combo, ACCENT, MUTED, WARN};
use eframe::egui::{self, Color32, RichText, Ui, Vec2};
use ffx_core::abilities;
use ffx_core::edit::{self, CHARACTERS};
use ffx_core::save::Save;
use ffx_core::sphere::{self, Grid, CATEGORIES, NODE_SLOTS, PARTY};
use ffx_core::tables;
use ffx_core::trails::Way;
use ffx_core::translate::{self, msg, tr, trn};

/// The party members, who are the only ones on the grid.
pub const NAMES: &[&str] = CHARACTERS.split_at(PARTY).0;

/// Catppuccin Mocha (https://catppuccin.com/palette), used for the sphere grid window.
pub mod cat {
    use eframe::egui::Color32;
    pub const GREEN: Color32 = Color32::from_rgb(0xa6, 0xe3, 0xa1);
    pub const TEAL: Color32 = Color32::from_rgb(0x94, 0xe2, 0xd5);
    pub const RED: Color32 = Color32::from_rgb(0xf3, 0x8b, 0xa8);
    pub const MAROON: Color32 = Color32::from_rgb(0xeb, 0xa0, 0xac);
    pub const PEACH: Color32 = Color32::from_rgb(0xfa, 0xb3, 0x87);
    pub const YELLOW: Color32 = Color32::from_rgb(0xf9, 0xe2, 0xaf);
    pub const SAPPHIRE: Color32 = Color32::from_rgb(0x74, 0xc7, 0xec);
    pub const MAUVE: Color32 = Color32::from_rgb(0xcb, 0xa6, 0xf7);
    pub const PINK: Color32 = Color32::from_rgb(0xf5, 0xc2, 0xe7);
    pub const FLAMINGO: Color32 = Color32::from_rgb(0xf2, 0xcd, 0xcd);
    pub const TEXT: Color32 = Color32::from_rgb(0xcd, 0xd6, 0xf4);
    pub const OVERLAY0: Color32 = Color32::from_rgb(0x6c, 0x70, 0x86);
    pub const SURFACE2: Color32 = Color32::from_rgb(0x58, 0x5b, 0x70);
    pub const BASE: Color32 = Color32::from_rgb(0x1e, 0x1e, 0x2e);
    pub const CRUST: Color32 = Color32::from_rgb(0x11, 0x11, 0x1b);
}

pub const CHAR_COLORS: [Color32; 7] = [cat::SAPPHIRE, cat::TEXT, cat::MAROON, cat::MAUVE, cat::PEACH, cat::PINK, cat::FLAMINGO];

pub struct State {
    pub open: bool,
    pub ch: usize,
    pub node: usize,
    filter: String,
    pub zoom: f32,
    /// The part of the window that shows the map.
    pub view: egui::Rect,
    /// Where the map's top-left corner sits inside the view (screen points).
    pub pan: Vec2,
    pub pending: Pending,
    /// Which grid's map is loaded below.
    loaded: Option<Grid>,
    pub grid_map: Map,
    pub msg: String,
    /// The mouse button held down on the map.
    pub press: Option<Press>,
    /// The right-click menu of a node.
    pub menu: Option<Menu>,
    /// The way that a button in the menu under the mouse would draw, and whether it opens the locks.
    pub preview: Option<(Way, bool)>,
    /// Let the Type list make any node an ability, and change those that are.
    any_type: bool,
    /// Save node to pan the map to on the next frame (set when a character, or a name in the node list, is picked).
    pub center_on: Option<usize>,
    /// Wheel events the map has acted on (shown in the Zoom tooltip, to help diagnose).
    pub wheel_events: u32,
    /// The list of pending changes was clicked, which shows them in full in File details.
    pub show_details: bool,
    pub save_all: widgets::SaveAll,
}

impl Default for State {
    fn default() -> Self {
        State {
            open: false,
            ch: 0,
            node: 0,
            filter: String::new(),
            zoom: 0.75,
            view: egui::Rect::NOTHING,
            pan: Vec2::new(8.0, 8.0),
            pending: Pending::default(),
            loaded: None,
            grid_map: Map::default(),
            msg: String::new(),
            press: None,
            menu: None,
            preview: None,
            any_type: false,
            wheel_events: 0,
            center_on: None,
            show_details: false,
            save_all: Default::default(),
        }
    }
}

impl State {
    /// Load the map for `grid` if a different one (or none) is loaded.
    fn ensure_map(&mut self, grid: Grid) {
        if self.loaded == Some(grid) {
            return;
        }
        // Changes can be pending before the window first opens (from the Characters tab), so only a
        // switch to another grid drops them.
        if self.loaded.replace(grid).is_some() {
            self.pending = Pending::default();
        }
        self.pan = Vec2::new(8.0, 8.0);
        self.msg.clear();
        self.menu = None;
        self.node = self.node.min(grid.node_count() - 1);
        self.grid_map = Map::parse(sphere::map_text(grid));
    }

    /// Undo or redo changed `save`; these are the pending changes that go with it.
    pub fn restore(&mut self, save: &Save, pending: Pending) {
        // First, as loading another grid's map drops what is pending.
        self.ensure_map(Grid::of(save));
        self.pending = pending;
        self.msg.clear();
    }
}

pub fn node_name(t: u8) -> String {
    widgets::entry_label(tables::SPHERE_GRID_NODES, &[t])
}

/// Draw the window contents.
pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save) {
    let grid = Grid::of(save);
    st.ensure_map(grid);
    st.pending.prune(save);

    egui::TopBottomPanel::top("sg_top").show_inside(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(tr!("{grid} grid", grid = grid.name())).heading().color(ACCENT));
            ui.label(RichText::new(trn!(grid.node_count(), "{n} node", "{n} nodes", n = grid.node_count())).color(MUTED));
            ui.separator();
            ui.label(tr("Character"));
            for (i, n) in NAMES.iter().enumerate() {
                let r = ui
                    .selectable_value(&mut st.ch, i, RichText::new(tr(n)).color(CHAR_COLORS[i]))
                    .on_hover_text(tr("Select, and centre the map on the node this character stands on"));
                if r.clicked() {
                    st.center_on = st.pending.position(save, i).map(|n| n as usize);
                }
            }
            ui.separator();
            widgets::drop_menu(ui, tr("Actions"), |ui| actions_menu(ui, st, save));
        });
        ui.scope(|ui| {
            // As high as its small text.
            ui.spacing_mut().interact_size.y = 0.0;
            ui.horizontal_wrapped(|ui| {
                for u in [Unlock::On, Unlock::TurningOn, Unlock::TurningOff] {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(12.0), egui::Sense::hover());
                    ring(ui.painter(), r.center(), 5.0, 2.0, u.color(), u != Unlock::On);
                    ui.label(RichText::new(u.label()).small().color(u.color()));
                }
            });
        });
        if let Ok(e) = sphere::edition(save) {
            ui.label(RichText::new(&e.summary).small().color(MUTED));
            if let Some(w) = e.warning {
                ui.label(RichText::new(w).small().color(widgets::REVIEW));
            }
        }
        if !st.msg.is_empty() {
            ui.label(RichText::new(&st.msg).small().color(WARN));
        }
    });

    egui::TopBottomPanel::bottom("sg_pending").show_inside(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let has = !st.pending.is_empty();
            st.save_all.button(ui);
            let discard_tip = tr("Forget the pending grid changes, including Auto-build, and abilities changed and Max Stats used on the Characters tab. Other edits, and those made with the Actions menu, are kept.");
            if ui.add_enabled(has, egui::Button::new(tr("Discard"))).on_hover_text(discard_tip).clicked() {
                st.pending.discard(save);
                st.msg.clear();
                // An ability whose node was only pending may be left without it.
                abilities::sync(save).ok();
            }
            ui.separator();
            if ui.button(tr("Clean empty nodes")).on_hover_text(tr("Clear character bits on empty nodes as the game leaves them")).clicked() {
                let n = st.pending.clean_empty(save);
                st.msg = if n == 0 { tr("No empty node has a character bit set.").into() } else { trn!(n, "{n} bits on empty nodes will be cleared.", "{n} bits on empty nodes will be cleared.", n) };
            }
            st.save_all.message(ui);
            if has {
                ui.separator();
                st.show_details |= pending_line(ui, &st.pending);
            }
        });
        ui.add_space(4.0);
    });

    egui::SidePanel::right("sg_side").resizable(true).default_width(330.0).show_inside(ui, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            positions_card(ui, st, save);
            ui.add_space(8.0);
            node_editor(ui, st, save, grid);
            ui.add_space(8.0);
            node_list(ui, st, save, grid);
        });
    });

    egui::CentralPanel::default().show_inside(ui, |ui| {
        sphere_map::show(ui, st, save);
    });
}

/// What is pending, on one line that is cut off where the room ends. Returns whether it was clicked.
fn pending_line(ui: &mut Ui, p: &Pending) -> bool {
    let mut line = egui::text::LayoutJob::default();
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut say = |text: String, color| {
        let space = if line.is_empty() { 0.0 } else { ui.spacing().item_spacing.x };
        line.append(&text, space, egui::TextFormat::simple(font.clone(), color));
    };
    let n = p.len();
    say(trn!(n, "{n} pending:", "{n} pending:", n), cat::YELLOW);
    let on = p.act.values().filter(|v| **v).count();
    let off = p.act.len() - on;
    if on > 0 {
        say(trn!(on, "{n} will unlock", "{n} will unlock", n = on), Unlock::TurningOn.color());
    }
    if off > 0 {
        say(trn!(off, "{n} will lock", "{n} will lock", n = off), Unlock::TurningOff.color());
    }
    if !p.types.is_empty() {
        say(trn!(p.types.len(), "{n} will change", "{n} will change", n = p.types.len()), cat::YELLOW);
    }
    for c in p.redrawn() {
        say(tr!("{who}'s trails will change", who = tr(NAMES[c])), cat::PEACH);
    }
    for (&c, &n) in &p.pos {
        say(tr!("{who} moves to node {n}", who = tr(NAMES[c]), n), cat::PEACH);
    }
    let text = egui::WidgetText::from(line).into_galley(ui, Some(egui::TextWrapMode::Truncate), ui.available_width(), egui::TextStyle::Body);
    let r = ui.add(egui::Label::new(text).selectable(false).sense(egui::Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
    r.on_hover_text(tr("Click to see the changes in File details.")).clicked()
}

/// Runs a change to the save from a button with this label and hover text.
type Run<'a> = dyn FnMut(&mut Ui, &str, &str, &mut dyn FnMut(&mut Save) -> Result<(), String>) + 'a;

fn by_type(ui: &mut Ui, label: &str, ch: Option<usize>, run: &mut Run) {
    ui.menu_button(label, |ui| {
        for (name, lo, hi) in CATEGORIES {
            ui.horizontal(|ui| {
                ui.label(tr(name));
                run(ui, tr("On"), "", &mut |s| sphere::set_category(s, ch, lo, hi, true));
                run(ui, tr("Off"), "", &mut |s| sphere::set_category(s, ch, lo, hi, false));
            });
        }
    });
}

fn actions_menu(ui: &mut Ui, st: &mut State, save: &mut Save) {
    let ch = st.ch;
    let changed = sphere::changed_nodes(&st.pending.shown(save)).is_ok_and(|c| !c.is_empty());
    let mut run = |ui: &mut Ui, label: &str, tip: &str, f: &mut dyn FnMut(&mut Save) -> Result<(), String>| {
        let r = ui.button(label);
        let r = if tip.is_empty() { r } else { r.on_hover_text(tip) };
        if r.clicked() {
            let old = save.clone();
            f(save).ok();
            st.pending.yield_to(&old, save);
            ui.close_menu();
        }
    };
    ui.label(RichText::new(tr!("{who} only", who = tr(NAMES[ch]))).small().color(MUTED));
    run(ui, tr("Activate All Nodes"), tr("Every stat and ability node"), &mut |s| sphere::activate_all(s, Some(ch)));
    run(ui, tr("Deactivate All Nodes"), "", &mut |s| sphere::deactivate_all(s, Some(ch)));
    by_type(ui, tr("Activate / Deactivate by type"), Some(ch), &mut run);
    run(ui, tr("Activate All Links"), "", &mut |s| sphere::set_all_links(s, Some(ch), true));
    let mut clear = ui.button(tr!("Clear {who}'s trails", who = tr(NAMES[ch]))).clicked().then_some(ch..ch + 1);
    ui.separator();
    ui.label(RichText::new(tr("All characters")).small().color(MUTED));
    run(ui, tr("Activate All Nodes (everyone)"), "", &mut |s| sphere::activate_all(s, None));
    run(ui, tr("Deactivate All Nodes (everyone)"), "", &mut |s| sphere::deactivate_all(s, None));
    run(ui, tr("Activate All Links (everyone)"), "", &mut |s| sphere::set_all_links(s, None, true));
    by_type(ui, tr("Activate / Deactivate by type (everyone)"), None, &mut run);
    if ui.button(tr("Clear everyone's trails")).clicked() {
        clear = Some(0..PARTY);
    }
    ui.separator();
    ui.label(RichText::new(tr("Grid contents")).small().color(MUTED));
    let reset = ui.add_enabled(changed, egui::Button::new(tr("Reset All Nodes")));
    let reset = reset.on_hover_text(tr("Puts every node type back to the starting sphere grid, including the level sphere locks. Who has unlocked which node stays the same."));
    let reset = reset.on_disabled_hover_text(tr("Every node already has what it starts the game with.")).clicked();
    run(ui, tr("Max Sphere Grid"), tr("Fills every node that isn't an ability with +4 stats"), &mut |s| sphere::max_sphere_grid(s));
    run(ui, tr("Maximize All Stat Nodes"), "", &mut |s| sphere::maximize_stat_nodes(s));
    run(ui, tr("Minimize All Stat Nodes"), "", &mut |s| sphere::minimize_stat_nodes(s));
    run(ui, tr("Delete All Nodes"), "", &mut |s| sphere::delete_all_nodes(s));
    run(ui, tr("Delete All Non-Ability Nodes"), "", &mut |s| sphere::delete_non_ability_nodes(s));
    run(ui, tr("Delete All Stat Nodes"), "", &mut |s| sphere::delete_stat_nodes(s));
    run(ui, tr("Delete All Ability Nodes"), "", &mut |s| sphere::delete_ability_nodes(s));
    run(ui, tr("Delete All Lock Nodes"), "", &mut |s| sphere::delete_lock_nodes(s));
    ui.separator();
    ui.label(RichText::new(tr("Scramble (shuffle types among their own nodes)")).small().color(MUTED));
    for (label, (_, lo, hi)) in [(tr("Scramble Stat Nodes"), CATEGORIES[0]), (tr("Scramble Ability Nodes"), CATEGORIES[1])] {
        let tip = if hi == CATEGORIES[1].2 { tr("Unlocks, links and positions stay, so characters know whatever lands on their unlocked nodes.") } else { tr("Unlocks, links and positions stay.") };
        run(ui, label, tip, &mut |s| {
            let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
            let mut rng = sphere::SplitMix(seed);
            sphere::scramble(s, lo, hi, &mut |n| rng.below(n))
        });
    }
    if reset {
        st.msg = st.pending.reset(save).err().unwrap_or_default();
        ui.close_menu();
    }
    if let Some(chars) = clear {
        chars.for_each(|c| st.pending.clear_trails(save, c));
        ui.close_menu();
    }
}

/// Why a node's activation can't be toggled here.
pub fn no_toggle_why(t: u8) -> &'static str {
    if sphere::is_lock(t) {
        tr("Locks are removed with a Key Sphere, which turns them into empty nodes, not by unlocking them.")
    } else {
        tr("Empty nodes can't be unlocked. A bit the save already holds can be cleared.")
    }
}

fn node_editor(ui: &mut Ui, st: &mut State, save: &Save, grid: Grid) {
    let i = st.node;
    card(ui, &tr!("Node {i}", i), |ui| {
        ui.set_min_width(ui.available_width());
        let Some(t) = st.pending.node_type(save, i) else { return };
        let off = sphere::node_offset(i);
        match st.pending.new_type(i) {
            Some(new) => ui.label(RichText::new(format!("{} ➡ {}", node_name(sphere::node_type(save, i).unwrap_or(new)), node_name(new))).color(cat::YELLOW)),
            None => ui.label(node_name(t)),
        };
        contents(ui, st, save, i, t);
        // Nobody can have an empty node or a lock.
        if (0..PARTY).any(|c| st.pending.can_set(save, i, c)) {
            ui.label(RichText::new(tr("Unlocked by (green = saved, teal = will unlock, red = will lock)")).small().color(MUTED));
            ui.horizontal_wrapped(|ui| {
                for (c, who) in NAMES.iter().enumerate() {
                    let who = tr(who);
                    let on = st.pending.active(save, i, c);
                    let u = st.pending.state(save, i, c);
                    let mut v = on;
                    let text = RichText::new(who).color(u.color());
                    let text = if u == Unlock::TurningOff { text.strikethrough() } else { text };
                    let tip = tr!("{who}: {state}. {offset}", who, state = u.label(), offset = widgets::bit_tip(off + 1, c));
                    let can = st.pending.can_set(save, i, c);
                    let tip = if can { tip } else { format!("{tip}\n{}", no_toggle_why(t)) };
                    if ui.add_enabled(can, egui::Checkbox::new(&mut v, text)).on_hover_text(tip).on_disabled_hover_text(no_toggle_why(t)).changed() {
                        st.pending.switch(save, i, c, v);
                    }
                }
            });
        }
        egui::CollapsingHeader::new(tr("Advanced")).id_salt("sg_advanced").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Type"));
                let any = st.any_type;
                ui.add_enabled_ui(any || !sphere::is_ability(t), |ui| {
                    let keep = |e: &tables::Entry| any || !sphere::is_ability(e.id());
                    if let Some(e) = Combo::new(tables::SPHERE_GRID_NODES, &[t], 200.0, offset_tip(off, 1)).keep(&keep).show(ui, ("sg_type", i, any)) {
                        st.pending.set_contents(save, i, e.id());
                    }
                });
                let tip = tr("Shows every type, and lets you change ability nodes. The game has each ability in one place, and characters know the abilities on the nodes they have unlocked.");
                if ui.add(egui::Button::new(tr("Advanced Override")).selected(any)).on_hover_text(tip).clicked() {
                    st.any_type = !any;
                }
            });
        });
        if i >= grid.node_count() {
            ui.label(RichText::new(tr!("Beyond the {grid} grid's {n} nodes.", grid = grid.name(), n = grid.node_count())).small().color(WARN));
        }
        if st.grid_map.at(i).is_none() {
            ui.separator();
            ui.label(RichText::new(tr("Not a node on this grid (unused slot)")).color(MUTED));
        }
    });
}

fn positions_card(ui: &mut Ui, st: &mut State, save: &Save) {
    widgets::card_fill(ui, tr("Standing on node"), |ui| {
        // In the party's order, down the first column and then the second.
        let rows = PARTY.div_ceil(2);
        ui.columns(2, |columns| {
            for (i, ui) in columns.iter_mut().enumerate() {
                egui::Grid::new(("sg_pos", i)).num_columns(2).show(ui, |ui| {
                    for c in (0..PARTY).skip(i * rows).take(rows) {
                        let Some(v) = st.pending.position(save, c) else { continue };
                        let staged = st.pending.pos.contains_key(&c);
                        let who = tr(NAMES[c]);
                        ui.label(RichText::new(if staged { format!("{who}*") } else { who.to_string() }).color(CHAR_COLORS[c]));
                        if let Some(n) = widgets::number(ui, v, (NODE_SLOTS - 1) as u32, sphere::POSITIONS + 2 * c, 2) {
                            st.pending.move_to(save, c, n, true);
                        }
                        ui.end_row();
                    }
                });
            }
        });
    });
}

fn node_list(ui: &mut Ui, st: &mut State, save: &Save, grid: Grid) {
    card(ui, tr("Nodes"), |ui| {
        ui.add(egui::TextEdit::singleline(&mut st.filter).hint_text(tr("Filter by number or type…")).desired_width(f32::INFINITY));
        let q = st.filter.to_lowercase();
        egui::ScrollArea::vertical().id_salt("sg_list").max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
            // Fill the card so the scrollbar sits on its right edge.
            ui.set_min_width(ui.available_width());
            for i in 0..grid.node_count() {
                let Ok(t) = sphere::node_type(save, i) else { continue };
                let name = node_name(t);
                if !q.is_empty() && !name.to_lowercase().contains(&q) && !i.to_string().starts_with(&q) {
                    continue;
                }
                let on = st.pending.active(save, i, st.ch);
                let placed = st.grid_map.at(i).is_some();
                let u = st.pending.state(save, i, st.ch);
                let unlocking = st.pending.unlocking(i);
                let new_type = st.pending.new_type(i);
                let mut rt = RichText::new(match new_type {
                    Some(new) => format!("{i:>3}  {name} ➡ {}", node_name(new)),
                    None => format!("{i:>3}  {name}"),
                });
                if unlocking {
                    rt = rt.color(Unlock::TurningOn.color());
                } else if new_type.is_some() && !u.pending() {
                    rt = rt.color(cat::YELLOW);
                } else if u != Unlock::Off {
                    rt = rt.color(u.color());
                } else if !placed {
                    rt = rt.italics();
                }
                if u == Unlock::TurningOff {
                    rt = rt.strikethrough();
                }
                ui.horizontal(|ui| {
                    // Light switch for the selected character: works on every node, with no check of
                    // position or reachability.
                    let mut v = on;
                    let tip = tr!("Unlock / lock for {who}", who = tr(NAMES[st.ch]));
                    if unlocking || st.pending.node_type(save, i).is_some_and(sphere::is_lock) {
                        // For a lock the box is the Key Sphere: ticked = the lock will be removed.
                        let mut key = st.pending.unlocking(i);
                        if ui.checkbox(&mut key, "").on_hover_text(tr("Remove this lock, like a Key Sphere. It becomes an empty node.")).changed() {
                            st.pending.toggle_lock(save, i);
                        }
                    } else if ui.add_enabled(st.pending.can_set(save, i, st.ch), egui::Checkbox::new(&mut v, "")).on_hover_text(tip).on_disabled_hover_text(no_toggle_why(t)).changed() {
                        st.pending.switch(save, i, st.ch, v);
                    }
                    // The name never changes the save: it selects the node and shows it on the map.
                    let r = ui.selectable_label(st.node == i, rt);
                    let r = if placed { r.on_hover_text(tr("Show this node on the map")) } else { r };
                    if r.clicked() {
                        st.node = i;
                        st.center_on = Some(i);
                    }
                });
            }
        });
    });
}

pub const MENU_W: f32 = 270.0;

/// What changes the contents of a node the way the game's spheres do, for the menu and the card beside the map. Abilities
/// stay as they are.
/// Returns whether something was picked.
pub fn contents(ui: &mut Ui, st: &mut State, save: &Save, node: usize, t: u8) -> bool {
    let mut done = false;
    if st.pending.new_type(node).is_some() {
        let old = node_name(sphere::node_type(save, node).unwrap_or(sphere::EMPTY_NODE));
        if ui.button(tr!("Change back to {node}", node = old)).clicked() {
            st.pending.put_back(save, node);
            done = true;
        }
    }
    if sphere::is_lock(t) && ui.button(tr("Open lock")).on_hover_text(tr("Like using a Key Sphere in the game: the lock becomes an empty node.")).clicked() {
        st.pending.toggle_lock(save, node);
        done = true;
    }
    if sphere::is_stat(t) {
        let have: Vec<_> = (0..PARTY).filter(|&c| st.pending.active(save, node, c)).map(|c| tr(NAMES[c])).collect();
        let mut tip = tr("Like a Clear Sphere in the game: the node becomes empty for the whole party.").to_string();
        if !have.is_empty() {
            tip = format!("{tip}\n{}", tr!("Loses it: {names}", names = translate::list(&have)));
        }
        if ui.button(tr("Clear node")).on_hover_text(tip).clicked() {
            st.pending.set_contents(save, node, sphere::EMPTY_NODE);
            done = true;
        }
    }
    if t == sphere::EMPTY_NODE {
        ui.label(tr("Fill with:")).on_hover_text(tr(FILL_TIP));
        egui::Grid::new("sg_fill").num_columns(2).show(ui, |ui| {
            for (i, stat) in edit::BASE_STATS.iter().enumerate() {
                let Some(new) = sphere::nodes_for(stat).map(sphere::StatNodes::strongest) else { continue };
                if ui.add_sized([MENU_W / 2.0 - 6.0, 24.0], egui::Button::new(node_name(new))).on_hover_text(tr(FILL_TIP)).clicked() {
                    st.pending.set_contents(save, node, new);
                    done = true;
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    }
    done
}

const FILL_TIP: &str = msg!("Like the game's spheres: the node changes for the whole party, and each character still has to unlock it.");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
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
}
