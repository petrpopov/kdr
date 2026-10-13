# Direct-call oracle

Drives the **original** `mll_fs.dll` (+ its `stlport.dll` / `boost_regex.dll` / `zlib.dll`
dependencies) under **wine on macOS** (no VM) to capture ground-truth outputs for behaviors with no
static ground truth, then a pure-Rust replay (`tests/direct_call_replay.rs`) checks our port against
the committed goldens on every build. The harness is a throwaway test tool exercising the *original*
(STLport/MSVC) binary — NOT part of the Rust port.

## What it drives

Functions are resolved by **module base + IDA RVA** (`FS_FN` / `STL_FN` in `harness.c`), so no
export-by-name is needed. The harness constructs STLport `basic_string` arguments (ctor @
`stlport.dll` RVA `0x6F40` with a dummy stateless allocator; `c_str` @ `0x8DD0`; dtor @ `0x7780`),
which lets it call the original's **object methods**, not just the `const char*` `fs_path` ctor.

| Subcommand | Original method(s) | Golden | Replay test |
|---|---|---|---|
| `fspath <raw>` | `fs_path(const char*)` @ `0x49C0` | `tests/golden/fs_path/norm.jsonl` | `fs_path_matches_original_dll` |
| `mask <mask> <name>` | `mask_regex` ctor @ `0x8020`, `is_valid` @ `0x8F30` | `tests/golden/mask/match.jsonl` | `mask_matches_original_dll` |
| `zip <pak> <pw> <path>` | `zip_sub_fs` ctor @ `0xF3F0`, exists/size/is_dir/date @ `0xFC70`/`0xFCF0`/`0xFD80`/`0xFA10` | `tests/golden/zip/meta.jsonl` | `zip_metadata_matches_original_dll` (env-gated on the pak) |
| `hdd <root> <path>` | `hdd_sub_fs` ctor @ `0x57A0`, exists/size/is_dir/date @ `0x5EB0`/`0x5F20`/`0x5FA0`/`0x5DA0` | `tests/golden/hdd/meta.jsonl` | `hdd_metadata_matches_original_dll` (hermetic) |
| `strtest <s>` | STLport `basic_string` round-trip (smoke) | — | — |

The harness installs `SetUnhandledExceptionFilter` + `SetErrorMode` so the original's C++/boost
exceptions on degenerate inputs (e.g. an empty or `(`/`)` mask) are reported as
`{"error":"exception"}` instead of popping a wine crash dialog and aborting a capture.

## Regenerate goldens

```bash
O=crates/mll_fs/oracle/harness/direct_call
bash $O/build.sh /tmp/dcall                 # mingw-build harness.exe + stage original DLLs
bash $O/capture.sh      /tmp/dcall > crates/mll_fs/tests/golden/fs_path/norm.jsonl
bash $O/capture_mask.sh /tmp/dcall > crates/mll_fs/tests/golden/mask/match.jsonl
bash $O/capture_zip.sh  /tmp/dcall > crates/mll_fs/tests/golden/zip/meta.jsonl   # stages the pak
bash $O/capture_hdd.sh  /tmp/dcall > crates/mll_fs/tests/golden/hdd/meta.jsonl   # stages a tree
```
Env: `KDR_GAME_DIR` (required; from the environment or `../.cargo/config.toml` via `tools/kdr_env.py`), `KDR_PAK_PASSWORD` (default: the remaster line of the private `kdr-recon/PASSWORDS.md`), `WINE`. wine is flaky — each capture script is
deterministic; capture twice and `diff` before committing (goldens are committed as LF). For a clean
`zip` date capture, restart `wineserver` and use a fixed-offset (no-DST) host.

## Confirmed vs deferred

- **Confirmed value-for-value against the original:** `fs_path` normalization; `mask_regex`
  matching (class/escaping/case-sensitivity); `zip_sub_fs` and `hdd_sub_fs` `exists`/`size`/`is_dir`;
  the `date()` encoding (see `oracle/KNOWN_DIVERGENCES.md` — zip is host-local time, hdd is exact
  unix mtime).
- **Deferred (honest):** driving `new_iterator` + `sub_fs_iter` to confirm iteration order from the
  original (auto_ptr RVO + undiscovered iterator vtable slots + `file_id` ABI). Iteration order stays
  covered by the decompiled `new_iterator` (central-directory order) and the central-directory-order
  ground truth. No fabricated iteration golden.
