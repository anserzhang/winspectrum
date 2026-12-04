import math
import struct

from PIL import Image

PANEL = r"C:\git\winspec\winspectrum\assets\vu_panel.png"
BIN = r"C:\git\winspec\winspectrum\assets\vu_needle.bin"

im = Image.open(PANEL).convert("RGB")
W, H = im.size
px = im.load()

b = open(BIN, "rb").read()
i = 8
frames, zero_frame, n_anchor = struct.unpack_from("<III", b, i)
i += 12
pivot_x, pivot_y, r0, r1 = struct.unpack_from("<ffff", b, i)
i += 16
rgb = tuple(b[i:i + 3])
i += 3
anchors = []
for _ in range(n_anchor):
    anchors.append(struct.unpack_from("<ff", b, i))
    i += 8
tips = []
for _ in range(frames):
    tips.append(struct.unpack_from("<ff", b, i))
    i += 8

print("panel %dx%d pivot=(%.2f,%.2f) r0=%.2f r1=%.2f frames=%d zero=%d rgb=%s" %
      (W, H, pivot_x, pivot_y, r0, r1, frames, zero_frame, rgb))


def lum(x, y):
    xi, yi = int(round(x)), int(round(y))
    if xi < 0 or yi < 0 or xi >= W or yi >= H:
        return 255
    r, g, bb = px[xi, yi]
    return 0.299 * r + 0.587 * g + 0.114 * bb


def ang_of(x, y):
    return math.degrees(math.atan2(pivot_y - y, x - pivot_x))


# 黑色刻度：沿半径找最暗点
def dark_at(a, rr):
    x = pivot_x + rr * math.cos(math.radians(a))
    y = pivot_y - rr * math.sin(math.radians(a))
    return lum(x, y)


print("angle : min-lum along radius 300..470 (刻度处会出现很黑的点)")
prev = None
for ai in range(0, 3001):
    a = 55.0 + ai * (70.0 / 3000.0)
    mn = min(dark_at(a, rr) for rr in range(300, 470, 2))
    if mn < 55:
        print("   %6.2f  minlum=%5.1f" % (a, mn))

print()
print("needle tip angles:")
for idx in (0, 1, 5, 10, 14, 15, 16, 17, 18, 19, 20, 22, 25, 30, 40, 49, 100, 147, 190, 207, 208):
    x, y = tips[idx]
    print("   frame %4d tip=(%7.1f,%7.1f) angle=%7.3f" % (idx, x, y, ang_of(x, y)))
print()
print("anchors:")
for db, fr in anchors:
    i0 = int(fr)
    i1 = min(i0 + 1, frames - 1)
    t = fr - i0
    x = tips[i0][0] + (tips[i1][0] - tips[i0][0]) * t
    y = tips[i0][1] + (tips[i1][1] - tips[i0][1]) * t
    print("   dB=%6.2f frame=%7.2f tip=(%7.1f,%7.1f) angle=%7.3f" % (db, fr, x, y, ang_of(x, y)))
