#!/usr/bin/env python3
"""从 foobar2000 组件 DLL 里提取位图素材。

用法：
    python tools/extract_fb2k_assets.py <dll> <输出目录>

foobar2000 的可视化组件（foo_vis_spectrum_analyzer / foo_vis_vumeter）
把界面用的位图放在 PE 资源段里：RT_BITMAP 是标准 BMP，
自定义类型 / RT_RCDATA 里常常直接塞 PNG。
脚本把两种都原样导出（PNG 直接存，BMP 转成 PNG 方便预览）。

只做本地个人用途的素材提取；组件本身的著作权仍属原作者。
"""

from __future__ import annotations

import ctypes
import struct
import sys
import zlib
from ctypes import wintypes
from pathlib import Path

LOAD_LIBRARY_AS_DATAFILE = 0x00000002
LOAD_LIBRARY_AS_IMAGE_RESOURCE = 0x00000020
RT_BITMAP = 2
RT_RCDATA = 10

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)

CALLBACK = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HMODULE, ctypes.c_void_p, wintypes.LPARAM)
LANG_CALLBACK = ctypes.WINFUNCTYPE(
    wintypes.BOOL, wintypes.HMODULE, ctypes.c_void_p, ctypes.c_void_p, wintypes.WORD, wintypes.LPARAM
)

EnumResTypeW = kernel32.EnumResourceTypesW
EnumResTypeW.argtypes = [wintypes.HMODULE, CALLBACK, wintypes.LPARAM]
EnumResTypeW.restype = wintypes.BOOL
EnumResNameW = kernel32.EnumResourceNamesW
EnumResNameW.argtypes = [wintypes.HMODULE, ctypes.c_void_p, CALLBACK, wintypes.LPARAM]
EnumResNameW.restype = wintypes.BOOL
EnumResLangW = kernel32.EnumResourceLanguagesW
EnumResLangW.argtypes = [wintypes.HMODULE, ctypes.c_void_p, ctypes.c_void_p, LANG_CALLBACK, wintypes.LPARAM]
EnumResLangW.restype = wintypes.BOOL
FindResourceW = kernel32.FindResourceW
FindResourceW.argtypes = [wintypes.HMODULE, ctypes.c_void_p, ctypes.c_void_p]
FindResourceW.restype = wintypes.HANDLE
LoadResource = kernel32.LoadResource
LoadResource.argtypes = [wintypes.HMODULE, wintypes.HANDLE]
LoadResource.restype = wintypes.HANDLE
LockResource = kernel32.LockResource
LockResource.argtypes = [wintypes.HANDLE]
LockResource.restype = ctypes.c_void_p
SizeofResource = kernel32.SizeofResource
SizeofResource.argtypes = [wintypes.HMODULE, wintypes.HANDLE]
SizeofResource.restype = wintypes.DWORD
LoadLibraryExW = kernel32.LoadLibraryExW
LoadLibraryExW.argtypes = [wintypes.LPCWSTR, wintypes.HANDLE, wintypes.DWORD]
LoadLibraryExW.restype = wintypes.HMODULE


def _name_of(ptr, wide: bool):
    """回调里的名称指针：可能是 MAKEINTRESOURCE(id)（小整数），也可能是字符串。

    EnumResourceTypesW 给的是宽字符串，EnumResourceNamesW / LanguagesW 给的却是 ANSI。
    """
    val = ptr.value if hasattr(ptr, "value") else int(ptr or 0)
    if 0 < val < 0x10000:
        return ("id", val)
    if wide:
        s = ctypes.cast(ctypes.c_void_p(val), ctypes.c_wchar_p).value or ""
    else:
        raw = ctypes.cast(ctypes.c_void_p(val), ctypes.c_char_p).value or b""
        s = raw.decode("mbcs", "replace")
    return ("str", s)


def _find_name(kind, value):
    """给 FindResourceW 用的名称参数。"""
    if kind == "id":
        return ctypes.c_void_p(value)
    return ctypes.c_wchar_p(value)


