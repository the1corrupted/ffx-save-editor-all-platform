//! New saves: one at the first point of Chapter Skip, for "Generate me a save", and a New Game+ from another save.
//!
//! Nothing in the first kind is read from a save. Chapter Skip supplies the story, and this file what each character, the
//! inventory, the equipment and the sphere grid start the game with. docs/DEVELOPMENT.md says where the values
//! come from. What a player would have done by then, such as battles, starts at 0.

use crate::abilities;
use crate::actions::{sync_copies, sync_wetsuit};
use crate::aeon::{self, OwnStats};
use crate::chapter;
use crate::edit::{self, char_offset, ABILITIES_LEN, ABILITIES_OFFSET, BASE_HP, BASE_MP, BASE_STATS, CHARACTERS, CHARACTER_COUNT, FIRST_AEON, NOBODY, SEYMOUR};
use crate::equipment as eq;
use crate::flags::{Flag, OVERDRIVE_MODE_COUNTERS, OVERDRIVE_MODE_FLAGS};
use crate::format::Format;
use crate::language::{Language, LANGUAGE_OFFSET};
use crate::misc::{self, name_offset, NAME_IS_DEFAULT, NAME_LANGUAGE};
use crate::overdrive_modes;
use crate::save::{Save, SAVE_LEN};
use crate::session::{slot_name, Session, LAST_SLOT};
use crate::sphere::{self, Grid};
use crate::stat_caps;
use crate::tables;
use crate::translate::tr;
use std::io::Write;
use std::path::{Path, PathBuf};

/// The grids the HD Remaster offers.
pub const GRIDS: [Grid; 2] = [Grid::Standard, Grid::Expert];

const GIL: u32 = 300;
const ITEMS: [(&str, u8); 2] = [("Potion", 11), ("Phoenix Down", 3)];

struct Start {
    /// Strength to Accuracy. An aeon's come from Yuna's.
    stats: [u8; 8],
    /// AP and sphere levels someone has behind them when they join.
    ap: u32,
    levels: u8,
    /// Commands and abilities, one bit each.
    known: [u8; ABILITIES_LEN],
    /// Effects of what they wear.
    effects: [u8; 6],
    /// An unknown number from the game's own character data.
    unknown: u16,
}

/// One of the stats from Strength to Accuracy as the character starts the game with it. `None` for other stats.
pub fn start_stat(ch: usize, stat: &edit::Stat) -> Option<u32> {
    BASE_STATS[2..].contains(stat).then(|| START[ch].stats[stat.offset - edit::STRENGTH.offset].into())
}

