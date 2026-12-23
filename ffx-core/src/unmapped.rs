//! The values in a save that no other part of the editor covers, with what is known about each.
//!
//! What the editor does cover comes from `changes::mapped_bits`, so a field added to the editor leaves this
//! list by itself. `NAMED` holds the values someone has an idea about. All the other bytes are listed without a
//! name.
//!
//! Most names are from Karifean/FFXDataParser (MIT), which reads them from the game's scripts. Its offsets are 64
//! lower. The others come from comparing saves and other research; docs/DEVELOPMENT.md has the details.

use crate::actions;
use crate::bits::RUSTY_SWORD_FLAGS;
use crate::blitzball;
use crate::changes;
use crate::chapter;
use crate::edit::{self, CHARACTERS, CHARACTER_COUNT};
use crate::equipment;
use crate::flags::CHARACTER_STRIDE;
use crate::language;
use crate::misc::{NAMES_OFFSET, NAME_SLOT};
use crate::monsters;
use crate::save::{Save, CRC_FIELD_A, CRC_FIELD_B, KEY, KEY_OFFSET, MARKER_OFFSET, SAVE_LEN};
use crate::sphere;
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
        format!("{} (0x{:04X})", self.offset, self.offset)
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
const MET: usize = 17484;
const DEFEATED: usize = 17548;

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
    offset: usize,
    size: usize,
    count: usize,
    /// "#" stands for the number in the row, from 1.
    pub(crate) name: &'static str,
    pub(crate) note: &'static str,
    sure: Sure,
    float: bool,
}

const fn partly(group: usize, offset: usize, size: usize, name: &'static str, note: &'static str) -> Named {
    Named { group, offset, size, count: 1, name, note, sure: Sure::Partly, float: false }
}

const fn guess(group: usize, offset: usize, size: usize, name: &'static str, note: &'static str) -> Named {
    Named { sure: Sure::Guess, ..partly(group, offset, size, name, note) }
}

const fn float(group: usize, offset: usize, name: &'static str) -> Named {
    Named { float: true, ..partly(group, offset, 4, name, "") }
}

impl Named {
    const fn times(self, count: usize) -> Named {
        Named { count, ..self }
    }
}

const SWITCHES: &str = "Each bit is a switch. Which one does what isn't known.";
const CHESTS: &str = "Each bit is probably one chest. Which one isn't known.";
const MAP: &str = "Each bit is one square of the map, on when you have been there.";
const EXTRA_BIT: &str = "One of its bits is changed along with a checkbox elsewhere in the editor.";

