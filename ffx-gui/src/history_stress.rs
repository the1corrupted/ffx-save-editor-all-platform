//! Stress tests for undo and redo: every kind of edit and every field, then Revert, then all of it back.
//!
//! A new function that changes a save has to be listed in `one_of_each`, and a new field has to be changed by
//! `every_field`. `nothing_is_left_out` and `every_byte_is_covered` fail until they are.

use crate::history::{History, Move, Snapshot, MAX_STEPS, MEMORY, MIN_STEPS};
use crate::history_tests::Test;
use crate::warnings::Fix;
use crate::{characters, fixtures, App};
use ffx_core::copying::Source;
use ffx_core::edit::{AURON, TIDUS, VALEFOR, YOJIMBO, YUNA};
use ffx_core::equipment::{self as eq, Record};
use ffx_core::language::Language;
use ffx_core::save::{Save, SAVE_LEN};
use ffx_core::tables::{self, Entry};
use ffx_core::{abilities, arrange, bundles, actions, aeon, blitzball as blitz, chapter, edit, flags, misc, misc_flags, monsters, overdrives, shortcuts, sphere, unmapped};
use std::collections::BTreeSet;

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
    edit(covers[0], covers, move |a| change(a, &run))
}

/// An edit that waits on the sphere grid.
fn on_grid(covers: &'static [&'static str], run: impl Fn(&mut crate::pending::Pending, &mut Save) + 'static) -> Edit {
    edit(covers[0], covers, move |a| run(&mut a.sphere.pending, &mut a.session.as_mut().unwrap().opened.save))
}

pub fn change<T>(a: &mut App, run: impl Fn(&mut Save) -> Result<T, String>) {
    let s = a.session.as_mut().unwrap();
    run(&mut s.opened.save).unwrap();
    s.dirty = true;
}

