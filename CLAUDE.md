# KDR — Reverse-Engineering «Код Доступа: Рай / Paradise Cracked»

**Главная цель — максимально полный кроссплатформенный порт** (нативная сборка на
Mac/Linux/Windows из реконструированного исходника). Не байт-матчинг — **функциональная
переимплементация** (в стиле DevilutionX/OpenRCT2), проверяемая по поведению.


## Правила (как хочет пользователь)
- 🗣️ **ВСЕГДА отвечать пользователю по-русски** (все ответы, статусы, вопросы — на русском).
- оригинальный движок крашится без явных причин при запусках - через wine на макбуках (intel/m-series) - под macos, linux/win в vm
- ❗ Сначала **полная переимплементация + компиляция**, потом модификация. Не
  инкрементальные хуки (хотя хуки — стандартный инкрементальный метод, если передумаем).
- Хотим **читаемый** реконструированный псевдо-исходник, кроссплатформенный билд
  (CLion/Mac, не MSVS), возможно Rust + новый графстек.
- Предпочтение **агентному (headless, Claude-Code-driven) RE**, не кликанью в GUI.
- ⚠️ Исходников **1.62 на руках НЕТ** (утеряны)

## Ключевой факт — движок КДР = сток 1.64 (доказано diff'ом vs оригинал)
Сравнение `/Volumes/T7/Games/PowerOfLawMissions` (сток ВЗ:ПИ 1.64) vs
`…/ParadiseCrackedRemaster` по SHA-256 и по содержимому каждой PE-секции:
- **Все 13 DLL байт-в-байт идентичны** (vis, vis_mesh, mll_core, mll_fs, Storage,
  muffle, antlr, mutual, boost_regex, stlport, zlib, ijl10, BINKW32). Вся логика и
  графика движка — нетронуты.
- **Нет добавленных / proxy / инъекционных DLL** нигде в дереве.
- 3 exe (kdgame/StartUp/Options) — **тот же PE-таймстамп, .text практически не тронут**
  (байт-патч ресурсов, не перекомпиляция). Единственная правка кода во всей игре —
  **64 байта @ `0x4f1a00` в kdgame.exe** = константа пароля паков (ориг ВЗ:ПИ =
  `[removed]*******************` → КДР `[removed]*******************`, те же 28 симв.).
  Остальное в exe: строки идентичности (`Power Of Law: Missions`→`ParadiseCrackedRemaster`),
  иконки/версия (`.rsrc`), UI-графика Options.
- ⇒ **КДР — чистый data/resource-мод**: скрипты/модели/текстуры/звуки/паки + брендинг.
- ⇒ Баг прицела и краши **НЕ внесены модерами в код движка** (vis_mesh + код стрельбы
  идентичны 1.64) → либо родные баги 1.64, либо гонятся ДАННЫМИ КДР. Проверяется прямым
  запуском оригинала. Порт-цель = реимплементация **стокового движка 1.64**, мод-логики нет.

## Что за движок
- `kdgame.exe` — x86-32, VS2012, PE-таймстамп 2015-06-28. **Бинарно-пропатчен (только
  ресурсы+пароль), НЕ перекомпилирован** Paradise Team (готовые бинарники 1.64 + моды данных).
- DLL движка: `mll_core` `mll_fs` `vis` `vis_mesh` `muffle` `antlr` `Storage` `mutual`.
- Либы (подтверждены из бинарей): STLport 5.x, Boost.Regex, ANTLR 2.7 (парсит
  `.act/.seng` скрипты), zlib 1.2.1, Bink Video 2002 (`BINKW32.DLL` в корне), Intel JPEG.
- Мультимедиа-стек: DirectDraw7 / DirectInput / `muffle.dll` (DSound+winmm+.ogg) / Bink.
- Данные — data-driven: скрипты `Scripts/**` парсятся ANTLR.
- Имена достаются бесплатно: экспорты DLL по имени + ~975 RTTI-имён классов в exe
  → демангл даёт читаемые C++-сигнатуры. Локали/внутренности реконструируем по смыслу.

