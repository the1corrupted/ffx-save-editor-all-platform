# Files and saving

## Starting out

- **Open detected saves folder** takes you straight to the game's saves. The button only shows if the editor found that folder. If there are several, it takes the one with the latest save.
- **Generate me a save** makes a new save and never replaces one you have. While a save is open, the same menu is under **New** at the top.
- **New game** starts at Baaj Temple, with only Tidus in the party. You pick the Standard or Expert sphere grid. It is a Steam save in English. Both kinds load in the game. The Standard one has been played into the first battle so far.
- **New Game+** starts the story over with what you have earned in another save. See below.
- **Unsaved changes:** if you open or make another save, the editor asks whether to save them first.
- **"This save may be damaged"** means the file's contents don't match its built-in check. You can still open it, but keep a copy of the original.

## New Game+

This makes a copy of a save and takes the story back to the opening. The save it comes from stays as it is. Changes you haven't saved aren't in the copy.

- **You keep** stats, sphere grid, equipment, items, gil, the number of battles and Al Bhed primers.
- **You lose** story and side quest progress, party members, blitzball progress and all other key items. Chests are closed again.
- Rikku and Shiva are "????" again until the story gives their names, unless you renamed them.

## Saving

- **Save** writes your changes from every tab and window at once.
- **A yellow warning asks first.** If the ⚠ list has a yellow line, saving and exporting ask whether to go on. The list says what is wrong, and you can use it while the question is open. The other save buttons are off until you answer. **Cancel** goes back to editing. After **Save anyway**, the same warning doesn't ask again until you open a save. Gray warnings never ask.
- **A changed file asks first.** If the game or another program wrote the file while you had it open, **Save** asks before it replaces that version. Your edits stay as they are until you answer. **Save As** keeps both.
- The first time you save over a file, the original is kept next to it with `.bak` at the end of its name, just as it was when you opened it. To get it back, delete the edited file and take `.bak` off the copy's name.
- **Files that aren't Final Fantasy X saves** can't be opened.
- **Save As** keeps your original as it is. After that you are editing the new file. It suggests the next number up. If you replace another file, that one gets a `.bak` copy too.
- **Save numbers:** the game's load screen only shows saves up to `ffx_199`, so the editor stops there too. If every number is taken, a warning asks you to move a save to another folder first. **Save As** can still go on from there, to replace a save or use another folder.
- **Saving corrects nothing by itself.** What looks wrong is in the ⚠ list, where **Fix** corrects it.

## Taking changes back

- **Undo** and **Redo** are the two arrows at the top right, or Ctrl+Z and Ctrl+Y. Point at an arrow to see what it will change. While you type in a text box, the keys undo your typing first.
- One action is one step, even if it changes a lot, such as **Max Stats**. At least the last 200 steps are kept, until you open another save.
- **Revert** goes back to the save as you last opened or saved it. You can undo that too. It doesn't read the file again: if the game has written a newer save, use **Open** to get it.
- **Discard**, in places such as the abilities list and the sphere grid, drops only the changes made there.

## What you have changed

**Unsaved** at the bottom sums up what will be saved. Click it for the full list:

- **+** went up or was gained.
- **−** went down or was lost.
- **~** is simply different, such as a new name.

An ability learned from the sphere grid is counted under the sphere grid.

## Comparing two saves

**Details**, then **Compare**, lists what differs between the open file and another save. It goes from the one with less game time to the one with more. Changes you haven't saved aren't counted.

- **Clone** copies one difference from the other save into the open one. Point at a line to see the button.
- **✔** marks what the open save already has.
- Cloned equipment goes into a free slot.
- The story, blitzball and unmapped values can't be cloned. For the story, use **Chapter Skip**.
- The other save is never changed. Closing Details also closes it.

This is also a way to find out what an unknown value does. Save in the game, do one thing, save in another slot, and compare the two. **Unmapped values** in the list are parts of the save the editor has no field for.

## Loading the save in the game

