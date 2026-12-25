//! The language a save was written in, and rewriting a save for another language.
//!
//! The HD Remaster stores its text language as one byte at offset 12. When that byte differs from
//! the language the game is running in, the game says "The characters' names will be reset to
//! default because save data from a different language has been loaded" and does so. The byte
//! doesn't choose the game's language (the launcher does), so it only has to match it.
//!
//! Each 20-byte name slot (see `misc::NAMES_OFFSET`) ends with two more bytes: the language the
//! name was written in, and 1 while the name is still the default one. On load the game replaces
//! names marked as default with its own default names and keeps the others.

use crate::edit::{CHARACTERS, CHARACTER_COUNT};
use crate::misc::{name_offset, NAME_LANGUAGE, NAME_IS_DEFAULT};
use crate::platform::Platform;
use crate::save::Save;
use crate::translate::tr;

/// The save's language, in the header (outside the checksummed range).
pub const LANGUAGE_OFFSET: usize = 12;
/// Two copies of an "English" option the PS2 version used. The HD Remaster writes 0 in both.
pub(crate) const ENGLISH_OPTION_BYTE: usize = 31;
pub(crate) const ENGLISH_OPTION_BIT: usize = 15694;

/// The languages the Steam version offers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    English,
    French,
    German,
    Italian,
    Spanish,
    Japanese,
    TraditionalChinese,
    Korean,
}

impl Language {
    /// In the order of the game's launcher.
    pub const ALL: [Language; 8] = [
        Language::English,
        Language::French,
        Language::German,
        Language::Italian,
        Language::Spanish,
        Language::Japanese,
        Language::TraditionalChinese,
        Language::Korean,
    ];

    /// The value stored in saves. 6 to 8 are not used.
    pub fn byte(self) -> u8 {
        match self {
            Language::Japanese => 0,
            Language::English => 1,
            Language::French => 2,
            Language::Spanish => 3,
            Language::German => 4,
            Language::Italian => 5,
            Language::Korean => 9,
            Language::TraditionalChinese => 10,
        }
    }

    pub fn from_byte(b: u8) -> Option<Language> {
        Language::ALL.into_iter().find(|l| l.byte() == b)
    }

    pub fn name(self) -> &'static str {
        match self {
            Language::English => tr("English"),
            Language::French => tr("French"),
            Language::German => tr("German"),
            Language::Italian => tr("Italian"),
            Language::Spanish => tr("Spanish"),
            Language::Japanese => tr("Japanese"),
            Language::TraditionalChinese => tr("Traditional Chinese"),
            Language::Korean => tr("Korean"),
        }
    }

    /// Case-insensitive name; "chinese" is accepted for Traditional Chinese.
    pub fn parse(s: &str) -> Option<Language> {
        if s.eq_ignore_ascii_case("chinese") {
            return Some(Language::TraditionalChinese);
        }
        Language::ALL.into_iter().find(|l| l.name().eq_ignore_ascii_case(s))
    }
}

/// The language byte stored in the save.
pub fn stored(save: &Save) -> u8 {
    save.buf[LANGUAGE_OFFSET]
}

/// The stored language's name, or its number if it isn't a known one.
pub fn stored_name(save: &Save) -> String {
    match Language::from_byte(stored(save)) {
        Some(l) => l.name().to_string(),
        None => tr!("unknown ({n})", n = stored(save)),
    }
}

/// The language a save is in, and the one to write unless the user picks another. `None` (leave it as it is) if that is
/// unknown. PS2 saves hold 0 (Japanese) next to English names too, so there the names decide.
pub fn detected(save: &Save, platform: Platform) -> Option<Language> {
    match Language::from_byte(stored(save))? {
        Language::Japanese if platform == Platform::Ps2 && has_english_names(save) => Some(Language::English),
        lang => Some(lang),
    }
}

/// The detected language's name, or the stored number if it isn't a known one.
pub fn detected_name(save: &Save, platform: Platform) -> String {
    detected(save, platform).map_or_else(|| stored_name(save), |l| l.name().to_string())
}