static START: [Start; CHARACTER_COUNT] = [
    // Tidus
    Start { stats: [15, 10, 5, 5, 10, 18, 10, 10], ap: 0, levels: 0, known: [0x3b, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], effects: [0, 0, 0, 0, 0, 0], unknown: 39 },
    // Yuna
    Start { stats: [5, 5, 20, 20, 10, 17, 30, 3], ap: 16, levels: 2, known: [0x3b, 0, 0, 0, 0, 0x08, 0x08, 0, 0, 0, 0, 0], effects: [0, 0, 0, 0, 0, 0], unknown: 35 },
    // Auron
    Start { stats: [20, 15, 5, 5, 5, 17, 5, 3], ap: 570, levels: 12, known: [0x3b, 0, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0], effects: [0, 0x20, 0, 0, 0, 0], unknown: 43 },
    // Kimahri
    Start { stats: [16, 15, 17, 5, 6, 18, 5, 5], ap: 130, levels: 6, known: [0x3b, 0, 0, 0, 0x01, 0, 0, 0, 0, 0, 0, 0], effects: [0x01, 0x20, 0, 0, 0, 0], unknown: 55 },
    // Wakka
    Start { stats: [14, 10, 10, 5, 7, 19, 5, 25], ap: 16, levels: 2, known: [0x3b, 0x04, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], effects: [0, 0, 0, 0, 0, 0], unknown: 46 },
    // Lulu
    Start { stats: [5, 8, 20, 30, 5, 17, 40, 3], ap: 16, levels: 2, known: [0x3b, 0, 0, 0, 0, 0, 0, 0, 0x1e, 0, 0, 0], effects: [0, 0, 0, 0, 0, 0], unknown: 29 },
    // Rikku
    Start { stats: [10, 8, 10, 8, 16, 18, 5, 5], ap: 5000, levels: 25, known: [0x3b, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0, 0, 0], effects: [0, 0, 0, 0, 0, 0], unknown: 43 },
    // Seymour
    Start { stats: [20, 25, 35, 100, 20, 18, 10, 10], ap: 8000, levels: 0, known: [0x0b, 0, 0, 0, 0, 0x98, 0x07, 0, 0xfe, 0x01, 0, 0], effects: [0x01, 0x20, 0, 0, 0, 0], unknown: 65 },
    // Valefor
    Start { stats: [0, 0, 0, 0, 0, 0, 0, 0], ap: 0, levels: 0, known: [0, 0, 0, 0, 0, 0, 0, 0, 0x1e, 0, 0x70, 0], effects: [0x01, 0, 0, 0x06, 0, 0], unknown: 57 },
    // Ifrit
    Start { stats: [0, 0, 0, 0, 0, 0, 0, 0], ap: 0, levels: 0, known: [0, 0, 0, 0, 0, 0xc0, 0, 0, 0x04, 0, 0x70, 0], effects: [0x01, 0x20, 0, 0x06, 0, 0], unknown: 34 },
    // Ixion
    Start { stats: [0, 0, 0, 0, 0, 0, 0, 0], ap: 0, levels: 0, known: [0, 0, 0, 0, 0, 0, 0x03, 0, 0x88, 0, 0x70, 0], effects: [0x01, 0x20, 0, 0x06, 0, 0], unknown: 36 },
    // Shiva
    Start { stats: [0, 0, 0, 0, 0, 0, 0, 0], ap: 0, levels: 0, known: [0, 0, 0, 0, 0, 0xc0, 0, 0, 0x42, 0, 0x70, 0], effects: [0x01, 0x20, 0, 0x06, 0, 0], unknown: 43 },
    // Bahamut
    Start { stats: [0, 0, 0, 0, 0, 0, 0, 0], ap: 0, levels: 0, known: [0, 0, 0, 0, 0, 0, 0, 0, 0xfe, 0x1f, 0x70, 0], effects: [0x01, 0x20, 0, 0x0e, 0, 0], unknown: 64 },
    // Anima
    Start { stats: [0, 0, 0, 0, 0, 0, 0, 0], ap: 0, levels: 0, known: [0, 0x7f, 0, 0, 0, 0, 0, 0, 0xfe, 0xbf, 0x70, 0], effects: [0x01, 0x20, 0, 0x0e, 0, 0], unknown: 42 },
    // Yojimbo
    Start { stats: [0, 0, 0, 0, 0, 0, 0, 0], ap: 0, levels: 0, known: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xb0, 0], effects: [0x01, 0x20, 0, 0x06, 0, 0], unknown: 57 },
    // Cindy
    Start { stats: [0, 0, 0, 0, 0, 0, 0, 0], ap: 0, levels: 0, known: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x70, 0], effects: [0x01, 0x20, 0, 0x0e, 0, 0], unknown: 40 },
    // Sandy
    Start { stats: [0, 0, 0, 0, 0, 0, 0, 0], ap: 0, levels: 0, known: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x70, 0], effects: [0x01, 0x20, 0, 0x0e, 0, 0], unknown: 45 },
    // Mindy
    Start { stats: [0, 0, 0, 0, 0, 0, 0, 0], ap: 0, levels: 0, known: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x70, 0], effects: [0x01, 0x20, 0, 0x0e, 0, 0], unknown: 42 },
];

const WEAPON: bool = false;
const ARMOR: bool = true;

