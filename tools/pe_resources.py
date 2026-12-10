#!/usr/bin/env python3
"""列出 PE 文件里的资源（类型 / 名称 / ID / 大小），并把 RT_GROUP_ICON 展开。

用法：
    python tools/pe_resources.py target/release/winspectrum.exe
"""
import struct
import sys

RT_NAMES = {
    1: "RT_CURSOR", 2: "RT_BITMAP", 3: "RT_ICON", 4: "RT_MENU", 5: "RT_DIALOG",
    6: "RT_STRING", 7: "RT_FONTDIR", 8: "RT_FONT", 9: "RT_ACCELERATOR",
    10: "RT_RCDATA", 11: "RT_MESSAGETABLE", 12: "RT_GROUP_CURSOR", 14: "RT_GROUP_ICON",
    16: "RT_VERSION", 24: "RT_MANIFEST",
}


def u16(b, o):
    return struct.unpack_from("<H", b, o)[0]


def u32(b, o):
    return struct.unpack_from("<I", b, o)[0]


def load(path):
    d = open(path, "rb").read()
    pe = u32(d, 0x3C)
    assert d[pe:pe + 4] == b"PE\0\0", "不是 PE 文件"
    coff = pe + 4
    nsec = u16(d, coff + 2)
    optsz = u16(d, coff + 16)
    opt = coff + 20
    magic = u16(d, opt)
    dd = opt + (96 if magic == 0x10B else 112)
    rsrc_rva = u32(d, dd + 2 * 8)
    rsrc_size = u32(d, dd + 2 * 8 + 4)
    secs = []
    so = opt + optsz
    for i in range(nsec):
        e = so + 40 * i
        name = d[e:e + 8].rstrip(b"\0").decode("ascii", "replace")
        vsize, vaddr, rsize, rptr = struct.unpack_from("<IIII", d, e + 8)
        secs.append((name, vaddr, vsize, rptr, rsize))
    return d, rsrc_rva, rsrc_size, secs


def rva_to_off(rva, secs):
    for name, vaddr, vsize, rptr, rsize in secs:
        if vaddr <= rva < vaddr + max(vsize, rsize):
            return rptr + (rva - vaddr)
    return None


def walk(d, base, off, level, path, out):
    n_named = u16(d, off + 12)
    n_id = u16(d, off + 14)
    n = n_named + n_id
    for i in range(n):
        e = off + 16 + 8 * i
        name_or_id = u32(d, e)
        data_or_sub = u32(d, e + 4)
        if name_or_id & 0x80000000:
            no = base + (name_or_id & 0x7FFFFFFF)
            nlen = u16(d, no)
            label = d[no + 2:no + 2 + 2 * nlen].decode("utf-16-le", "replace")
        else:
            label = name_or_id
        if data_or_sub & 0x80000000:
            walk(d, base, base + (data_or_sub & 0x7FFFFFFF), level + 1, path + [label], out)
        else:
            de = base + data_or_sub
            rva, size = struct.unpack_from("<II", d, de)
            out.append((path + [label], rva, size))


def main():
    path = sys.argv[1]
    d, rsrc_rva, rsrc_size, secs = load(path)
    print(f"{path}")
    print(f"  resource dir rva=0x{rsrc_rva:x} size={rsrc_size}")
    if not rsrc_rva:
        print("  (没有资源)")
        return
    base = rva_to_off(rsrc_rva, secs)
    out = []
    walk(d, base, base, 0, [], out)
    for p, rva, size in out:
        typ = p[0]
        tname = RT_NAMES.get(typ, typ) if isinstance(typ, int) else typ
        desc = "/".join(str(x) for x in p[1:-1])
        print(f"  {tname:<16} id={desc or '-':<8} size={size}")
        if typ == 14 and len(p) == 3:
            off = rva_to_off(rva, secs)
            reserved, kind, count = struct.unpack_from("<HHH", d, off)
            print(f"      GROUP_ICON reserved={reserved} type={kind} count={count}")
            for i in range(count):
                ge = off + 6 + 14 * i
                w, h, cc, r, planes, bpp, bytes_in, rid = struct.unpack_from("<BBBBHHIH", d, ge)
                print(f"      - {w or 256}x{h or 256} bpp={bpp} bytes={bytes_in} icon_id={rid}")


if __name__ == "__main__":
    main()
