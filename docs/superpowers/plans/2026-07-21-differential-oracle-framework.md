# Differential-Oracle Framework (function-level, Frida) — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a general differential-oracle mechanism (call the original function, diff outputs) and land its first consumer — Options config — as native, in-build replay tests validated against golden outputs captured from the original `Options.exe`.

**Architecture:** 3 stages — **map** (IDA/idalib → committed `oracle/map/Options.json`), **capture** (Frida drives the original by the map on fuzzed inputs → committed file-based goldens, offline), **replay** (native CTest compares OUR reimpl's output to the goldens, in every build, no binary/Frida). A feasibility spike (does Frida call an x86 function in an available environment?) gates the capture stage.

**Tech Stack:** IDA idalib (`.venv-ida`), Frida (Python bindings) for capture, C++17 native replay test linking `options_core`, CMake presets (`mac-native-tests`), wine / Parallels "Windows 11" / (fallback) x86 Windows runner for capture.

**Spec:** `docs/superpowers/specs/2026-07-21-differential-oracle-framework-design.md`

**Key deviation from spec:** goldens are **file-based** (raw `expected.cfg` next to a simple `input` file), not JSON — avoids a JSON parser dependency in the native replay test and keeps expected outputs human-inspectable. The `oracle/map/*.json` stays JSON (Python-side only).

**Golden layout (canonical for this plan):**
```
Options/faithful/tests/golden/Options/
  defaults/<case>/expected.cfg                 # op=defaults: original DefaultConfig()+save()
  set_save/<case>/{input.values, expected.cfg} # op=set_save: DefaultConfig()+setters(fuzzed)+save()
  load_save/<case>/{input.cfg, expected.cfg}   # op=load_save: load(input.cfg)+save()
```
`input.values` format — one assignment per line: `i <key> <int>` | `f <key> <float>` | `s <key> <string-to-eol>`.

**Honesty note (read before executing):** Tasks 4-5 depend on Frida being able to call into an x86 process in a reachable environment — an unproven capability on this ARM-Mac/ARM-Windows-emulation setup. Task 4 is a genuine spike with a go/no-go decision; it may report BLOCKED or need the user to start the Parallels VM / install Frida. Tasks 1-3 are deterministic and Frida-independent (valuable regardless of the spike outcome). Do NOT fabricate goldens — if capture can't run, the real oracle goldens stay empty and the replay test runs only its labeled self-test fixture until capture is unblocked.

---

## File Structure (end state)

```
oracle/
  README.md                       # the 3-stage flow + how to regenerate goldens
  map/Options.json                # stage 1 (committed): addresses+signatures+ABI
  harness/
    fuzz.py                       # stage-3-input generator (seeded, deterministic)
    frida_call.js                 # Frida agent: NativeFunction wrappers from the map
    spike.py                      # stage-0 feasibility probe (one call)
    capture_options.py            # stage-2 driver: fuzz -> original -> goldens
tools/
  ida_dump.py                     # extended to also emit oracle map JSON
Options/faithful/tests/
  golden/
    _selftest/…                   # synthetic fixture to test the REPLAY LOGIC (NOT an oracle)
    Options/…                     # real goldens from capture (stage 2)
  oracle_replay_test.cpp          # stage 3 (in-build, native)
  CMakeLists.txt                  # + oracle_replay target
```

Work happens on a feature branch. First: `git checkout -b feat/oracle-framework` from `main`.

---

## Task 1: IDA map — emit `oracle/map/Options.json`

**Files:**
- Modify: `tools/ida_dump.py` (add a map-emit mode)
- Create: `oracle/map/Options.json`, `oracle/.gitkeep`-not-needed
- Work on a COPY of the original exe in /tmp (never the live-DB original)

Target original binary: `/Volumes/T7/Games/ParadiseCrackedRemaster/Options.exe` (the shipped original; this is what capture will drive). Image base 0x400000.

- [ ] **Step 1: Copy the target and confirm the known addresses**

```bash
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/Options.exe" /tmp/orig_options.exe
```
The recon already identified (Options.exe): `DefaultConfig`=`sub_407C20`@0x407C20, `save`=`sub_406380`@0x406380, `load`=`sub_404B40`@0x404B40 (+`sub_404C30`), int-setter=`sub_406D90`, float-setter=`sub_406F50`, string-setter=`sub_406BC0`. Verify these exist in `/tmp/orig_options.exe` (same file the recon used).

- [ ] **Step 2: Extend `tools/ida_dump.py` with a `MAP_EMIT` mode**

Add a mode that, given a list of `(name, ea)` targets, uses Hex-Rays/IDA type info to emit, per function: `rva` (ea - image_base), decompiler-inferred prototype (`ret`, `args` with types), and the **calling convention** (`idc.get_type`/`tinfo` → `CM_CC_*` → one of `cdecl`/`stdcall`/`thiscall`/`fastcall`). Also emit the size of the `Config` object if determinable (from the type of the `this`/first arg, or the allocation site in `WinMain`/caller). Write JSON to `$MAP_OUT`.

Reference pattern (existing `ida_dump.py` already decompiles by name/address and reads xrefs). Emit shape:
```json
{
  "binary": "Options.exe",
  "image_base": "0x400000",
  "config_size_bytes": 0,            // fill from IDA if known; 0 = unknown (spike will probe)
  "functions": [
    {"name":"DefaultConfig","rva":"0x7C20","cc":"cdecl","ret":"void","args":["pointer"],"note":"sub_407C20"},
    {"name":"setInt","rva":"0x6D90","cc":"cdecl","ret":"void","args":["pointer","pointer","int"],"note":"sub_406D90"},
    {"name":"setFloat","rva":"0x6F50","cc":"cdecl","ret":"void","args":["pointer","pointer","float"],"note":"sub_406F50"},
    {"name":"setStr","rva":"0x6BC0","cc":"cdecl","ret":"void","args":["pointer","pointer","pointer"],"note":"sub_406BC0"},
    {"name":"save","rva":"0x6380","cc":"cdecl","ret":"int","args":["pointer","pointer"],"note":"sub_406380"},
    {"name":"load","rva":"0x4B40","cc":"cdecl","ret":"int","args":["pointer","pointer"],"note":"sub_404B40"}
  ]
}
```
The exact `cc`/`args` MUST come from IDA, not this sketch — correct the sketch to what IDA reports (especially thiscall vs cdecl, and whether the setters take `(Config*, key, value)` or operate on a global).

- [ ] **Step 3: Run it and produce the map**

```bash
mkdir -p oracle/map
TARGET=/tmp/orig_options.exe MAP_OUT=oracle/map/Options.json \
  MAP_TARGETS='DefaultConfig=0x407C20,setInt=0x406D90,setFloat=0x406F50,setStr=0x406BC0,save=0x406380,load=0x404B40' \
  .venv-ida/bin/python tools/ida_dump.py
cat oracle/map/Options.json
```

- [ ] **Step 4: Validate the map against known recon facts**

Sanity-check: the decompiled `DefaultConfig` at 0x407C20 must set the same defaults the recon recorded (width=1024, height=768, bpp=16, freq=85, sensitivity=1.7, etc.). Confirm the setter signatures are internally consistent (e.g. `setInt(cfg, "name", intval)`). If IDA shows the config is a global (not a passed pointer), record that in the map (`"config":"global@0xADDR"`), because it changes how the spike allocates/passes it.

- [ ] **Step 5: Commit**

```bash
git add tools/ida_dump.py oracle/map/Options.json
git commit -m "oracle(map): emit Options.json (addresses+signatures+ABI) via idalib

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 2: Golden format + native replay harness (TDD, self-test fixture)

**Files:**
- Create: `Options/faithful/tests/oracle_replay_test.cpp`, `Options/faithful/tests/golden/_selftest/**`
- Modify: `Options/faithful/tests/CMakeLists.txt`

Build the replay LOGIC and prove it with a synthetic fixture — independent of the spike/capture. The fixture is a HAND-MADE self-test of the harness, explicitly NOT an oracle (its expected.cfg is produced by OUR own Config, so it only tests the walker/diff, not correctness-vs-original).

- [ ] **Step 1: Create the self-test fixture (label it clearly)**

```bash
mkdir -p Options/faithful/tests/golden/_selftest/defaults/case0
mkdir -p Options/faithful/tests/golden/_selftest/set_save/case0
mkdir -p Options/faithful/tests/golden/_selftest/load_save/case0
```
Add `Options/faithful/tests/golden/_selftest/README.md`:
```markdown
# _selftest — HARNESS self-test, NOT an oracle
These expected.cfg files were produced by OUR OWN Config (not the original), solely to
test the replay walker/diff logic. Real oracle goldens live in ../Options/ and come from
the original binary via `oracle/harness/capture_options.py`.
```
Generate the fixture's expected outputs with a tiny throwaway program that uses `options_core` (so they match our format exactly), OR write them by hand to match `Config::save` output. For `set_save/case0`, write `input.values`:
```
i system.video.width 1280
f system.video.gamma 2.5
s game.mod selftest
```
and its `expected.cfg` = whatever `loadDefaults()+those setters+save()` yields. For `load_save/case0`, write an `input.cfg` and its `expected.cfg` = `load(input.cfg)+save()`.

- [ ] **Step 2: Write the failing replay test**

Create `Options/faithful/tests/oracle_replay_test.cpp`:
```cpp
// Differential-oracle replay: for each golden case, run OUR Config and byte-compare its
// saved output to the captured expected.cfg. Golden dir passed as argv[1].
//   <root>/defaults/<case>/expected.cfg
//   <root>/set_save/<case>/{input.values, expected.cfg}
//   <root>/load_save/<case>/{input.cfg, expected.cfg}
#include "core/config.hpp"
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <sstream>
#include <string>

namespace fs = std::filesystem;

static std::string slurp(const fs::path& p) {
    std::ifstream f(p, std::ios::binary); std::ostringstream s; s << f.rdbuf(); return s.str();
}
static std::string saveToString(const options::Config& c) {
    const std::string tmp = "replay_tmp.cfg";
    c.save(tmp);
    std::string out = slurp(tmp);
    std::error_code ec; fs::remove(tmp, ec);
    return out;
}
static void applyValues(options::Config& c, const fs::path& valuesFile) {
    std::ifstream f(valuesFile);
    std::string line;
    while (std::getline(f, line)) {
        if (line.size() < 3) continue;
        char t = line[0];
        std::istringstream ss(line.substr(2));
        std::string key; ss >> key;
        std::string rest; std::getline(ss, rest);
        if (!rest.empty() && rest[0] == ' ') rest.erase(0, 1);
        if (t == 'i') c.setInt(key.c_str(), std::stoi(rest));
        else if (t == 'f') c.setFloat(key.c_str(), std::stof(rest));
        else if (t == 's') c.setStr(key.c_str(), rest);
    }
}

int main(int argc, char** argv) {
    if (argc < 2) { std::puts("usage: oracle_replay_test <golden_root>"); return 2; }
    const fs::path root = argv[1];
    if (!fs::is_directory(root)) { std::printf("no golden dir: %s\n", argv[1]); return 2; }

    int cases = 0, fails = 0;
    auto check = [&](const std::string& op, const fs::path& dir, const std::string& got,
                     const std::string& want) {
        ++cases;
        if (got != want) {
            ++fails;
            std::printf("MISMATCH [%s] %s\n", op.c_str(), dir.string().c_str());
        }
    };

    // defaults
    for (const auto& d : fs::directory_iterator(root / "defaults")) {
        if (!d.is_directory()) continue;
        options::Config c; c.loadDefaults();
        check("defaults", d.path(), saveToString(c), slurp(d.path() / "expected.cfg"));
    }
    // set_save
    for (const auto& d : fs::directory_iterator(root / "set_save")) {
        if (!d.is_directory()) continue;
        options::Config c; c.loadDefaults();
        applyValues(c, d.path() / "input.values");
        check("set_save", d.path(), saveToString(c), slurp(d.path() / "expected.cfg"));
    }
    // load_save
    for (const auto& d : fs::directory_iterator(root / "load_save")) {
        if (!d.is_directory()) continue;
        options::Config c; c.loadDefaults();
        c.load((d.path() / "input.cfg").string());
        check("load_save", d.path(), saveToString(c), slurp(d.path() / "expected.cfg"));
    }

    std::printf("oracle replay: %d cases, %d mismatches\n", cases, fails);
    if (cases == 0) { std::puts("no cases found"); return 2; }
    return fails == 0 ? 0 : 1;
}
```
> Guard against missing subdirs: wrap each `directory_iterator` in an existence check (`if (fs::is_directory(root/"defaults"))`) so a partially-populated golden tree doesn't throw. Add that.

- [ ] **Step 3: Register two ctest entries — self-test (always) + real (present-or-skip)**

Add to `Options/faithful/tests/CMakeLists.txt`:
```cmake
add_executable(oracle_replay_test oracle_replay_test.cpp)
target_link_libraries(oracle_replay_test PRIVATE options_core)
# Harness self-test (synthetic fixture — always present):
add_test(NAME oracle_replay_selftest
         COMMAND oracle_replay_test ${CMAKE_CURRENT_SOURCE_DIR}/golden/_selftest)
# Real oracle (skips cleanly until capture populates golden/Options):
add_test(NAME oracle_replay_options
         COMMAND oracle_replay_test ${CMAKE_CURRENT_SOURCE_DIR}/golden/Options)
set_tests_properties(oracle_replay_options PROPERTIES
    SKIP_RETURN_CODE 2)   # returns 2 ("no cases found") when golden/Options is empty -> ctest marks it skipped
```
Create an empty `Options/faithful/tests/golden/Options/.gitkeep`.

- [ ] **Step 4: Build + run**

```bash
cd Options/faithful && cmake --preset mac-native-tests && cmake --build --preset mac-native-tests
ctest --preset mac-native-tests --output-on-failure
```
Expected: `oracle_replay_selftest` PASSES (all synthetic cases match), `oracle_replay_options` shows **Skipped** (empty golden dir). The other 4 tests still pass.

- [ ] **Step 5: Sabotage-check the harness**

Temporarily corrupt one `_selftest/.../expected.cfg`, rebuild, confirm `oracle_replay_selftest` FAILS with a MISMATCH line, then restore it and confirm pass. This proves the diff is load-bearing.

- [ ] **Step 6: Commit**

```bash
git add Options/faithful/tests/
git commit -m "oracle(replay): native golden-replay test + self-test fixture, wired into ctest

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 3: Fuzzer — `oracle/harness/fuzz.py`

**Files:**
- Create: `oracle/harness/fuzz.py`

Deterministic (seeded) generator of capture INPUTS (no oracle yet — just inputs the capture stage will feed to the original). Produces a work dir of cases mirroring the golden layout, minus `expected.cfg`.

- [ ] **Step 1: Write `oracle/harness/fuzz.py`**

It emits, under `--out <dir>`:
- `defaults/case0/` (empty marker — the op needs no input).
- `set_save/fuzz_NNNN/input.values` — N cases of random assignments drawn from the real schema (the 25 int / 7 float / 1 string keys from `config.cpp` `loadDefaults`), with edge values: ints {0, -1, 1, 2147483647, -2147483648, random}, floats {0.0, 1.7, negative, large, random with varied precision}, strings {"", "пример", unicode, spaces, a value containing a `"`}. **String values must be single-line (no `\n`/`\r`)** — the `input.values` format is one assignment per line (`s <key> <rest-to-eol>`), so a newline in a value would corrupt parsing in both the fuzzer output and the replay reader. Also keep ints within `[INT_MIN, INT_MAX]` (the replay uses `std::stoi`).
- `load_save/rt_NNNN/input.cfg` — N raw cfg texts: valid (`key "value"` lines in random order), plus malformed variants (missing closing quote, extra whitespace, unknown keys, duplicate keys, CRLF line endings, blank lines).

Determinism: seed the RNG from a FIXED constant (e.g. `random.Random(1337)`) so re-runs are reproducible (needed so goldens and inputs stay in sync). Take `--seed` and `--count` args (defaults: 1337, 32).

Include the key list inline (copy from `config.cpp` loadDefaults). Add a `--help`.

- [ ] **Step 2: Run it to a scratch dir and eyeball**

```bash
python3 oracle/harness/fuzz.py --out /tmp/fuzz_cases --count 8
find /tmp/fuzz_cases -type f | head; cat /tmp/fuzz_cases/set_save/fuzz_0000/input.values
```
Confirm the value files parse under the replay test's `applyValues` format (`i/f/s key value`) and the cfg texts look plausible.

- [ ] **Step 3: Commit**

```bash
git add oracle/harness/fuzz.py
git commit -m "oracle(fuzz): seeded input generator for config capture

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 4: Feasibility spike — Frida calls a function in the original (DECISION GATE)

**Files:**
- Create: `oracle/harness/frida_call.js`, `oracle/harness/spike.py`, `oracle/SPIKE-RESULT.md`

**This is a research spike, not mechanical.** Goal: prove `callOriginal` works in SOME environment by calling `DefaultConfig`+`save` on the live original `Options.exe` via Frida and reading the produced cfg. Report the working environment, or BLOCKED with findings. It may require the user to start the Parallels VM and/or install Frida — if a prerequisite is missing, report NEEDS_CONTEXT with the exact command the user should run.

- [ ] **Step 1: Write the Frida agent `oracle/harness/frida_call.js`**

Loads `oracle/map/Options.json`, resolves `Module.getBaseAddress('Options.exe')`, builds `NativeFunction`s for the mapped functions with the map's `ret`/`args`/`cc` (Frida x86 supports `abi: 'thiscall'/'stdcall'/'mscdecl'`). Exposes an RPC (`rpc.exports`) with `defaultsSave(pathUtf8)`: alloc a `Config` buffer (`Memory.alloc(config_size)`; if the map says config is a global, use that address instead), call `DefaultConfig(cfg)`, then `save(cfg, Memory.allocUtf8String(path))`. Return when done.

- [ ] **Step 2: Write the driver `oracle/harness/spike.py`**

Python + `frida`. It must: (a) ensure the original `Options.exe` is running in the target env (spawn it there, or attach), (b) load `frida_call.js`, (c) call `defaultsSave(tmp)`, (d) pull the produced cfg back, (e) print it + write `oracle/SPIKE-RESULT.md` recording: environment used, whether the call succeeded, the captured cfg (first lines), and any errors.

Try environments in order, documenting each:
1. **Parallels "Windows 11" guest** (x86 emulation): copy the original + agent into the guest, `pip install frida-tools` in the guest (or push a frida server), run `spike.py` inside the guest via `prlctl exec` (session 0 is fine for a headless call). See `docs/02-run-and-debug.md` for prlctl patterns.
2. **wine on Mac**: `frida` attaching to a wine-hosted `Options.exe` (known-flaky — try, document result).
3. **Fallback (document only, don't build now):** a native x86 Windows runner (e.g. GitHub Actions `windows-latest` is x64 and runs 32-bit procs; Frida works natively). If 1-2 fail, record this as the recommended capture env and STOP with a clear note — do not attempt to stand up CI in this task.

- [ ] **Step 3: Run the spike and record the decision**

```bash
python3 oracle/harness/spike.py 2>&1 | tee /tmp/spike.log
cat oracle/SPIKE-RESULT.md
```
Acceptance: `oracle/SPIKE-RESULT.md` states GO (with the working env + the captured default cfg, which should contain `system.video.width "1024"` etc.) or NO-GO/BLOCKED (with what failed and the recommended fallback). If GO, the captured default cfg is the first real golden — save it to `Options/faithful/tests/golden/Options/defaults/case0/expected.cfg`.

- [ ] **Step 4: Commit (whatever the outcome)**

```bash
git add oracle/harness/frida_call.js oracle/harness/spike.py oracle/SPIKE-RESULT.md \
        Options/faithful/tests/golden/Options 2>/dev/null
git commit -m "oracle(spike): Frida feasibility probe for calling original Options.exe

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

> **STOP-AND-REVIEW after Task 4.** The controller/user evaluates SPIKE-RESULT.md. If NO-GO in all local envs, Tasks 5-6 are deferred to the x86-runner path (separate follow-up); Tasks 1-3 already stand on their own. Only proceed to Task 5 if the spike is GO.

---

## Task 5: Capture driver — `oracle/harness/capture_options.py` (gated on Task 4 = GO)

**Files:**
- Create: `oracle/harness/capture_options.py`
- Populate: `Options/faithful/tests/golden/Options/**`

Generalize the spike into a batch over fuzz cases, in the spike-confirmed environment.

- [ ] **Step 1: Extend `frida_call.js` with the three ops**

Add RPC methods: `setSave(valuesJson, outPath)` — `DefaultConfig(cfg)`, then for each assignment call `setInt/setFloat/setStr(cfg, keyUtf8, val)` per type, then `save(cfg, out)`; and `loadSave(inPath, outPath)` — `load(cfg, in)` then `save(cfg, out)`. (All via the mapped NativeFunctions; reuse the cfg-alloc logic from the spike.)

- [ ] **Step 2: Write `capture_options.py`**

Reads a fuzz work dir (from `fuzz.py`), and for each case runs the matching op in the original via `frida_call.js`, pulls the produced cfg, and writes it as `expected.cfg` next to the input under `Options/faithful/tests/golden/Options/<op>/<case>/`. For `defaults`, run `defaultsSave`. Copies each case's `input.values`/`input.cfg` into the golden dir too. Deterministic order; overwrites cleanly.

- [ ] **Step 3: Generate fuzz inputs + capture goldens**

```bash
python3 oracle/harness/fuzz.py --out /tmp/fuzz_cases --count 32
python3 oracle/harness/capture_options.py --in /tmp/fuzz_cases \
        --out Options/faithful/tests/golden/Options
find Options/faithful/tests/golden/Options -name expected.cfg | wc -l   # >= 1 defaults + fuzz cases
```

- [ ] **Step 4: Commit the real goldens**

```bash
git add oracle/harness/frida_call.js oracle/harness/capture_options.py \
        Options/faithful/tests/golden/Options
git commit -m "oracle(capture): Frida-driven golden capture from original Options.exe

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 6: Integrate, validate, document (gated on Task 5)

**Files:**
- Create: `oracle/README.md`
- Modify: (maybe) `Options/faithful/README.md` (link the oracle)

- [ ] **Step 1: Run the real oracle replay**

```bash
cd Options/faithful && cmake --preset mac-native-tests && cmake --build --preset mac-native-tests
ctest --preset mac-native-tests --output-on-failure
```
Now `oracle_replay_options` runs against real goldens. Expected: PASS. **If it MISMATCHES**, that's a real finding — for each mismatch decide: (a) a genuine bug in OUR `config` (fix `core/config.cpp`, re-run) or (b) an intentional divergence (record it in a divergence registry: a `KNOWN_DIVERGENCES.md` under `tests/golden/Options/` listing the case + why + expected new behavior, and adjust the test to allow that specific case). Do NOT silence a mismatch by editing goldens.

- [ ] **Step 2: Validate the goldens aren't garbage**

Confirm `golden/Options/defaults/case0/expected.cfg` contains the known defaults (`system.video.width "1024"`, `system.video.height "768"`, `system.sound.type` etc. per the recon). This cross-checks that the map's ABI was correct (else the captured defaults would be wrong). Note the result in `oracle/README.md`.

- [ ] **Step 3: Write `oracle/README.md`**

Document: the 3-stage flow; how to regenerate the map (Task 1 command), how to re-capture goldens (fuzz.py + capture_options.py in the spike-confirmed env), that replay runs in every `mac-native-tests` build with no binary/Frida, the divergence-registry convention, and a pointer to the spec. State the capture environment that worked (from SPIKE-RESULT.md).

- [ ] **Step 4: Full verification + commit + push**

```bash
cd Options/faithful && ctest --preset mac-native-tests --output-on-failure   # all green (selftest + real oracle + prior 4)
cd ../.. && git add oracle/README.md Options/faithful/README.md
git commit -m "oracle(docs): README + validated Options config oracle live in-build

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
git push -u origin feat/oracle-framework
```

---

## Out of scope (separate future plans)
- **direct-call transport + `mll_fs` pilot** (DLL export oracle, cross-checked vs `Data_unpacked/`).
- Applying the framework to the launcher (`StartUp.exe`) and `kdgame.exe` internals.
- Coverage-guided / larger-scale fuzzing; CI wiring of the capture stage on an x86 runner.
- Frida-read of in-memory STL structures (avoided here by driving the original's own functions + file output).
