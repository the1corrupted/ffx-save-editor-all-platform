//! Blitzball: players, teams, league, tournament and prizes, ported from the Java Blitzball dialog.
//!
//! The Java editor wrote each field on its own. The functions here also keep the states real saves
//! never show from coming up: a player on two teams, a team size that differs from its roster, a
//! technique in a slot that isn't open, a tournament won by a team that wasn't in the match. They
//! only act on what is being edited, so whatever a save already holds is left alone.
//!
//! What was checked against real saves, and what comes from the Java source alone, is listed in
//! `docs/DEVELOPMENT.md` under "Blitzball".

use crate::save::Save;
use crate::bits::FlagState;
use crate::chapter;
use crate::misc_flags::JECHT_SHOT_CHALLENGE;
use crate::tables::{BLITZ_PLAYERS, BLITZ_TEAMS, BLITZ_TECHNIQUES};
use crate::translate::{tr, trn};
use std::ops::Range;

type R = Result<(), String>;

pub const PLAYERS: usize = 60;
/// A roster place with nobody in it. The Java list called it "Noname1".
pub const EMPTY: u8 = 60;
pub const TIDUS: usize = 0;
pub const WAKKA: usize = 1;

/// Teams by the number the save uses for them.
pub const TEAMS: [&str; 6] = {
    let mut names = [""; 6];
    let mut i = 0;
    while i < BLITZ_TEAMS.len() {
        let team = &BLITZ_TEAMS[i];
        if team.code[0] != UNDECIDED {
            names[team.code[0] as usize] = team.name;
        }
        i += 1;
    }
    names
};
pub const AUROCHS: usize = 5;
pub const ROSTER: usize = 8;
/// Six players are on the field; places 7 and 8 are the bench.
const ON_FIELD: usize = 6;
pub const POSITIONS: [&str; ROSTER] = ["Left forward", "Right forward", "Midfielder", "Left defense", "Right defense", "Goalkeeper", "Bench 1", "Bench 2"];

pub const TECHS: usize = 60;
pub const JECHT_SHOT: usize = 1;
pub const TECH_SLOTS: usize = 5;
/// The level at which each technique slot opens. The first two hold for every player in the saves
/// checked; the others come from a published guide.
pub const SLOT_LEVELS: [u32; TECH_SLOTS] = [3, 7, 12, 20, 30];

pub const TEAM_SIZE: usize = 3252;
/// Techniques 1 to 30 and 31 to 60, 4 bytes for each player.
pub(crate) const KNOWN: [usize; 2] = [4652, 4892];
pub(crate) const FOUND: [usize; 2] = [6732, 6972];
/// The size of `KNOWN` and of `FOUND`.
pub(crate) const TECH_BYTES: usize = 2 * 4 * PLAYERS;
const EQUIPPED: usize = 5266;
pub const SLOTS: usize = 5566;
const ROSTERS: usize = 5702;
/// Total games won, over every league and tournament.
pub const GAMES_WON: usize = 6034;
/// Follows from the total games won (Java action 52, on every Apply).
pub const RANK: usize = 5973;
pub const LEAGUE_ROUND: usize = 5810;
/// The league's six teams in order. All 0 in a save where no league has started.
pub(crate) const LEAGUE_TEAMS: usize = 5778;
pub const TOURNAMENT_STATUS: usize = 5855;
const BRACKET: usize = 5784;
/// Six places, then the winners.
pub(crate) const BRACKET_LEN: usize = 14;
/// Lines drawn on the bracket for matches already won.
pub(crate) const MARKERS: usize = 5958;
pub(crate) const MARKERS_LEN: usize = 14;

/// A number kept for each player or each team.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    pub label: &'static str,
    offset: usize,
    pub size: usize,
    pub max: u32,
}

const fn stat(label: &'static str, offset: usize, size: usize, max: u32) -> Stat {
    Stat { label, offset, size, max }
}

