//! Chapter skip: move a save to another point of the story.
//!
//! `chapters.txt` describes 110 points, from Baaj Temple to the last save sphere: the place, story
//! progress, story and area flags, party and joined characters. A skip writes those and keeps what
//! belongs to the player: stats, sphere grid, equipment, items, gil, play time, names, settings, the Monster Arena,
//! the optional aeons (Anima, Yojimbo and the Magus Sisters) and the temple treasures for Anima.
//! Only "????" and the default names of Rikku and Shiva follow the story.
//!
//! The table was made with `examples/chapter_table`, by comparing saves from one playthrough. It
//! only lists what changes from one point to the next, so the editor needs nothing from the game.
//!
//! Number 111, the Omega Ruins, isn't in the table: `omega_ruins` makes it from chapter 105.

use crate::actions::{self, HEADER_PARTY, PRIMERS};
use crate::auto_build::Build;
use crate::bits::Bit;
use crate::edit::{char_offset, ACTIVATION_OFFSET, CHARACTERS, CHARACTER_COUNT, PARTY_ORDER_OFFSET, RIKKU, SHIVA, YOJIMBO};
use crate::language;
use crate::layout::at;
use crate::misc_flags::CLOISTERS;
use crate::save::{Save, SAVE_LEN};
use crate::schema;
use crate::strength::{CatchUp, Goal};
use crate::supplies::Shortfall;
use crate::translate::{self, tr};
use std::ops::Range;

static TABLE: &str = include_str!("chapters.txt");

// The place, with the copies the game keeps. The first of each is the one in use, except that the load screen shows
// the first `PLACE_NAMES`.
pub(crate) const PLACE_NAMES: [usize; 2] = [at!(place_name).offset, at!(place_name_copy).offset];
pub(crate) const ROOMS: [usize; 3] = [schema::ROOM.offset, at!(room_copy_2).offset, at!(room_copy_3).offset];
/// The room's number in the area map.
pub(crate) const MAP_ROOMS: [usize; 2] = [at!(map_room).offset, at!(map_room_copy).offset];
pub(crate) const ROOMS_BEFORE: [usize; 2] = [at!(room_before).offset, at!(room_before_copy).offset];
pub(crate) const MAP_ROOMS_BEFORE: [usize; 2] = [at!(map_room_before).offset, at!(map_room_before_copy).offset];
pub(crate) const ENTRANCE: usize = schema::ENTRANCE.offset;
/// 0 in a new game, set by the opening.
pub(crate) const OPENING_PLAYED: usize = at!(opening_played).offset;
const ROOM: usize = ROOMS[0];
pub(crate) const STORY: usize = schema::STORY.offset;

