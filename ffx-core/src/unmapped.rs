//! The values in a save that no other part of the editor covers, with what is known about each.
//!
//! What the editor does cover comes from `schema`, so a field added there leaves this list by itself.
//! `NAMED` holds the values someone has an idea about. All the other bytes are listed without a name.
//!
//! Most names are from Karifean/FFXDataParser (MIT), which reads them from the game's scripts. Its offsets are 64
//! lower. The others come from comparing saves and other research; docs/DEVELOPMENT.md has the details.

use crate::chapter;
use crate::edit::{self, CHARACTERS, CHARACTER_COUNT};
use crate::flags::CHARACTER_STRIDE;
use crate::layout::{self, at, At, State, Switch, OMEGA_RUINS_CHESTS, OMEGA_RUINS_SWITCH};
use crate::monsters;
use crate::save::{Save, SAVE_LEN};
use crate::schema;
use crate::translate::{PerLanguage, tr};
use std::ops::Range;

/// How sure we are of what a value does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sure {
    /// The game's scripts or real saves show what it is for, but not what every number or bit means.
    Partly,
    Guess,
    Unknown,
}

impl Sure {
    pub fn name(self) -> &'static str {
        match self {
            Sure::Partly => tr("Partly understood"),
            Sure::Guess => tr("Guess"),
            Sure::Unknown => tr("Unknown"),
        }
    }
}

/// One value, of 1, 2 or 4 bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Value {
    pub offset: usize,
    pub size: usize,
    /// Its field in the struct, see `layout::path`.
    pub field: String,
    /// What it seems to be. Empty if nobody knows.
    pub name: String,
    /// More about it, or a hint for an unknown one. Can be empty.
    pub note: String,
    pub sure: Sure,
    /// Stored as a 32-bit float.
    pub float: bool,
    /// The bits another part of the editor covers. If there are any, only the others can be changed here.
    pub mapped: u32,
    /// Index into `GROUPS`.
    pub group: usize,
}

/// "697 (0x02B9)"
pub(crate) fn address(offset: usize) -> String {
    format!("{offset} (0x{offset:04X})")
}

impl Value {
    pub fn read(&self, save: &Save) -> u32 {
        save.uint(self.offset, self.size).unwrap_or(0)
    }

    /// Write the value. Bits that belong to another part of the editor keep what they have.
    pub fn write(&self, save: &mut Save, v: u32) -> Result<(), String> {
        let v = (v & !self.mapped) | (self.read(save) & self.mapped);
        save.set_uint(self.offset, self.size, v)
    }

    /// The highest number that fits.
    pub fn max(&self) -> u32 {
        u32::MAX >> (32 - 8 * self.size)
    }

    /// "697 (0x02B9)"
    pub fn address(&self) -> String {
        address(self.offset)
    }

    /// The name, or "Unknown value at 697 (0x02B9)".
    pub fn title(&self) -> String {
        let address = self.address();
        if self.name.is_empty() { tr!("Unknown value at {address}", address) } else { tr!("{name} at {address}", name = self.name, address) }
    }

    /// A number as this value shows it.
    pub fn text(&self, v: u32) -> String {
        if self.float { f32::from_bits(v).to_string() } else { format!("{v} (0x{v:0width$X})", width = 2 * self.size) }
    }
}

pub struct Group {
    pub title: &'static str,
    /// Where the unnamed bytes in it are. Empty for the groups of named values.
    unnamed: Range<usize>,
}

impl Group {
    /// Whether it holds the bytes nobody has a name for.
    pub fn is_unknown(&self) -> bool {
        !self.unnamed.is_empty()
    }
}

const fn named(title: &'static str) -> Group {
    Group { title, unnamed: 0..0 }
}

const fn unnamed(title: &'static str, unnamed: Range<usize>) -> Group {
    Group { title, unnamed }
}

const PLACES: usize = 0;
const QUESTS: usize = 1;
const LOCATION: usize = 2;
const TALK: usize = 3;
const MATCH: usize = 4;
const MONSTERS: usize = 5;
const PARTY: usize = 6;
const RECORDS: usize = 7;

/// One bit for each monster, by the number of its file.
const MET: At = at!(monsters_met);
const DEFEATED: At = at!(monsters_defeated);

