# Licensing and Third-Party Notices

FFX Save Editor is an unofficial save editor and format converter for
*Final Fantasy X / X-2 HD Remaster*, written in Rust. This file sets out the license for the project's own code and the origin of
everything else in the repository.

## Project license

Original code in this repository is licensed under the Apache License, Version 2.0. The full text
is in [`LICENSE`](LICENSE). That license does not extend to the material listed in sections 2 to 5,
which remains under the terms of its respective owners.

## 1. Original work

The user interface, the sphere grid map tool, the save checksum code and the Steam save support were
written for this project and verified against real save files and published standards.

## 2. Third-party sources

### FFXED (CC BY-NC-ND 3.0)

FFX Save Editor began as a Rust port of [gabacode/FFXED](https://github.com/gabacode/FFXED), and has
mostly been rewritten and extended since. Some portions still derive from FFXED, including lookup
tables, flag definitions, save offsets, bulk actions and platform export rules.

FFXED is a save editor by fuzzymillipede. The gabacode/FFXED repository holds its source code, which
gabacode recovered from the original program and reorganized.

FFXED by fuzzymillipede is licensed under a
[Creative Commons Attribution-NonCommercial-NoDerivs 3.0 Unported License](http://creativecommons.org/licenses/by-nc-nd/3.0/).
All rights in both works remain with their respective authors. No ownership of the derived portions
is claimed, and they are not offered under Apache-2.0.

### Save converter (license unverified)

This project also draws on the
[Final Fantasy X HD Cross-platform Save Converter](https://github.com/mrhappyasthma/Final-Fantasy-X-HD-Cross-platform-Save-Converter)
by mrhappyasthma. Its license terms are unverified, and any terms that apply to it govern the
portions derived from it.

### Grayfox96

Sphere grid node positions, links and contents come from
[FFX-Sphere-Grid-viewer](https://github.com/Grayfox96/FFX-Sphere-Grid-viewer), copyright (c) 2024
Grayfox96. Weapon and armor ability data and the monsters' names and numbers come from
[FFX-RNG-tracker](https://github.com/Grayfox96/FFX-RNG-tracker), copyright (c) 2021 Grayfox96. Both
are used under the MIT License.

### Karifean

Names of values in the list of unmapped values come from
[FFXDataParser](https://github.com/Karifean/FFXDataParser), copyright (c) 2026 Karifean, used under the
MIT License.

### Save format research

What some values in the save mean was learned from [Fahrenheit](https://github.com/fahrenheit-crew/fahrenheit),
[ffx-rust](https://github.com/finalpantasy/ffx-rust) and
[ffx-atel-sharp](https://github.com/yutamago/ffx-atel-sharp). No code from them is included.

### Game data

The underlying game data is the property of Square Enix.

### Community sphere grid maps

Sphere grid drawings from anna.chimp.ca/ffx, Zomgmeister and a printed strategy guide were consulted
for reference. They are owned by their respective authors and are not included in this project.

## 3. Bundled save files

The save files bundled in `ffx-core/tests/fixtures/` are not covered by the Apache-2.0 license.

## 4. Rust dependencies

The crates listed in `Cargo.lock` (eframe/egui, egui_commonmark, rfd, image and their dependencies)
are the property of their respective authors and are used under their own licenses, mostly MIT
and/or Apache-2.0.

## 5. Trademarks

*Final Fantasy X / X-2 HD Remaster*, Steam, Nintendo Switch, PlayStation, PS2,
PS3, PS4, and PS Vita are trademarks or registered trademarks of their respective
owners. This tool is unofficial and is not affiliated with, endorsed by, or
sponsored by Square Enix or any platform holder.
