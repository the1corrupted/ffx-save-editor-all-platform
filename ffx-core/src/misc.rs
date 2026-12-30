//! Whole-save fields for the "Misc / Flags" view, ported from the Java Misc, Minigame and
//! Blitzball dialogs. Each group pairs numeric/choice fields with checkbox flags.

use crate::bits::{Bit, MultiFlag, SideEffect};
use crate::layout::at;
use crate::misc_flags;
use crate::overdrives;
use crate::save::Save;
use crate::schema;
use crate::translate::tr;
use std::ops::Deref;

/// A value there is one of, with what goes along with writing it. Where it is and how it is stored is in `schema`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field(pub(crate) schema::Field);

impl Deref for Field {
    type Target = schema::Field;

    fn deref(&self) -> &schema::Field {
        &self.0
    }
}

impl Field {
    pub fn read(&self, save: &Save) -> Result<u32, String> {
        save.get(self.offset, self.size)?;
        Ok(self.0.read(save, 0))
    }

    /// Returns the stored value.
    pub fn write(&self, save: &mut Save, v: u32) -> Result<u32, String> {
        let v = self.0.write(save, 0, v.max(self.lowest(save)))?;
        if self.0 == schema::GAMES_WON {
            // The blitzball rank goes with it.
            crate::blitzball::set_games_won(save, v)?;
        }
        if let Some((_, copy)) = THEATER_SPHERES.iter().find(|t| t.0 == self.0) {
            copy.write(save, 0, v)?;
        }
        if self.0 == schema::YOJIMBO_MODE && yojimbo_answered(save) {
            schema::YOJIMBO_ANSWER.write(save, 0, v + 1)?;
        }
        if self.0 == schema::TIDUS_OVERDRIVES {
            overdrives::learn_by_count(save, v)?;
        }
        if self.0 == schema::LIGHTNING_IN_A_ROW && schema::LIGHTNING_DODGED.read(save, 0) < v {
            schema::LIGHTNING_DODGED.write(save, 0, v)?;
        }
        if let Some(i) = CHOCOBO_TRAINING.fields.chunks(3).position(|time| time.contains(self)) {
            follow_training_time(save, i)?;
        }
        Ok(v)
    }

    /// The lowest number it takes next to the save's other values: the dodges in a row are among all of them.
    pub fn lowest(&self, save: &Save) -> u32 {
        if self.0 == schema::LIGHTNING_DODGED { schema::LIGHTNING_IN_A_ROW.read(save, 0) } else { 0 }
    }

    /// One line about other values that go with this one, for a hover text.
    pub fn note(&self) -> Option<&'static str> {
        match self.0 {
            schema::TIDUS_OVERDRIVES => Some(tr("At 10, 30 and 80 uses, Tidus learns Slice & Dice, Energy Rain and Blitz Ace.")),
            schema::LIGHTNING_DODGED => Some(tr("Can't be lower than the consecutive dodges.")),
            schema::LIGHTNING_IN_A_ROW => Some(tr("Also raises the total dodges if they are lower.")),
            _ => None,
        }
    }
}

/// The slowest time that passes each chocobo training, in tenths of a second, from the script of the Calm Lands (`nagi0000`).
/// `None` for Catcher Chocobo, where Tidus has to beat the trainer.
pub const TIMES_TO_BEAT: [Option<u32>; 4] = [Some(128), Some(168), Some(185), None];

/// Someone changed a best time: the training is complete if it passes. The game only stores a time that does, so a slower one
/// takes "complete" away. No time says nothing: the game also stores 0 when catching balloons brings Catcher Chocobo down to it.
fn follow_training_time(save: &mut Save, i: usize) -> Result<(), String> {
    let time = CHOCOBO_TRAINING.fields.chunks(3).nth(i).unwrap_or_default();
    let tenths = time.iter().zip([600, 10, 1]).try_fold(0, |sum, (f, unit)| Ok::<_, String>(sum + unit * f.read(save)?))?;
    if tenths > 0 {
        CHOCOBO_TRAINING.flags[i].write(save, TIMES_TO_BEAT[i].is_none_or(|most| tenths <= most))?;
    }
    Ok(())
}

/// Among the Calm Lands quests: Yojimbo was hired, or was answered and then no price was agreed on.
const YOJIMBO_HIRED: Bit = Bit::new(at!(calm_lands_quests).offset, 6, true);
const YOJIMBO_TURNED_DOWN: Bit = Bit::new(at!(calm_lands_quests).offset, 7, true);