struct Gear {
    /// Index in its owner's list of names.
    name: u8,
    /// Byte 3 of the record. Bit 1 is set until the character has joined or, for the Brotherhood, handed it over.
    waiting: u8,
    owner: u8,
    armor: bool,
    capacity: u8,
    look: [u8; 2],
    abilities: &'static [u8],
}

const fn gear(name: u8, waiting: u8, owner: u8, armor: bool, capacity: u8, look: [u8; 2], abilities: &'static [u8]) -> Gear {
    Gear { name, waiting, owner, armor, capacity, look, abilities }
}

/// The first equipment records. Everything but the last one, the Brotherhood, is worn by its owner.
static GEAR: [Gear; 35] = [
    gear(0x46, 0, 0, WEAPON, 0, [0x02, 0x40], &[]),
    gear(0x9d, 0, 0, ARMOR, 1, [0x42, 0x40], &[]),
    gear(0x46, 2, 1, WEAPON, 1, [0x0b, 0x40], &[]),
    gear(0x9d, 2, 1, ARMOR, 1, [0x47, 0x40], &[]),
    gear(0x45, 2, 2, WEAPON, 1, [0x15, 0x40], &[0x0b]),
    gear(0x9d, 2, 2, ARMOR, 1, [0x4c, 0x40], &[]),
    gear(0x37, 2, 3, WEAPON, 2, [0x1f, 0x40], &[0x00, 0x0b]),
    gear(0x46, 2, 4, WEAPON, 1, [0x29, 0x40], &[]),
    gear(0x46, 2, 5, WEAPON, 1, [0x33, 0x40], &[]),
    gear(0x9d, 2, 5, ARMOR, 1, [0x5a, 0x40], &[]),
    gear(0x46, 2, 6, WEAPON, 1, [0x3d, 0x40], &[]),
    gear(0x9d, 2, 6, ARMOR, 1, [0x5f, 0x40], &[]),
    gear(0x00, 7, 8, WEAPON, 4, [0x00, 0x00], &[0x7b]),
    gear(0x00, 3, 8, ARMOR, 4, [0x00, 0x00], &[0x00, 0xff, 0x17, 0x18]),
    gear(0x00, 7, 9, WEAPON, 4, [0x00, 0x00], &[0x0b, 0x7b]),
    gear(0x00, 3, 9, ARMOR, 4, [0x00, 0x00], &[0x00, 0x21, 0x17, 0x18]),
    gear(0x00, 7, 10, WEAPON, 4, [0x00, 0x00], &[0x0b, 0x7b]),
    gear(0x00, 3, 10, ARMOR, 4, [0x00, 0x00], &[0x00, 0x29, 0x17, 0x18]),
    gear(0x00, 7, 11, WEAPON, 4, [0x00, 0x00], &[0x0b, 0x7b]),
    gear(0x00, 3, 11, ARMOR, 4, [0x00, 0x00], &[0x00, 0x25, 0x17, 0x18]),
    gear(0x00, 7, 12, WEAPON, 4, [0x00, 0x00], &[0x0b, 0x7b, 0x19]),
    gear(0x00, 3, 12, ARMOR, 4, [0x00, 0x00], &[0x00, 0x17, 0x18]),
    gear(0x00, 7, 13, WEAPON, 4, [0x00, 0x00], &[0x0b, 0x7b, 0x19]),
    gear(0x00, 3, 13, ARMOR, 4, [0x00, 0x00], &[0x00, 0x17, 0x18]),
    gear(0x00, 7, 14, WEAPON, 4, [0x17, 0x30], &[0x0b, 0x7b]),
    gear(0x00, 3, 14, ARMOR, 4, [0x00, 0x00], &[0x00, 0x17, 0x18]),
    gear(0x00, 7, 7, WEAPON, 4, [0x66, 0x40], &[0x0b]),
    gear(0x00, 3, 7, ARMOR, 4, [0x67, 0x40], &[0x00]),
    gear(0x00, 7, 15, WEAPON, 4, [0x00, 0x00], &[0x0b, 0x7b, 0x19]),
    gear(0x00, 3, 15, ARMOR, 4, [0x00, 0x00], &[0x00, 0x17, 0x18]),
    gear(0x00, 7, 16, WEAPON, 4, [0x00, 0x00], &[0x0b, 0x7b, 0x19]),
    gear(0x00, 3, 16, ARMOR, 4, [0x00, 0x00], &[0x00, 0x17, 0x18]),
    gear(0x00, 7, 17, WEAPON, 4, [0x00, 0x00], &[0x0b, 0x7b, 0x19]),
    gear(0x00, 3, 17, ARMOR, 4, [0x00, 0x00], &[0x00, 0x17, 0x18]),
    gear(0x01, 11, 0, WEAPON, 4, [0x01, 0x40], &[0x63]),
];
const BROTHERHOOD: usize = 34;

