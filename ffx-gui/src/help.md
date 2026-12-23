# Files and saving

Your file is only changed when you save. Until then you can try anything and take it back.

## Starting out

- **Open detected saves folder** takes you straight to the game's saves. The button only shows if the editor found that folder.
- **Generate me a save** makes a new Steam save at the start of the story, at Baaj Temple, with only Tidus in the party. You pick the Standard or Expert sphere grid. It never replaces a save you have. It hasn't been tested in the game yet.
- **"This save may be damaged"** means the file's contents don't match its built-in check. You can still open it, but keep a copy of the original.

## Saving

- **Save** writes your changes from every tab and window at once.
- The first time you save over a file, the original is kept next to it with `.bak` at the end of its name. To get it back, delete the edited file and take `.bak` off the copy's name.
- **Save As** keeps your original as it is. After that you are editing the new file.
- Saving also corrects a few things by itself, and a note tells you when you open a save that needs it:
  - Everyone who has joined, except Seymour, gets full HP and MP.
  - An overdrive gauge with an impossible value is fixed.
  - Anyone without a single overdrive, or with a battle command such as Swordplay switched off, gets it back.

## Taking changes back

- **Undo** and **Redo** are the two arrows at the top right, or Ctrl+Z and Ctrl+Y. Point at an arrow to see what it will change. While you type in a text box, the keys undo your typing first.
- One action is one step, even if it changes a lot, such as **Max Stats**. At least the last 200 steps are kept, until you open another save.
- **Revert** drops everything you haven't saved. You can undo that too.
- **Discard**, in places such as the abilities list and the sphere grid, drops only the changes made there.
- Undoing something you have already saved doesn't change the file. Save again to make it final.

## What you have changed

**Unsaved** at the bottom sums up what will be saved. Click it for the full list:

- **+** went up or was gained.
- **−** went down or was lost.
- **~** is simply different, such as a new name.

An ability learned from the sphere grid is counted under the sphere grid.

## Comparing two saves

**Details**, then **Compare**, lists what differs between the open file and another save. It goes from the one with less game time to the one with more. Changes you haven't saved aren't counted.

- **Clone** copies one difference from the other save into the open one. Point at a line to see the button. It counts as an unsaved change, so you can undo it.
- **✔** marks what the open save already has.
- Cloned equipment goes into a free slot.
- The story, blitzball and unmapped values can't be cloned. For the story, use **Chapter Skip**.
- The other save is never changed. Closing Details also closes it.

This is also a way to find out what an unknown value does. Save in the game, do one thing, save in another slot, and compare the two. **Unmapped values** in the list are parts of the save the editor has no field for.

## Loading the save in the game

- **Save as** (the language box) should match the language your game runs in. If it doesn't, the game resets the characters' names, except those you changed yourself.
- **Export** makes a copy for another console or PC and leaves your open file alone. Exports for Switch, PS3 and Vita are based on older tools and haven't been checked against real saves. Exports for PS2 haven't been tried on a PS2. Keep a backup.

# Warnings

A **⚠** button appears near the top right when something in the save looks wrong. Click it for the list, then click a line to go to the problem.

- **Yellow** can cause trouble in the game, such as a stat over its limit, a weapon look that can freeze a battle, or the same item listed twice.
- **Gray** means nothing is broken, but you may want to look at it.

**Fix** and **Combine** solve the problem for you. Point at the button first to see exactly what it will do. If a line has no button, change it yourself or leave it.

An **amber number** is higher than the editor normally allows. It is left alone until you change it. Only HP, MP and overdrive gauges are corrected when you save.

Warnings about stats, HP and MP are explained under **Characters**.

# Characters

## How stats add up

For Tidus to Seymour, each stat has three numbers: **sphere grid + base = total**.

