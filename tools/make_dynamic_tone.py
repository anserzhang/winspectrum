"""生成一支"有起伏"的测试音：载波幅度每 25 ms 随机跳变，用来对比频谱柱顶的抖动。

用法: python tools\\make_dynamic_tone.py [时长秒] [输出路径] [电平dBFS]
"""

import math
import random
import struct
import sys
import wave
from pathlib import Path

SR = 48000
DUR = float(sys.argv[1]) if len(sys.argv) > 1 else 30.0
OUT = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(r"C:\git\winspec\_shot\test_dynamic.wav")
LEVEL_DB = float(sys.argv[3]) if len(sys.argv) > 3 else -18.0

random.seed(7)
amp = 10 ** (LEVEL_DB / 20.0)

# 每 25 ms 换一次幅度：模拟音乐的瞬态
step = int(SR * 0.025)
env = []
for _ in range(int(DUR * SR) // step + 2):
    env.append(random.uniform(0.15, 1.0))

frames = bytearray()
phase1 = 0.0
phase2 = 0.0
for i in range(int(SR * DUR)):
    e = env[i // step]
    t = i / SR
    fade = min(1.0, t / 0.5, (DUR - t) / 0.5)
    phase1 += 2 * math.pi * 1000.0 / SR
    phase2 += 2 * math.pi * 4000.0 / SR
    s = amp * fade * e * (0.8 * math.sin(phase1) + 0.35 * math.sin(phase2))
    v = int(max(-1.0, min(1.0, s)) * 32767)
    frames += struct.pack("<hh", v, v)

with wave.open(str(OUT), "wb") as w:
    w.setnchannels(2)
    w.setsampwidth(2)
    w.setframerate(SR)
    w.writeframes(bytes(frames))
print("wrote", OUT, f"{DUR}s", f"{LEVEL_DB} dBFS 1k+4k 动态")