/// Settings and other values that are the same in every early save seen. What most of them do isn't known.
static FIXED: &[(usize, &[u8])] = &[
    (0, &[1]),
    (4, &[1]),
    (29, &[1]),
    (15692, &[0x61, 0x27]),
    (15720, &[0xc0, 0xff, 0xff, 0xff, 0xfd, 0xff, 0xff, 0xff, 0xff, 0xff, 0x0f, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x57, 0xdb, 0xf6, 0xaf, 0xfe, 0x3f]),
    (15788, &[0x21, 0x01, 0x10, 0x0f]),
    (15801, &[0xd8, 0xff, 0xff, 0xff, 0x07]),
    (15810, &[0x80, 0x7f, 0xf8, 0x1f]),
    (15821, &[0x20, 0x06, 0x20, 0x0f, 0x20]),
    (15836, &[0x0a, 0x03]),
    (15844, &[0x80]),
    (15848, &[0x02]),
    (24692, &[1]),
    (24780, &[1]),
    (24792, &[32]),
];

/// Where Tidus to Rikku stand on the grid.
pub(crate) fn positions(grid: Grid) -> [u32; sphere::PARTY] {
    match grid {
        Grid::Expert => [43, 9, 38, 13, 24, 19, 80],
        _ => [0, 341, 540, 637, 56, 224, 448],
    }
}

fn knows(ch: usize, f: &Flag) -> bool {
    // A flag's bit can be in a later byte.
    START[ch].known[f.offset - ABILITIES_OFFSET + f.bit / 8] >> (f.bit % 8) & 1 == 1
}

/// Sphere levels a party member has spent at the start of the game. The same in the developer saves (Expert grid)
/// and the fixtures (Standard grid), like `start_nodes`.
pub(crate) fn start_levels(ch: usize) -> u32 {
    START[ch].levels.into()
}

/// Nodes a party member has activated at the start of the game: one for each ability they know that has a node.
pub(crate) fn start_nodes(ch: usize) -> u32 {
    abilities::all().iter().filter(|a| knows(ch, a.flag)).count() as u32
}

/// A new save at Baaj Temple with a full checksum, in English.
pub fn build(grid: Grid) -> Result<Save, String> {
    let chapters = chapter::all();
    let first = chapters.first().ok_or("the chapter table is empty")?;
    let mut s = Save::from_bytes(&[0; SAVE_LEN])?;
    for &(off, bytes) in FIXED {
        s.set(off, bytes)?;
    }
    write_names(&mut s)?;
    first.apply(&mut s);
    write_grid(&mut s, grid)?;
    write_equipment(&mut s)?;
    write_items(&mut s)?;
    write_characters(&mut s)?;
    // The nodes of what everyone knows, which the game has activated from the start.
    abilities::sync(&mut s)?;
    s.set_uint(misc::GAME_TIME, 4, 60 * first.minutes())?;
    sync_copies(&mut s)?;
    sync_wetsuit(&mut s)?;
    s.finalize(true);
    Ok(s)
}

