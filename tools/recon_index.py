#!/usr/bin/env python3
"""Bulk one-time recon export via idalib -> a persistent, grep-friendly corpus.

THE PROBLEM THIS REPLACES: every ad-hoc recon pass (pe_recon.py / ida_dump.py)
opens a /tmp copy, runs 10-15 min of auto-analysis, decompiles a handful of
functions the agent happens to care about, and throws the database away when
the process exits. The next agent repeats all of it; two concurrent agents
build two independent databases of the SAME binary.

This script analyzes a binary ONCE, PERSISTS the IDA database next to a
cached copy of the binary (so a re-run is seconds, not minutes), and dumps
EVERYTHING a recon agent might want -- every function's decompiled pseudocode,
strings, imports/exports, a call graph, RTTI names -- to plain text/TSV in a
cache directory OUTSIDE the git repo. tools/recon_query.py then answers
questions over that corpus with NO idalib/IDA dependency, so many agents can
query it in parallel without touching IDA at all.

Usage:
  .venv-ida/bin/python tools/recon_index.py /path/to/kdgame.exe
  .venv-ida/bin/python tools/recon_index.py /path/to/kdgame.exe --rebuild
  .venv-ida/bin/python tools/recon_index.py /path/to/kdgame.exe --cache-root ~/somewhere --limit 200

SEQUENCING: before running this against a binary, check nothing else is
using IDA concurrently -- `pgrep -f idapro`, `pgrep -f ida_dump.py`,
`pgrep -f recon_index.py`. Two idalib processes writing the SAME database
will corrupt it; three concurrent IDA processes will thrash the machine.
This script does that check itself (best-effort, same-binary only) but it
cannot see jobs against OTHER binaries -- check manually first.

Output layout (grep-friendly by design -- see docs/04-recon-corpus.md):
  <cache-root>/<stem>/
    bin/<original-basename>          persistent copy of the binary; IDA's
                                      database lives right next to it
                                      (<basename>.i64 or .id0/.id1/.id2/.nam/.til
                                      -- whichever idalib chooses) so a re-run
                                      reopens instead of re-analyzing.
    meta.json                        source path, sha256, image base, bitness,
                                      counts, wall-clock time of the last export
    functions.tsv                    ea  size  segment  status  name  demangled
    strings.tsv                      ea  length  text  ref_funcs(ea:name,...)
    imports.tsv                      module  name  ea  ordinal
    exports.tsv                      name  ea  ordinal
    rtti.tsv                         classname  kind(type_descriptor|vftable)  ea
    callgraph.tsv                    caller_ea  caller_name  callee_ea  callee_name
    code/<EA8>_<name>.c              decompiled pseudocode, one function per file
    code_failed/<EA8>_<name>.txt     WHY Hex-Rays failed + raw disassembly fallback

Resumability: Phase A (the index tables above) is cheap and always
regenerated. Phase B (decompiling every function body) is the expensive part
and is resumable -- a function is skipped if its code/ or code_failed/ output
file already exists, so a crash mid-run only costs the one in-flight function.
Re-run the same command to continue; use --rebuild to start over.

Why dump raw disassembly for failed functions too: Hex-Rays cannot decompile
everything (SSE-heavy code, some hand-tuned float/vector sequences, huge
functions) and a previous pass hit exactly this on a `sinf` call site. If a
function silently had no output at all, a reader would conclude it was empty
or trivial instead of realizing the decompiler choked on it. The raw
disassembly costs little to emit and is the ground truth to fall back to.
"""
import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from kdr_env import recon_root  # noqa: E402  (KDR_RECON_DIR: окружение или ../.cargo/config.toml)

import idapro  # MUST be first

import ida_auto
import ida_funcs
import ida_hexrays
import ida_nalt
import ida_ida
import ida_segment
import ida_xref
import idautils
import idc

# Корень корпуса: `KDR_RECON_DIR` (tools/kdr_env.py), умолчания-пути машины нет.
PROGRESS_EVERY = 200

# hexrays_failure_t.code is an MERR_* constant; .str is a human message that Hex-Rays
# leaves EMPTY for some codes (seen live: MERR_BADCALL/MERR_BADSP with no .str). Map the
# code back to its symbolic name ourselves so "failed" always says something meaningful
# (e.g. "MERR_BADSP" -- bad stack pointer, the SSE/float failure mode from manual RE --
# instead of a bare "code=-5").
_MERR_NAMES = {v: n for n in dir(ida_hexrays) if n.startswith("MERR_") for v in [getattr(ida_hexrays, n)]}


