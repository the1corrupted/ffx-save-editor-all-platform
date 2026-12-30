//! The Monster Arena's own creations: which are unlocked, which were beaten, and what each one takes.
//!
//! All of it is from the arena's event script (`nagi0700`) of the Steam version, read by hand. Every save with arena data
//! that we have fits. docs/DEVELOPMENT.md has the details.

use crate::bits::{Bit, FlagState, MultiFlag};
use crate::layout::at;
use crate::misc::Field;
use crate::monsters::{ARENA, FIENDS, MOST};
use crate::save::Save;
use crate::schema;

/// What makes the arena's owner create one. The numbers are the arena's own, as in `monsters::ARENA`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Needs {
    /// One of every fiend of this area, an index into `ARENA`.
    Area(usize),
    /// This many of each of these fiends.
    Each(u32, &'static [usize]),
    /// This many areas complete.
    Areas(usize),
    /// This many of the species below complete.
    Species(usize),
    /// This many of every fiend.
    Every(u32),
    /// `MOST` of every fiend, and all the other creations beaten.
    Everything,
}

pub struct Creation {
    pub name: &'static str,
    /// In the list of creations to fight, and the switch that keeps the owner from giving its reward again. The game sets both together.
    pub unlocked: MultiFlag,
    pub needs: Needs,
}

/// Its place in the list to fight, and its owner switch: the byte after 716, and the bit.
macro_rules! creations {
    ($($name:literal: $place:literal, $byte:literal . $bit:literal, $needs:expr;)*) => {
        [$(Creation {
            name: $name,
            unlocked: MultiFlag::new($name, &[Bit::new(at!(arena_creations).offset + $place, 0, true), Bit::new(at!(arena_conquests).offset + $byte, $bit, true)], None),
            needs: $needs,
        }),*]
    };
}

use Needs::{Area, Areas, Each, Every, Everything, Species};

/// In the order of the game's list, which is also the order of the switches for the beaten ones.
#[rustfmt::skip]
pub static CREATIONS: [Creation; 35] = creations![
    "Stratoavis":     16, 0 . 0, Area(0);
    "Malboro Menace": 20, 1 . 2, Area(1);
    "Kottos":         21, 0 . 1, Area(2);
    "Coeurlregina":   25, 0 . 5, Area(3);
    "Jormungand":     27, 0 . 2, Area(4);
    "Cactuar King":   30, 0 . 6, Area(5);
    "Espada":         34, 0 . 3, Area(6);
    "Abyss Worm":     17, 1 . 0, Area(7);
    "Chimerageist":   24, 0 . 4, Area(8);
    "Don Tonberry":   33, 0 . 7, Area(9);
    "Catoblepas":     23, 1 . 1, Area(10);
    "Abaddon":        28, 1 . 3, Area(11);
    "Vorban":         31, 1 . 4, Area(12);
    "Fenrir":         10, 1 . 7, Each(3, &[8, 9, 10, 11, 12, 13, 14]);
    "Ornitholestes":  12, 2 . 1, Each(3, &[21, 22, 23, 24, 25, 26, 100]);
    "Pteryx":         13, 2 . 2, Each(4, &[27, 28, 29]);
    "Hornet":         14, 2 . 3, Each(4, &[30, 31, 32, 33]);
    "Vidatu":          9, 1 . 6, Each(4, &[5, 6, 7]);
    "One-Eye":        15, 2 . 4, Each(4, &[34, 35, 36, 37, 102]);
    "Jumbo Flan":     11, 2 . 0, Each(3, &[15, 16, 17, 18, 19, 20]);
    "Nega Elemental": 22, 2 . 7, Each(3, &[61, 62, 63, 64, 65, 66, 67]);
    "Tanket":          8, 1 . 5, Each(3, &[0, 1, 2, 3, 4, 101]);
    "Fafnir":         19, 2 . 6, Each(4, &[50, 51, 52, 53, 54]);
    "Sleep Sprout":   32, 3 . 3, Each(5, &[91, 92, 93]);
    "Bomb King":      29, 3 . 2, Each(5, &[85, 86, 95]);
    "Juggernaut":     18, 2 . 5, Each(5, &[47, 48, 49]);
    "Ironclad":       26, 3 . 1, Each(10, &[76, 77, 78]);
    "Earth Eater":     3, 4 . 0, Areas(2);
    "Greater Sphere":  5, 4 . 1, Species(2);
    "Catastrophe":     1, 4 . 2, Areas(6);
    "Th'uban":         6, 4 . 3, Species(6);
    "Neslug":          2, 4 . 4, Areas(13);
    "Ultima Buster":   4, 4 . 5, Every(5);
    "Shinryu":         7, 4 . 6, Each(2, &[45, 46, 60]);
    "Nemesis":         0, 4 . 7, Everything;
];

