//! Container layouts. Every layout wraps the same 25,848-byte save buffer.
//!
//! | Layout      | File size | Contents                                             | CRC |
//! |-------------|-----------|------------------------------------------------------|-----|
//! | Ps2Raw      | 25,848    | buffer                                               | kept |
//! | Pc (Steam)  | 26,880    | buffer + 1,032 zero bytes                            | yes |
//! | Switch      | 26,880    | 8-byte header + buffer + 0xFF + 1,023 zero bytes     | yes |
//! | PsDecrypted | 26,872    | buffer + 40-byte trailer + 984 zero bytes (PS3/PS4/Vita) | yes |
//! | Psu         | 64,512    | PSU directory; buffer lives in a 25,848-byte entry   | kept |
//!
//! "kept": a fresh checksum is written if the opened file had one (`Container::writes_crc`).
//!
//! Only the Steam layout has been checked against real saves. The rest follow the original
//! Java editor. PS2 memory card images (.ps2, 0x840000 bytes) are not supported yet: the
//! original shells out to the external `mymc` tool for those.

use crate::platform::Platform;
use crate::save::{Save, SAVE_LEN};
use crate::translate::tr;

/// File sizes: Steam and Switch, decrypted PS3 / PS4 / Vita, and a PSU export.
pub const HD_LEN: usize = 26880;
pub const PS_LEN: usize = 26872;
pub const PSU_LEN: usize = 64512;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Ps2Raw,
    Psu,
    Pc,
    Switch,
    PsDecrypted,
}

impl Format {
    pub fn has_crc(self) -> bool {
        matches!(self, Format::Pc | Format::Switch | Format::PsDecrypted)
    }

    pub(crate) fn file_len(self) -> usize {
        match self {
            Format::Ps2Raw => SAVE_LEN,
            Format::Pc | Format::Switch => HD_LEN,
            Format::PsDecrypted => PS_LEN,
            Format::Psu => PSU_LEN,
        }
    }
}

/// Switch header used by the original FFXED when it has no header from a source Switch save.
pub const SWITCH_HEADER_FFXED: [u8; 8] = [0x7D, 0xC4, 0x2F, 0x5D, 0, 0, 0, 0];
/// Switch header used by the cross-platform converter script.
pub const SWITCH_HEADER_CONVERTER: [u8; 8] = [0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x02];

/// The file as read from disk, remembered so it can be written back faithfully.
pub struct Container {
    pub format: Format,
    pub platform: Platform,
    raw: Vec<u8>,
    data_off: usize,
    /// The file had a checksum stored when it was opened (either field non-zero).
    had_crc: bool,
}

/// The result of `Container::export`.
pub struct Export {
    pub bytes: Vec<u8>,
    pub file_name: &'static str,
    pub instructions: &'static str,
    pub notes: Vec<String>,
}

/// Walk the 512-byte PSU entries and return the offset of the 25,848-byte save data.
fn psu_data_offset(raw: &[u8]) -> Result<usize, String> {
    let mut pos = 0usize;
    while pos + 8 <= raw.len() {
        // Directory entries (mode bytes 0x27 0x84) are 512 bytes with no data.
        if raw[pos] == 0x27 && raw[pos + 1] == 0x84 {
            pos += 512;
            continue;
        }
        let size = u32::from_le_bytes([raw[pos + 4], raw[pos + 5], raw[pos + 6], raw[pos + 7]]) as usize;
        let data = pos + 512;
        if size == SAVE_LEN {
            if data + SAVE_LEN > raw.len() {
                return Err(tr("PSU save entry is truncated").into());
            }
            return Ok(data);
        }
        pos = data + ((size + 1023) & !1023);
    }
    Err(tr("couldn't find a valid FFX save inside the PSU").into())
}

impl Container {
    /// Parse a file whose layout has already been decided (see `detect`).
    pub fn open(raw: Vec<u8>, format: Format, platform: Platform) -> Result<(Container, Save), String> {
        if raw.len() != format.file_len() {
            return Err(format!("{format:?} files must be {} bytes, this one is {}", format.file_len(), raw.len()));
        }
        let data_off = match format {
            Format::Switch => 8,
            Format::Psu => psu_data_offset(&raw)?,
            _ => 0,
        };
        let save = Save::from_bytes(&raw[data_off..data_off + SAVE_LEN])?;
        let had_crc = save.stored_crc() != (0, 0);
        Ok((Container { format, platform, raw, data_off, had_crc }, save))
    }

    /// Whether to store a fresh checksum when writing this save as `target`. Layouts that need
    /// one always get it. A PS2 layout gets one if the opened file had one: PS2-size saves
    /// written by the game's own code carry a valid checksum, and the Java editor, which clears
    /// it, would leave them without one. A PS2 save that came without a checksum stays that way.
    pub fn writes_crc(&self, target: Format) -> bool {
        target.has_crc() || self.had_crc
    }

    /// Bytes for saving back over the file this was read from (`finalize` first).
    pub fn render_in_place(&self, save: &Save) -> Vec<u8> {
        // Everything around the save stays as it was in the file, but the padding of a Steam save is all zeros.
        let mut r = if self.format == Format::Pc { vec![0; self.raw.len()] } else { self.raw.clone() };
        let end = self.data_off + SAVE_LEN;
        r[self.data_off..end].copy_from_slice(&save.buf);
        if self.format == Format::Switch {
            r[end] = 0xFF;
        }
        r
    }

