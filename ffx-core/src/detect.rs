//! Work out which platform a save file came from.
//!
//! Evidence, strongest first:
//!   1. File size. Unique for PS2 (25,848), Vita/PS3/PS4 decrypted (26,872), PSU (64,512).
//!   2. The embedded CRC. Steam and Switch saves are both 26,880 bytes, but the save data
//!      starts at offset 0 on Steam and offset 8 on Switch; whichever offset yields a valid CRC wins.
//!   3. File name (`SAVES`, `dataNNNN.bin`, `ffx_NNN`), used only to separate PS3 from Vita.
//!   4. Encryption check: decrypted PlayStation saves end with zero bytes.
//!
//!   5. The contents (`sense`). A file whose items and equipment mostly aren't in the game is refused, whatever its
//!      size and checksum. One that makes sense but fails its checksum is a damaged save: see `Detection::suspect`.
//!
//! Every test that ran is recorded in `Detection::checks` so the result can be explained.

use crate::format::{Container, Format, HD_LEN, PSU_LEN, PS_LEN};
use crate::edit::{self, INVENTORY_SLOTS};
use crate::equipment::{Record, AUTO_ABILITY_SLOTS, RECORDS};
use crate::platform::Platform;
use crate::save::{crc_status, CrcStatus, Save, SAVE_LEN};
use crate::tables;
use crate::translate::{msg, thousands, tr, trn};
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
    /// Set by [`open`] when the save data makes sense but its checksum doesn't match, as in a damaged save. Front ends should confirm before showing or writing it.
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
        CrcStatus::Valid(crc) => tr!("valid ({crc})", crc = format!("{crc:#06x}")),
        CrcStatus::Unset => tr("not set").to_string(),
        CrcStatus::Mismatch { stored, computed } => {
            let (stored, computed) = both(stored, computed);
            tr!("stored {stored}, computed {computed}", stored, computed)
        }
    }
}

/// The two stored checksums and the right one, in hex.
fn both(stored: (u16, u16), computed: u16) -> (String, String) {
    (format!("{:#06x}/{:#06x}", stored.0, stored.1), format!("{computed:#06x}"))
}

fn is_valid(s: CrcStatus) -> bool {
    matches!(s, CrcStatus::Valid(_))
}

fn detect_pc_or_switch(raw: &[u8], d: &mut Detection) {
    let steam = crc_status(&raw[..SAVE_LEN]);
    let switch = crc_status(&raw[8..8 + SAVE_LEN]);
    d.checks.push(Check { name: tr("CRC with save data at offset 0 (Steam)"), ok: is_valid(steam), detail: describe(steam) });
    d.checks.push(Check { name: tr("CRC with save data at offset 8 (Switch)"), ok: is_valid(switch), detail: describe(switch) });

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
            d.checks.push(Check { name: tr("weak: all-zero padding after offset 25,848 (Steam-style)"), ok: steam_tail, detail: String::new() });
            d.checks.push(Check { name: tr("weak: 0xFF marker at 25,856 then zeros (Switch-style)"), ok: switch_tail, detail: String::new() });
            // The original editor's heuristic: any zero in the 9 bytes at 25,848 means Switch.
            let any_zero = raw[SAVE_LEN..SAVE_LEN + 9].contains(&0);
            d.guess = Some(if switch_tail || (any_zero && !steam_tail) { Platform::Switch } else { Platform::Steam });
            d.platforms = vec![Platform::Steam, Platform::Switch];
            // A damaged save still has what surrounds it, or its items and equipment in one of the two places.
            let total = |data| if makes_sense(data) { sense(data).iter().sum::<usize>() } else { 0 };
            let (steam, switch) = (total(&raw[..SAVE_LEN]), total(&raw[8..8 + SAVE_LEN]));
            let found = match (steam_tail, switch_tail) {
                (true, false) if steam > 0 => Some(true),
                (false, true) if switch > 0 => Some(false),
                _ if steam != switch => Some(steam > switch),
                _ => None,
            };
            if let Some(is_steam) = found {
                let (format, platform) = if is_steam { (Format::Pc, Platform::Steam) } else { (Format::Switch, Platform::Switch) };
                d.checks.push(Check { name: tr("padding, items and equipment"), ok: true, detail: tr!("as in a {platform} save", platform = platform.name()) });
                d.format = Some(format);
                d.platforms = vec![platform];
                return;
            }
            d.warnings.push(tr("Steam and Switch saves share a size and neither CRC validated").to_string());
        }
    }
}

