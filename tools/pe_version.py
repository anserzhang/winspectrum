"""解析 PE 里的 RT_VERSION，打印固定文件信息和字符串表。

用法：python tools/pe_version.py <exe>
"""
import struct
import sys

sys.path.insert(0, __file__.rsplit("\\", 1)[0] + "\\tools")
from pe_resources import load, rva_to_off, walk  # noqa: E402


def u16(b, o):
    return struct.unpack_from("<H", b, o)[0]


def u32(b, o):
    return struct.unpack_from("<I", b, o)[0]


def parse_version(blob):
    """返回 (fixed_info_dict, [(key, value), ...])"""
    length = u16(blob, 0)
    value_length = u16(blob, 2)
    vtype = u16(blob, 4)
    key, pos = read_wstr(blob, 6)
    fixed = {}
    magic = blob.find(b"\xbd\x04\xef\xfe", 0, 128)
    if magic >= 0:
        fi = magic
        fixed = {
            "FileVersionMS": u16(blob, fi + 8),
            "FileVersionLS": u16(blob, fi + 12),
            "ProductVersionMS": u16(blob, fi + 16),
            "ProductVersionLS": u16(blob, fi + 20),
            "FileFlagsMask": u32(blob, fi + 24),
            "FileFlags": u32(blob, fi + 28),
            "FileOS": u32(blob, fi + 32),
            "FileType": u32(blob, fi + 36),
            "FileSubtype": u32(blob, fi + 40),
        }
        pos = fi + 52
    strings = []
    walk_version(blob, pos, strings)
    return fixed, strings


def read_wstr(b, o):
    end = o
    while u16(b, end) != 0:
        end += 2
    return b[o:end].decode("utf-16-le", "replace"), end + 2


def walk_version(b, off, out):
    while off + 6 <= len(b):
        wlength = u16(b, off)
        wvalue = u16(b, off + 2)
        wtype = u16(b, off + 4)
        if wlength == 0:
            break
        key, pos = read_wstr(b, off + 6)
        pos = (pos + 3) & ~3
        if key in ("StringFileInfo", "VarFileInfo"):
            walk_version(b, pos, out)
        elif key in ("040904b0", "000004b0"):
            # string table：逐条 String
            p = pos
            while p + 6 <= off + wlength:
                sl = u16(b, p)
                sv = u16(b, p + 2)
                st = u16(b, p + 4)
                if sl == 0:
                    break
                skey, sp = read_wstr(b, p + 6)
                # 值跟在键后面，但要对齐到 4 字节（相对结构起点）
                vp = (sp + 3) & ~3
                sval, sp2 = read_wstr(b, vp)
                out.append((skey, sval))
                p += sl
                p = (p + 3) & ~3
        off += wlength
        off = (off + 3) & ~3


def main():
    path = sys.argv[1]
    d, rsrc_rva, rsrc_size, secs = load(path)
    base = rva_to_off(rsrc_rva, secs)
    out = []
    walk(d, base, base, 0, [], out)
    for p, rva, size in out:
        if p[0] == 16:
            off = rva_to_off(rva, secs)
            blob = d[off:off + size]
            fixed, strings = parse_version(blob)
            print("RT_VERSION id=%s size=%d" % (p[-2], size))
            fv = fixed["FileVersionMS"] >> 16, fixed["FileVersionMS"] & 0xFFFF, \
                fixed["FileVersionLS"] >> 16, fixed["FileVersionLS"] & 0xFFFF
            pv = fixed["ProductVersionMS"] >> 16, fixed["ProductVersionMS"] & 0xFFFF, \
                fixed["ProductVersionLS"] >> 16, fixed["ProductVersionLS"] & 0xFFFF
            print("  FileVersion    = %s" % ".".join(map(str, fv)))
            print("  ProductVersion = %s" % ".".join(map(str, pv)))
            print("  FileFlags=0x%x FileOS=0x%x FileType=%d" % (
                fixed["FileFlags"], fixed["FileOS"], fixed["FileType"]))
            for k, v in strings:
                print("  %-18s = %r" % (k, v))


if __name__ == "__main__":
    main()
