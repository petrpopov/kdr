#!/usr/bin/env python3
"""Task-5 capture driver: batch the spike over fuzz cases in the spike-confirmed
environment. Spawns ONE original Options.exe (reused across cases), and for each fuzz
case drives the matching op via frida_call.js, reads the produced system.cfg IN-guest,
and writes it as `expected.cfg` next to a copy of the input under the golden tree.

Ops captured: `defaults`, `set_save`. The `load_save` op is DEFERRED — the map's `load`
(sub_404B40) is a low-level file-slurp thiscall, NOT the confirmed config-map parser (see
oracle/map/Options.json `caveat`), so driving it would produce meaningless goldens. It is
skipped with a recorded reason until the real config-load entry point is identified.

Usage (in the spike-confirmed remote-guest environment):
  python capture_options.py --in /tmp/fuzz_cases \
      --out Options/faithful/tests/golden/Options \
      --host 10.211.55.7:27042 --exe "C:\\spike\\Options.exe" --cwd "C:\\spike"
"""
import argparse
import json
import pathlib
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
ORACLE_DIR = HERE.parent  # oracle/harness -> oracle (module-local: Options/faithful/oracle)
MAP_PATH = ORACLE_DIR / "map" / "Options.json"
AGENT_PATH = HERE / "frida_call.js"


def parse_values(text):
    """Parse an input.values file into assignments, matching oracle_replay_test.cpp's
    applyValues exactly: `<type><space><key><space><rest-to-eol>`, one leading space
    after the key removed (partition removes exactly the first space).

    The single-space separator is a LOAD-BEARING contract: fuzz.py emits exactly one space
    (`format_values_line`), applyValues uses `ss >> key` (skips leading ws) while this uses
    partition — they agree only for single-space lines. Irregular spacing would desync the
    two parsers and silently produce goldens that don't match the replay's input."""
    items = []
    for line in text.splitlines():
        if len(line) < 3:
            continue
        t = line[0]
        key, _, rest = line[2:].partition(" ")
        if t == "i":
            items.append({"type": "i", "key": key, "value": int(rest)})
        elif t == "f":
            items.append({"type": "f", "key": key, "value": float(rest)})
        elif t == "s":
            items.append({"type": "s", "key": key, "value": rest})
    return items


def write_cfg(path, content):
    """Write captured cfg verbatim (preserve the original's CRLF)."""
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "w", newline="", encoding="utf-8") as f:
        f.write(content)


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--in", dest="indir", required=True, help="fuzz work dir (from fuzz.py)")
    ap.add_argument("--out", required=True, help="golden output dir")
    ap.add_argument("--host", help="frida-server host:port (remote guest); omit for local")
    ap.add_argument("--exe", required=True, help="path to Options.exe to spawn (in target)")
    ap.add_argument("--cwd", help="working dir to spawn in")
    ap.add_argument("--settle", type=float, default=1.5,
                    help="seconds after resume before the first call (default 1.5)")
    args = ap.parse_args()

    import frida

    indir = pathlib.Path(args.indir)
    outdir = pathlib.Path(args.out)
    map_json = MAP_PATH.read_text()
    agent_src = AGENT_PATH.read_text()

    dev = (frida.get_device_manager().add_remote_device(args.host)
           if args.host else frida.get_local_device())

    kwargs = {"cwd": args.cwd} if args.cwd else {}
    pid = dev.spawn([args.exe], **kwargs)
    session = dev.attach(pid)
    script = session.create_script(agent_src)
    script.load()
    info = script.exports_sync.init(map_json)
    dev.resume(pid)
    time.sleep(args.settle)
    print(f"target up: base={info.get('base')} pid={pid}")

    captured = 0
    skipped = []

    try:
        # --- defaults ---
        ddir = indir / "defaults"
        if ddir.is_dir():
            for case in sorted(p for p in ddir.iterdir() if p.is_dir()):
                r = script.exports_sync.defaults_save()
                if not r.get("content"):
                    skipped.append(("defaults", case.name, "no cfg produced"))
                    continue
                write_cfg(outdir / "defaults" / case.name / "expected.cfg", r["content"])
                captured += 1

        # --- set_save ---
        sdir = indir / "set_save"
        if sdir.is_dir():
            for case in sorted(p for p in sdir.iterdir() if p.is_dir()):
                vfile = case / "input.values"
                if not vfile.is_file():
                    skipped.append(("set_save", case.name, "no input.values"))
                    continue
                items = parse_values(vfile.read_text(encoding="utf-8"))
                r = script.exports_sync.set_save(json.dumps(items))
                if not r.get("content"):
                    skipped.append(("set_save", case.name, "no cfg produced"))
                    continue
                dst = outdir / "set_save" / case.name
                write_cfg(dst / "expected.cfg", r["content"])
                # copy the input verbatim so the replay test drives the same assignments
                (dst / "input.values").write_bytes(vfile.read_bytes())
                captured += 1

        # --- load_save: DEFERRED (see module docstring) ---
        ldir = indir / "load_save"
        if ldir.is_dir():
            n = len([p for p in ldir.iterdir() if p.is_dir()])
            skipped.append(("load_save", f"{n} cases",
                            "DEFERRED: map 'load' (sub_404B40) is not the config parser"))
    finally:
        try:
            session.detach()
            dev.kill(pid)
        except Exception:
            pass

    print(f"captured {captured} goldens -> {outdir}")
    if skipped:
        print("skipped:")
        for op, case, why in skipped:
            print(f"  [{op}] {case}: {why}")
    return 0 if captured > 0 else 1


if __name__ == "__main__":
    sys.exit(main())