const FIRST_CHARACTER: usize = edit::CHARACTERS_OFFSET;
const CHARACTERS_END: usize = FIRST_CHARACTER + CHARACTER_STRIDE * CHARACTER_COUNT;

pub static GROUPS: &[Group] = &[
    named("Places and treasure"),
    named("Side quests and minigames"),
    named("Location and load screen"),
    named("Battle talk"),
    named("Blitzball match"),
    named("Monsters"),
    named("Characters"),
    named("Records and settings"),
    unnamed("Header and location", 0..556),
    unnamed("Story and side quests", 556..chapter::FLAGS.end),
    unnamed("Blitzball", chapter::BLITZBALL),
    unnamed("Around the sphere grid", chapter::BLITZBALL.end..15692),
    unnamed("Settings, party and items", 15692..FIRST_CHARACTER),
    unnamed("Characters", FIRST_CHARACTER..CHARACTERS_END),
    unnamed("End of the save", CHARACTERS_END..SAVE_LEN),
];

/// A named value, or a row of `count` alike.
pub(crate) struct Named {
    group: usize,
    at: At,
    /// "#" stands for the number in the row, from 1.
    pub(crate) name: &'static str,
    pub(crate) note: &'static str,
    sure: Sure,
    float: bool,
}

const fn partly(group: usize, at: At, name: &'static str, note: &'static str) -> Named {
    Named { group, at, name, note, sure: Sure::Partly, float: false }
}

const fn guess(group: usize, at: At, name: &'static str, note: &'static str) -> Named {
    Named { sure: Sure::Guess, ..partly(group, at, name, note) }
}

const fn float(group: usize, at: At, name: &'static str) -> Named {
    Named { float: true, ..partly(group, at, name, "") }
}

const SWITCHES: &str = "Each bit is a switch. Which one does what isn't known.";
const CHESTS: &str = "Each bit is probably one chest. Which one isn't known.";
const MAP: &str = "Each bit is one square of the map, on when you have been there.";
const EXTRA_BIT: &str = "One of its bits is changed along with a checkbox elsewhere in the editor.";

