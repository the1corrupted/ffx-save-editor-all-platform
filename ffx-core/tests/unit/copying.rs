//! Tests of `ffx-core/src/copying.rs`.

use super::*;
use crate::edit::BASE_STATS;
use crate::changes::{between, compare, Changes};
use crate::tests::fixtures::{early, later};
use crate::language::Language;
use crate::sphere::SplitMix;

fn sources(c: &Changes) -> Vec<(String, Source)> {
    c.groups().into_iter().flat_map(|(title, lines)| lines.into_iter().map(move |l| (format!("{title}: {}", l.text), l))).filter_map(|(t, l)| Some((t, l.source?))).collect()
}

fn copied(what: Source, from: &Save, to: &Save) -> Save {
    let mut new = to.clone();
    copy(what, from, &mut new, &mut Counts::default()).unwrap();
    new
}

/// Whether `from` has the value at all: a piece of equipment may only be in the other one.
fn there(what: Source, from: &Save) -> bool {
    !matches!(what, Source::Equipment(i) if !Record::read(from, i).unwrap().occupied())
}

fn at(c: &Changes, text: &str) -> Source {
    sources(c).into_iter().find(|(t, _)| t.starts_with(text)).unwrap_or_else(|| panic!("no {text}")).1
}

/// Between two real saves, both ways: each copy stays within its own area, a second one changes nothing, and
/// all of them together leave no difference that could still be copied.
#[test]
fn every_source_copies_its_value_and_nothing_else() {
    for (from, to) in [(early(), later()), (later(), early())] {
        let mut all = sources(&compare(&from, &to).unwrap().changes);
        all.retain(|(_, what)| there(*what, &from));
        assert!(all.len() > 200, "{}", all.len());
        let mut end = to.clone();
        for (text, what) in &all {
            let new = copied(*what, &from, &to);
            assert!(copied(*what, &from, &new).buf == new.buf, "{text}: twice");
            let changes = between(&to, &new, &[]).unwrap();
            let names: Vec<_> = changes.groups().into_iter().map(|(title, _)| title).collect();
            let area = text.split(':').next().unwrap();
            // Learning an ability activates its node, which is on the same character's list.
            assert!(names.iter().all(|n| n == area || (matches!(what, Source::KeyItem(_)) && n == "Misc")), "{text}: {names:?}");
            copy(*what, &from, &mut end, &mut Counts::default()).unwrap();
        }
        for (text, what) in all {
            assert!(copied(what, &from, &end).buf == end.buf, "{text}: undone by another copy");
        }
        assert!(crate::edit::duplicate_slots(&end).unwrap().is_empty());
        assert_eq!(edit::inventory(&end).unwrap().iter().filter(|s| !s.is_empty()).count(), edit::inventory(&from).unwrap().iter().filter(|s| !s.is_empty()).count());
    }
}

#[test]
fn story_blitzball_and_unmapped_values_have_no_source() {
    let c = compare(&early(), &later()).unwrap().changes;
    let titles: std::collections::BTreeSet<_> = sources(&c).into_iter().map(|(t, _)| t.split(':').next().unwrap().to_string()).filter(|t| !CHARACTERS.contains(&t.as_str())).collect();
    assert_eq!(titles.into_iter().collect::<Vec<_>>(), ["Equipment", "Items", "Key items", "Misc"]);
    for (text, what) in sources(&c) {
        assert!(!matches!(what, Source::Field(f) if f.label.contains("Room") || f.label.contains("Story Progress")), "{text}");
    }
}

fn refused(what: Source, from: &Save) -> String {
    copy(what, from, &mut later(), &mut Counts::default()).unwrap_err()
}

#[test]
fn a_name_brings_its_language_and_default_mark() {
    let (mut from, mut to) = (later(), later());
    let at = misc::name_offset(0);
    let marks = |s: &Save| s.get(at + misc::NAME_LANGUAGE, 2).unwrap().to_vec();
    let [korean, english] = [Language::Korean, Language::English].map(Language::byte);
    // The default name, over a custom one.
    from.set(at + misc::NAME_LANGUAGE, &[english, 1]).unwrap();
    misc::set_character_name(&mut to, 0, "Shuyin").unwrap();
    to.set(at + misc::NAME_LANGUAGE, &[korean, 0]).unwrap();
    let new = copied(Source::Name(0), &from, &to);
    assert_eq!((misc::character_name(&new, 0).unwrap().as_str(), marks(&new)), ("Tidus", vec![english, 1]));
    // The reverse, also if the mark is wrong: the game would undo the name.
    for mark in [0, 1] {
        to.set(at + misc::NAME_IS_DEFAULT, &[mark]).unwrap();
        let new = copied(Source::Name(0), &to, &from);
        assert_eq!((misc::character_name(&new, 0).unwrap().as_str(), marks(&new)), ("Shuyin", vec![korean, 0]));
    }
    // The leftovers of a PS2 save stay where they are.
    let mut ps2 = to.clone();
    ps2.set(at + misc::NAME_LANGUAGE, b"zz").unwrap();
    let new = copied(Source::Name(0), &ps2, &from);
    assert_eq!((misc::character_name(&new, 0).unwrap().as_str(), marks(&new)), ("Shuyin", vec![english, 0]));
    assert_eq!(marks(&copied(Source::Name(0), &from, &ps2)), b"zz");
}

