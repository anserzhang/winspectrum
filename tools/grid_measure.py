import sys

from PIL import Image

path = sys.argv[1]
im = Image.open(path).convert("RGB")
w, h = im.size
px = im.load()


def lum(p):
    return (p[0] + p[1] + p[2]) / 3.0


def runs_dark(vals, thr):
    out = []
    cur = None
    for k, v in vals:
        if lum(v) <= thr:
            if cur is None:
                cur = [k, k]
            else:
                cur[1] = k
        else:
            if cur is not None:
                out.append(tuple(cur))
                cur = None
    if cur is not None:
        out.append(tuple(cur))
    return out


def hist(vals):
    from collections import Counter
    d = [vals[i + 1][0] - vals[i][0] for i in range(len(vals) - 1)]
    return Counter(d).most_common(10), (min(d) if d else 0), (max(d) if d else 0)


# ---- 竖线（沿一行扫描）----
y = int(sys.argv[2])
row = [(x, px[x, y]) for x in range(w)]
base = sorted(lum(p) for _, p in row)[len(row) // 2]
rr = runs_dark(row, base * 0.55)
print("row y=%d median=%.1f  dark runs=%d" % (y, base, len(rr)))
if rr:
    print("   first:", rr[0], " last:", rr[-1])
    histr, lo, hi = hist(rr)
    print("   spacing hist:", histr, "min", lo, "max", hi)
    # 统计 2px 宽的线位置间隔
    wide = [r[0] for r in rr if r[1] - r[0] + 1 >= 2]
    if len(wide) > 2:
        dw = [wide[i + 1] - wide[i] for i in range(len(wide) - 1)]
        print("   wide-line positions:", wide[:12], "spacing", dw[:12])

# ---- 横线（沿一列扫描）----
x = int(sys.argv[3])
col = [(y, px[x, y]) for y in range(h)]
base2 = sorted(lum(p) for _, p in col)[len(col) // 2]
rc = runs_dark(col, base2 * 0.55)
print("col x=%d median=%.1f  dark runs=%d" % (x, base2, len(rc)))
if rc:
    print("   first:", rc[0], " last:", rc[-1])
    histc, lo, hi = hist(rc)
    print("   spacing hist:", histc, "min", lo, "max", hi)
