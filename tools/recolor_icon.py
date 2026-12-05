#!/usr/bin/env python3
"""把 Clawd 风格图标的上半脸（珊瑚色）改成下半部分的深藏青，并重配眼睛/腮红。

原始母版 assets/winspectrum_icon_coral.png 是 AI 生成后抠背的 1024x1024 RGBA 图：
上半是珊瑚色圆角方块脸（黑色 "><" 眼睛 + 胭脂色腮红 + 白色高光），
下半是深藏青底 + 频谱柱。

这个脚本按"分层重建"的方式改色，而不是简单替换色值：
  1. 先用颜色分类找出纯背景（珊瑚）像素，逐行做水平插值，补出被眼睛/腮红/高光
     遮住的位置，得到背景色图 B(x, y)（含原来的渐变和边缘暗角）；
  2. 对每个像素，用最小二乘反解它在 背景 / 眼睛 / 腮红 / 高光 四层之间的覆盖率；
  3. 背景层换成下半的深藏青（保留原有的明暗结构），眼睛换成暖米白，腮红换成亮珊瑚粉，
     高光保持纯白。

用法：python tools/recolor_icon.py
"""

from __future__ import annotations

from pathlib import Path

import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "assets" / "winspectrum_icon_coral.png"
OUT = ROOT / "assets" / "winspectrum_icon.png"

# 眼睛/腮红/高光三种覆盖层的原色（从母版取样）
EYE = np.array([0.0, 9.0, 40.0])
BLUSH = np.array([226.0, 62.0, 75.0])
WHITE = np.array([255.0, 255.0, 255.0])

# 改色后的目标色
EYE_NEW = np.array([244.0, 238.0, 228.0])   # 暖米白：深底上不糊
BLUSH_NEW = np.array([255.0, 126.0, 140.0])  # 亮珊瑚粉：深底上仍有存在感
WHITE_NEW = WHITE

MIN_COVERAGE = 0.12  # 低于这个覆盖率就当纯背景


def luminance(c: np.ndarray) -> np.ndarray:
    return 0.299 * c[..., 0] + 0.587 * c[..., 1] + 0.114 * c[..., 2]


def find_split(rgb: np.ndarray, alpha: np.ndarray) -> int:
    """找珊瑚色上半与藏青下半的分界行。"""
    h = rgb.shape[0]
    rows = []
    for y in range(h):
        band = rgb[y][alpha[y] > 240]
        if band.size == 0:
            rows.append(None)
            continue
        rows.append(band.mean(axis=0))
    best, best_jump = 1, 0
    for y in range(1, h):
        a, b = rows[y - 1], rows[y]
        if a is None or b is None:
            continue
        jump = abs(a - b).sum()
        if jump > best_jump:
            best_jump, best = jump, y
    return best


def navy_field(rgb: np.ndarray, alpha: np.ndarray, split: int, bbox) -> np.ndarray:
    """下半藏青底色（整块统一用它；下半本身是平的，最后又按原图贴回）。

    取下半内部若干行的左边缘背景做中位数，避开分界处的暗边和圆角。
    """
    x0 = bbox[0]
    samples = []
    for y in range(split + 20, rgb.shape[0] - 20, 10):
        band = rgb[y, x0 + 20 : x0 + 60][alpha[y, x0 + 20 : x0 + 60] > 240]
        if band.size:
            samples.append(band.mean(axis=0))
    ref = np.median(np.array(samples), axis=0) if samples else np.array([0.0, 16.0, 75.0])
    return np.tile(ref, (rgb.shape[0], 1))


