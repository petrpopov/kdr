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
bash Options/src/build.sh                       # -> Options/build/Options.exe (PE32)
TRIPLE=x86_64-w64-mingw32 bash Options/src/build.sh   # 64-битный вариант
```
Что делает (суть):
```bash
TRIPLE=i686-w64-mingw32
# 1) ресурсы: .rc -> .o (UTF-8!)
$TRIPLE-windres --codepage=65001 -I src src/Options.rc build/Options_rc.o
# 2) компиляция + линковка (статически, самодостаточно)
$TRIPLE-g++ -std=c++17 -O2 -mwindows -finput-charset=UTF-8 -I src \
    src/main.cpp src/config.cpp src/video_enum.cpp src/modscan.cpp build/Options_rc.o \
    -o build/Options.exe \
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
- `.rc` ссылается на `res/LOGO.bmp` относительно себя — `windres -I src` находит его.

## CMake / CLion
Проект открывается в CLion (папка `Options/`): `CMakeLists.txt` + toolchain-файл
`mingw-w64-i686.cmake`. В CMake-профиле добавить:
```
-DCMAKE_TOOLCHAIN_FILE=<...>/Options/mingw-w64-i686.cmake
```
Собрать без CLion:
```bash
cmake -S Options -B Options/cmake-build \
  -DCMAKE_TOOLCHAIN_FILE=Options/mingw-w64-i686.cmake -DCMAKE_BUILD_TYPE=Debug
cmake --build Options/cmake-build       # -> Options.exe
```
Подробности — [`../Options/CLION.md`](../Options/CLION.md).

## Проверка бинарника (без запуска)
```bash
file Options/build/Options.exe                       # PE32 / PE32+ GUI
shasum -a 256 Options/build/Options.exe              # сверять с гостем (ловушка старой копии)
i686-w64-mingw32-objdump -p Options/build/Options.exe | grep 'DLL Name'   # зависимости
# ресурсы (pefile): диалоги (тип 5), битмапы (2), манифест (24)
.venv-ida/bin/python - <<'PY'
import pefile
pe=pefile.PE("Options/build/Options.exe", fast_load=True)
pe.parse_data_directories(directories=[pefile.DIRECTORY_ENTRY['IMAGE_DIRECTORY_ENTRY_RESOURCE']])
print(sorted(t.id for t in pe.DIRECTORY_ENTRY_RESOURCE.entries))
PY
```

## Портируемые модули можно тестить на хосте
`config.cpp` не тянет `windows.h` (чистый C++17) → компилируется хостовым `clang++` и
проверяется round-trip'ом (load/save `system.cfg`) прямо на Mac, без Windows:
```bash
clang++ -std=c++17 -I Options/src Options/src/config.cpp test_config.cpp -o /tmp/t && /tmp/t
```
Хорошая практика: держать движковую логику отделимой от платформенного слоя — тогда часть
верификации идёт нативно на Mac.

## Список артефактов сборки Options
`Options/src/`: `main.cpp` `config.h/.cpp` `video_enum.h/.cpp` `modscan.h/.cpp`
`Options.rc` `resource.h` `Options.manifest` `res/LOGO.bmp` `build.sh` ;
`Options/`: `CMakeLists.txt` `mingw-w64-i686.cmake` `CLION.md`.
