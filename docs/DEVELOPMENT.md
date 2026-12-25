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

On Wayland, `startup.rs` opens the window through X11 if `DISPLAY` is set, and starts over on Wayland if that fails.
winit 0.30 has no file drops on Wayland. Listening for them beside winit doesn't work either: KWin 5.27 to at least 6.4
tells only an app's first `wl_data_device` about a drag, and that one belongs to egui's clipboard. Try Wayland again
once eframe uses a winit that reports drops there. `FFX_WINDOW_SYSTEM=wayland` skips X11.

On Windows the app draws with Direct3D 12 (through wgpu), and starts over once with OpenGL if that fails. Elsewhere OpenGL comes first, then wgpu.
`FFX_RENDERER=glow` or `FFX_RENDERER=wgpu` picks one. If neither works, an error box says why, and the error goes to `ffx-save-editor-error.log` in
the temp folder. The question on closing with unsaved edits is a system alert. On Linux that needs `zenity`; without it the app asks in its own window.

## Finding your way

To follow what happens to a save, start with `ffx-core/src/session.rs`, which opens and writes one, then
`ffx-gui/src/main.rs`, which has the app's state and what it does in each frame. Every file begins with what it is for.

| `ffx-core/src/` | What it holds |
|---|---|
| `session`, `save`, `text` | the open file, its 25,848 bytes, and the game's text encoding |
| `detect`, `format`, `platform`, `crc`, `language` | what kind of file it is, and exporting it for another platform |
| `edit`, `equipment`, `misc`, `blitzball`, `sphere` | reading and changing the values, one file for each part of the editor |
| `tables`, `flags`, `misc_flags`, `ability_types` | names and codes, made by the generators below |
| `item_groups` | the types of items, and their order in lists |
| `bits`, `actions` | switches of several bits, and the buttons that change many values |
| `abilities`, `overdrives`, `overdrive_modes`, `stat_caps`, `aeon` | values that depend on each other |
| `chapter`, `strength`, `supplies`, `auto_build`, `new_save` | Chapter Skip, Auto-build, and new saves: "Generate me a save" and New Game+ |
| `shortcuts`, `arrange` | the ready-made gear in the Equipment tab's Actions menu; sorting equipment and removing what nobody wears |
| `bundles` | the sets of items in the Items tab's Actions menu |
| `changes`, `copying`, `unmapped` | comparing two saves, cloning a value, and values nobody has a field for |
| `saves_folder` | where the game keeps its saves |
| `translate`, `templates` | the text in other languages, and the lists a translator fills in |

| `ffx-gui/src/` | What it holds |
|---|---|
| `main`, `startup` | the app's state and each frame; opening the window |
| `files`, `questions`, `save_check` | open, save, export and Revert; what the app asks before it goes on, and before it writes a save with yellow warnings |
| `top_bar`, `status_bar`, `first_screen`, `warnings` | the parts of the main window around the tabs |
| `characters`, `equipment`, `items`, `misc_tab`, `unmapped_view` | the tabs |
| `extra_windows` | opening and closing the windows, whose contents are in `sphere_window`, `blitzball_window`, `chapter_window`, `details_window`, `help` and `about` |
| `history` | undo and redo |
| `languages` | which language the editor is in |
| `widgets` | small parts used everywhere, such as number fields and lists |

## Tests worth knowing about

* A GUI test draws every tab against both real saves in `ffx-core/tests/fixtures` and checks that
  no byte changes.
* Only a save may write to disk. `ffx-gui/src/write_tests.rs` clicks through every tab and window,
  apart from the buttons that save, and checks that the file and its folder stay untouched. A new tab
  or window goes in its `VIEWS`.
* `Platform::verified` marks the platforms whose layout and CRC were checked against real saves
  (Steam and PS2 so far). Flip it when a real save from another platform checks out.

## Text sizes and emphasis

Text has three sizes, set in `startup.rs` from the constants in `widgets.rs`: small (8 pt), normal (10 pt) and big (13 pt).
Use `.small()`, `.heading()` or nothing, never `.size(…)`. Only the map of the sphere grid has other sizes, as its text follows the zoom.

One text is bold or italic, not both. Text in a color other than white or gray is neither. egui has no bold font:
`.strong()` is only brighter. `text_tests.rs` checks the sizes and that no colored text is italic.

## Languages

The editor is in English, and ready to be in other languages. All its text is looked up by the English text
(`ffx-core/src/translate.rs`), and `ffx-gui/src/languages.rs` picks the language pack for the system's language when the app starts. There is
no pack yet, so everyone gets English. There is no setting for it either.

The packs are meant for the languages of the game: French, German, Italian, Spanish, Japanese, Traditional Chinese and
Korean. The language of the *save* (`language`) is something else, and doesn't change the editor's.

### Writing text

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

### Adding a language

1. Copy the two templates to `languages/es/editor.po` and `languages/es/game.po` (Spanish here), and fill them in by hand or with a tool
   such as Poedit. They need the language's `Plural-Forms` in the header. What is left empty shows in English. The names in `game.po` should be the ones the game itself uses in that language.
2. Translate `ffx-gui/src/help.md` to `languages/es/help.md`, with the same topics in the same order. This can come later.
3. Add a `Translation` to `TRANSLATIONS` in `languages.rs`, with `include_str!` for the files. They become part of the app.
4. `cargo test` checks the plurals and the values in braces. Then look at the app with `LANGUAGE=es` (Linux). The labels under
   Stats on the Characters tab have the least room: "Magic Defense" and "Overdrive Gauge" have to stay short.

When the English text changes, its translation no longer fits and that text shows in English. `msgmerge` or Poedit's "Update from POT" finds the old one.

Japanese, Chinese and Korean also need a font, because the ones in the app don't have their characters. Such a font takes several MB, while a pack
takes a few hundred KB. `App::new` is the place to add it.

## Unsaved changes

`ffx-core/src/changes.rs` compares `Session::saved` (the save as last opened or saved) with the open save, with the
pending sphere grid changes and a name still being typed in it. A new field in the editor goes in there too, under
its area; until then it shows as "other changes". `Changes::text` is the line in the bottom bar, `Changes::groups` the list in Details. Values that only follow from another one go in `ignore_derived`.
An unmapped value (below) is listed with its address. If more than 50 of them differ, a chapter skip or bulk action
did it, and they are "other changes" together.

Details › Compare uses `changes::compare`, which has the same fields but lists every other differing value with
its address, named by `unmapped::at`. It compares the two files as they are on disk (`Session::on_disk`), before
abilities and sphere grid nodes are matched, so nothing shows that the game didn't write. The save with less game time comes first.

A line whose value can be cloned has a `copying::Source`, and `copying::copy` does it with the functions of the value's
own tab. It checks what the other save holds and says why it refuses. Give a new field a `Source` only if it means the
same in every save. Equipment goes to a free slot, because the same slot of another save can hold another piece. Current HP and MP
have none, because they depend on the character's maximum.

## Equipment shortcuts

The Equipment tab's Actions menu is made from the tables in `ffx-core/src/shortcuts.rs`. To change what it offers, edit `SHORTCUTS`.
A test checks that every ability, name and look is one the owner's gear can have. Each piece has its own look among the character's
standard ones, but Auron and Rikku have only four, so their AP farming weapon shares the blank one's. Every piece fills
all four slots, except the blank ones. The looks, formulas and other
bytes of all seven celestial weapons, and the abilities of Tidus's and Yuna's at full power, are from real saves. The full-power
abilities of the other five are from guides. As found, only Tidus's has been seen, with nothing but No AP; the others are assumed to be the same.

## Undo and redo

`ffx-gui/src/history.rs` keeps a copy of the open save, its pending sphere grid changes and the picked language for each
step. It keeps the last 1,000 (`MAX_STEPS`). If they take more than 100 MB it drops the oldest, but never goes below 200
(`MIN_STEPS`). A step is about 26 KB, or up to 260 KB with the whole sphere grid pending for everyone.
`App::frame` compares them with the open save at the end of every frame, so a new field or button is covered without doing anything. `changes::between` names the step, or the clicked button does if it changed more than one
thing; `App::edit_name` overrides both. All changes during one drag, or while one field has the focus, are one step. Saving
isn't a step. Any byte that differs makes a step, even one `changes::between` leaves out, except for what `Save::finalize`
writes into every file. A window calls `history::shortcuts` before it draws and `history::watch` after (`window` in `extra_windows.rs` does).
`click_everything` in `write_tests.rs` undoes and redoes all it clicked, so a new tab or window in `VIEWS` is tested too.

