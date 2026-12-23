# Files and saving

- **Save** (Ctrl+S) writes the edits from every tab and window, including pending sphere grid changes. The first time, the original is kept next to the file as a `.bak` copy.
- **Unsaved** at the bottom sums up what a save would change, across every tab and window. Hover it for the names, or click it for the full list in **Details**: **+** is higher or gained, **−** is lower or lost, and **~** is neither, such as a new name. An ability with a node on the sphere grid is counted under sphere grid.
- **Save As** writes to the file you pick and carries on editing that one. It suggests the next number up, such as `ffx_004` for `ffx_003`. If the file already exists, it gets a `.bak` copy the same way.
- **Revert** reloads the file and drops every unsaved edit. There is no undo for a single edit.
- **Export** writes a copy for another platform and leaves the open file alone. Switch, PS3 and Vita are unverified. PS2 exports have not been tested on a PS2.
- **Save as: language** should match the language your game runs in. If they differ, the game resets the characters' names, except those you changed yourself.
- Saving also sets current HP and MP to the maximum for Tidus to Rikku, once they have joined, and corrects an overdrive gauge the game would never use. Apart from that, only what you change is written. Values the editor doesn't recognise are kept.
- **⚠** at the right end of the second row appears when the editor finds something odd in the save. Click it for the list, and click a line to go there. Nothing changes until you press **Fix** or **Combine**.
  - **Yellow** can cause trouble in the game: a stat over its limit, an aeon's bonus over its limit, a look that can freeze a battle, or an item on several lines.
  - **Gray** is not broken, just worth a look.
- An amber number is above the editor's limit. It stays as it is until you change it, unless a ⚠ beside it says that saving corrects it.
- Hover a field to see where it is stored in the save.

# Characters

- **Party order** is one list for the whole save, not per character. It offers the main characters who aren't inactivated; **Override** shows all 18 slots and allows anyone, aeons included.
- **Aeon party members have not been tested.**
- **All Characters**, in the party order strip, changes every character at once. **More** changes only the selected one.
- **Only Tidus In Party** also inactivates the other main characters. To bring one back, set their **Activation** to Enabled and add them to the party order.
- **Get All Overdrive Modes** skips the aeons, which can't use those modes.
- **Stats** has the current values at the top, then base HP and MP, then the other base stats, and the rest below. The base stats are the values before the sphere grid adds to them. A yellow ⚠ means the stat goes over the game's limit once the character's activated nodes are added. A small gray one means the base is above its recommended maximum. Hover them for the numbers.
- **Aeons** have no base stats in the save. The game works their stats out from Yuna's stats and the number of battles, and adds what you gave them with Aeon's Soul. You can edit that bonus; the total beside it is what the aeon has. A **?** means the save doesn't say.
  - **Highest bonus:** the limit (255, 99999 HP or 9999 MP) minus the aeon's own value, so that both never add up to more. The fields and **Max Stats** stop there. Example: Valefor has 18 Strength without a bonus, so 237 is the most.
  - An aeon's own value grows with Yuna and with battles, so a maxed bonus can become too high later. The save doesn't show it while the total is at the limit, so the ⚠ list has a gray line to remind you.
  - A bonus that is over the limit for sure gets a yellow line. **Fix** lowers it to the highest bonus. If the total is already stored at the limit, the aeon's own value is hidden and **Fix** sets the bonus to 0. Load and save in the game, then use **Max Stats**.
  - After you raise Yuna's stats, **Max Stats** leaves the aeons' bonuses alone, because hers raise theirs. Load and save in the game first, then use it on the aeons. The same goes for **Max All Stats**.
- **Recommended maximum:** a stat's total is its base plus the character's activated nodes of that stat. So for Strength to Accuracy, the highest base that never goes over the limit is 255 minus all nodes of that stat on the save's grid.
  - Example: the Strength nodes on a Standard grid add up to 172. 255 - 172 = 83, so 83 is the recommended maximum for base Strength.
  - It depends on the grid. An edited grid, or another one such as Expert, gives a different number.
