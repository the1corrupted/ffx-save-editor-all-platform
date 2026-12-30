//! Tests of `ffx-core/src/stat_caps.rs`.

use super::*;
use crate::tests::fixtures::{auto_ability, early, later, stat};

#[test]
fn node_types_map_to_the_java_names() {
    for e in crate::tables::SPHERE_GRID_NODES {
        if let Some(n) = sphere::stat_nodes(e.id()) {
            let want = format!("{} +{}", n.stat.label.trim_start_matches("Base "), n.bonus(e.id()).unwrap());
            assert_eq!(e.name, want);
        }
    }
}

#[test]
fn base_plus_nodes_matches_the_stored_current_values() {
    let s = later();
    // Tidus is at full HP and MP in this save.
    let full = |label: &str, ch| edit::read_stat(&s, stat(label), ch).unwrap() + sphere_bonus(&s, ch, stat(label));
    assert_eq!(full("Base HP", 0), edit::read_stat(&s, stat("Current HP"), 0).unwrap());
    assert_eq!(full("Base MP", 0), edit::read_stat(&s, stat("Current MP"), 0).unwrap());
    // Yuna, Kimahri and Wakka are at full HP with HP +5% armor on top.
    for ch in [1, 3, 4] {
        assert_eq!(full("Base HP", ch) * 105 / 100, edit::read_stat(&s, stat("Current HP"), ch).unwrap(), "HP of {ch}");
    }
    assert_eq!(sphere_bonus(&s, 0, &edit::STRENGTH), 6);
}

#[test]
fn maximum_is_what_the_game_stored() {
    let s = later();
    for ch in 0..sphere::PARTY {
        if edit::activation(&s, ch).unwrap() & 1 == 1 {
            let stored = |stat| edit::read_stat(&s, stat, ch).unwrap();
            assert_eq!(maximum(&s, ch).unwrap(), (stored(&MAX_HP), stored(&MAX_MP)), "character {ch}");
        }
    }
}

#[test]
fn totals_match_what_the_game_stored() {
    let s = later();
    for ch in 0..edit::FIRST_AEON {
        for st in edit::BASE_STATS {
            let t = total(&s, ch, st, edit::read_stat(&s, st, ch).unwrap()).unwrap();
            assert_eq!((t.nodes == 0 || ch < sphere::PARTY, t.value()), (true, t.uncut()), "nobody is at a limit");
            if edit::activation(&s, ch).unwrap() & 1 == 1 && ch < sphere::PARTY {
                assert_eq!(edit::read_stat(&s, &crate::aeon::total_stat(st), ch), Ok(t.value()), "{} of {ch}", st.label);
            }
        }
    }
    let strength = stat("Strength");
    assert_eq!(total(&s, 0, strength, 255).map(|t| (t.nodes, t.uncut(), t.value())), Some((6, 261, 255)));
    assert_eq!(total(&s, 1, stat("Base HP"), 475).map(|t| (t.percent, t.limit)), Some((5, HP_CAP)));
    assert_eq!(total(&s, edit::FIRST_AEON, strength, 1), None);
    assert_eq!(total(&s, 0, stat("Current HP"), 1), None);
}

#[test]
fn mismatched_is_over_or_under_for_those_who_joined() {
    let mut s = later();
    assert_eq!(mismatched(&s), [], "nobody in this save is hurt, and armor counts");
    edit::write_stat(&mut s, stat("Current HP"), 0, 1).unwrap();
    edit::write_stat(&mut s, stat("Current MP"), 3, 999).unwrap();
    assert_eq!(mismatched(&s), [Mismatch { ch: 0, hp: true, mp: false, over: false }, Mismatch { ch: 3, hp: false, mp: true, over: true }]);
    fill(&mut s, 0).unwrap();
    edit::set_activation(&mut s, 3, 0).unwrap();
    assert_eq!(mismatched(&s), []);
}

#[test]
fn fill_goes_up_to_the_cap() {
    let mut s = later();
    edit::write_stat(&mut s, stat("Base HP"), 3, 9900).unwrap();
    edit::write_stat(&mut s, stat("Base MP"), 3, 990).unwrap();
    fill(&mut s, 3).unwrap();
    let now = |stat| edit::read_stat(&s, stat, 3).unwrap();
    assert_eq!((now(stat("Current HP")), now(&MAX_HP)), (HP_CAP, HP_CAP));
    assert_eq!((now(stat("Current MP")), now(&MAX_MP)), (MP_CAP, MP_CAP));
}

