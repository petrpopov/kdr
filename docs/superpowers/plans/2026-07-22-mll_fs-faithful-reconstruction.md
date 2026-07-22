# mll_fs Faithful Reconstruction + Differential Oracle — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reconstruct `mll_fs.dll` (the engine's virtual filesystem / `.pak` reader) as a clean, cross-platform C++17 module `mll_fs/faithful/`, with a platform-free `src/core/` verified against two independent oracles — byte-exact `Data_unpacked/` and the original DLL via direct-call — built through the same macOS-native + Windows-mingw CMake presets as `Options/`.

**Architecture:** Follow `docs/00-canonical-module-flow.md` exactly (the Options precedent). Split into `src/core/` (platform-free pak/zipcrypto/inflate/path/mask logic — builds & tests natively on Mac AND under mingw) and a thin `src/win32/` DLL facade (Windows-only `mll::fs` API over core). The primary oracle is byte-exact: our `pak_reader` reads a real pak entry → compare bytes to `Data_unpacked/<entry>` (no original DLL needed). A secondary direct-call oracle (a tiny harness under wine that `LoadLibrary`s the ORIGINAL `mll_fs.dll`) covers behavioral edges with no static ground truth: `fs_path` normalization, `mask_regex` glob, iteration order, not-found.

**Tech Stack:** C++17, CMake presets + mingw-w64 i686 toolchain (from Options), vendored **miniz** (single-file, public-domain, byte-identical DEFLATE decode) for inflate, native ctest, idalib (recon + oracle map), wine (direct-call capture). No STLport/boost/zlib runtime dependency in our reimpl — those are the *original's* libs; our reimpl uses the standard library, verified by output.

---

## Background facts (already established — do not re-derive)

- **What `mll_fs` is:** the engine's VFS. `mll::fs::system` = singleton top-level VFS that mounts sub-filesystems. `mll::fs::hdd_sub_fs` = plain disk FS. `mll::fs::zip_sub_fs` = a mounted `.pak`. `ml_encrypted_zip::zip_file` = the ZipCrypto layer. `mll::fs::fs_path` = a path split into components. `mll::fs::mask_regex` = file-mask globbing (boost_regex). `file_id`, `entry`, `cache`, iterators.
- **Read path ABI (demangled from the export table — `/tmp/mllfs_exports.txt`):**
  - `zip_sub_fs::zip_sub_fs(const basic_string& path, const basic_string& password)` @ RVA `0xF3F0` — ctor **(pak path, password)**.
  - `auto_ptr<basic_istream<char>> zip_sub_fs::r_open_file(const fs_path&, bool) const` @ `0xFF30` — **read-open** (returns a stream over the decrypted+inflated bytes).
  - `bool zip_sub_fs::file_exists(const fs_path&) const` @ `0xFC70`; `unsigned zip_sub_fs::file_size(const fs_path&) const` @ `0xFCF0`; `bool zip_sub_fs::is_dir(const fs_path&) const` @ `0xFD80`; `__int64 zip_sub_fs::date(const fs_path&) const` @ `0xFA10`.
  - `auto_ptr<sub_fs_iter> zip_sub_fs::new_iterator(const fs_path&) const` @ `0xFEB0` — directory iteration/glob.
  - `system* system::instance()` @ `0xA820`; `void system::make_fs()` @ `0xA830`; `void system::destroy_fs()` @ `0xA800`.
  - `fs_path::fs_path(const char*)` @ `0x49C0` — the `const char*` ctor (avoids constructing STL strings for paths). `fs_path` API: `begin/end` (component iterators), `front/back`, `push` (`operator+=`), `pop_back/pop_front`, `length`, `clear`, `to_str`; `analyzeRawData` (private) = normalization that splits a raw path into components.
  - `mask_regex::mask_regex(const basic_string&)` @ `0x8020`; `bool mask_regex::is_valid(const basic_string&)` @ `0x8F30`.
- **Pak format (verified with `unzip -v`):** standard ZIP. Directories = **Stored**; files = **Deflate** (`Defl:N` = raw deflate) + **ZipCrypto** (traditional PKWARE stream cipher). One password for all paks: `[removed]*******************`.
- **Ground truth:** `/Volumes/T7/Games/ParadiseCrackedRemaster/Data/*.pak` (8 paks) already unpacked byte-exact → `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/`. Smallest pak for oracle sampling = `kdr_scripts.pak` (1.2 MB, 216 files, text `.act`/`.seng` + a TGA).
- **Deps of the ORIGINAL dll (needed only by the direct-call harness):** `stlport.dll`, `boost_regex.dll`, `zlib.dll` (game root), `MSVCR110.dll` (redistributable/SysWOW64). Our reimpl needs NONE of these.
- **Template to mirror:** `Options/faithful/` (CMakeLists.txt, CMakePresets.json, build.sh, cmake/toolchain-mingw-i686.cmake, tests/CMakeLists.txt, oracle/, tests/oracle_replay_test.cpp). Read those before writing the mll_fs equivalents.
- **Toolchain reality:** native Mac has system zlib; mingw i686 has **no** zlib → we vendor miniz so both build self-contained. LSP/clang errors on Win sources are false positives (no mingw include paths) — the mingw build + ctest + wine are the truth.

## File Structure (created by this plan)

