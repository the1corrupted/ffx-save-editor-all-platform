//! Stress tests for undo and redo: every kind of edit and every field, then Revert, then all of it back.
//!
//! A new function that changes a save has to be listed in `one_of_each`, and `nothing_is_left_out` fails until it is.
//! `every_field` takes the fields from `ffx_core::schema`, so a new one there is tested without doing anything.

use crate::history::{History, Move, Snapshot, MAX_STEPS, MEMORY, MIN_STEPS};
use crate::tests::app::Test;
use crate::warnings::Fix;
use crate::tests::fixtures;
use crate::{characters, App};
use ffx_core::copying::Source;
use ffx_core::edit::{AURON, TIDUS, VALEFOR, YOJIMBO, YUNA};
use ffx_core::equipment::{self as eq, Record};
use ffx_core::language::Language;
use ffx_core::save::{Save, SAVE_LEN};
use ffx_core::schema::{self, Field, Kind, Role};
use ffx_core::tables::{self, Entry};
use ffx_core::{abilities, arrange, bundles, actions, aeon, arena, blitzball as blitz, chapter, edit, flags, misc, misc_flags, overdrives, shortcuts, sphere, unmapped};
use std::collections::BTreeSet;
use std::ops::Range;

pub struct Edit {
    pub name: String,
    /// The functions it calls, as "file::function".
    covers: &'static [&'static str],
    pub run: Box<dyn Fn(&mut App)>,
}

fn edit(name: impl Into<String>, covers: &'static [&'static str], run: impl Fn(&mut App) + 'static) -> Edit {
    Edit { name: name.into(), covers, run: Box::new(run) }
}

/// An edit in the save itself.
fn in_save<T>(covers: &'static [&'static str], run: impl Fn(&mut Save) -> Result<T, String> + 'static) -> Edit {
    edit(covers[0], covers, move |a| a.change(&run))
}

/// An edit that waits on the sphere grid.
fn on_grid(covers: &'static [&'static str], run: impl Fn(&mut crate::pending::Pending, &mut Save) + 'static) -> Edit {
    edit(covers[0], covers, move |a| run(&mut a.sphere.pending, &mut a.session.as_mut().unwrap().opened.save))
}

/// An entry that isn't the one stored.
fn another<'a>(table: &'a [Entry], now: &[u8]) -> &'a Entry {
    table.iter().find(|e| !e.code.is_empty() && !e.matches_memory(now)).unwrap()
}

/// Party gear nobody wears.
fn spare(s: &Save, armor: bool) -> usize {
    let free = |&i: &usize| Record::read(s, i).is_ok_and(|r| r.occupied() && r.equipped_on() == edit::NOBODY && r.owner() < 7 && r.is_armor() == armor);
    (0..eq::RECORDS).find(free).unwrap()
}

/// The later save with something for each button of the warnings menu to fix.
pub fn faulty() -> Vec<u8> {
    let mut file = fixtures::LATER.to_vec();
    let mut s = fixtures::save(&file);
    edit::write_stat(&mut s, &edit::CURRENT_HP, YUNA, 1).unwrap();
    edit::write_stat(&mut s, &edit::OVERDRIVE_GAUGE_MAX, YUNA, 7).unwrap();
    // Ifrit's Hellfire.
    s.set_bit(15802, 1, false).unwrap();
    // Ultima Fury, without the spell.
    s.set_bit(15793, 2, true).unwrap();
    let strength = edit::BASE_STATS.iter().find(|s| s.label == "Strength").unwrap();
    edit::write_stat(&mut s, strength, TIDUS, 255).unwrap();
    edit::write_stat(&mut s, strength, VALEFOR, 255).unwrap();
    edit::set_character_flag(&mut s, abilities::all()[0].flag, YOJIMBO, true).unwrap();
    s.set(blitz::SLOTS + 20, &[5]).unwrap();
    // Tidus knows the Jecht Shot in this save.
    misc_flags::JECHT_SHOT_CHALLENGE.write(&mut s, false).unwrap();
    let member = edit::party_member(&s, 0).unwrap();
    s.set(edit::PARTY_ORDER_OFFSET + 6, &[member]).unwrap();
    let first = s.get(edit::ITEM_CODES_OFFSET, 2).unwrap().to_vec();
    s.set(edit::ITEM_CODES_OFFSET + 2, &first).unwrap();
    s.set(blitz::TOURNAMENT_STATUS, &[23]).unwrap();
    shortcuts::celestials().unwrap()[1].add(&mut s).unwrap();
    // For the actions that reset something.
    for off in [765, 766, 1022, 1023, 1075, 1090] {
        s.set(off, &[0xFF]).unwrap();
    }
    // A bit on an empty node, which the game never leaves.
    let empty = (0..sphere::NODE_SLOTS).find(|&n| sphere::node_type(&s, n) == Ok(sphere::EMPTY_NODE)).unwrap();
    s.set_bit(sphere::node_offset(empty) + 1, AURON, true).unwrap();
    // The same ability on two nodes.
    let stat = (0..sphere::NODE_SLOTS).rfind(|&n| sphere::is_stat(sphere::node_type(&s, n).unwrap())).unwrap();
    s.set(sphere::node_offset(stat), &[abilities::all()[5].node]).unwrap();
    s.finalize(true);
    file[..SAVE_LEN].copy_from_slice(s.bytes());
    file
}

/// An empty Monster Arena, so that catching something changes it whatever was edited before.
fn none_caught(s: &mut Save) -> Result<(), String> {
    ffx_core::monsters::ARENA.iter().flat_map(|g| g.fields).try_for_each(|f| f.write(s, 0).map(drop))
}

