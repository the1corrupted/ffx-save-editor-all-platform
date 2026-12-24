//! Chapter skip: move a save to another point of the story.
//!
//! `chapters.txt` describes 110 points, from Baaj Temple to the last save sphere: the place, story
//! progress, story and area flags, party and joined characters. A skip writes those and keeps what
//! belongs to the player: stats, sphere grid, equipment, items, gil, play time, names and settings.
//! Only "????" and the default names of Rikku and Shiva follow the story.
//!
//! The table was made with `examples/chapter_table`, by comparing saves from one playthrough. It
//! only lists what changes from one point to the next, so the editor needs nothing from the game.
//!
//! Number 111, the Omega Ruins, isn't in the table: `omega_ruins` makes it from chapter 105.

use crate::actions::{self, HEADER_PARTY, PRIMERS};
use crate::auto_build::Build;
use crate::edit::{char_offset, ACTIVATION_OFFSET, CHARACTERS, CHARACTER_COUNT, PARTY_ORDER_OFFSET, RIKKU, SHIVA};
use crate::language;
use crate::save::{Save, SAVE_LEN};
use crate::strength::{CatchUp, Goal};
use crate::supplies::Shortfall;
use crate::translate::{self, tr};
use std::ops::Range;

static TABLE: &str = include_str!("chapters.txt");

// The place, with the copies the game keeps. The first of each is the one in use, except that the load screen shows
// the first `PLACE_NAMES`.
pub(crate) const PLACE_NAMES: [usize; 2] = [24, 78];
pub(crate) const ROOMS: [usize; 3] = [250, 64, 256];
/// The room's number in the area map.
pub(crate) const MAP_ROOMS: [usize; 2] = [260, 68];
pub(crate) const ROOMS_BEFORE: [usize; 2] = [258, 66];
pub(crate) const MAP_ROOMS_BEFORE: [usize; 2] = [262, 70];
pub(crate) const ENTRANCE: usize = 248;
/// 0 in a new game, set by the opening.
pub(crate) const OPENING_PLAYED: usize = 1068;
const ROOM: usize = ROOMS[0];
pub(crate) const STORY: usize = 3116;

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
pub(crate) const FLAGS: Range<usize> = 256..BLITZBALL.start;
pub(crate) const BLITZBALL: Range<usize> = 4652..7212;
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

    /// Characters and aeons who have joined at this point.
    pub fn joined(&self) -> Vec<&'static str> {
        (0..CHARACTER_COUNT).filter(|&c| self.save.bit(activation(c), 0) == Ok(true)).map(|c| tr(CHARACTERS[c])).collect()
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
        let from = &self.save.buf;
        // Teams and players the user built up in blitzball stay, unless either side of the skip is
        // before the end of the Luca tournament, which the story itself plays with them.
        let keep_blitzball = story(save) >= AFTER_TOURNAMENT && self.story() >= AFTER_TOURNAMENT;
        let to = &mut save.buf;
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
            save.buf[i] = from[i];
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
    let bytes = covered().into_iter().map(|i| save.buf[i]).chain(head.into_bytes());
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Story progress of a save, 0 to 3400 in normal play.
pub fn story(save: &Save) -> u32 {
    save.uint(STORY, 2).unwrap_or(0)
}

/// Where a load puts the player.
pub fn current_place(save: &Save) -> &'static str {
    place(save.uint(ROOM, 2).unwrap_or(0))
}

