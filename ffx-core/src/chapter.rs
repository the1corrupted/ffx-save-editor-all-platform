//! Chapter skip: move a save to another point of the story.
//!
//! The HD Remaster's `FFX_Data.vbf` contains 110 saves its developers made along one playthrough,
//! from Baaj Temple to the last save sphere. A skip copies the place, story progress, story and
//! area flags, party and joined characters from one of them, and keeps what belongs to the
//! player: stats, sphere grid, equipment, items, gil, play time, names and settings.
//!
//! The developer saves are Square Enix's data, so they are read from the player's own copy of the
//! game and never shipped with the editor.

use crate::edit::{ACTIVATION_OFFSET, CHARACTER_COUNT};
use crate::fields::{CHAR_BLOCK_STRIDE, PARTY_ORDER_BASE};
use crate::save::{crc_status, CrcStatus, Save, SAVE_LEN};
use crate::strength::{CatchUp, Goal};
use crate::vbf::Vbf;
use std::ops::Range;
use std::path::{Path, PathBuf};

pub const CHAPTER_COUNT: usize = 110;
pub const ARCHIVE_NAME: &str = "FFX_Data.vbf";
const FOLDER: &str = "ffx_data/gamedata/ps3data/savesforviewer/";
const GAME_FOLDER: &str = "steamapps/common/FINAL FANTASY FFX&FFX-2 HD Remaster/data";

const ROOM: usize = 250;
const PLAY_TIME: usize = 252;
const STORY: usize = 3116;

/// Copied as they are. Left out in between: 108..220 (affection) and 252..256 (play time).
const COPIED: [Range<usize>; 7] = [
    5..12,  // load screen
    24..26, // load screen: place name
    30..31, // load screen
    64..108,
    220..252,  // room, entrance and the previous ones
    FLAGS,
    PARTY_ORDER_BASE..PARTY_ORDER_BASE + 20,
];
/// Location, then story, area, chest and side quest flags.
const FLAGS: Range<usize> = 256..4652;
const BLITZBALL: Range<usize> = 4652..7212;
/// The Luca tournament is over from this story value on.
const AFTER_TOURNAMENT: u32 = 610;
/// Al Bhed primers and key items: the player keeps theirs and gets the chapter's.
const COMBINED: [Range<usize>; 2] = [15696..15700, 17612..17628];

/// One of the developers' saves.
pub struct Chapter {
    /// 1 to 110, in story order.
    pub number: usize,
    save: Save,
    /// How strong the party should be, from all the saves up to this one.
    pub goal: Goal,
}

impl Chapter {
    fn new(number: usize, data: &[u8]) -> Result<Chapter, String> {
        if data.len() != SAVE_LEN || !matches!(crc_status(data), CrcStatus::Valid(_)) {
            return Err(format!("developer save {number} is not a valid save"));
        }
        Ok(Chapter { number, save: Save::from_bytes(data)?, goal: Goal::default() })
    }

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

    /// The developers' play time, as h:mm.
    pub fn play_time(&self) -> String {
        let s = self.save.uint(PLAY_TIME, 4).unwrap_or(0);
        format!("{}:{:02}", s / 3600, s / 60 % 60)
    }

    /// Characters and aeons who have joined at this point.
    pub fn joined(&self) -> Vec<&'static str> {
        (0..CHARACTER_COUNT).filter(|&c| self.save.bit(activation(c), 0) == Ok(true)).map(|c| crate::fields::CHARACTERS[c]).collect()
    }

    /// The sphere levels and spheres `save` needs to reach this chapter's goal.
    pub fn catch_up(&self, save: &Save) -> CatchUp {
        CatchUp::new(save, &self.goal)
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
        for c in 0..CHARACTER_COUNT {
            to[activation(c)] = from[activation(c)];
        }
    }
}

fn activation(ch: usize) -> usize {
    ACTIVATION_OFFSET + CHAR_BLOCK_STRIDE * ch
}

/// Story progress of a save, 0 to 3400 in normal play.
pub fn story(save: &Save) -> u32 {
    save.uint(STORY, 2).unwrap_or(0)
}

/// Where a load puts the player.
pub fn current_place(save: &Save) -> &'static str {
    place(save.uint(ROOM, 2).unwrap_or(0))
}