fn detect_ps_decrypted(raw: &[u8], file_name: &str, ext: &str, d: &mut Detection) {
    let status = crc_status(&raw[..SAVE_LEN]);
    d.checks.push(Check { name: tr("CRC with save data at offset 0"), ok: is_valid(status), detail: describe(status) });

    let tail_zero = raw[raw.len() - 8..].iter().all(|&b| b == 0);
    d.checks.push(Check { name: tr("last 8 bytes are zero (decrypted)"), ok: tail_zero, detail: String::new() });
    if !tail_zero {
        d.warnings.push(tr("the file looks encrypted; converting it may corrupt the save").to_string());
    } else if matches!(status, CrcStatus::Mismatch { .. }) {
        d.warnings.push(tr("the CRC doesn't match; the file may be corrupt or edited by another tool").to_string());
    }

    d.format = Some(Format::PsDecrypted);
    if file_name == "SAVES" {
        d.checks.push(Check { name: tr("file name is 'SAVES' (PS3)"), ok: true, detail: String::new() });
        d.platforms = vec![Platform::Ps3];
    } else if is_vita_name(file_name) || ext == "bin" {
        d.checks.push(Check { name: tr("file name looks like dataNNNN.bin (Vita)"), ok: true, detail: String::new() });
        d.platforms = vec![Platform::Vita];
    } else {
        d.warnings.push(tr("PS3, PS4 and Vita saves have identical layouts; name the file or pass --from to say which").to_string());
        d.platforms = vec![Platform::Ps3, Platform::Vita];
    }
}

/// Inspect `raw` (a whole save file named `file_name`) and report what it is.
pub fn detect(raw: &[u8], file_name: &str) -> Result<Detection, String> {
    let ext = Path::new(file_name).extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mut d = Detection { format: None, platforms: vec![], checks: vec![], warnings: vec![], guess: None, suspect: None };
    d.checks.push(Check { name: tr("file size"), ok: true, detail: trn!(raw.len(), "{n} byte", "{n} bytes", n = thousands(raw.len() as u64)) });

    match raw.len() {
        SAVE_LEN => {
            d.format = Some(Format::Ps2Raw);
            d.platforms = vec![Platform::Ps2];
        }
        PSU_LEN if ext == "psu" => {
            d.format = Some(Format::Psu);
            d.platforms = vec![Platform::Ps2];
        }
        0x840000 => return Err(tr("PS2 memory card images aren't supported yet").into()),
        HD_LEN => detect_pc_or_switch(raw, &mut d),
        PS_LEN => detect_ps_decrypted(raw, file_name, &ext, &mut d),
        n if n > HD_LEN => return Err(tr!("{n} bytes is too large to be a Final Fantasy X save", n = thousands(n as u64))),
        n => return Err(tr!("unrecognised save size ({n} bytes)", n = thousands(n as u64))),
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
    if detection.format.is_none() && !makes_sense(&raw[..SAVE_LEN]) && !makes_sense(&raw[8..8 + SAVE_LEN]) {
        return Err(tr(NO_SAVE).into());
    }
    let (format, platform) = detection.resolve(forced)?;
    let (container, save) = Container::open(raw, format, platform)?;
    if !makes_sense(&save.buf) {
        return Err(tr(NO_SAVE).into());
    }
    detection.suspect = plausibility(&save, format.has_crc());
    add_edition_checks(&mut detection, &save, platform);
    Ok(Opened { container, save, detection, platform })
}

const NO_SAVE: &str = msg!("it isn't a Final Fantasy X save. It has the right size, but not the contents: most of its items and equipment aren't in the game");

/// How much of the inventory or of the equipment has to be in the game, in percent. Real saves have all of it, and
/// random data under 1%. In between is room for damage.
const SENSE: usize = 50;

/// How many of the item codes, and of the equipment's ability codes, in some save data are ones the game has, in
/// percent. Zeros count as neither, so a blank file has none.
fn sense(data: &[u8]) -> [usize; 2] {
    let s = Save { buf: data.to_vec() };
    let percent = |table: &'static [tables::Entry], codes: Vec<[u8; 2]>| {
        let known = codes.iter().filter(|&code| *code != [0, 0] && tables::find_memory(table, code).is_some()).count();
        (100 * known).checked_div(codes.iter().filter(|&code| *code != [0, 0]).count()).unwrap_or(0)
    };
    let items = (0..INVENTORY_SLOTS).filter_map(|i| edit::inventory_slot(&s, i).ok()).map(|i| [i.index, i.kind]);
    let records = (0..RECORDS).filter_map(|i| Record::read(&s, i).ok());
    let abilities = records.flat_map(|r| (0..AUTO_ABILITY_SLOTS).map(move |i| r.auto_ability_code(i)));
    [percent(tables::ITEMS, items.collect()), percent(tables::AUTO_ABILITIES, abilities.collect())]
}

