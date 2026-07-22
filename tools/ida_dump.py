#!/usr/bin/env python3
"""Targeted decompilation via idalib.
Decompile functions given by address/name (DUMP_EAS) and functions that
reference given string substrings (DUMP_STRINGS). Output -> OUTDIR/*.c

Usage:
  TARGET=/tmp/x.exe OUTDIR=Options/recon/logic \
  DUMP_STRINGS='system.cfg,%s "%d",system.video.width' \
  DUMP_EAS='0x404c30,0x406380' \
  python tools/ida_dump.py

MAP_EMIT mode (oracle differential-map): given MAP_OUT + MAP_TARGETS
('name=0xADDR,name=0xADDR,...'), emit a JSON map with, per target: RVA,
the Hex-Rays-inferred prototype (ret + arg type strings), and the calling
convention (cdecl/stdcall/thiscall/fastcall). Also records whether the
Config object is a passed pointer or a global, and config_size_bytes
(0 = unknown). This mode short-circuits the decompile-dump behavior above.
Optional: MAP_BINARY names the original binary in the artifact; MAP_NOTES
('name=free text|name=free text', pipe-separated) attaches a "caveat" field
to named functions.

Usage (MAP_OUT is module-local, e.g. <module>/faithful/oracle/map/<Module>.json):
  TARGET=/tmp/x.exe MAP_OUT=Options/faithful/oracle/map/Options.json \
  MAP_TARGETS='DefaultConfig=0x407C20,setInt=0x406D90,save=0x406380' \
  MAP_NOTES='load=UNVERIFIED: low-level file-slurp, not the config parser' \
  python tools/ida_dump.py
"""
import json
import os
import sys

import idapro  # first

import ida_auto
import ida_bytes
import ida_funcs
import ida_hexrays
import ida_nalt
import ida_segment
import ida_typeinf
import idautils
import idc

TARGET = os.environ.get("TARGET")
OUTDIR = os.environ.get("OUTDIR", "logic")
MAP_OUT = os.environ.get("MAP_OUT")
if not TARGET:
    print("set TARGET="); sys.exit(2)
if not MAP_OUT:
    os.makedirs(OUTDIR, exist_ok=True)

idapro.open_database(TARGET, True)
ida_auto.auto_wait()
ida_hexrays.init_hexrays_plugin()


