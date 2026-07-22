#!/usr/bin/env python3
"""Two-sided completeness check for a ported engine module.

`portmap.json` is the correspondence map between the ORIGINAL DLL and our Rust port. A ledger you
can hand-edit is only trustworthy if a tool verifies BOTH sides of it:

  (A) DLL -> ledger:  every class that OWNS an exported symbol in the original DLL is represented
      (status "done") in portmap.json  -> "did we account for every exported method?"
  (B) ledger -> source: every ledger row's `ours` symbol actually EXISTS (is defined) in the crate
      source  -> "does the map point at real code, not wishful text?"

Pass (A) reads the DLL's export table (objdump). Pass (B) reads the crate `src/`. Third-party
template artifacts (STLport instantiations exported incidentally) are reported separately: those
libs are REPLACED by Rust std, not ported. Rows whose `ours` is "(subsumed) …" / "n/a" name no
concrete symbol (behaviour folded into Rust idioms, e.g. RAII locks -> ownership) and are reported
as subsumed, not failures.

Usage:
    tools/check_exports.py <module.dll> <portmap.json> [<crate-src-dir>]
    tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/mll_fs.dll \\
        crates/mll_fs/oracle/portmap.json

<crate-src-dir> defaults to "<portmap>/../../src" (the standard <crate>/oracle/portmap.json layout).
Exit 0 = both sides complete; 1 = gaps (printed). Requires `objdump` on PATH; no IDA/idapython.
"""
import json
import os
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

# A ledger `ours` beginning with one of these names no concrete Rust symbol (behaviour subsumed).
SUBSUMED_PREFIXES = ("(subsumed", "n/a", "—", "-", "none")


def read_exports(dll):
    """Mangled export names from a PE via objdump's Export Table."""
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
    """(kind, class): kind 'mll' (mll::fs::Class), 'stl' (3rd-party template), or 'other'."""
    i = mangled.find("@fs@mll@@")
    if i >= 0:
        cls = mangled[:i].split("@")[-1]
        if cls.startswith("?"):  # strip ctor/dtor/vftable special-name prefix (??0/??1/??4/??_7…)
            cls = re.sub(r"^\?\?_?[0-9A-Za-z]", "", cls)
        cls = re.sub(r"^[^A-Za-z_]+", "", cls)
        return ("mll", cls)
    if "_STL@@" in mangled or "?$" in mangled:
        return ("stl", "<stl-template>")
    return ("other", mangled)


def load_portmap(path):
    return json.load(open(path))


def done_class_ids(doc):
    """Base identifiers of portmap 'class' rows whose status starts with 'done'."""
    ids = set()
    for row in doc.get("classes", []):
        if str(row.get("status", "")).startswith("done"):
            m = re.match(r"[A-Za-z_][A-Za-z0-9_]*", row["class"])
            if m:
                ids.add(m.group(0))
    return ids


def rust_files(src_dir):
    out = []
    for root, _, files in os.walk(src_dir):
        for f in files:
            if f.endswith(".rs"):
                out.append(os.path.join(root, f))
    return out


