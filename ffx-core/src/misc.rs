//! Whole-save fields for the "Misc / Flags" view, ported from the Java Misc, Minigame and
//! Blitzball dialogs. Each group pairs numeric/choice fields with checkbox flags.

use crate::bits::{Bit, MultiFlag};
use crate::blitzball::GAMES_WON;
use crate::chapter;
use crate::misc_flags;
use crate::save::Save;
use crate::sphere::PARTY;
use crate::tables::{self, Entry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Little-endian unsigned integer of `size` bytes.
    Number { size: usize },
    /// Single byte chosen from a table.
    Choice(&'static [Entry]),
    /// 32-bit little-endian IEEE float holding a whole number (the game keeps the O'aka total
    /// this way: 700 gil is stored as 00 00 2F 44). The Java editor also reads it as a float
    /// (`NumericInputField.a(true)`).
    Float32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub label: &'static str,
    pub offset: usize,
    pub kind: Kind,
    /// Editor-side limit; 0 means "whatever fits".
    pub limit: u32,
}

const fn num(label: &'static str, offset: usize, size: usize) -> Field {
    Field { label, offset, kind: Kind::Number { size }, limit: 0 }
}
pub(crate) const fn num_max(label: &'static str, offset: usize, size: usize, limit: u32) -> Field {
    Field { label, offset, kind: Kind::Number { size }, limit }
}
const fn choice(label: &'static str, offset: usize, t: &'static [Entry]) -> Field {
    Field { label, offset, kind: Kind::Choice(t), limit: 0 }
}

impl Field {
    pub fn max(&self) -> u32 {
        if self.limit != 0 {
            return self.limit;
        }
        match self.kind {
            Kind::Number { size: 4 } => u32::MAX,
            Kind::Number { size } => (1u32 << (8 * size)) - 1,
            Kind::Choice(_) => 255,
            // Largest whole number an f32 holds exactly.
            Kind::Float32 => 16_777_216,
        }
    }

    pub fn read(&self, save: &Save) -> Result<u32, String> {
        match self.kind {
            Kind::Number { size } => save.uint(self.offset, size),
            Kind::Choice(_) => Ok(save.u8(self.offset)? as u32),
            Kind::Float32 => {
                let f = f32::from_bits(save.uint(self.offset, 4)?);
                Ok(if f.is_finite() && f > 0.0 { f.round().min(u32::MAX as f32) as u32 } else { 0 })
            }
        }
    }

    /// How many bytes it takes up.
    pub fn size(&self) -> usize {
        match self.kind {
            Kind::Number { size } => size,
            Kind::Choice(_) => 1,
            Kind::Float32 => 4,
        }
    }

    pub fn write(&self, save: &mut Save, v: u32) -> Result<u32, String> {
        let v = v.min(self.max());
        match self.kind {
            // The blitzball rank goes with it.
            Kind::Number { .. } if self.offset == GAMES_WON => crate::blitzball::set_games_won(save, v)?,
            Kind::Number { size } => save.set_uint(self.offset, size, v)?,
            Kind::Choice(_) => save.set(self.offset, &[v as u8])?,
            Kind::Float32 => save.set_uint(self.offset, 4, (v as f32).to_bits())?,
        }
        Ok(v)
    }
}

pub struct Group {
    pub title: &'static str,
    pub fields: &'static [Field],
    pub flags: &'static [MultiFlag],
}

pub const GAME_TIME: usize = 252;
pub const BATTLES_FOUGHT: usize = 15700;
pub(crate) const GIL: usize = 15752;

/// The game time in seconds.
pub fn game_time(save: &Save) -> u32 {
    save.uint(GAME_TIME, 4).unwrap_or(0)
}

/// Also on Yojimbo's screen in the Characters tab. The first starts at 128. The second is 2, shown as "3", in every save
/// checked, also before he is hired, so which answer to him is which number isn't confirmed.
pub const YOJIMBO: [Field; 2] = [num("Yojimbo Compatibility", 15844, 1), choice("Yojimbo Compatibility Mode", 15848, tables::YOJIMBO_MODES)];

/// The seven party members, for the "Overworld Character (Luca)" choice (Java `this.bd`).
static PARTY_SEVEN: &[Entry] = tables::PARTY_MEMBERS.split_at(PARTY).0;

// The lists below aren't from the Java editor. They hold only what several saves and another source agree on. The bits
// next to them that are less certain are in `unmapped`.

static LIGHTNING_PRIZES: &[MultiFlag] = &[
    MultiFlag::new("Prize earned: 5 dodges", &[Bit::new(1076, 0, true)], None),
    MultiFlag::new("Prize earned: 10 dodges", &[Bit::new(1076, 1, true)], None),
    MultiFlag::new("Prize earned: 20 dodges", &[Bit::new(1076, 2, true)], None),
    MultiFlag::new("Prize earned: 50 dodges", &[Bit::new(1076, 3, true)], None),
    MultiFlag::new("Prize earned: 100 dodges", &[Bit::new(1076, 4, true)], None),
    MultiFlag::new("Prize earned: 150 dodges", &[Bit::new(1076, 5, true)], None),
    MultiFlag::new("Prize earned: struck 30 times", &[Bit::new(1076, 6, true)], None),
    MultiFlag::new("Prize earned: struck 80 times", &[Bit::new(1076, 7, true)], None),
    MultiFlag::new("Prize taken: 5 dodges", &[Bit::new(1090, 0, true)], None),
    MultiFlag::new("Prize taken: 10 dodges", &[Bit::new(1090, 1, true)], None),
    MultiFlag::new("Prize taken: 20 dodges", &[Bit::new(1090, 2, true)], None),
    MultiFlag::new("Prize taken: 50 dodges", &[Bit::new(1090, 3, true)], None),
    MultiFlag::new("Prize taken: 100 dodges", &[Bit::new(1090, 4, true)], None),
    MultiFlag::new("Prize taken: 150 dodges", &[Bit::new(1090, 5, true)], None),
    MultiFlag::new("Prize taken: struck 30 times", &[Bit::new(1090, 6, true)], None),
    MultiFlag::new("Prize taken: struck 80 times", &[Bit::new(1090, 7, true)], None),
];

static CELESTIAL_WEAPONS: &[MultiFlag] = &[
    MultiFlag::new("Tidus: weapon found", &[Bit::new(3193, 0, true)], None),
    MultiFlag::new("Tidus: crest used", &[Bit::new(3244, 0, true)], None),
    MultiFlag::new("Tidus: crest and sigil used", &[Bit::new(3245, 0, true)], None),
    MultiFlag::new("Yuna: weapon found", &[Bit::new(3193, 1, true)], None),
    MultiFlag::new("Yuna: crest used", &[Bit::new(3244, 1, true)], None),
    MultiFlag::new("Yuna: crest and sigil used", &[Bit::new(3245, 1, true)], None),
    MultiFlag::new("Kimahri: weapon found", &[Bit::new(3193, 4, true)], None),
    MultiFlag::new("Kimahri: crest used", &[Bit::new(3244, 3, true)], None),
];

static OPTIONAL_AEONS: &[MultiFlag] = &[
    MultiFlag::new("Anima obtained", &[Bit::new(3259, 0, true)], None),
    MultiFlag::new("Yojimbo obtained", &[Bit::new(3259, 1, true)], None),
    MultiFlag::new("Magus Sisters obtained", &[Bit::new(3259, 2, true)], None),
];

static JECHT_SPHERES: &[MultiFlag] = &[
    MultiFlag::new("Thunder Plains", &[Bit::new(3260, 1, true)], None),
    MultiFlag::new("Luca", &[Bit::new(3260, 4, true)], None),
    MultiFlag::new("Mt. Gagazet", &[Bit::new(3260, 6, true)], None),
    MultiFlag::new("Macalania Woods", &[Bit::new(3260, 7, true)], None),
];

static AIRSHIP_DESTINATIONS: &[MultiFlag] = &[
    MultiFlag::new("Baaj Temple", &[Bit::new(3265, 0, true)], None),
    MultiFlag::new("Sin", &[Bit::new(3265, 1, true)], None),
    MultiFlag::new("Omega Ruins", &[Bit::new(3265, 2, true)], None),
    MultiFlag::new("Highbridge", &[Bit::new(3265, 3, true)], None),
];

/// From the Config menu.
static SETTINGS: &[MultiFlag] = &[
    MultiFlag::new("Stereo sound", &[Bit::new(15692, 0, true)], None),
    MultiFlag::new("Cursor memory", &[Bit::new(15692, 1, true)], None),
    MultiFlag::new("Vibration", &[Bit::new(15692, 4, true)], None),
    MultiFlag::new("Speaker names", &[Bit::new(15692, 5, true)], None),
    MultiFlag::new("Map", &[Bit::new(15692, 6, true)], None),
    MultiFlag::new("Subtitles", &[Bit::new(15693, 1, true)], None),
    MultiFlag::new("Help", &[Bit::new(15693, 2, true)], None),
];

static SAVE_SPHERE_TIPS: &[MultiFlag] = &[
    MultiFlag::new("Level 1", &[Bit::new(3190, 0, true)], None),
    MultiFlag::new("Level 2", &[Bit::new(3190, 1, true)], None),
    MultiFlag::new("Level 3", &[Bit::new(3190, 2, true)], None),
];

/// The field for the party's gil.
pub static GIL_FIELD: &Field = &GROUPS[0].fields[0];

pub static GROUPS: &[Group] = &[
    Group {
        title: "General",
        fields: &[
            num_max("Gil", GIL, 4, 999_999_999),
            num("Game Time (seconds)", GAME_TIME, 4),
            num_max("Battles Fought", BATTLES_FOUGHT, 4, 999_999_999),
            Field { label: "Gil Donated to O'aka", offset: 3168, kind: Kind::Float32, limit: 0 },
            num("Tidus Overdrive Count", 15852, 4),
            num("Rikku's Successful Steals", 15856, 4),
            num("Gil Spent on Bribes", 15860, 4),
            YOJIMBO[0],
            YOJIMBO[1],
            choice("Overworld Character (Luca)", 887, PARTY_SEVEN),
        ],
        flags: &[],
    },
    Group {
        title: "Game Coordinates",
        fields: &[num("Room Number", chapter::ROOMS[0], 2), num("Spawn Point", chapter::ENTRANCE, 1), num("Storyline Progress", chapter::STORY, 2)],
        flags: &[],
    },
    Group { title: "Story Flags", fields: &[], flags: misc_flags::STORY },
    Group { title: "Optional Bosses", fields: &[], flags: misc_flags::OPTIONAL_BOSSES },
    Group {
        title: "Lightning Bolt Dodging",
        fields: &[num("Total Struck Towards", 1084, 2), num("Total Dodges", 1086, 2), num("Consecutive Dodges", 1088, 2)],
        flags: LIGHTNING_PRIZES,
    },
    Group {
        title: "Chocobo Training",
        fields: &[
            num("Wobbly: best time min", 724, 1), num("Wobbly: sec", 725, 1), num("Wobbly: 1/100 s", 726, 1),
            num("Dodger: best time min", 727, 1), num("Dodger: sec", 728, 1), num("Dodger: 1/100 s", 729, 1),
            num("Hyper Dodger: best time min", 730, 1), num("Hyper Dodger: sec", 731, 1), num("Hyper Dodger: 1/100 s", 732, 1),
            num("Catcher: best time min", 733, 1), num("Catcher: sec", 734, 1), num("Catcher: 1/100 s", 735, 1),
        ],
        flags: misc_flags::CHOCOBO_TRAINING,
    },
    Group {
        title: "Cactuar Village Sidequest",
        fields: &[choice("Status", 3267, tables::CACTUAR_QUEST_STATUS), num("Successful Missions", 3269, 1)],
        flags: &[],
    },
    Group { title: "Anima Sidequest", fields: &[], flags: misc_flags::CLOISTERS },
    Group { title: "Blitzball", fields: &[num("Games Won", GAMES_WON, 2)], flags: misc_flags::BLITZBALL },
    Group { title: "Celestial Weapons", fields: &[], flags: CELESTIAL_WEAPONS },
    Group { title: "Optional Aeons", fields: &[], flags: OPTIONAL_AEONS },
    Group { title: "Jecht's Spheres", fields: &[num("Number Found", 3263, 1)], flags: JECHT_SPHERES },
    Group { title: "Airship Destinations", fields: &[], flags: AIRSHIP_DESTINATIONS },
    Group { title: "Game Settings", fields: &[], flags: SETTINGS },
    Group { title: "Save Sphere Tips Seen", fields: &[], flags: SAVE_SPHERE_TIPS },
];

// ------------------------------------------------------------------ character names

/// Character names: one fixed 20-byte slot per character from 25484 (Java `TextWithFontField`
/// "Name:" allowed 19 characters). Bytes after the terminator are leftovers and are not touched.
/// The last 2 bytes of every slot are the name's language and whether it is still the default
/// name (see `language`). Names are capped at 16 characters: one byte each in this single-byte
/// encoding, plus the terminator, so the text takes at most bytes 0..=16 of the slot.
/// Verified on both real saves: "Tidus" at 25484, "Yuna" at 25504, ... "Mindy" at 25824, which
/// ends right before the second CRC slot at 25844.
pub const NAMES_OFFSET: usize = 25484;
pub const NAME_SLOT: usize = 20;
pub const NAME_MAX_CHARS: usize = 16;
/// Within a slot: the language the name was written in (same values as the save's own).
pub const NAME_LANGUAGE: usize = 18;
/// Within a slot: 1 while the name is the default one, which the game writes again on load.
pub const NAME_IS_DEFAULT: usize = 19;

pub fn name_offset(ch: usize) -> usize {
    NAMES_OFFSET + NAME_SLOT * ch
}

pub fn character_name(save: &Save, ch: usize) -> Result<String, String> {
    let mut s = save.text(name_offset(ch))?;
    s.truncate(s.char_indices().nth(NAME_MAX_CHARS).map(|(i, _)| i).unwrap_or(s.len()));
    Ok(s)
}

/// Write a name (at most 16 characters, plus the terminator), like `SaveDataManager.a(int, String)`
/// but with the editor's own 16-character cap. The name is also marked as no longer the default,
/// or the game would undo the rename on load.
pub fn set_character_name(save: &mut Save, ch: usize, name: &str) -> Result<(), String> {
    if ch >= crate::edit::CHARACTER_COUNT {
        return Err(format!("character {ch} is out of range"));
    }
    if name.chars().count() > NAME_MAX_CHARS {
        return Err(format!("names are limited to {NAME_MAX_CHARS} characters"));
    }
    save.set_text(name_offset(ch), name)?;
    if crate::language::name_marks(save, ch).is_some() {
        save.set(name_offset(ch) + NAME_IS_DEFAULT, &[0])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{early, later};

    #[test]
    fn names_use_fixed_twenty_byte_slots() {
        let s = later();
        let n: Vec<String> = (0..18).map(|c| character_name(&s, c).unwrap()).collect();
        assert_eq!(&n[..8], ["Tidus", "Yuna", "Auron", "Kimahri", "Wakka", "Lulu", "Rikku", "Seymour"]);
        assert_eq!(n[17], "Mindy");
    }

    #[test]
    fn group_fields_read_and_clamp() {
        let mut s = later();
        let gil = &GROUPS[0].fields[0];
        assert_eq!(gil.read(&s).unwrap(), 999_982_003);
        assert_eq!(gil.read(&early()).unwrap(), 673);
        assert_eq!(gil.write(&mut s, u32::MAX).unwrap(), 999_999_999);
        let battles = GROUPS[0].fields.iter().find(|f| f.label == "Battles Fought").unwrap();
        assert_eq!((battles.read(&early()).unwrap(), battles.read(&s).unwrap()), (21, 420));
        let spawn = GROUPS[1].fields.iter().find(|f| f.label == "Spawn Point").unwrap();
        assert_eq!(spawn.write(&mut s, 1000).unwrap(), 255);
        for g in GROUPS {
            for f in g.fields {
                f.read(&s).unwrap();
            }
            for fl in g.flags {
                fl.state(&s).unwrap();
            }
        }
    }

    #[test]
    fn renaming_stays_inside_its_slot() {
        let mut s = early();
        let before = s.buf.clone();
        set_character_name(&mut s, 17, "Abcdefghijklmnop").unwrap();
        assert!(set_character_name(&mut s, 0, "Abcdefghijklmnopq").is_err(), "17 characters are refused");
        let changed: Vec<usize> = (0..s.buf.len()).filter(|&i| s.buf[i] != before[i]).collect();
        // 16 characters + terminator: bytes 0..=16 at most, and the "default name" mark.
        let mark = name_offset(17) + NAME_IS_DEFAULT;
        assert!(changed.iter().all(|&i| (name_offset(17)..name_offset(17) + 17).contains(&i) || i == mark));
        assert_eq!(s.buf[mark], 0);
        assert_eq!(character_name(&s, 17).unwrap(), "Abcdefghijklmnop");
        assert_eq!(character_name(&s, 16).unwrap(), "Sandy");
    }

    #[test]
    fn oaka_donation_is_a_float() {
        let f = GROUPS.iter().flat_map(|g| g.fields).find(|f| f.label == "Gil Donated to O'aka").unwrap();
        let (early, later) = (early(), later());
        assert_eq!(f.read(&early).unwrap(), 700);
        assert_eq!(f.read(&later).unwrap(), 10001);
        let mut s = early.clone();
        assert_eq!(f.write(&mut s, 700).unwrap(), 700);
        assert!(s.buf == early.buf, "writing the same value must give the same bytes");
        f.write(&mut s, 1001).unwrap();
        assert_eq!(&s.buf[3168..3172], &1001f32.to_le_bytes());
        assert_eq!(f.read(&s).unwrap(), 1001);
    }
}