#[test]
fn starting_hp_and_mp_match_the_saves() {
    for s in [early(), later()] {
        let base = |ch| (edit::read_stat(&s, stat("Base HP"), ch).unwrap(), edit::read_stat(&s, stat("Base MP"), ch).unwrap());
        assert_eq!(std::array::from_fn(base), START_HP_MP);
    }
}

#[test]
fn hp_and_mp_go_by_what_the_character_has_now() {
    let (hp, mp) = (stat("Base HP"), stat("Base MP"));
    let start = later();
    assert!((0..sphere::PARTY).all(|ch| over_now(&start, ch, hp).is_none() && over_now(&start, ch, mp).is_none()));
    // Tidus has no HP or MP armor, Yuna has HP +5%.
    for (ch, st, limit, percent) in [(0, hp, HP_CAP, 0), (0, mp, MP_CAP, 0), (1, hp, HP_CAP, 5)] {
        let mut s = start.clone();
        edit::write_stat(&mut s, st, ch, 9999).unwrap();
        let o = over_now(&s, ch, st).unwrap();
        assert_eq!((o.total.limit, o.total.percent, o.break_armor, o.total.nodes), (limit, percent, false, sphere_bonus(&s, ch, st)));
        let highest = o.highest.unwrap();
        edit::write_stat(&mut s, st, ch, highest).unwrap();
        assert_eq!(over_now(&s, ch, st), None);
        let max = maximum(&s, ch).unwrap();
        assert!([max.0, max.1].contains(&limit) || percent > 0);
        edit::write_stat(&mut s, st, ch, highest + 1).unwrap();
        assert_eq!(over_now(&s, ch, st).unwrap().highest, Some(highest));
    }
    // Every HP node of this grid together is 19400, so no base helps without the armor.
    let mut s = start.clone();
    sphere::activate_all(&mut s, Some(0)).unwrap();
    assert_eq!(over_now(&s, 0, hp), None, "but that is normal with the starting base");
    edit::write_stat(&mut s, hp, 0, 521).unwrap();
    assert_eq!(over_now(&s, 0, hp).unwrap().highest, None);
    assert_eq!([hp, mp].map(|st| recommended_base(&s, st, st.max)), [Some(80599), Some(8659)]);
    // With it there is room again.
    let worn = (0..eq::RECORDS).find(|&r| Record::read(&s, r).is_ok_and(|r| r.occupied() && r.is_armor() && r.equipped_on() == 0)).unwrap();
    let break_hp = auto_ability("Break HP Limit");
    eq::set_auto_ability(&mut s, worn, 0, break_hp).unwrap();
    assert_eq!(over_now(&s, 0, hp), None);
    edit::write_stat(&mut s, hp, 0, 99999).unwrap();
    let o = over_now(&s, 0, hp).unwrap();
    assert_eq!((o.total.limit, o.break_armor, o.highest), (HP_CAP_BREAK, true, Some(80599)));
    // HP +30% on top: what Max Stats sets is still fine.
    let plus = auto_ability("HP +30%");
    eq::set_auto_ability(&mut s, worn, 1, plus).unwrap();
    for (base, over) in [(80599, false), (80600, true)] {
        edit::write_stat(&mut s, hp, 0, base).unwrap();
        assert_eq!(maximum(&s, 0).unwrap().0, HP_CAP_BREAK);
        assert_eq!(over_now(&s, 0, hp).is_some(), over, "{base}");
    }
}

