# tools

Generators that rebuild `src/tables.rs`, `src/flags.rs` and `src/misc_flags.rs` from the original decompiled Java.
Run from the `ffx-core` folder:

    python3 tools/extract_tables.py path/to/FFXSaveEditor.java
    python3 tools/gen_tables.py
    python3 tools/gen_flags.py path/to/FFXSaveEditor.java
    python3 tools/gen_misc.py path/to/FFXSaveEditor.java > src/misc_flags.rs
