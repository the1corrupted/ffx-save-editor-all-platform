//! Tests of `ffx-core/src/actions.rs`.

use super::*;
use crate::edit::char_offset;
use crate::flags::CHARACTER_STRIDE;
use crate::tests::fixtures::{changed, early, later, set_activated, stat};

#[test]
fn only_tidus_in_party_matches_the_games_solo_saves() {
    for (seymour, after) in [(0, 0), (16, 16), (17, 16)] {
        let mut s = later();
        edit::set_activation(&mut s, 0, 0).unwrap();
        edit::set_activation(&mut s, SEYMOUR, seymour).unwrap();
        let mut want = s.bytes().to_vec();
        only_tidus_in_party(&mut s).unwrap();
        // The party order, and its copy in the header.
        for start in [PARTY_ORDER_OFFSET..PARTY_ORDER_OFFSET + 18, 5..12] {
            want[start.clone()].fill(0xFF);
            want[start.start] = 0;
        }
        for (ch, v) in [17, 0, 0, 0, 0, 0, 0, after].into_iter().enumerate() {
            want[22072 + CHARACTER_STRIDE * ch] = v;
        }
        assert_eq!(s.bytes(), want, "nothing else changes");
    }
}

#[test]
fn fixing_a_stat_does_what_max_stats_does_to_it() {
    for (i, stat) in edit::BASE_STATS.iter().enumerate() {
        // HP and MP of the party have a rule of their own.
        for ch in [0, 5, SEYMOUR].into_iter().filter(|&ch| i > 1 || ch == SEYMOUR) {
            let mut s = later();
            let raw_max = if stat.size == 1 { 255 } else { 120_000 };
            s.set_uint(char_offset(stat.offset, ch), stat.size, raw_max).unwrap();
            let (mut fixed, mut maxed) = (s.clone(), s.clone());
            fix_stat(&mut fixed, ch, stat).unwrap();
            max_stats(&mut maxed, ch).unwrap();
            let total = |s: &Save| edit::read_stat(s, stat, ch).unwrap() + stat_caps::sphere_bonus(s, ch, stat);
            assert_eq!((total(&fixed), total(&maxed)), (stat.max, stat.max), "{} of {ch}", stat.label);
            assert_eq!(edit::read_stat(&fixed, stat, ch), edit::read_stat(&maxed, stat, ch));
            // The other stats and their nodes, and everyone else's nodes, stay.
            for other in edit::BASE_STATS.iter().filter(|o| o.label != stat.label) {
                assert_eq!(edit::read_stat(&fixed, other, ch), edit::read_stat(&s, other, ch));
                assert_eq!(stat_caps::sphere_bonus(&fixed, ch, other), stat_caps::sphere_bonus(&s, ch, other));
            }
            for c in (0..sphere::PARTY).filter(|&c| c != ch) {
                assert_eq!(stat_caps::sphere_bonus(&fixed, c, stat), stat_caps::sphere_bonus(&s, c, stat));
            }
            // Sphere levels, AP, gauge and kills too.
            for o in [22052, 22085, 22087, 22088, 22112] {
                assert_eq!(fixed.uint(char_offset(o, ch), 1), s.uint(char_offset(o, ch), 1));
            }
            if i > 1 {
                assert_eq!(fixed.uint(char_offset(22056, ch), 4), s.uint(char_offset(22056, ch), 4), "current HP");
            }
        }
    }
}

#[test]
fn fixing_hp_or_mp_resets_the_base() {
    for (i, label) in ["Base HP", "Base MP"].into_iter().enumerate() {
        let stat = &edit::BASE_STATS[i];
        assert_eq!(stat.label, label);
        for ch in 0..sphere::PARTY {
            let mut s = later();
            edit::write_stat(&mut s, stat, ch, stat.max).unwrap();
            let start = edit::read_stat(&later(), stat, ch).unwrap();
            let mut want = s.clone();
            edit::write_stat(&mut want, stat, ch, start).unwrap();
            stat_caps::fill(&mut want, ch).unwrap();
            fix_stat(&mut s, ch, stat).unwrap();
            assert!(s.bytes() == want.bytes() && stat_caps::over_now(&s, ch, stat).is_none());
        }
    }
    // With every node too, where the nodes stay and pass the limit on their own.
    let mut s = later();
    max_stats(&mut s, 0).unwrap();
    let nodes = stat_caps::sphere_bonus(&s, 0, &edit::BASE_HP);
    fix_stat(&mut s, 0, &edit::BASE_HP).unwrap();
    assert_eq!((edit::read_stat(&s, &edit::BASE_HP, 0), stat_caps::sphere_bonus(&s, 0, &edit::BASE_HP)), (Ok(520), nodes));
    assert_eq!(edit::read_stat(&s, &edit::BASE_MP, 0), Ok(8659), "MP stays");
    assert_eq!(stat_caps::over_now(&s, 0, &edit::BASE_HP), None);
}