- **Save as** (the language box) should match the language your game runs in. If it doesn't, the game resets the characters' names, except those you changed yourself.
- **Export** makes a copy for another console or PC and leaves your open file alone. Exports for Switch, PS3 and Vita are based on older tools and haven't been checked against real saves. Exports for PS2 haven't been tried on a PS2. Keep a backup.
- **A PS2 save with English names** counts as English when you export it, unless you pick another language.

# Warnings

A **⚠** button appears near the top right when something in the save looks wrong. Click it for the list, then click a line to go to the problem.

- **Yellow** can cause trouble in the game, such as a stat, HP or MP over its limit, an overdrive gauge over its maximum or too small for an overdrive, a missing overdrive, a weapon look that can freeze a battle, or the same item listed twice.
- **Gray** means nothing is broken, but you may want to look at it.

**Fix** and **Combine** solve the problem for you. Point at the button first to see exactly what it will do. If a line has no button, change it yourself or leave it.

An **amber number** is higher than the editor normally allows. It is left alone until you change it.

Warnings about stats, HP and MP are explained under **Characters**.

# Characters

The **mainline characters** are Tidus, Yuna, Auron, Kimahri, Wakka, Lulu and Rikku. Seymour and the aeons aren't on the sphere grid, so some things work differently for them.

## Stats

You edit the number in the box. The numbers around it show how the total adds up:

- **Mainline characters:** sphere grid + base = total. The sphere grid part comes from the nodes they have unlocked.
- **Seymour:** the same, but his sphere grid part is always 0.
- **Aeons:** base + Aeon's Soul bonus = total. See **Aeon base stats** below.

The game doesn't count anything above these totals:

- **Strength to Accuracy:** 255.
- **HP:** 9,999, or 99,999 with **Break HP Limit** armor.
- **MP:** 999, or 9,999 with **Break MP Limit** armor.
- **Aeons** have the higher HP and MP limits without any armor.

Armor with HP +% or MP +% counts in the total too. Point at the total to see the whole sum, with what the armor adds.

**Strength +%, Magic +%, Defense +% and Magic Def +%** on gear are not in the total, because they change the damage in battle and not the stat. Point at the total to see how much they add up to.

## Recommended maximum

This is the highest base for Strength to Accuracy that stays within 255, even once every node of that stat is unlocked. It is 255 minus all those nodes. The Strength nodes on the Standard grid add up to 172, so there it is 255 - 172 = **83**. Other grids give other numbers.

- **Gray ⚠:** the base is above it, so nodes unlocked later may be wasted.
- **Yellow ⚠:** the total is already over 255.
- **No ⚠** shows while the base is what the character starts the game with. A full grid can go past 255 in normal play, and the game stops there.
- **Fix** unlocks every node of that stat and lowers the base to match, but never below its starting value.

## HP and MP warnings

- **Base HP or MP goes over the limit.** Equip Break Limit armor, or lower the base to the number shown. **Fix** goes further: it sets the base to what the character starts the game with, such as 520 HP for Tidus.
- **HP or MP stops at the lower limit** without Break Limit armor. There is no **Fix**, because the nodes alone already reach it. This is normal after **Max Stats**.
- **The highest base that counts**, with every node unlocked and Break Limit armor on, is the limit minus those nodes. The HP nodes on the Standard grid add up to 19,400, so there it is 99,999 - 19,400 = **80,599**. **Max Stats** sets that.
- **Current HP or MP** can't be set above the maximum shown beside it. When a base stat, armor or the sphere grid changes that maximum, a full character stays full, and anyone else only comes down to a lower one. The aeons follow Yuna in the same way.
- **A save that was opened** can still have current HP or MP that is too low or too high. **Fix** sets it to the maximum. Too high is yellow. Too low is gray, because it is normal after a battle.
- **Several gray stats** of one character share a line. Point at it to see each of them. **Fix** corrects them all at once.

## Hidden fields

Some fields never matter, so they are hidden: **Poison Damage %** for everyone, and the sphere levels, AP and battles fought of an **aeon**, who has no use for them. Tick **Advanced Override** under **More** to see and edit them.

## Aeon base stats

The game doesn't keep an aeon's base stats. It works them out from Yuna's stats and the number of battles fought when it loads the save, so they change when she does. Point at the question mark beside a stat to see the numbers of your save.

