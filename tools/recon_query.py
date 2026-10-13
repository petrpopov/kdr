#!/usr/bin/env python3
"""Fast, IDA-free lookups over a corpus built by tools/recon_index.py.

Plain system python3 -- no idalib, no .venv-ida, no IDA process. That's the
whole point: many agents can run this in parallel, instantly, without
touching the (single-threaded, exclusive) IDA database.

Corpus location: <cache-root>/<stem>/ (cache-root: $KDR_RECON_DIR from the environment or
../.cargo/config.toml, see tools/kdr_env.py; or --cache-root). <stem> is the binary's basename without
extension, e.g. "kdgame" for kdgame.exe.

Usage:
  tools/recon_query.py --target kdgame func sub_46B020
  tools/recon_query.py --target kdgame func 0x46B020
  tools/recon_query.py --target kdgame grep "D3DFVF"
  tools/recon_query.py --target kdgame grep -i "sinf" --failed-only
  tools/recon_query.py --target kdgame strings "system.cfg"
  tools/recon_query.py --target kdgame refs-import CreateFileA
  tools/recon_query.py --target kdgame callers sub_46B020
  tools/recon_query.py --target kdgame callees sub_46B020
  tools/recon_query.py --target kdgame rtti ShootActivity
  tools/recon_query.py --target kdgame stats

If --target is omitted and exactly one corpus exists under the cache root,
it is used by default. Otherwise pass either the stem (e.g. "kdgame") or a
full path to a cache dir via --cache-dir.
"""
import argparse
import fnmatch
import json
import os
import re
import sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kdr_env import recon_root  # noqa: E402  (KDR_RECON_DIR: окружение или ../.cargo/config.toml)

# Корень корпуса: `KDR_RECON_DIR` (tools/kdr_env.py), умолчания-пути машины нет.


def find_cache_dir(target, cache_root, cache_dir_override):
    if cache_dir_override:
        return os.path.abspath(cache_dir_override)
    root = os.path.expanduser(cache_root or recon_root())
    if target:
        stem = os.path.splitext(os.path.basename(target))[0]
        cand = os.path.join(root, stem)
        if not os.path.isdir(cand):
            print(f"no corpus at {cand}  (run tools/recon_index.py first)")
            sys.exit(1)
        return cand
    if not os.path.isdir(root):
        print(f"cache root does not exist: {root}")
        sys.exit(1)
    stems = [d for d in os.listdir(root) if os.path.isdir(os.path.join(root, d))]
    if len(stems) == 1:
        return os.path.join(root, stems[0])
    print(f"multiple (or zero) corpora under {root}: {stems}\npass --target <stem>")
    sys.exit(1)


def read_tsv(path):
    if not os.path.isfile(path):
        return []
    rows = []
    with open(path, encoding="utf-8") as fh:
        for line in fh:
            line = line.rstrip("\n")
            if line:
                rows.append(line.split("\t"))
    return rows


def load_meta(cache_dir):
    p = os.path.join(cache_dir, "meta.json")
    if os.path.isfile(p):
        with open(p) as fh:
            return json.load(fh)
    return {}


def norm_ea(s):
    s = s.strip()
    if s.lower().startswith("0x"):
        return f"0x{int(s, 16):X}"
    if re.fullmatch(r"[0-9A-Fa-f]+", s) and any(c in s.upper() for c in "ABCDEF"):
        return f"0x{int(s, 16):X}"
    return None


def code_file_for(cache_dir, ea_hex, name):
    tag = f"{int(ea_hex, 16):08X}"
    for sub in ("code", "code_failed"):
        d = os.path.join(cache_dir, sub)
        if not os.path.isdir(d):
            continue
        for fn in os.listdir(d):
            if fn.startswith(tag + "_"):
                return os.path.join(d, fn), (sub == "code_failed")
    return None, None


def resolve_function(cache_dir, query):
    """query: name, sub_XXXXXX, or 0x-address -> (ea_hex, name, row) or None."""
    rows = read_tsv(os.path.join(cache_dir, "functions.tsv"))
    ea = norm_ea(query)
    if ea:
        for row in rows:
            if row[0] == ea:
                return row
        return None
    for row in rows:
        if len(row) >= 5 and row[4] == query:
            return row
    # fall back to demangled substring match (unique hit only)
    hits = [row for row in rows if len(row) >= 6 and query in row[5]]
    if len(hits) == 1:
        return hits[0]
    return None


def cmd_func(args, cache_dir):
    row = resolve_function(cache_dir, args.query)
    if not row:
        print(f"not found: {args.query!r}")
        sys.exit(1)
    ea_hex, size, seg, status, name, demangled = (row + [""] * 6)[:6]
    path, is_failed = code_file_for(cache_dir, ea_hex, name)
    print(f"# {name}  @ {ea_hex}  size={size}  seg={seg}  status={status}")
    print(f"# {demangled}")
    if not path:
        print("(no pseudocode/disassembly file on disk -- Phase B may not have reached this function yet)")
        return
    with open(path, encoding="utf-8") as fh:
        print(fh.read())


def cmd_grep(args, cache_dir):
    flags = re.IGNORECASE if args.ignore_case else 0
    try:
        pat = re.compile(args.pattern, flags)
    except re.error as e:
        print(f"bad regex: {e}")
        sys.exit(2)
    dirs = ["code_failed"] if args.failed_only else (["code"] if args.ok_only else ["code", "code_failed"])
    n_hits = 0
    n_files = 0
    for sub in dirs:
        d = os.path.join(cache_dir, sub)
        if not os.path.isdir(d):
            continue
        for fn in sorted(os.listdir(d)):
            fp = os.path.join(d, fn)
            try:
                with open(fp, encoding="utf-8", errors="replace") as fh:
                    lines = fh.readlines()
            except OSError:
                continue
            file_hit = False
            for i, line in enumerate(lines):
                if pat.search(line):
                    if not file_hit:
                        n_files += 1
                        file_hit = True
                    print(f"{fp}:{i + 1}: {line.rstrip()}")
                    n_hits += 1
                    if args.max_per_file and sum(1 for l2 in lines[:i] if pat.search(l2)) >= args.max_per_file:
                        break
    print(f"-- {n_hits} match(es) in {n_files} file(s) --", file=sys.stderr)


