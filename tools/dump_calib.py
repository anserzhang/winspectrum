import struct
import sys

p = r"C:\git\winspec\winspectrum\assets\vu_needle.bin"
b = open(p, "rb").read()
assert b[:8] == b"VUNEEDL1", b[:8]
i = 8
frames, zero_frame, n_anchor = struct.unpack_from("<III", b, i)
i += 12
pivot_x, pivot_y, r0, r1 = struct.unpack_from("<ffff", b, i)
i += 16
rgb = tuple(b[i:i + 3])
i += 3
print("frames=%d zero_frame=%d anchors=%d pivot=(%.2f,%.2f) r0=%.2f r1=%.2f rgb=%s" %
      (frames, zero_frame, n_anchor, pivot_x, pivot_y, r0, r1, rgb))
anchors = []
for _ in range(n_anchor):
    db, fr = struct.unpack_from("<ff", b, i)
    i += 8
    anchors.append((db, fr))
print("anchors:")
for db, fr in anchors:
    print("   dB=%7.2f  frame=%8.3f" % (db, fr))
tips = []
for _ in range(frames):
    x, y = struct.unpack_from("<ff", b, i)
    i += 8
    tips.append((x, y))
print("tips[0]=%s tips[last]=%s" % (tips[0], tips[-1]))
import math
for idx in (0, 1, 2, zero_frame, frames - 1):
    if 0 <= idx < frames:
        x, y = tips[idx]
        ang = math.degrees(math.atan2(pivot_y - y, x - pivot_x))
        print("frame %4d tip=(%.2f,%.2f) angle_from_pivot=%.3f deg" % (idx, x, y, ang))
