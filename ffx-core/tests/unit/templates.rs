//! Makes the lists of text that a translator fills in, `editor.pot` and `game.pot` in `languages/`:
//!
//!     UPDATE_TEMPLATES=1 cargo test -p ffx-core templates
//!
//! The editor's own text comes from the source, wherever it is marked for translation. The game's words come from the
//! tables. A text in both is only in `game.pot`, because one text has one translation.

use crate::{ability_types, actions, blitzball, chapter, edit, flags, misc, misc_flags, monsters, overdrive_modes, schema, sphere, supplies, tables, translate, unmapped};
use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::collections::HashSet;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

#[derive(Debug, Clone, PartialEq)]
struct Text {
    context: String,
    text: String,
    plural: String,
    /// The source files it is in, or the kind of word it is.
    places: Vec<String>,
}

#[derive(Default)]
struct Texts(Vec<Text>);

impl Texts {
    fn add(&mut self, place: &str, context: &str, text: &str, plural: &str) {
        if !text.chars().any(char::is_alphabetic) && context.is_empty() {
            return;
        }
        let Some(t) = self.0.iter_mut().find(|t| t.context == context && t.text == text) else {
            self.0.push(Text { context: context.into(), text: text.into(), plural: plural.into(), places: vec![place.into()] });
            return;
        };
        assert!(plural.is_empty() || t.plural.is_empty() || t.plural == plural, "{text:?} has two plurals");
        if t.plural.is_empty() {
            t.plural = plural.into();
        }
        if !t.places.iter().any(|p| p == place) {
            t.places.push(place.into());
        }
    }

    fn words(&mut self, kind: &str, words: impl IntoIterator<Item = &'static str>) {
        words.into_iter().for_each(|w| self.add(kind, "", w, ""));
    }

    fn has(&self, t: &Text) -> bool {
        self.0.iter().any(|o| o.context == t.context && o.text == t.text)
    }
}

// ------------------------------------------------------------------ the source

/// The strings at the start of a call's arguments, and whether there are any arguments at all.
fn strings(arguments: TokenStream) -> Vec<String> {
    let mut out = vec![];
    let mut tokens = arguments.into_iter();
    while let Some(TokenTree::Literal(l)) = tokens.next() {
        let Ok(s) = syn::parse_str::<syn::LitStr>(&l.to_string()) else { break };
        out.push(s.value());
        tokens.next();
    }
    out
}

fn read_source(file: &str, tokens: TokenStream, out: &mut Texts) {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let mut i = 0;
    while i < tokens.len() {
        let is = |at: usize, what: &str| tokens.get(at).is_some_and(|t| t.to_string() == what);
        let macro_call = is(i + 1, "!");
        if let (TokenTree::Ident(name), Some(TokenTree::Group(g))) = (&tokens[i], tokens.get(i + 1 + usize::from(macro_call))) {
            let defined = i > 0 && is(i - 1, "fn");
            if g.delimiter() == Delimiter::Parenthesis && !defined {
                let name = name.to_string();
                let all = strings(g.stream());
                match (name.as_str(), macro_call, all.as_slice()) {
                    ("tr", _, [text, ..]) | ("msg", true, [text, ..]) => out.add(file, "", text, ""),
                    ("tr_in", false, [context, text]) => out.add(file, context, text, ""),
                    ("tr_in", false, _) => panic!("{file}: tr_in needs two strings"),
                    ("msg", true, _) => panic!("{file}: msg! needs a string"),
                    _ => {}
                }
                if name == "trn" && macro_call {
                    // The number comes first, and can be any expression.
                    let parts: Vec<TokenTree> = g.stream().into_iter().collect();
                    let comma = parts.iter().position(|t| t.to_string() == ",").unwrap();
                    let all = strings(parts[comma + 1..].iter().cloned().collect());
                    let [one, many, ..] = all.as_slice() else { panic!("{file}: trn! needs two strings after a number without a comma") };
                    out.add(file, "", one, many);
                }
            }
        }
        if let TokenTree::Group(g) = &tokens[i] {
            read_source(file, g.stream(), out);
        }
        i += 1;
    }
}

