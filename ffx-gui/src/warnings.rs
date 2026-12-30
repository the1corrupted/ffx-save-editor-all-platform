//! The ⚠ menu at the right end of the open save's row: everything the app finds odd in the save, in one list.
//! Most of it is also marked beside its field. Nothing here changes the save until a button is clicked.

use crate::widgets::{self, HelpText, REVIEW, WARN};
use crate::{characters, equipment, items, App, Tab};
use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{self, Align, Color32, Layout, RichText, Ui};
use ffx_core::abilities;
use ffx_core::actions::{self, StatFix};
use ffx_core::aeon;
use ffx_core::blitzball;
use ffx_core::celestial;
use ffx_core::edit::{self, Stat, WrongGauge, CHARACTERS};
use ffx_core::equipment::{self as eq, Record};
use ffx_core::overdrives::{self, Missing};
use ffx_core::save::Save;
use ffx_core::sphere;
use ffx_core::stat_caps::{self, Mismatch, OverNow, TooHigh};
use ffx_core::tables;
use ffx_core::translate::{self, msg, thousands, tr, trn};

/// The room the button takes in its row, kept free when there is nothing to warn about.
pub const BUTTON_W: f32 = 52.0;
/// Width of a line's text, and of the button after it.
const TEXT_W: f32 = 450.0;
const FIX_W: f32 = 72.0;
pub const JECHT_SHOT: &str = msg!("Tidus knows the Jecht Shot, but its story flag is off");
pub const JECHT_SHOT_TIP: &str = msg!("In the game, Tidus only learns it after winning the Jecht Shot challenge on the S.S. Winno. The flag only changes what Yuna says afterwards, and the technique works without it.");
/// The list scrolls when it is higher than this.
const LIST_H: f32 = 360.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    /// Current HP and MP that aren't at the maximum.
    HpMp,
    Gauges,
    /// Overdrives that are never off in the game.
    Overdrives,
    /// Furies of spells Lulu doesn't know.
    Furies,
    Stat { ch: usize, stat: &'static Stat },
    /// Every base stat of this character with a gray warning that has a fix.
    Stats(usize),
    Combine,
    BlitzSlots,
    /// The Jecht Shot without its story flag.
    JechtShot,
    AeonBonus,
    AeonAbilities,
    /// The same ability twice on one item, by equipment record.
    RepeatedAbilities(usize),
    /// Attack power or critical hit +% the game's gear never has, on every item.
    AttackAndCritical,
    /// Attack power so high that the damage may overflow, on every item.
    RiskyAttack,
    /// A celestial weapon's damage formula on something else, on every item.
    DamageFormula,
    /// Celestial weapons without their story flags.
    Celestials,
    /// Zeros instead of "Empty" in an ability slot, on every item.
    ZeroAbilities,
    /// The same character twice in the party order.
    RepeatedMembers,
    /// Abilities on the wrong nodes of the sphere grid.
    MisplacedAbilities,
}

/// Where a line's text leads when clicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Character(usize),
    /// An equipment record.
    Equipment(usize),
    /// The name of an item.
    Item(String),
    SphereGrid,
    Blitzball,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub text: String,
    pub tip: String,
    /// Nothing is broken yet, but worth a look: grey. Otherwise it can break something in the game: yellow.
    pub soft: bool,
    pub place: Place,
    pub fix: Option<Fix>,
}

pub enum Action {
    Fix(Fix),
    Go(Place),
}

/// "Tidus", "Tidus and Lulu", "Tidus, Yuna and Lulu", "Tidus, Yuna and 3 others".
/// The names have to be in the user's language already.
fn name_list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [a, b] => tr!("{a} and {b}", a, b),
        [a, b, c] => tr!("{a}, {b} and {c}", a, b, c),
        [a, b, rest @ ..] => trn!(rest.len(), "{a}, {b} and {n} other", "{a}, {b} and {n} others", a, b, n = rest.len()),
    }
}

/// "Tidus and Lulu are low on HP", for those whose current HP or MP isn't at the maximum.
fn hp_mp_text(off: &[Mismatch]) -> Option<String> {
    let names: Vec<_> = off.iter().map(|m| tr(CHARACTERS[m.ch])).collect();
    if names.is_empty() {
        return None;
    }
    let (n, who) = (names.len(), name_list(&names));
    let stat = match (off.iter().any(|m| m.hp), off.iter().any(|m| m.mp)) {
        (true, true) => None,
        (true, false) => Some(tr("HP")),
        _ => Some(tr("MP")),
    };
    Some(match (off.iter().any(|m| m.over), stat) {
        (true, None) => trn!(n, "{who} has HP and MP that don't match the maximum", "{who} have HP and MP that don't match the maximum", who),
        (true, Some(stat)) => trn!(n, "{who} has {stat} that doesn't match the maximum", "{who} have {stat} that doesn't match the maximum", who, stat),
        (false, None) => trn!(n, "{who} is low on HP and MP", "{who} are low on HP and MP", who),
        (false, Some(stat)) => trn!(n, "{who} is low on {stat}", "{who} are low on {stat}", who, stat),
    })
}

