//! How strong the party is at a chapter, and the resources to catch up.
//!
//! The game shows no character level, but it counts one: the sphere levels a character has spent
//! (a byte per character) plus those still unspent. The spent count doesn't start at 0 for everyone.
//! Auron starts at 12 and Rikku at 25, because their starting stats are already that far along, so
//! the count compares characters fairly where activated nodes don't. In the developer saves it is
//! nearly the same for the whole party at every point, while their node counts differ widely.
//!
//! So each chapter has one level for the whole party, set by Tidus and Wakka, and catching up means
//! bringing everyone who has joined to it.

use crate::edit::{self, char_offset};
use crate::save::Save;
use crate::sphere::{self, NODE_SLOTS, PARTY};
use crate::tables;

const SPHERE_LEVEL: usize = 22087;
const MAX_LEVELS: u32 = 99;
const SPENT: usize = 22088;
/// The game stops counting spent levels here.
const SPENT_CAP: u32 = 101;
/// Spent levels and activated nodes at the start of the game, per party member. The same in the
/// developer saves (Expert grid) and the fixtures (Standard grid).
const START_SPENT: [u32; PARTY] = [0, 2, 12, 6, 2, 2, 25];
const START_NODES: [u32; PARTY] = [0, 2, 1, 1, 1, 4, 2];
const TIDUS: usize = 0;
const WAKKA: usize = 4;

/// The spheres that activate nodes, and those that open locks.
const NODE_SPHERES: [&str; 5] = ["Power Sphere", "Mana Sphere", "Speed Sphere", "Ability Sphere", "Fortune Sphere"];
const KEY_SPHERES: [&str; 4] = ["Lv. 1 Key Sphere", "Lv. 2 Key Sphere", "Lv. 3 Key Sphere", "Lv. 4 Key Sphere"];

/// Index into `NODE_SPHERES` of the sphere a node needs, or `None` for empty nodes and locks.
fn sphere_for(node_type: u8) -> Option<usize> {
    match node_type {
        2..=9 | 34 | 35 => Some(0),    // Strength, Defense, HP
        10..=17 | 36..=38 => Some(1),  // Magic, Magic Defense, MP
        18..=21 | 26..=33 => Some(2),  // Agility, Evasion, Accuracy
        22..=25 => Some(4),            // Luck
        t if sphere::is_ability(t) => Some(3),
        _ => None,
    }
}

/// One character's progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strength {
    /// Activated nodes, by the sphere they take (see `NODE_SPHERES`).
    by_sphere: [u32; 5],
    /// Sphere levels spent, counting the head start.
    pub spent: u32,
    /// Sphere levels not spent yet.
    pub unspent: u32,
}

impl Strength {
    pub fn nodes(&self) -> u32 {
        self.by_sphere.iter().sum()
    }

    pub fn level(&self) -> u32 {
        self.spent + self.unspent
    }
}

/// The seven party members' progress.
pub fn party(save: &Save) -> [Strength; PARTY] {
    let mut out = [Strength::default(); PARTY];
    for (c, s) in out.iter_mut().enumerate() {
        s.unspent = save.buf[char_offset(SPHERE_LEVEL, c)] as u32;
    }
    for n in 0..NODE_SLOTS {
        let o = sphere::node_offset(n);
        if let Some(k) = sphere_for(save.buf[o]) {
            for (c, s) in out.iter_mut().enumerate() {
                s.by_sphere[k] += (save.buf[o + 1] >> c & 1) as u32;
            }
        }
    }
    for (c, s) in out.iter_mut().enumerate() {
        // Nodes activated in an editor don't raise the game's count, so count at least those.
        let from_nodes = START_SPENT[c] + s.nodes().saturating_sub(START_NODES[c]);
        s.spent = (save.buf[char_offset(SPENT, c)] as u32).max(from_nodes);
    }
    out
}