#[test]
fn what_cant_be_right_is_refused() {
    let good = later();
    let set = |off: usize, bytes: &[u8]| {
        let mut s = good.clone();
        s.set(off, bytes).unwrap();
        s
    };
    let at = misc::name_offset(0);
    assert!(refused(Source::Name(0), &set(at, &[0x50, 0xFE, 0])).contains("can't show"));
    assert!(refused(Source::Name(0), &set(at, &[0x50; misc::NAME_SLOT])).contains("too long"));
    assert!(refused(Source::Name(0), &set(at, &[0])).contains("no name"));

    assert!(refused(Source::Items { slot: 0, held: [None, edit::inventory_slot(&good, 0).unwrap().entry()] }, &set(edit::ITEM_CODES_OFFSET, &[0xEE, 0x77])).contains("isn't in the game"));
    assert!(refused(Source::OverdriveMode(0), &set(edit::char_offset(edit::OVERDRIVE_MODE_OFFSET, 0), &[200])).contains("can't use"));
    assert!(refused(Source::LearnedMode(FIRST_AEON, 0), &good).contains("can't use"));
    let mut magus = good.clone();
    let spell = &abilities::all()[3];
    abilities::set(&mut magus, 17, spell, true).unwrap();
    assert!(refused(Source::Ability(17, spell.flag), &magus).contains("can't learn"));

    let weapon = (0..34).find(|&i| Record::read(&good, i).is_ok_and(|r| wrong(&r).is_none() && !r.is_armor())).unwrap();
    let off = equipment::record_offset(weapon);
    let ability = tables::find_name(tables::AUTO_ABILITIES, "Piercing").unwrap().memory_bytes();
    for (field, bytes, why) in [
        (equipment::NAME, vec![250], "name"),
        (equipment::OWNER, vec![9], "owner"),
        (equipment::KIND, vec![1], "both"),
        (equipment::APPEARANCE, vec![0xEE, 0xEE], "look"),
        (equipment::DAMAGE_FORMULA, vec![0xEE], "formula"),
        (equipment::AUTO_ABILITY, vec![0xEE, 0xEE], "ability"),
        (equipment::AUTO_ABILITY, [ability.clone(), ability].concat(), "twice"),
    ] {
        let got = refused(Source::Equipment(weapon), &set(off + field, &bytes));
        assert!(got.contains(why), "{why}: {got}");
    }
}

/// Numbers over a limit end up at the limit, as when they are typed in.
#[test]
fn numbers_stop_at_the_open_saves_limits() {
    let mut from = later();
    let ch = FIRST_AEON;
    from.buf[edit::CHARACTERS_OFFSET..edit::CHARACTERS_OFFSET + 148 * 18].fill(0xFF);
    from.buf[edit::ITEM_QUANTITIES_OFFSET] = 0xFF;
    let to = later();
    for stat in edit::CHARACTER_STATS {
        for ch in [0, ch] {
            let v = edit::read_stat(&copied(Source::Stat(ch, stat), &from, &to), stat, ch).unwrap();
            let bonus = ch >= FIRST_AEON && BASE_STATS.contains(stat);
            assert_eq!(v, if bonus { OwnStats::read(&to).limit(ch, stat) } else { edit::stat_limit(stat, ch).min(u32::MAX >> (32 - 8 * stat.size)) }, "{}", stat.label);
        }
    }
    let item = edit::inventory_slot(&to, 0).unwrap().entry();
    let new = copied(Source::Items { slot: 0, held: [item, item] }, &from, &to);
    assert_eq!(edit::inventory_slot(&new, 0).unwrap().quantity, edit::MAX_QUANTITY);
}

