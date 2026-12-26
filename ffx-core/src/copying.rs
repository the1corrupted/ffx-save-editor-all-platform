//! Copying one value from another save into the open one, for Details › Compare. Each kind goes through the
//! functions its own tab uses, so that limits hold and linked values stay in step.
//!
//! The other save isn't trusted. What it holds is checked like something typed in by hand, against the limits of the
//! open save, and what no save should hold is refused with the reason.
//!
//! Only values that mean the same in every save have a `Source`. The story, unmapped values and the like don't:
//! alone they would leave a save the game never makes.

use crate::abilities;
use crate::aeon::{self, OwnStats};
use crate::bits::MultiFlag;
use crate::edit::{self, InventorySlot, Stat, CHARACTERS, FIRST_AEON};
use crate::equipment::{self, Record};
use crate::flags::{Flag, OVERDRIVE_MODE_FLAGS};
use crate::language;
use crate::misc::{self, Field};
use crate::overdrive_modes::{self, Counts};
use crate::save::Save;
use crate::tables::{self, Entry};
use crate::text;
use crate::translate::{msg, tr};

/// What a line of a comparison is about, to copy it from either save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Name(usize),
    Stat(usize, &'static Stat),
    Affection(usize),
    SummonedBefore(usize),
    Ability(usize, &'static Flag),
    /// Whether it is learned, and how many times are left until then. By index in `OVERDRIVE_MODE_FLAGS`.
    LearnedMode(usize, usize),
    OverdriveMode(usize),
    /// How many there are of what an inventory slot holds in either save. Slots mean nothing by themselves.
    Items { slot: usize, held: [Option<&'static Entry>; 2] },
    KeyItem(&'static MultiFlag),
    /// A whole piece of equipment, by record. It goes to a free slot, as the piece in the same slot may be another.
    Equipment(usize),
    Field(&'static Field),
}

const CANT_USE: &str = msg!("This character can't use the overdrive mode.");

/// Give `to` the value `from` has. Nothing changes if it has it already. After an error `to` may be half done, so
/// run this on a copy.
pub fn copy(what: Source, from: &Save, to: &mut Save, counts: &mut Counts) -> Result<(), String> {
    match what {
        Source::Name(ch) => name(from, to, ch),
        Source::Stat(ch, stat) => {
            let v = edit::read_stat(from, stat, ch)?;
            if edit::read_stat(to, stat, ch)? == v {
                return Ok(());
            }
            aeon::set_stat(to, &OwnStats::read(to), ch, stat, v)
        }
        Source::Affection(ch) => edit::set_affection(to, ch, edit::affection(from, ch)?),
        Source::SummonedBefore(ch) => aeon::set_summoned_before(to, ch, aeon::summoned_before(from, ch)?),
        Source::Ability(ch, flag) => {
            let on = edit::character_flag(from, flag, ch)?;
            let on_grid = abilities::with_flag(flag);
            if on && edit::has_fixed_abilities(ch) && on_grid.is_some() {
                return Err(tr!("{who} can't learn abilities in the game.", who = tr(CHARACTERS[ch])));
            }
            match on_grid {
                _ if edit::character_flag(to, flag, ch)? == on => Ok(()),
                Some(a) => abilities::set(to, ch, a, on),
                None => edit::set_character_flag(to, flag, ch, on),
            }
        }
        Source::LearnedMode(ch, i) => {
            if ch >= FIRST_AEON || i >= edit::PARTY_MODES {
                return Err(tr(CANT_USE).into());
            }
            let left = |s: &Save| overdrive_modes::left(s, ch, i);
            let known = |s: &Save| edit::character_flag(s, &OVERDRIVE_MODE_FLAGS[i], ch);
            if left(to)? == left(from)? && known(to)? == known(from)? { Ok(()) } else { counts.set_count(to, ch, i, left(from)?) }
        }
        Source::OverdriveMode(ch) => {
            let mode = edit::overdrive_mode(from, ch)?;
            if !edit::can_use_overdrive_mode(ch, mode) {
                return Err(tr(CANT_USE).into());
            }
            edit::set_overdrive_mode(to, ch, mode)
        }
        Source::Items { slot, held } => {
            let theirs = edit::inventory_slot(from, slot)?;
            if !theirs.is_empty() && theirs.entry().is_none() {
                return Err(tr("The other save has an item here that isn't in the game.").into());
            }
            held.into_iter().flatten().try_for_each(|item| amount(from, to, item))
        }
        Source::KeyItem(f) => f.write(to, f.is_on(from)?).map(drop),
        Source::Equipment(record) => gear(from, to, record),
        Source::Field(f) => f.write(to, f.read(from)?).map(drop),
    }
}

/// A name with its language and whether it is the default one, which decide how the game shows it. PS2 saves have
/// something else in these two bytes, so there it is the text alone.
fn name(from: &Save, to: &mut Save, ch: usize) -> Result<(), String> {
    let at = misc::name_offset(ch);
    let slot = from.get(at, misc::NAME_SLOT)?;
    let len = slot.iter().take(misc::NAME_MAX_CHARS + 1).position(|&b| b == 0).ok_or(tr("The name in the other save is too long."))?;
    let (text, shown) = (slot[..len].to_vec(), misc::character_name(from, ch)?);
    // Bytes without a character read as "?", which has a byte of its own.
    let question = text::encode("?")[0];
    if shown.chars().zip(&text).any(|(c, &b)| c == '?' && b != question) {
        return Err(tr("The name in the other save has characters the editor can't show.").into());
    }
    if shown.trim().is_empty() {
        return Err(tr("The other save has no name here.").into());
    }
    if to.get(at, len + 1)? != [&text[..], &[0]].concat() {
        misc::set_character_name(to, ch, &shown)?;
        // Some characters have two codes. Keep the ones the game wrote.
        to.set(at, &text)?;
    }
    if let (Some((language, default)), Some(_)) = (language::name_marks(from, ch), language::name_marks(to, ch)) {
        // The game writes a default name anew, so the mark must not come along with any other name.
        let default = default && language::is_default_name(from, ch);
        to.set(at + misc::NAME_LANGUAGE, &[language.byte(), default.into()])?;
    }
    Ok(())
}

/// Own as many of an item as `from` does, on the line it has or a new one. None removes it.
fn amount(from: &Save, to: &mut Save, item: &Entry) -> Result<(), String> {
    let total = |lines: &[(usize, InventorySlot)]| lines.iter().map(|(_, s)| u32::from(s.quantity)).sum::<u32>().min(edit::MAX_QUANTITY.into()) as u8;
    let (wanted, held) = (edit::lines_of(from, item)?, edit::lines_of(to, item)?);
    let n = total(&wanted);
    if wanted.is_empty() == held.is_empty() && n == total(&held) {
        return Ok(());
    }
    if held.is_empty() {
        return edit::add_item(to, item, n).map(|_| ());
    }
    let keep = usize::from(!wanted.is_empty());
    if let Some(&(first, _)) = held.first().filter(|_| keep == 1) {
        edit::set_slot_quantity(to, first, n)?;
    }
    held[keep..].iter().try_for_each(|&(i, _)| edit::empty_slot(to, i))
}

/// Two pieces with nothing to tell them apart but who wears them.
pub(crate) fn same_piece(a: &Record, b: &Record) -> bool {
    let set = |r: &Record| (r.raw[..equipment::OCCUPIED].to_vec(), r.owner(), r.is_armor(), r.raw[equipment::DAMAGE_FORMULA..].to_vec());
    a.occupied() == b.occupied() && set(a) == set(b)
}

/// What the game never has in a piece of the party's equipment, if there is anything.
fn wrong(r: &Record) -> Option<&'static str> {
    let known = |table: &'static [Entry], code: &[u8]| tables::find_memory(table, code);
    if !r.occupied() {
        return Some(tr("The other save has nothing here."));
    }
    let Some(name) = r.name_table().and_then(|t| known(t, &r.name_code())) else {
        return Some(tr("The other save has a name or an owner here that isn't in the game."));
    };
    if r.raw[equipment::KIND] > 1 || equipment::name_entry_is_armor(name).is_some_and(|armor| armor != r.is_armor()) {
        return Some(tr("The other save has this as both a weapon and armor."));
    }
    if known(tables::EQUIPMENT_APPEARANCE, &r.appearance_code()).is_none() || equipment::risky_look(r.appearance_code()) {
        return Some(tr("The other save has a look here that can crash the game."));
    }
    if tables::find_id(tables::DAMAGE_FORMULAS, r.raw[equipment::DAMAGE_FORMULA]).is_none() {
        return Some(tr("The other save has a damage formula here that isn't in the game."));
    }
    for i in 0..equipment::AUTO_ABILITY_SLOTS {
        if known(tables::AUTO_ABILITIES, &r.auto_ability_code(i)).is_none() {
            return Some(tr("The other save has an ability here that isn't in the game."));
        }
        if r.ability_mismatch(i) {
            return Some(tr("The other save has a weapon ability on armor here, or the reverse."));
        }
        if r.ability_repeated(i) {
            return Some(tr("The other save has the same ability twice here."));
        }
    }
    None
}

fn gear(from: &Save, to: &mut Save, record: usize) -> Result<(), String> {
    let mut piece = Record::read(from, record)?;
    if let Some(why) = wrong(&piece) {
        return Err(why.into());
    }
    piece.raw[equipment::CAPACITY] = piece.capacity_for(piece.capacity());
    for i in 0..equipment::RECORDS {
        if same_piece(&Record::read(to, i)?, &piece) {
            return Ok(());
        }
    }
    equipment::add_copy(to, &piece).map(|_| ())
}

#[cfg(test)]
#[path = "../tests/unit/copying.rs"]
mod tests;