pub const LEVEL: Stat = stat("Level", 5626, 1, 99);
pub const EXPERIENCE: Stat = stat("Experience", 6036, 2, 9999);
pub const CONTRACT: Stat = stat("Contract (games left)", 5974, 1, 255);
pub const SALARY: Stat = stat("Salary per game", 6596, 2, 65535);
pub const LEAGUE_GOALS: Stat = stat("League goals", 6356, 2, 65535);
pub const TOURNAMENT_GOALS: Stat = stat("Tournament goals", 6476, 2, 65535);
/// A league is ten games.
pub const WINS: Stat = stat("Won", 5798, 1, 10);
pub const LOSSES: Stat = stat("Lost", 5804, 1, 10);

/// The contract of a player who is never up for renewal: Tidus, and Wakka until he can be signed.
pub const NO_LIMIT: u8 = 255;
/// Games a player gets when signed without a contract. The editor's choice; edit it afterwards.
const NEW_CONTRACT: u32 = 10;

impl Stat {
    pub fn offset(&self, i: usize) -> usize {
        self.offset + self.size * i
    }

    pub fn read(&self, s: &Save, i: usize) -> u32 {
        s.uint(self.offset(i), self.size).unwrap_or(0)
    }

    pub fn write(&self, s: &mut Save, i: usize, v: u32) -> R {
        s.set_uint(self.offset(i), self.size, v.min(self.max))
    }
}

/// Prizes, two bytes each: label and offset.
pub const PRIZES: [(&str, usize); 8] = [
    ("League, 1st place", 6716),
    ("League, 2nd place", 6718),
    ("League, 3rd place", 6720),
    ("League, top scorer", 6728),
    ("Tournament, 1st place", 6722),
    ("Tournament, 2nd place", 6724),
    ("Tournament, 3rd place", 6726),
    ("Tournament, top scorer", 6730),
];

/// Whether a prize code is an item, technique or overdrive. The Java list goes on with formations,
/// team names and blanks, which are texts next to the prizes in the game's files, and with a second
/// set of codes for the reels (287 to 289) that nothing confirms.
pub fn is_prize(code: u16) -> bool {
    matches!(code, 0..=0xA0 | 0xBB..=0xBD) && !matches!(code, 0x41 | 0x45 | 0x55 | 0x60)
}

fn byte(s: &Save, off: usize) -> u8 {
    s.u8(off).unwrap_or(0)
}

pub fn player_name(p: usize) -> &'static str {
    match p {
        0..PLAYERS => tr(BLITZ_PLAYERS[p].name),
        _ => tr("Empty"),
    }
}

/// `tech` runs from 1 to 60.
pub fn tech_name(tech: usize) -> &'static str {
    BLITZ_TECHNIQUES.get(tech).map_or(tr("Unknown"), |e| tr(e.name))
}

/// The story still plays the Luca tournament with the teams as they are in the save.
pub fn before_story_tournament(s: &Save) -> bool {
    chapter::story(s) < chapter::AFTER_TOURNAMENT
}

// ------------------------------------------------------------------ techniques

fn tech_bit(base: [usize; 2], p: usize, tech: usize) -> (usize, usize) {
    // Bits 1 to 30 of each 4 bytes; bits 0 and 31 are not techniques.
    let i = tech - 1;
    (base[i / 30] + 4 * p, i % 30 + 1)
}

/// Offset and bit of a "technique known" (or, with `found`, "tech find") flag.
pub fn tech_flag(p: usize, tech: usize, found: bool) -> (usize, usize) {
    tech_bit(if found { FOUND } else { KNOWN }, p, tech)
}

pub fn knows(s: &Save, p: usize, tech: usize) -> bool {
    let (o, b) = tech_flag(p, tech, false);
    s.bit(o, b).unwrap_or(false)
}

pub fn found(s: &Save, p: usize, tech: usize) -> bool {
    let (o, b) = tech_flag(p, tech, true);
    s.bit(o, b).unwrap_or(false)
}

