#!/usr/bin/env python3
"""Generate a compilable Options.rc + resource.h from Options.exe resources.
Faithful: uses generic CONTROL statements with exact class+style from the binary.
Usage: TARGET=/tmp/copy.exe OUTDIR=Options/src python tools/gen_options_rc.py
"""
import os
import struct
import sys

import pefile

TARGET = os.environ.get("TARGET")
OUTDIR = os.environ.get("OUTDIR", "src")
if not TARGET:
    print("set TARGET="); sys.exit(2)
os.makedirs(OUTDIR, exist_ok=True)

ORD_CLASS = {0x80: "Button", 0x81: "Edit", 0x82: "Static",
             0x83: "ListBox", 0x84: "ScrollBar", 0x85: "ComboBox"}

# dialog id -> symbol
DLG_NAME = {101: "IDD_MAIN", 102: "IDD_VIDEO", 103: "IDD_INPUT",
            108: "IDD_MOD", 109: "IDD_GAME"}
# (dialog_id, control_id) -> symbol  (predefined: 1=IDOK, 2=IDCANCEL, 65535/0=IDC_STATIC)
CTRL_NAME = {
    (101, 1003): "IDC_TAB", (101, 3): "IDC_LAUNCH",
    (102, 1004): "IDC_VID_DRIVER", (102, 1007): "IDC_VID_DEVICE",
    (102, 1008): "IDC_VID_RESOLUTION", (102, 1006): "IDC_VID_BPP",
    (102, 1005): "IDC_VID_FREQ", (102, 1009): "IDC_VID_WINDOWED",
    (102, 1010): "IDC_VID_MIPMAP", (102, 1011): "IDC_VID_TRIPLE",
    (102, 1012): "IDC_VID_COMPRESS", (102, 1013): "IDC_VID_TLOPT",
    (102, 1015): "IDC_VID_LIGHTMAPS", (102, 1019): "IDC_VID_REFLECTION",
    (102, 1020): "IDC_VID_INTEL", (102, 1016): "IDC_VID_TEXQUALITY",
    (102, 1014): "IDC_VID_GAMMA", (102, 1017): "IDC_VID_EFFECTSQUALITY",
    (102, 1018): "IDC_VID_SHADOWQUALITY",
    (103, 1012): "IDC_INP_SENSITIVITY",
    (108, 1024): "IDC_MOD_LIST", (108, 1025): "IDC_MOD_AUTHOR",
    (108, 1026): "IDC_MOD_DESC",
    (109, 1015): "IDC_GAME_ANIMSPEED", (109, 1016): "IDC_GAME_CAMERASPEED",
    (109, 1020): "IDC_GAME_BACKGROUND", (109, 1022): "IDC_GAME_MARKPATH",
    (109, 1021): "IDC_GAME_DYNLIGHTS", (109, 1023): "IDC_GAME_LANDINGZONE",
    (109, 1013): "IDC_GAME_TRANSITIONZONE", (109, 1014): "IDC_GAME_FOOTPRINTS",
    (109, 1017): "IDC_GAME_REACHABLE", (109, 1018): "IDC_GAME_ASSISTANT",
    (109, 1019): "IDC_GAME_DIFFICULTY",
}


class Cur:
    def __init__(self, b): self.b = b; self.o = 0
    def align(self, n=4): self.o = (self.o + n - 1) & ~(n - 1)
    def u16(self): v = struct.unpack_from("<H", self.b, self.o)[0]; self.o += 2; return v
    def i16(self): v = struct.unpack_from("<h", self.b, self.o)[0]; self.o += 2; return v
    def u32(self): v = struct.unpack_from("<I", self.b, self.o)[0]; self.o += 4; return v
    def u8(self): v = self.b[self.o]; self.o += 1; return v
    def wstr(self):
        cs = []
        while True:
            c = self.u16()
            if c == 0: break
            cs.append(chr(c))
        return "".join(cs)
    def sz_or_ord(self):
        first = struct.unpack_from("<H", self.b, self.o)[0]
        if first == 0x0000: self.o += 2; return ("none", None)
        if first == 0xFFFF: self.o += 2; return ("ord", self.u16())
        return ("str", self.wstr())


def cls_name(x):
    k, v = x
    if k == "none": return ""
    if k == "ord": return ORD_CLASS.get(v, f"#{v}")
    return v


def txt(x):
    k, v = x
    return "" if k != "str" else v


def parse(data):
    c = Cur(data)
    ver, sig = struct.unpack_from("<HH", data, 0)
    ex = (ver == 1 and sig == 0xFFFF)
    if ex:
        c.o = 4; c.u32(); exStyle = c.u32(); style = c.u32(); cdit = c.u16()
    else:
        style = c.u32(); exStyle = c.u32(); cdit = c.u16()
    x, y, cx, cy = c.i16(), c.i16(), c.i16(), c.i16()
    c.sz_or_ord(); c.sz_or_ord()          # menu, class
    title = c.wstr()
    font = None
    if style & 0x40:
        pt = c.u16()
        if ex: c.u16(); c.u8(); c.u8()
        font = (pt, c.wstr())
    ctrls = []
    for _ in range(cdit):
        c.align(4)
        if ex:
            c.u32(); ce = c.u32(); cs = c.u32()
            ix, iy, icx, icy = c.i16(), c.i16(), c.i16(), c.i16(); cid = c.u32()
        else:
            cs = c.u32(); ce = c.u32()
            ix, iy, icx, icy = c.i16(), c.i16(), c.i16(), c.i16(); cid = c.u16()
        cc = cls_name(c.sz_or_ord()); ct = txt(c.sz_or_ord())
        extra = c.u16()
        if extra: c.o += extra
        ctrls.append(dict(id=cid, cls=cc, text=ct, r=(ix, iy, icx, icy), style=cs, ex=ce))
    return dict(style=style, ex=exStyle, r=(x, y, cx, cy), title=title, font=font, ctrls=ctrls)