/// Whether Yojimbo's first question, what a summoner wants of him, was answered.
pub fn yojimbo_answered(save: &Save) -> bool {
    schema::YOJIMBO_ANSWER.read(save, 0) != 0
}

/// Mark the question as answered with the mode the save has, or as not answered. The game's script (`nagi0600`) writes both
/// at once. Unless he is hired, it asks again if he wasn't turned down before, so that goes with it.
pub fn set_yojimbo_answered(save: &mut Save, on: bool) -> Result<(), String> {
    if yojimbo_answered(save) == on {
        return Ok(());
    }
    let answer = if on { schema::YOJIMBO_MODE.read(save, 0) + 1 } else { 0 };
    schema::YOJIMBO_ANSWER.write(save, 0, answer)?;
    if !YOJIMBO_HIRED.is_on(save)? {
        YOJIMBO_TURNED_DOWN.write(save, on)?;
    }
    Ok(())
}

pub struct Group {
    pub title: &'static str,
    pub fields: &'static [Field],
    pub flags: &'static [MultiFlag],
}

pub const GAME_TIME: usize = schema::GAME_TIME.offset;
pub const BATTLES_FOUGHT: usize = schema::BATTLES_FOUGHT.offset;
pub(crate) const GIL: usize = schema::GIL.offset;

/// The game time in seconds.
pub fn game_time(save: &Save) -> u32 {
    save.uint(GAME_TIME, 4).unwrap_or(0)
}

// The lists below aren't from the Java editor. They hold only what several saves and another source agree on. The bits
// next to them that are less certain are in `unmapped`.

/// Checkboxes for one bit each: the label, the byte, the bit, and what else changes along with it, if anything.
macro_rules! one_bit {
    ($($label:literal: $offset:literal, $bit:literal $(, $effect:ident)?;)*) => {
        &[$(MultiFlag::new($label, &[Bit::new($offset, $bit, true)], one_bit!(@effect $($effect)?))),*]
    };
    (@effect) => { None };
    (@effect $effect:ident) => { Some(SideEffect::$effect) };
}

static LIGHTNING_PRIZES: &[MultiFlag] = one_bit![
    "Prize earned: 5 dodges": 1076, 0, Prize;
    "Prize earned: 10 dodges": 1076, 1, Prize;
    "Prize earned: 20 dodges": 1076, 2, Prize;
    "Prize earned: 50 dodges": 1076, 3, Prize;
    "Prize earned: 100 dodges": 1076, 4, Prize;
    "Prize earned: 150 dodges": 1076, 5, Prize;
    "Prize earned: struck 30 times": 1076, 6, Prize;
    "Prize earned: struck 80 times": 1076, 7, Prize;
    "Prize taken: 5 dodges": 1090, 0, Prize;
    "Prize taken: 10 dodges": 1090, 1, Prize;
    "Prize taken: 20 dodges": 1090, 2, Prize;
    "Prize taken: 50 dodges": 1090, 3, Prize;
    "Prize taken: 100 dodges": 1090, 4, Prize;
    "Prize taken: 150 dodges": 1090, 5, Prize;
    "Prize taken: struck 30 times": 1090, 6, Prize;
    "Prize taken: struck 80 times": 1090, 7, Prize;
];

/// Three for each party member, as `celestial::steps` expects. The game's scripts have the bits: the weapons' chests, and the
/// spring in Macalania Woods for the other two.
static WEAPON_STEPS: &[MultiFlag] = one_bit![
    "Tidus: weapon found": 3193, 0, WeaponStep;
    "Tidus: crest used": 3244, 0, WeaponStep;
    "Tidus: crest and sigil used": 3245, 0, WeaponStep;
    "Yuna: weapon found": 3193, 1, WeaponStep;
    "Yuna: crest used": 3244, 1, WeaponStep;
    "Yuna: crest and sigil used": 3245, 1, WeaponStep;
    "Auron: weapon found": 3193, 3, WeaponStep;
    "Auron: crest used": 3244, 2, WeaponStep;
    "Auron: crest and sigil used": 3245, 2, WeaponStep;
    "Kimahri: weapon found": 3193, 4, WeaponStep;
    "Kimahri: crest used": 3244, 3, WeaponStep;
    "Kimahri: crest and sigil used": 3245, 3, WeaponStep;
    "Wakka: weapon found": 3193, 2, WeaponStep;
    "Wakka: crest used": 3244, 4, WeaponStep;
    "Wakka: crest and sigil used": 3245, 4, WeaponStep;
    "Lulu: weapon found": 3193, 5, WeaponStep;
    "Lulu: crest used": 3244, 5, WeaponStep;
    "Lulu: crest and sigil used": 3245, 5, WeaponStep;
    "Rikku: weapon found": 3193, 6, WeaponStep;
    "Rikku: crest used": 3244, 6, WeaponStep;
    "Rikku: crest and sigil used": 3245, 6, WeaponStep;
];