/// Everyone's default name. The first chapter turns Rikku's and Shiva's into "????".
fn write_names(s: &mut Save) -> Result<(), String> {
    let lang = Language::English.byte();
    s.set(LANGUAGE_OFFSET, &[lang])?;
    for (ch, name) in CHARACTERS.iter().enumerate() {
        let slot = name_offset(ch);
        s.set_text(slot, name)?;
        s.set(slot + NAME_LANGUAGE, &[lang])?;
        s.set(slot + NAME_IS_DEFAULT, &[1])?;
    }
    Ok(())
}

fn write_grid(s: &mut Save, grid: Grid) -> Result<(), String> {
    if !grid.is_international() {
        return Err("only the first PS2 release has the Original grid".into());
    }
    s.set_bit(sphere::GRID_FLAGS, 6, grid == Grid::Standard)?;
    s.set_bit(sphere::GRID_FLAGS, 7, grid == Grid::Expert)?;
    for (i, &t) in sphere::new_game_types(grid).iter().enumerate() {
        s.set(sphere::node_offset(i), &[t])?;
    }
    positions(grid).iter().enumerate().try_for_each(|(ch, &node)| sphere::set_position(s, ch, node))
}

fn write_equipment(s: &mut Save) -> Result<(), String> {
    for ch in 0..CHARACTER_COUNT {
        s.set(eq::worn_offset(ch, WEAPON), &[NOBODY, NOBODY])?;
    }
    for record in 0..eq::RECORDS {
        let off = eq::record_offset(record);
        s.set(off + eq::EQUIPPED_ON, &[NOBODY])?;
        let Some(g) = GEAR.get(record) else { continue };
        let worn = record != BROTHERHOOD;
        // Aeons' and guests' gear has no name.
        let named = if g.name == 0 { 0 } else { 0x50 };
        s.set(off, &[g.name, named, 1, g.waiting, g.owner, g.armor as u8, if worn { g.owner } else { NOBODY }, 0])?;
        // Damage formula, attack power and critical hits are the same for all of them.
        s.set(off + eq::DAMAGE_FORMULA, &[1, 16, 3, g.capacity, g.look[0], g.look[1]])?;
        for i in 0..eq::AUTO_ABILITY_SLOTS {
            let code = g.abilities.get(i).filter(|&&id| id != eq::NO_ABILITY[0]).map_or(eq::NO_ABILITY, |&id| eq::ability_code(id));
            s.set(off + eq::AUTO_ABILITY + 2 * i, &code)?;
        }
        if worn {
            s.set(eq::worn_offset(g.owner as usize, g.armor), &[record as u8])?;
        }
    }
    Ok(())
}

fn write_items(s: &mut Save) -> Result<(), String> {
    s.set_uint(misc::GIL, 4, GIL)?;
    // The list goes on past the lines the game uses, up to the quantities.
    for off in (edit::ITEM_CODES_OFFSET..edit::ITEM_QUANTITIES_OFFSET).step_by(2) {
        s.set(off, &edit::EMPTY_SLOT)?;
    }
    edit::add_items(s, &ITEMS)?;
    for (name, _) in ITEMS {
        let item = tables::find_name(tables::ITEMS, name).ok_or(format!("no item called {name}"))?;
        // One bit for each item that was ever in the inventory.
        s.set_bit(ITEMS_HELD, item.memory_bytes()[0] as usize, true)?;
    }
    Ok(())
}

const ITEMS_HELD: usize = 16908;
/// For Tidus, like the offsets in `edit`. Where the game's list of names has the character's, then the unknown number.
const NAME_IN_LIST: usize = 22028;

