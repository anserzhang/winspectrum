#!/usr/bin/env python3
"""把 assets/winspectrum_icon.png 打包成多尺寸 Windows 图标 assets/winspectrum.ico。

输入是一张 1024x1024 的透明 PNG（图像模型生成的母版），输出是 Windows 快捷方式
能直接用的多分辨率 ICO：16/24/32/48/64/128/256 各一份，缩放用 LANCZOS。

用法：python tools/make_app_icon.py
"""

from __future__ import annotations

from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "assets" / "winspectrum_icon.png"
OUT = ROOT / "assets" / "winspectrum.ico"

SIZES = (16, 24, 32, 48, 64, 128, 256)


def main() -> None:
    if not SRC.exists():
        raise SystemExit(f"missing {SRC}")
    im = Image.open(SRC).convert("RGBA")
    im.save(OUT, format="ICO", sizes=[(s, s) for s in SIZES])
    check = Image.open(OUT)
    print(f"wrote {OUT} ({OUT.stat().st_size} bytes), sizes={sorted(check.info['sizes'])}")


if __name__ == "__main__":
    main()
