//! The ⚠ menu at the right end of the open save's row: everything the app finds odd in the save, in one list.
//! Most of it is also marked beside its field. Nothing here changes the save until a button is clicked.

use crate::widgets::{REVIEW, WARN};
use crate::{characters, equipment, items, App, Tab};
use eframe::egui::{self, Align, Color32, Layout, RichText, Ui};
use ffx_core::{abilities, actions};
use ffx_core::aeon;
use ffx_core::blitzball;
use ffx_core::edit::{self, Stat, WrongGauge, CHARACTERS};
use ffx_core::equipment::{self as eq, Record};
use ffx_core::overdrives::{self, Missing};
use ffx_core::save::Save;
use ffx_core::sphere;
use ffx_core::stat_caps::{self, Mismatch, OverNow};
use ffx_core::tables;
use ffx_core::translate::{self, thousands, tr, trn};

/// The room the button takes in its row, kept free when there is nothing to warn about.
pub const BUTTON_W: f32 = 52.0;
/// Width of a line's text, and of the button after it.
const TEXT_W: f32 = 450.0;
const FIX_W: f32 = 72.0;
/// The list scrolls when it is higher than this.
const LIST_H: f32 = 360.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    HpMp,
    Gauges,
    Overdrives,
    /// Furies of spells Lulu doesn't know.
    Furies,
    Stat { ch: usize, stat: &'static Stat },
    Combine,
    BlitzSlots,
    AeonBonus,
    AeonAbilities,
    /// The same ability twice on one item, by equipment record.
    RepeatedAbilities(usize),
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
pub fn hp_mp_text(off: &[Mismatch]) -> Option<String> {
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

/// "Tidus and Lulu have an overdrive gauge the game never uses".
pub fn gauge_text(wrong: &[WrongGauge]) -> Option<String> {
    let names: Vec<_> = wrong.iter().map(|w| tr(CHARACTERS[w.ch])).collect();
    let who = name_list(&names);
    (!names.is_empty()).then(|| trn!(names.len(), "{who} has an overdrive gauge the game never uses", "{who} have an overdrive gauge the game never uses", who))
}

/// "Tidus and Ifrit are missing an overdrive that is always on in the game".
pub fn overdrive_text(missing: &[Missing]) -> Option<String> {
    let names: Vec<_> = missing.iter().map(|m| tr(CHARACTERS[m.ch])).collect();
    let who = name_list(&names);
    (!names.is_empty()).then(|| {
        trn!(names.len(), "{who} is missing an overdrive that is always on in the game", "{who} are missing an overdrive that is always on in the game", who)
    })
}

/// "255 / 100 will be corrected to 100 / 100"
pub fn gauge_fix(w: &WrongGauge) -> String {
    tr!("{gauge} / {max} will be corrected to {new_gauge} / {new_max}", gauge = w.stored.0, max = w.stored.1, new_gauge = w.fixed.0, new_max = w.fixed.1)
}

/// Everything to warn about. `save` has the pending sphere grid changes in it.
pub fn list(save: &Save) -> Vec<Warning> {
    let mut out = vec![];
    hp_mp(save, &mut out);
    gauges(save, &mut out);
    missing_overdrives(save, &mut out);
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

fn hp_mp(save: &Save, out: &mut Vec<Warning>) {
    let off = stat_caps::mismatched(save);
    let Some(text) = hp_mp_text(&off) else { return };
    let names: Vec<_> = off.iter().map(|m| tr(CHARACTERS[m.ch])).collect();
    out.push(Warning { text, tip: translate::list(&names), soft: true, place: Place::Character(off[0].ch), fix: Some(Fix::HpMp) });
}

fn gauges(save: &Save, out: &mut Vec<Warning>) {
    let wrong = edit::wrong_gauges(save);
    let Some(text) = gauge_text(&wrong) else { return };
    let tip: Vec<_> = wrong.iter().map(|w| tr!("{who}: {text}", who = tr(CHARACTERS[w.ch]), text = gauge_fix(w))).collect();
    out.push(Warning { text, tip: tip.join("\n"), soft: true, place: Place::Character(wrong[0].ch), fix: Some(Fix::Gauges) });
}

fn missing_overdrives(save: &Save, out: &mut Vec<Warning>) {
    let missing = overdrives::missing(save);
    let Some(text) = overdrive_text(&missing) else { return };
    let line = |m: &Missing| {
        let names: Vec<_> = m.flags.iter().map(|f| tr(f.label)).collect();
        tr!("{who}: {overdrives} will be turned on", who = tr(CHARACTERS[m.ch]), overdrives = translate::list(&names))
    };
    let tip: Vec<_> = missing.iter().map(line).collect();
    out.push(Warning { text, tip: tip.join("\n"), soft: true, place: Place::Character(missing[0].ch), fix: Some(Fix::Overdrives) });
}

fn furies(save: &Save, out: &mut Vec<Warning>) {
    let names: Vec<_> = overdrives::unearned(save).iter().map(|f| tr(f.label)).collect();
    if !names.is_empty() {
        let text = if names.len() == 1 { tr("Lulu has a Fury for a spell she doesn't know") } else { tr("Lulu has Furies for spells she doesn't know") }.to_string();
        out.push(Warning { text, tip: translate::list(&names), soft: true, place: Place::Character(edit::LULU), fix: Some(Fix::Furies) });
    }
}

fn stats(save: &Save, out: &mut Vec<Warning>) {
    for (ch, who) in CHARACTERS.iter().enumerate().take(edit::FIRST_AEON) {
        let who = tr(who);
        let mut nodes_alone = vec![];
        // HP and MP of the party come below.
        for stat in edit::BASE_STATS.iter().filter(|s| ch >= sphere::PARTY || edit::BASE_STATS[2..].contains(s)) {
            let name = stat.short();
            let place = Place::Character(ch);
            let fix = Some(Fix::Stat { ch, stat });
            match stat_caps::overflow(save, ch, stat).filter(|o| o.total() > stat.max) {
                Some(o) if o.bonus >= stat.max => nodes_alone.push(name),
                Some(o) => out.push(Warning {
                    text: tr!("{who}: {stat} {total}, maximum {max}", who, stat = name, total = thousands(o.total()), max = thousands(stat.max)),
                    tip: tr!("Base {base} + sphere grid {nodes}.", base = thousands(o.base), nodes = thousands(o.bonus)),
                    soft: false,
                    place,
                    fix,
                }),
                None => {
                    if let Some(max) = stat_caps::over_base_max(save, ch, stat) {
                        let base = edit::read_stat(save, stat, ch).unwrap_or(0);
                        out.push(Warning {
                            text: tr!("{who}: base {stat} {base}. {text}", who, stat = name, base = thousands(base), text = recommended(max)),
                            tip: soft_tip(name, max, stat.max),
                            soft: true,
                            place,
                            fix,
                        });
                    }
                }
            }
        }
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
    // HP and MP of the party, by what they have now.
    for stat in &edit::BASE_STATS[..2] {
        for (ch, who) in CHARACTERS.iter().enumerate().take(sphere::PARTY) {
            let Some(o) = stat_caps::over_now(save, ch, stat) else { continue };
            let text = tr!("{who}: {text}", who = tr(who), text = over_now(stat, &o));
            out.push(Warning { text, tip: String::new(), soft: true, place: Place::Character(ch), fix: (!o.needs_armor()).then_some(Fix::Stat { ch, stat }) });
        }
    }
}

/// What to say about base HP or MP that comes out over the limit now. The hover text of the total has the numbers behind it.
pub fn over_now(stat: &Stat, o: &OverNow) -> String {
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

fn recommended(max: u32) -> String {
    tr!("{max} is the recommended maximum. See Help.", max)
}

/// What there is to say about a base stat above `max` whose total is fine for now.
pub fn soft_tip(name: &str, max: u32, limit: u32) -> String {
    let nodes = limit - max;
    format!("{}\n{}", recommended(max), tr!("{limit} - {nodes} from every {stat} node on this sphere grid = {max}", limit, nodes, stat = name, max))
}

fn gear(save: &Save, out: &mut Vec<Warning>) {
    for e in eq::list() {
        let Ok(r) = Record::read(save, e.record) else { continue };
        if !r.occupied() {
            continue;
        }
        let item = if e.fixed { e.label } else { tr!("{item} in equipment slot {slot}", item = equipment::label(&r), slot = e.number) };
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
        if self == Fix::Combine { tr("Combine") } else { tr("Fix") }
    }

    /// What the button does, with the numbers. Shown on hover.
    pub fn tip(self, save: &Save) -> String {
        match self {
            Fix::HpMp => tr("Sets their current HP and MP to the maximum, armor included. Saving does this too.").into(),
            Fix::Gauges => tr("Sets the maximum to what the game uses, 100 or 20 for an aeon, and lowers a gauge that is over it. Saving does this too.").into(),
            Fix::Overdrives => tr("Turns them back on. Saving does this too.").into(),
            Fix::Furies => tr("Turns them off. To use one, teach Lulu its spell instead.").into(),
            Fix::AeonBonus => tr("Lowers each bonus to the highest that still counts.").into(),
            Fix::AeonAbilities => tr("Removes these abilities. Shield, Boost and Dismiss stay, and so does what the Magus Sisters do by themselves.").into(),
            Fix::RepeatedAbilities(_) => tr("Keeps the first one and empties the other slots. The slots stay free for another ability.").into(),
            Fix::RepeatedMembers => tr("Keeps each character's first slot and empties the later ones.").into(),
            Fix::MisplacedAbilities => tr("Puts each ability back on its node, for everyone who knows it. Nodes that had one by mistake get what the game has there. It shows as pending until you save.").into(),
            Fix::Combine => tr(items::COMBINE_TIP).into(),
            Fix::BlitzSlots => tr("Opens the technique slots each level gives, and closes the others. Techniques stay in their slots.").into(),
            Fix::Stat { ch, stat } => {
                let name = stat.short();
                let (who, limit) = (tr(CHARACTERS[ch]), stat.max);
                let base = edit::read_stat(save, stat, ch).unwrap_or(0);
                if let Some(o) = stat_caps::over_now(save, ch, stat) {
                    let resets = tr!("Resets {who}'s base {stat} from {base} to {start}, the game's starting value. The nodes stay.", who, stat = name, base = thousands(base), start = thousands(o.start));
                    if o.break_armor {
                        return resets;
                    }
                    return format!("{resets}\n{}", tr("To use the high value instead, equip the armor and leave this."));
                }
                // The same choice as `actions::fix_stat`: every node, or if those are too many, the activated ones.
                let (all, active) = (stat_caps::grid_total(save, stat.label), stat_caps::sphere_bonus(save, ch, stat.label));
                if ch >= sphere::PARTY {
                    tr!("Lowers {who}'s base {stat} from {base} to the maximum of {limit}.", who, stat = name, base = thousands(base), limit = thousands(limit))
                } else if all >= limit {
                    let new = limit.saturating_sub(active);
                    tr!("Lowers {who}'s base {stat} from {base} to {new}. With +{active} from the activated nodes, the total is {limit}.", who, stat = name, base = thousands(base), new = thousands(new), active = thousands(active), limit = thousands(limit))
                } else {
                    let new = limit - all;
                    let activates = tr!("Activates every {stat} node on the sphere grid for {who} (+{all}) and lowers base {stat} from {base} to {new}, for a total of {limit}.", stat = name, who, all = thousands(all), base = thousands(base), new = thousands(new), limit = thousands(limit));
                    format!("{activates}\n{}", tr("The nodes show as pending until you save."))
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
/// `tip` allows its hover text.
/// Its background is yellow if anything in the list can break something, and grey if it's all to review.
pub fn menu(ui: &mut Ui, save: &Save, list: &[Warning], tip: bool) -> Option<(egui::Response, Option<Action>)> {
    if list.is_empty() {
        return None;
    }
    let level = |soft: bool| if soft { REVIEW } else { WARN };
    let button = egui::Button::new(RichText::new("⚠ ⏷").color(Color32::BLACK)).fill(level(list.iter().all(|w| w.soft)));
    // egui hands on what the closure returns only when the menu closes, so the click comes out this way.
    let (mut action, mut open) = (None, false);
    let r = egui::menu::menu_custom_button(ui, button, |ui| {
        open = true;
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
                        let r = if w.tip.is_empty() { r } else { r.on_hover_text(&w.tip) };
                        if r.clicked() {
                            action = Some(Action::Go(w.place.clone()));
                        }
                    });
                    if let Some(fix) = w.fix {
                        // Menus draw buttons without a background; these should stand out from the text.
                        let b = egui::Button::new(RichText::new(fix.label()).color(Color32::BLACK)).fill(level(w.soft)).min_size(egui::vec2(FIX_W, 0.0));
                        if ui.add(b).on_hover_text(fix.tip(save)).clicked() {
                            action = Some(Action::Fix(fix));
                        }
                    }
                });
            }
        });
        // After a fix the list stays open for the next one.
        if matches!(action, Some(Action::Go(_))) || (action.is_some() && list.len() == 1) {
            ui.close_menu();
        }
    });
    let response = if open || !tip { r.response } else { r.response.on_hover_text(button_tip(list)) };
    Some((response, action))
}

impl App {
    pub fn warnings(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.session.as_ref() else { return };
        let shown = self.sphere.pending.shown(&s.opened.save);
        let list = list(&shown);
        if !list.iter().any(|w| matches!(w.fix, Some(Fix::HpMp | Fix::Gauges | Fix::Overdrives))) {
            self.low_hp = None;
        }
        // The bubble and the hover text would cover each other.
        let Some((button, action)) = menu(ui, &shown, &list, self.low_hp.is_none()) else { return };
        if button.clicked() || self.low_hp.as_mut().is_some_and(|b| b.show(ui.ctx(), button.rect)) {
            self.low_hp = None;
        }
        match action {
            Some(Action::Fix(f)) => self.fix(f),
            Some(Action::Go(p)) => self.go_to(p),
            None => {}
        }
    }

    /// Run the button of one warning.
    pub fn fix(&mut self, fix: Fix) {
        let Some(s) = self.session.as_mut() else { return };
        let save = &mut s.opened.save;
        let (done, result) = match fix {
            Fix::HpMp => (tr("Current HP and MP now match the maximum").to_string(), self.sphere.pending.fix_hp_mp(save).map(|_| ())),
            Fix::Gauges => (tr("The overdrive gauges now have values the game uses").to_string(), edit::fix_gauges(save).map(|_| ())),
            Fix::Overdrives => (tr("The missing overdrives are on again").to_string(), overdrives::fix(save).map(|_| ())),
            Fix::Furies => (tr("Lulu's Furies now match her spells").to_string(), overdrives::remove_unearned(save)),
            Fix::Stat { ch, stat } => {
                let (who, stat_name) = (tr(CHARACTERS[ch]), stat.short());
                let result = self.sphere.pending.fix_stat(save, ch, stat);
                let done = if matches!(stat.label, "Base HP" | "Base MP") && ch < sphere::PARTY {
                    tr!("{who}'s base {stat} is now {value}", who, stat = stat_name, value = edit::read_stat(save, stat, ch).unwrap_or(0))
                } else {
                    tr!("{who}'s {stat} now adds up to {total}", who, stat = stat_name, total = stat.max)
                };
                (done, result)
            }
            Fix::BlitzSlots => (tr("The technique slots now match the levels").to_string(), blitzball::fix_slots(save)),
            Fix::AeonBonus => {
                (tr("The aeons' bonuses now just reach the maximum").to_string(), self.sphere.pending.fix_aeons(save))
            }
            Fix::AeonAbilities => {
                (tr("Removed the abilities the game normally doesn't give").to_string(), abilities::remove_unexpected(save))
            }
            Fix::RepeatedAbilities(record) => {
                (tr("Emptied the slots with a repeated ability").to_string(), eq::empty_repeated_abilities(save, record))
            }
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
