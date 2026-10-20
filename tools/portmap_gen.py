#!/usr/bin/env python3
"""Generates the port ledger from the port's own doc comments.

WHY THIS EXISTS
---------------
`crates/kdgame/oracle/portmap.json` was hand-written and held 12 entries against
a 70 kLOC port; it was last grown at milestone M2. The 2026-08-08 audit found the
consequence: five `logic/` modules (1470 lines), recovered from the original,
proven by the emulator oracle and covered by unit tests, that the running game
never calls -- and no green gate could see it, because there was no place where
"not wired" would have been visible.

The fix is to stop writing the ledger by hand. Every module of this port already
cites the original address it reproduces, in its own doc comment. This tool turns
those citations into one ledger row each:

    {"rva_fn": "sub_5166E0", "ours": "logic::implants::Bonuses",
     "at": "crates/kdgame/src/logic/implants.rs:97",
     "role": "<first line of the doc comment>",
     "verified": "gold" | "test" | "none",
     "wired": true | false}

HOW TO READ `wired` -- THE ONE RULE THAT MATTERS
------------------------------------------------
`wired` is a TEXTUAL heuristic. It asks whether the symbol's name appears in
non-test, comment-stripped Rust outside its own declaration, and whether its
`logic/` module is transitively reachable from code outside `logic/`.

It is blind to dispatch through a trait object, to `dyn`/generic call sites, and
to anything reached only by name lookup. Therefore:

    `wired: true`  PROVES NOTHING. It means "a grep could not disprove it".
    `wired: false` IS THE FINDING. Nothing names this symbol at all.

Do not quote `wired: true` as evidence that a formula runs in the game. The only
proof of that is running the game and watching it happen (`docs/06-spec-driven-
porting.md`, step 6).

`verified` is the same kind of heuristic, and it deliberately has three values,
not two, because they are different classes of proof:

    gold  -- an integration test compares this symbol against a golden table
             taken by EXECUTING the original's bytes (`oracle/gold/*.tsv`,
             `oracle/EMULATOR-ORACLE.md`). Strongest class the project has.
    test  -- a Rust test exercises the symbol. Proves the port agrees with OUR
             READING of the disassembler, not with the original.
    none  -- the citation is prose only. Indistinguishable from a misread byte.

Usage:
  python3 tools/portmap_gen.py
  python3 tools/portmap_gen.py --out crates/kdgame/oracle/portmap.generated.json
"""
import argparse
import collections
import json
import os
import re
import sys

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

_ADDR_NAME = re.compile(r"\bsub_([0-9A-Fa-f]{6})\b")
_ADDR_HEX = re.compile(r"\b0[xX]([0-9A-Fa-f]{6})\b")
_IDENT = re.compile(r"[A-Za-z_]\w*")

_DECL = re.compile(
    r"""^(?P<indent>\s*)
        (?:pub(?:\([^)]*\))?\s+)?
        (?:default\s+)?
        (?:(?:const|async|unsafe|extern\s+"[^"]*")\s+)*
        (?P<kind>fn|struct|enum|union|trait|type|const|static|mod)\s+
        (?P<name>[A-Za-z_]\w*)""",
    re.VERBOSE,
)
_IMPL = re.compile(
    r"""^\s*impl(?:<[^>]*>)?\s+
        (?:(?P<tr>[\w:]+(?:<[^>]*>)?)\s+for\s+)?
        (?P<ty>[A-Za-z_][\w:]*)""",
    re.VERBOSE,
)
_DOCLINE = re.compile(r"^\s*(?:///|//!|//|#!?\[)")

# Names so common that "somebody else mentions this token" carries no signal.
# They are still emitted; the point is that `wired: true` on them is noise, which
# is why the header above says `wired: true` proves nothing.
_NOISY = {"new", "default", "len", "is_empty", "fmt", "clone", "from", "into",
          "get", "set", "push", "next", "update", "run", "load", "parse", "id",
          "name", "value", "kind", "index", "count", "size", "state", "step"}


