//! The whole save as a struct: every one of its 25,848 bytes has a place here. `Save` holds one, so `save.gil.get()` and
//! `save.gil.set(500)` work, and so does `save.characters[0].strength = 12`.
//!
//! This is the only list of where things are. `schema` takes the offsets of the fields it describes from here (`at!`),
//! and so does `unmapped` for the values someone has an idea about. The number before each field is its offset, which
//! the compiler checks.
//!
//! The types say how sure we are of a value:
//!
//! * a plain type: known
//! * `Likely`: we have an idea, but it isn't confirmed. `unmapped::NAMED` says what it is and how sure that is
//! * `AlwaysZero`: 0 in every save we have. The game may still use it
//! * `NeverChanges`: the same in every save we have, but not 0
//! * `Unknown`: differs between saves, and nobody knows why
//!
//! The last three only say what was seen. Nothing sets those bytes back, so they are written as they were read.
//! docs/DEVELOPMENT.md says which saves were compared.
//!
//! Single switches are in tables of their own (see `schema::switches`). Here they are the `Flags` they belong to.

use crate::translate::msg;
use bytemuck::{Pod, Zeroable};

/// How sure we are of some bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Known,
    Likely,
    AlwaysZero,
    NeverChanges,
    Unknown,
}

/// One field of the struct. An array of simple values is one, an array of records has one for each field of each record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub name: &'static str,
    pub offset: usize,
    pub size: usize,
    pub state: State,
}

/// What the fields of the struct can be. All are made of bytes, so there are no gaps between them.
pub trait Stored: Pod {
    /// Of one, if it is an array.
    const SIZE: usize = size_of::<Self>();
    /// For an array and an array in that: how many there are and how many bytes apart.
    const ROWS: [(usize, usize); 2] = [(1, 0), (1, 0)];
    const STATE: State = State::Known;
    /// Has fields of its own.
    const RECORD: bool = false;

    fn parts(name: &'static str, offset: usize, add: &mut dyn FnMut(Part)) {
        add(Part { name, offset, size: size_of::<Self>(), state: Self::STATE });
    }

    /// What follows the field's name in code to get to byte `at` of it: "[3]" in a list, ".strength" in a record.
    fn path(_at: usize) -> String {
        String::new()
    }
}

impl<T: Stored, const N: usize> Stored for [T; N] {
    const SIZE: usize = T::SIZE;
    const ROWS: [(usize, usize); 2] = [(N, size_of::<T>()), T::ROWS[0]];
    const STATE: State = T::STATE;

    fn parts(name: &'static str, offset: usize, add: &mut dyn FnMut(Part)) {
        if T::RECORD {
            (0..N).for_each(|i| T::parts(name, offset + size_of::<T>() * i, add));
        } else {
            add(Part { name, offset, size: size_of::<Self>(), state: Self::STATE });
        }
    }

    fn path(at: usize) -> String {
        format!("[{}]{}", at / size_of::<T>(), T::path(at % size_of::<T>()))
    }
}

impl Stored for u8 {}

/// Numbers of several bytes, the lowest first.
macro_rules! number {
    ($($name:ident: $number:ty;)*) => {$(
        #[derive(Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
        #[repr(transparent)]
        pub struct $name([u8; size_of::<$number>()]);

        impl $name {
            pub fn get(self) -> $number {
                <$number>::from_le_bytes(self.0)
            }

            pub fn set(&mut self, v: $number) {
                self.0 = v.to_le_bytes();
            }
        }

        impl Stored for $name {}
    )*};
}

number! {
    U16: u16;
    U32: u32;
    F32: f32;
}