```
mll_fs/faithful/
  .clang-format                      # copy from Options
  .gitignore                         # build/, .venv-frida/ (none here), recon scratch
  CMakeLists.txt                     # MLLFS_BUILD_DLL / MLLFS_BUILD_TESTS options
  CMakePresets.json                  # win-mingw-debug/release, mac-native-tests
  build.sh                           # thin preset wrapper
  README.md                          # module overview + how to build/test/oracle
  cmake/toolchain-mingw-i686.cmake   # copy from Options
  third_party/miniz/                 # vendored single-file inflate (committed)
    miniz.h  miniz.c  LICENSE  VERSION.txt
  src/
    core/                            # platform-free (native + mingw)
      zipcrypto.hpp / .cpp           # traditional PKWARE stream cipher
      inflate.hpp   / .cpp           # raw-DEFLATE decode via miniz
      zip_archive.hpp / .cpp         # EOCD + central-directory parse -> entry table
      pak_reader.hpp  / .cpp         # open pak + read entry (decrypt+inflate) -> bytes
      fs_path.hpp     / .cpp         # path normalization + component split (mll::fs::fs_path)
      mask.hpp        / .cpp         # file-mask glob (mll::fs::mask_regex behavior)
    win32/                           # Windows-only DLL facade over core
      dll_main.cpp
      mllfs_api.hpp / .cpp           # mll::fs::system / zip_sub_fs facade (clean C++ API)
  recon/                             # Phase-0 idalib output + RECON.md  (gitignored *.c dumps)
  oracle/
    map/mll_fs.json                  # Stage-1 ABI map (committed)
    harness/
      direct_call/
        harness.cpp                  # LoadLibrary ORIGINAL mll_fs.dll, call exports, dump JSON
        build.sh                     # mingw-build the harness exe
      fuzz.py                        # deterministic inputs (paths, masks, entry names)
      capture.py                     # run harness under wine -> goldens
    README.md
  tests/
    CMakeLists.txt
    smoke_main.cpp
    zipcrypto_test.cpp
    inflate_test.cpp
    zip_archive_test.cpp
    fs_path_test.cpp
    mask_test.cpp
    pak_read_selftest.cpp            # crafted encrypted zip in-memory -> read -> compare (always present)
    data_unpacked_oracle_test.cpp    # read real paks -> byte-compare Data_unpacked (skips if paks absent)
    oracle_replay_test.cpp           # replay direct-call goldens (path/mask/iter/notfound); skips if empty
    golden/
      mll_fs/{.gitkeep, .gitattributes, KNOWN_DIVERGENCES.md}
      _selftest/{README.md, ...}     # synthetic harness self-test fixtures (labeled non-oracle)
```

**Env contract for tests:** the real-pak oracle is gated on an env var pointing at the game dir, so ctest stays green on machines without the T7 drive.
- `KDR_PAK_DIR` → dir with `Data/*.pak` (default `/Volumes/T7/Games/ParadiseCrackedRemaster/Data`).
- `KDR_UNPACKED_DIR` → the byte-exact tree (default `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked`).
- When absent/unreadable, the oracle test returns the "skipped" code (ctest `SKIP_RETURN_CODE 2`), never a false pass.

---

## Phase 0 — Recon (idalib, Mac, no Frida)

### Task 0: Feature branch + recon note

**Files:**
- Create: `mll_fs/recon/RECON.md`
- Create: `mll_fs/recon/.gitignore` (ignore raw `*.c` decompile dumps; keep RECON.md)

- [ ] **Step 1: Branch** (already done if on `feat/mll_fs`)

```bash
git rev-parse --abbrev-ref HEAD   # expect: feat/mll_fs  (else: git checkout -b feat/mll_fs)
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/mll_fs.dll" /tmp/mll_fs.dll
```

- [ ] **Step 2: Decompile the read path + path/mask logic** (idalib demangles MSVC names)

```bash
TARGET=/tmp/mll_fs.dll OUTDIR=mll_fs/recon/dump \
  DUMP_EAS='0xF3F0,0xFF30,0xFC70,0xFCF0,0xFD80,0xFEB0,0xF560,0x49C0,0x4F10,0x8020,0x8F30,0xA820,0xA830' \
  DUMP_STRINGS='password,.pak,PK,zip,mask' \
  .venv-ida/bin/python tools/ida_dump.py
```

Expected: `mll_fs/recon/dump/*.c` with decompiled `zip_sub_fs` ctor, `r_open_file`, `file_exists/size/is_dir`, `new_iterator`, `fs_path::analyzeRawData`, `mask_regex` ctor + `is_valid`, `system::instance/make_fs`.

