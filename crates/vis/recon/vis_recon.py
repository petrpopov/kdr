#!/usr/bin/env python3
"""vis.dll full-recon orientation pass (idalib).  Adapted from muffle_recon.py.

vis.dll is the SERIALIZABLE [Vis.*] scene/geometry object model that fills
Storage's opaque object bodies. This pass emits, to stdout, everything needed
to plan the port:
  1. exports (name -> ea)                      — the ~396-entry surface
  2. every C++ vtable (??_7<Class>@...@6B@) with slots walked into addrs
  3. RTTI class list (??_R... type-descriptor names)  — the class universe
  4. strings of interest ([Vis.*] tags, channel names, option/error strings)
  5. imports grouped by module (proves: Storage + mutual only, NO renderer)
  6. a big SEED decompile set: every deserialize-ctor(ReadSlot&) + store()
     + the option/animation/string/handle read helpers + getChannelName +
     rtti_get_parent (hierarchy) + getClassStatic (registration).

Each seed decompile is ALSO written to dump/seed/<sanitized>.c (gitignored).

Run:
  TARGET=/tmp/vis.dll \
  .venv-ida/bin/python crates/vis/recon/vis_recon.py \
      > crates/vis/recon/dump/_orientation.txt
"""
import os
import re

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

TARGET = os.environ.get("TARGET", "/tmp/vis.dll")
SEED_EAS = os.environ.get("SEED_EAS", "")
DUMP_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "dump", "seed")
os.makedirs(DUMP_DIR, exist_ok=True)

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
print(f"vis.dll recon  image_base={base:#x}")
print("=" * 70)

# ---------------------------------------------------------------- exports
print("\n########## EXPORTS ##########")
for entry in idautils.Entries():
    idx, ordn, ea, name = entry
    print(f"  {rva(ea):#08x}  ord={ordn:<4} {name}")

# --------------------------------------------------------------- vtables
print("\n########## VTABLES (??_7...@6B@) — slots walked ##########")
vtables = []
for ea, name in idautils.Names():
    if name.startswith("??_7"):
        vtables.append((ea, name))
vtables.sort()
vt_eas = sorted(e for e, _ in vtables)


def next_boundary(ea):
    for v in vt_eas:
        if v > ea:
            return v
    return ea + 0x200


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
    if name.startswith("??_R0") or name.startswith("??_R4"):
        dm = demangle(name)
        if dm not in seen:
            seen.add(dm)
            print(f"  {rva(ea):#08x}  {dm}")

# --------------------------------------------------------------- strings
print("\n########## STRINGS OF INTEREST ##########")
KEYS = [
    "[Vis", "Channel", "Index16", "Position3", "Normal3", "TexCoord", "Float",
    "Option", "vector3", "wrong", "version", "AnimTrack", "material",
    "node", "poly", "piece", "vz_code", "vis.pdb",
]
klc = [k.lower() for k in KEYS]
for s in idautils.Strings():
    sv = str(s)
    lv = sv.lower()
    if any(k in lv for k in klc):
        refs = [xr.frm for xr in idautils.XrefsTo(s.ea, 0)]
        rtxt = ", ".join(sorted({fname(ida_funcs.get_func(r).start_ea) if ida_funcs.get_func(r) else f"{r:#x}" for r in refs}))
        print(f"  {rva(s.ea):#08x}  {sv!r}")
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
# The concrete deserialize/store/helpers we need field-level detail on.
# (name -> ea).  EAs from the export table + xref chasing.
SEEDS = {
    # ---- deserialize ctors (ctor(ReadSlot&)) not already in /tmp cache ----
    "Shape__ctor_ReadSlot":        0x10010b70,
    "Piece__ctor_ReadSlot":        0x1000e540,
    "PolyGroup__ctor_ReadSlot":    0x1000eb20,
    "Particles__ctor_ReadSlot":    0x1000dc30,
    "OptionSet__ctor":             0x1000c700,
    "Channel_point2NonMut__ctor_ReadSlot": 0x100044b0,
    # ---- store() (serialize) ----
    "Node__store":                 0x1000aca0,
    "Material__store":             0x1000a340,
    "ChannelBase__store":          0x10008970,
    "Channel_point3Xform__store":  0x10003b70,
    "Channel_u16Grow__store":      0x10008330,
    "AnimTrack__store":            0x10001410,
    "Piece__store":                0x1000e830,
    "PolyGroup__store":            0x1000ede0,
    "OptionSet__store":            0x1000cbc0,
    "OptionSet__restore":          0x1000cd80,
    # ---- read/write helpers (primitives) ----
    "helper_read_string_100022D0": 0x100022d0,
    "helper_read_handle_100080A0": 0x100080a0,
    "helper_read_anim_10001600":   0x10001600,
    "helper_read_anim_10001670":   0x10001670,
    # ---- getChannelName (template -> logical [Vis.Channel<X>] name) ----
    "getChannelName_u16Grow":      0x10003610,
    "getChannelName_uintNonMut":   0x10005b60,
    "getChannelName_floatNonMut":  0x10005520,
    "getChannelName_point2NonMut": 0x100048e0,
    "getChannelName_point3NonMut": 0x10004ef0,
    "getChannelName_point3Xform":  0x10003c70,
    "getChannelName_vector3Xform": 0x10004290,
    # ---- hierarchy: rtti_get_parent ----
    "rtti_get_parent_shared_10011210": 0x10011210,
    "rtti_get_parent_Piece_1000e3a0":  0x1000e3a0,
    "rtti_get_parent_Channel_10003340": 0x10003340,
    # ---- registration: getClassStatic + concrete_class_info name ----
    "Node__getClassStatic":        0x1000a5d0,
    "Channel_point3Xform__getClassStatic": 0x10002ac0,
    "Node__rtti_get_cci":          0x1000b380,
    "Channel_point3Xform__rtti_get_cci":   0x10002910,
    # ---- polygroup / poly helpers ----
    "PolyGroup__getPolyIdsOfPiece": 0x1000ef10,
    "PolyGroup__addPoly":          0x1000ed10,
}
for tok in [t for t in SEED_EAS.split(",") if t.strip()]:
    SEEDS[f"extra_{tok.strip()}"] = int(tok.strip(), 16)


def sanitize(name):
    return re.sub(r"[^A-Za-z0-9_]", "_", name)


print("\n########## SEED DECOMPILES ##########")
for label, ea in SEEDS.items():
    f = ida_funcs.get_func(ea)
    hdr = f"\n----- {label}  @ {rva(ea):#x}  ({fname(ea)}) -----"
    print(hdr)
    if not f:
        print("  (no func at ea)")
        continue
    try:
        code = str(ida_hexrays.decompile(f.start_ea))
    except Exception as e:
        code = f"  decompile failed: {e}"
    print(code)
    with open(os.path.join(DUMP_DIR, f"{sanitize(label)}.c"), "w") as fh:
        fh.write(f"// {label} @ {rva(ea):#x} ({fname(ea)})\n{code}\n")

idapro.close_database(False)
print("\n[done]")
