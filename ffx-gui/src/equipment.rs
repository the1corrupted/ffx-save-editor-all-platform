//! Equipment tab: the Java equipment list (200 fixed records) and a record editor.

use crate::status_bar::OrTell;
use crate::widgets::{self, card, number, offset_tip, Combo, ACCENT, MUTED};
use eframe::egui::{self, RichText, Ui};
use ffx_core::ability_types;
use ffx_core::arrange::{self, Moves, SortBy};
use ffx_core::edit::{CHARACTERS, NOBODY};
use ffx_core::equipment::{self as eq, Record};
use ffx_core::save::Save;
use ffx_core::shortcuts::{self, Piece};
use ffx_core::tables::{self, Entry};
use ffx_core::sphere::PARTY;
use ffx_core::translate::{msg, tr, trn};

pub struct State {
    list: Vec<eq::ListEntry>,
    selected: usize,
    search: String,
    hide_empty: bool,
    show_special: bool,
    clipboard: Option<(String, Record)>,
    all_abilities: bool,
    /// Keep character, type, look and name in step (on by default; not a hard lock).
    linked: bool,
    /// Whether the values that are the same on all of the game's gear can be changed.
    combat_override: bool,
    /// Asking whether to remove what nobody wears.
    confirm_remove: bool,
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

    /// Items moved to other slots: stay with the selected one, or go to the first if it is gone.
    fn follow(&mut self, moves: &Moves) {
        if !self.list[self.selected].fixed {
            let record = moves.get(&self.list[self.selected].record).copied().unwrap_or(self.list[0].record);
            self.selected = self.list.iter().position(|e| e.record == record).unwrap_or(0);
            self.reveal = true;
        }
    }

    /// Report what a sort or a removal did.
    fn arranged(&mut self, moves: Result<Moves, String>, done: String, status: &mut String) {
        match moves {
            Ok(moves) => {
                self.follow(&moves);
                *status = done;
            }
            Err(e) => *status = e,
        }
    }
}

impl Default for State {
    fn default() -> Self {
        State { list: eq::list(), selected: 0, search: String::new(), hide_empty: true, show_special: false, clipboard: None, all_abilities: false, linked: true, combat_override: false, confirm_remove: false, reveal: false }
    }
}

/// The Actions menu: the celestial weapons, then ready-made gear for each party member.
fn actions_menu(ui: &mut Ui, st: &mut State, save: &mut Save, status: &mut String) {
    let mut entries = |ui: &mut Ui, pieces: Result<Vec<Piece>, String>| {
        let mut armor = false;
        for p in pieces.unwrap_or_default() {
            if p.record.is_armor() && !armor {
                ui.separator();
                armor = true;
            }
            if piece_action(ui, &p, save) {
                match p.add(save) {
                    Ok(record) => {
                        st.select(record);
                        *status = tr!("Added {item} for {who}", item = p.record.name(), who = p.owner());
                    }
                    Err(e) => *status = e,
                }
            }
        }
    };
    ui.menu_button(tr("Celestial Weapons"), |ui| entries(ui, shortcuts::celestials()));
    ui.separator();
    for (owner, who) in CHARACTERS.iter().enumerate().take(PARTY) {
        ui.menu_button(tr(who), |ui| entries(ui, shortcuts::pieces(owner)));
    }
    ui.separator();
    ui.menu_button(tr("Sort by"), |ui| {
        let sorts = [
            (SortBy::Character, false, tr("Character, ascending"), tr("Tidus first, Rikku last")),
            (SortBy::Character, true, tr("Character, descending"), tr("Rikku first, Tidus last")),
            (SortBy::Type, false, tr("Type, ascending"), tr("Weapons first, then armor")),
            (SortBy::Type, true, tr("Type, descending"), tr("Armor first, then weapons")),
        ];
        for (by, descending, label, order) in sorts {
            let mut sorted = save.clone();
            let moves = arrange::sort(&mut sorted, by, descending);
            let blocked = (sorted.bytes() == save.bytes()).then(|| tr("It is in this order already.").into());
            if widgets::menu_action(ui, label, order, vec![], tr("Items that tie keep their order. Everyone keeps wearing the same."), blocked) {
                *save = sorted;
                st.arranged(moves, tr!("Sorted the equipment: {order}", order), status);
            }
        }
    });
    let n = arrange::unequipped(save).map_or(0, |v| v.len());
    let what = vec![trn!(n, "Removes {n} item", "Removes {n} items", n)];
    let blocked = (n == 0).then(|| tr("There is nothing to remove.").into());
    if widgets::menu_action(ui, tr("Remove Unequipped"), tr("Remove all unequipped items and sort the inventory"), what, tr("Celestial weapons and the Brotherhood stay."), blocked) {
        st.confirm_remove = true;
    }
}