- **HP and MP** go by what Tidus to Rikku have now: base plus activated nodes, plus HP +% or MP +% armor. The limit is 9999 HP and 999 MP, or 99999 and 9999 while they wear Break HP Limit or Break MP Limit armor.
  - A gray ⚠ means that comes out over the limit. It gives the highest base that still counts. **Fix** resets the base to what the character starts the game with (Tidus: 520 HP, 12 MP) and leaves the nodes alone. Break Limit armor raises the limit, so the base can often stay.
  - Example: with 120 MP from activated nodes and no such armor, the highest base MP is 999 - 120 = 879.
  - The nodes can pass the limit on their own. With the starting base there is no ⚠ for that. With a higher one, as after **Max Stats**, the ⚠ only says that Break HP Limit or Break MP Limit armor is needed to use it all, and there is no **Fix**. With the armor on, the ⚠ goes away.
  - The hover text also gives the maximum in the long run, with every node active and the armor on. On a Standard grid with 1340 MP on its nodes that is 9999 - 1340 = 8659.
- **Fix** for Strength to Accuracy, in the ⚠ list, does what **Max Stats** does for that stat alone: it unlocks all its nodes on the whole grid and sets the base so both add up to the limit. **Discard** in the sphere grid window takes both back.
- The number next to an overdrive mode is how many more times it is needed, so 0 means learned. Only modes the character can learn are listed, plus any other that is switched on in the save. Aeons have a single fixed mode, so theirs is not shown.
- Abilities are linked to the sphere grid for Tidus to Rikku. Ticking one unlocks its node, and unticking it locks the node. The change shows as pending in the sphere grid window until you save.
- If a save has only one of the two on, the other is switched on when you open it. The bar at the bottom lists what changed. Your file stays as it was until you save.
- Seymour and the aeons aren't on the grid, so their abilities stand alone. So does an ability with no node on the save's grid, such as Full Break on the Original grid.
- Attack, Item, Switch, Escape, Weapon, Armor, Shield, Boost, Dismiss and Defend aren't listed. The game sets them for each character, and the editor keeps them as they are.
- The list on the left keeps the original names. A new name is shown beside the original.
- **Max Stats** unlocks every stat node on the character's sphere grid, then sets each base stat so that base plus nodes reaches the maximum: 99999 HP, 9999 MP and 255 for the rest. On a Standard grid that is base HP 99999 - 19400 = 80599 and base MP 9999 - 1340 = 8659. The nodes show as pending in the sphere grid window until you save. If you change the grid afterwards, press it again. Seymour has no grid, so his base stats get the maximum itself. Aeons get the highest bonus, or keep the one they have if the save doesn't show how much that is. Current HP and MP are filled to the most the character can have with the armor they wear.
- The ⚠ list also shows when someone's current HP or MP is over or under the maximum, armor bonuses included. Putting on Break HP Limit armor raises that maximum and taking it off lowers it, so the line can appear after you change armor. **Fix** sets both to the maximum for everyone. Saving does the same. Seymour and the aeons are left out: the game works out the aeons' HP and MP itself.
- **Overdrive Gauge** fills up to the number after it: 100, or 20 for the aeons. The game never changes that number, so it can't be edited. **Max Stats** fills the gauge. If a save has a gauge over its maximum or another maximum, the ⚠ list says what it will be corrected to. **Fix** does it for everyone, and so does saving.

# Equipment

- You edit a slot, not a fixed item. Changing its character picks a compatible item and keeps the abilities.
- **Keep character, type and look in step** moves the name and look along when you change the character or type. Picking another character's look switches the character. Untick it to set each field on its own.
- **Equipped On** offers the item's own character or Nobody. Equipping an item takes off what that character wore before.
- A worn weapon can't be taken off or given to someone else. Equip another weapon on that character first.
- Looks marked ⚠ in the **Appearance** list can freeze or crash a battle.
- Adding an ability raises the capacity if needed. Capacity can't go below the number of abilities.
- The ability lists only offer what fits a weapon or an armor. **Show all abilities** lists the rest.
- **Add a copy** puts the copied item, or the selected one if nothing is copied, in the first free slot. **Paste** replaces the item in the selected slot, but not who wears it.

# Items

