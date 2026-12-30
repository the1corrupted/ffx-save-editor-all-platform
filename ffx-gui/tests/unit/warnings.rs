//! Tests of `ffx-gui/src/warnings.rs`.

use super::*;
use crate::tests::app::Test;
use crate::tests::fixtures::{self, early, later, save};
use crate::Session;
use eframe::egui::pos2;
use ffx_core::equipment as eq;

#[test]
fn the_text_about_hp_and_mp_fits_the_case() {
    let m = |ch, hp, mp, over| Mismatch { ch, hp, mp, over };
    assert_eq!(hp_mp_text(&[]), None);
    assert_eq!(hp_mp_text(&[m(0, true, false, false), m(5, true, false, false)]).unwrap(), "Tidus and Lulu are low on HP");
    assert_eq!(hp_mp_text(&[m(1, true, false, false), m(0, false, true, false), m(5, true, false, false)]).unwrap(), "Yuna, Tidus and Lulu are low on HP and MP");
    assert_eq!(hp_mp_text(&[m(0, false, true, true)]).unwrap(), "Tidus has MP that doesn't match the maximum");
    let all: Vec<_> = (0..7).map(|c| m(c, true, true, c == 3)).collect();
    assert_eq!(hp_mp_text(&all).unwrap(), "Tidus, Yuna and 5 others have HP and MP that don't match the maximum");
}

#[test]
fn seymour_is_not_warned_about() {
    let mut s = later();
    for stat in edit::BASE_STATS {
        edit::write_stat(&mut s, stat, edit::SEYMOUR, stat.max).unwrap();
    }
    assert!(list(&s).iter().all(|w| w.place != Place::Character(edit::SEYMOUR)));
}

/// Many items with odd combat values still take one line each kind, and one Fix.
#[test]
fn odd_combat_values_take_one_line() {
    let mut s = later();
    let before = list(&s).len();
    let used: Vec<_> = eq::list().into_iter().filter(|e| eq::Record::read(&s, e.record).is_ok_and(|r| r.occupied())).collect();
    let zeros = tables::find_name(tables::AUTO_ABILITIES, "Nothing").unwrap();
    for e in &used {
        eq::set_attack_power(&mut s, e.record, 99).unwrap();
        eq::set_damage_formula(&mut s, e.record, 18).unwrap();
        eq::set_auto_ability(&mut s, e.record, 3, zeros).unwrap();
    }
    let new = list(&s);
    assert_eq!(new.len(), before + 3);
    let attack = new.iter().find(|w| w.fix == Some(Fix::AttackAndCritical)).unwrap();
    assert_eq!(attack.text, format!("{} items have an attack power or critical hit not normally in the game", used.len()));
    assert!(attack.soft && attack.tip.contains(&format!("and {} more", used.len() - 12)), "{}", attack.tip);
    let formula = new.iter().find(|w| w.fix == Some(Fix::DamageFormula)).unwrap();
    assert_eq!(formula.text, format!("{} items have an unexpected damage formula", used.len()));
    let zeros = new.iter().find(|w| w.fix == Some(Fix::ZeroAbilities)).unwrap();
    assert_eq!(zeros.text, format!("{} items have zeros in an ability slot", used.len()));
}

/// From 200 on, attack power has a yellow line of its own.
#[test]
fn a_risky_attack_power_is_yellow() {
    let mut s = later();
    let first = eq::list().into_iter().find(|e| eq::Record::read(&s, e.record).is_ok_and(|r| r.occupied())).unwrap().record;
    let about = |s: &Save| -> Vec<Warning> {
        list(s).into_iter().filter(|w| matches!(w.fix, Some(Fix::AttackAndCritical | Fix::RiskyAttack))).collect()
    };
    let mut kinds = |attack: u8, critical: u8| -> Vec<_> {
        eq::set_attack_power(&mut s, first, attack).unwrap();
        eq::set_critical(&mut s, first, critical).unwrap();
        about(&s).iter().map(|w| (w.soft, w.fix.unwrap())).collect()
    };
    assert_eq!(kinds(18, 6), []);
    assert_eq!(kinds(199, 3), [(true, Fix::AttackAndCritical)]);
    assert_eq!(kinds(200, 3), [(false, Fix::RiskyAttack)]);
    assert_eq!(kinds(16, 255), [(true, Fix::AttackAndCritical)]);
    assert_eq!(kinds(255, 255), [(false, Fix::RiskyAttack), (true, Fix::AttackAndCritical)]);
}

