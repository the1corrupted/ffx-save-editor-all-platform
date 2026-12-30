//! The command-line tool, `ffx-save-editor`. Run it without arguments for its commands.

use ffx_core::chapter;
use ffx_core::detect::{self, Detection, Opened};
use ffx_core::edit::{self, CHARACTERS};
use ffx_core::format::{SWITCH_HEADER_CONVERTER, SWITCH_HEADER_FFXED};
use ffx_core::language::{self, Language};
use ffx_core::platform::Platform;
use ffx_core::session::{back_up, write_file};
use ffx_core::strength;
use ffx_core::tables;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
ffx-save-editor <command> <file> [args] [options]

commands:
  info <file>                       detected platform, the checks behind it, CRC status, characters
  verify <file>                     check the stored CRC against a fresh computation
  export <file> --to <platform>     convert for another platform (alias: convert)
  chapters                          list the story points `chapter` can move a save to
  chapter <file> <number>           move the save to one of them;
                                    --catch-up also adds sphere levels and spheres to bring the
                                    whole party to that point's level, or --auto-build spends
                                    those levels on the sphere grid and tops up gil, items
                                    and battles
  get <file> <offset> [len]         hex dump (default len 16)
  set <file> <offset> <hex bytes>   write bytes, e.g. set save.bin 0x5C10 11
  bit <file> <offset> <bit> <0|1>   set one bit (bit may be > 7)
  name <file> <offset>              read a zero-terminated FFX string
  setname <file> <offset> <text>    write a zero-terminated FFX string

options:
  --from <platform>        override detection (needed when a 26,880-byte file can't be verified)
  --to <platform>          export target
  --language <language>    language to export as (default: the save's own):
                           english, french, german, italian, spanish, japanese, chinese, korean
  -o <path>                output file (edits write in place with a .bak unless given)
  --force                  let export overwrite an existing file, and let edits and exports
                           write a save whose checksum doesn't match
  --switch-header <h>      Switch header for export: ffxed, converter, or 16 hex digits

platforms: ps2, steam (pc), switch, ps3, vita, ps4 (source only)
Offsets are decimal or 0x-hex.";

fn num(s: &str) -> Result<usize, String> {
    let r = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => usize::from_str_radix(h, 16),
        None => s.parse(),
    };
    r.map_err(|_| format!("bad number '{s}'"))
}

fn hex_bytes(parts: &[String]) -> Result<Vec<u8>, String> {
    let joined: String = parts.concat().chars().filter(|c| !c.is_whitespace()).collect();
    if !joined.len().is_multiple_of(2) || !joined.is_ascii() {
        return Err("hex data needs an even number of hex digits".into());
    }
    (0..joined.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&joined[i..i + 2], 16).map_err(|_| "bad hex digit".to_string()))
        .collect()
}

fn parse_header(s: &str) -> Result<[u8; 8], String> {
    match s {
        "ffxed" => Ok(SWITCH_HEADER_FFXED),
        "converter" => Ok(SWITCH_HEADER_CONVERTER),
        _ => {
            let b = hex_bytes(&[s.to_string()])?;
            <[u8; 8]>::try_from(b.as_slice()).map_err(|_| "a Switch header must be exactly 8 bytes".to_string())
        }
    }
}

struct Opts {
    pos: Vec<String>,
    from: Option<Platform>,
    to: Option<Platform>,
    out: Option<PathBuf>,
    force: bool,
    switch_header: Option<[u8; 8]>,
    language: Option<Language>,
    catch_up: bool,
    auto_build: bool,
}

fn parse_args(args: Vec<String>) -> Result<Opts, String> {
    let mut o = Opts { pos: vec![], from: None, to: None, out: None, force: false, switch_header: None, language: None, catch_up: false, auto_build: false };
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--from" | "--format" | "--to" => {
                let v = it.next().ok_or("missing value after option")?;
                let p = Platform::parse(&v).ok_or(format!("unknown platform '{v}'"))?;
                if a == "--to" {
                    o.to = Some(p);
                } else {
                    o.from = Some(p);
                }
            }
            "-o" => o.out = Some(PathBuf::from(it.next().ok_or("missing value after -o")?)),
            "--language" => {
                let v = it.next().ok_or("missing value after --language")?;
                o.language = Some(Language::parse(&v).ok_or(format!("unknown language '{v}'"))?);
            }
            "--catch-up" => o.catch_up = true,
            "--auto-build" => o.auto_build = true,
            "--force" => o.force = true,
            "--switch-header" => o.switch_header = Some(parse_header(&it.next().ok_or("missing value after --switch-header")?)?),
            _ if a.starts_with("--") => return Err(format!("unknown option '{a}'")),
            _ => o.pos.push(a),
        }
    }
    Ok(o)
}

