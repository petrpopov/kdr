# KDR Full Port — Rust Architecture + `mll_fs` (Design Spec)

_Date: 2026-07-22 · Supersedes the C++ mll_fs first pass (plan removed; C++ code removed by §9). The
Options and differential-oracle docs (2026-07-21) describe completed, merged C++ work and are kept as history._

## 0. Summary

Reverse-engineer «Код Доступа: Рай» (stock ВЗ:ПИ 1.64 engine) into a **complete, modern,
cross-platform port written entirely in Rust** — a full behavioral reimplementation à la
DevilutionX/OpenRCT2, verified against the original by a differential oracle, **not** a byte- or
ABI-compatible drop-in. This spec defines (1) the overall port architecture and (2) the first
module done end-to-end under it: a **full Rust reimplementation of `mll_fs`** (all 131 exports),
which **replaces and removes** the C++ first pass.

## 1. Decisions locked (from the design conversation)

- **Language: Rust, everywhere, from now on.** Modern, minimalist, cross-platform; builds, tests,
  and runs natively on macOS (and Windows/Linux) via `cargo`. Pure-Rust dependencies where they
  exist (no C toolchain needed for the logic modules).
- **Model: rebuild-everything, verify by oracle — NOT drop-in.** We do not ship an ABI-compatible
  DLL for the stock `kdgame.exe`. Reason (established): drop-in would force the MSVC C++ ABI +
  STLport object layouts + Windows-only build. Since we rewrite `kdgame` too, our modules talk to
  each other through **new clean Rust interfaces**, and the oracle is a **development-time**
  verification (compare outputs offline), never a runtime bridge. So no STLport, no MSVC, no ABI.
- **Structure: cargo workspace, one crate per engine module, one final binary.** Each original
  engine DLL → its own crate (own source, tests, oracle, recon, port-ledger). A final `game` binary
  crate links all module crates into **one executable** (DevilutionX-style; no runtime DLL
  boundaries between our modules). Producing an actual `.dll`/`.so` is optional and not required.
- **Third-party libs are replaced, not ported** (see §3).
- **`mll_fs` first, in full** (all exports, not just the read path). The C++ `mll_fs/faithful/` is
  **rewritten in Rust and its old files removed** (not kept as a reference).

## 2. Overall architecture

### 2.1 Workspace layout
```
<repo root>/
  Cargo.toml                     # [workspace] members = ["crates/*"]
  crates/
    mll_fs/                      # first module (this spec, Part II)
    mll_core/ storage/ mutual/   # remaining engine modules (later specs)
    muffle/ vis/ vis_mesh/       #   (muffle=audio, vis/vis_mesh=3D — OS layer via cpal/wgpu later)
    game/                        # final binary crate: depends on all module crates -> one exe
  tools/                         # shared: idalib recon (ida_dump.py), .venv-ida  (unchanged)
  docs/                          # methodology, specs, plans (unchanged)
```
Each module crate:
```
crates/<module>/
  Cargo.toml
  src/lib.rs + one module file per original class
  tests/                         # unit tests + oracle integration tests (cargo test)
  testdata/                      # committed hermetic fixtures
  recon/RECON.md                 # idalib recon notes (durable)
  oracle/
    map/<module>.json            # ABI map (RVA + calling conv + demangled sig)  [from IDA]
    portmap.json                 # PORT LEDGER (see 2.4)
    harness/direct_call/         # wine harness driving the ORIGINAL dll (goldens for edges)
  README.md
```

### 2.2 Engine modules to reimplement (7) — bottom-up order
`mll_fs` → `mll_core` / `storage` / `mutual` → `muffle` (audio) / `vis` / `vis_mesh` (3D) → then
the exe (`kdgame`). Each is a faithful behavioral reimplementation, oracle-verified. `Options.exe`
is already ported (C++, merged to `main`) and is **out of scope** here (an exe, not an engine lib;
may be revisited later).

