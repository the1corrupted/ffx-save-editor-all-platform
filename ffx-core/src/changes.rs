//! What differs between two saves, sorted into the areas the editor shows. The unsaved changes at
//! the bottom of the app are made from this.
//!
//! Each area counts what a person would: one inventory line, one piece of equipment, one node for one
//! character. Bytes that only follow from another value (a copy of the play time, a team's size) aren't
//! counted. Anything that differs and belongs to no area is reported as "other changes".

use crate::actions::{HEADER_GIL, HEADER_PARTY, HEADER_TIME, PRIMER_COUNT};
use crate::bits::MultiFlag;
use crate::blitzball as blitz;
use crate::copying::{self, Source};
use crate::edit::{self, CHARACTERS, CHARACTER_COUNT, CHARACTER_STATS};
use crate::equipment::{self, Record};
use crate::flags::{Flag, CHARACTER_ABILITIES, CHARACTER_STRIDE, OVERDRIVES, OVERDRIVE_MODE_COUNTERS, OVERDRIVE_MODE_FLAGS, SPECIAL_ABILITIES};
use crate::misc::{self, Kind};
use crate::misc_flags::KEY_ITEMS;
use crate::save::{Save, CRC_FIELD_A, CRC_FIELD_B, KEY, KEY_OFFSET, MARKER_OFFSET, SAVE_LEN};
use crate::sphere::{self, Grid, PARTY};
use crate::tables::{self, Entry};
use crate::unmapped::{self, Value};
use crate::{abilities, aeon, language, monsters, overdrives};
use crate::translate::{self, msg, thousands, tr, trn};

/// Which way a change goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// Gained, or a higher number.
    Up,
    /// Lost, or a lower number.
    Down,
    /// Neither, such as a new name.
    Other,
}

impl Sign {
    pub fn mark(self) -> &'static str {
        match self {
            Sign::Up => "+",
            Sign::Down => "−",
            Sign::Other => "~",
        }
    }
}

/// One line of the list of changes, such as "Strength 15 → 83".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub sign: Sign,
    pub text: String,
    /// For `copying::copy`, if the value can be copied from one save to another.
    pub source: Option<Source>,
}

impl Line {
    fn new(sign: Sign, text: impl Into<String>) -> Line {
        Line { sign, text: text.into(), source: None }
    }

    fn has(name: impl Into<String>, on: bool) -> Line {
        Line::new(if on { Sign::Up } else { Sign::Down }, name)
    }

    fn number(name: &str, old: u32, new: u32) -> Line {
        Line::new(if new > old { Sign::Up } else { Sign::Down }, tr!("{name} {old} → {new}", name, old = thousands(old), new = thousands(new)))
    }

    fn other(name: &str, old: &str, new: &str) -> Line {
        Line::new(Sign::Other, tr!("{name}: {old} → {new}", name, old, new))
    }
}

/// One thing that changed. It counts once, however many lines it takes to say how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub name: String,
    pub lines: Vec<Line>,
    /// The character it is listed under, if it is counted in an area that isn't theirs: a sphere grid node.
    ch: Option<usize>,
}

impl Change {
    fn new(name: impl Into<String>, line: Line) -> Change {
        Change { name: name.into(), lines: vec![line], ch: None }
    }

    fn has(name: impl Into<String>, on: bool) -> Change {
        let name = name.into();
        Change::new(name.clone(), Line::has(name, on))
    }

    fn number(name: impl Into<String>, old: u32, new: u32) -> Change {
        let name = name.into();
        let line = Line::number(&name, old, new);
        Change::new(name, line)
    }

    fn other(name: impl Into<String>, old: &str, new: &str) -> Change {
        let name = name.into();
        let line = Line::other(&name, old, new);
        Change::new(name, line)
    }

    fn of(self, ch: usize) -> Change {
        Change { ch: Some(ch), ..self }
    }

    fn from(mut self, source: Source) -> Change {
        self.lines.iter_mut().for_each(|l| l.source = Some(source));
        self
    }
}

/// What an area is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum About {
    // Of one character.
    Stats,
    Abilities,
    OverdriveModes,
    Name,
    // Of the whole save.
    SphereGrid,
    Items,
    KeyItems,
    Blitzball,
    Equipment,
    Party,
    Misc,
    Unmapped,
    Language,
    Other,
}

impl About {
    /// Whether the row says how many there are. The language, for one, can only change once.
    fn counted(self) -> bool {
        !matches!(self, About::Name | About::Language | About::Other)
    }

    /// "3 stats", or just "language".
    fn text(self, n: usize) -> String {
        match self {
            About::Stats => trn!(n, "{n} stat", "{n} stats", n),
            About::Abilities => trn!(n, "{n} ability", "{n} abilities", n),
            About::OverdriveModes => trn!(n, "{n} overdrive mode", "{n} overdrive modes", n),
            About::Name => tr("name").into(),
            About::SphereGrid => trn!(n, "{n} sphere grid", "{n} sphere grid", n),
            About::Items => trn!(n, "{n} item", "{n} items", n),
            About::KeyItems => trn!(n, "{n} key item", "{n} key items", n),
            About::Blitzball => trn!(n, "{n} blitzball", "{n} blitzball", n),
            About::Equipment => trn!(n, "{n} equipment", "{n} equipment", n),
            About::Party => trn!(n, "{n} party change", "{n} party changes", n),
            About::Misc => trn!(n, "{n} misc", "{n} misc", n),
            About::Unmapped => trn!(n, "{n} unmapped value", "{n} unmapped values", n),
            About::Language => tr("language").into(),
            About::Other => tr("other changes").into(),
        }
    }