## Попутные баги — где искать (фиксятся в процессе порта)
> ⚠️ **Баг прицела деприоритизирован** (юзер, 2026-07-21): был в старой версии КДР на
> старом движке; на текущем сборе может отсутствовать. Не гоняться за ним — цель порт.
- **Баг прицела** (мажет в упор, пока чуть не довернёшь вокруг оси) = ray-vs-OBB /
  матрица кости в `vis_mesh.dll`: `Vis::MeshState::traceRay(base_ray3<float>)`,
  `getObb/calcObb`→`base_obb3`, `getWorld/setWorld`→`base_matrix3`.
  Сторона стрельбы в exe: строки `no line of fire`, `trace+as_box`, `*_hit_prb`,
  классы `EntityShootManager/ShootActivity/ShotTracer`. Данные:
  `Scripts/Logic/weapons.txt`, `Scripts/interface/GameScreen.txt`.
  Гипотеза: OBB-ориентация/матрица кости кривые (или OBB не обновлён после анимации).
  **Дешёвый первый чек** (код `vis_mesh` идентичен стоку!): воспроизвести баг в
  оригинале `PowerOfLawMissions`. Если промах в упор есть и там → родной баг 1.64; если
  нет → дело в ДАННЫХ КДР (`weapons.txt`/`GameScreen.txt`/кости+OBB в моделях паков).
- **Краши «без логов»**: на самом деле `mll_core.dll` ставит `SetUnhandledExceptionFilter`
  → пишет `report.html` + `*.log` + `spawnerr.log` + `itemsets.log`. Искать на Windows
  в папке игры / Documents / `%TEMP%`; либо x32dbg / WER-дампы.

## Тулчейн и методология
- **⭐ КАНОНИЧЕСКИЙ ФЛОУ ЛЮБОГО МОДУЛЯ — `docs/00-canonical-module-flow.md`.** Единый
  переиспользуемый playbook: recon (IDA) → реконструкция → сборка → дифф-оракл (map→capture→
  replay) → finish, за один проход. Содержит выбор транспорта захвата: **DLL → direct-call
  (LoadLibrary оригинала, БЕЗ Frida, под wine на Mac); exe/kdgame → Frida.** Начинай новый
  модуль (в т.ч. `mll_fs`) отсюда + чеклист оттуда.
- **Декомпилятор**: IDA Pro 9.x (нужен x86-32 декомпилятор; `idalib` headless — от 9.0)
  ИЛИ Ghidra (бесплатно). Агентно — через **`re-mcp`** (multi-backend Ghidra+IDA).
- **Верификация — oracle harness**: вызываем функции оригинала и переимплементации,
  **диффим ВЫХОДЫ, не бинари**. Драйв гостя с Mac: Parallels `prlctl exec "Windows 11"`;
  легче — Wine на Mac / Colima+Wine-in-Docker / Windows-CI-раннер.
- **Кросс-компиляция** Mac→Windows: Zig (`zig cc -target x86-windows-gnu`).
- **Track B (кроссплатформенный порт)**: C++ SDL2/3+bgfx **или** Rust winit/SDL+wgpu;
  аудио OpenAL/miniaudio+libvorbis; видео ffmpeg (декодит Bink).
- **Порядок снизу вверх**: geometry → mll_core/Storage/mll_fs → vis/vis_mesh → exe.
- **Пилот = `mll_fs`** (маленький, самодостаточный, есть байт-точные golden-данные из
  распакованных паков) — калибрует «стоимость за КБ» переимплементации.

## Как гонять IDA headless (готово, проверено)
IDA Professional **9.4** в `/Applications/IDA Professional 9.4.app`. x86-32 декомпилятор
живёт в `hexx64.dylib` (в 9.4 объединён с x64), ARM64 — в `hexarm.dylib`.
- **Основной канал — idalib** (agentic, без GUI, работает сразу): venv
  `kdr/.venv-ida` (py3.10) с `idapro` + активация (`~/.idapro/ida-config.json`).
  Тест/шаблон: `kdr/tools/ida_headless_test.py`.
  Запуск: `TARGET=/tmp/copy_of_bin .venv-ida/bin/python tools/ida_headless_test.py`.
  Паттерн: `import idapro` ПЕРВЫМ → `idapro.open_database(path, True)` →
  `ida_auto.auto_wait()` → `ida_hexrays.decompile(ea)`. Всегда работать по **копии в
  /tmp** (иначе конфликт с базой, открытой в GUI).
