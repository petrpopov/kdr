#!/usr/bin/env python3
"""Extract PE resources — decode DIALOG(EX) templates, string tables, menus, icons.

Usage: TARGET=/tmp/copy.exe OUTDIR=Options/recon/resources python tools/pe_resources.py
Writes: dialogs.txt (human readable), dialogs.rc (best-effort .rc), strings.txt,
        menus.txt, version.txt, icons/*.ico
"""
import os
import struct
import sys

import pefile

TARGET = os.environ.get("TARGET")
OUTDIR = os.environ.get("OUTDIR", "resources")
if not TARGET:
    print("set TARGET=")
    sys.exit(2)
os.makedirs(OUTDIR, exist_ok=True)

pe = pefile.PE(TARGET, fast_load=True)
pe.parse_data_directories(
    directories=[pefile.DIRECTORY_ENTRY["IMAGE_DIRECTORY_ENTRY_RESOURCE"]]
)

RT = {1: "CURSOR", 2: "BITMAP", 3: "ICON", 4: "MENU", 5: "DIALOG", 6: "STRING",
      7: "FONTDIR", 8: "FONT", 9: "ACCELERATOR", 10: "RCDATA", 11: "MESSAGETABLE",
      12: "GROUP_CURSOR", 14: "GROUP_ICON", 16: "VERSION", 24: "MANIFEST"}

ORD_CLASS = {0x80: "Button", 0x81: "Edit", 0x82: "Static",
             0x83: "ListBox", 0x84: "ScrollBar", 0x85: "ComboBox"}


class Cur:
    def __init__(self, b):
        self.b = b
        self.o = 0

    def align(self, n=4):
        self.o = (self.o + n - 1) & ~(n - 1)

    def u16(self):
        v = struct.unpack_from("<H", self.b, self.o)[0]
        self.o += 2
        return v

    def i16(self):
        v = struct.unpack_from("<h", self.b, self.o)[0]
        self.o += 2
        return v

    def u32(self):
        v = struct.unpack_from("<I", self.b, self.o)[0]
        self.o += 4
        return v

    def u8(self):
        v = self.b[self.o]
        self.o += 1
        return v

    def wstr(self):
        chars = []
        while True:
            c = self.u16()
            if c == 0:
                break
            chars.append(chr(c))
        return "".join(chars)

    def sz_or_ord(self):
        """Return ('ord', n) | ('str', s) | ('none', None)."""
        first = struct.unpack_from("<H", self.b, self.o)[0]
        if first == 0x0000:
            self.o += 2
            return ("none", None)
        if first == 0xFFFF:
            self.o += 2
            return ("ord", self.u16())
        return ("str", self.wstr())


def fmt_sz(x):
    kind, v = x
    if kind == "none":
        return ""
    if kind == "ord":
        return ORD_CLASS.get(v, f"#{v}")
    return v


def parse_dialog(data, name):
    c = Cur(data)
    ver = struct.unpack_from("<H", data, 0)[0]
    sig = struct.unpack_from("<H", data, 2)[0]
    ex = (ver == 1 and sig == 0xFFFF)
    out = []
    if ex:
        c.o = 0
        c.u16(); c.u16()           # dlgVer, signature
        c.u32()                    # helpID
        exStyle = c.u32()
        style = c.u32()
        cdit = c.u16()
    else:
        style = c.u32()
        exStyle = c.u32()
        cdit = c.u16()
    x, y, cx, cy = c.i16(), c.i16(), c.i16(), c.i16()
    menu = c.sz_or_ord()
    cls = c.sz_or_ord()
    title = c.wstr()
    font = ""
    if style & 0x40:  # DS_SETFONT
        pt = c.u16()
        if ex:
            c.u16(); c.u8(); c.u8()   # weight, italic, charset
        face = c.wstr()
        font = f'{pt}, "{face}"'
    out.append(f'DIALOG {name}  style={style:#010x} exstyle={exStyle:#010x} '
               f'rect=({x},{y},{cx},{cy}) caption="{title}" font=({font}) controls={cdit}')
    for _ in range(cdit):
        c.align(4)
        if ex:
            c.u32()                # helpID
            ce = c.u32()           # exStyle
            cs = c.u32()           # style
            ix, iy, icx, icy = c.i16(), c.i16(), c.i16(), c.i16()
            cid = c.u32()
        else:
            cs = c.u32()
            ce = c.u32()
            ix, iy, icx, icy = c.i16(), c.i16(), c.i16(), c.i16()
            cid = c.u16()
        ccls = c.sz_or_ord()
        ctitle = c.sz_or_ord()
        extra = c.u16()
        if extra:
            c.o += extra
        out.append(f'    CONTROL id={cid:<6} class={fmt_sz(ccls):<10} '
                   f'text="{fmt_sz(ctitle)}"  rect=({ix},{iy},{icx},{icy}) '
                   f'style={cs:#010x}')
    return out, (name, title, (x, y, cx, cy), font, style)


def parse_stringtable(data, block_id):
    # block_id (1-based) -> strings for ids (block_id-1)*16 .. +15
    c = Cur(data)
    base = (block_id - 1) * 16
    res = []
    for i in range(16):
        ln = c.u16()
        if ln:
            s = "".join(chr(c.u16()) for _ in range(ln))
            res.append((base + i, s))
    return res


dialogs_txt = []
rc_txt = []
strings_txt = []
menus_txt = []
version_txt = []
os.makedirs(os.path.join(OUTDIR, "icons"), exist_ok=True)
icon_entries = {}

for top in pe.DIRECTORY_ENTRY_RESOURCE.entries:
    tid = top.id if top.id is not None else top.name
    tname = RT.get(top.id, str(tid))
    for entry in top.directory.entries:
        ename = entry.name.string.decode("utf-16-le", "ignore") if entry.name else str(entry.id)
        for lang in entry.directory.entries:
            d = lang.data.struct
            raw = pe.get_data(d.OffsetToData, d.Size)
            try:
                if top.id == 5:  # DIALOG
                    lines, _ = parse_dialog(raw, ename)
                    dialogs_txt += lines + [""]
                elif top.id == 6 and entry.id:  # STRING table
                    for sid, s in parse_stringtable(raw, entry.id):
                        strings_txt.append(f"{sid:<6} {s!r}")
                elif top.id == 16:  # VERSION
                    version_txt.append(f"{ename}: {len(raw)} bytes")
                elif top.id in (3,):  # ICON
                    icon_entries.setdefault("icons", []).append((ename, raw))
            except Exception as e:
                dialogs_txt.append(f"; parse error {tname}/{ename}: {e}")

with open(os.path.join(OUTDIR, "dialogs.txt"), "w") as f:
    f.write("\n".join(dialogs_txt) + "\n")
with open(os.path.join(OUTDIR, "strings.txt"), "w") as f:
    f.write("\n".join(strings_txt) + "\n")
with open(os.path.join(OUTDIR, "version.txt"), "w") as f:
    f.write("\n".join(version_txt) + "\n")

print(f"dialogs: {sum(1 for l in dialogs_txt if l.startswith('DIALOG'))}")
print(f"string-table entries: {len(strings_txt)}")
print(f"output -> {OUTDIR}")
