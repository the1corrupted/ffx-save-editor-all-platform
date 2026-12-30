# Development notes

For people who build or maintain the editor. The [README](../README.md) and the app's Help are for people who use it, and
describe things in plain words. What the bytes mean belongs here.

* [Getting started](#getting-started): building, which file holds what, tests, screenshots
* [Working on the app](#working-on-the-app): text, languages, saving, warnings, undo, comparing, generated tables
* [Releases](#releases)
* [The save file](#the-save-file): files and platforms, checksum, language, byte map, what we found out and how sure it is
* [Characters](#characters), [Equipment](#equipment), [Items](#items), [Misc / Flags](#misc--flags),
  [Sphere grid](#sphere-grid), [Blitzball](#blitzball), [Chapter Skip and new saves](#chapter-skip-and-new-saves): the rules
  each part follows, and why
* [The Java editor](#the-java-editor): its action numbers, and what isn't ported

## Getting started

### Workspace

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

### Which file holds what

To follow what happens to a save, start with `ffx-core/src/session.rs`, which opens and writes one, then
`ffx-gui/src/main.rs`, which has the app's state and what it does in each frame. Every file begins with what it is for.

| `ffx-core/src/` | What it holds |
|---|---|
| `session`, `save`, `text` | the open file, its 25,848 bytes, and the game's text encoding |
| `detect`, `format`, `platform`, `crc`, `language` | what kind of file it is, and exporting it for another platform |
| `layout` | the whole save as a struct, with a place for every byte (see [The struct](#the-struct)) |
| `schema` | how every value is stored and its range, once for all the others (see [The schema](#the-schema)) |
| `edit`, `equipment`, `misc`, `blitzball`, `sphere` | reading and changing the values, one file for each part of the editor |
| `tables`, `flags`, `misc_flags`, `ability_types` | names and codes, made by the generators below |
| `item_groups` | the types of items, and their order in lists |
| `bits`, `actions` | switches of several bits, and the buttons that change many values |
| `abilities`, `overdrives`, `overdrive_modes`, `stat_caps`, `aeon`, `celestial`, `arena` | values that depend on each other |
| `chapter`, `strength`, `supplies`, `auto_build`, `new_save` | Chapter Skip, Auto-build, and new saves: "Generate me a save" and New Game+ |
| `shortcuts`, `arrange` | the ready-made gear in the Equipment tab's Actions menu; sorting equipment and removing what nobody wears |
| `bundles` | the sets of items in the Items tab's Actions menu |
| `changes`, `copying`, `unmapped` | comparing two saves, cloning a value, and values nobody has a field for |
| `saves_folder` | where the game keeps its saves |
| `translate`, `templates` | the text in other languages, and the lists a translator fills in |

| `ffx-gui/src/` | What it holds |
|---|---|
| `main`, `startup` | the app's state and each frame; opening the window |
| `files`, `questions`, `save_check` | open, save, export and Revert; what the app asks before it goes on, and before it writes a save with yellow warnings or over a file that something else changed |
| `top_bar`, `status_bar`, `first_screen`, `warnings` | the parts of the main window around the tabs |
| `characters`, `equipment`, `items`, `misc_tab`, `unmapped_view` | the tabs |
| `extra_windows` | opening and closing the windows, whose contents are in `sphere_window` (its map in `sphere_map`), `blitzball_window`, `arena_window`, `chapter_window`, `details_window`, `help` and `about` |
| `pending` | changes to the sphere grid that wait for a save |
| `history`, `patch` | undo and redo; the differences between two states that its steps hold |
| `languages` | which language the editor is in |
| `widgets` | small parts used everywhere, such as number fields and lists |

### Windows, X11 and renderers

* **Wayland:** the window opens on Wayland where the desktop runs it. If that fails and `DISPLAY` is set, `startup.rs` starts over
  through X11. An empty `WAYLAND_DISPLAY` does that from the start. There is no drag and drop on Wayland, and the first screen doesn't
  offer it: winit 0.30 has no file drops there. Listening for them beside winit doesn't work either: KWin 5.27 to at least 6.4 tells
  only an app's first `wl_data_device` about a drag, and that one belongs to egui's clipboard. `takes_drops` can go once eframe uses
  a winit that reports drops there.
* **Renderer:** on Windows the app draws with Direct3D 12 (through wgpu), and starts over once with OpenGL if that fails.
  Elsewhere OpenGL comes first, then wgpu. `FFX_RENDERER=glow` or `FFX_RENDERER=wgpu` picks one. If neither works, an error box
  says why, and the error goes to `ffx-save-editor-error.log` in the temp folder.
* **Closing with unsaved edits** asks in a system alert. On Linux that needs `zenity`; without it the app asks in its own window.

### Tests

Tests are in `tests/unit` of each crate, one file for each source file, with the same name. The source file ends with a pointer to it:

```rust
#[cfg(test)]
#[path = "../tests/unit/items.rs"]
mod tests;
```

That makes them part of the source file's module, so they reach what is private in it. Tests of the whole app have files of
their own there, listed in `mod.rs`. `ffx-core/tests/real_steam_save.rs` uses the crate from outside, as the app does.

Shared by the tests:

* `fixtures.rs` of each crate: the saves to test with, `changed` for the places where two saves differ, and in `ffx-core` also `Folder`,
  an empty folder that is deleted again.
* `ffx-gui/tests/unit/app.rs`: `Test` runs the whole app without a window. It clicks and types, and reads what is on screen:
  `Test::new()` has the later save open, and `t.click("Equipment")` clicks the button with that text.

Worth knowing about:

* Drawing never changes a save: the tests in `mod.rs` draw every tab and sphere grid with both real saves and compare every byte.
* Only a save may write to disk. `ffx-gui/tests/unit/write.rs` clicks through every tab and window,
  apart from the buttons that save, and checks that the file and its folder stay untouched. It then undoes and redoes all it
  clicked. A new tab or window goes in its `VIEWS`.
* `history_stress.rs` and `memory.rs` fail when something new is missing from undo. See [Undo and redo](#undo-and-redo).
* `text.rs` checks text sizes, and `no_text_stays_english` finds text that can't be translated. See [Languages](#languages).

### README screenshots

`docs/screenshots/` holds the README pictures: the four tabs at 1280 x 800, the sphere grid window at 1300 x 900, and the first screen, Blitzball, Monster Arena, Chapter Skip and Help windows. They are taken from a release build with the `ffx-core/tests/fixtures/ffx_012` test save open.
Retake them the same way when the UI changes.

## Working on the app

### Layout

Four tabs under a top bar. Drag a save onto the window to open it; Ctrl+S saves.

1. The first row has the files at the left (Open, New, Save, Save As, Export), and at the right Undo and Redo, then Revert, then
   Help and About. Each group is set apart so that a click can't land on the wrong one (`history.rs` in the tests checks the gaps).
2. The second is the open save: name, platform, state, Details, play time and language.
3. The third is the tabs, with the editors that open their own window (Sphere Grid, Blitzball, Monster Arena, Chapter Skip) at the right.

Hover any control to see the exact offset and size it writes.

### Text sizes and emphasis

Text has three sizes, set in `startup.rs` from the constants in `widgets.rs`: small (8 pt), normal (10 pt) and big (13 pt).
Use `.small()`, `.heading()` or nothing, never `.size(…)`. Only the map of the sphere grid has other sizes, as its text follows the zoom.

One text is bold or italic, not both. Text in a color other than white or gray is neither. egui has no bold font:
`.strong()` is only brighter. Headings in a menu are the exception: `widgets::menu_heading` draws gray text twice to make it bold. `text.rs` checks the sizes and that no colored text is italic.

Help has the normal text color, or gray for a note. Only "sphere grid" stands out in it, in the blue of the Sphere Grid button: use `on_hover_help`
and `widgets::help_text` for text that can name it. `no_text_stays_english` fails if it finds one without.

### Languages

The editor is in English, and ready to be in other languages. All its text is looked up by the English text
(`ffx-core/src/translate.rs`), and `ffx-gui/src/languages.rs` picks the language pack for the system's language when the app starts. No
language is switched on yet, so everyone gets English. There is no setting for it either.

The packs are meant for the languages of the game: French, German, Italian, Spanish, Japanese, Traditional Chinese and
Korean. The language of the *save* (`language`) is something else, and doesn't change the editor's.

The game's official names are already there for all seven, in `languages/<language>/game.po`. They come from the Steam version's own files,
matched by their position in its tables. Nothing uses them until the language has its `editor.po` too.

* **Empty entries** are words the game doesn't have, mostly the editor's own labels such as "Longsword Red". They show in English.
* **Nine English words name two things**, and the table has the right name for only one of them: Luck, Grenade, Shield, Healer, Avenger,
  Defender, Katana, Super Goalie and Golden Arm.
* **Crests and sigils** are named after other planets than in English. That is how the game has it: Mars Crest is "土星の印" (Saturn) in Japanese.

#### Writing text

* `tr("Save")` for a fixed text, `tr!("Added a copy in {slot}", slot = name)` with a value in it, and
  `trn!(n, "{n} byte", "{n} bytes", n)` if it depends on a number. A number format goes in the value, not in the braces.
* Make whole sentences. Don't join words or add an "s", because other languages have another order and other endings.
  `translate::list` puts commas between names.
* A text in a constant gets `msg!("Save")`, and `tr` where it is shown. Names in tables stay English there and get `tr` where
  they are shown, so the code can still compare them.
* `tr_in("where it is", "Ma")` for a short word that a translator can't place without a hint.
* Don't compare text that went through `tr`, and don't make an egui id from it where a constant will do.
* Something made of text and kept, like a `static`, goes in a `PerLanguage`.

These stay English: the command line, crash messages, errors only a bug in the editor could cause, names of files, and the licence.

After changing any text, run `UPDATE_TEMPLATES=1 cargo test -p ffx-core templates`, which makes `languages/editor.pot`
(the editor's own text) and `languages/game.pot` (names from the game) again. A test fails if they are out of date. Another
one, `no_text_stays_english`, clicks through the app in a made-up language and lists the text that was forgotten.

#### Adding a language

1. Copy `languages/editor.pot` to `languages/es/editor.po` (Spanish here), and fill it in by hand or with a tool such as Poedit. It needs
   the language's `Plural-Forms` in the header. What is left empty shows in English. `languages/es/game.po` is already there.
2. Translate `ffx-gui/src/help.md` to `languages/es/help.md`, with the same topics in the same order. This can come later.
3. Add a `Translation` to `TRANSLATIONS` in `languages.rs`, with `include_str!` for the files. They become part of the app.
4. `cargo test` checks the plurals and the values in braces. Then look at the app with `LANGUAGE=es` (Linux). The labels under
   Stats on the Characters tab have the least room: "Magic Defense" and "Overdrive Gauge" have to stay short.

When the English text changes, its translation no longer fits and that text shows in English. `msgmerge` or Poedit's "Update from POT" finds the old one.

Japanese, Chinese and Korean also need a font, because the ones in the app don't have their characters. Such a font takes several MB, while a pack
takes a few hundred KB. `App::new` is the place to add it.

### The struct

`SaveData` in `ffx-core/src/layout.rs` is a save in memory: one field after the other, for all 25,848 bytes. `Save` holds one, so
`save.gil.set(500)` and `save.characters[0].strength = 12` work. `Save::bytes` is the same memory as plain bytes, which is what
files, checksums and undo use. Nothing is converted on the way, so a save is written exactly as it was read.

It is the only list of offsets. The number in front of each field is checked by the compiler, and `at!(gil)` gives a field's place,
size and count to the schema and to [Unmapped values](#unmapped-values). A field's type says how sure we are of it:

| Type | Meaning | Bytes |
|---|---|---|
| a plain one, such as `U32` or `Flags<1>` | known | 12,146 |
| `Likely<…>` | we have an idea, which `unmapped::NAMED` explains | 4,226 |
| `AlwaysZero<…>` | 0 in every save we have | 8,778 |
| `NeverChanges<…>` | the same in every save we have, but not 0 | 374 |
| `Unknown<…>` | differs, and nobody knows why | 324 |

The last three come from comparing 180 different saves in December 2026: players' saves and developer saves of the Steam version, saves this editor
wrote, and six PS2 saves. Many are from the same playthrough, so another one may still show something else. Then change the type; nothing
depends on those bytes being what they were, and nothing resets them. Fields without a name are called after their offset, such as
`unknown_686`, and in a `Character` or `Gear` after the byte in the record.

A bit nobody has a checkbox for can have a name in `layout` too, as the [Omega Ruins](#omega-ruins) switches do. The tests in `tests/unit/layout.rs` fail if
a byte is missing, or if the types don't agree with `schema` and `unmapped` or with the test saves.

### The schema

`ffx-core/src/schema.rs` has one line for every value the editor knows: its field in the struct, kind (number, float, code from a table, bits,
flags, text), limit, and who changes it (`Role`). Offset, size and count follow from the field. The offsets elsewhere, in
constants such as `edit::PARTY_ORDER_OFFSET` or `equipment::OWNER`, are taken from it. Single switches stay in the tables `flags`, `misc_flags` and
`misc`, and `schema::switches` collects them.

These follow from it, so a new line in `fields!`, for a field that has a name in the struct, is all they need:

* `Field::read` and `Field::write`, with the limit.
* The unsaved changes and Details › Compare. A field without an area of its own there is listed under Misc by its label.
* [Unmapped values](#unmapped-values), which leave out what `schema::covered` has.
* The undo tests, whose `every_field` changes each field and switch (see [Undo and redo](#undo-and-redo)).

To show it in a tab, add it to a list there: `misc::GROUPS` or `edit::CHARACTER_STATS`. The tests in `tests/unit/schema.rs` fail if two fields share a bit,
or if a changed field has no name in the list of changes.

The schema describes one value at a time, on purpose. Rules that involve several, such as who is enabled when the party changes
(`actions::set_party`), who wears what (`equipment::set_equipped_on`), how many ability slots a piece needs, or the blitzball rank, are
plain functions on top of it. `Field::write` skips them, so use the function where there is one. `misc::Field::write` includes them.

### Reading and writing values

The editor only ever writes what the user changed:

* Drawing a tab never writes anything. If a stored value is above the editor's limit for that
  field, it is shown in amber and left as it is until the user changes it.
* Fields are read in the format the game stores them in. "Gil donated to O'aka" is a 32-bit float
  (700 is stored as `00 00 2F 44`). Read as an integer it would show an impossible 1,176,257,536.
* Codes that aren't in a table show as `Unknown (xx yy)` and are kept.
* A checkbox that drives several bits writes all of them together, and only when its state really changes. If those bits disagree
  in the save, the box shows a mixed state. [Checkboxes with side effects](#checkboxes-with-side-effects) are marked `+`.

**Every way of saving** (Save, Save As, Save all, Ctrl+S, Export) goes through the same steps:

1. `App::commit_staged` applies the pending sphere grid changes and a character name still being typed, so nothing is left out.
2. `App::request_write` asks first if there is a yellow warning (`save_check.rs`). Whatever writes the open save has to go through it.
   Every save button is off while `App::save_locked`.
3. `actions::sync_copies` brings the copies up to date, whatever changed the originals: it counts the Al Bhed Primers into byte
   3212, and copies the game time to bytes 16-19 and the gil, which Java forgot, to 20-23. All three match both real saves.
4. `Save::finalize` writes the [editor stamp](#editor-stamp) and the checksum.

Saving corrects nothing else. HP, MP, overdrive gauges and missing overdrives that are wrong in the file only change through their Fix in the warnings.

The Sphere Grid and Blitzball windows have one save button, "Save all" (`widgets::SaveAll`), which runs the main window's Save.

### Warnings

`list` in `ffx-gui/src/warnings.rs` collects what the tabs mark, plus duplicate item lines, the sphere grid's edition and
`blitzball::problems`, from the save with the pending grid changes in it.

* Put anything seen to break the game in yellow and the rest in gray (`soft`). The ⚠ button takes the worst color.
* What a warning means and what its Fix does is under the part it belongs to, such as [Stat limits](#stat-limits).

### Unsaved changes and comparing

`ffx-core/src/changes.rs` compares `Session::saved` (the save as last opened or saved) with the open save, with the
pending sphere grid changes and a name still being typed in it. A new field in `schema` shows under Misc by its label, until
it gets a place under another area here. `Changes::text` is the line in the bottom bar, `Changes::groups` the list in Details. Values that only follow from another one have `Role::Derived` in the schema and aren't listed.
An [unmapped value](#unmapped-values) is listed with its address. If more than 50 of them differ, a chapter skip or bulk action
did it, and they are "other changes" together.

Details › Compare uses `changes::compare`, which has the same fields but lists every other differing value with
its address, named by `unmapped::at`. It compares the two files as they are on disk (`Session::on_disk`), before
abilities and sphere grid nodes are matched, so nothing shows that the game didn't write. The save with less game time comes first.

A line whose value can be cloned has a `copying::Source`, and `copying::copy` does it with the functions of the value's
own tab. It checks what the other save holds and says why it refuses. Give a new field a `Source` only if it means the
same in every save. Equipment goes to a free slot, because the same slot of another save can hold another piece. Current HP and MP
have none, because they depend on the character's maximum.

### Undo and redo

`ffx-gui/src/history.rs` keeps one copy of the open save, its pending sphere grid changes, the picked language and what
`overdrive_modes::Counts` remembers. A step only holds what differs from the state next to it (`patch.rs`): the changed bytes of the save, and the changed
entries of the pending changes. `swap` applies a patch and leaves the way back in it, so the same one undoes and redoes. When the open
state changes without a step, as saving does, `replace_now` works out the patches on both sides of it again.

It keeps the last 1,000 steps (`MAX_STEPS`). If they take more than 100 MB it drops the oldest, but never goes below 200
(`MIN_STEPS`). Most steps take less than 1 KB, and one that puts the whole sphere grid for everyone among the pending changes takes 150 KB.
A new field in `Snapshot` or `Pending` doesn't compile until its patch has it too.

`App::frame` compares them with the open save at the end of every frame, so a new field or button is covered without doing anything. `changes::between` names the step, or the clicked button does if it changed more than one
thing; `App::edit_name` overrides both. All changes during one drag, or while one field has the focus, are one step. Saving
isn't a step. Any byte that differs makes a step, even one `changes::between` leaves out, except for what `Save::finalize`
writes into every file. A window calls `history::shortcuts` before it draws and `history::watch` after (`window` in `extra_windows.rs` does).
`write.rs` undoes and redoes all it clicked, so a new tab or window in its `VIEWS` is tested too.

`tests/unit/history_stress.rs` makes one edit of every kind, reverts, undoes the Revert, and then goes back to the start and forward
again one step at a time, comparing every byte. It also changes every field, switch and unmapped value (`every_field`, over 30,000 edits), which come from
[the schema](#the-schema), and checks that no byte was left out. So a new field needs nothing here, but a new function does:

* A new public function that takes `&mut Save`, or a new one of `Pending` that takes `&mut self`, belongs in `one_of_each`, or in `NO_EDIT` with the reason.

`history_endurance.rs` goes on for longer. A short random sequence of edits, Undo, Redo, Revert, Discard, Save and Open
runs with the other tests. The rest takes minutes, so run it by hand after changing the history (Linux; the one in a real window needs a display):

```
xvfb-run -a cargo test --release -p ffx-gui endurance -- --ignored --nocapture --test-threads 1
```

It does every value of every field, random sequences checked against a record of their own, the largest edits until the history
is full, and random clicking in a real window. It also prints the memory in use, and fails if anything keeps taking more. The dearest step puts the whole
sphere grid for everyone among the pending changes or takes it out again, and about 650 of those fill the 100 MB.

`memory.rs` counts the bytes the app holds. After Revert only the history may be left over, and after opening another save not even that.
Anything new that is kept for the open save belongs in `App::show_session`, which resets it.

### Lookup tables and generators

* `ffx-core/src/tables.rs` (`ffx-core/tools/gen_tables.py`): items, auto-abilities, equipment per
  character, appearances, damage formulas, party members, blitzball data and more.
  The names the Java editor had wrong are corrected in `FIXED_NAMES`, from the game's English text. Crests and
  sigils get the game's names, with the character in brackets, from `ffx-core/tools/celestial.py`.
* `ffx-core/src/flags.rs` (`ffx-core/tools/gen_flags.py`): ability and overdrive bits.
* `ffx-core/src/ability_types/data.rs` (`ffx-core/tools/gen_ability_types.py`): weapon or armor
  for each auto-ability, from Grayfox96/FFX-RNG-tracker's monster data. `BOTH` in the generator adds what a shop sells.
* `ffx-core/src/misc_flags.rs` (`ffx-core/tools/gen_misc.py`): key items, bosses, sidequest and
  story flags.
* `ffx-core/src/schema.rs`, written by hand: everything else, see [The schema](#the-schema).

## Releases

GitHub Actions (`.github/workflows/rust.yml`) runs the tests and builds release binaries for pushes
to `main` and pull requests that change code: `ffx-core/`, `ffx-gui/`, `languages/`, `Cargo.toml`, `Cargo.lock`,
`tools/` or the workflow itself. README, licence and other doc-only changes skip it. Version tags always build,
and *Run workflow* on the Actions tab builds on demand. Builds from pushes and pull requests can be
downloaded from the "Artifacts" section of the workflow run.

* Windows: `ffx-save-editor-<version>-windows-x86_64.exe`, the GUI only, built with MSVC and the C
  runtime linked statically.
* Linux: `ffx-save-editor-<version>-linux-x86_64.tar.gz` with both binaries, the README and the
  licence files, built on Ubuntu 22.04 (so it needs glibc 2.35 or newer).
* `THIRD_PARTY_LICENSES.txt`: the library and font licences, also in the Linux archive. Made by
  `tools/gen_licenses.py` with [cargo-about](https://github.com/EmbarkStudios/cargo-about). The build
  fails if a new library has a licence that isn't in `tools/about.toml`.

To prepare a release, bump `version` in both crates' `Cargo.toml` and run `cargo build`, which updates
`Cargo.lock` to match (the workflow builds with `--locked` and fails if it doesn't). The About window
shows this version. Once that is on `main`, push a version tag:

```
git tag v0.3.0
git push origin v0.3.0
```

Creating the release (with a new tag) on GitHub's website works too. The workflow builds the
files and attaches them to the release. If the release doesn't exist yet, it creates one with
auto-generated notes, so to publish written notes, create the release on the website with them. This takes
about six minutes, so a release made on the website shows only the source archives until the build
finishes.

## The save file

Offsets are decimal unless written as hex, and count from the start of the save data. Numbers are little-endian. "694.3" means bit
3 of byte 694, the lowest bit being 0. "+ 148 per character" counts from Tidus (0) to Mindy (17), in the order of `edit::CHARACTERS`.

What is said here comes from saves the game wrote, or was seen in the Steam version. A guess, or something known only from a guide or another project, says so.

### Saves and sources we compare with

* **The two test saves**: `ffx_000.work` (early in the story) and `ffx_012` (the "later test save", story 583) in `ffx-core/tests/fixtures`, both from Steam.
* **The developer saves**: 110 saves that Square Enix ships inside the HD Remaster, in `FFX_Data.vbf` under
  `ffx_data/gamedata/ps3data/savesforviewer/` (`1` to `110`). They are PS2 size, on the International Expert grid, with valid checksums, in story order from
  42 to 3210, and look like one whole playthrough. They are Square Enix's data: never commit them, or saves built from them.
* **Players' saves** from the Steam version, and six from the PS2. They aren't in the repository. The PS2 ones come from four playthroughs:
  one near the end of the story with only Wakka's celestial weapon (three saves), one a little later (story 3250) with everything, called the complete one below, one near the end without Tidus's and Wakka's
  celestial weapons, and one that looks made with a cheat device. That last one has four celestial weapons at full power without any of their flags, and five technique slots on a level 3
  blitzball player, so little is based on it.

Other projects, for facts and names. No code from the first three is used:

* [Fahrenheit](https://github.com/fahrenheit-crew/fahrenheit): the save's layout as the game's code has it. Its offsets are 64 lower than ours.
* [ffx-rust](https://github.com/finalpantasy/ffx-rust) (MIT or Apache-2.0): settings, counters, languages, rooms.
* [ffx-atel-sharp](https://github.com/yutamago/ffx-atel-sharp) (MIT): what the game's scripts do with a value.
* [FFXDataParser](https://github.com/Karifean/FFXDataParser) (MIT): names of the variables in the scripts, with a question mark where
  its author isn't sure. Its offsets are 64 lower too.
* [FFX-RNG-tracker](https://github.com/Grayfox96/FFX-RNG-tracker) (MIT): monsters, drops and naming rules of gear.
* [FFX-Sphere-Grid-viewer](https://github.com/Grayfox96/FFX-Sphere-Grid-viewer) (MIT): the grid layouts.

### Where the game keeps its saves

`saves_folder.rs` looks in the places the README lists, and a test compares the two. The Windows and Proton paths are from the
[SteamDB cloud-save entry for app 359870](https://steamdb.info/app/359870/ufs), the
[Protagonist Labs save-location guide](https://protagonistlabs.app/guides/final-fantasy-x-x-2-hd-remaster-save-location/) (Proton, OneDrive and Game Pass) and
[GamingOnLinux on Proton prefixes](https://www.gamingonlinux.com/guides/view/how-to-find-where-steam-stores-proton-game-files/) (Flatpak). The
`FINAL FANTASY X` subfolder is confirmed on a Proton install. Game Pass saves are in another container format under `%LOCALAPPDATA%\Packages\`, which the editor doesn't read.

### When something else writes the open file

`Session` keeps the whole file as it was last opened or saved. Revert goes back to that and never reads the disk, so junk
can't get in that way and Undo always works. The first `.bak` of the open file is written from it too. An existing `.bak` is never
replaced. Before a save writes over a file that no longer has those bytes (`Session::changed_on_disk`), `save_check` asks.
A file that is gone is just written again.

### Opening a file

`detect::open` works out the platform in this order: file size, then the embedded CRC (tells Steam from Switch), then the file
name (tells PS3 from Vita), then an "is it still encrypted" check for PlayStation saves.
If neither checksum of a 26,880-byte file fits, what surrounds the save and where its items and equipment are decide
between Steam and Switch. If they can't, pass `--from steam` or `--from switch`.

It refuses a file that only looks right by size, whatever its checksum: one where less than half of the item codes and less than
half of the auto-ability codes are in the tables. Real saves have 100% of both, random data under 1%. If the contents make
sense but the checksum doesn't match (a PS2 save may also have no checksum, both fields zero), the app asks before
opening it ("Open anyway" / "Cancel"), and the command-line tool refuses to write it unless you pass `--force`.

### Platforms

Every platform has the same 25,848 bytes of save data. Only the wrapper differs: file size, where the data starts, whether a CRC
is stored, and PlayStation encryption.

| Platform | Status |
|----------|--------|
| Steam    | verified: two real saves, CRC reproduced, layout confirmed. The only one tested end to end |
| PS2      | verified: size, layout and CRC match the developer saves; no export has been tested on a PS2 |
| Switch, Vita, PS3, and the PSU wrapper | unverified: carried over from the Java editor and the converter script, never checked against real files |
| PS4      | source only; decrypted size unknown |

`Platform::verified` marks the verified ones; flip it when a real save from another platform checks out. `info` and `export` print a
note whenever an unverified platform is involved. If you have a real save from one, sharing it would let that layout be verified.
Keep a backup before editing or exporting one.

### CRC

CRC-16/CCITT (poly 0x1021, init 0xFFFF, final XOR 0xFFFF) over bytes 64..=25847, MSB-first, with
a table whose entry 255 is 0 (a quirk of the game itself). Verified against both test saves and all 110 developer saves, and
cross-checked against the CRC16 routine in MemorySumChecker's msc4.dll.

* **PS2-size saves** can carry the same checksum. Java clears both fields when it writes one. The editor writes a fresh checksum
  if the opened file had one, also when converting to PS2 (`Container::writes_crc`); a PS2 save without one stays
  without. Whether the PS2 game checks it is not known.
* **It is weaker than a standard CRC-16**, because entry 255 is 0. In a test on a real save about 0.6% of random single-byte
  changes left it unchanged (about 3.75% in bytes 64-4000, where a standard CRC would catch every one). So `verify` confirms that a
  save is consistent, not that it is uncorrupted.

### Editor stamp

Every save, export and command-line edit (`set`, `bit`, `setname`) sets byte 16384 to 0xFE and overwrites the 16 bytes at 32.
Then the CRC is stored for layouts that carry one, since 16384 is inside the checksummed range. Real Steam saves have 0xFF and
other data there.

* **The text at 32** is in the game's encoding. Java wrote "Edited by FFXED" (zero terminated); the editor writes "Edited by FFXSE", which has the
  same length. Nothing reads it back.
* **The 0xFE** is kept exactly as Java wrote it. It is understood to be Java's flag for telling the Switch, PS2, PS3 and other layouts apart.
  That is inferred from the Java code, not confirmed on real saves.
* **After the game saves**, the 0xFE is still there and the text is the game's own. So 0xFE means that an editor
  wrote the save at some point, not that it wrote it last.

### Save language

`ffx_core::language`. The HD Remaster stores the text language in byte 12 (outside the CRC range):

| Byte | Language | Source |
|------|----------|--------|
| 0  | Japanese | real save written by the Steam version in Japanese |
| 1  | English  | real Steam saves (tests/fixtures) |
| 2, 3, 4, 5 | French, Spanish, German, Italian | one save each, written by the Steam version in that language |
| 9, 10 | Korean, Traditional Chinese | the same |

These saves also have the value in all 18 name slots (see below), with every name marked as default. Two copies
of an English save that the editor wrote as Korean and as Traditional Chinese load in the Steam version in that language.
Both still had the English names, marked as default, and the game showed its own (시바 and 濕婆 for Shiva), so it does
replace them on load. Saves that the editor wrote in French, Spanish, German or Italian haven't been tried yet.

6 to 8 are unused. Fahrenheit also lists 11 (debug, reused for Simplified Chinese in newer
releases), which the Steam launcher doesn't offer. Unknown values are shown as a number and left
alone.

Each 20-byte name slot (from 25484) ends with the name's language (+18) and 1 while the name is the
default one (+19). According to ffx-rust, the game rewrites names marked as default on load, and
resets all names if byte 12 isn't the language it runs in. So a rename clears +19, and changing the
language writes byte 12 and both name bytes, and clears two copies of an "English" option (byte 31
and byte 15,694 bit 0), which the Steam version sets to 0 when it saves.

The default names in those saves are in `language.rs`. Italian has the English ones. These differ:

| Language | Default names that aren't the English ones | No name yet |
|----------|--------------------------------------------|-------------|
| French | Valefore, Maria, Samanta, Anabella | `???` |
| German | Seymor, Valfaris, Yojinbo, Mug, Dug, Rug | `?????` |
| Spanish | Ánima | `????` |
| Japanese, Korean, Traditional Chinese | all, each in its own character set, which the editor can't show | `????` |

Shiva wasn't named yet in the French, German, Italian, Spanish, Korean and Chinese saves. The European versions are assumed
to call her Shiva. Her Korean name, 시바 (`a2 fb`), is from a screenshot of the game, with the bytes of the same characters
in Seymour (시모어), Ixion (익시온) and Bahamut (바하무트). Her Chinese name is 濕婆, but its
bytes aren't known. The editor writes "Shiva" there, marked as default, and the game shows its own. Changing the language also puts the new language's default
names in place of the old ones where they are known, so the save is right even before the game rewrites them.

PS2-size saves hold leftovers of other names in +18 and +19, so an export from PS2 compares the
names with the known defaults instead. Every save and export keeps the detected language unless
another one is picked. The 110 developer saves hold 0 (Japanese) in byte 12 next to
English names, and so does a North American PS2 save. So for a PS2 save with 0 there, `language::detected` says English if someone
has the English default name and nobody the Japanese one, and an export is in English unless another language is picked. Writing a PS2 save never changes
these bytes.

A PS2 developer save (106) exported to Steam loads, and a boss fight and saving work. With byte 12 at 0 and the game
in English, the game says that the names will be reset.

The PS2 region isn't in the save itself: it is in the name of the memory card folder.

### Byte map

Every byte is in `layout`, and every single switch in `misc_flags` and `flags`.

| Bytes | What |
|-------|------|
| 5-11 | copy of party slots 1-7 (7 is written as 8; 6 as 7 while Rikku wears the wetsuit, bit 273.0). Party edits write all seven, though the early test save shows the game filling only the first three, and Misc edits update the wetsuit there |
| 12 | text language |
| 16-19, 20-23 | copies of the game time and the gil |
| 24-25, 78-79 | place name on the load screen |
| 26-27, 25844-25845 | the CRC, stored twice |
| 32-47 | the editor stamp's text |
| 108-135 | affection, 4 bytes for each of the seven party members (the 4-byte step is inferred from real saves: the Java code for this field is missing) |
| 248, 250-251 | spawn point, room |
| 252-255 | game time in seconds |
| 556-4651 | story and side quest flags (`misc_flags`); story progress is 3116-3117 |
| 895, 896 | music and movie spheres owned in the Luca Sphere Theater, at most 71 and 50; copies at 906 and 907. Both unlock in a fixed order |
| 3212 | number of Al Bhed primers held |
| 3252-3257, 4652-7211 | blitzball, see [Blitzball](#blitzball) |
| 8748-10467 | sphere grid nodes, 2 bytes each: type, then one activation bit per party member |
| 11308-12188 | sphere grid links, one byte each; a character's bit is set once they have walked along the link |
| 12588-12601 | node each party member stands on, 2 bytes each |
| 15692-15695 | the Config menu and the grid, one number: bit 0 stereo, 1 cursor memory, 4 vibration, 5 speaker names, 6 map, 9 subtitles, 10 help; 14 Standard grid, 15 Expert, neither Original |
| 15696-15699 | Al Bhed primers, a second time |
| 15700-15703, 15752-15755 | battles fought, gil |
| 15768-15785 | party order, 18 slots, 0xFF = nobody |
| 15788-15793, 15801-15805, 15811 | overdrives and their commands, one bit each for the whole save (`flags::OVERDRIVES`; whose is whose is in `overdrives`) |
| 712, 15844, 15848 | Yojimbo: the answer given to him, his compatibility and its mode |
| 15852 | Tidus's Overdrive Count |
| 15856, 15860 | Rikku's successful steals, gil spent on bribes (4 bytes each) |
| 16140-16363 | inventory item codes, 2 bytes each: index, then 0x20 |
| 16384 | the editor stamp's marker |
| 16652-16763 | inventory quantities |
| 16972-17075 | captured monsters by the arena's own number, at most 10 (`monsters::ARENA`); 43 has no fiend |
| 17076-17110 | 1 for each arena creation that can be fought (`arena`); the first is Nemesis |
| 17484-17547, 17548-17611 | monsters met, monsters defeated, one bit each by the number of the monster's file |
| 17612-17618 | key items, one bit each |
| 17628-22027 | equipment, 200 records of 22 bytes (below) |
| 25484-25843 | names, 20 bytes per character |

Per character, + 148 each:

| Bytes | What |
|-------|------|
| 22032, 22036 | base HP, base MP (4 bytes each); for an aeon the Aeon's Soul bonus, as in the next line |
| 22040-22047 | Strength, Defense, Magic, Magic Defense, Agility, Luck, Evasion, Accuracy |
| 22048, 22052 | AP earned in total, AP (4 bytes each) |
| 22056, 22060 | current HP, current MP (4 bytes each) |
| 22064, 22068 | most HP, most MP: base plus nodes, raised by armor (4 bytes each) |
| 22072 | activation: 17 enabled, 16 disabled, 0 inactivated |
| 22073, 22074 | record number of the worn weapon and armor, 255 = none |
| 22075-22082 | Strength to Accuracy again, as totals the game last worked out |
| 22083 | poison damage % |
| 22084-22086 | overdrive mode, gauge, gauge maximum |
| 22087, 22088 | sphere levels unspent, spent |
| 22090-22101 | abilities, one bit each; 85 of them mirror the sphere grid (see [Abilities and nodes](#abilities-and-nodes)) |
| 22102-22104 | effects of the worn gear, one bit each (see [Worn gear](#worn-gear)) |
| 22108, 22112 | battles fought, enemies defeated (4 bytes each) |
| 22116, 22120 | times knocked out, times the overdrive gauge filled up in battle (4 bytes each) |
| 22124-22163 | overdrive mode counters, 2 bytes each: actions left, 0 exactly when learned. A new game's are in `overdrive_modes::START` |
| 22164-22166 | overdrive modes learned, one bit each |

Equipment record. "Slot 1" to "Slot 12" are records 0-11 and "Slot 13" to "Slot 178" are 34-199; records
12-33 are the gear of Seymour, the aeons and the Magus Sisters:

| Byte | What |
|------|------|
| +0, +1 | name: index in the owner's list, then 0x50 (0 for none) |
| +2 | bit 0: slot occupied |
| +3 | [kind of item](#kinds-of-item), never written; anything but 0 counts as in use |
| +4 | character it belongs to |
| +5 | 0 weapon, 1 armor |
| +6 | who wears it, 0xFF = nobody |
| +7 | unknown, never written; 0 on every item in every save checked |
| +8 to +10 | [damage formula, attack power, critical hit %](#damage-formula-attack-and-critical) |
| +11 | auto-ability capacity |
| +12, +13 | appearance |
| +14 to +21 | four auto-abilities, 2 bytes each |

### What we found out about addresses

Findings that need their evidence written down, by how sure they are. Those about characters, gear, the grid, a match or a chapter skip are
under their own part below. Names for many more values are in `unmapped.rs`.

**Seen in the game.** Something was done in the Steam version, and the saves from before and after were compared, or an edited save was loaded.

| Address | Meaning | What was done |
|---|---|---|
| 895, 896, copies at 906, 907 | music and movie spheres owned | bought 2 songs and 1 movie: 2 and 1. They hold only the totals. An edited number hasn't been loaded yet |
| 3164.0 | Won Storyline Tournament | off after losing the final in Luca, on after winning it |
| 3176.0, 1072.3 | Jecht Shot Challenge Success | both stay off after failing. 1072.1, .2 and .6 came on then, so they aren't the success |
| 3190.1 | save sphere tip, Level 2: Play Blitzball | came on with the message at the first save sphere after Luca (story 734). With the bit off the sphere still offers blitzball, so it is only the tip. Probably story progress unlocks it, above 617 and at most 734 |
| 3190.2 | save sphere tip, Level 3: Board airship | not tried by itself. Same pattern: off up to story 2400, on from 2970 |
| 3220, 3224 | room and entrance of the last save sphere used | went from 0 to 95 and 2, which match |
| 3265.2 | Omega Ruins on the airship's list | on at developer save 105, and the ruins were on Cid's list right away |
| 14668-15179 | explored part of the first Omega Ruins floor (map 590) | all 0 before going there, 29 bits in a filled circle around the entrance after. 64 x 64 bits, 8 bytes a row, lowest bit first. The second part, 15180-15691, is the same kind of map: drawn that way, three late PS2 saves all show the same corridors in both |
| 17615.7 | Aeon's Soul | works with only this bit set. Its second switch, 3264.1, isn't needed and stayed 0 after using it |
| 24692 on | commands used, 44 bytes per character, one bit per command. Summon Aeon is command 256, bit 0 of byte 32 in each block, so Ifrit's is 25120.0 and Ixion's 25164.0. For an aeon it means summoned before | with Ifrit's bit off and Ixion's on, Ifrit got the long summoning animation and Ixion the short one. Ifrit's bit was on in the save made afterwards |

**Set by the game's own scripts.** Read from the event scripts of the Steam version with Karifean/FFXDataParser. Every save we have fits, except the PS2
one that looks made with a cheat device. None of these was edited and then loaded.

| Address | Meaning | Where the scripts set it |
|---|---|---|
| 3193 | celestial weapon found: bit 0 Tidus, 1 Yuna, 2 Wakka, 3 Auron, 4 Kimahri, 5 Lulu, 6 Rikku | the chest of each weapon |
| 3244 | crest used, in party order: bit 0 Tidus, 1 Yuna, 2 Auron, 3 Kimahri, 4 Wakka, 5 Lulu, 6 Rikku | the spring in Macalania Woods, event `mcfr0100` |
| 3245 | crest and sigil used, in the same order | the same spring |
| 3260, 3261 | Jecht's Spheres picked up: 3260 bit 0 Besaid, 1 Thunder Plains, 2 Moonflow, 3 Mi'ihen Highroad, 4 Luca, 5 S.S. Liki, 6 Mt. Gagazet, 7 Macalania Woods; 3261 bit 0 Mushroom Rock Road | the room each lies in, in that order: `bsvr0000`, `kami0000`, `genk0600`, `mihn0400`, `lchb1300`, `slik0300`, `mtgz0100`, `mcfr0000`, `kino0500` |

**Shown by comparing saves.** The value changes together with what it stands for. None of these was edited and then loaded.

| Address | Meaning | Seen at developer save, or in a PS2 save where it says so |
|---|---|---|
| 5798-5810 | blitzball league: wins, losses and round | PS2 saves, see [Editable values](#editable-values) |
| 3263 | how many of Jecht's Spheres were found: the bits on in 3260 and 3261.0, in all 181 saves checked | 56, 91, 95, 105; 9 with all nine bits in PS2 saves |
| 3264 | bit 0 Summoner's Soul, 1 Aeon's Soul, along with the key items | 48, 82 |
| 3265 | airship's list: bit 3 Highbridge, 0 Baaj, 1 Sin | 103, 104, 105 (Sin goes off at 106) |
| 16972 on | captured monsters go by the arena number in the monster data at +0x78 (FFX-RNG-tracker), not by file number | 85, 86: exactly the nine Calm Lands fiends |
| 17484, 17548 | monsters met and defeated do go by file number. One that was defeated was also met | 30 |
| 22120 | times the overdrive gauge filled, not times an overdrive was used, and not times knocked out (22116) | 1: it is 1 there, and Tidus's Overdrive Count (15852) is 0 |

**Named by another project.** The saves fit, but nothing here was tested in the game.

| Address | Meaning | Source | In our saves |
|---|---|---|---|
| 76, 268 | spawn point the party arrived at, and a copy | Fahrenheit `current_spawnpoint`, `saved_current_spawnpoint2` ("Never read?"). The one used when loading is 248 | 0 to 5, always the same as each other |
| 77, 270 | the spawn point before | Fahrenheit `last_spawnpoint`, `saved_last_spawnpoint` | not checked further |
| 82 | length of the screen fade | Fahrenheit `fade_time` | always 0 or 15 |
| 244, 246 | X and Y on some map (2 bytes each) | Fahrenheit `item_map_x`, `item_map_y`, "meaning unknown" | they change with the room |
| 3471-3477 | how much Tidus, Wakka, Yuna, Lulu, Rikku, Auron and Kimahri talk in battle | FFXDataParser "BattleTalkativeness", all with a question mark, Kimahri's "Unused" | 0, 1 or 2 |
| 15804.0 | Wakizashi, one of Yojimbo's attacks | the table of p4thw4yz/ffxx2-save-tool (MIT), where it depends on another bit | not checked |

**Inferred, or not known.**

| Address | What we have |
|---|---|
| 1166 | airship flags, inferred: a search of the game's scripts found the 3 bytes from 1165 only in the airship rooms (`hiku0000`, `0200`, `0500`, `0800`, `0801`) and a test room (`test21`). 1 from developer save 70, 29 from 103, 61 from 106; arriving at the Omega Ruins turned 29 into 125. What each bit does isn't known |
| 911.0, 915.0 | off up to story 583, on from 617 in players' saves; on from developer saves 30 and 31. Meaning unknown |
| 296.0, 687.2, 744, 913.0, 917.2 | changed between story 617 and 734. Meaning unknown |
| 3136 | 0, 1 or 2. No script searched names it |

### Unmapped values

`ffx_core::unmapped` lists the values no other part of the editor covers; Misc / Flags › Advanced › Unmapped values
shows them (`ffx-gui/src/unmapped_view.rs`), each by its field in [the struct](#the-struct), such as `characters[0].worn_effects_1`, with
the offset on hover. `layout::path` makes these names from the struct itself, so a renamed field shows its new name. It takes four clicks and accepting a note to reach one, on purpose.

* The list is worked out, not written down: it is every bit that `schema::covered` leaves over. Checksums, editor stamp and language are
  in the schema too, and spare bits of a field belong to it unless it is `shared`. So a new field in `schema.rs` leaves the list by itself. If it
  covers a whole entry of `NAMED`, delete that entry; a test says so.
* `NAMED` and `PER_CHARACTER` hold what someone has an idea about, which is `Likely` in [the struct](#the-struct). "Partly understood" means that FFXDataParser names
  it without a question mark, or that real saves show it. "Guess" covers its names with a question mark and
  everything inferred here, such as how far a list goes. Everything else is "Unknown", one row for each byte, with a note if it is 0 in every save. For bytes
  a chapter skip writes, the note says at which chapter they first change.
* If the editor covers some bits of a value, only the other bits can be changed there, and `Value::write` keeps the rest.
* A bit or value becomes a normal field only if several saves and another source agree on it. If there is one source, it stays
  here and its note says "probably".
* None of the values has been edited and then tested in the game.

Most of what is known came from comparing the developer saves in story order, and later Steam saves. When a value first changes, the room and
the other changes show what it belongs to. The rest is from the projects under [Saves and sources](#saves-and-sources-we-compare-with): Fahrenheit
and ffx-rust for the settings, counters, airship places and Jecht's Spheres, ffx-atel-sharp for what scripts do with the prizes, the save sphere tips and the last save sphere.

## Characters

`ffx-gui/src/characters.rs` draws the tab. The list always shows a character's original name, with a renamed character's save name beside it.

* **Name:** up to 16 characters, one byte each, in a fixed 20-byte slot from 25484. A rename also clears the slot's "default name" mark
  (see [Save language](#save-language)).
* **Stats card:** current HP and MP, overdrive gauge, base stats, sphere levels, AP, kills, poison % and affection, grouped as in `edit::STAT_GROUPS`.
  Without Advanced Override it leaves out what never matters (`edit::is_useful_stat`). In 164 saves the poison damage is 25 for everyone but one aeon of a downloaded PS2 save, and an
  aeon's AP, total AP and battles fought are always 0. So are an aeon's sphere levels, unless an editor's Max Stats set them.
* **Abilities:** the 85 of the sphere grid, see [Abilities and nodes](#abilities-and-nodes).
* **Overdrive modes:** those the character can learn, with their counters (`edit::listed_overdrive_modes`). A counter falls to 0, and a mode is
  learned exactly when it is 0. Picking the mode in use learns it, and picking another one takes that back (`Counts::pick`). Advanced Override
  also offers the ids from 17 on. 17 to 19 have a learned bit, whose counter stays 65535, and 20 to 22 have neither.
  The hover text says how a mode fills the gauge, in the game's own words from its `menu_txt.bin` (`overdrive_modes::about`).

### Party order

18 slots from 15768. In the 110 developer saves and 28 other saves:

* A main character is in the party order exactly when their activation is 17 (enabled). Nobody is in it twice, it is never empty, and Seymour
  and the aeons are never in it.
* Slots 1 to 3 are always filled from the front, while later slots can be empty between members (slot 4 often is).
* Of the 212 main characters outside the party, 200 have activation 0 (inactivated) and 12 have 16 (disabled). Those who left the party for a while mostly have 0 too.
  Seymour has 16 in every developer save after his time in the party.

What the editor makes of that:

* The strip shows `edit::party_slots_shown` slots, the last one empty to add someone, or all 18 with Override.
* A filled slot offers the enabled main characters who aren't in another slot. An empty one offers whoever of the main characters and Seymour isn't
  in the party, and enables them. Picking someone who is in another slot swaps the two (`actions::pick_for_party_slot`), which changes no activation.
* Slot 1 doesn't offer Nobody, and a gap in the first three gets a gray warning.
* **One function writes the order:** `actions::set_party`. It enables who comes in, turns off who leaves (0, or 16 for Seymour; the aeons keep
  theirs) and refuses an empty party. The slots, the swap buttons, Activation (Seymour's too), Set Activation, Only Tidus In Party
  and the fix for someone who is in it twice only work out the new order for it. `history_stress::only_set_party_writes_the_party_order` checks
  that nothing else writes it.
* A chapter skip and New Game+ give it the chapter's order, and then copy what the order doesn't say from the same developer save: who is
  disabled rather than inactivated, which aeons have joined, and the load screen's party.

Seen in the Steam version:

* **An aeon in the party** is at the user's own risk. With Bahamut enabled in slot 1, he appeared and attacked in a random battle, but
  seemed to get no turn after his first. The Magus Sisters have not been tested.
* **A scripted story battle sets its own party.** Saves before and after one (story 311 and 315) have Bahamut in slot 1, and
  then nowhere in the order, though still enabled.
* **The party can also come back after such a battle.** At Baaj Temple (story 42 to 48), Kimahri was enabled in slot 2 before and
  after the fights, but his own battle count (22108) stayed at 0 while Tidus's went from 0 to 2. Those fights are underwater, where
  Kimahri can't fight, which may be why.

### Stats and totals

* **The game works the totals out again** after an edit and when it loads a save, so only base stats and nodes have to be right. A Strength +1 node set in the
  editor raised Tidus's Strength by 1 in the game.
* **Strength to Accuracy** at 22075 are base plus activated nodes, without Strength +% and the like from worn gear.
* **Most HP and MP** at 22064 and 22068 include the armor: (base + nodes) × (100 + HP +%) / 100, rounded down, as the game's own
  saves show for +5%, +10% and +20% HP and +10% MP. `stat_caps::maximum` matches all 110 developer saves and `ffx_012` for all seven characters.
* **Two HP +% on one armor add up.** Wakka with base HP 60000, 19400 from nodes and HP +10%, HP +5% and Break HP Limit armor has 91310 HP in
  the game, which is 79400 × 1.15. One after the other would give 91707. The editor does the same for MP.
* **Strength +%, Magic +%, Defense +% and Magic Def +%** change the damage, not the stat: the first two raise what is dealt, the others lower what is
  taken, and several add up. That is how FFX-RNG-tracker works out damage and what the Final Fantasy Wiki says; we haven't measured the damage.
  The totals the game stores leave them out too, and so does its status page: Auron with 100 base, 32 from nodes and a weapon with Strength +20%, +10%
  and +5% has 132 there (Steam).
* **With Break MP Limit armor** the game shows up to 9999 MP (seen on Wakka).
* **Base stats don't change by playing.** Those of all 18 characters (22032 to 22047) are the same in all 110 developer saves. Only Aeon's
  Soul changes them, for an aeon.
* **Current HP and MP** stay as they are when the game loads a save. So whatever adds nodes (Max Stats, Auto-build) fills them up with `stat_caps::fill`.
* **They follow the maximum** in the editor: `App::follow_maximum` runs before each step of the history is recorded, so no edit has to think of it. If an edit changed someone's
  maximum, `stat_caps::follow_maximum` keeps full HP or MP full and brings anything else down to the maximum at most. While a number is being typed it goes by the values from before
  the typing (`History::before`), so a base HP of 3 on the way to 3800 costs nothing. A save is never changed by opening it, and Revert gives back what it had.

The card shows sphere grid + base = total for Tidus to Seymour (`stat_caps::total`), and the field is the base. HP and MP include the
armor they wear. The hover text of a total has the whole sum, and what worn gear does for the stat (`stat_caps::gear_bonus`).

### Stat limits

Java had no such check. The limits are 255 for Strength to Accuracy, and 9999 HP and 999 MP, or 99999 and 9999 with Break HP/MP Limit armor.
`stat_caps::too_high` decides what a base stat gets, for the warnings and the Characters tab alike. The value itself is never changed.

| Case | Warning | Fix |
|---|---|---|
| Strength to Accuracy: base plus activated nodes over 255 | yellow | `actions::fix_stat`, the Max Stats step for a single stat. If all nodes of the stat together pass the limit, it only lowers the base |
| The same, where the activated nodes reach the limit on their own | yellow | none, as no base avoids it |
| Strength to Accuracy: base above `stat_caps::over_base_max`, the limit less every node of the stat on the save's grid, activated or not (83 for Strength in the later test save) | gray. None if all nodes together reach the limit | `actions::fix_stat` |
| HP and MP: `stat_caps::over_now`, base plus activated nodes, times the armor's +%, over the limit for the armor they wear | gray | resets the base to `START_HP_MP` without touching the nodes. None where only Break armor is missing (`OverNow::needs_armor`), as after Max Stats |
| Current HP or MP over the maximum | yellow | `Pending::fix_hp_mp` |
| Current HP or MP below the maximum | gray, because that is normal after a battle | `Pending::fix_hp_mp` |

* Gray lines for the stats of one character are put together (`warnings::gray_line`): one for those with a fix, whose `Fix::Stats` corrects them in one step, and one for HP and MP
  that only lack Break armor. The yellow ones stay apart.
* No stat is marked while the base is at most its starting value (`stat_caps::start_base`): the nodes can pass the limit on their own. A real PS2 save
  with every node active has sums from 257 to 292, stored as 255.
* `over_now` is the calculation of `stat_caps::maximum` without the cut-off, and `highest` the largest base that stays within the limit.
  With Break armor on, a base up to what Max Stats sets is not flagged, whatever HP +% is worn too.
* `Pending::fix_hp_mp` sets current HP and MP to the maximum for Tidus to Rikku and the aeons, if their activation isn't 0. For the aeons that is
  worked out from Yuna.
* Seymour never gets anything: he only visits the party.

### Max Stats

* For Tidus to Rikku it activates every stat node and takes what the nodes add off the base stats, so base
  plus nodes is 99999 HP, 9999 MP and 255. Java wrote those limits as the base stats.
* Aeons get the highest bonus instead (`aeon::max_bonuses`).
* A base stat is at least its starting value (`stat_caps::start_base`), for grids whose nodes pass the limit on their own.
* The other fields are Java's: sphere levels 99/101, kills 10000, AP 0, and a full overdrive gauge, where Java wrote 255. Current HP and MP get the real
  maximum, where Java wrote 99999 and 9999.
* In the app the nodes wait as pending grid changes while the stats go into the open save. `Pending` keeps the old base stats and current
  HP and MP, so Discard puts those back with the nodes.
* **Max Base Stats** (`actions::max_base_stats`, under More) goes by the nodes as they are, pending ones too, and changes only the base stats and current HP and MP.

### Aeons

An aeon's base stats (22032 to 22047) are only the bonus from Aeon's Soul (`ffx_core::aeon`). One use on Valefor
took 22040 from 0 to 1 and the total at 22075 from 18 to 19. All ten bonuses were then edited on Valefor and checked in the
game, which adds each one.

* **The part before the bonus** is worked out by `aeon::OwnStats` as the game does it, from Yuna's stats and the number of battles. The tables are
  from JungleJim's Aeon Stats FAQ. They match all ten aeons in every real save checked (21, 29, 420 and 678 battles) and the
  game's status screens for Valefor and Bahamut with a much stronger Yuna. Luck is simply Yuna's.
  The question mark beside each stat has the save's numbers (`aeon::Origin`), and Help explains the steps. Advanced Override makes it a field.
* **A base typed in** (`aeon::set_base`) goes into the stored total, the only place there is for it, and the bonus stays. The game works the total
  out again when it loads the save. A total that isn't what Yuna and the bonus give counts as typed in: with the
  override the tab shows it (`OwnStats::as_stored`), and nothing but Max Stats replaces it. All other totals follow edits of Yuna's stats and the
  battles (`aeon::follow_yuna`), so that they don't pass for typed ones.
* **Not confirmed**, from the FAQ alone: the 17 battle rows other than 0, 420 and 600, and that Yuna's HP over 9999 and MP over 999 add nothing.
* **HP +% on Yuna's armor doesn't count:** a PS2 save after 1,245 battles, where she wears HP +45%, stores all 90 stats (without Luck) for
  her 8,875 HP without it. The other saves come out the same either way. MP +% is left out too, but no save shows it.
* **Limits:** the game stops at the limit by itself: Bahamut's Strength of 129 + 200 showed as 255. An aeon's most HP and MP are base + bonus,
  without nodes or armor and up to 99999 and 9999 (over 9999 HP was seen in the game, over 999 MP was not).
* **In the editor**, the tab shows base + bonus = total and follows unsaved edits and pending nodes of Yuna's. An edit writes the bonus and the
  stored total, as the game does. The field, Max Stats and Fix (`aeon::fix`) stop at the limit less the base, so no points are wasted.
* **A bonus that is too high** is only a gray warning. There is none while the excess is less than one use (100 HP, 10 MP or 1 point):
  the last use that counts can go past the limit.
* **Summoned before** (`aeon::summoned_flag`) is the aeon's Summon Aeon bit in the commands used (24692 on, see
  [What we found out about addresses](#what-we-found-out-about-addresses)). Tested with Ifrit and Ixion; the other aeons follow from the layout. The Magus Sisters
  share Cindy's bit (25384.0): in a developer save and two players' PS2 saves, Mindy or all three had used commands of their own, but only Cindy had this
  one. In the game, the sisters got the short animation when summoned against Sin's arm from developer save 106, where Cindy's bit is on.
  Unticking it for the sisters hasn't been tried in the game. A Chapter Skip and New Game+ leave the bits as they were, and a generated save has them all off.
  In 64 different saves, no other bit is on exactly when Ifrit's is, and the same goes for Ixion's.

### Overdrives and their gauge

* **The gauge** (22085) and its maximum (22086): the maximum is 100, or 20 for aeons, in every save. It can be edited with Advanced Override, and the gauge
  goes up to the stored maximum (`edit::stat_limit`), with or without the override. Tested in
  the Steam version: 50, 200 and an aeon's 100 stay after loading, a battle and saving. Every overdrive
  costs 100, or 20 for an aeon's: byte 38 of its 96-byte record in the game's `command.bin`. At 50 / 50 Tidus's Swordplay menu opened, but Slice & Dice
  and Spiral Cut didn't happen and his turn was skipped. The save made afterwards still had 50 / 50 and no new command used, while Wakka's 100 / 100 had
  become 0 / 100, with Element Reels used. Yuna's overdrive was ready at 100 / 200, and her gauge later went on to 148. Valefor's bar was low at 20 / 100.
  A maximum below the cost (`WrongGauge::is_short`) or a gauge over its own maximum gets a yellow warning, a higher maximum a gray one. `edit::fix_gauges` corrects all of them
  for all 18: the maximum to 100 (aeons 20), the gauge to at most that.
* **Overdrives** are one bit each for the whole save, so each character's card and the list under Misc / Flags show the same bits. In all 110 developer
  saves and 39 players' and test saves, these are on from story 42 on, also for those who haven't joined: the commands, Spiral Cut, Grand Summon,
  Dragon Fang, Jump, Element Reels, the four basic Furies, Mix, Requiem, and every aeon's overdrive but Energy Blast.
  So a command, and the last overdrive someone has, can't be unticked (`overdrives::must_stay`). A missing one gets a yellow warning, and
  `overdrives::fix` turns on the command, and the first overdrives of whoever has none.
* **Energy Blast** is optional: off at first, on from the tenth developer save (story 214) and off in the later test save (story 583).
* **Lulu's 19 Furies** (bits in 15791 to 15793) go with the Black Magic spell of the same name, so the app only shows them. The game turns on the
  Fury of a spell she knows: a save with 15 spells and 4 Furies had all 15 once the game had written it again. It doesn't take one away. Opening a save does what the
  game does (`overdrives::sync`). One without its spell is left on, with a gray warning. `edit::set_character_flag`, which every
  ability change goes through, does the same to the Fury (`overdrives::follow_spell`). If she knows no Black Magic, Fire Fury stays.
  A Fury works in battle without its spell: in the Steam version Lulu used Ultima Fury from a save with its bit on (15793.2) and Ultima off,
  so the gray warning is about a mismatch, not about something broken.
* **Yojimbo** has no overdrive in the list. His card has `misc::YOJIMBO` instead. The compatibility (15844) is 128 until he is hired, or 50 in the PS2 playthrough
  that hasn't hired him. Its mode (15848) is the answer to his question, counted from 0: "To train as a summoner", "To gain the power to destroy fiends",
  "To defeat the most powerful of enemies". Picking one makes the script `nagi0600` write 1, 2 or 3 to 712 and pass 0, 1 or 2 to the game's function
  `btlSetYoujinboType`, and every save with an answer has that number in 15848. One was made to test it, with the second answer: 2 and 1.
  No answer writes the compatibility in the script. 712 also sets his price: 300,000, 270,000 or 250,000 gil. Before he is answered 712 is 0, and the mode is 2 in
  the developer and Steam saves and 0 on the PS2. "Answered his question" is 712 not being 0. The script asks again unless 697.7 (no price agreed on) is set, so
  the checkbox writes that too, but not once he is hired (697.6). An edited answer hasn't been loaded in the game yet.

## Equipment

200 fixed 22-byte records (see [Byte map](#byte-map)), in Java's order: slots 1-178, then the gear of Seymour, the aeons and the Magus Sisters. A place in
the list means nothing: the game moves items to other records (Tidus's Brotherhood was in 34, 1 and 2) and
updates 22073 and 22074 with them. To find an item again, compare its contents.

### Worn gear

* **It is stored twice:** on the item (+6, a character) and in the character's block (22073 weapon, 22074 armor). The two agree for all
  18 characters in the real saves. Java wrote only +6; the editor writes both and takes off the item worn before.
  It works: a weapon changed in the editor is the one worn in the game.
* **An item is equipped only on its owner or nobody.** Every worn item in the real saves has the same
  character in +4 and +6. Java offered all 18. A mismatch already in a save is shown as it is.
* **Refused:** leaving a character without a weapon (Equipped On doesn't offer Nobody for a worn one), giving a worn weapon away, and switching a worn item between weapon and armor.
  Giving worn armor to another character takes it off.
* **Effects** at 22102 to 22104: a bit is on exactly when the weapon or armor worn has the ability. The game works them out again.

  | Byte (+ 148 per character) | Bits |
  |---|---|
  | 22102 | 0 Sensor, 1 First Strike, 2 Initiative, 3 Counterattack, 4 Evade & Counter, 5 Magic Counter |
  | 22103 | 3 Auto-Med, 4 Auto-Phoenix, 5 Piercing |
  | 22104 | 1 Triple Overdrive, 5 Triple AP |

  22103.7 and 22104.4 are One MP Cost and Double AP. Every item with one had the other too, so which is which isn't known.

### Kinds of item

Byte +3 of the record. As in Java, neither it nor +7 is ever written, except that a celestial weapon the editor adds gets its 4. "Slot Occupied" is locked unless the item is unequipped and +3 is 0.

| Value | Item |
|---|---|
| 0 | everything not listed here |
| 2 | gear the characters other than Tidus start with |
| 3, 7 | armor, weapon of Seymour, the aeons and the Magus Sisters |
| 4 | celestial weapon |
| 11, 9, 8 | Brotherhood: 11 up to developer save 9, 9 from save 10 (story 214), 8 from save 51 (story 1300), where it also has its four abilities |

### Damage formula, attack and critical

They are 1, 16 and 3 on nearly all party gear, armor too, so they are locked until Advanced Override.

* Celestial weapons have another formula.
* Bombs, Grenade and Puroboros drop gear with attack 18, the Monster Arena's creations and the Dark Aeons with critical 6, Penance with 10 (monster data in FFX-RNG-tracker).
* All shop and starting gear is 16 and 3; there is no table for chests, but none in the saves checked differ.

### Auto-abilities

* **Capacity** (+11) is a stored byte, not derived from the abilities. It can be lower than their number: developer save 64 has an armor with
  four abilities and capacity 3. Java let it be set below the abilities; the editor keeps it at least the number of
  filled slots. Setting an ability raises it, and lowering it stops at the filled count. An item loaded with fewer is shown as it is,
  with a warning, until edited.
* **Weapon or armor:** Java offered all 125 on every item. `ffx_core::ability_types` splits them by type, from monster drop pools and
  equipment naming rules, and the lists show only the item's type unless "Show all abilities" is ticked. A stored one that doesn't fit gets a gray
  warning and is never changed. No Encounters fits both types, and so does Magic Counter, because one shop sells a shield with it. No AP and
  Aeon Immunities, and all gear of Seymour, the aeons and the Magus Sisters, are never flagged.
* **What they do:** the question mark beside an ability shows `ability_types::about`, which is the game's own English text from
  `a_ability.bin` (`ability_types/about.rs`). Capture and Aeon Immunities have none there, so theirs are the editor's.
* **Twice on one item:** the lists leave out what the item's other slots hold. A save that has one twice gets
  a gray warning with a Fix that empties the later slot. Two strengths of one bonus (Strength +5% and +10%)
  are not a repeat: the game makes such items itself.

### Looks

A look that isn't party gear can hang a battle. In the Steam version, Tidus's sword with the Knight Sword look (0x5062) did after the enemy was dead. The
same sword with a Longsword look didn't, so its abilities, Deathstrike included, weren't the cause. `equipment::risky_look` marks these looks.

### Celestial weapons

They are ordinary records with name index 0 (`00 50`), +3 = 4, attack 16, critical 3 and capacity 4.

| | Tidus | Yuna | Auron | Kimahri | Wakka | Lulu | Rikku |
|---|---|---|---|---|---|---|---|
| Look | 0x4007 | 0x4010 | 0x4019 | 0x4024 | 0x402E | 0x4038 | 0x4041 |
| Formula | 17 | 18 | 19 | 17 | 17 | 18 | 17 |

Formula 17 is High HP, 18 High MP and 19 Low HP.

| Stage | Abilities | Flags |
|---|---|---|
| found | No AP | 3193, in the order of the chests |
| crest used | No AP, Double Overdrive | 3244 |
| crest and sigil used | Tidus: Evade & Counter, Magic Counter, Triple Overdrive, Break Damage Limit. Yuna: One MP Cost, Double AP, Triple Overdrive, Break Damage Limit. The others: `shortcuts::CELESTIALS` | 3245 |

The last stage is in the developer saves for Tidus and Yuna, and in the complete PS2 save for all seven. A second PS2 save has it for Yuna, Auron and Rikku.

* **The flags** are in the table under [What we found out about addresses](#what-we-found-out-about-addresses). `misc::CELESTIAL_WEAPONS` has a checkbox for each of the 21.
* **The crest scene** at the spring also makes an aeon stronger: Valefor with Yuna's, Yojimbo with Auron's, Ixion with Kimahri's, Ifrit with Wakka's and Shiva with
  Lulu's. Ticking a flag doesn't do that, and with the flag on the game won't play the scene again.
* **Fix Celestials** (`ffx-core/src/celestial.rs`) compares the flags with the weapons in the equipment, whose abilities show the stage. A weapon that is further than its flags gives a
  gray warning, and the fix turns on the flags it proves. It never turns one off or changes a weapon. Not tried in the game yet.

### Ready-made gear

The Actions menu is made from the tables in `ffx-core/src/shortcuts.rs`. To change what it offers, edit `SHORTCUTS`.

* A test checks that every ability, name and look is one the owner's gear can have. Every piece fills all four slots, except the blank ones.
* Each piece has its own look among the character's standard ones, but Auron and Rikku have only four, so their AP farming weapon shares the blank one's.
* The looks, formulas and other bytes of all seven celestial weapons are from real saves. So are their abilities at full power: those of the five that came from
  guides match the complete PS2 save. In the game's scripts, every chest gives the weapon with nothing but No AP.

### Deleting

Delete (`arrange::delete`) writes the slot as the game has one that never held anything: all zero, with nobody (0xFF) in +6. Other items keep
their records, so what the characters wear stays right. Worn armor comes off first. It refuses worn weapons, because everyone needs one, and
the fixed gear of Seymour, the aeons and the Magus Sisters. Celestial weapons and the Brotherhood can be deleted, unlike with Remove Unequipped.

### Copy and paste

With Java's rules, the target keeps byte +3, +7 and its wearer; when in use it also keeps its type, and its owner when +3 is set. Added in the
port: worn gear keeps its owner too, and where the character or type isn't the copied one's, the look and name move to ones that fit.

## Items

* All 112 inventory slots by position, used or not, in two columns (one if there isn't room), in the order of the game's item menu: odd slots on the
  left, even ones on the right. A screenshot of the menu matches the slots of the save it came from.
* An empty slot is 0x00FF with quantity 0. In real saves no item has quantity 0, more than 99, or a second line.
* **An item goes on one line only:** `edit::set_slot_item` refuses a second. With two lines of one kind, 30 and 99 Power Spheres for example, the
  game's item menu lists both, its sphere grid shows 30 for each, and auto sort keeps the 99 and deletes the other. Saves
  that already have duplicates open unchanged, with a warning and a button to combine them.
* The lists to pick an item from are sorted by type (`item_groups`).

Buttons:

* **Get All Key Items:** all but the Cloudy Mirror and the unused "-" entry; the Rusty Sword only if 694.3 is clear.
* **Get All Al Bhed Primers** and **Get All Crests and Sigils** (not in Java, `actions::get_key_items`) leave the other key items alone. The second
  doesn't add the Celestial Mirror, which the game needs to use them.
* **Get 99 of Every Item:** items 1-112 in order, 99 each. It replaces the inventory and asks first. "Set owned items to 99" is the gentler one.
* **Clear Inventory** (not in Java) also asks.
* **Sort by type** (not in Java, `edit::sort_by_type`) moves the items to other slots, as the list always shows the slots in the game's order.
* **Bundles** (not in Java, `bundles`): six, two of them under Misc. They go through `edit::add_items`, which calls the "Add item" row's `edit::add_item`
  for each item and changes nothing if one has no slot. `bundles::blocked` says when to gray out a bundle or one of its items.
* **Add suggested missing items** (not in Java, `Chapter::missing_items`) gives the healing items and Key Spheres of the closest chapter,
  and spheres for the unspent levels, split by kind as in "Add levels and spheres". Not Fortune Spheres, gil, battles or levels.
  Auto-build and generated saves use it too.

## Misc / Flags

`ffx-gui/src/misc_tab.rs`: gil, battles and play time in a row at the top, then one of seven pages (`Page`) of
cards, picked on the left: side quests, bosses, minigames, story and airship, battle commands, records and settings, advanced.
The cards show the groups in `misc.rs`, and an action's button is on the card it changes. Yojimbo's fields are only on his page of the Characters tab.

* Gil and battles take up to 99,999,999 when typed. A save with more, up to 999,999,999, keeps it, also when it is cloned (`Field::highest`).
* Buttons: airship destinations, Luca theater spheres, lightning prizes, Bikanel and Omega resets, Dark Valefor fix, and
  get all overdrives (without the Furies of spells Lulu doesn't know, unlike Java).
* **Temple Treasures for Anima** (3228.0 to 3228.5) work in the game. In one playthrough the player ticked Djose and Zanarkand in the editor, got the
  other four in the game, and could then get Anima in Baaj Temple.

### Checkboxes with side effects

These carry a `+`. They write what Java's `ConditionalCheckboxPanel` does:

| Checkbox | Also writes |
|----------|-------------|
| Cloudy Mirror | ticked: sets 3271.1; unticked: clears it unless the Celestial Mirror is held |
| Celestial Mirror | ticked: sets 3271.1 and 710.2 to 710.4; unticked: clears 3271.1 unless the Cloudy Mirror is held |
| Rusty Sword | ticked: sets 698.3, clears 694.3; unticked: both copy 3193.3 |
| Geosgaeno Defeated | the same value to 961.0 |
| Catcher Chocobo Complete | the same value to 741.0 |
| Dark Ifrit Defeated | ticked: clears the rest of byte 3274 |
| Dark Magus Sisters Defeated | unticked: clears all of byte 3280 |

### Values that change together

These links aren't from Java. Before adding them, the pairs were compared in 181 saves: the 110 developer saves and players' saves, some of
them edited. The code is where the value is written, so buttons, Clone and the warnings' fixes follow the links too. No link was tried in the game.

| Changed | Goes along | In the saves |
|---|---|---|
| a celestial weapon's step (3193, 3244, 3245) | ticked: the earlier steps and the key items of the crest and sigil used; unticked: the later steps | always in order, and a crest or sigil used is always held |
| Anima, Yojimbo or Magus Sisters obtained (3259.0-2) | ticked: those with activation 0 are enabled; unticked: activation 0. `actions::set_activation` does the reverse, for all three sisters at once | obtained goes with an activation other than 0 in all, and the sisters are equal |
| lightning prize taken (1090), or earned (1076) | taken on: earned on; earned off: taken off | no prize is taken but not earned |
| dodges in a row (1088) | the total (1086) is raised to it, and can't be set lower | never lower |
| a chocobo training's best time (724-735) | Complete is on if the time passes, off if it is slower, and stays as it is for 0 | a time always goes with Complete, and all of them pass. Catcher can be complete with 0 |
| Tidus's overdrive count (15852) | from 10, 30 and 80 on: Slice & Dice, Energy Rain, Blitz Ace. A lower count takes none away | 169. The other 12 have fewer than 10 uses and every overdrive, which is an edit |
| one of these three overdrives | ticked: the count is at least 10, 30 or 80; unticked: at most one less | |
| Jecht's Spheres | their number (3263) is written when saving (`actions::sync_copies`) | always equal |

**Chocobo training.** The event script of the Calm Lands (`nagi0000`, PS2 version) sets the times to beat: 0:12.8 for Wobbly, 0:16.8 for Dodger and
0:18.5 for Hyper Dodger, and equal is enough. It works a time out as minutes, seconds times 10, plus the third byte, so that one is tenths of a
second, not hundredths as the Java editor had it. Catcher Chocobo compares Tidus's time with the trainer's instead. The best in all saves are 12.1,
13.9, 14.4 and 17.7, the slowest 12.7, 15.6 and 17.0.

Left alone: a blitzball player's level and experience, as the experience most levels take isn't known, and Auron's overdrives by Jecht's
Spheres, as guides and saves disagree.

## Monster Arena

`arena` has the rules and `arena_window` the window. They are from the arena's event script (`nagi0700`) of the Steam version, read by hand.
The developer saves and the PS2 saves fit: every unlocked creation in them meets its requirement.

| Address | Meaning |
|---|---|
| 715.0 | the owner has explained the arena. Without it he starts from there, even with 715.3 set |
| 715.1 | you agreed to catch fiends for him. If you turn him down, only 715.0 is set and he asks again |
| 715.3, 698.6 | the arena has reopened. The script then also sets captured numbers 43 and 59 to 10 |
| 716.0-719.3 | area and species creations made, so the owner doesn't make them again. 719.0 isn't used |
| 720.0-720.7 | the same for the original creations: Earth Eater, Greater Sphere, Catastrophe, Th'uban, Neslug, Ultima Buster, Shinryu, Nemesis |
| 17076-17110 | the creations to fight, in the order of the monster files from 276 (Nemesis) on, without the Dark Aeons |
| 15980.0-15984.2 | creations beaten, in the order of `arena::CREATIONS`. These are numbers 768 to 802 of the messages shown |

* **43 and 59 count.** The script wants 4 fiends for Besaid and 10 for Inside Sin, one more each than can be caught.
* **The fiends of a species** aren't in the script, only how many kinds and how many of each. The lists are our own by the kind of fiend, and
  their lengths match.
* **Chapter Skip** leaves all of these as they are. Up to 0.2 it copied 715 to 720 but not 16972 to 17110, so the owner believed he had made
  creations that can't be fought. `arena::repair` turns their bits off again in such a save.
* **New Game+** clears 698.6 and 715 to 720 and keeps the rest. So creations made before are still on the list to fight while the owner's switch is
  off. That isn't an error: he makes them once more, with the reward. `arena::half_unlocked` only finds the other way round.
* **Nemesis** is the same two bits as "Nemesis Disabled" on the Bosses page.

## Sphere grid

The button beside the tabs is named after the grid the save uses (Original, Standard or Expert) and opens the editor in its own window.
`ffx_core::sphere` has the data, `ffx-gui/src/sphere_window.rs` the window and `sphere_map.rs` the map in it. For the addresses, see the [Byte map](#byte-map).

### Nodes, locks and links

* **A node** is its type, then one activation bit per party member. Lock nodes and empty nodes have no activation bits, unless an editor set them.
* **Filling a node** changes only its type. In the game, an MP Sphere on empty node 69 turned type 1 into 36 (MP +40), and nobody had it yet.
  Activating it took Wakka a Mana Sphere of his own; his maximum MP went from 220 to 260 and his base MP stayed 200.
* **Lock nodes** (types 39, 40, 0, 41, and the extra level-3 codes 127 and 0x81) are opened in the
  game by a Key Sphere, which removes the lock and leaves an empty node. Setting a lock's activation bit leaves the lock in place (tested in the game).
  So clicking a lock stages a node type change to Empty (type 1), where Java toggled its bits. Any node that becomes empty also loses its activation bits.
* **What a Key Sphere does**, from two Steam saves before and after Tidus used a Lv. 1 one on node 1
  (`ffx-core/tests/fixtures/keysphere_before` and `keysphere_after`): the node's type went from 39
  to 1 and its activation byte, set by hand, was unchanged. The game also used up one Lv. 1 Key Sphere
  (inventory quantity 2 to 1), and Tidus moved onto the node, which set his bit on link 0, moved
  his position from node 0 to 1, and spent a sphere level (5 to 4, levels used 0 to 1). The editor
  only does the node type change; moving and the item count stay separate edits.
* **Empty nodes** (type 1) need no unlock, though the game still draws the bit as a glow, and leaves them with no
  character bits. So such a bit can be cleared but never newly set, and "Clean empty nodes" stages clearing all of them. Link bits are not touched. The map click, the node
  list, the node editor's checkboxes and the bulk actions leave empty nodes' bits as saved. In Java a click toggled any node, and Deactivate All cleared them too.

### Abilities and nodes

`ffx_core::abilities`. The save holds each ability twice: a bit per character (from 22090) and the
activation bit of its node. `ffx_012`, `ffx_000.work` and the 110 developer saves agree on both for all
seven party members, so the editor keeps them the same:

* A party member knows an ability exactly when a node with it is activated. `abilities::set` writes
  both; every function in `sphere` that changes nodes updates the ability bits. Never write either bit
  directly: a random-run test (`nothing_makes_them_drift`) checks the public functions.
* Opening a save switches on whichever side is missing (`abilities::sync`) and marks the save as unsaved.
  The game does this too, at least from node to ability: in `keysphere_before` Tidus's Cheer node and
  Lulu's Focus node were activated without the ability, and `keysphere_after`, written by the game,
  has both abilities. The other direction hasn't been tested in the game.
* Several nodes with one ability (only on an edited grid): any active one counts. Learning activates the
  lowest-numbered node, forgetting turns off all of them.
* No node for the ability, or a character who isn't on the grid (Seymour, the aeons): the bit stands alone.
* Nodes and bits are paired by name. The numbers don't run in step: bits go Aim, Focus, Reflex and
  node types go Focus, Reflex, Aim.
* An ability that is on several nodes, on the wrong one or missing, compared with the game's own layout for that grid, gets a yellow warning.
  Its Fix (`abilities::put_back`) restores the nodes for everyone who knows the ability.
* Attack, Switch, Item, Weapon, Armor, Escape, Shield, Boost, Dismiss and Defend aren't on the grid and are the
  same for a given character in every save checked. They aren't shown and are never written.

### Pending changes

Changes to the grid are staged in `pending::Pending` until the save. It belongs to the app, not the window: closing and reopening the grid
window keeps them, and the main window's Sphere Grid button shows how many are waiting.

* `Pending::stage` works for any edit to the grid: it runs the edit on a copy and stages the node types, activations and positions that differ.
  `Pending::edit` also writes the rest of the change to the save, so an edit that can touch both (abilities, Max Stats, Auto-build, the
  fixes, Clone) needs nothing of its own for that. Abilities changed on the Characters tab are staged this way too.
* "Discard" drops the staged changes; Undo, Revert or opening another save does too.
* The bottom bar counts each kind on one line, cut off where the room ends. A click on it opens File details at the unsaved changes.

| Marker | Meaning |
|---|---|
| solid green ring | unlocked in the save |
| dashed teal ring with "+" | will unlock on save |
| dashed red ring with "-" | unlocked in the save, but will lock on save |
| dashed yellow ring | will have another type |

The legend is at the top. The colours are Catppuccin Mocha's, and the node list and the node editor's checkboxes use the same ones (pending locks are also struck through).

### Unlocking and moving

* **Unlocking:** pick a character at the top. Nodes they have unlocked are ringed, and small
  dots around a node show which other characters have it too (several characters can share a node,
  e.g. after a Friend Sphere). A click toggles the node for that character. So does the switch in each row of the node list. Toggling never checks where the
  character stands or whether the node is reachable.
* **Moving:** the right-click menu (`node_menu`, on nodes only) and "Standing on node" move a character through `Pending::move_to`. Walking draws
  the way (`trails::walk`) up to the first closed lock, and is kept as a walk until the save is written, so
  opening the lock carries it on. Teleporting draws nothing and ends such a walk.
* **Known issue: a walk stopped at a lock ends when the save is written.** Opening that lock after saving doesn't continue the trail.
  The save holds only links and where a character stands, so a stopped walk looks the same as a teleport, and drawing
  the rest would give a trail to someone who teleported. Decided not to fix. To get the trail, open the lock before
  saving, or walk the character there again from the near side of the lock.

### Bulk actions

All of Java's: activate / deactivate (all nodes, by node type, links; for one character or everyone), Max Sphere Grid, maximise / minimise stat
nodes, the five deletes, and Scramble.

* **Get All Abilities and Remove All Abilities** (Characters › More, and for everyone under Party Order › All Characters) set and clear the 85 abilities
  of the sphere grid, and node types 42-126 on the grid. In Java only Remove changed the nodes. Java also set Item, Shield and Boost and cleared Defend; the
  editor leaves the ten fixed abilities as saved.
* **Reset All Nodes** (not in Java): `Pending::reset` stages the types of a new game for the save's grid (`dat09`-`dat11`).
  Those are the types in the game's own first save (Standard, all 860). In a played Expert save the 18 that differ are
  opened locks and filled nodes. No activation bit changes, not even on nodes that become empty or a lock again
  (`sphere::change_types`), and what characters know follows their nodes as for any other change.
* **Scramble:** "Scramble Stat Nodes" (types 2-38) or "Scramble Ability
  Nodes" (types 42-126) shuffles those types among the nodes that already hold them, over all 860
  slots. On the grid only node type bytes change; unlocks, links and positions stay, and the set of types is
  the same afterwards. Characters then know what landed on their unlocked nodes. Like Java, it uses a fresh random order each time.

### The map

* **One style for all three grids:** the same background, link lines and node icons, at the same node size. The icons follow the guides' colour code
  (red = Strength / Magic, blue = Defense / Magic Def., yellow = Agility / Accuracy / Evasion / Luck, green = HP / MP,
  pink = abilities, red-rimmed = locks, slate = empty), and every node shows its exact type from
  the save (St, Ma, Df, MD, Ag, Lk, Ev, Ac, H, M, lock level, ability diamond and name).
* **Picking a character** centres the map on the node they stand on (zooming in to at
  least 1x), rings that node in their colour and labels it "<name> is here". Every party member
  has a pin with their initial above their node.
* **Click or pan:** a press that moves less than 12 points (`CLICK_ROOM`) is a click however long it takes. Past that it is a pan and changes nothing.
  Left- or middle-drag pans.
* **Zoom:** the wheel, touchpad scroll or pinch zooms toward the cursor, the + and - keys and buttons zoom too, and "Fit" shows the whole grid. The map reads raw
  mouse-wheel events, so line-based wheels (X11, Wayland, Windows) and pixel-based touchpads zoom the same way. The Zoom label's tooltip counts the
  wheel events the map has seen, which helps when a mouse doesn't zoom.
* Hovering any node shows its ID straight away.

### Where the layouts come from

They are the game's own: its `dat01`-`dat03.dat` node positions and links and `dat09`-`dat11.dat` default node contents, as
published by FFX-Sphere-Grid-viewer. So map node i is save node i (type at 8748 + 2 x i), with nothing to place by hand.

* `ffx-core/assets/<grid>_map.txt` is built by `ffx-gui/assets/source/game_layout_to_map.py` from the layout tables in `ffx-gui/assets/source/game_layout/`.
* Original: 828 nodes, 848 links. Standard: 860 nodes, 881 links (the save's 881 link bytes).
  Expert: 805 nodes in use out of 828 slots, 834 links.
* Curved links are drawn as arcs around the centre node the game names for them.
* Positions are scaled so the closest two nodes still have a gap of more than 4 px between their icons at zoom 1.
* Checked against both test saves (Standard grid): their 860 node types match the Standard default contents table on 858 and 860 nodes, and each
  character's unlocked nodes sit together in that character's starting area.
* The maps were first traced from community sphere grid pictures. The pictures and tracing scripts were removed from the repository
  (see `THIRD_PARTY_NOTICES.md`). Neither the traced nor the game layouts come from the Java source.

### Edition detection

Not in Java. `info` and the app's Details report the grid as evidence of which release wrote the save. The
Original grid only exists in the first PS2 release; Standard and Expert only in International and
HD. The 8 International-only ability nodes (Full Break, the 4 Extracts, Pilfer Gil, Nab Gil, Quick
Pockets) are counted too, and a save is flagged when the grid flag and the nodes disagree, or
when a non-PS2 save uses the Original grid.

## Blitzball

`ffx_core::blitzball` ports the Java Blitzball dialog and ActionButtonPanel 3, 29 and 48 to 52. Offsets are
decimal, numbers are little-endian, `p` is a player (0 to 59) and `t` a team: 0 Goers, 1 Beasts, 2 Psyches,
3 Fangs, 4 Glories, 5 Aurochs.

"Real saves" below are the Steam fixtures and the points of the chapter table, which hold the blitzball
data of one whole playthrough: 11 different states and 660 player records, with one finished tournament
and no league. "PS2" means players' PS2 saves (see [Saves and sources we compare with](#saves-and-sources-we-compare-with)): three of the four
playthroughs have league results.

### Editable values

| Offset | Size | Meaning | Seen in real saves |
|--------|------|---------|--------------------|
| 3252 + t | 1 | team size | yes |
| 4652 + 4p, 4892 + 4p | 4 | techniques known: 1 to 30, then 31 to 60, in bits 1 to 30 | yes |
| 5266 + 5p | 5 x 1 | equipped techniques, 0 for none | yes |
| 5566 + p | 1 | open technique slots | yes, 0 to 2 |
| 5626 + p | 1 | level | yes, 1 to 7 |
| 5702 + 8t | 8 x 1 | roster: left and right forward, midfielder, left and right defense, goalkeeper, two on the bench; 60 is empty | yes |
| 5784 | 6 x 1 | bracket teams 1 to 6; 1 and 4 have a bye | yes |
| 5790, 5791 | 1 | winner of 2 and 3, of 5 and 6; 29 is undecided | yes, but never 29 |
| 5792, 5793 | 1 | winner of the match of team 1, of team 4 | yes |
| 5794, 5795, 5796 | 1 | teams of the match for third place, and its winner | yes |
| 5797 | 1 | champion | yes |
| 5798 + t, 5804 + t | 1 | league games won, lost. Karifean/FFXDataParser has the same places | PS2: wins and losses add up to the same, 27 and 27, 23 and 23, 2 and 2. One doubt: in the first, the Aurochs have 10 wins but 4 in total (6034) |
| 5810 | 1 | league round, 0 for round 1; 10 is "Reset to Round 1". Karifean/FFXDataParser has the same place | PS2: 10 after 10 league wins, 1 after two decided games, and 0 |
| 5855 | 1 | tournament status: 0 no data, 1 to 3 none, 4 to 6 new, 20 to 22 rounds 1 to 3 | 0 to 4. PS2: 7 too, meaning unknown |
| 5958 | 14 x 1 | markers for won matches, see below | yes |
| 5973 | 1 | rank from total wins: 4, then 5 to 9 from 5, 15, 25, 35 and 40 wins | only 4. PS2: 9 with 48 wins |
| 5974 + p | 1 | contract, games left; 255 is no limit (Tidus, and Wakka until late in the game) | yes |
| 6034 | 2 | total games won | yes |
| 6036 + 2p | 2 | experience, in total | yes |
| 6356 + 2p | 2 | league goals | PS2: only in the saves that have league results |
| 6476 + 2p | 2 | tournament goals | yes |
| 6596 + 2p | 2 | salary per game | yes |
| 6716, 6718, 6720 | 2 | league prizes, 1st to 3rd | yes |
| 6722, 6724, 6726 | 2 | tournament prizes, 1st to 3rd | PS2: codes that fit the list |
| 6728, 6730 | 2 | top scorer prizes, league and tournament | league only. PS2: both |
| 6732 + 4p, 6972 + 4p | 4 | Tech Finds, same bits as the techniques known. Karifean/FFXDataParser has the same place as "?BlitzballPlayerUncoveredTechs", question mark included. The meaning is taken from the prize called Tech Find | no, 0 in every save so far |

### Match data, not editable

The names are from Karifean/FFXDataParser, whose offsets are 64 lower:

| Offset | Meaning |
|--------|---------|
| 5132, 5196 | techniques being learned in the current match (marked uncertain there) |
| 5686 | experience to be added after the match |
| 5758, 5759 | score, Aurochs and opponent: 2 and 1 in `ffx_012` after winning the final, 1 and 2 in a save that lost it |
| 5777 | opponent |
| 5778 | league line-up, 6 teams; all 0 without a league |
| 5811 | teams of the current matches, in pairs |
| 5818 | mode: 0 league, 1 tournament, 2 exhibition, 3 tutorial, 4 team data, 5 cancel, 6 reset data |
| 5857, 5858, 6156 | goals of the match, their scorers and times. A scorer is 100 + the player for the Aurochs (100 Tidus, 101 Wakka), inferred from those two finals |

### Prize codes

0 random, 1 to 100 items, 101 to 160 techniques (100 + technique), 187 to 189 Attack,
Status and Aurochs Reels. The item codes come from the Java list. Several share an item, and the editor adds
the code to the name of those. The Java list has a second set for the reels (287 to 289) and for "Tech Find"
(186, 286), and also holds formations, team names and blanks (65, 69, 85, 96, 161 to 185, 190 to 199). One of them
is a real prize: 286, Tech Find, is first prize of the tournament in PS2 saves from two playthroughs. The others aren't confirmed, so the editor shows them if a save has them but doesn't offer them. The
reels at 187 to 189 match Fahrenheit's notes.

### Rules

All of them hold in every real save, except the slots of one player in the PS2 save that looks cheated:

* A player is on one team at most, a roster has no gaps, and the team size is its number of players.
* Free agents have no contract games left. Tidus always has 255, on the team or off. Wakka has 255 until his
  drops to 0 late in the playthrough, probably when he becomes a free agent on the airship. Opponents can be signed in the game once their contract runs out, so 0 is allowed on a
  team too.
* Slots open at levels 3, 7, 12, 20 and 30. The last three are from a guide. A PS2 save has all five open from level 63 to 99, which fits.
* Tidus knows the Jecht Shot only if "Jecht Shot Challenge Success" (3176.0 and 1072.3) is on. The flag comes first, on the
  S.S. Winno, and the technique by story 583, in Luca. In a save where the challenge was failed both stay off. The flag
  is believed to only change what Yuna says afterwards, not whether the technique works. No save or game test confirms that
  yet. `jecht_shot_unearned` gives a gray warning.
* Opponents learn techniques in a match too: Graav learned number 14 in the lost final (4689.6).
* Equipped techniques are known. All but one are in open slots: Tidus starts with Sphere Shot in slot 1,
  which opens at level 3. So closing a slot leaves its technique in place (`open_slots`).

The editor keeps these when it edits (`sign`, `release`, `set_level`, `equip`), and `problems` lists the ones
a save already breaks. Java kept none of them. It also rewrote 5973 and, during a tournament, 5958 to 5971 on
every Apply; the port writes them only with the fields they follow from. A team keeping six players is the
editor's own rule.

### Tidus and Wakka

Guides say Tidus is the one player who can't be removed
([Final Fantasy Wiki](https://finalfantasy.fandom.com/wiki/Blitzball), [EIP](https://eip.gg/ffx-x2/guides/blitzball/)),
and that Wakka retires after the Luca tournament, can be signed again for 1 gil a game and is
[never signed by other teams](https://finalfantasy.fandom.com/wiki/Wakka_(Final_Fantasy_X_party_member)).
The saves agree: Wakka is off the roster in all but the Luca tournament, and Tidus is off it only there, while
Wakka plays in his place (`ffx_012`). So the editor never takes Tidus off the Aurochs, lets Wakka leave and
return, and keeps both away from other teams. A signed Wakka gets a normal contract if his was 0. That
matches the complete PS2 save, which has him on the Aurochs with 54 games left.

### Markers

5958 to 5967 are 1 for, in order: 3 beat 2, 2 beat 3, 1 won its match, the winner of 2 and 3
beat 1, the winner of that match won the final; then the same five for 6, 5, 4. All ten match the finished
tournament. 5968 to 5971 are unexplained and are cleared only while a tournament is on, as in Java.

### Not known

The experience for each level (seen: level 1 up to 4, 2 from 5 to 11, 3 from 12 to 20, 4 from
22 to 29, 5 from 31 to 38, 6 from 46 to 54, 7 from 56 to 64), whether the game recalculates levels from it,
and how the league's match-ups follow from the round. The editor leaves the match-ups alone and says so.

## Chapter Skip and new saves

### Chapter Skip

`ffx_core::chapter` works from `ffx-core/src/chapters.txt`, a table that lists what changes from one of
110 story points to the next. The editor never opens the game's files: a player's copy could be modded.

The table comes from the 110 developer saves. To make it again: `cargo run -p ffx-core --example chapter_table -- <FFX_Data.vbf> > chapters.txt`, then
move the file to `ffx-core/src/`. Only that example needs `miniz_oxide`.

Most values have no known meaning, so never edit the table by hand. `ffx-core/tests/chapter_checksums.txt`
has a checksum per point, made from the saves with the same command and `--checksums`, and a test compares
the table with it.

Of the 4,096 bytes at 556-4651, 3,793 are 0 at every point, 8 have one other value and 295 change. Those
hold about 1,030 switches, of which 27 have a known name (see `misc_flags`).

Written by a skip:

| Bytes | What |
|-------|------|
| 5-11, 24-25, 30 | load screen, including the place name |
| 64-107, 220-251, 256-555 | location: room (250), entrance (248), the previous ones |
| 556-4651 | story progress (3116), story, area, chest and side quest flags, except 715-720 (see [Monster Arena](#monster-arena)) and what `chapter::keep` puts back, see below |
| 4652-7211 | blitzball; kept if both saves are at story 610 or later, along with the team sizes at 3252-3257 |
| 15768-15787 | party order |
| 22072 + 148 per character | who has joined, except Anima, Yojimbo and the Magus Sisters |
| 25604, 25704 | Rikku's and Shiva's names, see below |

15696-15699 and 17612-17627 (primers, key items) are the bits of both saves combined. Everything else
stays, including affection (108-219) and play time (252-255). Story rewards that change equipment or
items, such as the upgrades to Tidus's Brotherhood, are not added.

The event scripts of all 397 rooms keep what they remember (conversations, rooms, puzzles, chests) in 256-4651, or in the blitzball
part, so a skip covers all of it. `chapter::keep` puts back the exceptions, which are the player's:

* the Monster Arena
* Anima, Yojimbo and the Magus Sisters: that they have joined, 3259.0 to 3259.2, and what the scripts test before they can be had. For
  Yojimbo that is 697.6 (hired, so his chamber is empty), 697.7 (asked and turned down) and 712 (the answer given). For the sisters it
  is 832.4 and 832.5, the seals the Blossom Crown and the Flower Scepter open.
* the temple treasures for Anima.

The bits of a treasure are what its room checks before it shows the chest, except in Bevelle, where the room doesn't check. Tested in the
game: with the missing Zanarkand treasure ticked in the editor, Anima could be had at Baaj Temple. New Game+ clears all
three.

Names stay, with two exceptions. In the developer saves Rikku is "????" up to point 4 (story 74) and has her
name from 5 (story 100). Shiva is "????" up to 57 (story 1504) and has hers from 58 (story 1545). The other 16
names are the same in all 110. `NAMED_FROM` in `chapter.rs` holds the two story values. A skip turns "????" into the
default name or back, and leaves any other name alone. Both are the ones of the save's language (see Save language), except
that a save marked Japanese with English names keeps English ones.
If byte 12 is an unknown language, names stay as they are and the user is told.

Going back uses the same copy, so the result is the same as reaching that chapter directly, apart from
the combined bits (and blitzball, if both sides are after the tournament). Key items from later chapters
stay. The story keeps its own record of picking up the ones it uses (940 and 941 for the Withered Bouquet
and Flint, 3192 for the Celestial Mirror), and that does go back, so the game can hand them out again.

`chapter::closest` guesses which chapter a save is at: the highest story progress it has reached. 13
values are shared by several developer saves, so the same room comes next, then the fewest differing
bytes in 256-4651. If only the very next chapter is in the save's room, that one is taken: a save at 292
in Kilika Port belongs to 294 there, not to 228 on the ship.

`ffx_core::strength` sets one level per chapter for the whole party. A character's level is the sphere
levels spent (22088 + 148 per character) plus unspent (22087). The spent byte starts at 0, 2, 12, 6, 2,
2, 25 for Tidus to Rikku, which is their head start in stats, and stops at 101. In the developer saves
the active characters stay within a few levels of each other, although their node counts differ widely
(at save 65: 27 for Rikku, 57 for Lulu). A chapter's level is the average of Tidus and
Wakka, or Tidus alone before Wakka joins, never falling; past 101 it follows the nodes added. For the player's save, nodes set in an editor count as spent too.
Characters who haven't joined by that chapter get nothing.

The spheres offered cover the levels still to spend, at the developers' rate of nodes per level (about
0.8, since doubling back costs levels), split by kind like each character's nodes in the last developer
save, plus key spheres up to what the developers held. What has no
stack or empty slot to go to is reported (`no_room`), not added.
A kind never goes past 99 or onto a second line; `over_limit` says that more was needed.

### Omega Ruins

Number 111 isn't in the table. `chapter::omega_ruins` makes it from point 105 (airship, story 2970), whose list of
destinations already has the ruins (3265 bit 2), and the values in `OMEGA_RUINS`: room 258,
entrance 2, map 590 and what else changed on arrival. They come from comparing a save at point 105 with one the game
wrote after flying there from it. What the walk and a battle had changed is left out: position (220-233), affection, explored map,
battles, gil, AP and fiends met. [What we found out about addresses](#what-we-found-out-about-addresses) says what is
known about 76, 82, 244, 246, 268, 1166, 3136 and 3471-3477. A save skipped here loads in the game and can leave to the airship.

Bytes 1022 and 1023 are the ruins' switches: bits 1 and 2 of the first are the Ultima and the Omega Weapon. Bits 3 to 7 and the lowest two
of the second are probably the chests, as Java's "Reset Omega Ruins Treasure" clears them, but which is which isn't known. So `layout::OMEGA_RUINS_CHESTS`
just numbers them 1 to 7. Bit 0 of the first is on in every save from when the airship can go there (story 2970), and unknown.
A save from before and after opening one chest would tell.

Its story progress is lower than that of 106 to 110, so `Chapter::bonus` marks it, and `closest` only picks it for a
save in the ruins (rooms 258 and 271).

The goal is that of point 110 raised to 850 battles, a number chosen for this stop. `Goal::with_battles` multiplies
level, gil, items and Key Spheres by 850/692 and rounds down, so level 119 becomes 146. Items stop at 99. The aeons gain
nothing from the battles themselves, because their growth ends at 600, only from Yuna's stats. The time shown, 70 hours,
is chosen too. Equipment isn't part of Auto-build.

### Supplies

`ffx_core::supplies` holds the gil, battles and healing items of each chapter, at the end of its `level` line in the table.
Auto-build raises what is lower and never takes anything away. Gil and items are what the developer save holds at
that point; both together, because the gil falls when the developers spend it:

| Saves | Gil | Why |
|---|---|---|
| 14 to 15 | 2,449 to 2,320 | not known |
| 25 to 26 | 6,075 to 4,275 | potions, Phoenix Downs and cures for Luca, and 100 to O'aka |
| 32 to 33 | 5,245 to 2,309 | more of the same |
| 52 to 53 | 56,177 to 47,481 | probably equipment: few items change |
| 82 to 83 | 276,130 to 249,289 | probably equipment: few items change |
| 88 to 89 | 349,682 to 89,682 | Yojimbo: exactly 260,000, and he has joined |
| 90 to 91 | 89,682 to 74,303 | Phoenix Downs, Holy Water and others |

Item counts jump around save 86, when the developers collected monsters (98 battles, Mega-Potions from 22 to 82), and
Potions drop to 0 at save 91. The battle count (15700) only rises, from 3 to 692.

The aeons follow the battle count: `aeon::AT_LEAST` has a step at 60 battles and then every 30 up to 600. In the
developer saves two more values rise with every battle: each character's own battles (22108) and enemies defeated
(22112). Both are left alone, as nothing is known to depend on them.

### New Game+

`chapter::new_game_plus` is a skip to a point before chapter 1. The app always writes the result to a new file (`new_save::plus_file`), from the
**New** menu or **Generate me a save** on the first screen. None of the
developer saves is from the opening, so the point is chapter 1 (Baaj Temple) with the values in `OPENING`
changed:

| Bytes | Value | Basis |
|-------|-------|-------|
| 250, 248, 3116 | room 132, entrance 0, story 0 | Java's Enable New Game+; event `znkd0600` in room 132 sets story 2 |
| 1068 | 0 (7 at chapter 1) | Java clears it |
| 64, 256 | 132 | copies of the room, as in every chapter |
| 68, 260 | 16 | what chapter 95 has for room 132, as its previous room |
| 66, 70, 258, 262 | 0 | guess: no previous room |
| 24, 78 | 7 | guess: the place name of room 313, also Zanarkand Ruins; only shown on the load screen |

Everything else Java clears (692, 916, 917, 1071, 3387 and bits 561.5, 568.0, 1069.3/5/7, 1072.1/2,
1073.3) is 0 at chapter 1 already. In the developer saves these are ordinary story flags, set along the
way. The other flags chapter 1 has set are kept, because it isn't known whether the opening or the start of
a new game sets them: 272, 279, 3190, 3252-3257, 3471, 3478, 3479 and 3484. A new game
saved at the first save sphere, on the highway in Zanarkand after Sinspawn Ammes, would narrow it down.

Unlike a skip, it clears the key items (17612-17627) except the primer bits. 15696-15699 stay, and the
primer count at 3212 is recounted when the file is written. Tidus is the only one who has joined, and Rikku and Shiva are "????" again. As with a skip back, gear stays
in the inventory. Tested in the Steam version with `ffx_012` after New Game+: it loads, the opening plays, and
with all 26 primers kept the Al Bhed subtitles are translated. The rest of the story has not been played.

### A new save

`ffx_core::new_save` ("Generate me a save" on the first screen) starts from 25,848 zeros and applies chapter 1. The rest
comes from:

| Part | Basis |
|------|-------|
| base HP and MP, overdrive mode counters | `stat_caps` and `overdrive_modes`, which had them already |
| aeons' stats | worked out from Yuna's with `aeon::OwnStats` |
| sphere grid nodes | the layout data in `ffx-gui/assets/source/game_layout`; the activated ones follow from the abilities |
| other stats, abilities, equipment, settings, positions on the Standard grid | what `tests/fixtures/ffx_000.work`, a Steam save from early in the story, still has from the start. A test compares them |
| positions on the Expert grid, byte 3 of the equipment records (who has joined), 11 Potions, 3 Phoenix Downs, 300 gil | developer save 1 |

`FIXED` has about 60 bytes, mostly from 15692 to 15848, whose meaning isn't known. They are the same in all early saves.
Battles, kills, monsters met and similar counts start at 0. Bytes 0 and 4 are 1; the Steam version always has 1 in byte
4, and what byte 0 counts isn't known. Rikku and Shiva are "????". Names are English and marked as default, so
the game writes its own. Tested in the Steam version: both grids load, and the Standard one can be played.

`free_name` starts at `ffx_001`, because `ffx_000` is the game's autosave, and stops at `session::LAST_SLOT`.
The load screen of the Steam version lists `ffx_199` but not `ffx_200` (checked in the game). The file is made with
`create_new`, so one that appears in the meantime isn't replaced either.

### Auto-build

`ffx_core::auto_build` spends the levels a character is short of a chapter's goal on the save's own grid. It
starts from where they stand, their activated nodes and the links they have travelled.

* **Cost.** One level for a new link, one for up to four links already travelled in a row. A node next to the
  character can be activated without moving. In the developer saves the levels spent are the links travelled
  plus a few for walking back (Tidus at save 57: 57 levels, 55 links).
* **Levels.** Those missing for the chapter plus any the character had saved up. All are spent, unless no node
  is within reach: then the rest stays unspent and the prompt says so.
* **Route.** First the character's own abilities, nearest first, as long as the trip brings a new node for every
  three levels. Then nodes nearby in their own section, then the abilities of the characters whose path they
  usually take next (`NEXT`), then the nearest missing node. Own abilities are those in the section of the
  Standard grid the character can walk to without opening a lock (a test checks the list). Of equally short ways,
  the one with most new nodes wins. Luck nodes are skipped.
* **Next paths**, from the advice in [this sphere grid guide](https://ffwalkthrough2026.pages.dev/final-fantasy-10/sphere-grid),
  [Gamer Guides](https://www.gamerguides.com/final-fantasy-x-hd/guide/characters/kimahri) and
  [this Steam discussion](https://steamcommunity.com/app/359870/discussions/0/135509823669810697): Kimahri takes
  Steal and Use, then Tidus's path; Tidus and Auron take each other's; Wakka takes Auron's; Yuna and Lulu take
  each other's; Rikku takes Tidus's.
* **Locks** are opened only on the way to someone else's abilities, or when nothing else is left, up to the number
  of Key Spheres the chapter's goal has for each level, shared by the party. The player's own spheres are not used.
* **Written:** node bits, opened locks (type 1), link bits, position, levels spent (22088, stops at 101) and
  unspent (22087), and the abilities that go with the nodes. In the app all of it waits in `pending::Pending`
  until the save.
* **HP and MP.** Everyone who gets new nodes also has current HP and MP filled up, see [Stats and totals](#stats-and-totals). These values go into the
  open save right away, as with Max Stats, and Discard puts the old ones back.

The spent count stops at 101, so past that `strength::player` counts the links travelled instead. Otherwise a
second skip late in the story would give the same levels again.

Compared with the developer saves (Expert grid, played by hand), giving Auto-build the same start and the
chapter's level. "Match" is the share of Auto-build's new nodes that the developers also had by then:

| From save 1 to | Match, without Kimahri | Kimahri |
|---|---|---|
| 36 | 91% | 5 of 11 |
| 57 | 92% | 28 of 36 |
| 85 | 94% | 53 of 61 |
| 110 | 84% | 68 of 77 |

From save 85 to 110 alone, the match without Kimahri is 29%: by then the usual paths are done, and the developers
went elsewhere than the guides suggest. Original and Standard have no saves to compare with.

## The Java editor

The port began from the Java editor's source (see [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md)). Where the editor does something else, the part above says so.

These all-character and one-character buttons differ from Java and aren't covered above:

* **Set Activation** (Enabled / Disabled / Inactivated) writes 17 / 16 / 0 at 22072 + 148 x k for all 18 characters. Unlike in Java, the party order follows, and
  turning everyone off leaves the first main character in the party enabled.
* **Only Tidus In Party** writes the party order as Tidus then 0xFF, sets his activation to 17 and the other main characters' to 0, turns an enabled
  Seymour to 16, and refreshes bytes 5-11. Java's version emptied the order and left activation alone.
* **Get All Overdrive Modes** sets the 17 modes from Stoic to Loner (22164 and 22165 to 0xFF, 22166.0) and their counters to 0, for Tidus through
  Seymour only: Java also gave them to the aeons, which can't use them.

**Not ported:** the Import dialog (26-28, 30, 40, 41, 45, 54, 58, 59). Its action 29, for blitzball players, is ported.

The Java editor's number for each action, for finding it in the Java source:

| Action | Java |
|--------|------|
| Get All Abilities: one character, everyone | 1, 8 |
| Remove All Abilities | 10 |
| Get All Overdrive Modes: one character, everyone | 43, 42 |
| Max Stats: one character, everyone | 44, 7 |
| Only Tidus In Party (Java: Remove From Party) | 6 |
| Get All Key Items, Get 99 of Every Item | 0, 5 |
| Monster Arena: Catch 10 of every fiend | 21 |
| Airship Destinations: Unlock extra | 18 |
| Luca Sphere Theater: Get all | 25 |
| Lightning Dodging: Get all prizes | 9 |
| Reset Bikanel Island Sandragoras, Reset Omega Ruins Treasure | 56, 24 |
| Fix Dark Valefor Glitch | 57 |
| Battle Commands, Overdrives: Get all | 4 |
| New Game+ (Java: Enable New Game+) | 55 |
| Activate All Nodes: one character, everyone | 22, 15 |
| Deactivate All Nodes: one character, everyone | 23, 16 |
| Activate All Links: one character, everyone | 37, 35 |
| Clear trails (Java: Deactivate All Links): one character, everyone | 38, 36 |
| Max Sphere Grid | 19 |
| Maximize, Minimize All Stat Nodes | 17, 33 |
| Delete All Nodes, Non-Ability, Lock, Stat, Ability | 11, 12, 13, 14, 32 |
| ComboActionButtonPanel: activate, deactivate by type (everyone), Set Activation, Scramble | types 1, 2, 5, 7 |
