//! What Auto-build gives the party besides sphere levels: gil, everyday items and the number of battles.
//!
//! Each chapter has the amounts its developer save holds at that point, so what was bought by then goes with the
//! gil that was left. The gil is lower after a large purchase: at chapter 89 the developers had just paid Yojimbo.
//! A party that has less is brought up to these amounts, and nothing is ever taken away.
//!
//! The battles count because the aeons grow with them (`aeon::OwnStats`).

use crate::aeon;
use crate::bundles::no_slots;
use crate::edit::{self, CHARACTER_COUNT, FIRST_AEON};
use crate::misc::{BATTLES_FIELD, BATTLES_FOUGHT, GIL, GIL_FIELD};
use crate::save::Save;
use crate::stat_caps;
use crate::strength::join;
use crate::tables;
use crate::translate::tr;

/// Healing, revival and cures. Without Elixir, Megalixir and Turbo Ether, which are too rare to hand out.
pub const ITEMS: [&str; 13] = [
    "Potion", "Hi-Potion", "X-Potion", "Mega-Potion", "Ether", "Phoenix Down", "Mega Phoenix", "Antidote", "Eye Drops", "Echo Screen", "Soft",
    "Holy Water", "Remedy",
];

/// The most of one item the inventory holds.
pub(crate) const MAX_HELD: u32 = edit::MAX_QUANTITY as u32;

/// What a party should have at a point of the story.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Supplies {
    pub gil: u32,
    pub battles: u32,
    /// How many of each of `ITEMS`.
    pub items: [u32; ITEMS.len()],
}

impl Supplies {
    pub fn read(save: &Save) -> Supplies {
        let number = |offset| save.uint(offset, 4).unwrap_or(0);
        Supplies { gil: number(GIL), battles: number(BATTLES_FOUGHT), items: ITEMS.map(|name| held(save, name)) }
    }

    /// Each item with how many to have.
    pub(crate) fn wanted(&self) -> impl Iterator<Item = (&'static str, u32)> {
        ITEMS.into_iter().zip(self.items)
    }

    /// As one part of a line of the chapter table; `parse` reads it back.
    pub(crate) fn line(&self) -> String {
        format!("gil {} battles {} items {}", self.gil, self.battles, join(&self.items))
    }

    pub(crate) fn parse(line: &str) -> Option<Supplies> {
        let (gil, rest) = line.strip_prefix("gil ")?.split_once(" battles ")?;
        let (battles, items) = rest.split_once(" items ")?;
        let items = items.split(' ').map(|n| n.parse().ok()).collect::<Option<Vec<u32>>>()?;
        Some(Supplies { gil: gil.parse().ok()?, battles: battles.parse().ok()?, items: items.try_into().ok()? })
    }
}

/// What a save is short of. Everything here is an amount to add.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shortfall {
    pub gil: u32,
    pub battles: u32,
    /// Name and how many. All of them fit in the inventory.
    pub items: Vec<(&'static str, u32)>,
    /// Items that have no slot.
    pub no_room: Vec<(&'static str, u32)>,
}

impl Shortfall {
    pub fn new(mine: &Save, goal: &Supplies) -> Shortfall {
        let have = Supplies::read(mine);
        let (items, no_room) = fit(mine, goal.wanted());
        Shortfall { gil: goal.gil.saturating_sub(have.gil), battles: goal.battles.saturating_sub(have.battles), items, no_room }
    }

    /// Nothing can be added.
    pub fn is_empty(&self) -> bool {
        self.gil == 0 && self.battles == 0 && self.items.is_empty()
    }

    /// Why the items can't all be added: they don't fit, or none is missing.
    pub fn items_blocked(&self, save: &Save) -> Option<String> {
        if self.items.is_empty() && self.no_room.is_empty() {
            return Some(tr("Nothing is missing.").into());
        }
        let new = self.items.iter().filter(|(name, _)| held(save, name) == 0).count();
        no_slots(save, new + self.no_room.len())
    }

    /// Add it all. With more battles, the aeons who have joined get full HP and MP: the game raises their maximum
    /// when it loads the save, but not these. If something doesn't fit after all, the save is left as it was.
    pub fn give(&self, save: &mut Save) -> Result<(), String> {
        let mut s = save.clone();
        for (field, more) in [(GIL_FIELD, self.gil), (BATTLES_FIELD, self.battles)].into_iter().filter(|(_, more)| *more > 0) {
            let now = field.read(&s)?;
            field.write(&mut s, now.saturating_add(more))?;
        }
        add_items(&mut s, &self.items)?;
        if self.battles > 0 {
            aeon::follow_yuna(save, &mut s)?;
            for ch in FIRST_AEON..CHARACTER_COUNT {
                if edit::activation(&s, ch)? != edit::INACTIVATED {
                    stat_caps::fill(&mut s, ch)?;
                }
            }
        }
        *save = s;
        Ok(())
    }
}

/// Item names with how many of each.
type Amounts = Vec<(&'static str, u32)>;

/// How many of each item to add for the inventory to hold the number given, and those that have no slot to go to.
/// One line of 99 is the most: the game shows a wrong count for a second line of an item, and deletes it when it
/// sorts.
pub(crate) fn fit(save: &Save, wanted: impl IntoIterator<Item = (&'static str, u32)>) -> (Amounts, Amounts) {
    let (mut fits, mut no_room) = (vec![], vec![]);
    let mut free = free_slots(save);
    for (name, n) in wanted {
        let held = held(save, name);
        let add = n.min(MAX_HELD).saturating_sub(held);
        if add == 0 {
            continue;
        }
        if held > 0 {
            fits.push((name, add));
        } else if free > 0 {
            free -= 1;
            fits.push((name, add));
        } else {
            no_room.push((name, add));
        }
    }
    (fits, no_room)
}

/// Put items in the inventory. If one doesn't fit, not even partly, nothing is added.
pub(crate) fn add_items(save: &mut Save, items: &[(&'static str, u32)]) -> Result<(), String> {
    if let Some(&(name, n)) = items.iter().find(|&&(name, n)| held(save, name) + n > MAX_HELD) {
        return Err(tr!("the inventory has no room for {n} {item}", n, item = tr(name)));
    }
    let items: Vec<_> = items.iter().map(|&(name, n)| (name, n as u8)).collect();
    edit::add_items(save, &items)
}

/// How many of an item the inventory holds, over all its lines.
pub fn held(save: &Save, name: &str) -> u32 {
    let lines = tables::find_name(tables::ITEMS, name).and_then(|item| edit::lines_of(save, item).ok()).unwrap_or_default();
    lines.iter().map(|(_, s)| s.quantity as u32).sum()
}

pub(crate) fn free_slots(save: &Save) -> usize {
    edit::inventory(save).unwrap_or_default().iter().filter(|s| s.is_empty()).count()
}

#[cfg(test)]
#[path = "../tests/unit/supplies.rs"]
mod tests;
