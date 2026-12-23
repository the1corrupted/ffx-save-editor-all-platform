//! The editor's text in other languages.
//!
//! The English text in the code is also the key: `tr("Save")` gives the text a language pack has for "Save", or
//! "Save" itself if there is no pack or the pack leaves it out. A pack is a gettext `.po` file, which every
//! translation tool can edit. docs/DEVELOPMENT.md says how to write text that can be translated, and how to add a
//! language.
//!
//! * `tr("Save")` for a fixed text, and for a name from a table: `tr(item.name)`.
//! * `tr!("Added a copy in {slot}", slot = name)` for a text with values in it. A translation can put them in any order.
//! * `trn!(n, "{n} byte", "{n} bytes", n)` where the text depends on a number.
//! * `tr_in("list", "None")` for a word that needs a hint, or that other languages need two words for.
//! * `msg!("Save")` marks a text in a constant for the translators. It has to go through `tr` where it is shown.

use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::Mutex;

pub use crate::{msg, tr, trn};

/// The translations of one language.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pack {
    /// By `key`. More than one text where the English has a singular and a plural.
    texts: HashMap<String, Vec<String>>,
    /// Which of them to use for `n`, as in the file's header, such as "n != 1".
    plural: String,
}

thread_local! {
    /// The pack in use. egui draws everything on one thread, and the tests can each have their own.
    static CURRENT: Cell<Option<&'static Pack>> = const { Cell::new(None) };
}

/// Use a pack from now on, or English. A pack is kept for as long as the program runs, so load each only once.
pub fn set(pack: Option<&'static Pack>) {
    CURRENT.set(pack);
}

fn key(context: &str, text: &str) -> String {
    if context.is_empty() { text.to_string() } else { format!("{context}\u{4}{text}") }
}

/// What the pack in use has for a text. For the macros.
pub fn find(text: &str) -> Option<&'static str> {
    CURRENT.get()?.texts.get(text)?.first().map(String::as_str)
}

/// What the pack in use has for a text with a number in it. For the macros.
pub fn find_plural(one: &str, n: u64) -> Option<&'static str> {
    let pack = CURRENT.get()?;
    pack.texts.get(one)?.get(plural_form(&pack.plural, n)?).map(String::as_str)
}

/// A text in the language in use.
pub fn tr(text: &str) -> &str {
    find(text).unwrap_or(text)
}

/// `tr` for a text that means different things in different places. `context` tells the translator which one this is.
pub fn tr_in<'a>(context: &str, text: &'a str) -> &'a str {
    // Without a pack there is nothing to look up, so no key to put together either.
    CURRENT.get().and_then(|p| p.texts.get(&key(context, text))?.first()).map_or(text, String::as_str)
}

/// Texts one after another, with the language's own comma between them.
pub fn list<T: AsRef<str>>(items: &[T]) -> String {
    let items: Vec<&str> = items.iter().map(AsRef::as_ref).collect();
    items.join(tr_in("between the items of a list", ", "))
}

/// A number to read, with the language's own separator: 1234567 is "1,234,567" in English. Not for fields, addresses,
/// story numbers and file names.
pub fn thousands(n: impl Into<u64>) -> String {
    let (digits, separator) = (n.into().to_string(), tr_in("between the thousands of a number", ","));
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(separator);
        }
        out.push(d);
    }
    out
}

/// A translation with each `{name}` replaced by its value. For the macros.
pub fn fill(text: &str, values: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some((before, name, after)) = placeholder(rest) {
        out.push_str(before);
        if let Some((_, v)) = values.iter().find(|(n, _)| *n == name) {
            out.push_str(&v.to_string());
        }
        rest = after;
    }
    out + rest
}

/// The first `{name}` in a text, with what is before and after it.
fn placeholder(text: &str) -> Option<(&str, &str, &str)> {
    let (before, rest) = text.split_once('{')?;
    let (name, after) = rest.split_once('}')?;
    Some((before, name, after))
}

/// The names of the values a text has room for, in the order of the alphabet.
pub fn placeholders(mut text: &str) -> Vec<&str> {
    let mut names = vec![];
    while let Some((_, name, after)) = placeholder(text) {
        names.push(name);
        text = after;
    }
    names.sort_unstable();
    names.dedup();
    names
}

