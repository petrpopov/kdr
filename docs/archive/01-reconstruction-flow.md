# 01 — Поток реконструкции: бинарник → рабочий exe

Как я реконструировал `Options.exe` из бинарника в читаемый компилируемый C++.
Тот же конвейер масштабируется на движковые DLL.

Принцип: **функциональная переимплементация**, не байт-матчинг. Цель — воспроизвести
ПОВЕДЕНИЕ (тот же формат конфига, те же диалоги, та же логика), а не бинарь.

Все скрипты — в [`../tools/`](../tools/). Работать **по копии бинарника в `/tmp`**
(иначе конфликт с базой, открытой в GUI IDA).

---

## Шаг 0. Ground truth (что вообще реверсить)
Прежде чем реверсить — понять, что перед тобой. Для KDR я сравнил мод против стока
по SHA-256 и по содержимому каждой PE-секции (`objdump -s -j <section>`), и доказал,
что движок нетронут, а патчи — только в 3 exe. Это сузило цель до стокового 1.64.

```bash
# хэши всех exe/dll
find "$DIR" -maxdepth 1 -type f \( -iname '*.dll' -o -iname '*.exe' \) \
  -exec shasum -a 256 {} \;
# посекционный диф (какая секция реально изменена)
diff <(objdump -s -j .text A.exe) <(objdump -s -j .text B.exe)
```

## Шаг 1. Headless IDA (idalib) — агентная декомпиляция без GUI
IDA Professional 9.4. Канал — `idalib` (Python), venv `kdr/.venv-ida` (py3.10) с пакетом
`idapro` + активация (`~/.idapro/ida-config.json`). Подробности — в корневом `CLAUDE.md`.

Паттерн (см. [`tools/ida_headless_test.py`](../tools/ida_headless_test.py)):
```python
import idapro                      # ПЕРВЫМ импортом
idapro.open_database(path, True)   # run_auto_analysis
ida_auto.auto_wait()
cf = ida_hexrays.decompile(ea)     # эквивалент F5
```
Запуск: `TARGET=/tmp/copy.exe .venv-ida/bin/python tools/ida_headless_test.py`.
В IDA 9.4 x86-32 декомпилятор живёт в `hexx64.dylib` (объединён с x64), ARM64 — в `hexarm`.

## Шаг 2. Карта PE ([`tools/pe_recon.py`](../tools/pe_recon.py))
Первый проход даёт структуру: метаданные, entry points, **импорты** (как хранится конфиг:
INI `GetPrivateProfile*` / реестр `Reg*` / свой файл `fopen`?), **строки** (пути/ключи/
форматы), список функций (размер + xref-count), и «интересные» функции (кто зовёт
config/UI-WinAPI).
```bash
TARGET=/tmp/x.exe OUTDIR=recon .venv-ida/bin/python tools/pe_recon.py
# -> recon/{00_summary,imports,strings,functions,interesting}.txt + decomp/*.c
```
Именно строки раскрыли почти всю программу Options: `system.cfg`, все ключи
`system.video.*`, форматы записи `%s "%d"`, RTTI-имена классов (`.?AVVideoPageDlg@@`…).

## Шаг 3. Таргетная декомпиляция ([`tools/ida_dump.py`](../tools/ida_dump.py))
Декомпилировать не всё, а **ключевые функции**, находя их тремя способами:
```bash
TARGET=/tmp/x.exe OUTDIR=recon/logic \
  DUMP_EAS='0x407c20,0x406380' \                    # по адресу/имени
  DUMP_STRINGS='system.cfg,%s "%d"' \               # по xref строки (кто её юзает)
  DUMP_IMPORTS='DirectDrawEnumerate,FindFirstFile' \# по xref импорта (кто зовёт API)
  .venv-ida/bin/python tools/ida_dump.py
```
Так я нашёл `DefaultConfig`(sub_407C20 — вся схема с типами/дефолтами), `SaveConfig`,
`VFile::load`, DDRAW-перечисление, скан модов — по одному якорю на подсистему.