/// Set the language of a save that is about to be written for `target`. Returns the characters
/// whose names were marked as custom, or `None` if nothing had to change. PS2 saves are left
/// alone, because what the PS2 version does with these bytes isn't known.
pub fn apply(save: &mut Save, source: Platform, target: Platform, choice: Option<Language>) -> Option<Vec<usize>> {
    let lang = choice?;
    let from_ps2 = source == Platform::Ps2;
    if target == Platform::Ps2 || (!from_ps2 && stored(save) == lang.byte()) {
        return None;
    }
    save.buf[LANGUAGE_OFFSET] = lang.byte();
    save.buf[ENGLISH_OPTION_BYTE] = 0;
    save.buf[ENGLISH_OPTION_BIT] &= !1;

    let mut custom = vec![];
    for ch in 0..CHARACTER_COUNT {
        let slot = name_offset(ch);
        let marks = name_marks(save, ch).filter(|_| !from_ps2);
        let known = is_default_name(save, ch);
        let is_default = marks.is_some_and(|(_, default)| default) || known;
        if known && !name_bytes(save, ch).is_empty() {
            // The game is said to do this too when it loads the save, but until then the name would be the other
            // language's, or unreadable.
            let name = if is_unnamed(save, ch) { unknown_name(Some(lang)).to_vec() } else { name_in(lang, ch) };
            if name != name_bytes(save, ch) {
                put_name(save, ch, &name);
            }
        }
        // A custom name keeps its own language if it has one: the game converts names between
        // the English and the Korean/Chinese character sets by it.
        if is_default || marks.is_none() {
            save.buf[slot + NAME_LANGUAGE] = lang.byte();
        }
        save.buf[slot + NAME_IS_DEFAULT] = is_default as u8;
        if !is_default {
            custom.push(ch);
        }
    }
    Some(custom)
}

/// What to tell the user after writing a save in another language.
pub fn note(lang: Language) -> String {
    tr!("written as {language} save data; set the game to the same language, or it resets the characters' names", language = lang.name())
}

/// Japanese default names as the game stores them, from a save it wrote in Japanese. Slots that
/// save didn't have a default name in are empty.
const JAPANESE_NAMES: [&[u8]; CHARACTER_COUNT] = [
    &[0xd4, 0xb1, 0x3c, 0xce],
    &[0xf4, 0xb4, 0xd8],
    &[],
    &[0xbb, 0xec, 0xf8],
    &[0xfc, 0xd1, 0xb9],
    &[0xf9, 0x3c, 0xf9, 0x3c],
    &[0xf8, 0xf3, 0xd1, 0xbd],
    &[0xc5, 0x3c, 0xf0, 0xb0],
    &[],
    &[0xb2, 0xe3, 0xf8, 0x3c, 0xd6],
    &[0xb2, 0xbd, 0xc5, 0xb8, 0xfe],
    &[0xc5, 0xff, 0xaf],
    &[0xde, 0xdd, 0xee, 0x3c, 0xd6],
    &[],
    &[],
    &[],
    &[],
    &[0xf7, 0xbe],
];

/// Korean and Chinese default names, also from saves the game wrote. Shiva wasn't named yet in them.
/// Her Korean name is from a screenshot of the game: both of its characters are in other names here (Seymour and Ixion, Bahamut).
const KOREAN_NAMES: [&[u8]; CHARACTER_COUNT] = [
    &[0x2c, 0xea, 0x8f],
    &[0x2c, 0x76, 0xcd, 0x9e],
    &[0x94, 0x2d, 0x36],
    &[0x2c, 0x5d, 0xaf, 0xa4],
    &[0xe9, 0x2c, 0x4e],
    &[0x2c, 0xa2, 0x2c, 0xa2],
    &[0x2d, 0xa0, 0x2c, 0xd4],
    &[0xa2, 0xc4, 0x92],
    &[0x2c, 0x86, 0x2c, 0x31, 0x2c, 0xef],
    &[0x8e, 0x2c, 0xe3, 0xa4, 0xe1],
    &[0x2d, 0xaa, 0xa2, 0x2c, 0xed],
    &[0xa2, 0xfb],
    &[0xfb, 0x95, 0xb5, 0xe1],
    &[0x94, 0x98, 0xaf],
    &[0xbd, 0x2e, 0x45, 0xbb],
    &[0xaf, 0x9b],
    &[0x9a, 0x9b],
    &[0xa9, 0x9b],
];
const CHINESE_NAMES: [&[u8]; CHARACTER_COUNT] = [
    &[0x2c, 0xc9, 0x2c, 0xfe],
    &[0x2e, 0x44, 0x2d, 0xa7],
    &[0x2e, 0xb6, 0x2d, 0x71],
    &[0x2c, 0x9a, 0x2c, 0x9f, 0x2c, 0x35],
    &[0x2c, 0xd0, 0xd3],
    &[0x2d, 0x57, 0x2d, 0x57],
    &[0x2f, 0xda, 0x2c, 0x84],
    &[0x2c, 0xbf, 0x2d, 0xb6, 0xad],
    &[0x2c, 0xd0, 0xad, 0x91, 0xb5],
    &[0x2d, 0xf0, 0x2f, 0x33, 0x2c, 0x35, 0xd4],
    &[0x2d, 0xf0, 0x2c, 0x84, 0x2e, 0x73, 0x2f, 0x69],
    &[],
    &[0x2c, 0xa6, 0x2e, 0x91, 0x2d, 0x67, 0xd4],
    &[0x2c, 0xec, 0x2d, 0x5f],
    &[0x2d, 0x81, 0x2f, 0xba],
    &[0x2d, 0xfe, 0x2c, 0x89],
    &[0x2c, 0x75, 0x2c, 0x89],
    &[0x2c, 0x38, 0x2c, 0x89],
];

