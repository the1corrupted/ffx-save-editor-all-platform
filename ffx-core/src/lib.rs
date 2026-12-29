//! Everything the editor knows about Final Fantasy X saves, without any user interface.
//!
//! `docs/DEVELOPMENT.md` says which module holds what. A good place to start is `session`, which opens, edits and
//! writes one save file.

pub mod abilities;
pub mod ability_types;
pub mod actions;
pub mod aeon;
pub mod arena;
pub mod arrange;
pub mod auto_build;
pub mod bits;
pub mod blitzball;
pub mod bundles;
pub mod celestial;
pub mod changes;
pub mod chapter;
pub mod copying;
pub mod crc;
pub mod detect;
pub mod edit;
pub mod equipment;
pub mod flags;
pub mod format;
pub mod item_groups;
pub mod language;
pub mod layout;
pub mod misc;
pub mod misc_flags;
pub mod monsters;
pub mod new_save;
pub mod overdrive_modes;
pub mod overdrives;
pub mod platform;
pub mod save;
pub mod saves_folder;
pub mod schema;
pub mod session;
pub mod shortcuts;
pub mod sphere;
pub mod stat_caps;
pub mod strength;
pub mod supplies;
pub mod tables;
pub mod text;
pub mod trails;
pub mod translate;
pub mod unmapped;

#[cfg(test)]
#[path = "../tests/unit/mod.rs"]
mod tests;