/// "Tidus and Lulu have an overdrive gauge the game never uses", those who can't pay for an overdrive, or those who only have a higher maximum.
fn gauge_text(wrong: &[WrongGauge]) -> Option<String> {
    let names: Vec<_> = wrong.iter().map(|w| tr(CHARACTERS[w.ch])).collect();
    let who = name_list(&names);
    let first = wrong.first()?;
    if first.is_short() && !first.is_over() {
        return Some(trn!(names.len(), "{who}'s overdrives will fail, the gauge maximum is too low", "The overdrives of {who} will fail, their gauge maximum is too low", who));
    }
    match first.is_over() {
        true => Some(trn!(names.len(), "{who} has an overdrive gauge the game never uses", "{who} have an overdrive gauge the game never uses", who)),
        false => Some(trn!(names.len(), "{who} has an edited overdrive gauge maximum", "{who} have an edited overdrive gauge maximum", who)),
    }
}

/// "Tidus and Ifrit are missing an overdrive that is always on in the game".
fn overdrive_text(missing: &[Missing]) -> Option<String> {
    let names: Vec<_> = missing.iter().map(|m| tr(CHARACTERS[m.ch])).collect();
    let who = name_list(&names);
    (!names.is_empty()).then(|| {
        trn!(names.len(), "{who} is missing an overdrive that is always on in the game", "{who} are missing an overdrive that is always on in the game", who)
    })
}

/// What a maximum below the cost of an overdrive does.
pub const GAUGE_SHORT: &str = msg!("An overdrive costs 100, or 20 for an aeon. With a lower maximum the bar can look full, but the overdrive doesn't happen and the turn is skipped.");

/// "255 / 100, Fix sets 100 / 100"
pub fn gauge_fix(w: &WrongGauge) -> String {
    tr!("{gauge} / {max}, Fix sets {new_gauge} / {new_max}", gauge = w.stored.0, max = w.stored.1, new_gauge = w.fixed.0, new_max = w.fixed.1)
}

/// Everything to warn about. `save` has the pending sphere grid changes in it.
pub fn list(save: &Save) -> Vec<Warning> {
    let mut out = vec![];
    hp_mp(save, &mut out);
    gauges(save, &mut out);
    out.extend(missing_overdrives(save));
    furies(save, &mut out);
    stats(save, &mut out);
    aeons(save, &mut out);
    aeon_abilities(save, &mut out);
    gear(save, &mut out);
    let doubles = items::duplicate_list(save);
    if let Some(first) = doubles.first() {
        let lines: Vec<_> = doubles.iter().map(items::Double::text).collect();
        let item = &lines[0];
        out.push(Warning {
            text: match doubles.len() - 1 {
                0 => tr!("Item on more than one line: {item}", item),
                n => tr!("Item on more than one line: {item}, and {n} more", item, n),
            },
            tip: format!("{}\n\n{}", lines.join("\n"), tr(items::ONE_LINE)),
            soft: false,
            place: Place::Item(if doubles.len() == 1 { first.name.clone() } else { String::new() }),
            fix: Some(Fix::Combine),
        });
    }
    party(save, &mut out);
    grid_abilities(save, &mut out);
    if let Some(w) = sphere::edition(save).ok().and_then(|e| e.warning) {
        out.push(Warning { text: tr("The sphere grid looks converted from another release").into(), tip: w, soft: true, place: Place::SphereGrid, fix: None });
    }
    let wrong = blitzball::wrong_slots(save);
    if !wrong.is_empty() {
        let line = |&p: &usize| {
            let level = blitzball::LEVEL.read(save, p);
            tr!("{who}: {n} open, level {level} opens {right}", who = blitzball::player_name(p), n = blitzball::slots(save, p), level, right = blitzball::slots_at(level))
        };
        let text = match wrong[..] {
            [p] => tr!("Blitzball: {who}'s technique slots don't match the level", who = blitzball::player_name(p)),
            _ => trn!(wrong.len(), "Blitzball: technique slots don't match the level for {n} player", "Blitzball: technique slots don't match the level for {n} players", n = wrong.len()),
        };
        out.push(Warning { text, tip: wrong.iter().map(line).collect::<Vec<_>>().join("\n"), soft: true, place: Place::Blitzball, fix: Some(Fix::BlitzSlots) });
    }
    if blitzball::jecht_shot_unearned(save) {
        out.push(Warning { text: tr!("Blitzball: {problem}", problem = tr(JECHT_SHOT)), tip: tr(JECHT_SHOT_TIP).into(), soft: true, place: Place::Blitzball, fix: Some(Fix::JechtShot) });
    }
    let blitz = blitzball::problems(save);
    if let Some(first) = blitz.first() {
        let text = match blitz.len() {
            1 => tr!("Blitzball: {problem}", problem = first),
            n => trn!(n, "Blitzball: {n} thing doesn't look like a normal save", "Blitzball: {n} things don't look like a normal save", n),
        };
        out.push(Warning { text, tip: blitz.join("\n"), soft: true, place: Place::Blitzball, fix: None });
    }
    // The grey ones go last. The sort keeps the order otherwise.
    out.sort_by_key(|w| w.soft);
    out
}

