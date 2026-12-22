//! What differs between two saves, sorted into the areas the editor shows. The row of unsaved changes
//! in the app is made from this.
//!
//! Each area counts what a person would: one inventory line, one piece of equipment, one node for one
//! character. Bytes that only follow from another value (a copy of the play time, a team's size) aren't
//! counted. Anything that differs and belongs to no area is reported as "other changes".

use crate::bits::MultiFlag;
use crate::blitzball as blitz;
use crate::edit::{self, CHARACTERS, CHARACTER_COUNT, CHARACTER_STATS};
use crate::equipment::{self, Record};
use crate::flags::{Flag, CHARACTER_ABILITIES, CHARACTER_STRIDE, OVERDRIVES, OVERDRIVE_MODE_COUNTERS, OVERDRIVE_MODE_FLAGS, SPECIAL_ABILITIES};
use crate::misc::{self, Kind};
use crate::misc_flags::KEY_ITEMS;
use crate::save::{Save, CRC_FIELD_A, CRC_FIELD_B, KEY, KEY_OFFSET, MARKER_OFFSET};
use crate::sphere::{self, Grid, PARTY};
use crate::{abilities, aeon, tables};

/// The changes in one area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area {
    /// What to call one of them, and several.
    one: &'static str,
    many: &'static str,
    /// The name of each change. Empty for an area that isn't counted, such as the language.
    pub names: Vec<String>,
}

impl Area {
    /// "3 stats", or just "language".
    pub fn text(&self) -> String {
        match self.names.len() {
            0 => self.one.to_string(),
            1 => format!("1 {}", self.one),
            n => format!("{n} {}", self.many),
        }
    }
}

/// The changes to one character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    pub name: &'static str,
    pub areas: Vec<Area>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub characters: Vec<Character>,
    /// The areas that belong to no single character, in the order to show them.
    pub areas: Vec<Area>,
}

fn join(areas: &[Area]) -> String {
    areas.iter().map(Area::text).collect::<Vec<_>>().join(", ")
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.characters.is_empty() && self.areas.is_empty()
    }

    /// "Tidus: 3 stats, 2 abilities · Yuna: 1 stat · 12 sphere grid, 2 items"
    pub fn text(&self) -> String {
        self.with(self.characters.iter().map(|c| format!("{}: {}", c.name, join(&c.areas))).collect())
    }

    /// The same with the characters added up: "7 characters: 70 stats · 12 sphere grid"
    pub fn short_text(&self) -> String {
        if self.characters.len() < 2 {
            return self.text();
        }
        let mut sum: Vec<Area> = vec![];
        for area in self.characters.iter().flat_map(|c| &c.areas) {
            // A new name is one name; counted, once there are several.
            let names = if area.names.is_empty() { vec![area.one.to_string()] } else { area.names.clone() };
            match sum.iter_mut().find(|a| a.one == area.one) {
                Some(a) => a.names.extend(names),
                None => sum.push(Area { names, ..area.clone() }),
            }
        }
        sum.sort_by_key(|a| CHARACTER_AREAS.iter().position(|c| c.0 == a.one));
        self.with(vec![format!("{} characters: {}", self.characters.len(), join(&sum))])
    }

    fn with(&self, mut parts: Vec<String>) -> String {
        if !self.areas.is_empty() {
            parts.push(join(&self.areas));
        }
        parts.join(" · ")
    }

    /// One line per area with the names of its changes, up to `most` of them.
    pub fn details(&self, most: usize) -> Vec<String> {
        let line = |who: &str, a: &Area| {
            let mut s = format!("{who}{}", a.text());
            if !a.names.is_empty() {
                s.push_str(": ");
                s.push_str(&a.names.iter().take(most).map(String::as_str).collect::<Vec<_>>().join(", "));
            }
            if a.names.len() > most {
                s.push_str(&format!(" and {} more", a.names.len() - most));
            }
            s
        };
        let characters = self.characters.iter().flat_map(|c| c.areas.iter().map(|a| line(&format!("{}: ", c.name), a)));
        characters.chain(self.areas.iter().map(|a| line("", a))).collect()
    }

    fn add(&mut self, one: &'static str, many: &'static str, names: Vec<String>) {
        if !names.is_empty() {
            self.areas.push(Area { one, many, names });
        }
    }

    pub(crate) fn add_language(&mut self) {
        self.areas.push(Area { one: "language", many: "", names: vec![] });
    }
}