fn write_out(path: &Path, bytes: &[u8], backup: bool) -> Result<(), String> {
    if backup {
        if let Some(bak) = back_up(path, None)? {
            println!("backup written to {}", bak.display());
        }
    }
    write_file(path, bytes)
}

fn print_detection(d: &Detection) {
    match d.format {
        Some(f) => println!("layout:    {f:?}"),
        None => println!("layout:    undetermined"),
    }
    let names: Vec<&str> = d.platforms.iter().map(|p| p.name()).collect();
    println!("platform:  {}", names.join(" or "));
    for c in &d.checks {
        let mark = if c.ok { "ok" } else { "--" };
        if c.detail.is_empty() {
            println!("  [{mark}] {}", c.name);
        } else {
            println!("  [{mark}] {}: {}", c.name, c.detail);
        }
    }
    for w in &d.warnings {
        println!("  warning: {w}");
    }
}

fn print_no_room(items: &[(&str, u32)]) {
    for (name, n) in items {
        println!("not added, the inventory is full: {n} {name}");
    }
}

/// Write the edited save.
fn commit(op: &mut Opened, path: &Path, o: &Opts) -> Result<(), String> {
    let bytes = op.render();
    match &o.out {
        Some(out) => write_out(out, &bytes, false),
        None => write_out(path, &bytes, true),
    }
}

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return Err(USAGE.into());
    }
    let cmd = args.remove(0);
    let o = parse_args(args)?;
    if o.language.is_some() && !matches!(cmd.as_str(), "export" | "convert") {
        return Err("--language only works with export".into());
    }
    if cmd == "chapters" {
        for c in chapter::all() {
            println!("{:>3}  {:<26} story {:<5} {:>5}  level {:<4} {}", c.number, c.place(), c.story(), c.play_time(), c.goal.level, c.joined().join(" "));
        }
        return Ok(());
    }

    let file = PathBuf::from(o.pos.first().ok_or("missing <file>")?);
    let arg = |i: usize| o.pos.get(i).ok_or_else(|| "missing argument".to_string());

    let raw = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");

    if cmd == "info" {
        print_detection(&detect::detect(&raw, name)?);
    }
    let mut op = detect::open(raw, name, o.from)?;
    if let Some(why) = &op.detection.suspect {
        let writes = matches!(cmd.as_str(), "export" | "convert" | "set" | "bit" | "setname" | "chapter");
        if writes && !o.force {
            return Err(format!("{why}\nRefusing to write it. Pass --force to go ahead anyway."));
        }
        eprintln!("warning: {why}");
    }

    match cmd.as_str() {
        "info" => {
            println!("using:     {}", op.platform.name());
            println!("status:    {}", op.platform.verification_note());
            println!("language:  {}", language::detected_name(&op.save, op.platform));
            if let Ok(e) = ffx_core::sphere::edition(&op.save) {
                println!("edition:   {} ({} International-only ability nodes)", e.summary, e.international_nodes);
                if let Some(w) = e.warning {
                    println!("warning:   {w}");
                }
            }
            let (a, b) = op.save.stored_crc();
            println!("stored CRC: {a:#06x} / {b:#06x}, computed: {:#06x}", op.save.computed_crc());
            for (i, n) in CHARACTERS.iter().enumerate() {
                let act = edit::activation(&op.save, i)?;
                println!("{n:<8} {}", tables::find_id(tables::ACTIVATION, act).map_or("Unknown", |e| e.name));
            }
            let party: Vec<&str> = (0..7)
                .map(|s| edit::party_member(&op.save, s).map(|id| CHARACTERS.get(id as usize).copied().unwrap_or("Nobody")))
                .collect::<Result<_, _>>()?;
            println!("party order: {}", party.join(", "));
        }
        "verify" => {
            let (a, b) = op.save.stored_crc();
            let calc = op.save.computed_crc();
            if !op.container.format.has_crc() && (a, b) == (0, 0) {
                println!("this {} save has no CRC stored (computed: {calc:#06x})", op.platform.name());
            } else if a == calc && b == calc {
                println!("CRC OK ({calc:#06x})");
            } else {
                return Err(format!("CRC MISMATCH: stored {a:#06x}/{b:#06x}, computed {calc:#06x}"));
            }
        }
        "export" | "convert" => {
            let to = o.to.ok_or("export needs --to <platform>")?;
            let lang = o.language.or(language::detected(&op.save, op.platform));
            let relabelled = language::apply(&mut op.save, op.platform, to, lang).is_some();
            let mut ex = op.container.export(&op.save, to, o.switch_header)?;
            ex.notes.extend(lang.filter(|_| relabelled).map(language::note));
            let out = match &o.out {
                Some(p) => p.clone(),
                None => file.with_file_name(ex.file_name),
            };
            if out == file {
                return Err("refusing to overwrite the input file; choose a different -o".into());
            }
            if out.exists() && !o.force {
                return Err(format!("{} already exists (use --force to overwrite)", out.display()));
            }
            write_out(&out, &ex.bytes, false)?;
            println!("{} -> {}: wrote {} ({} bytes)", op.platform.name(), to.name(), out.display(), ex.bytes.len());
            for n in &ex.notes {
                println!("note: {n}");
            }
            println!("next: {}", ex.instructions);
        }
        "chapter" => {
            let n = num(arg(1)?)?;
            let chapters = chapter::all();
            let c = chapters.iter().find(|c| c.number == n).ok_or(format!("chapters go from 1 to {}", chapters.len()))?;
            if o.catch_up && o.auto_build {
                return Err("pick one of --catch-up and --auto-build".into());
            }
            let catch_up = c.catch_up(&op.save);
            c.apply(&mut op.save);
            if o.auto_build {
                let build = c.auto_build(&op.save)?;
                build.apply(&mut op.save)?;
                for (name, r) in CHARACTERS.iter().zip(&build.routes).filter(|(_, r)| r.used + r.left > 0) {
                    println!("{name}: {} sphere levels spent on {} nodes", r.used, r.nodes.len());
                    if r.left > 0 {
                        println!("  {} levels left: no node within reach", r.left);
                    }
                }
                if !build.locks.is_empty() {
                    println!("locks opened: {}", build.locks.len());
                }
                let short = c.shortfall(&op.save);
                short.give(&mut op.save)?;
                for (what, n) in [("gil", short.gil), ("battles", short.battles)].into_iter().chain(short.items).filter(|(_, n)| *n > 0) {
                    println!("+{n} {what}");
                }
                print_no_room(&short.no_room);
            }
            if o.catch_up {
                catch_up.give(&mut op.save)?;
                for (name, n) in CHARACTERS.iter().zip(catch_up.levels).filter(|(_, n)| *n > 0) {
                    println!("{name}: +{n} sphere levels");
                }
                for (name, n) in &catch_up.spheres {
                    println!("+{n} {name}");
                }
                print_no_room(&catch_up.no_room);
                if catch_up.over_limit {
                    println!("{}", strength::LIMIT_WARNING);
                }
            }
            commit(&mut op, &file, &o)?;
            println!("moved to {} (story {})", c.place(), c.story());
            if let Some(note) = c.missing_names(&op.save) {
                println!("note: {note}");
            }
        }
        "get" => {
            let off = num(arg(1)?)?;
            let len = o.pos.get(2).map(|s| num(s)).transpose()?.unwrap_or(16);
            for (i, row) in op.save.get(off, len)?.chunks(16).enumerate() {
                let hex: Vec<String> = row.iter().map(|b| format!("{b:02x}")).collect();
                println!("{:06x}: {}", off + i * 16, hex.join(" "));
            }
        }
        "set" => {
            let off = num(arg(1)?)?;
            arg(2)?;
            let data = hex_bytes(&o.pos[2..])?;
            op.save.set(off, &data)?;
            commit(&mut op, &file, &o)?;
        }
        "bit" => {
            let (off, bit) = (num(arg(1)?)?, num(arg(2)?)?);
            let on = match arg(3)?.as_str() {
                "0" => false,
                "1" => true,
                other => return Err(format!("a bit is 0 or 1, not '{other}'")),
            };
            op.save.set_bit(off, bit, on)?;
            commit(&mut op, &file, &o)?;
        }
        "name" => println!("{}", op.save.text(num(arg(1)?)?)?),
        "setname" => {
            op.save.set_text(num(arg(1)?)?, arg(2)?)?;
            commit(&mut op, &file, &o)?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