pub fn set_found(s: &mut Save, p: usize, tech: usize, on: bool) -> R {
    let (o, b) = tech_flag(p, tech, true);
    s.set_bit(o, b, on)
}

/// Learn or forget a technique. A forgotten one is also taken off.
pub fn set_known(s: &mut Save, p: usize, tech: usize, on: bool) -> R {
    let (o, b) = tech_flag(p, tech, false);
    s.set_bit(o, b, on)?;
    if !on {
        for slot in 0..TECH_SLOTS {
            if equipped(s, p, slot) as usize == tech {
                s.set(equipped_offset(p, slot), &[0])?;
            }
        }
    }
    Ok(())
}

pub fn equipped_offset(p: usize, slot: usize) -> usize {
    EQUIPPED + TECH_SLOTS * p + slot
}

/// The technique in a slot, 0 for none.
pub fn equipped(s: &Save, p: usize, slot: usize) -> u8 {
    byte(s, equipped_offset(p, slot))
}

pub fn slots(s: &Save, p: usize) -> usize {
    byte(s, SLOTS + p) as usize
}

pub fn slots_at(level: u32) -> usize {
    SLOT_LEVELS.iter().filter(|&&l| level >= l).count()
}

/// Put a technique (0 for none) in an open slot. One the player doesn't know yet is learned, and
/// one that sits in another slot moves.
pub fn equip(s: &mut Save, p: usize, slot: usize, tech: u8) -> R {
    if slot >= slots(s, p) {
        return Err(tr!("{who} has no technique slot {slot}", who = player_name(p), slot = slot + 1));
    }
    if tech as usize > TECHS {
        return Err(format!("there is no technique {tech}"));
    }
    if tech != 0 {
        let old = equipped(s, p, slot);
        for other in (0..TECH_SLOTS).filter(|&o| o != slot) {
            if equipped(s, p, other) == tech {
                s.set(equipped_offset(p, other), &[old])?;
            }
        }
        if !knows(s, p, tech as usize) {
            set_known(s, p, tech as usize, true)?;
        }
    }
    s.set(equipped_offset(p, slot), &[tech])
}

/// Players whose number of open slots isn't the one their level gives. No real save has any.
pub fn wrong_slots(s: &Save) -> Vec<usize> {
    (0..PLAYERS).filter(|&p| slots(s, p) != slots_at(LEVEL.read(s, p))).collect()
}

/// Open the slots that go with each player's level, and close the others.
pub fn fix_slots(s: &mut Save) -> R {
    for p in wrong_slots(s) {
        open_slots(s, p)?;
    }
    Ok(())
}

/// A technique stays in a slot that closes, as in the game: Tidus starts with Sphere Shot in a slot
/// that opens at level 3.
fn open_slots(s: &mut Save, p: usize) -> R {
    s.set(SLOTS + p, &[slots_at(LEVEL.read(s, p)) as u8])
}

/// Set a level, with the technique slots that go with it. The experience needed for each level isn't
/// known, so experience stays as it is.
pub fn set_level(s: &mut Save, p: usize, level: u32) -> R {
    let level = level.clamp(1, LEVEL.max);
    LEVEL.write(s, p, level)?;
    open_slots(s, p)
}

/// Whether a player can have a technique: the Jecht Shots are Tidus's and Aurochs Spirit is
/// Wakka's (Java actions 3 and 49).
pub fn can_learn(p: usize, tech: usize) -> bool {
    match tech {
        1 | 2 => p == TIDUS,
        60 => p == WAKKA,
        _ => (1..=TECHS).contains(&tech),
    }
}

/// Whether Tidus knows the Jecht Shot though the story says he never won the challenge for it. No real save has this.
pub fn jecht_shot_unearned(s: &Save) -> bool {
    knows(s, TIDUS, JECHT_SHOT) && JECHT_SHOT_CHALLENGE.state(s) != Ok(FlagState::On)
}

/// Turn on the story flag that goes with the Jecht Shot.
pub fn win_jecht_shot_challenge(s: &mut Save) -> R {
    JECHT_SHOT_CHALLENGE.write(s, true).map(drop)
}