/// A grid with too many Strength nodes: only the base goes down, or nothing does.
#[test]
fn fixing_a_stat_with_too_many_nodes() {
    let strength = &edit::STRENGTH;
    let mut s = later();
    (0..100).for_each(|n| s.set(sphere::node_offset(n), &[5, 0]).unwrap());
    assert!(stat_caps::grid_total(&s, strength) >= 255);
    for n in 0..10 {
        set_activated(&mut s, n, 0, true);
    }
    edit::write_stat(&mut s, strength, 0, 255).unwrap();
    let nodes = stat_caps::sphere_bonus(&s, 0, strength);
    fix_stat(&mut s, 0, strength).unwrap();
    assert_eq!(stat_caps::sphere_bonus(&s, 0, strength), nodes);
    assert_eq!(edit::read_stat(&s, strength, 0), Ok(255 - nodes));
    // Not below the 15 Tidus starts with, though 252 from the nodes leaves only 3.
    let mut most = s.clone();
    (0..63).for_each(|n| set_activated(&mut most, n, 0, true));
    assert_eq!(stat_caps::sphere_bonus(&most, 0, strength), 252);
    fix_stat(&mut most, 0, strength).unwrap();
    assert_eq!((edit::read_stat(&most, strength, 0), stat_caps::too_high(&most, 0, strength)), (Ok(15), None));
    (0..100).for_each(|n| s.set(sphere::node_offset(n), &[5, 1]).unwrap());
    assert_eq!(stat_caps::over_base_max(&s, 0, strength), None, "no base stat would do");
    let before = s.bytes().to_vec();
    assert!(fix_stat(&mut s, 0, strength).is_err());
    assert_eq!(s.bytes(), before);
}

#[test]
fn all_overdrive_modes_go_to_everyone_but_the_aeons() {
    let mut s = later();
    let before = s.bytes().to_vec();
    get_all_overdrive_modes(&mut s, &mut Counts::default(), FIRST_AEON).unwrap();
    assert_eq!(s.bytes(), before, "one aeon");
    get_all_overdrive_modes_everyone(&mut s, &mut Counts::default()).unwrap();
    let mut want = before;
    for ch in 0..FIRST_AEON {
        let b = CHARACTER_STRIDE * ch;
        want[b + 22124..b + 22158].fill(0);
        want[b + 22164..b + 22166].fill(0xFF);
        want[b + 22166] |= 1;
    }
    assert_eq!(s.bytes(), want);
}

#[test]
fn party_members_swap_and_lose_repeats() {
    let mut s = later();
    s.set(PARTY_ORDER_OFFSET, &[0xFF; CHARACTER_COUNT]).unwrap();
    s.set(PARTY_ORDER_OFFSET, &[0, 1, 0, 0xFF, 1, 5]).unwrap();
    empty_repeated_party_members(&mut s).unwrap();
    assert_eq!(s.get(PARTY_ORDER_OFFSET, 7).unwrap(), [0, 1, 0xFF, 0xFF, 0xFF, 5, 0xFF]);
    swap_party_members(&mut s, 1, 5).unwrap();
    assert_eq!(s.get(PARTY_ORDER_OFFSET, 7).unwrap(), [0, 5, 0xFF, 0xFF, 0xFF, 1, 0xFF]);
    // The header has the same seven.
    assert_eq!(s.get(5, 7).unwrap(), [0, 5, 0xFF, 0xFF, 0xFF, 1, 0xFF]);
}

/// The first slots of the party order.
fn order(s: &Save) -> Vec<u8> {
    s.get(PARTY_ORDER_OFFSET, 8).unwrap().to_vec()
}