    /// The heading over its changes. Those of a character go under the name of the character instead.
    fn title(self) -> &'static str {
        match self {
            About::Stats | About::Abilities | About::OverdriveModes | About::Name => "",
            About::SphereGrid => tr("Sphere grid"),
            About::Items => tr("Items"),
            About::KeyItems => tr("Key items"),
            About::Blitzball => tr("Blitzball"),
            About::Equipment => tr("Equipment"),
            About::Party => tr("Party changes"),
            About::Misc => tr("Misc"),
            About::Unmapped => tr("Unmapped values"),
            About::Language => tr("Language"),
            About::Other => tr("Other changes"),
        }
    }
}

/// The changes in one area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Area {
    about: About,
    pub changes: Vec<Change>,
}

impl Area {
    pub fn text(&self) -> String {
        self.about.text(self.changes.len())
    }

    /// The names of the first changes, up to `most`.
    fn names(&self, most: usize) -> String {
        if !self.about.counted() {
            return String::new();
        }
        let names = translate::list(&self.changes.iter().take(most).map(|c| c.name.as_str()).collect::<Vec<_>>());
        match self.changes.len().saturating_sub(most) {
            0 => names,
            n => tr!("{names} and {n} more", names, n),
        }
    }
}

/// The changes to one character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    pub ch: usize,
    pub areas: Vec<Area>,
}

impl Character {
    fn name(&self) -> &'static str {
        tr(CHARACTERS[self.ch])
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub characters: Vec<Character>,
    /// The areas that belong to no single character, in the order to show them.
    pub areas: Vec<Area>,
}

fn join(areas: &[Area]) -> String {
    translate::list(&areas.iter().map(Area::text).collect::<Vec<_>>())
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.characters.is_empty() && self.areas.is_empty()
    }

    /// "Tidus: 3 stats, 2 abilities · Yuna: 1 stat · 12 sphere grid, 2 items"
    pub fn text(&self) -> String {
        let mut parts: Vec<String> = self.characters.iter().map(|c| tr!("{who}: {text}", who = c.name(), text = join(&c.areas))).collect();
        if !self.areas.is_empty() {
            parts.push(join(&self.areas));
        }
        parts.join(" · ")
    }

    /// Each area ("Tidus: 3 stats") with the names of its changes, up to `most` of them.
    pub fn names(&self, most: usize) -> Vec<(String, String)> {
        let characters = self.characters.iter().flat_map(|c| c.areas.iter().map(|a| (tr!("{who}: {text}", who = c.name(), text = a.text()), a.names(most))));
        characters.chain(self.areas.iter().map(|a| (a.text(), a.names(most)))).collect()
    }

    /// Every change under a heading, characters first. What a character gains or loses on the sphere grid is
    /// listed with the rest of theirs.
    pub fn groups(&self) -> Vec<(String, Vec<&Line>)> {
        let mut groups = vec![];
        for (ch, name) in CHARACTERS.iter().enumerate() {
            let own = self.characters.iter().filter(|c| c.ch == ch).flat_map(|c| &c.areas).flat_map(|a| &a.changes);
            let grid = self.areas.iter().flat_map(|a| &a.changes).filter(|c| c.ch == Some(ch));
            groups.push((tr(name).to_string(), own.chain(grid).flat_map(|c| &c.lines).collect::<Vec<_>>()));
        }
        for a in &self.areas {
            groups.push((a.about.title().to_string(), a.changes.iter().filter(|c| c.ch.is_none()).flat_map(|c| &c.lines).collect()));
        }
        groups.retain(|(_, lines)| !lines.is_empty());
        groups
    }

    fn add(&mut self, about: About, changes: Vec<Change>) {
        if !changes.is_empty() {
            self.areas.push(Area { about, changes });
        }
    }

    pub(crate) fn add_language(&mut self, old: &str, new: &str) {
        self.add(About::Language, vec![Change::other(tr("Save as"), old, new)]);
    }
}

/// The name of a stored code.
fn label(table: &'static [Entry], mem: &[u8]) -> String {
    tables::find_memory(table, mem).map_or_else(|| tr!("unknown {code}", code = format!("{mem:?}")), |e| tr(e.name).to_string())
}

/// The areas of a character, in the order to show them.
const CHARACTER_AREAS: [About; 4] = [About::Stats, About::Abilities, About::OverdriveModes, About::Name];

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

    /// A stored number, before and after, if it differs.
    fn number(&mut self, off: usize, size: usize) -> Option<(u32, u32)> {
        self.bytes(off, size).then(|| (self.before.uint(off, size).unwrap_or(0), self.after.uint(off, size).unwrap_or(0)))
    }

    /// The names of a stored code, before and after, if it differs.
    fn code(&mut self, table: &'static [Entry], off: usize, size: usize) -> Option<(String, String)> {
        self.bytes(off, size).then(|| (label(table, &self.before.buf[off..off + size]), label(table, &self.after.buf[off..off + size])))
    }

    /// `number` as a change, with the name put together only if there is one.
    fn number_change(&mut self, name: impl FnOnce() -> String, off: usize, size: usize) -> Option<Change> {
        self.number(off, size).map(|(old, new)| Change::number(name(), old, new))
    }

    /// `code` as a change, with the name put together only if there is one.
    fn code_change(&mut self, name: impl FnOnce() -> String, table: &'static [Entry], off: usize, size: usize) -> Option<Change> {
        self.code(table, off, size).map(|(old, new)| Change::other(name(), &old, &new))
    }

    fn flag(&mut self, f: &Flag, ch: usize) -> bool {
        self.bit(f.offset + CHARACTER_STRIDE * ch, f.bit)
    }

    /// A checkbox, if it differs. What ticking it does to other flags belongs to it.
    fn multi(&mut self, f: &MultiFlag) -> Option<Change> {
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
        // Several bits can be half on.
        let bits = |s: &Save| f.bits.iter().filter(|b| b.is_on(s) == Ok(true)).count();
        changed.then(|| Change::has(tr(f.label), bits(self.after) >= bits(self.before)))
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
    fields(&mut d, synced, &mut out)?;
    let unmapped = unmapped_values(&mut d);
    out.add(About::Unmapped, unmapped);
    if d.rest() {
        let line = Line::new(Sign::Other, tr("Values the editor has no name for"));
        out.add(About::Other, vec![Change::new("", line)]);
    }
    Ok(out)
}