/// Everything the source marks for translation, in the order of the files.
fn editor() -> Texts {
    let mut out = Texts::default();
    for dir in ["ffx-core/src", "ffx-gui/src"] {
        let mut files: Vec<PathBuf> = fs::read_dir(root().join(dir)).unwrap().map(|e| e.unwrap().path()).collect();
        files.retain(|p| p.extension().is_some_and(|e| e == "rs"));
        files.sort();
        for path in files {
            let name = path.file_name().unwrap().to_str().unwrap();
            // The command line is in English.
            if dir == "ffx-core/src" && name == "main.rs" {
                continue;
            }
            let source = fs::read_to_string(&path).unwrap();
            read_source(&format!("{dir}/{name}"), source.parse().unwrap(), &mut out);
        }
    }
    // Labels in tables that aren't the game's words.
    let place = "ffx-core/src/edit.rs";
    out.words(place, edit::CHARACTER_STATS.iter().chain([&edit::OVERDRIVE_GAUGE_MAX]).flat_map(|s| [s.label, s.short()]));
    out.words("ffx-core/src/tables.rs", [tables::ACTIVATION, tables::DAMAGE_FORMULAS, tables::AUTO_ABILITY_SLOTS].into_iter().flatten().map(|e| e.name));
    let place = "ffx-core/src/misc.rs";
    for g in misc::GROUPS {
        out.words(place, [g.title]);
        for f in g.fields {
            out.words(place, [f.label]);
            if let schema::Kind::Code(table) = f.kind {
                out.words(place, table.iter().map(|e| e.name));
            }
        }
        out.words(place, g.flags.iter().map(|f| f.label));
    }
    out.words("ffx-core/src/actions.rs", actions::MISC_ACTIONS.iter().map(|a| a.label));
    out.words("ffx-core/src/sphere.rs", sphere::CATEGORIES.iter().map(|c| c.0));
    let place = "ffx-core/src/blitzball.rs";
    use blitzball::{CONTRACT, EXPERIENCE, LEAGUE_GOALS, LEVEL, LOSSES, SALARY, TOURNAMENT_GOALS, WINS};
    out.words(place, [LEVEL, EXPERIENCE, CONTRACT, SALARY, LEAGUE_GOALS, TOURNAMENT_GOALS, WINS, LOSSES].map(|s| s.label));
    out.words(place, blitzball::POSITIONS.into_iter().chain(blitzball::PRIZES.map(|p| p.0)));
    out.words(place, [tables::BLITZ_LEAGUE_STATUS, tables::BLITZ_TOURNAMENT_STATUS, tables::YOJIMBO_MODES].into_iter().flatten().map(|e| e.name));
    // A field that has no tab yet shows in the list of changes.
    let new: Vec<_> = schema::fields().filter(|f| f.role == schema::Role::Edited).map(|f| f.label).filter(|l| !out.0.iter().any(|t| t.text == *l)).collect();
    out.words("ffx-core/src/schema.rs", new);
    let place = "ffx-core/src/unmapped.rs";
    out.words(place, unmapped::GROUPS.iter().map(|g| g.title));
    out.words(place, unmapped::NAMED.iter().chain(unmapped::PER_CHARACTER).flat_map(|n| [n.name, n.note]));
    out
}

// ------------------------------------------------------------------ the game's words