#[test]
fn the_party_order_follows_the_activation() {
    const NO: u8 = edit::NOBODY;
    const KIMAHRI: usize = 3;
    let mut s = later();
    only_tidus_in_party(&mut s).unwrap();
    assert!(!can_set_activation(&s, TIDUS, 0) && set_activation(&mut s, TIDUS, 0).is_err(), "the last one stays");
    assert_eq!((order(&s)[0], edit::activation(&s, TIDUS)), (0, Ok(17)));
    set_activation(&mut s, KIMAHRI, 17).unwrap();
    set_activation(&mut s, 1, 17).unwrap();
    // Again changes nothing.
    set_activation(&mut s, KIMAHRI, 17).unwrap();
    assert_eq!(order(&s), [0, 3, 1, NO, NO, NO, NO, NO]);
    // The header has the same.
    assert_eq!(s.get(HEADER_PARTY.start, 7).unwrap(), &order(&s)[..7]);
    set_activation(&mut s, TIDUS, 16).unwrap();
    assert_eq!(order(&s), [3, 1, NO, NO, NO, NO, NO, NO]);
    assert_eq!(s.get(HEADER_PARTY.start, 7).unwrap(), &order(&s)[..7]);

    // A real order with an empty slot 4: whoever is behind it moves up too.
    s.set(PARTY_ORDER_OFFSET, &[0, 1, 2, NO, 4, 5]).unwrap();
    set_activation(&mut s, 1, 0).unwrap();
    assert_eq!(order(&s), [0, 2, 4, 5, NO, NO, NO, NO]);
    // Later gaps stay where they are for those in front of them.
    s.set(PARTY_ORDER_OFFSET, &[0, 1, 2, NO, 4, 5]).unwrap();
    set_activation(&mut s, 5, 0).unwrap();
    assert_eq!(order(&s), [0, 1, 2, NO, 4, NO, NO, NO]);
    set_activation(&mut s, 5, 17).unwrap();
    assert_eq!(order(&s), [0, 1, 2, NO, 4, 5, NO, NO]);
    // Seymour is like the others, and goes back out either way.
    for off in [16, 0] {
        set_activation(&mut s, SEYMOUR, 17).unwrap();
        assert_eq!((order(&s), edit::activation(&s, SEYMOUR)), (vec![0, 1, 2, NO, 4, 5, 7, NO], Ok(17)));
        set_activation(&mut s, SEYMOUR, off).unwrap();
        assert_eq!((order(&s), edit::activation(&s, SEYMOUR)), (vec![0, 1, 2, NO, 4, 5, NO, NO], Ok(off)));
    }
    // The aeons don't join by themselves.
    let before = order(&s);
    (FIRST_AEON..CHARACTER_COUNT).for_each(|ch| set_activation(&mut s, ch, 17).unwrap());
    assert_eq!(order(&s), before);
    // With the very last slot taken, there is still room.
    s.set(PARTY_ORDER_OFFSET + 17, &[8]).unwrap();
    set_activation(&mut s, 6, 17).unwrap();
    assert_eq!(order(&s), [0, 1, 2, 6, 4, 5, NO, NO]);
}

#[test]
fn leaving_a_party_slot_inactivates() {
    const NO: u8 = edit::NOBODY;
    let mut s = later();
    only_tidus_in_party(&mut s).unwrap();
    for ch in [1, 3, 5] {
        set_activation(&mut s, ch, 17).unwrap();
    }
    change_party_slot(&mut s, 1, NO).unwrap();
    assert_eq!((order(&s)[..4].to_vec(), edit::activation(&s, 1)), (vec![0, 3, 5, NO], Ok(0)));
    assert_eq!(s.get(HEADER_PARTY.start, 7).unwrap(), &order(&s)[..7]);
    // Someone else takes Kimahri's place, here an aeon, whose own activation stays.
    let valefor = edit::activation(&s, 8);
    change_party_slot(&mut s, 1, 8).unwrap();
    assert_eq!((order(&s)[..4].to_vec(), edit::activation(&s, 3)), (vec![0, 8, 5, NO], Ok(0)));
    change_party_slot(&mut s, 1, NO).unwrap();
    assert_eq!((order(&s)[..4].to_vec(), edit::activation(&s, 8)), (vec![0, 5, NO, NO], valefor));
    // Seymour is turned off too, but to another value.
    for before in [17, 16, 0] {
        edit::set_activation(&mut s, SEYMOUR, before).unwrap();
        change_party_slot(&mut s, 2, 7).unwrap();
        assert_eq!(edit::activation(&s, SEYMOUR), Ok(17), "going in enables him");
        change_party_slot(&mut s, 2, NO).unwrap();
        assert_eq!((order(&s)[..4].to_vec(), edit::activation(&s, SEYMOUR)), (vec![0, 5, NO, NO], Ok(16)));
    }
    // Whoever is in another slot too is still in the party.
    s.set(PARTY_ORDER_OFFSET + 2, &[5]).unwrap();
    change_party_slot(&mut s, 2, NO).unwrap();
    assert_eq!((order(&s)[..4].to_vec(), edit::activation(&s, 5)), (vec![0, 5, NO, NO], Ok(17)));
    // The same choice again, or the last one in the party, changes nothing.
    change_party_slot(&mut s, 1, 5).unwrap();
    change_party_slot(&mut s, 1, NO).unwrap();
    let before = s.bytes().to_vec();
    assert!(change_party_slot(&mut s, 0, NO).is_err());
    assert_eq!(s.bytes(), before);
}