/// Copied as they are. The party isn't among them: see `Chapter::apply`. Left out in between: 108..220 (affection) and 252..256 (play time).
const COPIED: [Range<usize>; 6] = [
    PLACE_NAMES[0]..PLACE_NAMES[0] + 2,
    30..31, // load screen
    64..108,
    220..252,  // room, entrance and the previous ones
    FLAGS,
    PARTY_ORDER.end..PARTY_ORDER.end + 2,
];
const PARTY_ORDER: Range<usize> = PARTY_ORDER_OFFSET..PARTY_ORDER_OFFSET + CHARACTER_COUNT;
/// Location, then story, area, chest and side quest flags.
pub(crate) const FLAGS: Range<usize> = at!(room_copy_3).offset..BLITZBALL.start;
pub(crate) const BLITZBALL: Range<usize> = schema::TECHS_KNOWN.offset..schema::TECHS_FOUND.span().end;
/// How many players each blitzball team has. In `FLAGS`, but it has to match the rosters in `BLITZBALL`.
const TEAM_SIZES: Range<usize> = schema::TEAM_SIZE.span();
/// What the Monster Arena's owner has done: talked to the player, reopened the arena and made his creations. In `FLAGS`, but a skip keeps
/// the player's, as it doesn't touch the fiends caught and the creations to fight, which have to match.
const ARENA: Range<usize> = at!(monster_arena_unlocked).offset..at!(arena_originals).offset + 1;
/// More switches in `FLAGS` that a skip leaves alone, besides the temple treasures. The scripts test each of them before an aeon can be
/// had, so a chapter's would keep the player from getting the aeon.
const KEPT: [Bit; 8] = [
    Bit::new(at!(rusty_sword_2).offset, 6, true), // the arena has reopened, only used by its own room
    Bit::new(at!(optional_aeons).offset, 0, true),
    Bit::new(at!(optional_aeons).offset, 1, true),
    Bit::new(at!(optional_aeons).offset, 2, true),
    Bit::new(at!(calm_lands_quests).offset, 6, true), // Yojimbo was hired, so his chamber is empty
    Bit::new(at!(calm_lands_quests).offset, 7, true), // he was asked and turned down
    Bit::new(at!(remiem_temple).offset, 4, true),     // the two seals on the Magus Sisters' door
    Bit::new(at!(remiem_temple).offset, 5, true),
];
/// What the player told Yojimbo.
const YOJIMBO_ANSWER: usize = at!(yojimbo_answer).offset;
/// Anima, Yojimbo and the Magus Sisters, whom the story does without.
const OPTIONAL_AEONS: Range<usize> = YOJIMBO - 1..CHARACTER_COUNT;
/// The Luca tournament is over from this story value on.
pub(crate) const AFTER_TOURNAMENT: u32 = 610;
/// Who is called "????" at first, and the story value of the first chapter that has their name. The
/// chapter before is at 74 for Rikku and 1504 for Shiva. Everyone else has their name from the start.
const NAMED_FROM: [(usize, u32); 2] = [(RIKKU, 100), (SHIVA, 1545)];
/// Al Bhed primers and key items: the player keeps theirs and gets the chapter's.
const COMBINED: [Range<usize>; 2] = [15696..15700, KEY_ITEM_BYTES];
const KEY_ITEM_BYTES: Range<usize> = 17612..17628;

/// Where a new game's opening differs from chapter 1: (offset, size, value). Partly inferred, as no save
/// from the opening was at hand; docs/DEVELOPMENT.md says where each value comes from.
const OPENING: &[(usize, usize, u32)] = &[
    (PLACE_NAMES[0], 2, 7),
    (PLACE_NAMES[1], 2, 7),
    (ROOM, 2, 132), // the campfire where the story starts
    (ROOMS[1], 2, 132),
    (ROOMS[2], 2, 132),
    (MAP_ROOMS[0], 2, 16),
    (MAP_ROOMS[1], 2, 16),
    (ROOMS_BEFORE[0], 2, 0),
    (ROOMS_BEFORE[1], 2, 0),
    (MAP_ROOMS_BEFORE[0], 2, 0),
    (MAP_ROOMS_BEFORE[1], 2, 0),
    (ENTRANCE, 1, 0),
    (STORY, 2, 0),
    (OPENING_PLAYED, 1, 0),
];

