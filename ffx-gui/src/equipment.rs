//! Equipment tab: the Java equipment list (200 fixed records) and a record editor.

use crate::widgets::{self, card, number, offset_tip, ACCENT, MUTED};
use eframe::egui::{self, RichText, Ui};
use ffx_core::ability_types;
use ffx_core::edit::CHARACTERS;
use ffx_core::equipment::{self as eq, Record};
use ffx_core::save::Save;
use ffx_core::tables::{self, Entry};
use ffx_core::translate::{msg, tr, tr_in};

pub struct State {
    list: Vec<eq::ListEntry>,
    selected: usize,
    search: String,
    hide_empty: bool,
    show_special: bool,
    clipboard: Option<(String, Record)>,
    combo_filter: String,
    all_abilities: bool,
    /// Keep character, type, look and name in step (on by default; not a hard lock).
    linked: bool,
    /// Scroll the list to the selected item on the next draw.
    reveal: bool,
}

impl State {
    /// Select a record from outside the tab, whatever the list's filters are.
    pub fn select(&mut self, record: usize) {
        let Some(i) = self.list.iter().position(|e| e.record == record) else { return };
        self.selected = i;
        self.search.clear();
        self.show_special |= self.list[i].fixed;
        self.reveal = true;
    }
}

impl Default for State {
    fn default() -> Self {
        State { list: eq::list(), selected: 0, search: String::new(), hide_empty: true, show_special: false, clipboard: None, combo_filter: String::new(), all_abilities: false, linked: true, reveal: false }
    }
}

/// The "+ Add a copy" row at the end of the party slots. It copies the clipboard item, or else the
/// selected one, into the first free slot (Java Paste rules; the copy isn't worn by anyone).
fn add_row(ui: &mut Ui, clip: Option<&str>, selected: &eq::ListEntry, save: &Save) -> bool {
    let free = eq::first_free_slot(save).is_some();
    let sel = Record::read(save, selected.record).ok().filter(|r| r.occupied()).map(|r| label(&r));
    let what = clip.map(str::to_owned).or(sel);
    let tip = match &what {
        Some(item) => format!("{}\n{}", tr!("Copies {item} into the first free slot. Then edit it.", item), tr("(The clipboard item if there is one, otherwise the selected item.)")),
        None => tr("Select an item (or Copy one) first.").into(),
    };
    let r = ui.add_enabled(free && what.is_some(), egui::Button::new(tr("Add a copy")));
    let r = r.on_hover_text(tip);
    let r = if free { r } else { r.on_disabled_hover_text(tr("Every equipment slot is in use.")) };
    r.clicked()
}

/// The record's name as the lists show it: a name that repeats in its table (Buckler, Longsword…)
/// gets its hex code, like the Name list.
pub fn label(r: &Record) -> String {
    match (r.name_table(), r.raw[eq::NAME + 1]) {
        (Some(t), hi) if hi != 0 => match tables::find_memory(t, &r.name_code()) {
            Some(e) => widgets::entry_name(t, e),
            None => r.name(),
        },
        _ => r.name(),
    }
}

/// Why "Slot Occupied" can't be changed: see `eq::can_toggle_occupied`.
const OCCUPIED_LOCKED: &str = msg!("Locked while the item is equipped, or when the save itself marks the slot as in use.");
static WEAPON_ARMOR: &[Entry] = &[Entry::new(msg!("Weapon"), &[0]), Entry::new(msg!("Armor"), &[1])];
/// Java `objectArray`: the 18 characters, without "Nobody".
fn owners() -> &'static [Entry] {
    &tables::PARTY_MEMBERS[..CHARACTERS.len()]
}

fn member(id: u8) -> &'static str {
    tables::find_id(tables::PARTY_MEMBERS, id).map_or("?", |e| tr(e.name))
}

/// Why a non-party look is flagged on party gear.
pub const NOT_PARTY_LOOK: &str = msg!("Not one of the party's normal weapon or armor looks. On a party member's gear this can \
     freeze or crash a battle (in a test, Tidus attacking with the Knight Sword look soft-locked the fight). \
     Pick a look from the top of the list.");

/// Width of the equipment list panel, in points.
pub const LIST_W: f32 = 200.0;

pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save, status: &mut String) -> bool {
    let mut dirty = false;

    // A fixed width: the longest name (Elemental Armguard) plus the slot number fits.
    egui::SidePanel::left("equip_list").resizable(false).exact_width(LIST_W).show_inside(ui, |ui| {
        ui.add_space(6.0);
        ui.add(egui::TextEdit::singleline(&mut st.search).hint_text(tr("Search equipment…")).desired_width(f32::INFINITY));
        let used = st.list.iter().filter(|e| !e.fixed && Record::read(save, e.record).is_ok_and(|r| r.occupied())).count();
        let party_slots = st.list.iter().filter(|e| !e.fixed).count();
        ui.checkbox(&mut st.hide_empty, tr("Hide empty slots"));
        ui.checkbox(&mut st.show_special, tr("Show special/aeon entries"))
            .on_hover_text(tr("List the fixed gear of Seymour, the aeons and the Magus Sisters after the party slots."));
        ui.label(RichText::new(tr!("{used} / {all} slots used", used, all = party_slots)).small().color(MUTED));
        ui.separator();
        let q = st.search.to_lowercase();
        let mut add_copy = false;
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            // A "Slot | Item" table like the Items inventory, but a click-to-select list: the
            // record opens in the editor on the right.
            // The Item column is a fixed width (the panel's), so the stripes don't change size as
            // the selection, the bold "worn" rows or the Add row's text change.
            let mut clicked: Option<usize> = None;
            ui.spacing_mut().button_padding.x = 6.0;
            let item_w = (ui.available_width() - 28.0 - 8.0).max(120.0);
            let cell = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| {
                ui.horizontal(|ui| {
                    ui.set_min_width(item_w);
                    ui.set_max_width(item_w);
                    add(ui);
                });
            };
            egui::Grid::new("equip_table").num_columns(2).striped(true).spacing([8.0, 4.0]).min_col_width(28.0).show(ui, |ui| {
                ui.label(RichText::new(tr("Slot")).color(MUTED));
                cell(ui, &mut |ui| {
                    ui.label(RichText::new(tr("Item")).color(MUTED));
                });
                ui.end_row();
                let mut fixed_header = false;
                for (i, e) in st.list.iter().enumerate() {
                    let Ok(r) = Record::read(save, e.record) else { continue };
                    if e.fixed && !fixed_header {
                        // The Add row closes the party slots; the fixed records follow.
                        ui.label(RichText::new("  +").monospace().color(ACCENT));
                        cell(ui, &mut |ui| add_copy |= add_row(ui, st.clipboard.as_ref().map(|c| c.0.as_str()), &st.list[st.selected], save));
                        ui.end_row();
                        if !st.show_special {
                            break;
                        }
                        ui.label("");
                        cell(ui, &mut |ui| {
                            ui.label(RichText::new(tr("Seymour, aeons & Magus Sisters")).small().color(MUTED));
                        });
                        ui.end_row();
                        fixed_header = true;
                    }
                    if st.hide_empty && !r.occupied() {
                        continue;
                    }
                    let name = if e.fixed { e.label.clone() } else if r.occupied() { label(&r) } else { tr("Empty").into() };
                    if !q.is_empty() && !name.to_lowercase().contains(&q) && !e.label.to_lowercase().contains(&q) {
                        continue;
                    }
                    let num = if e.fixed { String::new() } else { format!("{:>3}", e.number) };
                    ui.label(RichText::new(num).monospace().color(MUTED));
                    let mut rt = RichText::new(&name);
                    if !r.occupied() {
                        rt = rt.color(MUTED).italics();
                    }
                    if r.equipped_on() != 0xFF {
                        rt = rt.strong();
                    }
                    cell(ui, &mut |ui| {
                        let row = widgets::list_row(ui, st.selected == i, rt.clone()).on_hover_text(offset_tip(eq::record_offset(e.record), eq::RECORD_LEN));
                        if st.reveal && st.selected == i {
                            row.scroll_to_me(Some(egui::Align::Center));
                        }
                        if row.clicked() {
                            clicked = Some(i);
                        }
                    });
                    ui.end_row();
                }
            });
            st.reveal = false;
            if let Some(i) = clicked {
                st.selected = i;
            }
        });
        if add_copy {
            let src = st.clipboard.as_ref().map(|c| c.1).or_else(|| Record::read(save, st.list[st.selected].record).ok());
            if let Some(src) = src {
                match eq::add_copy(save, &src) {
                    Ok(i) => {
                        st.selected = i;
                        dirty = true;
                        *status = tr!("Added a copy in {slot}", slot = st.list[i].label);
                    }
                    Err(e) => *status = e,
                }
            }
        }
    });

    egui::CentralPanel::default().show_inside(ui, |ui| {
        let entry = st.list[st.selected].clone();
        let rec = entry.record;
        let Ok(r) = Record::read(save, rec) else { return };
        let base = eq::record_offset(rec);
        egui::ScrollArea::both().auto_shrink([false; 2]).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                // The slot leads, since that's what is edited: the item in it can change.
                let slot = if entry.fixed { entry.label.clone() } else { tr!("Equipment slot {slot}", slot = entry.number) };
                ui.heading(RichText::new(slot).strong());
                let item = if r.occupied() { label(&r) } else { tr("Empty").into() };
                ui.label(RichText::new(item).size(16.0).color(ACCENT));
                ui.label(RichText::new(tr!("record {n}", n = rec)).color(MUTED));
            });
            ui.horizontal(|ui| {
                if ui.button(tr("Copy")).clicked() {
                    st.clipboard = Some((label(&r), r));
                    *status = tr!("Copied {item}", item = label(&r));
                }
                let paste_label = match &st.clipboard {
                    Some((item, _)) => tr!("Paste \"{item}\"", item),
                    None => tr("Paste").into(),
                };
                if ui.add_enabled(st.clipboard.is_some(), egui::Button::new(paste_label))
                    .on_hover_text(tr("Keeps who wears the item in this slot. If someone does, its character and type stay too."))
                    .clicked()
                {
                    if let Some((_, c)) = &st.clipboard {
                        dirty |= eq::paste(save, rec, c).is_ok();
                    }
                }
            });
            ui.add_space(8.0);

            // Cards reflow with the width: Record and Combat share one column (same width) and
            // Auto-Abilities sits beside them, or everything stacks when there is no room.
            let left_w = 330.0;
            let right_w = 280.0;
            let side_by_side = ui.available_width() >= left_w + right_w + 2.0 * 26.0 + 12.0 + 12.0;
            if side_by_side {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        dirty |= record_card(ui, st, save, rec, &r, base, left_w, status);
                        ui.add_space(8.0);
                        dirty |= combat_card(ui, st, save, rec, &r, base, left_w);
                    });
                    ui.add_space(4.0);
                    dirty |= auto_card(ui, st, save, rec, &r, base, right_w);
                });
            } else {
                let w = (ui.available_width() - 40.0).clamp(240.0, left_w);
                dirty |= record_card(ui, st, save, rec, &r, base, w, status);
                ui.add_space(8.0);
                dirty |= combat_card(ui, st, save, rec, &r, base, w);
                ui.add_space(8.0);
                dirty |= auto_card(ui, st, save, rec, &r, base, w);
            }
            ui.add_space(8.0);
            ui.collapsing(tr("Raw bytes"), |ui| {
                let hex: Vec<String> = r.raw.iter().map(|b| format!("{b:02X}")).collect();
                ui.monospace(hex.join(" "));
            });
        });
    });
    dirty
}

