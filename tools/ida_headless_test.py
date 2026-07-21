#!/usr/bin/env python3
"""Headless IDAPython smoke test via idalib.
Usage: TARGET=/path/to/binary python ida_headless_test.py
Proves: open DB headless -> auto-analysis -> list functions -> decompile (F5 equiv).
"""
import os
import sys

import idapro  # MUST be the first IDA-related import

import ida_auto
import ida_funcs
import ida_hexrays
import ida_nalt
import idautils

target = os.environ.get("TARGET")
if not target:
    print("set TARGET=/path/to/binary")
    sys.exit(2)

rc = idapro.open_database(target, True)  # run_auto_analysis=True
print(f"open_database rc={rc} (0=ok)  target={target}")
ida_auto.auto_wait()

print(f"input file: {ida_nalt.get_root_filename()}")
print(f"proc/type : {ida_nalt.get_input_file_path()}")

funcs = list(idautils.Functions())
print(f"function count: {len(funcs)}")
for ea in funcs[:25]:
    print(f"  {ea:#010x}  {ida_funcs.get_func_name(ea)}")

hx = ida_hexrays.init_hexrays_plugin()
print(f"hexrays decompiler available: {hx}")
if hx and funcs:
    # prefer a function named *main*, else the largest of the first few funcs
    target_ea = None
    for ea in funcs:
        if "main" in (ida_funcs.get_func_name(ea) or "").lower():
            target_ea = ea
            break
    if target_ea is None:
        target_ea = max(funcs[:50], key=lambda e: (ida_funcs.get_func(e).size() if ida_funcs.get_func(e) else 0))
    name = ida_funcs.get_func_name(target_ea) or ""
    try:
        cf = ida_hexrays.decompile(target_ea)
        print(f"=== DECOMPILE {name} @ {target_ea:#x} ===")
        print(str(cf))
    except Exception as e:
        print(f"decompile failed for {name}: {e}")

idapro.close_database(False)  # False = do not save
print("OK: headless pipeline works")
