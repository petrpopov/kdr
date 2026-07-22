#!/usr/bin/env python3
"""muffle.dll full-recon orientation pass (idalib).

Emits, to stdout, everything needed to plan the port:
  1. exports (name -> ea)
  2. every C++ vtable (??_7<Class>@...@6B@) with its slots walked into
     concrete function addresses (name if known)
  3. RTTI class list (??_R... type-descriptor names)
  4. strings of interest (.seng keywords, DirectSound, Vorbis, debug counters)
  5. imports grouped by module
  6. a seed decompile set (impl ctor + teardown + anything in SEED_EAS)

Run:
  TARGET=/tmp/muffle_recon.dll \
  .venv-ida/bin/python crates/muffle/recon/muffle_recon.py > crates/muffle/recon/dump/_orientation.txt
"""
import os
import sys

import idapro  # first

import ida_auto
import ida_bytes
import ida_funcs
import ida_name
import ida_nalt
import ida_segment
import ida_hexrays
import idautils
import idc

TARGET = os.environ.get("TARGET", "/tmp/muffle_recon.dll")
SEED_EAS = os.environ.get("SEED_EAS", "")

idapro.open_database(TARGET, True)
ida_auto.auto_wait()
ida_hexrays.init_hexrays_plugin()

base = ida_nalt.get_imagebase()


def rva(ea):
    return ea - base


def seg_is_code(ea):
    s = ida_segment.getseg(ea)
    return bool(s and (s.perm & ida_segment.SEGPERM_EXEC))


def fname(ea):
    n = ida_funcs.get_func_name(ea)
    if n:
        return n
    n = ida_name.get_name(ea)
    return n or f"sub_{ea:X}"


def demangle(name):
    d = ida_name.demangle_name(name, ida_name.MNG_LONG_FORM) if name else None
    return d or name


print("=" * 70)
print(f"muffle.dll recon  image_base={base:#x}")
print("=" * 70)

# ---------------------------------------------------------------- exports
print("\n########## EXPORTS ##########")
for entry in idautils.Entries():
    idx, ordn, ea, name = entry  # (index, ordinal, ea, name)
    print(f"  {rva(ea):#08x}  ord={ordn:<4} {name}")
    print(f"            {demangle(name)}")

# --------------------------------------------------------------- vtables
# Collect every symbol that looks like a C++ vtable: mangled '??_7' prefix.
print("\n########## VTABLES (??_7...@6B@) — slots walked ##########")
vtables = []
for ea, name in idautils.Names():
    if name.startswith("??_7"):
        vtables.append((ea, name))
vtables.sort()

# Set of all vtable eas to know where one ends (next vtable symbol).
vt_eas = sorted(e for e, _ in vtables)


def next_boundary(ea):
    for v in vt_eas:
        if v > ea:
            return v
    return ea + 0x400  # cap


for vea, vname in vtables:
    print(f"\n  {rva(vea):#08x}  {vname}")
    print(f"            {demangle(vname)}")
    limit = next_boundary(vea)
    slot = 0
    p = vea
    while p < limit:
        fp = ida_bytes.get_dword(p)
        if fp == 0 or not seg_is_code(fp):
            break
        f = ida_funcs.get_func(fp)
        tag = ""
        if not f:
            tag = " (no-func)"
        elif f.start_ea != fp:
            tag = f" (mid-func @{rva(f.start_ea):#x})"
        print(f"      +{slot*4:<3} [{slot:>2}] -> {rva(fp):#08x}  {fname(fp)}{tag}")
        slot += 1
        p += 4

# ---------------------------------------------------------------- RTTI
print("\n########## RTTI type descriptors (??_R...) ##########")
seen = set()
for ea, name in sorted(idautils.Names()):
    if name.startswith("??_R"):
        dm = demangle(name)
        if dm not in seen:
            seen.add(dm)
            print(f"  {rva(ea):#08x}  {name}")
            print(f"            {dm}")

# --------------------------------------------------------------- strings
print("\n########## STRINGS OF INTEREST ##########")
KEYS = [
    # .seng sound-script tokens / keywords
    "effect", "theme", "ambient", "speech", "debug", "file", "distance",
    "repeat", "no3D", "use3D", "volume", "sound",
    # DirectSound / effects
    "DirectSound", "Primary", "3-D", "3D", "effects", "buffer", "CLSID",
    # decoders
    "Vorbis", "vorbis", "ogg", "wav", "WAVE", "RIFF",
    # debug counters / diagnostics
    "count", "Emitter", "PlayingSound", "Decoder", "Buffer",
]
klc = [k.lower() for k in KEYS]
hits = {}
for s in idautils.Strings():
    sv = str(s)
    lv = sv.lower()
    for k in klc:
        if k in lv:
            hits.setdefault(s.ea, sv)
            break
for ea in sorted(hits):
    # who references it
    refs = [xr.frm for xr in idautils.XrefsTo(ea, 0)]
    rtxt = ", ".join(f"{fname(func_start):s}" for func_start in
                     {(ida_funcs.get_func(r).start_ea if ida_funcs.get_func(r) else r) for r in refs})
    print(f"  {rva(ea):#08x}  {hits[ea]!r}")
    if rtxt:
        print(f"            <- {rtxt}")

# ---------------------------------------------------------------- imports
print("\n########## IMPORTS ##########")
nmod = ida_nalt.get_import_module_qty()
for i in range(nmod):
    modname = ida_nalt.get_import_module_name(i) or f"mod{i}"
    names = []

    def cb(ea, fn, ordv, _acc=names):
        _acc.append(fn or f"ord_{ordv}")
        return True
    ida_nalt.enum_import_names(i, cb)
    print(f"  [{modname}]  ({len(names)})")
    for fn in sorted(names):
        print(f"      {fn}")

# -------------------------------------------------------------- seed decompiles
print("\n########## SEED DECOMPILES ##########")
seeds = []
# impl ctor + teardown from initInstance
for tok in ["0x100161C0", "0x10016130", "0x10016140", "0x100161B0"] + \
           [t for t in SEED_EAS.split(",") if t]:
    tok = tok.strip()
    try:
        ea = int(tok, 16) if tok.lower().startswith("0x") else idc.get_name_ea_simple(tok)
    except ValueError:
        continue
    if ea and ea != idc.BADADDR:
        f = ida_funcs.get_func(ea)
        if f:
            seeds.append(f.start_ea)
for ea in sorted(set(seeds)):
    print(f"\n----- {fname(ea)} @ {rva(ea):#x} -----")
    try:
        print(ida_hexrays.decompile(ea))
    except Exception as e:
        print(f"  decompile failed: {e}")

idapro.close_database(False)
print("\n[done]")