#[allow(clippy::too_many_arguments)]
fn record_card(ui: &mut Ui, st: &mut State, save: &mut Save, rec: usize, r: &Record, base: usize, min_w: f32, status: &mut String) -> bool {
    let mut dirty = false;
    let linked = st.linked;
    // With linking on, party gear lists only names of its own type (Weapon or Armor). The look
    // list stays open: every look is listed, and a party look switches the character and type.
    let (filter, armor) = (linked && r.is_party(), r.is_armor());
    card(ui, tr("Item in this slot"), |ui| {
        ui.set_min_width(min_w);
        egui::Grid::new("equip").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label(tr("Slot Occupied"));
            let mut occ = r.occupied();
            let can = eq::can_toggle_occupied(r);
            let tip = if can {
                widgets::bit_tip(base + eq::OCCUPIED, 0)
            } else {
                tr(OCCUPIED_LOCKED).to_string()
            };
            if ui.add_enabled(can, egui::Checkbox::without_text(&mut occ)).on_hover_text(tip).on_disabled_hover_text(tr(OCCUPIED_LOCKED)).changed() {
                dirty |= eq::set_occupied(save, rec, occ).is_ok();
            }
            ui.end_row();

            ui.label(tr("Equip Character"));
            if let Some(e) = widgets::table_combo(ui, "owner", owners(), &[r.owner()], 160.0, &mut st.combo_filter, offset_tip(base + eq::OWNER, 1)) {
                let res = if linked { eq::set_owner_linked(save, rec, e.id()) } else { eq::set_owner(save, rec, e.id()).map(|_| false) };
                dirty |= apply(save, r, rec, res, status);
            }
            ui.end_row();

            ui.label(tr("Type"));
            if let Some(e) = widgets::table_combo(ui, "kind", WEAPON_ARMOR, &[r.raw[eq::KIND]], 160.0, &mut st.combo_filter, offset_tip(base + eq::KIND, 1)) {
                let res = if linked { eq::set_armor_linked(save, rec, e.id() == 1) } else { eq::set_armor(save, rec, e.id() == 1).map(|_| false) };
                dirty |= apply(save, r, rec, res, status);
            }
            ui.end_row();

            ui.label(tr("Name"));
            match r.name_table() {
                Some(t) => {
                    if let Some(e) = widgets::table_combo_where(ui, ("name", r.owner()), t, &r.name_code(), 220.0, &mut st.combo_filter, offset_tip(base + eq::NAME, 2), |e| !filter || eq::name_entry_is_armor(e).is_none_or(|a| a == armor)) {
                        let res = if linked { eq::set_name_linked(save, rec, e) } else { eq::set_name(save, rec, e).map(|_| false) };
                        dirty |= apply(save, r, rec, res, status);
                    }
                }
                None => {
                    ui.label(RichText::new(r.name()).color(MUTED))
                        .on_hover_text(tr("Gear for aeons, Seymour and the Magus Sisters is named after its owner"));
                }
            }
            ui.end_row();

            ui.label(tr("Appearance"));
            ui.horizontal(|ui| {
                let tip = offset_tip(base + eq::APPEARANCE, 2);
                let look = r.appearance_code();
                let picked = if r.is_party() {
                    // Party gear: this character's looks for this type first, then the other party
                    // looks, then the non-party ones, marked as a risk.
                    let (owner, armor) = (r.owner(), r.is_armor());
                    let who = tr(owners()[owner as usize].name);
                    let own = if armor { tr!("{who}'s armor", who) } else { tr!("{who}'s weapons", who) };
                    let groups = [
                        widgets::Group { title: &own, warn: None },
                        widgets::Group { title: tr("Other party looks"), warn: None },
                        widgets::Group { title: tr("Special looks: can freeze battles"), warn: Some(tr(NOT_PARTY_LOOK)) },
                        widgets::Group { title: tr("No look"), warn: None },
                    ];
                    let p = widgets::grouped_combo(ui, "look", tables::EQUIPMENT_APPEARANCE, &look, 220.0, &mut st.combo_filter, tip, &groups, |e| eq::look_fit(owner, armor, e) as usize);
                    if eq::risky_look(look) {
                        widgets::caution(ui, tr(NOT_PARTY_LOOK));
                    }
                    p
                } else {
                    widgets::table_combo(ui, "look", tables::EQUIPMENT_APPEARANCE, &look, 220.0, &mut st.combo_filter, tip)
                };
                if let Some(e) = picked {
                    let res = if linked { eq::set_appearance_linked(save, rec, e) } else { eq::set_appearance(save, rec, e).map(|_| false) };
                    dirty |= apply(save, r, rec, res, status);
                }
            });
            ui.end_row();

            // Only the item's own character or Nobody. If the save has it on someone else, the
            // closed box still says so until it's changed.
            ui.label(tr("Equipped On"));
            if let Some(e) = widgets::table_combo_where(ui, "on", tables::PARTY_MEMBERS, &[r.equipped_on()], 160.0, &mut st.combo_filter, offset_tip(base + eq::EQUIPPED_ON, 1), |e| eq::can_equip_on(r, e.id())) {
                let res = eq::set_equipped_on(save, rec, e.id()).map(|_| false);
                dirty |= apply(save, r, rec, res, status);
            }
            ui.end_row();
        });
        ui.checkbox(&mut st.linked, tr("Keep character, type and look in step")).on_hover_text(
            tr("Picking a character or Weapon/Armor moves a look or name that doesn't fit to the first one that does.\n\
             Picking a look (Ball, Doll, Shield…) switches to the character and type it belongs to,\n\
             The Name list shows only this item's type (weapons or armor); a celestial or starting\n\
             weapon name brings its own look. The Appearance list shows every look.\n\
             Only the seven party members; special looks like Rifle are left alone. Untick to edit freely."),
        );
    });
    dirty
}

