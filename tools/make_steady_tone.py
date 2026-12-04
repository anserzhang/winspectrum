"""生成稳态多音测试 WAV，用来和 foobar2000 的可视化做逐段比对。

用法: python tools\\make_steady_tone.py [时长秒] [输出路径]
"""

import math
import struct
import sys
import wave
from pathlib import Path

SR = 48000
DUR = float(sys.argv[1]) if len(sys.argv) > 1 else 20.0
OUT = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(r"C:\git\winspec\_shot\test_steady.wav")

# (频率 Hz, 峰值电平 dBFS)
TONES = [
    (60.0, -12.0),
    (150.0, -18.0),
    (400.0, -22.0),
    (1000.0, -16.0),
    (4000.0, -24.0),
    (12000.0, -30.0),
]

n = int(SR * DUR)
frames = bytearray()
for i in range(n):
    t = i / SR
    # 2 秒淡入淡出，避免起音爆音
    fade = min(1.0, t / 2.0, (DUR - t) / 2.0)
    s = 0.0
    for f, db in TONES:
        s += (10 ** (db / 20.0)) * math.sin(2 * math.pi * f * t)
    v = int(max(-1.0, min(1.0, s * fade)) * 32767)
    frames += struct.pack("<hh", v, v)

with wave.open(str(OUT), "wb") as w:
    w.setnchannels(2)
    w.setsampwidth(2)
    w.setframerate(SR)
    w.writeframes(bytes(frames))
print("wrote", OUT, OUT.stat().st_size, "bytes", f"{DUR}s")
print("tones:", TONES)