- [ ] **Step 3: Write `RECON.md`** documenting, from the dumps + the export table (`/tmp/mllfs_exports.txt`):
  - Class inventory (`system`, `hdd_sub_fs`, `zip_sub_fs`, `fs_path`, `mask_regex`, `file_id`, `entry`, `cache`, iterators) with demangled signatures of the read path.
  - The **read sequence**: `zip_sub_fs(path, password)` → `r_open_file(fs_path, bool)` → `istream`. Confirm from the decompile: how the central directory is read, whether ZipCrypto is the classic 12-byte-header PKWARE cipher (it is — verify the key-init constant `0x12345678` / CRC table usage), and that decompression is zlib raw-inflate.
  - `fs_path::analyzeRawData` normalization rules (separator handling `\` vs `/`, case, `.`/`..`, trailing sep, empty components) — **these are the behavioral edges the direct-call oracle will pin down**; record exactly what the decompile shows.
  - `mask_regex`: how a DOS-style mask (`*`, `?`) is translated to a boost regex; case sensitivity.
  - The ABI table (export name, RVA, thiscall, arg/ret types) — this feeds Stage-1 map. Note where args are STLport `basic_string` vs `const char*` vs `fs_path`.
  - A short "**decisions**" section: what our `src/core/` must reproduce vs. what is host-specific.

- [ ] **Step 4: Commit**

```bash
git add mll_fs/recon/RECON.md mll_fs/recon/.gitignore
git commit -m "recon(mll_fs): read-path + fs_path/mask ABI note from idalib decompile"
```

`mll_fs/recon/.gitignore`:
```
dump/
*.c
```

---

## Phase 1 — Reconstruct Track A core (readable C++17)

> TDD throughout: write the failing test, run it red, implement minimally, run green, commit. All tests here are native (`mac-native-tests`). Build the preset once at the start of Task 5 (first test that needs the target) — earlier tasks add sources the tests link against.

### Task 1: Project skeleton + vendored miniz + empty core lib

**Files:**
- Create: `mll_fs/faithful/CMakeLists.txt`
- Create: `mll_fs/faithful/CMakePresets.json`
- Create: `mll_fs/faithful/build.sh`
- Create: `mll_fs/faithful/.clang-format` (copy `Options/faithful/.clang-format` verbatim)
- Create: `mll_fs/faithful/.gitignore`
- Create: `mll_fs/faithful/cmake/toolchain-mingw-i686.cmake` (copy from Options verbatim)
- Create: `mll_fs/faithful/third_party/miniz/{miniz.h,miniz.c,LICENSE,VERSION.txt}`
- Create: `mll_fs/faithful/tests/CMakeLists.txt`
- Create: `mll_fs/faithful/tests/smoke_main.cpp`

- [ ] **Step 1: Vendor miniz (pinned release)**

```bash
cd mll_fs/faithful/third_party/miniz
# miniz 3.0.2 amalgamation (single-file inflate; public domain / MIT)
curl -L -o miniz.zip https://github.com/richgel999/miniz/releases/download/3.0.2/miniz-3.0.2.zip
unzip -o miniz.zip miniz.h miniz.c LICENSE
printf '3.0.2\n' > VERSION.txt
rm -f miniz.zip
ls   # expect: LICENSE  VERSION.txt  miniz.c  miniz.h
```

If the release layout differs, fall back to the raw amalgamation in the repo's `amalgamation/` dir (same two files). Do NOT hand-write miniz. Verify it compiles standalone: `cc -c miniz.c -o /tmp/miniz.o && echo OK`.

- [ ] **Step 2: `CMakeLists.txt`** (mirrors Options; `mllfs_core` static lib built from core sources + miniz; DLL + tests gated by options)

```cmake
cmake_minimum_required(VERSION 3.21)
project(mll_fs_faithful CXX C)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

option(MLLFS_BUILD_DLL   "Build the Windows mll_fs.dll facade (requires mingw)" ON)
option(MLLFS_BUILD_TESTS "Build native differential-oracle tests"              OFF)

# --- vendored miniz (raw-DEFLATE decode; byte-identical to zlib inflate) ---
add_library(miniz STATIC third_party/miniz/miniz.c)
target_include_directories(miniz PUBLIC third_party/miniz)
target_compile_definitions(miniz PUBLIC
    MINIZ_NO_STDIO MINIZ_NO_TIME MINIZ_NO_ARCHIVE_APIS MINIZ_NO_ZLIB_COMPATIBLE_NAMES)

# --- portable core (no windows.h; builds natively AND under mingw) ---
add_library(mllfs_core STATIC
    src/core/zipcrypto.cpp
    src/core/inflate.cpp
    src/core/zip_archive.cpp
    src/core/pak_reader.cpp
    src/core/fs_path.cpp
    src/core/mask.cpp)
target_include_directories(mllfs_core PUBLIC src)
target_link_libraries(mllfs_core PUBLIC miniz)

if(MLLFS_BUILD_DLL)
    add_library(mll_fs SHARED
        src/win32/dll_main.cpp
        src/win32/mllfs_api.cpp)
    target_include_directories(mll_fs PRIVATE src)
    target_link_libraries(mll_fs PRIVATE mllfs_core)
    target_link_options(mll_fs PRIVATE -static -static-libgcc -static-libstdc++)
    set_target_properties(mll_fs PROPERTIES PREFIX "" OUTPUT_NAME "mll_fs"
        RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR})
endif()

if(MLLFS_BUILD_TESTS)
    enable_testing()
    add_subdirectory(tests)
