//! Tests of `ffx-core/src/changes.rs`.

use super::*;
use crate::tests::fixtures::{early, later, stat, KEYSPHERE_AFTER, KEYSPHERE_BEFORE};
use crate::save::SAVE_LEN;
use crate::{arena, chapter};

fn text(change: impl FnOnce(&mut Save) -> Result<(), String>) -> String {
    let before = later();
    let mut after = before.clone();
    change(&mut after).unwrap();
    between(&before, &after, &[]).unwrap().text()
}

#[test]
fn no_change_and_a_fresh_stamp_say_nothing() {
    assert_eq!(text(|_| Ok(())), "");
    assert_eq!(text(|s| { s.finalize(true); Ok(()) }), "");
}

#[test]
fn every_area_in_order() {
    let t = text(|s| {
        for label in ["Strength", "Magic", "Luck"] {
            edit::write_stat(s, stat(label), 0, 99)?;
        }
        let protect = abilities::all().iter().find(|a| a.flag.label == "Protect").unwrap();
        abilities::set(s, 8, protect, edit::character_flag(s, protect.flag, 8) == Ok(false))?;
        sphere::set_position(s, 1, 3)?;
        edit::set_slot_quantity(s, 0, 7)?;
        edit::set_slot_quantity(s, 1, 7)?;
        blitz::set_level(s, 3, 44)?;
        equipment::set_capacity(s, 0, 4)?;
        misc::GIL_FIELD.write(s, 123)?;
        Ok(())
    });
    assert_eq!(t, "Tidus: 3 stats · Valefor: 1 ability · 1 sphere grid, 2 items, 1 blitzball, 1 equipment, 1 misc");
}

/// The stored total that goes along with an aeon's bonus isn't a change of its own.
#[test]
fn an_aeon_bonus_counts_once() {
    assert_eq!(text(|s| aeon::set_base(s, 8, stat("Strength"), 200)), "Valefor: 1 stat");
    assert_eq!(text(|s| aeon::write_bonus(s, &aeon::OwnStats::read(s), 8, stat("Strength"), 5)), "Valefor: 1 stat");
}

/// Learning an ability activates its node: one change, not two.
#[test]
fn an_ability_with_a_node_counts_once() {
    let known = |s: &Save, a: &abilities::GridAbility| edit::character_flag(s, a.flag, 1) == Ok(true);
    let before = later();
    let a = abilities::all().iter().find(|a| !known(&before, a)).unwrap();
    assert_eq!(text(|s| abilities::set(s, 1, a, true)), "1 sphere grid");
}

#[test]
fn each_character_is_named() {
    let before = later();
    let mut after = before.clone();
    for ch in 0..3 {
        edit::write_stat(&mut after, stat("Luck"), ch, 200).unwrap();
    }
    misc::set_character_name(&mut after, 0, "Ace").unwrap();
    let c = between(&before, &after, &[]).unwrap();
    assert_eq!(c.text(), "Tidus: 1 stat, name · Yuna: 1 stat · Auron: 1 stat");
    assert_eq!(c.names(12)[0], ("Tidus: 1 stat".into(), "Luck".into()));
}

/// The list for the Details window: "+" for up or gained, "−" for down or lost, "~" for neither.
fn list(before: &Save, after: &Save) -> String {
    let group = |(title, lines): (String, Vec<&Line>)| format!("{title}:\n") + &lines.iter().map(|l| format!("{} {}\n", l.sign.mark(), l.text)).collect::<String>();
    between(before, after, &[]).unwrap().groups().into_iter().map(group).collect()
}

