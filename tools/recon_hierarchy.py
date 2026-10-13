#!/usr/bin/env python3
"""Recover the C++ class hierarchy from MSVC RTTI, straight from the PE. No IDA.

WHY THIS EXISTS
---------------
`vtables.tsv` says WHICH functions sit in a class's slots. It cannot say which of
them the class actually WROTE and which it merely inherited -- and that is the
first question a porter asks: `PatrolEnemyNode` has 13 slots, but if 9 of them
come unchanged from `CommonEnemyNode`, only 4 are new work. Without the
hierarchy every derived class looks like a full re-port of its base.

MSVC 32-bit RTTI, walked here by hand:

    vftable-4  -> RTTICompleteObjectLocator
                    +0  signature      +4  offset       +8  cdOffset
                    +12 TypeDescriptor +16 ClassHierarchyDescriptor
    CHD        -> +0 signature +4 attributes +8 numBaseClasses +12 BaseClassArray
    BCA        -> numBaseClasses * VA of RTTIBaseClassDescriptor
    BCD        -> +0 TypeDescriptor +4 numContainedBases +8 PMD(mdisp,pdisp,vdisp)
                  +20 attributes
    TypeDesc   -> +0 vftable +4 spare +8 mangled name (".?AVFoo@Bar@@")

The base class ARRAY is a pre-order flattening of the inheritance DAG, and
`numContainedBases` gives each entry's subtree size -- which is enough to rebuild
the tree exactly, not just the flat list.

Emits (next to the corpus):
    classes/_HIERARCHY.tsv   class, direct bases, all bases (pre-order), depth
    classes/_HIERARCHY.md    the forest, indented, readable

Usage:
  python3 tools/recon_hierarchy.py --target kdgame
"""
import argparse
import collections
import csv
import os
import struct
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kdr_env import recon_root  # noqa: E402  (KDR_RECON_DIR: окружение или ../.cargo/config.toml)

import pefile


def demangle(mangled):
    """`.?AVCommonEnemyNode@@` -> CommonEnemyNode; `.?AVFoo@Bar@@` -> Bar::Foo.

    TEMPLATES ARE NOT DECODED. A mangled name containing `?$` carries a nested
    argument list that this splitter would shred into nonsense
    (`.?AV?$Tree@VBone@@@@` came out as `VBone::?$Tree`). Those 100 names are
    taken from IDA's own demangler via rtti.tsv instead; if a name reaches here
    with `?$` and no IDA counterpart, it is returned RAW rather than guessed.
    """
    if not mangled.startswith(".?A"):
        return mangled
    if "?$" in mangled:
        return mangled
    body = mangled[4:] if mangled[3:4] in ("V", "U") else mangled[3:]
    body = body.rstrip("@")
    parts = [p for p in body.split("@") if p]
    return "::".join(reversed(parts)) if parts else mangled


