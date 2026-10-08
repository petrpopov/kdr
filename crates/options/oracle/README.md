# Differential Oracle — Options (module-local)

Auto-verify **this module's** Track-A reconstruction (`Options/faithful/`) by **calling the
original function and diffing the output**. It answers "does our reimpl behave like the
original binary?" with captured evidence, and the check runs in **every native build** with no
binary and no Frida. This oracle belongs to `Options/faithful/`; each module has its own
(`<module>/faithful/oracle/`). The generic method is `../../../docs/00-canonical-module-flow.md`.

Spec: `../../../docs/superpowers/specs/2026-07-21-differential-oracle-framework-design.md`
Plan: `../../../docs/superpowers/plans/2026-07-21-differential-oracle-framework.md`
Spike go/no-go: `SPIKE-RESULT.md`. Paths in the commands below are relative to the **repo root**.

## Three stages

```
  [1] map        idalib reads the original -> Options/faithful/oracle/map/Options.json  (committed, rare)
       |         RVAs + calling conventions + ABI notes
       v
  [2] capture    Frida drives the original on fuzzed inputs -> goldens  (offline, rare)
       |         Options/faithful/tests/golden/Options/**/expected.cfg
       v
  [3] replay     native CTest runs OUR Config, diffs vs goldens         (every build)
                 oracle_replay_options — no binary, no Frida
```

- **Stage 1 — map** (`tools/ida_dump.py` MAP_EMIT mode). Deterministic; committed. The map
  records each function's RVA, calling convention, and an ABI note. It captured the
  load-bearing truths: config is a **global** (`DefaultConfig()` takes no args), the setters
  are `(char* key, value)`, `save` is `void(char flag)` (hardcoded output path), and the
  mapped `load` is an **unverified file-slurp**, not the config parser (see its `caveat`).
- **Stage 2 — capture** (`Options/faithful/oracle/harness/`). Fuzz inputs (`fuzz.py`) → drive
  the original via Frida (`frida_call.js` + `capture_options.py`) → one `expected.cfg` per case.
  Offline and rare; goldens are committed. See "Capture environment" below.
- **Stage 3 — replay** (`Options/faithful/tests/oracle_replay_test.cpp`). Runs in
  `mac-native-tests` on every build: for each golden it runs our `options::Config` and
  compares output. `oracle_replay_selftest` (synthetic fixture) proves the harness itself;
  `oracle_replay_options` runs the real captured goldens.

## Regenerating each stage

```bash
# (run from the repo root)
# Stage 1 — remap (only if the target/addresses change). tools/ + .venv-ida are shared (repo root):
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/Options.exe" /tmp/orig_options.exe
TARGET=/tmp/orig_options.exe MAP_OUT=Options/faithful/oracle/map/Options.json MAP_BINARY=Options.exe \
  MAP_TARGETS='DefaultConfig=0x407C20,setInt=0x406D90,setFloat=0x406F50,setStr=0x406BC0,save=0x406380,load=0x404B40' \
  MAP_NOTES='load=UNVERIFIED: low-level file-slurp thiscall(this,FILE*,const char*); NOT the config parser' \
  .venv-ida/bin/python tools/ida_dump.py

# Stage 2 — recapture goldens (needs the capture environment up, see below):
O=Options/faithful/oracle
python3 $O/harness/fuzz.py --out /tmp/fuzz_cases --count 32   # deterministic (seed 1337)
$O/.venv-frida/bin/python $O/harness/capture_options.py --in /tmp/fuzz_cases \
  --out Options/faithful/tests/golden/Options \
  --host 10.211.55.7:27042 --exe "C:\\spike\\Options.exe" --cwd "C:\\spike"

# Stage 3 — replay (every build; no binary/Frida):
cd Options/faithful && cmake --preset mac-native-tests && cmake --build --preset mac-native-tests
ctest --preset mac-native-tests --output-on-failure     # oracle_replay_options runs the goldens
```

## Capture environment (confirmed GO — see SPIKE-RESULT.md)

Frida **can** instrument the emulated x86 `Options.exe`. The working setup:

- Mac: `Options/faithful/oracle/.venv-frida` with `frida`/`frida-tools` **17.16.3** (not tracked;
  recreate with `python3 -m venv Options/faithful/oracle/.venv-frida &&
  Options/faithful/oracle/.venv-frida/bin/pip install frida frida-tools`).
- Parallels **"Windows 11"** ARM64 guest runs the **matching x86 `frida-server`**
  (`frida-server-17.16.3-windows-x86.exe`) on `0.0.0.0:27042`; Mac connects as a **remote
  device** and spawns/instruments the target there.
- Guest `C:\spike\` needs `Options.exe` + **`stlport.dll`** (from the game root — required
  dependency). `MSVCR110.dll` is already in the guest's SysWOW64.
- The Frida agent reads the produced cfg **in-guest** and returns it over RPC (no shared FS
  needed). `save()` writes to `%APPDATA%\KDRemaster\system.cfg`.

### No VM for day-to-day work — and a VM-free capture option

**The VM is only needed to (re)capture goldens, which is rare.** Stage 3 (replay) — the check
that runs on every build — uses **no VM and no Frida**: it links our `Config` and diffs against
the committed goldens. Nothing in the normal build/test/CI loop touches Parallels or Frida.

**Capture without the VM (wine on the Mac host) — works, but flaky.** The same x86
`frida-server` runs under wine on the Mac (`wine frida-server-…-windows-x86.exe -l 127.0.0.1:27042`),
Mac frida connects to `127.0.0.1:27042`, and `Options.exe` + `stlport.dll` + `msvcr110.dll` in a
wine dir capture correctly — a full run reproduced the committed goldens **byte-for-byte**.
BUT frida-on-wine is **intermittent**: some batches abort at spawn, and individual setter calls
occasionally drop (a captured value silently falls back to its default). So wine is fine for a
quick VM-free capture **if you verify it** (capture twice and `diff -r` the runs, or diff against a
known-good set); for an *authoritative* capture prefer the Parallels guest (rock-solid,
deterministic) or a native x86 Windows CI runner. The Parallels guest is therefore the
**reference** capture env, not a hard runtime dependency.

## Scope & conventions

- **Ops captured:** `defaults`, `set_save`. **`load_save` is deferred** — the mapped `load`
  is not the config-map parser; capturing it would produce meaningless goldens. It resumes
  once the real config-load entry point is identified.
- **Goldens are CRLF** (the original's text-mode `save`); committed verbatim via
  `tests/golden/Options/.gitattributes` (`*.cfg -text`). The replay normalizes `\r`.
- **Never fabricate goldens.** Every `expected.cfg` under `golden/Options/` comes from the
  original binary. The synthetic `golden/_selftest/` fixtures are labeled as harness
  self-tests, NOT oracles.
- **Divergences** that are understood non-bugs are recorded in
  `tests/golden/Options/KNOWN_DIVERGENCES.md` (currently: platform-libc `%f` rounding on
  float32 boundary values — the stored value is identical, only the last decimal differs).
  The replay tolerates only same-float32 lines; genuine value differences still fail.

## Validation

`golden/Options/defaults/case0/expected.cfg` (captured from the original) is **byte-identical
to our reconstruction's output** (`system.video.width "1024"`, `system.input.sensitivity
"1.700000"`, etc.), which cross-checks that the map's ABI is correct — a wrong calling
convention would have produced garbage defaults. `oracle_replay_options` is green on all 33
goldens (30 byte-exact + 3 float-format-tolerated).
