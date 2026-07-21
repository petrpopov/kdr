# 03 — Сборка и компиляция (Mac → Windows)

Кросс-компиляция Windows-exe с macOS через **mingw-w64**. Нативно на Mac Win32-GUI не
запускается — см. [02-run-and-debug.md](02-run-and-debug.md).

---

## Тулчейн
```bash
brew install mingw-w64      # даёт i686-w64-mingw32-* (32-бит) и x86_64-w64-mingw32-* (64-бит)
```
- **32-бит** (`i686-w64-mingw32`) — как оригинал; только в нём есть `d3d.h` (DirectDraw7/D3D7).
- **64-бит** (`x86_64-w64-mingw32`) — тоже работает; `ddraw.h` есть, `d3d.h` (D3D7) нет.

Options собирается 32-битным (`build.sh` по умолчанию). DirectDraw в итоге убран, но 32-бит
оставлен как более верный оригиналу.

## Быстрая сборка — `build.sh`
```bash
bash Options/faithful/build.sh                       # -> Options/faithful/build/win-mingw-debug/Options.exe (PE32)
bash Options/faithful/build.sh win-mingw-release      # Release-профиль (тот же i686-toolchain)
```
`build.sh` — тонкая обёртка над CMake-пресетами (`cmake --preset <preset> && cmake --build
--preset <preset>`, см. `Options/faithful/CMakePresets.json`). Под капотом CMake делает
эквивалент этих ручных вызовов:
```bash
TRIPLE=i686-w64-mingw32
# 1) ресурсы: .rc -> .res (UTF-8!)
$TRIPLE-windres --codepage=65001 -I resources resources/Options.rc Options.rc.res
# 2) платформонезависимое ядро (src/core/*, без windows.h) -> статическая либа
$TRIPLE-g++ -std=c++17 -finput-charset=UTF-8 -I src \
    -c src/core/config.cpp src/core/mod_scan.cpp src/core/video_modes.cpp
$TRIPLE-ar rcs liboptions_core.a config.o mod_scan.o video_modes.o
# 3) Win32-слой + компиляция + линковка (статически, самодостаточно)
$TRIPLE-g++ -std=c++17 -O2 -mwindows -finput-charset=UTF-8 -I src -I resources \
    src/main.cpp src/win32/main_dialog.cpp src/win32/pages.cpp src/win32/video_enum.cpp \
    src/win32/win_util.cpp src/win32/debug_log.cpp Options.rc.res liboptions_core.a \
    -o Options.exe \
    -static -static-libgcc -static-libstdc++ \
    -lcomctl32 -lshell32 -lgdi32 -luser32 -lole32
```

### Критичные флаги/нюансы
- `-mwindows` — GUI-подсистема (WinMain, без консоли).
- `-finput-charset=UTF-8` — иначе широкие литералы `L"Видео"` кодируются неверно.
- `-static -static-libgcc -static-libstdc++` — exe самодостаточный (без `libgcc_s`/`libstdc++`
  DLL; только системные COMCTL32/KERNEL32/USER32/SHELL32 + UCRT).
- Widestring: код на W-API + `#define UNICODE`. `-municode` НЕ нужен (точка входа — обычный
  `WinMain`, а не `wWinMain`).
- **Манифест** (`Options.manifest`, RT_MANIFEST id 1 в `.rc`: `1 24 "Options.manifest"`) —
  comctl32 v6 (визстили → нормальные вкладки) + Win10/11 supportedOS. Без него таб-контрол
  под Win11 рендерит «палочки».
- **Ресурсы UTF-8:** `#pragma code_page(65001)` в `.rc` + `windres --codepage=65001`.
  DIALOGEX хранит текст как UTF-16 → кириллица корректна при W-создании диалога.
- `.rc` ссылается на `LOGO.bmp` в той же папке (`resources/`) — CMake передаёт `resources`
  как include-dir для RC-компиляции, так что путь находится без доп. настройки.

## CMake / CLion
Проект открывается в CLion как папка `Options/faithful/`: там `CMakeLists.txt` +
`CMakePresets.json` (toolchain-файл `cmake/toolchain-mingw-i686.cmake` подключается самим
пресетом — руками указывать `-DCMAKE_TOOLCHAIN_FILE` не нужно). В CLion выбрать профиль
`win-mingw-debug` (кросс-компиляция Options.exe) или `mac-native-tests` (нативное ядро +
ctest-оракулы, без mingw).

Собрать без CLion (то же самое, что делает `build.sh`):
```bash
cd Options/faithful
cmake --preset win-mingw-debug && cmake --build --preset win-mingw-debug
# -> build/win-mingw-debug/Options.exe
```
Подробности и структура модуля — [`../Options/faithful/README.md`](../Options/faithful/README.md).

## Проверка бинарника (без запуска)
```bash
BIN=Options/faithful/build/win-mingw-debug/Options.exe
file "$BIN"                                            # PE32 / PE32+ GUI
shasum -a 256 "$BIN"                                   # сверять с гостем (ловушка старой копии)
i686-w64-mingw32-objdump -p "$BIN" | grep 'DLL Name'   # зависимости
# ресурсы (pefile): диалоги (тип 5), битмапы (2), манифест (24)
.venv-ida/bin/python - <<PY
import pefile
pe = pefile.PE("$BIN", fast_load=True)
pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_RESOURCE']])
print(sorted(t.id for t in pe.DIRECTORY_ENTRY_RESOURCE.entries))
PY
```

## Портируемые модули можно тестить на хосте
`src/core/*` (`config`, `mod_scan`, `video_modes`) не тянут `windows.h` (чистый C++17) →
собираются хостовым компилятором и проверяются прямо на Mac, без Windows. Это уже
формализовано как отдельный CMake-пресет с ctest-оракулами (детали и философия
тестирования — в [`../Options/faithful/README.md`](../Options/faithful/README.md)):
```bash
cd Options/faithful
cmake --preset mac-native-tests && cmake --build --preset mac-native-tests
ctest --preset mac-native-tests --output-on-failure
# core_smoke, config_roundtrip, config_reference, mod_scan
```
Эквивалент вручную (для отладки одного файла, без CMake):
```bash
clang++ -std=c++17 -I Options/faithful/src \
    Options/faithful/src/core/config.cpp test_config.cpp -o /tmp/t && /tmp/t
```
Хорошая практика: держать движковую логику отделимой от платформенного слоя — тогда часть
верификации идёт нативно на Mac.

## Список артефактов сборки Options
`Options/faithful/src/core/`: `config.cpp/.hpp` `mod_scan.cpp/.hpp` `video_modes.cpp/.hpp`
— платформонезависимое ядро, собирается и нативно, и под mingw;
`Options/faithful/src/win32/`: `main_dialog.cpp/.hpp` `pages.cpp/.hpp` `video_enum.cpp/.hpp`
`win_util.cpp/.hpp` `debug_log.cpp/.hpp` `app_context.hpp` — Win32 UI/OS-слой;
`Options/faithful/src/main.cpp` — тонкий `WinMain`;
`Options/faithful/resources/`: `Options.rc` `resource.h` `Options.manifest` `LOGO.bmp`;
`Options/faithful/tests/`: 4 нативных oracle-теста (`core_smoke`, `config_roundtrip`,
`config_reference`, `mod_scan`) + `data/`;
`Options/faithful/`: `CMakeLists.txt` `CMakePresets.json` `.clang-format` `build.sh`
`cmake/toolchain-mingw-i686.cmake`.