def sym(did, cid):
    if cid == 1: return "IDOK"
    if cid == 2: return "IDCANCEL"
    if cid in (0xFFFF, 0xFFFFFFFF, 0): return "IDC_STATIC"
    return CTRL_NAME.get((did, cid), f"IDC_{did}_{cid}")


pe = pefile.PE(TARGET, fast_load=True)
pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_RESOURCE"]])

dialogs = {}
for top in pe.DIRECTORY_ENTRY_RESOURCE.entries:
    if top.id != 5:
        continue
    for entry in top.directory.entries:
        did = entry.id
        for lang in entry.directory.entries:
            d = lang.data.struct
            dialogs[did] = parse(pe.get_data(d.OffsetToData, d.Size))

# ---- RT_BITMAP -> standalone .bmp + rc BITMAP statements ----
os.makedirs(os.path.join(OUTDIR, "res"), exist_ok=True)
bitmaps = []
for top in pe.DIRECTORY_ENTRY_RESOURCE.entries:
    if top.id != 2:
        continue
    for entry in top.directory.entries:
        nm = str(entry.name) if entry.name else str(entry.id)
        for lang in entry.directory.entries:
            d = lang.data.struct
            dib = pe.get_data(d.OffsetToData, d.Size)
            biSize, _w, _h, _pl, bpp = struct.unpack_from("<IiiHH", dib, 0)
            clr = struct.unpack_from("<I", dib, 32)[0]
            ncol = (clr if clr else (1 << bpp)) if bpp <= 8 else clr
            off = 14 + biSize + ncol * 4
            hdr = b"BM" + struct.pack("<IHHI", 14 + len(dib), 0, 0, off)
            with open(os.path.join(OUTDIR, "res", f"{nm}.bmp"), "wb") as bf:
                bf.write(hdr + dib)
            bitmaps.append((nm, f"res/{nm}.bmp"))

# ---- resource.h ----
h = ["// resource.h - reconstructed control IDs for Options.exe",
     "#pragma once", "", "#ifndef IDC_STATIC", "#define IDC_STATIC (-1)", "#endif", ""]
for did in sorted(dialogs):
    h.append(f"#define {DLG_NAME.get(did, f'IDD_{did}'):<24} {did}")
h.append("")
seen = set()
for did in sorted(dialogs):
    for ct in dialogs[did]["ctrls"]:
        s = sym(did, ct["id"])
        if s in ("IDOK", "IDCANCEL", "IDC_STATIC") or s in seen:
            continue
        seen.add(s)
        h.append(f"#define {s:<24} {ct['id']}")
with open(os.path.join(OUTDIR, "resource.h"), "w") as f:
    f.write("\n".join(h) + "\n")

# ---- Options.rc ----
rc = ['#pragma code_page(65001)', '#include <windows.h>', '#include "resource.h"', '',
      '// Reconstructed from Options.exe .rsrc (faithful: exact class/style/rect).', '']
for did in sorted(dialogs):
    dd = dialogs[did]
    x, y, cx, cy = dd["r"]
    rc.append(f'{DLG_NAME.get(did, f"IDD_{did}")} DIALOGEX {x}, {y}, {cx}, {cy}')
    rc.append(f'STYLE 0x{dd["style"]:08X}')
    if dd["ex"]:
        rc.append(f'EXSTYLE 0x{dd["ex"]:08X}')
    if dd["title"]:
        rc.append(f'CAPTION "{dd["title"]}"')
    if dd["font"]:
        rc.append(f'FONT {dd["font"][0]}, "{dd["font"][1]}"')
    rc.append("BEGIN")
    for ct in dd["ctrls"]:
        t = ct["text"].replace('"', '""')
        ix, iy, icx, icy = ct["r"]
        rc.append(f'    CONTROL "{t}", {sym(did, ct["id"])}, "{ct["cls"]}", '
                  f'0x{ct["style"]:08X}, {ix}, {iy}, {icx}, {icy}')
    rc.append("END")
    rc.append("")
if bitmaps:
    rc.append("// bitmaps (SS_BITMAP statics load these by name)")
    for nm, path in bitmaps:
        rc.append(f'{nm} BITMAP "{path}"')
    rc.append("")
with open(os.path.join(OUTDIR, "Options.rc"), "w") as f:
    f.write("\n".join(rc) + "\n")

print(f"dialogs: {len(dialogs)}  bitmaps: {[b[0] for b in bitmaps]}  -> {OUTDIR}/Options.rc + resource.h")
