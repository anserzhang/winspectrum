"""从 foo_vis_spectrum_analyzer 参考图里采样配色。"""

from collections import Counter
from pathlib import Path
from PIL import Image

P = Path(r"C:\git\winspec\_fb2k\refs\Spectrum-Analyzer-Bars.png")
im = Image.open(P).convert("RGB")
W, H = im.size
px = im.load()
print("参考图尺寸", im.size)

# 直方图：找主要颜色
c = Counter()
for y in range(0, H, 2):
    for x in range(0, W, 2):
        c[px[x, y]] += 1
print("\n主要颜色:")
for col, n in c.most_common(14):
    print(f"  #{col[0]:02X}{col[1]:02X}{col[2]:02X}  {n}")

# 竖直取样：找一根高柱，沿高度取色
print("\n柱体渐变（沿 y 取样）：")
for x in (300, 305, 310, 315):
    col = []
    for y in range(0, H, 8):
        col.append((y, px[x, y]))
    print(f"  x={x}: " + " ".join(f"y{y}:#{r:02X}{g:02X}{b:02X}" for y, (r, g, b) in col if y > 60))
    break

# 背景（右侧空白区）
print("\n背景候选（x>860 区域）:")
bgc = Counter()
for y in range(0, H):
    for x in range(865, W):
        bgc[px[x, y]] += 1
for col, n in bgc.most_common(6):
    print(f"  #{col[0]:02X}{col[1]:02X}{col[2]:02X}  {n}")

# 水平网格线：取一根柱子上方的行，找比上下更亮的行
print("\n中部区域横向扫描（找网格线）:")
row = 150
vals = [(x, px[x, row]) for x in range(60, 300, 1)]
print("  " + " ".join(f"x{x}:#{r:02X}{g:02X}{b:02X}" for x, (r, g, b) in vals[:40]))
