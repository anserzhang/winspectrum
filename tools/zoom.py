import sys

from PIL import Image

src, dst = sys.argv[1], sys.argv[2]
x0, y0, x1, y1, z = (int(v) for v in sys.argv[3:8])
im = Image.open(src).convert("RGB")
crop = im.crop((x0, y0, x1, y1)).resize(((x1 - x0) * z, (y1 - y0) * z), Image.NEAREST)
crop.save(dst)
print("saved", dst, crop.size)