/// Default names that differ from the English ones. Seen in saves the game wrote; Italian has none.
const FRENCH_NAMES: [(usize, &str); 4] = [(8, "Valefore"), (15, "Maria"), (16, "Samanta"), (17, "Anabella")];
const GERMAN_NAMES: [(usize, &str); 6] = [(7, "Seymor"), (8, "Valfaris"), (14, "Yojinbo"), (15, "Mug"), (16, "Dug"), (17, "Rug")];
const SPANISH_NAMES: [(usize, &str); 1] = [(13, "Ánima")];

/// The question mark. A character without a name yet is called "????", in French "???" and in German "?????".
const QUESTION_MARK: u8 = 0x4f;

fn unknown_name(lang: Option<Language>) -> &'static [u8] {
    const MARKS: [u8; 5] = [QUESTION_MARK; 5];
    match lang {
        Some(Language::French) => &MARKS[..3],
        Some(Language::German) => &MARKS,
        _ => &MARKS[..4],
    }
}

/// The game's own name for a character in this language, or the English one if it isn't known. That is enough: the game
/// shows its own name for any name marked as default, whatever the save has.
fn name_in(lang: Language, ch: usize) -> Vec<u8> {
    let european = |own: &[(usize, &str)]| crate::text::encode(own.iter().find(|n| n.0 == ch).map_or(CHARACTERS[ch], |n| n.1));
    let stored = |names: [&[u8]; CHARACTER_COUNT]| if names[ch].is_empty() { european(&[]) } else { names[ch].to_vec() };
    match lang {
        Language::English | Language::Italian => european(&[]),
        Language::French => european(&FRENCH_NAMES),
        Language::German => european(&GERMAN_NAMES),
        Language::Spanish => european(&SPANISH_NAMES),
        Language::Japanese => stored(JAPANESE_NAMES),
        Language::Korean => stored(KOREAN_NAMES),
        Language::TraditionalChinese => stored(CHINESE_NAMES),
    }
}

/// A character's name as it is stored.
fn name_bytes(save: &Save, ch: usize) -> &[u8] {
    let slot = &save.buf[name_offset(ch)..][..NAME_LANGUAGE];
    &slot[..slot.iter().position(|&b| b == 0).unwrap_or(slot.len())]
}

/// The language a character's name was written in, and whether it is marked as the default one. `None` if these two
/// bytes hold something else: PS2 saves, and Steam files converted from one by older versions of this editor, have
/// leftovers of other names there.
pub(crate) fn name_marks(save: &Save, ch: usize) -> Option<(Language, bool)> {
    let slot = &save.buf[name_offset(ch)..];
    let language = Language::from_byte(slot[NAME_LANGUAGE])?;
    (slot[NAME_IS_DEFAULT] <= 1).then_some((language, slot[NAME_IS_DEFAULT] == 1))
}

fn has_japanese_name(save: &Save, ch: usize) -> bool {
    !JAPANESE_NAMES[ch].is_empty() && name_bytes(save, ch) == JAPANESE_NAMES[ch]
}

/// Whether at least one character has the English default name, and nobody the Japanese one.
fn has_english_names(save: &Save) -> bool {
    let english = |ch| name_in(Language::English, ch) == name_bytes(save, ch);
    (0..CHARACTER_COUNT).any(english) && !(0..CHARACTER_COUNT).any(|ch| has_japanese_name(save, ch))
}

/// Whether the name is one the game gives, in any language it is known in, or none at all.
pub fn is_default_name(save: &Save, ch: usize) -> bool {
    let name = name_bytes(save, ch);
    name.is_empty() || is_unnamed(save, ch) || Language::ALL.into_iter().any(|l| name_in(l, ch) == name)
}

