#!/usr/bin/env python3
"""Extract RT_BITMAP resources from a PE into standalone .bmp files.
Usage: TARGET=/tmp/x.exe OUTDIR=Options/src python tools/pe_bitmaps.py
Names each file by the resource name/id; prints a manifest for the .rc.
"""
import os
import struct
import sys

import pefile

TARGET = os.environ.get("TARGET")
OUTDIR = os.environ.get("OUTDIR", ".")
if not TARGET:
    print("set TARGET="); sys.exit(2)
os.makedirs(OUTDIR, exist_ok=True)

pe = pefile.PE(TARGET, fast_load=True)
pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_RESOURCE"]])

manifest = []
for top in pe.DIRECTORY_ENTRY_RESOURCE.entries:
    if top.id != 2:   # RT_BITMAP
        continue
    for entry in top.directory.entries:
        name = entry.name.string.decode("utf-16-le", "ignore") if entry.name else str(entry.id)
        for lang in entry.directory.entries:
            d = lang.data.struct
            dib = pe.get_data(d.OffsetToData, d.Size)
            biSize, w, h, planes, bpp = struct.unpack_from("<IiiHH", dib, 0)
            biClrUsed = struct.unpack_from("<I", dib, 32)[0]
            if bpp <= 8:
                ncol = biClrUsed if biClrUsed else (1 << bpp)
            else:
                ncol = biClrUsed
            off_bits = 14 + biSize + ncol * 4
            fsize = 14 + len(dib)
            fh = b"BM" + struct.pack("<IHHI", fsize, 0, 0, off_bits)
            fn = os.path.join(OUTDIR, f"{name}.bmp")
            with open(fn, "wb") as f:
                f.write(fh + dib)
            manifest.append((name, w, h, bpp, len(dib), fn))

for name, w, h, bpp, sz, fn in manifest:
    print(f'{name:<16} {w}x{abs(h)} {bpp}bpp {sz}B -> {fn}')
print(f"\n{len(manifest)} bitmap(s)")
