# Licensing & Notices

This project is a Rust port of a *Final Fantasy X / X-2 HD Remaster* multiplatform
save editor and format-conversion utility.

> **Disclaimer:** This document is a project notice and template, not legal advice.
> Verify all upstream repository licenses and terms before distributing source or
> compiled releases (including on Nexus Mods).

## Project License (Draft — Apache-2.0)

Original code written for this repository is intended to be licensed under the
Apache License, Version 2.0 (the "License"); except where noted below, you may
not use these files except in compliance with the License.

- Full Apache-2.0 text: <https://www.apache.org/licenses/LICENSE-2.0>
- The verbatim Apache-2.0 license text is in the root [`LICENSE`](LICENSE) file so
  tools and hosting platforms recognize it cleanly.
- Parts that are independently verified or written from scratch for this port are
  listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md), together with the
  notices for everything in this repository that is *not* original code.

## How This Port Was Made: Decompiled Source

The Rust code was ported from a **decompiled, obfuscated Java build** of the
editor, not from readable upstream source code. Class, field and method names in
that build were machine-generated (for example `saveData.b(...)`, `FFXSaveEditor.aw`),
and the port reconstructs behaviour, save offsets and lookup tables from it.

This is the largest licensing risk in the project:

- Decompiling a program does not change who owns it. Offsets, tables and logic
  ported from the decompiled build may still be covered by the original author's
  copyright and terms, whatever license this repository uses.
- Item, ability, equipment and node tables in `ffx-core/src/tables.rs` and the
  checkbox definitions in `ffx-core/src/misc_flags.rs` were transcribed from that
  build and are the parts most directly derived from it.
- Until the original author's terms are known, treat those parts as
  "upstream-derived, license unverified" (see below), not as Apache-2.0 original work.

## Upstream Basis & Unverified Licensing

This editor builds on concepts, layouts, and workflows associated with two
community projects whose licensing was not confirmed as clear/permissive at
drafting time:

- **FFXED** — `https://github.com/gabacode/FFXED`
  - Role in this port: Save-editing conventions, character/field references,
    CRC/table observations, and default Switch header context.
  - Status: Licensing unverified; check the repository root, history, and any
    author notes before redistributing ported code or tables.
- **Final Fantasy X HD Cross-platform Save Converter** —
  `https://github.com/mrhappyasthma/Final-Fantasy-X-HD-Cross-platform-Save-Converter`
  - Role in this port: Multiplatform container layout knowledge, conversion
    workflows, and Switch header reference context.
  - Status: Licensing unverified; check the repository root, scripts, and README
    before redistributing ported code or scripts.

### Distribution Rules Until Verified

- Do not treat an unlicensed or ambiguously licensed upstream repository as
  automatically relicensable under Apache-2.0.
- If either project has a copyleft license (such as GPL), follow that license's
  terms for any derivative portions rather than Apache-2.0 alone.
- If you obtain written permission or replace borrowed tables/code with
  independently verified/clean-room implementations, record that in
  `THIRD_PARTY_NOTICES.md`.

## Bundled Assets With Their Own Copyright

These files are **not** covered by the Apache-2.0 grant above. Each has its own
owner. Details and per-file notes are in `THIRD_PARTY_NOTICES.md`.

| File(s) | What it is | Owner / source |
|---|---|---|
| `ffx-gui/assets/source/original_grid.png` | Original sphere grid drawing | anna.chimp.ca/ffx (site author) |
| `ffx-gui/assets/source/expert_grid.png` | Expert sphere grid, scanned from a printed strategy guide | The guide's publisher |
| `ffx-gui/assets/source/standard_grid.png` | Standard (PAL/International) sphere grid drawing | Zomgmeister (its author) |
| `ffx-gui/assets/*_map.txt`, `ffx-gui/assets/source/*_circles.txt` | Node positions and links traced from the two images | Derived from those images |
| `ffx-core/tests/fixtures/ffx_000.work`, `ffx_012` | Real Steam save files used as test fixtures | One from the project owner's playthrough, one from a Nexus Mods upload (its uploader) |

**Until permission is confirmed, leave these out of public releases.** The app
builds and runs without the two source images (it embeds only the traced
`*_map.txt` files). The save fixtures are compiled into the tests, so the tests
that use them would need to be gated before a release that leaves them out. Note that the traced map files are derived from
the images, so they carry the same question.

## Game & Platform Notices

*Final Fantasy X / X-2 HD Remaster*, Steam, Nintendo Switch, PlayStation, PS2,
PS3, PS4, and PS Vita are trademarks or registered trademarks of their respective
owners. This tool is unofficial and is not affiliated with, endorsed by, or
sponsored by Square Enix or any platform holder.
