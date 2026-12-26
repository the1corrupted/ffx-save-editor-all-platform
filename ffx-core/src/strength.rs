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

use crate::edit::{self, char_offset, TIDUS, WAKKA};
use crate::new_save::{start_levels, start_nodes};
use crate::save::Save;
use crate::sphere::{self, NODE_SLOTS, PARTY};
use crate::supplies::{self, held, Shortfall, Supplies, MAX_HELD};
use crate::translate::msg;

const SPHERE_LEVEL: usize = edit::SPHERE_LEVEL.offset;
const MAX_LEVELS: u32 = edit::SPHERE_LEVEL.max;
const SPENT: usize = edit::SPHERE_LEVELS_USED.offset;
/// The game stops counting spent levels here.
pub const SPENT_CAP: u32 = 101;

/// The spheres that activate nodes, and those that open locks.
const NODE_SPHERES: [&str; 5] = ["Power Sphere", "Mana Sphere", "Speed Sphere", "Ability Sphere", "Fortune Sphere"];
const KEY_SPHERES: [&str; 4] = ["Lv. 1 Key Sphere", "Lv. 2 Key Sphere", "Lv. 3 Key Sphere", "Lv. 4 Key Sphere"];

/// Index into `NODE_SPHERES` of the sphere a node needs, or `None` for empty nodes and locks.
fn sphere_for(node_type: u8) -> Option<usize> {
    match sphere::stat_nodes(node_type).map(|n| n.stat) {
        Some(edit::STRENGTH | edit::DEFENSE | edit::BASE_HP) => Some(0),
        Some(edit::MAGIC | edit::MAGIC_DEFENSE | edit::BASE_MP) => Some(1),
        Some(edit::AGILITY | edit::EVASION | edit::ACCURACY) => Some(2),
        Some(_) => Some(4), // Luck
        None => sphere::is_ability(node_type).then_some(3),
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
        s.unspent = unspent(save, c);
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
        let from_nodes = start_levels(c) + s.nodes().saturating_sub(start_nodes(c));
        s.spent = spent(save, c).max(from_nodes);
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
        s.spent = s.spent.max(start_levels(c) + walked as u32);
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
    /// Gil, items and battles.
    pub supplies: Supplies,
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
            let joined: [bool; PARTY] = std::array::from_fn(|c| levels[c] > start_levels(c) || edit::activation(save, c).is_ok_and(|a| a & 1 == 1));
            // Tidus and Wakka set the pace: their average, or Tidus alone until Wakka joins.
            let pace = if joined[WAKKA] { (levels[TIDUS] + levels[WAKKA]).div_ceil(2) } else { levels[TIDUS] };
            reached = pace.max(reached);
            let nodes: u32 = (0..PARTY).map(|c| p[c].nodes().saturating_sub(start_nodes(c))).sum();
            let spent: u32 = (0..PARTY).map(|c| (levels[c] - p[c].unspent.min(levels[c])).saturating_sub(start_levels(c))).sum();
            out.push(Goal {
                level: reached,
                joined,
                nodes_per_100: (100 * nodes).checked_div(spent).unwrap_or(100).min(100),
                mix,
                keys: KEY_SPHERES.map(|k| held(save, k)),
                supplies: Supplies::read(save),
            });
        }
        out
    }

    /// What to have after this many battles, if everything grows in step with them. Rounded down, with at most 99 of an
    /// item. Who has joined and the kinds of spheres stay.
    pub(crate) fn with_battles(&self, battles: u32) -> Goal {
        let now = &self.supplies;
        let grown = |n: u32| (n as u64 * battles as u64 / now.battles.max(1) as u64) as u32;
        let held = |n: u32| grown(n).min(MAX_HELD);
        let supplies = Supplies { gil: grown(now.gil), battles, items: now.items.map(held) };
        Goal { level: grown(self.level), keys: self.keys.map(held), supplies, ..self.clone() }
    }

    /// The levels each character is short of this goal. Characters who haven't joined by then aren't.
    pub fn gaps(&self, mine: &Save) -> [u32; PARTY] {
        let have = player(mine);
        std::array::from_fn(|c| if self.joined[c] { self.level.saturating_sub(have[c].level()) } else { 0 })
    }

    /// The spheres (see `NODE_SPHERES`) to spend this many levels per character on nodes. The kinds are split like the
    /// developers' nodes. Characters who haven't joined by then get none.
    fn node_spheres(&self, levels: [u32; PARTY]) -> [u32; 5] {
        let mut needed = [0; 5];
        for c in (0..PARTY).filter(|&c| self.joined[c]) {
            let nodes = (levels[c] * self.nodes_per_100).div_ceil(100);
            let all: u32 = self.mix[c].iter().sum();
            for (n, k) in needed.iter_mut().zip(self.mix[c]) {
                *n += (nodes * k).div_ceil(all.max(1));
            }
        }
        needed
    }

    /// The healing items and Key Spheres `mine` lacks, and the spheres for the levels it has left to spend. No gil,
    /// battles or levels. Fortune Spheres are left out: rounding up would ask for some long before the first Luck node.
    pub(crate) fn missing_items(&self, mine: &Save) -> Shortfall {
        let nodes = NODE_SPHERES.into_iter().zip(self.node_spheres(std::array::from_fn(|c| unspent(mine, c))));
        let wanted = self.supplies.wanted().chain(nodes.filter(|n| n.0 != "Fortune Sphere")).chain(KEY_SPHERES.into_iter().zip(self.keys));
        let (items, no_room) = supplies::fit(mine, wanted);
        Shortfall { items, no_room, ..Shortfall::default() }
    }

    /// The goal as one line of the chapter table; `parse` reads it back. The mix is the same for
    /// every chapter and has its own line.
    pub fn line(&self) -> String {
        let joined: String = self.joined.map(|j| if j { '1' } else { '0' }).iter().collect();
        format!("level {} nodes {} joined {joined} keys {} {}", self.level, self.nodes_per_100, join(&self.keys), self.supplies.line())
    }

    pub fn mix_line(&self) -> String {
        join(self.mix.as_flattened())
    }

    pub fn parse(line: &str, mix: &str) -> Option<Goal> {
        let numbers = |s: &str| s.split_whitespace().map(|n| n.parse().ok()).collect::<Option<Vec<u32>>>();
        let (level, rest) = line.strip_prefix("level ")?.split_once(" nodes ")?;
        let (nodes, rest) = rest.split_once(" joined ")?;
        let (joined, rest) = rest.split_once(" keys ")?;
        let (keys, supplies) = rest.split_at(rest.find(" gil ")?);
        let joined: Vec<bool> = joined.chars().map(|c| c == '1').collect();
        let mix = numbers(mix)?;
        let mix: Vec<[u32; 5]> = mix.chunks(5).map(|c| c.try_into().ok()).collect::<Option<_>>()?;
        Some(Goal {
            level: level.parse().ok()?,
            joined: joined.try_into().ok()?,
            nodes_per_100: nodes.parse().ok()?,
            mix: mix.try_into().ok()?,
            keys: numbers(keys)?.try_into().ok()?,
            supplies: Supplies::parse(supplies.trim_start())?,
        })
    }
}

