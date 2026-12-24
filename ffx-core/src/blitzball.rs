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
mod tests {
    /// The ranges Java copies.
    #[test]
    fn an_import_copies_every_byte_java_does() {
        let mut s = crate::fixtures::later();
        let other = Save { buf: s.buf.iter().map(|b| !b).collect() };
        let before = s.clone();
        import_players(&mut s, &other).unwrap();
        let ranges = [3252..3258, 4652..5132, 5266..5686, 5702..5750, 5974..6034, 6036..6156, 6356..6716, 6732..7212];
        assert_eq!(changed(&before, &s), ranges.into_iter().flatten().collect::<Vec<_>>());
    }

    #[test]
    fn techniques_are_sorted_by_name() {
        for t in 1..=TECHS {
            let name = tech_name(t);
            let want = match name.split(' ').find(|w| ["Shot", "Pass"].contains(w)).unwrap_or(name) {
                "Shot" => TechKind::Shot,
                "Pass" => TechKind::Pass,
                n if n.contains(" Tackle") => TechKind::Tackle,
                n if n.starts_with("Anti-") || n.starts_with("Tackle Slip") || n == "Elite Defense" => TechKind::Defense,
                _ => TechKind::Special,
            };
            assert_eq!(TechKind::of(t), want, "{name}");
        }
    }

    /// The flag comes on the ship and the technique in Luca, so the technique is never alone.
    #[test]
    fn the_jecht_shot_comes_with_its_story_flag() {
        assert_eq!((JECHT_SHOT_CHALLENGE.label, tech_name(JECHT_SHOT)), ("Jecht Shot Challenge Success", "Jecht Shot"));
        let states = states();
        assert!(states.iter().any(|s| knows(s, TIDUS, JECHT_SHOT)) && states.iter().any(|s| !knows(s, TIDUS, JECHT_SHOT)));
        for s in states {
            assert!(!jecht_shot_unearned(&s), "story {}", chapter::story(&s));
            let mut t = s.clone();
            set_known(&mut t, TIDUS, JECHT_SHOT, true).unwrap();
            // Either bit of the flag missing counts.
            for b in JECHT_SHOT_CHALLENGE.bits {
                let mut t = t.clone();
                b.write(&mut t, false).unwrap();
                assert!(jecht_shot_unearned(&t));
                let before = t.clone();
                win_jecht_shot_challenge(&mut t).unwrap();
                assert!(!jecht_shot_unearned(&t) && knows(&t, TIDUS, JECHT_SHOT));
                assert!(changed(&before, &t).iter().all(|i| JECHT_SHOT_CHALLENGE.bits.iter().any(|b| b.offset == *i)));
            }
        }
    }

    /// Forgetting an equipped technique takes it off; restoring puts it back, but not over a new pick.
    #[test]
    fn restoring_techniques_refills_their_slot() {
        let from = crate::fixtures::later();
        assert!(knows(&from, TIDUS, 1) && equipped(&from, TIDUS, 0) == 1);
        let mut s = from.clone();
        set_known(&mut s, TIDUS, 1, false).unwrap();
        set_found(&mut s, TIDUS, 5, true).unwrap();
        assert!(techs_differ(&s, &from, TIDUS) && !techs_differ(&s, &from, WAKKA));
        restore_techs(&mut s, &from, TIDUS).unwrap();
        assert!(s.buf == from.buf);

        // Sphere Shot, which he knew all along, was picked instead.
        set_known(&mut s, TIDUS, 1, false).unwrap();
        equip(&mut s, TIDUS, 0, 3).unwrap();
        restore_techs(&mut s, &from, TIDUS).unwrap();
        assert!(knows(&s, TIDUS, 1) && equipped(&s, TIDUS, 0) == 3);
        // A technique learned by equipping it goes, and the old one returns.
        let mut s = from.clone();
        equip(&mut s, TIDUS, 0, 23).unwrap();
        restore_techs(&mut s, &from, TIDUS).unwrap();
        assert!(s.buf == from.buf);
        // A slot emptied by hand stays empty.
        equip(&mut s, TIDUS, 0, 0).unwrap();
        learn_all(&mut s, TIDUS..TIDUS + 1).unwrap();
        restore_techs(&mut s, &from, TIDUS).unwrap();
        assert!(!techs_differ(&s, &from, TIDUS) && equipped(&s, TIDUS, 0) == 0);
    }

