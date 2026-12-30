# FFX Save Editor

A save editor for Final Fantasy X from the Final Fantasy X/X-2 HD Remaster, for Windows and Linux.

* Edit characters, aeons, equipment, items, story flags, the sphere grid, blitzball and the Monster Arena.
* Move a save to another point of the story, or start a New Game+.
* Make a new save, compare two saves, or convert a save for another platform.

![The Characters tab, showing Tidus's stats, party order and abilities](docs/screenshots/characters.png)

> [!IMPORTANT]
> Copy your save somewhere safe before you edit it. See also the [known limits](#known-limits).

## Credits

This editor began as a Rust port of [**FFXED**](https://github.com/gabacode/FFXED), the Java save editor by **fuzzymillipede**.
**gabacode** recovered and reorganized its source code, which made this project possible.

## Download

Get the latest version from the
[Releases page](https://github.com/the1corrupted/ffx-save-editor-all-platform/releases). There is nothing to install.

* **Windows (64-bit):** download the `.exe` and run it. It isn't code-signed, so Windows may show "Windows protected
  your PC" the first time. Choose "More info", then "Run anyway".
* **Linux (64-bit):** extract the `.tar.gz` and run `ffx-gui`. It needs glibc 2.35 or newer (Ubuntu 22.04, Fedora 36 or later).

If it doesn't open, see [Troubleshooting](#troubleshooting).

## Getting started

1. Close the game and copy your save.
2. Drag the save onto the window, or use "Open detected saves folder". On Linux with Wayland (SteamOS, for example), files can't be
   dragged in, so use the button or "Open…". No save yet? Use "Generate me a save".
3. Make your changes. Point at almost anything for an explanation.
4. Save with Ctrl+S. The first time, the original is kept beside it as a `.bak` file.

The Help button in the top bar explains every tab. You can also [read it here](ffx-gui/src/help.md).

## What it can do

| | | |
| --- | --- | --- |
| [![Equipment tab](docs/screenshots/equipment.png)](docs/screenshots/equipment.png) | [![Items tab](docs/screenshots/items.png)](docs/screenshots/items.png) | [![Misc / Flags tab](docs/screenshots/misc.png)](docs/screenshots/misc.png) |
| [![Sphere grid](docs/screenshots/sphere_grid.png)](docs/screenshots/sphere_grid.png) | [![Blitzball](docs/screenshots/blitzball.png)](docs/screenshots/blitzball.png) | [![Monster Arena](docs/screenshots/monster_arena.png)](docs/screenshots/monster_arena.png) |
| [![Chapter Skip](docs/screenshots/chapter_skip.png)](docs/screenshots/chapter_skip.png) | [![Help window](docs/screenshots/help.png)](docs/screenshots/help.png) | [![First screen](docs/screenshots/first_screen.png)](docs/screenshots/first_screen.png) |

### Edit your save

* **Characters:** names, stats, sphere levels, abilities, overdrives and the party order. Max out the stats with one click, and point at a total to see what gear adds.
* **Equipment:** every weapon and armor. Add ready-made gear or celestial weapons, delete what you don't need, and sort it all. Point at the question mark beside an ability to see what it does.
* **Items:** the inventory and key items. Add healing items, spheres and more in bundles, or just what you lack. Get all primers, crests and sigils.
* **Sphere grid:** the Original, Standard or Expert grid. Unlock nodes, open locks, fill or clear nodes, and walk or teleport characters.
* **Blitzball:** players, techniques, teams, the league, prizes and the tournament.
* **Monster Arena:** captured fiends, and which of the arena's 35 creations are unlocked and beaten.
* **Misc / Flags:** gil, play time, side quests, bosses, minigames and airship destinations. Values that belong together change together, as in the game.

### Change where you are

* **Chapter Skip:** go forward or back to one of 110 story points, or to the Omega Ruins. You keep your stats and gear,
  your Monster Arena progress and the optional aeons. If your party is behind, the editor can catch it up.
* **New Game+:** start the story over in a copy of your save, with your stats, gear, items, gil and Al Bhed primers.
* **Generate me a save:** a new Steam save at Baaj Temple.

### Stay safe

* **Undo and redo:** they work in every window.
* **Warnings:** the ⚠ button lists what looks odd in a save, often with a Fix button. Saving asks first if something could cause trouble in the game, or if the file changed since you opened it.
* **Saving:** if a write fails, for example on a full disk, your save stays whole.
* **Details:** see your unsaved changes, and compare the save with another one.

## Known limits

* Switch, PS3 and Vita saves haven't been checked against real ones. Exports for them and for PS2 haven't been tested on a console.
* PS4 saves can be read but not written. Xbox app / PC Game Pass saves can't be read.
* New Game+ is tested through the opening, not the rest of the story.
* Aeons in the party are at your own risk. They can miss turns.
* Monster Arena edits, trails on the sphere grid, Blitzball Tech Finds and some values under Misc / Flags haven't been tried in the game.
* FFX-2 saves aren't supported.

Do you have a real save from Switch, PS3, Vita or PS4? Sharing it would help get that platform verified.

## Where are my saves?

The editor looks in these places for you. FFX saves are named `ffx_000`, `ffx_001` and so on, without an extension.

| Setup | Folder |
|-------|--------|
| Windows | `%USERPROFILE%\Documents\SQUARE ENIX\FINAL FANTASY X&X-2 HD Remaster\FINAL FANTASY X` |
| Windows, Documents moved to OneDrive | `%USERPROFILE%\OneDrive\Documents\SQUARE ENIX\FINAL FANTASY X&X-2 HD Remaster\FINAL FANTASY X` |
| Linux / Steam Deck (Proton) | `~/.local/share/Steam/steamapps/compatdata/359870/pfx/drive_c/users/steamuser/Documents/SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster/FINAL FANTASY X` |
| Linux, Flatpak Steam | `~/.var/app/com.valvesoftware.Steam/data/Steam/steamapps/compatdata/359870/pfx/drive_c/users/steamuser/Documents/SQUARE ENIX/FINAL FANTASY X&X-2 HD Remaster/FINAL FANTASY X` |

* **Steam Cloud:** if Steam reports a conflict after you edit, keep the local files.
* **Another Steam library or an SD card:** look for `compatdata/359870` under that library's `steamapps` folder.
* **Hidden folders on Linux:** `.local` and `.var` are hidden. Ctrl+H shows them in most file managers.

## Converting between platforms

The Export button writes a copy for Steam, Switch, PS2, PS3 or Vita, and leaves your open file alone.

If the game says the characters' names will be reset, the save is in another language than the game. Pick the game's
language in the "Save as" box in the top bar, and save again.

## Troubleshooting

* **The app doesn't open:** it needs Direct3D 12 or OpenGL. Set `FFX_RENDERER=glow` (OpenGL) or `FFX_RENDERER=wgpu` to choose one.
  The error is also in `ffx-save-editor-error.log` in your temp folder (`%TEMP%` on Windows, usually `/tmp` on Linux).
* **Linux, missing libraries:** install the usual X11/Wayland ones, such as `libxkbcommon-x11-0` and `libgl1`.
* **Linux, trouble with the window on Wayland:** start it with `WAYLAND_DISPLAY= ./ffx-gui` to use X11 instead.

## Command-line tool

The Linux download includes `ffx-save-editor`:

    ffx-save-editor info    ffx_001                  # what is this file, and why?
    ffx-save-editor verify  ffx_001                  # check the save's checksum
    ffx-save-editor export  ffx_001 --to switch      # writes ./ffx_XXX next to the input
    ffx-save-editor export  ps2save --to steam --language french
    ffx-save-editor chapters                         # list the points for Chapter Skip
    ffx-save-editor chapter ffx_001 32 --auto-build -o ffx_102

* `--catch-up` instead of `--auto-build` adds sphere levels and spheres to spend yourself.
* If it can't tell which platform a file is from, add `--from`, such as `--from steam`.
* It refuses to write a save with a wrong checksum unless you add `--force`.

## Building from source

See [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md).

## License

Original code is licensed under Apache-2.0 (see [`LICENSE`](LICENSE)). Portions derived from
FFXED, game data and other third-party material are not covered by that license and
remain the property of their respective owners. See [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

This is an unofficial tool, not affiliated with or endorsed by Square Enix.