/// Over the maximum is yellow. Below it is normal after a battle, so that is grey.
fn hp_mp(save: &Save, out: &mut Vec<Warning>) {
    let (over, low): (Vec<_>, Vec<_>) = stat_caps::mismatched(save).into_iter().partition(|m| m.over);
    for off in [over, low] {
        let Some(text) = hp_mp_text(&off) else { continue };
        let names: Vec<_> = off.iter().map(|m| tr(CHARACTERS[m.ch])).collect();
        out.push(Warning { text, tip: translate::list(&names), soft: !off[0].over, place: Place::Character(off[0].ch), fix: Some(Fix::HpMp) });
    }
}

/// Over its own maximum is yellow, and so is a maximum below the cost of an overdrive. A higher maximum alone is grey, because the game accepts it.
fn gauges(save: &Save, out: &mut Vec<Warning>) {
    let (over, edited): (Vec<_>, Vec<_>) = edit::wrong_gauges(save).into_iter().partition(WrongGauge::is_over);
    let (short, higher): (Vec<_>, Vec<_>) = edited.into_iter().partition(WrongGauge::is_short);
    for wrong in [over, short, higher] {
        let Some(text) = gauge_text(&wrong) else { continue };
        let mut tip: Vec<_> = wrong.iter().map(|w| tr!("{who}: {text}", who = tr(CHARACTERS[w.ch]), text = gauge_fix(w))).collect();
        let (over, short) = (wrong[0].is_over(), wrong[0].is_short());
        if short && !over {
            tip.push(tr(GAUGE_SHORT).into());
        }
        out.push(Warning { text, tip: tip.join("\n"), soft: !over && !short, place: Place::Character(wrong[0].ch), fix: Some(Fix::Gauges) });
    }
}

fn missing_overdrives(save: &Save) -> Option<Warning> {
    let missing = overdrives::missing(save);
    let text = overdrive_text(&missing)?;
    let line = |m: &Missing| {
        let names: Vec<_> = m.flags.iter().map(|f| tr(f.label)).collect();
        tr!("{who}: {text}", who = tr(CHARACTERS[m.ch]), text = translate::list(&names))
    };
    let tip: Vec<_> = missing.iter().map(line).collect();
    Some(Warning { text, tip: tip.join("\n"), soft: false, place: Place::Character(missing[0].ch), fix: Some(Fix::Overdrives) })
}

fn furies(save: &Save, out: &mut Vec<Warning>) {
    let names: Vec<_> = overdrives::unearned(save).iter().map(|f| tr(f.label)).collect();
    if !names.is_empty() {
        let text = if names.len() == 1 { tr("Lulu has a Fury for a spell she doesn't know") } else { tr("Lulu has Furies for spells she doesn't know") }.to_string();
        out.push(Warning { text, tip: translate::list(&names), soft: true, place: Place::Character(edit::LULU), fix: Some(Fix::Furies) });
    }
}

fn stats(save: &Save, out: &mut Vec<Warning>) {
    for (ch, who) in CHARACTERS.iter().enumerate().take(sphere::PARTY) {
        let who = tr(who);
        let (mut nodes_alone, mut high, mut capped) = (vec![], vec![], vec![]);
        for stat in edit::BASE_STATS {
            let Some(why) = stat_caps::too_high(save, ch, stat) else { continue };
            if matches!(why, TooHigh::NodesAlone(_)) {
                nodes_alone.push(stat.short());
                continue;
            }
            match why {
                TooHigh::Sum(_) | TooHigh::NodesAlone(_) => {
                    let (text, tip) = stat_text(save, ch, stat, &why);
                    out.push(Warning { text, tip, soft: false, place: Place::Character(ch), fix: Some(Fix::Stat { ch, stat }) });
                }
                TooHigh::Now(o) if o.needs_armor() => capped.push((stat, why)),
                TooHigh::Now(_) | TooHigh::Recommended(_) => high.push((stat, why)),
            }
        }
        let capped_names: Vec<_> = capped.iter().map(|(stat, _)| stat.short()).collect();
        let several = (tr!("{who}: {n} base stats are higher than recommended", who, n = high.len()), Some(Fix::Stats(ch)));
        out.extend(gray_line(save, ch, &high, several));
        out.extend(gray_line(save, ch, &capped, (tr!("{who}: {stats} stop at the lower limit without Break Limit armor", who, stats = name_list(&capped_names)), None)));
        if !nodes_alone.is_empty() {
            out.push(Warning {
                text: tr!("{who}: the sphere grid alone goes over the maximum for {stats}", who, stats = translate::list(&nodes_alone)),
                tip: tr("A lower base stat doesn't change that. The game likely stops at the maximum.").into(),
                soft: false,
                place: Place::Character(ch),
                fix: None,
            });
        }
    }
}