#[test]
fn the_party_order_and_the_activation_change_together() {
    let mut s = later();
    only_tidus_in_party(&mut s).unwrap();
    let aeon = edit::activation(&s, 8);
    let with = |ids: &[u8]| std::array::from_fn(|i| ids.get(i).copied().unwrap_or(edit::NOBODY));
    let on = |s: &Save| (0..=SEYMOUR).filter(|&ch| edit::activation(s, ch) == Ok(17)).collect::<Vec<_>>();
    set_party(&mut s, with(&[7, 2, 8, 0])).unwrap();
    assert_eq!((order(&s)[..5].to_vec(), on(&s)), (vec![7, 2, 8, 0, edit::NOBODY], vec![0, 2, 7]));
    assert_eq!(s.get(HEADER_PARTY.start, 4).unwrap(), [8, 2, 8, 0], "the load screen has 8 for Seymour");
    // Someone who stays keeps an activation that doesn't fit.
    edit::set_activation(&mut s, 2, 16).unwrap();
    set_party(&mut s, with(&[2, 3])).unwrap();
    assert_eq!((on(&s), edit::activation(&s, 2), edit::activation(&s, SEYMOUR)), (vec![3], Ok(16), Ok(16)));
    assert_eq!(edit::activation(&s, 8), aeon);
    let before = s.bytes().to_vec();
    assert!(set_party(&mut s, with(&[])).is_err() && s.bytes() == before);
}

#[test]
fn picking_a_party_member_swaps_any_two_slots() {
    let mut s = later();
    only_tidus_in_party(&mut s).unwrap();
    [1, 2, 3, 4].into_iter().for_each(|ch| set_activation(&mut s, ch, 17).unwrap());
    let activations = |s: &Save| -> Vec<u8> { (0..CHARACTER_COUNT).map(|ch| edit::activation(s, ch).unwrap()).collect() };
    let before = activations(&s);
    // Slot 5 to slot 1.
    pick_for_party_slot(&mut s, 0, 4).unwrap();
    assert_eq!(order(&s)[..5], [4, 1, 2, 3, 0]);
    assert_eq!(s.get(HEADER_PARTY.start, 7).unwrap(), &order(&s)[..7]);
    // Themselves again.
    pick_for_party_slot(&mut s, 0, 4).unwrap();
    assert_eq!((order(&s)[..5].to_vec(), activations(&s)), (vec![4, 1, 2, 3, 0], before));
    // Someone new still takes the slot.
    pick_for_party_slot(&mut s, 5, 6).unwrap();
    assert_eq!((order(&s)[5], edit::activation(&s, 6)), (6, Ok(17)));
    pick_for_party_slot(&mut s, 5, edit::NOBODY).unwrap();
    assert_eq!((order(&s)[5], edit::activation(&s, 6)), (edit::NOBODY, Ok(0)));
}

#[test]
fn set_activation_everyone_keeps_someone_in_the_party() {
    let mut s = later();
    let first = edit::party_member(&s, 0).unwrap();
    let activations = |s: &Save| -> Vec<u8> { (0..CHARACTER_COUNT).map(|ch| edit::activation(s, ch).unwrap()).collect() };
    for v in [16, 0] {
        set_activation_everyone(&mut s, v).unwrap();
        assert!(activations(&s).iter().enumerate().all(|(ch, &a)| a == if ch == first as usize { 17 } else { v }));
        assert_eq!(order(&s)[..2], [first, edit::NOBODY]);
    }
    set_activation_everyone(&mut s, 17).unwrap();
    assert_eq!(activations(&s), [17; CHARACTER_COUNT]);
    let mut party = members(&s);
    assert_eq!(party[0], first);
    party.sort();
    assert_eq!(party, [0, 1, 2, 3, 4, 5, 6, 7]);
    // Seymour can't be turned off either if he is the last one, but a main character is kept rather than him.
    set_party(&mut s, std::array::from_fn(|i| if i == 0 { 7 } else { edit::NOBODY })).unwrap();
    assert!(!can_set_activation(&s, SEYMOUR, 0) && set_activation(&mut s, SEYMOUR, 0).is_err());
    set_activation_everyone(&mut s, 0).unwrap();
    assert_eq!((members(&s), edit::activation(&s, SEYMOUR)), (vec![7], Ok(17)));
    set_activation(&mut s, 3, 17).unwrap();
    set_activation_everyone(&mut s, 0).unwrap();
    assert_eq!((members(&s), edit::activation(&s, SEYMOUR)), (vec![3], Ok(0)));
}

