"""把 Rust 渲染的 1:1 表盘和原始 .bin 解码帧逐像素比对。"""

import sys
from pathlib import Path
from PIL import Image, ImageChops

RUST = Path(sys.argv[1] if len(sys.argv) > 1 else r"C:\git\winspec\_shot\new_preview_vu0.png")
ORIG = Path(r"C:\git\winspec\_fb2k\vu\needle_147.png")

a = Image.open(RUST).convert("RGB")
b = Image.open(ORIG).convert("RGB")
print("Rust:", a.size, " 原素材:", b.size)
if a.size != b.size:
    b = b.resize(a.size)

diff = ImageChops.difference(a, b)
bbox = diff.getbbox()
print("差异包围盒:", bbox)

# 差异统计
import numpy as np
d = np.asarray(diff).astype(int).sum(axis=2)
print("平均差 %.3f  最大差 %d  差异>30 的像素 %d / %d" % (d.mean(), d.max(), (d > 30).sum(), d.size))
ys, xs = np.where(d > 30)
if len(xs):
    print("差异集中区域 x %d..%d  y %d..%d" % (xs.min(), xs.max(), ys.min(), ys.max()))
    print("前 10 个差异像素:", [(int(x), int(y), int(d[y, x])) for x, y in zip(xs[:10], ys[:10])])

out = Path(r"C:\git\winspec\_shot\vu_diff.png")
diff.point(lambda v: min(255, v * 6)).save(out)
print("差异图:", out)

# 并排图
w, h = a.size
sheet = Image.new("RGB", (w, h * 2 + 8), (0, 0, 0))
sheet.paste(a, (0, 0))
sheet.paste(b, (0, h + 8))
sheet.save(r"C:\git\winspec\_shot\vu_side.png")
print("并排图: C:\\git\\winspec\\_shot\\vu_side.png")