/// The Jecht Shot without its story flag is pointed out in the list and the window, and Fix turns on the flag only.
#[test]
fn the_jecht_shot_without_its_flag_gets_a_gray_warning() {
    use ffx_core::misc_flags::JECHT_SHOT_CHALLENGE;
    let mut t = Test::new();
    t.app.blitz.open = true;
    let shown = |t: &mut Test| {
        let in_window = t.texts().iter().any(|text| text.contains(JECHT_SHOT));
        (in_window, list(t.app.opened()).into_iter().find(|w| w.fix == Some(Fix::JechtShot)))
    };
    let start = t.app.opened().clone();
    assert_eq!(shown(&mut t), (false, None));
    t.app.change(|s| JECHT_SHOT_CHALLENGE.write(s, false));
    let (in_window, warning) = shown(&mut t);
    assert!(in_window && warning.is_some_and(|w| w.soft));
    t.app.fix(Fix::JechtShot);
    assert_eq!(shown(&mut t), (false, None));
    assert!(t.app.opened().bytes() == start.bytes());
}

/// A celestial weapon from the Actions menu has none of its story flags, so the list offers to turn them on.
#[test]
fn celestial_weapons_without_their_flags_get_a_gray_warning() {
    use ffx_core::{celestial, shortcuts};
    let mut app = Test::new().app;
    let warning = |app: &App| list(app.opened()).into_iter().find(|w| w.fix == Some(Fix::Celestials));
    assert_eq!(warning(&app), None);
    let all = shortcuts::celestials().unwrap();
    // Tidus's at full power, then Wakka's as found.
    app.change(|s| all[1].add(s));
    let one = warning(&app).unwrap();
    assert!(one.soft && one.text == "There's a celestial weapon without all the flags marked");
    assert_eq!(one.tip, "Tidus: weapon found\nTidus: crest used\nTidus: crest and sigil used");
    app.change(|s| all[8].add(s));
    let two = warning(&app).unwrap();
    assert!(two.text.starts_with("There are 2 ") && two.tip.ends_with("\nWakka: weapon found"));
    app.fix(Fix::Celestials);
    assert_eq!(warning(&app), None);
    assert!(celestial::unmarked(app.opened()).is_empty() && app.unsaved());
}

/// A save with something of every kind to warn about.
pub fn odd_save() -> Save {
    let mut odd = later();
    let strength = &edit::STRENGTH;
    odd.set_uint(edit::char_offset(22056, 5), 4, 1).unwrap();
    edit::write_stat(&mut odd, strength, 0, 255).unwrap();
    odd.set_uint(edit::char_offset(22085, 2), 1, 255).unwrap();
    // What Max Stats used to give Valefor. Yuna's HP below raises the aeons' too.
    edit::write_stat(&mut odd, strength, 8, 255).unwrap();
    // Tidus's Defense is fine for now, but not with every node.
    let soft = &edit::DEFENSE;
    let top = soft.max - stat_caps::grid_total(&odd, soft);
    edit::write_stat(&mut odd, soft, 0, top + 1).unwrap();
    edit::write_stat(&mut odd, &edit::BASE_HP, 1, 20_000).unwrap();
    stat_caps::fill(&mut odd, 1).unwrap();
    let worn = eq::list().into_iter().find(|e| eq::Record::read(&odd, e.record).is_ok_and(|r| r.occupied() && r.owner() < 7)).unwrap().record;
    let knight = tables::EQUIPMENT_APPEARANCE.iter().find(|e| e.name.contains("Knight Sword")).unwrap();
    eq::set_appearance(&mut odd, worn, knight).unwrap();
    // On weapons and armor alike.
    let twice = tables::find_name(tables::AUTO_ABILITIES, "No Encounters").unwrap();
    for slot in [1, 3] {
        eq::set_auto_ability(&mut odd, worn, slot, twice).unwrap();
    }
    eq::set_critical(&mut odd, worn, 50).unwrap();
    eq::set_damage_formula(&mut odd, worn, 17).unwrap();
    let slots = edit::inventory(&odd).unwrap();
    let (have, free) = (slots.iter().position(|s| !s.is_empty()).unwrap(), slots.iter().position(|s| s.is_empty()).unwrap());
    odd.set(edit::ITEM_CODES_OFFSET + 2 * free, &[slots[have].index, slots[have].kind]).unwrap();
    edit::set_slot_quantity(&mut odd, free, 1).unwrap();
    // Tidus is at level 3, which opens one slot.
    odd.set(blitzball::SLOTS, &[4]).unwrap();
    // Cindy can't learn Cure in the game.
    let cure = abilities::all().iter().find(|a| a.flag.label == "Cure").unwrap();
    abilities::set(&mut odd, 15, cure, true).unwrap();
    // Ultima on a second node, and Flare gone from the grid.
    let on_node = |s: &Save, name: &str| {
        let a = abilities::all().iter().find(|a| a.flag.label == name).unwrap();
        (a.node, (0..860).find(|&n| sphere::node_type(s, n) == Ok(a.node)).unwrap())
    };
    let ((ultima, _), (_, flare)) = (on_node(&odd, "Ultima"), on_node(&odd, "Flare"));
    sphere::set_node_type(&mut odd, flare, ultima).unwrap();
    odd.finalize(true);
    odd
}