#[test]
fn the_list_says_which_way_each_change_goes() {
    let before = later();
    let mut s = before.clone();
    let grid = |name: &str| abilities::all().iter().find(|a| a.flag.label == name).unwrap();
    edit::write_stat(&mut s, stat("Strength"), 0, 83).unwrap();
    edit::write_stat(&mut s, stat("Luck"), 0, 1).unwrap();
    misc::set_character_name(&mut s, 0, "Ace").unwrap();
    abilities::set(&mut s, 0, grid("Ultima"), true).unwrap();
    abilities::set(&mut s, 0, grid("Cheer"), false).unwrap();
    edit::set_slot_quantity(&mut s, 0, 99).unwrap();
    equipment::set_capacity(&mut s, 0, 4).unwrap();
    let quantity = edit::inventory_slot(&before, 0).unwrap();
    let gear = Record::read(&before, 0).unwrap();
    let want = format!(
        "Tidus:\n+ Strength 15 → 83\n− Luck 18 → 1\n~ Name: Tidus → Ace\n+ Ultima\n− Cheer\nItems:\n+ {} {} → 99\nEquipment:\n+ {} ability slots {} → 4\n",
        quantity.name(), quantity.quantity, gear.name(), gear.capacity()
    );
    let lines = |t: &str| {
        let mut v: Vec<String> = t.lines().map(String::from).collect();
        v.sort();
        v
    };
    assert_eq!(lines(&list(&before, &s)), lines(&want));
    assert!(list(&s, &before).contains("− Strength 83 → 15") && list(&s, &before).contains("+ Cheer"));
}

#[test]
fn what_was_matched_on_opening_counts_as_sphere_grid() {
    let c = between(&later(), &later(), &[(0, "Cheer"), (5, "Focus")]).unwrap();
    assert_eq!(c.text(), "2 sphere grid");
    assert_eq!(c.names(1), [("2 sphere grid".into(), "Tidus Cheer and 1 more".into())]);
}

#[test]
fn a_change_without_an_area_is_not_left_out() {
    assert_eq!(text(|s| arena::catch_all(s, 10)), "102 misc, 2 unmapped values");
    assert!(text(|s| { chapter::all()[3].apply(s); Ok(()) }).ends_with("other changes"));
}

#[test]
fn unmapped_values_are_listed_one_by_one() {
    let before = later();
    let mut s = before.clone();
    s.set(697, &[before.bytes()[697] ^ 1]).unwrap();
    s.set(3300, &[before.bytes()[3300] ^ 0x10]).unwrap();
    // The Ultima Weapon's bit shares its byte with the Omega Ruins, which stay as they are.
    s.set_bit(1022, 1, !before.bit(1022, 1).unwrap()).unwrap();
    let c = between(&before, &s, &[]).unwrap();
    assert_eq!(c.text(), "1 misc, 2 unmapped values");
    assert_eq!(c.names(9)[1].1, "Calm Lands quests at 697 (0x02B9), Unknown value at 3300 (0x0CE4)");
    let lines = list(&before, &s);
    assert!(lines.contains("Unmapped values:\n~ Calm Lands quests at 697 (0x02B9): "), "{lines}");
}

#[test]
fn a_comparison_accounts_for_every_byte() {
    let before = later();
    let mut after = before.clone();
    edit::write_stat(&mut after, stat("Strength"), 0, 83).unwrap();
    after.set(697, &[before.bytes()[697] ^ 0b1000]).unwrap();
    // Two bytes of one value make one line.
    after.set(5196, &[before.bytes()[5196] ^ 1, before.bytes()[5197] ^ 1]).unwrap();
    // The Ultima Weapon's bit has a checkbox, bit 3 doesn't.
    after.set(1022, &[before.bytes()[1022] ^ 0b1010]).unwrap();
    after.set(language::LANGUAGE_OFFSET, &[3]).unwrap();
    // A copy of the option that goes with the language.
    after.english_option ^= 1;
    after.finalize(true);
    let c = compare(&before, &after).unwrap();
    assert_eq!(c.changes.text(), "Tidus: 1 stat · 1 misc, language");
    let raw: Vec<_> = c.unmapped.iter().map(|r| (r.offset, r.size, r.bits)).collect();
    assert_eq!(raw, [(31, 1, 1), (697, 1, 0b1000), (1022, 1, 0b1000), (5196, 4, 0x101)]);
    assert!(c.unmapped[0].value.is_none());
    assert!(c.text().starts_with("Tidus:\n+ Strength 15 → 83\n"), "{}", c.text());
    assert!(c.text().contains("697 (0x02B9): ") && c.text().contains("; Calm Lands quests\n"));
    assert!(compare(&after, &after).unwrap().is_empty());
}

