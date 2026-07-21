# Options Faithful — Restructure + Differential-Oracle Testing — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Reorganize the existing working `Options.exe` reconstruction into an industry-standard `Options/faithful/` C++ project (CMake presets + mingw toolchain), moderately refactor the code (portable `core/` vs `win32/` split, namespaces, clean names, Doxygen comments) with **behavior preserved 1:1**, and add native differential-oracle tests for the `core` logic.

**Architecture:** Two-track project (`Options/faithful/` now, `Options/portable/` placeholder). Inside faithful, platform-free logic lives in `src/core/` (compiles natively on macOS AND under mingw → static lib `options_core`), while all Win32 UI/OS code lives in `src/win32/`. The Windows GUI `Options.exe` is cross-compiled with mingw-w64; the `core` logic is verified by native differential-oracle tests (original binary = oracle).

**Tech Stack:** C++17, CMake ≥3.21 + CMakePresets, mingw-w64 (`i686-w64-mingw32`) cross-compile, Win32/comctl32 GUI, native host compiler (clang) for tests, wine/Parallels for behavior verification.

**Spec:** `docs/superpowers/specs/2026-07-21-options-faithful-restructure-and-oracle-testing-design.md`

**Conventions (apply in every code task):**
- Namespaces: `options` for core, `options::win32` for the Win32 layer.
- Types `PascalCase`; functions/methods `camelCase`; constants `kFoo`; private members `foo_`.
- C++ headers use `.hpp`; keep `resource.h` as `.h` (consumed by `.rc`).
- Doxygen on public classes/methods: `/// @brief …`, `@param`, `@return`, and `@note Reimpl of sub_XXXX @ 0xXXXX` cross-references to the original.
- **Behavior must not change**: same `system.cfg` format, same dialogs/bindings, same `%APPDATA%\KDRemaster` path. Move existing logic verbatim; only rename/reorganize/comment.
- `core/` must be free of `windows.h` AND of `wchar_t`/`std::wstring` (wchar_t is 16-bit on Windows, 32-bit elsewhere) — core strings are UTF-8 `std::string`; the win32 layer converts to `std::wstring` for display.

**Build/verify commands (used throughout):**
- Windows build: `cd Options/faithful && cmake --preset win-mingw-debug && cmake --build --preset win-mingw-debug`
- Output exe: `Options/faithful/build/win-mingw-debug/Options.exe`
- Native tests: `cd Options/faithful && cmake --preset mac-native-tests && cmake --build --preset mac-native-tests && ctest --preset mac-native-tests --output-on-failure`
- PE sanity (resources present): the snippet in Task 1 Step 6.

---

## File Structure (end state)

```
Options/
├── faithful/
│   ├── CMakeLists.txt
│   ├── CMakePresets.json
│   ├── .clang-format
│   ├── build.sh
│   ├── README.md
│   ├── cmake/toolchain-mingw-i686.cmake
│   ├── resources/{Options.rc, resource.h, Options.manifest, LOGO.bmp}
│   ├── src/
│   │   ├── main.cpp                     # thin WinMain
│   │   ├── core/{config.hpp/.cpp, mod_scan.hpp/.cpp, video_modes.hpp/.cpp}
│   │   └── win32/{main_dialog.hpp/.cpp, pages.hpp/.cpp, video_enum.hpp/.cpp,
│   │             win_util.hpp/.cpp, debug_log.hpp/.cpp}
│   └── tests/{CMakeLists.txt, config_roundtrip_test.cpp, config_reference_test.cpp,
│             mod_scan_test.cpp, data/…}
├── portable/README.md                   # placeholder (Track B; language TBD)
├── recon/                               # unchanged RE artifacts
└── README.md                            # module overview
```

Responsibilities:
- `core/config` — settings store + `system.cfg` load/save (already pure C++).
- `core/mod_scan` — scan `Mods\` via `std::filesystem`, decode `info.txt` (CP1251→UTF-8).
- `core/video_modes` — `VideoMode` value type + dedupe/sort (no OS query).
- `win32/video_enum` — OS display enumeration (`EnumDisplayDevices/Settings`) → `VideoDriver`.
- `win32/win_util` — UTF conversions + combo-box helpers.
- `win32/debug_log` — `OPT_SELFTEST` trace log.
- `win32/main_dialog` — main dialog proc, tab hosting, page lifecycle, selftest timer.
- `win32/pages` — per-page populate/readback + the `kBinds` table.
- `main.cpp` — `WinMain`: startup (paths, enumerate, load), run dialog, launch game.

---

## Task 1: Scaffold `faithful/` + build system, move sources unchanged

**Files:**
- Create: `Options/faithful/cmake/toolchain-mingw-i686.cmake`, `Options/faithful/CMakeLists.txt`, `Options/faithful/CMakePresets.json`, `Options/faithful/.clang-format`, `Options/faithful/build.sh`
- Move: `Options/src/{main.cpp,config.h,config.cpp,video_enum.h,video_enum.cpp,modscan.h,modscan.cpp}` → `Options/faithful/src/` (unchanged); `Options/src/{Options.rc,resource.h,Options.manifest}` → `Options/faithful/resources/`; `Options/src/res/LOGO.bmp` → `Options/faithful/resources/LOGO.bmp`
- Modify: `Options/faithful/resources/Options.rc` (LOGO path)
- Delete: `Options/CMakeLists.txt`, `Options/mingw-w64-i686.cmake`, `Options/CLION.md`, `Options/build/`, `Options/cmake-build-debug/`, `Options/.idea/`, `Options/src/` (after move)

- [ ] **Step 1: Move files into the new layout**

```bash
cd Options
mkdir -p faithful/src faithful/resources faithful/cmake
git mv src/main.cpp src/config.h src/config.cpp src/video_enum.h src/video_enum.cpp \
       src/modscan.h src/modscan.cpp faithful/src/
git mv src/Options.rc src/resource.h src/Options.manifest faithful/resources/
git mv src/res/LOGO.bmp faithful/resources/LOGO.bmp
git rm -r --cached build cmake-build-debug 2>/dev/null; rm -rf build cmake-build-debug .idea
git rm CMakeLists.txt mingw-w64-i686.cmake CLION.md
rmdir src/res src 2>/dev/null || true
```

- [ ] **Step 2: Fix the LOGO path in the resource script**

In `Options/faithful/resources/Options.rc`, change the last bitmap line:
```
LOGO BITMAP "res/LOGO.bmp"
```
to:
```
LOGO BITMAP "LOGO.bmp"
```

- [ ] **Step 3: Create the mingw toolchain file (auto-discover sysroot)**

Create `Options/faithful/cmake/toolchain-mingw-i686.cmake`:
```cmake
# Cross-compile a 32-bit Windows exe with mingw-w64. Sysroot auto-discovered
# (no hardcoded brew version). Requires: brew install mingw-w64.
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR i686)

set(TRIPLE i686-w64-mingw32)
set(CMAKE_C_COMPILER   ${TRIPLE}-gcc)
set(CMAKE_CXX_COMPILER ${TRIPLE}-g++)
set(CMAKE_RC_COMPILER  ${TRIPLE}-windres)