/// The chapter `save` most likely is at, as an index into `chapters` (in story order): the last one
/// its story progress has reached. If several share that progress, one in the same room wins, then
/// the one whose flags are most like the save's. If none is in the same room but the very next
/// chapter is, the save is just short of that one. A save from before the first chapter counts as
/// the first. `None` only if there are no chapters.
pub fn closest(chapters: &[Chapter], save: &Save) -> Option<usize> {
    let mine = story(save);
    let room = save.uint(ROOM, 2).unwrap_or(0);
    let next = chapters.iter().position(|c| c.story() > mine);
    let end = next.unwrap_or(chapters.len());
    let Some(last) = end.checked_sub(1) else { return next };
    let start = chapters.iter().position(|c| c.story() == chapters[last].story()).unwrap_or(last);
    let differing = |c: &Chapter| save.buf[FLAGS].iter().zip(&c.save.buf[FLAGS]).filter(|(a, b)| a != b).count();
    let best = (start..end).min_by_key(|&i| (chapters[i].room() != room, differing(&chapters[i])))?;
    let just_short = next.filter(|&n| chapters[best].room() != room && chapters[n].room() == room);
    Some(just_short.unwrap_or(best))
}

/// Read the developer saves from `FFX_Data.vbf`, or from a folder that holds them as `1` to `110`.
pub fn load(path: &Path) -> Result<Vec<Chapter>, String> {
    let mut out = Vec::with_capacity(CHAPTER_COUNT);
    if path.is_dir() {
        for n in 1..=CHAPTER_COUNT {
            let p = path.join(n.to_string());
            out.push(Chapter::new(n, &std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?)?);
        }
    } else {
        let mut vbf = Vbf::open(path)?;
        for n in 1..=CHAPTER_COUNT {
            let data = vbf.read(&format!("{FOLDER}{n}"))?;
            let data = data.ok_or_else(|| format!("{} doesn't contain the developer saves. Pick {ARCHIVE_NAME} from the game's data folder.", path.display()))?;
            out.push(Chapter::new(n, &data)?);
        }
    }
    let goals = Goal::along(&out.iter().map(|c| &c.save).collect::<Vec<_>>());
    for (c, g) in out.iter_mut().zip(goals) {
        c.goal = g;
    }
    Ok(out)
}

/// Look for `FFX_Data.vbf` in this computer's Steam libraries.
pub fn find_archive() -> Option<PathBuf> {
    let mut roots = vec![];
    for (var, dirs) in [
        ("ProgramFiles(x86)", &["Steam"][..]),
        ("ProgramFiles", &["Steam"]),
        ("HOME", &[".local/share/Steam", ".steam/steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam"]),
    ] {
        if let Some(base) = std::env::var_os(var) {
            roots.extend(dirs.iter().map(|d| Path::new(&base).join(d)));
        }
    }
    find_in(&roots)
}

fn find_in(steam_roots: &[PathBuf]) -> Option<PathBuf> {
    steam_roots.iter().find_map(|root| {
        let list = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        std::iter::once(root.clone()).chain(library_paths(&list)).map(|l| l.join(GAME_FOLDER).join(ARCHIVE_NAME)).find(|p| p.is_file())
    })
}

/// The `"path" "<folder>"` lines of Steam's libraryfolders.vdf.
fn library_paths(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|l| l.trim().strip_prefix("\"path\"")?.trim().strip_prefix('"')?.strip_suffix('"'))
        .map(|p| PathBuf::from(p.replace("\\\\", "\\")))
        .collect()
}