# --------------------------------------------------------------------------
# lexing helpers
# --------------------------------------------------------------------------
def strip_comments(text):
    """Blank out comments and string bodies so a mention in prose is not a call.

    `death::corpse_fate` is named three times in the port -- all three are doc
    comments confessing that it is not wired. A naive grep calls it wired.
    """
    out, i, n = [], 0, len(text)
    while i < n:
        c = text[i]
        if c == "/" and i + 1 < n and text[i + 1] == "/":
            while i < n and text[i] != "\n":
                i += 1
        elif c == "/" and i + 1 < n and text[i + 1] == "*":
            depth, i = 1, i + 2
            while i < n and depth:
                if text.startswith("/*", i):
                    depth, i = depth + 1, i + 2
                elif text.startswith("*/", i):
                    depth, i = depth - 1, i + 2
                else:
                    if text[i] == "\n":
                        out.append("\n")
                    i += 1
        elif c == '"':
            i += 1
            while i < n and text[i] != '"':
                i += 2 if text[i] == "\\" else 1
            i += 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def _semicolon_item_end(lines, k):
    """Last line of the `;`-terminated item starting at line `k`, else None (a block item)."""
    depth = 0
    for j in range(k, len(lines)):
        text = re.sub(r'"(?:[^"\\]|\\.)*"', '""', lines[j].split("//")[0])
        if j == k and re.match(r"\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{", text):
            return None
        for ch in text:
            if ch in "({[":
                depth += 1
            elif ch in ")}]":
                depth -= 1
            elif ch == ";" and depth <= 0:
                return j
    return None


def test_spans(lines):
    """Line ranges covered by `#[cfg(test)] ... { }` (same rule as port_coverage)."""
    spans, i, n = [], 0, len(lines)
    while i < n:
        if re.match(r"\s*#\[cfg\(test\)\]", lines[i]):
            # `#[cfg(test)] mod tests;` / `#[cfg(test)] use ...;` -- the gated item is
            # one `;`-terminated statement (tests live in a sibling file), not a block.
            k = i + 1
            while k < n and re.match(r"\s*#\[", lines[k]):
                k += 1
            if k < n and re.match(
                    r"\s*(?:pub(?:\([^)]*\))?\s+)?(?:mod\s+\w+|use\s|"
                    r"const\s+(?!fn\b|unsafe\b|async\b)|static\s|type\s|extern\s+crate\s)",
                    lines[k]):
                # A `;`-terminated item (maybe several lines, braces in an initializer)
                # ends at the first `;` outside brackets; a block item falls through.
                end = _semicolon_item_end(lines, k)
                if end is not None:
                    spans.append((i, end))
                    i = end + 1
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


def rust_files(root, skip_test_dirs=False):
    """Every `.rs` under `root`.  With `skip_test_dirs`, a directory named `tests` is
    not entered: a module split into a directory keeps its unit tests in `<mod>/tests/`
    (declared `#[cfg(test)] mod tests;`), and those files are test code as a whole.
    `src/testkit/` -- the shared test helpers (`kdgame::testkit`) -- is test code too: a call
    from there is not a caller in the running game."""
    skip = ("target", ".git") + (("tests", "testkit") if skip_test_dirs else ())
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [d for d in dirnames if d not in skip]
        for fn in sorted(filenames):
            if fn.endswith(".rs"):
                yield os.path.join(dirpath, fn)


def src_test_files(src):
    """The `.rs` files that sit under a `tests/` directory inside `src` (unit tests)."""
    skipped = set(rust_files(src, skip_test_dirs=True))
    for path in rust_files(src):
        if path not in skipped:
            yield path


def prod_text(path):
    """The file's non-test, comment-free source."""
    with open(path, encoding="utf-8", errors="replace") as fh:
        lines = fh.readlines()
    spans = test_spans(lines)
    body = "".join(l for i, l in enumerate(lines)
                   if not any(a <= i <= b for a, b in spans))
    return strip_comments(body)


