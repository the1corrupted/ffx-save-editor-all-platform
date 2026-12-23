//! The languages the editor itself is in. It follows the system: the first language there that has a pack here, or
//! English. There is nothing to set.
//!
//! A pack is three files in `languages/`, built into the app. docs/DEVELOPMENT.md says how to add one.

use crate::help;
use ffx_core::translate::{self, Pack};
use std::cell::Cell;

/// The editor in a language other than English.
struct Translation {
    /// The language as in "es" or "zh-Hant".
    tag: &'static str,
    /// The editor's own text, and the game's words.
    texts: [&'static str; 2],
    /// `help.md` with the same topics in the same order, once it is translated.
    help: Option<&'static str>,
}

/// None yet: the editor is in English for everyone.
const TRANSLATIONS: &[Translation] = &[];

thread_local! {
    static HELP: Cell<&'static str> = const { Cell::new(help::ENGLISH) };
}

/// The Help window's text.
pub fn help() -> &'static str {
    HELP.get()
}

/// Follow the system's language. Call it once, before any text is made.
pub fn follow_system() {
    let wanted: Vec<String> = sys_locale::get_locales().collect();
    let Some(t) = pick(&wanted, TRANSLATIONS, |t| t.tag) else { return };
    // The tests read every pack, so a broken one can't get here.
    let Ok((pack, _)) = Pack::read(&t.texts) else { return };
    translate::set(Some(Box::leak(Box::new(pack))));
    HELP.set(t.help.unwrap_or(help::ENGLISH));
}

/// Which translation to use for someone who wants these languages, the most wanted one first. None is English.
fn pick<'a, T>(wanted: &[String], have: &'a [T], tag: impl Fn(&T) -> &str) -> Option<&'a T> {
    for w in wanted.iter().map(|w| Tag::new(w)) {
        // "C" and "POSIX" are Linux's names for no language, which programs show as English.
        if matches!(w.language.as_str(), "en" | "c" | "posix") {
            return None;
        }
        // A translation for the same region if there is one, such as pt-BR and not pt-PT.
        let speaks = |region: bool| have.iter().find(|t| Tag::new(tag(t)).fits(&w, region));
        if let Some(t) = speaks(true).or_else(|| speaks(false)) {
            return Some(t);
        }
    }
    None
}

/// The parts of a language's name, such as "es-MX" or "zh-Hant-TW", in lower case.
struct Tag {
    language: String,
    region: Option<String>,
    /// Chinese in traditional characters, and not in simplified ones, which are as good as two languages here.
    traditional: bool,
}

impl Tag {
    fn new(tag: &str) -> Tag {
        let tag = tag.to_lowercase();
        let mut parts = tag.split(['-', '_']);
        let language = parts.next().unwrap_or("").to_string();
        let rest: Vec<&str> = parts.collect();
        let traditional = language == "zh" && !rest.contains(&"hans") && rest.iter().any(|p| matches!(*p, "hant" | "tw" | "hk" | "mo"));
        Tag { language, region: rest.iter().find(|p| p.len() == 2).map(|p| p.to_string()), traditional }
    }

    fn fits(&self, wanted: &Tag, region: bool) -> bool {
        self.language == wanted.language && self.traditional == wanted.traditional && (!region || self.region == wanted.region)
    }
}

#[cfg(test)]
mod tests {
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
}