pub fn save(a: &App) -> &Save {
    &a.session.as_ref().unwrap().opened.save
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
    file[..SAVE_LEN].copy_from_slice(&s.buf);
    file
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
        edit("Fix a stat", &["pending::fix_stat", "pending::edit_with_stats", "actions::fix_stat"], move |a| a.fix(Fix::Stat { ch: TIDUS, stat: strength })),
        edit("Fix the aeons", &["pending::fix_aeons", "aeon::fix"], |a| a.fix(Fix::AeonBonus)),
        edit("Fix the aeons' abilities", &["abilities::remove_unexpected"], |a| a.fix(Fix::AeonAbilities)),
        edit("Fix the misplaced abilities", &["pending::stage", "abilities::put_back"], |a| a.fix(Fix::MisplacedAbilities)),
        edit("Combine duplicates", &["edit::combine_duplicates"], |a| a.fix(Fix::Combine)),
        edit("Fix HP and MP", &["pending::fix_hp_mp", "stat_caps::fill"], |a| a.fix(Fix::HpMp)),
        // Characters.
        in_save(&["edit::write_stat"], |s| edit::write_stat(s, &edit::STRENGTH, AURON, 77)),
        in_save(&["edit::write_gauge_max"], |s| edit::write_gauge_max(s, AURON, 150)),
        in_save(&["edit::write_gauge"], |s| {
            let max = edit::read_stat(s, &edit::OVERDRIVE_GAUGE_MAX, AURON)?;
            let full = edit::read_stat(s, &edit::OVERDRIVE_GAUGE, AURON)? == max;
            edit::write_gauge(s, AURON, if full { 1 } else { max })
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
        in_save(&["aeon::write_bonus", "aeon::set_stat"], |s| {
            let own = aeon::OwnStats::read(s);
            aeon::set_stat(s, &own, VALEFOR + 1, &edit::DEFENSE, 9)
        }),
        edit("Learn an overdrive mode", &["overdrive_modes::set_learned"], |a| {
            let s = &mut a.session.as_mut().unwrap().opened.save;
            a.chars.mode_counts.set_learned(s, AURON, 5, edit::character_flag(s, &flags::OVERDRIVE_MODE_FLAGS[5], AURON) == Ok(false)).unwrap();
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
        edit("A key item", &["bits::write"], |a| change(a, |s| misc_flags::KEY_ITEMS[8].write(s, !misc_flags::KEY_ITEMS[8].java_checked(s)?))),
        in_save(&["actions::get_all_key_items"], actions::get_all_key_items),
        // The save holds every primer, so take one away first.
        edit("A primer taken away", &["bits::write"], |a| change(a, |s| actions::PRIMERS[0].write(s, false))),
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
        in_save(&["arrange::remove_unequipped"], arrange::remove_unequipped),
        // Misc / Flags.
        edit("Gil", &["misc::write"], |a| change(a, |s| misc::GIL_FIELD.write(s, 123_456))),
        edit("Game time", &[], |a| change(a, |s| misc::PLAY_TIME_FIELD.write(s, 654_321))),
        edit("A story flag", &[], |a| change(a, |s| misc_flags::STORY[0].write(s, !misc_flags::STORY[0].java_checked(s)?))),
        edit("An overdrive", &["overdrives::set_on"], |a| change(a, |s| overdrives::set_on(s, &flags::OVERDRIVES[2], !s.bit(flags::OVERDRIVES[2].offset, flags::OVERDRIVES[2].bit)?))),
        edit("An unmapped value", &["unmapped::write"], |a| {
            change(a, |s| {
                let v = unmapped::at(697).unwrap();
                v.write(s, v.read(s) ^ 1)
            })
        }),
        // Blitzball.
        in_save(&["blitzball::set_level"], |s| blitz::set_level(s, 5, 42)),
        edit("Blitzball experience", &["blitzball::write"], |a| change(a, |s| blitz::EXPERIENCE.write(s, 5, 4321))),
        in_save(&["blitzball::set_found"], |s| blitz::set_found(s, 5, 9, !blitz::found(s, 5, 9))),
        in_save(&["blitzball::set_known"], |s| blitz::set_known(s, 5, 9, !blitz::knows(s, 5, 9))),
        in_save(&["blitzball::equip"], |s| blitz::equip(s, 5, 0, 12)),
        edit("Discard a player's techniques", &["blitzball::restore_techs"], |a| {
            let from = a.session.as_ref().unwrap().saved.clone();
            change(a, |s| blitz::restore_techs(s, &from, 5))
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
        edit("A blitzball prize", &[], |a| change(a, |s| s.set(blitz::PRIZES[0].1, &[7, 0]))),
        edit("The league's round", &[], |a| change(a, |s| s.set(blitz::LEAGUE_ROUND, &[s.u8(blitz::LEAGUE_ROUND)? ^ 1]))),
        in_save(&["blitzball::new_bracket"], blitz::new_bracket),
        in_save(&["blitzball::set_bracket_team"], |s| blitz::set_bracket_team(s, 0, 3)),
        in_save(&["blitzball::set_winner"], |s| blitz::set_winner(s, blitz::Match::First, blitz::Match::First.teams(s)[0])),
        in_save(&["blitzball::set_status"], |s| blitz::set_status(s, 20)),
        edit("Goals in the tournament", &[], |a| change(a, |s| blitz::TOURNAMENT_GOALS.write(s, 5, 3))),
        in_save(&["blitzball::reset_tournament"], blitz::reset_tournament),
        in_save(&["blitzball::import_players"], |s| blitz::import_players(s, &fixtures::save(fixtures::EARLY))),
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
            characters::discard_abilities(&mut s.opened.save, &s.saved, &mut a.sphere.pending, TIDUS);
        }),
        edit("Max Stats", &["actions::max_stats", "aeon::max_bonuses", "pending::keep_route"], |a| {
            characters::max_stats(&mut a.session.as_mut().unwrap().opened.save, &mut a.sphere.pending, &[YUNA, VALEFOR]);
        }),
        on_grid(&["pending::discard"], |p, s| assert!(p.discard(s))),
        on_grid(&["pending::build", "auto_build::apply"], |p, s| {
            let c = chapter::all().pop().unwrap();
            p.build(s, &c.auto_build(s).unwrap()).unwrap();
        }),
        // Chapter skip.
        edit("Catch up", &["strength::give", "strength::change_levels"], |a| change(a, |s| chapter::all().pop().unwrap().catch_up(s).give(s))),
        edit("Supplies", &["supplies::give"], |a| change(a, |s| chapter::all().pop().unwrap().shortfall(s).give(s))),
        edit("Chapter Skip", &["chapter::apply"], |a| change(a, |s| { chapter::all()[60].apply(s); Ok(()) })),
        in_save(&["chapter::new_game_plus"], chapter::new_game_plus),
        // The sphere grid's Actions menu, which changes the save at once.
        in_save(&["sphere::set_node_type"], |s| sphere::set_node_type(s, 10, if sphere::node_type(s, 10)? == 2 { 3 } else { 2 })),
        in_save(&["sphere::activate_all"], |s| sphere::activate_all(s, Some(AURON))),
        in_save(&["sphere::deactivate_all"], |s| sphere::deactivate_all(s, Some(AURON))),
        in_save(&["sphere::set_category"], |s| sphere::set_category(s, Some(3), sphere::CATEGORIES[2].1, sphere::CATEGORIES[2].2, true)),
        edit("Activate All Links", &["sphere::set_all_links"], |a| change(a, |s| sphere::set_all_links(s, Some(AURON), true))),
        edit("Deactivate All Links", &[], |a| change(a, |s| sphere::set_all_links(s, None, false))),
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
        edit("Max Sphere Grid again", &[], |a| change(a, sphere::max_sphere_grid)),
        in_save(&["sphere::delete_all_nodes"], sphere::delete_all_nodes),
        // Still pending at the end.
        edit("Two stat nodes", &[], |a| change(a, |s| [20, 21].into_iter().try_for_each(|n| sphere::set_node_type(s, n, 2)))),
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
        all.insert(60, edit(a.label, &[], move |app| change(app, a.run)));
    }
    all
}

/// Clone the first value of a kind that isn't the same in the early save, with the button's own code.
fn clone_one(a: &mut App, kind: fn(Source) -> bool) {
    let other = fixtures::save(fixtures::EARLY);
    let now = a.snapshot().unwrap().applied();
    let found = ffx_core::changes::compare(&other, &now).unwrap().changes;
    let differs = |&what: &Source| {
        let mut new = now.clone();
        ffx_core::copying::copy(what, &other, &mut new, &mut a.chars.mode_counts.clone()).is_ok() && new.buf != now.buf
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
    characters::set_abilities(s, &mut a.sphere.pending, &[ch], ability, !on);
}

/// Everything the editor writes that is no edit of its own.
const NO_EDIT: [(&str, &str); 15] = [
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
        if path.extension().is_some_and(|e| e == "rs") && name != "fixtures" {
            let code = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            found.extend(functions(&name, code.split("#[cfg(test)]\nmod tests").next().unwrap(), "&mut Save"));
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
            if !name.ends_with(".rs") || name.contains("test") || name.starts_with("history_") {
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
            let code = code.split("#[cfg(test)]\nmod tests").next().unwrap();
            let writes = |l: &&str| l.contains("PARTY_ORDER_OFFSET") && [".set(", "byte(", "set_uint(", "set_bit("].iter().any(|w| l.contains(w));
            found.extend(code.lines().filter(writes).map(|l| format!("{name}: {}", l.trim())));
        }
    }
    assert_eq!(found, ["actions.rs: s.set(PARTY_ORDER_OFFSET, &order)?;"]);
}

/// What differs, for a message. Nothing if the two are the same, byte for byte.
pub fn difference(a: &Snapshot, b: &Snapshot) -> Option<String> {
    let bytes: Vec<usize> = if a.save.buf == b.save.buf { vec![] } else { (0..SAVE_LEN).filter(|&i| a.save.buf[i] != b.save.buf[i]).collect() };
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
    let mut t = Test::with("undo-stress", &faulty());
    let now = |t: &Test| t.app.snapshot().unwrap();
    let mut states = vec![now(&t)];
    let (mut idle, mut missed) = (vec![], vec![]);
    for e in one_of_each() {
        let (before, steps) = (now(&t), t.app.history.len(Move::Undo));
        (e.run)(&mut t.app);
        let edited = now(&t);
        t.frame(vec![]);
        assert_same(&now(&t), &edited, &format!("drawing after {}", e.name));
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
    assert_same(&now(&t), &states[0], "after Revert");
    assert!(!t.app.unsaved());
    assert_eq!(t.app.history.len(Move::Undo), steps + 1, "Revert is one step");
    t.undo();
    assert_same(&now(&t), &end, "after undoing Revert");
    assert!(t.app.unsaved());

    for (i, want) in states.iter().enumerate().rev().skip(1) {
        t.app.go(Move::Undo);
        t.frame(vec![]);
        assert_same(&now(&t), want, &format!("undoing to step {i}"));
    }
    assert!(t.app.history.next(Move::Undo).is_none() && !t.app.unsaved());
    for (i, want) in states.iter().enumerate().skip(1) {
        t.app.go(Move::Redo);
        t.frame(vec![]);
        assert_same(&now(&t), want, &format!("redoing to step {i}"));
    }
    // Revert itself can be redone as well.
    t.redo();
    assert_same(&now(&t), &states[0], "redoing Revert");
    assert!(t.app.history.next(Move::Redo).is_none() && t.folder.untouched());
}

/// Changes every field, one at a time. `each` runs an edit and is told which bytes belong to the field, as a number
/// with a limit can't change its highest byte.
///
/// With `all`, every value a field can take gets its turn. For numbers over 255 those are the powers of two, the
/// numbers beside them, and the limit.
pub fn every_field(s: &mut Save, all: bool, mut each: impl FnMut(&mut Save, std::ops::Range<usize>, &dyn Fn(&mut Save))) {
    let mut number = |s: &mut Save, off: usize, size: usize, max: u32, write: &dyn Fn(&mut Save, u32)| {
        let now = s.uint(off, size).unwrap();
        let values = match all {
            false => vec![if now == max { max - 1 } else { max }],
            true if max < 256 => (0..=max).collect(),
            true => (0..32).map(|b| 1 << b).flat_map(|n: u32| [n - 1, n, n + 1]).filter(|&n| n < max).chain([max]).collect(),
        };
        for v in values {
            each(s, off..off + size, &|s| write(s, v));
        }
    };
    // The characters' numbers, and what stands for them in the save.
    for ch in 0..edit::CHARACTER_COUNT {
        for st in edit::CHARACTER_STATS {
            number(s, edit::char_offset(st.offset, ch), st.size, edit::stat_limit(st, ch), &|s, v| drop(edit::write_stat(s, st, ch, v)));
        }
        number(s, edit::char_offset(edit::OVERDRIVE_GAUGE_MAX.offset, ch), 1, 255, &|s, v| drop(edit::write_gauge_max(s, ch, v)));
        if ch < edit::AFFECTION_CHARACTERS {
            number(s, edit::AFFECTION_OFFSET + 4 * ch, 4, u32::MAX, &|s, v| edit::set_affection(s, ch, v).unwrap());
        }
        for (i, c) in flags::OVERDRIVE_MODE_COUNTERS.iter().enumerate() {
            number(s, edit::char_offset(c.offset, ch), c.size, 65535, &|s, v| ffx_core::overdrive_modes::Counts::default().set_count(s, ch, i, v).unwrap());
        }
        number(s, edit::char_offset(edit::ACTIVATION_OFFSET, ch), 1, 17, &|s, v| edit::set_activation(s, ch, v as u8).unwrap());
        number(s, edit::char_offset(edit::OVERDRIVE_MODE_OFFSET, ch), 1, 19, &|s, v| edit::set_overdrive_mode(s, ch, v as u8).unwrap());
        number(s, edit::PARTY_ORDER_OFFSET + ch, 1, 17, &|s, v| s.set(edit::PARTY_ORDER_OFFSET + ch, &[v as u8]).unwrap());
    }
    for (i, f) in misc::GROUPS.iter().chain(monsters::ARENA).flat_map(|g| g.fields).enumerate() {
        number(s, f.offset, f.size(), f.max().min(1000 + i as u32), &|s, v| drop(f.write(s, v)));
    }
    for i in 0..edit::INVENTORY_SLOTS {
        number(s, edit::ITEM_QUANTITIES_OFFSET + i, 1, 99, &|s, v| s.set(edit::ITEM_QUANTITIES_OFFSET + i, &[v as u8]).unwrap());
    }
    for p in 0..blitz::PLAYERS {
        for st in [blitz::LEVEL, blitz::EXPERIENCE, blitz::CONTRACT, blitz::SALARY, blitz::LEAGUE_GOALS, blitz::TOURNAMENT_GOALS] {
            number(s, st.offset(p), st.size, st.max, &|s, v| st.write(s, p, v).unwrap());
        }
        for slot in 0..blitz::TECH_SLOTS {
            number(s, blitz::equipped_offset(p, slot), 1, 60, &|s, v| s.set(blitz::equipped_offset(p, slot), &[v as u8]).unwrap());
        }
    }
    for t in 0..blitz::TEAMS.len() {
        for st in [blitz::WINS, blitz::LOSSES] {
            number(s, st.offset(t), st.size, st.max, &|s, v| st.write(s, t, v).unwrap());
        }
        for place in 0..blitz::ROSTER {
            number(s, blitz::member_offset(t, place), 1, 60, &|s, v| s.set(blitz::member_offset(t, place), &[v as u8]).unwrap());
        }
    }
    let codes = blitz::PRIZES.map(|(_, off)| (off, 2)).into_iter().chain([(blitz::LEAGUE_ROUND, 1), (blitz::TOURNAMENT_STATUS, 1)]);
    for (off, size) in codes.chain((0..6).map(|i| (blitz::bracket_offset(i), 1))).chain(blitz::Match::ALL.map(|m| (m.offset(), 1))) {
        number(s, off, size, 29, &|s, v| s.set_uint(off, size, v).unwrap());
    }
    for ch in 0..sphere::PARTY {
        number(s, sphere::POSITIONS + 2 * ch, 2, 859, &|s, v| sphere::set_position(s, ch, v).unwrap());
    }
    for v in unmapped::values() {
        number(s, v.offset, v.size, v.max(), &|s, new| v.write(s, if v.mapped == 0 { new } else if all { new & v.max() } else { !v.read(s) }).unwrap());
    }

    // Switches.
    let mut switch = |s: &mut Save, off: usize, bit: usize, run: &dyn Fn(&mut Save, bool)| {
        let on = !s.bit(off, bit).unwrap();
        each(s, off..off, &|s| run(s, on));
        if all {
            each(s, off..off, &|s| run(s, !on));
        }
    };
    for ch in 0..edit::CHARACTER_COUNT {
        for f in flags::CHARACTER_ABILITIES.iter().chain(flags::OVERDRIVE_MODE_FLAGS) {
            switch(s, edit::char_offset(f.offset, ch), f.bit, &|s, on| edit::set_character_flag(s, f, ch, on).unwrap());
        }
    }
    for f in flags::OVERDRIVES.iter().chain(flags::SPECIAL_ABILITIES) {
        switch(s, f.offset, f.bit, &|s, on| s.set_bit(f.offset, f.bit, on).unwrap());
    }
    for (p, t) in (0..blitz::PLAYERS).flat_map(|p| (1..=blitz::TECHS).map(move |t| (p, t))) {
        for found in [false, true] {
            let (off, bit) = blitz::tech_flag(p, t, found);
            switch(s, off, bit, &|s, on| if found { blitz::set_found(s, p, t, on) } else { blitz::set_known(s, p, t, on) }.unwrap());
        }
    }
    for f in misc_flags::KEY_ITEMS.iter().chain(misc::GROUPS.iter().flat_map(|g| g.flags)) {
        let on = !f.java_checked(s).unwrap();
        each(s, 0..0, &|s| drop(f.write(s, on)));
        if all {
            each(s, 0..0, &|s| drop(f.write(s, !on)));
        }
    }

    // Lists.
    for (i, e) in (0..edit::INVENTORY_SLOTS).zip(tables::ITEMS.iter().filter(|e| e.code[0] == 0x20).cycle()) {
        each(s, edit::ITEM_CODES_OFFSET + 2 * i..edit::ITEM_CODES_OFFSET + 2 * i + 2, &|s| s.set(edit::ITEM_CODES_OFFSET + 2 * i, &[!e.id(), 0x20]).unwrap());
    }
    for i in 0..eq::RECORDS {
        let start = eq::record_offset(i);
        for byte in start..start + eq::RECORD_LEN {
            each(s, byte..byte, &|s| s.set_bit(byte, 0, !s.bit(byte, 0).unwrap()).unwrap());
            for v in (0..=255).filter(|_| all) {
                each(s, byte..byte, &|s| s.set(byte, &[v]).unwrap());
            }
        }
    }
    for ch in 0..edit::CHARACTER_COUNT {
        let name = misc::name_offset(ch);
        each(s, name..name + misc::NAME_SLOT, &|s| misc::set_character_name(s, ch, "ABCDEFGHIJKLMNOP").unwrap());
        for armor in [false, true] {
            let off = eq::worn_offset(ch, armor);
            each(s, off..off, &|s| s.set(off, &[!s.u8(off).unwrap()]).unwrap());
        }
        for total in edit::BASE_STATS.iter().map(aeon::total_stat) {
            let off = edit::char_offset(total.offset, ch);
            each(s, off..off + total.size, &|s| s.set_uint(off, total.size, !s.uint(off, total.size).unwrap()).unwrap());
        }
    }
    for n in 0..sphere::NODE_SLOTS {
        let off = sphere::node_offset(n);
        each(s, off..off + 2, &|s| s.set(off, &[s.u8(off).unwrap() % 100 + 2, s.u8(off + 1).unwrap() ^ 0x7F]).unwrap());
    }
    for (byte, v) in (0..2 * sphere::NODE_SLOTS).flat_map(|b| (0..=255).map(move |v| (sphere::NODES + b, v))).filter(|_| all) {
        each(s, byte..byte, &|s| s.set(byte, &[v]).unwrap());
    }
    for i in (0..edit::INVENTORY_SLOTS).filter(|_| all) {
        for e in tables::ITEMS.iter().filter(|e| e.code.len() == 2) {
            each(s, 0..0, &|s| s.set(edit::ITEM_CODES_OFFSET + 2 * i, &e.memory_bytes()).unwrap());
        }
    }
    for link in 0..sphere::LINK_COUNT {
        each(s, 0..0, &|s| s.set(sphere::LINKS + link, &[s.u8(sphere::LINKS + link).unwrap() ^ 0x7F]).unwrap());
    }
}

/// Bytes no field changes by itself, because the editor works them out from other fields or writes them with the file.
const WORKED_OUT: [(std::ops::Range<usize>, &str); 16] = [
    (5..12, "the party on the load screen"),
    (12..13, "the language, which `one_of_each` picks"),
    (16..20, "the game time on the load screen"),
    (20..24, "the gil on the load screen"),
    (26..28, "the CRC"),
    (31..32, "written with the language"),
    (32..48, "the description"),
    (3212..3213, "how many Al Bhed primers there are"),
    (3252..3258, "the size of each blitzball team"),
    (5566..5626, "the technique slots of each player, from the level"),
    (5794..5796, "the teams of the consolation match"),
    (5958..5972, "lines on the tournament's bracket"),
    (15693..15694, "which sphere grid it is"),
    (15694..15695, "written with the language"),
    (16384..16385, "the editor's marker"),
    (25844..25846, "the CRC again"),
];

/// Every field of the editor changed, one after the other, which is far more than the history holds. Revert still
/// comes back whole, and so do as many steps as are kept.
#[test]
fn every_field_comes_back_after_revert() {
    /// Edits in one step. One each would take minutes.
    const TOGETHER: usize = 25;
    let mut t = Test::new("undo-every-field");
    let start = t.app.snapshot().unwrap();
    let mut s = start.save.clone();
    let mut touched = vec![false; SAVE_LEN];
    let (mut edits, mut states) = (0, vec![]);
    every_field(&mut s, false, |s, field, run| {
        let before = s.buf.clone();
        run(s);
        assert!(s.buf != before, "an edit at {field:?} did nothing");
        touched[field].fill(true);
        // Whole blocks first: comparing every byte after each of the edits is slow without optimization.
        for ((touched, a), b) in touched.chunks_mut(128).zip(before.chunks(128)).zip(s.buf.chunks(128)).filter(|((_, a), b)| a != b) {
            for (touched, (a, b)) in touched.iter_mut().zip(a.iter().zip(b)) {
                *touched |= a != b;
            }
        }
        edits += 1;
        if edits % TOGETHER == 0 {
            change(&mut t.app, |open| {
                *open = s.clone();
                Ok(())
            });
            t.app.record(Default::default());
            states.push(s.clone());
        }
    });

    let worked_out = |i| WORKED_OUT.iter().any(|(r, _)| r.contains(&i));
    let left: Vec<usize> = (0..SAVE_LEN).filter(|&i| !touched[i] && !worked_out(i)).collect();
    assert!(left.is_empty(), "`every_field` doesn't change the bytes at {left:?}: is there a new field?");

    assert!(edits > 30_000 && states.len() > MAX_STEPS);
    assert_eq!(t.app.history.len(Move::Undo), MAX_STEPS);
    let end = t.app.snapshot().unwrap();
    t.app.revert();
    assert_same(&t.app.snapshot().unwrap(), &start, "after Revert");
    assert_eq!(t.app.history.len(Move::Undo), MAX_STEPS, "one step more, and the oldest one less");
    t.app.go(Move::Undo);
    assert_same(&t.app.snapshot().unwrap(), &end, "after undoing Revert");
    let mut kept: Vec<_> = states.iter().rev().take(MAX_STEPS).collect();
    for want in &kept[1..] {
        t.app.go(Move::Undo);
        assert!(save(&t.app).buf == want.buf);
    }
    assert!(t.app.history.next(Move::Undo).is_none() && t.app.unsaved(), "what came before is only in the file");
    kept.pop();
    for want in kept.iter().rev() {
        t.app.go(Move::Redo);
        assert!(save(&t.app).buf == want.buf);
    }
    t.app.go(Move::Redo);
    assert_same(&t.app.snapshot().unwrap(), &start, "redoing Revert");
}

/// An edit the list of changes doesn't mention is a step too: the links on the sphere grid, or a player's technique slots.
#[test]
fn an_edit_that_no_list_shows_is_a_step() {
    let links = |s: &mut Save| sphere::set_all_links(s, None, true);
    let slots = |s: &mut Save| s.set(blitz::SLOTS + 20, &[5]);
    for run in [links as fn(&mut Save) -> Result<(), String>, slots] {
        let mut t = Test::new("undo-unlisted");
        let start = t.app.snapshot().unwrap();
        change(&mut t.app, run);
        t.frame(vec![]);
        let edited = t.app.snapshot().unwrap();
        t.app.go(Move::Undo);
        assert_same(&t.app.snapshot().unwrap(), &start, "undoing it");
        assert!(!t.app.unsaved());
        // On its own, so that Revert has nothing else to be a step for.
        t.app.go(Move::Redo);
        t.click("Revert");
        assert_same(&t.app.snapshot().unwrap(), &start, "after Revert");
        t.undo();
        assert_same(&t.app.snapshot().unwrap(), &edited, "after undoing Revert");
        // Making it ends what could be redone.
        t.app.go(Move::Undo);
        change(&mut t.app, run);
        t.frame(vec![]);
        assert!(t.app.history.next(Move::Redo).is_none());
    }
}

/// The history keeps at most `MAX_STEPS`, fewer if they take a lot of memory, but never fewer than `MIN_STEPS`.
#[test]
fn the_history_has_a_minimum_and_a_maximum() {
    let mut now = Test::new("undo-limit").app.snapshot().unwrap();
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

    // Everything on the sphere grid pending, for everyone: the most a step can take.
    sphere::deactivate_all(&mut now.save, None).unwrap();
    sphere::set_all_links(&mut now.save, None, false).unwrap();
    now.pending.stage(&now.save, |s| {
        sphere::max_sphere_grid(s)?;
        sphere::activate_all(s, None)?;
        sphere::set_all_links(s, None, true)
    }).unwrap();
    misc::GIL_FIELD.write(&mut now.save, 0).unwrap();
    let kept = fill(&mut now, MIN_STEPS as u32 + 300);
    assert!((MIN_STEPS..MIN_STEPS + 300).contains(&kept), "{kept} steps of {} bytes", now.memory());
    assert!(MIN_STEPS * now.memory() <= MEMORY, "the minimum fits as well: {}", now.memory());
}
