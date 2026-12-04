"""List the DLLs a PE executable imports (so we know what must ship with it)."""

import struct
import sys

path = sys.argv[1] if len(sys.argv) > 1 else r"C:\git\winspec\winspectrum\target\release\winspectrum.exe"
d = open(path, "rb").read()

e_lfanew = struct.unpack_from("<I", d, 0x3C)[0]
assert d[e_lfanew : e_lfanew + 4] == b"PE\0\0", "not a PE file"
coff = e_lfanew + 4
machine, nsec = struct.unpack_from("<HH", d, coff)
opt = coff + 20
magic = struct.unpack_from("<H", d, opt)[0]
pe32plus = magic == 0x20B
print("machine=0x%04x sections=%d %s" % (machine, nsec, "PE32+" if pe32plus else "PE32"))

if pe32plus:
    dd = opt + 112
    ndd = struct.unpack_from("<I", d, opt + 108)[0]
else:
    dd = opt + 96
    ndd = struct.unpack_from("<I", d, opt + 92)[0]
print("data directories:", ndd)

imp_rva, imp_size = struct.unpack_from("<II", d, dd + 8)
print("import dir rva=0x%x size=%d" % (imp_rva, imp_size))

sec_off = opt + (112 if pe32plus else 96) + ndd * 8
sections = []
for i in range(nsec):
    o = sec_off + i * 40
    name = d[o : o + 8].rstrip(b"\0").decode("ascii", "replace")
    vsize, vaddr, rsize, raddr = struct.unpack_from("<IIII", d, o + 8)
    sections.append((vaddr, vsize, raddr, rsize, name))


def rva2off(rva):
    for vaddr, vsize, raddr, rsize, _ in sections:
        if vaddr <= rva < vaddr + max(vsize, rsize):
            return raddr + (rva - vaddr)
    return None


off = rva2off(imp_rva)
dlls = []
while True:
    ilt, ts, fc, name_rva, iat = struct.unpack_from("<IIIII", d, off)
    if name_rva == 0:
        break
    no = rva2off(name_rva)
    end = d.index(b"\0", no)
    dlls.append(d[no:end].decode("ascii"))
    off += 20

print("\nimports (%d):" % len(dlls))
for x in sorted(dlls, key=str.lower):
    print("  ", x)