### 2.3 Verification — the differential oracle (language-independent)
Per the canonical flow (`docs/00-canonical-module-flow.md`), we diff **outputs against the
original binary**, not bytes. Two ground-truth sources, used per capability:

1. **Static ground truth** where it exists → byte/semantic compare in a Rust `cargo test`:
   - pak read → `Data_unpacked/` (byte-exact); disk FS → a real temp directory; round-trips.
2. **Direct-call to the ORIGINAL dll** for behaviors with no static truth (iteration order, path/
   mask edges, error/not-found, write): a small harness `LoadLibrary`s the original `mll_fs.dll`
   under **wine on Mac** (thiscall + STLport args), dumps JSON goldens; a Rust replay test compares.
   This harness drives the **original** (STLport/MSVC), so it is **independent of our port language**
   — a throwaway test tool, not shipped code.

Everyday loop = `cargo test` (pure Rust, no VM/Frida/wine). The wine harness runs only to (re)capture
goldens (rare, offline). Conventions unchanged: never fabricate goldens; functional compare with
documented, sabotage-checked tolerances (`KNOWN_DIVERGENCES.md`).

### 2.4 Port ledger — cross-session symbol correspondence (`oracle/portmap.json`)
The durable map that lets any future session (which has no memory of this one) translate the stock
exe's calls into our new API. Keyed by the **mangled export name** — the stable identifier the
original binaries share (the exe imports mll_fs exports **by mangled name**). Per export:
```json
{ "mangled": "?r_open_file@zip_sub_fs@fs@mll@@UBE?AV?$auto_ptr@...@Z",
  "demangled": "zip_sub_fs::r_open_file(const fs_path&, bool) -> auto_ptr<istream>",
  "rva": "0xFF30",
  "ours": "mll_fs::pak::PakReader::read  (crates/mll_fs/src/pak.rs)",
  "call_note": "args fs_path(name)+bool -> String; returns Vec<u8> instead of a stream (caller's istream::read -> read from the Vec)",
  "oracle": "data_unpacked_oracle",
  "status": "done" }
```
It lists **all 131 exports** with a status (`done`/`partial`/`todo`), so it is simultaneously the
**Rosetta Stone for porting `kdgame`** and the **completeness checklist** for the module. `HANDOFF.md`
and engram point at it as the source of truth.

## 3. Third-party libraries — replace, do not port

None of the 6 non-engine DLLs are reverse-engineered; each is swapped for a modern (pure-Rust where
possible) equivalent. Verified end-to-end by the same oracles (same input bytes → same output).

| Original | Role | Replacement | Notes |
|---|---|---|---|
| `stlport.dll` | STL | Rust `std` | — |
| `boost_regex.dll` | regex (used by `mask_regex`) | `regex` crate | pure Rust |
| `zlib.dll` | DEFLATE | `miniz_oxide` | pure Rust; DEFLATE **decode is deterministic** → byte-identical output |
| `antlr.dll` | ANTLR 2.7 parser runtime for `.act`/`.seng` **scripts** | Rust parser (`pest`/`nom`/`antlr-rust`) | grammar reconstructed from scripts + decompiled parser; oracle-verified. Belongs to whichever engine module parses scripts (recon will place it). |
| `ijl10.dll` | Intel JPEG | `jpeg-decoder` (or drop) | **Only `kdgame.exe` imports it, and there are ZERO JPEG assets** (textures are TGA/DDS). Effectively a dead import → safe to drop; if JPEG surfaces, standard decode (tolerate ±1 IDCT rounding via oracle). |
| `BINKW32.DLL` | Bink Video (`.bik`) | **ffmpeg / `libavcodec`** (`ffmpeg-next`), runtime decode | **Only `kdgame.exe` imports it.** All 15 `.bik` are **Bink1 (`BIKi`)** → fully decoded by ffmpeg's `binkvideo`. Do **not** RE the proprietary codec. Prefer runtime decode (original `.bik` untouched, frames → `wgpu`); one-time transcode is a fallback. |

