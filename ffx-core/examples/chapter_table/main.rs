//! Makes `ffx-core/src/chapters.txt`, the table behind chapter skip. For development only.
//!
//! The Steam version's `FFX_Data.vbf` holds 110 saves its developers made along one playthrough.
//! This writes down what changes from one to the next, for the bytes a skip covers. The saves are
//! Square Enix's data: never commit them.
//!
//!     cargo run -p ffx-core --example chapter_table -- <FFX_Data.vbf> > ffx-core/src/chapters.txt
//!
//! With `--checksums` it prints `ffx-core/tests/chapter_checksums.txt` instead, straight from the saves.

mod vbf;

use ffx_core::chapter::{checksum, covered};
use ffx_core::save::{crc_status, CrcStatus, Save};
use ffx_core::strength::Goal;
use std::path::Path;

const COUNT: usize = 110;
const FOLDER: &str = "ffx_data/gamedata/ps3data/savesforviewer/";
const PLAY_TIME: usize = 252;

fn main() -> Result<(), String> {
    let path = std::env::args().nth(1).ok_or("usage: chapter_table <FFX_Data.vbf, or a folder with the saves 1 to 110>")?;
    let saves = read(Path::new(&path))?;
    let checksums = std::env::args().any(|a| a == "--checksums");
    print!("{}", if checksums { sums(&saves) } else { table(&saves) });
    Ok(())
}

fn read(path: &Path) -> Result<Vec<Save>, String> {
    let mut archive = if path.is_dir() { None } else { Some(vbf::Vbf::open(path)?) };
    (1..=COUNT)
        .map(|n| {
            let data = match &mut archive {
                Some(a) => a.read(&format!("{FOLDER}{n}"))?.ok_or(format!("save {n} is not in the archive"))?,
                None => std::fs::read(path.join(n.to_string())).map_err(|e| format!("{n}: {e}"))?,
            };
            if !matches!(crc_status(&data), CrcStatus::Valid(_)) {
                return Err(format!("save {n} is damaged"));
            }
            Save::from_bytes(&data)
        })
        .collect()
}

fn minutes(s: &Save) -> u32 {
    s.uint(PLAY_TIME, 4).unwrap_or(0) / 60
}

fn sums(saves: &[Save]) -> String {
    let goals = Goal::along(&saves.iter().collect::<Vec<_>>());
    saves.iter().zip(&goals).enumerate().map(|(n, (s, g))| format!("{} {:016x}\n", n + 1, checksum(s, minutes(s), g))).collect()
}

fn table(saves: &[Save]) -> String {
    let covered = covered();
    let goals = Goal::along(&saves.iter().collect::<Vec<_>>());
    let mut out = String::from("# Story points for chapter skip, made with examples/chapter_table. See chapter.rs for the format.\n");
    out += &format!("mix {}\n", goals[0].mix_line());
    for (n, (s, goal)) in saves.iter().zip(&goals).enumerate() {
        out += &format!("{} time {} {}\n", n + 1, minutes(s), goal.line());
        let changed = covered.iter().filter(|&&i| s.bytes()[i] != if n == 0 { 0 } else { saves[n - 1].bytes()[i] });
        let mut last = None;
        for &i in changed {
            if last.is_none_or(|l| l + 1 != i) {
                out += &format!("{} {i}", if last.is_some() { "\n" } else { "" });
            }
            out += &format!(" {}", s.bytes()[i]);
            last = Some(i);
        }
        out.push('\n');
    }
    out
}
