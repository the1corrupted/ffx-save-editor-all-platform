//! Tests of `ffx-core/src/stat_caps.rs`.

use super::*;
use crate::tests::fixtures::{later, stat};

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
    for s in [crate::tests::fixtures::early(), later()] {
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
    let break_hp = crate::tables::find_name(crate::tables::AUTO_ABILITIES, "Break HP Limit").unwrap();
    eq::set_auto_ability(&mut s, worn, 0, break_hp).unwrap();
    assert_eq!(over_now(&s, 0, hp), None);
    edit::write_stat(&mut s, hp, 0, 99999).unwrap();
    let o = over_now(&s, 0, hp).unwrap();
    assert_eq!((o.total.limit, o.break_armor, o.highest), (HP_CAP_BREAK, true, Some(80599)));
    // HP +30% on top: what Max Stats sets is still fine.
    let plus = crate::tables::find_name(crate::tables::AUTO_ABILITIES, "HP +30%").unwrap();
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
    let before = s.buf.clone();
    let Some(TooHigh::Sum(t)) = too_high(&s, 0, &edit::STRENGTH) else { panic!() };
    assert_eq!((t.base, t.nodes, t.limit, t.uncut()), (250, 6, 255, 256));
    assert_eq!(s.buf, before);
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
