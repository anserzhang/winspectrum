"""解析 .bin 的指针增量，还原每一帧指针，并求旋转轴心。

编码（规范原文）：
  每帧一串 2 字节大端偏移，直到偶数字节最高位被置起：
  - 最高位未置起：这是一个偏移增量，累加到当前像素位置
  - 最高位置起：低 7 位 = 要覆盖的通道数，从当前像素位置开始逐通道覆盖
  覆盖完后从最后一个被覆盖像素继续累加偏移；遇到 0x80（计数 0）结束。
"""

import math
import struct
import zlib
from pathlib import Path

BIN = Path(r"C:\git\winspec\_fb2k\vu\08-5_onv.bin")
OUT = Path(r"C:\git\winspec\_fb2k\vu")
data = BIN.read_bytes()
width, height, frames, zero_frame = struct.unpack_from("<HHHH", data, 0)
n = frames * 4
needle_offsets = list(struct.unpack_from(f"<{frames}I", data, 8))
bg_start = 8 + n
bg_bytes = width * height * 4
bg = data[bg_start : bg_start + bg_bytes]
lamp_area_start = struct.unpack_from("<I", data, bg_start + bg_bytes)[0]


def parse_delta(buf):
    """返回 [(pixel_index, {channel: value})]

    偏移量以「通道」为单位累加（规范原话：偏移未必落在像素边界上），
    所以 ch = pix // 4，通道序号 = pix % 4。
    """
    out = []
    pos = 0
    ch = 0
    while pos + 2 <= len(buf):
        even = buf[pos]
        odd = buf[pos + 1]
        pos += 2
        if even & 0x80:
            count = even & 0x7F
            if count == 0:
                break
            chans = {}
            for i in range(count):
                if pos >= len(buf):
                    break
                chans[(ch + i) % 4] = buf[pos]
                pos += 1
            out.append((ch // 4, chans))
            ch += count
        else:
            ch += (even << 8) | odd
    return out


def frame_range(f):
    """偏移表里重复的项 = 若干帧共用同一针位（knots 插值），
    所以一段数据属于「到下一个不同偏移之前」的所有帧。"""
    start = needle_offsets[f]
    g = f + 1
    while g < frames and needle_offsets[g] == start:
        g += 1
    end = needle_offsets[g] if g < frames else lamp_area_start
    return start, end


# --- 逐帧解析，找出指针像素 ---
needle_px = {}
for f in range(frames):
    s, e = frame_range(f)
    buf = data[s:e]
    d = parse_delta(buf)
    pts = {}
    for pidx, chans in d:
        x = pidx % width
        y = pidx // width
        if y >= height:
            continue
        b, g, r, a = bg[pidx * 4 : pidx * 4 + 4]
        cur = (b, g, r)
        chmap = {0: "b", 1: "g", 2: "r", 3: "a"}
        for ci, val in chans.items():
            if ci == 3:
                continue
            lst = list(cur)
            lst["bgr".index(chmap[ci])] = val
            cur = tuple(lst)
        pts[(x, y)] = cur
    needle_px[f] = pts
    if f in (0, 1, 50, 100, 147, 200, 208):
        if pts:
            xs = [p[0] for p in pts]
            ys = [p[1] for p in pts]
            print(f"帧 {f}: {len(pts)} 像素  x[{min(xs)},{max(xs)}] y[{min(ys)},{max(ys)}]")
        else:
            print(f"帧 {f}: 空")

# --- 求旋转轴心：多帧直线求交 ---
def fit_line(pts):
    n_ = len(pts)
    if n_ < 10:
        return None
    sx = sum(p[0] for p in pts)
    sy = sum(p[1] for p in pts)
    mx, my = sx / n_, sy / n_
    sxx = sum((p[0] - mx) ** 2 for p in pts)
    syy = sum((p[1] - my) ** 2 for p in pts)
    sxy = sum((p[0] - mx) * (p[1] - my) for p in pts)
    theta = 0.5 * math.atan2(2 * sxy, sxx - syy)
    dx, dy = math.cos(theta), math.sin(theta)
    nx, ny = -dy, dx
    c = nx * mx + ny * my
    return (nx, ny, c), (mx, my)

lines = []
for f in (30, 60, 90, 120, 147, 170, 200):
    r = fit_line(list(needle_px[f].keys()))
    if r:
        lines.append((f, r[0], r[1]))

for f, line, cen in lines:
    nx, ny, c = line
    print(f"帧 {f}: 法向 ({nx:.4f},{ny:.4f}) c={c:.2f}  质心=({cen[0]:.1f},{cen[1]:.1f})")

# 两两求交，取中位数
import itertools

pts_int = []
for (f1, l1, _), (f2, l2, _) in itertools.combinations(lines, 2):
    x1, y1, c1 = l1
    x2, y2, c2 = l2
    det = x1 * y2 - x2 * y1
    if abs(det) < 1e-9:
        continue
    px = (c1 * y2 - c2 * y1) / det
    py = (x1 * c2 - x2 * c1) / det
    pts_int.append((px, py))
if pts_int:
    px = sorted(p[0] for p in pts_int)
    py = sorted(p[1] for p in pts_int)
    pivot = (px[len(px) // 2], py[len(py) // 2])
    print(f"\n轴心估计: ({pivot[0]:.1f}, {pivot[1]:.1f})  来自 {len(pts_int)} 次两两求交")
    print("交点样本:", [(round(a, 1), round(b, 1)) for a, b in pts_int[:6]])

    # 每帧角度
    print("\n帧 -> 角度")
    for f in (0, 20, 50, 100, 147, 180, 208):
        pts = list(needle_px[f].keys())
        if not pts:
            continue
        # 针尖 = 离轴心最远的点
        tip = max(pts, key=lambda p: (p[0] - pivot[0]) ** 2 + (p[1] - pivot[1]) ** 2)
        ang = math.degrees(math.atan2(tip[1] - pivot[1], tip[0] - pivot[0]))
        print(f"  帧 {f}: 针尖 {tip}  角度 {ang:.2f}°")
