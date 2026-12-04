"""生成一支接近满刻度的稳态音，用来采样频谱柱体渐变的上半段。

用法: python tools\\make_loud_tone.py [时长秒] [输出路径] [电平dBFS]
"""

import math
import struct
import sys
import wave
from pathlib import Path

SR = 48000
DUR = float(sys.argv[1]) if len(sys.argv) > 1 else 20.0
OUT = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(r"C:\git\winspec\_shot\test_loud.wav")
LEVEL_DB = float(sys.argv[3]) if len(sys.argv) > 3 else -3.0

amp = 10 ** (LEVEL_DB / 20.0)
n = int(SR * DUR)
frames = bytearray()
for i in range(n):
    t = i / SR
    fade = min(1.0, t / 1.0, (DUR - t) / 1.0)
    s = amp * fade * math.sin(2 * math.pi * 1000.0 * t)
    v = int(max(-1.0, min(1.0, s)) * 32767)
    frames += struct.pack("<hh", v, v)

with wave.open(str(OUT), "wb") as w:
    w.setnchannels(2)
    w.setsampwidth(2)
    w.setframerate(SR)
    w.writeframes(bytes(frames))
print("wrote", OUT, f"{DUR}s", f"{LEVEL_DB} dBFS @1kHz")
