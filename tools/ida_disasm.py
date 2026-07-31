#!/usr/bin/env python3
"""Raw disassembly of a function, for the cases where Hex-Rays pseudocode is not trustworthy
(SSE/float, __usercall, lost call results).

Usage:
  TARGET=/tmp/kdgame.exe EAS=0x67B2C0,0x4E8650 .venv-ida/bin/python tools/ida_disasm.py
"""
import os
import sys

import idapro  # first

import ida_auto
import ida_funcs
import idc

TARGET = os.environ.get("TARGET")
EAS = os.environ.get("EAS", "")
if not TARGET or not EAS:
    print("set TARGET= and EAS=")
    sys.exit(2)

idapro.open_database(TARGET, True)
ida_auto.auto_wait()

for token in filter(None, (t.strip() for t in EAS.split(","))):
    ea = int(token, 0)
    func = ida_funcs.get_func(ea)
    if func is None:
        print(f"; {token}: no function")
        continue
    print(f"; ==== {token} .. {func.end_ea:#x} ====")
    cur = func.start_ea
    while cur < func.end_ea:
        print(f"{cur:#010x}  {idc.GetDisasm(cur)}")
        cur = idc.next_head(cur, func.end_ea)
print("; done")