- **A percentage of Yuna's own stat.** It is different for each aeon and stat. Bahamut's Strength gets 160% of hers.
- **A share of all her stats added up:** her HP ÷ 100, her MP ÷ 10 and her other stats without Luck. Bahamut's Strength gets a seventh of that.
- **The two together** are the base. With 5 Strength and 138 in all, Yuna gives Bahamut 8 + 19 = **27**.
- **The minimum** counts instead if it is higher. It goes up with the battles you have fought, up to 600, so an aeon gets stronger even if Yuna is weak. For Bahamut's Strength it is **41** from 420 battles on.
- **Luck** is simply Yuna's.
- **Yuna's sphere grid** counts. HP +% and MP +% on her armor don't.
- **Advanced Override**, under **More**, lets you edit the base. What you type goes into the save as it is and leaves the bonus alone.

## Aeon's Soul bonus

This is what you gave the aeon with Aeon's Soul. You can always edit it.

A gray ⚠ means at least one use of Aeon's Soul does nothing, because the total is over the limit. The last use that counts can go slightly over, which is fine. If Bahamut has a base Strength of 129, the highest bonus that counts is 255 - 129 = **126**. **Fix** lowers the bonus to that.

## Max Stats

- **Mainline characters** get every stat node on the grid, and a base that fills up the rest. On the Standard grid that is 83 Strength, 80,599 HP and 8,659 MP.
- **Seymour** gets the highest base, and **aeons** get the highest bonus they can use.
- If you change the grid afterwards, press it again.
- **Max Base Stats**, under **More**, does it without touching the grid: the base makes up for the nodes the character has now. It leaves sphere levels, AP, the overdrive gauge and enemies defeated alone.

## Abilities

- For mainline characters, an ability and its sphere grid node go together. Adding the ability unlocks the node, and removing it locks the node.
- If a save has only one of the two, the editor turns on the other when you open it, and tells you so.
- An ability that your grid has no node for, such as Full Break on the Original grid, changes on its own.
- **Yojimbo and the Magus Sisters** (Cindy, Sandy and Mindy) can't learn new abilities in the game. You can change theirs here, but nobody has tested whether it works, so try it on a copy. A gray ⚠ shows when they have any, and **Fix** removes them.
- Commands every character gets from the game, such as Attack, Item and Defend, aren't listed.

## Overdrives

- Tick an **overdrive** to teach it. The same boxes are under **Misc / Flags**, **Battle Commands**. The last one can't be unticked, because in the game nobody is ever without one.
- **Lulu's Furies** follow her Black Magic, so you can't tick them. Teach her a spell and she gets its Fury. Remove the spell and the Fury goes too. If she has no Black Magic at all, she keeps Fire Fury.
- If Lulu knows a spell but not its Fury, the editor adds the Fury when you open the save, as the game does. A gray ⚠ shows when she has a Fury without its spell, and **Fix** removes it.
- **Energy Blast** is Valefor's optional second overdrive.
- **Yojimbo** shows his **Compatibility** instead, which helps decide what he does in battle. The **mode** is the answer you gave when he asked what you want of him. **Answered his question** is on once you have answered, even if you didn't hire him. If you turn it off before hiring him, he asks again.
- The number beside an **overdrive mode** is how many more times its condition must happen in battle before it is learned. **0** means learned. Ticking a mode sets it to 0, and unticking it brings the old number back.
- Picking an **Overdrive Mode** at the top also learns it, if it wasn't learned yet. Picking another one undoes that and brings the old number back. A mode that was already learned, or that you ticked yourself, stays learned.
- With **Advanced Override** ticked under **More**, a character's **Overdrive Mode** also offers the modes that the game never gives them, such as **Aeons Only**. They get a yellow ⚠, because what they do for a character is untested.
- Point at a mode to see how it fills the gauge.
- Only modes the character can learn are listed. Aeons always use the same one, so they have no list.
- A full **overdrive gauge** is 100, or 20 for an aeon. Every save has those maximums, so they are locked. Tick **Advanced Override** under **More** to edit the maximum. The gauge itself can be set up to the maximum shown beside it. An overdrive costs the same 100, or 20 for an aeon. With a **lower** maximum the bar can look full, but the overdrive doesn't happen and the turn is skipped, so it gets a yellow ⚠. In a test, Tidus's overdrives failed at 50 / 50. A **higher** maximum works and gets a gray ⚠: Yuna's overdrive was ready at 100 / 200. **Fix** puts the usual maximum back. After that, a gauge that was low has to fill up again.
- **Overdrives Charged** counts how often the gauge has filled up in battle, not how often an overdrive was used.