#[test]
fn a_stat_that_is_too_high_is_flagged_and_nothing_changes() {
    let mut s = later();
    assert!(edit::BASE_STATS.iter().all(|st| too_high(&s, 0, st).is_none()));
    edit::write_stat(&mut s, &edit::STRENGTH, 0, 250).unwrap();
    let before = s.bytes().to_vec();
    let Some(TooHigh::Sum(t)) = too_high(&s, 0, &edit::STRENGTH) else { panic!() };
    assert_eq!((t.base, t.nodes, t.limit, t.uncut()), (250, 6, 255, 256));
    assert_eq!(s.bytes(), before);
    edit::write_stat(&mut s, &edit::STRENGTH, 0, 249).unwrap();
    assert_eq!(too_high(&s, 0, &edit::STRENGTH), Some(TooHigh::Recommended(255 - 172)));
    edit::write_stat(&mut s, &BASE_HP, 0, 9700).unwrap();
    assert!(matches!(too_high(&s, 0, &BASE_HP), Some(TooHigh::Now(o)) if o.total.limit == HP_CAP));
}

/// Reachable without an editor, so it gets no warning. More than the starting base still does.
#[test]
fn a_full_grid_on_the_starting_stats_is_fine() {
    let mut s = later();
    // More Strength nodes than the game's grid has, as after Clear and Black Magic Spheres.
    (0..100).for_each(|n| s.set(sphere::node_offset(n), &[5, 0]).unwrap());
    sphere::activate_all(&mut s, None).unwrap();
    for ch in 0..sphere::PARTY {
        for stat in edit::BASE_STATS {
            edit::write_stat(&mut s, stat, ch, start_base(ch, stat).unwrap()).unwrap();
            assert_eq!(too_high(&s, ch, stat), None, "{} of {ch}", stat.label);
        }
        let strength = total(&s, ch, &edit::STRENGTH, start_base(ch, &edit::STRENGTH).unwrap()).unwrap();
        assert!(strength.uncut() > 255 && strength.value() == 255);
        edit::write_stat(&mut s, &edit::STRENGTH, ch, strength.base + 1).unwrap();
        assert!(matches!(too_high(&s, ch, &edit::STRENGTH), Some(TooHigh::NodesAlone(_))));
    }
    assert_eq!(start_base(edit::SEYMOUR, &edit::STRENGTH), None);
}

#[test]
fn seymour_can_have_any_hp_and_mp() {
    let mut s = later();
    for stat in edit::BASE_STATS {
        edit::write_stat(&mut s, stat, edit::SEYMOUR, stat.max).unwrap();
        assert_eq!(too_high(&s, edit::SEYMOUR, stat), None);
    }
}

/// Give what Tidus wears these abilities, the rest of its slots being empty.
fn wear(s: &mut Save, armor: bool, names: &[&str]) {
    let record = s.u8(eq::worn_offset(edit::TIDUS, armor)).unwrap() as usize;
    for slot in 0..eq::AUTO_ABILITY_SLOTS {
        eq::set_auto_ability(s, record, slot, auto_ability(names.get(slot).copied().unwrap_or("Empty"))).unwrap();
    }
}