/// Names from the game, which have an official translation in most languages.
fn game() -> Texts {
    let mut out = Texts::default();
    let names = |table: &'static [tables::Entry]| table.iter().map(|e| e.name);
    let labels = |list: &'static [flags::Flag]| list.iter().map(|f| f.label);
    out.words("Character", edit::CHARACTERS.into_iter().chain(names(tables::PARTY_MEMBERS)));
    out.words("Stat", edit::BASE_STATS.iter().map(|s| s.short()));
    out.words("Item", names(tables::ITEMS).chain(supplies::ITEMS));
    out.words("Key item", misc_flags::KEY_ITEMS.iter().map(|f| f.label));
    out.words("Ability", labels(flags::CHARACTER_ABILITIES).chain(labels(flags::SPECIAL_ABILITIES)));
    out.words("Overdrive", labels(flags::OVERDRIVES));
    out.words("Overdrive mode", names(tables::OVERDRIVE_MODES).chain(labels(flags::OVERDRIVE_MODE_FLAGS)));
    out.words("Ability of a weapon or armor", names(tables::AUTO_ABILITIES));
    out.words("What an ability of a weapon or armor does", ability_types::game_texts());
    out.words("How an overdrive mode fills the gauge", overdrive_modes::game_texts());
    out.words("Weapon or armor", tables::EQUIPMENT_BY_CHARACTER.into_iter().flat_map(names));
    out.words("Look of a weapon or armor", names(tables::EQUIPMENT_APPEARANCE));
    out.words("Sphere grid node", names(tables::SPHERE_GRID_NODES));
    out.words("Place", (0..2000).map(chapter::place));
    out.words("Place in the Monster Arena", monsters::ARENA.iter().map(|g| g.title));
    out.words("Fiend", monsters::ARENA.iter().flat_map(|g| g.fields).map(|f| f.label).chain(monsters::NAMES));
    out.words("Blitzball team", names(tables::BLITZ_TEAMS).chain(blitzball::TEAMS));
    out.words("Blitzball player", names(tables::BLITZ_PLAYERS));
    out.words("Blitzball technique", names(tables::BLITZ_TECHNIQUES));
    out.words("Blitzball prize", names(tables::BLITZ_PRIZES));
    out
}

// ------------------------------------------------------------------ writing them

fn quoted(out: &mut String, word: &str, text: &str) {
    let escape = |t: &str| t.replace('\\', "\\\\").replace('"', "\\\"").replace('\t', "\\t").replace('\n', "\\n");
    if !text.trim_end_matches('\n').contains('\n') {
        writeln!(out, "{word} \"{}\"", escape(text)).unwrap();
        return;
    }
    // A line for each line, as gettext's own tools have it.
    writeln!(out, "{word} \"\"").unwrap();
    text.split_inclusive('\n').for_each(|l| writeln!(out, "\"{}\"", escape(l)).unwrap());
}

fn template(title: &str, mark: &str, texts: &[Text]) -> String {
    let mut out = format!(
        "# {title}\n\
         # Made by a test, see \"Languages\" in docs/DEVELOPMENT.md. Don't edit it: a translation goes in a .po file.\n\
         msgid \"\"\n\
         msgstr \"\"\n\
         \"Project-Id-Version: FFX Save Editor\\n\"\n\
         \"Language: \\n\"\n\
         \"MIME-Version: 1.0\\n\"\n\
         \"Content-Type: text/plain; charset=UTF-8\\n\"\n\
         \"Content-Transfer-Encoding: 8bit\\n\"\n\
         \"Plural-Forms: nplurals=INTEGER; plural=EXPRESSION;\\n\"\n"
    );
    for t in texts {
        out.push('\n');
        t.places.iter().for_each(|p| writeln!(out, "{mark} {p}").unwrap());
        // Translation tools then check that the values are still there.
        if !translate::placeholders(&t.text).is_empty() {
            out.push_str("#, python-brace-format\n");
        }
        if !t.context.is_empty() {
            quoted(&mut out, "msgctxt", &t.context);
        }
        quoted(&mut out, "msgid", &t.text);
        if t.plural.is_empty() {
            out.push_str("msgstr \"\"\n");
        } else {
            quoted(&mut out, "msgid_plural", &t.plural);
            out.push_str("msgstr[0] \"\"\nmsgstr[1] \"\"\n");
        }
    }
    out
}