pub(crate) static NAMED: &[Named] = &[
    partly(PLACES, at!(moonflow_1), "Moonflow, part 1", SWITCHES),
    partly(PLACES, at!(moonflow_2), "Moonflow, part 2", SWITCHES),
    partly(PLACES, at!(via_purifico_1), "Via Purifico, part 1", SWITCHES),
    partly(PLACES, at!(via_purifico_2), "Via Purifico, part 2", "Each bit is a switch. Bit 7 is a chest at Besaid Falls."),
    partly(PLACES, at!(moonflow_3), "Moonflow, part 3", SWITCHES),
    partly(PLACES, at!(mushroom_rock_road), "Mushroom Rock Road", SWITCHES),
    partly(PLACES, at!(calm_lands_treasure), "Calm Lands treasure", CHESTS),
    partly(PLACES, at!(bikanel_treasure), "Bikanel treasure, part #", CHESTS),
    partly(PLACES, at!(besaid_village_treasure), "Besaid Village treasure", CHESTS),
    partly(PLACES, at!(kilika_forest_treasure), "Kilika Forest treasure", CHESTS),
    partly(PLACES, at!(besaid_treasure), "Besaid treasure", CHESTS),
    partly(PLACES, at!(macalania_treasure), "Macalania treasure", CHESTS),
    partly(PLACES, at!(omega_ruins_1), "Omega Ruins, part 1", "Bits 3 to 7 are probably chests, and Reset Omega Ruins Treasure clears them. What bit 0 does isn't known."),
    partly(PLACES, at!(omega_ruins_2), "Omega Ruins, part 2", "Bits 0 and 1 are probably chests, and Reset Omega Ruins Treasure clears them."),
    partly(PLACES, at!(home), "Home", SWITCHES),
    partly(PLACES, at!(thunder_plains), "Thunder Plains", SWITCHES),
    partly(PLACES, at!(airship_visited), "Places visited by airship", SWITCHES),
    partly(PLACES, at!(airship_destinations_1), "Airship destinations, part 1", "Probably bit 4 is Besaid Ruins 1, 5 Mushroom Rock, 6 Besaid Ruins 2, 7 Besaid Falls."),
    partly(PLACES, at!(airship_destinations_2), "Airship destinations, part 2", "Probably bit 0 is Mi'ihen Ruins, 1 Battle Site, 2 Sanubia Sands."),
    partly(PLACES, at!(after_djose_fayth), "Between the talk with Djose's fayth and boarding the airship", "0 or 1."),

    partly(QUESTS, at!(riding_chocobo), "Riding a chocobo", SWITCHES),
    partly(QUESTS, at!(rusty_sword_1), "Rusty Sword, part 1", EXTRA_BIT),
    partly(QUESTS, at!(calm_lands_quests), "Calm Lands quests", SWITCHES),
    partly(QUESTS, at!(rusty_sword_2), "Rusty Sword, part 2, and Catcher Chocobo", EXTRA_BIT),
    partly(QUESTS, at!(celestial_mirror_story), "Celestial Mirror", "Ticking the Celestial Mirror sets bits 2 to 4."),
    partly(QUESTS, at!(belgemine_fights), "Fights with Belgemine", SWITCHES),
    partly(QUESTS, at!(yojimbo_answer), "Answer given when hiring Yojimbo", ""),
    partly(QUESTS, at!(monster_arena_unlocked), "Unlocking the Monster Arena", SWITCHES),
    partly(QUESTS, at!(arena_last_conquests), "Monster Arena, last Species Conquests", "Bits 1 to 3 are creations. The arena's script never uses the others."),
    guess(QUESTS, at!(after_arena_originals), "After the Monster Arena's Original Creations, part #", "The arena's script doesn't use it."),
    guess(QUESTS, at!(catcher_2), "Second Catcher Chocobo switch", EXTRA_BIT),
    partly(QUESTS, at!(sandragoras_1), "Sandragoras on Bikanel, part 1", "Reset Bikanel Island Sandragoras clears bits 0 and 1."),
    partly(QUESTS, at!(sandragoras_2), "Sandragoras on Bikanel, part 2", "Reset Bikanel Island Sandragoras sets it to 0."),
    partly(QUESTS, at!(energy_blast), "Energy Blast", "Progress towards Valefor's second overdrive."),
    partly(QUESTS, at!(remiem_temple), "Remiem Temple", SWITCHES),
    guess(QUESTS, at!(besaid_villager_talk), "How far the talk with a Besaid villager is, part #", "Fix Dark Valefor Glitch writes this."),
    partly(QUESTS, at!(skip_jecht_intro), "Skip the Jecht intro scenes", "Left over from the developers. 0 or 1."),
    guess(QUESTS, at!(geosgaeno_2), "Second Geosgaeno switch", EXTRA_BIT),
    partly(QUESTS, at!(lightning_prizes), "Lightning dodging prizes", "Get all prizes under Lightning Dodging changes bits 1 to 3."),
    partly(QUESTS, at!(wakka_blitzball_power), "Wakka's blitzball power", ""),
    partly(QUESTS, at!(blitzball_movement), "Blitzball movement", "0 is Auto, 1 is Manual A, 2 is Manual B."),
    partly(QUESTS, at!(oaka_prices), "Prices chosen for O'aka in Macalania", ""),
    partly(QUESTS, at!(belgemine_knows_you), "How well Belgemine knows you", ""),
    partly(QUESTS, at!(remiem_aeons_beaten), "Aeons beaten at Remiem Temple", ""),
    partly(QUESTS, at!(save_sphere_tips), "Save sphere tips", "Only bits 0 to 2 are known."),
    partly(QUESTS, at!(celestial_weapons_found), "Celestial weapons found", "The game's scripts never use bit 7."),
    float(QUESTS, at!(chocobo_x), "Calm Lands chocobo, X position"),
    float(QUESTS, at!(chocobo_y), "Calm Lands chocobo, Y position"),
    float(QUESTS, at!(chocobo_z), "Calm Lands chocobo, Z position"),
    float(QUESTS, at!(chocobo_direction), "Calm Lands chocobo, direction"),
    partly(QUESTS, at!(anima_seals), "Seals for Anima", SWITCHES),
    partly(QUESTS, at!(celestial_crests), "Celestial weapons with the crest", "The game's scripts never use bit 7."),
    partly(QUESTS, at!(celestial_sigils), "Celestial weapons with crest and sigil", "The game's scripts never use bit 7."),
    partly(QUESTS, at!(butterfly_fight), "Fight started by a red butterfly", "0 or 1."),
    partly(QUESTS, at!(optional_aeons), "Optional aeons", "What bit 3 does isn't known. It is set along with Yojimbo's."),
    partly(QUESTS, at!(jecht_spheres_1), "Jecht's Spheres found, part 1", "Probably bit 0 is Besaid, 2 Moonflow, 3 Mi'ihen, 5 S.S. Liki."),
    guess(QUESTS, at!(jecht_spheres_2), "Jecht's Spheres found, part 2", "Probably bit 0 is Mushroom Rock Road."),
    guess(QUESTS, at!(jecht_spheres_3), "Jecht's Spheres found, part 3", "0 in every save checked."),
    partly(QUESTS, at!(aeon_key_items), "Key items that strengthen aeons", "Bit 0 is Summoner's Soul, 1 Aeon's Soul. The key items have their own bits too."),
    partly(QUESTS, at!(primer_help_seen), "Al Bhed Primer instructions seen", "0 or 1."),
    partly(QUESTS, at!(remiem_race_treasure), "Remiem race treasure", "Bit 1 is changed along with the two mirrors."),
    partly(QUESTS, at!(dark_valefor), "Dark Valefor", SWITCHES),
    partly(QUESTS, at!(dark_ifrit), "Dark Ifrit", SWITCHES),
    partly(QUESTS, at!(dark_ixion), "Dark Ixion", SWITCHES),
    partly(QUESTS, at!(dark_shiva), "Dark Shiva", SWITCHES),
    partly(QUESTS, at!(dark_bahamut), "Dark Bahamut", SWITCHES),
    partly(QUESTS, at!(dark_yojimbo), "Dark Yojimbo", SWITCHES),
    partly(QUESTS, at!(dark_anima), "Dark Anima", SWITCHES),
    partly(QUESTS, at!(dark_magus_sisters), "Dark Magus Sisters", SWITCHES),
    partly(QUESTS, at!(penance), "Unlocking Penance", ""),

    partly(LOCATION, at!(place_name), "Place name on the load screen", ""),
    guess(LOCATION, at!(load_screen), "Load screen", ""),
    partly(LOCATION, at!(room_copy_2), "Room, second copy", ""),
    guess(LOCATION, at!(room_before_copy), "Room before this one, second copy", ""),
    guess(LOCATION, at!(map_room_copy), "Room's number on the area map, second copy", ""),
    guess(LOCATION, at!(map_room_before_copy), "Room before this one on the area map, second copy", ""),
    partly(LOCATION, at!(place_name_copy), "Place name, second copy", ""),
    partly(LOCATION, at!(room_copy_3), "Room, third copy", ""),
    guess(LOCATION, at!(room_before), "Room before this one", ""),
    guess(LOCATION, at!(map_room), "Room's number on the area map", ""),
    guess(LOCATION, at!(map_room_before), "Room before this one on the area map", ""),
    guess(LOCATION, at!(opening_played), "Set by the opening", "0 in a new game, 7 once the story is at Baaj Temple."),
    partly(LOCATION, at!(save_sphere_room), "Room of the last save sphere used", ""),
    partly(LOCATION, at!(save_sphere_entrance), "Entrance of the last save sphere used", ""),
    partly(LOCATION, at!(airship_place), "Where the airship is", "Set from the last save sphere used."),
    partly(LOCATION, at!(battle_notes), "Notes about a battle", "Used for several fights, such as Evrae Altana's HP."),
    partly(LOCATION, at!(music_after_resting), "Music to go back to after resting", ""),

    guess(TALK, at!(battle_lines), "Battle lines heard, part #", SWITCHES),
    guess(TALK, at!(talk_tidus), "How much Tidus talks in battle", ""),
    guess(TALK, at!(talk_wakka), "How much Wakka talks in battle", ""),
    guess(TALK, at!(talk_yuna), "How much Yuna talks in battle", ""),
    guess(TALK, at!(talk_lulu), "How much Lulu talks in battle", ""),
    guess(TALK, at!(talk_rikku), "How much Rikku talks in battle", ""),
    guess(TALK, at!(talk_auron), "How much Auron talks in battle", ""),
    guess(TALK, at!(talk_kimahri), "How much Kimahri talks in battle", "Seems to be unused."),

    guess(MATCH, at!(techs_learning_1), "Techniques 1 to 30 being learned, player #", ""),
    guess(MATCH, at!(techs_learning_2), "Techniques 31 to 60 being learned, player #", ""),
    partly(MATCH, at!(match_experience), "Experience to add after the match, player #", ""),
    partly(MATCH, at!(aurochs_score), "Aurochs' score", ""),
    partly(MATCH, at!(opponent_score), "Opponent's score", ""),
    partly(MATCH, at!(second_half), "Second half", "0 or 1."),
    partly(MATCH, at!(marked_players), "Marked player #", ""),
    partly(MATCH, at!(opponent), "Opponent", "Teams: 0 Goers, 1 Beasts, 2 Psyches, 3 Fangs, 4 Glories, 5 Aurochs."),
    partly(MATCH, at!(league_teams), "League line-up, team #", ""),
    partly(MATCH, at!(current_matches), "Current matches, team #", "In pairs."),
    partly(MATCH, at!(aurochs_match), "Which match is the Aurochs'", ""),
    partly(MATCH, at!(kind_of_game), "Kind of game", "0 league, 1 tournament, 2 exhibition, 3 tutorial, 4 team data, 5 cancel, 6 reset data."),
    partly(MATCH, at!(goals_in_match), "Goals in the match", ""),
    partly(MATCH, at!(goal_scorers), "Goal #, who scored", ""),
    partly(MATCH, at!(aurochs_on_left), "Aurochs listed on the left", "0 or 1."),
    partly(MATCH, at!(goal_times), "Goal #, when", ""),

    guess(MONSTERS, at!(captured).nth(43), "Captured monster without a name", "No fiend has this number, but Inside Sin's creation needs it. The game sets it to 10 when the arena reopens."),
    partly(MONSTERS, at!(captured).nth(59), "Captured Piranha", "Nobody can catch one, but Besaid's creation needs it. The game sets it to 10 when the arena reopens."),
    partly(MONSTERS, at!(monsters_met), "Monsters met, part #", "One bit for each kind of monster."),
    partly(MONSTERS, at!(monsters_defeated), "Monsters defeated, part #", "One bit for each kind of monster."),

    guess(RECORDS, at!(soundtrack), "Soundtrack", "Probably 0 is arranged and 1 is original."),
    guess(RECORDS, at!(affection_of_seymour), "Affection of Seymour", "0 in every save checked."),
    partly(RECORDS, at!(affection_rooms), "Rooms where affection was gained, part #", "One bit for each room, counted from room 0."),
    partly(RECORDS, at!(explored_sea_of_sorrow), "Explored part of the map, Sea of Sorrow, part #", MAP),
    guess(RECORDS, at!(explored_dying_dreams), "Explored part of the map, City of Dying Dreams, part #", MAP),
    partly(RECORDS, at!(explored_omega_ruins), "Explored part of the map, Omega Ruins, part #", MAP),
    partly(RECORDS, at!(settings_1), "Settings, part 1", "Bit 2 is the controller setting, 3 hiragana."),
    guess(RECORDS, at!(settings_2), "Settings, part 2", "Bit 0 is voices. Bit 3 is probably the aeon animations, full when set. Bit 5 is the PS2 hard disk."),
    partly(RECORDS, at!(random_seed), "Random seed", ""),
    partly(RECORDS, at!(help_shown), "Help messages shown, part #", "One bit for each message. Which one isn't known."),
    partly(RECORDS, at!(help_shown_after_arena), "Help messages shown, after the Monster Arena's, part #", "One bit for each message. Which one isn't known."),
    guess(RECORDS, at!(items_ever_held), "Items ever obtained, part #", "One bit for each item number. Some items you own can be missing."),
    guess(RECORDS, at!(items_ever_used), "Items ever used, part #", "One bit for each item number."),
    partly(RECORDS, at!(moves_used), "Moves used, part #", "11 parts for each character, in the order of the characters. One bit for each move."),
];