/// One edit of every kind the editor has.
pub fn one_of_each() -> Vec<Edit> {
    let strength = edit::BASE_STATS.iter().find(|s| s.label == "Strength").unwrap();
    let mut all = vec![
        // The warnings menu.
        edit("Fix the technique slots", &["blitzball::fix_slots"], |a| a.fix(Fix::BlitzSlots)),
        edit("Fix the Jecht Shot's flag", &["blitzball::win_jecht_shot_challenge"], |a| a.fix(Fix::JechtShot)),
        edit("Fix the celestial weapons' flags", &["celestial::mark"], |a| a.fix(Fix::Celestials)),
        edit("Fix the gauges", &["edit::fix_gauges"], |a| a.fix(Fix::Gauges)),
        edit("Fix the overdrives", &["overdrives::fix"], |a| a.fix(Fix::Overdrives)),
        edit("Fix the Furies", &["overdrives::remove_unearned"], |a| a.fix(Fix::Furies)),
        edit("Fix a stat", &["pending::fix_stats", "pending::edit_with_stats", "actions::fix_stat"], move |a| a.fix(Fix::Stat { ch: TIDUS, stat: strength })),
        edit("A higher base HP", &["stat_caps::follow_maximum"], |a| a.change(|s| edit::write_stat(s, &edit::BASE_HP, AURON, 2000))),
        edit("Fix the aeons", &["pending::fix_aeons", "aeon::fix"], |a| a.fix(Fix::AeonBonus)),
        edit("Fix the aeons' abilities", &["abilities::remove_unexpected"], |a| a.fix(Fix::AeonAbilities)),
        edit("Fix the misplaced abilities", &["pending::stage", "abilities::put_back"], |a| a.fix(Fix::MisplacedAbilities)),
        edit("Combine duplicates", &["edit::combine_duplicates"], |a| a.fix(Fix::Combine)),
        edit("Fix HP and MP", &["pending::fix_hp_mp", "stat_caps::fill"], |a| a.fix(Fix::HpMp)),
        // Characters.
        in_save(&["edit::write_stat"], |s| edit::write_stat(s, &edit::STRENGTH, AURON, 77)),
        in_save(&["edit::write_gauge_max"], |s| edit::write_gauge_max(s, AURON, 150)),
        in_save(&["edit::write_stat"], |s| {
            let max = edit::read_stat(s, &edit::OVERDRIVE_GAUGE_MAX, AURON)?;
            let full = edit::read_stat(s, &edit::OVERDRIVE_GAUGE, AURON)? == max;
            edit::write_stat(s, &edit::OVERDRIVE_GAUGE, AURON, if full { 1 } else { max })
        }),
        in_save(&["edit::set_affection"], |s| edit::set_affection(s, YUNA, 77)),
        in_save(&["aeon::set_summoned_before"], |s| aeon::set_summoned_before(s, VALEFOR + 1, true)),
        in_save(&["actions::set_activation", "edit::set_activation"], |s| actions::set_activation(s, AURON, 16)),
        in_save(&["edit::set_overdrive_mode"], |s| edit::set_overdrive_mode(s, AURON, 3)),
        in_save(&["actions::set_party"], |s| {
            let mut order = std::array::from_fn(|slot| edit::party_member(s, slot).unwrap());
            order[3] = 13;
            actions::set_party(s, order)
        }),
        in_save(&["actions::pick_for_party_slot"], |s| actions::pick_for_party_slot(s, 1, edit::NOBODY)),
        in_save(&["actions::swap_party_members"], |s| actions::swap_party_members(s, 0, 1)),
        edit("Fix who is in the party twice", &["actions::empty_repeated_party_members"], |a| a.fix(Fix::RepeatedMembers)),
        in_save(&["misc::set_character_name"], |s| misc::set_character_name(s, YUNA, "Lenne")),
        in_save(&["misc::set_yojimbo_answered"], |s| misc::set_yojimbo_answered(s, !misc::yojimbo_answered(s))),
        in_save(&["aeon::set_base"], |s| {
            let base = aeon::OwnStats::as_stored(s).base(edit::FIRST_AEON, &edit::STRENGTH).ok_or("no aeon")?;
            aeon::set_base(s, edit::FIRST_AEON, &edit::STRENGTH, if base == 100 { 101 } else { 100 })
        }),
        in_save(&["aeon::write_bonus", "aeon::set_stat"], |s| {
            let own = aeon::OwnStats::read(s);
            aeon::set_stat(s, &own, VALEFOR + 1, &edit::DEFENSE, 9)
        }),
        edit("Learn an overdrive mode", &["overdrive_modes::set_learned"], |a| {
            let s = &mut a.session.as_mut().unwrap().opened.save;
            a.chars.mode_counts.set_learned(s, AURON, 5, edit::character_flag(s, &flags::OVERDRIVE_MODE_FLAGS[5], AURON) == Ok(false)).unwrap();
        }),
        edit("Pick an overdrive mode", &["overdrive_modes::pick"], |a| {
            a.chars.mode_counts.pick(&mut a.session.as_mut().unwrap().opened.save, AURON, 13).unwrap();
        }),
        edit("An overdrive mode's count", &["overdrive_modes::set_count"], |a| {
            a.chars.mode_counts.set_count(&mut a.session.as_mut().unwrap().opened.save, AURON, 6, 123).unwrap();
        }),
        edit("One character's overdrive modes", &["actions::get_all_overdrive_modes"], |a| {
            actions::get_all_overdrive_modes(&mut a.session.as_mut().unwrap().opened.save, &mut a.chars.mode_counts, 3).unwrap();
        }),
        edit("Get all overdrive modes", &["actions::get_all_overdrive_modes_everyone"], |a| {
            actions::get_all_overdrive_modes_everyone(&mut a.session.as_mut().unwrap().opened.save, &mut a.chars.mode_counts).unwrap();
        }),
        edit("An aeon's ability", &["edit::set_character_flag"], |a| abilities_of(a, VALEFOR, 3)),
        in_save(&["actions::only_tidus_in_party"], actions::only_tidus_in_party),
        in_save(&["actions::set_activation_everyone"], |s| actions::set_activation_everyone(s, 17)),
        // Items.
        in_save(&["edit::add_item"], |s| edit::add_item(s, tables::ITEMS.iter().find(|e| e.code[0] == 0x20 && edit::inventory(s).unwrap().iter().all(|i| !e.matches_memory(&[i.index, i.kind]))).unwrap(), 5)),
        in_save(&["edit::set_slot_quantity"], |s| {
            let n = edit::inventory_slot(s, 0)?.quantity;
            edit::set_slot_quantity(s, 0, if n == 50 { 51 } else { 50 })
        }),
        in_save(&["edit::sort_by_type"], |s| edit::sort_by_type(s, !edit::is_sorted_by_type(s, true))),
        in_save(&["edit::set_slot_item"], |s| edit::set_slot_item(s, 0, tables::find_memory(tables::ITEMS, &edit::EMPTY_SLOT).unwrap())),
        in_save(&["edit::max_owned_quantities"], edit::max_owned_quantities),
        in_save(&["actions::get_99_of_every_item"], actions::get_99_of_every_item),
        in_save(&["edit::clear_inventory"], edit::clear_inventory),
        in_save(&["bundles::add", "edit::add_items"], |s| bundles::add(s, bundles::BUNDLES[0].items)),
        edit("A key item", &["bits::write"], |a| a.change(|s| misc_flags::KEY_ITEMS[8].write(s, !misc_flags::KEY_ITEMS[8].is_on(s)?))),
        in_save(&["actions::get_all_key_items"], actions::get_all_key_items),
        // The save holds every primer, so take one away first.
        edit("A primer taken away", &["bits::write"], |a| a.change(|s| actions::PRIMERS[0].write(s, false))),
        in_save(&["actions::get_key_items"], |s| actions::get_key_items(s, actions::PRIMERS)),
        // Equipment.
        in_save(&["equipment::set_damage_formula"], |s| eq::set_damage_formula(s, spare(s, false), 99)),
        in_save(&["equipment::set_attack_power"], |s| eq::set_attack_power(s, spare(s, false), 99)),
        in_save(&["equipment::set_critical"], |s| eq::set_critical(s, spare(s, false), 99)),
        in_save(&["equipment::set_auto_ability"], |s| {
            let i = spare(s, false);
            eq::set_auto_ability(s, i, 0, another(tables::AUTO_ABILITIES, &Record::read(s, i)?.auto_ability_code(0)))
        }),
        in_save(&["equipment::reset_attack_and_critical"], |s| {
            eq::set_critical(s, spare(s, false), 50)?;
            eq::reset_attack_and_critical(s)?;
            eq::set_critical(s, spare(s, false), 51)
        }),
        in_save(&["equipment::reset_risky_attack"], |s| {
            eq::set_attack_power(s, spare(s, false), 250)?;
            eq::reset_risky_attack(s)?;
            eq::set_attack_power(s, spare(s, false), 98)
        }),
        in_save(&["equipment::reset_damage_formulas"], |s| {
            eq::set_damage_formula(s, spare(s, false), 17)?;
            eq::reset_damage_formulas(s)?;
            eq::set_damage_formula(s, spare(s, false), 2)
        }),
        in_save(&["equipment::empty_zero_abilities"], |s| {
            let i = spare(s, false);
            let zeros = tables::find_name(tables::AUTO_ABILITIES, "Nothing").unwrap();
            let ability = another(tables::AUTO_ABILITIES, &Record::read(s, i)?.auto_ability_code(0));
            eq::set_auto_ability(s, i, 0, ability)?;
            eq::set_auto_ability(s, i, 1, zeros)?;
            eq::empty_zero_abilities(s)
        }),
        in_save(&["equipment::empty_repeated_abilities"], |s| {
            let i = spare(s, false);
            let ability = another(tables::AUTO_ABILITIES, &Record::read(s, i)?.auto_ability_code(0));
            (0..2).try_for_each(|slot| eq::set_auto_ability(s, i, slot, ability))?;
            eq::empty_repeated_abilities(s, i)
        }),
        in_save(&["equipment::set_capacity"], |s| {
            let i = spare(s, false);
            eq::set_capacity(s, i, if Record::read(s, i)?.capacity() == 4 { 3 } else { 4 })
        }),
        in_save(&["equipment::set_appearance"], |s| {
            let i = spare(s, false);
            eq::set_appearance(s, i, another(tables::EQUIPMENT_APPEARANCE, &Record::read(s, i)?.appearance_code()))
        }),
        in_save(&["equipment::set_name"], |s| {
            let i = spare(s, false);
            let r = Record::read(s, i)?;
            eq::set_name(s, i, r.name_table().unwrap().iter().find(|e| !e.matches_memory(&r.name_code())).unwrap())
        }),
        in_save(&["equipment::set_owner"], |s| {
            let i = spare(s, false);
            eq::set_owner(s, i, (Record::read(s, i)?.owner() + 1) % 7)
        }),
        in_save(&["equipment::set_equipped_on"], |s| {
            let i = spare(s, false);
            eq::set_equipped_on(s, i, Record::read(s, i)?.owner())
        }),
        in_save(&["equipment::set_name_linked"], |s| {
            let i = spare(s, true);
            let r = Record::read(s, i)?;
            eq::set_name_linked(s, i, &r.name_table().unwrap()[0])
        }),
        in_save(&["equipment::set_owner_linked"], |s| {
            let i = spare(s, true);
            eq::set_owner_linked(s, i, (Record::read(s, i)?.owner() + 1) % 7)
        }),
        in_save(&["equipment::set_appearance_linked"], |s| {
            let i = spare(s, true);
            let r = Record::read(s, i)?;
            eq::set_appearance_linked(s, i, tables::EQUIPMENT_APPEARANCE.iter().find(|e| eq::look_fit((r.owner() + 1) % 7, true, e) == eq::LookFit::Own).unwrap())
        }),
        in_save(&["equipment::set_armor_linked"], |s| eq::set_armor_linked(s, spare(s, true), false)),
        in_save(&["equipment::add_copy"], |s| eq::add_copy(s, &Record::read(s, spare(s, false))?)),
        in_save(&["arrange::sort"], |s| arrange::sort(s, arrange::SortBy::Character, true)),
        in_save(&["shortcuts::add"], |s| shortcuts::pieces(0)?[0].add(s)),
        in_save(&["equipment::paste"], |s| eq::paste(s, spare(s, false), &Record::read(s, spare(s, true))?)),
        in_save(&["equipment::set_armor"], |s| eq::set_armor(s, spare(s, true), false)),
        in_save(&["equipment::set_occupied"], |s| eq::set_occupied(s, spare(s, false), false)),
        // Last, because the ones above need an item that nobody wears.
        in_save(&["arrange::delete"], |s| arrange::delete(s, spare(s, false))),
        in_save(&["arrange::remove_unequipped"], arrange::remove_unequipped),
        // Misc / Flags.
        edit("Gil", &["misc::write"], |a| a.change(|s| misc::GIL_FIELD.write(s, 123_456))),
        edit("Game time", &[], |a| a.change(|s| misc::PLAY_TIME_FIELD.write(s, 654_321))),
        edit("A story flag", &[], |a| a.change(|s| misc_flags::STORY[0].write(s, !misc_flags::STORY[0].is_on(s)?))),
        edit("An overdrive", &["overdrives::set_on"], |a| a.change(|s| overdrives::set_on(s, &flags::OVERDRIVES[2], !s.bit(flags::OVERDRIVES[2].offset, flags::OVERDRIVES[2].bit)?))),
        edit("An unmapped value", &["unmapped::write"], |a| {
            a.change(|s| {
                let v = unmapped::at(697).unwrap();
                v.write(s, v.read(s) ^ 1)
            })
        }),
        // Monster Arena.
        in_save(&["arena::catch"], |s| none_caught(s).and_then(|()| arena::catch(s, &[8], 2))),
        in_save(&["arena::catch_for"], |s| none_caught(s).and_then(|()| arena::catch_for(s, 13))),
        in_save(&["arena::catch_all"], |s| none_caught(s).and_then(|()| arena::catch_all(s, 4))),
        in_save(&["arena::set_beaten"], |s| arena::set_beaten(s, 3, !arena::beaten(s, 3))),
        in_save(&["arena::set_met"], |s| arena::set_met(s, !arena::is_met(s))),
        in_save(&["arena::set_open"], |s| arena::set_open(s, !arena::is_open(s))),
        in_save(&["arena::repair"], |s| {
            // The owner thinks he made it, but it isn't on the list to fight.
            arena::CREATIONS[0].unlocked.write(s, false)?;
            arena::CREATIONS[0].unlocked.bits[1].write(s, true)?;
            // Repairing takes that back, so something else has to change too.
            let list = &arena::CREATIONS[1].unlocked.bits[0];
            list.write(s, !list.is_on(s)?)?;
            arena::repair(s)
        }),
        // Blitzball.
        in_save(&["blitzball::set_level"], |s| blitz::set_level(s, 5, 42)),
        edit("Blitzball experience", &["schema::write"], |a| a.change(|s| blitz::EXPERIENCE.write(s, 5, 4321))),
        in_save(&["blitzball::set_found"], |s| blitz::set_found(s, 5, 9, !blitz::found(s, 5, 9))),
        in_save(&["blitzball::set_known"], |s| blitz::set_known(s, 5, 9, !blitz::knows(s, 5, 9))),
        in_save(&["blitzball::equip"], |s| blitz::equip(s, 5, 0, 12)),
        edit("Discard a player's techniques", &["blitzball::restore_techs"], |a| {
            let from = a.session.as_ref().unwrap().saved.clone();
            a.change(|s| blitz::restore_techs(s, &from, 5))
        }),
        in_save(&["blitzball::learn_all"], |s| blitz::learn_all(s, 7..8)),
        in_save(&["blitzball::find_all"], |s| blitz::find_all(s, 7..8)),
        in_save(&["blitzball::max_levels"], |s| blitz::max_levels(s, 7..8)),
        in_save(&["blitzball::sign"], |s| {
            let p = (0..blitz::PLAYERS).find(|&p| blitz::team_of(s, p).is_none() && blitz::blocked(s, blitz::AUROCHS, 6, p).is_none());
            blitz::sign(s, blitz::AUROCHS, 6, p.unwrap())
        }),
        in_save(&["blitzball::release"], |s| {
            let mut places = (0..blitz::TEAMS.len()).flat_map(|t| (0..blitz::ROSTER).map(move |p| (t, p)));
            let (team, place) = places.find(|&(t, p)| p < blitz::team_len(s, t) && blitz::release_blocked(s, t, p).is_none()).unwrap();
            blitz::release(s, team, place)
        }),
        in_save(&["blitzball::set_games_won"], |s| blitz::set_games_won(s, 1234)),
        edit("A blitzball prize", &[], |a| a.change(|s| s.set(blitz::PRIZES[0].1, &[7, 0]))),
        edit("The league's round", &[], |a| a.change(|s| s.set(blitz::LEAGUE_ROUND, &[s.u8(blitz::LEAGUE_ROUND)? ^ 1]))),
        in_save(&["blitzball::new_bracket"], blitz::new_bracket),
        in_save(&["blitzball::set_bracket_team"], |s| blitz::set_bracket_team(s, 0, 3)),
        in_save(&["blitzball::set_winner"], |s| blitz::set_winner(s, blitz::Match::First, blitz::Match::First.teams(s)[0])),
        in_save(&["blitzball::set_status"], |s| blitz::set_status(s, 20)),
        edit("Goals in the tournament", &[], |a| a.change(|s| blitz::TOURNAMENT_GOALS.write(s, 5, 3))),
        in_save(&["blitzball::reset_tournament"], blitz::reset_tournament),
        in_save(&["blitzball::import_players"], |s| blitz::import_players(s, &fixtures::early())),
        edit("The language", &[], |a| a.session.as_mut().unwrap().language = Some(Language::German)),
        // Changes that wait on the sphere grid.
        on_grid(&["pending::clean_empty"], |p, s| assert!(p.clean_empty(s) > 0)),
        on_grid(&["pending::toggle"], |p, s| p.toggle(s, stat_node(s, AURON), AURON)),
        on_grid(&["pending::switch"], |p, s| p.switch(s, stat_node(s, 3), 3, true)),
        on_grid(&["pending::toggle_lock"], |p, s| assert!(p.toggle_lock(s, (0..sphere::NODE_SLOTS).find(|&n| sphere::is_lock(sphere::node_type(s, n).unwrap())).unwrap()))),
        on_grid(&["pending::move_to"], |p, s| p.move_to(s, AURON, 5, true)),
        on_grid(&["pending::walk_and_open"], |p, s| p.walk_and_open(s, TIDUS, 300)),
        on_grid(&["pending::clear_trails"], |p, s| p.clear_trails(s, TIDUS)),
        on_grid(&["pending::set_contents"], |p, s| p.set_contents(s, stat_node(s, AURON), sphere::EMPTY_NODE)),
        on_grid(&["pending::reset", "sphere::reset_nodes"], |p, s| p.reset(s).unwrap()),
        on_grid(&["pending::put_back"], |p, s| p.put_back(s, stat_node(s, AURON))),
        edit("Learn an ability", &["pending::edit", "abilities::set"], |a| abilities_of(a, TIDUS, 40)),
        edit("Discard a character's abilities", &["abilities::restore"], |a| {
            let s = a.session.as_mut().unwrap();
            characters::discard_abilities(&mut s.opened.save, &s.saved, &mut a.sphere.pending, TIDUS).unwrap();
        }),
        edit("Max Stats", &["actions::max_stats", "aeon::max_bonuses", "pending::keep_route"], |a| {
            characters::max_stats(&mut a.session.as_mut().unwrap().opened.save, &mut a.sphere.pending, &[YUNA, VALEFOR]).unwrap();
        }),
        on_grid(&["actions::max_base_stats"], |p, s| _ = p.edit_with_stats(s, |s| actions::max_base_stats(s, TIDUS)).unwrap()),
        on_grid(&["pending::discard"], |p, s| assert!(p.discard(s))),
        on_grid(&["pending::build", "auto_build::apply"], |p, s| {
            let c = chapter::all().pop().unwrap();
            p.build(s, &c.auto_build(s).unwrap()).unwrap();
        }),
        // Chapter skip.
        edit("Catch up", &["strength::give", "strength::change_levels"], |a| a.change(|s| chapter::all().pop().unwrap().catch_up(s).give(s))),
        edit("Supplies", &["supplies::give"], |a| a.change(|s| chapter::all().pop().unwrap().shortfall(s).give(s))),
        edit("Chapter Skip", &["chapter::apply"], |a| a.change(|s| { chapter::all()[60].apply(s); Ok(()) })),
        in_save(&["chapter::new_game_plus"], chapter::new_game_plus),
        // The sphere grid's Actions menu, which changes the save at once.
        in_save(&["sphere::set_node_type"], |s| sphere::set_node_type(s, 10, if sphere::node_type(s, 10)? == 2 { 3 } else { 2 })),
        in_save(&["sphere::activate_all"], |s| sphere::activate_all(s, Some(AURON))),
        in_save(&["sphere::deactivate_all"], |s| sphere::deactivate_all(s, Some(AURON))),
        in_save(&["sphere::set_category"], |s| sphere::set_category(s, Some(3), sphere::CATEGORIES[2].1, sphere::CATEGORIES[2].2, true)),
        edit("Activate All Links", &["sphere::set_all_links"], |a| a.change(|s| sphere::set_all_links(s, Some(AURON), true))),
        edit("Deactivate All Links", &[], |a| a.change(|s| sphere::set_all_links(s, None, false))),
        in_save(&["sphere::scramble"], |s| {
            let mut random = sphere::SplitMix(1);
            sphere::scramble(s, sphere::CATEGORIES[0].1, sphere::CATEGORIES[0].2, &mut |n| random.below(n))
        }),
        in_save(&["sphere::minimize_stat_nodes"], sphere::minimize_stat_nodes),
        in_save(&["sphere::maximize_stat_nodes"], sphere::maximize_stat_nodes),
        in_save(&["sphere::delete_lock_nodes"], sphere::delete_lock_nodes),
        in_save(&["sphere::delete_stat_nodes"], sphere::delete_stat_nodes),
        in_save(&["sphere::max_sphere_grid"], sphere::max_sphere_grid),
        in_save(&["sphere::delete_non_ability_nodes"], sphere::delete_non_ability_nodes),
        in_save(&["sphere::delete_ability_nodes"], sphere::delete_ability_nodes),
        edit("Max Sphere Grid again", &[], |a| a.change(sphere::max_sphere_grid)),
        in_save(&["sphere::delete_all_nodes"], sphere::delete_all_nodes),
        // Still pending at the end.
        edit("Two stat nodes", &[], |a| a.change(|s| [20, 21].into_iter().try_for_each(|n| sphere::set_node_type(s, n, 2)))),
        Edit { name: "Unlock one".into(), ..on_grid(&["pending::toggle"], |p, s| p.toggle(s, 20, AURON)) },
        Edit { name: "Move someone".into(), ..on_grid(&["pending::move_to"], |p, s| p.move_to(s, YUNA, 21, false)) },
    ];
    // Details › Compare.
    type Kind = fn(Source) -> bool;
    let clones: [(&str, Kind); 7] = [
        ("Clone a stat", |w| matches!(w, Source::Stat(..))),
        ("Clone a name", |w| matches!(w, Source::Name(_))),
        ("Clone an ability", |w| matches!(w, Source::Ability(..))),
        ("Clone an overdrive mode", |w| matches!(w, Source::LearnedMode(..))),
        ("Clone an item", |w| matches!(w, Source::Items { .. })),
        ("Clone a key item", |w| matches!(w, Source::KeyItem(_))),
        ("Clone equipment", |w| matches!(w, Source::Equipment(_))),
    ];
    all.extend(clones.map(|(name, kind)| edit(name, &["copying::copy"], move |a| clone_one(a, kind))));
    for a in actions::MISC_ACTIONS {
        // Some only do something once.
        all.insert(60, edit(a.label, &[], move |app| app.change(a.run)));
    }
    all
}