`ijl10` and `BINKW32` are **`kdgame.exe`-level concerns** (no engine DLL uses them) → handled at the
very last porting step, not a blocker for the engine modules.

## 4. Cross-platform / minimalist principles

- Logic crates are **pure safe Rust** (`#![forbid(unsafe_code)]` where practical), no OS calls →
  trivially cross-platform, `cargo test`/`cargo run` on macOS.
- Minimal dependency set; prefer pure-Rust crates (miniz_oxide, regex, jpeg-decoder) to avoid a C
  toolchain for the logic. OS-facing modules (`vis`, `muffle`) get portable backends later
  (`wgpu`, `cpal`/`symphonia`) — deferred, not in this spec.
- No global singletons where the original used them (e.g. `system::instance()`); model as owned
  values passed explicitly (idiomatic, testable, thread-safe).

---

# Part II — `mll_fs` (full Rust reimplementation)

## 5. Goal

Reimplement **every** `mll_fs` export (131) as `crates/mll_fs`, behavior-faithful and oracle-verified,
covering all classes — not just the read path. Remove the C++ `mll_fs/faithful/`.

## 6. Crate layout
```
crates/mll_fs/
  Cargo.toml                 # deps: miniz_oxide, regex ; dev-deps: (fixtures only)
  src/
    lib.rs                   # pub use + module tree + crate docs
    zipcrypto.rs             # traditional PKWARE cipher
    inflate.rs               # raw DEFLATE via miniz_oxide
    crc32.rs                 # shared CRC-32 (ZIP checksum + ZipCrypto schedule)
    zip_archive.rs           # EOCD + central-directory parse -> entry table
    pak.rs                   # zip_sub_fs: read (decrypt+inflate+CRC), write, iterate, exists/size/date
    hdd.rs                   # hdd_sub_fs: plain disk FS (+ iterator)
    fs_path.rs               # fs_path: normalization + component iterator (full API)
    mask.rs                  # mask_regex: DOS-mask -> regex
    file_id.rs               # file_id: identity/metadata (path/name/ext/dir/size/date/flags/eq)
    cache.rs                 # cache: query cache
    fs_guider.rs             # fs_guider (recon to confirm role)
    system.rs                # system: top-level VFS, mounts sub-filesystems
    sub_fs.rs                # SubFs trait + sub_fs_iter (unifies hdd/zip)
  tests/
    zipcrypto.rs inflate.rs zip_archive.rs fs_path.rs mask.rs file_id.rs
    pak_read.rs              # hermetic: committed encrypted fixture
    hdd.rs                   # real temp-dir ground truth
    data_unpacked_oracle.rs  # PRIMARY byte-exact oracle vs Data_unpacked/ (env-gated)
    direct_call_replay.rs    # replay wine-captured goldens (iteration/write/edges); skips if absent
  testdata/                  # enc_tiny.pak, tiny.zip  (migrated from the C++ pass)
  recon/RECON.md             # migrated + extended to all classes
  oracle/{map/mll_fs.json, portmap.json, harness/direct_call/*}
  README.md
```

## 7. Class → Rust API map (all exports)

