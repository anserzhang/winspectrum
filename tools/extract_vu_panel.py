"""按 .bin 规范解出 VU 表盘。

规范（逆向自 Jimmy Cassis，见 foo_vis_vumeter 文档）：
  0  u16 宽
  2  u16 高
  4  u16 帧数
  6  u16 零 dB 帧号
  8  u32[frames]  指针增量偏移表（相对 needle delta 区起点）
  8+n       BGRA 背景位图（宽*高*4）
  ...       指针增量数组（每帧一串 2 字节大端偏移 / 通道覆盖）
"""

import struct
import zlib
from pathlib import Path

BIN = Path(r"C:\git\winspec\_fb2k\vu\08-5_onv.bin")
OUT = Path(r"C:\git\winspec\_fb2k\vu")
OUT.mkdir(parents=True, exist_ok=True)

data = BIN.read_bytes()
width, height, frames, zero_frame = struct.unpack_from("<HHHH", data, 0)
print(f"宽={width} 高={height} 帧数={frames} 零dB帧={zero_frame}")

n = frames * 4
needle_offsets = list(struct.unpack_from(f"<{frames}I", data, 8))

bg_start = 8 + n
bg_bytes = width * height * 4
bg = data[bg_start : bg_start + bg_bytes]
print(f"背景图: {bg_start} .. {bg_start + bg_bytes}")

# 背景是 B8G8R8A8（每像素 BGRA），存成 PNG
rows = []
for y in range(height):
    base = y * width * 4
    row = bytearray(b"\x00")
    for x in range(width):
        p = base + x * 4
        b, g, r, a = bg[p], bg[p + 1], bg[p + 2], bg[p + 3]
        row += bytes((r, g, b, a))
    rows.append(bytes(row))
raw = b"".join(rows)


def chunk(tag, payload):
    return struct.pack(">I", len(payload)) + tag + payload + struct.pack(
        ">I", zlib.crc32(tag + payload) & 0xFFFFFFFF
    )


png = b"\x89PNG\r\n\x1a\n"
png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(raw, 9))
png += chunk(b"IEND", b"")
(OUT / "panel_bg.png").write_bytes(png)
print(f"背景图已保存: {OUT / 'panel_bg.png'}")

# 后续：灯偏移表 + 指针增量数组
lamp_offsets_at = bg_start + bg_bytes
lamp_offsets = list(struct.unpack_from(f"<{frames}I", data, lamp_offsets_at))
needle_area = lamp_offsets_at + n
print(f"指针增量区起点: {needle_area}")
print(f"前 5 个指针偏移: {needle_offsets[:5]}")
print(f"前 5 个灯偏移: {lamp_offsets[:5]}")


def parse_delta(frame_data: bytes):
    """解析一帧的增量：返回 [(起始像素下标, {通道: 值})]"""
    out = []
    pos = 0
    pix = 0
    while pos + 2 <= len(frame_data):
        even = frame_data[pos]
        odd = frame_data[pos + 1]
        pos += 2
        if even & 0x80:
            count = even & 0x7F
            if count == 0:
                break
            channels = {}
            for _ in range(count):
                if pos >= len(frame_data):
                    break
                channels[pos % 4] = frame_data[pos]
                pos += 1
            out.append((pix, channels))
        else:
            pix += (even << 8) | odd
    return out


# 解析第 0 帧、零dB帧、最后一帧
for f in (0, zero_frame, frames - 1):
    start = needle_area + needle_offsets[f]
    end = needle_area + (needle_offsets[f + 1] if f + 1 < frames else len(data) - needle_area)
    deltas = parse_delta(data[start:end])
    xs, ys = [], []
    for pixidx, chans in deltas:
        px = pixidx % width
        py = pixidx // width
        xs.append(px)
        ys.append(py)
    if xs:
        print(
            f"帧 {f}: 增量段 {end-start} 字节, {len(deltas)} 段, "
            f"像素范围 x[{min(xs)},{max(xs)}] y[{min(ys)},{max(ys)}]"
        )
    else:
        print(f"帧 {f}: 增量段 {end-start} 字节, 空（指针未动）")