/// Whether there is a Tech Find for a technique: not for the Jecht Shots and Aurochs Spirit.
pub fn can_find(tech: usize) -> bool {
    (3..TECHS).contains(&tech)
}

/// What a technique is for. The game doesn't sort them, so this is only to find them more easily.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TechKind {
    Shot,
    Pass,
    Tackle,
    /// Against tackles and what they do.
    Defense,
    Special,
}

impl TechKind {
    pub const ALL: [TechKind; 5] = [TechKind::Shot, TechKind::Pass, TechKind::Tackle, TechKind::Defense, TechKind::Special];

    pub fn of(tech: usize) -> TechKind {
        match tech {
            1..=13 | 23..=25 => TechKind::Shot,
            14..=22 => TechKind::Pass,
            26..=37 => TechKind::Tackle,
            38..=47 | 50 => TechKind::Defense,
            _ => TechKind::Special,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TechKind::Shot => tr("Shots"),
            TechKind::Pass => tr("Passes"),
            TechKind::Tackle => tr("Tackles"),
            TechKind::Defense => tr("Defense"),
            TechKind::Special => tr("Special"),
        }
    }
}

/// Whether a player's learned techniques or Tech Finds differ from `from`.
pub fn techs_differ(s: &Save, from: &Save, p: usize) -> bool {
    (1..=TECHS).any(|t| knows(s, p, t) != knows(from, p, t) || found(s, p, t) != found(from, p, t))
}

/// Put a player's learned techniques and Tech Finds back to how `from` has them. A slot that this empties,
/// or that lost its technique when that was forgotten, gets the one it had in `from`.
pub fn restore_techs(s: &mut Save, from: &Save, p: usize) -> R {
    let was = s.clone();
    for t in 1..=TECHS {
        set_known(s, p, t, knows(from, p, t))?;
        set_found(s, p, t, found(from, p, t))?;
    }
    for slot in 0..TECH_SLOTS {
        let (now, old) = (equipped(s, p, slot), equipped(from, p, slot));
        if now != 0 || old == 0 {
            continue;
        }
        let emptied = equipped(&was, p, slot) != 0 || !knows(&was, p, old as usize);
        let elsewhere = (0..TECH_SLOTS).any(|o| equipped(s, p, o) == old);
        if emptied && !elsewhere {
            s.set(equipped_offset(p, slot), &[old])?;
        }
    }
    Ok(())
}

/// Java action 3 (one player) and 49 (all).
pub fn learn_all(s: &mut Save, players: Range<usize>) -> R {
    for p in players {
        for t in (1..=TECHS).filter(|&t| can_learn(p, t)) {
            set_known(s, p, t, true)?;
        }
    }
    Ok(())
}

/// Java action 51 (one player) and 50 (all): every tech find but the Jecht Shots and Aurochs Spirit.
pub fn find_all(s: &mut Save, players: Range<usize>) -> R {
    for p in players {
        for t in (1..=TECHS).filter(|&t| can_find(t)) {
            set_found(s, p, t, true)?;
        }
    }
    Ok(())
}