/// The game's own name for a character as this save would store it, or `None` if its language isn't known.
fn default_name(save: &Save, ch: usize) -> Option<Vec<u8>> {
    Some(match Language::from_byte(stored(save))? {
        // PS2-size saves can say Japanese next to English names, so the names decide.
        Language::Japanese if !(0..CHARACTER_COUNT).any(|c| has_japanese_name(save, c)) => name_in(Language::English, ch),
        lang => name_in(lang, ch),
    })
}

/// True while the character is called "????", in any language.
pub fn is_unnamed(save: &Save, ch: usize) -> bool {
    let name = name_bytes(save, ch);
    (3..=5).contains(&name.len()) && name.iter().all(|&b| b == QUESTION_MARK)
}

fn put_name(save: &mut Save, ch: usize, name: &[u8]) {
    let slot = name_offset(ch);
    save.buf[slot..slot + name.len()].copy_from_slice(name);
    save.buf[slot + name.len()] = 0;
}

/// Turn "????" into the character's default name, or with `named` false the other way around. A name
/// the player chose stays, and so does everything if the default name isn't known.
pub(crate) fn set_named(save: &mut Save, ch: usize, named: bool) {
    let Some(default) = default_name(save, ch) else { return };
    let slot = name_offset(ch);
    if named != is_unnamed(save, ch) || !is_default_name(save, ch) {
        return;
    }
    let unknown = unknown_name(Language::from_byte(stored(save)));
    put_name(save, ch, if named { &default } else { unknown });
    if name_marks(save, ch).is_some() {
        save.buf[slot + NAME_IS_DEFAULT] = 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::SHIVA;
    use crate::fixtures::{early, later};
    use crate::misc::set_character_name;

    fn marks(s: &Save, ch: usize) -> [u8; 2] {
        [s.buf[name_offset(ch) + NAME_LANGUAGE], s.buf[name_offset(ch) + NAME_IS_DEFAULT]]
    }

    /// The fixture with what PS2-size saves have in these places.
    fn ps2() -> Save {
        let mut s = later();
        s.buf[LANGUAGE_OFFSET] = 0;
        s.buf[ENGLISH_OPTION_BYTE] = 1;
        s.buf[ENGLISH_OPTION_BIT] |= 1;
        for ch in 0..CHARACTER_COUNT {
            s.buf[name_offset(ch) + NAME_LANGUAGE..][..2].copy_from_slice(&[0x74, 0x75]);
        }
        s
    }

    #[test]
    fn bytes_and_names_round_trip() {
        for l in Language::ALL {
            assert_eq!(Language::from_byte(l.byte()), Some(l));
            assert_eq!(Language::parse(&l.name().to_lowercase()), Some(l));
        }
        assert_eq!(Language::from_byte(7), None);
    }

    #[test]
    fn game_written_saves_are_english_with_default_names() {
        for s in [early(), later()] {
            assert_eq!(stored_name(&s), "English");
            for ch in 0..CHARACTER_COUNT {
                assert_eq!(marks(&s, ch), [1, 1]);
                assert!(is_default_name(&s, ch), "{ch}");
            }
        }
    }

    #[test]
    fn same_language_or_ps2_target_changes_nothing() {
        for (source, target, l) in [
            (Platform::Steam, Platform::Steam, Some(Language::English)),
            (Platform::Steam, Platform::Switch, None),
            (Platform::Steam, Platform::Ps2, Some(Language::German)),
        ] {
            let mut s = later();
            assert_eq!(apply(&mut s, source, target, l), None);
            assert!(s.buf == later().buf);
        }
    }

    #[test]
    fn ps2_save_becomes_what_the_game_writes_in_english() {
        let mut s = ps2();
        assert_eq!(apply(&mut s, Platform::Ps2, Platform::Steam, Some(Language::English)), Some(vec![]));
        assert!(s.buf == later().buf);
    }

    #[test]
    fn names_decide_the_language_of_a_ps2_save() {
        let mut s = ps2();
        assert_eq!(detected(&s, Platform::Ps2), Some(Language::English));
        assert_eq!(detected_name(&s, Platform::Ps2), "English");
        // On the other platforms the byte is right.
        assert_eq!(detected(&s, Platform::Steam), Some(Language::Japanese));
        set_character_name(&mut s, 0, "Shuyin").unwrap();
        assert_eq!(detected(&s, Platform::Ps2), Some(Language::English), "the other names are still English");
        for ch in 0..CHARACTER_COUNT {
            set_character_name(&mut s, ch, "Shuyin").unwrap();
        }
        assert_eq!(detected(&s, Platform::Ps2), Some(Language::Japanese), "nothing says English");
        assert_eq!(detected(&in_language(Language::Japanese), Platform::Ps2), Some(Language::Japanese));
        let mut s = ps2();
        s.buf[LANGUAGE_OFFSET] = 7;
        assert_eq!((detected(&s, Platform::Ps2), detected_name(&s, Platform::Ps2)), (None, stored_name(&s)));
    }

    #[test]
    fn japanese_default_names_become_english() {
        let mut s = later();
        s.buf[LANGUAGE_OFFSET] = 0;
        for (ch, name) in JAPANESE_NAMES.iter().enumerate() {
            let slot = name_offset(ch);
            s.buf[slot..slot + name.len()].copy_from_slice(name);
            if !name.is_empty() {
                s.buf[slot + name.len()] = 0;
            }
            s.buf[slot + NAME_LANGUAGE] = 0;
        }
        assert_eq!(apply(&mut s, Platform::Steam, Platform::Steam, Some(Language::English)), Some(vec![]));
        for (ch, name) in CHARACTERS.iter().enumerate() {
            assert_eq!(crate::misc::character_name(&s, ch).unwrap(), *name);
            assert_eq!(marks(&s, ch), [1, 1]);
        }
    }

    /// The names of a save in `lang`, as the game stores them. Shiva has none yet.
    fn in_language(lang: Language) -> Save {
        let mut s = later();
        s.buf[LANGUAGE_OFFSET] = lang.byte();
        for ch in 0..CHARACTER_COUNT {
            let name = if ch == SHIVA { unknown_name(Some(lang)).to_vec() } else { name_in(lang, ch) };
            put_name(&mut s, ch, &name);
            s.buf[name_offset(ch) + NAME_LANGUAGE] = lang.byte();
        }
        s
    }

    #[test]
    fn default_names_follow_the_language() {
        let name = |s: &Save, ch: usize| crate::misc::character_name(s, ch).unwrap();
        for (lang, valefor, anima, mindy, shiva) in [
            (Language::French, "Valefore", "Anima", "Anabella", "???"),
            (Language::German, "Valfaris", "Anima", "Rug", "?????"),
            (Language::Spanish, "Valefor", "Ánima", "Mindy", "????"),
            (Language::Italian, "Valefor", "Anima", "Mindy", "????"),
        ] {
            let mut s = in_language(Language::English);
            apply(&mut s, Platform::Steam, Platform::Steam, Some(lang)).unwrap();
            assert_eq!([8, 13, 17, SHIVA].map(|ch| name(&s, ch)), [valefor, anima, mindy, shiva]);
        }
        // Between any two languages, no default name is taken for a custom one.
        for from in Language::ALL {
            for to in Language::ALL.into_iter().filter(|&to| to != from) {
                let mut s = in_language(from);
                assert_eq!(apply(&mut s, Platform::Steam, Platform::Steam, Some(to)), Some(vec![]), "{from:?} {to:?}");
                for ch in 0..CHARACTER_COUNT {
                    assert_eq!(name_bytes(&s, ch), name_bytes(&in_language(to), ch), "{from:?} {to:?} {ch}");
                }
            }
        }
    }

    #[test]
    fn unnamed_is_only_question_marks() {
        for (name, unnamed) in [("???", true), ("????", true), ("?????", true), ("?", false), ("???a", false), ("Shiva", false)] {
            let mut s = later();
            set_character_name(&mut s, SHIVA, name).unwrap();
            assert_eq!(is_unnamed(&s, SHIVA), unnamed, "{name}");
        }
    }

    #[test]
    fn custom_names_are_kept() {
        let mut s = ps2();
        set_character_name(&mut s, 0, "Shuyin").unwrap();
        assert_eq!(marks(&s, 0), [0x74, 0x75], "leftovers are not touched by a rename");
        assert_eq!(apply(&mut s, Platform::Ps2, Platform::Steam, Some(Language::French)), Some(vec![0]));
        assert_eq!((marks(&s, 0), marks(&s, 1)), ([2, 0], [2, 1]));

        let mut s = later();
        set_character_name(&mut s, 0, "Shuyin").unwrap();
        assert_eq!(marks(&s, 0), [1, 0]);
        assert_eq!(apply(&mut s, Platform::Steam, Platform::Steam, Some(Language::Korean)), Some(vec![0]));
        assert_eq!((marks(&s, 0), marks(&s, 1)), ([1, 0], [9, 1]));
    }
}