## Summoning animation

- An aeon's summoning animation is long the first time and short after that. Untick **Summoned before** to see the long one again. The game ticks it once you summon the aeon.
- **Cindy, Sandy and Mindy** are summoned together, so they share one box.

## Party

- **Party order** is for the whole save, not for the selected character.
- **To add someone**, pick them in the empty slot at the end. That enables them too. Setting their **Activation** to **Enabled** does the same. **Set Activation** with **Enabled** adds all seven mainline characters and Seymour. This is also how you bring people back after **Only Tidus In Party**.
- **To take someone out**, set their slot to **Nobody**, and those behind them move up. Mainline characters become **Inactivated** and Seymour **Disabled**. Turning off their **Activation** does the same.
- **To replace someone**, pick another name from the top of the list in their slot. It offers mainline characters who are **Enabled** but not in the party. Whoever you replace is turned off.
- **Someone always stays.** You can't turn off the last one in the party, and slot 1 can't be Nobody. If you turn everyone off with **Set Activation**, the first one in the party stays enabled.
- **To change the order**, press **↔** to swap two neighbors. In a party of three or more, you can also pick someone from another slot, below the line in the list, and the two trade places. Swapping doesn't change anyone's **Activation**.
- **Story battles** may use their own party, and can change yours.
- **Override** shows all 18 slots and offers everyone. Aeons keep their activation whether you add them or take them out. **Use aeons in the party at your own risk:** Bahamut could fight, but may get only one turn.
- **Gray ⚠:** something in the party is unusual, such as someone who isn't enabled, an aeon, or an empty slot among the first three with someone behind it. If someone is in it twice, **Fix** keeps the first slot.

# Equipment

- **Actions** adds ready-made gear to a free slot. Each party member has weapons for the endgame, overdrives, AP farming and catching monsters, armor for the endgame, survival and stealing, and a blank one of each. There are also the seven celestial weapons as found or, with a blue **+**, at full power. Point at one to see everything about it. It is gray when there is no free slot, or when the character already has that celestial weapon. The story switches for celestial weapons under Misc / Flags stay as they are, so a gray ⚠ shows. **Fix Celestials** there turns on the ones that go with the weapon.
- **Actions › Sort by** moves the items to other slots, by character or by type (weapons and armor), in either direction. Items that tie keep their order, so sort by character and then by type to get both. **Remove Unequipped** removes everything nobody wears, except celestial weapons and the Brotherhood, and sorts the rest by character. Everyone keeps wearing the same gear.
- **Damage Formula, Attack Power and Critical Hit +%** are the same on nearly all gear in the game, so they are locked. Only celestial weapons have another formula, and gear from a few enemies has attack power 18 or critical hit +6% or +10%. **Advanced Override** unlocks them. A gray ⚠ shows for an attack power or critical hit that is not normally in the game, and for a celestial formula on another item. The ⚠ is yellow for an attack power of 200 or more, which could break the damage in battle. **Fix** in the ⚠ list sets the normal values on every item it is about.
- **Changing the character** gives the slot a matching item for the new owner. The abilities stay.
- **Keep character, type and look in step** stops you from making a mismatch, such as Lulu with a sword. Untick it to set each one freely.
- **Looks marked ⚠** can freeze or crash a battle. Avoid them on a party member's gear.
- **Equipping an item** takes off what that character was wearing in its place.
- **A weapon in use** can't be taken off or given away, because everyone always has one. Equip another weapon on that character first. Worn armor does come off when you give it to someone else.
- **Some names appear twice** in the game's list, such as Buckler. They show their code so that you can tell them apart.
- **Capacity** is the number of ability slots. It grows when you add an ability, and can't go below the number of abilities on the item.
- **The question mark** beside an ability shows what it does when you point at it.
- **Show all abilities** also offers weapon abilities for armor, and armor abilities for weapons.
- **The same ability twice** on one item isn't possible, so the lists leave out what it already has. If a save has one like that, **Fix** in the ⚠ list keeps the first and empties the other slot.
- **Delete** empties the selected slot. Worn armor comes off first, but a weapon in use can't be deleted. Neither can the gear of Seymour, the aeons and the Magus Sisters. **Undo** brings the item back.
- **Paste** overwrites the item in the selected slot. An item in use stays with its character, so the name and look change to ones that fit them. **Add a copy** puts it in a free slot and leaves the others alone.

