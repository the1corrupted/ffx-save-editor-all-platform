//! Where every value of the editor is in a save, how it is stored and what range it takes. Each is written down once,
//! here, and these follow from it:
//!
//! * reading and writing it (`Field::read`, `Field::write`, and the functions of its own part of the editor)
//! * the unsaved changes and Details › Compare (`changes`), which list a new field by its label without any other work
//! * what counts as unmapped (`covered`, for `unmapped`)
//! * the undo tests, which change every field (`history_stress.rs` in `ffx-gui`)
//!
//! Single switches are in tables of their own, most of them generated: `flags`, `misc_flags` and `misc`. `switches` has
//! them all, and `monsters::ARENA` the captured monsters.
//!
//! This only describes one value at a time. Rules between values are plain functions on top of it, such as
//! `actions::set_party`, `equipment::set_equipped_on` or `blitzball::set_level`. `Field::write` knows nothing of them.
//!
//! What the values mean, and how sure that is, is in docs/DEVELOPMENT.md.

use crate::flags::{self, Flag, CHARACTER_STRIDE};
use crate::misc;
use crate::misc_flags::KEY_ITEMS;
use crate::monsters;
use crate::save::{Save, SAVE_LEN};
use crate::sphere::PARTY;
use crate::stat_caps::{HP_CAP_BREAK, MP_CAP_BREAK};
use crate::tables::{self, Entry};
use std::ops::Range;

/// How a value is stored. Numbers are little-endian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Number,
    /// A 32-bit float holding a whole number (the game keeps the O'aka total this way: 700 gil is stored as 00 00 2F 44).
    Float,
    /// One of the codes of a table. A save can hold others too.
    Code(&'static [Entry]),
    /// Only these bits.
    Bits(u32),
    /// One bit for each of these. Can be longer than 4 bytes.
    Flags(&'static [Flag]),
    Text,
}

/// Who changes a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The user.
    Edited,
    /// The editor or the game works it out from other values, so it is no change of its own.
    Derived,
    /// The editor uses it, but it isn't among the values to edit.
    Apart,
    /// `Save::finalize` writes it into every file.
    Stamp,
}

/// A value, or many alike. If there are many, `offset` is where the first one is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// In English. Empty if what shows the field has words of its own for it.
    pub label: &'static str,
    pub offset: usize,
    /// How many bytes one takes.
    pub size: usize,
    pub kind: Kind,
    /// The highest number the editor offers.
    pub max: u32,
    /// The highest number that is nothing to worry about in a save. For a few the game counts further than the editor offers.
    pub highest: u32,
    /// How many there are and how many bytes apart: first for each character, player and so on, then the places each of them has.
    pub rows: [(usize, usize); 2],
    pub role: Role,
    /// Other values have bits in the same bytes. Otherwise bits left over are part of the field, although nobody knows what for.
    pub shared: bool,
}

const fn field(label: &'static str, offset: usize, size: usize, kind: Kind, max: u32) -> Field {
    Field { label, offset, size, kind, max, highest: max, rows: [(1, 0), (1, 0)], role: Role::Edited, shared: false }
}

/// The highest number that fits.
const fn most(size: usize) -> u32 {
    if size < 4 { (1 << (8 * size)) - 1 } else { u32::MAX }
}

const fn number(label: &'static str, offset: usize, size: usize) -> Field {
    field(label, offset, size, Kind::Number, most(size))
}

const fn up_to(max: u32, label: &'static str, offset: usize, size: usize) -> Field {
    field(label, offset, size, Kind::Number, max)
}

const fn code(label: &'static str, offset: usize, size: usize, table: &'static [Entry]) -> Field {
    field(label, offset, size, Kind::Code(table), most(size))
}

const fn bits(offset: usize, size: usize, bits: u32) -> Field {
    field("", offset, size, Kind::Bits(bits), bits)
}

impl Field {
    /// One for each of the 18 characters. The offset is Tidus's.
    const fn per_character(self) -> Field {
        self.rows(18, CHARACTER_STRIDE)
    }

    /// One for each of the 200 pieces of equipment.
    const fn per_gear(self) -> Field {
        self.rows(200, 22)
    }

    const fn rows(self, count: usize, step: usize) -> Field {
        Field { rows: [(count, step), self.rows[1]], ..self }
    }

    /// So many right after each other.
    const fn times(self, count: usize) -> Field {
        self.rows(count, self.size)
    }

    /// So many right after each other in each row.
    const fn places(self, count: usize) -> Field {
        Field { rows: [self.rows[0], (count, self.size)], ..self }
    }