def collect(hmod):
    """收集 (类型名, 资源名, 语言, 数据) 列表。"""
    types = []
    cb_type = CALLBACK(lambda h, ptype, param: (types.append(ptype), True)[1])
    EnumResTypeW(hmod, cb_type, 0)

    out = []
    for ptype in types:
        tkind, tval = _name_of(ptype, wide=True)
        tname = tval if tkind == "str" else str(tval)

        names = []
        cb_name = CALLBACK(lambda h, pname, param: (names.append(pname), True)[1])
        EnumResNameW(hmod, ptype, cb_name, 0)

        for pname in names:
            nkind, nval = _name_of(pname, wide=False)
            nname = nval if nkind == "str" else str(nval)

            langs = []
            cb_lang = LANG_CALLBACK(
                lambda h, t, n, lang, param: (langs.append(lang), True)[1]
            )
            EnumResLangW(hmod, ptype, pname, cb_lang, 0)

            hres = FindResourceW(
                hmod,
                _find_name(nkind, nval),
                _find_name(tkind, tval),
            )
            if not hres:
                continue
            size = SizeofResource(hmod, hres)
            hloaded = LoadResource(hmod, hres)
            ptr = LockResource(hloaded)
            data = ctypes.string_at(ptr, size) if ptr else b""
            out.append(("RES", tname, nname, langs[0] if langs else 0, data))
    return out


# ---------------------------------------------------------------- BMP -> PNG


def bmp_to_png(data: bytes) -> bytes | None:
    """把标准 BMP（BITMAPINFOHEADER，24/32 位未压缩）转成 PNG。"""
    if len(data) < 14 or data[:2] != b"BM":
        return None
    off = struct.unpack_from("<I", data, 10)[0]
    hdr_size = struct.unpack_from("<I", data, 14)[0]
    if hdr_size < 40:
        return None
    width, height = struct.unpack_from("<ii", data, 18)
    planes, bpp = struct.unpack_from("<HH", data, 26)
    compression = struct.unpack_from("<I", data, 30)[0]
    if compression != 0 or bpp not in (24, 32):
        return None
    top_down = height < 0
    h = abs(height)
    stride = ((width * bpp + 31) // 32) * 4
    rows = []
    for y in range(h):
        src_y = y if top_down else (h - 1 - y)
        base = off + src_y * stride
        row = bytearray(b"\x00")
        for x in range(width):
            p = base + x * (bpp // 8)
            b, g, r = data[p], data[p + 1], data[p + 2]
            row += bytes((r, g, b))
        rows.append(bytes(row))
    raw = b"".join(rows)

    def chunk(tag, payload):
        return (
            struct.pack(">I", len(payload))
            + tag
            + payload
            + struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF)
        )

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, h, 8, 2, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9))
    png += chunk(b"IEND", b"")
    return png


def main() -> None:
    if len(sys.argv) < 3:
        print(__doc__)
        return
    dll = Path(sys.argv[1])
    outdir = Path(sys.argv[2])
    outdir.mkdir(parents=True, exist_ok=True)

    hmod = LoadLibraryExW(str(dll), None, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE)
    if not hmod:
        raise ctypes.WinError(ctypes.get_last_error())

    items = collect(hmod)
    count = 0
    for item in items:
        if item[0] != "RES":
            continue
        _, tname, nname, lang, data = item
        if not data:
            continue
        ext = "png" if data[:8] == b"\x89PNG\r\n\x1a\n" else "bin"
        payload = data
        if ext == "bin":
            png = bmp_to_png(data)
            if png:
                ext, payload = "png", png
        safe = f"{tname}_{nname}_{lang}".replace("/", "_").replace("\\", "_")
        safe = "".join(ch if ch.isalnum() or ch in "._-" else "_" for ch in safe)
        path = outdir / f"{safe}.{ext}"
        path.write_bytes(payload)
        count += 1
        print(f"{path.name}  ({len(data)} bytes)")

    print(f"\n共导出 {count} 个资源 -> {outdir}")


if __name__ == "__main__":
    main()
