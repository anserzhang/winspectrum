"""测量两版指针的针尖位置与线宽。"""

from pathlib import Path
from PIL import Image
import numpy as np

RUST = Path(r"C:\git\winspec\_shot\new_preview_vu0.png")
ORIG = Path(r"C:\git\winspec\_fb2k\vu\needle_147.png")
r = np.asarray(Image.open(RUST).convert("RGB")).astype(int)
o = np.asarray(Image.open(ORIG).convert("RGB")).astype(int)

# 找针尖：从针轴向右上，找最靠外的"属于针"的像素（比背景暗很多）
def needle_tip(img, x0=600, x1=780, y0=100, y1=500):
    reg = img[y0:y1, x0:x1]
    lum = reg.sum(axis=2)
    idx = np.argwhere(lum < 260)
    if len(idx) == 0:
        return None
    # 针尖 = y 最小且 x 最大的点附近
    ymin = idx[:, 0].min()
    cand = idx[idx[:, 0] <= ymin + 2]
    xmax = cand[:, 1].max()
    return (x0 + int(xmax), y0 + int(ymin))

print("Rust 针尖:", needle_tip(r))
print("原素材针尖:", needle_tip(o))

# 线宽：沿垂直于针方向取一条横截面
def width_at(img, x, y):
    row = img[y, max(0, x - 8):x + 9]
    lum = row.sum(axis=1)
    return [(max(0, x - 8) + i, int(v)) for i, v in enumerate(lum)]

for (x, y) in [(700, 200), (690, 250)]:
    print(f"\nRust 行 y={y} 亮度:")
    print(width_at(r, x, y))
    print(f"原素材 行 y={y} 亮度:")
    print(width_at(o, x, y))