/// "1 2 3"
pub(crate) fn join(n: &[u32]) -> String {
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
pub const LIMIT_WARNING: &str = msg!("Maximum number of a single item in the game is 99. Please consider modifying the sphere grid for the party before skipping to this chapter");

impl CatchUp {
    pub fn is_empty(&self) -> bool {
        self.levels.iter().all(|&l| l == 0)
    }

    /// What `mine` lacks to reach `goal`. Only what is missing is counted, and nothing at all if
    /// no one is behind. Characters who haven't joined by then are left as the game has them.
    pub fn new(mine: &Save, goal: &Goal) -> CatchUp {
        let (have, gaps) = (player(mine), goal.gaps(mine));
        let mut out = CatchUp::default();
        for c in (0..PARTY).filter(|&c| goal.joined[c]) {
            out.levels[c] = gaps[c].min(MAX_LEVELS.saturating_sub(have[c].unspent));
        }
        if out.is_empty() {
            return out;
        }
        // Spheres for every level still to spend.
        let needed = goal.node_spheres(have.map(|h| goal.level.saturating_sub(h.spent)));
        let keys = KEY_SPHERES.into_iter().zip(goal.keys);
        let wanted: Vec<_> = NODE_SPHERES.into_iter().zip(needed).chain(keys).collect();
        out.over_limit = wanted.iter().any(|&(name, n)| n > held(mine, name).max(MAX_HELD));
        (out.spheres, out.no_room) = supplies::fit(mine, wanted);
        out
    }

    /// Add the levels and spheres. If the spheres don't fit after all, the save is left as it was.
    pub fn give(&self, save: &mut Save) -> Result<(), String> {
        let mut s = save.clone();
        for (c, &l) in self.levels.iter().enumerate() {
            change_levels(&mut s, c, 0, l as i32);
        }
        supplies::add_items(&mut s, &self.spheres)?;
        *save = s;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/strength.rs"]
mod tests;