/// A difference in bytes the editor has no field for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawChange {
    pub offset: usize,
    /// In bytes.
    pub size: usize,
    pub old: u32,
    pub new: u32,
    /// The bits that differ, apart from those a field of the editor covers.
    pub bits: u32,
    /// What is known about the value. `None` for a byte the editor or the game keeps in step with something else.
    pub value: Option<&'static Value>,
}

impl RawChange {
    /// What it seems to be. Empty if nobody knows.
    pub fn name(&self) -> &'static str {
        self.value.map_or(tr("Kept in step by the game or the editor"), |v| v.name.as_str())
    }

    /// "697 (0x02B9)", as `Value::address` writes it.
    pub fn address(&self) -> String {
        format!("{} (0x{:04X})", self.offset, self.offset)
    }

    /// "bit 3 on, bit 5 off"
    pub fn switches(&self) -> String {
        let bits = (0..8 * self.size).filter(|b| self.bits >> b & 1 == 1);
        let text = |bit: usize| if self.new >> bit & 1 == 1 { tr!("bit {bit} on", bit) } else { tr!("bit {bit} off", bit) };
        translate::list(&bits.map(text).collect::<Vec<_>>())
    }

    /// A number as this value shows it: "8 (0x08)"
    pub fn text(&self, v: u32) -> String {
        self.value.map_or_else(|| format!("{v} (0x{v:02X})"), |known| known.text(v))
    }
}

/// Everything that differs between two files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// What the editor has a field for.
    pub changes: Changes,
    /// All the rest, in order of address.
    pub unmapped: Vec<RawChange>,
}

impl Comparison {
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty() && self.unmapped.is_empty()
    }

    /// The whole list as plain text, to keep or pass on.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for (title, lines) in self.changes.groups() {
            out.push_str(&format!("{title}:\n"));
            for l in lines {
                out.push_str(&format!("{} {}\n", l.sign.mark(), l.text));
            }
        }
        if !self.unmapped.is_empty() {
            out.push_str(&format!("{}:\n", About::Unmapped.title()));
        }
        for r in &self.unmapped {
            let name = if r.name().is_empty() { tr("Unknown") } else { r.name() };
            out.push_str(&format!("{}: {} → {}, {}; {name}\n", r.address(), r.text(r.old), r.text(r.new), r.switches()));
        }
        out
    }
}

/// Everything that differs between two files, however much it is. Unlike `between`, it goes through the unmapped
/// values one by one even when there are many. The checksum, the editor stamp and values that only follow from
/// another one are left out.
pub fn compare(before: &Save, after: &Save) -> Result<Comparison, String> {
    let mut d = Diff { before, after, seen: vec![0; before.buf.len()] };
    let mut changes = Changes::default();
    fields(&mut d, &[], &mut changes)?;
    if d.bytes(language::LANGUAGE_OFFSET, 1) {
        let line = Change::other(tr("Text language"), &language::stored_name(before), &language::stored_name(after));
        changes.add(About::Language, vec![line]);
    }
    let mut unmapped: Vec<RawChange> = vec![];
    for i in 0..before.buf.len() {
        let bits = (before.buf[i] ^ after.buf[i]) & !d.seen[i];
        if bits == 0 {
            continue;
        }
        let value = unmapped::at(i);
        let (offset, size) = value.map_or((i, 1), |v| (v.offset, v.size));
        let bits = u32::from(bits) << (8 * (i - offset));
        match unmapped.last_mut() {
            Some(last) if last.offset == offset => last.bits |= bits,
            _ => unmapped.push(RawChange { offset, size, old: before.uint(offset, size)?, new: after.uint(offset, size)?, bits, value }),
        }
    }
    Ok(Comparison { changes, unmapped })
}

/// The bits of a save that a field in the editor covers, one mask for each byte. `unmapped` lists the others.
pub(crate) fn mapped_bits() -> Vec<u8> {
    let blank = Save { buf: vec![0; SAVE_LEN] };
    let mut d = Diff { before: &blank, after: &blank, seen: vec![0; SAVE_LEN] };
    fields(&mut d, &[], &mut Changes::default()).expect("a blank save has every field");
    d.seen
}

