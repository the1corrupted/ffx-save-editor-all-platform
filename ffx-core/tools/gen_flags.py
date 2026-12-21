"""Generate src/flags.rs (bit flags and their counters) from the Java source.
Usage (from the repo root): python3 tools/gen_flags.py path/to/FFXSaveEditor.java"""
import re, sys
L = open(sys.argv[1] if len(sys.argv) > 1 else 'FFXSaveEditor.java', encoding='utf-8', errors='replace').read().split('\n')
CB = re.compile(r'new CheckboxPanel\(this, "((?:[^"\\]|\\.)*)", (\d+), (\d+), (?:true|false)\)')
NF = re.compile(r'new NumericInputField\(this, "((?:[^"\\]|\\.)*)", (\d+), (\d+)\)')
GROUPS = {  # java line -> (rust name, doc)
 922: ('CHARACTER_ABILITIES', 'Abilities a character can know. Offsets are for Tidus; add 148 per character.'),
 923: ('OVERDRIVE_MODE_FLAGS', 'Overdrive modes unlocked. Offsets are for Tidus; add 148 per character.'),
 924: ('OVERDRIVES', 'Overdrive unlock flags (global). Meaning of the early-game values is unverified.'),
 925: ('SPECIAL_ABILITIES', 'Aeon and special ability flags (global). Meaning of the early-game values is unverified.'),
}
def esc(s): return s.replace('\\\\', '\\').replace('"', '\\"')
out = ['''//! Bit-flag lists, generated from the original FFXED Java source by `tools/gen_flags.py`.
//! Do not edit by hand.

/// A single bit in the save: `bit` may exceed 7 and spills into the following bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Flag {
    pub label: &'static str,
    pub offset: usize,
    pub bit: usize,
}

impl Flag {
    pub const fn new(label: &'static str, offset: usize, bit: usize) -> Flag {
        Flag { label, offset, bit }
    }
}

/// A counter stored next to a flag (used by overdrive modes: how many more times
/// the mode's action is needed to learn it, 0 once learned).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counter {
    pub offset: usize,
    pub size: usize,
}

/// Distance between consecutive characters' blocks in the save.
pub const CHARACTER_STRIDE: usize = 148;
''']
for ln, (name, doc) in GROUPS.items():
    l = L[ln - 1]
    flags = CB.findall(l)
    out.append(f'/// {doc} (Java line {ln}, {len(flags)} entries)')
    out.append(f'pub static {name}: &[Flag] = &[')
    for n, o, b in flags: out.append(f'    Flag::new("{esc(n)}", {o}, {b}),')
    out.append('];\n')
    if ln == 923:
        counts = NF.findall(l)
        assert len(counts) == len(flags), (len(counts), len(flags))
        out.append('/// Counter for each entry of `OVERDRIVE_MODE_FLAGS`, same order. Offsets are for Tidus.')
        out.append('pub static OVERDRIVE_MODE_COUNTERS: &[Counter] = &[')
        for n, o, s in counts: out.append(f'    Counter {{ offset: {o}, size: {s} }},')
        out.append('];\n')
open('src/flags.rs', 'w').write('\n'.join(out))
print('wrote src/flags.rs')