fn write_characters(s: &mut Save) -> Result<(), String> {
    let mut name_at = 0;
    for (ch, start) in START.iter().enumerate() {
        let at = |off| char_offset(off, ch);
        let aeon = ch >= FIRST_AEON;
        for stat in BASE_STATS {
            let v = match *stat {
                BASE_HP if ch == SEYMOUR => SEYMOUR_HP_MP.0,
                BASE_MP if ch == SEYMOUR => SEYMOUR_HP_MP.1,
                BASE_HP | BASE_MP => stat_caps::start_base(ch, stat).unwrap_or(0),
                _ => start.stats[stat.offset - edit::STRENGTH.offset] as u32,
            };
            edit::write_stat(s, stat, ch, v)?;
        }
        s.set_uint(at(edit::TOTAL_AP.offset), 4, start.ap)?;
        s.set(at(ABILITIES_OFFSET), &start.known)?;
        s.set(at(edit::EFFECTS_OFFSET), &start.effects)?;
        s.set(at(edit::SPHERE_LEVELS_USED.offset), &[start.levels])?;
        edit::write_stat(s, &edit::POISON_DAMAGE, ch, 25)?;
        s.set(at(edit::OVERDRIVE_GAUGE_MAX.offset), &[edit::overdrive_gauge_max(ch) as u8])?;
        edit::set_overdrive_mode(s, ch, if aeon { edit::AEON_OVERDRIVE_MODE } else { STOIC })?;
        write_overdrive_modes(s, ch)?;
        s.set_uint(at(NAME_IN_LIST), 2, name_at)?;
        s.set_uint(at(NAME_IN_LIST + 2), 2, start.unknown as u32)?;
        name_at += misc::character_name(s, ch)?.len() as u32 + 1;
    }
    // The totals, once Yuna has her stats.
    let own = OwnStats::read(s);
    for ch in 0..CHARACTER_COUNT {
        for stat in &BASE_STATS[2..] {
            let base = edit::read_stat(s, stat, ch)?;
            let total = if ch >= FIRST_AEON { own.total(ch, stat, base).unwrap_or(0) } else { base };
            edit::write_stat(s, &aeon::total_stat(stat), ch, total)?;
        }
        stat_caps::fill(s, ch)?;
    }
    Ok(())
}

const SEYMOUR_HP_MP: (u32, u32) = (1200, 999);
const STOIC: u8 = 2;

/// Everyone knows the mode they start with. Seymour knows them all.
fn write_overdrive_modes(s: &mut Save, ch: usize) -> Result<(), String> {
    for (i, (flag, count)) in OVERDRIVE_MODE_FLAGS.iter().zip(OVERDRIVE_MODE_COUNTERS).enumerate() {
        let id = edit::overdrive_mode_id(flag);
        // The game stores 65535 for a mode that can't be learned.
        let left = if edit::can_use_overdrive_mode(ch, id) { overdrive_modes::start(ch, i) } else { 0xFFFF };
        s.set_uint(char_offset(count.offset, ch), count.size, left)?;
        edit::set_character_flag(s, flag, ch, left == 0 || id == edit::overdrive_mode(s, ch)?)?;
    }
    Ok(())
}

/// The new save as a file of the Steam version.
pub fn steam_file(grid: Grid) -> Result<Vec<u8>, String> {
    let mut file = build(grid)?.buf;
    file.resize(Format::Pc.file_len(), 0);
    Ok(file)
}

/// The save that `from` read from its file, moved to the start of the story, as a file for the same platform.
pub fn plus_file(mut from: Session) -> Result<Vec<u8>, String> {
    chapter::new_game_plus(&mut from.opened.save)?;
    Ok(from.render())
}

/// The lowest number no save in `dir` has, as a file name. Starts at 1, because `ffx_000` is the game's autosave.
pub fn free_name(dir: &Path) -> Option<String> {
    (1..=LAST_SLOT).map(slot_name).find(|name| std::fs::symlink_metadata(dir.join(name)).is_err())
}

/// What to say when `free_name` finds nothing.
pub fn full_note() -> String {
    tr!("Every save number that the game lists, {first} to {last}, is taken. Move a save you don't need to another folder first.", first = slot_name(1), last = slot_name(LAST_SLOT))
}