/// Java action 48: level 99, 9999 experience and every technique slot.
pub fn max_levels(s: &mut Save, players: Range<usize>) -> R {
    for p in players {
        set_level(s, p, LEVEL.max)?;
        EXPERIENCE.write(s, p, EXPERIENCE.max)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ teams

pub fn member_offset(team: usize, place: usize) -> usize {
    ROSTERS + ROSTER * team + place
}

pub fn member(s: &Save, team: usize, place: usize) -> u8 {
    byte(s, member_offset(team, place))
}

fn roster(s: &Save, team: usize) -> Vec<u8> {
    (0..ROSTER).map(|i| member(s, team, i)).filter(|&p| p != EMPTY).collect()
}

/// Players on a team, by its roster.
pub fn team_len(s: &Save, team: usize) -> usize {
    roster(s, team).len()
}

/// The team and place of a player, or `None` for a free agent.
fn place_of(s: &Save, p: usize) -> Option<(usize, usize)> {
    (0..TEAMS.len()).flat_map(|t| (0..ROSTER).map(move |i| (t, i))).find(|&(t, i)| member(s, t, i) as usize == p)
}

pub fn team_of(s: &Save, p: usize) -> Option<usize> {
    place_of(s, p).map(|(t, _)| t)
}

/// Why a player can't take a place, or `None` if they can. A place past the end of the roster means
/// the next free one.
pub fn blocked(s: &Save, team: usize, place: usize, p: usize) -> Option<&'static str> {
    let len = team_len(s, team);
    let from = place_of(s, p);
    if from.is_some_and(|(t, _)| t == team) {
        return (place >= len).then_some(tr("Already on this team."));
    }
    let here = (place < len).then(|| member(s, team, place) as usize);
    let star = |p: usize| p == TIDUS || p == WAKKA;
    if star(p) && team != AUROCHS {
        return Some(tr("Tidus and Wakka only play for the Besaid Aurochs."));
    }
    if here == Some(TIDUS) {
        return Some(tr("Tidus can't leave the Besaid Aurochs."));
    }
    if here == Some(WAKKA) && from.is_some() {
        return Some(tr("This would send Wakka to another team."));
    }
    if place >= len && from.is_some_and(|(t, _)| team_len(s, t) <= ON_FIELD) {
        return Some(tr("Their team would have fewer than six players. Swap them with someone instead."));
    }
    None
}

/// Give a place to a player. The one who had it goes where the new player came from: to the other
/// place or team, or off as a free agent.
pub fn sign(s: &mut Save, team: usize, place: usize, p: usize) -> R {
    if p >= PLAYERS || team >= TEAMS.len() || place >= ROSTER {
        return Err("no such player or place".into());
    }
    if let Some(why) = blocked(s, team, place, p) {
        return Err(why.into());
    }
    let from = place_of(s, p);
    let mut new = roster(s, team);
    let old = new.get(place).copied();
    if old == Some(p as u8) {
        return Ok(());
    }
    match old {
        Some(_) => new[place] = p as u8,
        None => new.push(p as u8),
    }
    match from {
        Some((t, i)) if t == team => new[i] = old.unwrap_or(EMPTY),
        Some((t, _)) => {
            let mut other = roster(s, t);
            let i = other.iter().position(|&o| o as usize == p).unwrap_or(0);
            match old {
                Some(o) => other[i] = o,
                None => {
                    other.remove(i);
                }
            }
            set_roster(s, t, &other)?;
        }
        None => {
            if let Some(o) = old {
                end_contract(s, o as usize)?;
            }
            if CONTRACT.read(s, p) == 0 {
                let games = if p == TIDUS { NO_LIMIT as u32 } else { NEW_CONTRACT };
                CONTRACT.write(s, p, games)?;
            }
        }
    }
    set_roster(s, team, &new)
}

/// Why a player can't be let go, or `None` if they can. A team keeps at least six, and Tidus is the
/// one player the game never lets go.
pub fn release_blocked(s: &Save, team: usize, place: usize) -> Option<&'static str> {
    if member(s, team, place) as usize == TIDUS {
        return Some(tr("Tidus can't leave the Besaid Aurochs."));
    }
    (team_len(s, team) <= ON_FIELD).then_some(tr("A team needs six players. Pick a replacement instead."))
}

/// Let a player go.
pub fn release(s: &mut Save, team: usize, place: usize) -> R {
    if let Some(why) = release_blocked(s, team, place) {
        return Err(why.into());
    }
    let mut new = roster(s, team);
    if place >= new.len() {
        return Ok(());
    }
    let p = new.remove(place);
    end_contract(s, p as usize)?;
    set_roster(s, team, &new)
}

/// Free agents have no games left. Tidus and Wakka have no limit while the story keeps them off the
/// team, and that stays as it is.
fn end_contract(s: &mut Save, p: usize) -> R {
    if p >= PLAYERS || unlimited(s, p) {
        return Ok(());
    }
    CONTRACT.write(s, p, 0)
}

