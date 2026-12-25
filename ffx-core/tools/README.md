# tools

Generators that rebuild `src/tables.rs`, `src/flags.rs` and `src/misc_flags.rs` from
`FFXSaveEditor.java` in [gabacode/FFXED](https://github.com/gabacode/FFXED).
Run from the `ffx-core` folder:

    python3 tools/extract_tables.py path/to/FFXSaveEditor.java
    python3 tools/gen_tables.py
    python3 tools/gen_flags.py path/to/FFXSaveEditor.java
    python3 tools/gen_misc.py path/to/FFXSaveEditor.java > src/misc_flags.rs

`src/ability_types/data.rs` (which auto-abilities go on weapons and which on armor) is built from
`ffx_rng_tracker/data/data_files/ffx_mon_data.csv` in Grayfox96/FFX-RNG-tracker (MIT, commit 27e1864):

    python3 tools/gen_ability_types.py path/to/ffx_mon_data.csv > src/ability_types/data.rs
