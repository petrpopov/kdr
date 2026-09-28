# Options — реконструкция Options.exe

`Options.exe` — маленькая GUI-утилита настроек из «Код Доступа: Рай» / Paradise Cracked
Remaster: диалог с вкладками (Видео/Управление/Игра/Модификации), который читает/пишет
`system.cfg` и запускает игру. Это была **первая реальная цель реконструкции** проекта и
рабочий пример методологии RE (см. `CLAUDE.md` в корне и `docs/`).

## Структура каталога

- **[`faithful/`](faithful/README.md)** — **Track A**: верная, Windows-only реконструкция.
  Собирается и работает уже сейчас (mingw-кросс-компиляция + wine/Parallels), поведение
  идентично оригиналу, проверяется **дифференциальным ораклом**. Здесь идёт активная работа.
- **`portable/`** — **Track B**: кроссплатформенный порт, производный от `faithful/` как
  эталона. Язык решён — **Rust** (директива владельца, 2026-08-13: «переписать `Options` с
  C++ на Rust, чтобы не осталось больше C++ кода в проекте»). Код лежит в крейте воркспейса
  `crates/options`, а не в этой папке — она остаётся пустой заготовкой. **Ядро готово**
  (хранилище `system.cfg`, скан `Mods/*/info.txt`, дедуп видеорежимов — проходит тот же
  дифференциальный оракл, что и C++); **диалог UI — следующий шаг, ещё не начат**. Подробности
  и состояние — [`portable/README.md`](portable/README.md).
- **`recon/`** — сырые артефакты реверс-инжиниринга: вывод декомпиляции IDA/idalib
  (`decomp/`, `logic/`, `port/`), извлечённые ресурсы (`resources/` — диалоги, строки,
  иконки) и сводки recon (`functions.txt`, `imports.txt`, `strings.txt`). Это доказательная
  база, из которой построен `faithful/`, сохранённая для справки и повторного вывода.

## Полное аннотированное дерево

```
Options/
  faithful/                    ← Track A: верная реконструкция (Windows-only, mingw), проверяется ораклом
    src/
      core/                      платформенно-независимая логика — собирается и ТЕСТИТСЯ нативно на Mac
        config.{hpp,cpp}           реконструированное хранилище настроек (DefaultConfig/save/load) — предмет оракла
        mod_scan.{hpp,cpp}         скан модов (декод CP1251 → UTF-8)
        video_modes.{hpp,cpp}      перечисление видеорежимов (без Win API)
      win32/                     Win32 UI/OS-слой (windows.h, DirectDraw) — только под mingw
        main_dialog.{hpp,cpp}      процедура главного диалога
        pages.{hpp,cpp}            вкладки (Видео/Управление/Игра/Модификации)
        video_enum.{hpp,cpp}       перечисление устройств/режимов через WinAPI
        win_util.{hpp,cpp}         UTF-конвертации, хелперы комбобоксов
        debug_log.{hpp,cpp}        отладочный лог
        app_context.hpp           контейнер глобального состояния (вместо голых глобалов)
      main.cpp                   тонкий WinMain (склейка AppContext + запуск диалога)
    resources/                 Options.rc, resource.h, Options.manifest, LOGO.bmp
    tests/                     нативные тесты (пресет mac-native-tests) — ★ ФАЗА 3 оракла
      data/                      фикстуры (НЕ голдены оракла):
        Mods/DemoMod/info.txt      вход для mod_scan_test — файл в CP1251 (в CLion откроется «кракозябрами», это норма)
        reference_system.cfg       реальный cfg, снятый с оригинала → активирует config_reference_test
      golden/
        _selftest/               СИНТЕТИКА для самопроверки харнесса (НЕ оракл; помечено в README)
          defaults/ load_save/ set_save/ + README.md
        Options/                 ★ РЕАЛЬНЫЕ ГОЛДЕНЫ, снятые с оригинала (фаза 2):
          defaults/case0/expected.cfg
          set_save/fuzz_0000..0031/{input.values, expected.cfg}
          KNOWN_DIVERGENCES.md     документированные расхождения (округление float %f)
          .gitattributes           (CRLF голденов сохраняется как есть)
      oracle_replay_test.cpp   ★ replay-оракл: гоняет наш Config против golden/Options
      config_reference_test.cpp  второй оракл: load→save round-trip против reference_system.cfg
      config_roundtrip_test.cpp  юнит round-trip всех ключей
      mod_scan_test.cpp          тест декодера модов
      smoke_main.cpp             core_smoke (проверка сборки)
      CMakeLists.txt           регистрация тестов в CTest (add_test, SKIP_RETURN_CODE)
    oracle/                    ★ ФАЗА 1–2 оракла (модуль-локально, только для ПЕРЕ-захвата — в ctest не участвует)
      map/Options.json           карта: адреса функций + ABI (снята IDA)
      harness/
        fuzz.py                    генератор входов (детерминированный, seed 1337)
        capture_options.py         гонит оригинал → пишет голдены в tests/golden/Options/
        frida_call.js              Frida-агент (вызывает функции оригинала)
        spike.py                   проба GO/NO-GO
      README.md                  как устроен весь флоу оракла (читать первым)
      SPIKE-RESULT.md            результат feasibility-пробы Frida (GO)
      .venv-frida/               venv для Frida (gitignored; создаётся при захвате)
    cmake/toolchain-mingw-i686.cmake   тулчейн mingw-w64 (32-бит) для Windows-сборки
    CMakeLists.txt, CMakePresets.json, build.sh, .clang-format, README.md

  portable/                    ← Track B: пустая заготовка, код в crates/options (см. portable/README.md);
                                  ядро (config/mod_scan/video_modes) на Rust готово, диалог UI — не начат

  recon/                       ← сырые RE-артефакты (декомпиляция IDA, ресурсы, сводки) — доказательная база

  README.md                    ← этот файл
```

**Три файла оракла — где что:**
- **карта (map):** `faithful/oracle/map/Options.json` — адреса + ABI, снято IDA.
- **golden-снимки:** `faithful/tests/golden/Options/` — реальные эталоны с оригинала (`_selftest/` — это не оракл, а самопроверка харнесса).
- **сами тесты:** `faithful/tests/oracle_replay_test.cpp` + регистрация в `faithful/tests/CMakeLists.txt`.

Общее для всех модулей (в корне репо): `tools/ida_dump.py` (recon + генерация карты),
`docs/00-canonical-module-flow.md` (единый playbook). Frida-захват описан в
[`faithful/oracle/README.md`](faithful/oracle/README.md).

## Куда дальше

- Сборка/запуск/тестирование верного Windows-exe: [`faithful/README.md`](faithful/README.md).
- Обоснование реструктуризации и модели двух треков (faithful/portable):
  [`../docs/superpowers/specs/2026-07-21-options-faithful-restructure-and-oracle-testing-design.md`](../docs/superpowers/specs/2026-07-21-options-faithful-restructure-and-oracle-testing-design.md).
- Общая методология RE/сборки/отладки: [`../docs/00-canonical-module-flow.md`](../docs/00-canonical-module-flow.md)
  (единый playbook любого модуля), [`../docs/01-reconstruction-flow.md`](../docs/01-reconstruction-flow.md),
  [`../docs/02-run-and-debug.md`](../docs/02-run-and-debug.md), [`../docs/03-build.md`](../docs/03-build.md).
