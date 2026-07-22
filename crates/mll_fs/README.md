# mll_fs (Rust)

Cross-platform Rust reimplementation of **`mll_fs.dll`**, the KDR / ВЗ:ПИ 1.64 engine's virtual
filesystem and `.pak` reader. Behavior-faithful to the stock engine, verified by a differential
oracle — **not** an ABI-compatible drop-in. Part of the full Rust port (spec:
`../../docs/superpowers/specs/2026-07-22-full-port-rust-architecture-and-mll_fs.md`).

## What it does
Reads the game's `.pak` archives — standard **ZIP** using **ZipCrypto** (traditional PKWARE
encryption) + **Deflate** (method 8) / **Stored** (method 0). Recovered from an idalib decompile of
the original (`recon/RECON.md`).

## Status (this crate = Plan 1)
Read path + path/mask are **done and oracle-green**:
- `zipcrypto`, `inflate` (via `miniz_oxide`), `zip_archive`, `pak` (open/read/exists/size),
  `fs_path` (normalization + components), `mask` (DOS mask → regex).
- **Not yet ported** (Plans 2–4, tracked in `oracle/portmap.json` → `todo_classes`): `hdd_sub_fs`
  (disk FS), `file_id`, `cache`, `fs_guider`, `system` (mounts), iterators, `.pak` **writing**.

## Build & test
Pure safe Rust (`#![forbid(unsafe_code)]`), pure-Rust deps only. Requires the Rust toolchain
(`rustup`); no VM, no Frida, no C toolchain.
```bash
cargo build
cargo test                     # unit tests + byte-exact oracle (skips if game data absent)
cargo fmt --check && cargo clippy -- -D warnings
```

## Differential oracle
1. **Byte-exact vs `Data_unpacked/` (primary, no original DLL).** `tests/data_unpacked_oracle.rs`
   reads every entry of a real `.pak` with our `PakReader` and byte-compares to the pak's verbatim
   extraction. Currently **203/203 entries of `kdr_scripts.pak` match**. Env-gated
   (`KDR_PAK_DIR` / `KDR_UNPACKED_DIR` / `KDR_PAK_PASSWORD`); skips cleanly when the game isn't
   mounted, sabotage-checked (a flipped byte fails it).
2. **Direct-call vs the original DLL** (Plan 4, wine harness) — for behavioral edges with no static
   ground truth (iteration order, path/mask corners, write). The read path is already byte-exact, so
   this is additive.

`tests/pak_read.rs` is a hermetic self-test on a committed encrypted `testdata/enc_tiny.pak`.

## Port ledger — `oracle/portmap.json`
The source of truth mapping each **original mangled export** → our Rust symbol → oracle → status.
It is both the **completeness checklist** (all 131 exports) and the **Rosetta Stone** for porting
`kdgame.exe` later: a future session resolves a call in `kdgame` to its imported mangled name, looks
it up here, and translates it to our API.

## Layout
```
src/       crc32, zipcrypto, inflate, zip_archive, pak, fs_path, mask (one file per original class)
tests/     unit tests + oracle (cargo test)
testdata/  committed fixtures (enc_tiny.pak, tiny.zip)
recon/     RECON.md (idalib recon of the original)
oracle/    map/mll_fs.json (ABI), portmap.json (ledger)
```