/// One of the two is enough, as damage to a file is often one block of it.
fn makes_sense(data: &[u8]) -> bool {
    sense(data).iter().any(|&percent| percent >= SENSE)
}

/// Real saves are never without a matching CRC, but for a PS2 save that has both CRC fields at zero, which proves
/// nothing either way.
fn plausibility(save: &Save, has_crc: bool) -> Option<String> {
    let b = &save.buf;
    match crc_status(b) {
        CrcStatus::Mismatch { stored, .. } if !has_crc => {
            Some(tr!("The checksum fields of this PS2 save hold {stored}, which don't match its data. The save may be damaged.", stored = both(stored, 0).0))
        }
        CrcStatus::Mismatch { stored, computed } => {
            let (stored, computed) = both(stored, computed);
            Some(tr!("The save's checksum doesn't match (stored {stored}, computed {computed}). It may be damaged, or was edited by a tool that didn't update the checksum.", stored, computed))
        }
        _ => None,
    }
}

/// Extra evidence from the save contents: which sphere grid it uses tells the original PS2 release
/// (Original grid) apart from the International release and the HD Remaster (Standard / Expert).
fn add_edition_checks(d: &mut Detection, save: &Save, platform: Platform) {
    let Ok(e) = crate::sphere::edition(save) else { return };
    d.checks.push(Check {
        name: tr("sphere grid"),
        ok: true,
        detail: trn!(e.international_nodes, "{grid} ({n} International-only ability node)", "{grid} ({n} International-only ability nodes)", grid = e.summary, n = e.international_nodes),
    });
    if let Some(w) = e.warning {
        d.warnings.push(w);
    }
    if !e.grid.is_international() && platform != Platform::Ps2 {
        d.warnings.push(tr!("This {platform} save uses the Original sphere grid, which only the first PS2 release has. It may be a converted PS2 save.", platform = platform.name()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{EARLY, LATER};
    use crate::format::SWITCH_HEADER_FFXED;

    fn finalized() -> Save {
        let mut s = Save { buf: LATER[..SAVE_LEN].to_vec() };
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

    /// Random bytes, the same ones for the same seed.
    fn noise(seed: u64, len: usize) -> Vec<u8> {
        let mut random = crate::sphere::SplitMix(seed);
        (0..len).map(|_| random.below(256) as u8).collect()
    }

    const EACH_LAYOUT: [(usize, &str); 5] = [(SAVE_LEN, "ffx_001"), (PS_LEN, "SAVES"), (PS_LEN, "data0001.bin"), (PS_LEN, "x"), (HD_LEN, "ffx_001")];

    #[test]
    fn random_data_is_refused() {
        let others = [(0, "ffx_001"), (1, "ffx_001"), (SAVE_LEN - 1, "ffx_001"), (SAVE_LEN + 1, "ffx_001"), (HD_LEN + 1, "ffx_001"), (PSU_LEN, "ffx_001"), (PSU_LEN, "save.psu"), (0x840000, "card.ps2")];
        for seed in 1..=10 {
            for (len, name) in EACH_LAYOUT.into_iter().chain(others) {
                assert!(open(noise(seed, len), name, None).is_err(), "{len} bytes of seed {seed} as {name}");
            }
            for (len, name) in EACH_LAYOUT {
                // Behind the header of a real save, and with everything around the save as it should be.
                let mut s = Save { buf: noise(seed, SAVE_LEN) };
                s.buf[..64].copy_from_slice(&LATER[..64]);
                let bad = s.buf.clone();
                s.finalize(true);
                let good = s.buf.clone();
                s.finalize(false);
                for (crc, data) in [("wrong", bad), ("right", good), ("no", s.buf)] {
                    let mut raw = data;
                    raw.resize(len, 0);
                    for forced in [None, Some(Platform::Steam), Some(Platform::Ps2)] {
                        let e = open(raw.clone(), name, forced).err().unwrap_or_else(|| panic!("{len} bytes of seed {seed} as {name} with {crc} checksum"));
                        assert!(e.contains("isn't a Final Fantasy X save") || forced.is_some(), "{e}");
                    }
                }
            }
        }
        for (len, name) in EACH_LAYOUT {
            for b in [0, 5, 0xFF] {
                assert!(open(vec![b; len], name, None).is_err(), "blank");
            }
        }
    }

    /// Damage leaves most of a save in place, so it opens, with the question or warning that `suspect` brings.
    #[test]
    fn a_damaged_save_still_opens() {
        let mut noticed = 0;
        for real in [EARLY, LATER] {
            let s = Save { buf: real[..SAVE_LEN].to_vec() };
            assert_eq!(sense(&s.buf), [100, 100]);
            let blocks = (64..SAVE_LEN - 1000).step_by(500).map(|at| at..at + 1000);
            let one_byte = 16000..16001;
            for damage in blocks.chain(std::iter::once(one_byte)) {
                let mut s = Save { buf: s.buf.clone() };
                s.buf[damage.clone()].copy_from_slice(&noise(4, damage.len()));
                let ps = [&s.buf[..], &[0; 1024]].concat();
                for (raw, name, platform) in [(steam_file(&s), "ffx_001", Platform::Steam), (switch_file(&s), "ffx_001", Platform::Switch), (s.buf.clone(), "ffx_001", Platform::Ps2), (ps, "SAVES", Platform::Ps3)] {
                    let op = open(raw, name, None).unwrap();
                    assert_eq!(op.platform, platform, "{damage:?}");
// The game's checksum is weak and misses some of the damage.
                    let missed = is_valid(crc_status(&s.buf));
                    noticed += usize::from(!missed);
                    assert_eq!(op.detection.suspect.is_none(), missed, "{damage:?}");
                    assert!(op.save.buf == s.buf);
                }
            }
            // Fine, and so is a PS2 save without a checksum.
            assert_eq!(open(real.to_vec(), "ffx_001", None).unwrap().detection.suspect, None);
            let mut s = s;
            s.finalize(false);
            assert_eq!(open(s.buf, "ffx_001", None).unwrap().detection.suspect, None);
        }
        assert!(noticed > 300, "{noticed}");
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