/// The menu's entry for one piece: its short name, with a blue + at full power. The hover text has the whole item.
fn piece_action(ui: &mut Ui, p: &Piece, save: &Save) -> bool {
    let mut label = egui::text::LayoutJob::default();
    let font = egui::TextStyle::Button.resolve(ui.style());
    // The placeholder color becomes the button's own, so a grayed out entry looks like one.
    label.append(&p.label, 0.0, egui::TextFormat::simple(font.clone(), egui::Color32::PLACEHOLDER));
    if p.full_power {
        label.append("+", 4.0, egui::TextFormat::simple(font, ACCENT));
    }
    let (item, who) = (p.record.name(), p.owner());
    let title = if p.record.is_armor() { tr!("{item}, {who}'s armor", item, who) } else { tr!("{item}, {who}'s weapon", item, who) };
    widgets::menu_action(ui, label, &format!("{title}\n{}", p.about), p.spec(), tr("Goes into a free slot. Nobody wears it yet."), p.blocked(save))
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

/// Width of the equipment list panel.
pub const LIST_W: f32 = 214.0;
/// Its column of slot numbers.
const SLOT_W: f32 = 30.0;

pub fn show(ui: &mut Ui, st: &mut State, save: &mut Save, status: &mut String) {
    if st.confirm_remove {
        let n = arrange::unequipped(save).map_or(0, |v| v.len());
        let answers = [(tr("Remove Unequipped"), true), (tr("Cancel"), false)];
        let answer = widgets::ask(ui.ctx(), tr("Remove unequipped items?"), &answers, |ui| {
            ui.label(trn!(n, "This removes {n} item that nobody wears and sorts the rest by character.", "This removes {n} items that nobody wears and sorts the rest by character.", n));
            ui.label(tr("Celestial weapons and the Brotherhood stay."));
        });
        if answer == Some(true) {
            let done = trn!(n, "Removed {n} item and sorted the rest", "Removed {n} items and sorted the rest", n);
            st.arranged(arrange::remove_unequipped(save), done, status);
        }
        st.confirm_remove = answer.is_none();
    }

    // A fixed width: the longest name (Elemental Armguard) plus the slot number fits.
    egui::SidePanel::left("equip_list").resizable(false).exact_width(LIST_W).show_inside(ui, |ui| {
        ui.add_space(6.0);
        widgets::drop_menu(ui, tr("Actions"), |ui| actions_menu(ui, st, save, status));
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
            let item_w = (ui.available_width() - SLOT_W - 8.0).max(120.0);
            egui::Grid::new("equip_table").num_columns(2).striped(true).spacing([8.0, 4.0]).min_col_width(SLOT_W).show(ui, |ui| {
                ui.label(RichText::new(tr("Slot")).color(MUTED));
                widgets::cell(ui, item_w, |ui| {
                    ui.label(RichText::new(tr("Item")).color(MUTED));
                });
                ui.end_row();
                let mut fixed_header = false;
                for (i, e) in st.list.iter().enumerate() {
                    let Ok(r) = Record::read(save, e.record) else { continue };
                    if e.fixed && !fixed_header {
                        // The Add row closes the party slots; the fixed records follow.
                        ui.label(RichText::new("  +").monospace().color(ACCENT));
                        widgets::cell(ui, item_w, |ui| add_copy |= add_row(ui, st.clipboard.as_ref().map(|c| c.0.as_str()), &st.list[st.selected], save));
                        ui.end_row();
                        if !st.show_special {
                            break;
                        }
                        ui.label("");
                        widgets::cell(ui, item_w, |ui| {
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
                    } else if r.equipped_on() != NOBODY {
                        rt = rt.strong();
                    }
                    widgets::cell(ui, item_w, |ui| {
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
                ui.label(RichText::new(item).heading().color(ACCENT));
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
                        eq::paste(save, rec, c).or_tell(ui.ctx());
                    }
                }
                delete_button(ui, save, rec, &r, status);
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
                        record_card(ui, st, save, rec, &r, base, left_w, status);
                        ui.add_space(8.0);
                        combat_card(ui, st, save, rec, &r, base, left_w);
                    });
                    ui.add_space(4.0);
                    auto_card(ui, st, save, rec, &r, base, right_w);
                });
            } else {
                let w = (ui.available_width() - 40.0).clamp(240.0, left_w);
                record_card(ui, st, save, rec, &r, base, w, status);
                ui.add_space(8.0);
                combat_card(ui, st, save, rec, &r, base, w);
                ui.add_space(8.0);
                auto_card(ui, st, save, rec, &r, base, w);
            }
            ui.add_space(8.0);
            ui.collapsing(tr("Raw bytes"), |ui| {
                let hex: Vec<String> = r.raw.iter().map(|b| format!("{b:02X}")).collect();
                ui.monospace(hex.join(" "));
            });
        });
    });
}