    use super::*;
    use crate::fixtures::{save, EARLY, LATER};

    /// The points of the chapter table, which hold the blitzball data of one whole playthrough,
    /// and the two real saves.
    fn states() -> Vec<Save> {
        let mut all = vec![save(EARLY), save(LATER)];
        for c in crate::chapter::all() {
            let mut s = save(EARLY);
            c.apply(&mut s);
            all.push(s);
        }
        all
    }

    fn finished() -> Save {
        let s = states().pop().unwrap();
        assert!(has_bracket(&s));
        s
    }

    /// Offsets whose bytes differ.
    fn changed(a: &Save, b: &Save) -> Vec<usize> {
        (0..a.buf.len()).filter(|&i| a.buf[i] != b.buf[i]).collect()
    }

    #[test]
    fn real_states_follow_the_rules() {
        for (i, s) in states().iter().enumerate() {
            assert_eq!(problems(s), Vec::<String>::new(), "state {i}");
            for p in 0..PLAYERS {
                assert_eq!(slots(s, p), slots_at(LEVEL.read(s, p)), "state {i} {}", player_name(p));
                assert_eq!(team_of(s, p).is_some() || p < 2, CONTRACT.read(s, p) > 0 || p < 2);
            }
        }
    }

    /// Writing back what is there changes nothing, in every state.
    #[test]
    fn same_values_change_nothing() {
        for (n, s) in states().iter().enumerate() {
            let mut t = s.clone();
            for p in 0..PLAYERS {
                for f in [LEVEL, EXPERIENCE, CONTRACT, SALARY, LEAGUE_GOALS, TOURNAMENT_GOALS] {
                    assert!(f.read(s, p) <= f.max);
                    f.write(&mut t, p, f.read(s, p)).unwrap();
                }
                set_level(&mut t, p, LEVEL.read(s, p)).unwrap();
                for slot in 0..slots(s, p) {
                    equip(&mut t, p, slot, equipped(s, p, slot)).unwrap();
                }
                for tech in 1..=TECHS {
                    set_known(&mut t, p, tech, knows(s, p, tech)).unwrap();
                    set_found(&mut t, p, tech, found(s, p, tech)).unwrap();
                }
            }
            for team in 0..TEAMS.len() {
                for i in 0..team_len(s, team) {
                    sign(&mut t, team, i, member(s, team, i) as usize).unwrap();
                }
                set_roster(&mut t, team, &roster(s, team)).unwrap();
            }
            set_games_won(&mut t, games_won(s)).unwrap();
            set_status(&mut t, byte(s, TOURNAMENT_STATUS)).unwrap();
            if has_bracket(s) {
                for m in Match::ALL {
                    set_winner(&mut t, m, m.winner(s)).unwrap();
                }
                for i in 0..6 {
                    set_bracket_team(&mut t, i, byte(s, bracket_offset(i))).unwrap();
                }
            }
            assert_eq!(changed(s, &t), Vec::<usize>::new(), "state {n}");
        }
    }