- **Sphere grid** is what the character gets from the nodes they have unlocked. Change it in the Sphere Grid window. Seymour isn't on the grid, so his is 0.
- **Base**, in the box, is the part you edit here.
- **Total** is what the character has in the game. It stops at **255**. HP and MP have their own limits and also count armor, so their total can differ from the sum of the other two. Point at the total to see how it adds up.

## Recommended maximum: Strength to Accuracy

This is the highest base stat that can never go over 255, even if the character unlocks every node of that stat later.

- **How it is worked out:** 255, minus all nodes of that stat on the grid.
- **Example:** the Strength nodes on the Standard grid add up to 172. 255 - 172 = **83**.
- The number is different on the Expert grid, or on a grid you have edited.
- **Gray ⚠:** the base stat is above this number. That does no harm now, but nodes unlocked later may be wasted.
- **Yellow ⚠:** the total is already over 255.
- **Fix** unlocks every node of that stat and sets the base so that both add up to 255.

## HP and MP

How high these can go depends on the armor the character is wearing:

- **Normal armor:** 9999 HP and 999 MP.
- **Break HP Limit** armor: 99999 HP.
- **Break MP Limit** armor: 9999 MP.

A gray ⚠ beside the base stat means it was raised so high that the game can't count all of it. The warning adds up the base stat, the unlocked nodes and any HP +% or MP +% on their armor. You can solve it in one of these ways:

- **Equip the Break Limit armor** to use the high value.
- **Fix** puts the base stat back to what the character starts the game with, such as 520 HP and 12 MP for Tidus. The nodes stay.
- **Set it yourself** to the highest number that still fits, which the warning often shows. With 120 MP from nodes and normal armor, that is 999 - 120 = **879**.

After **Max Stats** there may be no **Fix**, because the nodes alone reach the limit. Then the ⚠ only tells you to equip the armor, and goes away once you do.

**Current HP and MP** follow the armor too. If you put Break Limit armor on or take it off, a warning may say they are too low or too high. **Fix** sets them right, and so does saving.

## Max Stats

- **Tidus to Rikku:** unlocks every stat node on their sphere grid, then sets the base stats so that both add up to the limit: 99999 HP, 9999 MP and 255 for the rest. That is why, on the Standard grid, base Strength becomes 83, base HP 80599 and base MP 8659. HP and MP need the Break Limit armor to count in full.
- **Seymour** isn't on the sphere grid, so his base stats go straight to the limit.
- **Aeons** get the highest bonus that still counts. See below.
- If you change the grid afterwards, press it again.
- To take back the nodes and the stats that go with them, press **Discard** in the Sphere Grid window before you save.

## Aeons

Aeons have three numbers too: **base + Aeon's Soul bonus = total**. For example, 129, 200 and 255.

- **Base** comes from Yuna's stats and the number of battles fought, as in the game. You can't edit it, but it changes as soon as you change Yuna. Luck is the same as Yuna's.
- **Bonus**, in the box, is what the aeon was given with Aeon's Soul. This is the part you edit.
- **Total** stops at 255, 99999 HP or 9999 MP. In the example, 129 + 200 is 329, so everything above 255 does nothing.
- **Highest useful bonus:** the limit, minus the base. With a base of 129 that is 255 - 129 = **126**.
- **Gray ⚠:** the bonus is higher than that. It does no harm, and **Fix** lowers it to the highest that counts.

Aeons don't use the sphere grid or armor, so they can go over 9999 HP without Break HP Limit.

## Abilities

- For Tidus to Rikku, an ability and its sphere grid node go together. Adding the ability unlocks the node, and removing it locks the node.
- If a save has only one of the two, the editor turns on the other when you open it, and tells you so.
- Seymour and the aeons aren't on the grid, so only the ability itself changes. The same goes for an ability that your grid has no node for, such as Full Break on the Original grid.
- **Yojimbo and the Magus Sisters** (Cindy, Sandy and Mindy) can't learn new abilities in the game. You can change theirs here, but nobody has tested whether it works, so try it on a copy. A gray ⚠ shows when they have any, and **Fix** removes them.
- Commands every character gets from the game, such as Attack, Item and Defend, aren't listed.

