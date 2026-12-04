import sys
from PIL import Image

path = sys.argv[1]
im = Image.open(path).convert("RGB")
w, h = im.size
px = im.load()

x0 = int(sys.argv[2]); x1 = int(sys.argv[3])
y0 = int(sys.argv[4]); y1 = int(sys.argv[5])

print("== vertical column %d ==" % x0)
prev = None
for y in range(y0, min(y1, h)):
    p = px[x0, y]
    if p != prev:
        print("  y=%4d %s" % (y, p))
    prev = p

print("== horizontal row %d ==" % y0)
prev = None
for x in range(max(0, x0 - 10), min(w, x1 + 10)):
    p = px[x, y0]
    if p != prev:
        print("  x=%4d %s" % (x, p))
    prev = p