/// One gray line for these stats of a character. A single one says what is wrong with it. For more there is `several`, the
/// text and the fix, and the hover text has a line for each.
fn gray_line(save: &Save, ch: usize, stats: &[(&'static Stat, TooHigh)], several: (String, Option<Fix>)) -> Option<Warning> {
    let (text, tip, fix) = match stats {
        [] => return None,
        [(stat, why)] => {
            let (text, tip) = stat_text(save, ch, stat, why);
            (text, tip, several.1.map(|_| Fix::Stat { ch, stat }))
        }
        _ => {
            let lines: Vec<_> = stats.iter().map(|(stat, why)| stat_text(save, ch, stat, why).0).collect();
            (several.0, lines.join("\n"), several.1)
        }
    };
    Some(Warning { text, tip, soft: true, place: Place::Character(ch), fix })
}

/// The base stats that `Fix::Stats` is about.
fn high_stats(save: &Save, ch: usize) -> Vec<&'static Stat> {
    let high = |stat: &&Stat| match stat_caps::too_high(save, ch, stat) {
        Some(TooHigh::Now(o)) => !o.needs_armor(),
        Some(TooHigh::Recommended(_)) => true,
        _ => false,
    };
    edit::BASE_STATS.iter().filter(high).collect()
}

/// What to say about a base stat that is too high: the line in the list, and its hover text.
fn stat_text(save: &Save, ch: usize, stat: &Stat, why: &TooHigh) -> (String, String) {
    let (who, name) = (tr(CHARACTERS[ch]), stat.short());
    match why {
        TooHigh::Now(o) => (tr!("{who}: {text}", who, text = over_now(stat, o)), String::new()),
        TooHigh::Sum(t) | TooHigh::NodesAlone(t) => {
            let (total, max) = (thousands(t.uncut()), thousands(t.limit));
            let sum = tr!("{stat} {base} + sphere grid {nodes} = {total}, which is over the cap of {cap}. The game will likely cap it at {cap}.", stat = tr(stat.label), base = thousands(t.base), nodes = thousands(t.nodes), total, cap = max);
            (tr!("{who}: {stat} {total}, maximum {max}", who, stat = name, total, max), sum)
        }
        TooHigh::Recommended(max) => {
            let base = thousands(edit::read_stat(save, stat, ch).unwrap_or(0));
            let (recommended, nodes) = (tr!("{max} is the recommended maximum. See Help.", max), stat.max - max);
            let sum = tr!("{limit} - {nodes} from every {stat} node on this sphere grid = {max}", limit = stat.max, nodes, stat = name, max);
            (tr!("{who}: base {stat} {base}. {text}", who, stat = name, base, text = recommended), format!("{recommended}\n{sum}"))
        }
    }
}

/// The mark beside a stat that is too high, on the Characters tab.
pub fn mark_stat(ui: &mut Ui, save: &Save, ch: usize, stat: &Stat, why: &TooHigh) {
    let (text, tip) = stat_text(save, ch, stat, why);
    match why {
        TooHigh::Now(_) => widgets::review(ui, &text),
        TooHigh::Sum(_) | TooHigh::NodesAlone(_) => widgets::caution(ui, &tip),
        TooHigh::Recommended(_) => {
            ui.label(RichText::new("⚠").small().color(REVIEW)).on_hover_help(tip);
        }
    }
}

/// What to say about base HP or MP that comes out over the limit now. The hover text of the total has the numbers behind it.
fn over_now(stat: &Stat, o: &OverNow) -> String {
    let (what, limit, base) = (stat.short(), thousands(o.total.limit), thousands(o.total.base));
    match o.highest {
        _ if o.needs_armor() => tr!("{stat} stops at {limit} without Break {stat} Limit armor ({max} with it).", stat = what, limit, max = thousands(stat.max)),
        Some(fits) if o.break_armor => tr!("base {stat} {base} goes over {limit}. Lower it to {fits}.", stat = what, base, limit, fits = thousands(fits)),
        Some(fits) => tr!("base {stat} {base} goes over {limit}. Equip Break {stat} Limit armor, or lower it to {fits}.", stat = what, base, limit, fits = thousands(fits)),
        None => tr!("the active nodes already reach {limit} {stat}. A higher base adds nothing.", stat = what, limit),
    }
}

/// Aeon's Soul bonuses over the limit.
fn aeons(save: &Save, out: &mut Vec<Warning>) {
    let list = aeon::too_high(save);
    let mut who: Vec<usize> = list.iter().map(|t| t.ch).collect();
    who.dedup();
    let names = |who: &[usize]| name_list(&who.iter().map(|&ch| tr(CHARACTERS[ch])).collect::<Vec<_>>());
    if !who.is_empty() {
        let line = |ch: usize| {
            let stats: Vec<_> = list.iter().filter(|t| t.ch == ch).map(|t| tr!("{stat} {bonus} (highest: {max})", stat = t.stat.short(), bonus = thousands(t.bonus), max = thousands(t.full))).collect();
            tr!("{who}: {text}", who = tr(CHARACTERS[ch]), text = translate::list(&stats))
        };
        out.push(Warning {
            text: trn!(who.len(), "{who} has an Aeon's Soul bonus that goes over the maximum. The extra does nothing", "{who} have an Aeon's Soul bonus that goes over the maximum. The extra does nothing", who = names(&who)),
            tip: format!("{}\n{}", tr("The game stops at the maximum, so nothing breaks."), who.iter().map(|&ch| line(ch)).collect::<Vec<_>>().join("\n")),
            soft: true,
            place: Place::Character(who[0]),
            fix: Some(Fix::AeonBonus),
        });
    }
}

/// Abilities of Yojimbo and the Magus Sisters, who can't learn any in the game.
fn aeon_abilities(save: &Save, out: &mut Vec<Warning>) {
    let list = abilities::unexpected(save);
    let names: Vec<_> = list.iter().map(|&(ch, _)| tr(CHARACTERS[ch])).collect();
    let Some(&(first, _)) = list.first() else { return };
    let line = |(ch, known): &(usize, Vec<&abilities::GridAbility>)| {
        let (who, known) = (tr(CHARACTERS[*ch]), known.iter().map(|a| tr(a.flag.label)).collect::<Vec<_>>());
        // Learn all gives 85.
        if known.len() > 12 {
            tr!("{who}: {abilities} and {n} more", who, abilities = translate::list(&known[..10]), n = known.len() - 10)
        } else {
            tr!("{who}: {text}", who, text = translate::list(&known))
        }
    };
    out.push(Warning {
        text: trn!(names.len(), "{who} has abilities the game normally doesn't give", "{who} have abilities the game normally doesn't give", who = name_list(&names)),
        tip: list.iter().map(line).collect::<Vec<_>>().join("\n"),
        soft: true,
        place: Place::Character(first),
        fix: Some(Fix::AeonAbilities),
    });
}

/// Abilities on several nodes of the sphere grid, on the wrong one, or gone from it.
fn grid_abilities(save: &Save, out: &mut Vec<Warning>) {
    let list = abilities::misplaced(save);
    if list.is_empty() {
        return;
    }
    let line = |m: &abilities::Misplaced| {
        let (ability, home) = (tr(m.ability.flag.label), m.home);
        let nodes = translate::list(&m.nodes.iter().map(usize::to_string).collect::<Vec<_>>());
        match m.nodes.len() {
            0 => tr!("{ability}: missing, belongs on node {home}", ability, home),
            1 => tr!("{ability}: on node {nodes}, belongs on node {home}", ability, nodes, home),
            _ => tr!("{ability}: on nodes {nodes}, belongs only on node {home}", ability, nodes, home),
        }
    };
    const SHOWN: usize = 12;
    let mut lines: Vec<_> = list.iter().take(SHOWN).map(line).collect();
    if list.len() > SHOWN {
        lines.push(tr!("and {n} more", n = list.len() - SHOWN));
    }
    let names: Vec<_> = list.iter().map(|m| tr(m.ability.flag.label)).collect();
    out.push(Warning {
        text: tr!("Sphere grid: {abilities} not where the game has it", abilities = name_list(&names)),
        tip: format!("{}\n\n{}", lines.join("\n"), tr("The game has each ability on one node and never moves it. How it handles anything else is untested.")),
        soft: false,
        place: Place::SphereGrid,
        fix: Some(Fix::MisplacedAbilities),
    });
}

fn gear(save: &Save, out: &mut Vec<Warning>) {
    for e in eq::list() {
        let Ok(r) = Record::read(save, e.record) else { continue };
        if !r.occupied() {
            continue;
        }
        let item = on_the_list(&e, &r);
        let mut add = |text: String, tip: String, soft: bool, fix: Option<Fix>| out.push(Warning { text, tip, soft, place: Place::Equipment(e.record), fix });
        if r.is_party() && eq::risky_look(r.appearance_code()) {
            add(tr!("{item}: this look can freeze a battle", item), tr(equipment::NOT_PARTY_LOOK).into(), false, None);
        }
        let on_slot = |i: usize, why: &str| tr!("Ability {slot}: {problem}", slot = i + 1, problem = why);
        let mut why: Vec<_> = (0..eq::AUTO_ABILITY_SLOTS).filter_map(|i| Some(on_slot(i, equipment::ability_caution(&r, i)?))).collect();
        why.extend(equipment::capacity_caution(&r).map(String::from));
        if !why.is_empty() {
            add(tr!("{item}: abilities that don't fit", item), why.join("\n"), true, None);
        }
        let repeated: Vec<_> = (0..eq::AUTO_ABILITY_SLOTS).filter(|&i| r.ability_repeated(i)).collect();
        if !repeated.is_empty() {
            let mut names: Vec<_> = repeated.iter().filter_map(|&i| Some(tr(tables::find_memory(tables::AUTO_ABILITIES, &r.auto_ability_code(i))?.name))).collect();
            names.dedup();
            let slots: Vec<_> = repeated.iter().map(|&i| on_slot(i, tr(equipment::REPEATED))).collect();
            add(tr!("{item}: {abilities} more than once", item, abilities = name_list(&names)), slots.join("\n"), true, Some(Fix::RepeatedAbilities(e.record)));
        }
    }
    odd_values(save, out);
    let unmarked = celestial::unmarked(save);
    if let Some(first) = unmarked.first() {
        let flags: Vec<_> = unmarked.iter().flat_map(|u| &u.flags).map(|f| tr(f.label)).collect();
        out.push(Warning {
            text: match unmarked.len() {
                1 => tr("There's a celestial weapon without all the flags marked").into(),
                n => tr!("There are {n} celestial weapons without all the flags marked", n),
            },
            tip: flags.join("\n"),
            soft: true,
            place: Place::Equipment(first.record),
            fix: Some(Fix::Celestials),
        });
    }
}

/// Values that no item in the game has: one line for each kind, however many items have it.
fn odd_values(save: &Save, out: &mut Vec<Warning>) {
    const SHOWN: usize = 12;
    let mut add = |items: Vec<eq::ListEntry>, one: fn(String) -> String, many: fn(usize) -> String, why: &str, soft: bool, fix: Fix| {
        let names: Vec<_> = items.iter().map(|e| Record::read(save, e.record).map_or(String::new(), |r| on_the_list(e, &r))).collect();
        let Some(first) = items.first() else { return };
        let (text, tip) = if names.len() == 1 {
            (one(names[0].clone()), why.to_string())
        } else {
            let mut lines: Vec<_> = names.iter().take(SHOWN).cloned().collect();
            if names.len() > SHOWN {
                lines.push(tr!("and {n} more", n = names.len() - SHOWN));
            }
            (many(names.len()), format!("{}\n\n{why}", lines.join("\n")))
        };
        out.push(Warning { text, tip, soft, place: Place::Equipment(first.record), fix: Some(fix) });
    };
    add(
        eq::odd_items(save, Record::risky_attack),
        |item| tr!("{item}: attack power of {n} or more could break the damage in battle", item, n = eq::RISKY_ATTACK_POWER),
        |n| tr!("{n} items have an attack power of {limit} or more, which could break the damage in battle", n, limit = eq::RISKY_ATTACK_POWER),
        tr(equipment::RISKY_ATTACK),
        false,
        Fix::RiskyAttack,
    );
    add(
        eq::odd_items(save, Record::odd_attack_or_critical),
        |item| tr!("{item}: attack power or critical hit not normally in the game", item),
        |n| tr!("{n} items have an attack power or critical hit not normally in the game", n),
        tr(equipment::UNUSUAL_COMBAT),
        true,
        Fix::AttackAndCritical,
    );
    add(
        eq::odd_items(save, Record::odd_formula),
        |item| tr!("{item}: unexpected damage formula", item),
        |n| tr!("{n} items have an unexpected damage formula", n),
        tr(equipment::UNEXPECTED_FORMULA),
        true,
        Fix::DamageFormula,
    );
    add(
        eq::odd_items(save, Record::odd_zero_ability),
        |item| tr!("{item}: zeros in an ability slot", item),
        |n| tr!("{n} items have zeros in an ability slot", n),
        tr(equipment::ZERO_ABILITY),
        true,
        Fix::ZeroAbilities,
    );
}

/// What the warnings call an item.
fn on_the_list(e: &eq::ListEntry, r: &Record) -> String {
    if e.fixed { e.label.clone() } else { tr!("{item} in equipment slot {slot}", item = equipment::label(r), slot = e.number) }
}

fn party(save: &Save, out: &mut Vec<Warning>) {
    if (0..CHARACTERS.len()).all(|slot| edit::party_member(save, slot) == Ok(edit::NOBODY)) {
        let tip = tr("Every slot of the party order is empty. The game's own saves always have someone in the party.").into();
        out.push(Warning { text: tr("Nobody is in the party").into(), tip, soft: true, place: Place::Character(0), fix: None });
    }
    if let Some(gap) = edit::party_gap(save) {
        let tip = tr("The game's own saves fill the first three slots from the front. Only later slots can be empty between members.").into();
        out.push(Warning { text: tr!("Party slot {slot} is empty, but a later one isn't", slot = gap + 1), tip, soft: true, place: Place::Character(0), fix: None });
    }
    for slot in 0..CHARACTERS.len() {
        let Some((id, why)) = edit::party_member(save, slot).ok().zip(characters::party_caution(save, slot)) else { continue };
        let repeated = edit::party_member_repeated(save, slot);
        let who = CHARACTERS.get(id as usize).map_or(tr("Someone unknown"), |who| tr(who));
        out.push(Warning {
            text: if repeated {
                tr!("{who} is in the party again in slot {slot}", who, slot = slot + 1)
            } else {
                tr!("{who} is in party slot {slot}", who, slot = slot + 1)
            },
            tip: why.into(),
            soft: true,
            place: Place::Character((id as usize).min(CHARACTERS.len() - 1)),
            fix: repeated.then_some(Fix::RepeatedMembers),
        });
    }
}

impl Fix {
    fn label(self) -> &'static str {
        match self {
            Fix::Combine => tr("Combine"),
            Fix::Celestials => tr("Fix Celestials"),
            _ => tr("Fix"),
        }
    }

    /// What the button does, with the numbers. Shown on hover.
    pub fn tip(self, save: &Save) -> String {
        match self {
            Fix::HpMp => tr("Sets their current HP and MP to the maximum, armor included.").into(),
            Fix::Gauges => tr("Sets the maximum to what the game uses, 100 or 20 for an aeon, and lowers a gauge that is over it.").into(),
            Fix::Overdrives => tr("Turns them back on.").into(),
            Fix::Furies => tr("Turns them off. To keep one, teach Lulu its spell instead.").into(),
            Fix::AeonBonus => tr("Lowers each bonus to the highest that still counts.").into(),
            Fix::AeonAbilities => tr("Removes these abilities. Shield, Boost and Dismiss stay, and so does what the Magus Sisters do by themselves.").into(),
            Fix::RepeatedAbilities(_) => tr("Keeps the first one and empties the other slots. The slots stay free for another ability.").into(),
            Fix::AttackAndCritical => tr("Sets an Attack Power that isn't normally in the game to 16, and such a Critical Hit +% to 3, on every item listed.").into(),
            Fix::RiskyAttack => tr("Sets Attack Power to 16 on every item listed.").into(),
            Fix::DamageFormula => tr("Sets the damage formula to Normal on every item listed.").into(),
            Fix::Celestials => tr("Turns on the flags each weapon should have: found, crest used, or crest and sigil used. Adds the crests and sigils used to the key items. The weapons stay as they are. The game then won't let you use those crests and sigils again, and using a crest there can also power up an aeon.").into(),
            Fix::ZeroAbilities => tr("Sets these slots to Empty on every item listed.").into(),
            Fix::RepeatedMembers => tr("Keeps each character's first slot and empties the later ones.").into(),
            Fix::MisplacedAbilities => tr("Puts each ability back on its node, for everyone who knows it. Nodes that had one by mistake get what the game has there.").into(),
            Fix::Combine => tr(items::COMBINE_TIP).into(),
            Fix::BlitzSlots => tr("Opens the technique slots each level gives, and closes the others. Techniques stay in their slots.").into(),
            Fix::JechtShot => tr("Turns on Jecht Shot Challenge Success. To leave the story as it is, remove the technique instead.").into(),
            Fix::Stats(ch) => {
                // The first line of each says what it does.
                let line = |stat| Fix::Stat { ch, stat }.tip(save).lines().next().unwrap_or_default().to_string();
                high_stats(save, ch).into_iter().map(line).collect::<Vec<_>>().join("\n")
            },
            Fix::Stat { ch, stat } => {
                let name = stat.short();
                let (who, limit) = (tr(CHARACTERS[ch]), stat.max);
                let base = edit::read_stat(save, stat, ch).unwrap_or(0);
                match actions::stat_fix(save, ch, stat) {
                    Ok(StatFix::Start { base: start, break_armor }) => {
                        let resets = tr!("Resets {who}'s base {stat} from {base} to {start}, the game's starting value. The nodes stay.", who, stat = name, base = thousands(base), start = thousands(start));
                        if break_armor {
                            return resets;
                        }
                        format!("{resets}\n{}", tr("To use the high value instead, equip the armor and leave this."))
                    }
                    Ok(StatFix::SameNodes { base: new, nodes }) => {
                        tr!("Lowers {who}'s base {stat} from {base} to {new}. With +{active} from the activated nodes, the total is {limit}.", who, stat = name, base = thousands(base), new = thousands(new), active = thousands(nodes), limit = thousands(limit))
                    }
                    Ok(StatFix::EveryNode { base: new, nodes }) => {
                        tr!("Activates every {stat} node on the sphere grid for {who} (+{all}) and lowers base {stat} from {base} to {new}, for a total of {limit}.", stat = name, who, all = thousands(nodes), base = thousands(base), new = thousands(new), limit = thousands(limit))
                    }
                    Err(why) => why,
                }
            }
        }
    }
}

