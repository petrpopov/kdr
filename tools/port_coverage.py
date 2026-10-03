#!/usr/bin/env python3
"""Mechanical port ledger: what the ORIGINAL has vs what the PORT cites.

WHY THIS EXISTS
---------------
`crates/kdgame/oracle/portmap.json` has 12 entries against a 70 kLOC port. So
the only honest answer to "is subsystem X ported completely?" has been an
agent's opinion. This tool replaces the opinion with two joins that need no
model at all:

  1. ORIGINAL -> PORT.  Every engine class of the recon corpus, its virtual
     methods, and whether ANY port source cites one of them (`sub_XXXXXX`) or
     the class name. Answers "what have we not touched at all".

  2. PORT -> ORIGINAL.  Every Rust `fn` in the port, and whether it (or its doc
     comment) cites an original address, a class name, or a shipped data table.
     A function that cites nothing is not automatically wrong -- but it is
     exactly where an invention can hide, and the list is short enough to read.

Neither join proves correctness. They bound the work: an auditor who reads
every row has, by construction, skipped nothing.

Usage:
  python3 tools/port_coverage.py --target kdgame
  python3 tools/port_coverage.py --target kdgame --crate kdgame --out docs/archive/port-coverage
"""
import argparse
import collections
import csv
import json
import os
import re
import sys

_ADDR_NAME = re.compile(r"\bsub_[0-9A-Fa-f]{6}\b")
_ADDR_HEX = re.compile(r"\b0[xX]([0-9A-Fa-f]{6})\b")
_FN = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:const\s+|async\s+|unsafe\s+|extern\s+\"[^\"]*\"\s+)*fn\s+([A-Za-z_]\w*)")
_FOREIGN = ("_STL", "std::", "stlp", "boost::", "type_info", "__non_rtti")


def read_tsv(path):
    with open(path, newline="", encoding="utf-8", errors="replace") as fh:
        for row in csv.reader(fh, delimiter="\t"):
            if row:
                yield row


def rust_files(roots):
    for root in roots:
        for dirpath, dirnames, filenames in os.walk(root):
            dirnames[:] = [d for d in dirnames if d not in ("target", ".git")]
            for fn in filenames:
                if fn.endswith(".rs"):
                    yield os.path.join(dirpath, fn)


def _test_spans(lines):
    """Line ranges covered by `#[cfg(test)] mod tests { ... }`, brace-counted.

    Without this, a unit test called `update_moves_the_deformed_vertex_when_the_
    clock_advances` reads as an uncited production function. Measured on the first
    run: 15 of the top 50 rows were tests.
    """
    spans, i, n = [], 0, len(lines)
    while i < n:
        if re.match(r"\s*#\[cfg\(test\)\]", lines[i]):
            # `#[cfg(test)] mod tests;` / `#[cfg(test)] use ...;` -- one `;`-terminated
            # statement (the tests live in a sibling file), not a block.
            k = i + 1
            while k < n and re.match(r"\s*#\[", lines[k]):
                k += 1
            if k < n and re.match(
                    r"\s*(?:pub(?:\([^)]*\))?\s+)?(?:mod\s+\w+|use\s[^{]*)\s*;?\s*$", lines[k]) \
                    and lines[k].rstrip().endswith(";"):
                spans.append((i, k))
                i = k + 1
                continue
            j, depth, started = i, 0, False
            while j < n:
                depth += lines[j].count("{") - lines[j].count("}")
                started = started or "{" in lines[j]
                if started and depth <= 0:
                    break
                j += 1
            spans.append((i, j))
            i = j + 1
        else:
            i += 1
    return spans