# ---------------------------------------------------------------------------
# MAP_EMIT mode: emit oracle map JSON (addresses + signatures + ABI).
# Everything below the sys.exit is the original decompile-dump behavior.
# ---------------------------------------------------------------------------
if MAP_OUT:
    # cc_t (masked with CM_CC_MASK) -> human name, via the ida_typeinf constants
    # (never hardcode the magic numbers).
    CC_NAMES = {
        ida_typeinf.CM_CC_CDECL: "cdecl",
        ida_typeinf.CM_CC_STDCALL: "stdcall",
        ida_typeinf.CM_CC_THISCALL: "thiscall",
        ida_typeinf.CM_CC_FASTCALL: "fastcall",
        ida_typeinf.CM_CC_ELLIPSIS: "cdecl",   # varargs cdecl (...)
        ida_typeinf.CM_CC_VOIDARG: "cdecl",    # void-arg form of cdecl
        ida_typeinf.CM_CC_UNKNOWN: "unknown",  # decompiler could not resolve
    }
    base = ida_nalt.get_imagebase()

    # MAP_NOTES='name=free text|name=free text' — per-function caveats. Pipe
    # separates pairs so free text may contain commas/semicolons. Emitted as a
    # separate "caveat" field; the "note" field stays the sub_XXXX name.
    MAP_NOTES = {}
    for pair in filter(None, os.environ.get("MAP_NOTES", "").split("|")):
        nkey, sep, ntext = pair.partition("=")
        if sep:
            MAP_NOTES[nkey.strip()] = ntext.strip()

    def _parse_proto(proto):
        """Fallback: pull (ret, args, cc) out of a C prototype string, e.g.
        'int __cdecl(const char *, int)'."""
        cc = None
        for tag, nm in (("__cdecl", "cdecl"), ("__thiscall", "thiscall"),
                        ("__stdcall", "stdcall"), ("__fastcall", "fastcall")):
            if tag in proto:
                cc = nm
                break
        lp, rp = proto.find("("), proto.rfind(")")
        args = []
        if 0 <= lp < rp:
            inner = proto[lp + 1:rp].strip()
            if inner and inner != "void":
                depth, cur = 0, ""
                for ch in inner:
                    if ch == "," and depth == 0:
                        args.append(cur.strip()); cur = ""
                    else:
                        if ch in "(<":
                            depth += 1
                        elif ch in ")>":
                            depth -= 1
                        cur += ch
                if cur.strip():
                    args.append(cur.strip())
        head = proto[:lp] if lp >= 0 else proto
        for tag in ("__cdecl", "__thiscall", "__stdcall", "__fastcall"):
            head = head.replace(tag, " ")
        return (head.strip() or "int"), args, cc

    def _extract_abi(ea):
        """Return (proto, cc, ret, args) from the Hex-Rays-inferred func type."""
        cf = ida_hexrays.decompile(ea)
        tif = cf.type                       # hexrays-inferred function tinfo_t
        proto = tif.dstr()
        fi = ida_typeinf.func_type_data_t()
        ok = tif.get_func_details(fi)
        cc = ret = None
        args = []
        if ok:
            cc_raw = fi.get_cc() & ida_typeinf.CM_CC_MASK
            cc = CC_NAMES.get(cc_raw, "cc_%#x" % cc_raw)
            ret = fi.rettype.dstr()
            args = [fi[i].type.dstr() for i in range(fi.size())]
        if not ok or not args:  # fall back to parsing the prototype string
            pret, pargs, pcc = _parse_proto(proto)
            if ret is None:
                ret = pret
            if not args:
                args = pargs
            if cc is None:
                cc = pcc
        if not cc:  # never emit null/empty — downstream Frida agent needs a string
            cc = "unknown"
        return proto, cc, ret, args

    def _writable_globals(ea):
        """RVAs of writable-data (.data/.bss) locations referenced by a func —
        the config globals live here; .rdata key-strings are read-only, excluded."""
        f = ida_funcs.get_func(ea)
        out = set()
        if f:
            for head in idautils.Heads(f.start_ea, f.end_ea):
                for d in idautils.DataRefsFrom(head):
                    seg = ida_segment.getseg(d)
                    if seg and (seg.perm & ida_segment.SEGPERM_WRITE):
                        out.add(d)
        return sorted(out)

    functions = []
    name_ea = {}
    for tok in filter(None, os.environ.get("MAP_TARGETS", "").split(",")):
        nm, _, addr = tok.strip().partition("=")
        nm, addr = nm.strip(), addr.strip()
        if not addr:
            print(f"  skip (no addr): {tok!r}"); continue
        try:
            ea = int(addr, 16) if addr.lower().startswith("0x") else int(addr)
        except ValueError:
            print(f"  skip (bad addr): {tok!r}"); continue
        f = ida_funcs.get_func(ea)
        if not f:
            print(f"  WARN {nm}: no function at {ea:#x}")
        elif f.start_ea != ea:
            print(f"  WARN {nm}: {ea:#x} is not a func start (func @ {f.start_ea:#x})")
        sub = ida_funcs.get_func_name(ea) or f"sub_{ea:X}"
        try:
            proto, cc, ret, args = _extract_abi(ea)
        except Exception as e:  # noqa: BLE001
            print(f"  ABI extract failed {nm} @ {ea:#x}: {e}")
            proto, cc, ret, args = "", "unknown", "unknown", []
        entry = {
            "name": nm,
            "rva": f"0x{ea - base:X}",
            "cc": cc,
            "ret": ret,
            "args": args,
            "proto": proto,
            "note": sub,
        }
        if nm in MAP_NOTES:
            entry["caveat"] = MAP_NOTES[nm]
        functions.append(entry)
        name_ea[nm] = ea

    # Config-passing style: is Config a passed pointer (arg0) or a global?
    # Signals: a DefaultConfig() with no args, and setters whose first arg is
    # the key string (char*) rather than a Config* -> global.
    setter_names = {"setInt", "setFloat", "setStr"}
    setters = [e for e in functions if e["name"] in setter_names]

    def _first_arg_is_key(e):
        return bool(e["args"]) and "char" in e["args"][0] and "*" in e["args"][0]

    dc = next((e for e in functions if e["name"] == "DefaultConfig"), None)
    dc_no_arg = dc is not None and len(dc["args"]) == 0
    is_global = dc_no_arg or (bool(setters) and all(_first_arg_is_key(e) for e in setters))

    if is_global:
        gg = set()
        scan = list(setters)
        if dc is not None:  # DefaultConfig touches the same config region
            scan.append(dc)
        for e in scan:
            for g in _writable_globals(name_ea[e["name"]]):
                gg.add(g)
        gg = sorted(gg)
        config = ("global@" + ",".join(f"0x{g - base:X}" for g in gg)) if gg else "global"
    else:
        config = "arg0-pointer"

    doc = {
        # MAP_BINARY names the ORIGINAL binary in the artifact (we analyze a
        # /tmp copy, so the incidental copy name would otherwise leak here).
        "binary": os.environ.get("MAP_BINARY") or ida_nalt.get_root_filename(),
        "image_base": f"0x{base:X}",
        "config": config,          # 'arg0-pointer' or 'global[@rva,...]'
        "config_size_bytes": 0,    # unknown here (global maps, no sized alloc); spike will probe
        "functions": functions,
    }
    os.makedirs(os.path.dirname(MAP_OUT) or ".", exist_ok=True)
    with open(MAP_OUT, "w") as fh:
        json.dump(doc, fh, indent=2, ensure_ascii=False)
        fh.write("\n")
    print(f"map -> {MAP_OUT}  ({len(functions)} functions, config={config})")
    for e in functions:
        print(f"  {e['name']:<14} rva={e['rva']:<8} cc={e['cc']:<9} {e['proto']}")
    idapro.close_database(False)
    sys.exit(0)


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