/// `CREATIONS` by kind: one for each area, one for each species, and the rest.
pub const KINDS: [std::ops::Range<usize>; 3] = [0..13, 13..27, 27..35];
pub const NEMESIS: usize = 34;

/// You have agreed to catch fiends for the owner.
const AGREED: Bit = Bit::new(at!(monster_arena_unlocked).offset, 1, true);
/// The first conversation: he has explained the arena, and you have agreed. Without these he starts from there again, even with the arena open.
pub static MET: MultiFlag = MultiFlag::new("Monster Arena owner met", &[Bit::new(at!(monster_arena_unlocked).offset, 0, true), AGREED], None);
/// The owner has reopened the arena, which takes one of each fiend of the Calm Lands.
const OPEN: Bit = Bit::new(at!(monster_arena_unlocked).offset, 3, true);
/// The same with the second switch, which only the arena's own room uses. The game sets both together.
pub static REOPENED: MultiFlag = MultiFlag::new("Monster Arena reopened", &[OPEN, Bit::new(at!(rusty_sword_2).offset, 6, true)], None);
/// Two numbers no fiend can be caught for, which Besaid (59) and Inside Sin (43) need all the same. The game fills them in when the arena reopens.
const FILLED_IN: [usize; 2] = [43, 59];
/// Where the switches of the beaten creations start: number 768 of the messages shown.
const BEATEN: usize = at!(arena_beaten).offset;

/// How far a requirement is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub all: usize,
}

impl Progress {
    pub fn complete(self) -> bool {
        self.done >= self.all
    }
}

pub fn is_open(save: &Save) -> bool {
    OPEN.is_on(save) == Ok(true)
}

/// Whether the first conversation with the owner is over. Turning him down doesn't count.
pub fn is_met(save: &Save) -> bool {
    AGREED.is_on(save) == Ok(true)
}

/// Skip the first conversation with the owner, or have it again. The arena can't be open before it.
pub fn set_met(save: &mut Save, on: bool) -> Result<(), String> {
    if !on {
        REOPENED.write(save, false)?;
    }
    MET.write(save, on).map(drop)
}

/// Reopen the arena as its script does, with the numbers it fills in, or close it again. Closing keeps the fiends caught.
pub fn set_open(save: &mut Save, on: bool) -> Result<(), String> {
    REOPENED.write(save, on)?;
    if on {
        MET.write(save, true)?;
        catch(save, &FILLED_IN, MOST)?;
    }
    Ok(())
}

/// Whether creation `i` was beaten. Nemesis needs that of all the others.
fn beaten_bit(i: usize) -> Bit {
    Bit::new(BEATEN + i / 8, (i % 8) as u8, true)
}

pub fn beaten(save: &Save, i: usize) -> bool {
    beaten_bit(i).is_on(save) == Ok(true)
}

pub fn set_beaten(save: &mut Save, i: usize, on: bool) -> Result<(), String> {
    beaten_bit(i).write(save, on)
}

/// Where `beaten` is, for a hover text: the byte and the bit.
pub fn beaten_place(i: usize) -> (usize, usize) {
    let b = beaten_bit(i);
    (b.offset, b.bit.into())
}

pub fn unlocked(save: &Save, i: usize) -> bool {
    CREATIONS[i].unlocked.is_on(save) == Ok(true)
}

/// Every switch here, as its byte and bit. Those that unlock Nemesis are among the bosses.
pub(crate) fn switches() -> impl Iterator<Item = (usize, usize)> {
    let unlocked = CREATIONS[..NEMESIS].iter().flat_map(|c| c.unlocked.bits).map(|b| (b.offset, b.bit.into()));
    unlocked.chain(MET.bits.iter().chain(REOPENED.bits).map(|b| (b.offset, b.bit.into()))).chain((0..CREATIONS.len()).map(beaten_place))
}

/// The fiend with this number, or `None` for the two in `FILLED_IN`.
pub fn fiend(number: usize) -> Option<&'static Field> {
    ARENA.iter().flat_map(|g| g.fields).find(|f| f.offset == schema::CAPTURED.at(number))
}

pub fn caught(save: &Save, number: usize) -> u32 {
    schema::CAPTURED.read(save, number)
}

fn number(f: &Field) -> usize {
    f.offset - schema::CAPTURED.offset
}