def rust_functions(path):
    """(name, start_line, text_including_leading_doc_comments) per `fn`."""
    with open(path, encoding="utf-8", errors="replace") as fh:
        lines = fh.readlines()
    skip = _test_spans(lines)

    def in_test(i):
        return any(a <= i <= b for a, b in skip)

    marks = []
    for i, line in enumerate(lines):
        m = _FN.match(line)
        if m and not in_test(i):
            if i > 0 and "#[test]" in "".join(lines[max(0, i - 3):i]):
                continue
            marks.append((i, len(m.group(1)), m.group(2)))
    out = []
    for k, (i, indent, name) in enumerate(marks):
        end = len(lines)
        for j, ind2, _ in marks[k + 1:]:
            if ind2 <= indent:
                end = j
                break
        # walk back over the doc comment / attributes attached to this fn
        start = i
        while start > 0:
            prev = lines[start - 1].strip()
            if prev.startswith(("///", "//!", "//", "#[")) or prev == "":
                start -= 1
            else:
                break
        out.append((name, i + 1, "".join(lines[start:end])))
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--target", default="kdgame")
    ap.add_argument("--cache-root", default=os.environ.get(
        "KDR_RECON_CACHE", os.path.expanduser("~/.cache/kdr-recon")))
    ap.add_argument("--repo", default=os.path.dirname(
        os.path.dirname(os.path.abspath(__file__))))
    ap.add_argument("--crate", action="append",
                    help="crate dir under crates/ to scan (default: all)")
    ap.add_argument("--out", default="docs/archive/port-coverage")
    args = ap.parse_args()

    cache = os.path.join(args.cache_root, args.target)
    repo = args.repo
    out = os.path.join(repo, args.out)
    os.makedirs(out, exist_ok=True)

    # ---- the original side -------------------------------------------------
    slots = collections.defaultdict(set)     # class -> {func name}
    func_class = collections.defaultdict(set)  # func name -> {class}
    for row in read_tsv(os.path.join(cache, "vtables.tsv")):
        if len(row) < 5:
            continue
        cls, _vea, _slot, _fea, fname = row[:5]
        if cls.startswith(_FOREIGN):
            continue
        slots[cls].add(fname)
        func_class[fname].add(cls)

    sizes = {}
    for row in read_tsv(os.path.join(cache, "functions.tsv")):
        if len(row) >= 6:
            sizes[row[4]] = int(row[1])

    annotated = collections.Counter()   # func name -> notes
    notes_path = os.path.join(repo, "recon", "annotations", f"{args.target}.jsonl")
    ea_notes = collections.Counter()
    if os.path.exists(notes_path):
        for line in open(notes_path, encoding="utf-8"):
            line = line.strip()
            if not line:
                continue
            j = json.loads(line)
            ea = j.get("ea")
            if ea is None:
                continue
            ea_notes[int(ea) if isinstance(ea, int) else int(str(ea), 16)] += 1
    for name in sizes:
        m = re.fullmatch(r"sub_([0-9A-Fa-f]{6,8})", name)
        if m and int(m.group(1), 16) in ea_notes:
            annotated[name] = ea_notes[int(m.group(1), 16)]

    # ---- the port side -----------------------------------------------------
    crates = os.path.join(repo, "crates")
    roots = ([os.path.join(crates, c) for c in args.crate] if args.crate
             else [crates])
    cited_by = collections.defaultdict(set)   # sub_ name -> {rel path}
    class_cited_by = collections.defaultdict(set)
    uncited_fns = []
    fn_total = 0
    # Only multi-word CamelCase names are safe to grep for: a single-word class
    # (`Person`, `Console`, `Edit`, `Vehicle`) is also an ordinary English word
    # and matches half the port's prose.
    def greppable(cls):
        short = cls.split("::")[-1]
        return len(short) > 5 and len(re.findall(r"[A-Z]", short)) >= 2
    class_names = sorted(slots, key=len, reverse=True)
    class_rx = re.compile(r"\b(" + "|".join(
        re.escape(c.split("::")[-1]) for c in class_names if greppable(c)) + r")\b")

    # A method sitting in many vtables is shared boilerplate (a null thunk, a
    # scalar-deleting destructor). Citing it says nothing about the class.
    shared = {f for f, cs in func_class.items() if len(cs) > 4}

    for path in rust_files(roots):
        rel = os.path.relpath(path, repo)
        with open(path, encoding="utf-8", errors="replace") as fh:
            text = fh.read()
        for name in set(_ADDR_NAME.findall(text)):
            cited_by[name].add(rel)
        for hexa in set(_ADDR_HEX.findall(text)):
            cited_by["sub_" + hexa.upper()].add(rel)
        for cn in set(class_rx.findall(text)):
            class_cited_by[cn].add(rel)
        if "/tests/" in rel or rel.endswith("_test.rs"):
            continue
        for name, line, body in rust_functions(path):
            fn_total += 1
            if (_ADDR_NAME.search(body) or _ADDR_HEX.search(body)
                    or class_rx.search(body) or re.search(r"\.txt|\.grid|\.mllev|шипн|shipped", body)):
                continue
            if re.match(r"^(new|default|len|is_empty|fmt|clone|from|into|as_|"
                        r"iter|get|set|push|test_|main)$", name):
                continue
            uncited_fns.append((rel, line, name, len(body.splitlines())))

    # ---- join 0: is a module reachable from the running game at all? -------
    # The 2026-08-08 audit's single biggest finding was a class of gap no test
    # and no ledger could see: arithmetic recovered from the original, proven by
    # the emulator oracle, covered by unit tests -- and called by nobody. Seven
    # of them at once (implants, treatment, grenades, blast, corpse_fate, ammo,
    # turn billing). A module is "wired" here if any NON-TEST file outside it
    # names it. That misses trait-object dispatch, so a `wired` module is not
    # proof of anything; an UNWIRED one is the finding.
    unwired = []
    logic_dir = os.path.join(crates, "kdgame", "src", "logic")
    if os.path.isdir(logic_dir):
        mod_names = sorted(f[:-3] for f in os.listdir(logic_dir)
                           if f.endswith(".rs") and f != "mod.rs")
        prod = []
        for path in rust_files([os.path.join(crates, "kdgame", "src")]):
            if "/tests/" in path:      # unit tests of a split module: test code as a whole
                continue
            with open(path, encoding="utf-8", errors="replace") as fh:
                lines = fh.readlines()
            spans = _test_spans(lines)
            body = "".join(l for i, l in enumerate(lines)
                           if not any(a <= i <= b for a, b in spans))
            prod.append((os.path.relpath(path, repo), body))
        # Reachability, not one-hop: `grenade` and `explosion` are named only by
        # `blast`, and `blast` is named by nobody, so all three are equally dead.
        # A one-hop check reports only `blast` and calls the other two wired.
        rx_of = {m: re.compile(r"\b(?:logic::|super::)?" + re.escape(m) + r"::")
                 for m in mod_names}
        reachable, frontier = set(), []
        for path, body in prod:
            is_logic_mod = "/logic/" in path and not path.endswith("/logic/mod.rs")
            for m in mod_names:
                if is_logic_mod and path.endswith(f"/logic/{m}.rs"):
                    continue
                if not is_logic_mod and rx_of[m].search(body):
                    frontier.append(m)          # named from outside logic/ -- a root
        bodies = {}
        for path, body in prod:
            if "/logic/" in path and not path.endswith("/logic/mod.rs"):
                bodies[os.path.basename(path)[:-3]] = body
        while frontier:
            m = frontier.pop()
            if m in reachable:
                continue
            reachable.add(m)
            for other in mod_names:
                if other not in reachable and rx_of[other].search(bodies.get(m, "")):
                    frontier.append(other)
        for m in mod_names:
            if m not in reachable:
                src = os.path.join(logic_dir, m + ".rs")
                unwired.append((m, sum(1 for _ in open(src, encoding="utf-8",
                                                       errors="replace"))))
    with open(os.path.join(out, "unwired_modules.tsv"), "w", encoding="utf-8") as fh:
        fh.write("logic_module\tlines\n")
        for m, n in sorted(unwired, key=lambda r: -r[1]):
            fh.write(f"{m}\t{n}\n")

    # ---- join 1: original -> port -----------------------------------------
    rows = []
    for cls, methods in slots.items():
        short = cls.split("::")[-1]
        own = methods - shared
        hit = {m for m in own if m in cited_by}
        ann = sum(1 for m in own if m in annotated)
        files = sorted({f for m in hit for f in cited_by[m]}
                       | (class_cited_by.get(short, set()) if greppable(cls) else set()))
        nbytes = sum(sizes.get(m, 0) for m in own)
        if hit:
            verdict = "CITED"
        elif greppable(cls) and class_cited_by.get(short):
            verdict = "NAME-ONLY"
        elif ann:
            verdict = "NOTED"
        else:
            verdict = "UNTOUCHED"
        rows.append((cls, len(own), nbytes, len(hit), ann, verdict,
                     ";".join(files[:6])))
    rows.sort(key=lambda r: (-r[2], r[0]))

    with open(os.path.join(out, "classes.tsv"), "w", encoding="utf-8") as fh:
        fh.write("class\tmethods\tcode_bytes\tmethods_cited\tmethods_annotated\t"
                 "verdict\tport_files\n")
        for r in rows:
            fh.write("\t".join(str(x) for x in r) + "\n")

    with open(os.path.join(out, "uncited_port_fns.tsv"), "w", encoding="utf-8") as fh:
        fh.write("file\tline\tfn\tlines\n")
        for r in sorted(uncited_fns, key=lambda r: (-r[3], r[0])):
            fh.write("\t".join(str(x) for x in r) + "\n")

    # Which milestone claimed which class -- taken from the roadmap's own prose, so
    # the ledger cannot drift from the plan. A class named in no milestone section
    # is simply absent here; that is information too.
    milestone_of = {}
    roadmap = os.path.join(repo, "docs", "roadmap.md")
    if os.path.exists(roadmap):
        text = open(roadmap, encoding="utf-8").read()
        parts = re.split(r"\n## (M\d+)[^\n]*\n", text)
        short_to_full = {r[0].split("::")[-1]: r[0] for r in rows}
        for i in range(1, len(parts), 2):
            ms, body = parts[i], parts[i + 1]
            for tok in re.findall(r"`([A-Za-z_][\w:<>*]+)`", body):
                full = short_to_full.get(tok.split("::")[-1].strip("*"))
                if full:
                    milestone_of.setdefault(full, ms)

    by_verdict = collections.Counter(r[5] for r in rows)
    per_ms = collections.defaultdict(collections.Counter)
    per_ms_bytes = collections.Counter()
    for r in rows:
        ms = milestone_of.get(r[0])
        if ms:
            per_ms[ms][r[5]] += 1
            per_ms_bytes[ms] += r[2]
    total_bytes = sum(r[2] for r in rows)
    cited_bytes = sum(r[2] for r in rows if r[5] == "CITED")

    with open(os.path.join(out, "README.md"), "w", encoding="utf-8") as fh:
        fh.write("# Port coverage ledger (generated)\n\n")
        fh.write("Regenerate: `python3 tools/port_coverage.py --target "
                 f"{args.target}`\n\n")
        fh.write("Two mechanical joins between the recon corpus and the Rust port.\n"
                 "Neither proves correctness; they bound the work so an audit can\n"
                 "claim to have skipped nothing.\n\n")
        fh.write("## Original engine classes\n\n")
        fh.write(f"- classes with a vftable: **{len(rows)}**\n")
        fh.write(f"- virtual-method code: **{total_bytes} bytes**, of which "
                 f"**{cited_bytes}** ({cited_bytes / max(total_bytes, 1):.1%}) "
                 "belongs to a class the port cites by address\n")
        for v in ("CITED", "NAME-ONLY", "NOTED", "UNTOUCHED"):
            fh.write(f"- `{v}`: {by_verdict.get(v, 0)} classes\n")
        fh.write("\nVerdicts: `CITED` = some port file names one of its methods; "
                 "`NAME-ONLY` = the port names the class but no method address; "
                 "`NOTED` = a recon note exists but no port code cites it; "
                 "`UNTOUCHED` = neither.\n\n")
        fh.write("⚠️ A tiny class (under ~60 bytes of code) is usually a getter wrapping a "
                 "field that some larger loader already reads, so `UNTOUCHED` on it means "
                 "\"the port cites the FIELD, not the wrapper\" far more often than it "
                 "means missing behaviour. Measured during the 2026-08-08 audit on "
                 "`UsableProperty` (53 B), `DestructibleProperty` (33 B) and `KeyThing` "
                 "(6 B): all three are already reproduced through "
                 "`DynObjectOldData::ReadVars`. Sort by `code_bytes` and start at the top.\n\n")
        fh.write("Full table: [`classes.tsv`](classes.tsv).\n\n")
        if per_ms:
            fh.write("### By milestone (classes each roadmap section names by name)\n\n")
            fh.write("| milestone | classes | bytes | CITED | NAME-ONLY | NOTED | UNTOUCHED |\n")
            fh.write("|---|--:|--:|--:|--:|--:|--:|\n")
            for ms in sorted(per_ms, key=lambda m: int(m[1:])):
                c = per_ms[ms]
                fh.write(f"| {ms} | {sum(c.values())} | {per_ms_bytes[ms]} | "
                         f"{c['CITED']} | {c['NAME-ONLY']} | {c['NOTED']} | "
                         f"{c['UNTOUCHED']} |\n")
            fh.write("\nA milestone marked done whose classes are mostly `UNTOUCHED` is "
                     "either reproducing them from data without citing them, or is not "
                     "actually done. The ledger cannot tell which -- an audit can.\n\n")
        fh.write("## `logic/` modules nothing outside them ever names\n\n")
        fh.write(f"- **{len(unwired)}** of the `logic/` modules are named by no "
                 "non-test file outside themselves.\n\n")
        for m, n in sorted(unwired, key=lambda r: -r[1]):
            fh.write(f"- `logic/{m}.rs` ({n} lines)\n")
        fh.write("\nThis is the gap class the 2026-08-08 audit found seven times over: "
                 "arithmetic recovered from the original, oracle-proven, unit-tested — "
                 "and called by nobody, so the game never runs it and no green gate "
                 "notices. Trait-object dispatch is invisible here, so `wired` proves "
                 "nothing; UNWIRED is the finding. Table: "
                 "[`unwired_modules.tsv`](unwired_modules.tsv).\n\n")
        fh.write("## Port functions that cite nothing\n\n")
        fh.write(f"- Rust `fn` scanned (non-test): **{fn_total}**\n")
        fh.write(f"- citing no original address, class name or shipped table: "
                 f"**{len(uncited_fns)}**\n\n")
        fh.write("Trivial accessors are filtered out. A row here is not a defect; "
                 "it is a place where a defect would be invisible. "
                 "Full table: [`uncited_port_fns.tsv`](uncited_port_fns.tsv).\n")

    print(f"classes: {len(rows)}  " + "  ".join(
        f"{v}={by_verdict.get(v, 0)}" for v in
        ("CITED", "NAME-ONLY", "NOTED", "UNTOUCHED")))
    print(f"virtual-method bytes cited by the port: {cited_bytes}/{total_bytes} "
          f"({cited_bytes / max(total_bytes, 1):.1%})")
    print(f"port fns scanned: {fn_total}, citing nothing: {len(uncited_fns)}")
    print(f"-> {out}")


if __name__ == "__main__":
    main()