### ⭐ Recon по `kdgame.exe` — спрашивай ГРАФ, не грепай и не открывай IDA

Весь бинарник (**10041 функция**) лежит в графе `codebase-memory-mcp`. Проект называется
ровно так, менять нельзя: **`Users-petrpopov-.cache-kdr-recon-kdgame-index_src`**.
У каждой функции есть `docstring` — паспорт: адрес, размер, кто её зовёт, какие строки
использует, что про неё уже выяснили прошлые агенты.

**📋 Диспатчишь recon-сабагента — вставь ему в промпт `docs/RECON-CHEATSHEET.md`**
(готовый самодостаточный блок: имя проекта, 4 запроса, ловушки, бюджет). Сабагент без
этого блока начнёт грепать вслепую и потратит сессию.

Порядок: **граф → полное тело → IDA.**

```
# 0) схемы MCP отложены, сначала загрузи их
ToolSearch(query="select:mcp__codebase-memory-mcp__search_code,mcp__codebase-memory-mcp__query_graph", max_results=2)

# 1) что уже разобрано по теме — ВСЕГДА начинай отсюда
search_code(project="...", pattern="KNOWN: .*lightmap", regex=true, limit=20)

# 2) найти функцию по коду; path_filter сужает по адресному диапазону
#    ВНИМАНИЕ: Hex-Rays печатает смещения полей ДЕСЯТИЧНО -- поле +0xCC ищется как "+ 204"
search_code(project="...", pattern="\+ 204\)", regex=true, path_filter="^seg_0046")

# 3) паспорт функции
query_graph(project="...", query="MATCH (f:Function) WHERE f.name='sub_4657B0' RETURN f.docstring")

# 4) vtable — то, чего прямой граф вызовов НЕ ВИДИТ (864 класса, 7496 слотов из MSVC RTTI)
search_code(project="...", pattern="    sub_4657B0,", path_filter="^_vtables/")
```

```bash
# полное тело (оригинальный псевдокод, без нормализации) и точные прямые вызовы
python3 tools/recon_query.py --target kdgame func sub_4657B0
python3 tools/recon_query.py --target kdgame callers sub_4657B0

# записать находку — ОБЯЗАТЕЛЬНО, включая отрицательный результат
python3 tools/recon_note.py add --target kdgame --ea 0x570080 \
  --title "..." --body "чем доказано" --tags roof,hud --status understood
python3 tools/recon_normalize.py --target kdgame   # + затем index_repository(...)
```

**Ловушки — каждая проверена, не теория:**
- **`search_graph(query=…)` (BM25) ищет по ИМЕНАМ, а не по `docstring`** — на «roof widget
  click handler» вернёт функцию с именем `floor` и пропустит аннотированную `sub_570080`.
  Знания ищи запросами 1 и 3.
- **`path_filter` обязателен**, если имя класса — префикс: `GameScreen` без него ловит 19
  файлов вложенных `GameScreen::*` и вернёт не тот.
- **`callers: NONE` ≠ мёртвый код**, а «зовётся через vtable» — проверяй запросом 4.
- **`recon_normalize.py` сам по себе не меняет ничего видимого**: граф отдаёт прежний
  индекс и молчит об этом, пока не вызван `index_repository`.
- Граф вызовов восстановлен из ТЕКСТА и покрывает **80.2%** прямых вызовов IDA; точные — в
  паспорте и в `recon_query.py callers`. Псевдокод — один непроверенный проход Hex-Rays,
  он уже дважды врал проекту; находка из графа не факт без дизассемблера или данных.
- **Бюджет: не сошлось за 15 запросов — пиши UNRESOLVED и стоп.** Три roof-раунда
  сломались об это, последний сделал 71 вызов и не отчитался ничем.

