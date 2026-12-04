import sys

from PIL import Image


def label_rows(path, x0, x1, y0, y1, thr=120):
    im = Image.open(path).convert("RGB")
    px = im.load()
    rows = []
    for y in range(y0, y1):
        n = 0
        for x in range(x0, x1):
            r, g, b = px[x, y]
            if (r + g + b) / 3.0 > thr:
                n += 1
        rows.append((y, n))
    groups = []
    cur = None
    for y, n in rows:
        if n >= 1:
            if cur is None:
                cur = [y, y, n]
            else:
                cur[1] = y
                cur[2] += n
        else:
            if cur is not None:
                groups.append(tuple(cur))
                cur = None
    if cur is not None:
        groups.append(tuple(cur))
    return groups


def label_cols(path, y0, y1, x0, x1, thr=120):
    im = Image.open(path).convert("RGB")
    px = im.load()
    cols = []
    for x in range(x0, x1):
        n = 0
        for y in range(y0, y1):
            r, g, b = px[x, y]
            if (r + g + b) / 3.0 > thr:
                n += 1
        cols.append((x, n))
    groups = []
    cur = None
    for x, n in cols:
        if n >= 1:
            if cur is None:
                cur = [x, x]
            else:
                cur[1] = x
        else:
            if cur is not None:
                groups.append(tuple(cur))
                cur = None
    if cur is not None:
        groups.append(tuple(cur))
    return groups


path = sys.argv[1]
mode = sys.argv[2]
args = [int(v) for v in sys.argv[3:]]
if mode == "rows":
    g = label_rows(path, *args)
    print("row groups (y0,y1,px):")
    prev = None
    for r in g:
        d = ("  d=%d" % (r[0] - prev)) if prev is not None else ""
        print("   %s %s" % (r, d))
        prev = r[0]
else:
    g = label_cols(path, *args)
    print("col groups (x0,x1):")
    prev = None
    for r in g:
        d = ("  d=%d" % (r[0] - prev)) if prev is not None else ""
        print("   %s center=%.1f%s" % (r, (r[0] + r[1]) / 2.0, d))
        prev = r[0]