/// The fiends of an area, and how many of each its creation takes.
fn area(i: usize) -> (u32, Vec<usize>) {
    (1, ARENA[i].fields.iter().map(number).collect())
}

fn all_fiends() -> Vec<usize> {
    (0..ARENA.len()).flat_map(|i| area(i).1).collect()
}

/// The fiends a creation takes and how many of each. Empty if it goes by other creations.
pub fn fiends(needs: Needs) -> (u32, Vec<usize>) {
    match needs {
        Area(i) => area(i),
        Each(n, which) => (n, which.to_vec()),
        Every(n) => (n, all_fiends()),
        Everything => (MOST, all_fiends()),
        Areas(_) | Species(_) => (0, vec![]),
    }
}

/// How many fiends of those needed are caught, or how many areas or species are complete.
pub fn progress(save: &Save, needs: Needs) -> Progress {
    let complete = |kind: usize| CREATIONS[KINDS[kind].clone()].iter().filter(|c| progress(save, c.needs).complete()).count();
    match needs {
        Areas(all) => Progress { done: complete(0).min(all), all },
        Species(all) => Progress { done: complete(1).min(all), all },
        _ => {
            let (each, which) = fiends(needs);
            Progress { done: which.iter().map(|&n| caught(save, n).min(each) as usize).sum(), all: each as usize * which.len() }
        }
    }
}

/// How many of the creations Nemesis comes after are beaten.
pub fn beaten_before_nemesis(save: &Save) -> Progress {
    Progress { done: (0..NEMESIS).filter(|&i| beaten(save, i)).count(), all: NEMESIS }
}

/// The owner creates it, with its reward, the next time someone talks to him.
pub fn ready(save: &Save, i: usize) -> bool {
    let needs = CREATIONS[i].needs;
    progress(save, needs).complete() && (needs != Everything || beaten_before_nemesis(save).complete())
}

/// Raise the count of these fiends to at least `n`.
pub fn catch(save: &mut Save, which: &[usize], n: u32) -> Result<(), String> {
    for &i in which {
        if caught(save, i) < n {
            schema::CAPTURED.write(save, i, n)?;
        }
    }
    Ok(())
}

/// At least `n` of every fiend, those the game fills in included.
pub fn catch_all(save: &mut Save, n: u32) -> Result<(), String> {
    catch(save, &(0..FIENDS).collect::<Vec<_>>(), n)
}

/// Catch the fiends that creation `i` still lacks. One that takes complete areas or species gets those that lack the least.
pub fn catch_for(save: &mut Save, i: usize) -> Result<(), String> {
    let needs = CREATIONS[i].needs;
    let (kind, count) = match needs {
        Areas(n) => (0, n),
        Species(n) => (1, n),
        _ => {
            let (each, which) = fiends(needs);
            return catch(save, &which, each);
        }
    };
    let mut parts: Vec<Needs> = CREATIONS[KINDS[kind].clone()].iter().map(|c| c.needs).collect();
    parts.sort_by_key(|&n| {
        let p = progress(save, n);
        p.all - p.done
    });
    for (each, which) in parts.into_iter().take(count).map(fiends) {
        catch(save, &which, each)?;
    }
    Ok(())
}

/// Whether only one of the two switches of creation `i` is on.
pub fn is_mixed(save: &Save, i: usize) -> bool {
    CREATIONS[i].unlocked.state(save) == Ok(FlagState::Mixed)
}

/// Creations that the owner thinks he made already, but that aren't on the list to fight. A chapter skip up to version 0.2 left them
/// like that. The other way round nothing is wrong: after New Game+ he makes them once more, with the reward.
pub fn half_unlocked(save: &Save) -> Vec<usize> {
    let listed = |i: usize| CREATIONS[i].unlocked.bits.first().is_some_and(|b| b.is_on(save) == Ok(true));
    (0..CREATIONS.len()).filter(|&i| is_mixed(save, i) && !listed(i)).collect()
}

/// The arena is open, but the numbers the game fills in then are missing, or lower than the game makes them.
pub fn not_filled_in(save: &Save) -> bool {
    is_open(save) && FILLED_IN.iter().any(|&i| caught(save, i) < MOST)
}

/// Repair what `half_unlocked` and `not_filled_in` find. The owner can then create what isn't on the list to fight, and gives
/// the reward.
pub fn repair(save: &mut Save) -> Result<(), String> {
    if not_filled_in(save) {
        catch(save, &FILLED_IN, MOST)?;
    }
    for i in half_unlocked(save) {
        CREATIONS[i].unlocked.bits.iter().try_for_each(|b| b.write(save, false))?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/arena.rs"]
mod tests;