/// Every kind of warning shows up in the ⚠ menu, its button makes it go away, and none of that writes to disk.
#[test]
fn the_warnings_menu_fixes_what_it_lists_and_writes_nothing() {
    let odd = odd_save();
    let (strength, soft) = (&edit::STRENGTH, &edit::DEFENSE);
    let top = soft.max - stat_caps::grid_total(&odd, soft);
    let mut t = Test::nothing_open(&[("ffx_012", odd.bytes())]);
    t.app.show_session(Session::open(&t.folder.path("ffx_012"), None).unwrap());
    t.app.warn_duplicates = false;
    let warned = |t: &Test| list(&t.app.sphere.pending.applied(t.app.opened()).unwrap());
    let first = warned(&t);
    let texts: Vec<_> = first.iter().map(|w| w.text.clone()).collect();
    for want in ["Lulu, Valefor and Ifrit are low on HP", "Auron has an overdrive gauge", "Valefor has an Aeon's Soul bonus that goes over the maximum", "Tidus: Strength 261, maximum 255", "Yuna: base HP 20,000 goes over 9,999", "can freeze a battle", "Sphere grid: Flare and Ultima not where the game has it", "Blitzball: Tidus's technique slots don't match the level", "Item on more than one line"] {
        assert!(texts.iter().any(|t| t.contains(want)), "{want}: {texts:#?}");
    }
    let soft_text = format!("Tidus: base Defense {}. {top} is the recommended maximum. See Help.", top + 1);
    let grey: Vec<_> = first.iter().skip_while(|w| !w.soft).map(|w| w.text.as_str()).collect();
    assert_eq!(grey, ["Lulu, Valefor and Ifrit are low on HP", &soft_text, "Yuna: base HP 20,000 goes over 9,999. Equip Break HP Limit armor, or lower it to 9,123.", "Valefor has an Aeon's Soul bonus that goes over the maximum. The extra does nothing", "Cindy has abilities the game normally doesn't give", "Guardian Armguard in equipment slot 1: No Encounters more than once", "Guardian Armguard in equipment slot 1: attack power or critical hit not normally in the game", "Guardian Armguard in equipment slot 1: unexpected damage formula", "Blitzball: Tidus's technique slots don't match the level"], "last, and all of them");
    assert!(!t.app.unsaved() && t.folder.untouched(), "looking changes nothing");
    // The hover text gives the numbers the fix arrives at.
    let tip = Fix::Stat { ch: 0, stat: strength }.tip(&odd);
    assert!(tip.starts_with("Activates every Strength node on the sphere grid for Tidus (+172) and lowers base Strength from 255 to 83, for a total of 255."), "{tip}");
    let mut fixed = odd.clone();
    actions::fix_stat(&mut fixed, 0, strength).unwrap();
    assert_eq!((edit::read_stat(&fixed, strength, 0), stat_caps::sphere_bonus(&fixed, 0, strength)), (Ok(83), 172));

    t.click("⚠ ⏷");
    let mut shown = t.shown();
    // Resting on the first Fix shows what it will do.
    let fix = shown.iter().filter(|t| t.label == "Fix").min_by(|a, b| a.rect.top().total_cmp(&b.rect.top())).expect("a button").rect.center();
    assert!(t.pointing_at(fix).contains("Sets the maximum to what the game uses"), "no hover text over the menu");
    // Moving off it takes the hover text away again, so it doesn't cover the buttons below.
    assert!(!t.pointing_at(pos2(10.0, 700.0)).contains("Sets the maximum to what the game uses"));
    // The menu stays open from one fix to the next.
    // HP over the maximum and under it are two lines with the same fix, and Yuna's base HP decides which one an aeon is on.
    let kinds = |list: &[Warning]| {
        let fixes: Vec<_> = list.iter().filter_map(|w| w.fix).collect();
        (0..fixes.len()).filter(|&i| !fixes[..i].contains(&fixes[i])).count()
    };
    let fixable = kinds(&first);
    for left in (0..fixable).rev() {
        let fix = shown.iter().find(|t| t.label == "Fix" || t.label == "Combine").expect("a button").rect.center();
        t.tap(fix);
        shown = t.shown();
        let now = warned(&t);
        assert_eq!(kinds(&now), left, "{}: {now:#?}", t.app.status);
        assert!(t.app.unsaved() && t.folder.untouched());
    }
    let look = shown.iter().find(|t| t.label.contains("freeze")).expect("the look has no fix").rect.center();
    t.tap(look);
    assert!(t.app.tab == Tab::Equipment && t.folder.untouched());

    // Discard takes the fixed stats back along with their nodes, but not HP and items.
    let save = &mut t.app.session.as_mut().unwrap().opened.save;
    t.app.sphere.pending.discard(save);
    assert_eq!((edit::read_stat(save, strength, 0), edit::read_stat(save, soft, 0)), (Ok(255), Ok(top + 1)));
}

