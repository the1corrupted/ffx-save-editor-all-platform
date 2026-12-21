# Development notes

Material for people building or maintaining the editor. The [README](../README.md) is for people
using it.

## Workspace

This is a Cargo workspace with two crates:

* `ffx-core`: everything that touches bytes. Formats, CRC, detection, export, lookup tables and the
  typed edit layer, plus the `ffx-save-editor` command-line tool. No UI code.
* `ffx-gui`: the egui desktop app. It only draws widgets and calls `ffx-core`.

```
cargo test                                     # both crates
cargo run --release -p ffx-gui -- [save-file]  # desktop app
cargo run --release -p ffx-core -- info ffx_001
```

On Linux the GUI needs the usual X11/Wayland libraries (for example `libxkbcommon-x11-0`, `libgl1`).

Tests worth knowing about:

* A GUI test draws every tab against both real saves in `ffx-core/tests/fixtures` and checks that
  no byte changes.
* `Platform::verified` marks the platforms whose layout and CRC were checked against real saves
  (only Steam so far). Flip it when a real save from another platform checks out.
* `Save::refresh_crc` recomputes the CRC alone, like the Python converter. The editor doesn't use
  it, since saving always applies the Java stamp first.

## Lookup tables and generators

* `ffx-core/src/tables.rs` (`ffx-core/tools/gen_tables.py`): items, auto-abilities, equipment per
  character, appearances, damage formulas, party members, blitzball data and more.
* `ffx-core/src/flags.rs` (`ffx-core/tools/gen_flags.py`): ability and overdrive bits.
* `ffx-core/src/misc_flags.rs` (`ffx-core/tools/gen_misc.py`): key items, bosses, sidequest and
  story flags.
* `ffx-core/src/equipment.rs`, `misc.rs`, `edit.rs`: typed field access, tested against both real
  Steam saves.

## App theming

The sphere grid's saved-versus-pending markers use Catppuccin Mocha colours: green for unlocked in
the save, teal for will unlock on Apply, red for will lock on Apply. The node list and the node
editor's checkboxes use the same colours.

## Sphere grid maps

`ffx-gui/assets/<grid>_map.txt` is built by `ffx-gui/assets/source/game_layout_to_map.py` from the
layout tables in `ffx-gui/assets/source/game_layout/`. The maps were first traced from the pictures
in `ffx-gui/assets/source/` by `ffx-gui/assets/build_maps.py`, then replaced by the game's own layouts. The
pictures and that script are kept only for reference. Neither the traced nor the game layouts come
from the Java source.

The map reads raw mouse-wheel events, so line-based wheels (X11, Wayland, Windows) and pixel-based
touchpads zoom the same way. The Zoom label's tooltip counts the wheel events the map has seen,
which helps when a mouse doesn't zoom.

## CI and releases

GitHub Actions (`.github/workflows/rust.yml`) runs the tests and builds release binaries for pushes
to `main` and pull requests that change code: `ffx-core/`, `ffx-gui/`, `Cargo.toml`, `Cargo.lock` or
the workflow itself. README, licence and other doc-only changes skip it. Version tags always build,
and *Run workflow* on the Actions tab builds on demand. Builds from pushes and pull requests can be
downloaded from the "Artifacts" section of the workflow run.

* Windows: `ffx-save-editor-<version>-windows-x86_64.exe`, the GUI only, built with MSVC and the C
  runtime linked statically.
* Linux: `ffx-save-editor-<version>-linux-x86_64.tar.gz` with both binaries, the README and the
  licence files, built on Ubuntu 22.04 (so it needs glibc 2.35 or newer).

To publish a release, bump `version` in both crates' `Cargo.toml`, then push a version tag:

```
git tag v0.1.2
git push origin v0.1.2
```

Creating the release (with a new tag) on GitHub's website works too. The workflow builds both
files and attaches them to the release, creating the release if it doesn't exist yet. This takes
about six minutes, so a release made on the website shows only the source archives until the build
finishes.
