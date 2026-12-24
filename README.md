# FFX Save Editor

A save editor for *Final Fantasy X* (from *Final Fantasy X/X-2 HD Remaster*). It edits characters,
equipment, items, story and sidequest flags, the sphere grid and blitzball. It can also move a save to
another point of the story, start a New Game+, and convert saves between platforms. It is a Rust port
of the FFXED Java editor and keeps that editor's rules for what it writes.

![The Characters tab, showing Tidus's stats, party order and abilities](docs/screenshots/characters.png)

## Download

Get the latest version from the
[Releases page](https://github.com/the1corrupted/ffx-save-editor-all-platform/releases):

* **Windows (x86_64):** `ffx-save-editor-<version>-windows-x86_64.exe`, the desktop app as a single
  file. No installer and no Visual C++ Redistributable needed. The licence and third-party notices
  are in its **About** window. The file isn't code-signed, so the first time Windows shows "Windows
  protected your PC": choose **More info**, then **Run anyway**.
* **Linux (x86_64):** a `.tar.gz` with the desktop app `ffx-gui`, the `ffx-save-editor`
  command-line tool, this README and the licence files. It needs glibc 2.35 or newer (Ubuntu 22.04,
  Fedora 36 or later) and the usual X11/Wayland libraries (for example `libxkbcommon-x11-0`,
  `libgl1`).

### If the app doesn't open

On Windows the app draws with Direct3D 12 (through wgpu). If that fails it restarts itself once
with OpenGL; elsewhere the order is OpenGL first, then wgpu. Set `FFX_RENDERER=glow` or
`FFX_RENDERER=wgpu` to choose one. If neither works, an error box explains why, and the error is
also written to `ffx-save-editor-error.log` in the temp folder (`%TEMP%` on Windows, usually `/tmp`
elsewhere).

On a Linux desktop with Wayland, the app opens its window through X11 (Xwayland) when that is available, because
files can't be dropped on its Wayland window yet. If text looks blurry with display scaling, set
`FFX_WINDOW_SYSTEM=wayland`. Then use **Open…** instead of dragging the save.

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

## Getting started

1. Close the game, and copy your save file somewhere safe.
2. Open the app and drag the save onto the window, or use **Open…**.
   If the game's saves folder is in one of the places above, **Open detected saves folder** on the first screen
   opens the same dialog there. With several, it takes the one with the latest save.
   No save yet? **Generate me a save** makes a new one for the Steam version, on the Standard or Expert sphere
   grid, at Baaj Temple with only Tidus. It is in English. The same menu makes a [New Game+](#new-game) from a save you
   have, and it is under **New** in the top bar while a save is open. The new file goes into the same folder under the
   first free number from `ffx_001`, and never replaces a file. Without a detected folder it asks where to put it.
   The game doesn't list saves above `ffx_199`, so the editor stops there. If every number is
   taken, it warns that the saves directory is full.

   ![The first screen, with the two shortcuts](docs/screenshots/first_screen.png)

3. Make your changes. Hover over any field to see where it lives in the save.
4. **Save** (Ctrl+S) writes the file back with every edit you've made, including sphere grid
   changes not yet applied and a name still being typed. The first time, the original is kept
   next to it as a `.bak` copy. Closing the app with unsaved edits asks first, in a system alert:
   save and quit, quit without saving, or cancel. Opening or making another save asks too. (On Linux the alert uses `zenity`; without it the
   app asks in its own window.) Closing the main window also closes the sphere grid, Help, About and
   File details windows. **Save As** writes to the file you pick and suggests
   the next number up, such as `ffx_004` for `ffx_003`, or a free one after `ffx_199`. If that file already exists, it gets the
   same `.bak` copy. **Revert** reloads the file and
   drops your edits.
5. **Undo** and **Redo** are the two arrows at the top right (Ctrl+Z, and Ctrl+Y or Ctrl+Shift+Z; Cmd on a Mac).
   Hover over an arrow to see what it will change. A button that changes a lot, such as **Max Stats**, a drag, and a
   number typed in are one step each, and so is **Revert**. The shortcuts work in every window, and inside a text field
   they undo your typing first. Undo never changes a file, so save again if you undo something that is already
   saved. The last 1,000 steps are kept until you open another save,
   or fewer (never under 200) if a lot of sphere grid changes are pending.

While there are edits to save, the bar at the bottom sums them up, such as `Unsaved: Tidus: 3 stats · 12 sphere grid,
2 items`. Hover it for the names, or click it for the full list in **Details**, where
`+` is higher or gained, `−` is lower or lost, and `~` is neither, such as a new name. An ability with a node on the sphere grid is counted under sphere grid.

**Help** in the top bar explains how the editor behaves, tab by tab.

![The Help window, open on Files and saving](docs/screenshots/help.png)

When the editor finds something odd in the save, a **⚠** appears at the right end of the second row. Click it for
the list, click a line to go there, or use its **Fix** button if it has one:

* **Yellow** can cause trouble in the game: a party member's stat total over its limit, a look that can freeze a battle, an item
  on more than one line, or an ability that isn't on its own node of the sphere grid.
* **Gray** isn't broken, but is worth a look: a base stat above the recommended maximum (the limit minus every node of that stat on the grid),
  HP or MP that isn't at the maximum, an overdrive gauge over its maximum or with a wrong maximum, an overdrive that is off but always on in the game, base HP or MP that goes over the limit with the nodes and armor the character has now, an aeon's bonus with points above the limit (they do nothing), an ability on Yojimbo, Cindy, Sandy or Mindy (the game gives them none), abilities that don't fit an item or are on it twice, an attack power, critical hit or damage formula the game doesn't use there, a Fury of Lulu's without its spell,
  someone unusual, not enabled or listed twice in the party order, an empty party or an empty slot among its first three, a sphere grid from another release, or odd blitzball data.

**Fix** for base HP or MP resets it to the value the character starts the game with. For the other stats it works like **Max Stats** for that stat alone: it unlocks all its nodes on the whole sphere grid and
lowers the base so that both add up to the limit. Saving and exporting set HP and MP to the maximum and
correct wrong overdrive gauges by themselves, turn on an overdrive that is never off in the game, and a small note says who when you open a save. Nothing else in the list is changed unless you ask.

Apart from that, the app only writes what you change. Simply looking at a tab never changes the save, and a stored
value it doesn't recognise is kept as it is.

A file that isn't a Final Fantasy X save is refused, also if it has the right size: most of its items and
equipment have to be ones the game has. If a save's checksum doesn't match, it may be damaged, and the app asks
before opening it.

## What you can edit

| Equipment | Items | Misc / Flags |
| --- | --- | --- |
| [![Equipment tab](docs/screenshots/equipment.png)](docs/screenshots/equipment.png) | [![Items tab](docs/screenshots/items.png)](docs/screenshots/items.png) | [![Misc / Flags tab](docs/screenshots/misc.png)](docs/screenshots/misc.png) |

* **Characters**: name (up to 16 characters), activation, overdrive mode, stats, sphere levels,
  overdrive gauge (up to 100, or 20 for the aeons), AP, kills, abilities, overdrives, overdrive modes and how many more times each needs to be learned
  (only the modes that character can use; aeons have a single fixed one, which isn't shown). The party order is
  one list for the whole save, in the strip across the top of the tab. It lists the mainline
  characters who are enabled and not in another slot. The empty slot after the last member takes any of the others or Seymour, and enables them. **↔** swaps two neighbors, unless one is Nobody. In a party of three or more, each slot also lists the rest of the party below a line, and picking one swaps the two. The first slot can't be emptied. Setting someone's activation to Enabled adds them at the end of the party order, and Disabled or Inactivated takes them out. It works the other way too: whoever you replace or set to Nobody in the party order is inactivated (Seymour is disabled, and aeons keep their activation). Tick **Override** for all 18 slots and anyone, including
  the aeons (use at own risk: they can miss turns, and a scripted battle can take them out of the party). Anyone unusual already in your party order is kept and marked with a gray ⚠.
  Abilities are a list of what the character knows, with tabs for Skill, Special, White Magic and
  Black Magic: **×** removes one, **Add ability…** offers the rest, and **Learn all** adds everything on the
  tab. Additions not saved yet are teal, and **Discard** undoes that character's unsaved ability changes.
  For Yojimbo, Cindy, Sandy and Mindy a gray ⚠ says that the game normally doesn't let their abilities be changed.
  Each character's own overdrives have a check box. The last one can't be unticked, because in the game nobody is ever
  without one. Lulu's Furies have none: they follow her Black Magic spells. Yojimbo has his compatibility instead, as what he does depends on that and his pay.
  Checking an overdrive mode sets its count to 0, and unchecking it brings the old count back.
  The list always shows each character's original name; a renamed character's save name appears
  beside it. A yellow ⚠ next to a stat means that, with the sphere grid nodes the character
  has activated, it adds up to more than the game allows (255, 99999 HP or 9999 MP). Your value is
  kept as it is; hover the ⚠ for the numbers. For an aeon you edit the bonus from Aeon's Soul. The base before it is
  worked out from Yuna's stats and the number of battles, as the game does, and the total comes after it. For the others, the part from the sphere grid stands before the base stat, with the total after it. An aeon's bonus can't take the total over the limit.
* **Equipment**: every equipment slot, including Seymour's, the aeons' and the Magus Sisters' gear,
  in a "Slot | Item" list (empty slots hidden until you untick **Hide empty slots**; the special
  and aeon gear appears when you tick **Show special/aeon entries**). Click an item
  to edit it. **Add a copy** at the end of the slots copies the clipboard item, or the
  selected one, into the first free slot. The **Actions** menu adds ready-made weapons and armor for each
  party member, and their celestial weapons as found or at full power (marked with a blue **+**).
  It also sorts the equipment, and **Remove Unequipped** clears out what nobody wears.
  Damage formula, attack and critical are locked until you press **Advanced Override**, because all of the game's gear has the
  same values there.
  You edit the slot, not a fixed item: changing the character swaps in that character's
  compatible item and keeps the abilities and combat values.
  Owner, type, name, appearance, who it's equipped on, damage formula, attack, critical,
  auto-ability slots and auto-abilities, plus **Copy** and **Paste** of a whole item. With
  **Keep character, type and look in step** ticked (the default), picking a character or
  Weapon/Armor moves a look or name that doesn't fit to one that does, picking a party look
  switches to its character and type, and picking a celestial or starting weapon name sets its
  look. Untick it to set each field on its own. Names that appear more than once in the game's
  list (Buckler, Longsword...) show their hex code so you can tell them apart. On party gear the
  **Appearance** list puts the looks for the item's character and type first, then the other party
  looks, then special models (Knight Sword, Buster Sword, Rifle and the like) marked with a ⚠:
  those can freeze or crash a battle, and the Appearance box shows a ⚠ while one is set. Adding an
  ability raises the slot count to fit it, and the slot count can't go below the abilities.
  **Equipped On** offers the item's own character or Nobody. Equipping an item also takes off what
  that character wore before. A worn weapon can't be set to Nobody or given to another character;
  equip another weapon on its wearer first. Worn armor given to another character comes off.
  The ability lists show only weapon abilities on weapons and armor abilities on armor (tick
  **Show all abilities** for the full list). Anything unexpected in your save, such as an armor
  ability on a weapon, is kept as it is and marked with a gray ⚠.
* **Items**: the inventory (empty slots are hidden until you untick **Hide empty slots**) and the
  key items. The slots are in two columns, from left to right, as in the game. The lists to pick an item from have headings such as Medicine and Spheres, with the items
  from weak to strong or from common to rare. The game keeps one line of up to 99 per item, so the lists leave out items that are
  already on another line. The **Add item…** row at the bottom puts a new item in the first empty
  slot. If a save has the same item on more than one line, the editor warns you when you open it and
  offers to combine them. Picking **Nothing** sets the quantity to 0, and saving clears any count
  left on an empty slot (the status bar names those slots).
* **Misc / Flags**: gil, battles fought and play time in a row at the top, and below that eight pages:
  **Side Quests** (celestial weapons, optional aeons, temple treasures, Jecht's Spheres, the Luca Sphere Theater, the
  cactuar sidequest), **Bosses**, **Monster Arena** (captures by area), **Minigames** (lightning dodging, chocobo training,
  blitzball flags), **Story & Airship** (story, location, airship destinations, save sphere tips), **Battle Commands** (overdrives and
  special abilities), **Records & Settings** (such as O'aka donations, and Rikku's steals and gil spent on bribes, which count towards achievements) and
  **Advanced**. The last one leads to **Unmapped values**: raw values with their address that have no field
  of their own. We only kind of know what they do, so try changes on a copy.

A value shown in amber is above the editor's normal limit. It is left exactly as stored until you
change it. A checkbox shown half-ticked controls several flags that currently disagree in the save.
Checkboxes marked `+` change related flags too; hover the `+` for details.

## Shortcuts for common jobs

* **Characters › More:** for the selected character: Get All Abilities, Remove All Abilities (both on
  the sphere grid too) and Get All Overdrive Modes (not for aeons, which can't use
  them). Max Stats has its own button.
* **Characters › Party Order › All Characters:** Max All Stats, Get All Abilities, Get All Overdrive
  Modes, Set Activation (Enabled, Disabled or Inactivated), and Only Tidus In Party (the other mainline
  characters become inactivated).
* **Items:** Get All Key Items.
* **Items › Actions:** Get 99 of Every Item (replaces the whole inventory, and asks first), the gentler "Set
  owned items to 99", Clear Inventory, Sort by type (moves the items to other slots in the save), and
  menus that add Healing, Remedies, Attack items, Spheres and Misc items to what you have, one kind or all of them. Add suggested missing items adds the healing
  items, Key Spheres and spheres for unspent sphere levels that you lack at your point of the story.
* **Equipment › Actions:** ready-made weapons and armor, celestial weapons, Sort by character or type, and Remove
  Unequipped (asks first, and keeps celestial weapons and the Brotherhood).
* **Misc / Flags**, each on the card it changes: capture all monsters, unlock extra airship destinations, get all Luca theater
  spheres, get all lightning dodging prizes, reset the Bikanel and Omega Ruins treasure, fix the Dark Valefor
  glitch, and get all overdrives (except the Furies of spells Lulu doesn't know).

### New Game+

**New Game+**, in the **New** menu and under **Generate me a save**, makes a copy of a save that starts the story over from the opening. The save
it comes from isn't changed, and edits you haven't saved aren't in the copy. It works like a [chapter skip](#chapter-skip) to before the
first point. Story, side quests, chests, party, blitzball and key items go back to the start. Your Al Bhed
primers stay, so Al Bhed is still translated, and so do stats, sphere grid, equipment, items, gil and the number of battles.
Rikku and Shiva are called "????" again until the story names them, unless you renamed them.

## Sphere grid

![The Standard sphere grid with Tidus's unlocked nodes ringed in green](docs/screenshots/sphere_grid.png)

The **Sphere Grid** button, to the right of the tabs, is named after the grid your save uses (Original,
Standard or Expert) and opens the grid in its own window. Every bubble on the map is the real node
from your save.

* **Navigate:** the mouse wheel or a touchpad pinch zooms toward the cursor, the **+** and **-**
  keys and buttons zoom too, and left- or middle-drag pans. **Fit** shows the whole grid. Hover a
  node to see its number.
* **Find a character:** pick a character at the top. The map centres on the node they stand on and
  labels it. Every party member has a pin with their initial.
* **Find a node:** filter the node list by number or type, then click a node's name. The map
  centres on it and rings it. Only the tick box next to the name unlocks or locks the node.
* **Unlock or lock nodes:** with a character picked, click a node to toggle it for them. Small dots
  show which other characters have a node too. Right-click a node to unlock it for several characters at once. Every row in the node list also has a switch.
  Empty nodes can't be unlocked, by clicking or by the bulk actions. If your save has a character
  marked on one, it's shown as it is and you can clear it; **Clean empty nodes** in the bar at the
  bottom clears them all, as the game leaves empty nodes. Links are left alone.
* **Remove a lock:** click a Lv. 1 to 4 Lock (or tick its box in the node list, or use **Remove
  lock** in the node card). Like a Key Sphere in the game, the lock becomes an empty node when you
  save. Click it again to keep the lock.
* **Fill or clear a node:** right-click it, or use the node card. An empty node takes what the game's spheres make: HP +300, MP +40
  or +4 of another stat. **Clear node** empties a stat node and locks it for everyone. Other types are under
  **Advanced** in the node card, and ability nodes only with **Advanced Override**.
* **Move a character:** right-click a node. **Walk here** draws a trail in the character's color, up to the first closed
  lock. Open that lock before you save and the trail goes on, or use **Walk here and open locks**. **Teleport here**, like typing the
  node number in "Standing on node", draws no trail and ignores locks. The **Actions** menu can clear trails. Unlocking a
  node never draws one.
* **Save:** **Save all** (or Ctrl+S) saves the whole file, including pending changes from the other
  tabs. Closing the grid window keeps its pending changes for when you open it again. **Discard**
  drops them.
* **Ring colours:** solid green is unlocked, dashed teal with "+" will unlock when you save, and
  dashed red with "-" will lock. Dashed yellow is a node with new contents.
* **Grid-wide actions:** activate or deactivate everything (or by node type, for one character or
  everyone), Max Sphere Grid, maximise or minimise stat nodes, clear nodes, and Scramble, which
  shuffles stat or ability nodes among themselves.
* Node colours follow the usual guides: red Strength / Magic, blue Defense / Magic Defense, yellow
  Agility / Accuracy / Evasion / Luck, green HP / MP, pink abilities, red-rimmed locks, grey empty.

## Details and comparing saves

**Details**, beside the file name, has two tabs. **File** says what the open file is, and lists your unsaved changes
under that. **Compare** lists what differs between the open file and another save, from the one with
less game time to the one with more. It has every value, also those the editor has no field for, with their
addresses. To find out what a value does, save in the game, do one thing, save in another slot, and compare the
two. Point at a line to **Clone** the other save's value into the open one. That is an unsaved change like any other,
with undo and the same limits as typing it in, and what the game can't have is refused. Stats, abilities, overdrive
modes, names, items, key items, equipment, Gil and the other totals can be cloned. The story, blitzball and unmapped
values can't. Neither file is changed, and closing Details unloads the other save.

**File** also says which release of the game the save looks like it came from,
and warns if a save seems to have been converted from another release.

## Blitzball

![The Blitzball window, on the page of teams](docs/screenshots/blitzball.png)

**Blitzball**, to the right of the tabs, opens in its own window with four pages:

* **Players:** level, experience, contract, salary, goals, technique slots, and the techniques each of the
  60 players has equipped or learned. **Tech Find** lets a player learn a technique they normally
  couldn't; they still have to Techcopy it in a match. Both lists work like the abilities on the Characters
  tab, with tabs for shots, passes, tackles, defense and special techniques.
* **Teams:** the six rosters. Pick any free agent, or swap players between teams.
* **League & Prizes:** round, wins and losses, total games won and all eight prizes, including Wakka's
  overdrives.
* **Tournament:** status, the bracket and the winner of each match.

**Actions** has Max All Levels, Learn All Techniques, Get All Tech Finds, Reset Tournament, and importing
the players from another save.

**Save all** (or Ctrl+S) saves the whole file, as in the sphere grid window.

The editor keeps things in a state the game knows. Nobody is on two teams, every team has six to eight
players, technique slots follow the level, and match winners are teams that played. Tidus stays
with the Besaid Aurochs, and Wakka can leave them but not join another team.

Tech Finds are marked **untested**: their place comes from other editors and tools, and no save checked so
far had one. If you have a save with one, sharing it would help confirm it.

## Chapter skip

![The Chapter Skip window, with the save's own chapter in green and the chosen one in blue](docs/screenshots/chapter_skip.png)

**Chapter Skip**, to the right of the tabs, moves the open save to another point of the story. It lists 110 points
from Baaj Temple to the inside of Sin, each with the place, story progress and who has joined.

Number 111 is a bonus area, the **Omega Ruins**. It isn't part of the story: a skip sets the story to 2970, when the
airship can fly there and the battle with Sin hasn't started. It has the highest goals of all: 850 battles instead of
the 692 at 110, with the level, gil and items raised in step.

The list opens at the point your save has most likely reached, marked **You are here** in green. This is a
guess from its story progress, room and flags.

The points are built into the editor. It doesn't open or need any of the game's own files, so this works
for saves from every platform.

* **Changes:** where you are, story progress, story and side quest flags, opened chests, the party and
  who has joined. Al Bhed primers and key items from that point are added to yours. Blitzball data is
  replaced too, unless your save and the chosen point are both after the Luca tournament.
* **Keeps:** stats, sphere grid, equipment, items, gil, play time and names. Rikku and Shiva are the exception: they are
  called "????" until the story names them, so a skip writes or removes their default name. If you renamed them, your
  name stays.
  Auto-build, below, adds to some of these.

When you pick a point, the window compares your party with the level expected there. This game shows no
character levels, so the editor counts the sphere levels each character has earned, spent or not. Some
characters start ahead: Auron counts as 12 and Rikku as 25 from the beginning. The level expected is the
average of Tidus and Wakka at that point of the playthrough the table was made from, and it is the same for everyone who has joined, so
the party ends up evenly levelled.

Below that are the gil, number of battles and healing items to have there, with what you are short of in yellow.

If you skip ahead and are behind in any of this, the editor asks how to catch up:

1. **Do it yourself** skips and adds nothing.
2. **Add levels and spheres** adds sphere levels for those characters, and spheres in the party inventory, for
   you to spend on the grid in the game. Spheres only go onto stacks you have or into empty slots. If some don't
   fit, it tells you which.
3. **Auto-build** spends the levels for you, including any the characters had saved up. Each one carries on from
   where they stand, along the path they usually take, on whichever grid the save uses. It takes no spheres from
   you. The new nodes show as pending in the Sphere Grid window, where you can change or discard them before
   you save. Current HP and MP are filled up to match.

   It also tops up your gil, battles and healing items to what the developers' own save held at that point, and
   lists what it will add before you choose. If you have more of something, it stays as it is. The aeons grow with the number of
   battles, so they get stronger too. Elixirs, Megalixirs and Turbo Ethers aren't included, because they are rare.

You can also go back to an earlier point. The story, flags, chests and party go back to how they were
there, and everything under **Keeps** stays as it is now. Key items and Al Bhed primers you already have
stay too, including ones from later in the story.

The game holds 99 of each item. If a long jump calls for more, the editor fills the stack to 99 and
suggests activating nodes in the sphere grid editor before you skip. The sphere levels are added in full.

Chests opened by that point of the playthrough count as opened, and you don't get what was in them. Use
**Save As** with an unused slot to keep your original save.

## Converting between platforms

**Export** in the app (or the command-line tool below) writes a copy of the save for another
platform: Steam (PC), Switch, PS2, PS3 or Vita. PS4 saves can be read but not written.

Steam and PS2 have been checked against real saves: for PS2, the developer saves that ship inside the
HD Remaster. PS2 exports have not been tested on a PS2. Switch, PS3 and Vita follow the original Java
editor and converter and haven't been checked against real saves yet, so keep a backup before
editing or converting one. If you have a real save from another platform, sharing it would help
get that platform verified.

Like the original Java editor, saving or exporting marks the file in the same way that editor did,
so an edited save is never byte-for-byte what the game wrote. This is intentional.

### Save language

The top bar shows the **detected language** of the open save, below the save buttons, and a box to
pick the language to write. Set it to the language your game runs in: if the two differ, the game says
the characters' names will be reset because the save is from a different language. Names you changed
yourself are kept. This doesn't change the language the game is shown in; use the game's launcher for
that. Saving and exporting keep the detected language unless you pick another one.

The values for all eight languages have been checked against saves the Steam version wrote in them. Saves that
the editor changed to Traditional Chinese and Korean load in the game, with the names in that language. One changed to
French, German, Italian or Spanish hasn't been tried yet.

## Command-line tool

The Linux download also includes `ffx-save-editor`, a command-line version:

    ffx-save-editor info    ffx_001                  # what is this file, and why?
    ffx-save-editor verify  ffx_001                  # check the save's checksum
    ffx-save-editor export  ffx_001 --to switch      # writes ./ffx_XXX next to the input
    ffx-save-editor export  SAVES --to vita --from ps3
    ffx-save-editor chapters                         # list the points for chapter skip
    ffx-save-editor chapter ffx_001 32 --catch-up -o ffx_101
    ffx-save-editor chapter ffx_001 32 --auto-build -o ffx_102
    ffx-save-editor export  ps2save --to steam --language french

* If the tool can't tell which platform a file is from, add `--from steam` or `--from switch`.
* `verify` confirms the save's checksum is consistent. The game's checksum is weak, so a pass
  doesn't prove the file is undamaged.
* It refuses to write a save whose checksum doesn't match unless you add `--force`.

## Not available yet

Importing anything other than blitzball players from another save.

## Building from source

See [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md) for building, tests, the table generators, CI and
releases.

## License

Original code is licensed under Apache-2.0 (see [`LICENSE`](LICENSE)). Portions derived from a
decompiled Java build, game data and other third-party material are not covered by that license and
remain the property of their respective owners. See [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

This is an unofficial tool, not affiliated with or endorsed by Square Enix.