endif()
```

- [ ] **Step 3: `CMakePresets.json`** (same three presets as Options, renamed options)

```json
{
  "version": 3,
  "cmakeMinimumRequired": { "major": 3, "minor": 21 },
  "configurePresets": [
    { "name": "win-mingw-debug", "displayName": "Windows (mingw i686) Debug",
      "generator": "Unix Makefiles", "binaryDir": "${sourceDir}/build/win-mingw-debug",
      "toolchainFile": "${sourceDir}/cmake/toolchain-mingw-i686.cmake",
      "cacheVariables": { "CMAKE_BUILD_TYPE": "Debug", "MLLFS_BUILD_DLL": "ON", "MLLFS_BUILD_TESTS": "OFF" } },
    { "name": "win-mingw-release", "inherits": "win-mingw-debug", "displayName": "Windows (mingw i686) Release",
      "binaryDir": "${sourceDir}/build/win-mingw-release", "cacheVariables": { "CMAKE_BUILD_TYPE": "Release" } },
    { "name": "mac-native-tests", "displayName": "macOS native (core + tests)",
      "generator": "Unix Makefiles", "binaryDir": "${sourceDir}/build/mac-native-tests",
      "cacheVariables": { "CMAKE_BUILD_TYPE": "Debug", "MLLFS_BUILD_DLL": "OFF", "MLLFS_BUILD_TESTS": "ON" } }
  ],
  "buildPresets": [
    { "name": "win-mingw-debug", "configurePreset": "win-mingw-debug" },
    { "name": "win-mingw-release", "configurePreset": "win-mingw-release" },
    { "name": "mac-native-tests", "configurePreset": "mac-native-tests" }
  ],
  "testPresets": [
    { "name": "mac-native-tests", "configurePreset": "mac-native-tests", "output": { "outputOnFailure": true } }
  ]
}
```

- [ ] **Step 4: `build.sh`** (verbatim from Options, message text updated)

```bash
#!/usr/bin/env bash
# Thin wrapper: configure + build the faithful mll_fs module via CMake presets.
set -euo pipefail
cd "$(dirname "$0")"
PRESET="${1:-win-mingw-debug}"
cmake --preset "$PRESET"
cmake --build --preset "$PRESET"
echo "OK -> build/$PRESET"
```

`chmod +x mll_fs/faithful/build.sh`.

- [ ] **Step 5: `.gitignore`**

```
build/
recon/dump/
```

- [ ] **Step 6: `tests/CMakeLists.txt`** with just the smoke target for now (later tasks append)

```cmake
# Native differential-oracle + unit tests for mllfs_core (no windows.h).
add_executable(core_smoke smoke_main.cpp)
target_link_libraries(core_smoke PRIVATE mllfs_core)
add_test(NAME core_smoke COMMAND core_smoke)
```

- [ ] **Step 7: `tests/smoke_main.cpp`**

```cpp
// Links mllfs_core and returns 0 — proves the native core library builds & links.
int main() { return 0; }
```

- [ ] **Step 8: Add empty core translation units** so the lib links (each gets real code in its task). Create each `.hpp` with the interface and a `.cpp` compiling to nothing yet is NOT allowed (no placeholders) — instead, order the build so Task 1 configures but does not yet build tests. Configure only:

```bash
cd mll_fs/faithful
# create minimal stub sources so CMake configure succeeds; each is replaced with real impl+tests in its task
```

Create these minimal-but-real stubs (each replaced in its task):

`src/core/zipcrypto.hpp`:
```cpp
#pragma once
#include <cstdint>
#include <cstddef>
namespace mllfs {
// Traditional PKWARE ("ZipCrypto") stream cipher. keys initialised from the password,
// then updated per plaintext byte. Filled in in Task 2.
class ZipCrypto {
public:
    explicit ZipCrypto(const char* password);
    std::uint8_t decryptByte(std::uint8_t cipher);   // returns plaintext, advances state
private:
    std::uint32_t k0_, k1_, k2_;
    void updateKeys(std::uint8_t plain);
};
} // namespace mllfs
```
`src/core/zipcrypto.cpp`:
```cpp
#include "core/zipcrypto.hpp"
namespace mllfs {
ZipCrypto::ZipCrypto(const char* password) : k0_(305419896u), k1_(591751049u), k2_(878082192u) {
    for (const char* p = password; p && *p; ++p) updateKeys(static_cast<std::uint8_t>(*p));
}
void ZipCrypto::updateKeys(std::uint8_t) { /* Task 2 */ }
std::uint8_t ZipCrypto::decryptByte(std::uint8_t cipher) { return cipher; /* Task 2 */ }
} // namespace mllfs
```
Create equally-minimal real stubs for `inflate`, `zip_archive`, `pak_reader`, `fs_path`, `mask` (interface header + a `.cpp` that compiles). Keep them compiling; each is fully implemented in its task. (Full interfaces are given in Tasks 2–7 — write those headers now, with `.cpp` bodies that `return {}`/throw `std::logic_error("unimplemented")` so the lib links.)

- [ ] **Step 9: Configure + build native** (smoke only)

```bash
cd mll_fs/faithful && cmake --preset mac-native-tests && cmake --build --preset mac-native-tests
ctest --preset mac-native-tests
```
Expected: `core_smoke` passes.

- [ ] **Step 10: Commit**

```bash
git add mll_fs/faithful
git commit -m "build(mll_fs): faithful project skeleton (CMake presets mac/win) + vendored miniz + core stubs"
```

### Task 2: `zipcrypto` — traditional PKWARE cipher

**Files:**
- Modify: `mll_fs/faithful/src/core/zipcrypto.cpp`
- Test: `mll_fs/faithful/tests/zipcrypto_test.cpp`
- Modify: `mll_fs/faithful/tests/CMakeLists.txt`

- [ ] **Step 1: Failing test** — a known ZipCrypto vector. Build a tiny encrypted zip with the project password and assert our decrypt of the 12-byte header + first bytes matches. Simpler deterministic vector: encrypt a known plaintext with a known password using the reference algorithm, hardcode the ciphertext, assert we recover the plaintext.

`tests/zipcrypto_test.cpp`:
```cpp
#include "core/zipcrypto.hpp"
#include <cstdio>
#include <cstdint>
#include <vector>
using namespace mllfs;
// Reference vector: password "test", plaintext {0x00..0x07}, produced by the canonical
// PKWARE encrypt (info-zip). Ciphertext bytes below are the encryptor output.
int main() {
    const char* pw = "test";
    const std::vector<std::uint8_t> plain  = {0,1,2,3,4,5,6,7};
    const std::vector<std::uint8_t> cipher = {/* FILL from reference encryptor in Step 2 */};
    ZipCrypto zc(pw);
    for (std::size_t i = 0; i < cipher.size(); ++i) {
        std::uint8_t got = zc.decryptByte(cipher[i]);
        if (got != plain[i]) { std::printf("byte %zu: got %02x want %02x\n", i, got, plain[i]); return 1; }
    }
    return 0;
}
```

- [ ] **Step 2: Generate the reference ciphertext** with a throwaway Python (canonical algorithm) and paste the bytes into the test:

```bash
python3 - <<'PY'
CRC=[0]*256
for n in range(256):
    c=n
    for _ in range(8): c=(0xEDB88320^(c>>1)) if c&1 else c>>1
    CRC[n]=c
def crc32(c,b): return CRC[(c^b)&0xff]^(c>>8)
k=[305419896,591751049,878082192]
def upd(b):
    k[0]=crc32(k[0],b)
    k[1]=(k[1]+(k[0]&0xff))&0xffffffff
    k[1]=(k[1]*134775813+1)&0xffffffff
    k[2]=crc32(k[2],(k[1]>>24)&0xff)
def dec_byte():  # keystream byte
    t=(k[2]|2)&0xffff
    return ((t*(t^1))>>8)&0xff
for ch in b"test": upd(ch)
plain=bytes(range(8)); out=[]
for p in plain:
    c=p^dec_byte(); out.append(c); upd(p)   # encrypt: cipher=plain^ks, then update with PLAINTEXT
