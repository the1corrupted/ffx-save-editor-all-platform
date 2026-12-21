"""Build <grid>_map.txt from the game's own sphere grid layout data.

The CSVs in game_layout/ are the node, link and default-content tables of the game's
dat01/02/03.dat (layouts) and dat09/10/11.dat (default node contents), as published by
Grayfox96/FFX-Sphere-Grid-viewer (MIT, see game_layout/LICENSE-FFX-Sphere-Grid-viewer).

Map node i is save node i (the save keeps node i's type at 8748 + 2*i), so no matching is needed.

Usage: python3 game_layout_to_map.py   (writes ../original_map.txt, ../standard_map.txt, ../expert_map.txt)
"""
import math
import os

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.join(HERE, "game_layout")
OUT = os.path.dirname(HERE)
SCALE = 0.6  # game units -> map units: closest node pair 43 -> 25.8, so radius-10 icons keep a >= 5 unit gap
MARGIN = 40

GRIDS = [("original", "01", "09"), ("standard", "02", "10"), ("expert", "03", "11")]


def rows(name):
    with open(os.path.join(SRC, name + ".csv")) as f:
        return [[int(x, 16) for x in l.strip().split(",")] for l in f if l.strip()]


def s16(v):
    return (v ^ 0x8000) - 0x8000


for grid, lay, con in GRIDS:
    nodes = rows("nodes_dat" + lay)
    links = rows("links_dat" + lay)
    content = [r[0] for r in rows("dat" + con)]
    pts = [(s16(n[0] | n[1] << 8), s16(n[2] | n[3] << 8)) for n in nodes]
    deg = [0] * len(pts)
    ls = []
    for l in links:
        a, b, c = l[0] | l[1] << 8, l[2] | l[3] << 8, l[4] | l[5] << 8
        deg[a] += 1
        deg[b] += 1
        ls.append((a, b, None if c == 0xFFFF else c))
    used = [deg[i] > 0 or content[i] != 0xFF for i in range(len(pts))]
    xs = [p[0] for i, p in enumerate(pts) if used[i]]
    ys = [p[1] for i, p in enumerate(pts) if used[i]]
    x0, y0 = min(xs), min(ys)
    w = (max(xs) - x0) * SCALE + 2 * MARGIN
    h = (max(ys) - y0) * SCALE + 2 * MARGIN
    out = [
        f"# {grid} sphere grid, from the game's layout data (dat{lay}.dat, contents dat{con}.dat) by game_layout_to_map.py",
        "# map node i = save node i",
        "indexed",
        f"size {w:.0f} {h:.0f}",
    ]
    for i, (x, y) in enumerate(pts):
        kind = "empty" if used[i] else "none"
        out.append(f"node {(x - x0) * SCALE + MARGIN:.1f} {(y - y0) * SCALE + MARGIN:.1f} 10 {kind}")
    for a, b, c in ls:
        out.append(f"link {a} {b} 0" if c is None else f"arc {a} {b} {c}")
    with open(os.path.join(OUT, f"{grid}_map.txt"), "w") as f:
        f.write("\n".join(out) + "\n")
    print(grid, len(pts), "nodes,", sum(used), "used,", len(ls), "links,", sum(c is not None for _, _, c in ls), "arcs, size", round(w), round(h))
