//! Known field locations, ported from the original editor's UI tables.
//! Only offsets that were unambiguous in the decompiled source are included so far.

pub const CHARACTERS: [&str; 18] = [
    "Tidus", "Yuna", "Auron", "Kimahri", "Wakka", "Lulu", "Rikku", "Seymour", "Valefor", "Ifrit",
    "Ixion", "Shiva", "Bahamut", "Anima", "Yojimbo", "Cindy", "Sandy", "Mindy",
];

/// Per-character stat blocks start here and repeat every 148 bytes.
pub const CHAR_BLOCK_BASE: usize = 22072;
pub const CHAR_BLOCK_STRIDE: usize = 148;

/// Byte 0 of each character block: 17 = enabled, 16 = disabled, 0 = inactivated.
pub fn char_activation_offset(i: usize) -> usize {
    CHAR_BLOCK_BASE + CHAR_BLOCK_STRIDE * i
}

/// 18 consecutive bytes giving the character id in each party-order slot (0xFF = nobody).
pub const PARTY_ORDER_BASE: usize = 15768;

pub fn party_slot_offset(slot: usize) -> usize {
    PARTY_ORDER_BASE + slot
}

pub fn party_name(id: u8) -> &'static str {
    CHARACTERS.get(id as usize).copied().unwrap_or("Nobody")
}

pub fn activation_name(v: u8) -> &'static str {
    match v {
        17 => "Enabled",
        16 => "Disabled",
        0 => "Inactivated",
        _ => "Unknown",
    }
}

/// Sphere grid layout, selected by flag bits at 15693 (bit 6 = Standard, bit 7 = Expert).
pub const GRID_FLAGS: usize = 15693;

#[derive(Debug, PartialEq, Eq)]
pub enum SphereGrid {
    Standard,
    Expert,
    Original,
}

impl SphereGrid {
    /// Node count the original editor uses for each layout.
    pub fn node_count(&self) -> usize {
        match self {
            SphereGrid::Standard => 860,
            SphereGrid::Expert => 814,
            SphereGrid::Original => 828,
        }
    }
}