/// Report a linked edit: true when it was written. When it also moved other fields, the status
/// line says what the item is now, and a change of owner that took it off its wearer says so.
fn apply(save: &Save, was: &Record, rec: usize, res: Result<bool, String>, status: &mut String) -> bool {
    match res {
        Ok(moved) => {
            if let (true, Ok(n)) = (moved, Record::read(save, rec)) {
                let (item, who) = (label(&n), member(n.owner()));
                let look = widgets::entry_label(tables::EQUIPMENT_APPEARANCE, &n.appearance_code());
                *status = if n.is_armor() {
                    tr!("Kept in step: {item} is now {who}'s armor, look {look}", item, who, look)
                } else {
                    tr!("Kept in step: {item} is now {who}'s weapon, look {look}", item, who, look)
                };
            }
            if let Ok(n) = Record::read(save, rec) {
                if n.owner() != was.owner() && n.equipped_on() == eq::NOBODY && was.equipped_on() != eq::NOBODY {
                    let wearer = member(was.equipped_on());
                    *status = tr!("{item} was taken off {who}: it belongs to another character now", item = label(&n), who = wearer);
                }
            }
            true
        }
        Err(e) => {
            *status = e;
            false
        }
    }
}

fn combat_card(ui: &mut Ui, st: &mut State, save: &mut Save, rec: usize, r: &Record, base: usize, min_w: f32) -> bool {
    let mut dirty = false;
    card(ui, tr("Combat"), |ui| {
        ui.set_min_width(min_w);
        egui::Grid::new("combat").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            ui.label(tr("Damage Formula"));
            if let Some(e) = widgets::table_combo(ui, "dmg", tables::DAMAGE_FORMULAS, &[r.raw[eq::DAMAGE_FORMULA]], 180.0, &mut st.combo_filter, offset_tip(base + eq::DAMAGE_FORMULA, 1)) {
                dirty |= eq::set_damage_formula(save, rec, e.id()).is_ok();
            }
            ui.end_row();
            ui.label(tr("Attack Power"));
            if let Some(v) = number(ui, r.raw[eq::ATTACK_POWER] as u32, 255, base + eq::ATTACK_POWER, 1) {
                dirty |= eq::set_attack_power(save, rec, v as u8).is_ok();
            }
            ui.end_row();
            ui.label(tr("Critical Hit +%"));
            if let Some(v) = number(ui, r.raw[eq::CRITICAL] as u32, 255, base + eq::CRITICAL, 1) {
                dirty |= eq::set_critical(save, rec, v as u8).is_ok();
            }
            ui.end_row();
        });
    });
    dirty
}