`history_stress.rs` makes one edit of every kind, reverts, undoes the Revert, and then goes back to the start and forward
again one step at a time, comparing every byte. It also changes every field (31,000 edits). Both fail if something is missing:

* A new public function that takes `&mut Save`, or a new one of `Pending` that takes `&mut self`, belongs in `one_of_each`, or in `NO_EDIT` with the reason.
* A new field belongs in `every_field`, unless it is in a table that is gone through there already. Bytes that are only
  worked out from others belong in `WORKED_OUT`.

`history_endurance.rs` goes on for longer. A short random sequence of edits, Undo, Redo, Revert, Discard, Save and Open
runs with the other tests. The rest takes minutes, so run it by hand after changing the history (Linux; the one in a real window needs a display):

```
xvfb-run -a cargo test --release -p ffx-gui endurance -- --ignored --nocapture --test-threads 1
```

It does every value of every field, random sequences checked against a record of their own, the largest edits until the history
is full, and random clicking in a real window. It also prints the memory in use, and fails if anything keeps taking more. The dearest step is the whole
sphere grid pending for everyone, and about 380 of those fill the 100 MB.

`memory_tests.rs` counts the bytes the app holds. After Revert only the history may be left over, and after opening another save not even that.
Anything new that is kept for the open save belongs in `App::show_session`, which resets it.

## Lookup tables and generators

* `ffx-core/src/tables.rs` (`ffx-core/tools/gen_tables.py`): items, auto-abilities, equipment per
  character, appearances, damage formulas, party members, blitzball data and more.
  The names the Java editor had wrong are corrected in `FIXED_NAMES`, from the game's English text.
* `ffx-core/src/flags.rs` (`ffx-core/tools/gen_flags.py`): ability and overdrive bits.
* `ffx-core/src/ability_types/data.rs` (`ffx-core/tools/gen_ability_types.py`): weapon or armor
  for each auto-ability, from Grayfox96/FFX-RNG-tracker's monster data. `BOTH` in the generator adds what a shop sells.
* `ffx-core/src/misc_flags.rs` (`ffx-core/tools/gen_misc.py`): key items, bosses, sidequest and
  story flags.
* `ffx-core/src/equipment.rs`, `misc.rs`, `edit.rs`: typed field access, tested against both real
  Steam saves.

## App theming

The sphere grid's saved-versus-pending markers use Catppuccin Mocha colours: green for unlocked in
the save, teal for will unlock on save, red for will lock on save. The node list and the node
editor's checkboxes use the same colours.

## Sphere grid maps

`ffx-core/assets/<grid>_map.txt` is built by `ffx-gui/assets/source/game_layout_to_map.py` from the
layout tables in `ffx-gui/assets/source/game_layout/`. The maps were first traced from community
sphere grid pictures, then replaced by the game's own layouts; the pictures and tracing scripts
were removed from the repository (see `THIRD_PARTY_NOTICES.md`). Neither the traced nor the game
layouts come from the Java source.

The map reads raw mouse-wheel events, so line-based wheels (X11, Wayland, Windows) and pixel-based
touchpads zoom the same way. The Zoom label's tooltip counts the wheel events the map has seen,
which helps when a mouse doesn't zoom.