pub(crate) static NAMED: &[Named] = &[
    partly(PLACES, 559, 1, "Moonflow, part 1", SWITCHES),
    partly(PLACES, 560, 1, "Moonflow, part 2", SWITCHES),
    partly(PLACES, 561, 1, "Via Purifico, part 1", SWITCHES),
    partly(PLACES, 562, 1, "Via Purifico, part 2", "Each bit is a switch. Bit 7 is a chest at Besaid Falls."),
    partly(PLACES, 563, 1, "Moonflow, part 3", SWITCHES),
    partly(PLACES, 702, 1, "Mushroom Rock Road", SWITCHES),
    partly(PLACES, 705, 1, "Calm Lands treasure", CHESTS),
    partly(PLACES, 762, 1, "Bikanel treasure, part #", CHESTS).times(3),
    partly(PLACES, 833, 1, "Besaid Village treasure", CHESTS),
    partly(PLACES, 1004, 1, "Kilika Forest treasure", CHESTS),
    partly(PLACES, 1009, 1, "Besaid treasure", CHESTS),
    partly(PLACES, 1017, 1, "Macalania treasure", CHESTS),
    partly(PLACES, actions::OMEGA_TREASURE, 1, "Omega Ruins, part 1", "Reset Omega Ruins Treasure clears bits 3 to 7."),
    partly(PLACES, actions::OMEGA_TREASURE + 1, 1, "Omega Ruins, part 2", "Reset Omega Ruins Treasure clears bits 0 and 1."),
    partly(PLACES, 1024, 1, "Home", SWITCHES),
    partly(PLACES, 1073, 1, "Thunder Plains", SWITCHES),
    partly(PLACES, 1169, 1, "Places visited by airship", SWITCHES),
    partly(PLACES, actions::AIRSHIP_DESTINATIONS, 1, "Airship destinations, part 1", "Probably bit 4 is Besaid Ruins 1, 5 Mushroom Rock, 6 Besaid Ruins 2, 7 Besaid Falls."),
    partly(PLACES, actions::AIRSHIP_DESTINATIONS + 1, 1, "Airship destinations, part 2", "Probably bit 0 is Mi'ihen Ruins, 1 Battle Site, 2 Sanubia Sands."),
    partly(PLACES, 3268, 1, "Between the talk with Djose's fayth and boarding the airship", "0 or 1."),

    partly(QUESTS, 684, 1, "Riding a chocobo", SWITCHES),
    partly(QUESTS, RUSTY_SWORD_FLAGS[0].offset, 1, "Rusty Sword, part 1", EXTRA_BIT),
    partly(QUESTS, 697, 1, "Calm Lands quests", SWITCHES),
    partly(QUESTS, RUSTY_SWORD_FLAGS[1].offset, 1, "Rusty Sword, part 2, and Catcher Chocobo", EXTRA_BIT),
    partly(QUESTS, 710, 1, "Celestial Mirror", "Ticking the Celestial Mirror sets bits 2 to 4."),
    partly(QUESTS, 711, 1, "Fights with Belgemine", SWITCHES),
    partly(QUESTS, 712, 1, "Answer given when hiring Yojimbo", ""),
    partly(QUESTS, 715, 1, "Unlocking the Monster Arena", SWITCHES),
    partly(QUESTS, 716, 1, "Monster Arena, Area and Species Conquest, part #", SWITCHES).times(4),
    partly(QUESTS, 720, 1, "Monster Arena, Original Creations, part #", SWITCHES).times(4),
    guess(QUESTS, 741, 1, "Second Catcher Chocobo switch", EXTRA_BIT),
    partly(QUESTS, actions::SANDRAGORAS, 1, "Sandragoras on Bikanel, part 1", "Reset Bikanel Island Sandragoras clears bits 0 and 1."),
    partly(QUESTS, actions::SANDRAGORAS + 1, 1, "Sandragoras on Bikanel, part 2", "Reset Bikanel Island Sandragoras sets it to 0."),
    partly(QUESTS, 816, 1, "Energy Blast", "Progress towards Valefor's second overdrive."),
    partly(QUESTS, 832, 1, "Remiem Temple", SWITCHES),
    guess(QUESTS, actions::DARK_VALEFOR_GLITCH, 1, "How far the talk with a Besaid villager is, part #", "Fix Dark Valefor Glitch writes this.").times(actions::DARK_VALEFOR_FIX.len()),
    partly(QUESTS, actions::THEATER_SPHERES[0], 1, "Music spheres owned", "Get All Luca Theater Spheres writes 71."),
    partly(QUESTS, actions::THEATER_SPHERES[1], 1, "Movie spheres owned", "Get All Luca Theater Spheres writes 50."),
    guess(QUESTS, actions::THEATER_SPHERES[2], 1, "Music spheres owned, second copy", "Get All Luca Theater Spheres writes 71."),
    guess(QUESTS, actions::THEATER_SPHERES[3], 1, "Movie spheres owned, second copy", "Get All Luca Theater Spheres writes 50."),
    partly(QUESTS, 959, 1, "Skip the Jecht intro scenes", "Left over from the developers. 0 or 1."),
    guess(QUESTS, 961, 1, "Second Geosgaeno switch", EXTRA_BIT),
    partly(QUESTS, actions::LIGHTNING_PRIZES[0], 1, "Lightning dodging prizes", "Get All Lightning Dodging Prizes changes bits 1 to 3."),
    partly(QUESTS, 1144, 1, "Wakka's blitzball power", ""),
    partly(QUESTS, 1152, 1, "Blitzball movement", "0 is Auto, 1 is Manual A, 2 is Manual B."),
    partly(QUESTS, 3172, 1, "Prices chosen for O'aka in Macalania", ""),
    partly(QUESTS, 3177, 1, "How well Belgemine knows you", ""),
    partly(QUESTS, 3184, 1, "Aeons beaten at Remiem Temple", ""),
    partly(QUESTS, 3190, 1, "Save sphere tips", "Only bits 0 to 2 are known."),
    partly(QUESTS, 3193, 1, "Celestial weapons found", "Probably bits 2, 3, 5 and 6 are Auron, Wakka, Lulu and Rikku, in an unknown order."),
    float(QUESTS, 3196, "Calm Lands chocobo, X position"),
    float(QUESTS, 3200, "Calm Lands chocobo, Y position"),
    float(QUESTS, 3204, "Calm Lands chocobo, Z position"),
    float(QUESTS, 3208, "Calm Lands chocobo, direction"),
    partly(QUESTS, 3228, 1, "Seals for Anima", SWITCHES),
    partly(QUESTS, 3244, 1, "Celestial weapons with the crest", "Probably bit 2 is Auron, 4 Wakka, 5 Lulu, 6 Rikku."),
    partly(QUESTS, 3245, 1, "Celestial weapons with crest and sigil", "Probably bit 2 is Auron, 3 Kimahri, 4 Wakka, 5 Lulu, 6 Rikku."),
    partly(QUESTS, 3247, 1, "Fight started by a red butterfly", "0 or 1."),
    partly(QUESTS, 3259, 1, "Optional aeons", "What bit 3 does isn't known. It is set along with Yojimbo's."),
    partly(QUESTS, 3260, 1, "Jecht's Spheres found, part 1", "Probably bit 0 is Besaid, 2 Moonflow, 3 Mi'ihen, 5 S.S. Liki."),
    guess(QUESTS, 3261, 1, "Jecht's Spheres found, part 2", "Probably bit 0 is Mushroom Rock Road."),
    guess(QUESTS, 3262, 1, "Jecht's Spheres found, part 3", "0 in every save checked."),
    partly(QUESTS, 3264, 1, "Key items that strengthen aeons", "Bit 0 is Summoner's Soul, 1 Aeon's Soul. The key items have their own bits too."),
    partly(QUESTS, 3270, 1, "Al Bhed Primer instructions seen", "0 or 1."),
    partly(QUESTS, 3271, 1, "Remiem race treasure", "Bit 1 is changed along with the two mirrors."),
    partly(QUESTS, 3273, 1, "Dark Valefor", SWITCHES),
    partly(QUESTS, 3274, 1, "Dark Ifrit", SWITCHES),
    partly(QUESTS, 3275, 1, "Dark Ixion", SWITCHES),
    partly(QUESTS, 3276, 1, "Dark Shiva", SWITCHES),
    partly(QUESTS, 3277, 1, "Dark Bahamut", SWITCHES),
    partly(QUESTS, 3278, 1, "Dark Yojimbo", SWITCHES),
    partly(QUESTS, 3279, 1, "Dark Anima", SWITCHES),
    partly(QUESTS, 3280, 1, "Dark Magus Sisters", SWITCHES),
    partly(QUESTS, 3281, 1, "Unlocking Penance", ""),

    partly(LOCATION, chapter::PLACE_NAMES[0], 2, "Place name on the load screen", ""),
    guess(LOCATION, 30, 1, "Load screen", ""),
    partly(LOCATION, chapter::ROOMS[1], 2, "Room, second copy", ""),
    guess(LOCATION, chapter::ROOMS_BEFORE[1], 2, "Room before this one, second copy", ""),
    guess(LOCATION, chapter::MAP_ROOMS[1], 2, "Room's number on the area map, second copy", ""),
    guess(LOCATION, chapter::MAP_ROOMS_BEFORE[1], 2, "Room before this one on the area map, second copy", ""),
    partly(LOCATION, chapter::PLACE_NAMES[1], 2, "Place name, second copy", ""),
    partly(LOCATION, chapter::ROOMS[2], 2, "Room, third copy", ""),
    guess(LOCATION, chapter::ROOMS_BEFORE[0], 2, "Room before this one", ""),
    guess(LOCATION, chapter::MAP_ROOMS[0], 2, "Room's number on the area map", ""),
    guess(LOCATION, chapter::MAP_ROOMS_BEFORE[0], 2, "Room before this one on the area map", ""),
    guess(LOCATION, chapter::OPENING_PLAYED, 1, "Set by the opening", "0 in a new game, 7 once the story is at Baaj Temple."),
    partly(LOCATION, 3220, 2, "Room of the last save sphere used", ""),
    partly(LOCATION, 3224, 1, "Entrance of the last save sphere used", ""),
    partly(LOCATION, 3232, 4, "Where the airship is", "Set from the last save sphere used."),
    partly(LOCATION, 3240, 4, "Notes about a battle", "Used for several fights, such as Evrae Altana's HP."),
    partly(LOCATION, 3248, 4, "Music to go back to after resting", ""),

    guess(TALK, 3351, 1, "Battle lines heard, part #", SWITCHES).times(120),
    guess(TALK, 3471, 1, "How much Tidus talks in battle", ""),
    guess(TALK, 3472, 1, "How much Wakka talks in battle", ""),
    guess(TALK, 3473, 1, "How much Yuna talks in battle", ""),
    guess(TALK, 3474, 1, "How much Lulu talks in battle", ""),
    guess(TALK, 3475, 1, "How much Rikku talks in battle", ""),
    guess(TALK, 3476, 1, "How much Auron talks in battle", ""),
    guess(TALK, 3477, 1, "How much Kimahri talks in battle", "Seems to be unused."),

    guess(MATCH, 5132, 4, "Techniques 1 to 30 being learned, player #", "").times(16),
    guess(MATCH, 5196, 4, "Techniques 31 to 60 being learned, player #", "").times(16),
    partly(MATCH, 5686, 1, "Experience to add after the match, player #", "").times(16),
    partly(MATCH, 5758, 1, "Aurochs' score", ""),
    partly(MATCH, 5759, 1, "Opponent's score", ""),
    partly(MATCH, 5760, 1, "Second half", "0 or 1."),
    partly(MATCH, 5761, 1, "Marked player #", "").times(16),
    partly(MATCH, 5777, 1, "Opponent", "Teams: 0 Goers, 1 Beasts, 2 Psyches, 3 Fangs, 4 Glories, 5 Aurochs."),
    partly(MATCH, blitzball::LEAGUE_TEAMS, 1, "League line-up, team #", "").times(6),
    partly(MATCH, 5811, 1, "Current matches, team #", "In pairs.").times(6),
    partly(MATCH, 5817, 1, "Which match is the Aurochs'", ""),
    partly(MATCH, 5818, 1, "Kind of game", "0 league, 1 tournament, 2 exhibition, 3 tutorial, 4 team data, 5 cancel, 6 reset data."),
    partly(MATCH, 5857, 1, "Goals in the match", ""),
    partly(MATCH, 5858, 1, "Goal #, who scored", "").times(100),
    partly(MATCH, 5972, 1, "Aurochs listed on the left", "0 or 1."),
    partly(MATCH, 6156, 2, "Goal #, when", "").times(100),

    guess(MONSTERS, monsters::CAPTURED + 43, 1, "Captured monster without a name", "The finished game has no fiend with this number."),
    partly(MONSTERS, monsters::CAPTURED + 59, 1, "Captured Piranha", "The Monster Arena doesn't list it."),
    partly(MONSTERS, MET, 1, "Monsters met, part #", "One bit for each kind of monster.").times(64),
    partly(MONSTERS, DEFEATED, 1, "Monsters defeated, part #", "One bit for each kind of monster.").times(64),

    guess(RECORDS, 1580, 1, "Soundtrack", "Probably 0 is arranged and 1 is original."),
    guess(RECORDS, 136, 4, "Affection of Seymour", "0 in every save checked."),
    partly(RECORDS, 140, 1, "Rooms where affection was gained, part #", "One bit for each room, counted from room 0.").times(80),
    partly(RECORDS, 13644, 1, "Explored part of the map, Sea of Sorrow, part #", MAP).times(512),
    guess(RECORDS, 14156, 1, "Explored part of the map, City of Dying Dreams, part #", MAP).times(512),
    partly(RECORDS, 14668, 1, "Explored part of the map, Omega Ruins, part #", MAP).times(1024),
    partly(RECORDS, 15692, 1, "Settings, part 1", "Bit 2 is the controller setting, 3 hiragana."),
    guess(RECORDS, 15693, 1, "Settings, part 2", "Bit 0 is voices. Bit 3 is probably the aeon animations, full when set. Bit 5 is the PS2 hard disk."),
    partly(RECORDS, 15756, 4, "Random seed", ""),
    partly(RECORDS, 15884, 1, "Help messages shown, part #", "One bit for each message. Which one isn't known.").times(256),
    guess(RECORDS, 16908, 1, "Items ever obtained, part #", "One bit for each item number. Some items you own can be missing.").times(32),
    guess(RECORDS, 16940, 1, "Items ever used, part #", "One bit for each item number.").times(32),
    partly(RECORDS, 24692, 4, "Moves used, part #", "11 parts for each character, in the order of the characters. One bit for each move.").times(198),
];

