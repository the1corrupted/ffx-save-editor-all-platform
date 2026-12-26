//! Tests of `ffx-core/src/translate.rs`.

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