def cmd_strings(args, cache_dir):
    rows = read_tsv(os.path.join(cache_dir, "strings.tsv"))
    pat = args.pattern
    for row in rows:
        if len(row) < 4:
            continue
        ea, length, text, refs = row[0], row[1], row[2], row[3]
        if pat.lower() in text.lower():
            print(f"{ea}  len={length}  {text!r}")
            if refs:
                print(f"    referenced by: {refs}")


def cmd_refs_import(args, cache_dir):
    imp_rows = read_tsv(os.path.join(cache_dir, "imports.tsv"))
    cg_rows = read_tsv(os.path.join(cache_dir, "callgraph.tsv"))
    matches = [r for r in imp_rows if len(r) >= 3 and args.name.lower() in r[1].lower()]
    if not matches:
        print(f"no import matching {args.name!r}")
        return
    import_eas = {r[2] for r in matches}
    for r in matches:
        print(f"import: {r[0]}!{r[1]}  ea={r[2]}  ordinal={r[3] if len(r) > 3 else ''}")
    print("callers (functions that call it, via callgraph.tsv target == import thunk ea):")
    hit = False
    for row in cg_rows:
        if len(row) >= 4 and row[2] in import_eas:
            print(f"  {row[1]} ({row[0]}) -> {row[3]} ({row[2]})")
            hit = True
    if not hit:
        print("  (none found in callgraph -- imports are usually called through an IAT thunk;"
              " try `grep` for the import name in pseudocode instead)")


def cmd_callers(args, cache_dir):
    row = resolve_function(cache_dir, args.query)
    if not row:
        print(f"not found: {args.query!r}")
        sys.exit(1)
    ea_hex = row[0]
    rows = read_tsv(os.path.join(cache_dir, "callgraph.tsv"))
    hits = [r for r in rows if len(r) >= 4 and r[2] == ea_hex]
    print(f"callers of {row[4]} ({ea_hex}): {len(hits)}")
    for r in hits:
        print(f"  {r[1]} ({r[0]})")


def cmd_callees(args, cache_dir):
    row = resolve_function(cache_dir, args.query)
    if not row:
        print(f"not found: {args.query!r}")
        sys.exit(1)
    ea_hex = row[0]
    rows = read_tsv(os.path.join(cache_dir, "callgraph.tsv"))
    hits = [r for r in rows if len(r) >= 4 and r[0] == ea_hex]
    print(f"callees of {row[4]} ({ea_hex}): {len(hits)}")
    for r in hits:
        print(f"  {r[3]} ({r[2]})")


def cmd_rtti(args, cache_dir):
    rows = read_tsv(os.path.join(cache_dir, "rtti.tsv"))
    for r in rows:
        if len(r) >= 3 and fnmatch.fnmatch(r[0].lower(), f"*{args.pattern.lower()}*"):
            print(f"{r[0]:40} {r[1]:16} {r[2]}")


def cmd_stats(args, cache_dir):
    meta = load_meta(cache_dir)
    print(json.dumps(meta, indent=2))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--target", help="binary stem or path (e.g. kdgame, or kdgame.exe)")
    ap.add_argument("--cache-root", default=None)
    ap.add_argument("--cache-dir", help="use this corpus dir directly, skip stem lookup")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p = sub.add_parser("func", help="print a function's pseudocode (or raw disasm if it failed)")
    p.add_argument("query", help="name, sub_XXXXXX, or 0xADDR")
    p.set_defaults(fn=cmd_func)

    p = sub.add_parser("grep", help="full-text search across all pseudocode/disassembly")
    p.add_argument("pattern", help="regex")
    p.add_argument("-i", "--ignore-case", action="store_true")
    p.add_argument("--failed-only", action="store_true", help="search only functions Hex-Rays failed on")
    p.add_argument("--ok-only", action="store_true", help="search only successfully decompiled functions")
    p.add_argument("--max-per-file", type=int, default=0, help="cap matches printed per file (0=no cap)")
    p.set_defaults(fn=cmd_grep)

    p = sub.add_parser("strings", help="find strings containing a substring, with referencing functions")
    p.add_argument("pattern")
    p.set_defaults(fn=cmd_strings)

    p = sub.add_parser("refs-import", help="find functions that call a given imported API")
    p.add_argument("name", help="substring of the import name, e.g. CreateFileA")
    p.set_defaults(fn=cmd_refs_import)

    p = sub.add_parser("callers", help="functions that call the given function")
    p.add_argument("query")
    p.set_defaults(fn=cmd_callers)

    p = sub.add_parser("callees", help="functions called by the given function")
    p.add_argument("query")
    p.set_defaults(fn=cmd_callees)

    p = sub.add_parser("rtti", help="find RTTI class names / vftables matching a glob pattern")
    p.add_argument("pattern")
    p.set_defaults(fn=cmd_rtti)

    p = sub.add_parser("stats", help="print corpus meta.json (counts, sizes, timings)")
    p.set_defaults(fn=cmd_stats)

    args = ap.parse_args()
    cache_dir = find_cache_dir(args.target, args.cache_root, args.cache_dir)
    args.fn(args, cache_dir)


if __name__ == "__main__":
    main()