def main() -> None:
    im = Image.open(SRC).convert("RGBA")
    arr = np.asarray(im).astype(np.float64)
    rgb, alpha = arr[..., :3], arr[..., 3]

    ys, xs = np.where(alpha > 200)
    bbox = (int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max()))
    split = find_split(rgb, alpha)
    print(f"bbox={bbox} split_row={split}")

    field = navy_field(rgb, alpha, split, bbox)

    upper = alpha > 0
    upper[:split] = True
    upper[split:] = False

    # ---- 1. 纯背景（珊瑚）像素 ----
    is_white = (rgb.min(axis=2) > 205) & (rgb.max(axis=2) - rgb.min(axis=2) < 45)
    is_eye = rgb.max(axis=2) < 90
    is_blush = (rgb[..., 1] < 0.40 * rgb[..., 0]) & (rgb[..., 0] > 140)
    is_coral = upper & (alpha > 250) & ~is_white & ~is_eye & ~is_blush

    # ---- 2. 逐行水平插值补出背景色图 B ----
    bg = np.zeros_like(rgb)
    for y in range(bbox[1], split):
        cols = np.where(is_coral[y])[0]
        if cols.size == 0:
            bg[y] = rgb[y]
            continue
        if cols.size == 1:
            bg[y] = rgb[y, cols[0]]
            continue
        xs_c, cs = cols, rgb[y, cols]
        for x in range(bbox[0], bbox[2] + 1):
            if is_coral[y, x]:
                bg[y, x] = rgb[y, x]
            else:
                j = int(np.searchsorted(xs_c, x))
                if j == 0:
                    bg[y, x] = cs[0]
                elif j >= len(xs_c):
                    bg[y, x] = cs[-1]
                else:
                    x0, x1 = xs_c[j - 1], xs_c[j]
                    t = (x - x0) / max(1, x1 - x0)
                    bg[y, x] = cs[j - 1] * (1 - t) + cs[j] * t

    # ---- 3. 反解覆盖层（按拟合残差最小挑层，不是按覆盖率最大）----
    def fit(obs: np.ndarray, base: np.ndarray, layer: np.ndarray):
        d = layer - base
        denom = (d * d).sum(axis=2)
        denom = np.where(denom < 1e-6, 1e-6, denom)
        num = ((obs - base) * d).sum(axis=2)
        a = np.clip(num / denom, 0.0, 1.0)
        pred = base * (1 - a[..., None]) + layer * a[..., None]
        residual = np.sqrt(((obs - pred) ** 2).sum(axis=2))
        return a, residual

    layers = (EYE, BLUSH, WHITE)
    fits = [fit(rgb, bg, layer) for layer in layers]
    residual = np.stack([f[1] for f in fits], axis=0)
    best = np.argmin(residual, axis=0)
    a = np.zeros_like(residual[0])
    for i, (a_i, _) in enumerate(fits):
        a = np.where(best == i, a_i, a)
    # 覆盖率锐化：0.12 以下当纯背景，0.67 以上当纯覆盖层，避免边缘出现杂色
    a = np.clip((a - 0.12) / 0.55, 0.0, 1.0)

    # 高光用源图里真正的高光色（纯白），避免把源图的轻微噪点放大成花斑
    near_white = (a > 0.9) & (best == 2)
    white_rep = np.median(rgb[near_white], axis=0) if near_white.any() else WHITE

    # ---- 4. 背景换成下半的深藏青，保留原来的明暗结构 ----
    lum = luminance(bg)
    lmin, lmax = np.percentile(lum[is_coral], 2), np.percentile(lum[is_coral], 98)
    t = np.clip((lum - lmin) / max(1e-6, lmax - lmin), 0.0, 1.0)
    shade = 0.80 + 0.20 * t
    new_bg = field[:, None, :] * shade[..., None]
    new_bg = np.clip(new_bg, 0, 255)

    out = new_bg.copy()
    for idx, color in ((0, EYE_NEW), (1, BLUSH_NEW), (2, white_rep)):
        m = (best == idx) & (a > 0) & (alpha > 250)
        out[m] = out[m] * (1 - a[m][..., None]) + color * a[m][..., None]

    # 下半部分（频谱柱 + 藏青底）保持原样
    out[split:] = rgb[split:]
    # 外圈半透明边缘：统一成藏青，别在轮廓上留亮线
    edge = (alpha > 0) & (alpha < 250) & (np.arange(rgb.shape[0])[:, None] < split)
    out[edge] = field[split]

    final = np.dstack([out, alpha])

    Image.fromarray(final.astype(np.uint8), "RGBA").save(OUT)
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
