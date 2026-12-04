"""Measure the VU needle angle in a burst of frames.

The needle is a thin dark line radiating from the pivot (the black dome at the
bottom of the plate). For each frame we scan a ring around the pivot and pick
the angle whose pixels are darkest - that is where the needle crosses.
"""

import glob
import math
import sys

from PIL import Image

PX, PY = 323.0, 371.0  # pivot (dome centre) in the 649x401 slot crop
R0, R1 = 140.0, 230.0
ANGLES = [a * math.pi / 180.0 for a in range(100, 150)]


def needle_angle(im):
    px = im.load()
    w, h = im.size
    best, best_lum = None, 1e9
    for a in ANGLES:
        lum = 0.0
        n = 0
        for r in range(int(R0), int(R1), 2):
            x = int(round(PX + r * math.cos(a)))
            y = int(round(PY - r * math.sin(a)))
            if 0 <= x < w and 0 <= y < h:
                r0, g0, b0 = px[x, y]
                lum += (r0 + g0 + b0) / 3.0
                n += 1
        if n == 0:
            continue
        lum /= n
        if lum < best_lum:
            best_lum, best = lum, a
    return math.degrees(best) if best is not None else None, best_lum


files = sorted(glob.glob(sys.argv[1]))
for f in files:
    im = Image.open(f).convert("RGB")
    ang, lum = needle_angle(im)
    if ang is None:
        print(f, "no needle")
        continue
    # 静止位 132.27 度，-20 dB 为 128.41 度 -> 角度越小读数越高
    print("%s  角度 %.2f 度  亮度 %.0f" % (f, ang, lum))