/// Number 111 starts from this chapter, the airship with the Omega Ruins on its list of destinations.
const BEFORE_OMEGA: usize = 105;
/// Where the Omega Ruins differ from it: (offset, size, value). From a save made near the entrance, reached from
/// chapter 105 by the airship, without what the walk and a battle had changed.
const OMEGA_RUINS: &[(usize, usize, u32)] = &[
    (PLACE_NAMES[0], 2, 317),
    (PLACE_NAMES[1], 2, 317),
    (ROOM, 2, OMEGA_ROOMS[0]),
    (ROOMS[1], 2, OMEGA_ROOMS[0]),
    (ROOMS[2], 2, OMEGA_ROOMS[0]),
    (MAP_ROOMS[0], 2, 590),
    (MAP_ROOMS[1], 2, 590),
    (ROOMS_BEFORE[0], 2, 382), // the airship in flight
    (ROOMS_BEFORE[1], 2, 382),
    (MAP_ROOMS_BEFORE[0], 2, 401),
    (MAP_ROOMS_BEFORE[1], 2, 401),
    (ENTRANCE, 1, 2),
    (3220, 2, OMEGA_ROOMS[0]), // the room once more
    // What these mean isn't known.
    (76, 1, 2),
    (82, 1, 15),
    (244, 2, 763),
    (246, 2, 506),
    (268, 1, 2),
    (1166, 1, 125),
    (3136, 1, 2),
    (3471, 4, 0),
    (3475, 3, 0),
];
/// The Omega Ruins up to the Ultima Weapon, and the part behind it.
const OMEGA_ROOMS: [u32; 2] = [258, 271];
/// Battles to have fought there. Chapter 110 has 692, and the levels, gil, items and Key Spheres rise in step.
const OMEGA_BATTLES: u32 = 850;
/// The play time shown for it, in minutes. The last chapter is at 63 hours.
const OMEGA_MINUTES: u32 = 70 * 60;

/// One point of the story, or a bonus area.
pub struct Chapter {
    /// 1 to 110, in story order, then 111 for the Omega Ruins.
    pub number: usize,
    /// Not a part of the story. Its story progress is lower than that of the chapters before it in the list.
    pub bonus: bool,
    /// Only the bytes the table covers are set; the others are 0 and never used.
    save: Save,
    /// How strong the party should be.
    pub goal: Goal,
    /// Play time at this point, in minutes.
    minutes: u32,
}

impl Chapter {
    fn u16(&self, off: usize) -> u32 {
        self.save.uint(off, 2).unwrap_or(0)
    }

    pub fn room(&self) -> u32 {
        self.u16(ROOM)
    }

    pub fn story(&self) -> u32 {
        self.u16(STORY)
    }

    pub fn place(&self) -> &'static str {
        place(self.room())
    }

    pub(crate) fn minutes(&self) -> u32 {
        self.minutes
    }

    /// Roughly how long it takes to get here, as h:mm.
    pub fn play_time(&self) -> String {
        format!("{}:{:02}", self.minutes / 60, self.minutes % 60)
    }

    /// Characters and aeons who have joined at this point, without the optional ones.
    pub fn joined(&self) -> Vec<&'static str> {
        (0..OPTIONAL_AEONS.start).filter(|&c| self.save.bit(activation(c), 0) == Ok(true)).map(|c| tr(CHARACTERS[c])).collect()
    }

    /// The sphere levels and spheres `save` needs to reach this chapter's goal.
    pub fn catch_up(&self, save: &Save) -> CatchUp {
        CatchUp::new(save, &self.goal)
    }

    /// The gil, items and battles `save` lacks here. Auto-build adds them.
    pub fn shortfall(&self, save: &Save) -> Shortfall {
        Shortfall::new(save, &self.goal.supplies)
    }

    /// The items of `shortfall`, and the spheres `save` lacks for the levels it has and for locks. For the Items tab.
    pub fn missing_items(&self, save: &Save) -> Shortfall {
        self.goal.missing_items(save)
    }

    /// How to spend the sphere levels `save` lacks here on its grid.
    pub fn auto_build(&self, save: &Save) -> Result<Build, String> {
        Build::new(save, &self.goal)
    }

    /// Move `save` to this chapter.
    pub fn apply(&self, save: &mut Save) {
        let from = self.save.bytes();
        // Teams and players the user built up in blitzball stay, unless either side of the skip is
        // before the end of the Luca tournament, which the story itself plays with them.
        let keep_blitzball = story(save) >= AFTER_TOURNAMENT && self.story() >= AFTER_TOURNAMENT;
        let before = save.clone();
        let to = save.bytes_mut();
        for r in COPIED.into_iter().chain((!keep_blitzball).then_some(BLITZBALL)) {
            to[r.clone()].copy_from_slice(&from[r]);
        }
        for i in COMBINED.into_iter().flatten() {
            to[i] |= from[i];
        }
        actions::set_party(save, std::array::from_fn(|slot| from[PARTY_ORDER.start + slot])).expect("someone is in the party in every chapter");
        // Who isn't in the party can be disabled or inactivated, and the aeons join too. The load screen gets what the game
        // wrote there, as the rule for it isn't known.
        for i in HEADER_PARTY.chain((0..CHARACTER_COUNT).map(activation)) {
            save.bytes_mut()[i] = from[i];
        }
        keep(save, &before);
        if keep_blitzball {
            save.bytes_mut()[TEAM_SIZES].copy_from_slice(&before.bytes()[TEAM_SIZES]);
        }
        for (ch, story) in NAMED_FROM {
            language::set_named(save, ch, self.story() >= story);
        }
    }

    /// What to tell the user if someone in `save` is still "????" although they have a name by this
    /// chapter: a skip can't fill it in for every language.
    pub fn missing_names(&self, save: &Save) -> Option<String> {
        let who: Vec<_> = NAMED_FROM.into_iter().filter(|&(ch, story)| self.story() >= story && language::is_unnamed(save, ch)).map(|(ch, _)| tr(CHARACTERS[ch])).collect();
        (!who.is_empty()).then(|| {
            tr!("Still named \"????\": {names}. The default name isn't known for this save's language ({language}).", names = translate::list(&who), language = language::stored_name(save))
        })
    }
}