/// A text with values in it, in the language in use: `tr!("{who} is in slot {slot}", who = name, slot)`. In English this
/// is `format!`, which checks the names when it compiles.
#[macro_export]
macro_rules! tr {
    (@value $name:ident) => { $name };
    (@value $name:ident $value:expr) => { $value };
    ($text:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {
        match $crate::translate::find($text) {
            None => format!($text, $($name = $crate::tr!(@value $name $($value)?)),+),
            Some(t) => $crate::translate::fill(t, &[$((stringify!($name), &$crate::tr!(@value $name $($value)?) as &dyn std::fmt::Display)),+]),
        }
    };
}

/// `tr!` for a text that depends on a number, given first: `trn!(n, "{n} byte", "{n} bytes", n)`. Both texts need the same
/// values. Other languages can have more forms than two.
#[macro_export]
macro_rules! trn {
    ($n:expr, $one:literal, $many:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {{
        let number = $n as u64;
        match $crate::translate::find_plural($one, number) {
            None if number == 1 => format!($one, $($name = $crate::tr!(@value $name $($value)?)),+),
            None => format!($many, $($name = $crate::tr!(@value $name $($value)?)),+),
            Some(t) => $crate::translate::fill(t, &[$((stringify!($name), &$crate::tr!(@value $name $($value)?) as &dyn std::fmt::Display)),+]),
        }
    }};
}

/// Marks a text in a constant for the translators. It stays English until it goes through `tr`.
#[macro_export]
macro_rules! msg {
    ($text:literal) => {
        $text
    };
}

/// Something made of translated text that is worked out once for each language and kept.
pub struct PerLanguage<T: 'static>(Mutex<Vec<(usize, &'static T)>>);

impl<T> PerLanguage<T> {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        PerLanguage(Mutex::new(Vec::new()))
    }

    pub fn get(&self, make: impl FnOnce() -> T) -> &'static T {
        // Packs are never dropped, so the address tells them apart.
        let language = CURRENT.get().map_or(0, |p| std::ptr::from_ref(p).addr());
        let mut made = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, t)) = made.iter().find(|(l, _)| *l == language) {
            return t;
        }
        let t: &'static T = Box::leak(Box::new(make()));
        made.push((language, t));
        t
    }
}

// ------------------------------------------------------------------ reading a pack

/// One entry of a `.po` file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Message {
    pub context: String,
    pub text: String,
    /// The plural in English, if the text depends on a number.
    pub plural: String,
    /// The translations: one, or one for each form of the plural.
    pub translations: Vec<String>,
}

impl Pack {
    /// Read a pack from its `.po` files: the editor's own text and the game's words. What can't be used (a value the English
    /// text doesn't have, a form of the plural too few) is left out, so that it shows in English, and listed.
    pub fn read(files: &[&str]) -> Result<(Pack, Vec<String>), String> {
        let (mut pack, mut problems) = (Pack::default(), vec![]);
        for file in files {
            for m in messages(file)? {
                if m.text.is_empty() {
                    pack.plural = plural_rule(m.translations.first().map_or("", String::as_str)).unwrap_or(pack.plural);
                } else if m.translations.iter().any(|t| !t.is_empty()) {
                    match pack.check(&m) {
                        Some(why) => problems.push(format!("{:?}: {why}", m.text)),
                        None => drop(pack.texts.insert(key(&m.context, &m.text), m.translations)),
                    }
                }
            }
        }
        Ok((pack, problems))
    }

    /// Why a translation can't be used.
    fn check(&self, m: &Message) -> Option<String> {
        let known = placeholders(&m.text);
        let unknown = m.translations.iter().flat_map(|t| placeholders(t)).find(|p| !known.contains(p));
        if let Some(p) = unknown {
            return Some(format!("{{{p}}} isn't in the English text"));
        }
        let missing = |&n: &u64| plural_form(&self.plural, n).and_then(|i| m.translations.get(i)).is_none_or(String::is_empty);
        // Any rule in use repeats within the first 200 numbers.
        let missing = if m.plural.is_empty() { None } else { (0..200).find(missing) };
        missing.map(|n| format!("no text for {n}, or no Plural-Forms in the header"))
    }
}

/// The rule in "Plural-Forms: nplurals=2; plural=(n != 1);".
fn plural_rule(header: &str) -> Option<String> {
    let line = header.lines().find_map(|l| l.strip_prefix("Plural-Forms:"))?;
    let rule = line.split(';').find_map(|p| p.trim().strip_prefix("plural"))?;
    Some(rule.trim_start().strip_prefix('=')?.trim().to_string())
}