/// Two saves from far apart in the game differ in more than `MOST_UNMAPPED` values. All of them are listed.
#[test]
fn a_comparison_has_no_limit() {
    let (a, b) = (early(), later());
    let c = compare(&a, &b).unwrap();
    assert!(c.unmapped.len() > MOST_UNMAPPED);
    let back = compare(&b, &a).unwrap();
    let offsets = |c: &Comparison| c.unmapped.iter().map(|r| r.offset).collect::<Vec<_>>();
    assert_eq!(offsets(&c), offsets(&back));
    assert!(c.unmapped.iter().zip(&back.unmapped).all(|(x, y)| (x.old, x.new, x.bits) == (y.new, y.old, y.bits)));
}

/// A walk is one line for its whole trail. A teleport or cleared trails add none.
#[test]
fn a_walk_is_one_line() {
    let before = later();
    let lines = |after: &Save| between(&before, after, &[]).unwrap().groups().into_iter().flat_map(|g| g.1).map(|l| l.text.clone()).collect::<Vec<_>>();
    let from = sphere::position(&before, 0).unwrap() as usize;
    let way = |to| crate::trails::way(&before, 0, from, to).filter(|w| w.locks.is_empty() && w.links.len() > 1);
    let (to, steps) = (0..sphere::NODE_SLOTS).find_map(|to| Some((to, way(to)?.links.len()))).unwrap();
    let mut after = before.clone();
    sphere::set_position(&mut after, 0, to as u32).unwrap();
    let teleport = lines(&after);
    assert_eq!(teleport.len(), 1);
    crate::trails::walk(&mut after, 0, from, to).unwrap();
    assert_eq!(lines(&after), [teleport[0].clone(), format!("Walked {steps} nodes")]);
    let mut after = before.clone();
    sphere::set_all_links(&mut after, None, false).unwrap();
    assert!(lines(&after).is_empty());
}

/// The same save before and after one Key Sphere was used in the game.
#[test]
fn one_step_in_the_game_is_a_short_list() {
    let save = |b: &[u8]| Save::from_bytes(&b[..SAVE_LEN]).unwrap();
    let c = compare(&save(KEYSPHERE_BEFORE), &save(KEYSPHERE_AFTER)).unwrap();
    assert!(!c.changes.is_empty() && c.unmapped.len() < 20, "{}", c.text());
}

/// Checkboxes that also set other flags are one change each.
#[test]
fn side_effects_of_a_checkbox_are_not_other_changes() {
    for before in [early(), later()] {
        for f in KEY_ITEMS.iter().chain(misc::GROUPS.iter().flat_map(|g| g.flags)) {
            let mut after = before.clone();
            let on = !f.is_on(&before).unwrap();
            f.write(&mut after, on).unwrap();
            let t = between(&before, &after, &[]).unwrap().text();
            assert!(!t.is_empty() && !t.contains("other"), "{}: {t}", f.label);
        }
    }
}

/// A field that is only in `schema` is listed by its label.
#[test]
fn a_new_field_is_listed_without_other_work() {
    // At places where nothing else is.
    let one = Field { offset: 3300, ..schema::GAMES_WON };
    let flag = Field { offset: 3304, kind: Kind::Bits(0b100), size: 1, shared: true, ..one };
    let each = Field { label: "Luck", offset: 22128 - 4, ..schema::LUCK };
    let before = Save::from_bytes(&vec![0; SAVE_LEN]).unwrap();
    let mut after = before.clone();
    after.set(3300, &[5, 0, 0, 0, 0b111]).unwrap();
    after.set(each.at(1), &[3]).unwrap();
    let mut d = Diff { before: &before, after: &after, seen: vec![0; SAVE_LEN] };
    let lines: Vec<String> = others(&mut d, [one, flag, each].iter()).into_iter().flat_map(|c| c.lines).map(|l| l.text).collect();
    assert_eq!(lines, ["Games Won 0 → 5", "Games Won 0 → 7", "Yuna Luck 0 → 3"]);
    assert!(others(&mut d, [one, flag, each].iter()).is_empty(), "each only once");
}