/// The game's own count of levels a character has spent.
pub fn spent(save: &Save, ch: usize) -> u32 {
    save.buf[char_offset(SPENT, ch)] as u32
}

pub fn unspent(save: &Save, ch: usize) -> u32 {
    save.buf[char_offset(SPHERE_LEVEL, ch)] as u32
}

/// Count more levels as spent, and add or take unspent ones, within what the game holds.
pub fn change_levels(save: &mut Save, ch: usize, spent_more: u32, unspent_more: i32) {
    let (now, left) = (spent(save, ch), unspent(save, ch));
    save.buf[char_offset(SPENT, ch)] = (now + spent_more).min(SPENT_CAP.max(now)) as u8;
    save.buf[char_offset(SPHERE_LEVEL, ch)] = left.saturating_add_signed(unspent_more).min(MAX_LEVELS.max(left)) as u8;
}

/// `party` for the player's save. Past the cap the game's count says nothing more, so the links they have
/// walked along count instead: each cost a level.
pub fn player(save: &Save) -> [Strength; PARTY] {
    let mut out = party(save);
    for (c, s) in out.iter_mut().enumerate().filter(|(_, s)| s.spent >= SPENT_CAP) {
        let walked = save.buf[sphere::LINKS..][..sphere::LINK_COUNT].iter().filter(|&&b| b >> c & 1 == 1).count();
        s.spent = s.spent.max(START_SPENT[c] + walked as u32);
    }
    out
}

/// What a party should have at a point of the story.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Goal {
    /// The level for everyone who has joined.
    pub level: u32,
    /// Who has joined by then, even if they are away at the moment.
    pub joined: [bool; PARTY],
    /// Activated nodes for every 100 levels spent. Doubling back on the grid costs levels too.
    nodes_per_100: u32,
    /// Which spheres each character's nodes take.
    mix: [[u32; 5]; PARTY],
    /// Key spheres in the inventory, by level.
    pub(crate) keys: [u32; 4],
}

impl Goal {
    /// The goals along one playthrough, from its saves in order.
    pub fn along(saves: &[&Save]) -> Vec<Goal> {
        let parties: Vec<[Strength; PARTY]> = saves.iter().map(|s| party(s)).collect();
        let Some(last) = parties.last() else { return vec![] };
        // The last save shows best where on the grid each character is headed.
        let mix = last.map(|s| s.by_sphere);
        let mut levels = parties.first().map(|p| p.map(|s| s.level())).unwrap_or_default();
        let mut reached = 0;
        let mut out = Vec::with_capacity(saves.len());
        for (i, (p, save)) in parties.iter().zip(saves).enumerate() {
            for c in 0..PARTY {
                // Past the cap, go by the nodes added since the save before.
                let since = if i == 0 { 0 } else { p[c].nodes().saturating_sub(parties[i - 1][c].nodes()) };
                levels[c] = if p[c].spent < SPENT_CAP { p[c].level() } else { p[c].level().max(levels[c] + since) };
            }
            let joined: [bool; PARTY] = std::array::from_fn(|c| levels[c] > START_SPENT[c] || edit::activation(save, c).is_ok_and(|a| a & 1 == 1));
            // Tidus and Wakka set the pace: their average, or Tidus alone until Wakka joins.
            let pace = if joined[WAKKA] { (levels[TIDUS] + levels[WAKKA]).div_ceil(2) } else { levels[TIDUS] };
            reached = pace.max(reached);
            let nodes: u32 = (0..PARTY).map(|c| p[c].nodes().saturating_sub(START_NODES[c])).sum();
            let spent: u32 = (0..PARTY).map(|c| (levels[c] - p[c].unspent.min(levels[c])).saturating_sub(START_SPENT[c])).sum();
            out.push(Goal {
                level: reached,
                joined,
                nodes_per_100: (100 * nodes).checked_div(spent).unwrap_or(100).min(100),
                mix,
                keys: KEY_SPHERES.map(|k| held(save, k)),
            });
        }
        out
    }
}

