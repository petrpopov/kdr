# mll_fs — Full Direct-Call Oracle (STLport-arg harness) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans. Steps use `- [ ]`.

**Goal:** Extend the working direct-call oracle harness (`crates/mll_fs/oracle/harness/direct_call/`)
to construct **STLport `basic_string` arguments**, so it can drive the object methods of the
ORIGINAL `mll_fs.dll` and capture **exact goldens** for `mask_regex`, `zip_sub_fs`, and
`hdd_sub_fs` — closing the oracle gap so the **whole observable `mll_fs` surface** (not just
`fs_path` + byte-exact reads) is confirmed value-for-value against the original binary.

**Why:** The oracle principle is exact match vs the original. `fs_path` is done (it has a
`const char*` ctor). `mask` / `date` / `file_exists` / `file_size` / iteration are **methods on
objects** whose ctors take STLport `basic_string`, which the current harness can't build — so they
are currently verified by recon-grounded / central-directory-order tests, NOT by the original.
This plan removes that limitation.

**Status going in:** `mll_fs` is fully ported and green (14 suites) on `main`. This is additive
verification, not new functionality.

---

## Proven foundation (already works — do not re-derive)
- The direct-call harness pattern WORKS: `crates/mll_fs/oracle/harness/direct_call/harness.c`,
  built with `i686-w64-mingw32-gcc`, run under **wine on Mac**
  (`WINE=/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine`, `WINEDEBUG=-all`).
  `build.sh` stages a run dir with the ORIGINAL `mll_fs.dll` + `stlport.dll` + `boost_regex.dll` +
  `zlib.dll` from the game root (`$KDR_GAME_DIR`, default `/Volumes/T7/Games/ParadiseCrackedRemaster`).
- Calling convention: `__thiscall` fn pointers in mingw gcc (this in ecx). GetProcAddress by the
  **mangled** name. DLL image base `0x10000000` (VA = base + RVA).
- Reading an STLport `basic_string` result: it is `[char* begin][char* end]` at object offset 0,
  or call `c_str()`. `fs_path`'s normalized string lives in its embedded `basic_string` at offset 0.
- 14 `fs_path` goldens exist (`tests/golden/fs_path/norm.jsonl`), replayed by
  `tests/direct_call_replay.rs`.

## The missing piece — construct an STLport `basic_string` (from `stlport.dll`)
Confirmed exports in `stlport.dll` (game root):
- **ctor `basic_string(const char*, const allocator&)`** — mangled
  `??0?$basic_string@DV?$char_traits@D@_STL@@V?$allocator@D@2@@_STL@@QAE@PBDABV?$allocator@D@1@@Z`
  @ RVA `0x6F40`. `__thiscall(void* self, const char* s, const void* alloc)`.
  `_STL::allocator<char>` is **empty/stateless** → pass a pointer to any 1-byte dummy for `alloc`.
- **`c_str()`** @ `0x8DD0` — `__thiscall(void* self) -> const char*` (to read a string result).
- **`size()`** @ `0xBF60`; **dtor** @ `0x7780` (`__thiscall(void* self)` — call to avoid leaks, or
  skip for a one-shot process).
- A `basic_string` object is small; allocate a generous zeroed buffer (e.g. 64–128 bytes) per string.

## Target method addresses (VA = `0x10000000` + RVA; all `__thiscall`)
| Method | RVA | Signature |
|---|---|---|
| `mask_regex::mask_regex(basic_string mask)` | `0x8020` | `(this, const basic_string* mask)` |
| `mask_regex::is_valid(basic_string name)` | `0x8F30` | `(this, const basic_string* name) -> bool` — **= does `name` match the mask** |
| `zip_sub_fs::zip_sub_fs(basic_string path, basic_string pw)` | `0xF3F0` | `(this, const basic_string* path, const basic_string* pw)` |
| `zip_sub_fs::file_exists(fs_path)` | `0xFC70` | `(this, const fs_path*) -> bool` |
| `zip_sub_fs::file_size(fs_path)` | `0xFCF0` | `(this, const fs_path*) -> unsigned` |
| `zip_sub_fs::is_dir(fs_path)` | `0xFD80` | `(this, const fs_path*) -> bool` |
| `zip_sub_fs::date(fs_path)` | `0xFA10` | `(this, const fs_path*) -> __int64` (edx:eax) |
| `zip_sub_fs::new_iterator(fs_path)` | `0xFEB0` | `(this, const fs_path*) -> auto_ptr<sub_fs_iter>` (RVO hidden ptr) — iteration, harder |
| `hdd_sub_fs::hdd_sub_fs(basic_string root)` | `0x57A0` | `(this, const basic_string* root)` |
| `hdd_sub_fs::file_exists/size/is_dir/date` | `0x5EB0/0x5F20/0x5FA0/0x5DA0` | as zip |
| `fs_path::fs_path(const char*)` | `0x49C0` | `(this, const char*)` — build fs_path args (PROVEN) |