    const fn role(self, role: Role) -> Field {
        Field { role, ..self }
    }

    const fn shared(self) -> Field {
        Field { shared: true, ..self }
    }

    const fn game_goes_to(self, highest: u32) -> Field {
        Field { highest, ..self }
    }

    /// Number `i` by itself, with a name of its own.
    pub(crate) const fn one(self, label: &'static str, i: usize) -> Field {
        Field { label, offset: self.at(i), rows: [(1, 0), (1, 0)], ..self }
    }

    /// The offset for character, player or place `i`.
    pub const fn at(&self, i: usize) -> usize {
        self.offset + self.rows[0].1 * i
    }

    /// The offset of a place that `i` has.
    pub const fn at_place(&self, i: usize, place: usize) -> usize {
        self.at(i) + self.rows[1].1 * place
    }

    /// The offset of each.
    pub fn offsets(self) -> impl Iterator<Item = usize> {
        let [(count, _), (places, _)] = self.rows;
        (0..count).flat_map(move |i| (0..places).map(move |place| self.at_place(i, place)))
    }

    /// From the first byte of the first to the last byte of the last.
    pub const fn span(&self) -> Range<usize> {
        let [(count, _), (places, _)] = self.rows;
        self.offset..self.at_place(count - 1, places - 1) + self.size
    }

    /// The number for `i`. For flags and text there are functions elsewhere.
    pub fn read(&self, save: &Save, i: usize) -> u32 {
        self.number_at(save, self.at(i))
    }

    /// `read` for the one at this offset.
    pub(crate) fn number_at(&self, save: &Save, offset: usize) -> u32 {
        let raw = save.uint(offset, self.size).unwrap_or(0);
        let f = f32::from_bits(raw);
        match self.kind {
            Kind::Float if f.is_finite() && f > 0.0 => f.round().min(u32::MAX as f32) as u32,
            Kind::Float => 0,
            _ => raw,
        }
    }

    /// Write the number for `i`, at most `highest`, so that cloning a value from another save keeps it. Returns what it is now.
    pub fn write(&self, save: &mut Save, i: usize, v: u32) -> Result<u32, String> {
        let v = v.min(self.highest);
        save.set_uint(self.at(i), self.size, if self.kind == Kind::Float { (v as f32).to_bits() } else { v })?;
        Ok(v)
    }

    /// The bits that mean something, one mask for each byte of one.
    pub fn bits(&self) -> Vec<u8> {
        let mut out = vec![0; self.size];
        match self.kind {
            Kind::Bits(bits) => out.copy_from_slice(&bits.to_le_bytes()[..self.size]),
            Kind::Flags(flags) => flags.iter().for_each(|f| out[f.offset - self.offset + f.bit / 8] |= 1 << (f.bit % 8)),
            _ => out.fill(0xFF),
        }
        out
    }
}