#[test]
fn the_gear_bonus_adds_up_what_is_worn() {
    let mut s = later();
    wear(&mut s, false, &["Strength +5%", "Magic +20%", "HP +30%"]);
    wear(&mut s, true, &["Strength +3%", "Defense +10%", "HP +5%", "HP +10%"]);
    let bonus = |s: &Save, stat: &Stat| gear_bonus(s, edit::TIDUS, stat);
    let of = |abilities: &[&'static str], percent| Some(GearBonus { abilities: abilities.to_vec(), percent });
    let mut strength = bonus(&s, &edit::STRENGTH).unwrap();
    strength.abilities.sort();
    assert_eq!(Some(strength), of(&["Strength +3%", "Strength +5%"], 8), "weapon and armor");
    assert_eq!(bonus(&s, &edit::MAGIC), of(&["Magic +20%"], 20));
    assert_eq!(bonus(&s, &edit::DEFENSE), of(&["Defense +10%"], 10));
    assert_eq!(bonus(&s, &edit::MAGIC_DEFENSE), of(&[], 0));
    assert_eq!(bonus(&s, &BASE_HP), of(&["HP +5%", "HP +10%"], 15), "only on armor");
    // No ability raises these, and the aeons' gear has none of them.
    assert_eq!(bonus(&s, stat("Agility")), None);
    assert_eq!(bonus(&s, &CURRENT_HP), None);
    assert_eq!(gear_bonus(&s, edit::FIRST_AEON, &edit::STRENGTH), None);
    // What nobody wears doesn't count.
    let armor = s.u8(eq::worn_offset(edit::TIDUS, true)).unwrap() as usize;
    eq::set_equipped_on(&mut s, armor, edit::NOBODY).unwrap();
    assert_eq!(bonus(&s, &edit::STRENGTH), of(&["Strength +5%"], 5));
    assert_eq!(bonus(&s, &BASE_HP), of(&[], 0));
}

/// Only HP and MP change with the gear. The other bonuses count in battle.
#[test]
fn only_hp_and_mp_have_the_gear_in_the_total() {
    let mut s = later();
    wear(&mut s, false, &["Strength +20%"]);
    wear(&mut s, true, &["HP +10%", "MP +20%", "Strength +20%"]);
    let of = |st: &Stat, base| total(&s, edit::TIDUS, st, base).unwrap();
    let hp = of(&BASE_HP, 1000);
    assert_eq!((hp.without_gear(), hp.from_gear()), (1000 + hp.nodes, (1000 + hp.nodes) / 10));
    assert_eq!(hp.value(), hp.without_gear() + hp.from_gear());
    let mp = of(&BASE_MP, 100);
    assert_eq!(mp.from_gear(), (100 + mp.nodes) / 5);
    let strength = of(&edit::STRENGTH, 50);
    assert_eq!((strength.from_gear(), strength.value()), (0, 56));
}

/// Full stays full, a hurt character only comes down to the maximum, and what the edit wrote itself is kept if it fits.
#[test]
fn current_hp_and_mp_follow_the_maximum() {
    let start = later();
    let hp = |s: &Save| edit::read_stat(s, &CURRENT_HP, 0).unwrap();
    let most = |s: &Save| maximum(s, 0).unwrap().0;
    let nodes = most(&start) - 520;
    assert_eq!(hp(&start), most(&start), "Tidus starts out full");
    let edited = |current: u32, base: u32, written: Option<u32>| {
        let mut s = start.clone();
        edit::write_stat(&mut s, &CURRENT_HP, 0, current).unwrap();
        let before = Vitals::read(&s);
        edit::write_stat(&mut s, &BASE_HP, 0, base).unwrap();
        written.map(|v| edit::write_stat(&mut s, &CURRENT_HP, 0, v).unwrap());
        let now = Vitals::read(&s);
        let changed = follow_maximum(&mut s, &before, &before, &now).unwrap();
        (hp(&s), changed)
    };
    let full = 520 + nodes;
    assert_eq!(edited(full, 3000, None), (3000 + nodes, true), "full stays full");
    assert_eq!(edited(full, 100, None), (100 + nodes, true));
    assert_eq!(edited(300, 3000, None), (300, false), "hurt stays hurt");
    assert_eq!(edited(full - 1, 100, None), (100 + nodes, true), "but comes down");
    assert_eq!(edited(full + 5000, 3000, None), (3000 + nodes, true), "too high comes down");
    assert_eq!(edited(300, 520, None), (300, false));
    assert_eq!(edited(full + 5000, 520, None), (full + 5000, false), "without a new maximum nothing is written");
    assert_eq!(edited(full, 3000, Some(1234)), (1234, false), "the edit set it");
    assert_eq!(edited(full, 3000, Some(9999)), (3000 + nodes, true));
}

/// Yuna's base HP and MP count for the aeons too.
#[test]
fn the_aeons_follow_yuna() {
    let mut s = later();
    (edit::FIRST_AEON..edit::CHARACTER_COUNT).for_each(|ch| fill(&mut s, ch).unwrap());
    let before = Vitals::read(&s);
    edit::write_stat(&mut s, &BASE_HP, edit::YUNA, 9000).unwrap();
    edit::write_stat(&mut s, &BASE_MP, edit::YUNA, 900).unwrap();
    let now = Vitals::read(&s);
    assert_ne!(before, now);
    assert!(follow_maximum(&mut s, &before, &before, &now).unwrap());
    for ch in edit::FIRST_AEON..edit::CHARACTER_COUNT {
        let current = [CURRENT_HP, CURRENT_MP].map(|st| edit::read_stat(&s, &st, ch).unwrap());
        assert_eq!((current[0], current[1]), maximum(&s, ch).unwrap(), "aeon {ch}");
    }
}
