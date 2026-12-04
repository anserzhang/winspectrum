"""裁剪截图里的指定区域，便于逐一核对视觉细节。

用法: python tools\\crop.py <输入png> <输出png> <x> <y> <w> <h> [放大倍数]
"""

import sys
from pathlib import Path

from PIL import Image

src = Path(sys.argv[1])
dst = Path(sys.argv[2])
x, y, w, h = (int(v) for v in sys.argv[3:7])
zoom = float(sys.argv[7]) if len(sys.argv) > 7 else 1.0

im = Image.open(src).convert("RGB")
box = (x, y, x + w, y + h)
crop = im.crop(box)
if zoom != 1.0:
    crop = crop.resize((int(crop.width * zoom), int(crop.height * zoom)), Image.LANCZOS)
crop.save(dst)
print("saved", dst, crop.size, "from", box)