Notes: `__int64` return → declare the fn ptr returning `long long` (mingw handles edx:eax).
`bool`/`unsigned` → `int`/`unsigned` return. Object buffers: allocate 256 bytes zeroed per object.

---

## Tasks

### Task 1: Branch + STLport string helper in the harness
- [ ] `git checkout -b feat/mll_fs-oracle-full main`
- [ ] In `harness.c`, add helpers: `mk_string(const char* s) -> void*` (alloc 128B, call the
      stlport ctor @0x6F40 with a dummy allocator), `str_cstr(void* bs) -> const char*` (call
      `c_str` @0x8DD0). GetProcAddress them from `stlport.dll` (already loaded as a dependency, or
      `LoadLibraryA("stlport.dll")`).
- [ ] Smoke: build a string, `c_str` it, print — confirm round-trip under wine. Commit.

### Task 2: `mask` goldens
- [ ] Add harness subcommand `mask <maskstr> <name>`: build two strings, construct `mask_regex`
      (ctor @0x8020) from `mask`, call `is_valid` (@0x8F30) with `name`, print
      `{"mask":"..","name":"..","match":true/false}`.
- [ ] `capture_mask.sh`: a fixed corpus of (mask, name) pairs covering `*`/`?`/literals/`.`/`/`
      (esp. `*.txt` vs `dir/a.txt`, `?.act`, `weapon_*.txt`). → `tests/golden/mask/match.jsonl`.
- [ ] Extend `direct_call_replay.rs`: for each golden, `mll_fs::Mask::new(mask).matches(name)` must
      equal `match`. Run → our `Mask` matches the original. Commit.

### Task 3: `zip_sub_fs` goldens (exists / size / date / is_dir)
- [ ] Harness subcommand `zip <pak> <pw> <path> <op>`: build strings for pak+pw, construct
      `zip_sub_fs` (@0xF3F0), build an `fs_path` from `<path>` (@0x49C0), call the op
      (@0xFC70/0xFCF0/0xFD80/0xFA10), print the result.
- [ ] `capture_zip.sh` over real `kdr_scripts.pak` + a set of entry paths (mixed-case, dirs,
      missing). → `tests/golden/zip/meta.jsonl`. Env-gated on the game dir.
- [ ] Extend replay: our `PakReader` (via `SubFs`) `file_exists`/`file_size`/`is_dir`/`date` must
      match. **This resolves the `date()` question exactly** (does our DOS→unix match the original's
      `__int64`?). If date differs, adjust `dos_to_unix` / the return meaning to match, or document
      the exact original encoding. Commit.

### Task 4: `hdd_sub_fs` goldens
- [ ] Same shape for `hdd_sub_fs` (ctor @0x57A0) over a temp dir staged in the wine prefix; confirm
      `file_exists`/`size`/`is_dir`/`date`. (hdd `date` is likely already exact = unix mtime.) Commit.

### Task 5: iteration order (optional / may defer honestly)
- [ ] `new_iterator` returns `auto_ptr<sub_fs_iter>`; drive `sub_fs_iter` `is_done`/`operator++`/
      `get_id` to dump the iteration order, compare to our `list()`. This is the hardest (auto_ptr +
      virtual dispatch). If flaky under wine, **keep the central-directory-order test and document
      the defer honestly** (do not fabricate).

### Task 6: Finish
- [ ] Update `oracle/portmap.json` caveats (remove the "no oracle" framing for the now-covered
      methods; keep only what genuinely remains). Update `oracle/harness/direct_call/README.md`
      (STLport-string capability). `cargo test` + `fmt` + `clippy -D warnings` green.
- [ ] Update `HANDOFF.md`; `superpowers:finishing-a-development-branch` (merge + push).

## Conventions / risk
- **wine is flaky** (spec-documented): capture twice + `diff -r`; verify goldens are stable before
  committing. Never fabricate — an un-drivable method keeps its recon-grounded test + an honest note.
- Goldens are committed; `direct_call_replay.rs` runs in **pure Rust** (no wine) on every build.
- Everything needed to execute is above (mangled names, RVAs, the allocator nuance) — no re-recon.