/// The areas of a character, in the order to show them.
const CHARACTER_AREAS: [(&str, &str); 4] = [("stat", "stats"), ("ability", "abilities"), ("overdrive mode", "overdrive modes"), ("name", "names")];

/// Two saves, and which of their bits were looked at.
struct Diff<'a> {
    before: &'a Save,
    after: &'a Save,
    seen: Vec<u8>,
}

impl Diff<'_> {
    /// Whether a range differs.
    fn bytes(&mut self, off: usize, len: usize) -> bool {
        self.seen[off..off + len].fill(0xFF);
        self.before.buf[off..off + len] != self.after.buf[off..off + len]
    }

    fn bit(&mut self, off: usize, bit: usize) -> bool {
        let (off, mask) = (off + bit / 8, 1 << (bit % 8));
        self.seen[off] |= mask;
        (self.before.buf[off] ^ self.after.buf[off]) & mask != 0
    }

    fn flag(&mut self, f: &Flag, ch: usize) -> bool {
        self.bit(f.offset + CHARACTER_STRIDE * ch, f.bit)
    }

    /// Whether a checkbox differs. What ticking it does to other flags belongs to it.
    fn multi(&mut self, f: &MultiFlag) -> bool {
        let mut changed = false;
        for b in f.bits {
            changed |= self.bit(b.offset, b.bit as usize);
        }
        if changed && f.java_handler.is_some() {
            let mut only = self.before.clone();
            let on = f.java_checked(self.after).unwrap_or(false);
            if f.write(&mut only, on).is_ok() {
                for (seen, (a, b)) in self.seen.iter_mut().zip(only.buf.iter().zip(&self.before.buf)) {
                    *seen |= a ^ b;
                }
            }
        }
        changed
    }

    /// Whether anything differs that no area looked at.
    fn rest(&self) -> bool {
        self.before.buf.iter().zip(&self.after.buf).zip(&self.seen).any(|((a, b), seen)| (a ^ b) & !seen != 0)
    }
}