def is_group_dir(path):
    """`logic/<group>/`: каталог, чей `mod.rs` состоит только из `pub mod x;` (и комментариев).

    Группа -- чисто организационный каталог (Stage 5 B): модули в ней остаются доступны по
    плоскому пути `logic::<лист>` (`mod group; pub use group::{leaf, ...};` в `logic/mod.rs`),
    поэтому для реестра группа прозрачна: её не видно ни в `ours`, ни в достижимости.
    """
    mod_rs = os.path.join(path, "mod.rs")
    if not os.path.isfile(mod_rs):
        return False
    with open(mod_rs, encoding="utf-8", errors="replace") as fh:
        lines = [l.strip() for l in fh]
    code = [l for l in lines if l and not l.startswith("//")]
    return bool(code) and all(re.fullmatch(r"(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*;", l)
                              for l in code)


def logic_label(repo, crate, mod):
    """Путь модуля `logic/` для сообщений: `logic/foo.rs` или `logic/foo/` (с группой, если есть)."""
    logic_dir = os.path.join(repo, "crates", crate, "src", "logic")
    for dirpath, dirnames, filenames in os.walk(logic_dir):
        rel = os.path.relpath(dirpath, repo)
        if os.path.basename(dirpath) == mod and "mod.rs" in filenames:
            return rel + "/"
        if mod + ".rs" in filenames:
            return os.path.join(rel, mod + ".rs")
        dirnames[:] = [d for d in dirnames if d == mod or is_group_dir(os.path.join(dirpath, d))]
    return f"logic/{mod}.rs"


def module_path(repo, path, src_root):
    rel = os.path.relpath(path, src_root)
    rel = rel[:-3]                                   # drop ".rs"
    parts = [p for p in rel.split(os.sep) if p not in ("mod", "lib")]
    # `logic/<группа>/<лист>` -> `logic::<лист>`: группа прозрачна (is_group_dir)
    if len(parts) > 2 and parts[0] == "logic" and is_group_dir(os.path.join(src_root, "logic", parts[1])):
        parts = [parts[0]] + parts[2:]
    return "::".join(parts) if parts else "crate"


# --------------------------------------------------------------------------
# join 0: is a `logic/` module reachable from the running game at all?
# --------------------------------------------------------------------------
def logic_reachability(repo=REPO, crate="kdgame"):
    """(reachable, unwired) for `logic/` modules -- transitive, not one hop.

    `grenade` and `explosion` are named only by `blast`, and `blast` is named by
    nobody, so all three are equally dead; a one-hop check reports only `blast`.
    Ported verbatim in spirit from `tools/port_coverage.py`, which measured it
    first.
    """
    src = os.path.join(repo, "crates", crate, "src")
    logic_dir = os.path.join(src, "logic")
    if not os.path.isdir(logic_dir):
        return set(), []
    # A `logic/` module is either one `foo.rs` or one `foo/` directory carrying a
    # `mod.rs`. The directory form was added 2026-08-18 with `logic/pol/`: until
    # then this listed only top-level files, so a whole subsystem in a
    # subdirectory was INVISIBLE to the gate -- it could be dead and the tool
    # would not say so. Found by the agent that wrote `logic/pol/`, not by the
    # gate itself, which is the same blind spot the 2026-08-08 audit was about.
    mods, mod_files = [], {}

    def collect(directory):
        # Каталог-группа (`mod.rs` только из `pub mod x;`) прозрачен: его модули -- модули `logic/`.
        for entry in sorted(os.listdir(directory)):
            full = os.path.join(directory, entry)
            if entry.endswith(".rs") and entry != "mod.rs":
                mods.append(entry[:-3])
                mod_files[entry[:-3]] = [full]
            elif os.path.isdir(full) and os.path.exists(os.path.join(full, "mod.rs")):
                if is_group_dir(full):
                    collect(full)
                else:
                    mods.append(entry)
                    mod_files[entry] = sorted(rust_files(full))

    collect(logic_dir)
    mods.sort()
    rx = {m: re.compile(r"\b(?:logic::|super::)?" + re.escape(m) + r"::")
          for m in mods}
    # every file under logic/ belongs to exactly one module: a top-level file to
    # itself, a nested file to the directory that names it.
    owner = {os.path.abspath(p): m for m, ps in mod_files.items() for p in ps}

    bodies, frontier = {}, []
    for path in rust_files(src, skip_test_dirs=True):
        rel = os.path.relpath(path, repo)
        body = prod_text(path)
        m = owner.get(os.path.abspath(path))
        if m is not None:
            bodies[m] = bodies.get(m, "") + "\n" + body
            continue
        if rel.endswith("/logic/mod.rs") or (
                "/logic/" in rel and os.path.basename(path) == "mod.rs"
                and is_group_dir(os.path.dirname(path))):
            continue          # `pub mod x;` is a declaration, not a call site
        for name in mods:
            if rx[name].search(body):
                frontier.append(name)                # named from outside logic/
    reachable = set()
    while frontier:
        m = frontier.pop()
        if m in reachable:
            continue
        reachable.add(m)
        for other in mods:
            if other not in reachable and rx[other].search(bodies.get(m, "")):
                frontier.append(other)
    unwired = []
    for m in mods:
        if m not in reachable:
            n = 0
            for p in mod_files[m]:
                with open(p, encoding="utf-8", errors="replace") as fh:
                    n += sum(1 for _ in fh)
            unwired.append((m, n))
    return reachable, sorted(unwired, key=lambda r: -r[1])