## Overdrives

- Tick an **overdrive** to teach it. The same boxes are under **Misc / Flags**. The last one can't be unticked, because in the game nobody is ever without one.
- **Energy Blast** is Valefor's optional second overdrive.
- **Yojimbo** shows his **Compatibility** instead, which helps decide what he does in battle.
- The number beside an **overdrive mode** is how many more times its condition must happen in battle before it is learned. **0** means learned.
- Only modes the character can learn are listed. Aeons always use the same one, so they have no list.
- A full **overdrive gauge** is 100, or 20 for an aeon. The game never changes that maximum, so it can't be edited.
- **Overdrives Charged** counts how often the gauge has filled up in battle, not how often an overdrive was used.

## Party

- **Party order** is for the whole save, not for the selected character. It offers the main characters who aren't inactivated.
- **Override** lets you put anyone in the party, aeons included. **Aeons as party members haven't been tested**, so try it on a copy.
- After **Only Tidus In Party**, bring someone back by setting their **Activation** to Enabled and adding them to the party order.

# Equipment

- **Changing the character** gives the slot a matching item for the new owner. The abilities stay.
- **Keep character, type and look in step** stops you from making a mismatch, such as Lulu with a sword. Untick it to set each one freely.
- **Looks marked ⚠** can freeze or crash a battle. Avoid them on a party member's gear.
- **Equipping an item** takes off what that character was wearing in its place.
- **A weapon in use** can't be taken off or given away, because everyone always has one. Equip another weapon on that character first.
- **Capacity** is the number of ability slots. It grows when you add an ability, and can't go below the number of abilities on the item.
- **Show all abilities** also offers weapon abilities for armor, and armor abilities for weapons.
- **The same ability twice** on one item isn't possible, so the lists leave out what it already has. If a save has one like that, **Fix** in the ⚠ list keeps the first and empties the other slot.
- **Two strengths of a bonus**, such as Strength +5% and Strength +10%, are fine together. The game makes items like that too. They probably add up, but nobody has tested it.
- **Paste** overwrites the item in the selected slot. **Add a copy** puts it in a free slot and leaves the others alone.

# Items

- The game keeps each item on **one line of up to 99**. To have more of something you own, change the number on its line. That is why **Add item…** doesn't offer it.
- If a save has the same item twice, **Combine duplicates** adds them together. Anything over 99 is lost.
- **Set owned items to 99** fills up what you already have.
- **Get 99 of Every Item** throws out the whole inventory and replaces it with 99 of everything.

# Misc / Flags

- A **half-ticked box** stands for several settings, and only some of them are on. Click it to turn them all on.
- A box with a **+** changes other things too. Point at the **+** to see which.
- **Actions** take effect as soon as you click them. Only **New Game+** asks first. Use **Undo** to take one back.
- The **play time** shown beside the file name is changed here, under **General**, **Game Time**.
- **Monster Arena Captures** is how many of each fiend you have caught, up to 10. **Capture All Monsters** sets them all to 10.
- **Rikku's Successful Steals** and **Gil Spent on Bribes** each count towards an achievement.
- Not every value on this page has been tried in the game, so test bigger changes on a copy.
- **New Game+** starts the story over from the opening.
  - **You keep** stats, sphere grid, equipment, items, gil and Al Bhed primers.
  - **You lose** story and side quest progress, party members, blitzball progress and all other key items.
  - Rikku and Shiva are "????" again until the story gives their names, unless you renamed them.

## Unmapped values

For experiments, not for everyday editing. Open **Advanced** at the bottom, then **Unmapped values**. These are the parts of the save that nobody has fully worked out. **Compare** in the Details window can help you find out more.

- **How sure** tells you how much is known about a value: partly understood, a guess, or unknown.
- **Grayed-out bits** already have a proper field elsewhere in the editor. Change them there.
- A wrong value could break the save, so use **Save As** and try it on a copy.

