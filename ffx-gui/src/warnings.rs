//! The ⚠ menu at the right end of the open save's row: everything the app finds odd in the save, in one list.
//! Most of it is also marked beside its field. Nothing here changes the save until a button is clicked.

use crate::widgets::{REVIEW, WARN};
use crate::{characters, equipment, items, App, Tab};
use eframe::egui::{self, Align, Color32, Layout, RichText, Ui};
use ffx_core::abilities;
use ffx_core::aeon;
use ffx_core::blitzball;
use ffx_core::edit::{self, Stat, WrongGauge, CHARACTERS};
use ffx_core::equipment::{self as eq, Record};
use ffx_core::overdrives::{self, Missing};
use ffx_core::save::Save;
use ffx_core::sphere;
use ffx_core::stat_caps::{self, Mismatch, OverNow};
use ffx_core::tables;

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
    Stat { ch: usize, stat: &'static Stat },
    Combine,
    BlitzSlots,
    AeonBonus,
    AeonAbilities,
    /// The same ability twice on one item, by equipment record.
    RepeatedAbilities(usize),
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
fn name_list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} others", rest.len()),
    }
}

/// "Tidus and Lulu are low on HP", for those whose current HP or MP isn't at the maximum.
pub fn hp_mp_text(off: &[Mismatch]) -> Option<String> {
    let names: Vec<_> = off.iter().map(|m| CHARACTERS[m.ch]).collect();
    if names.is_empty() {
        return None;
    }
    let what = match (off.iter().any(|m| m.hp), off.iter().any(|m| m.mp)) {
        (true, true) => "HP and MP",
        (true, false) => "HP",
        _ => "MP",
    };
    let problem = if off.iter().any(|m| m.over) {
        let dont = if what == "HP and MP" { "don't" } else { "doesn't" };
        format!("{} {what} that {dont} match the maximum", has(names.len()))
    } else {
        format!("{} low on {what}", if names.len() == 1 { "is" } else { "are" })
    };
    Some(format!("{} {problem}", name_list(&names)))
}

/// "Tidus and Lulu have an overdrive gauge the game never uses".
pub fn gauge_text(wrong: &[WrongGauge]) -> Option<String> {
    let names: Vec<_> = wrong.iter().map(|w| CHARACTERS[w.ch]).collect();
    (!names.is_empty()).then(|| format!("{} {} an overdrive gauge the game never uses", name_list(&names), has(names.len())))
}

/// "Tidus and Ifrit are missing an overdrive that is always on in the game".
pub fn overdrive_text(missing: &[Missing]) -> Option<String> {
    let names: Vec<_> = missing.iter().map(|m| CHARACTERS[m.ch]).collect();
    let are = if names.len() == 1 { "is" } else { "are" };
    (!names.is_empty()).then(|| format!("{} {are} missing an overdrive that is always on in the game", name_list(&names)))
}

/// "255 / 100 will be corrected to 100 / 100"
pub fn gauge_fix(w: &WrongGauge) -> String {
    format!("{} / {} will be corrected to {} / {}", w.stored.0, w.stored.1, w.fixed.0, w.fixed.1)
}

