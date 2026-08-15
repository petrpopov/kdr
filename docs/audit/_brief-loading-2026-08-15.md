# Общий бриф раунда «загрузочный экран» — читать целиком перед началом

Ты recon-сабагент проекта KDR (порт «Код Доступа: Рай» на Rust). Твой продукт — **отчёт с
доказательствами**, а не правка кода. Кода не трогай вообще.

## ⛔ Жёсткие запреты

1. **`git checkout -- <файл>` запрещён.** Так уже стёрли часы незакоммиченной работы.
   Нужен откат — делай файловый бэкап и `cmp`.
2. **Не правь исходники порта.** Только чтение + свой отчёт в `docs/audit/`.
3. **Каждое утверждение размечай:**
   * `[ДИЗ]` — доказано дизассемблером (`tools/pe_disasm.py`), с адресом;
   * `[ДАН]` — доказано данными игры, с путём к файлу;
   * `[ВЫВ]` — вывод/гипотеза (в т.ч. всё, что стоит только на псевдокоде Hex-Rays).
   Без разметки утверждение считается выдумкой и будет выброшено.
4. **Псевдокод Hex-Rays уже дважды врал этому проекту** (float-константы, SSE-цикл).
   Любую КОНСТАНТУ и любой ПОРЯДОК ОПЕРАНДОВ подтверждай дизассемблером:
   ```bash
   python3 tools/pe_disasm.py ~/.cache/kdr-recon/kdgame/bin/kdgame.exe 0x41EF70 0x41F100
   ```
5. **Не запускай idalib** (`pgrep -f idapro` перед любой мыслью об этом). Корпус уже собран.

## Что уже установлено координатором — переоткрывать не надо

Загрузочная полоса оригинала состоит из ДВУХ половин.

**Первая, `0.0 → 0.5` — геометрия уровня**, эмитент `sub_41EF70`. Пороги лежат ДАННЫМИ в
`Data_unpacked/kdr_scripts/Scripts/loadprogress.txt` [ДАН], читает их `sub_41C210` [ДИЗ, строка
`0x683104`]:

| ключ | доля | ключ str_res | текст (CP1251) |
|---|--:|---|---|
| start | 0.0 | `ld_loadlevel` | `%s` |
| geometry | 0.1 | `ld_loadlevelgeom` | `%s: загрузка геометрии` |
| pass | 0.2 | `ld_loadlevelpass` | `%s: загрузка проходимости` |
| obj | 0.22 | `ld_loadlevelobj` | `%s: загрузка объектов` |
| lightmap | 0.27 | `ld_loadlevellght` | `%s: загрузка освещения` |
| effects | 0.37 | `ld_loadleveleff` | `%s: загрузка эффектов` |
| sounds | 0.385 | `ld_loadlevelsound` | `%s: загрузка звуков` |
| cache | 0.4 | `ld_loadlevelend` | `%s: кэширование...` |
| end | 0.5 | — | — |

Тексты — `Data_unpacked/kdr_scripts/Scripts/Logic/str_res.txt`, кодировка CP1251 [ДАН].

**Вторая, `0.5 → 1.0` — логика.** Абстракция `AbstractProgressBar` (vftable `0x68FA6C`,
слот 0 `sub_54F280`, слот 1 = чистая виртуальная «показать»). Три реализации:

| класс | vftable | слот 1 |
|---|---|---|
| `'anonymous namespace'::ProgressBarImp` | `0x692B44` | `sub_550260` |
| `GameLogicDetail::EntityLoadProgressBar` | `0x68FC74` | `sub_510350` |
| `GameLogicDetail::SpawnProgressBar` | `0x68FCA8` | `sub_510530` |

`sub_550260` — тот, кто реально рисует: зовёт `sub_4028F0()`, затем `sub_46B7C0(<+4>, доля)`
и, если строка непуста, `sub_46B880(текст)`.

Ключи статуса второй половины (`str_res.txt`, [ДАН]):
`lgc_load_level_data` «Загрузка данных об уровне», `lgc_load_players_data` «Загрузка данных об
игроках», `lgc_load_menu_data` «Загрузка данных интерфейса», `lgc_prepare_load` «Инициализация
загрузки существ», `lgc_load_entities` «Загрузка персонажей», `lgc_init_entities` «Инициализация
персонажей», `lgc_prepare_spawn` «Инициализация логики», `lgc_entity_spawned` «Расстановка
персонажей и техники.», `lgc_load_complete` «Загрузка логики завершена».
Отдельно `ld_levelstart` «Старт уровня» — эмитент `sub_402990`.

