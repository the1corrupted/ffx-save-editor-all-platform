#!/usr/bin/env python3
"""Write THIRD_PARTY_LICENSES.txt, the license notices that ship with the release binaries.

Needs cargo-about on PATH. Usage: tools/gen_licenses.py [output file]
Each license text appears once, followed by the copyright lines and crates it covers.
"""
import json
import re
import subprocess
import sys
import textwrap
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = Path(sys.argv[1] if len(sys.argv) > 1 else "THIRD_PARTY_LICENSES.txt")

# These ask for nothing in a compiled program.
NO_NOTICE = {"Zlib", "BSL-1.0", "CC0-1.0"}
LIBM = [
    "Copyright (c) 2018 Jorge Aparicio",
    "Copyright © 2005-2020 Rich Felker, et al.",
    "Copyright © 1993,2004 Sun Microsystems",
    "Copyright © 2003-2011 David Schultz",
    "Copyright © 2003-2009 Steven G. Kargl",
    "Copyright © 2003-2009 Bruce D. Evans",
    "Copyright © 2008 Stephen L. Moshier",
    "Copyright © 2017-2018 Arm Limited",
]
# Crates that ship no copyright line in a license file; taken from their source.
COPYRIGHT = {
    "zbus_xml": ["Copyright (c) 2024 Zeeshan Ali Khan & zbus contributors"],
    "dpi": LIBM,  # holds a part of it
    "libm": LIBM + ["Copyright (c) 2021-2022 Alexei Sibidanov"],
}
# MIT-licensed material that isn't a crate of its own.
MIT_EXTRA = {
    "FFX-Sphere-Grid-viewer": ROOT / "ffx-gui/assets/source/game_layout/LICENSE-FFX-Sphere-Grid-viewer",
    "FFX-RNG-tracker": ROOT / "ffx-core/tools/LICENSE-FFX-RNG-tracker",
    "FFXDataParser": ROOT / "ffx-core/tools/LICENSE-FFXDataParser",
}

about = subprocess.run(
    ["cargo", "about", "generate", "--format", "json", "--workspace", "--locked", "--fail",
     "-c", str(ROOT / "tools/about.toml")],
    cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout
licenses = json.loads(about)["licenses"]

sections = {}  # (license, normalised text) -> title, text, copyright line -> names


def add(lid, title, text, names):
    """File `text` under its license, sharing the wording with crates that use the same one."""
    text = textwrap.dedent(text.replace("\r\n", "\n")).strip()
    notices = []
    if lid == "Apache-2.0":
        body, key = (ROOT / "LICENSE").read_text(encoding="utf-8").strip("\n"), ""
    elif lid == "MIT":
        head, start, rest = text.partition("Permission is hereby granted")
        if not start:
            sys.exit(f"No MIT text found for {names}")
        body, key = start + rest, re.sub(r"\W+", " ", rest).lower().strip()
        notices = [l.strip() for l in head.splitlines() if re.match(r"\s*(copyright|©)", l, re.I)]
    else:
        body = key = text
    section = sections.setdefault((lid, key), (title, body, {}))[2]
    for name in names:
        own = COPYRIGHT.get(name, notices) if lid == "MIT" else notices
        if any("<" in n for n in own):
            sys.exit(f"{name} has no copyright line; add it to COPYRIGHT")
        section.setdefault("\n".join(own), set()).add(name)


for l in licenses:
    names = {u["crate"]["name"] for u in l["used_by"]} - {"ffx-core", "ffx-gui"}
    if l["id"] in NO_NOTICE or not names:
        continue
    add(l["id"], l["name"], l["text"], names)
    if l["id"] == "OFL-1.1":  # egui's bundled fonts
        fonts = Path(l["used_by"][0]["crate"]["manifest_path"]).parent / "fonts"
        mit, vera = (fonts / "Hack-Regular.txt").read_text(encoding="utf-8").split("BITSTREAM VERA LICENSE")
        MIT_EXTRA["emoji-icon-font"] = fonts / "emoji-icon-font-mit-license.txt"
        add("MIT", "MIT License", mit[mit.index("MIT License\n"):], {"Hack font"})
        add("Bitstream-Vera", "Bitstream Vera License", vera, {"Hack font"})
for name, path in MIT_EXTRA.items():
    add("MIT", "MIT License", path.read_text(encoding="utf-8"), {name})
add("Apache-2.0", "Apache License 2.0", "", {"Rust standard library"})

out = ["FFX Save Editor includes the following third-party software."]
for (lid, _), (title, body, groups) in sorted(sections.items()):
    out.append("=" * 80 + f"\n{title}\n" + "=" * 80)
    for notice, names in sorted(groups.items()):
        used = textwrap.fill(", ".join(sorted(names, key=str.lower)), 80, break_on_hyphens=False)
        out.append(f"{notice}\n{used}".strip())
    out.append("-" * 80 + "\n" + "\n".join(
        textwrap.fill(l, 80, break_on_hyphens=False, break_long_words=False) if len(l) > 100 else l
        for l in body.splitlines()))
OUT.write_text("\n\n".join(out) + "\n", encoding="utf-8")
print(f"{OUT}: {len(out) - 1} blocks, {OUT.stat().st_size} bytes")
