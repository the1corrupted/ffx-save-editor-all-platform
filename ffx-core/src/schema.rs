//! Every value of the editor: how it is stored, what range it takes and who changes it. Where it is, how many bytes it
//! takes and how many there are comes from the struct in `layout`. Each is written down once, and these follow from it:
//!
//! * reading and writing it (`Field::read`, `Field::write`, and the functions of its own part of the editor)
//! * the unsaved changes and Details › Compare (`changes`), which list a new field by its label without any other work
//! * what counts as unmapped (`covered`, for `unmapped`)
//! * the undo tests, which change every field (`history_stress.rs` in `ffx-gui`)
//!
//! Single switches are in tables of their own, most of them generated: `flags`, `misc_flags` and `misc`. `switches` has
//! them all, those of `arena` included, and `monsters::ARENA` the captured monsters.
//!
//! This only describes one value at a time. Rules between values are plain functions on top of it, such as
//! `actions::set_party`, `equipment::set_equipped_on` or `blitzball::set_level`. `Field::write` knows nothing of them.
//!
//! What the values mean, and how sure that is, is in docs/DEVELOPMENT.md.

use crate::arena;
use crate::flags::{self, Flag};
use crate::layout::{at, At};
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

const fn field(label: &'static str, at: At, kind: Kind, max: u32) -> Field {
    Field { label, offset: at.offset, size: at.size, kind, max, highest: max, rows: at.rows, role: Role::Edited, shared: false }
}

/// The highest number that fits.
const fn most(size: usize) -> u32 {
    if size < 4 { (1 << (8 * size)) - 1 } else { u32::MAX }
}

const fn number(label: &'static str, at: At) -> Field {
    field(label, at, Kind::Number, most(at.size))
}

const fn up_to(max: u32, label: &'static str, at: At) -> Field {
    field(label, at, Kind::Number, max)
}

const fn code(label: &'static str, at: At, table: &'static [Entry]) -> Field {
    field(label, at, Kind::Code(table), most(at.size))
}

const fn bits(at: At, bits: u32) -> Field {
    field("", at, Kind::Bits(bits), bits)
}

impl Field {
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
        At { offset: self.offset, size: self.size, rows: self.rows }.offsets()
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
    HEADER_PARTY = number("", at!(header_party)).role(Role::Derived);
    LANGUAGE = number("", at!(language)).role(Role::Apart);
    HEADER_TIME = number("", at!(header_time)).role(Role::Derived);
    HEADER_GIL = number("", at!(header_gil)).role(Role::Derived);
    CRC = number("", at!(crc)).role(Role::Stamp);
    /// Two copies of an "English" option the PS2 version used. The HD Remaster writes 0 in both.
    ENGLISH_OPTION = number("", at!(english_option)).role(Role::Apart);
    ENGLISH_OPTION_COPY = number("", at!(settings_3)).role(Role::Apart);
    DESCRIPTION = field("", at!(description), Kind::Text, 0).role(Role::Stamp);
    MARKER = number("", at!(marker)).role(Role::Stamp);
    CRC_COPY = number("", at!(crc_copy)).role(Role::Stamp);

    // The place and the story.
    ENTRANCE = number("Spawn Point", at!(entrance));
    ROOM = number("Room Number", at!(room));
    GAME_TIME = number("Play Time (seconds)", at!(game_time));
    STORY = number("Story Progress", at!(story));
    OVERWORLD_CHARACTER = code("Overworld Character (Luca)", at!(overworld_character), tables::PARTY_MEMBERS.split_at(PARTY).0);