/// The chapter `save` most likely is at, as an index into `chapters` (in story order, bonus areas last). A bonus
/// area only counts if the save is in it, and then always. Otherwise it is the last chapter
/// its story progress has reached. If several share that progress, one in the same room wins, then
/// the one whose flags are most like the save's. If none is in the same room but the very next
/// chapter is, the save is just short of that one. A save from before the first chapter counts as
/// the first. `None` only if there are no chapters.
pub fn closest(chapters: &[Chapter], save: &Save) -> Option<usize> {
    let mine = story(save);
    let room = save.uint(ROOM, 2).unwrap_or(0);
    if let Some(i) = chapters.iter().position(|c| c.bonus && c.place() == place(room)) {
        return Some(i);
    }
    let chapters = &chapters[..chapters.iter().position(|c| c.bonus).unwrap_or(chapters.len())];
    let next = chapters.iter().position(|c| c.story() > mine);
    let end = next.unwrap_or(chapters.len());
    let Some(last) = end.checked_sub(1) else { return next };
    let start = chapters.iter().position(|c| c.story() == chapters[last].story()).unwrap_or(last);
    let differing = |c: &Chapter| save.buf[FLAGS].iter().zip(&c.save.buf[FLAGS]).filter(|(a, b)| a != b).count();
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
        first[i] = chapters.iter().find(|c| c.save.buf[i] != 0).map(|c| (c.number, c.place()));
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
/// except the Al Bhed primers, so the game still translates Al Bhed.
pub fn new_game_plus(save: &mut Save) -> Result<(), String> {
    let mut new = save.clone();
    opening()?.apply(&mut new);
    let mut primers = [0u8; KEY_ITEM_BYTES.end - KEY_ITEM_BYTES.start];
    for b in PRIMERS.iter().flat_map(|p| p.bits).filter(|b| KEY_ITEM_BYTES.contains(&b.offset)) {
        primers[b.offset - KEY_ITEM_BYTES.start] |= 1 << b.bit;
    }
    for (b, primer) in new.buf[KEY_ITEM_BYTES].iter_mut().zip(primers) {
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
mod tests {
    use super::*;
    use crate::fixtures::{early, later};
    use crate::misc::{character_name, name_offset, set_character_name, NAME_SLOT};

    fn at(number: usize, save: Save) -> Chapter {
        Chapter { number, bonus: false, save, goal: Goal::default(), minutes: 0 }
    }

    /// A stand-in chapter, with a different value in every byte that matters.
    fn chapter(story: u32) -> Chapter {
        let mut s = later();
        for b in s.buf[64..].iter_mut() {
            *b = b.wrapping_add(1);
        }
        s.set_uint(STORY, 2, story).unwrap();
        at(1, s)
    }

    #[test]
    fn finds_the_chapter_a_save_is_at() {
        let save_at = |story: u32, room: u32, flag: u8| {
            let mut s = later();
            s.set_uint(STORY, 2, story).unwrap();
            s.set_uint(ROOM, 2, room).unwrap();
            s.buf[FLAGS.start + 500..][..10].fill(flag);
            s
        };
        let list: Vec<Chapter> = [(100, 5, 0), (200, 6, 0), (200, 7, 1), (200, 7, 2), (300, 7, 0)]
            .into_iter()
            .map(|(story, room, flag)| at(0, save_at(story, room, flag)))
            .collect();
        let find = |story, room, flag| closest(&list, &save_at(story, room, flag));
        assert_eq!(find(100, 5, 0), Some(0));
        assert_eq!(find(199, 99, 0), Some(0), "200 isn't reached yet, although it is closer");
        assert_eq!(find(199, 6, 0), Some(1), "but it is if the save is in its room already");
        assert_eq!(find(299, 7, 1), Some(2), "unless the last one is in that room too");
        assert_eq!(find(250, 6, 2), Some(1), "the room comes before the flags");
        assert_eq!((find(200, 7, 1), find(200, 7, 2)), (Some(2), Some(3)), "the flags tell them apart");
        assert_eq!(find(200, 99, 2), Some(3), "in none of the rooms");
        assert_eq!(find(9999, 5, 0), Some(4));
        assert_eq!(find(20, 5, 0), Some(0), "before the first");
        assert_eq!(closest(&[], &later()), None);
    }

    #[test]
    fn going_back_undoes_the_later_chapter() {
        let (first, second) = (at(1, early()), at(2, later()));
        let mut direct = later();
        direct.buf[17616] = 0;
        let mut back = direct.clone();
        let mut ahead = second;
        ahead.save.buf[17616] = 0b10; // a key item from the later chapter
        ahead.apply(&mut back);
        first.apply(&mut back);
        first.apply(&mut direct);
        assert_eq!(back.buf[17616] & 0b10, 0b10, "key items stay");
        for i in COMBINED.into_iter().flatten() {
            back.buf[i] = direct.buf[i];
        }
        assert!(back.buf == direct.buf);
    }

    #[test]
    fn copies_the_place_and_keeps_the_player() {
        let c = at(29, later());
        assert_eq!((c.place(), c.story()), ("Luca", 583));
        let mut s = early();
        c.apply(&mut s);
        assert_eq!((current_place(&s), story(&s)), ("Luca", 583));
        for ch in 0..CHARACTER_COUNT {
            assert_eq!(s.buf[activation(ch)], c.save.buf[activation(ch)]);
        }
        // Affection, play time, settings, gil, sphere grid, items, equipment, stats, names.
        let mut kept = vec![108..220, 252..256, 15692..15696, 15752..15756, 8748..15692, 16140..17612, 17628..22072, 25484..25844];
        kept.extend((0..CHARACTER_COUNT).map(|c| activation(c) + 1..activation(c) + 140));
        for r in kept {
            assert!(s.buf[r.clone()] == early().buf[r.clone()], "{r:?}");
        }
    }

    #[test]
    fn blitzball_is_kept_only_after_the_tournament() {
        for (now, to, kept) in [(583, 2400, false), (700, 583, false), (700, 2400, true)] {
            let mut s = later();
            s.set_uint(STORY, 2, now).unwrap();
            let c = chapter(to);
            c.apply(&mut s);
            assert_eq!(s.buf[BLITZBALL] == later().buf[BLITZBALL], kept, "{now} to {to}");
            assert_eq!(s.buf[BLITZBALL] == c.save.buf[BLITZBALL], !kept);
        }
    }

    #[test]
    fn key_items_are_never_taken_away() {
        let (c, mut s) = (chapter(2400), later());
        c.apply(&mut s);
        for i in COMBINED.into_iter().flatten() {
            assert_eq!(s.buf[i], later().buf[i] | c.save.buf[i]);
        }
    }

    #[test]
    fn the_built_in_table_is_complete() {
        let all = all();
        assert_eq!(all.iter().map(|c| c.number).collect::<Vec<_>>(), (1..=111).collect::<Vec<_>>());
        assert_eq!(all.iter().filter(|c| c.bonus).map(|c| c.number).collect::<Vec<_>>(), [111]);
        assert!(all[..110].windows(2).all(|w| w[0].story() <= w[1].story() && w[0].goal.level <= w[1].goal.level && w[0].minutes <= w[1].minutes));
        assert!(all.iter().all(|c| c.place() != place(9999)));
        let c = &all[17];
        assert_eq!((c.place(), c.story()), ("Kilika Temple", 333));
        assert_eq!(c.joined(), ["Tidus", "Yuna", "Kimahri", "Wakka", "Lulu", "Valefor"]);
        assert!(all.windows(2).all(|w| w[0].goal.supplies.battles <= w[1].goal.supplies.battles));
        // Every chapter is recognised after skipping to it, and a later one leaves nothing behind.
        for (i, c) in all.iter().enumerate() {
            let mut s = early();
            c.apply(&mut s);
            assert_eq!(closest(&all, &s), Some(i));
            assert!(s.buf[FLAGS] == c.save.buf[FLAGS]);
        }
    }

    #[test]
    fn the_omega_ruins_come_last() {
        let all = all();
        let c = &all[110];
        assert_eq!((c.place(), c.story(), c.room(), c.play_time().as_str()), ("Omega Ruins", 2970, 258, "70:00"));
        assert!(c.save.bit(crate::actions::AIRSHIP_DESTINATIONS, 2).unwrap(), "the airship can go back there");
        assert!(c.joined() == all[104].joined());
        // Only the bytes listed differ from the airship.
        let listed: Vec<usize> = OMEGA_RUINS.iter().flat_map(|&(off, size, _)| off..off + size).collect();
        assert!((0..SAVE_LEN).all(|i| listed.contains(&i) || c.save.buf[i] == all[104].save.buf[i]));
        assert!(listed.iter().all(|i| covered().binary_search(i).is_ok()));
        // Saves late in the story aren't taken for it, although its story progress is lower. In the ruins they are.
        let mut s = later();
        for (from, want) in [(104, 104), (105, 105), (109, 109)] {
            all[from].apply(&mut s);
            assert_eq!(closest(&all, &s), Some(want));
            for room in OMEGA_ROOMS {
                let mut there = s.clone();
                there.set_uint(ROOM, 2, room).unwrap();
                assert_eq!(closest(&all, &there), Some(110));
            }
        }
    }

    /// Everything rises with the battles, from 692 in chapter 110 to 850.
    #[test]
    fn the_omega_ruins_have_the_strongest_party() {
        let all = all();
        let (last, omega) = (&all[109].goal, &all[110].goal);
        assert_eq!((last.level, last.supplies.battles, last.supplies.gil), (119, 692, 476_275));
        assert_eq!((omega.level, omega.supplies.battles, omega.supplies.gil), (146, 850, 585_019));
        assert_eq!((last.keys, omega.keys), ([12, 17, 18, 1], [14, 20, 22, 1]));
        assert_eq!(last.supplies.items, [0, 78, 34, 98, 18, 46, 21, 45, 22, 26, 7, 38, 75]);
        assert_eq!(omega.supplies.items, [0, 95, 41, 99, 22, 56, 25, 55, 27, 31, 8, 46, 92]);
        assert_eq!(last.joined, omega.joined);
        // Auto-build gets everyone there, with more nodes than at 110.
        for grid in crate::new_save::GRIDS {
            let start = crate::new_save::build(grid).unwrap();
            let [less, more] = [109, 110].map(|i| all[i].auto_build(&start).unwrap().routes);
            for (l, m) in less.iter().zip(&more) {
                assert!(m.used == l.used + 27 && m.left == 0 && m.nodes.len() > l.nodes.len());
            }
        }
    }

    /// Most values have no known meaning, so a changed one wouldn't be noticed otherwise.
    #[test]
    fn no_value_in_the_table_was_changed() {
        let expected: Vec<&str> = include_str!("../tests/chapter_checksums.txt").lines().collect();
        let sums = |all: &[Chapter]| all.iter().map(|c| format!("{} {:016x}", c.number, checksum(&c.save, c.minutes, &c.goal))).collect::<Vec<_>>();
        let all = parse(TABLE).unwrap();
        assert_eq!(expected.len(), all.len());
        for (have, want) in sums(&all).iter().zip(&expected) {
            assert_eq!(have, want, "chapter table changed; restore src/chapters.txt");
        }
        // Any single byte a skip covers would be caught.
        let c = &all[17];
        for i in covered() {
            let mut s = c.save.clone();
            s.buf[i] ^= 1;
            assert_ne!(checksum(&s, c.minutes, &c.goal), checksum(&c.save, c.minutes, &c.goal), "{i}");
        }
    }

    #[test]
    fn new_game_plus_starts_the_story_over() {
        use crate::misc_flags::KEY_ITEMS;
        let all = all();
        for from in [early(), later()].into_iter().chain(all.iter().step_by(12).map(|c| {
            let mut s = later();
            c.apply(&mut s);
            s
        })) {
            let mut s = from.clone();
            new_game_plus(&mut s).unwrap();
            assert_eq!((s.uint(ROOM, 2).unwrap(), s.buf[248], story(&s), current_place(&s)), (132, 0, 0, "Zanarkand Ruins"));
            // What the Java editor's Enable New Game+ cleared.
            assert!([692, 916, 917, 1068, 1071].iter().all(|&o| s.buf[o] == 0) && s.buf[3387] == 0);
            for (off, bit) in [(561, 5), (568, 0), (1069, 3), (1069, 5), (1069, 7), (1072, 1), (1072, 2), (1073, 3)] {
                assert!(!s.bit(off, bit).unwrap(), "{off}.{bit}");
            }
            // Only Tidus, and no key items but the primers the player had.
            assert_eq!(s.buf[PARTY_ORDER_OFFSET..][..3], [0, 255, 255]);
            assert_eq!((0..CHARACTER_COUNT).filter(|&c| s.bit(activation(c), 0).unwrap()).collect::<Vec<_>>(), [0]);
            for (i, f) in KEY_ITEMS.iter().enumerate() {
                let primer = (22..=47).contains(&i);
                assert_eq!(f.java_checked(&s).unwrap(), primer && f.java_checked(&from).unwrap(), "{}", f.label);
            }
            assert_eq!(s.buf[15696..15700], from.buf[15696..15700]);
            crate::actions::sync_copies(&mut s).unwrap();
            assert_eq!(s.buf[3212] as usize, PRIMERS.iter().filter(|f| f.java_checked(&from).unwrap()).count());
            // Nothing outside what a skip covers.
            let covered = covered();
            assert_eq!([6, 11].map(|c| character_name(&s, c).unwrap()), ["????", "????"]);
            let names = [6, 11].map(|c| name_offset(c)..name_offset(c) + NAME_SLOT);
            for i in (0..SAVE_LEN).filter(|i| covered.binary_search(i).is_err() && !names.iter().any(|n| n.contains(i))) {
                assert_eq!(s.buf[i], from.buf[i], "{i}");
            }
            // What the player is told they keep.
            for f in crate::misc::GENERAL.fields {
                assert_eq!(f.read(&s), f.read(&from), "{}", f.label);
            }
            for ch in 0..CHARACTER_COUNT {
                for st in crate::edit::CHARACTER_STATS.iter().chain(crate::edit::BASE_STATS) {
                    let at = char_offset(st.offset, ch);
                    assert_eq!(s.uint(at, st.size), from.uint(at, st.size), "{} of {ch}", st.label);
                }
            }
            assert_eq!(crate::edit::inventory(&s).unwrap(), crate::edit::inventory(&from).unwrap());
            // Where the player came from leaves no trace in the story.
            let mut other = early();
            new_game_plus(&mut other).unwrap();
            other.buf[3212] = s.buf[3212];
            assert!(s.buf[FLAGS] == other.buf[FLAGS] && s.buf[BLITZBALL] == other.buf[BLITZBALL]);
            // Doing it twice changes nothing more, and Chapter Skip works from there.
            let mut again = s.clone();
            new_game_plus(&mut again).unwrap();
            crate::actions::sync_copies(&mut again).unwrap();
            assert!(again.buf == s.buf);
            assert_eq!(closest(&all, &s), Some(0));
        }
    }

    #[test]
    fn rikku_and_shiva_are_named_when_the_story_does() {
        let all = all();
        let names = |s: &Save| [6, 11].map(|c| character_name(s, c).unwrap());
        let mut s = early();
        for (number, want) in [(4, ["????", "????"]), (5, ["Rikku", "????"]), (57, ["Rikku", "????"]), (58, ["Rikku", "Shiva"]), (110, ["Rikku", "Shiva"]), (57, ["Rikku", "????"]), (1, ["????", "????"])] {
            let before = s.clone();
            let c = &all[number - 1];
            c.apply(&mut s);
            assert_eq!(names(&s), want, "{number}");
            assert_eq!(c.missing_names(&s), None);
            for ch in 0..CHARACTER_COUNT {
                let slot = name_offset(ch)..name_offset(ch) + NAME_SLOT;
                assert_eq!(s.buf[slot.clone()][18..], [1, 1], "still marked as default names");
                assert!([6, 11].contains(&ch) || s.buf[slot.clone()] == before.buf[slot]);
            }
        }
    }

    #[test]
    fn names_the_player_chose_stay() {
        let all = all();
        let mut s = later();
        set_character_name(&mut s, 6, "Cid").unwrap();
        set_character_name(&mut s, 11, "Icy").unwrap();
        let slots = s.buf[name_offset(0)..name_offset(CHARACTER_COUNT)].to_vec();
        for number in [110, 1, 58] {
            all[number - 1].apply(&mut s);
            assert!(s.buf[name_offset(0)..name_offset(CHARACTER_COUNT)] == slots);
        }
        new_game_plus(&mut s).unwrap();
        assert!(s.buf[name_offset(0)..name_offset(CHARACTER_COUNT)] == slots);
    }

    #[test]
    fn names_follow_the_saves_language() {
        let all = all();
        let shiva = name_offset(11);
        let japanese = [0xc5, 0xff, 0xaf, 0];
        for (language, tidus, want, marks) in [
            (1, None, &[0x62, 0x77, 0x78, 0x85, 0x70, 0][..], 4),
            (2, None, &[0x62, 0x77, 0x78, 0x85, 0x70, 0], 3),
            (4, None, &[0x62, 0x77, 0x78, 0x85, 0x70, 0], 5),
            (0, None, &[0x62, 0x77, 0x78, 0x85, 0x70, 0], 4), // a developer save: Japanese, with English names
            (0, Some([0xd4, 0xb1, 0x3c, 0xce, 0]), &japanese, 4),
        ] {
            let mut s = later();
            s.buf[language::LANGUAGE_OFFSET] = language;
            if let Some(t) = tidus {
                s.buf[name_offset(0)..][..5].copy_from_slice(&t);
            }
            all[57].apply(&mut s);
            assert_eq!(&s.buf[shiva..][..want.len()], want);
            all[56].apply(&mut s);
            assert!(language::is_unnamed(&s, 11));
            assert_eq!(s.buf[shiva..].iter().position(|&b| b == 0), Some(marks), "{language}");
            all[57].apply(&mut s);
            assert_eq!(&s.buf[shiva..][..want.len()], want);
        }
        // Shiva's Chinese name isn't known, so she gets the English one, and the game shows its own.
        for (language, rikku, shivas) in [(9, [0x2d, 0xa0, 0x2c, 0xd4, 0], &[0xa2, 0xfb, 0][..]), (10, [0x2f, 0xda, 0x2c, 0x84, 0], &[0x62, 0x77, 0x78, 0x85, 0x70, 0])] {
            let mut s = later();
            s.buf[language::LANGUAGE_OFFSET] = language;
            s.buf[name_offset(6)..][..5].copy_from_slice(&rikku);
            s.buf[shiva..][..5].copy_from_slice(&[0x4f, 0x4f, 0x4f, 0x4f, 0]);
            all[0].apply(&mut s);
            assert!([6, 11].into_iter().all(|ch| language::is_unnamed(&s, ch)));
            all[57].apply(&mut s);
            assert_eq!(s.buf[name_offset(6)..][..5], rikku);
            assert_eq!(&s.buf[shiva..][..shivas.len()], shivas);
            assert_eq!(s.buf[shiva + 19], 1, "marked as default");
            assert_eq!(all[57].missing_names(&s), None);
        }
        // Without a known default nothing is written, and the user is told.
        for language in [11] {
            let mut s = later();
            s.buf[language::LANGUAGE_OFFSET] = language;
            for c in [&all[57], &all[0]] {
                c.apply(&mut s);
                assert!(s.buf[name_offset(0)..name_offset(CHARACTER_COUNT)] == later().buf[name_offset(0)..name_offset(CHARACTER_COUNT)]);
            }
            assert!(all[57].missing_names(&s).unwrap().contains("Shiva"));
            assert_eq!(all[56].missing_names(&s), None);
        }
    }

    /// What PS2-size saves have after a name isn't a mark.
    #[test]
    fn leftovers_after_a_ps2_name_stay() {
        let mut s = later();
        s.buf[name_offset(11) + 18..][..2].copy_from_slice(&[0, 0x68]);
        all()[57].apply(&mut s);
        assert_eq!(s.buf[name_offset(11) + 18..][..2], [0, 0x68]);
    }

    #[test]
    fn a_broken_table_is_an_error() {
        let mix = "mix 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1 1\n";
        let head = "1 time 5 level 2 nodes 100 joined 1000000 keys 0 0 0 0 gil 5 battles 3 items 1 2 3 4 5 6 7 8 9 10 11 12 13\n";
        let good = parse(&format!("{mix}{head} 3116 42 0\n 5000 0 7\n2{} 3116 50\n", &head[1..])).unwrap();
        assert_eq!((good[0].story(), good[1].story(), good[1].save.buf[5001]), (42, 50, 7));
        for bad in [" 3116 42", &format!("{mix}{head} 3116 300"), &format!("{mix}{head} 25848 1"), head, &format!("{mix}1 time 5 level 2")] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