/// Empties the selected slot. Undo brings the item back, so it doesn't ask. Grayed out with the reason if it can't.
fn delete_button(ui: &mut Ui, save: &mut Save, rec: usize, r: &Record, status: &mut String) {
    let mut after = save.clone();
    let blocked = arrange::delete(&mut after, rec).err();
    let mut tip = tr("Deletes this item and leaves its slot empty. If it is worn armor, it comes off first.").to_string();
    if arrange::is_unique(r) {
        tip = format!("{tip}\n{}", tr("The game gives this weapon only once."));
    }
    let button = ui.add_enabled(blocked.is_none(), egui::Button::new(tr("Delete"))).on_hover_text(tip);
    if button.on_disabled_hover_text(blocked.unwrap_or_default()).clicked() {
        *save = after;
        *status = tr!("Deleted {item}", item = label(r));
    }
}

#[allow(clippy::too_many_arguments)]
fn record_card(ui: &mut Ui, st: &mut State, save: &mut Save, rec: usize, r: &Record, base: usize, min_w: f32, status: &mut String) {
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
                eq::set_occupied(save, rec, occ).or_tell(ui.ctx());
            }
            ui.end_row();

            ui.label(tr("Equip Character"));
            if let Some(e) = Combo::new(owners(), &[r.owner()], 160.0, offset_tip(base + eq::OWNER, 1)).show(ui, "owner") {
                let res = if linked { eq::set_owner_linked(save, rec, e.id()) } else { eq::set_owner(save, rec, e.id()).map(|_| false) };
                apply(save, r, rec, res, status);
            }
            ui.end_row();

            ui.label(tr("Type"));
            if let Some(e) = Combo::new(WEAPON_ARMOR, &[r.raw[eq::KIND]], 160.0, offset_tip(base + eq::KIND, 1)).show(ui, "kind") {
                let res = if linked { eq::set_armor_linked(save, rec, e.id() == 1) } else { eq::set_armor(save, rec, e.id() == 1).map(|_| false) };
                apply(save, r, rec, res, status);
            }
            ui.end_row();

            ui.label(tr("Name"));
            match r.name_table() {
                Some(t) => {
                    if let Some(e) = Combo::new(t, &r.name_code(), 220.0, offset_tip(base + eq::NAME, 2)).keep(&|e| !filter || eq::name_entry_is_armor(e).is_none_or(|a| a == armor)).show(ui, ("name", r.owner())) {
                        let res = if linked { eq::set_name_linked(save, rec, e) } else { eq::set_name(save, rec, e).map(|_| false) };
                        apply(save, r, rec, res, status);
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
                    let p = Combo::new(tables::EQUIPMENT_APPEARANCE, &look, 220.0, tip).grouped(&groups, &|e| (eq::look_fit(owner, armor, e) as usize, 0)).show(ui, "look");
                    if eq::risky_look(look) {
                        widgets::caution(ui, tr(NOT_PARTY_LOOK));
                    }
                    p
                } else {
                    Combo::new(tables::EQUIPMENT_APPEARANCE, &look, 220.0, tip).show(ui, "look")
                };
                if let Some(e) = picked {
                    let res = if linked { eq::set_appearance_linked(save, rec, e) } else { eq::set_appearance(save, rec, e).map(|_| false) };
                    apply(save, r, rec, res, status);
                }
            });
            ui.end_row();

            // Only the item's own character or Nobody. If the save has it on someone else, the
            // closed box still says so until it's changed. A worn weapon can't go to Nobody, so that isn't offered.
            ui.label(tr("Equipped On"));
            let stuck = eq::set_equipped_on(&mut save.clone(), rec, NOBODY).err();
            let mut tip = offset_tip(base + eq::EQUIPPED_ON, 1);
            if let Some(why) = &stuck {
                tip = format!("{why}\n{tip}");
            }
            let keep = |e: &Entry| eq::can_equip_on(r, e.id()) && (e.id() != NOBODY || stuck.is_none());
            if let Some(e) = Combo::new(tables::PARTY_MEMBERS, &[r.equipped_on()], 160.0, tip).keep(&keep).show(ui, "on") {
                let res = eq::set_equipped_on(save, rec, e.id()).map(|_| false);
                apply(save, r, rec, res, status);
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
}