static AEONS_OBTAINED: &[MultiFlag] = one_bit![
    "Anima obtained": 3259, 0, Obtained;
    "Yojimbo obtained": 3259, 1, Obtained;
    "Magus Sisters obtained": 3259, 2, Obtained;
    // What the scripts test before Yojimbo and the Magus Sisters can be had.
    "Yojimbo hired": 697, 6;
    "Blossom Crown seal broken": 832, 4;
    "Flower Scepter seal broken": 832, 5;
];

/// By the place, in the order of the story. The script of the room each one lies in sets its bit.
static SPHERES_FOUND: &[MultiFlag] = one_bit![
    "Besaid": 3260, 0;
    "S.S. Liki": 3260, 5;
    "Luca": 3260, 4;
    "Mi'ihen Highroad": 3260, 3;
    "Mushroom Rock Road": 3261, 0;
    "Moonflow": 3260, 2;
    "Thunder Plains": 3260, 1;
    "Macalania Woods": 3260, 7;
    "Mt. Gagazet": 3260, 6;
];

/// How many of Jecht's Spheres were found. The save holds the number too, and in all saves checked it is how many of the
/// bits are on, so `actions::sync_copies` writes it.
pub fn spheres_found(save: &Save) -> Result<u8, String> {
    SPHERES_FOUND.iter().try_fold(0, |n, f| Ok(n + f.is_on(save)? as u8))
}

static AIRSHIP_DESTINATIONS: &[MultiFlag] = one_bit![
    "Baaj Temple": 3265, 0;
    "Sin": 3265, 1;
    "Omega Ruins": 3265, 2;
    "Highbridge": 3265, 3;
];

/// From the Config menu.
static CONFIG: &[MultiFlag] = one_bit![
    "Stereo sound": 15692, 0;
    "Cursor memory": 15692, 1;
    "Vibration": 15692, 4;
    "Speaker names": 15692, 5;
    "Map": 15692, 6;
    "Subtitles": 15693, 1;
    "Help": 15693, 2;
];

/// Only the messages: what they announce unlocks without them.
static TIPS: &[MultiFlag] = one_bit![
    "Level 1": 3190, 0;
    "Level 2: Play Blitzball": 3190, 1;
    "Level 3: Board Airship": 3190, 2;
];