fn button_tip(list: &[Warning]) -> String {
    let soft = list.iter().filter(|w| w.soft).count();
    let hard = list.len() - soft;
    let mut lines = vec![];
    if hard > 0 {
        lines.push(trn!(hard, "{n} can cause trouble in the game", "{n} can cause trouble in the game", n = hard));
    }
    if soft > 0 {
        lines.push(trn!(soft, "{n} to review, nothing is broken", "{n} to review, nothing is broken", n = soft));
    }
    lines.join("\n")
}

/// The button with its list, at the right end of `ui`. Draws nothing without warnings.
/// Its background is yellow if anything in the list can break something, and grey if it's all to review.
pub fn menu(ui: &mut Ui, save: &Save, list: &[Warning]) -> Option<Action> {
    if list.is_empty() {
        return None;
    }
    let level = |soft: bool| if soft { REVIEW } else { WARN };
    let button = egui::Button::new(RichText::new("⚠ ⏷").color(Color32::BLACK)).fill(level(list.iter().all(|w| w.soft)));
    let mut action = None;
    // Clicks in the list don't close it by themselves: after a fix it stays open for the next one.
    let keep_open = MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let (r, open) = MenuButton::from_button(button).config(keep_open).ui(ui, |ui| {
        ui.set_width(TEXT_W + FIX_W + 2.0 * ui.spacing().item_spacing.x);
        // Menus take the padding away.
        ui.spacing_mut().button_padding = egui::vec2(8.0, 5.0);
        // As high as the list up to the limit. Without the minimum it stays at the height it first opened with.
        egui::ScrollArea::vertical().max_height(LIST_H).min_scrolled_height(LIST_H).show(ui, |ui| {
            for w in list {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(egui::vec2(TEXT_W, 0.0), Layout::top_down_justified(Align::Min), |ui| {
                        let color = level(w.soft);
                        let r = ui.add(egui::Button::new(RichText::new(&w.text).color(color)).wrap());
                        let r = if w.tip.is_empty() { r } else { r.on_hover_help(&w.tip) };
                        if r.clicked() {
                            action = Some(Action::Go(w.place.clone()));
                        }
                    });
                    if let Some(fix) = w.fix {
                        // Menus draw buttons without a background; these should stand out from the text.
                        let b = egui::Button::new(RichText::new(fix.label()).color(Color32::BLACK)).fill(level(w.soft)).min_size(egui::vec2(FIX_W, 0.0));
                        if ui.add(b).on_hover_help(fix.tip(save)).clicked() {
                            action = Some(Action::Fix(fix));
                        }
                    }
                });
            }
        });
        if matches!(action, Some(Action::Go(_))) || (action.is_some() && list.len() == 1) {
            ui.close();
        }
    });
    if open.is_none() {
        r.on_hover_help(button_tip(list));
    }
    action
}