print(", ".join(f"0x{b:02x}" for b in out))
PY
```
Paste the printed list into `cipher = {...}`.

- [ ] **Step 3: Run red**: `Run: cd mll_fs/faithful && cmake --build --preset mac-native-tests && ctest --preset mac-native-tests -R zipcrypto`. Expected: FAIL (stub returns cipher unchanged).

- [ ] **Step 4: Implement** the cipher in `zipcrypto.cpp`:
```cpp
#include "core/zipcrypto.hpp"
namespace mllfs {
static std::uint32_t crc32Tab(std::uint32_t c, std::uint8_t b) {
    c ^= b;
    for (int i = 0; i < 8; ++i) c = (c & 1) ? (0xEDB88320u ^ (c >> 1)) : (c >> 1);
    return c; // NB: table-free per-byte; matches PKWARE's crc32(crc,b) = TAB[(crc^b)&0xff]^(crc>>8)
}
// PKWARE uses TAB[(crc^b)&0xff] ^ (crc>>8). Implement it that exact way to be bit-faithful:
static std::uint32_t crc32Byte(std::uint32_t crc, std::uint8_t b) {
    static std::uint32_t TAB[256]; static bool init = false;
    if (!init) { for (int n = 0; n < 256; ++n) { std::uint32_t c = n;
        for (int k = 0; k < 8; ++k) c = (c & 1) ? (0xEDB88320u ^ (c >> 1)) : (c >> 1); TAB[n] = c; } init = true; }
    return TAB[(crc ^ b) & 0xff] ^ (crc >> 8);
}
ZipCrypto::ZipCrypto(const char* password) : k0_(305419896u), k1_(591751049u), k2_(878082192u) {
    for (const char* p = password; p && *p; ++p) updateKeys(static_cast<std::uint8_t>(*p));
}
void ZipCrypto::updateKeys(std::uint8_t plain) {
    k0_ = crc32Byte(k0_, plain);
    k1_ = (k1_ + (k0_ & 0xff)) & 0xffffffffu;
    k1_ = (k1_ * 134775813u + 1u) & 0xffffffffu;
    k2_ = crc32Byte(k2_, static_cast<std::uint8_t>((k1_ >> 24) & 0xff));
}
std::uint8_t ZipCrypto::decryptByte(std::uint8_t cipher) {
    std::uint16_t t = static_cast<std::uint16_t>((k2_ | 2) & 0xffff);
    std::uint8_t ks = static_cast<std::uint8_t>((t * (t ^ 1)) >> 8);
    std::uint8_t plain = static_cast<std::uint8_t>(cipher ^ ks);
    updateKeys(plain);
    return plain;
}
} // namespace mllfs
```
(Delete the unused `crc32Tab`.)

- [ ] **Step 5: Wire test into CMake** (append to `tests/CMakeLists.txt`):
```cmake
add_executable(zipcrypto_test zipcrypto_test.cpp)
target_link_libraries(zipcrypto_test PRIVATE mllfs_core)
add_test(NAME zipcrypto COMMAND zipcrypto_test)
```

- [ ] **Step 6: Run green**: `ctest --preset mac-native-tests -R zipcrypto`. Expected: PASS.

- [ ] **Step 7: Commit**: `git commit -am "feat(mll_fs): traditional PKWARE ZipCrypto decrypt (core, TDD)"`

### Task 3: `inflate` — raw-DEFLATE decode via miniz

**Files:**
- Create/Modify: `src/core/inflate.hpp`, `src/core/inflate.cpp`
- Test: `tests/inflate_test.cpp`; Modify `tests/CMakeLists.txt`

`inflate.hpp`:
```cpp
#pragma once
#include <cstdint>
#include <vector>
namespace mllfs {
// Raw DEFLATE decode (no zlib/gzip header) — the format zip stores (Defl:N).
// Throws std::runtime_error on malformed input or size mismatch.
std::vector<std::uint8_t> inflateRaw(const std::uint8_t* data, std::size_t size,
                                     std::size_t expectedOut);
} // namespace mllfs
```

- [ ] **Step 1: Failing test** — deflate a known buffer with Python `zlib` (raw, `wbits=-15`), embed compressed bytes, assert `inflateRaw` recovers the original.

```bash
python3 - <<'PY'
import zlib
data=b"The quick brown fox jumps over the lazy dog.\n"*4
co=zlib.compressobj(9, zlib.DEFLATED, -15); c=co.compress(data)+co.flush()
print("orig len", len(data)); print(", ".join(f"0x{b:02x}" for b in c))
PY
```
`tests/inflate_test.cpp` embeds the compressed array + expected original string; asserts equality.

- [ ] **Step 2: Run red** (stub throws). Expected FAIL.

- [ ] **Step 3: Implement** via miniz `tinfl` (raw). `inflate.cpp`:
```cpp
#include "core/inflate.hpp"
#include "miniz.h"
#include <stdexcept>
namespace mllfs {
std::vector<std::uint8_t> inflateRaw(const std::uint8_t* data, std::size_t size, std::size_t expectedOut) {
    std::vector<std::uint8_t> out(expectedOut);
    mz_ulong outLen = static_cast<mz_ulong>(expectedOut);
    // tinfl with no zlib header: use the tinfl_decompress_mem_to_mem helper with 0 flags
    size_t n = tinfl_decompress_mem_to_mem(out.data(), out.size(), data, size, 0);
    if (n == TINFL_DECOMPRESS_MEM_TO_MEM_FAILED)
        throw std::runtime_error("inflateRaw: decode failed");
    if (n != expectedOut)
        throw std::runtime_error("inflateRaw: size mismatch");
    (void)outLen;
    out.resize(n);
    return out;
}
} // namespace mllfs
```
(Note: `tinfl_decompress_mem_to_mem` with flags `0` expects raw DEFLATE. If miniz was compiled with `MINIZ_NO_ZLIB_COMPATIBLE_NAMES`, the `tinfl_*` symbols remain available — verify at build.)

- [ ] **Step 4: Wire + run green** (`-R inflate`). Expected PASS.
- [ ] **Step 5: Commit**: `git commit -am "feat(mll_fs): raw-DEFLATE inflate via vendored miniz (core, TDD)"`

### Task 4: `zip_archive` — EOCD + central-directory parse

**Files:** `src/core/zip_archive.{hpp,cpp}`; `tests/zip_archive_test.cpp`; CMake.

`zip_archive.hpp`:
```cpp
#pragma once
#include <cstdint>
#include <string>
#include <vector>
namespace mllfs {
struct ZipEntry {
    std::string  name;            // as stored (forward slashes, may end with '/')
    std::uint16_t method = 0;     // 0=stored, 8=deflate
    std::uint16_t flags  = 0;     // bit0 => encrypted (ZipCrypto)
    std::uint32_t crc32  = 0;
    std::uint32_t compSize = 0;
    std::uint32_t uncompSize = 0;
    std::uint32_t localHeaderOffset = 0;
    bool isDir() const { return !name.empty() && name.back() == '/'; }
    bool encrypted() const { return (flags & 0x1) != 0; }
};
// Parse the central directory of an in-memory ZIP image. Throws std::runtime_error if
// the End-Of-Central-Directory record isn't found or the directory is malformed.
std::vector<ZipEntry> parseCentralDirectory(const std::uint8_t* zip, std::size_t size);
} // namespace mllfs
```

- [ ] **Step 1: Failing test** — build a tiny zip in the test setup with Python `zipfile` (2 files, one stored dir), read it into memory, assert entry count/names/methods/sizes.
```bash
python3 - <<'PY'
import zipfile,io
buf=io.BytesIO()
z=zipfile.ZipFile(buf,'w',zipfile.ZIP_DEFLATED)
z.writestr('dir/',''); z.writestr('dir/a.txt',b'hello'); z.writestr('b.bin',b'\x00\x01\x02'*10)
z.close()
data=buf.getvalue(); open('/tmp/tiny.zip','wb').write(data)
print(len(data))
PY
```
The test may read `/tmp/tiny.zip` if present, else embed a committed fixture `tests/data/tiny.zip`. Prefer a committed fixture (`tests/data/tiny.zip`) so the test is hermetic. Assert: 3 entries; `dir/` isDir; `dir/a.txt` method=8 uncompSize=5; `b.bin` present.

- [ ] **Step 2: Run red.** Expected FAIL.
- [ ] **Step 3: Implement** EOCD scan (signature `0x06054b50`, search last 64KB+22 backwards) → central-dir offset/count → walk central-dir records (signature `0x02014b50`), reading little-endian fields per the ZIP spec (method @16, flags @8, crc @16, compSize @20, uncompSize @24, name length @28, extra @30, comment @32, local header offset @42, name follows). Bounds-check every read.
- [ ] **Step 4: Wire + run green.** **Step 5: Commit.**

### Task 5: `pak_reader` — open pak + read entry (decrypt + inflate)

**Files:** `src/core/pak_reader.{hpp,cpp}`; `tests/pak_read_selftest.cpp`; CMake. This is the module's heart.

`pak_reader.hpp`:
```cpp
#pragma once
#include "core/zip_archive.hpp"
#include <cstdint>
#include <map>
#include <optional>
#include <string>
#include <vector>
namespace mllfs {
// A mounted .pak (ZipCrypto+Deflate ZIP). Reimplements mll::fs::zip_sub_fs's read path.
class PakReader {
public:
    // Loads and parses the central directory. Throws std::runtime_error on bad archive.
    PakReader(std::vector<std::uint8_t> image, std::string password);
    static PakReader openFile(const std::string& path, const std::string& password);