# Items

- **Add item…** lists the items by type, from weak to strong or from common to rare.
- The game keeps each item on **one line of up to 99**. To have more of something you own, change the number on its line. That is why **Add item…** doesn't offer it.
- **To remove an item**, pick **Nothing** on its line. Untick **Hide empty slots** to see all 112 slots.
- If a save has the same item twice, **Combine duplicates** adds them together. Anything over 99 is lost.
- **Actions** starts with what changes the whole inventory:
  - **Get 99 of Every Item** throws out the whole inventory and replaces it with 99 of everything.
  - **Set owned items to 99** fills up what you already have.
  - **Clear Inventory** removes every item but the key items.
- **Sort by** puts the items in order of type, from weak to strong or backwards. This moves them to other slots in the save, so the game shows them in that order too.
- Below that, **Actions** has the menus **Healing**, **Remedies**, **Attack items**, **Spheres** and **Misc** (support items, distillers and Hypello Potion). Each entry adds that many of one item to what you have, up to 99, and **All of these** adds the whole list. An entry is grayed out if there is no empty slot for a new item, or if you have 99 already.
- **Add suggested missing items** finds where your save is in the story and adds what you lack there, by the same table as Chapter Skip: healing items, cures and Key Spheres, and the Power, Mana, Speed and Ability Spheres for the sphere levels your party hasn't spent. It doesn't add gil, battles or sphere levels.
- **Key Items** has an **Actions** menu of its own, above the list:
  - **Get All Key Items** turns on everything except the Cloudy Mirror, which becomes the Celestial Mirror. The primers, crests and sigils are included.
  - **Get All Al Bhed Primers** turns on all 26 primers and leaves your other key items as they are.
  - **Get All Crests and Sigils** turns on all 14, so you can power up the celestial weapons in the game. You need the Celestial Mirror to use them, and this doesn't add it.

# Misc / Flags

Gil, battles fought and play time are at the top of every page. Pick a page in the list on the left.

- A **half-ticked box** stands for several settings, and only some of them are on. Click it to turn them all on.
- A box with a **+** changes other things too. Point at the **+** to see which.
- **Some values change together**, as they do in the game:
  - **Celestial Weapons:** ticking a step also ticks the ones before it and adds the crest or sigil to your key items. Unticking a step also unticks the ones after it, and the key items stay.
  - **Optional Aeons:** ticking one enables them, and unticking one sets their **Activation** to **Inactivated**. It works the other way around too, and the Magus Sisters always go together.
  - **Lightning Dodging:** a prize you have taken is also earned. The total dodges can't be lower than the consecutive ones.
  - **Chocobo Training:** entering a best time ticks **Complete** if it is good enough: at most 12.8 seconds for Wobbly, 16.8 for Dodger and 18.5 for Hyper Dodger. A slower one unticks it. For Catcher you only have to beat the trainer, so any time counts.
  - **Jecht's Spheres:** the number found is counted from the boxes.
  - **Tidus Overdrive Count**, under **Records & Settings**: reaching 10, 30 or 80 teaches Slice & Dice, Energy Rain or Blitz Ace. Ticking one of them raises the count to match, and unticking it lowers the count to just below.