/// The changes to everything the editor has a field for.
fn fields(d: &mut Diff, synced: &[(usize, &'static str)], out: &mut Changes) -> Result<(), String> {
    let (before, after) = (d.before, d.after);
    ignore_derived(d);
    let on_grid = grid_abilities(before, after)?;
    for ch in 0..CHARACTER_COUNT {
        let areas = character(d, ch, &on_grid);
        if !areas.is_empty() {
            out.characters.push(Character { ch, areas });
        }
    }
    let (furies, matched): (Vec<_>, Vec<_>) = synced.iter().partition(|(_, name)| OVERDRIVES.iter().any(|f| f.label == *name));
    let mut grid: Vec<Change> = matched.iter().map(|&(ch, name)| on_node(ch, tr(name), true)).collect();
    grid.extend(sphere_grid(d)?);
    out.add(About::SphereGrid, grid);
    out.add(About::Items, items(d)?);
    out.add(About::KeyItems, KEY_ITEMS.iter().filter_map(|f| Some(d.multi(f)?.from(Source::KeyItem(f)))).collect());
    out.add(About::Blitzball, blitzball(d));
    out.add(About::Equipment, equipment(d)?);
    out.add(About::Party, party(d));
    out.add(About::Misc, furies.iter().map(|(_, name)| Change::has(tr(name), true)).chain(misc_values(d)).collect());
    Ok(())
}

/// Bytes that are written along with something else.
fn ignore_derived(d: &mut Diff) {
    let stamp = [(CRC_FIELD_A, 2), (CRC_FIELD_B, 2), (MARKER_OFFSET, 1), (KEY_OFFSET, KEY.len())];
    // `actions::sync_party_header`, `sync_wetsuit` and `sync_copies`.
    let headers = [(HEADER_PARTY.start, HEADER_PARTY.len()), (HEADER_TIME, 4), (HEADER_GIL, 4), (PRIMER_COUNT, 1)];
    let blitzball = [(blitz::SLOTS, blitz::PLAYERS), (blitz::RANK, 1), (blitz::TEAM_SIZE, blitz::TEAMS.len()), (blitz::MARKERS, blitz::MARKERS_LEN)];
    // `Field::write` keeps the second copy the same.
    let copies = misc::THEATER_SPHERES.map(|(_, copy)| (copy, 1));
    // `sphere_grid` counts the new ones for each character.
    let grid = [(sphere::LINKS, sphere::LINK_COUNT)];
    for (off, len) in stamp.into_iter().chain(headers).chain(blitzball).chain(copies).chain(grid) {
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
    let mut stats = vec![];
    for s in CHARACTER_STATS.iter().chain([&edit::OVERDRIVE_GAUGE_MAX]) {
        let change = d.number_change(|| tr(s.label).into(), edit::char_offset(s.offset, ch), s.size);
        // These depend on the character's maximum, which another save may not have.
        let derived = [edit::OVERDRIVE_GAUGE_MAX.offset, edit::CURRENT_HP.offset, edit::CURRENT_MP.offset].contains(&s.offset);
        stats.extend(change.map(|c| if derived { c } else { c.from(Source::Stat(ch, s)) }));
    }
    if ch < edit::AFFECTION_CHARACTERS {
        stats.extend(d.number_change(|| tr("Affection").into(), edit::AFFECTION_OFFSET + 4 * ch, 4).map(|c| c.from(Source::Affection(ch))));
    }

    // Sandy and Mindy show Cindy's.
    if let Some((offset, bit)) = aeon::summoned_flag(ch).filter(|_| ch <= edit::CINDY) {
        if d.bit(offset, bit) {
            stats.push(Change::has(tr("Summoned before"), d.after.bit(offset, bit) == Ok(true)).from(Source::SummonedBefore(ch)));
        }
    }

    let has = |s: &Save, f: &Flag| edit::character_flag(s, f, ch) == Ok(true);
    let mut known = vec![];
    for f in CHARACTER_ABILITIES {
        let linked = ch < PARTY && on_grid.contains(&f);
        if d.flag(f, ch) && !linked {
            known.push(Change::has(tr(f.label), has(d.after, f)).from(Source::Ability(ch, f)));
        }
    }

    let mut modes = vec![];
    for (i, f) in OVERDRIVE_MODE_FLAGS.iter().enumerate() {
        let left = OVERDRIVE_MODE_COUNTERS.get(i).and_then(|c| d.number(edit::char_offset(c.offset, ch), c.size));
        if d.flag(f, ch) {
            modes.push(Change::has(tr(f.label), has(d.after, f)).from(Source::LearnedMode(ch, i)));
        } else if let Some((old, new)) = left {
            // Fewer times left is neither a gain nor a loss.
            modes.push(Change::other(tr!("{mode} times left", mode = tr(f.label)), &thousands(old), &thousands(new)).from(Source::LearnedMode(ch, i)));
        }
    }
    let mode = d.code_change(|| tr("Overdrive mode").into(), tables::OVERDRIVE_MODES, edit::char_offset(edit::OVERDRIVE_MODE_OFFSET, ch), 1);
    modes.extend(mode.map(|c| c.from(Source::OverdriveMode(ch))));

    d.bytes(misc::name_offset(ch), misc::NAME_SLOT);
    let name = |s: &Save| misc::character_name(s, ch).unwrap_or_default();
    let (old, new) = (name(d.before), name(d.after));
    let names = if old == new { vec![] } else { vec![Change::other(tr("Name"), &old, &new).from(Source::Name(ch))] };

    let areas = CHARACTER_AREAS.into_iter().zip([stats, known, modes, names]);
    areas.filter(|(_, changes)| !changes.is_empty()).map(|(about, changes)| Area { about, changes }).collect()
}

/// A node a character gains or loses. In the list it is under their name.
fn on_node(ch: usize, node: &str, on: bool) -> Change {
    Change::new(tr!("{who} {node}", who = tr(CHARACTERS[ch]), node), Line::has(node, on)).of(ch)
}

/// Node types, activations for each character, and where they stand: the same things the grid window counts. Also how
/// far they walked, because the game draws their trail.
fn sphere_grid(d: &mut Diff) -> Result<Vec<Change>, String> {
    let mut changes = vec![];
    for i in 0..sphere::NODE_SLOTS {
        changes.extend(d.code_change(|| tr!("Node {n}", n = i), tables::SPHERE_GRID_NODES, sphere::node_offset(i), 1));
        for ch in 0..PARTY {
            if d.bit(sphere::node_offset(i) + 1, ch) {
                let on = sphere::activated(d.after, i, ch)?;
                let t = sphere::node_type(if on { d.after } else { d.before }, i)?;
                let mut node = label(tables::SPHERE_GRID_NODES, &[t]);
                if !sphere::is_ability(t) {
                    node = tr!("{node} node", node);
                }
                let change = on_node(ch, &node, on);
                // Several nodes can teach the same ability, so both may know it all the same.
                let differs = |a: &&abilities::GridAbility| edit::character_flag(d.before, a.flag, ch) != edit::character_flag(d.after, a.flag, ch);
                let ability = abilities::all().iter().find(|a| a.node == t).filter(differs);
                changes.push(if let Some(a) = ability { change.from(Source::Ability(ch, a.flag)) } else { change });
            }
        }
    }
    for (ch, who) in CHARACTERS.iter().enumerate().take(PARTY) {
        if let Some((old, new)) = d.number(sphere::POSITIONS + 2 * ch, 2) {
            let line = Line::other(tr("Grid position"), &tr!("node {n}", n = old), &tr!("node {n}", n = new));
            changes.push(Change::new(tr!("{who} position", who = tr(who)), line).of(ch));
        }
        let walked = (0..sphere::LINK_COUNT).filter(|&l| sphere::travelled(d.before, l, ch) == Ok(false) && sphere::travelled(d.after, l, ch) == Ok(true)).count();
        if walked > 0 {
            let line = Line::new(Sign::Up, trn!(walked, "Walked {n} node", "Walked {n} nodes", n = walked));
            changes.push(Change::new(tr!("{who} trail", who = tr(who)), line).of(ch));
        }
    }
    Ok(changes)
}

fn items(d: &mut Diff) -> Result<Vec<Change>, String> {
    let mut changes = vec![];
    for i in 0..edit::INVENTORY_SLOTS {
        let changed = d.bytes(edit::ITEM_CODES_OFFSET + 2 * i, 2) | d.bytes(edit::ITEM_QUANTITIES_OFFSET + i, 1);
        if !changed {
            continue;
        }
        let (old, new) = (edit::inventory_slot(d.before, i)?, edit::inventory_slot(d.after, i)?);
        let text = |s: &edit::InventorySlot| tr!("{item} ×{quantity}", item = s.name(), quantity = s.quantity);
        let line = match (old.is_empty(), new.is_empty()) {
            // A quantity without an item means nothing.
            (true, true) => continue,
            (true, false) => Line::has(text(&new), true),
            (false, true) => Line::has(text(&old), false),
            _ if (old.index, old.kind) == (new.index, new.kind) => Line::number(&new.name(), old.quantity.into(), new.quantity.into()),
            _ => Line::other(&tr!("Slot {slot}", slot = i + 1), &text(&old), &text(&new)),
        };
        let source = Source::Items { slot: i, held: [&old, &new].map(|s| s.entry().filter(|_| !s.is_empty())) };
        changes.push(Change::new(if new.is_empty() { old.name() } else { new.name() }, line).from(source));
    }
    Ok(changes)
}

fn equipment(d: &mut Diff) -> Result<Vec<Change>, String> {
    let mut changes = vec![];
    // Seymour's and the aeons' weapons and armor always stay in their own slots.
    let fixed: Vec<usize> = equipment::list().iter().filter(|e| e.fixed).map(|e| e.record).collect();
    for i in 0..equipment::RECORDS {
        if !d.bytes(equipment::record_offset(i), equipment::RECORD_LEN) {
            continue;
        }
        let (old, new) = (Record::read(d.before, i)?, Record::read(d.after, i)?);
        let name = if new.occupied() { new.name() } else { old.name() };
        let whose = |r: &Record| tr!("{item} ({who})", item = name, who = owner(r));
        let lines = match (old.occupied(), new.occupied()) {
            (true, false) => vec![Line::has(whose(&old), false)],
            (false, true) => vec![Line::has(whose(&new), true)],
            _ => equipment_lines(&name, &old, &new),
        };
        let change = Change { name, lines, ch: None };
        let whole = !fixed.contains(&i) && !copying::same_piece(&old, &new);
        changes.push(if whole { change.from(Source::Equipment(i)) } else { change });
    }
    Ok(changes)
}

fn owner(r: &Record) -> String {
    label(tables::PARTY_MEMBERS, &[r.owner()])
}

fn equipment_lines(item: &str, old: &Record, new: &Record) -> Vec<Line> {
    let mut lines = vec![];
    let numbers = [
        (tr!("{item} attack power", item), equipment::ATTACK_POWER),
        (tr!("{item} critical", item), equipment::CRITICAL),
        (tr!("{item} ability slots", item), equipment::CAPACITY),
    ];
    for (what, at) in numbers {
        if old.raw[at] != new.raw[at] {
            lines.push(Line::number(&what, old.raw[at].into(), new.raw[at].into()));
        }
    }
    let kind = |r: &Record| if r.is_armor() { tr("armor") } else { tr("weapon") }.to_string();
    type Text = fn(&Record) -> String;
    let others: [(String, Text); 6] = [
        (tr!("{item} name", item), Record::name),
        (tr!("{item} type", item), kind),
        (tr!("{item} character", item), owner),
        (tr!("{item} equipped on", item), |r| label(tables::PARTY_MEMBERS, &[r.equipped_on()])),
        (tr!("{item} damage", item), |r| label(tables::DAMAGE_FORMULAS, &[r.raw[equipment::DAMAGE_FORMULA]])),
        (tr!("{item} look", item), |r| label(tables::EQUIPMENT_APPEARANCE, &r.appearance_code())),
    ];
    for (what, text) in others {
        let (a, b) = (text(old), text(new));
        if a != b {
            lines.push(Line::other(&what, &a, &b));
        }
    }
    let held = |r: &Record| r.held_abilities().map(|code| label(tables::AUTO_ABILITIES, &code)).collect::<Vec<_>>();
    lines.extend(gained_and_lost(&held(old), &held(new), |ability| tr!("{item}: {ability}", item, ability)));
    if lines.is_empty() {
        lines.push(Line::new(Sign::Other, tr!("{item}: order of abilities, or a value the editor has no name for", item)));
    }
    lines
}

/// A line for everything only in `new`, then for everything only in `old`.
fn gained_and_lost<T: PartialEq>(old: &[T], new: &[T], text: impl Fn(&T) -> String) -> Vec<Line> {
    let only = |a: &[T], b: &[T], on| a.iter().filter(|x| !b.contains(x)).map(|x| Line::has(text(x), on)).collect::<Vec<_>>();
    [only(new, old, true), only(old, new, false)].concat()
}

fn blitzball(d: &mut Diff) -> Vec<Change> {
    let mut changes = vec![];
    for p in 0..blitz::PLAYERS {
        let who = blitz::player_name(p);
        for s in [blitz::LEVEL, blitz::EXPERIENCE, blitz::CONTRACT, blitz::SALARY, blitz::LEAGUE_GOALS, blitz::TOURNAMENT_GOALS] {
            changes.extend(d.number_change(|| tr!("{who} {stat}", who, stat = tr(s.label)), s.offset(p), s.size));
        }
        for (t, found) in (1..=blitz::TECHS).flat_map(|t| [(t, false), (t, true)]) {
            let (off, bit) = blitz::tech_flag(p, t, found);
            if d.bit(off, bit) {
                let on = d.after.bit(off, bit) == Ok(true);
                let technique = blitz::tech_name(t);
                let name = if found { tr!("{who} {technique} (Tech Find)", who, technique) } else { tr!("{who} {technique}", who, technique) };
                changes.push(Change::has(name, on));
            }
        }
        for slot in 0..blitz::TECH_SLOTS {
            if let Some((old, new)) = d.number(blitz::equipped_offset(p, slot), 1) {
                let tech = |t: u32| if t == 0 { tr("none") } else { blitz::tech_name(t as usize) };
                changes.push(Change::other(tr!("{who} technique slot {slot}", who, slot = slot + 1), tech(old), tech(new)));
            }
        }
    }
    for (t, team) in blitz::TEAMS.iter().enumerate() {
        let team = tr(team);
        if d.bytes(blitz::member_offset(t, 0), blitz::ROSTER) {
            changes.push(roster(d, t, team));
        }
        for s in [blitz::WINS, blitz::LOSSES] {
            changes.extend(d.number_change(|| tr!("{team} {stat}", team, stat = tr(s.label)), s.offset(t), s.size));
        }
    }
    let bracket = blitz::bracket_offset(0);
    if d.bytes(bracket, blitz::BRACKET_LEN) {
        let line = Line::new(Sign::Other, tr("Tournament teams or winners"));
        changes.push(Change::new(tr("Tournament bracket"), line));
    }
    let codes = [(msg!("League round"), tables::BLITZ_LEAGUE_STATUS, blitz::LEAGUE_ROUND, 1), (msg!("Tournament status"), tables::BLITZ_TOURNAMENT_STATUS, blitz::TOURNAMENT_STATUS, 1)];
    for (what, table, off, size) in codes.into_iter().chain(blitz::PRIZES.map(|(what, off)| (what, tables::BLITZ_PRIZES, off, 2))) {
        changes.extend(d.code_change(|| tr(what).into(), table, off, size));
    }
    changes.extend(group(d, &misc::BLITZBALL));
    changes
}

/// Who joined and left a team.
fn roster(d: &Diff, t: usize, team: &str) -> Change {
    let players = |s: &Save| (0..blitz::ROSTER).map(|i| blitz::member(s, t, i)).filter(|&p| p != blitz::EMPTY).collect::<Vec<_>>();
    let (old, new) = (players(d.before), players(d.after));
    let mut lines = gained_and_lost(&old, &new, |&p| tr!("{team}: {who}", team, who = blitz::player_name(p as usize)));
    if lines.is_empty() {
        lines.push(Line::new(Sign::Other, tr!("{team}: positions", team)));
    }
    Change { name: tr!("{team} players", team), lines, ch: None }
}

/// Groups with plain totals, such as gil.
const TOTALS: [&str; 3] = [misc::GENERAL.title, misc::RECORDS.title, misc::YOJIMBO.title];

fn group(d: &mut Diff, g: &misc::Group) -> Vec<Change> {
    let mut changes = vec![];
    for f in g.fields {
        if !d.bytes(f.offset, f.size()) {
            continue;
        }
        let (old, new) = (f.read(d.before).unwrap_or(0), f.read(d.after).unwrap_or(0));
        changes.push(match f.kind {
            Kind::Choice(table) => Change::other(tr(f.label), &label(table, &[old as u8]), &label(table, &[new as u8])),
            // Numbers of something, not amounts.
            _ if g.title == misc::LOCATION.title => Change::other(tr(f.label), &old.to_string(), &new.to_string()),
            _ if TOTALS.contains(&g.title) => Change::number(tr(f.label), old, new).from(Source::Field(f)),
            _ => Change::number(tr(f.label), old, new),
        });
    }
    changes.extend(g.flags.iter().filter_map(|f| d.multi(f)));
    changes
}

fn party(d: &mut Diff) -> Vec<Change> {
    let mut changes = vec![];
    for slot in 0..CHARACTER_COUNT {
        changes.extend(d.code_change(|| tr!("Place {n}", n = slot + 1), tables::PARTY_MEMBERS, edit::PARTY_ORDER_OFFSET + slot, 1));
    }
    for (ch, who) in CHARACTERS.iter().enumerate() {
        changes.extend(d.code_change(|| tr!("{who} activation", who = tr(who)), tables::ACTIVATION, edit::char_offset(edit::ACTIVATION_OFFSET, ch), 1));
    }
    changes
}

/// The rest of the Misc / Flags tab. A Fury that changed along with its spell isn't listed.
fn misc_values(d: &mut Diff) -> Vec<Change> {
    let mut changes: Vec<Change> = misc::GROUPS.iter().filter(|g| g.title != misc::BLITZBALL.title).chain(monsters::ARENA).flat_map(|g| group(d, g)).collect();
    for (i, f) in OVERDRIVES.iter().chain(SPECIAL_ABILITIES).enumerate() {
        if d.bit(f.offset, f.bit) && !overdrives::changed_with_spell(d.before, d.after, i) {
            changes.push(Change::has(tr(f.label), d.after.bit(f.offset, f.bit) == Ok(true)));
        }
    }
    changes
}

/// More unmapped values than this at once come from a chapter skip or a bulk action, not from someone who typed them.
/// A list of them all would say nothing, so they are "other changes".
const MOST_UNMAPPED: usize = 50;

/// The values under Misc / Flags › Advanced.
fn unmapped_values(d: &mut Diff) -> Vec<Change> {
    let differs = |i: usize| (d.before.buf[i] ^ d.after.buf[i]) & !d.seen[i] != 0;
    let changed: Vec<&Value> = unmapped::values().iter().filter(|v| (v.offset..v.offset + v.size).any(differs)).collect();
    if changed.len() > MOST_UNMAPPED {
        return vec![];
    }
    let change = |v: &&Value| {
        d.bytes(v.offset, v.size);
        let (old, new) = (v.read(d.before), v.read(d.after));
        Change::other(v.title(), &v.text(old), &v.text(new))
    };
    changed.iter().map(change).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{early, later, stat};
    use crate::{actions, chapter};

    fn text(change: impl FnOnce(&mut Save) -> Result<(), String>) -> String {
        let before = later();
        let mut after = before.clone();
        change(&mut after).unwrap();
        between(&before, &after, &[]).unwrap().text()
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
            misc::GIL_FIELD.write(s, 123)?;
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
    fn each_character_is_named() {
        let before = later();
        let mut after = before.clone();
        for ch in 0..3 {
            edit::write_stat(&mut after, stat("Luck"), ch, 200).unwrap();
        }
        misc::set_character_name(&mut after, 0, "Ace").unwrap();
        let c = between(&before, &after, &[]).unwrap();
        assert_eq!(c.text(), "Tidus: 1 stat, name · Yuna: 1 stat · Auron: 1 stat");
        assert_eq!(c.names(12)[0], ("Tidus: 1 stat".into(), "Luck".into()));
    }

    /// The list for the Details window: "+" for up or gained, "−" for down or lost, "~" for neither.
    fn list(before: &Save, after: &Save) -> String {
        let group = |(title, lines): (String, Vec<&Line>)| format!("{title}:\n") + &lines.iter().map(|l| format!("{} {}\n", l.sign.mark(), l.text)).collect::<String>();
        between(before, after, &[]).unwrap().groups().into_iter().map(group).collect()
    }

    #[test]
    fn the_list_says_which_way_each_change_goes() {
        let before = later();
        let mut s = before.clone();
        let grid = |name: &str| abilities::all().iter().find(|a| a.flag.label == name).unwrap();
        edit::write_stat(&mut s, stat("Strength"), 0, 83).unwrap();
        edit::write_stat(&mut s, stat("Luck"), 0, 1).unwrap();
        misc::set_character_name(&mut s, 0, "Ace").unwrap();
        abilities::set(&mut s, 0, grid("Ultima"), true).unwrap();
        abilities::set(&mut s, 0, grid("Cheer"), false).unwrap();
        edit::set_slot_quantity(&mut s, 0, 99).unwrap();
        equipment::set_capacity(&mut s, 0, 4).unwrap();
        let quantity = edit::inventory_slot(&before, 0).unwrap();
        let gear = Record::read(&before, 0).unwrap();
        let want = format!(
            "Tidus:\n+ Strength 15 → 83\n− Luck 18 → 1\n~ Name: Tidus → Ace\n+ Ultima\n− Cheer\nItems:\n+ {} {} → 99\nEquipment:\n+ {} ability slots {} → 4\n",
            quantity.name(), quantity.quantity, gear.name(), gear.capacity()
        );
        let lines = |t: &str| {
            let mut v: Vec<String> = t.lines().map(String::from).collect();
            v.sort();
            v
        };
        assert_eq!(lines(&list(&before, &s)), lines(&want));
        assert!(list(&s, &before).contains("− Strength 83 → 15") && list(&s, &before).contains("+ Cheer"));
    }

    #[test]
    fn what_was_matched_on_opening_counts_as_sphere_grid() {
        let c = between(&later(), &later(), &[(0, "Cheer"), (5, "Focus")]).unwrap();
        assert_eq!(c.text(), "2 sphere grid");
        assert_eq!(c.names(1), [("2 sphere grid".into(), "Tidus Cheer and 1 more".into())]);
    }

    #[test]
    fn a_change_without_an_area_is_not_left_out() {
        assert_eq!(text(actions::capture_all_monsters), "102 misc, 2 unmapped values");
        assert!(text(|s| { chapter::all()[3].apply(s); Ok(()) }).ends_with("other changes"));
    }

    #[test]
    fn unmapped_values_are_listed_one_by_one() {
        let before = later();
        let mut s = before.clone();
        s.set(697, &[before.buf[697] ^ 1]).unwrap();
        s.set(3300, &[before.buf[3300] ^ 0x10]).unwrap();
        // The Ultima Weapon's bit shares its byte with the Omega Ruins, which stay as they are.
        s.set_bit(1022, 1, !before.bit(1022, 1).unwrap()).unwrap();
        let c = between(&before, &s, &[]).unwrap();
        assert_eq!(c.text(), "1 misc, 2 unmapped values");
        assert_eq!(c.names(9)[1].1, "Calm Lands quests at 697 (0x02B9), Unknown value at 3300 (0x0CE4)");
        let lines = list(&before, &s);
        assert!(lines.contains("Unmapped values:\n~ Calm Lands quests at 697 (0x02B9): "), "{lines}");
    }

    #[test]
    fn a_comparison_accounts_for_every_byte() {
        let before = later();
        let mut after = before.clone();
        edit::write_stat(&mut after, stat("Strength"), 0, 83).unwrap();
        after.set(697, &[before.buf[697] ^ 0b1000]).unwrap();
        // Two bytes of one value make one line.
        after.set(5196, &[before.buf[5196] ^ 1, before.buf[5197] ^ 1]).unwrap();
        // The Ultima Weapon's bit has a checkbox, bit 3 doesn't.
        after.set(1022, &[before.buf[1022] ^ 0b1010]).unwrap();
        after.set(language::LANGUAGE_OFFSET, &[3]).unwrap();
        // A copy of the option that goes with the language.
        after.set(language::ENGLISH_OPTION_BYTE, &[before.buf[language::ENGLISH_OPTION_BYTE] ^ 1]).unwrap();
        after.finalize(true);
        let c = compare(&before, &after).unwrap();
        assert_eq!(c.changes.text(), "Tidus: 1 stat · 1 misc, language");
        let raw: Vec<_> = c.unmapped.iter().map(|r| (r.offset, r.size, r.bits)).collect();
        assert_eq!(raw, [(language::ENGLISH_OPTION_BYTE, 1, 1), (697, 1, 0b1000), (1022, 1, 0b1000), (5196, 4, 0x101)]);
        assert!(c.unmapped[0].value.is_none());
        assert!(c.text().starts_with("Tidus:\n+ Strength 15 → 83\n"), "{}", c.text());
        assert!(c.text().contains("697 (0x02B9): ") && c.text().contains("; Calm Lands quests\n"));
        assert!(compare(&after, &after).unwrap().is_empty());
    }

    /// Two saves from far apart in the game differ in more than `MOST_UNMAPPED` values. All of them are listed.
    #[test]
    fn a_comparison_has_no_limit() {
        let (a, b) = (early(), later());
        let c = compare(&a, &b).unwrap();
        assert!(c.unmapped.len() > MOST_UNMAPPED);
        let back = compare(&b, &a).unwrap();
        let offsets = |c: &Comparison| c.unmapped.iter().map(|r| r.offset).collect::<Vec<_>>();
        assert_eq!(offsets(&c), offsets(&back));
        assert!(c.unmapped.iter().zip(&back.unmapped).all(|(x, y)| (x.old, x.new, x.bits) == (y.new, y.old, y.bits)));
    }

    /// A walk is one line for its whole trail. A teleport or cleared trails add none.
    #[test]
    fn a_walk_is_one_line() {
        let before = later();
        let lines = |after: &Save| between(&before, after, &[]).unwrap().groups().into_iter().flat_map(|g| g.1).map(|l| l.text.clone()).collect::<Vec<_>>();
        let from = sphere::position(&before, 0).unwrap() as usize;
        let way = |to| crate::trails::way(&before, 0, from, to).filter(|w| w.locks.is_empty() && w.links.len() > 1);
        let (to, steps) = (0..sphere::NODE_SLOTS).find_map(|to| Some((to, way(to)?.links.len()))).unwrap();
        let mut after = before.clone();
        sphere::set_position(&mut after, 0, to as u32).unwrap();
        let teleport = lines(&after);
        assert_eq!(teleport.len(), 1);
        crate::trails::walk(&mut after, 0, from, to).unwrap();
        assert_eq!(lines(&after), [teleport[0].clone(), format!("Walked {steps} nodes")]);
        let mut after = before.clone();
        sphere::set_all_links(&mut after, None, false).unwrap();
        assert!(lines(&after).is_empty());
    }

    /// The same save before and after one Key Sphere was used in the game.
    #[test]
    fn one_step_in_the_game_is_a_short_list() {
        let save = |b: &[u8]| Save::from_bytes(&b[..SAVE_LEN]).unwrap();
        let c = compare(&save(crate::fixtures::KEYSPHERE_BEFORE), &save(crate::fixtures::KEYSPHERE_AFTER)).unwrap();
        assert!(!c.changes.is_empty() && c.unmapped.len() < 20, "{}", c.text());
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
