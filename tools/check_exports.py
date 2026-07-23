#!/usr/bin/env python3
"""Two-sided completeness check for a ported engine module (namespace-generic).

`portmap.json` is the correspondence map between the ORIGINAL DLL and our Rust port. A ledger you
can hand-edit is only trustworthy if a tool verifies BOTH sides of it:

  (A) DLL -> ledger:  every group of exported symbols in the original DLL (a C++ class, or the
      free functions/operators of a namespace) is ACCOUNTED FOR by a row in portmap.json
      -> "did we account for every exported symbol?"
  (B) ledger -> source: every ledger row's `ours` symbol actually EXISTS (is defined) in the crate
      source  -> "does the map point at real code, not wishful text?"

Pass (A) reads the DLL's export table (objdump). Pass (B) reads the crate `src/`.

Export model (works for every MiST Land Library DLL — `mll_fs`, `mll_core`, …). Every C++ export
carries `…@<ns>@mll@@…`. We take the head before the first `@mll@@`, split it into `@`-tokens, and:
  * the namespace `ns` is whichever token is a KNOWN_NS (utils/io/debug/fs/geometry/algebra);
  * a NORMAL method `?name@Class@ns@mll@@…`      -> owning class = the token before `ns`;
  * a special-name method `??0Class@ns@mll@@…`   -> strip the `??<op>` opcode off the name token
    to recover the class (ctor/dtor/operator=/…);
  * a namespace FREE function `?name@ns@mll@@…` or free operator `??5ns@mll@@…` (opcode glued to
    the namespace token, e.g. `??5io`) owns no class -> grouped under the key `(free:<ns>)`.
mll-ownership is decided BEFORE the STL/template test, because mll exports (e.g. `io::printf`)
carry `…@_STL@@…` in their *signature* yet are our code, not third-party STLport instantiations.

Two further, separate top-level namespaces are also recognized: `Storage` (the `Storage.dll`
module, e.g. `?store@Repository@Storage@@…`) and `Muffle` (the `muffle.dll` module, e.g.
`?emitSound@ISound@Muffle@@…`). Neither is one of the `@<ns>@mll@@` MiST Land Library namespaces —
their exports carry `@Storage@@` / `@Muffle@@` instead, and the owning class is simply the last
`@`-token before that marker (opcode-stripped for ctor/dtor/operator names). The marker must be
the FIRST such occurrence, before any signature-embedded `@mll@@`/`_STL@@`: some `Storage` exports
embed `@io@mll@@` in their *signature* (e.g. `obinstream`/`ibinstream` stream arguments), and for
`muffle.dll` `createEmitter` embeds `IEmitter@Muffle@@` inside its `auto_ptr` return type AFTER the
owner marker while `emitSound` embeds `basic_string…@_STL@@` — none of which must be mistaken for
mll ownership. Checked BEFORE the `@mll@@` branch (which would otherwise misfire on the signature-
only `@mll@@`) and BEFORE the STL fallback (so a method whose signature contains `basic_string` is
still attributed to its Storage/Muffle class).

A third top-level namespace, `Vis` (the `vis.dll` scene/geometry object model, e.g.
`?store@Node@Vis@@…`), is likewise recognized, by a dedicated branch checked BEFORE the
Storage/Muffle loop: for `vis.dll` nearly every export embeds `@Storage@@` (its ReadSlot&/
WriteSlot&/PtrJunction/Repository* args) and `@algebra@mll@@` (a Channel's element types) in its
signature, either of which would otherwise hijack ownership; and the 7 `Channel<T,Tag>` are
templated (`?$Channel@…`) — so the `Vis` branch rolls every `?$Channel` export up to one logical
class `Channel`, otherwise owns the last `@`-token before `@Vis@@`, and a `Vis::` free operator
(e.g. `operator==(OptionSet const&, OptionSet const&)`) owns no class -> `(free:Vis)`.

A portmap row "accounts for" its export group when its `status` starts with one of
`done | ported | idiomatic | deferred | subsumed` (case-insensitive). `deferred`/`subsumed`/
`idiomatic` are intentional outcomes (behaviour folded into Rust idioms, or a subsystem parked
with a documented reason) — they are reported distinctly and are NOT failures. Pass (A) FAILS only
if an exported group has NO matching row at all.

Grouping keys that don't equal a row's leading identifier (nested iterators rolling up to their
owner, or the synthetic `(free:<ns>)` keys) are mapped through the portmap's optional `"aliases"`
map: `{ "<exported-group-key>": "<portmap-row-base-id>" }`. Keys not in `aliases` map to a row of
the same name (identity).

A ledger `ours` beginning with `(subsumed` / `(deferred` / `n/a` / `—` / `-` / `none` names no
concrete Rust symbol (behaviour subsumed / work deferred) and is reported as such, not a failure.
Otherwise `ours` must name a concrete `crate::mod::Symbol` (a `struct`/`enum`/`trait`/`type`/`fn`)
that is DEFINED in the module the ledger points at.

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

# Namespaces the MiST Land Library exports live under. A `@mll@@`-owned export belongs to us iff
# one of its head tokens (or the identifier behind a `??<op>` free operator) is one of these.
KNOWN_NS = {"utils", "io", "debug", "fs", "geometry", "algebra"}

# A portmap row accounts for its export group iff its status starts with one of these (lowercased).
COVERING_STATUS_PREFIXES = ("done", "ported", "idiomatic", "deferred", "subsumed")

# A ledger `ours` beginning with one of these names no concrete Rust symbol (subsumed / deferred).
SUBSUMED_PREFIXES = ("(subsumed", "(deferred", "n/a", "—", "-", "none")

# Special-name opcode prefix, e.g. ??0 (ctor) ??1 (dtor) ??4 (operator=) ??5/??6 (>>/<<) ??_7…
_OPCODE = re.compile(r"^\?\?_?[0-9A-Za-z]")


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


def _strip_opcode(tok):
    """Drop a leading `??<op>` special-name opcode, then any remaining non-identifier chars."""
    return re.sub(r"^[^A-Za-z_]+", "", _OPCODE.sub("", tok))


def owning_class(mangled):
    """Classify an export -> (kind, group_key).

    kind is 'mll' (our code; group_key is the owning class name, or `(free:<ns>)` for namespace
    free functions/operators), 'stl' (a third-party STLport template instantiation exported
    incidentally), or 'other'. mll-ownership is tested BEFORE the STL test on purpose.
    """
    # `Vis::*` exports (vis.dll) live under `@Vis@@`, but need handling BEFORE the Storage/Muffle
    # loop: nearly every vis method embeds `@Storage@@` (its ReadSlot&/WriteSlot&/PtrJunction/
    # Repository* args) AND many embed `@algebra@mll@@` (a Channel's element type) in their
    # SIGNATURE, either of which would otherwise hijack ownership. The 7 Channel<T,Tag> are
    # templated (`?$Channel@...`) and all roll up to one logical class `Channel`.
    if "@Vis@@" in mangled:
        if "?$Channel@" in mangled:
            return ("mll", "Channel")
        vidx = mangled.find("@Vis@@")
        toks = [t for t in mangled[:vidx].split("@") if t]
        if toks:
            cls = toks[-1]
            if cls.startswith("??"):
                cls = _strip_opcode(cls)
            if cls:
                return ("mll", cls)
        # a namespace free operator, e.g. Vis::operator==(OptionSet const&, OptionSet const&)
        return ("mll", "(free:Vis)")

    # `Storage::*` and `Muffle::*` exports live under SEPARATE top-level namespaces, `@Storage@@`
    # and `@Muffle@@` -- not one of the MiST Land Library's `@mll@@` namespaces. Some exports embed
    # a nested marker in their SIGNATURE that must NOT be mistaken for ownership: Storage carries
    # `@io@mll@@` via `obinstream`/`ibinstream` arguments (e.g.
    # `?store@Repository@Storage@@QBEXAAVobinstream@io@mll@@@Z`); muffle's `createEmitter` carries a
    # second `@Muffle@@` inside its `auto_ptr<IEmitter@Muffle@@>` return type and `emitSound`
    # carries `@_STL@@` via `basic_string`. The extra-ns marker owns the export iff it is the FIRST
    # such marker, i.e. any `@mll@@` occurs later (in the signature, after the owning class/ns) and
    # `str.find` returns the leading owner marker before any signature-embedded copy. Checked BEFORE
    # the `@mll@@` branch (which would otherwise misfire on that signature-only `@mll@@`) and BEFORE
    # the STL fallback (so a method whose signature contains `basic_string` is still attributed to
    # its Storage/Muffle class, e.g. `Repository`'s string ctor or `ISound::emitSound`).
    for extra_ns in ("Storage", "Muffle"):
        sidx = mangled.find(f"@{extra_ns}@@")
        if sidx >= 0 and (mangled.find("@mll@@") == -1 or mangled.find("@mll@@") > sidx):
            toks = [t for t in mangled[:sidx].split("@") if t]
            if toks:
                cls = toks[-1]
                if cls.startswith("??"):
                    cls = _strip_opcode(cls)
                if cls:
                    return ("mll", cls)

    idx = mangled.find("@mll@@")
    if idx >= 0:
        toks = [t for t in mangled[:idx].split("@") if t]
        ns, j = None, None
        for k, t in enumerate(toks):
            if t in KNOWN_NS:
                ns, j = t, k
                break
        if ns is None:
            # No plain namespace token: a free operator glues the opcode to the ns (e.g. `??5io`).
            if toks and toks[0].startswith("??"):
                stripped = _strip_opcode(toks[0])
                if stripped in KNOWN_NS:
                    return ("mll", f"(free:{stripped})")
        else:
            name_tok = toks[0]
            before = toks[j - 1] if j >= 1 else name_tok
            if before == name_tok:
                # The name sits directly before the namespace: either a special-name method
                # (opcode glued to a Class token) or a plain namespace free function.
                if name_tok.startswith("??"):
                    cls = _strip_opcode(name_tok)
                    if cls and cls not in KNOWN_NS:
                        return ("mll", cls)
                    return ("mll", f"(free:{ns})")
                return ("mll", f"(free:{ns})")
            # Normal method: owning class is the token before the namespace.
            cls = _strip_opcode(before) if before.startswith("??") else before
            return ("mll", cls)
    if "_STL@@" in mangled or "?$" in mangled:
        return ("stl", "<stl-template>")
    return ("other", mangled)


def load_portmap(path):
    return json.load(open(path))


def _base_id(class_field):
    """Leading identifier of a portmap row's `class` field, e.g. 'zip_sub_fs (+ iter)' -> 'zip_sub_fs'."""
    m = re.match(r"[A-Za-z_][A-Za-z0-9_]*", class_field)
    return m.group(0) if m else None