/// The two files in `languages/` have every text there is. If this fails, make them again as above.
#[test]
fn the_templates_are_up_to_date() {
    let game = game();
    let mut editor = editor();
    editor.0.retain(|t| !game.has(t));
    let files = [
        ("editor.pot", template("The editor's own text.", "#:", &editor.0)),
        ("game.pot", template("Words from the game. Please use the ones of its official translation.", "#.", &game.0)),
    ];
    for (name, new) in files {
        let path = root().join("languages").join(name);
        if std::env::var_os("UPDATE_TEMPLATES").is_some() {
            fs::write(&path, &new).unwrap();
        }
        let old = fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        let known: HashSet<&str> = old.lines().collect();
        let missing: Vec<&str> = new.lines().filter(|l| !known.contains(l)).take(10).collect();
        assert!(old == new, "languages/{name} is out of date. Run: UPDATE_TEMPLATES=1 cargo test -p ffx-core templates\nNew: {missing:#?}");
        // What was written is what a pack is read from.
        let read = translate::messages(&new).unwrap();
        let texts = if name == "game.pot" { &game.0 } else { &editor.0 };
        assert!(read[1..].iter().map(|m| (&m.context, &m.text, &m.plural)).eq(texts.iter().map(|t| (&t.context, &t.text, &t.plural))));
    }
}

/// The official names of each language can be read, and none is for a word that isn't in the editor any more.
#[test]
fn the_official_names_can_be_used() {
    let words = game();
    let folders = fs::read_dir(root().join("languages")).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir());
    let mut languages = vec![];
    for folder in folders {
        let file = fs::read_to_string(folder.join("game.po")).unwrap();
        let (pack, problems) = translate::Pack::read(&[&file]).unwrap();
        assert!(problems.is_empty(), "{folder:?}: {problems:#?}");
        let old: Vec<_> = translate::messages(&file).unwrap().into_iter().skip(1).map(|m| m.text).filter(|t| !words.0.iter().any(|w| w.text == *t)).collect();
        assert!(old.is_empty(), "{folder:?} has words the editor doesn't: {old:?}");
        translate::set(Some(Box::leak(Box::new(pack))));
        languages.push((folder.file_name().unwrap().to_str().unwrap().to_string(), translate::tr("Potion"), translate::tr("Thunder Plains")));
        translate::set(None);
    }
    languages.sort();
    let found: Vec<_> = languages.iter().map(|(l, a, b)| (l.as_str(), *a, *b)).collect();
    let expected = [
        ("de", "Potion", "Donnersteppe"),
        ("es", "Poción", "Llanura de los Rayos"),
        ("fr", "Potion", "Plaine foudroyée"),
        ("it", "Pozione", "Piana dei lampi"),
        ("ja", "ポーション", "雷平原"),
        ("ko", "포션", "번개 평원"),
        ("zh-Hant", "治療劑", "落雷平原"),
    ];
    assert_eq!(found, expected);
}

/// Both forms of a text with a number need the same values, or one of them couldn't be translated.
#[test]
fn both_forms_have_the_same_values() {
    for t in editor().0.iter().filter(|t| !t.plural.is_empty()) {
        assert_eq!(translate::placeholders(&t.text), translate::placeholders(&t.plural), "{:?}", t.text);
    }
}

#[test]
fn marked_text_is_found() {
    let source = r##"
        fn tr(text: &str) {}
        const A: &str = msg!("One \
            line");
        fn f() {
            g(tr("Save"), tr(name), tr!("{who} here", who = tr("Tidus")));
            h(|| trn!(list.len(), "{n} byte", "{n} bytes", n));
            tr_in("list", "None");
        }
        fn g() { tr("After"); }
    "##;
    let mut out = Texts::default();
    read_source("f", source.parse().unwrap(), &mut out);
    let found: Vec<_> = out.0.iter().map(|t| (t.context.as_str(), t.text.as_str(), t.plural.as_str())).collect();
    let expected = [("", "One line", ""), ("", "Save", ""), ("", "{who} here", ""), ("", "Tidus", ""), ("", "{n} byte", "{n} bytes"), ("list", "None", ""), ("", "After", "")];
    assert_eq!(found, expected);
}