class Image:
    def __init__(self, path):
        self.pe = pefile.PE(path, fast_load=True)
        self.base = self.pe.OPTIONAL_HEADER.ImageBase
        self.data = self.pe.__data__
        self.ranges = []
        for sec in self.pe.sections:
            va = self.base + sec.VirtualAddress
            self.ranges.append((va, va + max(sec.Misc_VirtualSize, sec.SizeOfRawData),
                                sec.PointerToRawData, sec.SizeOfRawData))

    def off(self, va):
        for start, end, raw, rawsize in self.ranges:
            if start <= va < end:
                delta = va - start
                if delta < rawsize:
                    return raw + delta
                return None
        return None

    def u32(self, va):
        o = self.off(va)
        if o is None or o + 4 > len(self.data):
            return None
        return struct.unpack_from("<I", self.data, o)[0]

    def cstr(self, va, limit=512):
        o = self.off(va)
        if o is None:
            return None
        end = self.data.find(b"\0", o, o + limit)
        if end < 0:
            return None
        return self.data[o:end].decode("ascii", "replace")


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--target", default="kdgame")
    ap.add_argument("--cache-root", default=None)
    ap.add_argument("--exe", help="path to the binary (default <cache>/bin/<target>.exe)")
    args = ap.parse_args()

    cache = os.path.join(args.cache_root or recon_root(), args.target)
    exe = args.exe or os.path.join(cache, "bin", f"{args.target}.exe")
    if not os.path.exists(exe):
        sys.exit(f"no binary at {exe}")
    img = Image(exe)

    # vftable addresses IDA already found, so we walk exactly the same set.
    vftables = []
    with open(os.path.join(cache, "rtti.tsv"), newline="", encoding="utf-8") as fh:
        for row in csv.reader(fh, delimiter="\t"):
            if len(row) >= 3 and row[1] == "vftable":
                vftables.append((row[0], int(row[2], 16)))

    # Pass 1: mangled name -> the name IDA's demangler produced. This is the only
    # source of readable TEMPLATE names, and templates are 100 of the 990 classes.
    ida_by_mangled = {}
    for ida_name, vft in vftables:
        col_va = img.u32(vft - 4)
        if not col_va:
            continue
        td_va = img.u32(col_va + 12)
        raw = img.cstr(td_va + 8) if td_va else None
        if raw:
            ida_by_mangled.setdefault(raw, ida_name.strip())

    def name_of(raw):
        return ida_by_mangled.get(raw) or demangle(raw)

    direct = {}          # class -> [direct base, ...]
    allbases = {}        # class -> [base, ...] pre-order, without self
    unresolved_templates = set()
    mismatch = walked = failed = 0

    for ida_name, vft in vftables:
        col_va = img.u32(vft - 4)
        if not col_va:
            failed += 1
            continue
        sig, offset, cd, td_va, chd_va = (img.u32(col_va + i * 4) for i in range(5))
        if td_va is None or chd_va is None:
            failed += 1
            continue
        name = img.cstr(td_va + 8)
        if not name:
            failed += 1
            continue
        cls = name_of(name)
        if cls != ida_name.strip():
            mismatch += 1
        n = img.u32(chd_va + 8)
        bca = img.u32(chd_va + 12)
        if not n or not bca:
            failed += 1
            continue
        entries = []
        for i in range(min(n, 512)):
            bcd = img.u32(bca + 4 * i)
            if not bcd:
                break
            btd = img.u32(bcd)
            contained = img.u32(bcd + 4)
            bname = img.cstr(btd + 8) if btd else None
            if not bname:
                break
            resolved = name_of(bname)
            if resolved.startswith(".?A"):
                unresolved_templates.add(resolved)
            entries.append((resolved, contained or 0))
        if not entries:
            failed += 1
            continue
        walked += 1
        # entries[0] is the class itself; the rest is its base forest, pre-order,
        # each entry carrying the size of the subtree it heads.
        rest = entries[1:]
        allbases[cls] = [b for b, _ in rest]
        # direct bases = the roots of the pre-order forest: walk it, skipping
        # each root's `contained` descendants.
        d, i = [], 0
        while i < len(rest):
            b, contained = rest[i]
            d.append(b)
            i += 1 + contained
        direct[cls] = d

    out = os.path.join(cache, "classes")
    os.makedirs(out, exist_ok=True)

    depth = {c: len(v) for c, v in allbases.items()}
    with open(os.path.join(out, "_HIERARCHY.tsv"), "w", encoding="utf-8") as fh:
        fh.write("class\tdirect_bases\tall_bases_preorder\tdepth\n")
        for cls in sorted(direct):
            fh.write(f"{cls}\t{','.join(direct[cls])}\t"
                     f"{','.join(allbases[cls])}\t{depth[cls]}\n")

    children = collections.defaultdict(list)
    for cls, bases in direct.items():
        if bases:
            for b in bases:
                children[b].append(cls)
    roots = sorted(c for c in direct if not direct[c])

    def render(fh, cls, level, seen):
        if cls in seen:
            fh.write("  " * level + f"- `{cls}` (already shown)\n")
            return
        seen = seen | {cls}
        fh.write("  " * level + f"- `{cls}`\n")
        for ch in sorted(children.get(cls, [])):
            render(fh, ch, level + 1, seen)

    with open(os.path.join(out, "_HIERARCHY.md"), "w", encoding="utf-8") as fh:
        fh.write("# Class hierarchy recovered from MSVC RTTI\n\n")
        fh.write("Generated by `tools/recon_hierarchy.py` (PE only, no IDA).\n")
        fh.write("A class listed under another INHERITS from it. Multiple bases "
                 "make a class appear under each of them.\n\n")
        for r in roots:
            if children.get(r):
                render(fh, r, 0, frozenset())
        fh.write("\n## Leaves with no recovered base\n\n")
        for r in roots:
            if not children.get(r):
                fh.write(f"- `{r}`\n")

    print(f"walked {walked} vftables, failed {failed}, name mismatches vs IDA {mismatch}")
    if unresolved_templates:
        print(f"base names left mangled (template, no IDA counterpart): "
              f"{len(unresolved_templates)}")
    print(f"classes with a base: {sum(1 for v in direct.values() if v)}")
    print(f"-> {out}/_HIERARCHY.tsv, _HIERARCHY.md")


if __name__ == "__main__":
    main()
