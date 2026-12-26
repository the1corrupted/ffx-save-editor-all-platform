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
#[path = "../tests/unit/languages.rs"]
mod tests;