/// Put back what a skip leaves alone: the Monster Arena, the optional aeons, and the temple treasures for Anima, which have their own
/// boxes on the Misc / Flags tab.
fn keep(save: &mut Save, before: &Save) {
    save.bytes_mut()[ARENA].copy_from_slice(&before.bytes()[ARENA]);
    for i in OPTIONAL_AEONS.map(activation).chain([YOJIMBO_ANSWER]) {
        save.bytes_mut()[i] = before.bytes()[i];
    }
    for b in CLOISTERS.iter().flat_map(|f| f.bits).chain(&KEPT) {
        let byte = &mut save.bytes_mut()[b.offset];
        *byte = *byte & !(1 << b.bit) | before.bytes()[b.offset] & 1 << b.bit;
    }
}

fn activation(ch: usize) -> usize {
    char_offset(ACTIVATION_OFFSET, ch)
}

/// Every byte a skip covers, in order. The table holds all of them for every chapter.
pub fn covered() -> Vec<usize> {
    let mut all: Vec<usize> = COPIED.into_iter().chain([HEADER_PARTY, PARTY_ORDER, BLITZBALL]).chain(COMBINED).flatten().chain((0..CHARACTER_COUNT).map(activation)).collect();
    all.sort_unstable();
    all
}

/// A checksum (64-bit FNV-1a) of everything the table says about one chapter. The tests compare it
/// with `tests/chapter_checksums.txt`, which was made from the original saves.
pub fn checksum(save: &Save, minutes: u32, goal: &Goal) -> u64 {
    let head = format!("{minutes} {} {}", goal.line(), goal.mix_line());
    let bytes = save.bytes();
    let bytes = covered().into_iter().map(|i| bytes[i]).chain(head.into_bytes());
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Story progress of a save, 0 to 3400 in normal play.
pub fn story(save: &Save) -> u32 {
    save.story.get().into()
}

/// Where a load puts the player.
pub fn current_place(save: &Save) -> &'static str {
    place(save.room.get().into())
}

