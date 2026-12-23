//! Platforms the game ships on, and what each one needs from a save file.
//!
//! Several platforms share a byte layout (PS3, PS4 and Vita decrypted saves are
//! identical), so `Platform` and `Format` are kept separate: a platform maps to
//! exactly one layout, but a layout can belong to several platforms.

use crate::format::Format;
use crate::translate::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Platform {
    Ps2,
    Steam,
    Switch,
    Ps3,
    Ps4,
    Vita,
}

impl Platform {
    pub fn name(self) -> &'static str {
        match self {
            Platform::Ps2 => tr("PS2"),
            Platform::Steam => tr("Steam (PC/Linux/Mac)"),
            Platform::Switch => tr("Nintendo Switch"),
            Platform::Ps3 => tr("PS3 (decrypted)"),
            Platform::Ps4 => tr("PS4 (decrypted)"),
            Platform::Vita => tr("PS Vita (decrypted)"),
        }
    }

    pub fn parse(s: &str) -> Option<Platform> {
        match s.to_ascii_lowercase().as_str() {
            "ps2" => Some(Platform::Ps2),
            "steam" | "pc" => Some(Platform::Steam),
            "switch" | "ns" => Some(Platform::Switch),
            "ps3" => Some(Platform::Ps3),
            "ps4" => Some(Platform::Ps4),
            "vita" | "psvita" => Some(Platform::Vita),
            _ => None,
        }
    }

    /// True once the platform's layout and CRC have been checked against genuine saves.
    /// For PS2 those are the 110 PS2-size developer saves that ship inside the HD Remaster; no export
    /// has been loaded in the PS2 game.
    /// Everything else follows the original Java editor / converter script and is unverified.
    pub fn verified(self) -> bool {
        matches!(self, Platform::Steam | Platform::Ps2)
    }

    pub fn verification_note(self) -> &'static str {
        match self {
            Platform::Ps2 => tr("Layout and CRC checked against the developers' PS2 saves in the HD Remaster; exports have not been tested on a PS2"),
            _ if self.verified() => tr("Layout and CRC checked against real game-written saves"),
            _ => tr("UNVERIFIED: layout and CRC rules are carried over from the original Java editor / converter script"),
        }
    }

    pub fn layout(self) -> Format {
        match self {
            Platform::Ps2 => Format::Ps2Raw,
            Platform::Steam => Format::Pc,
            Platform::Switch => Format::Switch,
            Platform::Ps3 | Platform::Ps4 | Platform::Vita => Format::PsDecrypted,
        }
    }

    /// Default output file name when exporting. `XXX` must be replaced with a slot number.
    pub fn file_name(self) -> &'static str {
        match self {
            Platform::Ps2 => "ffx_ps2.sav",
            Platform::Steam | Platform::Switch => "ffx_XXX",
            Platform::Ps3 => "SAVES",
            Platform::Ps4 => "SAVES",
            Platform::Vita => "dataXXXX.bin",
        }
    }

    /// Short post-export steps, condensed from the cross-platform converter's instructions.
    pub fn instructions(self) -> &'static str {
        match self {
            Platform::Switch => {
                tr("Rename 'ffx_XXX' to an unused slot (ffx_001 to ffx_199), restore it with Checkpoint, \
                 load it in-game, then save at a save point to clean it up.")
            }
            Platform::Steam => {
                tr("Rename 'ffx_XXX' to an unused slot (ffx_001 to ffx_199), copy it into the game's save \
                 folder (see PCGamingWiki), load it, then save at a save point.")
            }
            Platform::Ps3 => {
                tr("Re-encrypt 'SAVES' with a tool such as Bruteforce Save Data, copy the folder back to the \
                 console, load it, then save at a save point.")
            }
            Platform::Vita => {
                tr("Rename to dataNNNN.bin (0000 to 0999) matching an EXISTING slot, since it must replace one. \
                 Copy it to the Vita, use VitaShell to copy it, open PCSE00293 under ux0:user/00/savedata as \
                 'decrypted', paste, launch the game, then save at a save point.")
            }
            Platform::Ps2 => tr("Import the raw save with your usual PS2 save tool (for example mymc)."),
            Platform::Ps4 => tr("Not supported as an export target yet."),
        }
    }
}