/// Defines each field, and `FIELDS` with all of them.
macro_rules! fields {
    ($($(#[$doc:meta])* $name:ident = $field:expr;)*) => {
        $($(#[$doc])* pub const $name: Field = $field;)*
        static FIELDS: &[Field] = &[$($name),*];
    };
}

fields! {
    // What the load screen shows, and the file itself. The addresses in between are the game's (see `chapter`).
    /// Who is in the party.
    HEADER_PARTY = number("", 5, 1).times(7).role(Role::Derived);
    LANGUAGE = number("", 12, 1).role(Role::Apart);
    HEADER_TIME = number("", 16, 4).role(Role::Derived);
    HEADER_GIL = number("", 20, 4).role(Role::Derived);
    CRC = number("", 26, 2).role(Role::Stamp);
    /// Two copies of an "English" option the PS2 version used. The HD Remaster writes 0 in both.
    ENGLISH_OPTION = number("", 31, 1).role(Role::Apart);
    ENGLISH_OPTION_COPY = number("", 15694, 1).role(Role::Apart);
    DESCRIPTION = field("", 32, 16, Kind::Text, 0).role(Role::Stamp);
    MARKER = number("", 16384, 1).role(Role::Stamp);
    CRC_COPY = number("", 25844, 2).role(Role::Stamp);

    // The place and the story.
    ENTRANCE = number("Spawn Point", 248, 1);
    ROOM = number("Room Number", 250, 2);
    GAME_TIME = number("Play Time (seconds)", 252, 4);
    STORY = number("Story Progress", 3116, 2);
    OVERWORLD_CHARACTER = code("Overworld Character (Luca)", 887, 1, tables::PARTY_MEMBERS.split_at(PARTY).0);

    // Side quests. The best times take three fields each: minutes, seconds and hundredths.
    WOBBLY_MIN = number("Wobbly: best time min", 724, 1);
    WOBBLY_SEC = number("Wobbly: sec", 725, 1);
    WOBBLY_HUNDREDTHS = number("Wobbly: 1/100 s", 726, 1);
    DODGER_MIN = number("Dodger: best time min", 727, 1);
    DODGER_SEC = number("Dodger: sec", 728, 1);
    DODGER_HUNDREDTHS = number("Dodger: 1/100 s", 729, 1);
    HYPER_DODGER_MIN = number("Hyper Dodger: best time min", 730, 1);
    HYPER_DODGER_SEC = number("Hyper Dodger: sec", 731, 1);
    HYPER_DODGER_HUNDREDTHS = number("Hyper Dodger: 1/100 s", 732, 1);
    CATCHER_MIN = number("Catcher: best time min", 733, 1);
    CATCHER_SEC = number("Catcher: sec", 734, 1);
    CATCHER_HUNDREDTHS = number("Catcher: 1/100 s", 735, 1);
    MUSIC_SPHERES = up_to(71, "Music Spheres", 895, 1);
    MOVIE_SPHERES = up_to(50, "Movie Spheres", 896, 1);
    MUSIC_SPHERES_COPY = number("", 906, 1).role(Role::Derived);
    MOVIE_SPHERES_COPY = number("", 907, 1).role(Role::Derived);
    LIGHTNING_STRUCK = number("Total Struck Towards", 1084, 2);
    LIGHTNING_DODGED = number("Total Dodges", 1086, 2);
    LIGHTNING_IN_A_ROW = number("Consecutive Dodges", 1088, 2);
    OAKA_GIL = field("Gil Donated to O'aka", 3168, 4, Kind::Float, LARGEST_FLOAT);
    /// How many Al Bhed Primers the party holds.
    PRIMER_COUNT = number("", 3212, 1).role(Role::Derived);
    JECHT_SPHERES = number("Number Found", 3263, 1);
    CACTUAR_STATUS = code("Status", 3267, 1, tables::CACTUAR_QUEST_STATUS);
    CACTUAR_MISSIONS = number("Successful Missions", 3269, 1);
    YOJIMBO_COMPATIBILITY = number("Yojimbo Compatibility", 15844, 1);
    YOJIMBO_MODE = code("Yojimbo Compatibility Mode", 15848, 1, tables::YOJIMBO_MODES);

    // Totals.
    BATTLES_FOUGHT = up_to(99_999_999, "Battles Fought", 15700, 4).game_goes_to(999_999_999);
    GIL = up_to(99_999_999, "Gil", 15752, 4).game_goes_to(999_999_999);
    TIDUS_OVERDRIVES = number("Tidus Overdrive Count", 15852, 4);
    STEALS = number("Rikku's Successful Steals", 15856, 4);
    BRIBES = number("Gil Spent on Bribes", 15860, 4);

    // Blitzball, for each of the 60 players or 6 teams.
    TEAM_SIZE = number("", 3252, 1).times(6).role(Role::Derived);
    /// Techniques 1 to 30, then 31 to 60, in bits 1 to 30.
    TECHS_KNOWN = bits(4652, 4, TECH_BITS).rows(2, 4 * 60).places(60);
    /// Tech Finds.
    TECHS_FOUND = bits(6732, 4, TECH_BITS).rows(2, 4 * 60).places(60);
    TECHS_EQUIPPED = up_to(60, "", 5266, 1).rows(60, 5).places(5);
    /// How many technique slots are open.
    TECH_SLOTS_OPEN = number("", 5566, 1).times(60).role(Role::Derived);
    PLAYER_LEVEL = up_to(99, "Level", 5626, 1).times(60);
    ROSTERS = up_to(60, "", 5702, 1).rows(6, 8).places(8);
    /// Six teams, then the winners.
    BRACKET = code("", 5784, 1, tables::BLITZ_TEAMS).times(14);
    /// A league is ten games.
    LEAGUE_WINS = up_to(10, "Won", 5798, 1).times(6);
    LEAGUE_LOSSES = up_to(10, "Lost", 5804, 1).times(6);
    LEAGUE_ROUND = code("", 5810, 1, tables::BLITZ_LEAGUE_STATUS);
    TOURNAMENT_STATUS = code("", 5855, 1, tables::BLITZ_TOURNAMENT_STATUS);
    /// Lines drawn on the bracket for matches already won.
    BRACKET_MARKERS = number("", 5958, 1).times(14).role(Role::Derived);
    /// Follows from the total games won.
    BLITZ_RANK = number("", 5973, 1).role(Role::Derived);
    PLAYER_CONTRACT = number("Contract (games left)", 5974, 1).times(60);
    /// Over every league and tournament.
    GAMES_WON = number("Games Won", 6034, 2);
    PLAYER_EXPERIENCE = up_to(9999, "Experience", 6036, 2).times(60);
    PLAYER_LEAGUE_GOALS = number("League goals", 6356, 2).times(60);
    PLAYER_TOURNAMENT_GOALS = number("Tournament goals", 6476, 2).times(60);
    PLAYER_SALARY = number("Salary per game", 6596, 2).times(60);
    /// Places 1 to 3 of the league, then of the tournament, then the top scorers.
    BLITZ_PRIZES = code("", 6716, 2, tables::BLITZ_PRIZES).times(8);

    // The sphere grid.
    NODE_TYPES = code("", 8748, 1, tables::SPHERE_GRID_NODES).rows(860, 2);
    /// Who activated the node, one bit for each party member.
    NODE_ACTIVATED = bits(8749, 1, 0x7F).rows(860, 2);
    /// Who walked along the link, with the same bits.
    LINKS = bits(11308, 1, 0x7F).times(881).role(Role::Derived);
    GRID_POSITIONS = up_to(859, "", 12588, 2).times(7);
    /// Which grid it is: bit 6 Standard, bit 7 Expert, neither Original. The rest of the byte is from the Config menu.
    GRID_VERSION = bits(15693, 1, 0b1100_0000).role(Role::Apart).shared();

    // The party and its items.
    AFFECTION = number("", 108, 4).times(7);
    PARTY_ORDER = code("", 15768, 1, tables::PARTY_MEMBERS).times(18);
    ITEM_CODES = code("", 16140, 2, tables::ITEMS).times(112);
    ITEM_QUANTITIES = up_to(99, "", 16652, 1).times(112);

    // Equipment. Two-byte codes have their low byte first.
    /// A place in the owner's table of names, then 0x50 (0 for "-").
    GEAR_NAME = number("", 17628, 2).per_gear();
    /// Bit 0 says so. The other bits aren't known.
    GEAR_OCCUPIED = number("", 17630, 1).per_gear();
    /// The editor never writes it.
    GEAR_ITEM_KIND = number("", 17631, 1).per_gear();
    GEAR_OWNER = code("", 17632, 1, tables::PARTY_MEMBERS).per_gear();
    /// 0 weapon, 1 armor.
    GEAR_ARMOR = number("", 17633, 1).per_gear();
    GEAR_EQUIPPED_ON = code("", 17634, 1, tables::PARTY_MEMBERS).per_gear();
    /// The editor never writes it.
    GEAR_UNKNOWN = number("", 17635, 1).per_gear();
    GEAR_FORMULA = code("", 17636, 1, tables::DAMAGE_FORMULAS).per_gear();
    GEAR_ATTACK_POWER = number("", 17637, 1).per_gear();
    GEAR_CRITICAL = number("", 17638, 1).per_gear();
    GEAR_CAPACITY = up_to(4, "", 17639, 1).per_gear();
    GEAR_LOOK = code("", 17640, 2, tables::EQUIPMENT_APPEARANCE).per_gear();
    GEAR_ABILITIES = code("", 17642, 2, tables::AUTO_ABILITIES).per_gear().places(4);

    // Each character's numbers.
    BASE_HP = up_to(HP_CAP_BREAK, "Base HP", 22032, 4).per_character();
    BASE_MP = up_to(MP_CAP_BREAK, "Base MP", 22036, 4).per_character();
    STRENGTH = number("Strength", 22040, 1).per_character();
    DEFENSE = number("Defense", 22041, 1).per_character();
    MAGIC = number("Magic", 22042, 1).per_character();
    MAGIC_DEFENSE = number("Magic Defense", 22043, 1).per_character();
    AGILITY = number("Agility", 22044, 1).per_character();
    LUCK = number("Luck", 22045, 1).per_character();
    EVASION = number("Evasion", 22046, 1).per_character();
    ACCURACY = number("Accuracy", 22047, 1).per_character();
    TOTAL_AP = up_to(999_999_999, "Total AP Earned", 22048, 4).per_character();
    ABILITY_POINTS = up_to(999_999, "Ability Points", 22052, 4).per_character();
    CURRENT_HP = up_to(HP_CAP_BREAK, "Current HP", 22056, 4).per_character();
    CURRENT_MP = up_to(MP_CAP_BREAK, "Current MP", 22060, 4).per_character();
    /// With nodes and armor. The game works them out again when it loads a save.
    MAX_HP = up_to(HP_CAP_BREAK, "Max HP", 22064, 4).per_character().role(Role::Derived);
    MAX_MP = up_to(MP_CAP_BREAK, "Max MP", 22068, 4).per_character().role(Role::Derived);
    ACTIVATION = code("", 22072, 1, tables::ACTIVATION).per_character();
    /// The number of the weapon and of the armor among the equipment.
    WORN = number("", 22073, 1).per_character().places(2).role(Role::Derived);
    /// Strength to Accuracy again, with everything added.
    STAT_TOTALS = number("", 22075, 1).per_character().places(8).role(Role::Derived);
    POISON_DAMAGE = number("Poison Damage %", 22083, 1).per_character();
    OVERDRIVE_MODE = code("", 22084, 1, tables::OVERDRIVE_MODES).per_character();
    OVERDRIVE_GAUGE = up_to(100, "Overdrive Gauge", 22085, 1).per_character();
    OVERDRIVE_GAUGE_MAX = number("Overdrive Gauge Max", 22086, 1).per_character();
    SPHERE_LEVEL = up_to(99, "Sphere Level", 22087, 1).per_character();
    SPHERE_LEVELS_USED = number("Sphere Levels Used", 22088, 1).per_character();
    ABILITIES = field("", 22090, 12, Kind::Flags(flags::CHARACTER_ABILITIES), 0).per_character();
    BATTLES_JOINED = up_to(999_999, "Battles Fought", 22108, 4).per_character();
    ENEMIES_DEFEATED = up_to(999_999, "Enemies Defeated", 22112, 4).per_character();
    KNOCKED_OUT = up_to(999_999, "Times Knocked Out", 22116, 4).per_character();
    OVERDRIVES_CHARGED = up_to(999_999, "Overdrives Charged", 22120, 4).per_character();
    /// By the number of the mode, unlike `flags::OVERDRIVE_MODE_COUNTERS`.
    MODE_COUNTERS = number("", 22124, 2).per_character().places(20);
    MODES_LEARNED = field("", 22164, 3, Kind::Flags(flags::OVERDRIVE_MODE_FLAGS), 0).per_character();
    /// For each aeon, among the bits for the commands they used in battle: the one for "Summon Aeon".
    SUMMONED_BEFORE = bits(25076, 1, 0b1).rows(8, 44).shared();
    /// With two more bytes about the name, see `misc`.
    NAMES = field("", 25484, 20, Kind::Text, 0).times(18);
}

/// The largest whole number up to which a 32-bit float holds each one exactly.
const LARGEST_FLOAT: u32 = 16_777_216;
/// Bits 1 to 30. Bits 0 and 31 are not techniques.
const TECH_BITS: u32 = 0x7FFF_FFFE;
/// How many of each fiend were captured. The fiends of `monsters::ARENA` are the fields, because two of the numbers have none.
pub(crate) const CAPTURED: Field = up_to(monsters::MOST, "", 16972, 1).times(monsters::FIENDS);

/// Every field.
pub fn fields() -> impl Iterator<Item = &'static Field> {
    FIELDS.iter().chain(monsters::ARENA.iter().flat_map(|g| g.fields).map(|f| &**f))
}

/// Every switch that is on its own, as its byte and bit. Those of the characters are in `ABILITIES` and `MODES_LEARNED`.
pub fn switches() -> impl Iterator<Item = (usize, usize)> {
    let one = flags::OVERDRIVES.iter().chain(flags::SPECIAL_ABILITIES).map(|f| (f.offset + f.bit / 8, f.bit % 8));
    let boxes = KEY_ITEMS.iter().chain(misc::GROUPS.iter().flat_map(|g| g.flags));
    one.chain(boxes.flat_map(|f| f.bits).map(|b| (b.offset, b.bit as usize)))
}

/// The bits of a save that belong to a field or switch, one mask for each byte. `unmapped` lists the others.
pub fn covered() -> Vec<u8> {
    let mut out = vec![0; SAVE_LEN];
    for f in fields() {
        let mask = if f.shared { f.bits() } else { vec![0xFF; f.size] };
        for at in f.offsets() {
            out[at..].iter_mut().zip(&mask).for_each(|(byte, bits)| *byte |= bits);
        }
    }
    for (offset, bit) in switches() {
        out[offset] |= 1 << bit;
    }
    out
}

#[cfg(test)]
#[path = "../tests/unit/schema.rs"]
mod tests;