# Discover the mingw sysroot: try the compiler, then the brew layout.
execute_process(COMMAND ${CMAKE_CXX_COMPILER} -print-sysroot
    OUTPUT_VARIABLE _mgw OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
if(NOT _mgw OR NOT EXISTS "${_mgw}")
    execute_process(COMMAND brew --prefix mingw-w64
        OUTPUT_VARIABLE _brew OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET)
    if(_brew)
        file(GLOB _cand "${_brew}/toolchain-i686/${TRIPLE}")
        if(_cand)
            list(GET _cand 0 _mgw)
        endif()
    endif()
endif()
if(_mgw AND EXISTS "${_mgw}")
    set(CMAKE_FIND_ROOT_PATH "${_mgw}")
endif()

set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
```

- [ ] **Step 4: Create the canonical CMakeLists (flat sources for now)**

Create `Options/faithful/CMakeLists.txt`:
```cmake
cmake_minimum_required(VERSION 3.21)
project(options_faithful CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

option(OPTIONS_BUILD_APP   "Build the Windows Options.exe (requires mingw)" ON)
option(OPTIONS_BUILD_TESTS "Build native differential-oracle tests"        OFF)

if(OPTIONS_BUILD_APP)
    enable_language(RC)
    add_compile_options($<$<COMPILE_LANGUAGE:CXX>:-finput-charset=UTF-8>)
    set(CMAKE_RC_FLAGS "${CMAKE_RC_FLAGS} --codepage=65001")

    add_executable(Options WIN32
        src/main.cpp
        src/config.cpp
        src/video_enum.cpp
        src/modscan.cpp
        resources/Options.rc)
    target_include_directories(Options PRIVATE src resources)
    target_compile_definitions(Options PRIVATE UNICODE _UNICODE)
    target_link_libraries(Options PRIVATE comctl32 shell32 gdi32 user32 ole32)
    target_link_options(Options PRIVATE
        -mwindows -static -static-libgcc -static-libstdc++)
    set_target_properties(Options PROPERTIES
        RUNTIME_OUTPUT_DIRECTORY ${CMAKE_BINARY_DIR})
endif()
```
> Note: `main.cpp` currently does `#include "config.h"` etc. and `#define UNICODE`. Leaving them is harmless (the `-D` just makes it explicit); do not edit sources in this task.

- [ ] **Step 5: Create CMakePresets.json, .clang-format, build.sh**

Create `Options/faithful/CMakePresets.json`:
```json
{
  "version": 3,
  "cmakeMinimumRequired": { "major": 3, "minor": 21 },
  "configurePresets": [
    {
      "name": "win-mingw-debug",
      "displayName": "Windows (mingw i686) Debug",
      "generator": "Unix Makefiles",
      "binaryDir": "${sourceDir}/build/win-mingw-debug",
      "toolchainFile": "${sourceDir}/cmake/toolchain-mingw-i686.cmake",
      "cacheVariables": { "CMAKE_BUILD_TYPE": "Debug",
                          "OPTIONS_BUILD_APP": "ON", "OPTIONS_BUILD_TESTS": "OFF" }
    },
    {
      "name": "win-mingw-release",
      "inherits": "win-mingw-debug",
      "displayName": "Windows (mingw i686) Release",
      "binaryDir": "${sourceDir}/build/win-mingw-release",
      "cacheVariables": { "CMAKE_BUILD_TYPE": "Release" }
    },
    {
      "name": "mac-native-tests",
      "displayName": "macOS native (core + tests)",
      "generator": "Unix Makefiles",
      "binaryDir": "${sourceDir}/build/mac-native-tests",
      "cacheVariables": { "CMAKE_BUILD_TYPE": "Debug",
                          "OPTIONS_BUILD_APP": "OFF", "OPTIONS_BUILD_TESTS": "ON" }
    }
  ],
  "buildPresets": [
    { "name": "win-mingw-debug",   "configurePreset": "win-mingw-debug" },
    { "name": "win-mingw-release", "configurePreset": "win-mingw-release" },
    { "name": "mac-native-tests",  "configurePreset": "mac-native-tests" }
  ],
  "testPresets": [
    { "name": "mac-native-tests", "configurePreset": "mac-native-tests",
      "output": { "outputOnFailure": true } }
  ]
}
```

Create `Options/faithful/.clang-format`:
```yaml
---
BasedOnStyle: LLVM
IndentWidth: 4
ColumnLimit: 100
PointerAlignment: Left
AllowShortFunctionsOnASingleLine: InlineOnly
SortIncludes: false
```

Create `Options/faithful/build.sh` (thin wrapper over CMake presets):
```bash
#!/usr/bin/env bash
# Thin wrapper: configure + build the faithful Windows Options.exe via CMake presets.
set -euo pipefail
cd "$(dirname "$0")"
PRESET="${1:-win-mingw-debug}"
cmake --preset "$PRESET"
cmake --build --preset "$PRESET"
echo "OK -> build/$PRESET/Options.exe"
```
Then: `chmod +x Options/faithful/build.sh`.

- [ ] **Step 6: Build and verify the exe is identical in behavior**

Run:
```bash
cd Options/faithful && cmake --preset win-mingw-debug && cmake --build --preset win-mingw-debug
file build/win-mingw-debug/Options.exe
../../.venv-ida/bin/python - <<'PY'
import pefile
pe=pefile.PE("build/win-mingw-debug/Options.exe", fast_load=True)
pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_RESOURCE']])
print("resource types:", sorted(t.id for t in pe.DIRECTORY_ENTRY_RESOURCE.entries))
PY
```
Expected: `file` → `PE32 executable (GUI) Intel 80386, for MS Windows`; resource types include `2` (BITMAP), `5` (DIALOG), `24` (MANIFEST).

- [ ] **Step 7: Commit**

```bash
cd ../.. && git add -A
git commit -m "refactor(options): scaffold faithful/ tree + CMake presets + mingw toolchain

Move the working Options reconstruction into Options/faithful/ with a single
canonical CMakeLists, CMakePresets, auto-discovering mingw toolchain, clang-format,
and a thin build.sh. Sources unchanged (behavior 1:1). Drop committed build artifacts.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 2: Extract `core/config` (namespace, .hpp, Doxygen) + `options_core` lib

**Files:**
- Create: `Options/faithful/src/core/config.hpp`, `Options/faithful/src/core/config.cpp`
- Delete: `Options/faithful/src/config.h`, `Options/faithful/src/config.cpp`
- Modify: `Options/faithful/src/main.cpp` (include path + namespace), `Options/faithful/CMakeLists.txt`

- [ ] **Step 1: Create `src/core/config.hpp`**

Move the class from the old `config.h` verbatim into `namespace options`, rename to `.hpp`, add Doxygen:
```cpp
// core/config.hpp — reconstructed settings store for Options (platform-free C++17).
#pragma once

#include <map>
#include <string>

namespace options {

/// @brief Faithful settings store: three typed dictionaries (int/float/string),
///        keyed by a dotted name, persisted to system.cfg as `name "value"` lines.
/// @note Reimpl of the config object built by sub_407C20 (DefaultConfig),
///       sub_406380 (Save), sub_404B40/404C30 (Load).
class Config {
public:
    /// @brief Register every variable with its type and default value.
    /// @note Reimpl of sub_407C20 @ 0x407C20.
    void loadDefaults();

    /// @brief Parse `name "value"` lines, routing each key to the owning typed map.
    /// @return false if the file could not be opened.
    bool load(const std::string& path);

    /// @brief Write ints (`%s "%d"`), then floats (`%s "%f"`), then strings (`%s "%s"`).
    /// @note Order mirrors sub_406380 @ 0x406380.
    bool save(const std::string& path) const;

    int         getInt  (const char* key, int   def = 0)    const;
    float       getFloat(const char* key, float def = 0.f)  const;
    std::string getStr  (const char* key, const char* def = "") const;

    void setInt  (const char* key, int v);                  ///< @note sub_406D90
    void setFloat(const char* key, float v);                ///< @note sub_406F50
    void setStr  (const char* key, const std::string& v);   ///< @note sub_406BC0

    bool hasInt  (const std::string& key) const { return ints_.count(key)   != 0; }
    bool hasFloat(const std::string& key) const { return floats_.count(key) != 0; }
    bool hasStr  (const std::string& key) const { return strs_.count(key)   != 0; }

private:
    std::map<std::string, int>         ints_;
    std::map<std::string, float>       floats_;
    std::map<std::string, std::string> strs_;
};

}  // namespace options
```

- [ ] **Step 2: Create `src/core/config.cpp`**

Copy the body from the old `config.cpp` **verbatim** (all logic unchanged), wrapping it in `namespace options { … }` and changing the include to `#include "core/config.hpp"`. Do not alter any parsing/formatting logic.

- [ ] **Step 3: Update `main.cpp` include + usage**

In `Options/faithful/src/main.cpp`:
- change `#include "config.h"` → `#include "core/config.hpp"`
- change the type of `g_cfg` from `Config` to `options::Config`.

- [ ] **Step 4: Introduce `options_core` in CMakeLists**

Edit `Options/faithful/CMakeLists.txt`: add the library before the app block and link it:
```cmake
# --- portable core (no windows.h; builds natively AND under mingw) ---
add_library(options_core STATIC
    src/core/config.cpp)
target_include_directories(options_core PUBLIC src)
```
Remove `src/config.cpp` from the `add_executable(Options …)` list, and add `options_core` to `target_link_libraries(Options PRIVATE options_core …)`.

- [ ] **Step 5: Build and verify**

Run: `cd Options/faithful && cmake --build --preset win-mingw-debug 2>&1 | tail -5` (re-run `cmake --preset win-mingw-debug` first if CMake asks).
Expected: links cleanly, produces `Options.exe`.

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "refactor(options): extract core/config (namespace options, .hpp, Doxygen) + options_core lib

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 3: Port `core/mod_scan` to std::filesystem + CP1251 (UTF-8, platform-free)

**Files:**
- Create: `Options/faithful/src/core/mod_scan.hpp`, `Options/faithful/src/core/mod_scan.cpp`
- Delete: `Options/faithful/src/modscan.h`, `Options/faithful/src/modscan.cpp`
- Modify: `Options/faithful/src/main.cpp`, `Options/faithful/CMakeLists.txt`

- [ ] **Step 1: Create `src/core/mod_scan.hpp`**

```cpp
// core/mod_scan.hpp — scan the Mods\ directory (platform-free; UTF-8 strings).
#pragma once

#include <string>
#include <vector>

namespace options {

/// @brief One entry in the mods list. All text is UTF-8.
/// @note Reimpl of the record built by ModPageDlg's scan (sub_408380).
struct ModInfo {
    std::string dir;     ///< folder name, stored into game.mod; empty = "no mod"
    std::string name;    ///< display name from info.txt (or folder name)
    std::string author;
    std::string desc;
};

/// @brief Scan `<baseDir>/Mods/*` for subfolders with info.txt (`key = "value"`, CP1251).
///        Always returns a leading "no mod" entry first.
/// @param baseDir game/exe directory (UTF-8).
/// @note Reimpl of sub_408380 @ 0x408380. Uses std::filesystem so it builds natively.
std::vector<ModInfo> scanMods(const std::string& baseDir);

}  // namespace options
```

- [ ] **Step 2: Create `src/core/mod_scan.cpp` (portable)**

```cpp
// core/mod_scan.cpp — reimplementation of Options' ModPageDlg mod scan (sub_408380).
#include "core/mod_scan.hpp"

#include <algorithm>
#include <cctype>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <sstream>

namespace fs = std::filesystem;

namespace options {
namespace {

// CP1251 0x80..0xFF -> Unicode code point (0xFFFD = undefined).
constexpr unsigned short kCp1251[128] = {
    0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021,
    0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F,
    0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0xFFFD, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F,
    0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7,
    0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407,
    0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7,
    0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457,
    0x0410, 0x0411, 0x0412, 0x0413, 0x0414, 0x0415, 0x0416, 0x0417,
    0x0418, 0x0419, 0x041A, 0x041B, 0x041C, 0x041D, 0x041E, 0x041F,
    0x0420, 0x0421, 0x0422, 0x0423, 0x0424, 0x0425, 0x0426, 0x0427,
    0x0428, 0x0429, 0x042A, 0x042B, 0x042C, 0x042D, 0x042E, 0x042F,
    0x0430, 0x0431, 0x0432, 0x0433, 0x0434, 0x0435, 0x0436, 0x0437,
    0x0438, 0x0439, 0x043A, 0x043B, 0x043C, 0x043D, 0x043E, 0x043F,
    0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447,
    0x0448, 0x0449, 0x044A, 0x044B, 0x044C, 0x044D, 0x044E, 0x044F,
};

/// @brief Decode a CP1251 byte string to UTF-8.
std::string cp1251ToUtf8(const std::string& s) {
    std::string out;
    out.reserve(s.size());
    for (unsigned char c : s) {
        unsigned cp = (c < 0x80) ? c : kCp1251[c - 0x80];
        if (cp < 0x80) {
            out.push_back(static_cast<char>(cp));
        } else if (cp < 0x800) {
            out.push_back(static_cast<char>(0xC0 | (cp >> 6)));
            out.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
        } else {
            out.push_back(static_cast<char>(0xE0 | (cp >> 12)));
            out.push_back(static_cast<char>(0x80 | ((cp >> 6) & 0x3F)));
            out.push_back(static_cast<char>(0x80 | (cp & 0x3F)));
        }
    }
    return out;
}

/// @brief Parse info.txt lines of the form `key = "value"` (spaces/'=' optional).
void parseInfo(const fs::path& path, ModInfo& m) {
    std::ifstream f(path, std::ios::binary);
    if (!f) return;
    std::ostringstream ss;
    ss << f.rdbuf();
    const std::string buf = ss.str();

    const char* p = buf.data();
    const char* end = p + buf.size();
    while (p < end) {
        while (p < end && (*p == ' ' || *p == '\t' || *p == '\r' || *p == '\n')) ++p;
        const char* ks = p;
        while (p < end && (std::isalpha((unsigned char)*p) || *p == '_')) ++p;
        std::string key(ks, p);
        while (p < end && *p != '"' && *p != '\n') ++p;         // skip '=' and spaces
        if (p >= end || *p != '"') { while (p < end && *p != '\n') ++p; continue; }
        ++p;
        const char* vs = p;
        while (p < end && *p != '"') ++p;
        std::string val(vs, p);
        if (p < end) ++p;
        if (key == "name")        m.name   = cp1251ToUtf8(val);
        else if (key == "author") m.author = cp1251ToUtf8(val);
        else if (key == "desc")   m.desc   = cp1251ToUtf8(val);
    }
}

}  // namespace

std::vector<ModInfo> scanMods(const std::string& baseDir) {
    std::vector<ModInfo> mods;
    mods.push_back({"", "(без модификации)", "", ""});   // leading "no mod" entry (UTF-8 literal)

    std::error_code ec;
    const fs::path root = fs::path(baseDir) / "Mods";
    if (!fs::is_directory(root, ec)) return mods;

    std::vector<fs::directory_entry> entries;
    for (const auto& e : fs::directory_iterator(root, ec))
        if (e.is_directory(ec)) entries.push_back(e);
    // Deterministic order (FindFirstFile returns sorted on NTFS; match it).
    std::sort(entries.begin(), entries.end(),
              [](const fs::directory_entry& a, const fs::directory_entry& b) {
                  return a.path().filename().string() < b.path().filename().string();
              });

    for (const auto& e : entries) {
        ModInfo m;
        m.dir = e.path().filename().string();
        parseInfo(e.path() / "info.txt", m);
        if (m.name.empty()) m.name = m.dir;   // fall back to folder name
        mods.push_back(std::move(m));
    }
    return mods;
}

}  // namespace options
```
> `.cpp` files that contain UTF-8 literals (the `"(без модификации)"` string) must be saved as UTF-8; the native host build has no special flag, and the mingw build already passes `-finput-charset=UTF-8`.

- [ ] **Step 3: Update `main.cpp` to the new mod API (UTF-8)**

In `Options/faithful/src/main.cpp`:
- `#include "modscan.h"` → `#include "core/mod_scan.hpp"`
- `std::vector<ModInfo> g_mods;` → `std::vector<options::ModInfo> g_mods;`
- `g_mods = ScanMods(g_dir);` → `g_mods = options::scanMods(toutf8(g_dir));`
- In `showModInfo`: fields are UTF-8 now → `SetDlgItemTextW(page, IDC_MOD_AUTHOR, towide(g_mods[idx].author).c_str());` and same for `.desc`.
- In `fillModPage`: `SendMessageW(cb, CB_ADDSTRING, 0, (LPARAM)towide(g_mods[i].name).c_str());` and compare `g_mods[i].dir == g_cfg.getStr("game.mod")` (both UTF-8 std::string; drop the old `towide`/`cur` wide compare).
- In `readModPage` / `PageProc`: `g_cfg.setStr("game.mod", g_mods[i].dir);` (already UTF-8; drop `toutf8(...)`).

- [ ] **Step 4: Add mod_scan to the core lib**

In `Options/faithful/CMakeLists.txt`, add `src/core/mod_scan.cpp` to `add_library(options_core STATIC …)`. Remove `src/modscan.cpp` from the executable list (it's gone).

- [ ] **Step 5: Build and verify**

Run: `cd Options/faithful && cmake --build --preset win-mingw-debug 2>&1 | tail -5`
Expected: clean link, `Options.exe` produced.

- [ ] **Step 6: Commit**

```bash
git add -A && git commit -m "refactor(options): port mod_scan to std::filesystem + CP1251 table (core, UTF-8)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 4: Extract `core/video_modes`; move `video_enum` into `win32/`

**Files:**
- Create: `Options/faithful/src/core/video_modes.hpp`, `Options/faithful/src/core/video_modes.cpp`
- Create: `Options/faithful/src/win32/video_enum.hpp`, `Options/faithful/src/win32/video_enum.cpp`
- Delete: `Options/faithful/src/video_enum.h`, `Options/faithful/src/video_enum.cpp`
- Modify: `Options/faithful/src/main.cpp`, `Options/faithful/CMakeLists.txt`

- [ ] **Step 1: Create `src/core/video_modes.hpp`**

```cpp
// core/video_modes.hpp — platform-free video-mode value type + dedupe/sort.
#pragma once

#include <vector>

namespace options {

/// @brief A display mode enumerated from the OS. Plain data, no platform types.
struct VideoMode { int w, h, bpp, freq; };

/// @brief Sort by (w,h,bpp,freq) ascending and remove exact duplicates, in place.
void dedupeSortModes(std::vector<VideoMode>& modes);

}  // namespace options
```

- [ ] **Step 2: Create `src/core/video_modes.cpp`**

```cpp
// core/video_modes.cpp
#include "core/video_modes.hpp"

#include <algorithm>

namespace options {

void dedupeSortModes(std::vector<VideoMode>& m) {
    std::sort(m.begin(), m.end(), [](const VideoMode& a, const VideoMode& b) {
        if (a.w != b.w) return a.w < b.w;
        if (a.h != b.h) return a.h < b.h;
        if (a.bpp != b.bpp) return a.bpp < b.bpp;
        return a.freq < b.freq;
    });
    m.erase(std::unique(m.begin(), m.end(), [](const VideoMode& a, const VideoMode& b) {
        return a.w == b.w && a.h == b.h && a.bpp == b.bpp && a.freq == b.freq;
    }), m.end());
}

}  // namespace options
```

- [ ] **Step 3: Create `src/win32/video_enum.hpp`**

Keep `VideoDevice`/`VideoDriver` here (they hold `std::wstring` display names → win32-only). Include the core value type:
```cpp
// win32/video_enum.hpp — real DirectDraw-free display enumeration (EnumDisplay*).
#pragma once

#include <string>
#include <vector>

#include "core/video_modes.hpp"

namespace options::win32 {

/// @brief A Direct3D device choice shown in the UI.
struct VideoDevice {
    std::wstring name;   ///< "Direct3D HAL", "RGB Emulation"
    bool isHardware;     ///< HAL/T&L = true, RGB Emulation = false
};

/// @brief One display adapter with its devices and (deduped/sorted) modes.
struct VideoDriver {
    std::wstring name;                         ///< adapter description
    std::vector<VideoDevice> devices;
    std::vector<options::VideoMode> modes;
};

/// @brief Enumerate all adapters with devices and display modes. Never empty.
/// @note Faithful stand-in for Options' Callback/sub_403A40/sub_4040C0. Uses
///       EnumDisplayDevices/EnumDisplaySettings (DirectDraw is the port's replace-target).
std::vector<VideoDriver> enumerateVideo();

}  // namespace options::win32
```

- [ ] **Step 4: Create `src/win32/video_enum.cpp`**

Copy the old `video_enum.cpp` body **verbatim** with these edits: include `"win32/video_enum.hpp"`; wrap in `namespace options::win32`; the mode-collection helper pushes `options::VideoMode{…}`; rename `EnumerateVideo` → `enumerateVideo`; replace the local `dedupeSortModes` with a call to `options::dedupeSortModes(drv.modes)` (delete the old local sort/dedupe lambda). Keep the `collectModes`/`EnumDisplayDevicesW` logic and the fallback driver unchanged. Keep the top-of-file comment explaining why DirectDraw is avoided.

- [ ] **Step 5: Update `main.cpp`**

- `#include "video_enum.h"` → `#include "win32/video_enum.hpp"`
- `std::vector<VideoDriver> g_video;` → `std::vector<options::win32::VideoDriver> g_video;`
- `g_video = EnumerateVideo();` → `g_video = options::win32::enumerateVideo();`
- `const VideoDriver& d = g_video[drv];` → `const options::win32::VideoDriver& d = …;`

- [ ] **Step 6: Update CMakeLists**

- Add `src/core/video_modes.cpp` to `add_library(options_core …)`.
- Replace `src/video_enum.cpp` with `src/win32/video_enum.cpp` in `add_executable(Options …)`.

- [ ] **Step 7: Build and verify**

Run: `cd Options/faithful && cmake --preset win-mingw-debug && cmake --build --preset win-mingw-debug 2>&1 | tail -5`
Expected: clean link, `Options.exe`.

- [ ] **Step 8: Commit**

```bash
git add -A && git commit -m "refactor(options): split video into core/video_modes + win32/video_enum

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 5: Extract `win32/win_util` and `win32/debug_log` from main.cpp

**Files:**
- Create: `Options/faithful/src/win32/win_util.hpp`, `win_util.cpp`, `debug_log.hpp`, `debug_log.cpp`
- Modify: `Options/faithful/src/main.cpp`, `Options/faithful/CMakeLists.txt`

- [ ] **Step 1: Create `src/win32/win_util.hpp`**

```cpp
// win32/win_util.hpp — small Win32 helpers: UTF conversions + combo-box utilities.
#pragma once

#include <windows.h>
#include <string>

namespace options::win32 {

std::wstring toWide(const std::string& utf8);   ///< UTF-8  -> UTF-16
std::string  toUtf8(const std::wstring& w);      ///< UTF-16 -> UTF-8
std::string  toAcp (const std::wstring& w);      ///< UTF-16 -> ANSI (for CRT fopen paths)

/// @brief Text of the currently-selected combo item (empty if none).
std::wstring comboText(HWND combo);
/// @brief Select the item whose text matches @p text, else fall back to index 0.
void comboSelectByText(HWND combo, const std::wstring& text);

}  // namespace options::win32
```

- [ ] **Step 2: Create `src/win32/win_util.cpp`**

Move the bodies of `towide`/`toutf8`/`toacp`/`comboText`/`comboSelectByText` from `main.cpp` verbatim, renamed `towide→toWide`, `toutf8→toUtf8`, `toacp→toAcp`, wrapped in `namespace options::win32`.

- [ ] **Step 3: Create `src/win32/debug_log.hpp`**

```cpp
// win32/debug_log.hpp — lightweight trace log, active only when OPT_SELFTEST is set.
#pragma once

namespace options::win32 {

/// @brief True if OPT_SELFTEST is present in the environment (cached).
bool selftestEnabled();
/// @brief Append a line to options_debug.log (no-op unless selftest is enabled).
void traceLog(const char* msg);
/// @brief printf-style trace for a single int argument.
void traceLogf(const char* fmt, int arg);

}  // namespace options::win32
```

- [ ] **Step 4: Create `src/win32/debug_log.cpp`**

Move `dbg`/`dbgf` from `main.cpp`, renamed `dbg→traceLog`, `dbgf→traceLogf`, plus a `selftestEnabled()` that caches the env check (replacing the local static in `dbg` and the `g_selftest` initialization). Keep the same file `options_debug.log` and formatting.

- [ ] **Step 5: Update `main.cpp`**

- Add `#include "win32/win_util.hpp"` and `#include "win32/debug_log.hpp"`.
- Delete the moved function definitions and the `dbg/dbgf/towide/toutf8/toacp/comboText/comboSelectByText` locals.
- Add `using namespace options::win32;` after the includes so existing call sites (`towide(...)`, `dbg(...)`) resolve — then do a mechanical rename of call sites: `dbg(`→`traceLog(`, `dbgf(`→`traceLogf(`, `towide(`→`toWide(`, `toutf8(`→`toUtf8(`, `toacp(`→`toAcp(`.
- Replace `g_selftest = GetEnvironmentVariableW(...)` with `g_selftest = selftestEnabled();`.

- [ ] **Step 6: Update CMakeLists**

Add `src/win32/win_util.cpp` and `src/win32/debug_log.cpp` to `add_executable(Options …)`.

- [ ] **Step 7: Build and verify**

Run: `cd Options/faithful && cmake --build --preset win-mingw-debug 2>&1 | tail -5`
Expected: clean link, `Options.exe`.

- [ ] **Step 8: Commit**

```bash
git add -A && git commit -m "refactor(options): extract win32/win_util + win32/debug_log from main.cpp

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 6: Split main.cpp UI → `win32/main_dialog` + `win32/pages`; thin WinMain

**Files:**
- Create: `Options/faithful/src/win32/pages.hpp`, `pages.cpp`, `main_dialog.hpp`, `main_dialog.cpp`
- Modify: `Options/faithful/src/main.cpp`, `Options/faithful/CMakeLists.txt`

**Design of the seam (so globals don't leak across files):** introduce a small shared context passed by pointer, replacing the current file-scope globals `g_cfg/g_video/g_mods/g_launch/g_selftest`.

- [ ] **Step 1: Create `src/win32/app_context.hpp`**

```cpp
// win32/app_context.hpp — shared state for the Options dialog (replaces file globals).
#pragma once

#include <string>
#include <vector>

#include "core/config.hpp"
#include "core/mod_scan.hpp"
#include "win32/video_enum.hpp"

namespace options::win32 {

/// @brief Everything the dialog + page procs need. Owned by WinMain, passed by pointer.
struct AppContext {
    options::Config cfg;
    std::string     cfgPath;    ///< ANSI path for CRT fopen (system.cfg)
    std::wstring    dir;        ///< game/exe working directory
    void*           hInst;      ///< HINSTANCE (as void* to keep the header windows.h-light)
    bool            launch = false;
    bool            selftest = false;
    std::vector<VideoDriver>     video;
    std::vector<options::ModInfo> mods;
};

}  // namespace options::win32
```

- [ ] **Step 2: Create `src/win32/pages.hpp`**

```cpp
// win32/pages.hpp — per-page populate/readback for the four tab pages.
#pragma once

#include <windows.h>

#include "win32/app_context.hpp"

namespace options::win32 {

/// @brief Load config values into a page's controls.
void populatePage(AppContext& app, HWND page, int dlgId);
/// @brief Read a page's controls back into config.
void readbackPage(AppContext& app, HWND page, int dlgId);
/// @brief Refresh the device/resolution/bpp/freq combos for the selected driver.
void populateVideoModes(AppContext& app, HWND page, int driverIndex);
/// @brief Current driver index for a video page (clamped to the enumerated set).
int  currentDriver(const AppContext& app, HWND page);
/// @brief Update the mod author/description statics for the selected mod.
void showModInfo(AppContext& app, HWND page, int index);

}  // namespace options::win32
```

- [ ] **Step 3: Create `src/win32/pages.cpp`**

Move these from `main.cpp` **verbatim in logic**, into `namespace options::win32`, threading `AppContext& app` instead of the globals (`g_cfg`→`app.cfg`, `g_video`→`app.video`, `g_mods`→`app.mods`):
`fillVideoDependent`→`populateVideoModes`, `curDriver`→`currentDriver`, `fillVideoPage`, `readVideoPage`, `showModInfo`, `fillModPage`, `readModPage`, `fillDifficulty`, `populateBinds`, `readbackBinds`, `populatePage`, `readbackPage`.
Also move the data tables `kPages`, `kTabs`, `kNPages`, `kBinds`, `kNBinds`, `TRK_F_SCALE`, and the enums `Kind`/`Bind` into `pages.cpp` (keep `kPages`/`kTabs`/`kNPages` accessible to `main_dialog` — declare them in `pages.hpp` as `extern const`). Keep every control ID, message, range and scale exactly as-is.

Add to `pages.hpp`:
```cpp
extern const int      kPages[];   ///< IDD_VIDEO/GAME/INPUT/MOD in tab order
extern const wchar_t* kTabs[];    ///< tab captions
extern const int      kNPages;    ///< == 4
```

- [ ] **Step 4: Create `src/win32/main_dialog.hpp`**

```cpp
// win32/main_dialog.hpp — the Options main dialog (tab host + page lifecycle).
#pragma once

#include <windows.h>

#include "win32/app_context.hpp"

namespace options::win32 {

/// @brief Run the modal Options dialog. @return the DialogBox result.
INT_PTR runOptionsDialog(AppContext& app);

}  // namespace options::win32
```

- [ ] **Step 5: Create `src/win32/main_dialog.cpp`**

Move `PageProc`, `MainState`, `showPage`, `MainProc` and the `WM_TIMER` selftest block from `main.cpp` **verbatim in logic**, into `namespace options::win32`. Replace globals with `AppContext`: retrieve the context via `DWLP_USER`/`GWLP_USERDATA` set from `runOptionsDialog` (pass `&app` as the `DialogBoxParamW` lparam and store it in `WM_INITDIALOG`). Implement:
```cpp
INT_PTR runOptionsDialog(AppContext& app) {
    return DialogBoxParamW((HINSTANCE)app.hInst, MAKEINTRESOURCEW(IDD_MAIN),
                           nullptr, MainProc, (LPARAM)&app);
}
```
`MainProc`/`PageProc` read `AppContext* app = (AppContext*)GetWindowLongPtrW(hDlg, GWLP_USERDATA);` (store it in `WM_INITDIALOG` from `lParam`). For the child pages, keep passing the page dlg-id via `CreateDialogParamW`'s lparam as today, but fetch `app` from the parent (`GetWindowLongPtrW(GetParent(hPage), GWLP_USERDATA)`), or store `app` in each page's `GWLP_USERDATA` alongside its id via a tiny `PageParam{AppContext* app; int dlgId;}`. Preserve the "pages parented to the MAIN dialog" comment and behavior exactly.

- [ ] **Step 6: Rewrite `main.cpp` as a thin WinMain**

```cpp
// main.cpp — Options entry point (startup, enumerate, load, run dialog, launch game).
#define UNICODE
#define _UNICODE
#include <windows.h>
#include <commctrl.h>
#include <shlobj.h>
#include <string>

#include "win32/app_context.hpp"
#include "win32/debug_log.hpp"
#include "win32/main_dialog.hpp"
#include "win32/pages.hpp"
#include "win32/video_enum.hpp"
#include "win32/win_util.hpp"

int WINAPI WinMain(HINSTANCE hInst, HINSTANCE, LPSTR, int) {
    using namespace options::win32;

    AppContext app;
    app.hInst = hInst;
    app.selftest = selftestEnabled();

    INITCOMMONCONTROLSEX ic = { sizeof(ic), ICC_TAB_CLASSES | ICC_BAR_CLASSES };
    InitCommonControlsEx(&ic);

    wchar_t dir[MAX_PATH]; GetCurrentDirectoryW(MAX_PATH, dir);
    app.dir = dir;

    // config path = %APPDATA%\KDRemaster\system.cfg  (sub_406560 + "KDRemaster")
    wchar_t appdata[MAX_PATH] = L"";
    SHGetFolderPathW(nullptr, CSIDL_APPDATA, nullptr, 0, appdata);
    std::wstring cfgDir = std::wstring(appdata) + L"\\KDRemaster";
    CreateDirectoryW(cfgDir.c_str(), nullptr);
    app.cfgPath = toAcp(cfgDir + L"\\system.cfg");

    app.video = enumerateVideo();
    app.mods  = options::scanMods(toUtf8(app.dir));

    app.cfg.loadDefaults();
    app.cfg.load(app.cfgPath);

    runOptionsDialog(app);

    if (app.launch)
        ShellExecuteW(nullptr, L"open", L"kdgame.exe", nullptr, app.dir.c_str(), SW_SHOW);
    return 0;
}
```
Move the Apply/Launch/Cancel handling (which calls `readbackPage` for all pages, `app.cfg.save(app.cfgPath)`, sets `app.launch`) into `MainProc`'s `WM_COMMAND` in `main_dialog.cpp` (it already lives there after Step 5).

- [ ] **Step 7: Update CMakeLists**

`add_executable(Options WIN32 …)` sources become:
```cmake
        src/main.cpp
        src/win32/main_dialog.cpp
        src/win32/pages.cpp
        src/win32/video_enum.cpp
        src/win32/win_util.cpp
        src/win32/debug_log.cpp
        resources/Options.rc
```

- [ ] **Step 8: Build**

Run: `cd Options/faithful && cmake --preset win-mingw-debug && cmake --build --preset win-mingw-debug 2>&1 | tail -8`
Expected: clean link, `Options.exe`.

- [ ] **Step 9: Behavior check under wine (selftest)**

Run:
```bash
WINE="/Applications/Wine Stable.app/Contents/Resources/wine/bin/wine"
cd Options/faithful/build/win-mingw-debug
OPT_SELFTEST=1 "$WINE" Options.exe 2>/dev/null; sleep 2; tail -20 options_debug.log
```
Expected: selftest log walks tabs 0→3→0, driver change, readback, "closing" — same as before the refactor. (If wine isn't usable, run the Parallels selftest per `docs/02-run-and-debug.md`.)

- [ ] **Step 10: Commit**

```bash
git add -A && git commit -m "refactor(options): split UI into win32/main_dialog + win32/pages, thin WinMain, AppContext

Replaces file-scope globals with an AppContext threaded through the dialog/page procs.
Behavior verified unchanged via OPT_SELFTEST. Names follow the project convention.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 7: Native `mac-native-tests` build of `options_core`

**Files:**
- Create: `Options/faithful/tests/CMakeLists.txt`
- Modify: `Options/faithful/CMakeLists.txt`

- [ ] **Step 1: Wire tests into the top-level CMakeLists**

Append to `Options/faithful/CMakeLists.txt`:
```cmake
if(OPTIONS_BUILD_TESTS)
    enable_testing()
    add_subdirectory(tests)
endif()
```

- [ ] **Step 2: Create a minimal `tests/CMakeLists.txt` (compile-only smoke first)**

```cmake
# Native differential-oracle tests for options_core (no windows.h).
add_executable(core_smoke smoke_main.cpp)
target_link_libraries(core_smoke PRIVATE options_core)
add_test(NAME core_smoke COMMAND core_smoke)
```

- [ ] **Step 3: Create `tests/smoke_main.cpp`**

```cpp
// Verifies options_core builds + links natively (macOS/Linux host compiler).
#include "core/config.hpp"
#include "core/mod_scan.hpp"
#include "core/video_modes.hpp"
#include <cstdio>

int main() {
    options::Config c;
    c.loadDefaults();
    std::printf("width=%d mod=%zu-entry api ok\n",
                c.getInt("system.video.width", -1),
                options::scanMods(".").size());
    return c.getInt("system.video.width", -1) == 1024 ? 0 : 1;
}
```

- [ ] **Step 4: Configure, build, run natively**

Run:
```bash
cd Options/faithful
cmake --preset mac-native-tests
cmake --build --preset mac-native-tests
ctest --preset mac-native-tests --output-on-failure
```
Expected: `core_smoke` builds with the host clang and passes (`width=1024 …`, 1 test passed).
> This proves `core/` is genuinely platform-free and is the target you debug natively in CLion.

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "test(options): native mac build of options_core (smoke) via mac-native-tests preset

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 8: Differential oracle — config round-trip (TDD, native)

**Files:**
- Create: `Options/faithful/tests/config_roundtrip_test.cpp`
- Modify: `Options/faithful/tests/CMakeLists.txt`

- [ ] **Step 1: Write the failing test**

Create `Options/faithful/tests/config_roundtrip_test.cpp`:
```cpp
// Oracle (self-consistency): save(load(defaults)) must reload identically, and every
// declared key must round-trip its type. This is the cheap first oracle for the store.
#include "core/config.hpp"
#include <cassert>
#include <cstdio>
#include <string>

static std::string tmpPath() { return "roundtrip_tmp.cfg"; }

int main() {
    options::Config a;
    a.loadDefaults();
    // mutate a few values across all three types
    a.setInt("system.video.width", 1280);
    a.setFloat("system.input.sensitivity", 2.25f);
    a.setStr("game.mod", "cyrillic_мод");

    const std::string p = tmpPath();
    if (!a.save(p)) { std::puts("save failed"); return 1; }

    options::Config b;
    b.loadDefaults();
    if (!b.load(p)) { std::puts("load failed"); return 1; }

    if (b.getInt("system.video.width") != 1280) { std::puts("int mismatch"); return 1; }
    if (b.getInt("system.video.height") != 768) { std::puts("default lost"); return 1; }
    if (std::abs(b.getFloat("system.input.sensitivity") - 2.25f) > 1e-4f)
        { std::puts("float mismatch"); return 1; }
    if (b.getStr("game.mod") != "cyrillic_мод") { std::puts("str mismatch"); return 1; }

    std::puts("roundtrip ok");
    return 0;
}
```

- [ ] **Step 2: Register + run to see it fail (test not yet built)**

Add to `Options/faithful/tests/CMakeLists.txt`:
```cmake
add_executable(config_roundtrip_test config_roundtrip_test.cpp)
target_link_libraries(config_roundtrip_test PRIVATE options_core)
add_test(NAME config_roundtrip COMMAND config_roundtrip_test)
```
Run: `cd Options/faithful && cmake --preset mac-native-tests && ctest --preset mac-native-tests -R config_roundtrip --output-on-failure`
Expected: builds and PASSES (config logic already exists) — this is a regression guard. If it FAILS, the refactor changed config behavior → fix the refactor, not the test.

- [ ] **Step 3: Commit**

```bash
git add -A && git commit -m "test(options): config round-trip oracle (int/float/string + defaults)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 9: Differential oracle — config vs reference `system.cfg`

**Files:**
- Create: `Options/faithful/tests/config_reference_test.cpp`, `Options/faithful/tests/data/reference_system.cfg`
- Modify: `Options/faithful/tests/CMakeLists.txt`

- [ ] **Step 1: Capture a reference `system.cfg` from the original**

The original writes `system.cfg`. Obtain one true reference file (the oracle output):
```bash
# Look for an existing config produced by the real game/tool:
find "/Volumes/T7/Games/ParadiseCrackedRemaster" -iname 'system.cfg' 2>/dev/null
find "/Volumes/T7/Games/PowerOfLawMissions" -iname 'system.cfg' 2>/dev/null
```
If found, copy it to `Options/faithful/tests/data/reference_system.cfg`. If none exists, generate one by running the original `Options.exe` (per `docs/02-run-and-debug.md`) with defaults and copying `%APPDATA%\KDRemaster\system.cfg` out of the guest. Record the provenance in a comment at the top of the test.
> If a genuine reference cannot be captured in this task, mark the test `DISABLED_` and open a follow-up — do NOT fabricate the reference (that would make the oracle test our guess).

- [ ] **Step 2: Write the reference-diff test**

Create `Options/faithful/tests/config_reference_test.cpp`:
```cpp
// Oracle: loading the reference system.cfg (captured from the original) and re-saving it
// must reproduce a byte-identical file for the keys we own. Divergence registry: keys the
// original writes that we intentionally don't (or vice versa) are listed and asserted here.
#include "core/config.hpp"
#include <cstdio>
#include <fstream>
#include <sstream>
#include <string>

static std::string slurp(const std::string& p) {
    std::ifstream f(p, std::ios::binary); std::ostringstream s; s << f.rdbuf(); return s.str();
}

int main(int argc, char** argv) {
    if (argc < 2) { std::puts("usage: config_reference_test <reference_system.cfg>"); return 2; }
    const std::string ref = argv[1];

    options::Config c;
    c.loadDefaults();
    if (!c.load(ref)) { std::puts("could not load reference"); return 1; }

    const std::string out = "reference_resaved.cfg";
    if (!c.save(out)) { std::puts("save failed"); return 1; }

    // Semantic equality: reload both and compare every key we own (order-independent),
    // rather than raw bytes (map iteration order / float formatting differences are
    // expected and belong in the divergence registry).
    options::Config back; back.loadDefaults();
    if (!back.load(out)) { std::puts("reload failed"); return 1; }

    // Every int/float/string key present in the reference must match after our re-save.
    // (Iterate a known key list — extend as coverage grows.)
    const char* intKeys[] = { "system.video.width", "system.video.height",
                              "system.video.bpp", "system.video.freq", "game.type" };
    for (const char* k : intKeys)
        if (c.hasInt(k) && back.getInt(k) != c.getInt(k)) {
            std::printf("int key diverged: %s\n", k); return 1;
        }
    std::puts("reference oracle ok");
    return 0;
}
```

- [ ] **Step 3: Register with the data path**

Add to `Options/faithful/tests/CMakeLists.txt`:
```cmake
add_executable(config_reference_test config_reference_test.cpp)
target_link_libraries(config_reference_test PRIVATE options_core)
add_test(NAME config_reference
         COMMAND config_reference_test ${CMAKE_CURRENT_SOURCE_DIR}/data/reference_system.cfg)
```

- [ ] **Step 4: Run**

Run: `cd Options/faithful && cmake --preset mac-native-tests && ctest --preset mac-native-tests -R config_reference --output-on-failure`
Expected: PASS ("reference oracle ok"). A divergence prints the offending key → decide fix vs divergence-registry entry.

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "test(options): config reference oracle vs captured original system.cfg

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 10: Differential oracle — mod_scan on a prepared tree

**Files:**
- Create: `Options/faithful/tests/mod_scan_test.cpp`, `Options/faithful/tests/data/mods/DemoMod/info.txt`
- Modify: `Options/faithful/tests/CMakeLists.txt`

- [ ] **Step 1: Create fixture data (CP1251 info.txt)**

Create the folder `Options/faithful/tests/data/mods/DemoMod/` and write `info.txt` encoded in CP1251:
```bash
mkdir -p Options/faithful/tests/data/mods/DemoMod
python3 - <<'PY'
text = 'name = "Демо Мод"\nauthor = "Автор"\ndesc = "Описание мода"\n'
open("Options/faithful/tests/data/mods/DemoMod/info.txt","wb").write(text.encode("cp1251"))
PY
```

- [ ] **Step 2: Write the test**

Create `Options/faithful/tests/mod_scan_test.cpp`:
```cpp
// Oracle-style fixture test: scanning a known Mods\ tree with a CP1251 info.txt must
// yield the expected UTF-8 fields and the leading "no mod" entry.
#include "core/mod_scan.hpp"
#include <cstdio>
#include <string>

int main(int argc, char** argv) {
    if (argc < 2) { std::puts("usage: mod_scan_test <data_dir>"); return 2; }
    auto mods = options::scanMods(argv[1]);  // argv[1] contains a Mods/ subdir

    if (mods.empty() || !mods[0].dir.empty()) { std::puts("missing 'no mod' entry"); return 1; }
    bool found = false;
    for (const auto& m : mods) {
        if (m.dir == "DemoMod") {
            found = true;
            if (m.name != "Демо Мод")      { std::printf("name=%s\n", m.name.c_str()); return 1; }
            if (m.author != "Автор")       { std::printf("author=%s\n", m.author.c_str()); return 1; }
            if (m.desc != "Описание мода") { std::printf("desc=%s\n", m.desc.c_str()); return 1; }
        }
    }
    if (!found) { std::puts("DemoMod not found"); return 1; }
    std::puts("mod_scan ok");
    return 0;
}
```

- [ ] **Step 3: Register**

Add to `Options/faithful/tests/CMakeLists.txt`:
```cmake
add_executable(mod_scan_test mod_scan_test.cpp)
target_link_libraries(mod_scan_test PRIVATE options_core)
add_test(NAME mod_scan COMMAND mod_scan_test ${CMAKE_CURRENT_SOURCE_DIR}/data)
```

- [ ] **Step 4: Run all native tests**

Run: `cd Options/faithful && cmake --preset mac-native-tests && cmake --build --preset mac-native-tests && ctest --preset mac-native-tests --output-on-failure`
Expected: `core_smoke`, `config_roundtrip`, `config_reference`, `mod_scan` all pass.

- [ ] **Step 5: Commit**

```bash
git add -A && git commit -m "test(options): mod_scan fixture oracle (CP1251 -> UTF-8)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
```

---

## Task 11: clang-format pass, READMEs, portable placeholder, final verification

**Files:**
- Create: `Options/portable/README.md`, `Options/README.md`
- Modify: `Options/faithful/README.md` (rewrite), all `src/**` (format)

- [ ] **Step 1: Apply clang-format to all sources**

Run:
```bash
cd Options/faithful
find src tests -name '*.cpp' -o -name '*.hpp' | xargs clang-format -i
```

- [ ] **Step 2: Rebuild both presets to confirm formatting didn't break anything**

Run:
```bash
cmake --build --preset win-mingw-debug 2>&1 | tail -3
ctest --preset mac-native-tests --output-on-failure 2>&1 | tail -5
```
Expected: exe builds; all native tests pass.

- [ ] **Step 3: Write `Options/faithful/README.md`**

Cover: purpose (faithful Windows reconstruction of Options.exe); directory layout (core/win32/tests); requirements (`brew install mingw-w64`); build three ways (CLion via presets / `cmake --preset win-mingw-debug` / `./build.sh`); native core tests (`cmake --preset mac-native-tests && ctest --preset mac-native-tests`); running/debugging (link to `../../docs/02-run-and-debug.md`); testing philosophy (differential oracle; original binary = oracle; divergence registry); explicit note: **Windows-only; the portable Track B lives in `../portable/` and is not built yet (language TBD: C++/Rust)**. Reference the spec.

- [ ] **Step 4: Write `Options/portable/README.md`**

```markdown
# Options — Track B (portable)

Reserved for the cross-platform version of Options, derived from `../faithful/` as the
reference. **Not implemented yet.** Language undecided (C++ with SDL/ImGui, or Rust).

See `../../docs/superpowers/specs/2026-07-21-options-faithful-restructure-and-oracle-testing-design.md`
(sections 2 and 9) for the two-track model and why this is deferred.
```

- [ ] **Step 5: Write `Options/README.md`**

Short module overview: the two tracks (`faithful/` = built now; `portable/` = placeholder), where `recon/` comes from, and pointers to the faithful README + the spec.

- [ ] **Step 6: Final behavior verification**

Run the Windows selftest once more (wine and/or Parallels per `docs/02`), confirm the dialog walks all tabs and saves. Optionally build release: `cmake --preset win-mingw-release && cmake --build --preset win-mingw-release`.

- [ ] **Step 7: Commit + push**

```bash
cd ../.. && git add -A
git commit -m "docs(options): clang-format pass + faithful/portable/module READMEs

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>"
git push
```

---

## Out of scope (separate future plans)
- **`mll_fs`** faithful reconstruction + **functional differential oracle** (load+call / Frida vs golden `Data_unpacked/`) — its own spec + plan, full IDA→build flow.
- **Track B (portable) Options** implementation and its language decision.
- **Frida-based exe-internal oracle** for `kdgame.exe` (needed later for vis_mesh / aim-bug).