    /// Bytes for writing the save in another layout (`finalize` for that layout first).
    /// Switch header priority: `switch_header`, then the source's own header, then the default.
    fn render_as(&self, target: Format, save: &Save, switch_header: Option<[u8; 8]>) -> Result<Vec<u8>, String> {
        let mut r = Vec::with_capacity(target.file_len());
        match target {
            Format::Ps2Raw | Format::Pc => r.extend_from_slice(&save.buf),
            Format::Switch => {
                let source_header = if self.format == Format::Switch {
                    <[u8; 8]>::try_from(&self.raw[..8]).ok()
                } else {
                    None
                };
                r.extend_from_slice(&switch_header.or(source_header).unwrap_or(SWITCH_HEADER_FFXED));
                r.extend_from_slice(&save.buf);
                r.push(0xFF);
            }
            Format::PsDecrypted => {
                r.extend_from_slice(&save.buf);
                if self.format == Format::PsDecrypted {
                    r.extend_from_slice(&self.raw[SAVE_LEN..SAVE_LEN + 40]);
                }
            }
            Format::Psu => return Err(tr("creating PSU files is not supported").into()),
        }
        r.resize(target.file_len(), 0);
        Ok(r)
    }

    /// Convert this save for another platform.
    pub fn export(&self, save: &Save, target: Platform, switch_header: Option<[u8; 8]>) -> Result<Export, String> {
        if target == Platform::Ps4 {
            return Err(tr("exporting to PS4 isn't supported yet (the decrypted PS4 save size isn't known)").into());
        }
        if target == self.platform {
            return Err(tr!("the source is already a {platform} save", platform = target.name()));
        }
        let layout = target.layout();
        let mut out = save.clone();
        // Follow the original editor's save rules for the target: stamp marker/key, then the CRC (see `writes_crc`).
        out.finalize(self.writes_crc(layout));
        let bytes = self.render_as(layout, &out, switch_header)?;

        let mut notes = Vec::new();
        if !self.platform.verified() {
            notes.push(tr!("source platform {platform}: {note}", platform = self.platform.name(), note = self.platform.verification_note()));
        }
        if !target.verified() {
            notes.push(tr!("target platform {platform}: {note}", platform = target.name(), note = target.verification_note()));
        }
        if layout == self.format {
            notes.push(tr("both platforms share one file layout; only the file name and import steps differ").to_string());
        }
        if layout == Format::Switch && switch_header.is_none() && self.format != Format::Switch {
            notes.push(tr("no Switch header was available from the source, so the default was used (override with --switch-header)").to_string());
        }
        Ok(Export { bytes, file_name: target.file_name(), instructions: target.instructions(), notes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<u8> {
        (0..SAVE_LEN).map(|i| (i % 251) as u8).collect()
    }

    fn ps2_container() -> Container {
        Container { format: Format::Ps2Raw, platform: Platform::Ps2, raw: sample(), data_off: 0, had_crc: false }
    }

    #[test]
    fn pc_roundtrip() {
        let s = Save::from_bytes(&sample()).unwrap();
        let pc = ps2_container().render_as(Format::Pc, &s, None).unwrap();
        assert_eq!(pc.len(), 26880);
        let (c2, s2) = Container::open(pc, Format::Pc, Platform::Steam).unwrap();
        assert_eq!(c2.format, Format::Pc);
        assert_eq!(s2.buf, s.buf);
    }

    #[test]
    fn switch_and_ps_sizes() {
        let s = Save::from_bytes(&sample()).unwrap();
        let c = ps2_container();
        let sw = c.render_as(Format::Switch, &s, None).unwrap();
        assert_eq!(sw.len(), 26880);
        assert_eq!(sw[8 + SAVE_LEN], 0xFF);
        assert_eq!(&sw[..8], &SWITCH_HEADER_FFXED);
        let (_, s2) = Container::open(sw, Format::Switch, Platform::Switch).unwrap();
        assert_eq!(s2.buf, s.buf);
        assert_eq!(c.render_as(Format::PsDecrypted, &s, None).unwrap().len(), 26872);
    }

    #[test]
    fn explicit_switch_header_wins() {
        let s = Save::from_bytes(&sample()).unwrap();
        let sw = ps2_container().render_as(Format::Switch, &s, Some(SWITCH_HEADER_CONVERTER)).unwrap();
        assert_eq!(&sw[..8], &SWITCH_HEADER_CONVERTER);
    }

    #[test]
    fn psu_entry_is_found() {
        let mut raw = vec![0u8; 64512];
        raw[0] = 0x27;
        raw[1] = 0x84;
        raw[512] = 0x27;
        raw[513] = 0x84;
        raw[1024 + 4..1024 + 8].copy_from_slice(&(SAVE_LEN as u32).to_le_bytes());
        raw[1536] = 0xAB;
        let (c, s) = Container::open(raw, Format::Psu, Platform::Ps2).unwrap();
        assert_eq!(c.format, Format::Psu);
        assert_eq!(s.buf[0], 0xAB);
    }

    #[test]
    fn export_flags_unverified_platforms_only() {
        let s = Save::from_bytes(&sample()).unwrap();
        let ex = ps2_container().export(&s, Platform::Steam, None).unwrap();
        // PS2 and Steam are both verified, Switch is not.
        assert!(!ex.notes.iter().any(|n| n.starts_with("source platform")));
        assert!(!ex.notes.iter().any(|n| n.starts_with("target platform")));
        let ex = ps2_container().export(&s, Platform::Switch, None).unwrap();
        assert!(ex.notes.iter().any(|n| n.starts_with("target platform Nintendo Switch")));
    }

    #[test]
    fn export_rejects_same_platform_and_ps4() {
        let s = Save::from_bytes(&sample()).unwrap();
        let c = ps2_container();
        assert!(c.export(&s, Platform::Ps2, None).is_err());
        assert!(c.export(&s, Platform::Ps4, None).is_err());
    }
}