/// The numbers in the row at the top of the Misc / Flags tab.
pub const GENERAL: Group = Group {
    title: "General",
    fields: &[Field(schema::GIL), Field(schema::BATTLES_FOUGHT), Field(schema::GAME_TIME)],
    flags: &[],
};
pub const RECORDS: Group = Group {
    title: "Records",
    fields: &[Field(schema::OAKA_GIL), Field(schema::BRIBES), Field(schema::STEALS), Field(schema::TIDUS_OVERDRIVES)],
    flags: &[],
};
/// On Yojimbo's screen in the Characters tab. The first starts at 128. The second is the answer given to him, see `set_yojimbo_answered`.
pub const YOJIMBO: Group = Group {
    title: "Yojimbo",
    fields: &[Field(schema::YOJIMBO_COMPATIBILITY), Field(schema::YOJIMBO_MODE)],
    flags: &[],
};
pub const LOCATION: Group = Group {
    title: "Location",
    fields: &[Field(schema::STORY), Field(schema::ROOM), Field(schema::ENTRANCE)],
    flags: &[],
};
pub const STORY: Group = Group { title: "Story", fields: &[Field(schema::OVERWORLD_CHARACTER)], flags: misc_flags::STORY };
pub const OPTIONAL_BOSSES: Group = Group { title: "Optional Bosses", fields: &[], flags: misc_flags::OPTIONAL_BOSSES };
pub const LIGHTNING_DODGING: Group = Group {
    title: "Lightning Dodging",
    fields: &[Field(schema::LIGHTNING_STRUCK), Field(schema::LIGHTNING_DODGED), Field(schema::LIGHTNING_IN_A_ROW)],
    flags: LIGHTNING_PRIZES,
};
pub const CHOCOBO_TRAINING: Group = Group {
    title: "Chocobo Training",
    fields: &[
        Field(schema::WOBBLY_MIN), Field(schema::WOBBLY_SEC), Field(schema::WOBBLY_TENTHS),
        Field(schema::DODGER_MIN), Field(schema::DODGER_SEC), Field(schema::DODGER_TENTHS),
        Field(schema::HYPER_DODGER_MIN), Field(schema::HYPER_DODGER_SEC), Field(schema::HYPER_DODGER_TENTHS),
        Field(schema::CATCHER_MIN), Field(schema::CATCHER_SEC), Field(schema::CATCHER_TENTHS),
    ],
    flags: misc_flags::CHOCOBO_TRAINING,
};
pub const CACTUAR_VILLAGE: Group = Group {
    title: "Cactuar Village",
    fields: &[Field(schema::CACTUAR_STATUS), Field(schema::CACTUAR_MISSIONS)],
    flags: &[],
};
/// How many music and movie spheres are owned. Both lists unlock in order, so the save holds only the totals, each of them twice.
pub const SPHERE_THEATER: Group = Group {
    title: "Luca Sphere Theater",
    fields: &[Field(THEATER_SPHERES[0].0), Field(THEATER_SPHERES[1].0)],
    flags: &[],
};
/// Where each total is, and its second copy.
const THEATER_SPHERES: [(schema::Field, schema::Field); 2] = [(schema::MUSIC_SPHERES, schema::MUSIC_SPHERES_COPY), (schema::MOVIE_SPHERES, schema::MOVIE_SPHERES_COPY)];
pub const TEMPLE_TREASURES: Group = Group { title: "Temple Treasures for Anima", fields: &[], flags: misc_flags::CLOISTERS };
pub const BLITZBALL: Group = Group { title: "Blitzball", fields: &[Field(schema::GAMES_WON)], flags: misc_flags::BLITZBALL };
pub const CELESTIAL_WEAPONS: Group = Group { title: "Celestial Weapons", fields: &[], flags: WEAPON_STEPS };
pub const OPTIONAL_AEONS: Group = Group { title: "Optional Aeons", fields: &[], flags: AEONS_OBTAINED };
pub const JECHT_SPHERES: Group = Group { title: "Jecht's Spheres", fields: &[], flags: SPHERES_FOUND };
pub const AIRSHIP: Group = Group { title: "Airship Destinations", fields: &[], flags: AIRSHIP_DESTINATIONS };
pub const SETTINGS: Group = Group { title: "Game Settings", fields: &[], flags: CONFIG };
pub const SAVE_SPHERE_TIPS: Group = Group { title: "Save Sphere Tips Seen", fields: &[], flags: TIPS };

/// The field for the party's gil.
pub static GIL_FIELD: &Field = &GENERAL.fields[0];
pub(crate) static BATTLES_FIELD: &Field = &GENERAL.fields[1];
pub static PLAY_TIME_FIELD: &Field = &GENERAL.fields[2];

/// Every group above.
pub static GROUPS: &[Group] = &[
    GENERAL, RECORDS, YOJIMBO, LOCATION, STORY, OPTIONAL_BOSSES, LIGHTNING_DODGING, CHOCOBO_TRAINING, CACTUAR_VILLAGE, SPHERE_THEATER,
    TEMPLE_TREASURES, BLITZBALL, CELESTIAL_WEAPONS, OPTIONAL_AEONS, JECHT_SPHERES, AIRSHIP, SETTINGS, SAVE_SPHERE_TIPS,
];

// ------------------------------------------------------------------ character names

/// Character names: one fixed 20-byte slot per character from 25484 (Java `TextWithFontField`
/// "Name:" allowed 19 characters). Bytes after the terminator are leftovers and are not touched.
/// The last 2 bytes of every slot are the name's language and whether it is still the default
/// name (see `language`). Names are capped at 16 characters: one byte each in this single-byte
/// encoding, plus the terminator, so the text takes at most bytes 0..=16 of the slot.
/// Verified on both real saves: "Tidus" at 25484, "Yuna" at 25504, ... "Mindy" at 25824, which
/// ends right before the second CRC slot at 25844.
pub const NAMES_OFFSET: usize = schema::NAMES.offset;
pub const NAME_SLOT: usize = schema::NAMES.size;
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
#[path = "../tests/unit/misc.rs"]
mod tests;