/// The chapter `save` most likely is at, as an index into `chapters` (in story order, bonus areas last). A bonus
/// area only counts if the save is in it, and then always. Otherwise it is the last chapter
/// its story progress has reached. If several share that progress, one in the same room wins, then
/// the one whose flags are most like the save's. If none is in the same room but the very next
/// chapter is, the save is just short of that one. A save from before the first chapter counts as
/// the first. `None` only if there are no chapters.
pub fn closest(chapters: &[Chapter], save: &Save) -> Option<usize> {
    let mine = story(save);
    let room = save.room.get().into();
    if let Some(i) = chapters.iter().position(|c| c.bonus && c.place() == place(room)) {
        return Some(i);
    }
    let chapters = &chapters[..chapters.iter().position(|c| c.bonus).unwrap_or(chapters.len())];
    let next = chapters.iter().position(|c| c.story() > mine);
    let end = next.unwrap_or(chapters.len());
    let Some(last) = end.checked_sub(1) else { return next };
    let start = chapters.iter().position(|c| c.story() == chapters[last].story()).unwrap_or(last);
    let differing = |c: &Chapter| save.bytes()[FLAGS].iter().zip(&c.save.bytes()[FLAGS]).filter(|(a, b)| a != b).count();
    let best = (start..end).min_by_key(|&i| (chapters[i].room() != room, differing(&chapters[i])))?;
    let just_short = next.filter(|&n| chapters[best].room() != room && chapters[n].room() == room);
    Some(just_short.unwrap_or(best))
}

/// Every chapter, in story order, then the Omega Ruins.
pub fn all() -> Vec<Chapter> {
    let mut chapters = parse(TABLE).expect("the built-in chapter table is valid");
    chapters.push(omega_ruins(&chapters).expect("chapters 105 and 110 are in the table"));
    chapters
}

/// Number 111, at the entrance of the Omega Ruins.
fn omega_ruins(chapters: &[Chapter]) -> Option<Chapter> {
    let last = chapters.last()?;
    let mut save = chapters.iter().find(|c| c.number == BEFORE_OMEGA)?.save.clone();
    for &(off, size, v) in OMEGA_RUINS {
        save.set_uint(off, size, v).ok()?;
    }
    Some(Chapter { number: last.number + 1, bonus: true, save, goal: last.goal.with_battles(OMEGA_BATTLES), minutes: OMEGA_MINUTES })
}

/// For each byte of a save, the first chapter where the table changes it: its number and place. `None` if it stays
/// 0 or the table doesn't cover it.
pub(crate) fn first_changes() -> Vec<Option<(usize, &'static str)>> {
    let chapters = all();
    let mut first = vec![None; SAVE_LEN];
    for i in covered() {
        first[i] = chapters.iter().find(|c| c.save.bytes()[i] != 0).map(|c| (c.number, c.place()));
    }
    first
}

/// The start of a new game, before the first chapter.
fn opening() -> Result<Chapter, String> {
    let mut start = all().into_iter().next().ok_or(tr("the chapter table is empty"))?;
    for &(off, size, v) in OPENING {
        start.save.set_uint(off, size, v)?;
    }
    Ok(start)
}

/// Move `save` to the start of a new game: a skip to the opening that also takes away every key item
/// except the Al Bhed primers, so the game still translates Al Bhed. The Monster Arena closes again, and the optional aeons and
/// the temple treasures have to be found again.
pub fn new_game_plus(save: &mut Save) -> Result<(), String> {
    let mut new = save.clone();
    let start = opening()?;
    start.apply(&mut new);
    keep(&mut new, &start.save);
    let mut primers = [0u8; KEY_ITEM_BYTES.end - KEY_ITEM_BYTES.start];
    for b in PRIMERS.iter().flat_map(|p| p.bits).filter(|b| KEY_ITEM_BYTES.contains(&b.offset)) {
        primers[b.offset - KEY_ITEM_BYTES.start] |= 1 << b.bit;
    }
    for (b, primer) in new.bytes_mut()[KEY_ITEM_BYTES].iter_mut().zip(primers) {
        *b &= primer;
    }
    *save = new;
    Ok(())
}