/// Write a new save to `dir` under a free name. Never replaces a file, even one that appears at the last moment.
pub fn create_in(dir: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let name = free_name(dir).ok_or_else(full_note)?;
    let path = dir.join(name);
    create(&path, bytes)?;
    Ok(path)
}

/// Write a new save to `path`, which must not exist yet.
pub fn create(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(failed)?;
    file.write_all(bytes).and_then(|_| file.sync_all()).map_err(|e| {
        // Ours, and only half written.
        let _ = std::fs::remove_file(path);
        failed(e)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect;
    use crate::fixtures::{early, Folder};
    use crate::platform::Platform;

    /// Counted in the developer saves and the fixtures.
    #[test]
    fn everyones_head_start() {
        assert_eq!(std::array::from_fn(start_levels), [0, 2, 12, 6, 2, 2, 25] as [u32; sphere::PARTY]);
        assert_eq!(std::array::from_fn(start_nodes), [0, 2, 1, 1, 1, 4, 2] as [u32; sphere::PARTY]);
    }

    #[test]
    fn it_is_a_steam_save_the_editor_finds_nothing_wrong_with() {
        for grid in GRIDS {
            let opened = detect::open(steam_file(grid).unwrap(), "ffx_001", None).unwrap();
            assert!(opened.platform == Platform::Steam && opened.detection.suspect.is_none() && opened.detection.warnings.is_empty());
            let mut s = opened.save;
            assert_eq!(Grid::read(&s).unwrap(), grid);
            assert_eq!(chapter::closest(&chapter::all(), &s), Some(0));
            assert_eq!(chapter::current_place(&s), "Baaj Temple");
            assert!(abilities::sync(&mut s).unwrap().is_empty() && abilities::unexpected(&s).is_empty());
            assert!(stat_caps::mismatched(&s).is_empty() && edit::wrong_gauges(&s).is_empty());
            assert!(edit::duplicate_slots(&s).unwrap().is_empty());
            assert_eq!(misc::character_name(&s, 0).unwrap(), "Tidus");
            assert_eq!(misc::character_name(&s, 11).unwrap(), "????");
            let shown: Vec<_> = edit::inventory(&s).unwrap().iter().filter(|i| !i.is_empty()).map(|i| (i.name(), i.quantity)).collect();
            assert_eq!(shown, ITEMS.map(|(n, q)| (n.to_string(), q)));
        }
        assert!(build(Grid::Original).is_err());
    }

    /// What doesn't change early in the story is the same in a save the game wrote.
    #[test]
    fn it_starts_like_a_real_save() {
        let (new, real) = (build(Grid::Standard).unwrap(), early());
        let same = |what: &str, r: std::ops::Range<usize>| assert_eq!(new.buf[r.clone()], real.buf[r], "{what}");
        same("sphere grid nodes, with those of known abilities activated", sphere::NODES..sphere::LINKS);
        same("sphere grid links and positions", sphere::LINKS..sphere::POSITIONS + 2 * sphere::PARTY);
        same("language", LANGUAGE_OFFSET..LANGUAGE_OFFSET + 4);
        same("settings", 15692..15695);
        same("settings", 15716..15752);
        for ch in 0..CHARACTER_COUNT {
            let of = |r: std::ops::Range<usize>| char_offset(r.start, ch)..char_offset(r.start, ch) + r.len();
            same("name in the list", of(22028..22032));
            same("base stats", of(22032..22048));
            same("most HP and MP, and totals", of(22064..22072));
            same("totals, poison and mode", of(22075..22085));
            same("full gauge", of(22086..22087));
            same("spent sphere levels, abilities, effects", of(22088..22108));
            same("overdrive modes", of(22164..22176));
            // A counter goes down until its mode is learned.
            for c in OVERDRIVE_MODE_COUNTERS {
                let at = |s: &Save| s.uint(char_offset(c.offset, ch), c.size).unwrap();
                assert!(at(&new) >= at(&real) && (at(&new) == 0xFFFF) == (at(&real) == 0xFFFF));
            }
        }
        for (record, g) in GEAR.iter().enumerate() {
            let off = eq::record_offset(record);
            same("equipment", off..off + 3);
            same("equipment", off + 4..off + 6);
            same("equipment", off + 7..off + eq::RECORD_LEN);
            // Byte 3 has lost its bit 1 for those who have joined since.
            assert!([0, 2].contains(&(g.waiting ^ real.buf[off + 3])));
        }
    }

    #[test]
    fn chapter_skip_works_from_it() {
        let new = build(Grid::Expert).unwrap();
        for c in chapter::all().iter().step_by(9) {
            let mut s = new.clone();
            c.auto_build(&s).unwrap();
            c.apply(&mut s);
            assert_eq!(chapter::story(&s), c.story());
        }
    }

    #[test]
    fn it_takes_the_first_free_number_and_replaces_nothing() {
        let dir = Folder::new("new-save");
        for name in ["ffx_000", "ffx_001", "ffx_002", "ffx_004"] {
            std::fs::write(dir.join(name), name).unwrap();
        }
        let new = steam_file(Grid::Standard).unwrap();
        let made: Vec<_> = (0..2).map(|_| create_in(&dir, &new).unwrap()).collect();
        assert_eq!(made, ["ffx_003", "ffx_005"].map(|n| dir.join(n)));
        assert_eq!(std::fs::read(&made[0]).unwrap(), new);
        assert!(create(&dir.join("ffx_001"), &new).is_err());
        for name in ["ffx_000", "ffx_001", "ffx_002", "ffx_004"] {
            assert_eq!(std::fs::read(dir.join(name)).unwrap(), name.as_bytes());
        }
        assert!(create_in(&dir.join("missing"), &new).is_err());
    }

    /// A New Game+ keeps the platform and what the player has, and the save it is from stays as it is.
    #[test]
    fn new_game_plus_makes_a_copy() {
        let dir = Folder::new("new-game-plus");
        let steam = crate::fixtures::LATER.to_vec();
        std::fs::write(dir.join("ffx_012"), &steam).unwrap();
        let switch = Session::open(&dir.join("ffx_012"), None).unwrap().export(Platform::Switch).unwrap().bytes;
        for (raw, platform) in [(steam.clone(), Platform::Steam), (switch, Platform::Switch), (steam[..SAVE_LEN].to_vec(), Platform::Ps2)] {
            let path = dir.join("ffx_001");
            std::fs::write(&path, &raw).unwrap();
            let from = Session::open(&path, None).unwrap();
            let old = from.opened.save.clone();
            let bytes = plus_file(from).unwrap();
            assert_eq!(bytes.len(), raw.len());
            assert_eq!(std::fs::read(&path).unwrap(), raw);
            let new = detect::open(bytes, "ffx_002", None).unwrap();
            assert!(new.platform == platform && new.detection.suspect.is_none());
            assert_eq!(chapter::story(&new.save), 0);
            // What the note in the app says stays: gil, battles, items, and stats with levels. Primers have a test in `chapter`.
            for (off, len) in [(misc::GIL, 4), (misc::BATTLES_FOUGHT, 4), (edit::ITEM_CODES_OFFSET, 224), (edit::ITEM_QUANTITIES_OFFSET, 112), (22028, 62)] {
                assert_eq!(new.save.buf[off..off + len], old.buf[off..off + len], "{off}");
            }
        }
    }

    /// The game doesn't list a save with a higher number, so making one would look like nothing happened.
    #[test]
    fn it_stops_at_the_last_number_the_game_lists() {
        let dir = Folder::new("new-save-full");
        for n in 0..LAST_SLOT {
            std::fs::write(dir.join(slot_name(n)), "").unwrap();
        }
        assert_eq!(create_in(&dir, b"save").unwrap(), dir.join(slot_name(LAST_SLOT)));
        assert!(create_in(&dir, b"save").unwrap_err().contains("ffx_001 to ffx_199"));
        assert!(!dir.join(slot_name(LAST_SLOT + 1)).exists());
    }
}
