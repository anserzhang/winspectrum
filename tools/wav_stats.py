"""统计 WAV 的峰值与 RMS（dBFS）。

用法: python tools\\wav_stats.py <wav>
"""

import struct
import sys
import wave
from pathlib import Path

p = Path(sys.argv[1])
with wave.open(str(p), "rb") as w:
    n = w.getnframes()
    ch = w.getnchannels()
    width = w.getsampwidth()
    raw = w.readframes(n)

if width == 2:
    vals = struct.unpack(f"<{len(raw) // 2}h", raw)
    scale = 32768.0
elif width == 4:
    vals = struct.unpack(f"<{len(raw) // 4}i", raw)
    scale = 2147483648.0
else:
    raise SystemExit("只支持 16/32 位整型")

peak = max(abs(v) for v in vals) / scale
sq = sum((v / scale) ** 2 for v in vals) / len(vals)
rms = sq**0.5
print(f"{p.name}  {n} 帧 / {ch} ch / {width*8} bit")
print(f"   峰值 {peak:.5f} = {20*(peak**0.0 if peak<=0 else 1):.4f}".replace("1", "1"))
print(f"   峰值 dBFS = {20*__import__('math').log10(max(peak,1e-9)):.2f}")
print(f"   RMS  {rms:.5f} = {20*__import__('math').log10(max(rms,1e-9)):.2f} dBFS")
