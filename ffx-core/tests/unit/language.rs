//! Tests of `ffx-core/src/language.rs`.

use super::*;
use crate::edit::SHIVA;
use crate::tests::fixtures::{early, later};
use crate::misc::set_character_name;

fn marks(s: &Save, ch: usize) -> [u8; 2] {
    [s.bytes()[name_offset(ch) + NAME_LANGUAGE], s.bytes()[name_offset(ch) + NAME_IS_DEFAULT]]
}

/// The fixture with what PS2-size saves have in these places.
fn ps2() -> Save {
    let mut s = later();
    s.bytes_mut()[LANGUAGE_OFFSET] = 0;
    s.english_option = 1;
    s.settings_3.0[0] |= 1;
    for ch in 0..CHARACTER_COUNT {
        s.bytes_mut()[name_offset(ch) + NAME_LANGUAGE..][..2].copy_from_slice(&[0x74, 0x75]);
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
        assert!(s.bytes() == later().bytes());
    }
}

#[test]
fn ps2_save_becomes_what_the_game_writes_in_english() {
    let mut s = ps2();
    assert_eq!(apply(&mut s, Platform::Ps2, Platform::Steam, Some(Language::English)), Some(vec![]));
    assert!(s.bytes() == later().bytes());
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
    s.bytes_mut()[LANGUAGE_OFFSET] = 7;
    assert_eq!((detected(&s, Platform::Ps2), detected_name(&s, Platform::Ps2)), (None, stored_name(&s)));
}

#[test]
fn japanese_default_names_become_english() {
    let mut s = later();
    s.bytes_mut()[LANGUAGE_OFFSET] = 0;
    for (ch, name) in JAPANESE_NAMES.iter().enumerate() {
        let slot = name_offset(ch);
        s.bytes_mut()[slot..slot + name.len()].copy_from_slice(name);
        if !name.is_empty() {
            s.bytes_mut()[slot + name.len()] = 0;
        }
        s.bytes_mut()[slot + NAME_LANGUAGE] = 0;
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
    s.bytes_mut()[LANGUAGE_OFFSET] = lang.byte();
    for ch in 0..CHARACTER_COUNT {
        let name = if ch == SHIVA { unknown_name(Some(lang)).to_vec() } else { name_in(lang, ch) };
        put_name(&mut s, ch, &name);
        s.bytes_mut()[name_offset(ch) + NAME_LANGUAGE] = lang.byte();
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