Знания агентов — в git (`recon/annotations/kdgame.jsonl`), переживают `--rebuild`.
Ограничения целиком: `docs/04-recon-corpus.md`. IDA — только за тем, чего нет ни в графе,
ни в корпусе: MAP_EMIT ABI-оракл, типы/структуры, бинарник, которого ещё нет в кэше.

⚠️ **Не гоняй два idalib-процесса по одному бинарнику одновременно**
(`pgrep -f idapro` / `pgrep -f ida_dump.py` / `pgrep -f recon_index.py` перед запуском).

### Прочие каналы IDA

- **Живой ida-pro-mcp** (mrexodia 1.4.0, для интерактива поверх GUI): плагин
  `~/.idapro/plugins/mcp-plugin.py`, MCP прописан в `~/.claude.json` (~50 инструментов).
  Мост к живой IDA на RPC `127.0.0.1:13337`. Чтобы включить: **перезапустить IDA** (грузит
  плагин) + **перезапустить Claude Code** (грузит MCP-клиент). Для batch-реконструкции не
  обязателен. `idalib-mcp` (headless-вариант) сломан (py3.12 vs idalib-3.10) — не нужен.
- **Кросс-компиляция Windows-бинарей с Mac** — установлен **mingw-w64** (`brew`,
  `x86_64-w64-mingw32-g++` + `-windres`; для 32-бит `i686-w64-mingw32-*`). Пример рабочей
  сборки: `Options/src/build.sh`. Ресурсы `.rc` → `windres --codepage=65001`.
- **Инструменты RE в `tools/`**: `ida_headless_test.py` (smoke), `pe_recon.py` (карта PE:
  функции/импорты/строки/config-API), `ida_dump.py` (декомпиляция по имени/адресу, по xref
  строки или импорта), `recon_index.py` (⭐ одноразовая массовая выгрузка бинарника в
  grep-friendly корпус — idalib, `.venv-ida`, вне репо), `recon_query.py` (⭐ повседневный
  поиск по корпусу — обычный python3, IDA не нужна), `pe_resources.py`/`gen_options_rc.py`/
  `pe_bitmaps.py` (извлечение/генерация DIALOG-ресурсов и битмапов).
- **📖 Документация методологии — `docs/`**: **`00-canonical-module-flow.md` (⭐ единый
  playbook любого модуля — начинай отсюда)**, `01-reconstruction-flow.md` (бинарник→exe),
  `02-run-and-debug.md` (wine/Parallels/prlctl/скриншоты/самотест), `03-build.md` (mingw/
  build.sh/CMake/манифест), `04-recon-corpus.md` (⭐ recon_index/recon_query — корпус вместо
  пересборки IDA-базы на каждый запрос). Оракл — **модуль-локальный**: `<модуль>/faithful/oracle/`
  (карта+harness+README) + голдены/replay в `tests/`; общее в корне — `tools/ida_dump.py`.
  Готовый пример: `Options/faithful/oracle/README.md` (exe, Frida-транспорт, дифф-оракл вживую).

## Быстрый справочник
- Корень игры: `/Volumes/T7/Games/ParadiseCrackedRemaster/` (exe, DLL, `BINKW32.DLL`,
  `Data/*.pak`, `Data_unpacked/`).
- Рабочая папка: `/Users/petrpopov/Developer/projects/main/kdr/` (скретч: crack*.py,
  zc_brute.c, testvec*.bin, kdr_scripts_unpacked/ — можно чистить).
- **Пароль паков**: `[removed]*******************` (= рус. «парадайз тим райская команда
  топ» в EN-раскладке). Собирается на стеке в exe (VA `0x4f1a00`), не хранится строкой.
  Один пароль на все паки. Распаковка: `unzip -P '<pw>' file.pak -d out/`.

## Память
Полная история — в engram (проект `kdr`) и в memory-файлах
`~/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/memory/`:
`kdr-project-overview` · `kdr-engine-tech-stack` · `kdr-aim-bug-location` ·
`kdr-re-plan-and-tools` · `vlast-zakona-pak-password`. Актуальный статус — `HANDOFF.md`.
