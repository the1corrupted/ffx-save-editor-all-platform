//! What the command-line tool does with arguments it can't use.

#![allow(clippy::unwrap_used)]

use std::process::{Command, Output};

const SAVE: &[u8] = include_bytes!("fixtures/ffx_012");

/// Run a command on a copy of a save. Gives the output, and the save afterwards.
fn run(name: &str, command: &str, args: &[&str]) -> (Output, Vec<u8>) {
    let dir = std::env::temp_dir().join(format!("ffx-cli-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("ffx_012");
    std::fs::write(&file, SAVE).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ffx-save-editor")).arg(command).arg(&file).args(args).output().unwrap();
    let after = std::fs::read(&file).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    (out, after)
}

#[test]
fn arguments_that_make_no_sense_change_nothing() {
    let cases: [(&str, &[&str], &str); 6] = [
        ("bit", &["0x100", "3", "on"], "a bit is 0 or 1, not 'on'"),
        ("bit", &["0x100", "3"], "missing argument"),
        ("bit", &["0xffffffffffffffff", "8", "1"], "outside the save"),
        ("set", &["0x100"], "missing argument"),
        ("set", &["0x100", "1"], "even number"),
        ("chapter", &["20", "--catchup"], "unknown option '--catchup'"),
    ];
    for (command, args, why) in cases {
        let (out, after) = run("bad", command, args);
        let said = String::from_utf8(out.stderr).unwrap();
        assert!(!out.status.success() && said.contains(why), "{command} {args:?}: {said}");
        assert!(after == SAVE, "{command} {args:?}");
    }
}

#[test]
fn a_bit_is_switched_on_and_off() {
    for (value, want) in [("1", 0b1000), ("0", 0)] {
        let (out, after) = run("good", "bit", &["0x100", "3", value]);
        assert!(out.status.success());
        assert_eq!(after[0x100], SAVE[0x100] & !0b1000 | want);
    }
}
