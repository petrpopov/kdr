#!/usr/bin/env python3
"""Targeted decompilation via idalib.
Decompile functions given by address/name (DUMP_EAS) and functions that
reference given string substrings (DUMP_STRINGS). Output -> OUTDIR/*.c

Usage:
  TARGET=/tmp/x.exe OUTDIR=Options/recon/logic \
  DUMP_STRINGS='system.cfg,%s "%d",system.video.width' \
  DUMP_EAS='0x404c30,0x406380' \
  python tools/ida_dump.py
"""
import os
import sys

import idapro  # first

import ida_auto
import ida_bytes
import ida_funcs
import ida_hexrays
import ida_nalt
import idautils
import idc

TARGET = os.environ.get("TARGET")
OUTDIR = os.environ.get("OUTDIR", "logic")
if not TARGET:
    print("set TARGET="); sys.exit(2)
os.makedirs(OUTDIR, exist_ok=True)

idapro.open_database(TARGET, True)
ida_auto.auto_wait()
ida_hexrays.init_hexrays_plugin()


def func_of(ea):
    f = ida_funcs.get_func(ea)
    return f.start_ea if f else None


targets = {}  # ea -> reason

# explicit
for tok in filter(None, os.environ.get("DUMP_EAS", "").split(",")):
    tok = tok.strip()
    if tok.lower().startswith("0x"):
        ea = int(tok, 16)
    else:
        ea = idc.get_name_ea_simple(tok)
    fe = func_of(ea)
    if fe is not None:
        targets.setdefault(fe, set()).add(f"ea:{tok}")

# by string reference
wanted = [s for s in os.environ.get("DUMP_STRINGS", "").split(",") if s]
str_hits = {w: [] for w in wanted}
if wanted:
    for s in idautils.Strings():
        sv = str(s)
        for w in wanted:
            if w in sv:
                for xr in idautils.XrefsTo(s.ea, 0):
                    fe = func_of(xr.frm)
                    if fe is not None:
                        targets.setdefault(fe, set()).add(f'str:{w!r}')
                        str_hits[w].append(fe)

# by import (IAT) reference — find callers of imported APIs
imp_wanted = [s for s in os.environ.get("DUMP_IMPORTS", "").split(",") if s]
imp_hits = {w: [] for w in imp_wanted}
if imp_wanted:
    name_ea = {}  # imported symbol name -> [ea]
    nmod = ida_nalt.get_import_module_qty()
    for i in range(nmod):
        def cb(ea, fn, ordv, _d=name_ea):
            if fn:
                _d.setdefault(fn, []).append(ea)
            return True
        ida_nalt.enum_import_names(i, cb)
    for w in imp_wanted:
        for fn, eas in name_ea.items():
            if w in fn:
                for ea in eas:
                    for xr in idautils.XrefsTo(ea, 0):
                        fe = func_of(xr.frm)
                        if fe is not None:
                            targets.setdefault(fe, set()).add(f"imp:{fn}")
                            imp_hits[w].append(fe)

# decompile
print(f"functions to decompile: {len(targets)}")
for w in imp_wanted:
    fns = sorted(set(imp_hits[w]))
    print(f"  import~{w!r} -> " + (", ".join(f"{e:#x}" for e in fns) if fns else "(no caller)"))
for w in wanted:
    fns = sorted(set(str_hits[w]))
    print(f"  {w!r} -> " + (", ".join(f"{e:#x}" for e in fns) if fns else "(no ref)"))

for ea, reasons in sorted(targets.items()):
    nm = ida_funcs.get_func_name(ea) or f"sub_{ea:X}"
    try:
        cf = ida_hexrays.decompile(ea)
        with open(os.path.join(OUTDIR, f"{nm}.c"), "w") as fh:
            fh.write(f"// {nm} @ {ea:#x}   reasons: {sorted(reasons)}\n{cf}\n")
    except Exception as e:
        print(f"  decompile failed {nm}: {e}")

print(f"output -> {OUTDIR}")
idapro.close_database(False)
