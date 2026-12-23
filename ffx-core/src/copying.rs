//! Copying one value from another save into the open one, for Details › Compare. Each kind goes through the
//! functions its own tab uses, so that limits hold and linked values stay in step.
//!
//! The other save isn't trusted. What it holds is checked like something typed in by hand, against the limits of the
//! open save, and what no save should hold is refused with the reason.
//!
//! Only values that mean the same in every save have a `Source`. The story, unmapped values and the like don't:
//! alone they would leave a save the game never makes.

use crate::abilities;
use crate::actions;
use crate::aeon::{self, OwnStats};
use crate::bits::MultiFlag;
use crate::edit::{self, Stat, BASE_STATS, CHARACTERS, FIRST_AEON};
use crate::equipment::{self, Record};
use crate::flags::{Flag, OVERDRIVE_MODE_COUNTERS, OVERDRIVE_MODE_FLAGS};
use crate::language::{self, Language};
use crate::misc::{self, Field};
use crate::overdrive_modes::Counts;
use crate::save::Save;
use crate::tables::{self, Entry};
use crate::text;

/// What a line of a comparison is about, to copy it from either save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Name(usize),
    Stat(usize, &'static Stat),
    Affection(usize),
    Ability(usize, &'static Flag),
    /// Whether it is learned, and how many times are left until then. By index in `OVERDRIVE_MODE_FLAGS`.
    LearnedMode(usize, usize),
    OverdriveMode(usize),
    /// How many there are of what an inventory slot holds in either save. Slots mean nothing by themselves.
    Items { slot: usize, held: [Option<&'static Entry>; 2] },
    KeyItem(&'static MultiFlag),
    /// A whole piece of equipment, by record. It goes to a free slot, as the piece in the same slot may be another.
    Equipment(usize),
    Field(&'static Field),
}

const CANT_USE: &str = "This character can't use the overdrive mode.";

/// Give `to` the value `from` has. Nothing changes if it has it already. After an error `to` may be half done, so
/// run this on a copy.
pub fn copy(what: Source, from: &Save, to: &mut Save, counts: &mut Counts) -> Result<(), String> {
    match what {
        Source::Name(ch) => name(from, to, ch),
        Source::Stat(ch, stat) => {
            let v = edit::read_stat(from, stat, ch)?;
            if edit::read_stat(to, stat, ch)? == v {
                return Ok(());
            }
            if ch >= FIRST_AEON && BASE_STATS.contains(stat) {
                return aeon::write_bonus(to, &OwnStats::read(to), ch, stat, v);
            }
            edit::write_stat(to, stat, ch, v).map(|_| ())
        }
        Source::Affection(ch) => edit::set_affection(to, ch, edit::affection(from, ch)?),
        Source::Ability(ch, flag) => {
            let on = edit::character_flag(from, flag, ch)?;
            if on && edit::has_fixed_abilities(ch) && abilities::all().iter().any(|a| a.flag == flag) {
                return Err(format!("{} can't learn abilities in the game.", CHARACTERS[ch]));
            }
            match abilities::all().iter().find(|a| a.flag == flag) {
                _ if edit::character_flag(to, flag, ch)? == on => Ok(()),
                Some(a) => abilities::set(to, ch, a, on),
                None => edit::set_character_flag(to, flag, ch, on),
            }
        }
        Source::LearnedMode(ch, i) => {
            if ch >= FIRST_AEON || i >= edit::PARTY_MODES {
                return Err(CANT_USE.into());
            }
            let c = &OVERDRIVE_MODE_COUNTERS[i];
            let left = |s: &Save| s.uint(edit::char_offset(c.offset, ch), c.size);
            let known = |s: &Save| edit::character_flag(s, &OVERDRIVE_MODE_FLAGS[i], ch);
            if left(to)? == left(from)? && known(to)? == known(from)? { Ok(()) } else { counts.set_count(to, ch, i, left(from)?) }
        }
        Source::OverdriveMode(ch) => {
            let mode = edit::overdrive_mode(from, ch)?;
            if !edit::can_use_overdrive_mode(ch, mode) {
                return Err(CANT_USE.into());
            }
            edit::set_overdrive_mode(to, ch, mode)
        }
        Source::Items { slot, held } => {
            let theirs = edit::inventory_slot(from, slot)?;
            if !theirs.is_empty() && theirs.entry().is_none() {
                return Err("The other save has an item here that isn't in the game.".into());
            }
            held.into_iter().flatten().try_for_each(|item| amount(from, to, item))
        }
        Source::KeyItem(f) => {
            f.write(to, f.java_checked(from)?)?;
            actions::sync_primer_count(to)
        }
        Source::Equipment(record) => gear(from, to, record),
        Source::Field(f) => {
            f.write(to, f.read(from)?)?;
            if f.offset == misc::GAME_TIME { actions::sync_misc_header(to) } else { Ok(()) }
        }
    }
}

/// A name with its language and whether it is the default one, which decide how the game shows it. PS2 saves have
/// something else in these two bytes, so there it is the text alone.
fn name(from: &Save, to: &mut Save, ch: usize) -> Result<(), String> {
    let at = misc::name_offset(ch);
    let slot = from.get(at, misc::NAME_SLOT)?;
    let len = slot.iter().take(misc::NAME_MAX_CHARS + 1).position(|&b| b == 0).ok_or("The name in the other save is too long.")?;
    let (text, shown) = (slot[..len].to_vec(), misc::character_name(from, ch)?);
    // Bytes without a character read as "?", which has a byte of its own.
    let question = text::encode("?")[0];
    if shown.chars().zip(&text).any(|(c, &b)| c == '?' && b != question) {
        return Err("The name in the other save has characters the editor can't show.".into());
    }
    if shown.trim().is_empty() {
        return Err("The other save has no name here.".into());
    }
    if to.get(at, len + 1)? != [&text[..], &[0]].concat() {
        misc::set_character_name(to, ch, &shown)?;
        // Some characters have two codes. Keep the ones the game wrote.
        to.set(at, &text)?;
    }
    let marks = |s: &Save| (s.buf[at + misc::NAME_LANGUAGE], s.buf[at + misc::NAME_IS_DEFAULT]);
    let marked = |s: &Save| Language::from_byte(marks(s).0).is_some() && marks(s).1 <= 1;
    if marked(from) && marked(to) {
        let (language, default) = marks(from);
        // The game writes a default name anew, so the mark must not come along with any other name.
        let default = default == 1 && language::is_default_name(ch, slot);
        to.set(at + misc::NAME_LANGUAGE, &[language, default.into()])?;
    }
    Ok(())
}

/// Own as many of an item as `from` does, on the line it has or a new one. None removes it.
fn amount(from: &Save, to: &mut Save, item: &Entry) -> Result<(), String> {
    let lines = |s: &Save| -> Result<Vec<(usize, u8)>, String> {
        let slots = edit::inventory(s)?.into_iter().enumerate();
        Ok(slots.filter(|(_, s)| !s.is_empty() && item.matches_memory(&[s.index, s.kind])).map(|(i, s)| (i, s.quantity)).collect())
    };
    let total = |lines: &[(usize, u8)]| lines.iter().map(|&(_, n)| u32::from(n)).sum::<u32>().min(edit::MAX_QUANTITY.into()) as u8;
    let (wanted, held) = (lines(from)?, lines(to)?);
    let n = total(&wanted);
    if wanted.is_empty() == held.is_empty() && n == total(&held) {
        return Ok(());
    }
    if held.is_empty() {
        return edit::add_item(to, item, n).map(|_| ());
    }
    let nothing = tables::find_memory(tables::ITEMS, &edit::EMPTY_SLOT).ok_or("no empty item")?;
    let keep = usize::from(!wanted.is_empty());
    if let Some(&(first, _)) = held.first().filter(|_| keep == 1) {
        edit::set_slot_quantity(to, first, n)?;
    }
    held[keep..].iter().try_for_each(|&(i, _)| edit::set_slot_item(to, i, nothing))
}

/// Two pieces with nothing to tell them apart but who wears them.
pub(crate) fn same_piece(a: &Record, b: &Record) -> bool {
    let set = |r: &Record| (r.raw[..equipment::OCCUPIED].to_vec(), r.owner(), r.is_armor(), r.raw[equipment::DAMAGE_FORMULA..].to_vec());
    a.occupied() == b.occupied() && set(a) == set(b)
}

/// What the game never has in a piece of the party's equipment, if there is anything.
fn wrong(r: &Record) -> Option<&'static str> {
    let known = |table: &'static [Entry], code: &[u8]| tables::find_memory(table, code);
    if !r.occupied() {
        return Some("The other save has nothing here.");
    }
    let Some(name) = r.name_table().and_then(|t| known(t, &r.name_code())) else {
        return Some("The other save has a name or an owner here that isn't in the game.");
    };
    if r.raw[equipment::KIND] > 1 || equipment::name_entry_is_armor(name).is_some_and(|armor| armor != r.is_armor()) {
        return Some("The other save has this as both a weapon and armor.");
    }
    if known(tables::EQUIPMENT_APPEARANCE, &r.appearance_code()).is_none() || equipment::risky_look(r.appearance_code()) {
        return Some("The other save has a look here that can crash the game.");
    }
    if tables::find_id(tables::DAMAGE_FORMULAS, r.raw[equipment::DAMAGE_FORMULA]).is_none() {
        return Some("The other save has a damage formula here that isn't in the game.");
    }
    let abilities: Vec<[u8; 2]> = (0..equipment::AUTO_ABILITY_SLOTS).map(|i| r.auto_ability_code(i)).collect();
    for (i, code) in abilities.iter().enumerate() {
        let Some(ability) = known(tables::AUTO_ABILITIES, code) else {
            return Some("The other save has an ability here that isn't in the game.");
        };
        if r.ability_mismatch(i) {
            return Some("The other save has a weapon ability on armor here, or the reverse.");
        }
        // Anything but an empty slot.
        if ability.name != "Empty" && abilities[..i].contains(code) {
            return Some("The other save has the same ability twice here.");
        }
    }
    None
}

fn gear(from: &Save, to: &mut Save, record: usize) -> Result<(), String> {
    let mut piece = Record::read(from, record)?;
    if let Some(why) = wrong(&piece) {
        return Err(why.into());
    }
    // As `equipment::set_capacity` has it.
    piece.raw[equipment::CAPACITY] = piece.capacity().min(equipment::AUTO_ABILITY_SLOTS as u8).max(piece.filled_abilities() as u8);
    for i in 0..equipment::RECORDS {
        if same_piece(&Record::read(to, i)?, &piece) {
            return Ok(());
        }
    }
    equipment::add_copy(to, &piece).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::changes::{between, compare, Changes};
    use crate::fixtures::{early, later};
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
            assert!(!matches!(what, Source::Field(f) if f.label.contains("Room") || f.label.contains("Storyline")), "{text}");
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
        let ability = tables::AUTO_ABILITIES.iter().find(|e| e.name == "Piercing").unwrap().memory_bytes();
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
        let strength = &BASE_STATS[2];
        let (mut from, to) = (later(), later());
        aeon::write_bonus(&mut from, &OwnStats::read(&later()), FIRST_AEON, strength, 7).unwrap();
        let new = copied(Source::Stat(FIRST_AEON, strength), &from, &to);
        assert_eq!(edit::read_stat(&new, strength, FIRST_AEON), Ok(7));
        assert_eq!(edit::read_stat(&new, &aeon::total_stat(strength), FIRST_AEON), edit::read_stat(&from, &aeon::total_stat(strength), FIRST_AEON));
    }

    /// A slot with another item takes the amounts of both, wherever they are.
    #[test]
    fn items_keep_one_line_each() {
        let entry = |name: &str| tables::ITEMS.iter().find(|e| e.name == name).unwrap();
        let empty = || {
            let mut s = later();
            for i in 0..edit::INVENTORY_SLOTS {
                edit::set_slot_item(&mut s, i, tables::find_memory(tables::ITEMS, &edit::EMPTY_SLOT).unwrap()).unwrap();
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
        let spare = (0..34).find(|&i| Record::read(&to, i).is_ok_and(|r| r.occupied() && r.equipped_on() == equipment::NOBODY)).unwrap();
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
}
