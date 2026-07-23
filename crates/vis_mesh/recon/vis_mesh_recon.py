#!/usr/bin/env python3
"""vis_mesh.dll orientation-recon pass (idalib).  Adapted from vis_recon.py.

vis_mesh.dll = the engine's RUNTIME mesh + geometry-tracing layer (the aim-bug
locus): the `[B.*]` runtime classes that consume the serializable `[Vis.*]`
scene objects (from vis.dll) and do ray-vs-OBB picking / skinning / transforms.

This ORIENTATION pass (no seed EAs yet) emits, to stdout, the lay of the land:
  1. exports (name -> rva)                       — the ~114-entry surface
  2. every C++ vtable (??_7<Class>@...@6B@) with slots walked into addrs
  3. RTTI class list (??_R0/??_R4 type-descriptor names) — the class universe
  4. strings of interest (mesh/ray/obb/trace/bone/matrix/hit/box/[B.* tags)
  5. imports grouped by module (proves what it depends on: vis? Storage? geom?)

From this we pick the seed EAs (traceRay / getObb|calcObb / getWorld|setWorld /
ctors / store) for a second SEED_EAS decompile pass.

Run:
  TARGET=/tmp/vis_mesh.dll \
  .venv-ida/bin/python crates/vis_mesh/recon/vis_mesh_recon.py \
      > crates/vis_mesh/recon/dump/_orientation.txt

Second pass (after picking EAs from the orientation):
  TARGET=/tmp/vis_mesh.dll SEED_EAS=0x100xxxxx,0x100yyyyy \
  .venv-ida/bin/python crates/vis_mesh/recon/vis_mesh_recon.py \
      > crates/vis_mesh/recon/dump/_seeds.txt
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

TARGET = os.environ.get("TARGET", "/tmp/vis_mesh.dll")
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
print(f"vis_mesh.dll recon  image_base={base:#x}")
print("=" * 70)

# ---------------------------------------------------------------- exports
print("\n########## EXPORTS ##########")
for entry in idautils.Entries():
    idx, ordn, ea, name = entry
    print(f"  {rva(ea):#08x}  ord={ordn:<4} {name}")
    print(f"            {demangle(name)}")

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
    "[B.", "[Vis", "mesh", "Mesh", "ray", "Ray", "obb", "OBB", "trace", "Trace",
    "bone", "Bone", "matrix", "world", "World", "hit", "box", "Box", "aabb", "AABB",
    "sphere", "collide", "intersect", "vertex", "vertices", "skin", "frame", "pose",
    "anim", "node", "transform", "line of fire", "version", "wrong", "vis_mesh.pdb",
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
        print(f"      {fn}  =>  {demangle(fn)}")

# -------------------------------------------------------------- seed decompiles
# Second pass: pass SEED_EAS=0x..,0x.. (picked from the orientation output) to
# decompile the target functions (traceRay / getObb / getWorld / ctors / store).
SEEDS = {}
for tok in [t for t in SEED_EAS.split(",") if t.strip()]:
    SEEDS[f"seed_{tok.strip()}"] = int(tok.strip(), 16)


def sanitize(name):
    return re.sub(r"[^A-Za-z0-9_]", "_", name)


if SEEDS:
    print("\n########## SEED DECOMPILES ##########")
    for label, ea in SEEDS.items():
        f = ida_funcs.get_func(ea)
        hdr = f"\n----- {label}  @ {rva(ea):#x}  ({fname(ea)})  [{demangle(fname(ea))}] -----"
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