    /// Each number, slot, technique and prize changes its own bytes only, and saving changes only
    /// the editor's stamp and the checksum.
    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn edits_stay_in_their_bytes() {
        let mut seen = std::collections::HashSet::new();
        for s in states() {
            let mut t = s.clone();
            t.finalize(true);
            assert!(changed(&s, &t).iter().all(|i| (26..48).contains(i) || *i == 16384 || (25844..25846).contains(i)));
            if !seen.insert(s.buf[4652..7212].to_vec()) {
                continue;
            }
            let check = |own: Vec<Range<usize>>, edit: &dyn Fn(&mut Save) -> R| {
                let mut t = s.clone();
                edit(&mut t).unwrap();
                let c = changed(&s, &t);
                assert!(c.iter().all(|i| own.iter().any(|r| r.contains(i))), "{c:?} outside {own:?}");
                assert!(!c.is_empty(), "{own:?} not written");
            };
            for p in 0..PLAYERS {
                for f in [EXPERIENCE, CONTRACT, SALARY, LEAGUE_GOALS, TOURNAMENT_GOALS] {
                    let o = f.offset(p);
                    check(vec![o..o + f.size], &|t| f.write(t, p, (f.read(&s, p) + 1) % f.max));
                }
                let slots = vec![LEVEL.offset(p)..LEVEL.offset(p) + 1, SLOTS + p..SLOTS + p + 1, equipped_offset(p, 0)..equipped_offset(p + 1, 0)];
                check(slots, &|t| set_level(t, p, 50));
                for tech in 1..=TECHS {
                    let (o, b) = tech_flag(p, tech, true);
                    check(vec![o + b / 8..o + b / 8 + 1], &|t| set_found(t, p, tech, !found(&s, p, tech)));
                    let (o, b) = tech_flag(p, tech, false);
                    let own = vec![o + b / 8..o + b / 8 + 1, equipped_offset(p, 0)..equipped_offset(p + 1, 0)];
                    check(own, &|t| set_known(t, p, tech, !knows(&s, p, tech)));
                }
            }
            for team in 0..TEAMS.len() {
                for f in [WINS, LOSSES] {
                    check(vec![f.offset(team)..f.offset(team) + 1], &|t| f.write(t, team, 7));
                }
            }
            check(vec![RANK..RANK + 1, GAMES_WON..GAMES_WON + 2], &|t| set_games_won(t, 999));
        }
        assert_eq!(seen.len(), 11);
    }

    #[test]
    fn levels_open_and_close_slots() {
        let s = save(LATER);
        let mut t = s.clone();
        let p = 16; // Kulukan: level 7 with two techniques on
        set_level(&mut t, p, 5).unwrap();
        assert_eq!(slots(&t, p), 1);
        assert_eq!([0, 1].map(|i| equipped(&t, p, i)), [0, 1].map(|i| equipped(&s, p, i)), "both stay");
        assert_ne!(equipped(&t, p, 0), 0);
        assert!(equip(&mut t, p, 1, 3).is_err());
        // One that waits in a closed slot can't be on twice, and goes when it is forgotten.
        let waiting = equipped(&s, p, 1);
        let mut u = t.clone();
        equip(&mut u, p, 0, waiting).unwrap();
        assert_eq!([0, 1].map(|i| equipped(&u, p, i)), [waiting, equipped(&s, p, 0)]);
        let mut u = t.clone();
        set_known(&mut u, p, waiting as usize, false).unwrap();
        assert_eq!(equipped(&u, p, 1), 0);
        assert!(problems(&t).is_empty() && problems(&u).is_empty());
        // A save edited elsewhere may have more or fewer slots than the level gives.
        t.set(SLOTS + p, &[4]).unwrap();
        t.set(SLOTS, &[5]).unwrap();
        assert_eq!(wrong_slots(&t), [0, p]);
        fix_slots(&mut t).unwrap();
        assert_eq!((wrong_slots(&t), slots(&t, p)), (vec![], 1));
        set_level(&mut t, p, 99).unwrap();
        assert_eq!(slots(&t, p), 5);
        equip(&mut t, p, 4, 60).unwrap();
        assert!(knows(&t, p, 60));
        // The same technique can't be on twice: it moves.
        equip(&mut t, p, 0, 60).unwrap();
        assert_eq!((equipped(&t, p, 0), equipped(&t, p, 4)), (60, equipped(&s, p, 0)));
        set_known(&mut t, p, 60, false).unwrap();
        assert_eq!(equipped(&t, p, 0), 0);
        assert!(problems(&t).is_empty());
        let own = |i: &usize| {
            [LEVEL.offset(p), SLOTS + p].contains(i) || (equipped_offset(p, 0)..equipped_offset(p + 1, 0)).contains(i) || KNOWN.iter().any(|k| (k + 4 * p..k + 4 * p + 4).contains(i))
        };
        assert!(changed(&s, &t).iter().all(own), "only this player's bytes");
    }

