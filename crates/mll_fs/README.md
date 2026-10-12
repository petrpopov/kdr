# mll_fs (Rust)

Cross-platform Rust reimplementation of **`mll_fs.dll`**, the KDR / ВЗ:ПИ 1.64 engine's virtual
filesystem and `.pak` reader. Behavior-faithful to the stock engine, verified by a differential
oracle — **not** an ABI-compatible drop-in. Part of the full Rust port (spec:
`../../docs/superpowers/specs/2026-07-22-full-port-rust-architecture-and-mll_fs.md`).

## What it does
Reads the game's `.pak` archives — standard **ZIP** using **ZipCrypto** (traditional PKWARE
encryption) + **Deflate** (method 8) / **Stored** (method 0). Recovered from an idalib decompile of
the original (`recon/RECON.md`).

## Status — all classes reimplemented (Plans 1–4 done)
Every `mll_fs` class is ported (see `oracle/portmap.json` for the export→symbol→oracle ledger):
- **read path:** `zipcrypto`, `inflate` (`miniz_oxide`), `zip_archive`, `pak` (open/read/exists/size).
- **`fs_path`** (normalization + components), **`mask`** (DOS mask → regex).
- **`SubFs`** trait; **`hdd_sub_fs`** (disk FS + iterator), **`zip_sub_fs`** as a read-only `SubFs`
  (case-insensitive lookup, central-directory iteration, writes error).
- **`file_id`** (identity/metadata), **`system`** (mount/resolve/iterate), **`cache`** (path→id memo),
  **`fs_guider`** (directory walker).

Caveats (in `oracle/portmap.json`): `date()` returns a unix timestamp (the original returns a raw
`__int64`); `system`/`cache` reproduce observable behavior, not the internal tree/bucket layout
(not externally observable). Pak **writing** is intentionally a read-only error — the original
`zip_sub_fs::w_open_file` throws.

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
   (`KDR_PAK_DIR` / `KDR_UNPACKED_DIR`; the key comes from `src/pak_keys.rs`); skips cleanly when the game isn't
   mounted, sabotage-checked (a flipped byte fails it).
2. **Direct-call vs the original DLL** (`tests/direct_call_replay.rs`) — a mingw harness
   (`oracle/harness/direct_call/`) `LoadLibrary`s the **original** `mll_fs.dll` under wine and
   captures ground-truth `fs_path` normalizations; **14 committed goldens** are replayed in pure Rust
   (no wine) and our `FsPath` matches the original on all of them. This confirmed the recon's rules
   (lowercase, `\`→`/`, strip, `//` kept, `.`/`..` literal).
3. **Real-filesystem** (`tests/hdd.rs`) — a temp dir is the ground truth for `HddSubFs`. **Behavioral**
   (`tests/system.rs`, cache/file_id unit tests) — for `system`/`cache`/`fs_guider`/`file_id`.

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
