# vis_mesh — non-verifying wine load-spike (de-risks the deferred oracle transport)

**Optional. NON-VERIFYING. Gates nothing.** This spike diffs NO trace output — there is no `MASCEV04`
mesh to trace (see `../../DEFERRED-ORACLE.md`). It only proves the FUTURE differential oracle's
transport is viable: that the ORIGINAL `vis_mesh.dll` + its dependency DLLs `LoadLibrary` under wine
(the DLL direct-call transport per `docs/00-canonical-module-flow.md` — **no Frida**) and one trivial
exported getter (`Vis::MeshMgr::instance`) is callable without a crash.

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
(default `/Volumes/T7/Games/ParadiseCrackedRemaster`) into the run dir. `load_spike.exe` and the copied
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
`vis_mesh` dependency chain. When the `kdgame` port produces a `MASCEV04` mesh (its `SKN2 → MASCEV04`
converter), the deferred differential oracle (`../../DEFERRED-ORACLE.md`) can reuse exactly this
transport to `embedMesh` + `traceRay` on the original DLL and diff against our Rust port. This spike
verified NOTHING about trace outputs — that remains deferred until a real mesh exists.
