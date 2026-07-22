# mll_fs — Faithful Reconstruction (Track A)

Cross-platform C++17 reconstruction of **`mll_fs.dll`**, the KDR / ВЗ:ПИ 1.64 engine's
virtual filesystem and `.pak` reader. Same two-track model and layout as `Options/faithful/`
(see `../../docs/00-canonical-module-flow.md`).

- **Track A (this dir):** cleaned, readable reimplementation. `src/core/` is platform-free and
  builds+tests **natively on macOS**; `src/win32/` is a thin Windows DLL facade built with mingw.
  Behavior is verified against the original by a **differential oracle** (below).
- **Track B (portable):** not started — derived from A once the oracle surface is complete.

## What it does
Reads the game's `.pak` archives — standard **ZIP** containers using **ZipCrypto** (traditional
PKWARE encryption) + **DEFLATE** (method 8) or **Stored** (method 0). Recovered from an idalib
decompile of the original (see `../recon/RECON.md`): a central-directory walk, per-entry
decrypt-then-inflate, `fs_path` path normalization, and `mask_regex` file-mask globbing.

## Layout
```
src/core/            platform-free (native + mingw), oracle target
  crc32.hpp          shared CRC-32 (ZIP checksum + ZipCrypto key schedule)
  zipcrypto.*        traditional PKWARE stream cipher
  inflate.*          raw DEFLATE via vendored miniz
  zip_archive.*      EOCD + central-directory parse -> entry table
  pak_reader.*       open + decrypt + inflate + CRC verify -> bytes
  fs_path.*          path normalization + component split
  mask.*             DOS mask -> regex matcher
src/win32/           Windows-only DLL facade (clean C++ VFS API over core)
third_party/miniz/   vendored single-file DEFLATE decoder (public domain)
oracle/              differential oracle (map + harness + README)
tests/               native unit + oracle tests (+ committed fixtures & goldens)
```

## Build

Requires CMake ≥ 3.21. Windows build requires `brew install mingw-w64` (32-bit i686 toolchain).

```bash
# native core + tests (macOS/Linux) — the everyday loop, no VM/Frida
./build.sh mac-native-tests
ctest --preset mac-native-tests --output-on-failure

# Windows DLL (cross-compiled from macOS)
./build.sh win-mingw-debug        # -> build/win-mingw-debug/mll_fs.dll (PE32 x86)
./build.sh win-mingw-release
```

Three CMake presets (open in CLion via presets): `mac-native-tests`, `win-mingw-debug`,
`win-mingw-release`. The Windows DLL is self-contained (KERNEL32 + UCRT only; miniz and the
C++ runtime are linked statically — no stlport/boost/zlib dependency).

## Differential oracle — two independent ground truths

1. **Byte-exact vs `Data_unpacked/` (primary).** `tests/data_unpacked_oracle_test` reads every
   entry of a real `.pak` with our `PakReader` and byte-compares to the pak's verbatim extraction
   under `Data_unpacked/`. Currently **203/203 entries of `kdr_scripts.pak` match**. No VM, no
   Frida, no original DLL — just the paks. Env-gated (`KDR_PAK_DIR` / `KDR_UNPACKED_DIR` /
   `KDR_PAK_PASSWORD`); skips cleanly when the game isn't mounted.
2. **Original DLL via direct-call (behavioral edges).** For behaviors with no static ground truth
   — `fs_path` normalization corner cases, `mask` glob results, iteration order, not-found — a
   tiny harness `LoadLibrary`s the **original** `mll_fs.dll` under wine and diffs outputs. See
   `oracle/README.md`. (The read path itself is already fully pinned by oracle #1.)

`tests/pak_read_selftest` is a **hermetic** harness self-test (a committed encrypted
`enc_tiny.pak`, stored + deflate + wrong-password rejection) — labeled a self-test, not an oracle.

## Conventions (from the canonical flow)
- Functional (byte-exact here, since we have byte-exact ground truth) comparison, never
  "diff the binaries".
- **Never fabricate goldens** — every golden comes from the original binary or `Data_unpacked/`.
- Tolerated platform artifacts (none currently) would be recorded in
  `tests/golden/mll_fs/KNOWN_DIVERGENCES.md`, sabotage-checked.

## Not yet faithful (tracked follow-ups)
- **ABI-exact export table.** The Windows DLL exposes a clean C++ facade, **not** the original's
  132 STLport-mangled `mll::fs::*` exports. Reproducing that ABI (so the stock `kdgame.exe` could
  load our DLL) is a later Track-A-completeness task.
- **Pak *writing*** (`w_open_file`, deflate + encrypt) — read-only for now.
- **`cache` / `fs_guider` / `hdd_sub_fs` iteration** — mount/query machinery beyond the read path.
- **Direct-call oracle harness** (oracle #2) — the read path is already byte-exact verified; this
  harness adds coverage for `fs_path`/`mask`/iteration edges.