/// What changed from `before` to `after`. `synced` are the abilities and nodes that were matched when the
/// save was opened (`abilities::sync`), which `before` already has.
///
/// An ability with a node on the save's grid is counted under the sphere grid alone, because the two
/// always change together.
pub fn between(before: &Save, after: &Save, synced: &[(usize, &'static str)]) -> Result<Changes, String> {
    let mut out = Changes::default();
    if before.buf == after.buf && synced.is_empty() {
        return Ok(out);
    }
    let mut d = Diff { before, after, seen: vec![0; before.buf.len()] };
    ignore_derived(&mut d);
    let on_grid = grid_abilities(before, after)?;
    for ch in 0..CHARACTER_COUNT {
        let areas = character(&mut d, ch, &on_grid);
        if !areas.is_empty() {
            out.characters.push(Character { name: CHARACTERS[ch], areas });
        }
    }
    let mut grid: Vec<String> = synced.iter().map(|&(ch, name)| format!("{} {name}", CHARACTERS[ch])).collect();
    grid.extend(sphere_grid(&mut d)?);
    out.add("sphere grid", "sphere grid", grid);
    out.add("item", "items", items(&mut d)?);
    out.add("key item", "key items", KEY_ITEMS.iter().filter(|f| d.multi(f)).map(|f| f.label.to_string()).collect());
    out.add("blitzball", "blitzball", blitzball(&mut d));
    out.add("equipment", "equipment", equipment(&mut d)?);
    out.add("party change", "party changes", party(&mut d));
    out.add("misc", "misc", misc_values(&mut d));
    if d.rest() {
        out.areas.push(Area { one: "other changes", many: "", names: vec![] });
    }
    Ok(out)
}

/// Bytes that are written along with something else.
fn ignore_derived(d: &mut Diff) {
    let stamp = [(CRC_FIELD_A, 2), (CRC_FIELD_B, 2), (MARKER_OFFSET, 1), (KEY_OFFSET, KEY.len())];
    // `actions::sync_party_header`, `sync_misc_header` and `sync_primer_count`.
    let headers = [(5, 7), (16, 4), (3212, 1)];
    let blitzball = [(blitz::SLOTS, blitz::PLAYERS), (blitz::RANK, 1), (blitz::TEAM_SIZE, blitz::TEAMS.len()), (blitz::MARKERS, 14)];
    // Links go along with the nodes they lead to.
    let grid = [(sphere::LINKS, sphere::LINK_COUNT)];
    for (off, len) in stamp.into_iter().chain(headers).chain(blitzball).chain(grid) {
        d.bytes(off, len);
    }
    for ch in 0..CHARACTER_COUNT {
        d.bytes(equipment::worn_offset(ch, false), 2);
        for s in edit::BASE_STATS.iter().map(aeon::total_stat) {
            d.bytes(edit::char_offset(s.offset, ch), s.size);
        }
    }
}

/// The abilities that have a node on the grid of either save.
fn grid_abilities(before: &Save, after: &Save) -> Result<Vec<&'static Flag>, String> {
    let mut types = [false; 256];
    for s in [before, after] {
        for i in 0..Grid::read(s)?.node_count() {
            types[sphere::node_type(s, i)? as usize] = true;
        }
    }
    Ok(abilities::all().iter().filter(|a| types[a.node as usize]).map(|a| a.flag).collect())
}

fn character(d: &mut Diff, ch: usize, on_grid: &[&'static Flag]) -> Vec<Area> {
    let mut stats: Vec<String> = vec![];
    for s in CHARACTER_STATS.iter().chain([&edit::OVERDRIVE_GAUGE_MAX]) {
        if d.bytes(edit::char_offset(s.offset, ch), s.size) {
            stats.push(s.label.into());
        }
    }
    if ch < edit::AFFECTION_CHARACTERS && d.bytes(edit::AFFECTION_OFFSET + 4 * ch, 4) {
        stats.push("Affection".into());
    }

    let mut known = vec![];
    for f in CHARACTER_ABILITIES {
        let linked = ch < PARTY && on_grid.contains(&f);
        if d.flag(f, ch) && !linked {
            known.push(f.label.into());
        }
    }

    let mut modes = vec![];
    for (i, f) in OVERDRIVE_MODE_FLAGS.iter().enumerate() {
        let counter = OVERDRIVE_MODE_COUNTERS.get(i).is_some_and(|c| d.bytes(edit::char_offset(c.offset, ch), c.size));
        if d.flag(f, ch) | counter {
            modes.push(f.label.into());
        }
    }
    if d.bytes(edit::char_offset(edit::OVERDRIVE_MODE_OFFSET, ch), 1) {
        modes.push("the one in use".into());
    }

    d.bytes(misc::name_offset(ch), misc::NAME_SLOT);
    let renamed = misc::character_name(d.before, ch) != misc::character_name(d.after, ch);

    let mut areas = vec![];
    for ((one, many), names) in CHARACTER_AREAS.into_iter().zip([stats, known, modes]) {
        if !names.is_empty() {
            areas.push(Area { one, many, names });
        }
    }
    if renamed {
        let (one, many) = CHARACTER_AREAS[3];
        areas.push(Area { one, many, names: vec![] });
    }
    areas
}

/// Node types, activations for each character, and where they stand: the same things the grid window counts.
fn sphere_grid(d: &mut Diff) -> Result<Vec<String>, String> {
    let mut names = vec![];
    for i in 0..sphere::NODE_SLOTS {
        if d.bytes(sphere::node_offset(i), 1) {
            names.push(format!("type of node {i}"));
        }
        for ch in 0..PARTY {
            if d.bit(sphere::node_offset(i) + 1, ch) {
                let t = sphere::node_type(d.after, i)?;
                let node = tables::find_id(tables::SPHERE_GRID_NODES, t).map_or("node", |e| e.name);
                names.push(format!("{} {node}", CHARACTERS[ch]));
            }
        }
    }
    for ch in 0..PARTY {
        if d.bytes(sphere::POSITIONS + 2 * ch, 2) {
            names.push(format!("{} position", CHARACTERS[ch]));
        }
    }
    Ok(names)
}

fn items(d: &mut Diff) -> Result<Vec<String>, String> {
    let mut names = vec![];
    for i in 0..edit::INVENTORY_SLOTS {
        let changed = d.bytes(edit::ITEM_CODES_OFFSET + 2 * i, 2) | d.bytes(edit::ITEM_QUANTITIES_OFFSET + i, 1);
        let (old, new) = (edit::inventory_slot(d.before, i)?, edit::inventory_slot(d.after, i)?);
        // A quantity without an item means nothing.
        if changed && !(old.is_empty() && new.is_empty()) {
            names.push(if new.is_empty() { old.name() } else { new.name() });
        }
    }
    Ok(names)
}

fn equipment(d: &mut Diff) -> Result<Vec<String>, String> {
    let mut names = vec![];
    for i in 0..equipment::RECORDS {
        if d.bytes(equipment::record_offset(i), equipment::RECORD_LEN) {
            let (old, new) = (Record::read(d.before, i)?, Record::read(d.after, i)?);
            names.push(if new.occupied() { new.name() } else { old.name() });
        }
    }
    Ok(names)
}

fn blitzball(d: &mut Diff) -> Vec<String> {
    let mut names = vec![];
    for p in 0..blitz::PLAYERS {
        let who = blitz::player_name(p);
        for s in [blitz::LEVEL, blitz::EXPERIENCE, blitz::CONTRACT, blitz::SALARY, blitz::LEAGUE_GOALS, blitz::TOURNAMENT_GOALS] {
            if d.bytes(s.offset(p), s.size) {
                names.push(format!("{who} {}", s.label));
            }
        }
        for (t, found) in (1..=blitz::TECHS).flat_map(|t| [(t, false), (t, true)]) {
            let (off, bit) = blitz::tech_flag(p, t, found);
            if d.bit(off, bit) {
                names.push(format!("{who} {}{}", blitz::tech_name(t), if found { " (Tech Find)" } else { "" }));
            }
        }
        for slot in 0..blitz::TECH_SLOTS {
            if d.bytes(blitz::equipped_offset(p, slot), 1) {
                names.push(format!("{who} technique slot {}", slot + 1));
            }
        }
    }
    for (t, team) in blitz::TEAMS.iter().enumerate() {
        if d.bytes(blitz::member_offset(t, 0), blitz::ROSTER) {
            names.push(format!("{team} players"));
        }
        for s in [blitz::WINS, blitz::LOSSES] {
            if d.bytes(s.offset(t), s.size) {
                names.push(format!("{team} {}", s.label));
            }
        }
    }
    let league = [("League round", blitz::LEAGUE_ROUND, 1), ("Tournament status", blitz::TOURNAMENT_STATUS, 1), ("Tournament bracket", blitz::bracket_offset(0), 14)];
    for (label, off, len) in league.into_iter().chain(blitz::PRIZES.map(|(label, off)| (label, off, 2))) {
        if d.bytes(off, len) {
            names.push(label.into());
        }
    }
    for g in misc::GROUPS.iter().filter(|g| g.title == BLITZBALL) {
        names.extend(group(d, g));
    }
    names
}

/// The title of the blitzball group on the Misc tab.
const BLITZBALL: &str = "Blitzball";

fn group(d: &mut Diff, g: &misc::Group) -> Vec<String> {
    let mut names = vec![];
    for f in g.fields {
        let size = match f.kind {
            Kind::Number { size } => size,
            Kind::Choice(_) => 1,
            Kind::Float32 => 4,
        };
        if d.bytes(f.offset, size) {
            names.push(f.label.into());
        }
    }
    names.extend(g.flags.iter().filter(|f| d.multi(f)).map(|f| f.label.to_string()));
    names
}

fn party(d: &mut Diff) -> Vec<String> {
    let mut names = vec![];
    for slot in 0..CHARACTER_COUNT {
        if d.bytes(edit::PARTY_ORDER_OFFSET + slot, 1) {
            names.push(format!("place {}", slot + 1));
        }
    }
    for (ch, who) in CHARACTERS.iter().enumerate() {
        if d.bytes(edit::char_offset(edit::ACTIVATION_OFFSET, ch), 1) {
            names.push(format!("{who} activation"));
        }
    }
    names
}

/// The rest of the Misc / Flags tab.
fn misc_values(d: &mut Diff) -> Vec<String> {
    let mut names: Vec<String> = misc::GROUPS.iter().filter(|g| g.title != BLITZBALL).flat_map(|g| group(d, g)).collect();
    names.extend(OVERDRIVES.iter().chain(SPECIAL_ABILITIES).filter(|f| d.bit(f.offset, f.bit)).map(|f| f.label.to_string()));
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{early, later};
    use crate::{actions, chapter};

    fn text(change: impl FnOnce(&mut Save) -> Result<(), String>) -> String {
        let before = later();
        let mut after = before.clone();
        change(&mut after).unwrap();
        between(&before, &after, &[]).unwrap().text()
    }

    fn stat(label: &str) -> &'static edit::Stat {
        CHARACTER_STATS.iter().find(|s| s.label == label).unwrap()
    }

    #[test]
    fn no_change_and_a_fresh_stamp_say_nothing() {
        assert_eq!(text(|_| Ok(())), "");
        assert_eq!(text(|s| { s.finalize(true); Ok(()) }), "");
    }

    #[test]
    fn every_area_in_order() {
        let t = text(|s| {
            for label in ["Strength", "Magic", "Luck"] {
                edit::write_stat(s, stat(label), 0, 99)?;
            }
            let protect = abilities::all().iter().find(|a| a.flag.label == "Protect").unwrap();
            abilities::set(s, 8, protect, edit::character_flag(s, protect.flag, 8) == Ok(false))?;
            sphere::set_position(s, 1, 3)?;
            edit::set_slot_quantity(s, 0, 7)?;
            edit::set_slot_quantity(s, 1, 7)?;
            blitz::set_level(s, 3, 44)?;
            equipment::set_capacity(s, 0, 4)?;
            misc::GROUPS[0].fields[0].write(s, 123)?;
            Ok(())
        });
        assert_eq!(t, "Tidus: 3 stats · Valefor: 1 ability · 1 sphere grid, 2 items, 1 blitzball, 1 equipment, 1 misc");
    }

    /// The stored total that goes along with an aeon's bonus isn't a change of its own.
    #[test]
    fn an_aeon_bonus_counts_once() {
        assert_eq!(text(|s| aeon::write_bonus(s, &aeon::OwnStats::read(s), 8, stat("Strength"), 5)), "Valefor: 1 stat");
    }

    /// Learning an ability activates its node: one change, not two.
    #[test]
    fn an_ability_with_a_node_counts_once() {
        let known = |s: &Save, a: &abilities::GridAbility| edit::character_flag(s, a.flag, 1) == Ok(true);
        let before = later();
        let a = abilities::all().iter().find(|a| !known(&before, a)).unwrap();
        assert_eq!(text(|s| abilities::set(s, 1, a, true)), "1 sphere grid");
    }

    #[test]
    fn several_characters_can_be_added_up() {
        let before = later();
        let mut after = before.clone();
        for ch in 0..3 {
            edit::write_stat(&mut after, stat("Luck"), ch, 200).unwrap();
        }
        misc::set_character_name(&mut after, 0, "Ace").unwrap();
        let c = between(&before, &after, &[]).unwrap();
        assert_eq!(c.text(), "Tidus: 1 stat, name · Yuna: 1 stat · Auron: 1 stat");
        assert_eq!(c.short_text(), "3 characters: 3 stats, 1 name");
        assert_eq!(c.details(12)[0], "Tidus: 1 stat: Luck");
    }

    #[test]
    fn what_was_matched_on_opening_counts_as_sphere_grid() {
        let c = between(&later(), &later(), &[(0, "Cheer"), (5, "Focus")]).unwrap();
        assert_eq!(c.text(), "2 sphere grid");
        assert_eq!(c.details(1), ["2 sphere grid: Tidus Cheer and 1 more"]);
    }

    #[test]
    fn a_change_without_an_area_is_not_left_out() {
        assert_eq!(text(actions::capture_all_monsters), "other changes");
        assert!(text(|s| { chapter::all()[3].apply(s); Ok(()) }).ends_with("other changes"));
    }

    /// Checkboxes that also set other flags are one change each.
    #[test]
    fn side_effects_of_a_checkbox_are_not_other_changes() {
        for before in [early(), later()] {
            for f in KEY_ITEMS.iter().chain(misc::GROUPS.iter().flat_map(|g| g.flags)) {
                let mut after = before.clone();
                let on = !f.java_checked(&before).unwrap();
                f.write(&mut after, on).unwrap();
                let t = between(&before, &after, &[]).unwrap().text();
                assert!(!t.is_empty() && !t.contains("other"), "{}: {t}", f.label);
            }
        }
    }
}