    // Side quests. The best times take three fields each: minutes, seconds and tenths, as the script adds them up and shows them.
    WOBBLY_MIN = number("Wobbly: best time min", at!(wobbly_min));
    WOBBLY_SEC = up_to(59, "Wobbly: sec", at!(wobbly_sec));
    WOBBLY_TENTHS = up_to(9, "Wobbly: 1/10 s", at!(wobbly_tenths));
    DODGER_MIN = number("Dodger: best time min", at!(dodger_min));
    DODGER_SEC = up_to(59, "Dodger: sec", at!(dodger_sec));
    DODGER_TENTHS = up_to(9, "Dodger: 1/10 s", at!(dodger_tenths));
    HYPER_DODGER_MIN = number("Hyper Dodger: best time min", at!(hyper_dodger_min));
    HYPER_DODGER_SEC = up_to(59, "Hyper Dodger: sec", at!(hyper_dodger_sec));
    HYPER_DODGER_TENTHS = up_to(9, "Hyper Dodger: 1/10 s", at!(hyper_dodger_tenths));
    CATCHER_MIN = number("Catcher: best time min", at!(catcher_min));
    CATCHER_SEC = up_to(59, "Catcher: sec", at!(catcher_sec));
    CATCHER_TENTHS = up_to(9, "Catcher: 1/10 s", at!(catcher_tenths));
    MUSIC_SPHERES = up_to(71, "Music Spheres", at!(music_spheres));
    MOVIE_SPHERES = up_to(50, "Movie Spheres", at!(movie_spheres));
    MUSIC_SPHERES_COPY = number("", at!(music_spheres_copy)).role(Role::Derived);
    MOVIE_SPHERES_COPY = number("", at!(movie_spheres_copy)).role(Role::Derived);
    LIGHTNING_STRUCK = number("Total Struck Towards", at!(lightning_struck));
    LIGHTNING_DODGED = number("Total Dodges", at!(lightning_dodged));
    LIGHTNING_IN_A_ROW = number("Consecutive Dodges", at!(lightning_in_a_row));
    OAKA_GIL = field("Gil Donated to O'aka", at!(oaka_gil), Kind::Float, LARGEST_FLOAT);
    /// How many Al Bhed Primers the party holds.
    PRIMER_COUNT = number("", at!(primer_count)).role(Role::Derived);
    /// How many of Jecht's Spheres were found, see `misc::spheres_found`.
    JECHT_SPHERE_COUNT = number("", at!(jecht_spheres_found)).role(Role::Derived);
    CACTUAR_STATUS = code("Status", at!(cactuar_status), tables::CACTUAR_QUEST_STATUS);
    CACTUAR_MISSIONS = number("Successful Missions", at!(cactuar_missions));
    YOJIMBO_COMPATIBILITY = number("Yojimbo Compatibility", at!(yojimbo_compatibility));
    /// The mode plus one, or 0 until he is answered. See `misc::set_yojimbo_answered`.
    YOJIMBO_ANSWER = number("Answer given to Yojimbo", at!(yojimbo_answer));
    YOJIMBO_MODE = code("Yojimbo Compatibility Mode", at!(yojimbo_mode), tables::YOJIMBO_MODES);

    // Totals.
    BATTLES_FOUGHT = up_to(99_999_999, "Battles Fought", at!(battles_fought)).game_goes_to(999_999_999);
    GIL = up_to(99_999_999, "Gil", at!(gil)).game_goes_to(999_999_999);
    TIDUS_OVERDRIVES = number("Tidus Overdrive Count", at!(tidus_overdrives));
    STEALS = number("Rikku's Successful Steals", at!(steals));
    BRIBES = number("Gil Spent on Bribes", at!(bribes));

    // Blitzball, for each of the 60 players or 6 teams.
    TEAM_SIZE = number("", at!(team_size)).role(Role::Derived);
    /// Techniques 1 to 30, then 31 to 60, in bits 1 to 30.
    TECHS_KNOWN = bits(at!(techs_known), TECH_BITS);
    /// Tech Finds.
    TECHS_FOUND = bits(at!(techs_found), TECH_BITS);
    TECHS_EQUIPPED = up_to(60, "", at!(techs_equipped));
    /// How many technique slots are open.
    TECH_SLOTS_OPEN = number("", at!(tech_slots_open)).role(Role::Derived);
    PLAYER_LEVEL = up_to(99, "Level", at!(player_level));
    ROSTERS = up_to(60, "", at!(rosters));
    /// Six teams, then the winners.
    BRACKET = code("", at!(bracket), tables::BLITZ_TEAMS);
    /// A league is ten games.
    LEAGUE_WINS = up_to(10, "Won", at!(league_wins));
    LEAGUE_LOSSES = up_to(10, "Lost", at!(league_losses));
    LEAGUE_ROUND = code("", at!(league_round), tables::BLITZ_LEAGUE_STATUS);
    TOURNAMENT_STATUS = code("", at!(tournament_status), tables::BLITZ_TOURNAMENT_STATUS);
    /// Lines drawn on the bracket for matches already won.
    BRACKET_MARKERS = number("", at!(bracket_markers)).role(Role::Derived);
    /// Follows from the total games won.
    BLITZ_RANK = number("", at!(blitz_rank)).role(Role::Derived);
    PLAYER_CONTRACT = number("Contract (games left)", at!(player_contract));
    /// Over every league and tournament.
    GAMES_WON = number("Games Won", at!(games_won));
    PLAYER_EXPERIENCE = up_to(9999, "Experience", at!(player_experience));
    PLAYER_LEAGUE_GOALS = number("League goals", at!(player_league_goals));
    PLAYER_TOURNAMENT_GOALS = number("Tournament goals", at!(player_tournament_goals));
    PLAYER_SALARY = number("Salary per game", at!(player_salary));
    /// Places 1 to 3 of the league, then of the tournament, then the top scorers.
    BLITZ_PRIZES = code("", at!(blitz_prizes), tables::BLITZ_PRIZES);