/// Whatever a damaged file holds, a copy from it is refused or leaves the open save as sound as it was.
#[test]
fn a_damaged_save_does_no_harm() {
    let to = later();
    let spells = abilities::unexpected(&to).len();
    let mut random = SplitMix(7);
    let (mut done, mut refused) = (0, 0);
    for one_in in [1, 4, 40] {
        let mut from = early();
        for b in from.buf.iter_mut() {
            if random.below(one_in) == 0 {
                *b = random.below(256) as u8;
            }
        }
        for (text, what) in sources(&compare(&to, &from).unwrap().changes) {
            let mut new = to.clone();
            if copy(what, &from, &mut new, &mut Counts::default()).is_err() {
                refused += 1;
                continue;
            }
            done += 1;
            assert!(edit::inventory(&new).unwrap().iter().all(|s| s.is_empty() || (s.entry().is_some() && s.quantity <= 99)), "{text}");
            assert!(edit::duplicate_slots(&new).unwrap().is_empty(), "{text}");
            for i in 0..equipment::RECORDS {
                let r = Record::read(&new, i).unwrap();
                assert!(r == Record::read(&to, i).unwrap() || wrong(&r).is_none(), "{text}");
            }
            for ch in 0..edit::CHARACTER_COUNT {
                assert!(edit::CHARACTER_STATS.iter().all(|s| edit::read_stat(&new, s, ch).unwrap() <= edit::stat_limit(s, ch)), "{text}");
                assert!(edit::can_use_overdrive_mode(ch, edit::overdrive_mode(&new, ch).unwrap()), "{text}");
                let name = misc::character_name(&new, ch).unwrap();
                assert!(!name.contains('?') || name == misc::character_name(&to, ch).unwrap(), "{text}");
            }
            assert_eq!(abilities::unexpected(&new).len(), spells, "{text}");
            assert_eq!(aeon::too_high(&new).len(), aeon::too_high(&to).len(), "{text}");
        }
    }
    assert!(done > 300 && refused > 100, "{done} {refused}");
}

#[test]
fn an_aeons_total_goes_along_with_its_bonus() {
    let strength = &edit::STRENGTH;
    let (mut from, to) = (later(), later());
    aeon::write_bonus(&mut from, &OwnStats::read(&later()), FIRST_AEON, strength, 7).unwrap();
    let new = copied(Source::Stat(FIRST_AEON, strength), &from, &to);
    assert_eq!(edit::read_stat(&new, strength, FIRST_AEON), Ok(7));
    assert_eq!(edit::read_stat(&new, &aeon::total_stat(strength), FIRST_AEON), edit::read_stat(&from, &aeon::total_stat(strength), FIRST_AEON));
}

/// A slot with another item takes the amounts of both, wherever they are.
#[test]
fn items_keep_one_line_each() {
    let entry = |name: &str| tables::find_name(tables::ITEMS, name).unwrap();
    let empty = || {
        let mut s = later();
        for i in 0..edit::INVENTORY_SLOTS {
            edit::empty_slot(&mut s, i).unwrap();
        }
        s
    };
    let (mut from, mut to) = (empty(), empty());
    edit::add_item(&mut from, entry("Ether"), 4).unwrap();
    edit::add_item(&mut from, entry("Hi-Potion"), 9).unwrap();
    edit::add_item(&mut to, entry("Potion"), 3).unwrap();
    edit::add_item(&mut to, entry("Ether"), 1).unwrap();
    let held = |s: &Save| edit::inventory(s).unwrap().iter().filter(|s| !s.is_empty()).map(|s| (s.name(), s.quantity)).collect::<Vec<_>>();
    let c = compare(&from, &to).unwrap().changes;
    let new = copied(at(&c, "Items: Slot 1"), &from, &to);
    assert_eq!(held(&new), [("Ether".to_string(), 4)], "no Potion, and no second line of Ether");
    let new = copied(at(&c, "Items: Slot 2"), &from, &new);
    assert_eq!(held(&new), [("Hi-Potion".to_string(), 9), ("Ether".to_string(), 4)]);
}

#[test]
fn equipment_is_added_without_replacing_any() {
    let (mut from, to) = (later(), later());
    let spare = (0..34).find(|&i| Record::read(&to, i).is_ok_and(|r| r.occupied() && r.equipped_on() == edit::NOBODY)).unwrap();
    equipment::set_attack_power(&mut from, spare, 99).unwrap();
    let new = copied(Source::Equipment(spare), &from, &to);
    assert_eq!(Record::read(&new, spare), Record::read(&to, spare), "the piece in the same slot");
    let count = |s: &Save| (0..equipment::RECORDS).filter(|&i| Record::read(s, i).unwrap().occupied()).count();
    assert_eq!(count(&new), count(&to) + 1);
    assert!((0..equipment::RECORDS).any(|i| same_piece(&Record::read(&new, i).unwrap(), &Record::read(&from, spare).unwrap())));

    let mut full = to;
    while equipment::add_copy(&mut full, &Record::read(&from, spare).unwrap()).is_ok() {}
    equipment::set_attack_power(&mut from, spare, 98).unwrap();
    assert!(copy(Source::Equipment(spare), &from, &mut full, &mut Counts::default()).is_err(), "no free slot");
}