/// Names of the rooms the developer saves are in; other rooms only get a number elsewhere.
/// Based on the area list in yutamago/ffx-atel-sharp (MIT, (c) 2026 Yutamago).
fn place(room: u32) -> &'static str {
    match room {
        49 | 63 => "Baaj Temple",
        64 | 71 => "Salvage Ship",
        19 | 60 | 67 | 70 => "Besaid",
        148 => "S.S. Liki",
        43 | 152 => "Kilika Port",
        18 => "Kilika Woods",
        65 | 96 => "Kilika Temple",
        237 => "S.S. Winno",
        72 | 88 | 104 | 123 | 250 | 267 => "Luca",
        59 | 95 | 115 | 171 => "Mi'ihen Highroad",
        92 | 93 | 119 | 128 | 131 => "Mushroom Rock Road",
        82 => "Djose",
        235 | 236 => "Moonflow",
        243 => "Guadosalam",
        140 | 162 | 263 => "Thunder Plains",
        110 | 183 | 221 | 329 => "Macalania Woods",
        54 | 192 | 215 => "Lake Macalania",
        80 | 106 | 153 => "Macalania Temple",
        129 | 130 | 136 | 137 => "Sanubia Desert",
        280 => "Home",
        194 | 211 | 255 | 374 => "Airship",
        182 | 226 => "Bevelle",
        198 | 209 => "Via Purifico",
        208 => "Highbridge",
        223 | 279 => "Calm Lands",
        307 => "Monster Arena",
        290 => "Remiem Temple",
        56 | 266 => "Cavern of the Stolen Fayth",
        244 | 259 | 272 | 285 => "Mt. Gagazet",
        313 | 314 | 363 => "Zanarkand Ruins",
        222 | 316 | 318 | 320 => "Zanarkand Dome",
        203 | 322 | 327 => "Inside Sin",
        _ => "another place",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn save(raw: &[u8]) -> Save {
        Save::from_bytes(&raw[..SAVE_LEN]).unwrap()
    }

    /// Story 583, in Luca.
    fn later() -> Save {
        save(include_bytes!("../tests/fixtures/ffx_012"))
    }

    /// The start of the game.
    fn early() -> Save {
        save(include_bytes!("../tests/fixtures/ffx_000.work"))
    }

    /// A stand-in for a developer save, with a different value in every byte that matters.
    fn chapter(story: u32) -> Chapter {
        let mut s = later();
        for b in s.buf[64..].iter_mut() {
            *b = b.wrapping_add(1);
        }
        s.set_uint(STORY, 2, story).unwrap();
        s.refresh_crc(true);
        Chapter::new(1, &s.buf).unwrap()
    }

    #[test]
    fn finds_the_chapter_a_save_is_at() {
        let at = |story: u32, room: u32, flag: u8| {
            let mut s = later();
            s.set_uint(STORY, 2, story).unwrap();
            s.set_uint(ROOM, 2, room).unwrap();
            s.buf[FLAGS.start + 500..][..10].fill(flag);
            s
        };
        let list: Vec<Chapter> = [(100, 5, 0), (200, 6, 0), (200, 7, 1), (200, 7, 2), (300, 7, 0)]
            .into_iter()
            .map(|(story, room, flag)| Chapter { number: 0, save: at(story, room, flag), goal: Goal::default() })
            .collect();
        let find = |story, room, flag| closest(&list, &at(story, room, flag));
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
        let (first, second) = (Chapter::new(1, &early().buf).unwrap(), Chapter::new(2, &later().buf).unwrap());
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
        let c = Chapter::new(29, &later().buf).unwrap();
        assert_eq!((c.place(), c.story()), ("Luca", 583));
        let mut s = early();
        c.apply(&mut s);
        assert_eq!((current_place(&s), story(&s)), ("Luca", 583));
        for ch in 0..CHARACTER_COUNT {
            assert_eq!(s.buf[activation(ch)], c.save.buf[activation(ch)]);
        }
        // Affection, play time, settings, gil, sphere grid, items, equipment, stats, names.
        let mut kept = vec![108..220, 252..256, 15692..15696, 15752..15756, 8748..15692, 16140..17612, 17628..22072, 25484..25844];
        kept.extend((0..CHARACTER_COUNT).map(|c| activation(c) + 1..activation(c) + CHAR_BLOCK_STRIDE.min(140)));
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
    fn loads_from_an_archive_or_a_folder_and_finds_the_game() {
        let steam = std::env::temp_dir().join(format!("ffx-chapter-{}", std::process::id()));
        let library = steam.join("library two");
        let data = library.join(GAME_FOLDER);
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(steam.join("steamapps")).unwrap();
        assert_eq!(find_in(&[steam.clone()]), None);
        let files: Vec<_> = (1..=CHAPTER_COUNT).map(|n| (format!("{FOLDER}{n}"), later().buf)).collect();
        std::fs::write(data.join(ARCHIVE_NAME), crate::vbf::tests::build(&files)).unwrap();
        std::fs::write(steam.join("steamapps/libraryfolders.vdf"), format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n", library.display())).unwrap();
        let found = find_in(&[steam.clone()]).unwrap();
        let chapters = load(&found).unwrap();
        assert_eq!((chapters.len(), chapters[109].number, chapters[109].story()), (110, 110, 583));

        let folder = steam.join("loose");
        std::fs::create_dir(&folder).unwrap();
        assert!(load(&folder).is_err());
        for n in 1..=CHAPTER_COUNT {
            std::fs::write(folder.join(n.to_string()), later().buf).unwrap();
        }
        assert_eq!(load(&folder).unwrap().len(), 110);
        std::fs::write(folder.join("5"), &later().buf[1..]).unwrap();
        assert!(load(&folder).is_err());
        std::fs::remove_dir_all(&steam).unwrap();
    }

    #[test]
    fn windows_library_paths_are_unescaped() {
        assert_eq!(library_paths("\t\"path\"\t\t\"D:\\\\Games\\\\Steam\"\n\"label\" \"\""), [PathBuf::from("D:\\Games\\Steam")]);
    }
}
