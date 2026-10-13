#!/usr/bin/env python3
"""Assemble the recon corpus into one readable C-like file per engine CLASS.

WHY THIS EXISTS
---------------
The corpus is a flat pile of 10041 `sub_XXXXXX` bodies. Everything the port
actually needs to reproduce is a C++ CLASS: a vtable, its slots, the fields the
slots touch, and the functions that build it. Recovering that shape currently
costs an agent 10-15 blind queries per class -- and the project has repeatedly
paid a whole session for a class it then read only half of.

This tool does that join ONCE, mechanically:

    classes/<Class>.c   header + field map + slot map + FULL body of every
                        virtual method, annotations included
    classes/_INDEX.tsv  class, vtable, slots, distinct methods, code bytes,
                        annotated methods, ctor/user functions
    classes/_INDEX.md   the same, sorted by size, for humans

Nothing here is a guess: slots come from `vtables.tsv` (walked in IDA by
tools/recon_vtables.py), bodies from the normalized `index_src/` tree (so the
KNOWN: annotations ride along), field offsets from the bodies themselves.

Usage:
  python3 tools/recon_classes.py --target kdgame
  python3 tools/recon_classes.py --target kdgame --only 'Person|Vehicle'
"""
import argparse
import collections
import csv
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import recon_corpus  # noqa: E402  (shares the cache-dir resolution)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kdr_env import recon_root  # noqa: E402  (KDR_RECON_DIR: окружение или ../.cargo/config.toml)

# Member accesses through `this`, kept as the LITERAL expression. Deliberately
# not normalized to a byte offset: `(this + 6)` means +6 or +24 depending on the
# static type Hex-Rays gave `this`, and a wrong offset table would be worse than
# no table -- this project has already been burned twice by tidied-up pseudocode.
_FIELD_EXPR = re.compile(
    r"(?:\*\s*\([^()]{0,32}?\*\s*\)\s*\(\s*(?:\([^()]{0,24}\)\s*)?this\s*\+\s*\d+\s*\)"
    r"|\bthis\s*\[\s*\d+\s*\]"
    r"|\*\s*\(\s*(?:_\w+|\w+)\s*\*\s*\)\s*this\b)"
)
# A 6-digit image address as it appears in a body: 0x693164 / 0x693164u.
_ADDR = re.compile(r"\b0[xX]([0-9A-Fa-f]{6})\b")
# Class names that belong to the C++ runtime, not to the engine.
_FOREIGN = ("_STL", "std::", "stlp", "boost::", "type_info", "__non_rtti")


def safe(name):
    return re.sub(r"[^0-9A-Za-z_]", "_", name)


def is_engine(cls):
    return not cls.startswith(_FOREIGN)


def read_tsv(path):
    with open(path, newline="", encoding="utf-8", errors="replace") as fh:
        for row in csv.reader(fh, delimiter="\t"):
            if row:
                yield row


def build_body_index(index_src):
    """name -> path, over the normalized (annotation-carrying) tree."""
    out = {}
    for seg in sorted(os.listdir(index_src)):
        d = os.path.join(index_src, seg)
        if not os.path.isdir(d) or seg.startswith("_"):
            continue
        for fn in os.listdir(d):
            if not fn.endswith(".c"):
                continue
            # <EA>_<name>.c
            stem = fn[:-2]
            _, _, name = stem.partition("_")
            out[name] = os.path.join(d, fn)
    return out


def collect_vtable_users(code_dir, wanted_addrs):
    """func name -> set of vtable addresses it mentions (ctors, factories)."""
    users = collections.defaultdict(set)
    for fn in os.listdir(code_dir):
        if not fn.endswith(".c"):
            continue
        path = os.path.join(code_dir, fn)
        with open(path, encoding="utf-8", errors="replace") as fh:
            text = fh.read()
        hits = {m.group(1).upper() for m in _ADDR.finditer(text)}
        hits &= wanted_addrs
        if hits:
            _, _, name = fn[:-2].partition("_")
            users[name] |= hits
    return users


def field_map(bodies):
    counts = collections.Counter()
    for text in bodies:
        for m in _FIELD_EXPR.finditer(text):
            counts[re.sub(r"\s+", " ", m.group(0))] += 1
    return counts