/// Everything to warn about. `save` has the pending sphere grid changes in it.
pub fn list(save: &Save) -> Vec<Warning> {
    let mut out = vec![];
    hp_mp(save, &mut out);
    gauges(save, &mut out);
    missing_overdrives(save, &mut out);
    stats(save, &mut out);
    aeons(save, &mut out);
    aeon_abilities(save, &mut out);
    gear(save, &mut out);
    let doubles = items::duplicate_list(save);
    if let Some(first) = doubles.first() {
        let more = if doubles.len() > 1 { format!(", and {} more", doubles.len() - 1) } else { String::new() };
        out.push(Warning {
            text: format!("Item on more than one line: {}{more}", first),
            tip: format!("{}\n\n{}", doubles.join("\n"), items::ONE_LINE),
            soft: false,
            place: Place::Item(if doubles.len() == 1 { first.split(": ").next().unwrap_or_default().into() } else { String::new() }),
            fix: Some(Fix::Combine),
        });
    }
    party(save, &mut out);
    if let Some(w) = sphere::edition(save).ok().and_then(|e| e.warning) {
        out.push(Warning { text: "The sphere grid looks converted from another release".into(), tip: w, soft: true, place: Place::SphereGrid, fix: None });
    }
    let wrong = blitzball::wrong_slots(save);
    if !wrong.is_empty() {
        let line = |&p: &usize| {
            let level = blitzball::LEVEL.read(save, p);
            format!("{}: {} open, level {level} opens {}", blitzball::player_name(p), blitzball::slots(save, p), blitzball::slots_at(level))
        };
        let text = match wrong[..] {
            [p] => format!("Blitzball: {}'s technique slots don't match the level", blitzball::player_name(p)),
            _ => format!("Blitzball: technique slots don't match the level for {} players", wrong.len()),
        };
        out.push(Warning { text, tip: wrong.iter().map(line).collect::<Vec<_>>().join("\n"), soft: true, place: Place::Blitzball, fix: Some(Fix::BlitzSlots) });
    }
    let blitz = blitzball::problems(save);
    if let Some(first) = blitz.first() {
        let text = if blitz.len() == 1 { format!("Blitzball: {first}") } else { format!("Blitzball: {} things don't look like a normal save", blitz.len()) };
        out.push(Warning { text, tip: blitz.join("\n"), soft: true, place: Place::Blitzball, fix: None });
    }
    // The grey ones go last. The sort keeps the order otherwise.
    out.sort_by_key(|w| w.soft);
    out
}

fn hp_mp(save: &Save, out: &mut Vec<Warning>) {
    let off = stat_caps::mismatched(save);
    let Some(text) = hp_mp_text(&off) else { return };
    let names: Vec<_> = off.iter().map(|m| CHARACTERS[m.ch]).collect();
    out.push(Warning { text, tip: names.join(", "), soft: true, place: Place::Character(off[0].ch), fix: Some(Fix::HpMp) });
}

fn gauges(save: &Save, out: &mut Vec<Warning>) {
    let wrong = edit::wrong_gauges(save);
    let Some(text) = gauge_text(&wrong) else { return };
    let tip: Vec<_> = wrong.iter().map(|w| format!("{}: {}", CHARACTERS[w.ch], gauge_fix(w))).collect();
    out.push(Warning { text, tip: tip.join("\n"), soft: true, place: Place::Character(wrong[0].ch), fix: Some(Fix::Gauges) });
}

fn missing_overdrives(save: &Save, out: &mut Vec<Warning>) {
    let missing = overdrives::missing(save);
    let Some(text) = overdrive_text(&missing) else { return };
    let line = |m: &Missing| format!("{}: {} will be turned on", CHARACTERS[m.ch], m.flags.iter().map(|f| f.label).collect::<Vec<_>>().join(", "));
    let tip: Vec<_> = missing.iter().map(line).collect();
    out.push(Warning { text, tip: tip.join("\n"), soft: true, place: Place::Character(missing[0].ch), fix: Some(Fix::Overdrives) });
}