#[test]
fn apply_syncs_already_hold_on_real_saves() {
    for mut s in [early(), later()] {
        let before = s.bytes().to_vec();
        sync_copies(&mut s).unwrap();
        sync_wetsuit(&mut s).unwrap();
        assert_eq!(s.bytes(), before, "gil, primer count and time copy already match what the game wrote");
    }
    let mut s = later();
    let before = s.bytes().to_vec();
    sync_party_header(&mut s).unwrap();
    assert_eq!(s.bytes(), before);
}

#[test]
fn max_stats_without_a_grid_matches_java_but_for_the_real_maximum() {
    for ch in sphere::PARTY..CHARACTER_COUNT {
        let total = |stat: &Stat| edit::read_stat(&later(), &aeon::total_stat(stat), ch).unwrap();
        let mut s = later();
        let mut want = s.bytes().to_vec();
        // An edited gauge maximum is put back.
        s.bytes_mut()[CHARACTER_STRIDE * ch + 22086] = 255;
        max_stats(&mut s, ch).unwrap();
        let b = CHARACTER_STRIDE * ch;
        // The aeons have Break HP Limit and Break MP Limit armor; Seymour doesn't.
        let (hp, mp) = if ch >= FIRST_AEON { (99999, 9999) } else { (9999, 999) };
        for (o, v) in [(22032, 99999u32), (22036, 9999), (22052, 0), (22056, hp), (22060, mp), (22064, hp), (22068, mp), (22112, 10000)] {
            want[b + o..b + o + 4].copy_from_slice(&v.to_le_bytes());
        }
        want[b + 22040..=b + 22047].fill(255);
        if ch >= FIRST_AEON {
            // Java wrote the limits themselves as the bonus.
            for (i, stat) in edit::BASE_STATS.iter().enumerate() {
                let bonus = stat.max - total(stat);
                match i {
                    0 | 1 => want[b + stat.offset..][..4].copy_from_slice(&bonus.to_le_bytes()),
                    _ => want[b + stat.offset] = bonus as u8,
                }
            }
            want[b + 22075..=b + 22082].fill(255);
        }
        want[b + 22085] = if ch >= FIRST_AEON { 20 } else { 100 };
        want[b + 22087] = 99;
        want[b + 22088] = 101;
        assert_eq!(s.bytes(), want, "character {ch}");
    }
}

#[test]
fn max_stats_counts_the_sphere_grid() {
    for before in [early(), later()] {
        for ch in 0..sphere::PARTY {
            let mut s = before.clone();
            max_stats(&mut s, ch).unwrap();
            for i in 0..sphere::NODE_SLOTS {
                let t = sphere::node_type(&s, i).unwrap();
                assert_eq!(t, sphere::node_type(&before, i).unwrap());
                for c in 0..sphere::PARTY {
                    let was = sphere::activated(&before, i, c).unwrap();
                    let want = was || (c == ch && sphere::is_stat(t));
                    assert_eq!(sphere::activated(&s, i, c).unwrap(), want, "node {i}, character {c}");
                }
            }
            for stat in edit::BASE_STATS {
                let base = edit::read_stat(&s, stat, ch).unwrap();
                assert_eq!(base + stat_caps::sphere_bonus(&s, ch, stat), stat.max, "{} of {ch}", stat.label);
                // Without the armor, only the armor is missing: the nodes reach 9999 and 999 alone.
                if edit::BASE_STATS[..2].contains(stat) {
                    assert!(stat_caps::over_now(&s, ch, stat).unwrap().needs_armor());
                }
                for other in (0..CHARACTER_COUNT).filter(|&c| c != ch) {
                    assert_eq!(edit::read_stat(&s, stat, other), edit::read_stat(&before, stat, other));
                }
            }
            let stored = |o| s.uint(CHARACTER_STRIDE * ch + o, 4).unwrap();
            assert_eq!((stored(22056), stored(22060)), stat_caps::maximum(&s, ch).unwrap());
            let once = s.bytes().to_vec();
            max_stats(&mut s, ch).unwrap();
            assert_eq!(s.bytes(), once, "a second click changes nothing");
        }
    }
    // The standard grid's own nodes, as a check on the numbers.
    let mut s = later();
    max_stats(&mut s, 0).unwrap();
    assert_eq!((s.uint(22032, 4), s.uint(22036, 4), s.u8(22040)), (Ok(99999 - 19400), Ok(9999 - 1340), Ok(255 - 172)));
}