/// Read the table. After a `mix` line, each chapter is a line `<number> time <minutes> <goal>`
/// followed by indented lines `<offset> <value>...`: the bytes from that offset on that differ from
/// the chapter before. Before the first chapter, everything is 0.
fn parse(table: &str) -> Result<Vec<Chapter>, String> {
    let mut mix = "";
    let mut buf = vec![0u8; SAVE_LEN];
    let mut heads = vec![];
    for (i, line) in table.lines().enumerate().filter(|(_, l)| !l.is_empty() && !l.starts_with('#')) {
        let bad = || tr!("line {i}: {line}", i = i + 1, line);
        if let Some(m) = line.strip_prefix("mix ") {
            mix = m;
        } else if let Some(change) = line.strip_prefix(' ') {
            let mut n = change.split_whitespace();
            let start: usize = n.next().and_then(|n| n.parse().ok()).ok_or_else(bad)?;
            let values = n.map(|v| v.parse().ok()).collect::<Option<Vec<u8>>>().ok_or_else(bad)?;
            let (_, _, _, saved): &mut (usize, u32, Goal, Vec<u8>) = heads.last_mut().ok_or_else(bad)?;
            buf.get_mut(start..start + values.len()).ok_or_else(bad)?.copy_from_slice(&values);
            saved.copy_from_slice(&buf);
        } else {
            let (number, rest) = line.split_once(" time ").ok_or_else(bad)?;
            let (minutes, goal) = rest.split_once(' ').ok_or_else(bad)?;
            let goal = Goal::parse(goal, mix).ok_or_else(bad)?;
            heads.push((number.parse().map_err(|_| bad())?, minutes.parse().map_err(|_| bad())?, goal, buf.clone()));
        }
    }
    heads
        .into_iter()
        .map(|(number, minutes, goal, buf)| Ok(Chapter { number, bonus: false, save: Save::from_bytes(&buf)?, goal, minutes }))
        .collect()
}

/// Names of the rooms the chapters are in; other rooms only get a number elsewhere.
/// Based on the area list in yutamago/ffx-atel-sharp (MIT, (c) 2026 Yutamago).
pub(crate) fn place(room: u32) -> &'static str {
    match room {
        49 | 63 => tr("Baaj Temple"),
        64 | 71 => tr("Salvage Ship"),
        19 | 60 | 67 | 70 => tr("Besaid"),
        148 => tr("S.S. Liki"),
        43 | 152 => tr("Kilika Port"),
        18 => tr("Kilika Woods"),
        65 | 96 => tr("Kilika Temple"),
        237 => tr("S.S. Winno"),
        72 | 88 | 104 | 123 | 250 | 267 => tr("Luca"),
        59 | 95 | 115 | 171 => tr("Mi'ihen Highroad"),
        92 | 93 | 119 | 128 | 131 => tr("Mushroom Rock Road"),
        82 => tr("Djose"),
        235 | 236 => tr("Moonflow"),
        243 => tr("Guadosalam"),
        140 | 162 | 263 => tr("Thunder Plains"),
        110 | 183 | 221 | 329 => tr("Macalania Woods"),
        54 | 192 | 215 => tr("Lake Macalania"),
        80 | 106 | 153 => tr("Macalania Temple"),
        129 | 130 | 136 | 137 => tr("Sanubia Desert"),
        280 => tr("Home"),
        194 | 211 | 255 | 374 => tr("Airship"),
        182 | 226 => tr("Bevelle"),
        198 | 209 => tr("Via Purifico"),
        208 => tr("Highbridge"),
        223 | 279 => tr("Calm Lands"),
        307 => tr("Monster Arena"),
        290 => tr("Remiem Temple"),
        56 | 266 => tr("Cavern of the Stolen Fayth"),
        244 | 259 | 272 | 285 => tr("Mt. Gagazet"),
        132 | 313 | 314 | 363 => tr("Zanarkand Ruins"),
        222 | 316 | 318 | 320 => tr("Zanarkand Dome"),
        203 | 322 | 327 => tr("Inside Sin"),
        258 | 271 => tr("Omega Ruins"),
        _ => tr("another place"),
    }
}

#[cfg(test)]
#[path = "../tests/unit/chapter.rs"]
mod tests;
