#!/usr/bin/env python3
"""Headless PE recon via idalib.

Dumps a structural map of a PE binary into OUTDIR:
  00_summary.txt   - metadata, entry points, counts
  imports.txt      - per-module imported symbols
  strings.txt      - all strings with addresses
  functions.txt    - ea, size, #xrefs, name (sorted by size desc)
  interesting.txt  - which config/UI WinAPIs are used + which funcs call them
  decomp/*.c       - pseudocode for entry point + config/UI-relevant functions

Usage: TARGET=/tmp/copy.exe OUTDIR=Options/recon .venv-ida/bin/python tools/pe_recon.py
Always run on a /tmp COPY (avoid GUI DB lock).
"""
import os
import sys

import idapro  # MUST be first

import ida_auto
import ida_entry
import ida_funcs
import ida_hexrays
import ida_ida
import ida_nalt
import idautils
import idc

TARGET = os.environ.get("TARGET")
OUTDIR = os.environ.get("OUTDIR", "recon")
if not TARGET:
    print("set TARGET=/path/to/binary")
    sys.exit(2)
os.makedirs(OUTDIR, exist_ok=True)
os.makedirs(os.path.join(OUTDIR, "decomp"), exist_ok=True)


def w(name, text):
    with open(os.path.join(OUTDIR, name), "w") as f:
        f.write(text)


# WinAPIs that reveal how a config GUI reads/writes settings + drives its dialog
CONFIG_APIS = [
    "GetPrivateProfileString", "GetPrivateProfileInt", "WritePrivateProfileString",
    "RegOpenKey", "RegOpenKeyEx", "RegQueryValue", "RegQueryValueEx",
    "RegSetValue", "RegSetValueEx", "RegCreateKey", "RegCreateKeyEx", "RegCloseKey",
    "CreateFile", "ReadFile", "WriteFile", "fopen", "fread", "fwrite", "_open", "read", "write",
    "GetModuleFileName", "GetCurrentDirectory", "SetCurrentDirectory",
]
UI_APIS = [
    "DialogBox", "DialogBoxParam", "CreateDialog", "CreateDialogParam", "EndDialog",
    "GetDlgItem", "GetDlgItemText", "SetDlgItemText", "GetDlgItemInt", "SetDlgItemInt",
    "CheckDlgButton", "IsDlgButtonChecked", "SendDlgItemMessage", "SendMessage",
    "SetWindowText", "GetWindowText", "MessageBox", "ShellExecute",
    "WinMain", "wWinMain",
]

rc = idapro.open_database(TARGET, True)
ida_auto.auto_wait()

# ---- summary ----
try:
    bits = 64 if ida_ida.inf_is_64bit() else (16 if ida_ida.inf_is_16bit() else 32)
except Exception:
    bits = "?"
proc = idc.get_inf_attr(idc.INF_PROCNAME) if hasattr(idc, "get_inf_attr") else "?"
funcs = list(idautils.Functions())
strings = list(idautils.Strings())

lines = []
lines.append(f"target      : {TARGET}")
lines.append(f"input name  : {ida_nalt.get_root_filename()}")
lines.append(f"open rc     : {rc}")
lines.append(f"bitness     : {bits}-bit   proc: {proc}")
lines.append(f"image base  : {ida_nalt.get_imagebase():#x}")
lines.append(f"functions   : {len(funcs)}")
lines.append(f"strings     : {len(strings)}")
n_ep = ida_entry.get_entry_qty()
lines.append(f"entry points: {n_ep}")
entry_eas = []
for i in range(n_ep):
    ordv = ida_entry.get_entry_ordinal(i)
    ea = ida_entry.get_entry(ordv)
    nm = ida_entry.get_entry_name(ordv) or ida_funcs.get_func_name(ea) or ""
    entry_eas.append(ea)
    lines.append(f"  [{i}] ord={ordv} ea={ea:#x} {nm}")
n_imp = ida_nalt.get_import_module_qty()
lines.append(f"import mods : {n_imp}")
for i in range(n_imp):
    lines.append(f"  - {ida_nalt.get_import_module_name(i)}")
w("00_summary.txt", "\n".join(lines) + "\n")