/// Named values that every character has.
pub(crate) static PER_CHARACTER: &[Named] = &[
    guess(PARTY, at!(Character: name_in_list), "Place in a list of names", "Where the original name starts in a list of all names, one after the other."),
    partly(PARTY, at!(Character: worn_effects_1), "Effects of worn abilities, part 1", "The game works it out again. Bit 0 is Sensor."),
    partly(PARTY, at!(Character: worn_effects_2), "Effects of worn abilities, part 2", "The game works it out again. Bit 3 is Auto-Med, 4 Auto-Phoenix, 5 Piercing."),
    partly(PARTY, at!(Character: worn_effects_3), "Effects of worn abilities, part 3", "The game works it out again. Bits 1 and 5 are Triple Overdrive and Triple AP."),
];

/// Every value the rest of the editor doesn't cover, in order of address. No two overlap.
pub fn values() -> &'static [Value] {
    // The names and notes are in the user's language.
    static VALUES: PerLanguage<Vec<Value>> = PerLanguage::new();
    VALUES.get(build)
}

/// The name of a bit without a checkbox, if it has one.
pub fn switch(offset: usize, bit: usize) -> Option<&'static Switch> {
    OMEGA_RUINS_CHESTS.iter().chain([&OMEGA_RUINS_SWITCH]).find(|s| (s.offset, s.bit) == (offset, bit))
}

