#!/usr/bin/env python3
"""Walk MSVC vtables and emit them as data the graph index can consume.

WHY: the corpus call graph is built from direct call xrefs only, so anything
reached through a C++ vtable slot is INVISIBLE. Two static recon rounds on the
"roof" questions died on exactly this, and a third was abandoned after 71 tool
calls with nothing to report. rtti.tsv already gives 990 vftable addresses (all
990 rows are vftables; the type_descriptor regex never matches). This walks the
slots behind each of them.

Emits:
  vtables.tsv          class  vtable_ea  slot_index  func_ea  func_name
  index_src/_vtables/  one .c per class: a struct of function pointers, so the
                       graph index links class -> slot -> implementation itself.
                       (written by tools/recon_normalize.py, from vtables.tsv)

Run (needs .venv-ida, and NOTHING else touching IDA at the same time):
  .venv-ida/bin/python tools/recon_vtables.py --target kdgame
"""
import argparse
import os
import sys

import idapro  # MUST be first

import ida_auto
import ida_bytes
import ida_funcs
import ida_name

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import recon_corpus

MAX_SLOTS = 512  # a runaway guard; the largest real vtable here is far smaller


def read_slots(vtable_ea):
    """Read consecutive function pointers starting at vtable_ea.

    Stop at the first dword that is not the start of a known function, or at the
    first address that carries its OWN name -- that is the next vftable or RTTI
    object, and the current table ended one slot earlier. Both conditions are
    needed: vftables in this binary sit as close as 8 bytes apart
    (0x6859C4 and 0x6859CC), so a length heuristic alone would run them together.
    """
    slots = []
    ea = vtable_ea
    for i in range(MAX_SLOTS):
        if i > 0 and ida_name.get_name(ea):
            break
        ptr = ida_bytes.get_dword(ea)
        f = ida_funcs.get_func(ptr)
        if f is None or f.start_ea != ptr:
            break
        slots.append((i, ptr, ida_funcs.get_func_name(ptr) or f"sub_{ptr:X}"))
        ea += 4
    return slots


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--target", default="kdgame")
    ap.add_argument("--cache-root", default=None)
    args = ap.parse_args()

    cache_dir = recon_corpus.cache_dir_for(args.target, args.cache_root)
    corpus = recon_corpus.Corpus(cache_dir)

    rtti_path = os.path.join(cache_dir, "rtti.tsv")
    vftables = []
    with open(rtti_path, encoding="utf-8") as fh:
        for line in fh:
            parts = line.rstrip("\n").split("\t")
            if len(parts) >= 3 and parts[1] == "vftable":
                vftables.append((parts[0], parts[2]))
    print(f"{len(vftables)} vftables from rtti.tsv")

    persistent_copy = os.path.join(cache_dir, "bin",
                                   os.path.basename(corpus.meta["source_path"]))
    print(f"opening {persistent_copy} (should reopen the saved database in seconds)")
    idapro.open_database(persistent_copy, True)
    ida_auto.auto_wait()

    rows = []
    empty = 0
    for cls, ea_hex in vftables:
        slots = read_slots(int(ea_hex, 16))
        if not slots:
            empty += 1
        for idx, fea, fname in slots:
            rows.append((cls, ea_hex, idx, f"0x{fea:X}", fname))

    out = os.path.join(cache_dir, "vtables.tsv")
    with open(out, "w", encoding="utf-8") as fh:
        for r in rows:
            fh.write("\t".join(str(c) for c in r) + "\n")

    idapro.close_database(False)  # read-only pass; do not rewrite the database

    classes = len({r[0] for r in rows})
    print("=" * 60)
    print(f"vftables walked : {len(vftables)}")
    print(f"  ... with 0 slots recovered: {empty}")
    print(f"classes with slots: {classes}")
    print(f"slots total     : {len(rows)}")
    print(f"written         : {out}")


if __name__ == "__main__":
    main()