/// Named values that every character has, with Tidus's offset.
pub(crate) static PER_CHARACTER: &[Named] = &[
    partly(PARTY, 22102, 1, "Effects of worn abilities, part 1", "The game works it out again. Bit 0 is Sensor."),
    partly(PARTY, 22103, 1, "Effects of worn abilities, part 2", "The game works it out again. Bit 3 is Auto-Med, 4 Auto-Phoenix, 5 Piercing."),
    partly(PARTY, 22104, 1, "Effects of worn abilities, part 3", "The game works it out again. Bits 1 and 5 are Triple Overdrive and Triple AP."),
];

/// Bytes that aren't listed although a bit or more of them belongs to no field. The editor or the game keeps them
/// in step with something else, or they are padding inside a list the editor covers.
const MANAGED: &[Range<usize>] = &[
    CRC_FIELD_A..CRC_FIELD_A + 2,
    CRC_FIELD_B..CRC_FIELD_B + 2,
    KEY_OFFSET..KEY_OFFSET + KEY.len(),
    MARKER_OFFSET..MARKER_OFFSET + 1,
    language::LANGUAGE_OFFSET..language::LANGUAGE_OFFSET + 1,
    language::ENGLISH_OPTION_BYTE..language::ENGLISH_OPTION_BYTE + 1,
    language::ENGLISH_OPTION_BIT..language::ENGLISH_OPTION_BIT + 1,
    // Techniques: 30 of every 32 bits.
    blitzball::KNOWN[0]..blitzball::KNOWN[0] + blitzball::TECH_BYTES,
    blitzball::FOUND[0]..blitzball::FOUND[0] + blitzball::TECH_BYTES,
    sphere::NODES..sphere::NODES + 2 * sphere::NODE_SLOTS,
    sphere::LINKS..sphere::LINKS + sphere::LINK_COUNT,
    equipment::BASE..equipment::BASE + equipment::RECORD_LEN * equipment::RECORDS,
    NAMES_OFFSET..NAMES_OFFSET + NAME_SLOT * CHARACTER_COUNT,
];

