//! Tests of `ffx-core/src/auto_build.rs`.

use super::*;
use crate::abilities;
use crate::tests::fixtures::{early, later};
use crate::sphere::{node_type, set_node_type, GRID_FLAGS, NODE_SLOTS};

const LEVELS: [u32; PARTY] = [40, 38, 30, 34, 38, 38, 20];

/// The start of the game on each grid. The grids' own contents aren't in the save, so Original and
/// Expert get a mix of nodes and locks, and starting points anywhere.
fn saves() -> Vec<Save> {
    let mut out = vec![early(), later()];
    for bit in [None, Some(7)] {
        let mut s = early();
        s.set_bit(GRID_FLAGS, 6, false).unwrap();
        if let Some(b) = bit {
            s.set_bit(GRID_FLAGS, b, true).unwrap();
        }
        for n in 0..NODE_SLOTS {
            let t = if n % 17 == 5 { 39 + (n % 3) as u8 } else if n % 6 == 0 { 42 + (n / 6 % 85) as u8 } else if n % 4 == 0 { 1 } else { 2 + (n % 37) as u8 };
            s.set(sphere::node_offset(n), &[t, 0]).unwrap();
        }
        s.set(sphere::LINKS, &[0; sphere::LINK_COUNT]).unwrap();
        for c in 0..PARTY {
            sphere::set_position(&mut s, c, 100 * c as u32 + 8).unwrap();
            abilities::all().iter().for_each(|a| abilities::set(&mut s, c, a, false).unwrap());
        }
        out.push(s);
    }
    out
}

/// The nodes a character's travelled links lead to from where they stand.
fn reached(s: &Save, ch: usize) -> BTreeSet<usize> {
    let links = sphere::links(Grid::read(s).unwrap());
    let mut seen = BTreeSet::from([sphere::position(s, ch).unwrap() as usize]);
    loop {
        let before = seen.len();
        for (i, &(a, b)) in links.iter().enumerate().filter(|(i, _)| sphere::travelled(s, *i, ch).unwrap()) {
            if seen.contains(&a) || seen.contains(&b) {
                assert!(i < sphere::LINK_COUNT);
                seen.extend([a, b]);
            }
        }
        if seen.len() == before {
            return seen;
        }
    }
}

#[test]
fn link_numbers_match_the_save() {
    // In a real save, the links a character has travelled lead to where they stand.
    let s = later();
    let links = sphere::links(Grid::Standard);
    assert_eq!(links.len(), sphere::LINK_COUNT);
    for ch in 0..PARTY {
        let reached = reached(&s, ch);
        let mine: Vec<_> = (0..links.len()).filter(|&i| sphere::travelled(&s, i, ch).unwrap()).collect();
        assert!(mine.iter().all(|&i| reached.contains(&links[i].0)), "{ch}");
    }
    assert!((0..links.len()).any(|i| sphere::travelled(&s, i, 0).unwrap()));
}

#[test]
fn own_abilities_are_those_of_the_standard_sections() {
    let s = early();
    let links = sphere::links(Grid::Standard);
    for (ch, own) in OWN.iter().enumerate() {
        let mut seen = BTreeSet::from([sphere::position(&s, ch).unwrap() as usize]);
        loop {
            let more: Vec<usize> = links
                .iter()
                .flat_map(|&(a, b)| [(a, b), (b, a)])
                .filter(|(a, b)| seen.contains(a) && !seen.contains(b) && !sphere::is_lock(node_type(&s, *b).unwrap()))
                .map(|(_, b)| b)
                .collect();
            if more.is_empty() {
                break;
            }
            seen.extend(more);
        }
        let there: BTreeSet<u8> = seen.iter().map(|&n| node_type(&s, n).unwrap()).filter(|&t| sphere::is_ability(t)).collect();
        assert_eq!(goals(ch)[0].iter().copied().collect::<BTreeSet<_>>(), there, "{ch}");
        assert_eq!(goals(ch)[0].len(), own.len());
    }
}

#[test]
fn only_takes_paths_a_player_could() {
    for (i, s) in saves().iter().enumerate() {
        for keys in [[0; 4], [9; 4]] {
            let b = Build::with(s, LEVELS, keys).unwrap();
            let mut new = s.clone();
            b.apply(&mut new).unwrap();
            let links = sphere::links(Grid::read(s).unwrap());
            for (ch, r) in b.routes.iter().enumerate() {
                assert_eq!(r.used + r.left, LEVELS[ch]);
                assert!(r.links.len() as u32 <= r.used, "each new link costs a level");
                assert_eq!(strength::spent(&new, ch), strength::spent(s, ch) + r.used);
                assert_eq!(strength::unspent(&new, ch), r.left);
                let reached = reached(&new, ch);
                assert!(r.links.iter().all(|&l| reached.contains(&links[l].0) && reached.contains(&links[l].1)), "save {i} character {ch}");
                for &n in &r.nodes {
                    assert!(wanted(node_type(s, n).unwrap()) && !sphere::activated(s, n, ch).unwrap());
                    assert!(sphere::activated(&new, n, ch).unwrap());
                    let beside = links.iter().any(|&(a, b)| a == n && reached.contains(&b) || b == n && reached.contains(&a));
                    assert!(beside || reached.contains(&n), "save {i} character {ch}: node {n} is off the path");
                }
                assert!(reached.iter().all(|&n| !sphere::is_lock(node_type(&new, n).unwrap())), "never through a closed lock");
            }
            assert!(!b.is_empty());
            assert!(keys != [0; 4] || b.locks.is_empty(), "no keys, no locks opened");
            assert_eq!(abilities::sync(&mut new.clone()).unwrap(), [], "abilities follow the nodes");
            for ch in b.built() {
                let hp_mp = |i| new.uint(148 * ch + i, 4).unwrap();
                assert_eq!((hp_mp(22056), hp_mp(22060)), stat_caps::maximum(&new, ch).unwrap(), "full HP and MP");
            }
            // Nothing already active is switched off, and only grid, levels, abilities, Lulu's Furies, HP and MP change.
            for n in 0..NODE_SLOTS {
                let o = sphere::node_offset(n) + 1;
                assert_eq!(new.buf[o] & s.buf[o], s.buf[o]);
            }
            let per_char = |i: usize| i >= 22032 && matches!(22032 + (i - 22032) % 148, 22056..=22071 | 22087 | 22088 | 22090..=22101);
            for i in (0..s.buf.len()).filter(|&i| s.buf[i] != new.buf[i]) {
                let grid = (sphere::NODES..sphere::NODES + 2 * NODE_SLOTS).contains(&i)
                    || (sphere::LINKS..sphere::LINKS + sphere::LINK_COUNT).contains(&i)
                    || (sphere::POSITIONS..sphere::POSITIONS + 2 * PARTY).contains(&i);
                assert!(grid || per_char(i) || (15791..=15793).contains(&i), "{i}");
            }
        }
    }
}