/// Bytes with a meaning of their own.
macro_rules! bytes {
    ($($(#[$doc:meta])* $name:ident: $state:ident;)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
        #[repr(transparent)]
        pub struct $name<const N: usize>(pub [u8; N]);

        impl<const N: usize> Stored for $name<N> {
            const STATE: State = State::$state;

            fn path(at: usize) -> String {
                if N > 1 { format!("[{at}]") } else { String::new() }
            }
        }
    )*};
}

bytes! {
    /// In the game's encoding, see `text`.
    Text: Known;
    /// A switch in each bit. Not every bit has to be known.
    Flags: Known;
    AlwaysZero: AlwaysZero;
    NeverChanges: NeverChanges;
    Unknown: Unknown;
}

/// A value we have an idea about that isn't confirmed.
#[derive(Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
#[repr(transparent)]
pub struct Likely<T: Pod>(pub T);

impl<T: Stored> Stored for Likely<T> {
    const STATE: State = State::Likely;

    fn path(at: usize) -> String {
        T::path(at)
    }
}

/// Defines a struct and has the compiler check its offsets and size.
macro_rules! record {
    ($(#[$meta:meta])* $name:ident, $len:literal bytes { $($(#[$doc:meta])* $at:literal $field:ident: $type:ty,)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, Pod, Zeroable)]
        #[repr(C)]
        pub struct $name {
            $($(#[$doc])* pub $field: $type,)*
        }

        const _: () = {
            $(assert!(std::mem::offset_of!($name, $field) == $at, concat!(stringify!($field), " isn't at ", $at));)*
            assert!(size_of::<$name>() == $len);
        };

        impl Stored for $name {
            const RECORD: bool = true;

            fn parts(_: &'static str, offset: usize, add: &mut dyn FnMut(Part)) {
                $(<$type>::parts(stringify!($field), offset + $at, add);)*
            }

            fn path(at: usize) -> String {
                $(if ($at..$at + size_of::<$type>()).contains(&at) {
                    return format!(".{}{}", stringify!($field), <$type>::path(at - $at));
                })*
                String::new()
            }
        }
    };
}

/// The place of a field: `at!(gil)`, or `at!(Character: strength)` for all characters.
macro_rules! at {
    (Character: $field:ident) => {
        $crate::layout::at!(characters, Character, $field)
    };
    (Gear: $field:ident) => {
        $crate::layout::at!(gear, Gear, $field)
    };
    (Node: $field:ident) => {
        $crate::layout::at!(nodes, Node, $field)
    };
    ($field:ident) => {
        $crate::layout::At::of(std::mem::offset_of!($crate::layout::SaveData, $field), |s| &s.$field)
    };
    ($list:ident, $record:ident, $field:ident) => {
        $crate::layout::At::of(
            std::mem::offset_of!($crate::layout::SaveData, $list) + std::mem::offset_of!($crate::layout::$record, $field),
            |s| &s.$list[0].$field,
        )
        .in_each($crate::layout::at!($list))
    };
}
pub(crate) use at;

/// One bit without a checkbox in the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    /// In English.
    pub name: &'static str,
    pub offset: usize,
    pub bit: usize,
    pub state: State,
}

const fn switch(name: &'static str, at: At, bit: usize, state: State) -> Switch {
    Switch { name, offset: at.offset, bit, state }
}

/// The chests of the Omega Ruins. The numbers are ours: which chest is which isn't known.
pub static OMEGA_RUINS_CHESTS: [Switch; 7] = [
    switch(msg!("Omega Ruins chest 1"), at!(omega_ruins_1), 3, State::Likely),
    switch(msg!("Omega Ruins chest 2"), at!(omega_ruins_1), 4, State::Likely),
    switch(msg!("Omega Ruins chest 3"), at!(omega_ruins_1), 5, State::Likely),
    switch(msg!("Omega Ruins chest 4"), at!(omega_ruins_1), 6, State::Likely),
    switch(msg!("Omega Ruins chest 5"), at!(omega_ruins_1), 7, State::Likely),
    switch(msg!("Omega Ruins chest 6"), at!(omega_ruins_2), 0, State::Likely),
    switch(msg!("Omega Ruins chest 7"), at!(omega_ruins_2), 1, State::Likely),
];

/// On in every save from when the airship can go to the ruins.
pub static OMEGA_RUINS_SWITCH: Switch = switch(msg!("Omega Ruins switch"), at!(omega_ruins_1), 0, State::Unknown);

/// Every field of a save, in order.
pub fn parts() -> Vec<Part> {
    let mut all = vec![];
    SaveData::parts("", 0, &mut |part| all.push(part));
    all
}

/// The field a byte is in, as code would write it: "gil", "characters[0].strength" or "unknown_942[3]".
pub fn path(offset: usize) -> String {
    SaveData::path(offset).split_off(1)
}

/// Where a field is, how large it is and how many there are. Made by `at!`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct At {
    /// Of the first.
    pub offset: usize,
    /// How many bytes one takes.
    pub size: usize,
    /// How many there are and how many bytes apart, then the same for what each of them has.
    pub rows: [(usize, usize); 2],
}

impl At {
    /// `_field` only tells the compiler the type.
    pub const fn of<T: Stored>(offset: usize, _field: fn(&SaveData) -> &T) -> At {
        At { offset, size: T::SIZE, rows: T::ROWS }
    }

    /// The same field in each record of `list`.
    pub const fn in_each(self, list: At) -> At {
        At { rows: [list.rows[0], self.rows[0]], ..self }
    }

    /// Number `i` by itself.
    pub const fn nth(self, i: usize) -> At {
        At { offset: self.offset + self.rows[0].1 * i, rows: [self.rows[1], (1, 0)], ..self }
    }

    /// The offset of each.
    pub fn offsets(self) -> impl Iterator<Item = usize> {
        let [(count, step), (places, apart)] = self.rows;
        (0..count).flat_map(move |i| (0..places).map(move |place| self.offset + step * i + apart * place))
    }
}

record! {
    /// A node of the sphere grid.
    Node, 2 bytes {
        0 kind: u8,
        /// Who activated it, one bit for each party member.
        1 activated: Flags<1>,
    }
}

record! {
    /// A character's or aeon's name.
    Name, 20 bytes {
        /// Up to 16 characters and an end mark. What follows is left over.
        0 text: Text<18>,
        18 language: u8,
        /// 1 as long as it is the default name.
        19 is_default: u8,
    }
}

record! {
    /// A weapon or a piece of armor.
    Gear, 22 bytes {
        /// A place in the owner's table of names, then 0x50.
        0 name: U16,
        2 occupied: u8,
        3 item_kind: u8,
        4 owner: u8,
        5 armor: u8,
        6 equipped_on: u8,
        7 zero_7: AlwaysZero<1>,
        8 formula: u8,
        9 attack_power: u8,
        10 critical: u8,
        11 capacity: u8,
        12 look: U16,
        14 abilities: [U16; 4],
    }
}

record! {
    /// A character or an aeon.
    Character, 148 bytes {
        /// Where the name is in a list of all names, one after the other, each with an end mark.
        0 name_in_list: Likely<U16>,
        /// Another number for each character.
        2 fixed_2: NeverChanges<2>,
        4 base_hp: U32,
        8 base_mp: U32,
        12 strength: u8,
        13 defense: u8,
        14 magic: u8,
        15 magic_defense: u8,
        16 agility: u8,
        17 luck: u8,
        18 evasion: u8,
        19 accuracy: u8,
        20 total_ap: U32,
        24 ability_points: U32,
        28 current_hp: U32,
        32 current_mp: U32,
        36 max_hp: U32,
        40 max_mp: U32,
        44 activation: u8,
        /// The numbers of the weapon and the armor.
        45 worn: [u8; 2],
        /// Strength to Accuracy with everything added.
        47 stat_totals: [u8; 8],
        55 poison_damage: u8,
        56 overdrive_mode: u8,
        57 overdrive_gauge: u8,
        58 overdrive_gauge_max: u8,
        59 sphere_level: u8,
        60 sphere_levels_used: u8,
        61 zero_61: AlwaysZero<1>,
        62 abilities: Flags<12>,
        74 worn_effects_1: Likely<Flags<1>>,
        75 worn_effects_2: Likely<Flags<1>>,
        76 worn_effects_3: Likely<Flags<1>>,
        77 unknown_77: Unknown<2>,
        79 zero_79: AlwaysZero<1>,
        80 battles_joined: U32,
        84 enemies_defeated: U32,
        88 knocked_out: U32,
        92 overdrives_charged: U32,
        96 mode_counters: [U16; 20],
        136 modes_learned: Flags<3>,
        139 zero_139: AlwaysZero<9>,
    }
}

record! {
    /// A save.
    SaveData, 25848 bytes {
        // The header, which the load screen shows, and the place.
        0 unknown_0: Unknown<2>,
        2 zero_2: AlwaysZero<2>,
        4 unknown_4: Unknown<1>,
        5 header_party: [u8; 7],
        12 language: u8,
        13 zero_13: AlwaysZero<3>,
        16 header_time: U32,
        20 header_gil: U32,
        24 place_name: Likely<U16>,
        26 crc: U16,
        28 zero_28: AlwaysZero<1>,
        29 fixed_29: NeverChanges<1>,
        30 load_screen: Likely<u8>,
        31 english_option: u8,
        32 description: Text<16>,
        48 zero_48: AlwaysZero<16>,
        64 room_copy_2: Likely<U16>,
        66 room_before_copy: Likely<U16>,
        68 map_room_copy: Likely<U16>,
        70 map_room_before_copy: Likely<U16>,
        72 unknown_72: Unknown<1>,
        73 zero_73: AlwaysZero<1>,
        74 unknown_74: Unknown<1>,
        75 zero_75: AlwaysZero<1>,
        76 unknown_76: Unknown<2>,
        78 place_name_copy: Likely<U16>,
        80 unknown_80: Unknown<1>,
        81 zero_81: AlwaysZero<1>,
        82 unknown_82: Unknown<1>,
        83 fixed_83: NeverChanges<1>,
        84 zero_84: AlwaysZero<13>,
        97 unknown_97: Unknown<4>,
        101 zero_101: AlwaysZero<3>,
        104 unknown_104: Unknown<2>,
        106 fixed_106: NeverChanges<1>,
        107 zero_107: AlwaysZero<1>,
        108 affection: [U32; 7],
        136 affection_of_seymour: Likely<U32>,
        140 affection_rooms: [Likely<Flags<1>>; 80],
        220 unknown_220: Unknown<14>,
        234 zero_234: AlwaysZero<3>,
        237 fixed_237: NeverChanges<7>,
        244 unknown_244: Unknown<4>,
        248 entrance: u8,
        249 zero_249: AlwaysZero<1>,
        250 room: U16,
        252 game_time: U32,
        256 room_copy_3: Likely<U16>,
        258 room_before: Likely<U16>,
        260 map_room: Likely<U16>,
        262 map_room_before: Likely<U16>,
        264 unknown_264: Unknown<1>,
        265 zero_265: AlwaysZero<1>,
        266 unknown_266: Unknown<1>,
        267 zero_267: AlwaysZero<1>,
        268 unknown_268: Unknown<1>,
        269 zero_269: AlwaysZero<1>,
        270 unknown_270: Unknown<1>,
        271 zero_271: AlwaysZero<1>,
        272 unknown_272: Unknown<1>,
        273 wetsuit: Flags<1>,
        274 zero_274: AlwaysZero<2>,
        276 unknown_276: Unknown<10>,
        286 zero_286: AlwaysZero<2>,
        288 unknown_288: Unknown<1>,
        289 zero_289: AlwaysZero<4>,
        293 unknown_293: Unknown<1>,
        294 zero_294: AlwaysZero<2>,
        296 unknown_296: Unknown<1>,
        297 zero_297: AlwaysZero<1>,
        298 unknown_298: Unknown<1>,
        299 zero_299: AlwaysZero<1>,
        300 unknown_300: Unknown<8>,
        308 zero_308: AlwaysZero<1>,
        309 unknown_309: Unknown<1>,
        310 zero_310: AlwaysZero<246>,

        // Story, side quests, chests and minigames.
        556 unknown_556: Unknown<3>,
        559 moonflow_1: Likely<Flags<1>>,
        560 moonflow_2: Likely<Flags<1>>,
        561 via_purifico_1: Likely<Flags<1>>,
        562 via_purifico_2: Likely<Flags<1>>,
        563 moonflow_3: Likely<Flags<1>>,
        564 unknown_564: Unknown<2>,
        566 zero_566: AlwaysZero<1>,
        567 unknown_567: Unknown<6>,
        573 zero_573: AlwaysZero<111>,
        684 riding_chocobo: Likely<Flags<1>>,
        685 zero_685: AlwaysZero<1>,
        686 unknown_686: Unknown<3>,
        689 zero_689: AlwaysZero<1>,
        690 unknown_690: Unknown<3>,
        693 zero_693: AlwaysZero<1>,
        694 rusty_sword_1: Likely<Flags<1>>,
        695 unknown_695: Unknown<2>,
        697 calm_lands_quests: Likely<Flags<1>>,
        698 rusty_sword_2: Likely<Flags<1>>,
        699 chocobo_races_won: Flags<1>,
        700 unknown_700: Unknown<2>,
        702 mushroom_rock_road: Likely<Flags<1>>,
        703 unknown_703: Unknown<2>,
        705 calm_lands_treasure: Likely<Flags<1>>,
        706 unknown_706: Unknown<2>,
        708 zero_708: AlwaysZero<1>,
        709 unknown_709: Unknown<1>,
        710 celestial_mirror_story: Likely<Flags<1>>,
        711 belgemine_fights: Likely<Flags<1>>,
        712 yojimbo_answer: Likely<u8>,
        713 zero_713: AlwaysZero<2>,
        715 monster_arena_unlocked: Likely<Flags<1>>,
        /// The creations the arena's owner has made, see `arena`.
        716 arena_conquests: [Flags<1>; 3],
        719 arena_last_conquests: Likely<Flags<1>>,
        720 arena_originals: Flags<1>,
        721 after_arena_originals: [Likely<Flags<1>>; 3],
        724 wobbly_min: u8,
        725 wobbly_sec: u8,
        726 wobbly_hundredths: u8,
        727 dodger_min: u8,
        728 dodger_sec: u8,
        729 dodger_hundredths: u8,
        730 hyper_dodger_min: u8,
        731 hyper_dodger_sec: u8,
        732 hyper_dodger_hundredths: u8,
        733 catcher_min: u8,
        734 catcher_sec: u8,
        735 catcher_hundredths: u8,
        736 unknown_736: Unknown<5>,
        741 catcher_2: Likely<Flags<1>>,
        742 unknown_742: Unknown<1>,
        743 zero_743: AlwaysZero<1>,
        744 unknown_744: Unknown<2>,
        746 zero_746: AlwaysZero<6>,
        752 unknown_752: Unknown<1>,
        753 zero_753: AlwaysZero<3>,
        756 unknown_756: Unknown<1>,
        757 zero_757: AlwaysZero<3>,
        760 kilika_cloister_chest: Flags<1>,
        761 unknown_761: Unknown<1>,
        762 bikanel_treasure: [Likely<Flags<1>>; 3],
        765 sandragoras_1: Likely<Flags<1>>,
        766 sandragoras_2: Likely<Flags<1>>,
        767 zero_767: AlwaysZero<3>,
        770 unknown_770: Unknown<1>,
        771 zero_771: AlwaysZero<1>,
        772 unknown_772: Unknown<3>,
        775 zero_775: AlwaysZero<37>,
        812 unknown_812: Unknown<2>,
        814 zero_814: AlwaysZero<2>,
        816 energy_blast: Likely<u8>,
        817 unknown_817: Unknown<1>,
        818 zero_818: AlwaysZero<2>,
        820 unknown_820: Unknown<3>,
        823 zero_823: AlwaysZero<3>,
        826 unknown_826: Unknown<3>,
        829 zero_829: AlwaysZero<1>,
        830 unknown_830: Unknown<1>,
        831 zero_831: AlwaysZero<1>,
        832 remiem_temple: Likely<Flags<1>>,
        833 besaid_village_treasure: Likely<Flags<1>>,
        834 unknown_834: Unknown<2>,
        836 zero_836: AlwaysZero<1>,
        837 besaid_villager_talk: [Likely<u8>; 24],
        861 unknown_861: Unknown<1>,
        862 zero_862: AlwaysZero<25>,
        887 overworld_character: u8,
        888 zero_888: AlwaysZero<7>,
        895 music_spheres: u8,
        896 movie_spheres: u8,
        897 zero_897: AlwaysZero<8>,
        905 unknown_905: Unknown<1>,
        906 music_spheres_copy: u8,
        907 movie_spheres_copy: u8,
        908 unknown_908: Unknown<4>,
        912 zero_912: AlwaysZero<1>,
        913 unknown_913: Unknown<1>,
        914 zero_914: AlwaysZero<1>,
        915 unknown_915: Unknown<4>,
        919 zero_919: AlwaysZero<21>,
        940 withered_bouquet: Flags<1>,
        941 flint: Flags<1>,
        942 unknown_942: Unknown<12>,
        954 geosgaeno_defeated: Flags<1>,
        955 unknown_955: Unknown<2>,
        957 zero_957: AlwaysZero<2>,
        959 skip_jecht_intro: Likely<u8>,
        960 unknown_960: Unknown<1>,
        961 geosgaeno_2: Likely<Flags<1>>,
        962 zero_962: AlwaysZero<42>,
        1004 kilika_forest_treasure: Likely<Flags<1>>,
        1005 unknown_1005: Unknown<3>,
        1008 zero_1008: AlwaysZero<1>,
        1009 besaid_treasure: Likely<Flags<1>>,
        1010 unknown_1010: Unknown<7>,
        1017 macalania_treasure: Likely<Flags<1>>,
        1018 unknown_1018: Unknown<4>,
        /// Bits 1 and 2 are the Ultima and the Omega Weapon. See `OMEGA_RUINS_CHESTS` and `OMEGA_RUINS_SWITCH` for the rest.
        1022 omega_ruins_1: Likely<Flags<1>>,
        1023 omega_ruins_2: Likely<Flags<1>>,
        1024 home: Likely<Flags<1>>,
        1025 unknown_1025: Unknown<2>,
        1027 zero_1027: AlwaysZero<2>,
        1029 unknown_1029: Unknown<1>,
        1030 zero_1030: AlwaysZero<38>,
        1068 opening_played: Likely<u8>,
        1069 unknown_1069: Unknown<3>,
        1072 jecht_shot_challenge_2: Flags<1>,
        1073 thunder_plains: Likely<Flags<1>>,
        1074 unknown_1074: Unknown<1>,
        1075 lightning_prizes: Likely<Flags<1>>,
        1076 lightning_prizes_earned: Flags<1>,
        1077 unknown_1077: Unknown<5>,
        1082 zero_1082: AlwaysZero<2>,
        1084 lightning_struck: U16,
        1086 lightning_dodged: U16,
        1088 lightning_in_a_row: U16,
        1090 lightning_prizes_taken: Flags<1>,
        1091 zero_1091: AlwaysZero<41>,
        1132 unknown_1132: Unknown<2>,
        1134 zero_1134: AlwaysZero<10>,
        1144 wakka_blitzball_power: Likely<u8>,
        1145 zero_1145: AlwaysZero<7>,
        1152 blitzball_movement: Likely<u8>,
        1153 zero_1153: AlwaysZero<12>,
        1165 unknown_1165: Unknown<4>,
        1169 airship_visited: Likely<Flags<1>>,
        1170 unknown_1170: Unknown<2>,
        1172 zero_1172: AlwaysZero<34>,
        1206 unknown_1206: Unknown<5>,
        1211 zero_1211: AlwaysZero<4>,
        1215 djose_cloister_chest: Flags<1>,
        1216 macalania_cloister_chest: Flags<1>,
        1217 unknown_1217: Unknown<6>,
        1223 zero_1223: AlwaysZero<2>,
        1225 unknown_1225: Unknown<3>,
        1228 zero_1228: AlwaysZero<1>,
        1229 unknown_1229: Unknown<14>,
        1243 zero_1243: AlwaysZero<337>,
        1580 soundtrack: Likely<u8>,
        1581 zero_1581: AlwaysZero<1535>,
        3116 story: U16,
        3118 zero_3118: AlwaysZero<14>,
        3132 unknown_3132: Unknown<1>,
        3133 gatta_dies: Flags<1>,
        3134 zero_3134: AlwaysZero<2>,
        3136 unknown_3136: Unknown<1>,
        3137 zero_3137: AlwaysZero<3>,
        3140 unknown_3140: Unknown<1>,
        3141 zero_3141: AlwaysZero<23>,
        3164 storyline_tournament_won: Flags<1>,
        3165 unknown_3165: Unknown<3>,
        3168 oaka_gil: F32,
        3172 oaka_prices: Likely<u8>,
        3173 zero_3173: AlwaysZero<3>,
        3176 jecht_shot_challenge: Flags<1>,
        3177 belgemine_knows_you: Likely<u8>,
        3178 zero_3178: AlwaysZero<6>,
        3184 remiem_aeons_beaten: Likely<u8>,
        3185 zero_3185: AlwaysZero<4>,
        3189 world_champion: Flags<1>,
        3190 save_sphere_tips: Likely<Flags<1>>,
        3191 zero_3191: AlwaysZero<1>,
        3192 celestial_mirror: Flags<1>,
        3193 celestial_weapons_found: Likely<Flags<1>>,
        3194 zero_3194: AlwaysZero<2>,
        3196 chocobo_x: Likely<F32>,
        3200 chocobo_y: Likely<F32>,
        3204 chocobo_z: Likely<F32>,
        3208 chocobo_direction: Likely<F32>,
        3212 primer_count: u8,
        3213 zero_3213: AlwaysZero<4>,
        3217 wantz_in_macalania: Flags<1>,
        3218 unknown_3218: Unknown<1>,
        3219 zero_3219: AlwaysZero<1>,
        3220 save_sphere_room: Likely<U16>,
        3222 zero_3222: AlwaysZero<2>,
        3224 save_sphere_entrance: Likely<u8>,
        3225 zero_3225: AlwaysZero<3>,
        3228 anima_seals: Likely<Flags<1>>,
        3229 zero_3229: AlwaysZero<3>,
        3232 airship_place: Likely<U32>,
        3236 zero_3236: AlwaysZero<4>,
        3240 battle_notes: Likely<U32>,
        3244 celestial_crests: Likely<Flags<1>>,
        3245 celestial_sigils: Likely<Flags<1>>,
        3246 unknown_3246: Unknown<1>,
        3247 butterfly_fight: Likely<u8>,
        3248 music_after_resting: Likely<U32>,
        3252 team_size: [u8; 6],
        3258 zero_3258: AlwaysZero<1>,
        3259 optional_aeons: Likely<Flags<1>>,
        3260 jecht_spheres_1: Likely<Flags<1>>,
        3261 jecht_spheres_2: Likely<Flags<1>>,
        3262 jecht_spheres_3: Likely<Flags<1>>,
        3263 jecht_spheres_found: u8,
        3264 aeon_key_items: Likely<Flags<1>>,
        3265 airship_destinations_1: Likely<Flags<1>>,
        3266 airship_destinations_2: Likely<Flags<1>>,
        3267 cactuar_status: u8,
        3268 after_djose_fayth: Likely<u8>,
        3269 cactuar_missions: u8,
        3270 primer_help_seen: Likely<u8>,
        3271 remiem_race_treasure: Likely<Flags<1>>,
        3272 zero_3272: AlwaysZero<1>,
        3273 dark_valefor: Likely<Flags<1>>,
        3274 dark_ifrit: Likely<Flags<1>>,
        3275 dark_ixion: Likely<Flags<1>>,
        3276 dark_shiva: Likely<Flags<1>>,
        3277 dark_bahamut: Likely<Flags<1>>,
        3278 dark_yojimbo: Likely<Flags<1>>,
        3279 dark_anima: Likely<Flags<1>>,
        3280 dark_magus_sisters: Likely<Flags<1>>,
        3281 penance: Likely<u8>,
        3282 zero_3282: AlwaysZero<69>,
        3351 battle_lines: [Likely<Flags<1>>; 120],
        3471 talk_tidus: Likely<u8>,
        3472 talk_wakka: Likely<u8>,
        3473 talk_yuna: Likely<u8>,
        3474 talk_lulu: Likely<u8>,
        3475 talk_rikku: Likely<u8>,
        3476 talk_auron: Likely<u8>,
        3477 talk_kimahri: Likely<u8>,
        3478 fixed_3478: NeverChanges<2>,
        3480 zero_3480: AlwaysZero<4>,
        3484 unknown_3484: Unknown<1>,
        3485 zero_3485: AlwaysZero<1167>,

        // Blitzball. Players are numbered 1 to 60 and teams as in `tables::BLITZ_TEAMS`.
        /// Techniques 1 to 30, then 31 to 60.
        4652 techs_known: [[U32; 60]; 2],
        5132 techs_learning_1: [Likely<U32>; 16],
        5196 techs_learning_2: [Likely<U32>; 16],
        5260 unknown_5260: Unknown<6>,
        5266 techs_equipped: [[u8; 5]; 60],
        5566 tech_slots_open: [u8; 60],
        5626 player_level: [u8; 60],
        5686 match_experience: [Likely<u8>; 16],
        5702 rosters: [[u8; 8]; 6],
        5750 zero_5750: AlwaysZero<8>,
        5758 aurochs_score: Likely<u8>,
        5759 opponent_score: Likely<u8>,
        5760 second_half: Likely<u8>,
        5761 marked_players: [Likely<u8>; 16],
        5777 opponent: Likely<u8>,
        5778 league_teams: [Likely<u8>; 6],
        5784 bracket: [u8; 14],
        5798 league_wins: [u8; 6],
        5804 league_losses: [u8; 6],
        5810 league_round: u8,
        5811 current_matches: [Likely<u8>; 6],
        5817 aurochs_match: Likely<u8>,
        5818 kind_of_game: Likely<u8>,
        5819 zero_5819: AlwaysZero<1>,
        5820 unknown_5820: Unknown<6>,
        5826 zero_5826: AlwaysZero<2>,
        5828 unknown_5828: Unknown<4>,
        5832 zero_5832: AlwaysZero<2>,
        5834 unknown_5834: Unknown<6>,
        5840 zero_5840: AlwaysZero<1>,
        5841 unknown_5841: Unknown<6>,
        5847 zero_5847: AlwaysZero<1>,
        5848 unknown_5848: Unknown<6>,
        5854 zero_5854: AlwaysZero<1>,
        5855 tournament_status: u8,
        5856 zero_5856: AlwaysZero<1>,
        5857 goals_in_match: Likely<u8>,
        5858 goal_scorers: [Likely<u8>; 100],
        5958 bracket_markers: [u8; 14],
        5972 aurochs_on_left: Likely<u8>,
        5973 blitz_rank: u8,
        5974 player_contract: [u8; 60],
        6034 games_won: U16,
        6036 player_experience: [U16; 60],
        6156 goal_times: [Likely<U16>; 100],
        6356 player_league_goals: [U16; 60],
        6476 player_tournament_goals: [U16; 60],
        6596 player_salary: [U16; 60],
        6716 blitz_prizes: [U16; 8],
        6732 techs_found: [[U32; 60]; 2],
        7212 zero_7212: AlwaysZero<1536>,

        // The sphere grid and the explored maps.
        8748 nodes: [Node; 860],
        10468 zero_10468: AlwaysZero<840>,
        11308 links: [Flags<1>; 881],
        12189 zero_12189: AlwaysZero<399>,
        12588 grid_positions: [U16; 7],
        12602 zero_12602: AlwaysZero<11>,
        12613 unknown_12613: Unknown<1>,
        12614 zero_12614: AlwaysZero<1030>,
        13644 explored_sea_of_sorrow: [Likely<Flags<1>>; 512],
        14156 explored_dying_dreams: [Likely<Flags<1>>; 512],
        14668 explored_omega_ruins: [Likely<Flags<1>>; 1024],

        // Settings, totals, the party and overdrives.
        15692 settings_1: Likely<Flags<1>>,
        /// Also which sphere grid it is.
        15693 settings_2: Likely<Flags<1>>,
        15694 settings_3: Flags<1>,
        15695 zero_15695: AlwaysZero<1>,
        15696 primers_copy: Flags<4>,
        15700 battles_fought: U32,
        15704 zero_15704: AlwaysZero<16>,
        15720 fixed_15720: NeverChanges<11>,
        15731 unknown_15731: Unknown<1>,
        15732 fixed_15732: NeverChanges<19>,
        15751 zero_15751: AlwaysZero<1>,
        15752 gil: U32,
        15756 random_seed: Likely<U32>,
        15760 zero_15760: AlwaysZero<8>,
        15768 party_order: [u8; 18],
        15786 fixed_15786: NeverChanges<2>,
        15788 overdrives: Flags<6>,
        15794 unknown_15794: Unknown<7>,
        15801 aeon_overdrives: Flags<5>,
        15806 zero_15806: AlwaysZero<2>,
        15808 commands: Flags<5>,
        15813 fixed_15813: NeverChanges<1>,
        15814 zero_15814: AlwaysZero<7>,
        15821 fixed_15821: NeverChanges<5>,
        15826 zero_15826: AlwaysZero<10>,
        15836 fixed_15836: NeverChanges<2>,
        15838 zero_15838: AlwaysZero<6>,
        15844 yojimbo_compatibility: u8,
        15845 zero_15845: AlwaysZero<3>,
        15848 yojimbo_mode: u8,
        15849 zero_15849: AlwaysZero<3>,
        15852 tidus_overdrives: U32,
        15856 steals: U32,
        15860 bribes: U32,
        15864 zero_15864: AlwaysZero<20>,
        15884 help_shown: [Likely<Flags<1>>; 96],
        /// The arena's creations that were beaten, see `arena`. The game keeps them among the messages.
        15980 arena_beaten: [Flags<1>; 4],
        15984 help_shown_after_arena: [Likely<Flags<1>>; 156],

        // Items and monsters.
        16140 item_codes: [U16; 112],
        /// The item list goes on past the slots that the game uses, with the code of an empty one.
        16364 empty_item_codes_1: NeverChanges<20>,
        16384 marker: u8,
        16385 zero_16385: AlwaysZero<1>,
        16386 empty_item_codes_2: NeverChanges<266>,
        16652 item_quantities: [u8; 112],
        16764 zero_16764: AlwaysZero<144>,
        16908 items_ever_held: [Likely<Flags<1>>; 32],
        16940 items_ever_used: [Likely<Flags<1>>; 32],
        /// Two of the numbers have no fiend in the arena, see `unmapped`.
        16972 captured: [u8; 104],
        /// 1 once it can be fought, see `arena`. The first is Nemesis.
        17076 arena_creations: [Flags<1>; 35],
        17111 zero_17111: AlwaysZero<373>,
        17484 monsters_met: [Likely<Flags<1>>; 64],
        17548 monsters_defeated: [Likely<Flags<1>>; 64],
        17612 key_items: Flags<7>,
        17619 zero_17619: AlwaysZero<9>,

        // Equipment, characters and names.
        17628 gear: [Gear; 200],
        22028 characters: [Character; 18],
        24692 moves_used: [[Likely<U32>; 11]; 18],
        25484 names: [Name; 18],
        25844 crc_copy: U16,
        25846 zero_25846: AlwaysZero<2>,
    }
}

#[cfg(test)]
#[path = "../tests/unit/layout.rs"]
mod tests;
