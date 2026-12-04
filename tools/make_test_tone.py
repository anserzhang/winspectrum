"""生成一段测试音频 WAV（扫频 + 节拍），用来给可视化喂信号。

用法: python tools\\make_test_tone.py [时长秒] [输出路径]
"""

import math
import struct
import sys
import wave
from pathlib import Path

SR = 48000
DUR = float(sys.argv[1]) if len(sys.argv) > 1 else 12.0
OUT = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(r"C:\git\winspec\_shot\test_tone.wav")

n = int(SR * DUR)
frames = bytearray()
for i in range(n):
    t = i / SR
    # 每 0.5 秒换一个音高，走 60 Hz -> 12 kHz
    step = int(t / 0.5)
    f = 60.0 * (200.0 ** (min(step, 23) / 23.0))
    env = math.exp(-((t * 2.0) % 1.0) * 3.0)
    s = 0.45 * env * math.sin(2 * math.pi * f * t)
    s += 0.18 * env * math.sin(2 * math.pi * f * 2 * t)
    s += 0.08 * env * math.sin(2 * math.pi * f * 0.5 * t)
    # 低音鼓点
    beat = (t % 0.5)
    s += 0.25 * math.exp(-beat * 22.0) * math.sin(2 * math.pi * 55.0 * beat)
    v = int(max(-1.0, min(1.0, s)) * 30000)
    frames += struct.pack("<hh", v, v)

with wave.open(str(OUT), "wb") as w:
    w.setnchannels(2)
    w.setsampwidth(2)
    w.setframerate(SR)
    w.writeframes(bytes(frames))
print("wrote", OUT, OUT.stat().st_size, "bytes", f"{DUR}s")