# ---- imports (per module) + build name->ea(s) map ----
imp_lines = []
name_to_eas = {}
for i in range(n_imp):
    mod = ida_nalt.get_import_module_name(i) or f"module_{i}"
    imp_lines.append(f"\n=== {mod} ===")
    coll = []

    def cb(ea, fn, ordv, _coll=coll):
        _coll.append((ea, fn, ordv))
        return True

    ida_nalt.enum_import_names(i, cb)
    for ea, fn, ordv in sorted(coll, key=lambda t: (t[1] or "")):
        imp_lines.append(f"  {ea:#010x}  {fn}" + (f"  (ord {ordv})" if ordv else ""))
        if fn:
            name_to_eas.setdefault(fn, []).append(ea)
w("imports.txt", "\n".join(imp_lines).lstrip() + "\n")

# ---- strings ----
s_lines = []
for s in strings:
    try:
        s_lines.append(f"{s.ea:#010x}  {str(s)!r}")
    except Exception:
        pass
w("strings.txt", "\n".join(s_lines) + "\n")


# ---- functions (size + xref count) ----
def func_size(ea):
    end = idc.get_func_attr(ea, idc.FUNCATTR_END)
    return (end - ea) if end != idc.BADADDR else 0


def nrefs(ea):
    return sum(1 for _ in idautils.XrefsTo(ea, 0))


frows = []
for ea in funcs:
    frows.append((ea, func_size(ea), nrefs(ea), ida_funcs.get_func_name(ea) or ""))
frows.sort(key=lambda r: -r[1])
f_lines = [f"{ea:#010x}  size={sz:<6} refs={nr:<4} {nm}" for ea, sz, nr, nm in frows]
w("functions.txt", "\n".join(f_lines) + "\n")


# ---- interesting: which config/UI APIs are used, and callers ----
def callers_of(api_ea):
    out = set()
    for xr in idautils.XrefsTo(api_ea, 0):
        f = ida_funcs.get_func(xr.frm)
        if f:
            out.add(f.start_ea)
    return out


def match_apis(api_list):
    hits = {}  # api_name_matched -> set(caller_eas)
    for wanted in api_list:
        for fn, eas in name_to_eas.items():
            base = fn.lstrip("_").rstrip("AW")
            if base == wanted or fn == wanted or fn == "__imp_" + wanted:
                callers = set()
                for ea in eas:
                    callers |= callers_of(ea)
                if callers:
                    hits.setdefault(fn, set()).update(callers)
    return hits


cfg_hits = match_apis(CONFIG_APIS)
ui_hits = match_apis(UI_APIS)

int_lines = ["=== CONFIG I/O APIs used (mechanism of settings storage) ==="]
for fn in sorted(cfg_hits):
    int_lines.append(f"{fn}  <- called by {len(cfg_hits[fn])} func(s): " +
                     ", ".join(f"{e:#x}" for e in sorted(cfg_hits[fn])))
int_lines.append("\n=== UI / dialog APIs used ===")
for fn in sorted(ui_hits):
    int_lines.append(f"{fn}  <- called by {len(ui_hits[fn])} func(s): " +
                     ", ".join(f"{e:#x}" for e in sorted(ui_hits[fn])))
w("interesting.txt", "\n".join(int_lines) + "\n")

# ---- decompile: entry points + all config/UI callers (capped) ----
to_decompile = list(entry_eas)
for hits in (cfg_hits, ui_hits):
    for callers in hits.values():
        to_decompile.extend(callers)
# dedup, cap
seen = set()
uniq = []
for ea in to_decompile:
    if ea not in seen:
        seen.add(ea)
        uniq.append(ea)
uniq = uniq[:40]

dec_ok = 0
if ida_hexrays.init_hexrays_plugin():
    for ea in uniq:
        nm = ida_funcs.get_func_name(ea) or f"sub_{ea:X}"
        try:
            cf = ida_hexrays.decompile(ea)
            with open(os.path.join(OUTDIR, "decomp", f"{nm}.c"), "w") as fh:
                fh.write(f"// {nm} @ {ea:#x}\n{cf}\n")
            dec_ok += 1
        except Exception as e:
            print(f"decompile failed {nm}: {e}")

print(f"recon done: {len(funcs)} funcs, {len(strings)} strings, "
      f"cfg-APIs={len(cfg_hits)}, ui-APIs={len(ui_hits)}, decompiled={dec_ok}")
print(f"output -> {OUTDIR}")
idapro.close_database(False)
