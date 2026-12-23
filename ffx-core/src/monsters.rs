//! The monsters: the Monster Arena's captured counts, and the name behind each bit of "monsters met" and "defeated".
//!
//! Names and numbers are from the game's monster data in Grayfox96/FFX-RNG-tracker (MIT). Which fiend lives where
//! is from guides to the Monster Arena.

use crate::misc::{num_max, Field, Group};
use crate::translate::{list, tr};

/// How many of each fiend were captured, one byte each.
pub(crate) const CAPTURED: usize = 16972;
/// The arena's numbers go from 0 to 103.
pub(crate) const FIENDS: usize = 104;
/// The arena takes no more than this.
pub(crate) const MOST: u32 = 10;

const fn fiend(label: &'static str, number: usize) -> Field {
    num_max(label, CAPTURED + number, 1, MOST)
}

/// The fiends the arena takes, by area. Two numbers aren't here: 43 has no fiend, and 59 is Piranha, which the arena
/// doesn't list.
pub static ARENA: &[Group] = &[
    Group {
        title: "Besaid",
        fields: &[
            fiend("Dingo", 8),
            fiend("Condor", 27),
            fiend("Water Flan", 15),
        ],
        flags: &[],
    },
    Group {
        title: "Kilika",
        fields: &[
            fiend("Dinonix", 21),
            fiend("Killer Bee", 30),
            fiend("Yellow Element", 61),
            fiend("Ragora", 38),
        ],
        flags: &[],
    },
    Group {
        title: "Mi'ihen Highroad",
        fields: &[
            fiend("Mi'ihen Fang", 9),
            fiend("Ipiria", 22),
            fiend("Floating Eye", 34),
            fiend("White Element", 62),
            fiend("Raldo", 0),
            fiend("Vouivre", 50),
            fiend("Bomb", 85),
            fiend("Dual Horn", 47),
        ],
        flags: &[],
    },
    Group {
        title: "Mushroom Rock Road",
        fields: &[
            fiend("Raptor", 23),
            fiend("Gandarewa", 5),
            fiend("Thunder Flan", 16),
            fiend("Red Element", 63),
            fiend("Lamashtu", 51),
            fiend("Funguar", 91),
            fiend("Garuda", 40),
        ],
        flags: &[],
    },
    Group {
        title: "Djose Road",
        fields: &[
            fiend("Garm", 10),
            fiend("Simurgh", 28),
            fiend("Bite Bug", 31),
            fiend("Snow Flan", 17),
            fiend("Bunyip", 1),
            fiend("Basilisk", 79),
            fiend("Ochu", 83),
        ],
        flags: &[],
    },
    Group {
        title: "Thunder Plains",
        fields: &[
            fiend("Melusine", 24),
            fiend("Aerouge", 6),
            fiend("Buer", 35),
            fiend("Gold Element", 64),
            fiend("Kusariqqu", 52),
            fiend("Larva", 89),
            fiend("Iron Giant", 76),
            fiend("Qactuar", 87),
        ],
        flags: &[],
    },
    Group {
        title: "Macalania",
        fields: &[
            fiend("Snow Wolf", 11),
            fiend("Iguion", 25),
            fiend("Wasp", 32),
            fiend("Evil Eye", 36),
            fiend("Ice Flan", 18),
            fiend("Blue Element", 65),
            fiend("Murussu", 2),
            fiend("Mafdet", 3),
            fiend("Xiphos", 94),
            fiend("Chimera", 71),
        ],
        flags: &[],
    },
    Group {
        title: "Bikanel",
        fields: &[
            fiend("Sand Wolf", 12),
            fiend("Alcyone", 29),
            fiend("Mushussu", 53),
            fiend("Zu", 41),
            fiend("Sand Worm", 42),
            fiend("Cactuar", 88),
        ],
        flags: &[],
    },
    Group {
        title: "Calm Lands",
        fields: &[
            fiend("Skoll", 13),
            fiend("Nebiros", 33),
            fiend("Flame Flan", 19),
            fiend("Shred", 4),
            fiend("Anacondaur", 80),
            fiend("Ogre", 57),
            fiend("Coeurl", 73),
            fiend("Chimera Brain", 72),
            fiend("Malboro", 55),
        ],
        flags: &[],
    },
    Group {
        title: "Cavern of the Stolen Fayth",
        fields: &[
            fiend("Yowie", 26),
            fiend("Imp", 7),
            fiend("Dark Element", 66),
            fiend("Nidhogg", 54),
            fiend("Thorn", 92),
            fiend("Valaha", 48),
            fiend("Epaaj", 68),
            fiend("Ghost", 44),
            fiend("Tonberry", 98),
        ],
        flags: &[],
    },
    Group {
        title: "Mt. Gagazet",
        fields: &[
            fiend("Bandersnatch", 14),
            fiend("Ahriman", 37),
            fiend("Dark Flan", 20),
            fiend("Grenade", 86),
            fiend("Grat", 39),
            fiend("Grendel", 49),
            fiend("Bashura", 58),
            fiend("Mandragora", 84),
            fiend("Behemoth", 69),
            fiend("Splasher", 60),
            fiend("Achelous", 45),
            fiend("Maelspike", 46),
        ],
        flags: &[],
    },
    Group {
        title: "Inside Sin",
        fields: &[
            fiend("Exoray", 93),
            fiend("Wraith", 97),
            fiend("Gemini 1", 77),
            fiend("Gemini 2", 78),
            fiend("Demonolith", 75),
            fiend("Great Malboro", 56),
            fiend("Barbatos", 90),
            fiend("Adamantoise", 81),
            fiend("Behemoth King", 70),
        ],
        flags: &[],
    },
    Group {
        title: "Omega Ruins",
        fields: &[
            fiend("Zaurus", 100),
            fiend("Floating Death", 102),
            fiend("Black Element", 67),
            fiend("Halma", 101),
            fiend("Puroboros", 95),
            fiend("Spirit", 96),
            fiend("Machea", 103),
            fiend("Master Coeurl", 74),
            fiend("Master Tonberry", 99),
            fiend("Varuna", 82),
        ],
        flags: &[],
    },
];