    bool fileExists(const std::string& name) const;          // exact stored name, non-dir
    std::optional<std::uint32_t> fileSize(const std::string& name) const; // uncompressed size
    // Read + decrypt + inflate a file entry to plaintext bytes. Throws if not found,
    // CRC mismatch, or a wrong password (12-byte header check fails).
    std::vector<std::uint8_t> readFile(const std::string& name) const;
    const std::vector<ZipEntry>& entries() const { return entries_; }
private:
    std::vector<std::uint8_t> image_;
    std::string password_;
    std::vector<ZipEntry> entries_;
    std::map<std::string, std::size_t> index_;  // name -> entries_ idx
};
} // namespace mllfs
```

Read algorithm (`readFile`): find entry → seek `localHeaderOffset`, parse local header (sig `0x04034b50`) to get name+extra lengths → data starts after them → if encrypted: first 12 bytes are the ZipCrypto header (decrypt them; the 12th decrypted byte must equal `(flags&0x8) ? (dosTime>>8)&0xff : (crc32>>24)&0xff` — verifies password) → decrypt the remaining `compSize-12` bytes → if method 8 inflate to `uncompSize`, else copy → verify CRC-32 equals `entry.crc32` → return.

- [ ] **Step 1: Failing self-test** — build a **crafted encrypted zip in the test** (Python `pyminizip`/`zipfile` doesn't do ZipCrypto encrypt reliably; instead use the classic `zip -e` CLI or produce it in Python with the encrypt routine from Task 2). Commit as `tests/data/enc_tiny.pak` (created once):
```bash
python3 tools/make_enc_zip.py   # small helper that writes an encrypted+deflated zip with pw "pw123"
```
Provide `tools/make_enc_zip.py` (uses the Task-2 encrypt + Python zlib deflate + hand-written zip records) OR the simpler route:
```bash
printf 'hello mll_fs\n' > /tmp/f.txt
cd /tmp && zip -e -P pw123 enc_tiny.zip f.txt   # -e prompts; use: zip -P pw123 --password... ; if zip lacks -P use the python helper
cp /tmp/enc_tiny.zip <repo>/mll_fs/faithful/tests/data/enc_tiny.pak
```
`pak_read_selftest.cpp`: load `tests/data/enc_tiny.pak` (path via argv[1]), `PakReader::openFile(path,"pw123")`, assert `readFile("f.txt")` == `"hello mll_fs\n"`, and `fileExists`/`fileSize` correct.

- [ ] **Step 2: Run red.** Expected FAIL.
- [ ] **Step 3: Implement** `pak_reader.cpp` per the algorithm above (reuse `parseCentralDirectory`, `ZipCrypto`, `inflateRaw`; CRC-32 via the same table as zipcrypto — factor a `crc32(buf)` helper into a small `crc32.hpp` used by both, DRY).
- [ ] **Step 4: Wire test** (`add_test(NAME pak_read_selftest COMMAND pak_read_selftest ${CMAKE_CURRENT_SOURCE_DIR}/data/enc_tiny.pak)`). **Run green. Commit.**

### Task 6: `fs_path` — path normalization

**Files:** `src/core/fs_path.{hpp,cpp}`; `tests/fs_path_test.cpp`; CMake.

Reproduce `mll::fs::fs_path` semantics **as documented in RECON.md** (do not guess — the exact rules come from `analyzeRawData` in Task 0). Interface:
```cpp
#pragma once
#include <string>
#include <vector>
namespace mllfs {
// Mirrors mll::fs::fs_path: a path normalized into components. Exact normalization
// (separators, case, '.'/'..', trailing sep) per recon/RECON.md.
class FsPath {
public:
    FsPath() = default;
    explicit FsPath(const std::string& raw);   // == fs_path(const char*)/(basic_string) ctors
    const std::vector<std::string>& components() const { return parts_; }
    std::string toStr() const;                  // == fs_path::to_str (join)
    std::size_t length() const { return parts_.size(); }
    // front/back/pop_front/pop_back/clear per the exports, as needed by iteration.
private:
    std::vector<std::string> parts_;
    void analyze(const std::string& raw);       // == analyzeRawData
};
} // namespace mllfs
```
- [ ] **Steps:** failing test with cases from RECON.md (e.g. `"a\\b/c"` → `[a,b,c]`; trailing sep; empty; `.`/`..` if the original collapses them — **only encode what RECON.md confirms**; mark unconfirmed cases as pending, to be pinned by the direct-call oracle in Task 10). Run red → implement `analyze` → run green → commit. If RECON.md is ambiguous on a rule, leave that rule's test out and add a note that Task 10's direct-call oracle resolves it — never invent behavior.

### Task 7: `mask` — file-mask glob

**Files:** `src/core/mask.{hpp,cpp}`; `tests/mask_test.cpp`; CMake.
```cpp
#pragma once
#include <string>
namespace mllfs {
// Mirrors mll::fs::mask_regex: a DOS-style mask ('*','?') matched against names.
// Translation + case sensitivity per recon/RECON.md.
class Mask {
public:
    explicit Mask(const std::string& mask);
    bool isValid() const;                 // == mask_regex::is_valid
    bool matches(const std::string& name) const;
private:
    std::string pattern_;                 // compiled form
    bool valid_ = true;
};
} // namespace mllfs
```
- [ ] **Steps:** failing test (`*.act` matches `ann.act`, not `ann.seng`; `?` single char; case per recon). Implement translating `*`→`.*`, `?`→`.`, escaping regex metachars, then `std::regex` match. Run red→green→commit. As with fs_path, only assert rules RECON.md confirms; defer edges to the direct-call oracle.

---

## Phase 2 — Build (mingw) + Windows DLL facade

### Task 8: Windows DLL facade + mingw build

**Files:** `src/win32/dll_main.cpp`, `src/win32/mllfs_api.{hpp,cpp}`.

The faithful Windows artifact is a reimplemented `mll_fs.dll` exposing a **clean C++ facade** over core (a `mll::fs::system`-shaped API: mount a pak, open/read/exists/size/iterate). **Note explicitly in the README:** this pass reproduces *behavior*, not the exact STLport-mangled export table — ABI-exact export reproduction (so the original `kdgame.exe` could load our DLL) is a later Track-A-completeness task, tracked in the README's "Not yet faithful" section.

- [ ] **Step 1:** `mllfs_api.hpp/.cpp` — a small facade (namespaced `mllfs::win` or `mll::fs`) delegating to `PakReader`/`FsPath`/`Mask`. `dll_main.cpp` — `BOOL WINAPI DllMain(...) { return TRUE; }`.
- [ ] **Step 2: Build the Windows DLL:**
```bash
cd mll_fs/faithful && ./build.sh win-mingw-debug
file build/win-mingw-debug/mll_fs.dll   # expect: PE32 DLL (i686)
i686-w64-mingw32-objdump -p build/win-mingw-debug/mll_fs.dll | grep 'DLL Name'  # self-contained (kernel32 only)
```
Expected: builds clean, PE32 x86 DLL, no dependency on stlport/boost/zlib (miniz vendored, static libstdc++).
- [ ] **Step 3: Commit**: `git commit -am "feat(mll_fs): Windows DLL facade + mingw build (behavioral, not ABI-exact)"`

---

## Phase 3 — Differential oracle

### Task 9: Oracle Stage 1 — ABI map

**Files:** `mll_fs/faithful/oracle/map/mll_fs.json`; `mll_fs/faithful/oracle/README.md`.

- [ ] **Step 1:** Emit the map with `tools/ida_dump.py` MAP_EMIT. Because these are thiscall C++ methods with STL args, use MAP_NOTES to record arg ABI honestly:
```bash
cp "/Volumes/T7/Games/ParadiseCrackedRemaster/mll_fs.dll" /tmp/mll_fs.dll
TARGET=/tmp/mll_fs.dll MAP_OUT=mll_fs/faithful/oracle/map/mll_fs.json MAP_BINARY=mll_fs.dll \
  MAP_TARGETS='zip_ctor=0xF3F0,r_open_file=0xFF30,file_exists=0xFC70,file_size=0xFCF0,is_dir=0xFD80,new_iterator=0xFEB0,fs_path_cstr=0x49C0,fs_path_analyze=0x4F10,mask_ctor=0x8020,mask_is_valid=0x8F30,system_instance=0xA820,system_make=0xA830' \
  MAP_NOTES='zip_ctor=thiscall(this, const _STL::basic_string* path, const _STL::basic_string* password)|r_open_file=thiscall(this,const fs_path*,bool) -> auto_ptr<istream> via hidden RVO ptr|fs_path_cstr=thiscall(this,const char*) — preferred entry to avoid building STL strings|mask_ctor=thiscall(this,const _STL::basic_string*)' \
  .venv-ida/bin/python tools/ida_dump.py
