//! What Auto-build gives the party besides sphere levels: gil, everyday items and the number of battles.
//!
//! Each chapter has the amounts its developer save holds at that point, so what was bought by then goes with the
//! gil that was left. The gil is lower after a large purchase: at chapter 89 the developers had just paid Yojimbo.
//! A party that has less is brought up to these amounts, and nothing is ever taken away.
//!
//! The battles count because the aeons grow with them (`aeon::OwnStats`).

use crate::bundles::no_slots;
use crate::edit::{self, CHARACTER_COUNT, FIRST_AEON};
use crate::misc::{BATTLES_FIELD, BATTLES_FOUGHT, GIL, GIL_FIELD};
use crate::save::Save;
use crate::stat_caps;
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
        let items: Vec<String> = self.items.iter().map(|n| n.to_string()).collect();
        format!("gil {} battles {} items {}", self.gil, self.battles, items.join(" "))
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
pub(crate) fn held(save: &Save, name: &str) -> u32 {
    let lines = tables::find_name(tables::ITEMS, name).and_then(|item| edit::lines_of(save, item).ok()).unwrap_or_default();
    lines.iter().map(|(_, s)| s.quantity as u32).sum()
}

pub(crate) fn free_slots(save: &Save) -> usize {
    edit::inventory(save).unwrap_or_default().iter().filter(|s| s.is_empty()).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aeon::OwnStats;
    use crate::chapter;
    use crate::edit::BASE_STATS;
    use crate::fixtures::{early, fill_inventory, later};

    fn item(name: &str) -> &'static tables::Entry {
        tables::find_name(tables::ITEMS, name).unwrap()
    }

    #[test]
    fn every_item_exists() {
        ITEMS.iter().for_each(|name| assert_eq!(item(name).code.len(), 2, "{name}"));
    }

    #[test]
    fn a_line_reads_back_the_same() {
        let s = Supplies::read(&later());
        assert_eq!((s.gil, s.battles), (999_982_003, 420));
        assert!(s.items.iter().any(|&n| n > 0));
        assert_eq!(Supplies::parse(&s.line()), Some(s));
        for bad in ["", "gil 1 battles 2 items 3", "gil x battles 2 items 0 0 0 0 0 0 0 0 0 0 0 0 0"] {
            assert_eq!(Supplies::parse(bad), None, "{bad}");
        }
    }

    /// Along the whole story, for a save short of everything and one that has plenty.
    #[test]
    fn brings_the_party_up_and_takes_nothing_away() {
        for c in chapter::all().iter().step_by(12) {
            let goal = &c.goal.supplies;
            for before in [early(), later()] {
                let had = Supplies::read(&before);
                let short = c.shortfall(&before);
                assert!(short.no_room.is_empty());
                let mut s = before.clone();
                short.give(&mut s).unwrap();
                let now = Supplies::read(&s);
                assert_eq!((now.gil, now.battles), (had.gil.max(goal.gil), had.battles.max(goal.battles)));
                for (i, name) in ITEMS.iter().enumerate() {
                    assert_eq!(now.items[i], had.items[i].max(goal.items[i]), "{} {name}", c.number);
                }
                assert!(c.shortfall(&s).is_empty(), "a second time adds nothing");
                // Other items, and everything outside the inventory, gil, battles and the aeons' HP and MP, stay.
                for (a, b) in edit::inventory(&before).unwrap().iter().zip(edit::inventory(&s).unwrap()) {
                    assert!(a.is_empty() || (a.index, a.kind) == (b.index, b.kind) && a.quantity <= b.quantity);
                }
                let inventory = edit::ITEM_CODES_OFFSET..edit::ITEM_QUANTITIES_OFFSET + edit::INVENTORY_SLOTS;
                for i in (0..s.buf.len()).filter(|&i| s.buf[i] != before.buf[i]) {
                    let hp_mp = i >= edit::char_offset(22032, FIRST_AEON) && (24..40).contains(&((i - 22032) % 148));
                    assert!(inventory.contains(&i) || (GIL..GIL + 4).contains(&i) || (BATTLES_FOUGHT..BATTLES_FOUGHT + 4).contains(&i) || hp_mp, "{i}");
                }
            }
        }
    }

    #[test]
    fn more_battles_make_the_aeons_stronger() {
        use crate::edit::VALEFOR;
        let mut s = early();
        edit::set_activation(&mut s, VALEFOR, edit::ENABLED).unwrap();
        let before = OwnStats::read(&s);
        chapter::all()[104].shortfall(&s).give(&mut s).unwrap();
        let after = OwnStats::read(&s);
        for stat in BASE_STATS.iter().filter(|s| s.label != "Luck") {
            assert!(after.base(VALEFOR, stat) >= before.base(VALEFOR, stat), "{}", stat.label);
        }
        assert!(after.base(VALEFOR, &edit::STRENGTH) > before.base(VALEFOR, &edit::STRENGTH));
        let full = stat_caps::maximum(&s, VALEFOR).unwrap();
        assert!(full.0 > before.base(VALEFOR, &edit::BASE_HP).unwrap());
        let now = |offset| s.uint(edit::char_offset(offset, VALEFOR), 4).unwrap();
        assert_eq!((now(22056), now(22060)), full);
    }

    #[test]
    fn missing_items_leave_gil_and_battles_alone() {
        let c = &chapter::all()[81];
        let mut s = early();
        (0..crate::sphere::PARTY).for_each(|ch| s.buf[edit::char_offset(edit::SPHERE_LEVEL.offset, ch)] = 0);
        s.buf[edit::char_offset(edit::SPHERE_LEVEL.offset, edit::TIDUS)] = 30;
        let had = Supplies::read(&s);
        let short = c.missing_items(&s);
        assert!(short.items_blocked(&s).is_none());
        short.give(&mut s).unwrap();
        let now = Supplies::read(&s);
        assert_eq!((now.gil, now.battles), (had.gil, had.battles));
        assert_eq!(s.u8(edit::char_offset(edit::SPHERE_LEVEL.offset, edit::TIDUS)), Ok(30), "no levels either");
        // Enough for the nodes that 30 levels reach, and the Key Spheres of that point.
        let spheres: u32 = ["Power Sphere", "Mana Sphere", "Speed Sphere", "Ability Sphere"].iter().map(|n| held(&s, n)).sum();
        assert!((15..=34).contains(&spheres), "{spheres}");
        assert!(held(&s, "Lv. 1 Key Sphere") >= c.goal.keys[0] && c.goal.keys[0] > 0);
        assert!((0..ITEMS.len()).all(|i| now.items[i] == had.items[i].max(c.goal.supplies.items[i])));
        assert!(c.missing_items(&s).items_blocked(&s).is_some(), "nothing is missing any more");
        fill_inventory(&mut s, &ITEMS);
        assert!(c.missing_items(&s).items_blocked(&s).is_some(), "no slots");
    }

    #[test]
    fn items_without_a_slot_are_reported() {
        let mut s = early();
        fill_inventory(&mut s, &ITEMS);
        assert_eq!(free_slots(&s), 0);
        edit::set_slot_item(&mut s, 3, item("Remedy")).unwrap();
        edit::set_slot_quantity(&mut s, 3, 2).unwrap();
        let goal = Supplies { gil: 5_000, battles: 60, items: [9; ITEMS.len()] };
        let short = Shortfall::new(&s, &goal);
        assert!(short.items.contains(&("Remedy", 7)));
        assert!(short.no_room.contains(&("Ether", 9)));
        short.give(&mut s).unwrap();
        assert_eq!((held(&s, "Remedy"), held(&s, "Ether"), Supplies::read(&s).gil), (9, 0, 5_000));
        // Out of date: the line filled up since.
        let before = s.clone();
        edit::set_slot_quantity(&mut s, 3, 99).unwrap();
        let full = s.clone();
        assert!(Shortfall { gil: 1, items: vec![("Remedy", 1)], ..Shortfall::default() }.give(&mut s).is_err());
        assert!(s.buf == full.buf && s.buf != before.buf, "all or nothing");
    }
}