    #[test]
    fn rosters_stay_whole() {
        let mut s = finished();
        let find = |n: &str| BLITZ_PLAYERS.iter().position(|e| e.name == n).unwrap();
        let (linna, bickson, keepa) = (find("Linna"), find("Bickson"), find("Keepa"));
        // The Aurochs are full. Linna takes Keepa's place, who becomes a free agent.
        let (_, place) = place_of(&s, keepa).unwrap();
        sign(&mut s, AUROCHS, place, linna).unwrap();
        assert_eq!((team_of(&s, keepa), CONTRACT.read(&s, keepa), CONTRACT.read(&s, linna)), (None, 0, 10));
        // Players of two teams swap and keep their contracts.
        let contracts = [linna, bickson].map(|p| CONTRACT.read(&s, p));
        sign(&mut s, AUROCHS, place, bickson).unwrap();
        assert_eq!((team_of(&s, linna), team_of(&s, bickson)), (Some(0), Some(AUROCHS)));
        assert_eq!([linna, bickson].map(|p| CONTRACT.read(&s, p)), contracts);
        // Two places of one team swap.
        sign(&mut s, AUROCHS, 0, bickson).unwrap();
        assert_eq!(member(&s, AUROCHS, place) as usize, TIDUS);
        // Letting someone go closes the gap, down to six.
        release(&mut s, AUROCHS, 1).unwrap();
        release(&mut s, AUROCHS, 1).unwrap();
        assert_eq!((byte(&s, TEAM_SIZE + AUROCHS), member(&s, AUROCHS, 6)), (6, EMPTY));
        assert!(release(&mut s, AUROCHS, 1).is_err());
        assert!(problems(&s).is_empty(), "{:?}", problems(&s));
        // Nobody leaves a team of six without a swap, and Tidus stays.
        assert!(sign(&mut s, AUROCHS, 7, linna).is_err());
        assert!(sign(&mut s, 0, 0, TIDUS).is_err());
        let tidus = place_of(&s, TIDUS).unwrap().1;
        assert!(sign(&mut s, AUROCHS, tidus, linna).is_err());
        assert!(sign(&mut s, AUROCHS, tidus, WAKKA).is_err());

        // Wakka comes and goes like any free agent, but not to another team.
        assert_eq!(CONTRACT.read(&s, WAKKA), 0);
        assert!(sign(&mut s, 0, 0, WAKKA).is_err());
        sign(&mut s, AUROCHS, 6, WAKKA).unwrap();
        assert_eq!((CONTRACT.read(&s, TIDUS), CONTRACT.read(&s, WAKKA)), (255, NEW_CONTRACT));
        let rival = member(&s, 0, 0) as usize;
        assert!(sign(&mut s, AUROCHS, 6, rival).is_err());
        assert!(release(&mut s, AUROCHS, tidus).is_err());
        release(&mut s, AUROCHS, 6).unwrap();
        assert_eq!((place_of(&s, WAKKA), CONTRACT.read(&s, WAKKA)), (None, 0));
        assert!(problems(&s).is_empty());

        // During the story's final Wakka plays for Tidus, who can take the place back.
        let mut s = save(LATER);
        assert_eq!((place_of(&s, TIDUS), place_of(&s, WAKKA)), (None, Some((AUROCHS, 2))));
        sign(&mut s, AUROCHS, 2, TIDUS).unwrap();
        assert_eq!((CONTRACT.read(&s, TIDUS), CONTRACT.read(&s, WAKKA)), (255, 255));
        assert!(problems(&s).is_empty());
    }

    /// Every player offered for every place of every team, in every state.
    #[test]
    fn no_signing_breaks_a_real_state() {
        let mut seen = std::collections::HashSet::new();
        for s in states() {
            if !seen.insert(s.buf[ROSTERS..ROSTERS + 48].to_vec()) {
                continue;
            }
            for team in 0..TEAMS.len() {
                for place in 0..ROSTER {
                    for p in 0..PLAYERS {
                        let mut t = s.clone();
                        let ok = sign(&mut t, team, place, p).is_ok();
                        assert_eq!(ok, blocked(&s, team, place, p).is_none());
                        assert_eq!(problems(&t), Vec::<String>::new());
                        assert!((0..6).all(|x| team_len(&t, x) >= 6));
                    }
                }
            }
        }
        assert!(seen.len() >= 4);
    }