fn stats(save: &Save, out: &mut Vec<Warning>) {
    for (ch, who) in CHARACTERS.iter().enumerate().take(edit::FIRST_AEON) {
        let mut nodes_alone = vec![];
        // HP and MP of the party come below.
        for stat in edit::BASE_STATS.iter().filter(|s| ch >= sphere::PARTY || edit::BASE_STATS[2..].contains(s)) {
            let name = stat.short();
            let place = Place::Character(ch);
            let fix = Some(Fix::Stat { ch, stat });
            match stat_caps::overflow(save, ch, stat).filter(|o| o.total() > stat.max) {
                Some(o) if o.bonus >= stat.max => nodes_alone.push(name),
                Some(o) => out.push(Warning {
                    text: format!("{who}: {name} {}, maximum {}", o.total(), stat.max),
                    tip: format!("Base {} + sphere grid {}.", o.base, o.bonus),
                    soft: false,
                    place,
                    fix,
                }),
                None => {
                    if let Some(max) = stat_caps::over_base_max(save, ch, stat) {
                        let base = edit::read_stat(save, stat, ch).unwrap_or(0);
                        out.push(Warning {
                            text: format!("{who}: base {name} {base}. {}", recommended(max)),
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
                text: format!("{who}: the sphere grid alone goes over the maximum for {}", nodes_alone.join(", ")),
                tip: "A lower base stat doesn't change that. The game likely stops at the maximum.".into(),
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
            let (text, tip) = over_now(save, stat, &o);
            out.push(Warning { text: format!("{who}: {text}"), tip, soft: true, place: Place::Character(ch), fix: (!o.needs_armor()).then_some(Fix::Stat { ch, stat }) });
        }
    }
}

/// The base HP or MP to aim for in the end.
fn long_run(save: &Save, stat: &Stat) -> String {
    let what = stat.short();
    let nodes = stat_caps::grid_total(save, stat.label);
    match stat_caps::recommended_base(save, stat, stat.max) {
        Some(max) => format!("In the long run, with every {what} node active and Break {what} Limit armor: {} - {nodes} = {max} is the highest base that still counts. Max Stats sets that.", stat.max),
        None => format!("The {what} nodes on this sphere grid add up to {nodes}, which is over the limit even with Break {what} Limit armor."),
    }
}

/// What to say about base HP or MP that comes out over the limit now, and the numbers behind it.
pub fn over_now(save: &Save, stat: &Stat, o: &OverNow) -> (String, String) {
    let (what, limit) = (stat.short(), o.total.limit);
    let out = if o.break_armor { format!("Fix resets it to {}.", o.start) } else { format!("Equip Break {what} Limit armor, or reset it to {}.", o.start) };
    let text = match o.highest {
        Some(b) => format!("base {what} {} goes over {limit}, up to {b} fits now. {out} See Help.", o.total.base),
        None if o.needs_armor() => format!("base {what} {} needs Break {what} Limit armor to count in full. Without it, {what} stops at {limit}. See Help.", o.total.base),
        None => format!("base {what} {} is not needed, the active nodes reach {limit}. {out} See Help.", o.total.base),
    };
    let t = &o.total;
    let percent = if t.percent > 0 { format!(", and {}% more from armor", t.percent) } else { String::new() };
    let tip = format!("Now: base {} + {} from active nodes{percent} = {}. The game stops at {limit}.\n{}", t.base, t.nodes, t.uncut(), long_run(save, stat));
    (text, tip)
}

fn has(people: usize) -> &'static str {
    if people == 1 { "has" } else { "have" }
}

/// Aeon's Soul bonuses over the limit.
fn aeons(save: &Save, out: &mut Vec<Warning>) {
    let list = aeon::too_high(save);
    let mut who: Vec<usize> = list.iter().map(|t| t.ch).collect();
    who.dedup();
    let names = |who: &[usize]| name_list(&who.iter().map(|&ch| CHARACTERS[ch]).collect::<Vec<_>>());
    if !who.is_empty() {
        let line = |ch: usize| {
            let stats = list.iter().filter(|t| t.ch == ch).map(|t| {
                format!("{} {} (highest: {})", t.stat.short(), t.bonus, t.full)
            });
            format!("{}: {}", CHARACTERS[ch], stats.collect::<Vec<_>>().join(", "))
        };
        out.push(Warning {
            text: format!("{} {} an Aeon's Soul bonus that goes over the maximum. The extra does nothing", names(&who), has(who.len())),
            tip: format!("The game stops at the maximum, so nothing breaks.\n{}", who.iter().map(|&ch| line(ch)).collect::<Vec<_>>().join("\n")),
            soft: true,
            place: Place::Character(who[0]),
            fix: Some(Fix::AeonBonus),
        });
    }
}

/// Abilities of Yojimbo and the Magus Sisters, who can't learn any in the game.
fn aeon_abilities(save: &Save, out: &mut Vec<Warning>) {
    let list = abilities::unexpected(save);
    let names: Vec<_> = list.iter().map(|&(ch, _)| CHARACTERS[ch]).collect();
    let Some(&(first, _)) = list.first() else { return };
    let line = |(ch, known): &(usize, Vec<&abilities::GridAbility>)| {
        let known: Vec<_> = known.iter().map(|a| a.flag.label).collect();
        // Learn all gives 85.
        let more = if known.len() > 12 { format!(" and {} more", known.len() - 10) } else { String::new() };
        let shown = if more.is_empty() { &known[..] } else { &known[..10] };
        format!("{}: {}{more}", CHARACTERS[*ch], shown.join(", "))
    };
    out.push(Warning {
        text: format!("{} {} abilities the game normally doesn't give", name_list(&names), has(names.len())),
        tip: list.iter().map(line).collect::<Vec<_>>().join("\n"),
        soft: true,
        place: Place::Character(first),
        fix: Some(Fix::AeonAbilities),
    });
}

fn recommended(max: u32) -> String {
    format!("{max} is the recommended maximum. See Help.")
}

/// What there is to say about a base stat above `max` whose total is fine for now.
pub fn soft_tip(name: &str, max: u32, limit: u32) -> String {
    format!("{}\n{limit} - {} from every {name} node on this sphere grid = {max}", recommended(max), limit - max)
}

fn gear(save: &Save, out: &mut Vec<Warning>) {
    for e in eq::list() {
        let Ok(r) = Record::read(save, e.record) else { continue };
        if !r.occupied() {
            continue;
        }
        let item = if e.fixed { e.label } else { format!("{} in equipment {}", equipment::label(&r), e.label.to_lowercase()) };
        let mut add = |text: String, tip: String, soft: bool, fix: Option<Fix>| out.push(Warning { text, tip, soft, place: Place::Equipment(e.record), fix });
        if r.is_party() && eq::risky_look(r.appearance_code()) {
            add(format!("{item}: this look can freeze a battle"), equipment::NOT_PARTY_LOOK.into(), false, None);
        }
        let mut why: Vec<_> = (0..eq::AUTO_ABILITY_SLOTS).filter_map(|i| Some(format!("Ability {}: {}", i + 1, equipment::ability_caution(&r, i)?))).collect();
        why.extend(equipment::capacity_caution(&r).map(String::from));
        if !why.is_empty() {
            add(format!("{item}: abilities that don't fit"), why.join("\n"), true, None);
        }
        let repeated: Vec<_> = (0..eq::AUTO_ABILITY_SLOTS).filter(|&i| r.ability_repeated(i)).collect();
        if !repeated.is_empty() {
            let mut names: Vec<_> = repeated.iter().filter_map(|&i| Some(tables::find_memory(tables::AUTO_ABILITIES, &r.auto_ability_code(i))?.name)).collect();
            names.dedup();
            let slots: Vec<_> = repeated.iter().map(|i| format!("Ability {}: {}", i + 1, equipment::REPEATED)).collect();
            add(format!("{item}: {} more than once", name_list(&names)), slots.join("\n"), true, Some(Fix::RepeatedAbilities(e.record)));
        }
    }
}

fn party(save: &Save, out: &mut Vec<Warning>) {
    for slot in 0..CHARACTERS.len() {
        let Some((id, why)) = edit::party_member(save, slot).ok().and_then(|id| Some((id, characters::party_caution(save, id)?))) else { continue };
        let who = CHARACTERS.get(id as usize).copied().unwrap_or("Someone unknown");
        out.push(Warning {
            text: format!("{who} is in party slot {}", slot + 1),
            tip: why.into(),
            soft: true,
            place: Place::Character((id as usize).min(CHARACTERS.len() - 1)),
            fix: None,
        });
    }
}

impl Fix {
    fn label(self) -> &'static str {
        if self == Fix::Combine { "Combine" } else { "Fix" }
    }

    /// What the button does, with the numbers. Shown on hover.
    pub fn tip(self, save: &Save) -> String {
        match self {
            Fix::HpMp => "Sets their current HP and MP to the maximum, armor included. Saving does this too.".into(),
            Fix::Gauges => "Sets the maximum to what the game uses, 100 or 20 for an aeon, and lowers a gauge that is over it. Saving does this too.".into(),
            Fix::Overdrives => "Turns them back on. Saving does this too.".into(),
            Fix::AeonBonus => "Lowers each bonus to the highest that still counts.".into(),
            Fix::AeonAbilities => "Removes these abilities. Shield, Boost and Dismiss stay, and so does what the Magus Sisters do by themselves.".into(),
            Fix::RepeatedAbilities(_) => "Keeps the first one and empties the other slots. The slots stay free for another ability.".into(),
            Fix::Combine => items::COMBINE_TIP.into(),
            Fix::BlitzSlots => "Opens the technique slots each level gives, and closes the others. Techniques stay in their slots.".into(),
            Fix::Stat { ch, stat } => {
                let name = stat.short();
                let (who, limit) = (CHARACTERS[ch], stat.max);
                let base = edit::read_stat(save, stat, ch).unwrap_or(0);
                if let Some(o) = stat_caps::over_now(save, ch, stat) {
                    let armor = if o.break_armor { "" } else { "\nTo use the high value instead, equip the armor and leave this." };
                    return format!("Resets {who}'s base {name} from {base} to {}, the game's starting value. The nodes stay.{armor}", o.start);
                }
                // The same choice as `actions::fix_stat`: every node, or if those are too many, the activated ones.
                let (all, active) = (stat_caps::grid_total(save, stat.label), stat_caps::sphere_bonus(save, ch, stat.label));
                if ch >= sphere::PARTY {
                    format!("Lowers {who}'s base {name} from {base} to the maximum of {limit}.")
                } else if all >= limit {
                    format!("Lowers {who}'s base {name} from {base} to {}. With +{active} from the activated nodes, the total is {limit}.", limit.saturating_sub(active))
                } else {
                    format!(
                        "Activates every {name} node on the sphere grid for {who} (+{all}) and lowers base {name} from {base} to {}, for a total of {limit}.\nThe nodes show as pending until you save.",
                        limit - all
                    )
                }
            }
        }
    }
}

fn button_tip(list: &[Warning]) -> String {
    let soft = list.iter().filter(|w| w.soft).count();
    let count = |n: usize, what: &str| (n > 0).then(|| format!("{n} {what}"));
    [count(list.len() - soft, "can cause trouble in the game"), count(soft, "to review, nothing is broken")].into_iter().flatten().collect::<Vec<_>>().join("\n")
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
                        if ui.add(egui::Button::new(RichText::new(&w.text).color(color)).wrap()).on_hover_text(&w.tip).clicked() {
                            action = Some(Action::Go(w.place.clone()));
                        }
                    });
                    if let Some(fix) = w.fix {
                        // Menus draw buttons without a background; these should stand out from the text.
                        let b = egui::Button::new(RichText::new(fix.label()).strong().color(Color32::BLACK)).fill(level(w.soft)).min_size(egui::vec2(FIX_W, 0.0));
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
            Fix::HpMp => ("Current HP and MP now match the maximum".to_string(), self.sphere.pending.fix_hp_mp(save).map(|_| ())),
            Fix::Gauges => ("The overdrive gauges now have values the game uses".to_string(), edit::fix_gauges(save).map(|_| ())),
            Fix::Overdrives => ("The missing overdrives are on again".to_string(), overdrives::fix(save).map(|_| ())),
            Fix::Stat { ch, stat } => {
                let done = format!("{}'s {} now adds up to {}", edit::CHARACTERS[ch], stat.short(), stat.max);
                let result = self.sphere.pending.fix_stat(save, ch, stat);
                match stat.label {
                    "Base HP" | "Base MP" if ch < sphere::PARTY => {
                        (format!("{}'s {} is now {}", edit::CHARACTERS[ch], stat.label.replace("Base", "base"), edit::read_stat(save, stat, ch).unwrap_or(0)), result)
                    }
                    _ => (done, result),
                }
            }
            Fix::BlitzSlots => ("The technique slots now match the levels".to_string(), blitzball::fix_slots(save)),
            Fix::AeonBonus => {
                ("The aeons' bonuses now just reach the maximum".to_string(), self.sphere.pending.fix_aeons(save))
            }
            Fix::AeonAbilities => {
                ("Removed the abilities the game normally doesn't give".to_string(), abilities::remove_unexpected(save))
            }
            Fix::RepeatedAbilities(record) => {
                ("Emptied the slots with a repeated ability".to_string(), eq::empty_repeated_abilities(save, record))
            }
            Fix::Combine => ("Combined the duplicate inventory lines".to_string(), edit::combine_duplicates(save)),
        };
        self.status = match result {
            Ok(()) => {
                s.dirty = true;
                done
            }
            Err(e) => format!("Could not fix this: {e}"),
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