# --------------------------------------------------------------------------
# declarations and the doc comments attached to them
# --------------------------------------------------------------------------
def declarations(path):
    """Yield (kind, qualified_name, line_no, doc_lines, span) per declaration."""
    with open(path, encoding="utf-8", errors="replace") as fh:
        lines = fh.readlines()
    skip = test_spans(lines)

    def in_test(i):
        return any(a <= i <= b for a, b in skip)

    marks = []
    for i, line in enumerate(lines):
        m = _DECL.match(line)
        if not m or in_test(i):
            continue
        if "#[test]" in "".join(lines[max(0, i - 3):i]):
            continue
        marks.append((i, len(m.group("indent")), m.group("kind"), m.group("name")))

    for k, (i, indent, kind, name) in enumerate(marks):
        if kind == "mod":
            continue
        # qualify by the nearest enclosing `impl` / `mod`: inside a rustfmt'd
        # block every member is indented, so the first shallower line above is
        # the block header itself.
        prefix = []
        j, want = i - 1, indent
        while j >= 0 and want > 0:
            raw = lines[j]
            if not raw.strip():
                j -= 1
                continue
            ind = len(raw) - len(raw.lstrip())
            if ind >= want:
                j -= 1
                continue
            mi = _IMPL.match(raw)
            md = _DECL.match(raw)
            if mi:
                prefix.insert(0, mi.group("ty").split("::")[-1])
            elif md and md.group("kind") == "mod":
                prefix.insert(0, md.group("name"))
            else:
                break
            want = ind
            j -= 1
        qual = "::".join(prefix + [name])

        # the contiguous doc / attribute block directly above
        start = i
        while start > 0 and _DOCLINE.match(lines[start - 1]):
            start -= 1
        doc = [l for l in lines[start:i]
               if l.lstrip().startswith(("///", "//!", "//"))]

        end = len(lines)
        for j2, ind2, _k, _n in marks[k + 1:]:
            if ind2 <= indent:
                end = j2
                break
        yield kind, qual, i + 1, doc, (i, end)


def module_doc(path):
    """Leading `//!` block and its line number."""
    with open(path, encoding="utf-8", errors="replace") as fh:
        lines = fh.readlines()
    doc, first = [], None
    for i, l in enumerate(lines):
        s = l.strip()
        if s.startswith("//!"):
            doc.append(l)
            first = i + 1 if first is None else first
        elif s == "" or s.startswith("#!["):
            continue
        else:
            break
    return doc, first or 1


# `kdgame.exe` is based at 0x400000 and ends below 0x800000, so a bare six-digit
# hex outside that window is not an address at all. Measured on the first run:
# `0x100000` (an entity-flag bit `movepoints`/`health` deliberately do not model)
# and `0x200000` (the "body torn apart" bit) were being filed as five addresses.
_IMAGE_LO, _IMAGE_HI = 0x400000, 0x800000


