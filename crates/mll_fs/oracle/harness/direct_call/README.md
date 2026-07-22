# Direct-call oracle (Plan 4)

Drives the **original** `mll_fs.dll` under **wine on macOS** (no VM) to capture ground-truth
outputs for behaviors with no static ground truth — currently **fs_path normalization**, which
confirms the recon's rules (lowercase, `\`→`/`, strip leading/trailing `/`, `//` kept, `.`/`..`
literal). It is a throwaway test tool exercising the *original* (STLport/MSVC) binary — NOT part
of the Rust port.

- `harness.c` — mingw-built exe: `LoadLibrary("mll_fs.dll")` + call `fs_path(const char*)`
  (thiscall) and read the normalized string from the object (STLport `basic_string` `[begin][end]`
  at offset 0). Prints `{"input":"...","norm":"..."}`.
- `build.sh [outdir]` — build + stage a wine dir with the original DLL + deps (stlport/boost_regex/
  zlib). Needs the game at `$KDR_GAME_DIR` (default T7).
- `capture.sh [rundir]` — run the harness over a fixed input corpus → goldens (stdout).

## Regenerate goldens
```bash
O=crates/mll_fs/oracle/harness/direct_call
bash $O/build.sh /tmp/dcall
bash $O/capture.sh /tmp/dcall > crates/mll_fs/tests/golden/fs_path/norm.jsonl
```
The committed goldens are replayed on every build by `tests/direct_call_replay.rs` (pure Rust,
no wine) — our `FsPath` must match the original DLL. Extending the harness to `mask_regex` /
iteration order requires constructing STLport `basic_string` inputs (heavier) — a future addition;
those behaviors are already covered by recon-grounded + central-directory-order tests.