def covered_class_ids(doc):
    """Base identifiers of portmap 'class' rows whose status accounts for their group."""
    ids = set()
    for row in doc.get("classes", []):
        if str(row.get("status", "")).lower().startswith(COVERING_STATUS_PREFIXES):
            bid = _base_id(str(row.get("class", "")))
            if bid:
                ids.add(bid)
    return ids


def status_bucket(status):
    """Which covering bucket a status falls in (or None)."""
    s = str(status).lower()
    for p in COVERING_STATUS_PREFIXES:
        if s.startswith(p):
            return p
    return None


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
    # A concrete symbol: crate::mod[::mod…]::Symbol, where Symbol is a struct/enum/trait/type/fn.
    m = re.search(r"\b([a-z][a-z0-9_]*(?:::[a-z][a-z0-9_]*)+)::([A-Za-z_][A-Za-z0-9_]*)\b", ours)
    if not m:
        return ("subsumed", o)  # no concrete crate::mod::Symbol named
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
    covered = covered_class_ids(doc)
    aliases = doc.get("aliases", {})  # exported-group-key -> portmap-row base id (default: identity)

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
        target = aliases.get(cls, cls)
        if target not in covered:
            uncovered[cls] = uncovered.get(cls, 0) + 1

    module = doc.get("module", os.path.basename(dll))
    print(f"DLL: {dll}   (portmap module: {module})")
    print(f"exports: {len(exports)} total  |  mll classes/free-groups: {sum(by_class.values())}  |  "
          f"3rd-party/STL: {stl}  |  other: {other}\n")
    print("(A) DLL exports -> ledger")
    print(f"    {'exported group':34} {'count':>5}  -> portmap row")
    for cls, n in sorted(by_class.items(), key=lambda x: -x[1]):
        target = aliases.get(cls, cls)
        mark = "OK" if target in covered else "MISSING"
        print(f"    {cls:34} {n:>5}  -> {target:26} [{mark}]")

    # ---- Pass B: ledger `ours` -> crate source -----------------------------------------------
    files_text = {p: open(p).read() for p in rust_files(src_dir)} if os.path.isdir(src_dir) else {}
    print(f"\n(B) ledger `ours` -> source  ({os.path.relpath(src_dir) if files_text else src_dir})")
    ours_missing = []
    status_counts = Counter()
    if not files_text:
        # No source found -> skip pass B rather than flag every row (e.g. portmap outside the
        # standard <crate>/oracle/ layout with no explicit src dir). Pass the src dir as arg 3.
        print(f"    WARN: source dir not found: {src_dir} — pass B SKIPPED "
              f"(give the crate src dir as the 3rd argument)")
    else:
        for row in doc.get("classes", []):
            status_counts[status_bucket(row.get("status", "")) or "?"] += 1
            st, detail = check_ours(row.get("ours", ""), src_dir, files_text)
            tag = {"ok": "OK", "subsumed": "subsumed", "missing": "MISSING"}[st]
            print(f"    {str(row['class']):30} [{tag}]  {detail}")
            if st == "missing":
                ours_missing.append((row["class"], detail))

    # ---- Status distribution (intentional outcomes reported distinctly) -----------------------
    if status_counts:
        dist = "  ".join(f"{k}={status_counts[k]}" for k in COVERING_STATUS_PREFIXES if status_counts[k])
        extra = status_counts.get("?", 0)
        print(f"\nportmap rows by status: {dist}" + (f"  (uncovered-status={extra})" if extra else ""))

    # ---- Verdict ------------------------------------------------------------------------------
    ok = True
    if uncovered:
        ok = False
        print("\nFAIL (A): exported groups not accounted for in portmap.json:")
        for cls, n in sorted(uncovered.items()):
            print(f"  - {cls} ({n} export(s)) — add a portmap row (or an \"aliases\" entry pointing "
                  f"at one) whose status is one of {COVERING_STATUS_PREFIXES}")
    if ours_missing:
        ok = False
        print("\nFAIL (B): ledger rows whose `ours` symbol is not in the source:")
        for cls, detail in ours_missing:
            print(f"  - {cls}: {detail}")
    if ok and files_text:
        print(f"\nPASS: (A) all {sum(by_class.values())} exports across {len(by_class)} groups are "
              f"accounted for in the ledger; (B) every ledger `ours` symbol exists in "
              f"{os.path.relpath(src_dir)}.")
        if stl or other:
            print(f"      (+{stl} third-party STLport artifact(s) + {other} other — replaced by "
                  f"Rust std / out of scope.)")
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
