#!/usr/bin/env python3
"""Find the node circles on a sphere grid image and print them as "x y r" lines.

    pip install opencv-python-headless numpy
    python3 detect_nodes.py original original_grid.png > original_grid_circles.txt
    python3 detect_nodes.py expert expert_grid.png > expert_grid_circles.txt
    python3 detect_nodes.py standard standard_grid.png > standard_grid_circles.txt

Hough circle detection. Standard (Zomgmeister drawing, 1080 px wide): detected at 2x, legend and title excluded.
Original (anna.chimp.ca drawing): radius 6-10 px, legend box excluded.
Expert (scanned guide page, 1493x2040): median blur, radius 4-12 px, title area excluded. The result is a
list of candidate positions ("x y r" per line, sorted top to bottom). Which save node number each
circle is gets assigned in the app's sphere grid window.
"""
import sys
import cv2

kind, path = sys.argv[1], sys.argv[2]
im = cv2.imread(path)
g = cv2.cvtColor(im, cv2.COLOR_BGR2GRAY)
if kind == "standard":
    # Small drawing (Zomgmeister, 1080 px wide): detect at 2x, report in original pixels.
    g2 = cv2.medianBlur(cv2.resize(g, None, fx=2, fy=2, interpolation=cv2.INTER_CUBIC), 3)
    c = cv2.HoughCircles(g2, cv2.HOUGH_GRADIENT, dp=1, minDist=16, param1=100, param2=20, minRadius=10, maxRadius=20)
    pts = [(float(x) / 2, float(y) / 2, float(r) / 2) for x, y, r in c[0] if not (x > 1980 and y < 1300) and not (x < 470 and y < 230)]
elif kind == "original":
    c = cv2.HoughCircles(g, cv2.HOUGH_GRADIENT, dp=1, minDist=11, param1=80, param2=12, minRadius=6, maxRadius=10)
    pts = [(float(x), float(y), float(r)) for x, y, r in c[0] if not (355 < x < 1080 and y > 1065)]
else:
    g = cv2.medianBlur(g, 3)
    c = cv2.HoughCircles(g, cv2.HOUGH_GRADIENT, dp=1, minDist=10, param1=90, param2=14, minRadius=4, maxRadius=12)
    pts = [(float(x), float(y), float(r)) for x, y, r in c[0] if y > 250]
pts.sort(key=lambda p: (round(p[1] / 12), p[0]))
print(f"# x y r  (detected from {path}; see detect_nodes.py)")
for x, y, r in pts:
    print(f"{x:.1f} {y:.1f} {r:.1f}")