/// Every entry of a `.po` file, its header first. Entries marked as fuzzy, whose English text has changed, are left out.
pub fn messages(file: &str) -> Result<Vec<Message>, String> {
    let mut out: Vec<Message> = vec![];
    let mut now: Option<Message> = None;
    let (mut fuzzy, mut skip) = (false, false);
    // The part that a line with nothing but a string goes on with.
    let mut part = "";
    let mut form = 0;
    let done = |now: &mut Option<Message>, skip: bool, out: &mut Vec<Message>| {
        // The header counts even while a translator still has it marked.
        out.extend(now.take().filter(|m| !skip || m.text.is_empty()));
    };
    for (i, line) in file.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.trim();
        let bad = || format!("line {}: {line}", i + 1);
        if let Some(comment) = line.strip_prefix('#') {
            fuzzy |= comment.starts_with(',') && comment.contains("fuzzy");
            continue;
        }
        if line.is_empty() {
            continue;
        }
        let (word, string) = line.split_at(line.find('"').ok_or_else(bad)?);
        let string = unescape(string).ok_or_else(bad)?;
        let word = word.trim();
        if word == "msgctxt" || word == "msgid" && part != "msgctxt" {
            done(&mut now, skip, &mut out);
            now = Some(Message::default());
            skip = std::mem::take(&mut fuzzy);
        }
        let m = now.as_mut().ok_or_else(bad)?;
        match word {
            "" => {}
            "msgctxt" | "msgid" | "msgid_plural" => part = if word == "msgctxt" { "msgctxt" } else if word == "msgid" { "msgid" } else { "msgid_plural" },
            _ => {
                let n = word.strip_prefix("msgstr").ok_or_else(bad)?;
                form = if n.is_empty() { 0 } else { n.trim_matches(['[', ']']).parse().ok().filter(|&n: &usize| n < 10).ok_or_else(bad)? };
                m.translations.resize(m.translations.len().max(form + 1), String::new());
                part = "msgstr";
            }
        }
        match part {
            "msgctxt" => m.context.push_str(&string),
            "msgid" => m.text.push_str(&string),
            "msgid_plural" => m.plural.push_str(&string),
            _ => m.translations.get_mut(form).ok_or_else(bad)?.push_str(&string),
        }
    }
    done(&mut now, skip, &mut out);
    Ok(out)
}

/// What a string in quotes stands for.
fn unescape(quoted: &str) -> Option<String> {
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        out.push(match c {
            '\\' => match chars.next()? {
                'n' => '\n',
                't' => '\t',
                c @ ('"' | '\\') => c,
                _ => return None,
            },
            '"' => return None,
            c => c,
        });
    }
    Some(out)
}

/// Which form of the plural a rule picks for `n`. The rules are C expressions, such as "n==1 ? 0 : n<5 ? 1 : 2".
fn plural_form(rule: &str, n: u64) -> Option<usize> {
    let mut r = Rule { rest: rule, n };
    let form = r.choice()?;
    r.rest.trim_start().is_empty().then_some(form as usize)
}

struct Rule<'a> {
    rest: &'a str,
    n: u64,
}

/// The operators, from the loosest to the tightest. A longer one comes before its own beginning.
const OPERATORS: [&[&str]; 5] = [&["||"], &["&&"], &["==", "!="], &["<=", ">=", "<", ">"], &["%"]];

