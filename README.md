# ffx-save-editor

Rust port of the FFXED save-editing core plus platform detection and cross-platform export.

    cargo test
    ffx-save-editor info    ffx_001                      # what is this file, and why?
    ffx-save-editor verify  ffx_001                      # CRC check
    ffx-save-editor export  ffx_001 --to switch          # writes ./ffx_XXX next to the input
    ffx-save-editor export  SAVES --to vita --from ps3

This port added a check for files that only look right by size; it is not taken from the Java
source. If the save data is blank, or its checksum doesn't match (for PS2, if the checksum fields aren't zero), the app asks before opening it ("Open
anyway" / "Cancel"), and the command-line tool refuses to write it unless you pass `--force`.

Detection order: file size, then the embedded CRC (tells Steam from Switch), then the file
name (tells PS3 from Vita), then an "is it still encrypted" check for PlayStation saves.
If a 26,880-byte file can't be verified, pass `--from steam` or `--from switch`.

## Where are my saves?

The Steam version keeps its saves in the Windows Documents folder, under
`SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster`. The game's settings file, `GameSetting.ini`, is
in the same place. The save files have no extension: `ffx_000`, `ffx_001`... for FFX and
`ffx2_...` for FFX-2. The editor reads only the FFX ones. The FFX saves are in the
`FINAL FANTASY X` subfolder (confirmed on a Linux / Proton install; Proton keeps the same
Documents layout as Windows).

| Setup | Folder |
|-------|--------|
| Windows | `%USERPROFILE%\Documents\SQUARE ENIX\FINAL FANTASY X&X-2 HD Remaster\FINAL FANTASY X` |
| Windows, Documents moved to OneDrive | `%USERPROFILE%\OneDrive\Documents\SQUARE ENIX\FINAL FANTASY X&X-2 HD Remaster\FINAL FANTASY X` |
| Linux / Steam Deck (Proton) | `~/.local/share/Steam/steamapps/compatdata/359870/pfx/drive_c/users/steamuser/Documents/SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster/FINAL FANTASY X` |
| Linux, Flatpak Steam | `~/.var/app/com.valvesoftware.Steam/data/Steam/steamapps/compatdata/359870/pfx/drive_c/users/steamuser/Documents/SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster/FINAL FANTASY X` |

Notes for Linux and Steam Deck:

* There is no native Linux build. Proton runs the Windows game inside its own Windows-style
  folder (a "prefix"), and `359870` is the game's Steam app ID. `steamuser` is the literal folder
  name Proton uses, not your login.
* If the game is installed in another Steam library (a second drive, or the Deck's SD card), the
  `compatdata/359870` folder is usually under that library's `steamapps` folder instead. In Steam,
  *Properties › Installed Files › Browse* opens the game's `steamapps/common/...` folder; go up two
  levels to `steamapps` from there.
* `pfx`, `.local` and `.var` are hidden folders. Press Ctrl+H in most Linux file managers to show
  them, or type the path into the app's Open dialog.
* `~/.steam/steam` is normally a link to `~/.local/share/Steam`, so either path works.

Before editing:

* Close the game first, and keep a copy of the original file.
* Steam Cloud syncs this folder. If Steam reports a cloud conflict after you edit, keep the
  local files.
* The Xbox app / PC Game Pass version stores saves in a different container format, under
  `%LOCALAPPDATA%\Packages\`. This editor does not read that format.

Sources: [SteamDB cloud-save entry for app 359870](https://steamdb.info/app/359870/ufs) (Documents
root, `SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster`),
[Protagonist Labs save-location guide](https://protagonistlabs.app/guides/final-fantasy-x-x-2-hd-remaster-save-location/)
(Proton, OneDrive and Game Pass paths) and
[GamingOnLinux on Proton prefixes](https://www.gamingonlinux.com/guides/view/how-to-find-where-steam-stores-proton-game-files/)
(compatdata layout, Flatpak path).

## CRC

CRC-16/CCITT (poly 0x1021, init 0xFFFF, final XOR 0xFFFF) over bytes 64..=25847, MSB-first, with
a table whose entry 255 is 0 (a quirk of the game itself). Verified against two real Steam saves
(tests/fixtures) and cross-checked against the CRC16 routine in MemorySumChecker's msc4.dll.

Note: because entry 255 is 0, the game's checksum is weaker than a standard CRC-16. In a test on a
real save about 0.6% of random single-byte changes left it unchanged (about 3.75% in bytes
64-4000, where a standard CRC would catch every one). `verify` therefore confirms a save is
consistent, not that it is uncorrupted.

## Verification status

| Platform | Status |
|----------|--------|
| Steam    | verified: two real saves, CRC reproduced, layout confirmed |
| Switch, Vita, PS3, PS2, PSU | unverified, carried over from the Java editor / converter script |
| PS4      | source only; decrypted size unknown |

`info` and `export` print a note whenever an unverified platform is involved. Send a real save from
any of them and flip `Platform::verified` once its layout and CRC check out.

**Caveat: Switch, Vita and PS3 saves have not been validated in this rebuild.** Only Steam saves
have been tested end to end. The other layouts should work, because at heart this is a binary
offset editor: it reads and writes the same offsets inside the 25,848-byte save buffer on every
platform, and only the wrapper (file size, where the buffer starts, whether a CRC is stored, and
PlayStation encryption) differs. Those wrappers are carried over from the Java editor and the
converter script and have not been checked against real files. Keep a backup before editing or
exporting one of them.

## Java stamp (platform marker)

Both `export` and edits (`set`, `bit`, `setname`) follow the original Java editor's save rules:
byte 16,384 is set to 0xFE, the 16 bytes at offset 32 get the editor's key block, then the CRC is
stored for layouts that carry one. Byte 16,384 is inside the checksummed range, so the stamp changes
the CRC. (`Save::refresh_crc` recomputes the CRC alone, like the Python converter, but is unused.)

On every save the editor sets byte 16,384 to 0xFE and overwrites the 16 bytes at offset 32. Real
Steam saves have 0xFF and other data there. This stamp is kept exactly as the Java editor writes
it: it is understood to be the Java editor's platform-differentiation flag, a check value that
tells the Switch, PS2, PS3 and other layouts apart, so it is not "cleaned up" in this rebuild. Its
exact meaning on each platform is inferred from the Java code, not confirmed on real saves.

## Layout

This is a Cargo workspace with two crates:

* `ffx-core`: everything that touches bytes. Formats, CRC, detection, export, lookup tables and the
  typed edit layer, plus the `ffx-save-editor` command-line tool. No UI code.
* `ffx-gui`: the egui desktop app. It only draws widgets and calls `ffx-core`.

    cargo test                                     # both crates
    cargo run --release -p ffx-gui -- [save-file]  # desktop app
    cargo run --release -p ffx-core -- info ffx_001

On Linux the GUI needs the usual X11/Wayland libraries (for example `libxkbcommon-x11-0`, `libgl1`).
Windows and macOS need nothing extra.

### Prebuilt binaries

GitHub Actions (`.github/workflows/rust.yml`) runs the tests and builds release binaries for pushes
to `main` and pull requests that change code: `ffx-core/`, `ffx-gui/`, `Cargo.toml`, `Cargo.lock` or
the workflow itself. Changes to only the README, licence files or other docs skip it. Version tags
always build, and *Run workflow* on the Actions tab builds on demand.

* **Windows (x86_64):** one file, `ffx-save-editor-<version>-windows-x86_64.exe`. It is the desktop
  app only. The licence and third-party notices are in its **About** box.
* **Linux (x86_64):** a `.tar.gz` holding `ffx-gui`, the `ffx-save-editor` command-line tool, this
  README, `LICENSE` and `THIRD_PARTY_NOTICES.md`.

You can download them from the "Artifacts" section of a workflow run.

To publish a release, push a version tag, or create the release (with a new tag) on GitHub:

    git tag v0.1.0
    git push origin v0.1.0

The workflow then builds both and attaches them to the release, creating the release if it doesn't
exist yet. The Linux build runs on Ubuntu 22.04, so it needs glibc 2.35 or newer. The Windows build
links the C runtime statically, so it needs no Visual C++ Redistributable. The binaries aren't
code-signed, so Windows shows "Windows protected your PC" the first time: choose **More info**,
then **Run anyway**.

### If the app doesn't open

On Windows the app draws with Direct3D 12 (through wgpu). If that fails it restarts itself once
with OpenGL; elsewhere the order is OpenGL first, then wgpu. Set `FFX_RENDERER=glow` or
`FFX_RENDERER=wgpu` to choose one. If neither works, an error box explains why, and the error is
also written to `ffx-save-editor-error.log` in the temp folder (`%TEMP%` on Windows, usually `/tmp`
elsewhere).

## Desktop app

Four tabs, plus Open / Save / Save As / Export / Revert in the top bar (drag a save onto the window
to open it; Ctrl+S saves). Hover any control to see the exact offset and size it writes.

* **Characters**: name (up to 16 characters, one byte each, in a fixed 20-byte slot from 25484; the slot's last 3 bytes are never written; the list always shows the original name, with a renamed character's save name beside it), activation, overdrive mode,
  base and current stats, sphere levels, overdrive gauge, AP, kills, poison %, affection, all 95
  abilities, the 20 overdrive modes with their counters, and the 18-slot party order.
* **Equipment**: the Java equipment list (200 fixed 22-byte records from 17628, in the Java order:
  slots 1-178, then Seymour, aeon and Magus Sisters gear). Owner, type, name, appearance, equipped
  on, damage formula, attack, critical, auto-ability capacity and four auto-abilities, plus Copy and
  Paste of a whole record. Bytes +3 and +7 are never written, as in Java.
* **Items**: all 112 inventory slots by position, used or not (item code at 16140, quantity at
  16652), and the key items.
* **Misc / Flags**: gil, game time, battles, O'aka, Yojimbo, coordinates, story flags, optional
  bosses, lightning dodging, chocobo training, cactuar sidequest, cloisters, blitzball flags, and the
  global overdrive and special-ability unlocks.

Rules the GUI follows so it only ever writes what you changed:

* Drawing a tab never writes anything. If a stored value is above the editor's limit for that
  field, it is shown in amber and left as it is until you change it; it is never clamped just by
  being drawn. A test draws every tab against both real saves and checks that no byte changes.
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
  second bit). Those boxes carry a `+` marker; hover it for the exact bytes. Equipment
  "Slot Occupied" is locked unless the item is unequipped and byte +3 is 0, as in Java.
* Some Java buttons also changed summary bytes every time their dialog was applied. These run
  after an edit in the matching tab: key items recount the Al Bhed Primers into byte 3212, party
  edits refresh bytes 5-11, and Misc edits copy the game time to bytes 16-19. The primer count and
  time copy already match both real saves. The party rule writes all seven slots, though the early
  real save shows the game filling only the first three.

## Bulk actions (`ffx-core/src/actions.rs`, from `ActionButtonPanel`)

* Characters › More: Get All Abilities, Remove All Abilities (also clears the character's sphere
  grid ability nodes, as Java does), Get All Overdrive Modes, and the all-character versions plus
  Max All Stats, Remove Everyone From Party and Set Activation (everyone): Enabled / Disabled /
  Inactivated write 17 / 16 / 0 at 22072 + 148 x k for all 18 characters, as Java's
  ComboActionButtonPanel "Set Activation" does. Max Stats was changed to match the Java source
  exactly (it also sets current HP/MP, sphere levels 99/101, overdrive 255, kills 10000 and AP 0).
* Equipment: Copy, and Paste with Java's rules (the target keeps byte +3, +7 and its wearer; when in
  use it also keeps its type, and its owner when +3 is set).
* Items: Get All Key Items, Get 99 of Every Item (replaces the inventory, asks first), and the
  gentler "Set owned items to 99".
* Misc / Flags › Actions: Capture All Monsters, airship destinations, Luca theater spheres,
  lightning prizes, Bikanel and Omega resets, Dark Valefor fix, Get All Overdrives, New Game+.
  New Game+ resets room 132, spawn point 0 and Storyline Progress 0 (offset 3116), clears the
  Java list of story bytes and bits, and clears bit 1073.3. Java computes that bit as
  `ap.h >= 1315`, where `ap` is the Storyline Progress field. `NumericInputField` shows that `h`
  is updated when the field itself applies, and on Apply the coordinate fields run before the New
  Game+ button. So `ap.h` is already 0 when the button reads it, and Java always clears the bit.
  The port matches that. (This relies on `ContainerPanel` applying its children in order. That
  class wasn't uploaded, but `DataEditorDialog` applies its panels in order.)

## Lookup tables and generators

* `ffx-core/src/tables.rs` (`tools/gen_tables.py`): items, auto-abilities, equipment per character,
  appearances, damage formulas, party members, blitzball data and more.
* `ffx-core/src/flags.rs` (`tools/gen_flags.py`): ability and overdrive bits.
* `ffx-core/src/misc_flags.rs` (`tools/gen_misc.py`): key items, bosses, sidequest and story flags.
* `ffx-core/src/equipment.rs`, `misc.rs`, `edit.rs`: typed field access, tested against both real
  Steam saves.

## Sphere grid (`ffx-core/src/sphere.rs`, `ffx-gui/src/sphere_window.rs`)

The top bar shows a "Sphere Grid" button named after the grid the save uses (byte 15693: bit 6
Standard, bit 7 Expert, neither Original). It opens the editor in its own window.

* Nodes: 2 bytes each from 8748 (type, then one activation bit per party member), positions where
  each character stands (7 u16 from 12588), links (881 bytes from 11308), and every sphere grid
  action from the Java editor: activate / deactivate (all nodes, by node type, links; for one
  character or everyone), Max Sphere Grid, maximise / minimise stat nodes, the five deletes, and
  Scramble.
* Scramble (from ComboActionButtonPanel): "Scramble Stat Nodes" (types 2-38) or "Scramble Ability
  Nodes" (types 42-126) shuffles those types among the nodes that already hold them, over all 860
  slots. Only node type bytes change; unlocks, links and positions stay, and the set of types is
  the same afterwards. Like Java, it uses a fresh random order each time.
* All three grids are drawn by the app in one style: the same background, link lines and node
  icons, at the same node size. The icons follow the guides' colour code (red = Strength / Magic,
  blue = Defense / Magic Def., yellow = Agility / Accuracy / Evasion / Luck, green = HP / MP,
  pink = abilities, red-rimmed = locks, slate = empty), and every node shows its exact type from
  the save (St, Ma, Df, MD, Ag, Lk, Ev, Ac, H, M, lock level, ability diamond and name).
* The maps are the game's own grid layouts, so every bubble is a fixed save node ID: map node i is
  save node i (type at 8748 + 2 x i), with nothing to place by hand. `ffx-gui/assets/<grid>_map.txt`
  is built by `assets/source/game_layout_to_map.py` from the layout tables in
  `assets/source/game_layout/` (the game's `dat01`-`dat03.dat` node positions and links, and
  `dat09`-`dat11.dat` default node contents, as published by
  [Grayfox96/FFX-Sphere-Grid-viewer](https://github.com/Grayfox96/FFX-Sphere-Grid-viewer), MIT):
  * Original: 828 nodes, 848 links. Standard: 860 nodes, 881 links (the save's 881 link bytes).
    Expert: 805 nodes in use out of 828 slots, 834 links.
  * Curved links are drawn as arcs around the centre node the game names for them.
  * Checked against both real saves (Standard grid): their 860 node types match the Standard
    default contents table on 858 and 860 nodes, and each character's unlocked nodes sit together
    in that character's starting area.
  * Positions are scaled so the closest two nodes still have a gap of more than 4 px between their
    icons at zoom 1.
* The maps were first traced from the pictures in `assets/source/` by `build_maps.py`, and were
  then replaced by the game's own layouts above. The pictures and scripts were kept only for
  reference. Neither the traced nor the game layouts come from the Java source.
* Saved versus pending (Catppuccin Mocha colours): a solid green ring is unlocked in the save; a
  dashed teal ring with "+" will unlock on Apply; a dashed red ring with "-" is unlocked in the save
  but will lock on Apply. The node list and the node editor's checkboxes use the same colours
  (pending locks are also struck through), and the bottom bar counts each kind.
* Unlocking: pick a character at the top. Nodes they have unlocked are ringed, and small
  dots around a node show which other characters have it too (several characters can share a node,
  e.g. after a Friend Sphere). In "Unlock / lock" mode a click toggles the node for that character.
  The mouse never moves a character: change where a character stands only by typing the node
  number in "Standing on node". Nothing is written until "Apply changes" in the bar
  at the bottom; "Discard" drops them. The node editor's checkboxes and the "Standing on node"
  numbers are staged the same way. Toggling never checks where the character stands or whether
  the node is reachable. Every row of the node list also has a switch.
* Picking a character at the top centres the map on the node they stand on (zooming in to at
  least 1x), rings that node in their colour and labels it "<name> is here". Every party member
  has a pin with their initial above their node.
* Map navigation: mouse wheel (or touchpad scroll / pinch) zooms toward the cursor, the + and -
  keys and buttons zoom too, right- or middle-drag pans, "Fit" shows the whole grid. Hovering any
  node shows its ID straight away. The wheel is read from the raw wheel events, so it works the
  same with line-based wheels (X11, Wayland, Windows) and pixel-based touchpads; the Zoom label's
  tooltip counts the wheel events the map has seen, to help if a mouse still doesn't zoom.

### Edition detection

This port added edition detection; it is not taken from the Java source. `info` and the app's
Details report the grid as evidence of which release wrote the save. The
Original grid only exists in the first PS2 release; Standard and Expert only in International and
HD. The 8 International-only ability nodes (Full Break, the 4 Extracts, Pilfer Gil, Nab Gil, Quick
Pockets) are counted too, and a save is flagged when the grid flag and the nodes disagree, or
when a non-PS2 save uses the Original grid.

## Not ported yet

Blitzball players, teams and tournament (ActionButtonPanel 3, 48-52) and the Import dialog (26-30,
40, 41, 45, 54, 58, 59).

## License

Original code is intended to be under Apache-2.0 (see [`LICENSE`](LICENSE)). The port comes from a
decompiled Java build, and the grid images and save fixtures have their own owners, so read
[`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md) before publishing anything. Not legal advice.