/// Report a linked edit. When it also moved other fields, the status line says what the item is now, and a change of
/// owner that took it off its wearer says so.
fn apply(save: &Save, was: &Record, rec: usize, res: Result<bool, String>, status: &mut String) {
    let (moved, n) = match res.and_then(|moved| Ok((moved, Record::read(save, rec)?))) {
        Ok(now) => now,
        Err(e) => {
            *status = e;
            return;
        }
    };
    if n.owner() != was.owner() && n.equipped_on() == NOBODY && was.equipped_on() != NOBODY {
        *status = tr!("{item} was taken off {who}: it belongs to another character now", item = label(&n), who = member(was.equipped_on()));
    } else if moved {
        let (item, who) = (label(&n), member(n.owner()));
        let look = widgets::entry_label(tables::EQUIPMENT_APPEARANCE, &n.appearance_code());
        *status = if n.is_armor() {
            tr!("Kept in step: {item} is now {who}'s armor, look {look}", item, who, look)
        } else {
            tr!("Kept in step: {item} is now {who}'s weapon, look {look}", item, who, look)
        };
    }
}

/// Why the combat values can't be changed without the override.
const COMBAT_LOCKED: &str = msg!("Nearly all gear in the game has the same values here: Normal, 16 and 3. Only celestial weapons have another damage formula, and gear from a few enemies has attack power 18 or critical hit +6% or +10%. Advanced Override lets you change them.");
pub const UNUSUAL_COMBAT: &str = msg!("Not normally in the game. Its gear has attack power 16 or 18, and critical hit +3%, +6% or +10%.\n\nGoing by the game's damage formula, normal attacks scale with attack power: 255 would hit about 16 times as hard as 16, up to the damage limit. A very high critical hit would make nearly every hit critical. This hasn't been tested in the game.");
pub const RISKY_ATTACK: &str = msg!("Attack power this high could break the damage in battle. Going by the game's damage formula, a very strong character's hit could go past what a 32-bit number holds, which might heal the enemy instead of hurting it. This hasn't been tested in the game. Gear in the game has 16 or 18.");
pub const UNEXPECTED_FORMULA: &str = msg!("Unexpected damage formula: in the game, only celestial weapons have this one.");

