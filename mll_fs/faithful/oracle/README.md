# Differential Oracle — mll_fs (module-local)

Verify **this module's** Track-A reconstruction (`mll_fs/faithful/`) by comparing its output
against the original — with captured evidence, run in every native build (no VM, no Frida).
Generic method: `../../../docs/00-canonical-module-flow.md`. Each module owns its oracle.

Unlike Options (an exe, Frida transport), `mll_fs` is a **DLL** and has **byte-exact ground
truth** (`Data_unpacked/`), so it uses **two independent oracles**:

```
  [oracle 1]  BYTE-EXACT      our PakReader reads a real .pak entry
              vs Data_unpacked -> byte-compare to Data_unpacked/<entry>   (primary; no DLL at all)
                                  tests/data_unpacked_oracle_test

  [oracle 2]  direct-call     harness LoadLibrary's the ORIGINAL mll_fs.dll under wine,
              vs original DLL  calls exports on fuzzed inputs -> goldens -> native replay
                                  (behavioral edges: fs_path / mask / iteration / not-found)
```

Oracle 1 already fully pins the **read path** (decrypt + inflate + CRC) — 203/203 entries of
`kdr_scripts.pak` are byte-identical. Oracle 2 exists only for behaviors with no static ground
truth, and its rules are already recovered statically in `../recon/RECON.md`.

## Three stages (shared framework)

```
[1] map      idalib -> oracle/map/mll_fs.json   (RVAs + calling conv + ABI caveats)   committed, rare
[2] capture  drive the ORIGINAL -> goldens
             (oracle 1: extract paks -> Data_unpacked/, already done;
              oracle 2: direct-call harness under wine -> tests/golden/mll_fs/**)      offline, rare
[3] replay   native CTest runs OUR code, diffs vs ground truth                         every build
```

### Stage 1 — map (`oracle/map/mll_fs.json`)
Emitted by `tools/ida_dump.py` MAP_EMIT (see the command below). Records each read-path export's
RVA, calling convention, and an ABI **caveat** (these are thiscall C++ methods taking STLport
`basic_string`/`fs_path` — the caveat states the true arg shape where the decompiler's inference
is coarse, e.g. `r_open_file` is really `thiscall(this, const fs_path*, bool)` with an RVO return
pointer, shown as stdcall by Hex-Rays). Validate against `../recon/RECON.md`.

```bash
# (from repo root) remap — only if addresses change. .venv-ida + tools/ are shared at the root.
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/mll_fs.dll" /tmp/mll_fs.dll
TARGET=/tmp/mll_fs.dll MAP_OUT=mll_fs/faithful/oracle/map/mll_fs.json MAP_BINARY=mll_fs.dll \
  MAP_TARGETS='zip_ctor=0x1000F3F0,r_open_file=0x1000FF30,file_exists=0x1000FC70,file_size=0x1000FCF0,is_dir=0x1000FD80,new_iterator=0x1000FEB0,fs_path_cstr=0x100049C0,fs_path_analyze=0x10004F10,mask_ctor=0x10008020,mask_is_valid=0x10008F30,system_instance=0x1000A820,system_make=0x1000A830' \
  MAP_NOTES='...' .venv-ida/bin/python tools/ida_dump.py
```
(`config: "arg0-pointer"` in the JSON is an Options-era field the emitter always writes; for a DLL
map it is not meaningful — ignore it.)

### Stage 2 — capture
- **Oracle 1** needs no capture step: `Data_unpacked/` *is* the golden set (the paks extracted
  verbatim with the known password). Regenerate with `unzip -P <pw> Data/*.pak -d Data_unpacked/`.
- **Oracle 2** (`harness/direct_call/`, **not yet built** — see faithful README "Not yet
  faithful"): a mingw-built Windows exe `LoadLibrary`s the original `mll_fs.dll` (+ its deps
  `stlport.dll`, `boost_regex.dll`, `zlib.dll`, `msvcr110`), calls the mapped exports (thiscall;
  prefer the `fs_path(const char*)` entry to avoid building STLport strings), and dumps outputs as
  JSON — run under **wine on the Mac** (no VM). Fuzz inputs (paths/masks/entry names/edge cases),
  `diff -r` two capture runs (wine is flaky), commit one golden per case under
  `tests/golden/mll_fs/`.

### Stage 3 — replay
- **Oracle 1**: `tests/data_unpacked_oracle_test` (runs every native build; skips if paks absent).
- **Oracle 2**: `tests/oracle_replay_test` (to be added with the harness) replays each golden
  through our `FsPath`/`Mask`/`PakReader` and compares functionally; a labeled `_selftest` fixture
  proves the harness; comparator sabotage-checked.

## Capture environment
- **Daily / CI:** native replay only — **no VM, no Frida** (oracle 1 + unit tests + selftest).
- **Oracle-2 direct-call (DLLs):** a harness exe under **wine on Mac** — no VM, no Frida
  (preferred for DLLs; see the canonical flow's transport table).
- Full detail on the toolchain: `../../../docs/00-canonical-module-flow.md`.

## Status
- Stage 1 map: **done** (`map/mll_fs.json`, 12 read-path exports).
- Oracle 1 (byte-exact vs `Data_unpacked/`): **done & green** (203/203 `kdr_scripts.pak`).
- Oracle 2 (direct-call harness): **deferred** — the read path is already byte-exact verified;
  `fs_path`/`mask` edges are recovered statically in `../recon/RECON.md`. Build it when those
  edges need runtime confirmation (open questions listed at the end of RECON.md).