/// Why the item's capacity gets a ⚠, if it does.
pub fn capacity_caution(r: &Record) -> Option<&'static str> {
    (r.filled_abilities() > r.capacity() as usize).then_some(tr("This item has more abilities than slots. Editing Capacity or an ability brings Capacity up to the number of abilities."))
}

/// Why the ability in slot `i` gets a ⚠, if it does.
pub fn ability_caution(r: &Record, i: usize) -> Option<&'static str> {
    if r.ability_mismatch(i) {
        Some(if r.is_armor() { tr("This is a weapon ability on armor.") } else { tr("This is an armor ability on a weapon.") })
    } else if tables::find_memory(tables::AUTO_ABILITIES, &r.auto_ability_code(i)).is_none() {
        Some(tr("The code isn't in the ability list."))
    } else {
        None
    }
}

/// Why an ability that an earlier slot has too gets a ⚠.
pub const REPEATED: &str = msg!("This ability is already on the item. The game normally doesn't put one on twice.");

/// What there is to say about two strengths of one bonus. Not a warning: the game makes such items itself.
fn mixed_bonus_note((name, percents): &(&str, Vec<u32>)) -> String {
    let adds_up = ["HP", "MP"].contains(name);
    let each: Vec<_> = percents.iter().map(|p| format!("+{p}%")).collect();
    let (name, both, sum) = (tr(name), each.join(tr_in("between the strengths of a bonus", " and ")), percents.iter().sum::<u32>());
    if adds_up {
        tr!("{bonus} {both} are the same kind of bonus. They add up to +{sum}%.", bonus = name, both, sum)
    } else {
        tr!("{bonus} {both} are the same kind of bonus. They probably add up to +{sum}%, but that isn't tested yet.", bonus = name, both, sum)
    }
}