## CI and releases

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
git tag v0.2.1
git push origin v0.2.1
```

Creating the release (with a new tag) on GitHub's website works too. The workflow builds the
files and attaches them to the release. If the release doesn't exist yet, it creates one with
auto-generated notes, so to publish written notes, create the release on the website with them. This takes
about six minutes, so a release made on the website shows only the source archives until the build
finishes.

## Where the game keeps its saves

`saves_folder.rs` looks in the places the README lists, and a test compares the two. The Windows and Proton paths are from the
[SteamDB cloud-save entry for app 359870](https://steamdb.info/app/359870/ufs), the
[Protagonist Labs save-location guide](https://protagonistlabs.app/guides/final-fantasy-x-x-2-hd-remaster-save-location/) (Proton, OneDrive and Game Pass) and
[GamingOnLinux on Proton prefixes](https://www.gamingonlinux.com/guides/view/how-to-find-where-steam-stores-proton-game-files/) (Flatpak). The
`FINAL FANTASY X` subfolder is confirmed on a Proton install. Game Pass saves are in another container format under `%LOCALAPPDATA%\Packages\`, which the editor doesn't read.

## Save structure and data notes

Things to remember about the save structure and the underlying data. This is the place for what the
bytes and bits mean: the app itself describes things in plain words, and shows an offset only when you
hover a field. The README only explains how to use the editor. Offsets are decimal unless
written as hex.

### Byte map

Offsets are into the 25,848-byte save data. "+ 148 per character" counts from Tidus (0) to Mindy (17),
in the order of `edit::CHARACTERS`. Numbers are little-endian, and "694.3" means bit 3 of byte 694.

| Bytes | What |
|-------|------|
| 5-11 | copy of party slots 1-7 (7 is written as 8; 6 as 7 while Rikku wears the wetsuit, bit 273.0) |
| 12 | text language |
| 16-19 | copy of the game time |
| 26-27, 25844-25845 | the CRC, stored twice |
| 32-47 | the editor stamp's text |
| 108-135 | affection, 4 bytes for each of the seven party members (the 4-byte step is inferred from real saves: the Java code for this field is missing) |
| 248, 250-251 | spawn point, room |
| 252-255 | game time in seconds |
| 556-4651 | story and side quest flags (`misc_flags`); story progress is 3116-3117 |
| 895, 896 | music and movie spheres owned in the Luca Sphere Theater, at most 71 and 50; copies at 906 and 907. Both unlock in a fixed order |
| 3212 | number of Al Bhed primers held |
| 8748-10467 | sphere grid nodes, 2 bytes each: type, then one activation bit per party member |
| 11308-12188 | sphere grid links, one byte each; a character's bit is set once they have walked along the link |
| 12588-12601 | node each party member stands on, 2 bytes each |
| 15692-15695 | the Config menu and the grid, one number: bit 0 stereo, 1 cursor memory, 4 vibration, 5 speaker names, 6 map, 9 subtitles, 10 help; 14 Standard grid, 15 Expert, neither Original |
| 15856, 15860 | Rikku's successful steals, gil spent on bribes (4 bytes each) |
| 16972-17075 | captured monsters by the arena's own number, at most 10 (`monsters::ARENA`); 43 has no fiend |
| 15700-15703, 15752-15755 | battles fought, gil |
| 15768-15785 | party order, 18 slots, 0xFF = nobody |
| 15788-15793, 15801-15805, 15811 | overdrives and their commands, one bit each for the whole save (`flags::OVERDRIVES`; whose is whose is in `overdrives`) |
| 16140-16363 | inventory item codes, 2 bytes each: index, then 0x20 |
| 16384 | the editor stamp's marker |
| 16652-16763 | inventory quantities |
| 17612-17618 | key items, one bit each |
| 17628-22027 | equipment, 200 records of 22 bytes (below) |
| 25484-25843 | names, 20 bytes per character |

Per character, + 148 each:

| Bytes | What |
|-------|------|
| 22032, 22036 | base HP, base MP (4 bytes each); for an aeon the Aeon's Soul bonus, as in the next line |
| 22040-22047 | Strength, Defense, Magic, Magic Defense, Agility, Luck, Evasion, Accuracy |
| 22052 | AP (4 bytes) |
| 22056, 22060 | current HP, current MP (4 bytes each) |
| 22064, 22068 | most HP, most MP: base plus nodes, raised by armor (4 bytes each) |
| 22072 | activation: 17 enabled, 16 disabled, 0 inactivated |
| 22073, 22074 | record number of the worn weapon and armor, 255 = none |
| 22075-22082 | Strength to Accuracy again, as totals the game last worked out |
| 22083 | poison damage % |
| 22084-22086 | overdrive mode, gauge, gauge maximum (100, aeons 20 in every save; editable with Advanced Override. Tested in the Steam version: 50, 200 and an aeon's 100 stay after loading, a battle and saving. In battle, Tidus's overdrive was ready at 50 / 50 and Valefor's bar was low at 20 / 100. Yuna's was ready at 100 / 200, so anything over 100 seems to count as 100) |
| 22087, 22088 | sphere levels unspent, spent |
| 22090-22101 | abilities, one bit each; 85 of them mirror the sphere grid (see Abilities and the sphere grid) |
| 22048 | AP earned in total (4 bytes) |
| 22102-22104 | effects of the worn gear, one bit each (see Confirmed findings) |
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
| +3 | kind of item, never written; anything but 0 counts as in use (values under Confirmed findings) |
| +4 | character it belongs to |
| +5 | 0 weapon, 1 armor |
| +6 | who wears it, 0xFF = nobody |
| +7 | unknown, never written; 0 on every item in every save checked |
| +8 to +10 | damage formula, attack power, critical hit %: 1, 16 and 3 on nearly all party gear, armor too. Celestial weapons have another formula. Bombs, Grenade and Puroboros drop gear with attack 18, the Monster Arena's creations and the Dark Aeons with critical 6, Penance with 10 (monster data in FFX-RNG-tracker). All shop and starting gear is 16 and 3; there is no table for chests, but none in the saves checked differ |
| +11 | auto-ability capacity |
| +12, +13 | appearance |
| +14 to +21 | four auto-abilities, 2 bytes each |

Every other single field is in `misc::GROUPS`, `misc_flags` and `flags`.

### Confirmed findings

Only what is certain: checked against every save we have that the game wrote (the 110 developer saves and 8 Steam saves), or seen
in the Steam version. Guesses and facts known only from guides stay out of this list.

**Stats and worn gear.**

* The game works the totals out again after an edit, so only base stats and nodes have to be right. Strength to Accuracy at
  22075 are base plus activated nodes. Strength +% and the like on worn gear are *not* in them, while HP +% and MP +%
  are in the maximums at 22064 and 22068. In the game, a Strength +1 node set in the editor raised Tidus's Strength by 1.
* Two HP +% on one armor add up. Wakka with base HP 60000, 19400 from nodes and HP +10%, HP +5% and Break HP Limit armor has 91310 HP in
  the game, which is 79400 × 1.15. One after the other would give 91707.
* With Break MP Limit armor the game shows up to 9999 MP (seen on Wakka).
* The base stats of all 18 characters (22032 to 22047) are the same in all 110 developer saves, so playing doesn't change them. Only Aeon's
  Soul does, for an aeon.
* 22102 to 22104 hold the effects of worn gear. A bit is on exactly when the weapon or armor worn has the ability:

  | Byte (+ 148 per character) | Bits |
  |---|---|
  | 22102 | 0 Sensor, 1 First Strike, 2 Initiative, 3 Counterattack, 4 Evade & Counter, 5 Magic Counter |
  | 22103 | 3 Auto-Med, 4 Auto-Phoenix, 5 Piercing |
  | 22104 | 1 Triple Overdrive, 5 Triple AP |

  22103.7 and 22104.4 are One MP Cost and Double AP. Every item with one had the other too, so which is which isn't known.

**Rules, and what not to rely on.**

* A monster that was defeated (17548) was also met (17484).
* An overdrive mode is learned exactly when its counter is 0.
* An empty inventory slot is 0x00FF with quantity 0. No item has quantity 0, more than 99, or a second line.
* Lock nodes and empty nodes have no activation bits, unless an editor set them.
* An item's place in the equipment list means nothing. The game moves items to other records (Tidus's Brotherhood was in 34, 1 and 2) and
  updates 22073 and 22074 with them. To find an item again, compare its contents.
* Capacity can be lower than the number of abilities: developer save 64 has an armor with four abilities and capacity 3.
* Yojimbo's compatibility (15844) is 128 until he is hired.

**Equipment, byte +3.**

| Value | Item |
|---|---|
| 0 | everything not listed here |
| 2 | gear the characters other than Tidus start with |
| 3, 7 | armor, weapon of Seymour, the aeons and the Magus Sisters |
| 4 | celestial weapon |
| 11, 9, 8 | Brotherhood: 11 up to developer save 9, 9 from save 10 (story 214), 8 from save 51 (story 1300), where it also has its four abilities |

**Celestial weapons.** They are ordinary records with name index 0 (`00 50`), +3 = 4, attack 16, critical 3 and capacity 4. The formula is
17 (High HP) for Tidus, Kimahri, Wakka and Rikku, 18 (High MP) for Yuna and Lulu, and 19 (Low HP) for Auron. The looks are 0x4007 Tidus,
0x4010 Yuna, 0x4019 Auron, 0x4024 Kimahri, 0x402E Wakka, 0x4038 Lulu and 0x4041 Rikku.

| Stage | Abilities | Switches |
|---|---|---|
| found (seen for Tidus) | No AP | 3193, in another order |
| crest used | No AP, Double Overdrive | 3244 |
| crest and sigil used | Tidus: Evade & Counter, Magic Counter, Triple Overdrive, Break Damage Limit. Yuna: One MP Cost, Double AP, Triple Overdrive, Break Damage Limit | 3245 |

The last stage was seen for Tidus and Yuna only. `misc::CELESTIAL_WEAPONS` has the bits that are proven for a character.

**Seen in the Steam version.**

* A look that isn't party gear can hang a battle. Tidus's sword with the Knight Sword look (0x5062) did after the enemy was dead. The
  same sword with a Longsword look didn't, so its abilities, Deathstrike included, weren't the cause. `equipment::risky_look` marks these looks.
* "Equipped on" works: a weapon changed in the editor is the one worn in the game.
* Aeon's Soul works if only its key item bit (17615.7) is set. Its second switch, 3264.1, isn't needed and stayed 0 after using it.
* A PS2 developer save (106) exported to Steam loads, and a boss fight and saving work. With byte 12 at 0 (Japanese) and the game
  in English, the game says that the names will be reset.
* The game keeps the editor's 0xFE at 16384 when it saves, and replaces the text at 32 with its own. So 0xFE means that an editor
  wrote the save at some point, not that it wrote it last.

### Unmapped values

`ffx_core::unmapped` lists the values no other part of the editor covers; Misc / Flags › Advanced › Unmapped values
shows them (`ffx-gui/src/unmapped_view.rs`). It takes four clicks and accepting a note to reach one, on purpose.

* The list is worked out, not written down: `changes::mapped_bits` runs the comparison behind the unsaved changes and
  notes every bit it looks at. All the rest is unmapped, except `MANAGED`: checksums, editor stamp, language, and
  spare bits in lists the editor covers. So a new field in `changes.rs` leaves the list by itself. If it
  covers a whole entry of `NAMED`, delete that entry; a test says so.
* `NAMED` and `PER_CHARACTER` hold what someone has an idea about. "Partly understood" means that FFXDataParser names
  it without a question mark, or that real saves show it. "Guess" covers its names with a question mark and
  everything inferred here, such as how far a list goes. Everything else is "Unknown", one row for each byte. For bytes
  a chapter skip writes, the note says at which chapter they first change.
* If the editor covers some bits of a value, only the other bits can be changed there, and `Value::write` keeps the rest.
* A bit or value becomes a normal field only if several saves and another source agree on it. If there is one source, it stays
  here and its note says "probably". So some lists are split: `misc::JECHT_SPHERES` has four places and the note on
  3260 has the others.
* None of the values has been edited and then tested in the game.

How the values in `monsters.rs`, the last lists in `misc.rs` and the notes here were found:

* Comparing 110 saves made by the developers in story order, and later Steam saves. When a value first changes, the room and
  the other changes show what it belongs to. Those saves are not in the repository.
* What the game's code does with a value: [Fahrenheit](https://github.com/fahrenheit-crew/fahrenheit) and
  [ffx-rust](https://github.com/finalpantasy/ffx-rust) for the settings, counters, airship places and Jecht's
  Spheres, [ffx-atel-sharp](https://github.com/yutamago/ffx-atel-sharp) for what scripts do with the prizes,
  the save sphere tips and the last save sphere. Only facts were used, no code.
* Captured monsters are not in the order of the monster files. The number is in the monster data at +0x78
  (FFX-RNG-tracker). Met and defeated (17484, 17548) do go by file number.
* 22120 used to be listed as "times knocked out". That is 22116. 22120 goes up when the overdrive gauge fills, not when the
  overdrive is used: the first developer save has 1 there and 0 in Tidus's Overdrive Count (15852).

### Opening a file

This port added checks for files that only look right by size; they are not taken from the Java
source. `detect::open` refuses a file, whatever its checksum, if less than half of its item codes and less than half of
its auto-ability codes are in the tables. Real saves have 100% of both, random data under 1%. If the contents make
sense but the checksum doesn't match (a PS2 save may also have no checksum, both fields zero), the app asks before
opening it ("Open anyway" / "Cancel"), and the command-line tool refuses to write it unless you pass `--force`.

Detection order: file size, then the embedded CRC (tells Steam from Switch), then the file
name (tells PS3 from Vita), then an "is it still encrypted" check for PlayStation saves.
If neither checksum of a 26,880-byte file fits, what surrounds the save and where its items and equipment are decide
between Steam and Switch. If they can't, pass `--from steam` or `--from switch`.

### CRC

CRC-16/CCITT (poly 0x1021, init 0xFFFF, final XOR 0xFFFF) over bytes 64..=25847, MSB-first, with
a table whose entry 255 is 0 (a quirk of the game itself). Verified against two real Steam saves
(tests/fixtures) and cross-checked against the CRC16 routine in MemorySumChecker's msc4.dll.

PS2-size saves (25,848 bytes) can carry the same checksum. 110 developer saves that Square Enix
ships inside the HD Remaster (`ffx_data/gamedata/ps3data/savesforviewer`, PS2 size, International
Expert grid) all have a valid one, including the entry 255 quirk. The Java editor clears both fields
when it writes a PS2 save. This port differs: if the opened file had a checksum, a fresh one is
written, also when converting to PS2 (`Container::writes_crc`); a PS2 save without one stays
without. Whether the PS2 game checks it is not known.

Note: because entry 255 is 0, the game's checksum is weaker than a standard CRC-16. In a test on a
real save about 0.6% of random single-byte changes left it unchanged (about 3.75% in bytes
64-4000, where a standard CRC would catch every one). `verify` therefore confirms a save is
consistent, not that it is uncorrupted.

### Verification status

| Platform | Status |
|----------|--------|
| Steam    | verified: two real saves, CRC reproduced, layout confirmed |
| PS2      | verified: size, layout and CRC match the 110 developer saves above; no export has been tested on a PS2 |
| Switch, Vita, PS3, and the PSU wrapper | unverified, carried over from the Java editor / converter script |
| PS4      | source only; decrypted size unknown |

`info` and `export` print a note whenever an unverified platform is involved. If you have a real
save from one of them, sharing it would let that layout be verified.

**Caveat: Switch, Vita and PS3 saves have not been validated in this rebuild.** Only Steam saves
have been tested end to end. The other layouts should work, because at heart this is a binary
offset editor: it reads and writes the same offsets inside the 25,848-byte save buffer on every
platform, and only the wrapper (file size, where the buffer starts, whether a CRC is stored, and
PlayStation encryption) differs. Those wrappers are carried over from the Java editor and the
converter script and have not been checked against real files. Keep a backup before editing or
exporting one of them.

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
another one is picked. The 110 developer saves in the HD Remaster hold 0 (Japanese) in byte 12 next to
English names, and so does a North American PS2 save. So for a PS2 save with 0 there, `language::detected` says English if someone
has the English default name and nobody the Japanese one, and an export is in English unless another language is picked. Writing a PS2 save never changes
these bytes. The PS2 region isn't in the save itself: it is in the name of the memory card folder.

### Chapter skip

`ffx_core::chapter` works from `ffx-core/src/chapters.txt`, a table that lists what changes from one of
110 story points to the next. The editor never opens the game's files: a player's copy could be modded.

The table comes from 110 developer saves in the Steam version's `FFX_Data.vbf`
(`ffx_data/gamedata/ps3data/savesforviewer/`, `1` to `110`, PS2 size, valid checksums, story 42 to 3210).
To make it again: `cargo run -p ffx-core --example chapter_table -- <FFX_Data.vbf> > chapters.txt`, then
move the file to `ffx-core/src/`. The saves themselves are Square Enix's data: never commit them or saves
built from them. Only that example needs `miniz_oxide`.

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
| 556-4651 | story progress (3116), story, area, chest and side quest flags |
| 4652-7211 | blitzball; kept if both saves are at story 610 or later |
| 15768-15787 | party order |
| 22072 + 148 per character | who has joined |
| 25604, 25704 | Rikku's and Shiva's names, see below |

15696-15699 and 17612-17627 (primers, key items) are the bits of both saves combined. Everything else
stays, including affection (108-219) and play time (252-255). Story rewards that change equipment or
items, such as the upgrades to Tidus's Brotherhood, are not added.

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

A kind never goes past 99 or onto a second line; `over_limit` says that more was needed. With two
lines of one kind, 30 and 99 Power Spheres for example, the game's item menu lists both, its sphere grid
shows 30 for each, and auto sort keeps the 99 and deletes the other.

#### Omega Ruins

Number 111 isn't in the table. `chapter::omega_ruins` makes it from point 105 (airship, story 2970), whose list of
destinations already has the ruins (3265 bit 2), and the values in `OMEGA_RUINS`: room 258,
entrance 2, map 590 and what else changed on arrival. They come from comparing a save at point 105 with one the game
wrote after flying there from it. What the walk and a battle had changed is left out: position (220-233), affection, explored map,
battles, gil, AP and fiends met. The meaning of 76, 82, 244, 246, 268, 1166, 3136 and 3471-3477 isn't known.

Its story progress is lower than that of 106 to 110, so `Chapter::bonus` marks it, and `closest` only picks it for a
save in the ruins (rooms 258 and 271).

The goal is that of point 110 raised to 850 battles, a number chosen for this stop. `Goal::with_battles` multiplies
level, gil, items and Key Spheres by 850/692 and rounds down, so level 119 becomes 146. Items stop at 99. The aeons gain
nothing from the battles themselves, because their growth ends at 600, only from Yuna's stats. The time shown, 70 hours,
is chosen too. Equipment isn't part of Auto-build.

#### Supplies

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

#### New Game+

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

#### A new save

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

#### Auto-build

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
  unspent (22087), and the abilities that go with the nodes. In the app all of it waits in `sphere_window::Pending`
  until the save.
* **HP and MP.** Everyone who gets new nodes also has current HP and MP filled up (`stat_caps::fill`). The game
  works out the maximum again when it loads a save, but leaves the current values. They include the armor bonus:
  (base + nodes) × (100 + HP +%) / 100, rounded down, as the game's own saves show for +5%, +10% and +20% HP and
  +10% MP. `stat_caps::maximum` matches the maximum stored in the 110 developer saves and `ffx_012` for all
  seven characters. Two HP +% on one armor add up
  (see Confirmed findings), and the port does the same for MP. These values go into the open save right
  away, as with Max Stats, and Discard puts the old ones back.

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

The room and flag research is based on yutamago/ffx-atel-sharp (MIT), Karifean/FFXDataParser (MIT)
and finalpantasy/ffx-rust (MIT or Apache-2.0).

### Java stamp (platform marker)

Both `export` and edits (`set`, `bit`, `setname`) follow the original Java editor's save rules:
byte 16,384 is set to 0xFE, the 16 bytes at offset 32 get the editor's description text, then the CRC is
stored for layouts that carry one. Byte 16,384 is inside the checksummed range, so the stamp changes
the CRC.

On every save the editor sets byte 16,384 to 0xFE and overwrites the 16 bytes at offset 32. Real
Steam saves have 0xFF and other data there. This stamp is kept exactly as the Java editor writes
it: it is understood to be the Java editor's platform-differentiation flag, a check value that
tells the Switch, PS2, PS3 and other layouts apart, so it is not "cleaned up" in this rebuild. Its
exact meaning on each platform is inferred from the Java code, not confirmed on real saves.

The 16 bytes at offset 32 turned out to be text, not a check value: decoded with the game's text
encoding, the Java block reads "Edited by FFXED" (zero terminated), and nothing in the Java editor
or this port reads it back. In reference to Java source, the port wrote "Edited by FFXSE" there
instead (same length, so the terminator and the 16-byte block are unchanged in size). The 0xFE
marker at 16,384 was kept exactly as Java wrote it.

### Desktop app: fields and write rules

Four tabs under a top bar (drag a save onto the window to open it; Ctrl+S saves). The bar's first row
has the files at the left (Open, New, Save, Save As, Export), and at the right Undo and Redo, then Revert, then Help and About. Each group is set
apart so that a click can't land on the wrong one (`history_tests` checks the gaps). The second is the
open save: name, platform, state, Details, play time and language. The third is the tabs, with the editors
that open their own window (Sphere Grid, Blitzball, Chapter Skip) at the right. Hover any control to see the exact offset and size it writes.

* **Characters**: name (up to 16 characters, one byte each, in a fixed 20-byte slot from 25484; a rename also clears the slot's "default name" mark, see Save language; the list always shows the original name, with a renamed character's save name beside it), activation, overdrive mode,
  current HP and MP, overdrive gauge, base stats, sphere levels, AP, kills, poison %, affection (grouped as in `edit::STAT_GROUPS`), the 85
  abilities of the sphere grid, the overdrive modes the character can learn with their counters (times left until learned, falling to 0; see `edit::listed_overdrive_modes`), and the 18-slot party order.
  In the 110 developer saves and 28 other saves, a main character is in the party order exactly when their activation is 17 (enabled). Nobody is
  in it twice, it is never empty, and Seymour and the aeons are never in it. So a filled slot offers the enabled main characters who aren't in another slot. An empty one offers whoever of the main characters and Seymour isn't in the party, and enables them.
  Slots 1 to 3 are always filled from the front, while later slots can be empty between members (slot 4 often is). So slot 1 doesn't offer Nobody,
  and a gap in the first three gets a gray warning. One function writes the order: `actions::set_party`. It enables who comes in, turns off
  who leaves and refuses an empty party. The slots, the swap buttons, Activation (Seymour's too), Set Activation, Only Tidus In Party and the fix for someone who is in it twice
  only work out the new order for it, and `history_stress::only_set_party_writes_the_party_order` checks that nothing else writes it. A chapter skip and New Game+
  give it the chapter's order, and then copy what the order doesn't say from the same save of the game: who is disabled rather than inactivated, which aeons have joined, and the load screen's party. Who leaves gets 0 (inactivated): in the real saves, 200 of the 212 main characters outside the party have 0 and
  12 have 16 (disabled), and those who left the party for a while mostly have 0 too.
  Seymour gets 16, as in every developer save after his time in the party. The aeons keep theirs.
  The strip shows `edit::party_slots_shown` slots, the last one empty to add someone, or all 18 with Override.
  Picking someone who is in another slot swaps the two (`actions::pick_for_party_slot`), which changes no activation.
  An aeon in the party is at the user's own risk. In a test with Bahamut enabled in slot 1, he appeared and attacked in a random battle, but
  seemed to get no turn after his first. A scripted story battle set its own party instead: saves before and after it (story 311 and 315) have him in slot 1, and
  then nowhere in the order, though still enabled. The Magus Sisters have not been tested.
  The party can also come back after such a battle: in a test at Baaj Temple (story 42 to 48), Kimahri was enabled in slot 2 before and
  after the fights, but his own battle count (22108) stayed at 0 while Tidus's went from 0 to 2. Those fights are underwater, where
  Kimahri can't fight, which may be why.
  Each character's overdrives are on a card of their own, with the same bits as the list under Misc / Flags. In all 110 developer
  saves and 39 players' and test saves, these are on from story 42 on, also for those who haven't joined: the commands, Spiral Cut, Grand Summon,
  Dragon Fang, Jump, Element Reels, the four basic Furies, Mix, Requiem, and every aeon's overdrive but Energy Blast.
  Lulu's 19 Furies (bits in 15791 to 15793) go with the Black Magic spell of the same name, so the app only shows them. `edit::set_character_flag`, which every
  ability change goes through, does the same to the Fury (`overdrives::follow_spell`). Opening a save turns on the Fury of a spell she
  knows (`overdrives::sync`), as the game does. One without its spell is left on, with a gray warning. If she knows no Black Magic, Fire Fury stays.
  Energy Blast is optional: off at first, on from the tenth developer save (story 214) and off in the later test save (story 583).
  So a command, and the last overdrive someone has, can't be unticked (`overdrives::must_stay`).
  Yojimbo has no overdrive in the list. His card has `misc::YOJIMBO` instead: compatibility (15844) and its mode (15848). The mode
  is stored as 2 in every save checked, also before he is hired, so it isn't confirmed which answer to him each number stands for.
  The stored stats don't include the sphere grid: the game adds the activated stat nodes (verified
  in the later test save, where base HP plus HP nodes, times the HP +5% armor, gave current HP).
  In reference to Java source, which had no such check, the port added `ffx_core::stat_caps`: a
  yellow warning triangle appeared next to a stat whose base plus activated nodes went over 255
  (Strength..Accuracy), 9999 HP / 999 MP, or 99999 HP / 9999 MP with Break HP/MP Limit armor
  equipped. The value itself was never changed. The triangle is gray where only the armor is missing.
  A small gray one marks a base stat above `stat_caps::over_base_max`: the limit less every node of the stat on
  the save's grid, activated or not (83 for Strength in the later test save). There is none if the nodes reach the
  limit on their own. No stat is marked while the base is at most its starting value (`stat_caps::start_base`): a real PS2 save
  with every node active has sums from 257 to 292, stored as 255. Base HP and MP of Tidus to Rikku go by `stat_caps::over_now` instead:
  base plus activated nodes, times the armor's HP +% / MP +%, against the limit for the armor they wear. It is the
  calculation of `stat_caps::maximum` without the cut-off. `highest` is the largest base that stays within the limit. Fix
  resets the base to `START_HP_MP` without touching the nodes. The nodes can pass the limit on their own, so a base at or below its
  starting value is never flagged. A higher one, as after Max Stats, gets a line without Fix (`OverNow::needs_armor`): only
  Break armor is missing. With that armor on, a base up to what Max Stats sets is not flagged, whatever HP +% is worn too.
  The Stats card shows sphere grid + base = total for Tidus to Seymour (`stat_caps::total`). The field is the base. HP and MP include the
  armor they wear, which the hover text spells out.
  An aeon's base stats are only the bonus from Aeon's Soul (`ffx_core::aeon`). One use on Valefor
  took 22040 from 0 to 1 and the total at 22075 from 18 to 19. All ten bonuses were then edited on Valefor and checked in the
  game, which adds each one and works the totals out again when it loads the save.
  `aeon::OwnStats` works out the part before the bonus as the game does, from Yuna's stats and the number of battles. The tables are
  from JungleJim's Aeon Stats FAQ. They match all ten aeons in every real save checked (21, 29, 420 and 678 battles) and the
  game's status screens for Valefor and Bahamut with a much stronger Yuna. Luck is simply Yuna's. Two things are not confirmed: the
  17 battle rows other than 0, 420 and 600, that Yuna's HP over 9999 and MP over 999 add nothing (both from the FAQ alone).
  HP +% on Yuna's armor doesn't count: a PS2 save after 1,245 battles, where she wears HP +45%, stores all 90 stats (without Luck) for
  her 8,875 HP without it. The other saves come out the same either way. MP +% is left out too, but no save shows it.
  The tab shows base + bonus = total and follows unsaved edits and pending nodes of Yuna's. An edit writes the bonus and the
  stored total, as the game does. The field, Max Stats and Fix (`aeon::fix`) stop at the limit less the base, so no
  points are wasted. The game stops at the limit by itself: Bahamut's Strength of 129 + 200 showed as 255.
  So a bonus that is too high is only a gray warning, and there is none while the excess is less than one use (100 HP, 10 MP or 1 point):
  the last use that counts can go past the limit. An aeon's most HP and MP are base + bonus too, without
  nodes or armor and up to 99999 and 9999 (over 9999 HP was seen in the game, over 999 MP was not).
* **Warnings** (`ffx-gui/src/warnings.rs`): `list` collects what the tabs mark, plus duplicate item lines, the sphere
  grid's edition and `blitzball::problems`, from the save with the pending grid changes in it. `soft` entries are
  gray (nothing broken), the others yellow; the ⚠ button takes the worst color. Put anything seen to break
  the game in yellow and the rest in gray. Yellow also asks before the save is written (`save_check.rs`), so whatever writes the open save has to go through `App::request_write`, and its button is off while `App::save_locked`. `actions::fix_stat` is the Max Stats step for a single stat. If all nodes of the
  stat together pass the limit, it only lowers the base, and if the activated ones do, there is no Fix.
  `stat_caps::too_high` decides what a base stat gets, for the list and the Characters tab alike. Seymour never gets anything: he
  only visits the party. Saving corrects none of it: HP, MP, overdrive gauges and overdrives are only changed by their Fix.
* **Equipment**: the Java equipment list (200 fixed 22-byte records from 17628, in the Java order:
  slots 1-178, then Seymour, aeon and Magus Sisters gear). Owner, type, name, appearance, equipped
  on, damage formula, attack, critical, auto-ability capacity and four auto-abilities, plus Copy and
  Paste of a whole record. Bytes +3 and +7 are never written, as in Java. Worn gear is stored
  twice: on the item (+6, a character) and in the character's block (22073 weapon, 22074 armor,
  + 148 per character: a record index, 255 = none). The two agree for all 18 characters in the
  real saves. In reference to Java source, which wrote only +6, the port writes both and takes off
  the item worn before. It refuses to leave a character without a weapon, or to switch a worn item
  between weapon and armor. In reference to Java source, which offered all 18 characters, the port
  equips an item only on its owner or nobody: every worn item in the real saves has the same
  character in +4 and +6. Giving worn armor to another character takes it off, a worn weapon
  refuses, and Paste onto worn gear keeps its owner. A mismatch already in a save is shown as it is.
  Capacity (+11, offset
  17639) is a stored byte, not derived from the abilities. In reference to Java source, which let
  it be set below the abilities, the port kept it at least the number of filled ability slots:
  setting an ability raised it, and lowering it stopped at the filled count. A file loaded with
  fewer slots than abilities was shown as it was, with a warning, until edited.
  The Java editor offered all 125 auto-abilities on every item. In reference to Java source, the
  port split them by item type (`ffx_core::ability_types`, generated from monster drop pools and
  equipment naming rules; see THIRD_PARTY_NOTICES). The ability lists showed only the item's type
  unless "Show all abilities" was ticked. A stored ability that didn't fit got a gray warning
  triangle and was never changed. No Encounters fits both types, and so does
  Magic Counter, because one shop sells a shield with it; No AP and Aeon Immunities, and all
  gear of Seymour, the aeons and the Magus Sisters, were never flagged.
  The lists leave out what the item's other slots hold. A save with the same ability twice on one item gets
  a gray warning with a Fix that empties the later slot. Two strengths of one bonus (Strength +5% and +10%)
  are not a repeat: the game makes such items itself.
* **Items**: all 112 inventory slots by position, used or not (item code at 16140, quantity at
  16652), and the key items. The lists to pick an item from are sorted by type (`item_groups`). The slots
  are in two columns (one if there isn't room), in the order of the game's item menu: odd slots on the left, even ones on the right. A screenshot of the menu
  matches the slots of the save it came from.
  An item goes on one line only: `edit::set_slot_item` refuses a second.
  In the game, the sphere grid shows the wrong count for a second line and Sort deletes it. Saves
  that already have duplicates open unchanged, with a warning and a button to combine them.
* **Misc / Flags** (`ffx-gui/src/misc_tab.rs`): gil, battles and play time in a row at the top, then one of eight pages (`Page`) of
  cards, picked on the left: side quests, bosses, Monster Arena, minigames, story and airship, battle commands, records and settings, advanced.
  The cards show the groups in `misc.rs`. An action's button is on the card it changes. Yojimbo's fields are only on his page of the Characters tab.
  Gil and battles take up to 99,999,999 when typed. A save with more, up to 999,999,999, keeps it, also when it is cloned (`Field::highest`).

Rules the GUI follows so it only ever writes what you changed:

* Drawing a tab never writes anything. If a stored value is above the editor's limit for that
  field, it is shown in amber and left as it is until you change it; it is never clamped just by
  being drawn.
* Fields are read in the format the game stores them in. "Gil donated to O'aka" is a 32-bit float
  (700 is stored as `00 00 2F 44`). The Java source switches that one field to float mode
  (`NumericInputField`). An early version of this port read it as an integer, which showed an
  impossible 1,176,257,536, and was corrected to match the Java source.
* Codes that aren't in a table show as `Unknown (xx yy)` and are kept.
* Java checkboxes that drive several bits write all of them together. If those bits disagree in the
  save, the box shows a mixed state.
* Java checkboxes write only when their state really changes, and run the same side effects as
  `ConditionalCheckboxPanel` (the mirrors share bit 3271.1, Rusty Sword updates 694.3/698.3,
  Dark Ifrit and Dark Magus Sisters clear their whole byte, Geosgaeno and Catcher Chocobo write a
  second bit). Those boxes carry a `+` marker, and "Checkboxes with side effects" below has the exact bits. Equipment
  "Slot Occupied" is locked unless the item is unequipped and byte +3 is 0, as in Java.
* Some Java buttons also changed summary bytes every time their dialog was applied. Here
  `actions::sync_copies` runs whenever a file is written, whatever changed the originals: it counts the Al Bhed Primers into byte 3212, and copies the
  game time to bytes 16-19 and the gil, which Java forgot, to 20-23. All three match both real saves. Party
  edits refresh bytes 5-11, and Misc edits the wetsuit there. The party rule writes all seven slots, though the early
  real save shows the game filling only the first three.

### Checkboxes with side effects

| Checkbox | Also writes |
|----------|-------------|
| Cloudy Mirror | ticked: sets 3271.1; unticked: clears it unless the Celestial Mirror is held |
| Celestial Mirror | ticked: sets 3271.1 and 710.2 to 710.4; unticked: clears 3271.1 unless the Cloudy Mirror is held |
| Rusty Sword | ticked: sets 698.3, clears 694.3; unticked: both copy 3193.3 |
| Geosgaeno Defeated | the same value to 961.0 |
| Catcher Chocobo Complete | the same value to 741.0 |
| Dark Ifrit Defeated | ticked: clears the rest of byte 3274 |
| Dark Magus Sisters Defeated | unticked: clears all of byte 3280 |

### Bulk actions: what each writes

* Characters › More, with the all-character versions in Party Order › All Characters: Get All Abilities, Remove All Abilities (both with the character's
  sphere grid ability nodes; in Java only Remove did that), Get All Overdrive Modes, and the all-character versions plus
  Max All Stats, Only Tidus In Party and Set Activation: Enabled / Disabled /
  Inactivated write 17 / 16 / 0 at 22072 + 148 x k for all 18 characters, as Java's
  ComboActionButtonPanel "Set Activation" does. Unlike Java, the party order follows, and turning everyone off leaves the
  first main character in the party enabled. Max Stats sets the fields Java
  does (also current HP/MP, sphere levels 99/101, a full overdrive gauge where Java wrote 255, kills 10000 and AP 0), but for Tidus
  to Rikku it also activates every stat node and takes what the nodes add off the base stats, so base
  plus nodes is 99999 HP, 9999 MP and 255. Current HP and MP get the real maximum (`stat_caps::fill`),
  where Java wrote 99999 and 9999. Java wrote those limits as the base stats. Aeons get the highest bonus instead (`aeon::max_bonuses`). A base stat is
  at least 1 (HP and MP: `stat_caps::start_base`), for grids whose nodes pass the limit on their own. In the GUI the nodes wait as pending
  grid changes while the stats go into the open save, and `Pending` keeps the old base and current
  HP/MP and base stats, so Discard puts those back with the nodes.
  Get All Abilities and Remove All Abilities set and clear the 85 abilities of the sphere grid, and node
  types 42-126 on the grid. In reference to Java source, which also set Item, Shield and Boost and
  cleared Defend, the port leaves the ten fixed abilities as saved. Get All Overdrive Modes sets the 17
  modes from Stoic to Loner (22164 and 22165 to 0xFF, 22166.0) and their counters to 0, for Tidus through Seymour only: Java
  also gave them to the aeons, which can't use them. Only Tidus In Party writes the party order as
  Tidus then 0xFF, sets his activation to 17 and the other main characters' to 0, turns an enabled
  Seymour to 16, and refreshes bytes 5-11. Java's version emptied the order and left activation
  alone, but in the 110 developer saves a character is enabled exactly when they are in the order.
* Equipment: Copy, and Paste with Java's rules (the target keeps byte +3, +7 and its wearer; when in
  use it also keeps its type, and its owner when +3 is set). Added in the port: worn gear keeps its owner too, and where the
  character or type isn't the copied one's, the look and name move to ones that fit.
* Items: Get All Key Items (all but the Cloudy Mirror and the unused "-" entry; the Rusty Sword only
  if 694.3 is clear), Get 99 of Every Item (items 1-112 in order, 99 each; replaces the inventory,
  asks first), and the gentler "Set owned items to 99". Added in the port: Clear Inventory, which also
  asks; Sort by type (`edit::sort_by_type`), which moves the items to other slots, as the list always shows the slots in
  the game's order; and six bundles (`bundles`), two of them under Misc. Bundles go through `edit::add_items`, which calls the "Add item" row's `edit::add_item` for each item and changes nothing if one
  has no slot. `bundles::blocked` says when to gray out a bundle or one of its items.
  Add suggested missing items (`Chapter::missing_items`) gives the healing items and Key Spheres of the closest chapter,
  and spheres for the unspent levels, split by kind as in "Add levels and spheres". Not Fortune Spheres, gil, battles or levels. Auto-build and generated saves use it too.
* Misc / Flags, each on its card: capture all monsters, airship destinations, Luca theater spheres,
  lightning prizes, Bikanel and Omega resets, Dark Valefor fix, and get all overdrives (without the Furies of spells Lulu doesn't know, unlike Java).
* New Game+ is in the New menu. For what it writes, see Chapter Skip above.

The Java editor's number for each action, for finding it in the Java source:

| Action | Java |
|--------|------|
| Get All Abilities: one character, everyone | 1, 8 |
| Remove All Abilities | 10 |
| Get All Overdrive Modes: one character, everyone | 43, 42 |
| Max Stats: one character, everyone | 44, 7 |
| Only Tidus In Party (Java: Remove From Party) | 6 |
| Get All Key Items, Get 99 of Every Item | 0, 5 |
| Monster Arena: Capture all | 21 |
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

### Sphere grid: data and maps

The tab row ends with a "Sphere Grid" button named after the grid the save uses (byte 15693: bit 6
Standard, bit 7 Expert, neither Original). It opens the editor in its own window.

* Nodes: 2 bytes each from 8748 (type, then one activation bit per party member), positions where
  each character stands (7 u16 from 12588), links (881 bytes from 11308), and every sphere grid
  action from the Java editor: activate / deactivate (all nodes, by node type, links; for one
  character or everyone), Max Sphere Grid, maximise / minimise stat nodes, the five deletes, and
  Scramble.
* Reset All Nodes (not in Java): `Pending::reset` stages the types of a new game for the save's grid (`dat09`-`dat11`).
  Those are the types in the game's own first save (Standard, all 860). In a played Expert save the 18 that differ are
  opened locks and filled nodes. No activation bit changes, not even on nodes that become empty or a lock again
  (`sphere::change_types`), and what characters know follows their nodes as for any other change.
* Scramble (from ComboActionButtonPanel): "Scramble Stat Nodes" (types 2-38) or "Scramble Ability
  Nodes" (types 42-126) shuffles those types among the nodes that already hold them, over all 860
  slots. On the grid only node type bytes change; unlocks, links and positions stay, and the set of types is
  the same afterwards. Characters then know what landed on their unlocked nodes. Like Java, it uses a fresh random order each time.
* Lock nodes (types 39, 40, 0, 41, and the extra level-3 codes 127 and 0x81) are opened in the
  game by a Key Sphere, which removes the lock and leaves an empty node. Testing on a real save
  showed that setting a lock's activation bit leaves the lock in place. So, in reference to Java
  source, clicking a lock no longer toggles its activation bits: it stages a node type change to
  Empty (type 1), written on save. Any node that becomes empty also loses its activation bits.
  Checked against two Steam saves from before and after Tidus used a Lv. 1 Key Sphere on node 1
  (`ffx-core/tests/fixtures/keysphere_before` and `keysphere_after`): the node's type went from 39
  to 1 and its activation byte, set by hand, was unchanged. The game also used up one Lv. 1 Key Sphere
  (inventory quantity 2 to 1), and Tidus moved onto the node, which set his bit on link 0, moved
  his position from node 0 to 1, and spent a sphere level (5 to 4, levels used 0 to 1). The editor
  only does the node type change; moving and the item count stay separate edits.
  The before save's Tidus bit on node 1 was set by hand for that test; the game leaves empty
  nodes with no character bits. So a bit on an empty node can be cleared (never newly set), and
  "Clean empty nodes" stages clearing all of them. Link bits are not touched.
* All three grids are drawn by the app in one style: the same background, link lines and node
  icons, at the same node size. The icons follow the guides' colour code (red = Strength / Magic,
  blue = Defense / Magic Def., yellow = Agility / Accuracy / Evasion / Luck, green = HP / MP,
  pink = abilities, red-rimmed = locks, slate = empty), and every node shows its exact type from
  the save (St, Ma, Df, MD, Ag, Lk, Ev, Ac, H, M, lock level, ability diamond and name).
* The maps are the game's own grid layouts, so every bubble is a fixed save node ID: map node i is
  save node i (type at 8748 + 2 x i), with nothing to place by hand. The layouts are the game's
  `dat01`-`dat03.dat` node positions and links and `dat09`-`dat11.dat` default node contents, as
  published by [Grayfox96/FFX-Sphere-Grid-viewer](https://github.com/Grayfox96/FFX-Sphere-Grid-viewer) (MIT):
  * Original: 828 nodes, 848 links. Standard: 860 nodes, 881 links (the save's 881 link bytes).
    Expert: 805 nodes in use out of 828 slots, 834 links.
  * Curved links are drawn as arcs around the centre node the game names for them.
  * Checked against both real saves (Standard grid): their 860 node types match the Standard
    default contents table on 858 and 860 nodes, and each character's unlocked nodes sit together
    in that character's starting area.
  * Positions are scaled so the closest two nodes still have a gap of more than 4 px between their
    icons at zoom 1.
* Saved versus pending: a solid green ring is unlocked in the save; a
  dashed teal ring with "+" will unlock on save; a dashed red ring with "-" is unlocked in the save
  but will lock on save. The node list and the node editor's checkboxes use the same colours
  (pending locks are also struck through), and the legend is at the top. The bottom bar counts each kind on one
  line, cut off where the room ends. A click on it opens File details at the unsaved changes.
* Empty nodes (type 1): the game needs no unlock for them, though it still draws the bit as a glow.
  In reference to Java source, which toggled any node, the port stopped the map click, the node
  list switch and the node editor's checkboxes from changing an empty node's bits; the saved bits
  were still shown as they were. The bulk actions skipped them too: Java's Activate All and the
  category actions already only touched stat and ability nodes, and the port changed Deactivate All
  (one character and everyone) to leave empty nodes' bits as saved.
* Unlocking: pick a character at the top. Nodes they have unlocked are ringed, and small
  dots around a node show which other characters have it too (several characters can share a node,
  e.g. after a Friend Sphere). A click toggles the node for that character.
  The right-click menu and "Standing on node" move a character through `Pending::move_to`. Walking draws
  the way (`trails::walk`) up to the first closed lock, and is kept as a walk until the save is written, so
  opening the lock carries it on. Teleporting draws nothing and ends such a walk (see Known issues). Changes are staged in
  `sphere_window::Pending`, which belongs to the app, not the window: closing and reopening the grid
  window keeps them, and the main window's Sphere Grid button shows how many are waiting. "Save all"
  (or Ctrl+S) in the bar at the bottom is the window's only save button and runs the main window's
  Save. The Blitzball window has the same button (`widgets::SaveAll`). Every save path (Save, Save As, Save all, Ctrl+S, Export) first applies the staged grid
  changes and a character name still being typed (`App::commit_staged`), so nothing staged is left
  out of a write. It corrects nothing else. In the warnings menu, Fix for HP and MP runs `Pending::fix_hp_mp`: Tidus to Rikku and the aeons, if
  their activation isn't 0, get current HP and MP at the maximum. For the aeons that is worked out from Yuna (`aeon::OwnStats`). `edit::fix_gauges` corrects wrong overdrive gauges for all 18: the maximum to 100 (aeons 20), the gauge to at most that. `overdrives::fix` turns on a missing command, and the first overdrives of whoever has none. "Discard" drops the staged changes; Undo, Revert or opening another save does too.
  The node editor's checkboxes and the "Standing on node"
  numbers are staged the same way. Toggling never checks where the character stands or whether
  the node is reachable. Every row of the node list also has a switch.
* Picking a character at the top centres the map on the node they stand on (zooming in to at
  least 1x), rings that node in their colour and labels it "<name> is here". Every party member
  has a pin with their initial above their node.
* Map navigation: mouse wheel (or touchpad scroll / pinch) zooms toward the cursor, the + and -
  keys and buttons zoom too, left- or middle-drag pans, "Fit" shows the whole grid. Hovering any
  node shows its ID straight away. A press that moves less than 12 points (`CLICK_ROOM`) is a click however long it takes. Past that it is a pan and changes nothing.
  A right-click opens the menu (`node_menu`), on nodes only.

#### Abilities and the sphere grid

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
* In the app, abilities added or removed on the Characters tab are staged as pending grid changes, so the grid window
  shows them before a save. `sphere_window::Pending::stage` does that for any edit to the grid: it runs
  the edit on a copy and stages the node types, activations and positions that differ. `Pending::edit` also writes
  the rest of the change to the save, so an edit that can touch both (abilities, Max Stats, Auto-build, the fixes, Clone) needs nothing of its own for that. A node with a
  staged type has a dashed yellow ring.
* Several nodes with one ability (only on an edited grid): any active one counts. Learning activates the
  lowest-numbered node, forgetting turns off all of them.
* No node for the ability, or a character who isn't on the grid (Seymour, the aeons): the bit stands alone.
* Nodes and bits are paired by name. The numbers don't run in step: bits go Aim, Focus, Reflex and
  node types go Focus, Reflex, Aim.
* An ability that is on several nodes, on the wrong one or missing, compared with the game's own layout for that grid, gets a yellow warning.
  Its Fix (`abilities::put_back`) restores the nodes for everyone who knows the ability.
* Attack, Switch, Item, Weapon, Armor, Escape, Shield, Boost, Dismiss and Defend aren't on the grid and are the
  same for a given character in every save checked. They aren't shown and are never written.

#### Known issues

* **A walk stopped at a lock ends when the save is written.** Opening that lock after saving doesn't continue the trail.
  The save holds only links and where a character stands, so a stopped walk looks the same as a teleport, and drawing
  the rest would give a trail to someone who teleported. Decided not to fix. To get the trail, open the lock before
  saving, or walk the character there again from the near side of the lock.

#### Edition detection

This port added edition detection; it is not taken from the Java source. `info` and the app's
Details report the grid as evidence of which release wrote the save. The
Original grid only exists in the first PS2 release; Standard and Expert only in International and
HD. The 8 International-only ability nodes (Full Break, the 4 Extracts, Pilfer Gil, Nab Gil, Quick
Pockets) are counted too, and a save is flagged when the grid flag and the nodes disagree, or
when a non-PS2 save uses the Original grid.

### Not ported yet: Java source references

The Import dialog (26-28, 30, 40, 41, 45, 54, 58, 59). Its action 29, for blitzball players, is ported.

## Blitzball

`ffx_core::blitzball` ports the Java Blitzball dialog and ActionButtonPanel 3, 29 and 48 to 52. Offsets are
decimal, numbers are little-endian, `p` is a player (0 to 59) and `t` a team: 0 Goers, 1 Beasts, 2 Psyches,
3 Fangs, 4 Glories, 5 Aurochs.

"Real saves" below are the Steam fixtures and the points of the chapter table, which hold the blitzball
data of one whole playthrough: 11 different states and 660 player records, with one finished tournament
and no league.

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
| 5798 + t, 5804 + t | 1 | league games won, lost. Karifean/FFXDataParser has the same places | no, always 0 |
| 5810 | 1 | league round, 0 for round 1; 10 is "Reset to Round 1". Karifean/FFXDataParser has the same place | no, always 0 |
| 5855 | 1 | tournament status: 0 no data, 1 to 3 none, 4 to 6 new, 20 to 22 rounds 1 to 3 | 0 to 4 |
| 5958 | 14 x 1 | markers for won matches, see below | yes |
| 5973 | 1 | rank from total wins: 4, then 5 to 9 from 5, 15, 25, 35 and 40 wins | only 4 |
| 5974 + p | 1 | contract, games left; 255 is no limit (Tidus, and Wakka until late in the game) | yes |
| 6034 | 2 | total games won | yes |
| 6036 + 2p | 2 | experience, in total | yes |
| 6356 + 2p | 2 | league goals | no, always 0 |
| 6476 + 2p | 2 | tournament goals | yes |
| 6596 + 2p | 2 | salary per game | yes |
| 6716, 6718, 6720 | 2 | league prizes, 1st to 3rd | yes |
| 6722, 6724, 6726 | 2 | tournament prizes, 1st to 3rd | no, always 0 |
| 6728, 6730 | 2 | top scorer prizes, league and tournament | league only |
| 6732 + 4p, 6972 + 4p | 4 | Tech Finds, same bits as the techniques known. Karifean/FFXDataParser has the same place as "?BlitzballPlayerUncoveredTechs", question mark included. The meaning is taken from the prize called Tech Find | no, always 0 |

Not editable. The names are from Karifean/FFXDataParser, whose offsets are 64 lower:

| Offset | Meaning |
|--------|---------|
| 5132, 5196 | techniques being learned in the current match (marked uncertain there) |
| 5686 | experience to be added after the match |
| 5758, 5759 | score, Aurochs and opponent (2 and 1 in `ffx_012`) |
| 5777 | opponent |
| 5778 | league line-up, 6 teams; all 0 without a league |
| 5811 | teams of the current matches, in pairs |
| 5818 | mode: 0 league, 1 tournament, 2 exhibition, 3 tutorial, 4 team data, 5 cancel, 6 reset data |
| 5857, 5858, 6156 | goals of the match, their scorers and times |

**Prize codes:** 0 random, 1 to 100 items, 101 to 160 techniques (100 + technique), 187 to 189 Attack,
Status and Aurochs Reels. The item codes come from the Java list. Several share an item, and the editor adds
the code to the name of those. The Java list has a second set for the reels (287 to 289) and for "Tech Find"
(186, 286), and also holds formations, team names and blanks (65, 69, 85, 96, 161 to 185, 190 to 199). None
of these are confirmed as prizes, so the editor shows them if a save has them but doesn't offer them. The
reels at 187 to 189 match Fahrenheit's notes.

**Rules**, all of which hold in every real save:

* A player is on one team at most, a roster has no gaps, and the team size is its number of players.
* Free agents have no contract games left. Tidus always has 255, on the team or off. Wakka has 255 until his
  drops to 0 late in the playthrough, probably when he becomes a free agent on the airship. Opponents can be signed in the game once their contract runs out, so 0 is allowed on a
  team too.
* Slots open at levels 3, 7, 12, 20 and 30. The last three are from a guide.
* Tidus knows the Jecht Shot only if "Jecht Shot Challenge Success" (3176.0 and 1072.3) is on. The flag comes first, on the
  S.S. Winno, and the technique by story 583, in Luca. In a save where the challenge was failed both stay off. The flag
  is believed to only change what Yuna says afterwards, not whether the technique works. No save or game test confirms that
  yet. `jecht_shot_unearned` gives a gray warning.
* Equipped techniques are known. All but one are in open slots: Tidus starts with Sphere Shot in slot 1,
  which opens at level 3. So closing a slot leaves its technique in place (`open_slots`).

The editor keeps these when it edits (`sign`, `release`, `set_level`, `equip`), and `problems` lists the ones
a save already breaks. Java kept none of them. It also rewrote 5973 and, during a tournament, 5958 to 5971 on
every Apply; the port writes them only with the fields they follow from. A team keeping six players is the
editor's own rule.

**Tidus and Wakka:** guides say Tidus is the one player who can't be removed
([Final Fantasy Wiki](https://finalfantasy.fandom.com/wiki/Blitzball), [EIP](https://eip.gg/ffx-x2/guides/blitzball/)),
and that Wakka retires after the Luca tournament, can be signed again for 1 gil a game and is
[never signed by other teams](https://finalfantasy.fandom.com/wiki/Wakka_(Final_Fantasy_X_party_member)).
The saves agree: Wakka is off the roster in all but the Luca tournament, and Tidus is off it only there, while
Wakka plays in his place (`ffx_012`). So the editor never takes Tidus off the Aurochs, lets Wakka leave and
return, and keeps both away from other teams. A signed Wakka gets a normal contract if his was 0. That is a
guess, since no save has him signed after Luca.

**Markers:** 5958 to 5967 are 1 for, in order: 3 beat 2, 2 beat 3, 1 won its match, the winner of 2 and 3
beat 1, the winner of that match won the final; then the same five for 6, 5, 4. All ten match the finished
tournament. 5968 to 5971 are unexplained and are cleared only while a tournament is on, as in Java.

**Not known:** the experience for each level (seen: level 1 up to 4, 2 from 5 to 11, 3 from 12 to 20, 4 from
22 to 29, 5 from 31 to 33, 6 from 46 to 54, 7 from 56 to 64), whether the game recalculates levels from it,
and how the league's match-ups follow from the round. The editor leaves the match-ups alone and says so.

## README screenshots

`docs/screenshots/` holds the README pictures: the four tabs and the sphere grid window at
1280 x 800, and the Blitzball, Chapter Skip and Help windows, taken from a release build with the `ffx-core/tests/fixtures/ffx_012` test save open.
Retake them the same way when the UI changes.