| Original class | Rust type | Key methods | Verification |
|---|---|---|---|
| `zip_sub_fs` (+iter) | `pak::PakReader` (+ `PakIter`) | `open`, `read`, `file_exists`, `file_size`, `is_dir`, `date`, `iter`, `write` (`w_open_file`) | byte-exact vs `Data_unpacked/`; write via round-trip; iter order via direct-call |
| `hdd_sub_fs` (+iter) | `hdd::HddSubFs` (+ `HddIter`) | open/read/exists/size/is_dir/date/iter/make_dir/delete | real temp-dir ground truth; edges via direct-call |
| `system` | `system::System` | `mount`, `open`, `exists`, `iter` over mounts | behavior tests + direct-call |
| `fs_path` (+const_iterator) | `fs_path::FsPath` (+ `Iterator<Item=&str>`) | normalize, `to_str`, `len`, `front/back/pop_front/pop_back/push`, iterate components | recon-grounded unit tests + direct-call edges |
| `mask_regex` | `mask::Mask` | `new`, `is_valid`, `matches` | recon-grounded + direct-call edges |
| `file_id` | `file_id::FileId` | `path/name/fname/ext/dir/disk_path/file_size/date/is_dir/is_readonly`, eq/ord/hash | recon + direct-call |
| `cache` | `cache::Cache` | `add_single_query`, `single_query_stored`, `drop_file`, `clear_all` | behavior tests (+ direct-call where observable) |
| `fs_guider` | `fs_guider::FsGuider` | (per recon) | recon determines role, then tests |

`sub_fs.rs` defines a `SubFs` trait (open/read/exists/size/is_dir/date/iter) implemented by both
`PakReader` and `HddSubFs`, mirroring the original `sub_fs` base — this is the clean interface the
`game` binary and future `kdgame` port call.

## 8. Verification detail

- **Primary (read):** `data_unpacked_oracle` — read every entry of real paks with `PakReader`,
  byte-compare to `Data_unpacked/<entry>`. Already green in C++ (203/203 of `kdr_scripts.pak`);
  port the test to Rust. Sabotage-checked; env-gated (`KDR_PAK_DIR`/`KDR_UNPACKED_DIR`/`KDR_PAK_PASSWORD`).
- **Disk FS:** create a temp dir tree, read via `HddSubFs`, compare to what we wrote (the real FS is
  the oracle). Cross-platform.