    #[test]
    fn tournament_stays_consistent() {
        let s = finished();
        assert_eq!(Match::Consolation.teams(&s).to_vec(), s.get(BRACKET + 10, 2).unwrap());
        let mut t = s.clone();
        // A different winner of the first match undoes what followed from it.
        let [a, b] = Match::First.teams(&t);
        let other = if Match::First.winner(&t) == a { b } else { a };
        set_winner(&mut t, Match::First, other).unwrap();
        assert_eq!([Match::Third, Match::Final, Match::Consolation].map(|m| m.winner(&t)), [UNDECIDED; 3]);
        assert_eq!(status_blocked(&t, 21), None);
        assert!(status_blocked(&t, 22).is_some());
        assert!(set_winner(&mut t, Match::Final, 0).is_err());

        reset_tournament(&mut t).unwrap();
        assert_eq!(t.get(BRACKET, 6).unwrap(), s.get(BRACKET, 6).unwrap(), "the teams stay");
        assert!(Match::ALL.iter().all(|m| m.winner(&t) == UNDECIDED));
        assert_eq!(t.get(MARKERS, 14).unwrap(), [0; 14]);
        assert_eq!((0..PLAYERS).map(|p| TOURNAMENT_GOALS.read(&t, p)).sum::<u32>(), 0);
        assert!(!can_decide(&t, Match::First), "round 1 hasn't been played");
        assert!(problems(&t).is_empty());
        let allowed = |i: &usize| (BRACKET..BRACKET + 14).contains(i) || *i == TOURNAMENT_STATUS || (MARKERS..MARKERS + 14).contains(i) || (6476..6596).contains(i);
        assert!(changed(&s, &t).iter().all(allowed));

        // No bracket: nothing to edit until one is made.
        let mut e = save(EARLY);
        assert!(set_bracket_team(&mut e, 0, 3).is_err() && reset_tournament(&mut e).is_err());
        new_bracket(&mut e).unwrap();
        set_bracket_team(&mut e, 0, 5).unwrap();
        assert!(has_bracket(&e));
        reset_tournament(&mut e).unwrap();
        assert_eq!(round(&e), Some(1));
    }

    #[test]
    fn bulk_actions_match_java() {
        let s = save(LATER);
        let mut t = s.clone();
        learn_all(&mut t, 0..PLAYERS).unwrap();
        find_all(&mut t, 0..PLAYERS).unwrap();
        let word = |t: &Save, o: usize| t.uint(o, 4).unwrap();
        // Java's masks: F8 FF FF 7F and FE FF FF 3F, plus the two owners' own techniques.
        assert_eq!(word(&t, 4652), 0x7FFF_FFFE);
        assert_eq!(word(&t, 4652 + 4), 0x7FFF_FFF8);
        assert_eq!(word(&t, 4892 + 4), 0x7FFF_FFFE);
        assert_eq!(word(&t, 4892 + 8), 0x3FFF_FFFE);
        for p in 0..PLAYERS {
            assert_eq!((word(&t, 6732 + 4 * p), word(&t, 6972 + 4 * p)), (0x7FFF_FFF8, 0x3FFF_FFFE));
        }
        max_levels(&mut t, 0..PLAYERS).unwrap();
        assert_eq!(t.get(SLOTS, 120).unwrap(), [[5u8; 60], [99; 60]].concat());
        assert_eq!(t.get(6036, 2).unwrap(), 9999u16.to_le_bytes());
        assert!(problems(&t).is_empty());
        set_games_won(&mut t, 34).unwrap();
        assert_eq!((games_won(&t), byte(&t, RANK)), (34, 7));

        let mut u = save(EARLY);
        let before = u.clone();
        import_players(&mut u, &t).unwrap();
        assert_eq!(u.buf[4652..5132], t.buf[4652..5132]);
        assert_eq!(games_won(&u), games_won(&before));
        assert!(problems(&u).is_empty());
        assert!(changed(&before, &u).iter().all(|&i| (3252..3258).contains(&i) || (4652..7212).contains(&i)));
    }

    #[test]
    fn prizes_in_real_saves_are_offered() {
        for s in states() {
            for (label, off) in PRIZES {
                assert!(is_prize(s.uint(off, 2).unwrap() as u16), "{label}");
            }
        }
        let table = crate::tables::BLITZ_PRIZES;
        let offered: Vec<_> = table.iter().filter(|e| is_prize(u16::from_be_bytes([e.code[0], e.code[1]]))).collect();
        assert!(offered.iter().all(|e| e.name != "(blank)" && e.name != "---"));
        assert_eq!(offered.iter().filter(|e| e.name.ends_with("Reels")).count(), 3);
    }
}