## Инструменты

`~/.cache/kdr-recon/kdgame/classes/<Класс>.c` — один файл на класс: объявление, поля через
`this`, карта слотов с `[OVERRIDE of …]`, полные тела виртуальных методов. Если вопрос про класс —
**открывай этот файл, не грепай**. Индексы: `classes/_INDEX.md`, `classes/_HIERARCHY.md`.

```bash
python3 tools/recon_query.py --target kdgame func sub_4657B0
python3 tools/recon_query.py --target kdgame callers sub_4657B0
python3 tools/pe_disasm.py ~/.cache/kdr-recon/kdgame/bin/kdgame.exe 0xНАЧАЛО 0xКОНЕЦ
awk -F'\t' '$3 ~ /шаблон/' ~/.cache/kdr-recon/kdgame/strings.tsv
awk -F'\t' '$1 == "Класс"' ~/.cache/kdr-recon/kdgame/vtables.tsv
```

Граф всего образа (10041 функция) — MCP, схемы отложены, загрузи первым делом:

```
ToolSearch(query="select:mcp__codebase-memory-mcp__search_code,mcp__codebase-memory-mcp__query_graph", max_results=2)
```

Имя проекта ровно такое, менять нельзя: `Users-petrpopov-.cache-kdr-recon-kdgame-index_src`

```
search_code(project="...", pattern="KNOWN: .*progress", regex=true, limit=20)   # что уже разобрано
query_graph(project="...", query="MATCH (f:Function) WHERE f.name='sub_550260' RETURN f.docstring")
search_code(project="...", pattern="    sub_550260,", path_filter="^_vtables/", limit=5)  # в каком слоте сидит
```

## Восемь ловушек корпуса — каждая оплачена потерянным раундом

1. `search_graph` (BM25) ищет по ИМЕНАМ, а не по `docstring`. Для знаний — `search_code`.
2. `path_filter` в `search_code` обязателен, если имя класса может быть префиксом.
3. **`callers: NONE` не значит «мёртвый код»** — значит «зовётся через vtable».
4. Псевдокод — один непроверенный проход Hex-Rays. Не факт, пока не подтверждён.
5. **Смещения полей в псевдокоде ДЕСЯТИЧНЫЕ**: `+0xCC` → `+ 204`. И одно и то же поле
   печатается в ДВУХ формах — байтовой `+ 392)` и индексом dword'ов `+ 98)` (= 392/4).
   Ищи обе: `pattern="\\+ (392|98)\\)"`, `regex=true`. Это стоило трёх заходов подряд.
6. Граф покрывает 80.2% прямых вызовов. Точные — `recon_query.py callers`.
7. **Образ собран на SSE, не на x87.** Константы — `movss xmm, dword ptr [абс]`, сравнения
   `comiss`/`comisd`. Греп по `fld dword ptr` даст ноль и ложный вывод «констант нет».
   Порядок операндов `comiss` бывает зеркальным — переписывание «как в Hex-Rays» инвертирует условие.
8. Hex-Rays склеивает соседние dword'ы стека в фиктивный `__int64` и теряет FPU-возврат, выдавая
   его за лишний аргумент (`double a2`). Считай аргументы по `add esp, N` и `ret N`, не по сигнатуре.

## Бюджет

**15 запросов.** Не сошлось — пиши `UNRESOLVED` с перечнем проверенного и следующим лидом,
и останавливайся. Это не рекомендация. Ненаписанный отрицательный результат означает, что
следующий агент повторит твой путь — так уже потеряли три раунда подряд.

## Что сдать

1. Отчёт `docs/audit/<имя из твоего задания>.md` — по-русски, с адресами и разметкой
   `[ДИЗ]`/`[ДАН]`/`[ВЫВ]` у каждого утверждения. Отдельным разделом — **список UNRESOLVED**.
2. Заметки в корпус по каждой разобранной функции:
   ```bash
   python3 tools/recon_note.py add --target kdgame --ea 0x550260 \
     --title "коротко что это" --body "чем именно доказано" \
     --tags loading,progress --status understood   # understood | partial | unresolved
   ```
3. Финальный текст твоего ответа — **сжатая выжимка** (что доказано, чем, что осталось
   UNRESOLVED). Не пересказывай отчёт целиком.