/// Real saves have nothing to warn about, and then there is no button.
#[test]
fn no_warnings_for_the_games_own_saves() {
    for file in [early(), later(), save(fixtures::KEYSPHERE_BEFORE), save(fixtures::KEYSPHERE_AFTER)] {
        let found = list(&file);
        assert!(found.iter().all(|w| w.fix == Some(Fix::HpMp)), "{found:#?}");
    }
    assert!(!Test::new().has("⚠ ⏷"));
}

/// Gray stat warnings take one line for each character, and its Fix is one step to undo.
#[test]
fn gray_stat_warnings_take_one_line_per_character() {
    let mut t = Test::new();
    let everyone = |t: &mut Test, f: fn(&mut Save, usize) -> Result<(), String>| {
        let s = t.app.session.as_mut().unwrap();
        t.app.sphere.pending.edit_with_stats(&mut s.opened.save, |s| (0..sphere::PARTY).try_for_each(|ch| f(s, ch))).unwrap();
        s.dirty = true;
        t.frame(vec![]);
    };
    let shown = |t: &Test| t.app.now().applied();
    let of = |s: &Save, ch: usize| -> Vec<Warning> { list(s).into_iter().filter(|w| w.place == Place::Character(ch)).collect() };
    everyone(&mut t, actions::max_base_stats);
    let maxed = shown(&t);
    for (ch, who) in CHARACTERS.iter().enumerate().take(sphere::PARTY) {
        let lines = of(&maxed, ch);
        let high: Vec<_> = lines.iter().filter(|w| w.fix == Some(Fix::Stats(ch))).collect();
        assert_eq!(high.len(), 1, "{lines:#?}");
        assert!(high[0].soft && high[0].text == format!("{who}: {} base stats are higher than recommended", high_stats(&maxed, ch).len()), "{}", high[0].text);
        assert_eq!(high[0].tip.lines().count(), high_stats(&maxed, ch).len());
        assert!(!lines.iter().any(|w| matches!(w.fix, Some(Fix::Stat { .. }))), "{lines:#?}");
        assert_eq!(Fix::Stats(ch).tip(&maxed).lines().count(), high_stats(&maxed, ch).len());
    }
    let before = t.app.now();
    t.app.fix(Fix::Stats(0));
    t.frame(vec![]);
    let fixed = shown(&t);
    assert!(high_stats(&fixed, 0).is_empty() && !high_stats(&fixed, 1).is_empty(), "only his");
    assert!(stat_caps::mismatched(&fixed).iter().all(|m| m.ch != 0));
    t.undo();
    crate::tests::history_stress::assert_same(&t.app.now(), &before, "undone at once");
}

/// HP and MP that only lack Break Limit armor share a line without a Fix, as after Max Stats.
#[test]
fn hp_and_mp_without_break_armor_share_a_line() {
    let mut s = later();
    actions::max_stats(&mut s, 0).unwrap();
    let lines: Vec<_> = list(&s).into_iter().filter(|w| w.place == Place::Character(0)).collect();
    let texts: Vec<_> = lines.iter().map(|w| (w.text.as_str(), w.fix)).collect();
    assert_eq!(texts, [("Tidus: HP and MP stop at the lower limit without Break Limit armor", None)]);
    assert_eq!(lines[0].tip.lines().count(), 2);
}
