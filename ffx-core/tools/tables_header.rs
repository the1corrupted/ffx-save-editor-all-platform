//! Read-only lookup tables, generated from the original FFXED Java source by
//! `tools/extract_tables.py` + `tools/gen_tables.py` (run both from the repo root). Do not edit by hand.
//!
//! Each entry pairs a display name with the byte code the game stores. Codes keep the
//! Java editor's order (`OptionItem.data`); for two-byte codes that is `[high, low]`, while
//! the save stores the low byte first (see `Entry::matches_memory`).

/// One row of a lookup table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    pub name: &'static str,
    pub code: &'static [u8],
}

impl Entry {
    pub const fn new(name: &'static str, code: &'static [u8]) -> Entry {
        Entry { name, code }
    }

    /// First code byte, or 0 for name-only tables.
    pub fn id(&self) -> u8 {
        self.code.first().copied().unwrap_or(0)
    }

    /// Compare against bytes as they sit in the save (low byte first).
    pub fn matches_memory(&self, mem: &[u8]) -> bool {
        self.code.len() == mem.len() && self.code.iter().rev().eq(mem.iter())
    }

    /// Code in save-memory byte order.
    pub fn memory_bytes(&self) -> Vec<u8> {
        self.code.iter().rev().copied().collect()
    }
}

/// Find the entry whose code equals `mem` (bytes as stored in the save).
pub fn find_memory(table: &'static [Entry], mem: &[u8]) -> Option<&'static Entry> {
    table.iter().find(|e| e.matches_memory(mem))
}

/// Find the first entry with this name.
pub fn find_name(table: &'static [Entry], name: &str) -> Option<&'static Entry> {
    table.iter().find(|e| e.name == name)
}

/// Find a single-byte code.
pub fn find_id(table: &'static [Entry], id: u8) -> Option<&'static Entry> {
    table.iter().find(|e| e.code.len() == 1 && e.code[0] == id)
}