/// Tidus or Wakka without a limit on their contract.
pub fn unlimited(s: &Save, p: usize) -> bool {
    (p == TIDUS || p == WAKKA) && CONTRACT.read(s, p) == NO_LIMIT as u32
}

fn set_roster(s: &mut Save, team: usize, players: &[u8]) -> R {
    let mut full = [EMPTY; ROSTER];
    full[..players.len()].copy_from_slice(players);
    s.set(member_offset(team, 0), &full)?;
    s.set(TEAM_SIZE + team, &[players.len() as u8])
}

// ------------------------------------------------------------------ league

pub fn games_won(s: &Save) -> u32 {
    s.uint(GAMES_WON, 2).unwrap_or(0)
}

pub fn set_games_won(s: &mut Save, n: u32) -> R {
    s.set_uint(GAMES_WON, 2, n.min(65535))?;
    let rank = match n {
        40.. => 9,
        35.. => 8,
        25.. => 7,
        15.. => 6,
        5.. => 5,
        _ => 4,
    };
    s.set(RANK, &[rank])
}

fn six_teams(s: &Save, off: usize) -> bool {
    let mut t = s.get(off, 6).map(<[u8]>::to_vec).unwrap_or_default();
    t.sort_unstable();
    t == [0, 1, 2, 3, 4, 5]
}

/// The save holds a league's line-up, so its rounds have matches to go with them.
pub fn league_started(s: &Save) -> bool {
    six_teams(s, LEAGUE_TEAMS)
}

// ------------------------------------------------------------------ tournament

/// "Undecided" in a bracket place.
pub const UNDECIDED: u8 = 29;

/// The matches that have a winner to pick, in the order they are played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// Teams 2 and 3.
    First,
    /// Teams 5 and 6.
    Second,
    /// Team 1 against the winner of 2 and 3.
    Third,
    /// Team 4 against the winner of 5 and 6.
    Fourth,
    /// The losers of the third and fourth match.
    Consolation,
    Final,
}

impl Match {
    pub const ALL: [Match; 6] = [Match::First, Match::Second, Match::Third, Match::Fourth, Match::Consolation, Match::Final];

    pub fn offset(self) -> usize {
        BRACKET
            + match self {
                Match::First => 6,
                Match::Second => 7,
                Match::Third => 8,
                Match::Fourth => 9,
                Match::Consolation => 12,
                Match::Final => 13,
            }
    }

    /// 1 to 3.
    pub fn round(self) -> u8 {
        match self {
            Match::First | Match::Second => 1,
            Match::Third | Match::Fourth => 2,
            Match::Consolation | Match::Final => 3,
        }
    }

    pub fn winner(self, s: &Save) -> u8 {
        byte(s, self.offset())
    }

    /// The two teams playing, `UNDECIDED` where that isn't settled.
    pub fn teams(self, s: &Save) -> [u8; 2] {
        let team = |i: usize| byte(s, bracket_offset(i));
        match self {
            Match::First => [team(1), team(2)],
            Match::Second => [team(4), team(5)],
            Match::Third => [team(0), Match::First.winner(s)],
            Match::Fourth => [team(3), Match::Second.winner(s)],
            Match::Consolation => [Match::Third.loser(s), Match::Fourth.loser(s)],
            Match::Final => [Match::Third.winner(s), Match::Fourth.winner(s)],
        }
    }

    fn loser(self, s: &Save) -> u8 {
        let (w, [a, b]) = (self.winner(s), self.teams(s));
        match w {
            _ if w == UNDECIDED => UNDECIDED,
            _ if w == a => b,
            _ if w == b => a,
            _ => UNDECIDED,
        }
    }
}

pub fn bracket_offset(place: usize) -> usize {
    BRACKET + place
}

/// The save holds six different teams in the bracket. Before the first tournament it holds none.
pub fn has_bracket(s: &Save) -> bool {
    six_teams(s, BRACKET)
}

