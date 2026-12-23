//! Work out which platform a save file came from.
//!
//! Evidence, strongest first:
//!   1. File size. Unique for PS2 (25,848), Vita/PS3/PS4 decrypted (26,872), PSU (64,512).
//!   2. The embedded CRC. Steam and Switch saves are both 26,880 bytes, but the save data
//!      starts at offset 0 on Steam and offset 8 on Switch; whichever offset yields a valid CRC wins.
//!   3. File name (`SAVES`, `dataNNNN.bin`, `ffx_NNN`), used only to separate PS3 from Vita.
//!   4. Encryption check: decrypted PlayStation saves end with zero bytes.
//!
//! Every test that ran is recorded in `Detection::checks` so the result can be explained.

use crate::format::{Container, Format, HD_LEN, PSU_LEN, PS_LEN};
use crate::platform::Platform;
use crate::save::{crc_status, CrcStatus, Save, SAVE_LEN};
use std::path::Path;

pub struct Check {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

pub struct Detection {
    /// The file layout, if it could be determined.
    pub format: Option<Format>,
    /// Platforms this file could belong to, most likely first.
    pub platforms: Vec<Platform>,
    pub checks: Vec<Check>,
    pub warnings: Vec<String>,
    /// A weak guess used only to suggest a `--from` value when `format` is `None`.
    pub guess: Option<Platform>,
    /// Set by [`open`] when the save data doesn't look like a Final Fantasy X save at all (blank,
    /// or a checksum that doesn't match). Front ends should confirm before showing or writing it.
    pub suspect: Option<String>,
}

pub struct Opened {
    pub container: Container,
    pub save: Save,
    pub detection: Detection,
    pub platform: Platform,
}

impl Opened {
    /// The whole file as it is written: marker, key and checksum finished (see `Container::writes_crc`).
    pub fn render(&mut self) -> Vec<u8> {
        self.save.finalize(self.container.writes_crc(self.container.format));
        self.container.render_in_place(&self.save)
    }
}

fn is_vita_name(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 12 && &b[..4] == b"data" && b[4..8].iter().all(|c| c.is_ascii_digit()) && &b[8..] == b".bin"
}

fn describe(s: CrcStatus) -> String {
    match s {
        CrcStatus::Valid(c) => format!("valid ({c:#06x})"),
        CrcStatus::Unset => "not set".to_string(),
        CrcStatus::Mismatch { stored, computed } => {
            format!("stored {:#06x}/{:#06x}, computed {computed:#06x}", stored.0, stored.1)
        }
    }
}

fn is_valid(s: CrcStatus) -> bool {
    matches!(s, CrcStatus::Valid(_))
}

fn detect_pc_or_switch(raw: &[u8], d: &mut Detection) {
    let steam = crc_status(&raw[..SAVE_LEN]);
    let switch = crc_status(&raw[8..8 + SAVE_LEN]);
    d.checks.push(Check { name: "CRC with save data at offset 0 (Steam)", ok: is_valid(steam), detail: describe(steam) });
    d.checks.push(Check { name: "CRC with save data at offset 8 (Switch)", ok: is_valid(switch), detail: describe(switch) });

    match (is_valid(steam), is_valid(switch)) {
        (true, false) => {
            d.format = Some(Format::Pc);
            d.platforms = vec![Platform::Steam];
        }
        (false, true) => {
            d.format = Some(Format::Switch);
            d.platforms = vec![Platform::Switch];
        }
        _ => {
            // Neither (or, absurdly, both) validated. Collect weak signals for a suggestion only.
            let steam_tail = raw[SAVE_LEN..].iter().all(|&b| b == 0);
            let switch_tail = raw[8 + SAVE_LEN] == 0xFF && raw[9 + SAVE_LEN..].iter().all(|&b| b == 0);
            d.checks.push(Check { name: "weak: all-zero padding after offset 25,848 (Steam-style)", ok: steam_tail, detail: String::new() });
            d.checks.push(Check { name: "weak: 0xFF marker at 25,856 then zeros (Switch-style)", ok: switch_tail, detail: String::new() });
            // The original editor's heuristic: any zero in the 9 bytes at 25,848 means Switch.
            let any_zero = raw[SAVE_LEN..SAVE_LEN + 9].contains(&0);
            d.guess = Some(if switch_tail || (any_zero && !steam_tail) { Platform::Switch } else { Platform::Steam });
            d.platforms = vec![Platform::Steam, Platform::Switch];
            d.warnings.push("Steam and Switch saves share a size and neither CRC validated".to_string());
        }
    }
}

fn detect_ps_decrypted(raw: &[u8], file_name: &str, ext: &str, d: &mut Detection) {
    let status = crc_status(&raw[..SAVE_LEN]);
    d.checks.push(Check { name: "CRC with save data at offset 0", ok: is_valid(status), detail: describe(status) });

    let tail_zero = raw[raw.len() - 8..].iter().all(|&b| b == 0);
    d.checks.push(Check { name: "last 8 bytes are zero (decrypted)", ok: tail_zero, detail: String::new() });
    if !tail_zero {
        d.warnings.push("the file looks encrypted; converting it may corrupt the save".to_string());
    } else if matches!(status, CrcStatus::Mismatch { .. }) {
        d.warnings.push("the CRC doesn't match; the file may be corrupt or edited by another tool".to_string());
    }

    d.format = Some(Format::PsDecrypted);
    if file_name == "SAVES" {
        d.checks.push(Check { name: "file name is 'SAVES' (PS3)", ok: true, detail: String::new() });
        d.platforms = vec![Platform::Ps3];
    } else if is_vita_name(file_name) || ext == "bin" {
        d.checks.push(Check { name: "file name looks like dataNNNN.bin (Vita)", ok: true, detail: String::new() });
        d.platforms = vec![Platform::Vita];
    } else {
        d.warnings.push("PS3, PS4 and Vita saves have identical layouts; name the file or pass --from to say which".to_string());
        d.platforms = vec![Platform::Ps3, Platform::Vita];
    }
}

/// Inspect `raw` (a whole save file named `file_name`) and report what it is.
pub fn detect(raw: &[u8], file_name: &str) -> Result<Detection, String> {
    let ext = Path::new(file_name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mut d = Detection { format: None, platforms: vec![], checks: vec![], warnings: vec![], guess: None, suspect: None };
    d.checks.push(Check { name: "file size", ok: true, detail: format!("{} bytes", raw.len()) });

    match raw.len() {
        SAVE_LEN => {
            d.format = Some(Format::Ps2Raw);
            d.platforms = vec![Platform::Ps2];
        }
        PSU_LEN if ext == "psu" => {
            d.format = Some(Format::Psu);
            d.platforms = vec![Platform::Ps2];
        }
        0x840000 => return Err("PS2 memory card images aren't supported yet".into()),
        HD_LEN => detect_pc_or_switch(raw, &mut d),
        PS_LEN => detect_ps_decrypted(raw, file_name, &ext, &mut d),
        n if n > HD_LEN => return Err(format!("{n} bytes is too large to be a Final Fantasy X save")),
        n => return Err(format!("unrecognised save size ({n} bytes)")),
    }
    Ok(d)
}

impl Detection {
    /// Pick the layout and platform to use. `forced` (from `--from`) overrides detection.
    pub fn resolve(&self, forced: Option<Platform>) -> Result<(Format, Platform), String> {
        if let Some(p) = forced {
            return match self.format {
                Some(f) if self.platforms.contains(&p) => Ok((f, p)),
                _ => Ok((p.layout(), p)),
            };
        }
        match self.format {
            Some(f) => Ok((f, self.platforms[0])),
            None => {
                let names: Vec<&str> = self.platforms.iter().map(|p| p.name()).collect();
                let hint = self.guess.map(|g| format!(" It looks slightly more like {}.", g.name())).unwrap_or_default();
                Err(format!("can't tell which platform this is ({}).{hint} Re-run with --from <platform>.", names.join(" or ")))
            }
        }
    }
}

/// Detect, resolve and parse in one step.
pub fn open(raw: Vec<u8>, file_name: &str, forced: Option<Platform>) -> Result<Opened, String> {
    let mut detection = detect(&raw, file_name)?;
    let (format, platform) = detection.resolve(forced)?;
    let (container, save) = Container::open(raw, format, platform)?;
    detection.suspect = plausibility(&save, format.has_crc());
    add_edition_checks(&mut detection, &save, platform);
    Ok(Opened { container, save, detection, platform })
}

/// The right size alone doesn't make a file a save: random data or a blank file of 25,848 or
/// 26,872 bytes passes the size test. Real saves are never uniform, and a CRC that is present must
/// match (a PS2 save may have both CRC fields at zero, which proves nothing either way).
fn plausibility(save: &Save, has_crc: bool) -> Option<String> {
    let b = &save.buf;
    if b.iter().all(|&x| x == b[0]) {
        return Some(format!("Every byte of the save data is {:#04x}, so the file is blank, not a Final Fantasy X save.", b[0]));
    }
    match crc_status(b) {
        CrcStatus::Mismatch { stored, .. } if !has_crc => Some(format!(
            "The checksum fields of this PS2 save hold {:#06x}/{:#06x}, which don't match its data. \
             It may not be a Final Fantasy X save, or it is damaged.",
            stored.0, stored.1
        )),
        CrcStatus::Mismatch { stored, computed } => Some(format!(
            "The save's checksum doesn't match (stored {:#06x}/{:#06x}, computed {computed:#06x}). \
             This may not be a Final Fantasy X save, or it is damaged or was edited by a tool that \
             didn't update the checksum.",
            stored.0, stored.1
        )),
        _ => None,
    }
}

/// Extra evidence from the save contents: which sphere grid it uses tells the original PS2 release
/// (Original grid) apart from the International release and the HD Remaster (Standard / Expert).
fn add_edition_checks(d: &mut Detection, save: &Save, platform: Platform) {
    let Ok(e) = crate::sphere::edition(save) else { return };
    d.checks.push(Check {
        name: "sphere grid",
        ok: true,
        detail: format!("{} ({} International-only ability nodes)", e.summary, e.international_nodes),
    });
    if let Some(w) = e.warning {
        d.warnings.push(w);
    }
    if !e.grid.is_international() && platform != Platform::Ps2 {
        d.warnings.push(format!(
            "This {} save uses the Original sphere grid, which only the first PS2 release has. It may be a converted PS2 save.",
            platform.name()
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{EARLY, LATER};
    use crate::format::SWITCH_HEADER_FFXED;

    fn finalized() -> Save {
        let mut s = Save { buf: (0..SAVE_LEN).map(|i| (i * 31 % 253) as u8).collect() };
        s.finalize(true);
        s
    }

    fn steam_file(s: &Save) -> Vec<u8> {
        let mut r = s.buf.clone();
        r.extend_from_slice(&[0u8; 1032]);
        r
    }

    fn switch_file(s: &Save) -> Vec<u8> {
        let mut r = SWITCH_HEADER_FFXED.to_vec();
        r.extend_from_slice(&s.buf);
        r.push(0xFF);
        r.extend_from_slice(&[0u8; 1023]);
        r
    }

    #[test]
    fn junk_of_the_right_size_is_flagged() {
        // Random-looking bytes: the size passes, the checksum doesn't.
        let mut x: u32 = 0x1234_5678;
        let noise: Vec<u8> = (0..SAVE_LEN)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect();
        let op = open(noise, "ffx_001", None).unwrap();
        assert!(op.detection.suspect.as_deref().unwrap().contains("checksum fields"));
        // A blank file.
        let op = open(vec![0u8; SAVE_LEN], "ffx_001", None).unwrap();
        assert!(op.detection.suspect.as_deref().unwrap().contains("blank"));
        // A real save, and a PS2-style buffer with both CRC fields left at zero, are fine.
        let s = finalized();
        assert!(open(steam_file(&s), "ffx_001", None).unwrap().detection.suspect.is_none());
        let mut ps2 = s.buf.clone();
        for o in [26, 27, 25844, 25845] {
            ps2[o] = 0;
        }
        assert!(open(ps2, "ffx_001", None).unwrap().detection.suspect.is_none());
        // The real saves in the test fixtures.
        for (raw, name) in [(LATER, "ffx_012"), (EARLY, "ffx_000")] {
            assert_eq!(open(raw.to_vec(), name, None).unwrap().detection.suspect, None, "{name}");
        }
    }

    #[test]
    fn detects_steam_and_switch_by_crc() {
        let s = finalized();
        let d = detect(&steam_file(&s), "ffx_001").unwrap();
        assert_eq!((d.format, d.platforms.clone()), (Some(Format::Pc), vec![Platform::Steam]));
        let d = detect(&switch_file(&s), "ffx_001").unwrap();
        assert_eq!((d.format, d.platforms.clone()), (Some(Format::Switch), vec![Platform::Switch]));
    }

    #[test]
    fn unverifiable_26880_file_is_ambiguous_and_needs_from() {
        let raw = vec![5u8; 26880];
        let d = detect(&raw, "ffx_001").unwrap();
        assert!(d.format.is_none());
        assert!(d.resolve(None).is_err());
        assert_eq!(d.resolve(Some(Platform::Switch)).unwrap(), (Format::Switch, Platform::Switch));
    }

    #[test]
    fn ps_decrypted_uses_file_name_and_flags_encryption() {
        let s = finalized();
        let mut raw = s.buf.clone();
        raw.extend_from_slice(&[0u8; 1024]);
        assert_eq!(detect(&raw, "SAVES").unwrap().platforms, vec![Platform::Ps3]);
        assert_eq!(detect(&raw, "data0001.bin").unwrap().platforms, vec![Platform::Vita]);
        assert_eq!(detect(&raw, "mystery").unwrap().platforms.len(), 2);
        assert!(detect(&raw, "SAVES").unwrap().warnings.is_empty());
        let n = raw.len();
        raw[n - 1] = 0x42;
        assert!(!detect(&raw, "SAVES").unwrap().warnings.is_empty());
    }

    #[test]
    fn export_steam_to_switch_and_back() {
        let s = finalized();
        let opened = open(steam_file(&s), "ffx_001", None).unwrap();
        assert_eq!(opened.platform, Platform::Steam);
        let ex = opened.container.export(&opened.save, Platform::Switch, None).unwrap();
        let back = open(ex.bytes, "ffx_002", None).unwrap();
        assert_eq!(back.platform, Platform::Switch);
        assert_eq!(back.save.buf, s.buf);
    }

    #[test]
    fn rejects_oversized_and_unknown_files() {
        assert!(detect(&vec![0u8; 30000], "x").is_err());
        assert!(detect(&vec![0u8; 1000], "x").is_err());
    }
}