/// Clone the first value of a kind that isn't the same in the early save, with the button's own code.
fn clone_one(a: &mut App, kind: fn(Source) -> bool) {
    let other = fixtures::early();
    let now = a.snapshot().unwrap().applied();
    let found = ffx_core::changes::compare(&other, &now).unwrap().changes;
    let differs = |&what: &Source| {
        let mut new = now.clone();
        ffx_core::copying::copy(what, &other, &mut new, &mut a.chars.mode_counts.clone()).is_ok() && new.bytes() != now.bytes()
    };
    let what = found.groups().iter().flat_map(|(_, lines)| lines.iter()).filter_map(|l| l.source).filter(|&w| kind(w)).find(differs);
    a.details.set_other(other);
    a.clone_value(what.unwrap());
    a.details.unload();
}

/// A stat node this character hasn't activated.
fn stat_node(s: &Save, ch: usize) -> usize {
    (0..sphere::NODE_SLOTS).find(|&n| sphere::is_stat(sphere::node_type(s, n).unwrap()) && sphere::activated(s, n, ch) == Ok(false)).unwrap()
}

/// Switch one ability, the way the Abilities card does.
fn abilities_of(a: &mut App, ch: usize, i: usize) {
    let s = &mut a.session.as_mut().unwrap().opened.save;
    let ability = &abilities::all()[i..i + 1];
    let on = edit::character_flag(s, ability[0].flag, ch).unwrap();
    characters::set_abilities(s, &mut a.sphere.pending, &[ch], ability, !on).unwrap();
}