fn learned(before: &Save, r: &Route) -> BTreeSet<&'static str> {
    let name = |n: &usize| SPHERE_GRID_NODES.iter().find(|e| e.id() == node_type(before, *n).unwrap()).unwrap().name;
    r.nodes.iter().map(name).collect()
}

#[test]
fn follows_the_own_section_before_the_next() {
    let s = early();
    let b = Build::with(&s, [102, 0, 0, 0, 0, 0, 0], [9; 4]).unwrap();
    assert!(["Haste", "Hastega", "Slowga", "Delay Buster"].iter().all(|a| learned(&s, &b.routes[0]).contains(a)));
    assert!(b.locks.is_empty(), "there was more to do in his own section");
    assert_eq!(b.routes[1], Route { end: sphere::position(&s, 1).unwrap() as usize, ..Route::default() });
    // After that, Tidus moves on to Auron's.
    let b = Build::with(&s, [220, 0, 0, 0, 0, 0, 0], [9; 4]).unwrap();
    assert!(["Quick Hit", "Armor Break"].iter().all(|a| learned(&s, &b.routes[0]).contains(a)));
}

#[test]
fn kimahri_takes_steal_and_use_and_then_the_path_of_tidus() {
    let s = early();
    let b = Build::with(&s, [0, 0, 0, 60, 0, 0, 0], [9; 4]).unwrap();
    let got = learned(&s, &b.routes[3]);
    assert!(["Jinx", "Steal", "Use", "Haste"].iter().all(|a| got.contains(a)), "{got:?}");
    assert!(!b.locks.is_empty());
    // Without a key he stays in his own small section, and the rest of the levels is left.
    let shut = Build::with(&s, [0, 0, 0, 100, 0, 0, 0], [0; 4]).unwrap();
    assert!(shut.locks.is_empty() && shut.routes[3].left > 0);
}

#[test]
fn spends_levels_saved_up_too() {
    let mut s = early();
    strength::change_levels(&mut s, 0, 0, 30);
    let goal = crate::chapter::all()[31].goal.clone();
    let b = Build::new(&s, &goal).unwrap();
    assert_eq!((b.routes[0].used, b.routes[0].left), (35, 0), "5 in the save, 30 more, and he needs none from the chapter");
    let b = Build::new(&early(), &goal).unwrap();
    assert_eq!(b.routes[0].used, goal.level);
    assert_eq!(b.routes[6].used, 0, "Rikku hasn't joined");
}

#[test]
fn walking_back_costs_a_level_per_four_links() {
    // A line of travelled links with one missing node past its end.
    let links: Vec<Vec<(usize, usize)>> = (0..11).map(|n: usize| [n.checked_sub(1).map(|p| (p, p)), (n < 10).then_some((n + 1, n))].into_iter().flatten().collect()).collect();
    let mut types = vec![EMPTY_NODE; 11];
    types[10] = 2;
    let mut w = Walker {
        links: &links,
        types: &mut types,
        keys: &mut [0; 4],
        locks: &mut BTreeSet::new(),
        goals: vec![vec![]],
        home: vec![true; 11],
        active: vec![false; 11],
        travelled: (0..10).map(|l| l < 8).collect(),
        at: 0,
        levels: 5,
        route: Route::default(),
    };
    w.run();
    // Eight links back for two levels, then one new link; the node is active from the one before it.
    assert_eq!((w.at, w.levels, w.route.nodes.len(), w.route.links.len()), (9, 2, 1, 1));
}

#[test]
fn odd_saves_are_left_alone() {
    let mut s = early();
    sphere::set_position(&mut s, 0, 60000).unwrap();
    let b = Build::with(&s, [10, 0, 0, 0, 0, 0, 0], [0; 4]).unwrap();
    assert!(b.is_empty() && b.routes[0].left == 10);
    // A grid emptied in the editor has nothing to spend levels on.
    let mut s = early();
    for n in 0..NODE_SLOTS {
        set_node_type(&mut s, n, EMPTY_NODE).unwrap();
    }
    let b = Build::with(&s, LEVELS, [9; 4]).unwrap();
    assert!(b.is_empty() && std::array::from_fn(|c| b.routes[c].left) == LEVELS);
    // Nothing to spend them on, so they are there for the player.
    let mut new = s.clone();
    b.apply(&mut new).unwrap();
    assert!((0..PARTY).all(|c| strength::unspent(&new, c) == LEVELS[c] && strength::spent(&new, c) == strength::spent(&s, c)));
}