def sha256_of(path):
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def sanitize(name, maxlen=100):
    name = re.sub(r"[^A-Za-z0-9_.]+", "_", name or "unnamed")
    return name[:maxlen] or "unnamed"


def check_no_other_ida_job():
    """Best-effort: warn (don't block) if another idalib/IDA process is running."""
    try:
        out = subprocess.run(
            ["pgrep", "-fl", "idapro|ida_dump.py|ida_headless_test.py|pe_recon.py|recon_index.py"],
            capture_output=True, text=True,
        ).stdout
    except Exception:
        return
    mine = os.getpid()
    lines = [l for l in out.splitlines() if l.split()[0].isdigit() and int(l.split()[0]) != mine]
    if lines:
        print("WARNING: other IDA/idalib-looking processes are running:")
        for l in lines:
            print(f"  {l}")
        print("Proceeding anyway -- make sure none of these touch the same binary.")


def func_of(ea):
    f = ida_funcs.get_func(ea)
    return f.start_ea if f else None


def demangled_of(name):
    if not name:
        return ""
    try:
        dn = idc.demangle_name(name, idc.get_inf_attr(idc.INF_SHORT_DN))
        return dn or name
    except Exception:
        return name


def write_tsv(path, rows):
    with open(path, "w", encoding="utf-8") as fh:
        for row in rows:
            fh.write("\t".join(str(c).replace("\t", " ").replace("\n", "\\n") for c in row) + "\n")


