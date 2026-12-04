"""生成二进制指针标定资产 assets/vu_needle.bin（避免 Rust 端新增 JSON 依赖）。"""

import bz2
import math
import struct
from pathlib import Path

SRC = Path(r"C:\Program Files\foobar2000\VUmeter\08-5_onv.bin")
ASSETS = Path(r"C:\git\winspec\winspectrum\assets")

data = bz2.decompress(SRC.read_bytes())
W, H, FRAMES, ZERO = struct.unpack_from("<HHHH", data, 0)
n = FRAMES * 4
bg_start = 8 + n
lamp_off_at = bg_start + W * H * 4
lamp_offs = list(struct.unpack_from(f"<{FRAMES}I", data, lamp_off_at))
offs = list(struct.unpack_from(f"<{FRAMES}I", data, 8))
NPX = W * H


def parse_region(start, end):
    fr = data[start:end]
    out = {}
    pos = 0
    j = 0
    while j + 1 < len(fr):
        even, odd = fr[j], fr[j + 1]
        if even & 0x80:
            cnt = even & 0x7F
            if cnt == 0:
                break
            chunk = bytes([odd]) + fr[j + 2:j + 2 + cnt - 1]
            j += 2 + cnt - 1
            for k, v in enumerate(chunk):
                p = pos + k
                if 0 <= p < NPX * 4:
                    out[p] = v
            pos = ((pos + cnt - 1) // 4 + 1) * 4
        else:
            pos += (even << 8) | odd
            j += 2
            if pos > NPX * 4:
                break
    return out


def pixels_of(delta):
    res = {}
    for p, b in delta.items():
        pi = p >> 2
        ch = p & 3
        if pi not in res:
            res[pi] = [0, 0, 0, 0]
        res[pi][ch] = b
    return {k: tuple(v) for k, v in res.items()}


needle = []
for i in range(FRAMES):
    end = offs[i + 1] if i + 1 < FRAMES else lamp_offs[0]
    needle.append(pixels_of(parse_region(offs[i], end)))


def fit_line(pts):
    m = len(pts)
    mx = sum(p[0] for p in pts) / m
    my = sum(p[1] for p in pts) / m
    sxx = sum((p[0] - mx) ** 2 for p in pts)
    syy = sum((p[1] - my) ** 2 for p in pts)
    sxy = sum((p[0] - mx) * (p[1] - my) for p in pts)
    th = 0.5 * math.atan2(2 * sxy, sxx - syy)
    return (mx, my), (math.cos(th), math.sin(th))


A, B = [], []
for pxs in needle:
    if len(pxs) < 20:
        continue
    p0, d = fit_line([(p % W + 0.5, p // W + 0.5) for p in sorted(pxs)])
    nx, ny = -d[1], d[0]
    A.append((nx, ny))
    B.append(nx * p0[0] + ny * p0[1])
sxx = sum(a[0] * a[0] for a in A)
sxy = sum(a[0] * a[1] for a in A)
syy = sum(a[1] * a[1] for a in A)
sx = sum(A[i][0] * B[i] for i in range(len(A)))
sy = sum(A[i][1] * B[i] for i in range(len(A)))
det = sxx * syy - sxy * sxy
PX = (sx * syy - sy * sxy) / det
PY = (sy * sxx - sx * sxy) / det

tips = []
r0s, r1s = [], []
for pxs in needle:
    if len(pxs) < 20:
        continue
    pts = [(p % W + 0.5, p // W + 0.5) for p in sorted(pxs)]
    rr = [math.hypot(x - PX, y - PY) for x, y in pts]
    k = rr.index(max(rr))
    tips.append((pts[k][0], pts[k][1]))
    r0s.append(min(rr))
    r1s.append(max(rr))
R0 = sum(r0s) / len(r0s)
R1 = sum(r1s) / len(r1s)

# 指针颜色（每帧针芯最暗 1/3 像素的均值）
acc = [0, 0, 0]
cnt = 0
for pxs in needle:
    if len(pxs) < 20:
        continue
    for b, g, r, a in sorted(pxs.values(), key=lambda v: v[0] + v[1] + v[2])[: max(1, len(pxs) // 3)]:
        acc[0] += b
        acc[1] += g
        acc[2] += r
        cnt += 1
RGB = [round(acc[0] / cnt), round(acc[1] / cnt), round(acc[2] / cnt)]

# 空帧（0..7）沿用第一有效帧
first = tips[0]
while len(tips) < FRAMES:
    tips.insert(0, first)
tips = tips[:FRAMES]

ANCHORS = [
    (-20.0, 17.5), (-10.0, 49.0), (-7.0, 68.5), (-6.0, 76.0), (-5.0, 83.5),
    (-4.0, 94.0), (-3.0, 104.5), (-2.0, 116.0), (-1.0, 130.0), (0.0, 147.0),
    (1.0, 166.5), (2.0, 188.5), (3.0, 207.0),
]

buf = bytearray()
buf += b"VUNEEDL1"
buf += struct.pack("<I", FRAMES)
buf += struct.pack("<I", ZERO)
buf += struct.pack("<I", len(ANCHORS))
buf += struct.pack("<ffff", PX, PY, R0, R1)
buf += struct.pack("<BBB", RGB[0], RGB[1], RGB[2])
for db, fr in ANCHORS:
    buf += struct.pack("<ff", db, fr)
for x, y in tips:
    buf += struct.pack("<ff", x, y)

(ASSETS / "vu_needle.bin").write_bytes(bytes(buf))
print(f"写 assets/vu_needle.bin  {len(buf)} 字节  pivot=({PX:.1f},{PY:.1f}) r0={R0:.1f} r1={R1:.1f} rgb={RGB}")

# 顺带把 JSON 版删掉（避免两套来源）
old = ASSETS / "vu_needle.json"
if old.exists():
    old.unlink()
    print("删除旧 vu_needle.json")