- Each item has one line of up to 99. The lists leave out items that are already on another line.
- **Add item…** uses the first empty slot. To have more of an item you own, change the quantity on its line.
- If a save has an item on several lines, **Combine duplicates** adds them up on the first line. Anything over 99 is lost.
- **Set owned items to 99** only raises what you have. **Get 99 of Every Item** replaces the whole inventory.

# Misc / Flags

- A half-ticked box controls several flags that disagree in the save. Clicking it sets them all.
- A box marked **+** changes related values too. Hover the **+** for details.
- The buttons under **Actions** change the open save at once. Only **New Game+** asks first.
- **New Game+** is a Chapter Skip back to the opening. It also takes away key items, except the Al Bhed primers, so Al Bhed is still translated.

# Sphere Grid

- With a character picked at the top, click a node to unlock or lock it for them. In the node list, the tick box does the same, and the name only moves the map there.
- Clicks wait as pending changes, even if you close the window, until you save. A dashed teal ring will unlock, a dashed red one will lock.
- **Discard** drops the pending changes, including abilities ticked on the Characters tab. After **Max Stats** it also puts the base stats, HP and MP back. It does not undo the **Actions** menu, which changes the open save at once; only **Revert** in the main window does.
- **Save all** writes the whole file, including edits from the other tabs.
- Clicking a lock removes it for everyone and leaves an empty node when you save. Click it again before that to keep it.
- Unlocking an ability node teaches the ability, and locking it takes the ability away.
- Changing, deleting or scrambling ability nodes changes what characters know: they have the abilities on their unlocked nodes.
- Empty nodes can't be unlocked.
- To move a character, type the node number in **Standing on node**.
- The mouse wheel zooms, and dragging with the right or middle button moves the map.

# Blitzball

- A player is on one team at a time. Picking someone from another team swaps the two players. A free agent gets a 10-game contract, which you can change.
- **Save all** writes the whole file, including edits from the other tabs and windows.
- Every team keeps at least six players, and Tidus always stays with the Besaid Aurochs. Wakka can come and go, but no other team can have him.
- The level opens the technique slots, at levels 3, 7, 12, 20 and 30. A technique in a slot that isn't open stays there until it opens. Experience is separate.
- Equipping a technique the player hasn't learned also teaches it. Forgetting one takes it off.
- **Learned** means the player has the technique and can equip it. **Tech Find** is a prize that lets a player learn a technique they normally couldn't. They still have to Techcopy it in a match.
- Changing a bracket team or a winner clears the later results that no longer fit. The teams for third place follow from round 2.
- To start round 2 or 3 of a tournament, pick the winners of the earlier rounds first.
- **Tech Find** is marked **untested** because no save checked so far had one, so try it on a copy.
- Changing the league round doesn't change which teams play next.
- **Import players from another save** replaces all players and rosters. League standings, the bracket, prizes and total wins stay.

# Chapter Skip

- The list is built into the editor. None of the game's own files are opened.
- **You are here** marks the point your save has most likely reached, judged by its story progress, room and flags.
- **111, Omega Ruins**, is a bonus area. It sets the story to just before the battle with Sin and has the highest goals for the party.
- A skip replaces the place, story progress, flags, opened chests and party. Stats, sphere grid, equipment, items, gil, play time and names stay yours.
- Key items and Al Bhed primers from that point are added to yours.
- Blitzball data is replaced, unless your save and the chosen point are both after the Luca tournament.
- Chests that count as opened don't give you what was in them.
- Skipping back works too. Key items, primers, stats and equipment you have now stay, including ones from later in the story.
- If you skip ahead and your party is behind the level expected there, you choose how to catch up:
  - **Do it yourself** adds nothing.
  - **Add levels and spheres** gives you both, to spend on the grid in the game.
  - **Auto-build** spends all sphere levels for you, including any saved up. Characters follow their own path first, then the one they usually take next. It takes no spheres from you, opens locks only on the way, and skips Luck nodes. The new nodes are pending in the Sphere Grid window until you save, and **Discard** there drops them. Current HP and MP are filled up to match the new nodes; **Discard** puts them back too.
- Use **Save As** with an unused slot to keep your original save.
