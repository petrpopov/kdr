#!/usr/bin/env python3
"""Task-4 feasibility spike: can Frida CALL a function inside the live original
Options.exe? Spawns (or attaches to) the target, injects frida_call.js, drives
`defaultsSave` (DefaultConfig() + save(0)), and reads the produced system.cfg.

This is a per-ENVIRONMENT probe — run it once per candidate environment (wine on Mac,
the Parallels "Windows 11" guest, ...). It prints a JSON summary and, with --md, writes
a SPIKE-RESULT.md fragment. The controller consolidates the fragments into the final
oracle/SPIKE-RESULT.md go/no-go.

Usage:
  # spawn a local Options.exe (real Windows / guest / — anywhere frida can instrument the PE):
  python spike.py --env "parallels-win11" --exe "Z:\\...\\Options.exe" --cwd "C:\\spike"
  # attach to an already-running process:
  python spike.py --env wine-mac --attach Options.exe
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


def run_probe(args):
    """Return a result dict; never raises (captures errors as strings)."""
    result = {
        "env": args.env,
        "ok": False,
        "stage": "start",
        "base": None,
        "saved_path": None,
        "cfg_head": None,
        "error": None,
        "frida_version": None,
    }
    try:
        import frida
    except Exception as e:  # frida not installed in THIS environment
        result["stage"] = "import-frida"
        result["error"] = f"frida import failed: {e!r}"
        return result
    result["frida_version"] = frida.__version__

    try:
        map_json = MAP_PATH.read_text()
    except Exception as e:
        # In the guest, the repo may be at a different path; allow --map override.
        if args.map:
            map_json = pathlib.Path(args.map).read_text()
        else:
            result["stage"] = "read-map"
            result["error"] = f"cannot read map {MAP_PATH}: {e!r} (pass --map)"
            return result
    agent_src = (pathlib.Path(args.agent).read_text() if args.agent
                 else AGENT_PATH.read_text())

    try:
        if args.host:
            dev = frida.get_device_manager().add_remote_device(args.host)
        else:
            dev = frida.get_local_device()
    except Exception as e:
        result["stage"] = "get-device"
        result["error"] = f"cannot open device (host={args.host}): {e!r}"
        return result
    pid = None
    spawned = False
    session = None
    try:
        result["stage"] = "spawn/attach"
        if args.exe:
            kwargs = {}
            if args.cwd:
                kwargs["cwd"] = args.cwd
            pid = dev.spawn([args.exe], **kwargs)
            spawned = True
            session = dev.attach(pid)
        elif args.attach:
            target = int(args.attach) if args.attach.isdigit() else args.attach
            session = dev.attach(target)
        else:
            result["error"] = "need --exe or --attach"
            return result

        result["stage"] = "create-script"
        script = session.create_script(agent_src)
        logs = []
        script.on("message", lambda m, d: logs.append(m))
        script.load()

        result["stage"] = "init"
        info = script.exports_sync.init(map_json)
        result["base"] = info.get("base")

        if spawned:
            dev.resume(pid)
            time.sleep(args.settle)

        result["stage"] = "defaultsSave"
        r = script.exports_sync.defaults_save()
        result["saved_path"] = r.get("savedPath")

        # Prefer the cfg content the agent read IN-TARGET (works across the remote
        # filesystem boundary); fall back to reading the local fs (local-device case).
        result["stage"] = "read-cfg"
        cfg_text = r.get("content")
        if cfg_text is None:
            candidates = []
            if r.get("savedPath"):
                candidates.append(r["savedPath"])
            if args.cwd:
                candidates.append(str(pathlib.Path(args.cwd) / "system.cfg"))
            if args.exe:
                candidates.append(str(pathlib.Path(args.exe).parent / "system.cfg"))
            for c in candidates:
                try:
                    cfg_text = pathlib.Path(c).read_text(errors="replace")
                    result["saved_path"] = c
                    break
                except Exception:
                    continue
        if cfg_text is not None:
            result["cfg_head"] = "\n".join(cfg_text.splitlines()[:8])
            result["cfg_full"] = cfg_text
            result["ok"] = ("system.video.width" in cfg_text)
        else:
            result["error"] = ("call returned but no cfg file found in "
                               + repr(candidates))
        result["script_logs"] = logs[:20]
    except Exception as e:
        result["error"] = f"{type(e).__name__}: {e}"
    finally:
        try:
            if session:
                session.detach()
            if spawned and pid is not None:
                dev.kill(pid)
        except Exception:
            pass
    return result


def main():
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--env", required=True, help="label for this environment")
    ap.add_argument("--host", help="frida-server host:port for a REMOTE device "
                    "(e.g. a guest running frida-server); omit for the local device")
    ap.add_argument("--exe", help="path to Options.exe to spawn")
    ap.add_argument("--attach", help="pid or process name to attach to")
    ap.add_argument("--cwd", help="working dir to spawn in (where save writes system.cfg)")
    ap.add_argument("--settle", type=float, default=0.8,
                    help="seconds to wait after resume before calling (default 0.8)")
    ap.add_argument("--map", help="override path to Options.json")
    ap.add_argument("--agent", help="override path to frida_call.js")
    ap.add_argument("--md", help="write a SPIKE-RESULT.md fragment to this path")
    args = ap.parse_args()

    res = run_probe(args)
    print(json.dumps(res, indent=2, ensure_ascii=False))

    if args.md:
        verdict = "GO" if res["ok"] else "NO-GO/BLOCKED"
        lines = [
            f"## Environment: {res['env']} — {verdict}",
            "",
            f"- frida: {res.get('frida_version')}",
            f"- reached stage: `{res['stage']}`",
            f"- module base: {res.get('base')}",
            f"- saved cfg path: {res.get('saved_path')}",
        ]
        if res.get("error"):
            lines.append(f"- error: `{res['error']}`")
        if res.get("cfg_head"):
            lines += ["", "Captured default cfg (head):", "```", res["cfg_head"], "```"]
        pathlib.Path(args.md).write_text("\n".join(lines) + "\n")

    return 0 if res["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