fn combat_card(ui: &mut Ui, st: &mut State, save: &mut Save, rec: usize, r: &Record, base: usize, min_w: f32) {
    let on = st.combat_override;
    // A field that only the override unlocks, with a ⚠ after it if there is a reason.
    // It is yellow for `RISKY_ATTACK` and grey for the others.
    let field = |ui: &mut Ui, label: &str, why: Option<&'static str>, add: &mut dyn FnMut(&mut Ui)| {
        ui.label(label);
        ui.horizontal(|ui| {
            let shown = ui.add_enabled_ui(on, |ui| add(ui)).response;
            if !on {
                shown.on_hover_text(tr(COMBAT_LOCKED));
            }
            match why.filter(|_| r.occupied()) {
                Some(RISKY_ATTACK) => widgets::caution(ui, tr(RISKY_ATTACK)),
                Some(why) => widgets::review(ui, tr(why)),
                None => {}
            }
        });
        ui.end_row();
    };
    card(ui, tr("Combat"), |ui| {
        ui.set_min_width(min_w);
        egui::Grid::new("combat").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            field(ui, tr("Damage Formula"), r.odd_formula().then_some(UNEXPECTED_FORMULA), &mut |ui| {
                if let Some(e) = Combo::new(tables::DAMAGE_FORMULAS, &[r.raw[eq::DAMAGE_FORMULA]], 180.0, offset_tip(base + eq::DAMAGE_FORMULA, 1)).show(ui, "dmg") {
                    eq::set_damage_formula(save, rec, e.id()).or_tell(ui.ctx());
                }
            });
            field(ui, tr("Attack Power"), if r.risky_attack() { Some(RISKY_ATTACK) } else { r.odd_attack().then_some(UNUSUAL_COMBAT) }, &mut |ui| {
                if let Some(v) = number(ui, r.raw[eq::ATTACK_POWER] as u32, 255, base + eq::ATTACK_POWER, 1) {
                    eq::set_attack_power(save, rec, v as u8).or_tell(ui.ctx());
                }
            });
            field(ui, tr("Critical Hit +%"), r.odd_critical().then_some(UNUSUAL_COMBAT), &mut |ui| {
                if let Some(v) = number(ui, r.raw[eq::CRITICAL] as u32, 255, base + eq::CRITICAL, 1) {
                    eq::set_critical(save, rec, v as u8).or_tell(ui.ctx());
                }
            });
        });
        if ui.add(egui::Button::new(tr("Advanced Override")).selected(on)).on_hover_text(tr(COMBAT_LOCKED)).clicked() {
            st.combat_override = !on;
        }
    });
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

/// Why an ability slot with zeros gets a ⚠.
pub const ZERO_ABILITY: &str = msg!("This slot holds zeros (00 00). The game writes Empty in a slot without an ability. What it does with zeros is untested.");

/// Why an ability that an earlier slot has too gets a ⚠.
pub const REPEATED: &str = msg!("This ability is already on the item. The game normally doesn't put one on twice.");

fn auto_card(ui: &mut Ui, st: &mut State, save: &mut Save, rec: usize, r: &Record, base: usize, min_w: f32) {
    card(ui, tr("Auto-Abilities"), |ui| {
        ui.set_min_width(min_w);
        egui::Grid::new("aa").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
            // Capacity is its own byte (Java line 1229, offset 17639): the number of slots the
            // game gives the item, filled or empty. It can't be worked out from the abilities.
            // An empty slot holds zeros, which aren't abilities.
            let (cap, filled) = (r.capacity() as usize, if r.occupied() { r.filled_abilities() } else { 0 });
            ui.label(tr("Capacity"));
            ui.horizontal(|ui| {
                if let Some(e) = Combo::new(tables::AUTO_ABILITY_SLOTS, &[r.raw[eq::CAPACITY]], 80.0, offset_tip(base + eq::CAPACITY, 1)).show(ui, "cap") {
                    eq::set_capacity(save, rec, e.id()).or_tell(ui.ctx());
                }
                ui.label(RichText::new(tr!("{used} used, {empty} empty", used = filled, empty = cap.saturating_sub(filled))).color(MUTED))
                    .on_hover_text(tr("Empty slots are the ones the game lets you fill later with Customize."));
                if let Some(why) = capacity_caution(r).filter(|_| r.occupied()) {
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
                        // Zeros are never offered. The closed box still names them.
                        e.memory_bytes() != [0, 0] && fits && (e.matches_memory(&own) || !e.memory_bytes().try_into().is_ok_and(|code| r.ability_elsewhere(i, code)))
                    };
                    if let Some(e) = Combo::new(tables::AUTO_ABILITIES, &own, 200.0, offset_tip(off, 2)).keep(&keep).show(ui, ("aa", i)) {
                        eq::set_auto_ability(save, rec, i, e).or_tell(ui.ctx());
                    }
                    if let Some(about) = ability_types::about(own) {
                        widgets::explain(ui, tr(about));
                    }
                    if let Some(why) = ability_caution(r, i) {
                        widgets::review(ui, why);
                    }
                    if r.occupied() && r.zero_ability(i) {
                        widgets::review(ui, tr(ZERO_ABILITY));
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
    });
}

#[cfg(test)]
#[path = "../tests/unit/equipment.rs"]
mod tests;