## Шаг 4. Извлечение ресурсов (UI — декларативно, реверсить не надо)
Половина «исходника» GUI — в `.rsrc`. Достаётся напрямую (`pefile`):
- **Диалоги** ([`tools/pe_resources.py`](../tools/pe_resources.py)) — парсит DLGTEMPLATE(EX)
  в человекочитаемый вид: caption, font,每 контрол (класс, текст, ID, rect, style).
- **Компилируемый `.rc` + `resource.h`** ([`tools/gen_options_rc.py`](../tools/gen_options_rc.py))
  — генерит faithful `.rc` (точные class/style/rect) с осмысленными именами ID + вытаскивает
  битмапы. Это bootstrap: дальше `.rc` — это уже редактируемый исходник (не регенерить вслепую).
- **Битмапы** ([`tools/pe_bitmaps.py`](../tools/pe_bitmaps.py)) — RT_BITMAP → `.bmp`
  (SS_BITMAP-статик грузит по имени ресурса, регистронезависимо).

## Шаг 5. Понять логику
Читаем декомпилированные функции из `recon/logic/`. Ключ — распознать паттерны:
хранилище настроек (три STL-map по типам), парсер `key "value"`, запись `fprintf`,
DDRAW-колбэки, скан каталога. Мапим контрол↔ключ по меткам диалога + коду обработчиков.
RTTI даёт имена классов бесплатно (`Wnd/Dialog/*PageDlg/VFile`).

## Шаг 6. C++-реконструкция
Пишем чистый, читаемый C++ (не декомпиляторную кашу), воспроизводящий поведение.
Пример структуры (`Options/faithful/`):
- `src/core/config.hpp/.cpp` — хранилище (точная схема из DefaultConfig, load/save в том же формате).
- `src/core/mod_scan.hpp/.cpp`, `src/core/video_modes.hpp/.cpp` — подсистемы (скан модов, схема видеорежимов).
- `src/win32/main_dialog.*`, `src/win32/pages.*` — диалоги + привязки контрол↔ключ.
- `src/win32/video_enum.*` — перечисление видеоустройств (DDRAW/EnumDisplay*).
- `src/win32/win_util.*`, `src/win32/debug_log.*`, `src/win32/app_context.hpp` — утилиты, лог, общий контекст диалога.
- `src/main.cpp` — WinMain + запуск главного диалога.
- `resources/` — `Options.rc` + `resource.h` + `Options.manifest`.
- `tests/` — differential-oracle тесты (config roundtrip/reference, mod_scan, smoke).
Ссылки на оригинальные адреса/функции — в комментариях (`// sub_407C20 DefaultConfig`).

## Шаг 7. Кросс-сборка + итерация
Собрать с Mac ([03-build.md](03-build.md)), запустить/дебажить ([02-run-and-debug.md](02-run-and-debug.md)),
диффить поведение против оригинала (oracle), фиксить, повторять.

---

## Уроки/грабли (из реального Options)
- **Unicode обязателен.** ANSI-путь ломает кириллицу на не-RU локали Win11 (наш Unicode-порт
  тут даже лучше оригинала). Собирать с `-finput-charset=UTF-8`, W-API, `L"..."`.
- **Application manifest** (comctl32 v6 + Win10/11) — иначе таб-контрол рендерит ярлыки как
  «палочки» под Win11.
- **DirectDraw захватывает реальный дисплей** и вешает GDI-отрисовку после Release — заменять
  на `EnumDisplayDevices`/`EnumDisplaySettings` (он всё равно replace-target порта).
- **Дочерние диалоги-страницы делать детьми ГЛАВНОГО диалога**, не таб-контрола (иначе deadlock
  при клике в комбо).
- **Ловушка старой копии:** пересобранный exe надо реально донести до места запуска; сверять
  `certutil -hashfile Options.exe SHA256`.
- Часть багов видна **только интерактивно** (реальный дисплей) — см. 02.