# Sphere Grid

## Unlocking nodes

- Pick a character at the top, then click a node to unlock it for them. Click it again to lock it.
- **In the list**, the tick box unlocks a node. Clicking its name only shows you where it is.
- **Ability nodes** teach the ability when unlocked, and take it away when locked.
- **Empty nodes** can't be unlocked.
- **Lv. 1 to 4 Locks** are removed for everyone when you click them, as with a Key Sphere in the game. An empty node is left behind. Click again before you save to keep the lock.
- To move a character, type a node number in **Standing on node**.

## Before you save

Clicked nodes are only marked at first, and become final when you save. You can close the window without losing them.

- **Dashed teal ring:** will be unlocked.
- **Dashed red ring:** will be locked.
- **Discard** drops all marked nodes. It also takes back abilities you changed and **Max Stats** you used on the Characters tab.

The **Actions** menu is different. It changes the grid right away, and **Discard** doesn't take it back. Use **Undo** for that.

**Be careful with changing, deleting or scrambling ability nodes.** Characters know the abilities on the nodes they have unlocked, so a different node means a different ability.

## Moving around

Use the mouse wheel to zoom. Hold the right or middle button and drag to move the map.

# Blitzball

## Techniques

- **Learned** means the player has the technique and can equip it.
- **Tech Find** is a prize. It lets a player learn a technique they normally couldn't, but doesn't teach it. They still have to **Techcopy** it from an opponent in a match.
- Tech Finds are marked **untested** because no save checked so far had one. Try them on a copy.
- Equipping a technique also teaches it. Removing it from **Learned** also unequips it.
- **Technique slots** open at levels 3, 7, 12, 20 and 30. A technique in a closed slot waits there until the slot opens.
- Level and experience are set separately. Changing one doesn't change the other.

## Teams

- Picking a player from another team swaps the two players.
- A free agent joins with a contract of 10 games, which you can change. The player they replace becomes a free agent.
- A team always has 6 to 8 players.
- Tidus always plays for the Besaid Aurochs. Wakka can leave them, but can't join another team.

## League and tournament

- Changing the league round doesn't change which teams play next.
- In a tournament, pick the winners of one round before you start the next.
- If you change a team or a winner, later results that no longer fit are cleared.
- **Import players from another save** replaces every player and team. Your standings, bracket, prizes and total wins stay.

# Chapter Skip

Moves your save to another point in the story, forward or back. **You are here** is the editor's best guess of where the save is now.

## What a skip does

- **Changes:** where you are, the story, side quests, opened chests, and who is in the party.
- **Keeps:** stats, sphere grid, equipment, items, gil, play time and names.
- **Adds:** key items and Al Bhed primers you would have by then. If you skip back, you keep the ones you have.
- **Blitzball** is replaced too, unless your save and the point you pick are both after the Luca tournament.
- **Rikku and Shiva** are called "????" until the story gives their names, so a skip shows or hides them to match. A name you chose yourself stays. In Korean and Chinese saves, neither name is changed.
- **Chests** you would have opened by then are empty, and you don't get what was in them.

Use **Save As** afterwards with an unused slot, so your original save stays as it is.

## If you are behind

When you skip ahead, the editor compares your sphere levels and supplies with what you would normally have at that point. If you are short of something, you choose how to catch up:

- **Do it yourself** adds nothing.
- **Add levels and spheres** gives you both, to spend on the grid in the game.
- **Auto-build** spends the levels for you, along with any you had saved up, and tops up your supplies.
  - Each character follows their own path first, then the one they usually take next.
  - It uses none of your spheres and skips Luck nodes. It only opens locks that are in the way.
  - Gil, healing items and the number of battles are raised to match that point. Nothing is taken away, and you see the list before you choose. Rare items such as Elixirs aren't added.
  - More battles also make your aeons stronger.
  - The new nodes wait in the Sphere Grid window until you save. **Discard** there takes them back.