impl App {
    pub fn warnings(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.session.as_ref() else { return };
        let shown = self.sphere.pending.shown(&s.opened.save);
        let list = list(&shown);
        let Some(action) = menu(ui, &shown, &list) else { return };
        match action {
            Action::Fix(f) => self.fix(f),
            Action::Go(p) => self.go_to(p),
        }
    }

    /// Run the button of one warning.
    pub fn fix(&mut self, fix: Fix) {
        let Some(s) = self.session.as_mut() else { return };
        let save = &mut s.opened.save;
        let (done, result) = match fix {
            Fix::HpMp => (tr("Current HP and MP now match the maximum").to_string(), self.sphere.pending.fix_hp_mp(save).map(drop)),
            Fix::Gauges => (tr("The overdrive gauges now have values the game uses").to_string(), edit::fix_gauges(save).map(drop)),
            Fix::Overdrives => (tr("The missing overdrives are on again").to_string(), overdrives::fix(save).map(drop)),
            Fix::Furies => (tr("Lulu's Furies now match her spells").to_string(), overdrives::remove_unearned(save)),
            Fix::Stat { ch, stat } => {
                let (who, stat_name) = (tr(CHARACTERS[ch]), stat.short());
                let result = self.sphere.pending.fix_stats(save, ch, &[stat]);
                let done = if [edit::BASE_HP, edit::BASE_MP].contains(stat) {
                    tr!("{who}'s base {stat} is now {value}", who, stat = stat_name, value = edit::read_stat(save, stat, ch).unwrap_or(0))
                } else {
                    tr!("{who}'s {stat} now adds up to {total}", who, stat = stat_name, total = stat.max)
                };
                (done, result)
            }
            Fix::Stats(ch) => {
                let stats = high_stats(&self.sphere.pending.shown(save), ch);
                let names: Vec<_> = stats.iter().map(|s| s.short()).collect();
                let done = tr!("Lowered {who}'s base {stats}", who = tr(CHARACTERS[ch]), stats = name_list(&names));
                (done, self.sphere.pending.fix_stats(save, ch, &stats))
            }
            Fix::BlitzSlots => (tr("The technique slots now match the levels").to_string(), blitzball::fix_slots(save)),
            Fix::JechtShot => (tr("The Jecht Shot's story flag is on now").to_string(), blitzball::win_jecht_shot_challenge(save)),
            Fix::AeonBonus => {
                (tr("The aeons' bonuses now just reach the maximum").to_string(), self.sphere.pending.fix_aeons(save))
            }
            Fix::AeonAbilities => {
                (tr("Removed the abilities the game normally doesn't give").to_string(), abilities::remove_unexpected(save))
            }
            Fix::RepeatedAbilities(record) => {
                (tr("Emptied the slots with a repeated ability").to_string(), eq::empty_repeated_abilities(save, record))
            }
            Fix::AttackAndCritical => (tr("Attack power and critical hit are back to normal").to_string(), eq::reset_attack_and_critical(save)),
            Fix::RiskyAttack => (tr("Attack power is back to normal").to_string(), eq::reset_risky_attack(save)),
            Fix::DamageFormula => (tr("The damage formulas are back to normal").to_string(), eq::reset_damage_formulas(save)),
            Fix::Celestials => (tr("The celestial weapons' flags now match the weapons").to_string(), celestial::mark(save)),
            Fix::ZeroAbilities => (tr("The ability slots with zeros are empty now").to_string(), eq::empty_zero_abilities(save)),
            Fix::RepeatedMembers => (tr("Everyone is in the party only once now").to_string(), actions::empty_repeated_party_members(save)),
            Fix::MisplacedAbilities => (tr("The abilities are back on their nodes").to_string(), self.sphere.pending.stage(save, abilities::put_back).map(drop)),
            Fix::Combine => (tr("Combined the duplicate inventory lines").to_string(), edit::combine_duplicates(save)),
        };
        self.status = match result {
            Ok(()) => {
                s.dirty = true;
                done
            }
            Err(why) => tr!("Could not fix this: {why}", why),
        };
    }

    /// Show what a warning is about.
    pub fn go_to(&mut self, place: Place) {
        match place {
            Place::Character(ch) => {
                self.tab = Tab::Characters;
                self.chars.ch = ch;
            }
            Place::Equipment(record) => {
                self.tab = Tab::Equipment;
                self.equip.select(record);
            }
            Place::Item(name) => {
                self.tab = Tab::Items;
                self.items.find(name);
            }
            Place::SphereGrid => self.sphere.open = true,
            Place::Blitzball => self.blitz.open = true,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/warnings.rs"]
pub mod tests;
