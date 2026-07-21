# Options — CLion project

Кросс-компилируемый Win32-проект (32-бит) реконструированного `Options.exe`.

## Открыть в CLion
1. **File → Open** → выбрать папку `kdr/Options` (в ней `CMakeLists.txt`).
2. **Settings → Build, Execution, Deployment → CMake** → в активном профиле в
   **CMake options** добавить:
   ```
   -DCMAKE_TOOLCHAIN_FILE=/Users/petrpopov/Developer/projects/main/kdr/Options/mingw-w64-i686.cmake
   ```
   (toolchain использует `i686-w64-mingw32-*` из `brew install mingw-w64`).
3. **Reload CMake** → **Build** (⌘F9). Получится `cmake-build-*/Options.exe` (PE32, x86).

Если CLion не находит компилятор — проверь, что в PATH есть `i686-w64-mingw32-g++`
(`brew --prefix mingw-w64`/bin) или укажи полный путь в toolchain-файле.

## Запуск / отладка
Это Windows-GUI-бинарь, нативно на macOS не запустится. Варианты:

**A. Wine (нужен один раз sudo для GStreamer — ставить самому):**
```
brew install --cask wine-stable      # спросит пароль (GStreamer)
wine cmake-build-debug/Options.exe
```
В CLion можно сделать **Run/Debug Configurations → + → Custom Build Application**,
Executable = `wine`, Program arguments = путь к `Options.exe`.

**B. Parallels / Windows** — скопировать exe в гостя и запустить (проверять хэш
`certutil -hashfile Options.exe SHA256`, чтобы не запустить старую копию).

## Отладка зависания — трассировка
Текущая сборка пишет пошаговый лог **`options_debug.log`** в рабочую папку запуска.
Запусти exe (он повиснет), затем открой `options_debug.log` — **последняя строка
показывает, где именно застряло**:
- обрыв на `WinMain: enumerating video...` → виснет в DirectDraw-перечислении.
- `video drivers=N` есть, но нет `populatePage ... end` → виснет в заполнении страницы.
- есть `WM_INITDIALOG end`, дальше тишина → проблема в модальном цикле/сообщениях.

Пришли содержимое `options_debug.log` — по нему чиню точечно.
(Трассировка временная, уберём после фикса.)