/// Monsters by the number of their file. Empty if it has no name. Bosses, tentacles and practice monsters are here too.
#[rustfmt::skip]
pub(crate) static NAMES: [&str; 361] = [
    "", "Raldo", "Bunyip", "Murussu", "Mafdet", "Shred", "Gandarewa", "Aerouge", "Imp", "Dingo", "Mi'ihen Fang",
    "Garm", "Snow Wolf", "Sand Wolf", "Skoll", "Bandersnatch", "Water Flan", "Thunder Flan", "Snow Flan", "Ice Flan",
    "Flame Flan", "Dark Flan", "Dinonix", "Ipiria", "Raptor", "Melusine", "Iguion", "Yowie", "Condor", "Simurgh",
    "Alcyone", "Killer Bee", "Bite Bug", "Wasp", "Nebiros", "Floating Eye", "Buer", "Evil Eye", "Ahriman", "Ragora",
    "Grat", "Sahagin", "Sahagin", "Sahagin", "Garuda", "Zu", "Sand Worm", "Land Worm", "Defender", "Defender Z",
    "Ghost", "Phlegyas", "Achelous", "Remora", "Maelspike", "Dual Horn", "Valaha", "Grendel", "Octopus", "Vouivre",
    "Lamashtu", "Kusariqqu", "Mushussu", "Nidhogg", "Malboro", "Great Malboro", "Ogre", "Bashura", "Piranha",
    "Piranha", "Piranha", "Splasher", "Splasher", "Splasher", "Vepar", "Vepar", "Vepar", "Yellow Element",
    "White Element", "Red Element", "Gold Element", "Blue Element", "Dark Element", "Black Element", "Epaaj",
    "Behemoth", "Behemoth King", "Chimera", "Chimera Brain", "Coeurl", "Master Coeurl", "Mech Guard", "Mech Scouter",
    "Mech Scouter", "Mech Leader", "Demonolith", "Mech Gunner", "Mech Hunter", "Mech Defender", "Ultima Weapon",
    "Omega Weapon", "Tros", "Sinspawn Geneaux", "Geneaux's Tentacle", "Chocobo Eater", "Neslug", "Mortiphasm",
    "Sinscale", "Sinscale", "Geosgaeno", "Oblitzerator", "Extractor", "", "Sin", "Sinspawn Echuilles", "Sinscale",
    "Sinscale", "Sinspawn Gui", "Mortiphasm", "Evrae", "Evrae Altana", "Spherimorph", "Crawler", "Negator", "Seymour",
    "Anima", "Seymour Natus", "Mortibody", "Sanctuary Keeper", "Spectral Keeper", "Yunalesca", "Seymour Omnis",
    "Braska's Final Aeon", "Crane", "Biran Ronso", "Yenke Ronso", "Left Fin", "Right Fin", "Sin", "Sinspawn Genais",
    "Sin", "Guado Guardian", "Seymour Flux", "Mortiorchis", "Kimahri Weapon", "Sinscale", "Circle", "Sinscale",
    "Sinscale", "Cid", "Mortiphasm", "Vouivre", "Worker", "Lord Ochu", "Mortiphasm", "Sahagin", "Sahagin Chief",
    "Garuda", "Klikk", "Sinspawn Ammes", "Head", "Arm", "Gate Lock", "", "", "", "", "", "", "", "Tanker",
    "Gate Lock", "Monster 172", "Yu Pagoda", "Yu Pagoda", "Tentacle", "Yu Yevon", "Mortiphasm", "Cindy", "Sandy",
    "Mindy", "Iron Giant", "Gemini", "Gemini", "Gemini", "Basilisk", "Anacondaur", "Adamantoise", "Varuna", "Ochu",
    "Mandragora", "YAT-99", "YAT-97", "Bomb", "Grenade", "YKT-63", "YKT-11", "Warrior Monk", "Fallen Monk",
    "Warrior Monk", "Fallen Monk", "PuPu", "Magic Urn", "Magic Urn", "Magic Urn", "Magic Urn", "Magic Urn", "Qactuar",
    "Cactuar", "Larva", "Barbatos", "", "Wendigo", "Guado Guardian", "Funguar", "Thorn", "Exoray", "Xiphos",
    "Puroboros", "Spirit", "Wraith", "Sandragora", "Guado Guardian", "Tonberry", "Master Tonberry", "Evil Eye",
    "Bomb", "Chimera", "Dual Horn", "Defender X", "Garuda", "Dingo", "Water Flan", "Condor", "Ragora", "Raldo",
    "Bunyip", "", "Zu", "Zaurus", "Halma", "Aqua Flan", "Floating Death", "Maze Larva", "Machea", "Cave Iguion",
    "Swamp Mafdet", "Bat Eye", "Isaaru", "Mira", "Belgemine", "Mimic", "Mimic", "Mimic", "Valefor", "Dummy", "Mimic",
    "Mimic Parts", "Valefor", "Ifrit", "Mimic Parts", "Mimic Parts", "Mimic Parts", "Rifle", "Fire Rifle", "Anima",
    "Koma Inu", "Anima", "Anima", "Katana", "Kozuka", "Shuriken", "Head", "Arm", "Nishida", "Sword", "Nemesis",
    "Catastrophe", "None", "Earth Eater", "Ultima Buster", "Greater Sphere", "Th'uban", "Shinryu", "Ifrit", "Ixion",
    "Shiva", "Bahamut", "Yojimbo", "Sandy", "Cindy", "Mindy", "Tanket", "Vidatu", "Fenrir", "Jumbo Flan",
    "Ornitholestes", "Pteryx", "Hornet", "One-Eye", "Stratoavis", "Abyss Worm", "Juggernaut", "Fafnir",
    "Malboro Menace", "Kottos", "Nega Elemental", "Catoblepas", "Chimerageist", "Coeurlregina", "Ironclad",
    "Jormungand", "Abaddon", "Bomb King", "Cactuar King", "Vorban", "Sleep Sprout", "Don Tonberry", "Espada", "Bomb",
    "Dual Horn", "Vulture", "Basilisk", "Ochu", "Larva", "Iron Giant", "Chimera", "Monster 84", "Qactuar", "Zu",
    "Sand Worm", "Ghost", "Malboro", "Bashura", "Valefor", "Ifrit", "Ixion", "Shiva", "Bahamut", "Anima", "Yojimbo",
    "Cindy", "Sandy", "Mindy", "Penance", "Right Arm", "Left Arm", "Unknown", "Unknown", "Unknown", "Unknown",
    "Unknown", "Unknown", "Unknown", "Unknown", "Unknown", "Unknown", "", "", "", "",
];

/// "1 Raldo, 2 Bunyip, ...": the monsters of the eight bits in byte `part` of a list with one bit for each monster.
pub(crate) fn names_of_bits(part: usize) -> String {
    let named = NAMES.iter().enumerate().skip(8 * part).take(8).filter(|(_, name)| !name.is_empty());
    list(&named.map(|(i, name)| format!("{} {}", i % 8, tr(name))).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_fiend_has_its_own_byte() {
        let offsets: HashSet<usize> = ARENA.iter().flat_map(|g| g.fields).map(|f| f.offset - CAPTURED).collect();
        assert_eq!(offsets.len(), ARENA.iter().map(|g| g.fields.len()).sum::<usize>());
        let missing: Vec<usize> = (0..FIENDS).filter(|n| !offsets.contains(n)).collect();
        assert_eq!(missing, [43, 59]);
        assert!(offsets.iter().all(|&n| n < FIENDS));
    }

    #[test]
    fn bits_have_names() {
        assert_eq!(names_of_bits(0), "1 Raldo, 2 Bunyip, 3 Murussu, 4 Mafdet, 5 Shred, 6 Gandarewa, 7 Aerouge");
        assert_eq!(names_of_bits(63), "");
    }
}