/// Fill in six teams, for a save that never had a tournament. The Aurochs start in the first match.
pub fn new_bracket(s: &mut Save) -> R {
    s.set(BRACKET, &[0, AUROCHS as u8, 1, 2, 3, 4])?;
    settle(s, 1)
}

/// The round being played, 1 to 3, or `None` between tournaments.
pub fn round(s: &Save) -> Option<u8> {
    round_of(byte(s, TOURNAMENT_STATUS))
}

fn round_of(status: u8) -> Option<u8> {
    (20..=22).contains(&status).then(|| status - 19)
}

/// Put a team in a bracket place, swapping it with the team that was there. Matches that no longer
/// have their winner in them become undecided.
pub fn set_bracket_team(s: &mut Save, place: usize, team: u8) -> R {
    if !has_bracket(s) || place >= 6 {
        return Err(tr("this save has no tournament bracket yet").into());
    }
    let Some(from) = (0..6).find(|&i| byte(s, bracket_offset(i)) == team) else {
        return Err(format!("there is no team {team}"));
    };
    let old = byte(s, bracket_offset(place));
    s.set(bracket_offset(from), &[old])?;
    s.set(bracket_offset(place), &[team])?;
    settle(s, 4)
}

/// Whether a match can have a winner now: both teams are known, and a running tournament has moved
/// past its round.
pub fn can_decide(s: &Save, m: Match) -> bool {
    has_bracket(s) && !m.teams(s).contains(&UNDECIDED) && round(s).is_none_or(|r| m.round() < r)
}

pub fn set_winner(s: &mut Save, m: Match, team: u8) -> R {
    if !can_decide(s, m) {
        return Err(tr("this match hasn't been played yet").into());
    }
    // A running tournament needs the results of the rounds before it.
    if !m.teams(s).contains(&team) && !(team == UNDECIDED && round(s).is_none()) {
        return Err(tr("that team isn't in this match").into());
    }
    s.set(m.offset(), &[team])?;
    settle(s, 4)
}

/// Why the tournament can't be put in a state, or `None` if it can.
pub fn status_blocked(s: &Save, status: u8) -> Option<&'static str> {
    let before = round_of(status)?;
    if !has_bracket(s) {
        return Some(tr("Set up a bracket first."));
    }
    let open = Match::ALL.into_iter().any(|m| m.round() < before && (m.winner(s) == UNDECIDED || !m.teams(s).contains(&m.winner(s))));
    open.then_some(tr("Pick the winners of the earlier rounds first."))
}

/// Set the tournament's state. Going to a round clears the results from that round on.
pub fn set_status(s: &mut Save, status: u8) -> R {
    if let Some(why) = status_blocked(s, status) {
        return Err(why.into());
    }
    s.set(TOURNAMENT_STATUS, &[status])?;
    match round(s) {
        Some(r) => settle(s, r),
        None => Ok(()),
    }
}

/// Java action 52: back to round 1 with the same teams, no winners and no tournament goals.
pub fn reset_tournament(s: &mut Save) -> R {
    set_status(s, 20)?;
    s.set(TOURNAMENT_GOALS.offset(0), &[0; 2 * PLAYERS])
}

