import glob
import sys

from PIL import Image


def bar_top(path):
    im = Image.open(path).convert("RGB")
    w, h = im.size
    px = im.load()
    # 找饱和度最高的列（柱体），再看该列最上面的有色像素
    best_x = -1
    best_sat = 0
    for x in range(w):
        s = 0
        for y in range(h):
            r, g, b = px[x, y]
            d = max(r, g, b) - min(r, g, b)
            if d > 60 and max(r, g, b) > 120:
                s += 1
        if s > best_sat:
            best_sat = s
            best_x = x
    if best_x < 0:
        return None, None
    top = None
    for y in range(h):
        r, g, b = px[best_x, y]
        d = max(r, g, b) - min(r, g, b)
        if d > 60 and max(r, g, b) > 120:
            top = y
            break
    return best_x, top


files = sorted(glob.glob(sys.argv[1]))
tops = []
for f in files:
    x, t = bar_top(f)
    if t is None:
        print("%s -> no bar" % f)
        continue
    tops.append(t)
    print("%s  bar_x=%3d  top_y=%4d" % (f.split("\\")[-1].split("/")[-1], x, t))
if len(tops) > 1:
    print("spread = %d px (min %d, max %d)" % (max(tops) - min(tops), min(tops), max(tops)))
    print("mean = %.2f" % (sum(tops) / len(tops)))
