#!/usr/bin/env python3
"""生成托盘图标 assets/tray.ico。

纯标准库实现：先在内存里画好 16/32/48 三档尺寸的 RGBA 像素，
再打包成 ICO（每个尺寸用 32bpp BMP：BITMAPINFOHEADER + BGRA 像素 + AND 掩膜）。

图案和程序主界面一致：五根频谱柱，柱色按「下绿上红」的渐变取。

用法：python tools/make_tray_icon.py
"""

from __future__ import annotations

import struct
from pathlib import Path

# 与 src/config.rs 里的 colors 渐变一致（自下而上）
STOPS = [
    (0.00, (0x00, 0xE0, 0x00)),
    (0.25, (0x00, 0xFF, 0x40)),
    (0.50, (0xE0, 0xE0, 0x00)),
    (0.75, (0xFF, 0x80, 0x00)),
    (1.00, (0xFF, 0x00, 0x00)),
]

# 五根柱子的相对高度
BAR_HEIGHTS = (0.45, 0.80, 1.00, 0.62, 0.32)


def gradient(t: float) -> tuple[int, int, int]:
    """t: 0 = 底部，1 = 顶部。"""
    t = max(0.0, min(1.0, t))
    for i in range(len(STOPS) - 1):
        t0, c0 = STOPS[i]
        t1, c1 = STOPS[i + 1]
        if t0 <= t <= t1:
            k = 0.0 if t1 == t0 else (t - t0) / (t1 - t0)
            return tuple(round(a + (b - a) * k) for a, b in zip(c0, c1))
    return STOPS[-1][1]


def draw(size: int) -> list[list[tuple[int, int, int, int]]]:
    """画 RGBA 像素，背景透明。"""
    margin = 1
    gap = 1
    count = len(BAR_HEIGHTS)
    bar_w = max(1, (size - 2 * margin - (count - 1) * gap) // count)
    usable = size - 2 * margin

    px = [[(0, 0, 0, 0) for _ in range(size)] for _ in range(size)]

    x = margin
    for i, rel in enumerate(BAR_HEIGHTS):
        h = max(2, round(usable * rel))
        # 这根柱顶端的颜色由顶端在整条柱轴上的位置决定
        top_t = (usable - h) / usable if usable else 0.0
        c = gradient(top_t)
        for yy in range(size - margin - h, size - margin):
            for xx in range(x, min(x + bar_w, size)):
                px[yy][xx] = (c[0], c[1], c[2], 255)
        x += bar_w + gap

    return px


def bmp_chunk(size: int, px: list[list[tuple[int, int, int, int]]]) -> bytes:
    """打包成 ICO 里用的 32bpp BMP（自下而上 + AND 掩膜）。"""
    header = struct.pack(
        "<IiiHHIIiiII",
        40,            # biSize
        size,          # biWidth
        size * 2,      # biHeight（XOR 图 + AND 掩膜）
        1,             # biPlanes
        32,            # biBitCount
        0,             # biCompression = BI_RGB
        size * size * 4,
        0,
        0,
        0,
        0,
    )
    body = bytearray()
    for row in reversed(px):
        for r, g, b, a in row:
            body += bytes((b, g, r, a))
    mask_row_bytes = ((size + 31) // 32) * 4
    mask = bytes(mask_row_bytes * size)  # 全 0：完全由 alpha 决定透明
    return header + bytes(body) + mask


def main() -> None:
    out = Path(__file__).resolve().parent.parent / "assets" / "tray.ico"
    sizes = (16, 32, 48)
    images = [(s, bmp_chunk(s, draw(s))) for s in sizes]

    ico = bytearray(struct.pack("<HHH", 0, 1, len(images)))
    offset = 6 + 16 * len(images)
    for size, data in images:
        ico += struct.pack(
            "<BBBBHHII",
            size if size < 256 else 0,
            size if size < 256 else 0,
            0,
            0,
            1,
            32,
            len(data),
            offset,
        )
        offset += len(data)
    for _, data in images:
        ico += data

    out.write_bytes(bytes(ico))
    print(f"wrote {out} ({len(ico)} bytes)")


if __name__ == "__main__":
    main()