/// Everything the editor writes that is no edit of its own.
const NO_EDIT: [(&str, &str); 16] = [
    ("aeon::follow_yuna", "goes along with an edit of Yuna or the battles"),
    ("session::edit", "hands the save to whatever edits it"),
    ("abilities::sync", "runs when a file is opened and after Discard"),
    ("edit::clear_empty_slot_quantities", "runs when the file is written"),
    ("actions::sync_copies", "runs when the file is written"),
    ("actions::sync_wetsuit", "goes along with an edit under Misc / Flags"),
    ("language::apply", "runs when the file is written; the pick itself is an edit"),
    ("trails::walk", "writes the pending changes when the file is written"),
    ("sphere::walk", "writes what Auto-build walked when the file is written"),
    ("sphere::change_types", "writes the pending changes when the file is written"),
    ("sphere::change_nodes", "writes the pending changes when the file is written"),
    ("sphere::set_position", "writes the pending changes when the file is written"),
    ("sphere::set_travelled", "writes the pending changes when the file is written"),
    ("pending::apply", "writes the pending changes when the file is written"),
    ("pending::yield_to", "goes along with an edit in the sphere grid's Actions menu"),
    ("pending::prune", "forgets pending changes that the save has by now"),
];

/// The public functions in some source code whose line contains `takes`.
fn functions<'a>(file: &'a str, code: &'a str, takes: &'a str) -> impl Iterator<Item = String> + 'a {
    let lines = code.lines().filter_map(|l| l.trim_start().strip_prefix("pub fn "));
    lines.filter(move |l| {
        assert!(l.contains(')'), "{file}: put the arguments on one line, or this test can't see them: {l}");
        l.contains(takes)
    })
    .map(move |l| format!("{file}::{}", l.split(['(', '<']).next().unwrap()))
}