- **Buttons** beside a card's title, such as **Get all**, change that card right away. Use **Undo** to take it back.
- **Collect Again**, under **Side Quests**, brings back the Sandragoras on Bikanel Island or the treasure in the Omega Ruins.
- **Luca Sphere Theater** is the number of music and movie spheres you own. They unlock in a fixed order, so you can't pick single ones.
- **Get all** under **Battle Commands** teaches every overdrive, except the Furies of spells Lulu doesn't know.
- **Rikku's Successful Steals** and **Gil Spent on Bribes** each count towards an achievement.
- Not every value on this tab has been tried in the game, so test bigger changes on a copy.

## Unmapped values

For experiments, not for everyday editing. Open **Advanced**, the last page, then **Show them…**. These are the parts of the save that nobody has fully worked out. **Compare** in the Details window can help you find out more.

- **Field** is the value's name in the editor's own code. Point at it to see its offset.
- **How sure** tells you how much is known about a value: partly understood, a guess, or unknown.
- **Grayed-out bits** already have a proper field elsewhere in the editor. Change them there.
- A wrong value could break the save, so use **Save As** and try it on a copy.

# Sphere Grid

## Unlocking nodes

- Pick a character at the top, then click a node to unlock it for them. Click it again to lock it.
- **In the list**, the tick box unlocks a node. Clicking its name only shows you where it is.
- **To unlock a node for several characters**, right-click it and tick them. The menu stays open until you click elsewhere.
- **Ability nodes** teach the ability when unlocked, and take it away when locked.
- **Empty nodes** can't be unlocked.
- **Lv. 1 to 4 Locks** are removed for everyone when you click them, as with a Key Sphere in the game. An empty node is left behind. Click again to keep the lock.
- **An empty node** can be filled like the game does with its spheres: right-click it, or use the buttons beside the map. HP Sphere and MP Sphere come first, then the other stats. **Clear node** empties a stat node, like a Clear Sphere, and locks it for everyone.
- **Advanced**, beside the map, lists the other types too. **Advanced Override** adds the ability nodes.
- **Yellow ⚠:** an ability isn't where the game has it, is there more than once, or is missing. **Fix** puts every ability back on its own node, for everyone who knows it.

## Moving characters

Right-click a node to move the selected character there.

- **Walk Tidus here** (or whoever is selected) draws a trail in the character's color. Point at it to see the way first.
- **A closed lock** stops the trail, and the lock glows. Open it and the trail goes on. **Walk here and open locks** does both at once.
- **Teleport Tidus here** draws no trail and ignores locks, like a Teleport Sphere. The next walk starts from there. Typing a node number in **Standing on node** does the same.
- Only walking draws a trail. Unlocking and locking nodes doesn't change the trails.
- **Max Stats** draws one trail from where the character starts the game through the nodes it unlocks, up to the first closed locks.
- **To clear trails**, open **Actions** and use **Clear trails** for one character or for everyone.

## Marked nodes

Nodes you have changed get a ring:

- **Dashed teal ring:** will be unlocked.
- **Dashed red ring:** will be locked.
- **Dashed yellow ring:** will have new contents.
- **Dashed trail:** will be drawn.
- **The line at the bottom** sums up what is marked. Click it for the full list in File details.
- **Discard** drops all marked nodes, new contents and moves. It also takes back abilities you changed and **Max Stats** you used on the Characters tab.

The **Actions** menu is different. Except for **Reset All Nodes** and clearing trails, it changes the grid right away, and **Discard** doesn't take it back. Use **Undo** for that.

**Reset All Nodes** gives every node what it has in a new game, locks included. Everyone keeps the nodes they unlocked and stays where they are.

**Be careful with changing, deleting or scrambling ability nodes.** Characters know the abilities on the nodes they have unlocked, so a different node means a different ability.

## Finding your way

- **To find a character**, pick them at the top. The map moves to the node they stand on. Everyone has a pin with their initial.
- **To find a node**, type its number or type above the list, then click its name.
- **Small dots** around a node show who else has it. **Fit** shows the whole grid.
- **Clean empty nodes** removes unlocks from nodes with nothing in them, which only edited saves have.