impl Goal {
    /// The levels each character is short of this goal. Characters who haven't joined by then aren't.
    pub fn gaps(&self, mine: &Save) -> [u32; PARTY] {
        let have = player(mine);
        std::array::from_fn(|c| if self.joined[c] { self.level.saturating_sub(have[c].level()) } else { 0 })
    }

    /// The goal as one line of the chapter table; `parse` reads it back. The mix is the same for
    /// every chapter and has its own line.
    pub fn line(&self) -> String {
        let joined: String = self.joined.map(|j| if j { '1' } else { '0' }).iter().collect();
        format!("level {} nodes {} joined {joined} keys {}", self.level, self.nodes_per_100, join(&self.keys))
    }

    pub fn mix_line(&self) -> String {
        join(self.mix.as_flattened())
    }

    pub fn parse(line: &str, mix: &str) -> Option<Goal> {
        let numbers = |s: &str| s.split_whitespace().map(|n| n.parse().ok()).collect::<Option<Vec<u32>>>();
        let (level, rest) = line.strip_prefix("level ")?.split_once(" nodes ")?;
        let (nodes, rest) = rest.split_once(" joined ")?;
        let (joined, keys) = rest.split_once(" keys ")?;
        let joined: Vec<bool> = joined.chars().map(|c| c == '1').collect();
        let mix = numbers(mix)?;
        let mix: Vec<[u32; 5]> = mix.chunks(5).map(|c| c.try_into().ok()).collect::<Option<_>>()?;
        Some(Goal {
            level: level.parse().ok()?,
            joined: joined.try_into().ok()?,
            nodes_per_100: nodes.parse().ok()?,
            mix: mix.try_into().ok()?,
            keys: numbers(keys)?.try_into().ok()?,
        })
    }
}

fn join(n: &[u32]) -> String {
    n.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ")
}

