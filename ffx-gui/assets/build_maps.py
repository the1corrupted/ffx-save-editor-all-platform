#!/usr/bin/env python3
"""SUPERSEDED: the app's maps now come from source/game_layout_to_map.py (the game's own
layouts). Running this script overwrites them with the old traced maps.

Turn a sphere grid picture into the vector map the app draws: `<kind>_map.txt`.

    pip install opencv-python-headless numpy scipy
    python3 build_maps.py original     # reads source/original_grid.png + source/original_grid_circles.txt
    python3 build_maps.py expert       # reads source/expert_grid.png   + source/expert_grid_circles.txt

The two source pictures look nothing alike (a clean web drawing and a scanned guide page), so the
app doesn't show them. Instead both are reduced to the same three things and drawn in one style:

* nodes: the circles found by source/detect_nodes.py, in the same order (so circle numbers in the
  user's node assignments stay valid), scaled so the typical node has radius 10 on every grid;
* the kind of each node, read from its colour. Both pictures use the guide's colour code:
  red = Strength / Magic, blue = Defense / Magic Defense, yellow = Agility / Accuracy / Evasion /
  Luck, green = HP / MP, pink = abilities, numbered = locks, plain = empty. Once a node number is
  assigned to a circle, the app uses the node type from the save instead;
* links: for each pair of nearby nodes, a straight or curved line is tried; it is kept when the
  picture has path paint along most of it, and shortest links claim the paint first.

Output lines (coordinates in map units):
    size W H
    source OX OY S          map = (source pixel - (OX, OY)) * S
    node X Y R KIND         one per circle, in circle order
    link A B BEND           BEND = sideways offset of the curve's middle (0 = straight)
"""
import sys
import cv2
import numpy as np
from scipy.spatial import cKDTree

KIND = sys.argv[1]
HERE = sys.path[0] or "."
NODE_R = 10.0
MARGIN = 30.0


def load():
    im = cv2.imread(f"{HERE}/source/{KIND}_grid.png")
    c = np.array([[float(v) for v in l.split()] for l in open(f"{HERE}/source/{KIND}_grid_circles.txt") if not l.startswith("#")])
    if KIND == "standard":
        # Small drawing: trace at 2x so lines are a few pixels wide.
        im = cv2.resize(im, None, fx=2, fy=2, interpolation=cv2.INTER_CUBIC)
        c = c * 2
    return im, c


def path_mask(im, c):
    """Pixels that look like path lines, with nodes and label boxes removed."""
    hsv = cv2.cvtColor(im, cv2.COLOR_BGR2HSV)
    g = cv2.cvtColor(im, cv2.COLOR_BGR2GRAY)
    if KIND == "standard":
        # Black path lines on white; label pointers are purple, so saturation drops them.
        # (Chroma, not HSV saturation: near-black pixels get a high saturation from noise.)
        chroma = im.max(axis=2).astype(int) - im.min(axis=2).astype(int)
        m = ((g < 110) & (chroma < 45)).astype(np.uint8)
        m[:460, :480] = 0  # title
        m[:760, 1975:] = 0  # legend
        pad = 2
    elif KIND == "original":
        b, gg, r = cv2.split(im)
        m = ((b > 140) & (gg > 100) & (r < 110) & (b.astype(int) - r > 60)).astype(np.uint8)
        pad = 0
    else:
        g2 = cv2.medianBlur(g, 3)
        s = hsv[..., 1]
        local = cv2.medianBlur(g2, 41).astype(int)
        m = (((local - g2) > 22) & (s < 75)).astype(np.uint8)
        sat = ((s > 60) & (g < 235)).astype(np.uint8)
        for x, y, rr in c:
            cv2.circle(sat, (int(x), int(y)), int(rr) + 4, 0, -1)
        sat = cv2.morphologyEx(sat, cv2.MORPH_CLOSE, np.ones((5, 9), np.uint8))
        n, _, st, _ = cv2.connectedComponentsWithStats(sat)
        for i in range(1, n):
            x, y, w, h, a = st[i]
            if a > 60 and w > 18:
                cv2.rectangle(m, (x - 3, y - 3), (x + w + 3, y + h + 3), 0, -1)
        m[:250] = 0
        pad = 1
    for x, y, rr in c:
        cv2.circle(m, (int(x), int(y)), int(rr) + pad, 0, -1)
    return cv2.morphologyEx(m, cv2.MORPH_OPEN, np.ones((2, 2), np.uint8))


def curve(p, q, h, k=40):
    d = q - p
    L = np.linalg.norm(d)
    n = np.array([-d[1], d[0]]) / L
    ctrl = (p + q) / 2 + n * 2 * h
    t = np.linspace(0, 1, k)[:, None]
    return (1 - t) ** 2 * p + 2 * (1 - t) * t * ctrl + t**2 * q