/// Every function that changes a save, or what is pending, is in `one_of_each` or has a reason not to be.
#[test]
fn nothing_is_left_out() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = BTreeSet::new();
    for file in std::fs::read_dir(source.join("../../ffx-core/src")).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        if path.extension().is_some_and(|e| e == "rs") {
            let code = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            found.extend(functions(&name, &code, "&mut Save"));
        }
    }
    let code = std::fs::read_to_string(source.join("pending.rs")).unwrap().replace("\r\n", "\n");
    let pending = code.split("\nimpl Pending {").nth(1).unwrap().split("\n}").next().unwrap();
    found.extend(functions("pending", pending, "&mut self"));
    assert!(found.len() > 100, "the source code moved: {found:?}");

    let listed: BTreeSet<String> = one_of_each().iter().flat_map(|e| e.covers).copied().chain(NO_EDIT.map(|(f, _)| f)).map(String::from).collect();
    let missing: Vec<_> = found.difference(&listed).collect();
    assert!(missing.is_empty(), "add an edit to `one_of_each` for {missing:?}");
    let gone: Vec<_> = listed.difference(&found).collect();
    assert!(gone.is_empty(), "no longer in the code: {gone:?}");
}

/// The party order has one way in, whatever changes it.
#[test]
fn only_set_party_writes_the_party_order() {
    let core = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ffx-core/src");
    let mut found = vec![];
    for dir in [core, std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")] {
        for file in std::fs::read_dir(dir).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            if !name.ends_with(".rs") {
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            let writes = |l: &&str| l.contains("PARTY_ORDER") && [".set(", ".write(", "byte(", "set_uint(", "set_bit("].iter().any(|w| l.contains(w));
            found.extend(code.lines().filter(writes).map(|l| format!("{name}: {}", l.trim())));
        }
    }
    assert_eq!(found, ["actions.rs: s.set(PARTY_ORDER_OFFSET, &order)?;"]);
}