- **Write (`w_open_file`):** round-trip — write a pak with our code, read it back (and, via the
  direct-call harness, confirm the ORIGINAL dll reads our written pak, and we read the original's).
- **Iteration order / path & mask edges / not-found:** `direct_call_replay` — the wine harness
  drives the ORIGINAL `mll_fs.dll` on fuzzed inputs → committed JSON goldens → Rust replay compares.
  Prefer the `fs_path(const char*)` entry (RVA `0x49C0`) to avoid building STLport strings; open
  questions to resolve are listed at the end of `recon/RECON.md` (lowercase? `//` collapse? `.`/`..`?).
- Every export gets a `portmap.json` row with its `oracle` field; a CI check can assert no export is
  left `status:"todo"` without an explicit deferral note.

## 9. Migration (remove the C++ pass)

- `git rm -r mll_fs/faithful/` (the C++ reconstruction).
- Move `mll_fs/recon/RECON.md` → `crates/mll_fs/recon/RECON.md`; move `enc_tiny.pak`/`tiny.zip` →
  `crates/mll_fs/testdata/`; move `mll_fs/faithful/oracle/map/mll_fs.json` → `crates/mll_fs/oracle/map/`.
- Delete the now-empty `mll_fs/` tree. Add the root workspace `Cargo.toml`.
- The idalib recon tooling (`tools/`, `.venv-ida`) and `docs/` are unchanged and reused.

## 10. Acceptance criteria

- `cargo test` (on macOS) green: unit tests for every class + `data_unpacked_oracle` (byte-exact,
  real paks) + `pak_read` (hermetic) + `hdd` (temp-dir) + `direct_call_replay` (green or cleanly
  skipped when goldens absent).
- `oracle/portmap.json` accounts for **every one of the DLL's 131 exports**: it maps each owning
  class (per-class rows, `done` with an oracle or an explicit deferral note) — verified mechanically
  by `tools/check_exports.py` (see §13). No silent gaps.
- No `mll_fs/faithful/` C++ files remain. `HANDOFF.md` updated; ledger referenced as source of truth.
- Pure safe Rust for the logic (no `unsafe` in `mll_fs`); only pure-Rust deps (miniz_oxide, regex).

## 11. Non-goals / deferred

- ABI-exact / drop-in DLL (rejected). STLport/MSVC (only in the throwaway wine harness).
- Graphics/audio/video/JPEG runtime (kdgame-level; ffmpeg/jpeg-decoder wired when porting `kdgame`).
- The final `game` binary crate (assembled after enough modules exist).
- `Options` re-port (already done in C++; separate later decision).

## 12. Risks

- **Direct-call harness (C++/thiscall/STLport under wine)** is the hard part for the non-read
  classes. Mitigation: read path is byte-exact via `Data_unpacked/` (no harness needed); disk FS
  uses the real FS as oracle; the harness is only for iteration/write/edges and can be built
  incrementally. Honest deferral (recorded caveat + skipped test) rather than fabricated goldens.
- **Some classes (`cache`, `fs_guider`) not yet reconned** — Phase 0 of the plan decompiles every
  remaining class before reimplementation; role-uncertain methods are deferred honestly.
- **DEFLATE/JPEG/Bink determinism** — DEFLATE decode is exact; JPEG/Bink handled at kdgame-level with
  documented tolerances if needed.

## 13. Verification — how to confirm the module is done

Run from the repo root (`~/Developer/projects/main/kdr`); once per shell: `source ~/.cargo/env`.

**1. Everyday check — all tests, pure Rust (no VM/wine).** The primary gate. Tests needing the
original `.pak` skip cleanly when the game data is absent (env-gated), so this is green on any machine:
```bash
cargo test -p mll_fs
```

**2. Full check — including the differential oracle vs the ORIGINAL `mll_fs.dll` on real paks.**
Expect `20 passed; 0 failed`:
```bash
KDR_PAK_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster/Data \
KDR_UNPACKED_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked \
KDR_PAK_PASSWORD='<пароль ремастера, см. kdr-recon/PASSWORDS.md>' \
cargo test -p mll_fs
```
Add `--test direct_call_replay -- --nocapture` to see the oracle lines
(`zip oracle: 19 paths matched …`, `hdd oracle: 9 paths matched …`).

**3. Format + linter (project requirement).** No output / "no issues" = clean:
```bash
cargo fmt -p mll_fs --check
cargo clippy -p mll_fs --all-targets -- -D warnings
```

**4. Completeness — the two-sided correspondence check (`tools/check_exports.py`).** `portmap.json`
is a hand-edited map, so a tool verifies BOTH sides of it — this is the self-check we run on every
module:
- **(A) DLL → ledger:** every class that owns one of the original DLL's **131 exported symbols** is
  represented `done` in `portmap.json` → *did we account for every exported method?*
- **(B) ledger → source:** every row's `ours` symbol is actually **defined in the crate `src/`**
  (in the module the ledger names) → *does the map point at real code, not wishful text?* Rows whose
  `ours` is `(subsumed) …` name no concrete symbol and are reported as such.
```bash
tools/check_exports.py /Volumes/T7/Games/ParadiseCrackedRemaster/mll_fs.dll \
    crates/mll_fs/oracle/portmap.json          # 3rd arg = crate src dir; defaults to <portmap>/../../src
```
**Exit 0 / `PASS`** = both sides complete. It fails (exit 1), naming the gap, if a new/uncovered
export appears (A) or a ledger row points at a missing/misplaced symbol (B) — verified by sabotage
tests. For `mll_fs`: `130` class exports across 11 classes (all `OK`) + `1` STLport artifact
(replaced by Rust `std`); all 8 concrete `ours` symbols found, `entry` subsumed. The same tool works
for any future module DLL + its `portmap.json`.

**5. (Rare) Regenerate the oracle goldens** from the original DLL under wine — only when goldens
change; see `crates/mll_fs/oracle/harness/direct_call/README.md`.

Module is "done" when 1–4 all pass. For `mll_fs` today: all green (only the `new_iterator` iteration
order is a documented deferral in `portmap.json` → `deferred`).