fn auto_card(ui: &mut Ui, st: &mut State, save: &mut Save, rec: usize, r: &Record, base: usize, min_w: f32) -> bool {
    let mut dirty = false;
    card(ui, tr("Auto-Abilities"), |ui| {
        ui.set_min_width(min_w);
        egui::Grid::new("aa").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            // Capacity is its own byte (Java line 1229, offset 17639): the number of slots the
            // game gives the item, filled or empty. It can't be worked out from the abilities.
            let (cap, filled) = (r.capacity() as usize, r.filled_abilities());
            ui.label(tr("Capacity"));
            ui.horizontal(|ui| {
                if let Some(e) = widgets::table_combo(ui, "cap", tables::AUTO_ABILITY_SLOTS, &[r.raw[eq::CAPACITY]], 80.0, &mut st.combo_filter, offset_tip(base + eq::CAPACITY, 1)) {
                    dirty |= eq::set_capacity(save, rec, e.id()).is_ok();
                }
                ui.label(RichText::new(tr!("{used} used, {empty} empty", used = filled, empty = cap.saturating_sub(filled))).color(MUTED))
                    .on_hover_text(tr("Empty slots are the ones the game lets you fill later with Customize."));
                if let Some(why) = capacity_caution(r) {
                    widgets::review(ui, why);
                }
            });
            ui.end_row();
            for i in 0..eq::AUTO_ABILITY_SLOTS {
                let label = tr!("Ability {slot}", slot = i + 1);
                if i < cap {
                    ui.label(label);
                } else {
                    ui.label(RichText::new(label).color(egui::Color32::from_gray(85))).on_hover_text(tr("Past this item's capacity"));
                }
                let off = base + eq::AUTO_ABILITY + 2 * i;
                ui.horizontal(|ui| {
                    // Lists only abilities for this item's type unless "Show all" is ticked;
                    // Seymour's, the aeons' and the Magus Sisters' gear always lists all.
                    // An ability in another slot of this item is never listed.
                    let armor = r.is_armor();
                    let filter = !st.all_abilities && r.is_party();
                    let own = r.auto_ability_code(i);
                    let keep = |e: &Entry| {
                        let fits = !filter || ability_types::fits(ability_types::kind_of_entry(e), armor);
                        fits && (e.matches_memory(&own) || !e.memory_bytes().try_into().is_ok_and(|code| r.ability_elsewhere(i, code)))
                    };
                    if let Some(e) = widgets::table_combo_where(ui, ("aa", i), tables::AUTO_ABILITIES, &own, 200.0, &mut st.combo_filter, offset_tip(off, 2), keep) {
                        dirty |= eq::set_auto_ability(save, rec, i, e).is_ok();
                    }
                    if let Some(why) = ability_caution(r, i) {
                        widgets::review(ui, why);
                    }
                    if r.ability_repeated(i) {
                        widgets::review(ui, tr(REPEATED));
                    }
                });
                ui.end_row();
            }
        });
        ui.checkbox(&mut st.all_abilities, tr("Show all abilities"))
            .on_hover_text(tr("List weapon and armor abilities on every item, not just the ones for this item's type."));
        for bonus in r.mixed_bonuses() {
            ui.add_space(4.0);
            // Its own width, so the card keeps the size its fields give it.
            let w = ui.min_rect().width();
            ui.allocate_ui(egui::vec2(w, 0.0), |ui| ui.add(egui::Label::new(RichText::new(mixed_bonus_note(&bonus)).color(MUTED)).wrap()));
        }
    });
    dirty
}