def _sort_key(expr):
    """Order the field table by the decimal offset the expression carries."""
    m = re.search(r"(\d+)\s*[\])]", expr)
    return (int(m.group(1)) if m else 0, expr)


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--target", help="binary stem, e.g. kdgame")
    ap.add_argument("--cache-root", default=None)
    ap.add_argument("--cache-dir", help="use this corpus dir directly")
    ap.add_argument("--out", help="output dir (default <cache-dir>/classes)")
    ap.add_argument("--only", help="regex; emit only matching class names")
    ap.add_argument("--include-foreign", action="store_true",
                    help="also emit STL/boost classes (off by default)")
    args = ap.parse_args()

    cache = args.cache_dir or os.path.join(args.cache_root or recon_root(), args.target)
    if not os.path.isdir(cache):
        sys.exit(f"no corpus at {cache}")
    out = args.out or os.path.join(cache, "classes")
    index_src = os.path.join(cache, "index_src")
    code_dir = os.path.join(cache, "code")

    # A class can own SEVERAL vftables (90 of 864 do -- multiple inheritance).
    # Key by (class, vtable) so their slot maps never collapse into each other.
    slots = collections.defaultdict(list)   # (class, vtable) -> [(slot, ea, name)]
    vtables = collections.defaultdict(list)  # class -> [vtable, ...]
    for row in read_tsv(os.path.join(cache, "vtables.tsv")):
        if len(row) < 5:
            continue
        cls, vea, slot, fea, fname = row[:5]
        slots[(cls, vea)].append((int(slot), fea, fname))
        if vea not in vtables[cls]:
            vtables[cls].append(vea)

    sizes, status = {}, {}
    for row in read_tsv(os.path.join(cache, "functions.tsv")):
        if len(row) >= 6:
            sizes[row[4]] = int(row[1])
            status[row[4]] = row[3]

    bodies = build_body_index(index_src)

    # Inheritance, if tools/recon_hierarchy.py has run. Without it every derived
    # class reads as a full re-port of its base, which is how this corpus has
    # been over-estimating work.
    direct_bases = {}
    hier = os.path.join(cache, "classes", "_HIERARCHY.tsv")
    if os.path.exists(hier):
        for row in read_tsv(hier):
            if len(row) >= 2 and row[0] != "class":
                direct_bases[row[0]] = [b for b in row[1].split(",") if b]

    def primary_slots(cls):
        """slot index -> func name, for the class's FIRST vtable."""
        if cls not in vtables:
            return {}
        v = vtables[cls][0]
        return {slot: fn for slot, _ea, fn in slots[(cls, v)]}

    selected = [c for c in vtables if args.include_foreign or is_engine(c)]
    if args.only:
        rx = re.compile(args.only)
        selected = [c for c in selected if rx.search(c)]
    selected.sort()

    wanted = {v.lower().replace("0x", "").upper()
              for c in selected for v in vtables[c]}
    users_by_func = collect_vtable_users(code_dir, wanted)
    users_by_addr = collections.defaultdict(set)
    for fname, addrs in users_by_func.items():
        for a in addrs:
            users_by_addr[a].add(fname)

    os.makedirs(out, exist_ok=True)
    index_rows = []

    for cls in selected:
        per_vtable = [(v, sorted(set(slots[(cls, v)]))) for v in vtables[cls]]
        entries = [e for _, es in per_vtable for e in es]
        distinct = []
        seen = set()
        for _, fea, fname in entries:
            if fname not in seen:
                seen.add(fname)
                distinct.append((fea, fname))

        texts, annotated = [], 0
        for _, fname in distinct:
            path = bodies.get(fname)
            if not path:
                texts.append(f"/* {fname}: no decompiled body in the corpus */\n")
                continue
            with open(path, encoding="utf-8", errors="replace") as fh:
                text = fh.read()
            if "KNOWN:" in text:
                annotated += 1
            texts.append(text)

        fields = field_map(texts)
        ctors = set()
        for v in vtables[cls]:
            ctors |= users_by_addr.get(v.lower().replace("0x", "").upper(), set())
        ctors = sorted(ctors - {n for _, n in distinct})
        code_bytes = sum(sizes.get(n, 0) for _, n in distinct)
        vlist = ", ".join(vtables[cls])

        bases = direct_bases.get(cls, [])
        base_slots = {}
        for b in bases:
            for s, fn in primary_slots(b).items():
                base_slots.setdefault(s, (b, fn))
        overrides = sum(1 for s, _fea, fn in (per_vtable[0][1] if per_vtable else [])
                        if s in base_slots and base_slots[s][1] != fn)

        lines = []
        w = lines.append
        w("/* " + "=" * 74)
        decl = f" * class {cls}"
        if bases:
            decl += " : public " + ", public ".join(bases)
        w(decl)
        w(f" * vtable(s) {vlist}   {len(entries)} slots   {len(distinct)} distinct"
          f" methods   {code_bytes} bytes of code")
        w(f" * annotated methods: {annotated}/{len(distinct)}")
        if bases:
            w(f" * of the first vtable's slots, {overrides} OVERRIDE a base"
              " implementation -- the rest is inherited code, already ported"
              " if the base was ported.")
        if len(vtables[cls]) > 1:
            w(" * NOTE: several vftables -- multiple inheritance. Slot N of one"
              " table is NOT slot N of another.")
        if ctors:
            w(" * constructors / factories / vtable users (they mention a vtable above):")
            for i in range(0, len(ctors), 6):
                w(" *   " + ", ".join(ctors[i:i + 6]))
        else:
            w(" * constructors: NONE found (no decompiled body mentions the vtable"
              " address; it may be written by a thunk or by data)")
        w(" *")
        w(" * Assembled by tools/recon_classes.py from vtables.tsv + index_src/.")
        w(" * Bodies are unedited Hex-Rays output: a HYPOTHESIS until the")
        w(" * disassembler or the shipped data confirms it.")
        w(" */")
        w("")
        w("/* ---- member accesses through `this`, as written by Hex-Rays ---- */")
        w("/* Offsets are DECIMAL and their scale depends on the type Hex-Rays")
        w(" * inferred for `this` -- read the expression, do not trust a number. */")
        if fields:
            w("/*")
            for expr, n in sorted(fields.items(), key=lambda kv: _sort_key(kv[0])):
                w(f" *   {n:4d}x  {expr}")
            w(" */")
        else:
            w("/*   none observed */")
        w("")
        w("/* ---- slot map ---- */")
        w("/*")
        for vi, (v, es) in enumerate(per_vtable):
            w(f" *   vtable {v}:")
            for slot, fea, fname in es:
                mark = ""
                if vi == 0 and slot in base_slots:
                    b, bfn = base_slots[slot]
                    mark = (f"   [inherited from {b}]" if bfn == fname
                            else f"   [OVERRIDE of {b}::{bfn}]")
                w(f" *     slot {slot:<3d} -> {fname} @ {fea}"
                  f"  ({sizes.get(fname, 0)} bytes, {status.get(fname, '?')}){mark}")
        w(" */")
        w("")
        w("/* ---- method bodies ---- */")
        w("")

        with open(os.path.join(out, safe(cls) + ".c"), "w", encoding="utf-8") as fh:
            fh.write("\n".join(lines))
            fh.write("\n\n".join(texts))
            fh.write("\n")

        index_rows.append((cls, vlist, len(entries), len(distinct), code_bytes,
                           annotated, len(ctors)))

    with open(os.path.join(out, "_INDEX.tsv"), "w", encoding="utf-8") as fh:
        fh.write("class\tvtable\tslots\tmethods\tcode_bytes\tannotated\tctors\n")
        for r in sorted(index_rows):
            fh.write("\t".join(str(x) for x in r) + "\n")

    with open(os.path.join(out, "_INDEX.md"), "w", encoding="utf-8") as fh:
        fh.write("# Engine classes of the recon corpus, by code size\n\n")
        fh.write("Generated by `tools/recon_classes.py`. One `<Class>.c` per row:\n")
        fh.write("header + field map + slot map + every virtual method body.\n\n")
        fh.write("| class | vtable | slots | methods | bytes | annotated |\n")
        fh.write("|---|---|--:|--:|--:|--:|\n")
        for cls, vea, ns, nm, nb, na, _ in sorted(index_rows, key=lambda r: -r[4]):
            fh.write(f"| `{cls}` | {vea} | {ns} | {nm} | {nb} | {na} |\n")

    total_bytes = sum(r[4] for r in index_rows)
    total_ann = sum(r[5] for r in index_rows)
    total_m = sum(r[3] for r in index_rows)
    print(f"{len(index_rows)} classes -> {out}")
    print(f"{total_m} distinct virtual methods, {total_bytes} bytes of code, "
          f"{total_ann} annotated ({total_ann / max(total_m, 1):.1%})")


if __name__ == "__main__":
    main()
