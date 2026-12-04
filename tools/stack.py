"""把两张图缩放到同一宽度后上下拼接，方便逐像素比对。

用法: python tools\\stack.py <图A> <图B> <输出> [缩放宽度]
"""

import sys

from PIL import Image

a = Image.open(sys.argv[1]).convert("RGB")
b = Image.open(sys.argv[2]).convert("RGB")
out = sys.argv[3]
w = int(sys.argv[4]) if len(sys.argv) > 4 else 700

a = a.resize((w, int(a.height * w / a.width)), Image.LANCZOS)
b = b.resize((w, int(b.height * w / b.width)), Image.LANCZOS)
h = max(a.height, b.height)
canvas = Image.new("RGB", (w, h * 2 + 8), (255, 0, 255))
canvas.paste(a, (0, 0))
canvas.paste(b, (0, h + 8))
canvas.save(out)
print("saved", out, canvas.size, "A:", a.size, "B:", b.size)