/// Make the winners agree with the teams, clear those from round `from` on, and refresh the teams of
/// the consolation match and the bracket's markers.
fn settle(s: &mut Save, from: u8) -> R {
    for m in Match::ALL {
        let teams = m.teams(s);
        if m.round() >= from || teams.contains(&UNDECIDED) || !teams.contains(&m.winner(s)) {
            s.set(m.offset(), &[UNDECIDED])?;
        }
        if m == Match::Fourth {
            let losers = Match::Consolation.teams(s);
            s.set(BRACKET + 10, &losers)?;
        }
    }
    let won = |s: &Save, m: Match, team: u8| (team != UNDECIDED && m.winner(s) == team) as u8;
    let [t1, t2, t3, t4, t5, t6] = [0, 1, 2, 3, 4, 5].map(|i| byte(s, bracket_offset(i)));
    let (a, b) = (Match::First.winner(s), Match::Second.winner(s));
    let (c, d) = (Match::Third.winner(s), Match::Fourth.winner(s));
    let marks = [
        won(s, Match::First, t3),
        won(s, Match::First, t2),
        won(s, Match::Third, t1),
        won(s, Match::Third, a),
        won(s, Match::Final, c),
        won(s, Match::Second, t6),
        won(s, Match::Second, t5),
        won(s, Match::Fourth, t4),
        won(s, Match::Fourth, b),
        won(s, Match::Final, d),
    ];
    s.set(MARKERS, &marks)?;
    // The last four aren't understood. Like Java, clear them while a tournament is on.
    if round(s).is_some() {
        s.set(MARKERS + marks.len(), &[0; 4])?;
    }
    Ok(())
}

// ------------------------------------------------------------------ whole save

/// Java action 29, "Import Blitzball Players": team sizes, techniques, slots, levels, rosters,
/// contracts, experience, goals, salaries and tech finds. League and tournament standings, prizes
/// and the total games won stay.
pub fn import_players(s: &mut Save, from: &Save) -> R {
    let stats = [CONTRACT, LEVEL, EXPERIENCE, LEAGUE_GOALS, TOURNAMENT_GOALS, SALARY].map(|stat| (stat.offset, stat.size * PLAYERS));
    let others = [
        (TEAM_SIZE, TEAMS.len()),
        (KNOWN[0], TECH_BYTES),
        (EQUIPPED, TECH_SLOTS * PLAYERS),
        (SLOTS, PLAYERS),
        (ROSTERS, ROSTER * TEAMS.len()),
        (FOUND[0], TECH_BYTES),
    ];
    for (start, len) in others.into_iter().chain(stats) {
        s.set(start, from.get(start, len)?)?;
    }
    Ok(())
}

/// States no real save shows, in words. They are only pointed out, never changed by themselves.
pub fn problems(s: &Save) -> Vec<String> {
    let mut out = vec![];
    let mut on = [0u8; PLAYERS];
    for (t, name) in TEAMS.iter().enumerate() {
        let name = tr(name);
        let r = roster(s, t);
        let size = byte(s, TEAM_SIZE + t);
        if size as usize != r.len() {
            out.push(tr!("{team}: the save says {size} players, but the roster has {n}. Changing the roster fixes this.", team = name, size, n = r.len()));
        }
        if (0..r.len()).any(|i| member(s, t, i) == EMPTY) {
            out.push(tr!("{team}: there is a gap in the roster.", team = name));
        }
        for p in r {
            match on.get_mut(p as usize) {
                Some(n) => *n += 1,
                None => out.push(tr!("{team}: player {n} doesn't exist.", team = name, n = p)),
            }
        }
    }
    for (p, &n) in on.iter().enumerate() {
        let name = player_name(p);
        if n > 1 {
            out.push(trn!(n, "{who} is in {n} roster places.", "{who} is in {n} roster places.", who = name, n));
        }
        if n == 0 && !unlimited(s, p) && CONTRACT.read(s, p) > 0 {
            out.push(tr!("{who} has a contract but no team.", who = name));
        }
        for slot in 0..TECH_SLOTS {
            let t = equipped(s, p, slot) as usize;
            if t > TECHS {
                out.push(tr!("{who} has an unknown technique ({n}) equipped.", who = name, n = t));
            } else if t > 0 && !knows(s, p, t) {
                out.push(tr!("{who} has {technique} equipped without knowing it.", who = name, technique = tech_name(t)));
            }
        }
    }
    if let Some(why) = round(s).and_then(|r| status_blocked(s, r + 19)) {
        out.push(tr!("Tournament: a round is being played, but the bracket doesn't fit it. {why}", why));
    }
    out
}

#[cfg(test)]
#[path = "../tests/unit/blitzball.rs"]
mod tests;
