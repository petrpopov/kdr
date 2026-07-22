#!/usr/bin/env python3
"""Cross-check a module DLL's exported symbols against its port ledger (portmap.json).

The ORIGINAL engine DLLs export their public C++ API by mangled name (the stable key the exe
imports by). This tool reads every export, extracts the class that OWNS it, and verifies that
class is represented with status "done" in portmap.json. It FAILS if any owning class in the
DLL is not accounted for in the ledger — i.e. it is the completeness check for "did we cover
every exported method?".

Third-party template artifacts (STLport instantiations exported incidentally, e.g. an
_STL::iterator operator) are reported separately: those libraries are REPLACED by Rust std, not
ported, so they are not expected in the ledger.

Usage:
    tools/check_exports.py <module.dll> <portmap.json>
    tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/mll_fs.dll \\
        crates/mll_fs/oracle/portmap.json

Exit code 0 = every exported class is covered; 1 = gaps found (printed).
Requires `objdump` (binutils / LLVM) on PATH.
"""
import json
import re
import subprocess
import sys
from collections import Counter

# Raw exported class token -> the base identifier of its portmap "class" row. Nested types and
# per-fs iterators roll up to their owning class. Extend this when a new module adds classes.
ALIAS = {
    "fs_path": "fs_path",
    "const_iterator": "fs_path",
    "zip_sub_fs": "zip_sub_fs",
    "zip_sub_fs_iter": "zip_sub_fs",
    "hdd_sub_fs": "hdd_sub_fs",
    "hdd_sub_fs_iter": "hdd_sub_fs",
    "mask_regex": "mask_regex",
    "file_id": "file_id",
    "system": "system",
    "cache": "cache",
    "fs_guider": "fs_guider",
    "entry": "entry",
}


def read_exports(dll):
    """Return the list of mangled export names from a PE via objdump's Export Table."""
    out = subprocess.run(["objdump", "-p", dll], capture_output=True, text=True).stdout
    names, in_table = [], False
    for line in out.splitlines():
        if "Export Table:" in line:
            in_table = True
            continue
        if in_table:
            m = re.match(r"\s+\d+\s+0x[0-9a-f]+\s+(\S+)", line)
            if m:
                names.append(m.group(1))
    return names


def owning_class(mangled):
    """(kind, class) for a mangled export. kind: 'mll' (mll::fs::Class), 'stl' (3rd-party
    template artifact), or 'other'. For 'mll', class = the OUTERMOST enclosing type."""
    i = mangled.find("@fs@mll@@")
    if i >= 0:
        cls = mangled[:i].split("@")[-1]
        if cls.startswith("?"):  # strip ctor/dtor/vftable special-name prefix (??0/??1/??4/??_7…)
            cls = re.sub(r"^\?\?_?[0-9A-Za-z]", "", cls)
        cls = re.sub(r"^[^A-Za-z_]+", "", cls)  # drop any residual leading non-identifier chars
        return ("mll", cls)
    if "_STL@@" in mangled or "?$" in mangled:
        return ("stl", "<stl-template>")
    return ("other", mangled)


def portmap_classes(path):
    """Base identifiers of every portmap 'class' row whose status starts with 'done'."""
    doc = json.load(open(path))
    done = set()
    for row in doc.get("classes", []):
        if str(row.get("status", "")).startswith("done"):
            base = re.match(r"[A-Za-z_][A-Za-z0-9_]*", row["class"])
            if base:
                done.add(base.group(0))
    return done


def main(argv):
    if len(argv) != 3:
        print(__doc__)
        return 2
    dll, portmap = argv[1], argv[2]
    exports = read_exports(dll)
    if not exports:
        print(f"ERROR: no exports read from {dll} (objdump present? PE with an export table?)")
        return 2

    done = portmap_classes(portmap)
    by_class = Counter()
    stl = other = 0
    uncovered = {}  # class -> count (in the DLL but not covered by a done portmap row)

    for name in exports:
        kind, cls = owning_class(name)
        if kind == "stl":
            stl += 1
            continue
        if kind == "other":
            other += 1
            continue
        by_class[cls] += 1
        target = ALIAS.get(cls)
        if target is None or target not in done:
            uncovered[cls] = uncovered.get(cls, 0) + 1

    print(f"DLL: {dll}")
    print(f"exports: {len(exports)} total  |  mll::fs classes: {sum(by_class.values())}  |  "
          f"3rd-party/STL: {stl}  |  other: {other}\n")
    print(f"{'exported class':22} {'count':>5}  -> portmap class")
    for cls, n in sorted(by_class.items(), key=lambda x: -x[1]):
        target = ALIAS.get(cls, "??")
        mark = "OK" if (target in done) else "MISSING"
        print(f"  {cls:20} {n:>5}  -> {target:14} [{mark}]")

    if uncovered:
        print("\nFAIL: exported classes not covered (status 'done') in portmap.json:")
        for cls, n in sorted(uncovered.items()):
            print(f"  - {cls} ({n} export(s)) — add/complete its portmap row (or an ALIAS entry)")
        return 1

    print(f"\nPASS: every exported mll::fs class ({len(by_class)} classes, "
          f"{sum(by_class.values())} exports) is covered 'done' in portmap.json.")
    print(f"(plus {stl} third-party STLport template artifact(s), replaced by Rust std — "
          f"out of scope.)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