#[test]
fn max_stats_when_the_nodes_alone_pass_the_limit() {
    let mut s = later();
    sphere::max_sphere_grid(&mut s).unwrap();
    max_stats(&mut s, 0).unwrap();
    let base = |l: &str| edit::read_stat(&s, stat(l), 0).unwrap();
    assert_eq!((base("Base HP"), base("Base MP"), base("Strength")), (520, 9999 - 1020, 15), "where the game starts them");
    assert_eq!(base("Accuracy"), 255, "no accuracy nodes are left on the grid");
}

#[test]
fn get_99_fills_every_slot_in_order() {
    let mut s = early();
    get_99_of_every_item(&mut s).unwrap();
    let inv = edit::inventory(&s).unwrap();
    assert_eq!(inv[6].name(), "Phoenix Down");
    assert!(inv.iter().all(|x| x.quantity == 99 && x.kind == 0x20));
    assert!(edit::duplicate_slots(&s).unwrap().is_empty());
}

#[test]
fn key_items_get_all_leaves_cloudy_mirror_and_counts_primers() {
    let mut s = early();
    get_all_key_items(&mut s).unwrap();
    sync_copies(&mut s).unwrap();
    assert!(!KEY_ITEMS[0].is_on(&s).unwrap());
    assert!(KEY_ITEMS[1].is_on(&s).unwrap());
    assert_eq!(s.u8(3212).unwrap(), 26);
}

#[test]
fn get_key_items_leaves_the_others() {
    assert_eq!((PRIMERS.len(), CRESTS_AND_SIGILS.len()), (26, 14));
    assert!(PRIMERS.iter().all(|f| f.label.starts_with("Al Bhed Primer")));
    assert!(CRESTS_AND_SIGILS.iter().all(|f| f.label.contains("Crest") || f.label.contains("Sigil")));
    for items in [PRIMERS, CRESTS_AND_SIGILS] {
        let mut s = early();
        let before = s.clone();
        assert!(!has_key_items(&s, items).unwrap());
        get_key_items(&mut s, items).unwrap();
        assert!(has_key_items(&s, items).unwrap());
        let bits = |o: usize| items.iter().flat_map(|f| f.bits).filter(|b| b.offset == o).fold(0u8, |m, b| m | 1 << b.bit);
        for o in 0..s.bytes().len() {
            assert_eq!(s.bytes()[o], before.bytes()[o] | bits(o), "byte {o}");
        }
        sync_copies(&mut s).unwrap();
        let primers = PRIMERS.iter().filter(|f| f.is_on(&s).unwrap()).count();
        assert_eq!(s.u8(PRIMER_COUNT).unwrap() as usize, primers);
    }
}

#[test]
fn misc_actions_only_touch_their_bytes() {
    let mut s = later();
    let before = s.clone();
    capture_all_monsters(&mut s).unwrap();
    assert!(changed(&before, &s).iter().all(|i| (16972..=17075).contains(i)));
    fix_dark_valefor(&mut s).unwrap();
    assert_eq!(s.get(837, 24).unwrap(), DARK_VALEFOR_FIX);
}

#[test]
fn max_base_stats_only_changes_the_base_stats() {
    for before in [early(), later()] {
        for ch in 0..CHARACTER_COUNT {
            let mut s = before.clone();
            max_base_stats(&mut s, ch).unwrap();
            let mut want = before.clone();
            for stat in edit::BASE_STATS {
                let base = edit::read_stat(&s, stat, ch).unwrap();
                if ch < FIRST_AEON {
                    assert_eq!(base + stat_caps::sphere_bonus(&before, ch, stat), stat.max, "{} of {ch}", stat.label);
                }
                // An aeon's stored total goes along.
                aeon::set_stat(&mut want, &aeon::OwnStats::read(&before), ch, stat, base).unwrap();
            }
            stat_caps::fill(&mut want, ch).unwrap();
            assert!(s.bytes() == want.bytes(), "character {ch}: the grid and the rest stay");
        }
    }
}