impl Rule<'_> {
    fn take(&mut self, what: &str) -> bool {
        let rest = self.rest.trim_start();
        let found = rest.strip_prefix(what);
        self.rest = found.unwrap_or(rest);
        found.is_some()
    }

    fn choice(&mut self) -> Option<u64> {
        let test = self.binary(0)?;
        if !self.take("?") {
            return Some(test);
        }
        let yes = self.choice()?;
        let no = self.take(":").then(|| self.choice())??;
        Some(if test != 0 { yes } else { no })
    }

    fn binary(&mut self, level: usize) -> Option<u64> {
        let Some(operators) = OPERATORS.get(level) else { return self.value() };
        let mut a = self.binary(level + 1)?;
        while let Some(op) = operators.iter().find(|op| self.take(op)) {
            let b = self.binary(level + 1)?;
            a = match *op {
                "%" => a.checked_rem(b)?,
                "||" => (a != 0 || b != 0).into(),
                "&&" => (a != 0 && b != 0).into(),
                "==" => (a == b).into(),
                "!=" => (a != b).into(),
                "<=" => (a <= b).into(),
                ">=" => (a >= b).into(),
                "<" => (a < b).into(),
                _ => (a > b).into(),
            };
        }
        Some(a)
    }

    fn value(&mut self) -> Option<u64> {
        if self.take("(") {
            let v = self.choice()?;
            return self.take(")").then_some(v);
        }
        if self.take("n") {
            return Some(self.n);
        }
        let rest = self.rest;
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        self.rest = &rest[digits..];
        rest[..digits].parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "msgid \"\"\nmsgstr \"\"\n\"Language: pl\\n\"\n\"Plural-Forms: nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);\\n\"\n";

    fn with(entries: &str, check: impl FnOnce(Vec<String>)) {
        let (pack, problems) = Pack::read(&[&format!("{HEADER}\n{entries}")]).unwrap();
        set(Some(Box::leak(Box::new(pack))));
        check(problems);
        set(None);
    }

    #[test]
    fn without_a_pack_everything_is_english() {
        assert_eq!(tr("Save"), "Save");
        assert_eq!(tr_in("menu", "Save"), "Save");
        assert_eq!(tr!("{who} is in slot {slot}", slot = 1 + 2, who = "Tidus"), "Tidus is in slot 3");
        let n = 1;
        assert_eq!(trn!(n, "{n} byte", "{n} bytes", n), "1 byte");
        assert_eq!(trn!(0, "{n} byte", "{n} bytes", n = 0), "0 bytes");
        assert_eq!([0, 999, 1000, 68_622, 1_234_567].map(|n: u32| thousands(n)), ["0", "999", "1,000", "68,622", "1,234,567"]);
        assert_eq!(list(&["a", "b"]), "a, b");
    }

    #[test]
    fn a_pack_replaces_texts_and_leaves_out_what_it_lacks() {
        let entries = r#"
# A comment
#: src/main.rs
msgid "Save"
msgstr "Zapisz"

msgctxt "menu"
msgid "Save"
msgstr "Zapisz to"

msgid "{who} is in slot {slot}"
msgstr ""
"Miejsce {slot}:\n"
"\"{who}\""

msgid "{n} byte"
msgid_plural "{n} bytes"
msgstr[0] "{n} bajt"
msgstr[1] "{n} bajty"
msgstr[2] "{n} bajtów"

msgid "Open"
msgstr ""

#, fuzzy
msgid "Quit"
msgstr "Old"

msgid "Undo"
msgstr "Cofnij"

msgctxt "between the thousands of a number"
msgid ","
msgstr " "
"#;
        with(entries, |problems| {
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!((tr("Save"), tr_in("menu", "Save"), tr_in("other", "Save")), ("Zapisz", "Zapisz to", "Save"));
            assert_eq!((tr("Open"), tr("Quit"), tr("Undo")), ("Open", "Quit", "Cofnij"));
            assert_eq!(tr!("{who} is in slot {slot}", who = "Tidus", slot = 3), "Miejsce 3:\n\"Tidus\"");
            let bytes = [1, 2, 5, 12, 22, 101].map(|n| trn!(n, "{n} byte", "{n} bytes", n));
            assert_eq!(thousands(1_234_567u32), "1 234 567");
            assert_eq!(bytes, ["1 bajt", "2 bajty", "5 bajtów", "12 bajtów", "22 bajty", "101 bajtów"]);
        });
    }

    #[test]
    fn a_mistake_in_a_pack_shows_in_english() {
        let entries = "msgid \"Slot {slot}\"\nmsgstr \"Miejsce {miejsce}\"\n\nmsgid \"{n} byte\"\nmsgid_plural \"{n} bytes\"\nmsgstr[0] \"{n} bajt\"\n";
        with(entries, |problems| {
            assert_eq!(problems.len(), 2, "{problems:?}");
            assert_eq!(tr!("Slot {slot}", slot = 3), "Slot 3");
            assert_eq!(trn!(2, "{n} byte", "{n} bytes", n = 2), "2 bytes");
        });
        for broken in ["msgid \"a", "msgstr \"a\"", "nonsense", "msgid \"a\"\nmsgstr[x] \"b\"", "msgid \"\\q\""] {
            assert!(Pack::read(&[broken]).is_err(), "{broken}");
        }
    }

    #[test]
    fn plural_rules() {
        let forms = |rule: &str| [0, 1, 2, 5, 11, 21].map(|n| plural_form(rule, n));
        assert_eq!(forms("0"), [Some(0); 6]);
        assert_eq!(forms("n != 1"), [1, 0, 1, 1, 1, 1].map(Some));
        assert_eq!(forms("(n > 1)"), [0, 0, 1, 1, 1, 1].map(Some));
        assert_eq!(forms("n%10==1 && n%100!=11 ? 0 : 1"), [1, 0, 1, 1, 1, 0].map(Some));
        for bad in ["", "n +", "n % 0", "(n", "x", "n ? 1", "n n"] {
            assert_eq!(plural_form(bad, 3), None, "{bad}");
        }
    }

    #[test]
    fn what_is_kept_for_each_language_follows_the_language() {
        static KEPT: PerLanguage<String> = PerLanguage::new();
        let get = || KEPT.get(|| tr("Save").to_string());
        assert_eq!(get(), "Save");
        with("msgid \"Save\"\nmsgstr \"Zapisz\"\n", |_| assert_eq!(get(), "Zapisz"));
        assert!(std::ptr::eq(get(), get()) && get() == "Save");
    }
}
