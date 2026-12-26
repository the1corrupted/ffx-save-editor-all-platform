//! Tests of `ffx-gui/src/languages.rs`.

use super::*;

/// The languages of the game, but for English.
const GAME: [&str; 7] = ["fr", "de", "it", "es", "ja", "zh-Hant", "ko"];

fn picked<'a>(wanted: &str, have: &[&'a str]) -> &'a str {
    let wanted: Vec<String> = wanted.split(' ').filter(|w| !w.is_empty()).map(String::from).collect();
    pick(&wanted, have, |t| t).copied().unwrap_or("English")
}

/// What the app does today, whatever the system's language is.
#[test]
fn everyone_gets_english_without_packs() {
    for system in ["", "en-US", "es-MX", "es", "fr-CA", "ja-JP", "zh-Hant-TW", "ko-KR en-US", "C"] {
        assert_eq!(picked(system, &[]), "English", "{system}");
    }
    follow_system();
    assert_eq!(translate::tr("Save"), "Save");
    assert_eq!(help(), help::ENGLISH);
}

#[test]
fn a_pack_is_found_by_the_systems_language() {
    for (system, pack) in [
        ("es-MX", "es"),
        ("es-ES", "es"),
        ("es-419", "es"),
        ("es", "es"),
        ("ES_mx", "es"),
        ("fr-CA", "fr"),
        ("de-AT", "de"),
        ("it-IT", "it"),
        ("ja-JP", "ja"),
        ("ko-KR", "ko"),
        ("zh-TW", "zh-Hant"),
        ("zh-Hant-HK", "zh-Hant"),
        ("zh-HK", "zh-Hant"),
        // Simplified Chinese isn't a language of the game, and the two aren't the same.
        ("zh-CN", "English"),
        ("zh-Hans-HK", "English"),
        ("en-US", "English"),
        ("en-GB", "English"),
        ("pl-PL", "English"),
        ("C", "English"),
        ("POSIX", "English"),
        ("", "English"),
    ] {
        assert_eq!(picked(system, &GAME), pack, "{system}");
    }
}

/// Systems list more than one language. Someone who has English first wants English.
#[test]
fn the_order_of_the_systems_languages_counts() {
    assert_eq!(picked("pl-PL es-ES en-US", &GAME), "es");
    assert_eq!(picked("en-US es-MX", &GAME), "English");
    assert_eq!(picked("pl-PL en-US es-MX", &GAME), "English");
    assert_eq!(picked("fr-CA es-MX", &["es"]), "es");
    assert_eq!(picked("es-MX", &["fr"]), "English");
}

#[test]
fn the_same_region_wins() {
    let have = ["pt-PT", "pt-BR"];
    assert_eq!(picked("pt-BR", &have), "pt-BR");
    assert_eq!(picked("pt-PT", &have), "pt-PT");
    assert_eq!(picked("pt-AO", &have), "pt-PT");
}

#[test]
fn every_pack_is_sound() {
    let topics = |md: &str| md.lines().filter(|l| l.starts_with("# ")).count();
    for t in TRANSLATIONS {
        let (_, problems) = Pack::read(&t.texts).unwrap_or_else(|e| panic!("{}: {e}", t.tag));
        assert!(problems.is_empty(), "{}: {problems:#?}", t.tag);
        assert_eq!(topics(t.help.unwrap_or(help::ENGLISH)), topics(help::ENGLISH), "the topics of the help in {}", t.tag);
    }
}