/// What differs, for a message. Nothing if the two are the same, byte for byte.
pub fn difference(a: &Snapshot, b: &Snapshot) -> Option<String> {
    let bytes: Vec<usize> = if a.save.bytes() == b.save.bytes() { vec![] } else { (0..SAVE_LEN).filter(|&i| a.save.bytes()[i] != b.save.bytes()[i]).collect() };
    let mut out = vec![];
    if !bytes.is_empty() {
        out.push(format!("{} bytes from {} on", bytes.len(), bytes[0]));
    }
    // Taken apart so that something new in a snapshot has to be compared here too.
    let Snapshot { save: _, pending, language, counts } = a;
    for (same, what) in [(*pending == b.pending, "pending grid changes"), (*language == b.language, "language"), (*counts == b.counts, "overdrive mode counts")] {
        if !same {
            out.push(what.to_string());
        }
    }
    (!out.is_empty()).then(|| out.join(", "))
}

pub fn assert_same(a: &Snapshot, b: &Snapshot, when: &str) {
    if let Some(d) = difference(a, b) {
        panic!("{when}: {d} differ");
    }
}

/// One edit of every kind, Revert, and Undo brings all of them back at once. Then one step at a time back to the
/// file as it was opened, and forward to the end again.
#[test]
fn every_kind_of_edit_comes_back_after_revert() {
    let mut t = Test::with(&faulty());
    let mut states = vec![t.app.now()];
    let (mut idle, mut missed) = (vec![], vec![]);
    for e in one_of_each() {
        let (before, steps) = (t.app.now(), t.app.history.len(Move::Undo));
        (e.run)(&mut t.app);
        // The aeons' totals go along with Yuna, and current HP and MP with the maximum, in the same step.
        t.app.record(Default::default());
        let edited = t.app.now();
        t.frame(vec![]);
        assert_same(&t.app.now(), &edited, &format!("drawing after {}", e.name));
        if difference(&before, &edited).is_none() {
            idle.push(e.name);
        } else if t.app.history.len(Move::Undo) != steps + 1 {
            missed.push(e.name);
        }
        states.push(edited);
    }
    assert!(idle.is_empty(), "these changed nothing, so they test nothing: {idle:?}");
    assert!(missed.is_empty(), "not a step: {missed:?}");
    let end = states.last().unwrap().clone();
    assert!(!end.pending.is_empty() && end.language != states[0].language);

    let steps = t.app.history.len(Move::Undo);
    t.click("Revert");
    assert_same(&t.app.now(), &states[0], "after Revert");
    assert!(!t.app.unsaved());
    assert_eq!(t.app.history.len(Move::Undo), steps + 1, "Revert is one step");
    t.undo();
    assert_same(&t.app.now(), &end, "after undoing Revert");
    assert!(t.app.unsaved());

    for (i, want) in states.iter().enumerate().rev().skip(1) {
        t.app.go(Move::Undo);
        t.frame(vec![]);
        assert_same(&t.app.now(), want, &format!("undoing to step {i}"));
    }
    assert!(t.app.history.next(Move::Undo).is_none() && !t.app.unsaved());
    for (i, want) in states.iter().enumerate().skip(1) {
        t.app.go(Move::Redo);
        t.frame(vec![]);
        assert_same(&t.app.now(), want, &format!("redoing to step {i}"));
    }
    // Revert itself can be redone as well.
    t.redo();
    assert_same(&t.app.now(), &states[0], "redoing Revert");
    assert!(t.app.history.next(Move::Redo).is_none() && t.folder.untouched());
}