def cites(doc_lines):
    """Normalized `sub_XXXXXX` citations found in a doc block, in order."""
    seen, out = set(), []

    def add(h, spelling, checked):
        va = int(h, 16)
        if checked and not (_IMAGE_LO <= va < _IMAGE_HI):
            return
        key = "sub_" + h.upper()
        if key not in seen:
            seen.add(key)
            out.append((key, spelling))

    for l in doc_lines:
        for h in _ADDR_NAME.findall(l):
            add(h, "sub_" + h, False)     # an IDA name is unambiguous
        for h in _ADDR_HEX.findall(l):
            add(h, "0x" + h, True)        # a bare hex might be a bitmask
    return out


def role_of(doc_lines):
    for l in doc_lines:
        s = re.sub(r"^\s*(?:///|//!|//)\s?", "", l).rstrip()
        if s.strip():
            return s.strip()
    return ""


# --------------------------------------------------------------------------
def main():
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--repo", default=REPO)
    ap.add_argument("--crate", default="kdgame")
    ap.add_argument("--out", default=None)
    args = ap.parse_args()

    repo = args.repo
    src = os.path.join(repo, "crates", args.crate, "src")
    tests_dir = os.path.join(repo, "crates", args.crate, "tests")
    gold_dir = os.path.join(repo, "crates", args.crate, "oracle", "gold")
    out_path = args.out or os.path.join(
        repo, "crates", args.crate, "oracle", "portmap.generated.json")

    reachable, unwired = logic_reachability(repo, args.crate)
    unwired_set = {m for m, _ in unwired}

    # ---- identifier sets, per file, of production (non-test) code ----------
    files = list(rust_files(src, skip_test_dirs=True))
    prod_idents = {}
    for path in files:
        prod_idents[path] = set(_IDENT.findall(prod_text(path)))

    # ---- what a test names (crate-internal `#[cfg(test)]` + tests/*.rs) -----
    test_idents = set()
    for path in files:
        with open(path, encoding="utf-8", errors="replace") as fh:
            lines = fh.readlines()
        for a, b in test_spans(lines):
            test_idents |= set(_IDENT.findall(strip_comments("".join(lines[a:b + 1]))))
    for path in src_test_files(src):
        with open(path, encoding="utf-8", errors="replace") as fh:
            test_idents |= set(_IDENT.findall(strip_comments(fh.read())))
    gold_idents = set()
    gold_stems = sorted(f[:-4] for f in os.listdir(gold_dir)) if os.path.isdir(gold_dir) else []
    if os.path.isdir(tests_dir):
        for path in rust_files(tests_dir):
            text = strip_comments(open(path, encoding="utf-8", errors="replace").read())
            test_idents |= set(_IDENT.findall(text))
            # a test fn that loads a golden table proves everything it names
            # against BYTES OF THE ORIGINAL, not against our reading of them
            # NB: `strip_comments` has already emptied every string literal, so
            # `gold("shot_accuracy.tsv")` now reads `gold()`; match the call, not
            # the table name, and do not match the helper's own definition.
            for chunk in re.split(r"\n(?=#\[test\]|fn |pub fn )", text):
                if re.search(r"(?<!fn )\bgold\s*\(", chunk):
                    gold_idents |= set(_IDENT.findall(chunk))

    # ---- one entry per citation -------------------------------------------
    entries, seen = [], set()

    def emit(kind, qual, line, doc, path, own_span):
        mod = module_path(repo, path, src)
        rel = os.path.relpath(path, repo)
        leaf = qual.split("::")[-1]
        ours = f"{mod}::{qual}" if qual else mod

        # --- wired ---------------------------------------------------------
        logic_mod = mod.split("::")[1] if mod.startswith("logic::") else None
        reason = ""
        if logic_mod and logic_mod in unwired_set:
            wired, reason = False, "unwired-module"
        elif own_span is None:
            wired = True
        else:
            outside = any(leaf in ids for p, ids in prod_idents.items() if p != path)
            if outside:
                wired = True
            else:
                with open(path, encoding="utf-8", errors="replace") as fh:
                    lines = fh.readlines()
                rest = strip_comments(
                    "".join(lines[:own_span[0]] + lines[own_span[1]:]))
                spans = test_spans(lines)
                inside_own = leaf in set(_IDENT.findall(rest))
                # `rest` still holds this file's `#[cfg(test)]` block; subtract it
                if inside_own and spans:
                    only_test = strip_comments(
                        "".join(l for a, b in spans for l in lines[a:b + 1]))
                    non_test_rest = strip_comments("".join(
                        l for i, l in enumerate(lines)
                        if not (own_span[0] <= i < own_span[1])
                        and not any(a <= i <= b for a, b in spans)))
                    inside_own = leaf in set(_IDENT.findall(non_test_rest))
                    del only_test
                wired = bool(inside_own)
                if not wired:
                    reason = "no-callers"

        # --- verified ------------------------------------------------------
        if leaf in gold_idents:
            verified = "gold"
        elif leaf in test_idents:
            verified = "test"
        else:
            verified = "none"

        for rva, cited_as in cites(doc):
            key = (rva, ours)
            if key in seen:
                continue
            seen.add(key)
            entries.append({
                "rva_fn": rva,
                "ours": ours,
                "at": f"{rel}:{line}",
                "role": role_of(doc)[:220],
                "verified": verified,
                "wired": wired,
                "cited_as": cited_as,
                "kind": kind,
                "noisy_symbol": leaf in _NOISY,
                **({"unwired_reason": reason} if reason else {}),
            })

    for path in files:
        doc, line = module_doc(path)
        if doc:
            emit("module", "", line, doc, path, None)
        for kind, qual, line, doc, span in declarations(path):
            if doc:
                emit(kind, qual, line, doc, path, span)

    entries.sort(key=lambda e: (e["rva_fn"], e["ours"]))

    by_verified = collections.Counter(e["verified"] for e in entries)
    unwired_entries = [e for e in entries if not e["wired"]]
    doc = {
        "generated_by": "tools/portmap_gen.py",
        "binary": f"{args.crate}.exe",
        "regenerate": "python3 tools/portmap_gen.py",
        "hand_written_predecessor": "portmap.json (12 entries, frozen at M2; kept, not replaced)",
        "how_to_read": [
            "One row per address cited in a doc comment next to a declaration.",
            "`wired` is a TEXTUAL heuristic and is BLIND to trait-object dispatch:",
            "`wired: true` proves NOTHING, it only means a grep could not disprove it.",
            "`wired: false` is the finding -- nothing in non-test code names the symbol.",
            "`verified`: gold = diffed against bytes of the original executed in the",
            "emulator oracle; test = diffed against OUR READING of the disassembler;",
            "none = prose citation only, indistinguishable from a misread byte.",
            "Proof that a formula runs in the game is running the game -- see",
            "docs/06-spec-driven-porting.md, step 6.",
        ],
        "counts": {
            "entries": len(entries),
            "distinct_addresses": len({e["rva_fn"] for e in entries}),
            "distinct_symbols": len({e["ours"] for e in entries}),
            "wired_false": len(unwired_entries),
            "verified_gold": by_verified["gold"],
            "verified_test": by_verified["test"],
            "verified_none": by_verified["none"],
            "unwired_logic_modules": [m for m, _ in unwired],
            "gold_tables": gold_stems,
        },
        "entries": entries,
    }
    with open(out_path, "w", encoding="utf-8") as fh:
        json.dump(doc, fh, ensure_ascii=False, indent=1)
        fh.write("\n")

    print(f"entries: {len(entries)}  "
          f"addresses: {doc['counts']['distinct_addresses']}  "
          f"symbols: {doc['counts']['distinct_symbols']}")
    print(f"verified: gold={by_verified['gold']} test={by_verified['test']} "
          f"none={by_verified['none']}")
    print(f"wired=false: {len(unwired_entries)}  "
          f"(unwired-module {sum(1 for e in unwired_entries if e.get('unwired_reason') == 'unwired-module')}, "
          f"no-callers {sum(1 for e in unwired_entries if e.get('unwired_reason') == 'no-callers')})")
    print("NOTE: `wired: true` proves nothing -- the check is blind to trait-object")
    print("      dispatch. Only `wired: false` is a finding.")
    print(f"-> {os.path.relpath(out_path, repo)}")


if __name__ == "__main__":
    sys.exit(main())