/// The abilities and overdrive modes learned, of every character, from Tidus's offset.
const MANAGED_PER_CHARACTER: &[Range<usize>] = &[22090..22102, edit::OVERDRIVE_MODE_FLAGS_OFFSET..edit::OVERDRIVE_MODE_FLAGS_OFFSET + 3];

/// Every value the rest of the editor doesn't cover, in order of address. No two overlap.
pub fn values() -> &'static [Value] {
    // The names and notes are in the user's language.
    static VALUES: PerLanguage<Vec<Value>> = PerLanguage::new();
    VALUES.get(build)
}

/// The value a byte belongs to, or `None` if the editor covers all of that byte.
pub fn at(offset: usize) -> Option<&'static Value> {
    let i = values().partition_point(|v| v.offset + v.size <= offset);
    values().get(i).filter(|v| v.offset <= offset)
}

fn build() -> Vec<Value> {
    let mut mapped = changes::mapped_bits();
    let shift = |r: &Range<usize>, ch: usize| r.start + CHARACTER_STRIDE * ch..r.end + CHARACTER_STRIDE * ch;
    let of_characters = (0..CHARACTER_COUNT).flat_map(|ch| MANAGED_PER_CHARACTER.iter().map(move |r| shift(r, ch)));
    for r in MANAGED.iter().cloned().chain(of_characters) {
        mapped[r].fill(0xFF);
    }
    // Which grid it is. The sphere grid window reads it, but nothing in the editor changes it.
    mapped[sphere::GRID_FLAGS] |= 0b1100_0000;
    let mask = |offset: usize, size: usize| (0..size).fold(0u32, |m, i| m | (mapped[offset + i] as u32) << (8 * i));

    let mut all = vec![];
    let mut taken = vec![false; SAVE_LEN];
    let mut add = |n: &Named, offset: usize, name: String| {
        taken[offset..offset + n.size].fill(true);
        all.push(Value { offset, size: n.size, name, note: tr(n.note).into(), sure: n.sure, float: n.float, mapped: mask(offset, n.size), group: n.group });
    };
    for n in NAMED {
        for i in 0..n.count {
            let name = tr(n.name).replace('#', &(i + 1).to_string());
            add(n, n.offset + n.size * i, name);
        }
    }
    for (ch, who) in CHARACTERS.iter().enumerate() {
        for n in PER_CHARACTER {
            add(n, n.offset + CHARACTER_STRIDE * ch, tr!("{who}: {name}", who = tr(who), name = tr(n.name)));
        }
    }

    for v in &mut all {
        let list = [MET, DEFEATED].into_iter().find(|start| (*start..start + 64).contains(&v.offset));
        if let Some(start) = list {
            v.note = match monsters::names_of_bits(v.offset - start) {
                names if names.is_empty() => tr("No monster has these numbers.").into(),
                names => tr!("Bits: {names}.", names),
            };
        }
    }

    let story = chapter::first_changes();
    for (group, g) in GROUPS.iter().enumerate() {
        for offset in g.unnamed.clone().filter(|&o| !taken[o] && mapped[o] != 0xFF) {
            let note = match &story[offset] {
                _ if (FIRST_CHARACTER..CHARACTERS_END).contains(&offset) => {
                    let at = offset - FIRST_CHARACTER;
                    tr!("Belongs to {who}, byte {n} of {all}.", who = tr(CHARACTERS[at / CHARACTER_STRIDE]), n = at % CHARACTER_STRIDE, all = CHARACTER_STRIDE)
                }
                Some((1, _)) => tr("Changes with the story, or is set from the start.").into(),
                Some((chapter, place)) => tr!("Changes with the story, first at chapter {chapter} ({place}).", chapter, place),
                None => String::new(),
            };
            all.push(Value { offset, size: 1, name: String::new(), note, sure: Sure::Unknown, float: false, mapped: mask(offset, 1), group });
        }
    }
    all.sort_by_key(|v| v.offset);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::later;

    /// Every bit of a save is covered by the editor, managed by it, or listed here once.
    #[test]
    fn nothing_is_missing_or_listed_twice() {
        let all = values();
        assert!(all.windows(2).all(|w| w[0].offset + w[0].size <= w[1].offset), "two values overlap");
        let mapped = changes::mapped_bits();
        let managed = |o: usize| {
            let own = (FIRST_CHARACTER..CHARACTERS_END).contains(&o).then(|| FIRST_CHARACTER + (o - FIRST_CHARACTER) % CHARACTER_STRIDE);
            MANAGED.iter().any(|r| r.contains(&o)) || own.is_some_and(|o| MANAGED_PER_CHARACTER.iter().any(|r| r.contains(&o)))
        };
        for (o, &bits) in mapped.iter().enumerate() {
            assert_eq!(at(o).is_some(), bits != 0xFF && !managed(o), "byte {o}");
        }
        for v in all {
            assert_ne!(v.mapped, v.max(), "{}: the editor covers all of it", v.title());
            assert_eq!(v.sure == Sure::Unknown, v.name.is_empty(), "{}", v.title());
            assert_eq!(v.sure == Sure::Unknown, GROUPS[v.group].is_unknown(), "{}", v.title());
        }
        assert!(GROUPS.iter().enumerate().all(|(i, _)| all.iter().any(|v| v.group == i)));
    }

    #[test]
    fn known_places() {
        for managed in [12, 26, 32, 16384, 25845, 3116, 15752, 17628, 22040, 25484] {
            assert_eq!(at(managed), None, "{managed}");
        }
        assert_eq!(at(697).unwrap().title(), "Calm Lands quests at 697 (0x02B9)");
        assert_eq!(at(5197).unwrap().offset, 5196);
        // The scores that docs/DEVELOPMENT.md gives for this save.
        assert_eq!([5758, 5759].map(|o| at(o).unwrap().read(&later())), [2, 1]);
        assert_eq!(at(22102).unwrap().name, "Tidus: Effects of worn abilities, part 1");
        assert!(at(17485).unwrap().note.contains("Dingo"));
        assert_eq!(at(15693).unwrap().mapped, 0b1100_0110, "subtitles, help and the two grid bits");
    }

    #[test]
    fn a_write_leaves_the_bits_of_other_fields() {
        // Bits 1 and 2 are the Ultima and Omega Weapon.
        let v = at(1022).unwrap();
        assert_eq!(v.mapped, 0b110);
        let mut s = later();
        s.set(1022, &[0b010]).unwrap();
        v.write(&mut s, 0xFF).unwrap();
        assert_eq!(v.read(&s), 0b1111_1011);
        v.write(&mut s, 0).unwrap();
        assert_eq!(v.read(&s), 0b010);
    }
}