/// The value a byte belongs to, or `None` if the editor covers all of that byte.
pub fn at(offset: usize) -> Option<&'static Value> {
    let i = values().partition_point(|v| v.offset + v.size <= offset);
    values().get(i).filter(|v| v.offset <= offset)
}

fn build() -> Vec<Value> {
    let mapped = schema::covered();
    let mask = |offset: usize, size: usize| (0..size).fold(0u32, |m, i| m | (mapped[offset + i] as u32) << (8 * i));

    let mut all = vec![];
    let mut taken = vec![false; SAVE_LEN];
    let mut add = |n: &Named, offset: usize, name: String| {
        taken[offset..offset + n.at.size].fill(true);
        all.push(Value { offset, size: n.at.size, field: layout::path(offset), name, note: tr(n.note).into(), sure: n.sure, float: n.float, mapped: mask(offset, n.at.size), group: n.group });
    };
    for n in NAMED {
        for (i, offset) in n.at.offsets().enumerate() {
            let name = tr(n.name).replace('#', &(i + 1).to_string());
            add(n, offset, name);
        }
    }
    for n in PER_CHARACTER {
        for (offset, who) in n.at.offsets().zip(CHARACTERS) {
            add(n, offset, tr!("{who}: {name}", who = tr(who), name = tr(n.name)));
        }
    }

    for v in &mut all {
        let list = [MET, DEFEATED].map(|at| at.offset).into_iter().find(|start| (*start..start + 64).contains(&v.offset));
        if let Some(start) = list {
            v.note = match monsters::names_of_bits(v.offset - start) {
                names if names.is_empty() => tr("No monster has these numbers.").into(),
                names => tr!("Bits: {names}.", names),
            };
        }
    }

    let story = chapter::first_changes();
    let zero: Vec<Range<usize>> = layout::parts().into_iter().filter(|p| p.state == State::AlwaysZero).map(|p| p.offset..p.offset + p.size).collect();
    for (group, g) in GROUPS.iter().enumerate() {
        for offset in g.unnamed.clone().filter(|&o| !taken[o] && mapped[o] != 0xFF) {
            let note = match &story[offset] {
                _ if (FIRST_CHARACTER..CHARACTERS_END).contains(&offset) => {
                    let at = offset - FIRST_CHARACTER;
                    tr!("Belongs to {who}, byte {n} of {all}.", who = tr(CHARACTERS[at / CHARACTER_STRIDE]), n = at % CHARACTER_STRIDE, all = CHARACTER_STRIDE)
                }
                Some((1, _)) => tr("Changes with the story, or is set from the start.").into(),
                Some((chapter, place)) => tr!("Changes with the story, first at chapter {chapter} ({place}).", chapter, place),
                None if zero.iter().any(|z| z.contains(&offset)) => tr("0 in every save checked.").into(),
                None => String::new(),
            };
            all.push(Value { offset, size: 1, field: layout::path(offset), name: String::new(), note, sure: Sure::Unknown, float: false, mapped: mask(offset, 1), group });
        }
    }
    all.sort_by_key(|v| v.offset);
    all
}

#[cfg(test)]
#[path = "../tests/unit/unmapped.rs"]
mod tests;