Use the mouse wheel to zoom. Hold the left or middle button and drag to move the map. A small slip of the mouse still counts as a click.

# Blitzball

## Techniques

- **Learned** means the player has the technique and can equip it.
- **Tech Find** is a prize. It lets a player learn a technique they normally couldn't, but doesn't teach it. They still have to **Techcopy** it from an opponent in a match.
- Tech Finds are marked **untested** because no save checked so far had one. Try them on a copy.
- Equipping a technique also teaches it. Removing it from **Learned** also unequips it.
- In the game, Tidus learns the **Jecht Shot** only after winning the challenge on the S.S. Winno. A gray ⚠ shows when he knows it without that story flag, and **Fix** turns the flag on. The flag only changes what Yuna says afterwards. The technique works either way.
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

# Monster Arena

- **Fiends** has how many of each fiend you have caught, by area, and the creation each area leads to.
- **Creations** has the 35 fiends the arena's owner makes. Point at the progress of one to see what it still needs.
- **Catch** adds the fiends a creation still needs. In the game, talk to the owner: he creates it and gives you the reward.
- **Ticking a creation** unlocks it right away, but you don't get the owner's reward for it.
- **Beaten** counts towards **Nemesis**, which needs 10 of every fiend and all the other creations beaten.
- **Talked to the owner** is your first conversation with him, where you agree to catch fiends. It opens the side quest.
- **Arena reopened** is ticked once you bring the owner one of each fiend in the Calm Lands. You can also tick it here.
- **Fix** shows up if the owner thinks he already made a creation that isn't there to fight, as after a Chapter Skip in older versions of the editor. He can then make it again.

# Chapter Skip

Moves your save to another point in the story, forward or back. **You are here** is the editor's best guess of where the save is now.

**111, Omega Ruins** at the end of the list is an optional area. It puts the story just before the battle with Sin, so coming from a later point it takes you back a little. **Auto-build** makes the strongest party there.

## What a skip does

- **Changes:** where you are, the story and who is in the party. Everything the game remembers about places is set as it was at that point too: conversations you have had, rooms and puzzles, opened chests and side quests.
- **Keeps:** stats, sphere grid, equipment, items, gil, play time, names and everything in the Monster Arena. If the arena hasn't reopened in your save, it stays closed until you reopen it, in the game or in the **Monster Arena** window.
- **Anima, Yojimbo and the Magus Sisters** stay as they are too. If you have them, you keep them. If not, you can still get them in the game, once the story lets you. **Side Quests** on the **Misc / Flags** tab has the boxes for all of that, and the **Characters** tab turns an aeon on.
- **Temple treasures for Anima** and the seal at Baaj Temple also stay. To count them as found, tick them under **Side Quests** on the **Misc / Flags** tab.
- **Adds:** key items and Al Bhed primers you would have by then. If you skip back, you keep the ones you have.
- **Blitzball** is replaced too, unless your save and the point you pick are both after the Luca tournament.
- **Rikku and Shiva** are called "????" until the story gives their names, so a skip shows or hides them to match. A name you chose yourself stays.
- **Chests** you would have opened by then are empty, and you don't get what was in them.

Use **Save As** afterwards with an unused slot, so your original save stays as it is.

## If you are behind

When you skip ahead, the editor compares your sphere levels and supplies with what you would normally have at that point. If you are short of something, you choose how to catch up. The game has no character levels, so the editor counts the sphere levels someone has earned, spent or not. Auron starts at 12 and Rikku at 25.

- **Do it yourself** adds nothing.
- **Add levels and spheres** gives you both, to spend on the grid in the game. The game holds 99 of each sphere, so after a very long skip there may be too few.
- **Auto-build** spends the levels for you, along with any you had saved up, and tops up your supplies.
  - Each character follows their own path first, then the one they usually take next.
  - It uses none of your spheres and skips Luck nodes. It only opens locks that are in the way.
  - Gil, healing items and the number of battles are raised to match that point. Nothing is taken away, and you see the list before you choose. Rare items such as Elixirs aren't added.
  - More battles also make your aeons stronger.
  - **Discard** in the Sphere Grid window takes the new nodes back.
