"""测量 foo_vis 频谱图的网格线位置与轴范围。

用法: python tools\\analyze_fb2k_grid.py <截图> <x> <y> <w> <h>
"""

import sys

from PIL import Image

src = sys.argv[1]
x, y, w, h = (int(v) for v in sys.argv[2:6])
im = Image.open(src).convert("RGB").crop((x, y, x + w, y + h))
px = im.load()
W, H = im.size
print(f"crop origin=({x},{y}) size={W}x{H}")


def lum(i, j):
    r, g, b = px[i, j]
    return (r + g + b) / 3


# 每列的最大亮度 -> 竖线位置
colmax = [max(lum(i, j) for j in range(H)) for i in range(W)]
rowmax = [max(lum(i, j) for i in range(W)) for j in range(H)]

bg = min(colmax)
print("bg(min col max) =", bg)

def runs(prof, thr):
    out = []
    for k, v in enumerate(prof):
        if v >= thr:
            if out and k - out[-1][-1] <= 1:
                out[-1].append(k)
            else:
                out.append([k])
    return [g[0] for g in out], [len(g) for g in out]

for thr in (bg + 6, bg + 12, bg + 20):
    cols, cw = runs(colmax, thr)
    rows, rh = runs(rowmax, thr)
    print(f"--- thr={thr:.0f} ---")
    print(f"  vertical ({len(cols)}):", cols[:40])
    if len(cols) > 1:
        d = [cols[i + 1] - cols[i] for i in range(len(cols) - 1)]
        print(f"  v spacing: {d[:20]} ... min={min(d)} max={max(d)}")
    print(f"  horizontal ({len(rows)}):", rows[:40])
    if len(rows) > 1:
        d = [rows[i + 1] - rows[i] for i in range(len(rows) - 1)]
        print(f"  h spacing: {d[:20]} ... min={min(d)} max={max(d)}")