    // The sphere grid.
    NODE_TYPES = code("", at!(Node: kind), tables::SPHERE_GRID_NODES);
    /// Who activated the node, one bit for each party member.
    NODE_ACTIVATED = bits(at!(Node: activated), 0x7F);
    /// Who walked along the link, with the same bits.
    LINKS = bits(at!(links), 0x7F).role(Role::Derived);
    GRID_POSITIONS = up_to(859, "", at!(grid_positions));
    /// Which grid it is: bit 6 Standard, bit 7 Expert, neither Original. The rest of the byte is from the Config menu.
    GRID_VERSION = bits(at!(settings_2), 0b1100_0000).role(Role::Apart).shared();

    // The party and its items.
    AFFECTION = number("", at!(affection));
    PARTY_ORDER = code("", at!(party_order), tables::PARTY_MEMBERS);
    ITEM_CODES = code("", at!(item_codes), tables::ITEMS);
    ITEM_QUANTITIES = up_to(99, "", at!(item_quantities));

    // Equipment. Two-byte codes have their low byte first.
    /// A place in the owner's table of names, then 0x50 (0 for "-").
    GEAR_NAME = number("", at!(Gear: name));
    /// Bit 0 says so. The other bits aren't known.
    GEAR_OCCUPIED = number("", at!(Gear: occupied));
    /// The editor never writes it.
    GEAR_ITEM_KIND = number("", at!(Gear: item_kind));
    GEAR_OWNER = code("", at!(Gear: owner), tables::PARTY_MEMBERS);
    /// 0 weapon, 1 armor.
    GEAR_ARMOR = number("", at!(Gear: armor));
    GEAR_EQUIPPED_ON = code("", at!(Gear: equipped_on), tables::PARTY_MEMBERS);
    /// The editor never writes it.
    GEAR_ALWAYS_ZERO = number("", at!(Gear: zero_7));
    GEAR_FORMULA = code("", at!(Gear: formula), tables::DAMAGE_FORMULAS);
    GEAR_ATTACK_POWER = number("", at!(Gear: attack_power));
    GEAR_CRITICAL = number("", at!(Gear: critical));
    GEAR_CAPACITY = up_to(4, "", at!(Gear: capacity));
    GEAR_LOOK = code("", at!(Gear: look), tables::EQUIPMENT_APPEARANCE);
    GEAR_ABILITIES = code("", at!(Gear: abilities), tables::AUTO_ABILITIES);