def links(im, c):
    m = path_mask(im, c)
    md = cv2.dilate(m, np.ones((5, 5), np.uint8))
    H, W = m.shape
    thr = {"original": 0.78, "expert": 0.8, "standard": 0.8}[KIND]
    R = np.median(c[:, 2])
    tree = cKDTree(c[:, :2])

    def inner(i, j, pts):
        keep = (np.linalg.norm(pts - c[i, :2], axis=1) > c[i, 2] + 3) & (np.linalg.norm(pts - c[j, :2], axis=1) > c[j, 2] + 3)
        return pts[keep]

    def pix(pts):
        return np.clip(pts[:, 1].astype(int), 0, H - 1), np.clip(pts[:, 0].astype(int), 0, W - 1)

    cand = []
    for i in range(len(c)):
        for j in tree.query_ball_point(c[i, :2], R * 16):
            if j <= i:
                continue
            p, q = c[i, :2], c[j, :2]
            L = np.linalg.norm(q - p)
            best = None
            for frac in [0] + [s * k * 0.03 for k in range(1, 13) for s in (-1, 1)]:
                # One sample per pixel, so short gaps between nearly touching nodes still count.
                pts = inner(i, j, curve(p, q, frac * L, max(40, int(L))))
                if len(pts) < 3:
                    continue
                dd, kk = tree.query(pts)
                if np.any((dd < c[kk, 2] * 0.9) & (kk != i) & (kk != j)):
                    continue  # runs through another node: not a direct link
                cov = md[pix(pts)].mean()
                if best is None or cov > best[0] + 0.02:
                    best = (cov, frac * L)
            if best and best[0] >= thr:
                cand.append((L, i, j, best[1]))
    used = np.zeros_like(m)
    out = []
    for L, i, j, h in sorted(cand):
        pts = inner(i, j, curve(c[i, :2], c[j, :2], h, max(40, int(L))))
        if len(pts) and used[pix(pts)].mean() > 0.4:
            continue  # this paint already belongs to a shorter link
        out.append((i, j, h))
        cv2.polylines(used, [pts.astype(np.int32)], False, 1, int(R * 0.6))
    return out


def kinds(im, c):
    if KIND == "expert":
        im = cv2.medianBlur(im, 3)
    hsv = cv2.cvtColor(im, cv2.COLOR_BGR2HSV)
    out = []
    if KIND == "standard":
        # This drawing fills every stat node with an end-game custom layout, so its colours
        # don't say what the save holds. Only ability nodes (purple icons) are taken from it;
        # every other node is drawn as a plain node until it is linked to a save node.
        for x, y, r in c:
            m = np.zeros(im.shape[:2], np.uint8)
            cv2.circle(m, (int(x), int(y)), max(2, int(r * 0.7)), 1, -1)
            px = hsv[m > 0].astype(int)
            H, S, V = px[:, 0], px[:, 1], px[:, 2]
            purple = ((H >= 125) & (H <= 160) & (S > 60) & (V > 60)).mean()
            out.append("ability" if purple > 0.12 else "empty")
        return out
    for x, y, r in c:
        m = np.zeros(im.shape[:2], np.uint8)
        cv2.circle(m, (int(x), int(y)), max(2, int(r * 0.7)), 1, -1)
        px = hsv[m > 0].astype(int)
        H, S, V = px[:, 0], px[:, 1], px[:, 2]
        if KIND == "original":
            vivid = (S > 110) & (V > 90)
            fr = {
                "red": ((H < 8) | (H > 168)) & vivid,
                "yellow": (H >= 18) & (H <= 38) & vivid,
                "green": (H >= 50) & (H <= 92) & vivid,
                "blue": (H >= 95) & (H <= 128) & vivid,
            }
            fr = {k: v.mean() for k, v in fr.items()}
            magenta = ((H >= 135) & (H <= 167) & vivid).mean()
            best = max(fr, key=fr.get)
            white = ((S < 70) & (V > 170)).mean()
            if magenta > 0.15:
                k = "ability"
            elif fr[best] > 0.2:
                k = best
            elif fr["yellow"] > 0.02:
                k = "yellow"  # Evasion: yellow with black dots
            elif white > 0.04 and (V < 60).mean() > 0.25:
                k = "lock"
            elif V.mean() < 120:
                k = "empty"
            else:
                k = "unknown"
        else:
            vivid = (S > 50) & (V > 70)
            fr = {
                "red": ((H < 10) | (H > 165)) & vivid,
                "yellow": (H >= 15) & (H <= 40) & vivid,
                "green": (H >= 50) & (H <= 95) & vivid,
                "blue": (H >= 98) & (H <= 130) & vivid,
            }
            fr = {k: v.mean() for k, v in fr.items()}
            best = max(fr, key=fr.get)
            pink = (((H >= 140) | (H <= 12)) & (S > 22) & (S < 95)).mean()
            if (V < 60).mean() > 0.05:
                k = "lock"
            elif fr[best] > (0.12 if best in ("green", "blue") else 0.25) and not (best == "red" and np.percentile(S, 75) < 110):
                k = best
            elif pink > 0.25 and (V > 195).mean() > 0.3:
                k = "ability"
            elif V.mean() < 185:
                k = "empty"
            else:
                k = "unknown"
        out.append(k)
    return out


def main():
    im, c = load()
    s = NODE_R / float(np.median(c[:, 2]))
    ox, oy = c[:, 0].min() - c[:, 2].max() - MARGIN / s, c[:, 1].min() - c[:, 2].max() - MARGIN / s
    w = (c[:, 0].max() - ox) * s + MARGIN + NODE_R
    h = (c[:, 1].max() - oy) * s + MARGIN + NODE_R
    ks = kinds(im, c)
    ls = links(im, c)
    lines = [
        f"# {KIND} sphere grid, built by build_maps.py from source/{KIND}_grid.png",
        f"size {w:.0f} {h:.0f}",
        f"source {ox:.2f} {oy:.2f} {s:.5f}",
    ]
    for (x, y, r), k in zip(c, ks):
        lines.append(f"node {(x - ox) * s:.1f} {(y - oy) * s:.1f} {r * s:.1f} {k}")
    for i, j, bend in ls:
        lines.append(f"link {i} {j} {bend * s:.1f}")
    open(f"{HERE}/{KIND}_map.txt", "w").write("\n".join(lines) + "\n")
    from collections import Counter
    print(f"{KIND}: {len(c)} nodes {dict(Counter(ks))}, {len(ls)} links, scale {s:.3f}, size {w:.0f}x{h:.0f}")


main()
