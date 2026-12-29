"""Generate src/tables.rs from tools/out/option_tables.json (run extract_tables.py first)."""
import json

from celestial import NAMES as CELESTIAL_NAMES

T = json.load(open('tools/out/option_tables.json'))
by = {t['line']: t for t in T}
NAMES = {
 894: ('PARTY_MEMBERS', 'Character ids as stored in the party-order slots (15768+). 0xFF means nobody.'),
 914: ('ACTIVATION', 'Character activation byte (offset 0 of each character block).'),
 915: ('OVERDRIVE_MODES', 'Overdrive mode byte (22084 + 148*character).'),
 1061: ('DAMAGE_FORMULAS', 'Weapon damage formula (equipment record +8).'),
 1062: ('AUTO_ABILITY_SLOTS', 'Weapon auto-ability capacity.'),
 1063: ('EQUIPMENT_APPEARANCE', 'Equipment appearance (two byte code, high byte first).'),
 1064: ('AUTO_ABILITIES', 'Auto-abilities (two byte code, high byte first).'),
 1249: ('ITEMS', 'Inventory items and special items. Codes are [type, index]; memory order is index then type.'),
 1546: ('BLITZ_PLAYERS', 'Blitzball players.'),
 1547: ('BLITZ_TECHNIQUES', 'Blitzball techniques.'),
 1549: ('BLITZ_PRIZES', 'Blitzball prizes (two byte codes).'),
 2240: ('BLITZ_LEAGUE_STATUS', 'Blitzball league progress.'),
 2250: ('BLITZ_TEAMS', 'Blitzball teams.'),
 2251: ('BLITZ_TOURNAMENT_STATUS', 'Blitzball tournament progress.'),
 2303: ('SPHERE_GRID_NODES', 'Sphere grid node contents (code is the node byte).'),
 2419: ('CACTUAR_QUEST_STATUS', 'Cactuar side-quest progress.'),
 2429: ('YOJIMBO_MODES', 'Yojimbo compatibility mode.'),
}
CHARS = ['TIDUS', 'YUNA', 'AURON', 'KIMAHRI', 'WAKKA', 'LULU', 'RIKKU']
# Names the Java editor had wrong, as the Steam version's English text spells them (item.bin, a_ability.bin, w_name.bin).
# By Java line, then the wrong name.
FIXED_NAMES = {
 # Yojimbo's compatibility mode is the answer he was given, in the words of the game.
 2429: {'1': '1: To train as a summoner', '2': '2: To gain the power to destroy fiends', '3': '3: To defeat the most powerful of enemies'},
 1064: {'Beserk Ward': 'Berserk Ward', 'Beserkproof': 'Berserkproof'},
 1249: {'Sleeping Grenade': 'Sleeping Powder', 'Poison Gem': 'Poison Fang', 'Door To Tomorrow': 'Door to Tomorrow'},
 1034: {'Force Saber': 'Force Sabre', "Soldier's Saber": "Soldier's Sabre", 'Fencing Saber': 'Fencing Sabre'},
 1035: {'Saviour Ring': 'Savior Ring'},
 1038: {'Recovery Armguard': 'Armsling'},
 1039: {'Black Bangle': 'Black Ribbon'},
 1040: {'Mage Masher': 'Mage Husher'},
 1549: CELESTIAL_NAMES,
}
for line, names in FIXED_NAMES.items():
    for wrong, right in names.items():
        found = [it for it in by[line]['items'] if it['name'] == wrong]
        assert len(found) == 1, f'{wrong}: {len(found)} entries'
        found[0]['name'] = right
HEADER = open('tools/tables_header.rs').read()

# The Java source spells the arrow in "Overdrive \\u2192 AP" as an escape; "->" shows in every font.
def esc(s): return s.replace('\\u2192', '->').replace('\\', '\\\\').replace('"', '\\"')

out = [HEADER]
def emit(name, doc, t, src):
    items = t['items']
    out.append(f'/// {doc} (Java line {src}, {len(items)} entries)' if doc else f'/// Java line {src}, {len(items)} entries')
    out.append(f'pub static {name}: &[Entry] = &[')
    row = []
    for it in items:
        row.append('Entry::new("%s", &[%s])' % (esc(it['name']), ', '.join(str(b) for b in it['bytes'])))
        if len(', '.join(row)) > 96:
            out.append('    ' + ', '.join(row) + ','); row = []
    if row: out.append('    ' + ', '.join(row) + ',')
    out.append('];\n')
for line, (name, doc) in NAMES.items():
    emit(name, doc, by[line], line)
for i, l in enumerate(range(1034, 1041)):
    emit(f'EQUIPMENT_{CHARS[i]}', f'All equipment {CHARS[i].title()} can hold, weapons and armor (two byte codes)', by[l], l)
out.append('/// Equipment lists in character order (Tidus, Yuna, Auron, Kimahri, Wakka, Lulu, Rikku).')
out.append('pub static EQUIPMENT_BY_CHARACTER: [&[Entry]; 7] = [' + ', '.join(f'EQUIPMENT_{c}' for c in CHARS) + '];\n')
open('src/tables.rs', 'w').write('\n'.join(out))
print('wrote src/tables.rs')
