import sys
from PIL import Image

path = sys.argv[1]
im = Image.open(path).convert("RGB")
w, h = im.size
px = im.load()

# find columns containing saturated (non-gray) pixels -> bars
def sat(p):
    r, g, b = p
    return max(p) - min(p)

bar_cols = []
for x in range(w):
    s = 0
    for y in range(h):
        p = px[x, y]
        if sat(p) > 40 and max(p) > 90:
            s += 1
    if s > 5:
        bar_cols.append((x, s))

if not bar_cols:
    print("no bar columns found")
    sys.exit()

xs = [c for c, _ in bar_cols]
print("image", w, "x", h)
print("bar x range:", min(xs), max(xs), "count cols:", len(xs))
# contiguous groups
groups = []
start = xs[0]
prev = xs[0]
for x in xs[1:]:
    if x != prev + 1:
        groups.append((start, prev))
        start = x
    prev = x
groups.append((start, prev))
print("groups:", groups)

for (gx0, gx1) in groups[:3]:
    cx = (gx0 + gx1) // 2
    print("--- column", cx, "group", gx0, gx1)
    prevrow = None
    for y in range(h):
        p = px[cx, y]
        # print rows where color changes or is dark
        if prevrow is None or p != prevrow:
            print("  y=%4d rgb=%s" % (y, p))
        prevrow = p