/// Changes everything in a save, one value at a time: every field and switch of `schema`, then every unmapped value. `each` runs
/// an edit and is told which bytes belong to the value, as a number with a limit can't change its highest byte. What
/// `Save::finalize` writes into every file is left out.
///
/// With `all`, every value gets its turn. For numbers over 255 those are the powers of two, the numbers beside them,
/// and the limit, and for a code all of its table.
pub fn every_field(s: &mut Save, all: bool, mut each: impl FnMut(&mut Save, Range<usize>, &dyn Fn(&mut Save))) {
    for f in schema::fields().filter(|f| f.role != Role::Stamp) {
        for at in f.offsets() {
            let bytes = at..at + f.size;
            match f.kind {
                Kind::Number | Kind::Float | Kind::Code(_) => {
                    let one = Field { offset: at, rows: [(1, 0); 2], ..*f };
                    for v in numbers(&one, s, all) {
                        each(s, bytes.clone(), &|s| assert_eq!(one.write(s, 0, v), Ok(v)));
                    }
                }
                Kind::Bits(_) | Kind::Flags(_) => {
                    let bits = f.bits();
                    for bit in (0..8 * f.size).filter(|bit| bits[bit / 8] >> (bit % 8) & 1 == 1) {
                        switch(s, at, bit, bytes.clone(), all, &mut each);
                    }
                }
                Kind::Text => each(s, bytes.clone(), &|s| s.bytes_mut()[bytes.clone()].iter_mut().for_each(|b| *b = !*b)),
            }
        }
    }
    for (at, bit) in schema::switches() {
        switch(s, at, bit, at..at, all, &mut each);
    }
    for v in unmapped::values() {
        let bytes = v.offset..v.offset + v.size;
        let new = if all { some_numbers(v.max()) } else { vec![!v.read(s) & v.max()] };
        for n in new {
            each(s, bytes.clone(), &|s| v.write(s, n).unwrap());
        }
    }
}

/// What to put in a number or code.
fn numbers(f: &Field, s: &Save, all: bool) -> Vec<u32> {
    match f.kind {
        Kind::Code(table) if all && f.size > 1 => table.iter().filter(|e| e.code.len() == f.size).map(|e| e.memory_bytes().iter().rev().fold(0, |n, &b| n << 8 | u32::from(b))).collect(),
        _ if all => some_numbers(f.max),
        _ => vec![if f.read(s, 0) == f.max { f.max - 1 } else { f.max }],
    }
}

/// All numbers up to a small `max`, or some up to a high one.
fn some_numbers(max: u32) -> Vec<u32> {
    if max < 256 {
        return (0..=max).collect();
    }
    (0..32).map(|b| 1 << b).flat_map(|n: u32| [n - 1, n, n + 1]).filter(|&n| n < max).chain([max]).collect()
}

/// Switch a bit, and with `all` back again.
fn switch(s: &mut Save, at: usize, bit: usize, bytes: Range<usize>, all: bool, each: &mut impl FnMut(&mut Save, Range<usize>, &dyn Fn(&mut Save))) {
    let on = s.bit(at, bit).unwrap();
    each(s, bytes.clone(), &|s| s.set_bit(at, bit, !on).unwrap());
    if all {
        each(s, bytes, &|s| s.set_bit(at, bit, on).unwrap());
    }
}