def extract_rtti(base):
    """Best-effort MSVC RTTI scan: type descriptors (??_R0) and vftables (??_7),
    matched by DEMANGLED string shape, not raw structure parsing. Cheap (one
    pass over idautils.Names()); not a substitute for a real RTTI walker, but
    gives class names + vtable addresses for free."""
    rows = []
    for ea, name in idautils.Names():
        if "??_R0" not in name and "??_7" not in name:
            continue
        dn = demangled_of(name)
        if not dn:
            continue
        m = re.match(r"^(?:class|struct)\s+(.+?)\s*`RTTI Type Descriptor'", dn)
        if m:
            rows.append((m.group(1), "type_descriptor", f"0x{ea:X}"))
            continue
        m = re.match(r"^const\s+(.+?)::`vftable'", dn)
        if m:
            rows.append((m.group(1), "vftable", f"0x{ea:X}"))
    return rows


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("target", help="path to the ORIGINAL binary (.exe/.dll)")
    ap.add_argument("--cache-root", default=None, help="default: $KDR_RECON_DIR")
    ap.add_argument("--rebuild", action="store_true", help="wipe the cached db + corpus and start over")
    ap.add_argument("--limit", type=int, default=0, help="only decompile the first N functions (testing)")
    args = ap.parse_args()

    target = os.path.abspath(args.target)
    if not os.path.isfile(target):
        print(f"no such file: {target}")
        sys.exit(2)

    stem, ext = os.path.splitext(os.path.basename(target))
    cache_dir = os.path.join(os.path.expanduser(args.cache_root or recon_root()), stem)
    bin_dir = os.path.join(cache_dir, "bin")
    code_dir = os.path.join(cache_dir, "code")
    failed_dir = os.path.join(cache_dir, "code_failed")
    meta_path = os.path.join(cache_dir, "meta.json")
    persistent_copy = os.path.join(bin_dir, os.path.basename(target))

    check_no_other_ida_job()

    src_sha = sha256_of(target)

    if args.rebuild and os.path.isdir(cache_dir):
        print(f"--rebuild: removing {cache_dir}")
        shutil.rmtree(cache_dir)

    if os.path.isfile(meta_path):
        with open(meta_path) as fh:
            old_meta = json.load(fh)
        if old_meta.get("sha256") != src_sha:
            print(f"ERROR: cached corpus at {cache_dir} was built from a DIFFERENT binary")
            print(f"  cached sha256:  {old_meta.get('sha256')}")
            print(f"  current sha256: {src_sha}")
            print("  pass --rebuild to replace it")
            sys.exit(1)

    os.makedirs(bin_dir, exist_ok=True)
    os.makedirs(code_dir, exist_ok=True)
    os.makedirs(failed_dir, exist_ok=True)

    if not os.path.isfile(persistent_copy):
        print(f"copying {target} -> {persistent_copy}")
        shutil.copy2(target, persistent_copy)

    db_existed = any(
        os.path.exists(persistent_copy + suf)
        for suf in (".i64", ".idb", ".id0")
    )
    t0 = time.time()
    print(f"opening database ({'reusing existing' if db_existed else 'FRESH ANALYSIS, this takes a while'}): {persistent_copy}")
    idapro.open_database(persistent_copy, True)
    ida_auto.auto_wait()
    ida_hexrays.init_hexrays_plugin()
    t_open = time.time() - t0
    print(f"database ready in {t_open:.1f}s")

    base = ida_nalt.get_imagebase()
    try:
        bits = 64 if ida_ida.inf_is_64bit() else (16 if ida_ida.inf_is_16bit() else 32)
    except Exception:
        bits = "?"
    funcs = sorted(idautils.Functions())
    if args.limit:
        funcs = funcs[: args.limit]

    # ---------------- Phase A: index tables (cheap, always regenerated) -----
    print(f"Phase A: index tables for {len(funcs)} functions ...")
    func_rows = []
    name_of = {}
    for ea in funcs:
        name = ida_funcs.get_func_name(ea) or f"sub_{ea:X}"
        name_of[ea] = name
        end = idc.get_func_attr(ea, idc.FUNCATTR_END)
        size = (end - ea) if end != idc.BADADDR else 0
        seg = ida_segment.get_segment_name(ea) or ""
        func_rows.append([f"0x{ea:X}", size, seg, "pending", name, demangled_of(name)])
    write_tsv(os.path.join(cache_dir, "functions.tsv"), func_rows)  # status fixed up after Phase B

    # strings + referencing functions
    str_rows = []
    for s in idautils.Strings():
        try:
            text = str(s)
        except Exception:
            continue
        refs = []
        for xr in idautils.XrefsTo(s.ea, 0):
            fe = func_of(xr.frm)
            if fe is not None:
                refs.append(f"0x{fe:X}:{name_of.get(fe, ida_funcs.get_func_name(fe) or '')}")
        str_rows.append([f"0x{s.ea:X}", len(text), text, ",".join(sorted(set(refs)))])
    write_tsv(os.path.join(cache_dir, "strings.tsv"), str_rows)

    # imports
    imp_rows = []
    n_imp = ida_nalt.get_import_module_qty()
    for i in range(n_imp):
        mod = ida_nalt.get_import_module_name(i) or f"module_{i}"
        coll = []

        def cb(ea, fn, ordv, _coll=coll):
            _coll.append((ea, fn, ordv))
            return True

        ida_nalt.enum_import_names(i, cb)
        for ea, fn, ordv in coll:
            imp_rows.append([mod, fn or "", f"0x{ea:X}", ordv or 0])
    write_tsv(os.path.join(cache_dir, "imports.tsv"), imp_rows)

    # exports (entry points) -- mostly relevant for DLL targets
    exp_rows = []
    for index, ordv, ea, name in idautils.Entries():
        exp_rows.append([name or "", f"0x{ea:X}", ordv])
    write_tsv(os.path.join(cache_dir, "exports.tsv"), exp_rows)

    # RTTI (best-effort)
    rtti_rows = extract_rtti(base)
    write_tsv(os.path.join(cache_dir, "rtti.tsv"), rtti_rows)

    # call graph
    cg_edges = set()
    for ea in funcs:
        for head in idautils.FuncItems(ea):
            for xr in idautils.XrefsFrom(head, 0):
                if xr.type in (ida_xref.fl_CN, ida_xref.fl_CF):
                    callee = func_of(xr.to)
                    if callee is not None:
                        cg_edges.add((ea, callee))
    cg_rows = [
        [f"0x{c:X}", name_of.get(c, ""), f"0x{d:X}", name_of.get(d, ida_funcs.get_func_name(d) or "")]
        for c, d in sorted(cg_edges)
    ]
    write_tsv(os.path.join(cache_dir, "callgraph.tsv"), cg_rows)
    print(f"Phase A done: {len(str_rows)} strings, {len(imp_rows)} imports, {len(exp_rows)} exports, "
          f"{len(rtti_rows)} rtti names, {len(cg_rows)} call edges")

    # ---------------- Phase B: decompile every function (resumable) --------
    print(f"Phase B: decompiling {len(funcs)} functions (resumable; skips existing output) ...")
    n_skipped = n_ok = n_failed = 0
    bytes_written = 0
    t1 = time.time()
    status_of = {}
    for i, ea in enumerate(funcs):
        name = name_of[ea]
        safe = sanitize(name)
        tag = f"{ea:08X}"
        c_path = os.path.join(code_dir, f"{tag}_{safe}.c")
        f_path = os.path.join(failed_dir, f"{tag}_{safe}.txt")

        if os.path.exists(c_path):
            n_skipped += 1
            status_of[ea] = "decompiled"
            continue
        if os.path.exists(f_path):
            n_skipped += 1
            status_of[ea] = "failed"
            continue

        hf = ida_hexrays.hexrays_failure_t()
        try:
            cf = ida_hexrays.decompile(ea, hf)
            if cf is None:
                # decompile() often signals failure by returning None + populating `hf`,
                # rather than raising -- hf.str is the REAL Hex-Rays diagnostic (e.g. the
                # "positive sp value has been found" SSE-code failure mode from manual RE).
                detail = (hf.str or "").strip()
                if not detail:
                    detail = _MERR_NAMES.get(hf.code, f"code={hf.code}")
                raise RuntimeError(f"{detail} (code={hf.code}, errea=0x{hf.errea:X})")
            text = f"// {name} @ 0x{ea:X}\n{cf}\n"
            with open(c_path, "w", encoding="utf-8") as fh:
                fh.write(text)
            bytes_written += len(text)
            n_ok += 1
            status_of[ea] = "decompiled"
        except Exception as e:  # noqa: BLE001 -- Hex-Rays throws its own exception types
            reason = f"{type(e).__name__}: {e}"
            disasm_lines = []
            f = ida_funcs.get_func(ea)
            if f:
                for head in idautils.FuncItems(ea):
                    disasm_lines.append(f"0x{head:X}  {idc.generate_disasm_line(head, 0) or ''}")
            text = (
                f"// {name} @ 0x{ea:X}\n"
                f"// DECOMPILATION FAILED: {reason}\n"
                f"// falling back to raw disassembly ({len(disasm_lines)} instructions):\n"
                + "\n".join(disasm_lines) + "\n"
            )
            with open(f_path, "w", encoding="utf-8") as fh:
                fh.write(text)
            bytes_written += len(text)
            n_failed += 1
            status_of[ea] = "failed"

        done = i + 1
        if done % PROGRESS_EVERY == 0 or done == len(funcs):
            elapsed = time.time() - t1
            rate = done / elapsed if elapsed > 0 else 0
            eta = (len(funcs) - done) / rate if rate > 0 else 0
            print(f"  {done}/{len(funcs)}  ok={n_ok} failed={n_failed} skipped={n_skipped}  "
                  f"{rate:.1f} funcs/s  eta={eta/60:.1f}min")

    # fix up functions.tsv with real status now that Phase B ran
    for row in func_rows:
        ea = int(row[0], 16)
        row[3] = status_of.get(ea, "pending")
    write_tsv(os.path.join(cache_dir, "functions.tsv"), func_rows)

    t_total = time.time() - t0
    meta = {
        "source_path": target,
        "sha256": src_sha,
        "image_base": f"0x{base:X}",
        "bitness": bits,
        "exported_at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "counts": {
            "functions": len(funcs),
            "decompiled": sum(1 for v in status_of.values() if v == "decompiled"),
            "failed": sum(1 for v in status_of.values() if v == "failed"),
            "strings": len(str_rows),
            "imports": len(imp_rows),
            "exports": len(exp_rows),
            "rtti": len(rtti_rows),
            "callgraph_edges": len(cg_rows),
        },
        "wall_clock_seconds": round(t_total, 1),
        "db_open_seconds": round(t_open, 1),
    }
    with open(meta_path, "w") as fh:
        json.dump(meta, fh, indent=2)
        fh.write("\n")

    idapro.close_database(True)  # save -- this is the whole point: next run reopens instantly

    print("=" * 70)
    print(f"functions   : {len(funcs)}")
    print(f"decompiled  : {meta['counts']['decompiled']} total (this run: {n_ok} new)")
    print(f"failed      : {meta['counts']['failed']} total (this run: {n_failed} new)")
    print(f"resumed/skipped (already had output): {n_skipped}")
    print(f"bytes written (this run): {bytes_written}")
    print(f"wall clock  : {t_total:.1f}s (db open/analysis: {t_open:.1f}s)")
    print(f"corpus      : {cache_dir}")


if __name__ == "__main__":
    main()