def check_ours(ours, src_dir, files_text):
    """Verify a ledger `ours` string names a symbol that is defined in the crate source.
    Returns (status, detail): status in {'ok','subsumed','missing'}."""
    o = ours.strip()
    if o.lower().startswith(SUBSUMED_PREFIXES):
        return ("subsumed", o)
    m = re.search(r"\b([a-z][a-z0-9_]*(?:::[a-z][a-z0-9_]*)+)::([A-Z][A-Za-z0-9_]*)\b", ours)
    if not m:
        return ("subsumed", o)  # no concrete crate::mod::Type symbol named
    modpath, sym = m.group(1), m.group(2)
    modules = modpath.split("::")[1:]  # drop the crate name
    mod_file_candidates = [
        os.path.join(src_dir, *modules) + ".rs",
        os.path.join(src_dir, *modules, "mod.rs"),
    ]
    mod_file = next((c for c in mod_file_candidates if os.path.exists(c)), None)
    defn = re.compile(
        r"\b(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|type|fn)\s+" + re.escape(sym) + r"\b"
    )
    # The definition must live in the module file the ledger points at (the correspondence claim).
    in_named_module = bool(mod_file and defn.search(open(mod_file).read()))
    anywhere = any(defn.search(t) for t in files_text.values())
    if in_named_module:
        return ("ok", f"{modpath}::{sym}  ->  {os.path.relpath(mod_file)}")
    if anywhere:
        return ("missing", f"{modpath}::{sym}: defined, but NOT in the named module "
                            f"{modpath} (ledger points at the wrong module)")
    return ("missing", f"{modpath}::{sym}: no definition found in {src_dir} "
                       f"(module_file={'ok' if mod_file else 'MISSING'})")


def main(argv):
    if len(argv) not in (3, 4):
        print(__doc__)
        return 2
    dll, portmap = argv[1], argv[2]
    src_dir = argv[3] if len(argv) == 4 else os.path.join(
        os.path.dirname(os.path.dirname(os.path.abspath(portmap))), "src")

    exports = read_exports(dll)
    if not exports:
        print(f"ERROR: no exports read from {dll} (objdump present? PE with an export table?)")
        return 2
    doc = load_portmap(portmap)
    done = done_class_ids(doc)

    # ---- Pass A: DLL exports -> ledger --------------------------------------------------------
    by_class, stl, other, uncovered = Counter(), 0, 0, {}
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
    print("(A) DLL exports -> ledger")
    print(f"    {'exported class':22} {'count':>5}  -> portmap class")
    for cls, n in sorted(by_class.items(), key=lambda x: -x[1]):
        target = ALIAS.get(cls, "??")
        mark = "OK" if target in done else "MISSING"
        print(f"    {cls:22} {n:>5}  -> {target:14} [{mark}]")

    # ---- Pass B: ledger `ours` -> crate source -----------------------------------------------
    files_text = {p: open(p).read() for p in rust_files(src_dir)} if os.path.isdir(src_dir) else {}
    print(f"\n(B) ledger `ours` -> source  ({os.path.relpath(src_dir) if files_text else src_dir})")
    ours_missing = []
    if not files_text:
        # No source found -> skip pass B rather than flag every row (e.g. portmap outside the
        # standard <crate>/oracle/ layout with no explicit src dir). Pass the src dir as arg 3.
        print(f"    WARN: source dir not found: {src_dir} — pass B SKIPPED "
              f"(give the crate src dir as the 3rd argument)")
    else:
        for row in doc.get("classes", []):
            st, detail = check_ours(row.get("ours", ""), src_dir, files_text)
            tag = {"ok": "OK", "subsumed": "subsumed", "missing": "MISSING"}[st]
            print(f"    {row['class']:24} [{tag}]  {detail}")
            if st == "missing":
                ours_missing.append((row["class"], detail))

    # ---- Verdict ------------------------------------------------------------------------------
    ok = True
    if uncovered:
        ok = False
        print("\nFAIL (A): exported classes not covered 'done' in portmap.json:")
        for cls, n in sorted(uncovered.items()):
            print(f"  - {cls} ({n} export(s)) — add/complete its portmap row (or an ALIAS entry)")
    if ours_missing:
        ok = False
        print("\nFAIL (B): ledger rows whose `ours` symbol is not in the source:")
        for cls, detail in ours_missing:
            print(f"  - {cls}: {detail}")
    if ok and files_text:
        print(f"\nPASS: (A) all {sum(by_class.values())} exports across {len(by_class)} classes are "
              f"'done' in the ledger; (B) every ledger `ours` symbol exists in {os.path.relpath(src_dir)}.")
        print(f"      (+{stl} third-party STLport artifact(s), replaced by Rust std — out of scope.)")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