/// Every field of the editor changed, one after the other, which is far more than the history holds. Revert still
/// comes back whole, and so do as many steps as are kept.
#[test]
fn every_field_comes_back_after_revert() {
    /// Edits in one step. One each would take minutes.
    const TOGETHER: usize = 25;
    let mut t = Test::new();
    let start = t.app.now();
    let mut s = start.save.clone();
    let mut touched = vec![false; SAVE_LEN];
    let (mut edits, mut states) = (0, vec![]);
    every_field(&mut s, false, |s, field, run| {
        let before = s.bytes().to_vec();
        run(s);
        assert!(s.bytes() != before, "an edit at {field:?} did nothing");
        touched[field].fill(true);
        // Whole blocks first: comparing every byte after each of the edits is slow without optimization.
        for ((touched, a), b) in touched.chunks_mut(128).zip(before.chunks(128)).zip(s.bytes().chunks(128)).filter(|((_, a), b)| a != b) {
            for (touched, (a, b)) in touched.iter_mut().zip(a.iter().zip(b)) {
                *touched |= a != b;
            }
        }
        edits += 1;
        if edits % TOGETHER == 0 {
            t.app.change(|open| {
                *open = s.clone();
                Ok(())
            });
            t.app.record(Default::default());
            // With the aeons' totals and the current HP and MP that went along.
            states.push(t.app.opened().clone());
        }
    });

    let stamp = |i| schema::fields().any(|f| f.role == Role::Stamp && f.span().contains(&i));
    let left: Vec<usize> = (0..SAVE_LEN).filter(|&i| !touched[i] && !stamp(i)).collect();
    assert!(left.is_empty(), "the bytes at {left:?} are neither in `schema` nor among the unmapped values");

    assert!(edits > 30_000 && states.len() > MAX_STEPS);
    assert_eq!(t.app.history.len(Move::Undo), MAX_STEPS);
    let end = t.app.now();
    t.app.revert();
    assert_same(&t.app.now(), &start, "after Revert");
    assert_eq!(t.app.history.len(Move::Undo), MAX_STEPS, "one step more, and the oldest one less");
    t.app.go(Move::Undo);
    assert_same(&t.app.now(), &end, "after undoing Revert");
    let mut kept: Vec<_> = states.iter().rev().take(MAX_STEPS).collect();
    for want in &kept[1..] {
        t.app.go(Move::Undo);
        assert!(t.app.opened().bytes() == want.bytes());
    }
    assert!(t.app.history.next(Move::Undo).is_none() && t.app.unsaved(), "what came before is only in the file");
    kept.pop();
    for want in kept.iter().rev() {
        t.app.go(Move::Redo);
        assert!(t.app.opened().bytes() == want.bytes());
    }
    t.app.go(Move::Redo);
    assert_same(&t.app.now(), &start, "redoing Revert");
}

/// An edit the list of changes doesn't mention is a step too: the links on the sphere grid, or a player's technique slots.
#[test]
fn an_edit_that_no_list_shows_is_a_step() {
    let links = |s: &mut Save| sphere::set_all_links(s, None, true);
    let slots = |s: &mut Save| s.set(blitz::SLOTS + 20, &[5]);
    for run in [links as fn(&mut Save) -> Result<(), String>, slots] {
        let mut t = Test::new();
        let start = t.app.now();
        t.app.change(run);
        t.frame(vec![]);
        let edited = t.app.now();
        t.app.go(Move::Undo);
        assert_same(&t.app.now(), &start, "undoing it");
        assert!(!t.app.unsaved());
        // On its own, so that Revert has nothing else to be a step for.
        t.app.go(Move::Redo);
        t.click("Revert");
        assert_same(&t.app.now(), &start, "after Revert");
        t.undo();
        assert_same(&t.app.now(), &edited, "after undoing Revert");
        // Making it ends what could be redone.
        t.app.go(Move::Undo);
        t.app.change(run);
        t.frame(vec![]);
        assert!(t.app.history.next(Move::Redo).is_none());
    }
}

/// The history keeps at most `MAX_STEPS`, fewer if they take a lot of memory, but never fewer than `MIN_STEPS`.
#[test]
fn the_history_has_a_minimum_and_a_maximum() {
    let mut now = Test::new().app.now();
    let fill = |now: &mut Snapshot, steps: u32| {
        let mut h = History::new(now.clone());
        for i in 1..=steps {
            misc::GIL_FIELD.write(&mut now.save, i).unwrap();
            h.record(now.clone(), None, None, None);
        }
        // The latest are the ones kept, in order.
        let kept = h.len(Move::Undo);
        for i in 1..=kept as u32 {
            assert_eq!(misc::GIL_FIELD.read(&h.go(Move::Undo).unwrap().0.save), Ok(steps - i));
        }
        assert!(h.go(Move::Undo).is_none() && h.len(Move::Redo) == kept, "going back drops nothing");
        kept
    };
    misc::GIL_FIELD.write(&mut now.save, 0).unwrap();
    assert_eq!(fill(&mut now, MAX_STEPS as u32), MAX_STEPS);
    misc::GIL_FIELD.write(&mut now.save, 0).unwrap();
    assert_eq!(fill(&mut now, MAX_STEPS as u32 + 7), MAX_STEPS);

    // Everything on the sphere grid, for everyone, pending and then not: the most a step can take.
    sphere::deactivate_all(&mut now.save, None).unwrap();
    sphere::set_all_links(&mut now.save, None, false).unwrap();
    let nothing = now.clone();
    now.pending.stage(&now.save, |s| {
        sphere::max_sphere_grid(s)?;
        sphere::activate_all(s, None)?;
        sphere::set_all_links(s, None, true)
    }).unwrap();
    let states = [nothing, now];
    let mut h = History::new(states[0].clone());
    for i in 1..=MAX_STEPS {
        h.record(states[i % 2].clone(), None, None, None);
    }
    let (kept, costs) = (h.len(Move::Undo), h.costs());
    let memory: usize = costs.iter().sum();
    assert!((MIN_STEPS..MAX_STEPS).contains(&kept), "{kept} steps of {} bytes", costs[0]);
    assert!(memory <= MEMORY && memory + costs[0] > MEMORY, "as many as fit: {memory}");
    for i in (0..kept).rev() {
        assert_same(&h.go(Move::Undo).unwrap().0, &states[(MAX_STEPS - kept + i) % 2], "undoing a large step");
    }
}