    // Each character's numbers.
    BASE_HP = up_to(HP_CAP_BREAK, "Base HP", at!(Character: base_hp));
    BASE_MP = up_to(MP_CAP_BREAK, "Base MP", at!(Character: base_mp));
    STRENGTH = number("Strength", at!(Character: strength));
    DEFENSE = number("Defense", at!(Character: defense));
    MAGIC = number("Magic", at!(Character: magic));
    MAGIC_DEFENSE = number("Magic Defense", at!(Character: magic_defense));
    AGILITY = number("Agility", at!(Character: agility));
    LUCK = number("Luck", at!(Character: luck));
    EVASION = number("Evasion", at!(Character: evasion));
    ACCURACY = number("Accuracy", at!(Character: accuracy));
    TOTAL_AP = up_to(999_999_999, "Total AP Earned", at!(Character: total_ap));
    ABILITY_POINTS = up_to(999_999, "Ability Points", at!(Character: ability_points));
    CURRENT_HP = up_to(HP_CAP_BREAK, "Current HP", at!(Character: current_hp));
    CURRENT_MP = up_to(MP_CAP_BREAK, "Current MP", at!(Character: current_mp));
    /// With nodes and armor. The game works them out again when it loads a save.
    MAX_HP = up_to(HP_CAP_BREAK, "Max HP", at!(Character: max_hp)).role(Role::Derived);
    MAX_MP = up_to(MP_CAP_BREAK, "Max MP", at!(Character: max_mp)).role(Role::Derived);
    ACTIVATION = code("", at!(Character: activation), tables::ACTIVATION);
    /// The number of the weapon and of the armor among the equipment.
    WORN = number("", at!(Character: worn)).role(Role::Derived);
    /// Strength to Accuracy again, with everything added.
    STAT_TOTALS = number("", at!(Character: stat_totals)).role(Role::Derived);
    POISON_DAMAGE = number("Poison Damage %", at!(Character: poison_damage));
    OVERDRIVE_MODE = code("", at!(Character: overdrive_mode), tables::OVERDRIVE_MODES);
    OVERDRIVE_GAUGE = up_to(100, "Overdrive Gauge", at!(Character: overdrive_gauge));
    OVERDRIVE_GAUGE_MAX = number("Overdrive Gauge Max", at!(Character: overdrive_gauge_max));
    SPHERE_LEVEL = up_to(99, "Sphere Level", at!(Character: sphere_level));
    SPHERE_LEVELS_USED = number("Sphere Levels Used", at!(Character: sphere_levels_used));
    ABILITIES = field("", at!(Character: abilities), Kind::Flags(flags::CHARACTER_ABILITIES), 0);
    BATTLES_JOINED = up_to(999_999, "Battles Fought", at!(Character: battles_joined));
    ENEMIES_DEFEATED = up_to(999_999, "Enemies Defeated", at!(Character: enemies_defeated));
    KNOCKED_OUT = up_to(999_999, "Times Knocked Out", at!(Character: knocked_out));
    OVERDRIVES_CHARGED = up_to(999_999, "Overdrives Charged", at!(Character: overdrives_charged));
    /// By the number of the mode, unlike `flags::OVERDRIVE_MODE_COUNTERS`.
    MODE_COUNTERS = number("", at!(Character: mode_counters));
    MODES_LEARNED = field("", at!(Character: modes_learned), Kind::Flags(flags::OVERDRIVE_MODE_FLAGS), 0);
    /// For each aeon, among the bits for the commands they used in battle: the one for "Summon Aeon".
    SUMMONED_BEFORE = bits(SUMMON_AEON, 0b1).shared();
    /// With two more bytes about the name, see `misc`.
    NAMES = field("", at!(names), Kind::Text, 0);
}

/// The largest whole number up to which a 32-bit float holds each one exactly.
const LARGEST_FLOAT: u32 = 16_777_216;
/// Command 256, Summon Aeon, for each aeon: bit 0 of byte 32 of the 44 they have.
const SUMMON_AEON: At = At { offset: at!(moves_used).nth(crate::edit::FIRST_AEON).offset + 32, size: 1, rows: [(8, 44), (1, 0)] };
/// Bits 1 to 30. Bits 0 and 31 are not techniques.
const TECH_BITS: u32 = 0x7FFF_FFFE;
/// How many of each fiend were captured. The fiends of `monsters::ARENA` are the fields, because two of the numbers have none.
pub(crate) const CAPTURED: Field = up_to(monsters::MOST, "", at!(captured));

/// Every field.
pub fn fields() -> impl Iterator<Item = &'static Field> {
    FIELDS.iter().chain(monsters::ARENA.iter().flat_map(|g| g.fields).map(|f| &**f))
}

/// Every switch that is on its own, as its byte and bit. Those of the characters are in `ABILITIES` and `MODES_LEARNED`.
pub fn switches() -> impl Iterator<Item = (usize, usize)> {
    let one = flags::OVERDRIVES.iter().chain(flags::SPECIAL_ABILITIES).map(|f| (f.offset + f.bit / 8, f.bit % 8));
    let boxes = KEY_ITEMS.iter().chain(misc::GROUPS.iter().flat_map(|g| g.flags));
    one.chain(boxes.flat_map(|f| f.bits).map(|b| (b.offset, b.bit as usize))).chain(arena::switches())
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
