"""精确检测 TEAC 表盘的刻度，并用径向线交点求指针轴心。

刻度是从弧线向外（上方）伸出的径向短线；标签在更上方。
弧线本身是一条细曲线，要避开：只在刻度顶部所在的窄带里找深色列。
"""

import bz2
import json
import struct
from pathlib import Path

data = bz2.decompress(Path(r"C:\Program Files\foobar2000\VUmeter\08-5_onv.bin").read_bytes())
width, height, frames, zero_frame = struct.unpack_from("<HHHH", data, 0)
n = frames * 4
bg_start = 8 + n
bg = data[bg_start : bg_start + width * height * 4]

lum = []
for y in range(height):
    base = y * width * 4
    lum.append(
        [
            (bg[base + x * 4 + 2] * 299 + bg[base + x * 4 + 1] * 587 + bg[base + x * 4] * 114) // 1000
            for x in range(width)
        ]
    )

# 刻度顶部带（避开标签与弧线）
TOP, BOT = 160, 198
THRESH = 110
runs = []
in_run = False
for x in range(150, 1010):
    dark = sum(1 for y in range(TOP, BOT) if lum[y][x] < THRESH)
    if dark >= 3 and not in_run:
        start = x
        in_run = True
    elif dark < 3 and in_run:
        runs.append((start, x - 1))
        in_run = False
if in_run:
    runs.append((start, 1009))

print(f"刻度段 {len(runs)} 个:")
ticks = []
for a, b in runs:
    # 上端 y（最靠上的一行）
    ys = [y for y in range(TOP, BOT) if any(lum[y][x] < THRESH for x in range(a, b + 1))]
    if not ys:
        continue
    top_y = min(ys)
    # 向下延伸到弧线（该列最后一个深色行，限制在刻度带下方一点）
    ext = []
    for y in range(top_y, min(height, top_y + 120)):
        if any(lum[y][x] < THRESH for x in range(a, b + 1)):
            ext.append(y)
    bot_y = max(ext) if ext else top_y
    ticks.append(
        {
            "x0": a,
            "x1": b,
            "cx": (a + b) / 2,
            "top_y": top_y,
            "bot_y": bot_y,
            "len": bot_y - top_y,
        }
    )
    print(
        f"  x={a}..{b} 中点={(a+b)/2:6.1f} 上端y={top_y:3d} 下端y={bot_y:3d} 长={bot_y-top_y:3d}"
    )

# 刻度是径向线：求所有直线的交点 -> 轴心
import itertools


def intersect(l1, l2):
    (x1, y1, x2, y2) = l1
    (x3, y3, x4, y4) = l2
    d = (x1 - x2) * (y3 - y4) - (y1 - y2) * (x3 - x4)
    if abs(d) < 1e-9:
        return None
    a = x1 * y2 - y1 * x2
    b = x3 * y4 - y3 * x4
    return ((a * (x3 - x4) - (x1 - x2) * b) / d, (a * (y3 - y4) - (y1 - y2) * b) / d)


lines = [
    (t["cx"], t["top_y"], t["cx"], t["bot_y"])
    for t in ticks
    if t["len"] > 20
]
pts = []
for l1, l2 in itertools.combinations(lines, 2):
    p = intersect(l1, l2)
    if p and 300 < p[0] < 900 and 300 < p[1] < 700:
        pts.append(p)
if pts:
    px = sorted(p[0] for p in pts)
    py = sorted(p[1] for p in pts)
    pivot = (px[len(px) // 2], py[len(py) // 2])
    print(f"\n轴心 = ({pivot[0]:.1f}, {pivot[1]:.1f})   （{len(pts)} 个交点样本）")
else:
    pivot = None
    print("\n轴心求解失败")

out = {
    "width": width,
    "height": height,
    "pivot": pivot,
    "ticks": [
        {
            "cx": t["cx"],
            "top_y": t["top_y"],
            "bot_y": t["bot_y"],
            "len": t["len"],
        }
        for t in ticks
    ],
}
Path(r"C:\git\winspec\winspectrum\assets\vu_panel.json").write_text(
    json.dumps(out, indent=2), encoding="utf-8"
)
print("已写 assets/vu_panel.json")
