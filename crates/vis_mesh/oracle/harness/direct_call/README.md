# vis_mesh — the wine direct-call oracle harness

Two programs live here, both built by `build.sh` and run under wine against the ORIGINAL DLLs (the
DLL direct-call transport per `docs/archive/00-canonical-module-flow.md` — **no Frida**):

| file | verifies? | what it does |
|---|---|---|
| `trace_oracle.c` | **YES — this is the oracle** | loads a `MASCEV04` mesh into the original `vis_mesh.dll`, poses it, and prints `traceRay` distances for a ray list |
| `load_spike.c` | no | the original transport spike: proves the 6 DLLs load and one exported getter is callable |
| `run_oracle.sh` | — | the end-to-end runner: extract → rewrite → generate rays → trace on both sides → diff → sabotage-check |
| `diff_trace.py` | — | the differ (hit/miss exact, distances within `DIST_EPS`), with `--sabotage` |

**Start at `../../DEFERRED-ORACLE.md`** — it holds the status, the ABI facts, the transport blocker
(`MlResourceMgr` must be constructed first) and the measured results. Quick run:

```bash
./run_oracle.sh                      # h_house.mllev, 8 meshes, 200 rays each -- GREEN
./run_oracle.sh /path/map.mllev 20 500
./run_oracle.sh "$KDR_GAME_DIR/Data_unpacked/kdr_maps/Maps/h_house.mllev" 104 200   # full, GREEN
```

Both the default run and the full 104-mesh run pass with **no allow-list and no known-divergence
exceptions**: every mesh in `h_house` converges on both the shipped bytes and the bytes our writer
produces. If either goes red, something regressed — there is no "expected failure" to squint past.

## The runner fails when it has nothing to say

Three ways this harness could report success without comparing anything, all closed:

* **zero meshes diffed.** The runner counts the mesh/variant pairs it actually diffed and fails at
  zero, printing the count either way. It used to write `|| continue` after every step and only ever
  set `fail=1` from a real diff mismatch, so `./run_oracle.sh /tmp/does_not_exist.mllev` printed
  `ORACLE OK` and exited 0 — nothing ran, so nothing could fail.
* **a broken step skipped.** `extract` / `rewrite` / `rays` / `trace` failing is now a failure for
  that mesh, named in the output, not a silent skip.
* **a comparison that always agrees.** The sabotage check (a 0.5-unit shift of the port's hit
  distances) must make the diff FAIL on every mesh, or the runner reports the comparison as fake.

## `DIST_EPS`, and what the ray classes are for

`DIST_EPS = 1e-4` is a measurement: the worst `|Δdistance|` over the whole `h_house` corpus
(104 meshes × 200 rays × 2 byte variants) is `2.27e-5`, so the tolerance sits ~4× above it. It was
`1e-3` — ~44× the worst case, and loose enough that a "scale ×1.001" sabotage of the model slipped
through on most hits (28–90 caught out of 122–146 per mesh).

The five ray classes and the mutations that prove each earns its 20% of the budget are documented on
`generate_rays` in `../../../examples/oracle_trace.rs`. Two results worth having here:

* the **triangle-targeted** class (perpendicular onto a named triangle's interior, from either side)
  hits on **4160 of 4160** rays; the "behind the origin" class it replaced hit **0 of 4160** and
  could not observe the bug it was named for;
* adding back-face culling to `ray_vs_triangle` reddens **12 of 12** diffed pairs, and deleting its
  `t < 0` guard reddens 8 — both caught by the triangle-targeted and point-blank classes.

---

## The original load-spike (kept for the record)

**Optional. NON-VERIFYING. Gates nothing.** This spike diffs NO trace output. It only proved the
differential oracle's transport is viable: that the ORIGINAL `vis_mesh.dll` + its dependency DLLs
`LoadLibrary` under wine and one trivial exported getter (`Vis::MeshMgr::instance`) is callable
without a crash. (Its header text below still says the oracle is blocked for lack of a mesh — that
premise was retired in M4; see `../../DEFERRED-ORACLE.md` §1.)

## What it does

`load_spike.c` loads the dependency DLLs leaf-first — `stlport`, `mutual`, `mll_fs`, `Storage`, `vis`,
then `vis_mesh` — `GetProcAddress`es `?instance@MeshMgr@Vis@@SAPAV12@XZ`
(`static Vis::MeshMgr* __cdecl instance(void)`), calls it, and prints `LOAD OK`. No mesh, no
`MeshState`, no `traceRay`. Each step prints its own progress line so a wine/dep/ABI failure is
diagnosable (which DLL, or the getter). `mll_fs.dll` pulls in `boost_regex.dll` + `zlib.dll`
transitively, so `build.sh` stages those too; `MSVCR110` is satisfied by wine's builtin.

## Build + run

```bash
./build.sh                                            # i686-w64-mingw32-gcc -> load_spike.exe; stages DLLs
wine /tmp/vis_mesh_dcall/load_spike.exe /tmp/vis_mesh_dcall
```

`build.sh` copies the original DLLs from `$KDR_GAME_DIR`
(required; environment or `../.cargo/config.toml` via `tools/kdr_env.py`) into the run dir. `load_spike.exe` and the copied
`*.dll` are git-ignored (`.gitignore`).

## Result (recorded 2026-07-24)

**PASS — the transport is viable.** On an Apple M3 Max under **wine-11.0** (which runs the 32-bit x86
PE), with `i686-w64-mingw32-gcc`:

```
  loaded stlport.dll @ 7BA60000
  loaded mutual.dll @ 7B960000
  loaded mll_fs.dll @ 7B920000
  loaded Storage.dll @ 7B420000
  loaded vis.dll @ 7B3E0000
  loaded vis_mesh.dll @ 7B3A0000
  resolved MeshMgr::instance @ 7B3AB2D0
  MeshMgr::instance() -> 00000000
LOAD OK
```

All six DLLs loaded and the exported getter was resolved and called with **no crash**.
`MeshMgr::instance()` returned `NULL` — the process-wide singleton is not constructed until the game
wires up an `AppFront` (`??0MeshMgr@Vis@@QAE@PAVAppFront@1@@Z`); a null return here is expected and
harmless (the spike is only proving the load + call path, not exercising the manager).

**Conclusion:** the `LoadLibrary` / `GetProcAddress` direct-call transport under wine works for the full
`vis_mesh` dependency chain. This spike verified NOTHING about trace outputs.

**Follow-up (M4, 2026-08-01):** `trace_oracle.exe` now does exactly that — `embedMesh` + `traceRay` on
the original DLL, diffed against the Rust port on real shipped `MASCEV04` bytes. One extra step the
spike did not need turned out to be mandatory: a `MlResourceMgr` (from `mutual.dll`) must be
constructed before `MeshMgr`, or `embedMesh` faults on a null `this` inside
`mutual!insertResource`. See `../../DEFERRED-ORACLE.md` §2.