/// What it takes to bring a party up to a goal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatchUp {
    /// Sphere levels to add, per party member.
    pub levels: [u32; PARTY],
    /// Spheres to add: name, how many. All of them fit in the inventory.
    pub spheres: Vec<(&'static str, u32)>,
    /// Spheres that would help but have no slot.
    pub no_room: Vec<(&'static str, u32)>,
    /// The gap calls for more than 99 of some sphere, which the game can't hold.
    pub over_limit: bool,
}

/// Shown when `over_limit` is set.
pub const LIMIT_WARNING: &str = "Maximum number of a single item in the game is 99. Please consider modifying the sphere grid for the party before skipping to this chapter";

impl CatchUp {
    pub fn is_empty(&self) -> bool {
        self.levels.iter().all(|&l| l == 0)
    }

    /// What `mine` lacks to reach `goal`. Only what is missing is counted, and nothing at all if
    /// no one is behind. Characters who haven't joined by then are left as the game has them.
    pub fn new(mine: &Save, goal: &Goal) -> CatchUp {
        let (have, gaps) = (player(mine), goal.gaps(mine));
        let mut out = CatchUp::default();
        let mut needed = [0u32; 5];
        for c in (0..PARTY).filter(|&c| goal.joined[c]) {
            let h = have[c];
            out.levels[c] = gaps[c].min(MAX_LEVELS.saturating_sub(h.unspent));
            // Spheres for every level still to spend. The kinds are split like the developers' nodes.
            let nodes = (goal.level.saturating_sub(h.spent) * goal.nodes_per_100).div_ceil(100);
            let all: u32 = goal.mix[c].iter().sum();
            for (n, k) in needed.iter_mut().zip(goal.mix[c]) {
                *n += (nodes * k).div_ceil(all.max(1));
            }
        }
        if out.is_empty() {
            return out;
        }
        let keys = KEY_SPHERES.into_iter().zip(goal.keys);
        let mut free = free_slots(mine);
        for (name, n) in NODE_SPHERES.into_iter().zip(needed).chain(keys) {
            let held = held(mine, name);
            // One line of 99 is the most: the game shows a wrong count for a second line of an item, and
            // deletes it when it sorts.
            let add = n.min(MAX_HELD).saturating_sub(held);
            if add > 0 {
                if held > 0 {
                    out.spheres.push((name, add));
                } else if free > 0 {
                    free -= 1;
                    out.spheres.push((name, add));
                } else {
                    out.no_room.push((name, add));
                }
            }
            out.over_limit |= n > held.max(MAX_HELD);
        }
        out
    }

    /// Add the levels and spheres. If the spheres don't fit after all, the save is left as it was.
    pub fn give(&self, save: &mut Save) -> Result<(), String> {
        let mut s = save.clone();
        for (c, &l) in self.levels.iter().enumerate() {
            change_levels(&mut s, c, 0, l as i32);
        }
        for &(name, add) in &self.spheres {
            let item = tables::ITEMS.iter().find(|e| e.name == name).ok_or_else(|| format!("unknown item {name}"))?;
            if held(&s, name) + add > MAX_HELD {
                return Err(format!("the inventory has no room for {add} {name}"));
            }
            edit::add_item(&mut s, item, add as u8)?;
        }
        *save = s;
        Ok(())
    }
}

/// The most of one item the inventory holds.
const MAX_HELD: u32 = edit::MAX_QUANTITY as u32;

/// How many of an item the inventory holds, over all its lines.
fn held(save: &Save, name: &str) -> u32 {
    let slots = edit::inventory(save).unwrap_or_default();
    slots.iter().filter(|s| s.entry().is_some_and(|e| e.name == name)).map(|s| s.quantity as u32).sum()
}

fn free_slots(save: &Save) -> usize {
    edit::inventory(save).unwrap_or_default().iter().filter(|s| s.is_empty()).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{early, later};

    fn goal(s: &Save) -> Goal {
        Goal::along(&[s]).remove(0)
    }

    #[test]
    fn every_sphere_exists_and_every_stat_node_takes_one() {
        for n in NODE_SPHERES.iter().chain(&KEY_SPHERES) {
            assert!(tables::ITEMS.iter().any(|e| e.name == *n), "{n}");
        }
        for t in 0..=255u8 {
            assert_eq!(sphere_for(t).is_some(), sphere::is_stat(t) || sphere::is_ability(t), "{t}");
        }
    }

    #[test]
    fn reads_real_saves() {
        // At the start everyone is at their head start, plus what was earned since.
        assert_eq!(party(&early()).map(|s| s.nodes()), [0, 2, 1, 1, 1, 4, 2]);
        assert_eq!(party(&early()).map(|s| (s.spent, s.unspent)), [(0, 5), (2, 3), (12, 0), (6, 1), (2, 3), (2, 3), (25, 0)]);
        assert_eq!(party(&later()).map(|s| s.level()), [35, 31, 12, 25, 25, 31, 25]);
        // Nodes switched on in an editor count, although the game's own count stays.
        let mut s = early();
        for n in 0..10 {
            s.buf[sphere::node_offset(n)] = 2;
            s.buf[sphere::node_offset(n) + 1] |= 1;
        }
        assert_eq!(party(&s)[0].spent, 10);
    }

    #[test]
    fn everyone_catches_up_to_the_same_level() {
        let (mut s, goal) = (early(), goal(&later()));
        assert_eq!(goal.level, 30, "between Tidus at 35 and Wakka at 25");
        assert_eq!(goal.joined, [true, true, false, true, true, true, false]);
        let c = CatchUp::new(&s, &goal);
        assert_eq!(c.levels, [25, 25, 0, 23, 25, 25, 0], "Auron and Rikku haven't joined yet");
        c.give(&mut s).unwrap();
        assert_eq!(party(&s).map(|s| s.level()), [30, 30, 12, 30, 30, 30, 25]);
        assert!(CatchUp::new(&s, &goal).is_empty());
        // Once Auron and Rikku have joined, their head starts count.
        let later_goal = Goal { joined: [true; PARTY], ..goal.clone() };
        assert_eq!(CatchUp::new(&s, &later_goal).levels, [0, 0, 18, 0, 0, 0, 5]);
        // A stronger party gets nothing.
        let weak = Goal { level: 5, ..goal };
        assert_eq!(CatchUp::new(&s, &weak), CatchUp::default());
    }

    #[test]
    fn tidus_alone_sets_the_pace_before_wakka_joins() {
        let mut s = early();
        s.buf[SPENT] = 9;
        s.buf[char_offset(SPENT, WAKKA)] = START_SPENT[WAKKA] as u8;
        s.buf[char_offset(SPHERE_LEVEL, WAKKA)] = 0;
        edit::set_activation(&mut s, WAKKA, 0).unwrap();
        let g = goal(&s);
        assert!(!g.joined[WAKKA]);
        assert_eq!(g.level, 14);
    }

    #[test]
    fn goals_rise_past_the_cap_and_never_fall() {
        let mut capped = later();
        for c in 0..PARTY {
            capped.buf[char_offset(SPENT, c)] = SPENT_CAP as u8;
            capped.buf[char_offset(SPHERE_LEVEL, c)] = 0;
        }
        let mut more = capped.clone();
        let fresh = (0..NODE_SLOTS).filter(|&n| sphere_for(more.buf[sphere::node_offset(n)]).is_some() && more.buf[sphere::node_offset(n) + 1] == 0).take(10);
        for n in fresh.collect::<Vec<_>>() {
            more.buf[sphere::node_offset(n) + 1] = 127;
        }
        let goals = Goal::along(&[&later(), &capped, &more, &early()]);
        assert_eq!(goals.iter().map(|g| g.level).collect::<Vec<_>>(), [30, 101, 111, 111]);
    }

    #[test]
    fn only_spheres_with_room_are_offered() {
        let item = |n: &str| tables::ITEMS.iter().find(|e| e.name == n).unwrap();
        let all = CatchUp::new(&early(), &goal(&later()));
        assert!(all.no_room.is_empty());
        // Every slot holds something else, except a stack of Mana Spheres.
        let mut s = early();
        let empty = tables::find_memory(tables::ITEMS, &edit::EMPTY_SLOT).unwrap();
        for i in 0..edit::INVENTORY_SLOTS {
            edit::set_slot_item(&mut s, i, empty).unwrap();
        }
        let wanted = |e: &tables::Entry| NODE_SPHERES.contains(&e.name) || KEY_SPHERES.contains(&e.name);
        let others = tables::ITEMS.iter().filter(|e| e.code.len() == 2 && e.memory_bytes()[..] != edit::EMPTY_SLOT && !wanted(e));
        for (i, e) in others.take(edit::INVENTORY_SLOTS).enumerate() {
            edit::set_slot_item(&mut s, i, e).unwrap();
            edit::set_slot_quantity(&mut s, i, 1).unwrap();
        }
        assert_eq!(free_slots(&s), 0);
        edit::set_slot_item(&mut s, 50, item("Mana Sphere")).unwrap();
        let c = CatchUp::new(&s, &goal(&later()));
        assert_eq!(c.levels, all.levels, "levels don't take inventory room");
        assert_eq!(c.spheres.iter().map(|x| x.0).collect::<Vec<_>>(), ["Mana Sphere"]);
        assert!(c.no_room.iter().any(|x| x.0 == "Power Sphere"));
        let codes = |s: &Save| s.buf[edit::ITEM_CODES_OFFSET..][..2 * edit::INVENTORY_SLOTS].to_vec();
        let before = codes(&s);
        c.give(&mut s).unwrap();
        assert!(codes(&s) == before, "no item is replaced");
        // One free slot takes one more kind.
        edit::set_slot_item(&mut s, 7, empty).unwrap();
        s.buf[SPHERE_LEVEL] = 0;
        let c = CatchUp::new(&s, &goal(&later()));
        assert!(c.spheres.iter().any(|x| x.0 == "Power Sphere"));
        assert!(c.no_room.iter().all(|x| x.0 != "Power Sphere"));
        c.give(&mut s).unwrap();
        assert_eq!(edit::inventory_slot(&s, 7).unwrap().name(), "Power Sphere");
    }

    /// `later` with every node lit for everyone, so that more than 99 of a kind are needed.
    fn finished() -> Save {
        let mut s = later();
        for n in 0..300 {
            s.buf[sphere::node_offset(n) + 1] = 127;
        }
        s
    }

    #[test]
    fn never_more_than_99_of_a_kind() {
        let mut s = early();
        let c = CatchUp::new(&s, &goal(&finished()));
        let find = |l: &[(&'static str, u32)]| l.iter().find(|x| x.0 == "Power Sphere").map(|x| x.1);
        let before = held(&s, "Power Sphere");
        assert_eq!(find(&c.spheres), Some(99 - before));
        assert!(c.over_limit && c.no_room.is_empty());
        assert!(!CatchUp::new(&s, &goal(&later())).over_limit);
        c.give(&mut s).unwrap();
        let slots = edit::inventory(&s).unwrap();
        for name in NODE_SPHERES.iter().chain(&KEY_SPHERES) {
            let lines: Vec<u8> = slots.iter().filter(|x| x.name() == *name).map(|x| x.quantity).collect();
            assert!(lines.len() <= 1 && lines.iter().all(|&q| q <= 99), "{name}: {lines:?}");
        }
        // Asking again adds no more.
        s.buf[SPHERE_LEVEL] = 0;
        let again = CatchUp::new(&s, &goal(&finished()));
        assert_eq!((find(&again.spheres), again.over_limit), (None, true));
    }

    /// Past the cap, the links walked along show what was spent, so a second skip doesn't give it again.
    #[test]
    fn levels_spent_past_the_cap_still_count() {
        let mut s = later();
        s.buf[SPENT] = SPENT_CAP as u8;
        for l in 0..110 {
            sphere::set_travelled(&mut s, l, 0).unwrap();
        }
        let links = (0..sphere::LINK_COUNT).filter(|&l| sphere::travelled(&s, l, 0).unwrap()).count() as u32;
        assert_eq!((party(&s)[0].spent, player(&s)[0].spent), (SPENT_CAP, links));
        s.buf[SPENT] = 50;
        assert_eq!(party(&s), player(&s), "only past the cap");
    }

    #[test]
    fn level_counts_stop_where_the_game_does() {
        let mut s = early();
        change_levels(&mut s, 0, 90, -100);
        assert_eq!((spent(&s, 0), unspent(&s, 0)), (90, 0));
        change_levels(&mut s, 0, 90, 200);
        assert_eq!((spent(&s, 0), unspent(&s, 0)), (SPENT_CAP, MAX_LEVELS));
        s.buf[SPENT] = 200;
        change_levels(&mut s, 0, 1, -9);
        assert_eq!((spent(&s, 0), unspent(&s, 0)), (200, 90));
    }

    #[test]
    fn having_more_than_needed_of_one_kind_is_fine() {
        let (mut s, item) = (early(), |n: &str| tables::ITEMS.iter().find(|e| e.name == n).unwrap());
        edit::add_item(&mut s, item("Power Sphere"), 99).unwrap();
        let mut target = later();
        target.buf[SPHERE_LEVEL] = 0;
        let c = CatchUp::new(&s, &goal(&target));
        assert!(!c.is_empty() && c.spheres.iter().all(|x| x.0 != "Power Sphere"));
    }
}