```
- [ ] **Step 2:** Validate the emitted `cc`/args against RECON.md; every entry whose ABI isn't fully resolved gets a `caveat`. Commit `mll_fs.json` + a first `oracle/README.md` (adapt from `Options/faithful/oracle/README.md`, DLL/direct-call transport).

### Task 10: Oracle Stage 2 — direct-call harness (wine) for behavioral edges

> **Fallback (per HANDOFF):** if the C++/thiscall/STLport direct-call proves too heavy, this task narrows to *only* what `Data_unpacked/` can't cover, and any op that can't be driven reliably is **deferred honestly** (recorded caveat, skipped), never faked. The Task-11 `Data_unpacked` oracle already validates the whole read path independently, so the module is fully verified even if this task is reduced.

**Files:** `oracle/harness/direct_call/harness.cpp`, `oracle/harness/direct_call/build.sh`, `oracle/harness/fuzz.py`, `oracle/harness/capture.py`, `tests/oracle_replay_test.cpp`, goldens under `tests/golden/mll_fs/`.

- [ ] **Step 1:** `harness.cpp` — a mingw-built **Windows exe** that:
  - `LoadLibraryA("mll_fs.dll")` (the ORIGINAL), `GetProcAddress` the mangled exports named in the map.
  - Constructs an STLport `basic_string` for args — either by calling stlport.dll's exported string ctor, or by replicating the struct layout confirmed in RECON.md (decompile one string-taking method to see it). Prefer the `fs_path(const char*)` and other `const char*` entries where they exist to avoid building STL strings.
  - For each fuzzed input, calls the export (thiscall via `__thiscall`/asm shim or MSVC `__thiscall` calling convention) and prints the result as one JSON line (path components / to_str, mask match bool, exists/size, iteration order list, not-found behavior).
  Build with `oracle/harness/direct_call/build.sh` (mingw i686; link nothing — resolves the original DLL + its deps at runtime).
- [ ] **Step 2:** `fuzz.py` — deterministic (seed 1337) inputs: raw paths (mixed separators, trailing sep, `.`/`..`, empty, unicode), masks (`*.act`, `?`, nested), real entry names from `kdr_scripts.pak`, and missing names.
- [ ] **Step 3:** `capture.py` — copy the original `mll_fs.dll` + `stlport.dll` + `boost_regex.dll` + `zlib.dll` + `msvcr110` into a wine dir with the harness, run each fuzz case under wine, collect JSON → one golden per case under `tests/golden/mll_fs/<op>/<case>/expected.json`. **Verify** (capture twice, `diff -r`) because wine is flaky. Commit goldens.
- [ ] **Step 4:** `tests/oracle_replay_test.cpp` — native ctest: for each golden, run OUR `FsPath`/`Mask`/`PakReader` on the recorded input and compare to `expected.json` (functional compare). A labeled `_selftest` fixture proves the harness. `SKIP_RETURN_CODE 2` when goldens absent. Sabotage-check the comparator (flip a value → must fail).
- [ ] **Step 5: Commit** each sub-step.

### Task 11: Oracle — byte-exact vs `Data_unpacked/` (primary)

**Files:** `tests/data_unpacked_oracle_test.cpp`; CMake.

This is the strongest oracle and needs no VM/wine/Frida — just the paks + unpacked tree (env-gated).

- [ ] **Step 1: Failing test** — `data_unpacked_oracle_test.cpp`:
  - Read `KDR_PAK_DIR` / `KDR_UNPACKED_DIR` (defaults above). If unreadable → print "skipped: paks unavailable", `return 2`.
  - For a **deterministic sample** across paks (start with all of `kdr_scripts.pak`: for each non-dir entry, `PakReader::readFile(name)` and byte-compare to `KDR_UNPACKED_DIR/kdr_scripts/<name>`). Report count + first mismatch (name, sizes, first differing offset). `return 1` on any mismatch, `0` if all match, `2` if zero cases.
  - Keep the sample bounded and `log` the cap (e.g. "verified 216/216 entries of kdr_scripts.pak"). Optionally extend to N random-but-seeded entries from the big paks.
```cpp
// sketch
#include "core/pak_reader.hpp"
#include <filesystem>
#include <fstream>
namespace fs = std::filesystem;
// ... read env, openFile(pakDir/"kdr_scripts.pak", PW), iterate entries(), compare bytes to
//     unpackedDir/"kdr_scripts"/name; the unpacked tree strips the pak name prefix per Data_unpacked layout.
```
  (Confirm the `Data_unpacked/` layout: `Data_unpacked/kdr_scripts/Scripts/...` — verify the prefix mapping in Step 1 by listing both.)
- [ ] **Step 2: Run** on this machine (T7 mounted): expected PASS (all bytes match) — this is the milestone that proves the reimpl is faithful. If mismatches: `systematic-debugging`.
- [ ] **Step 3: Wire** with `SKIP_RETURN_CODE 2`; on a machine without T7 it skips cleanly.
- [ ] **Step 4: Commit**: `git commit -am "test(mll_fs): byte-exact oracle vs Data_unpacked (kdr_scripts.pak, 216/216)"`

---

## Phase 4 — Verify + finish

### Task 12: README, divergences, HANDOFF, branch finish

**Files:** `mll_fs/faithful/README.md`, `mll_fs/faithful/tests/golden/mll_fs/KNOWN_DIVERGENCES.md`, `HANDOFF.md`.

- [ ] **Step 1:** `README.md` — module overview (what mll_fs is), architecture (core vs win32), how to build (both presets) + test + run the oracle, the "Not yet faithful" section (ABI-exact export table; pak *writing* `w_open_file`; `cache`/`fs_guider`), and the two-oracle story.
- [ ] **Step 2:** `KNOWN_DIVERGENCES.md` — any tolerated artifact (expect none for byte-exact reads; note if a fs_path/mask edge is host-locale-sensitive).
- [ ] **Step 3: Full green run:**
```bash
cd mll_fs/faithful && cmake --preset mac-native-tests && cmake --build --preset mac-native-tests
ctest --preset mac-native-tests --output-on-failure
./build.sh win-mingw-debug   # DLL builds
```
Expected: all native tests pass (unit + selftests + `data_unpacked` green; `oracle_replay` green or cleanly skipped); Windows DLL builds.
- [ ] **Step 4:** `superpowers:verification-before-completion` then `superpowers:finishing-a-development-branch` (merge/PR to main). Update `HANDOFF.md` (mll_fs done; next module per bottom-up order = `mll_core`/`Storage` or `vis`).

---

## Self-Review

**Spec coverage:** recon (T0) · core reimpl of read path: zipcrypto (T2), inflate (T3), zip parse (T4), pak read (T5), fs_path (T6), mask (T7) · build mac+win presets (T1, T8) · tests (unit T2–T7, selftest T5, both oracles T10/T11) · oracle map (T9) · finish (T12). The user's explicit asks — project subdir like Options, mac/win build profiles, tests — are T1 (skeleton+presets), T8 (win DLL), T2–T7/T10/T11 (tests). Covered.

**Placeholder scan:** the Task-1 "minimal real stubs" are the one soft spot — they must compile and throw `std::logic_error("unimplemented")`, not be empty; each is replaced with a real impl+test in its task (no stub survives past its task). ZipCrypto/inflate reference vectors are generated by the inlined Python, not hand-waved.

**Type consistency:** `PakReader`/`ZipEntry`/`FsPath`/`Mask`/`ZipCrypto`/`inflateRaw`/`parseCentralDirectory` names are used consistently across tasks. CRC-32 is shared (`crc32.hpp`) between zipcrypto and pak_reader (DRY). Env vars `KDR_PAK_DIR`/`KDR_UNPACKED_DIR` consistent.

**Risks:** (1) direct-call C++/thiscall/STLport (T10) is the hard part — mitigated by the byte-exact `Data_unpacked` oracle (T11) fully validating the read path independently, and by T10's honest-defer fallback. (2) `Data_unpacked/` prefix→entry mapping must be confirmed empirically in T11 Step 1. (3) miniz `tinfl` raw-flag behavior verified in T3.
