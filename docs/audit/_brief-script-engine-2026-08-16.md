# Общий бриф раунда разведки: скриптовый движок `PoL::` (квесты, триггеры, акты, диалоги)

_Заведён 2026-08-16. Раздаётся ВСЕМ агентам этого раунда. У каждого агента сверх него —
свой вопрос и свой файл отчёта._

## 0. Обязательный шаг перед первым запросом

```bash
cat docs/RECON-CHEATSHEET.md     # прочитать ЦЕЛИКОМ и следовать ей
```

Там: как спрашивать граф вместо грепа, где лежат уже разобранные классы, восемь ловушек
(десятичные смещения полей у Hex-Rays, SSE вместо x87, `callers: NONE` ≠ мёртвый код,
две формы одного и того же смещения). Игнорирование шпаргалки стоило проекту трёх раундов.

## 1. Где что лежит

**Псевдокод по классам — один файл на класс, читать ИМ, а не грепом:**

```bash
ls ~/.cache/kdr-recon/kdgame/classes/PoL__*.c        # ~55 классов скриптового движка
cat ~/.cache/kdr-recon/kdgame/classes/_HIERARCHY.md  # дерево наследования
cat ~/.cache/kdr-recon/kdgame/classes/_INDEX.md      # 831 класс по размеру кода
```

Уже снятые файлы, относящиеся к этому раунду (полный список — `ls`):
`ActScriptLexer.c` (18.8K), `ActScriptParser.c` (8.6K), `ActTreeParser.c` (5.7K),
`ANTLRParser.c` (16.3K), `PoL__Quest.c`, `PoL__Task.c`, `PoL__TaskList.c`, `PoL__Trigger.c`,
`PoL__Counter.c`, `PoL__UsualCounter.c`, `PoL__Condition.c` и все `PoL__*Condition.c`,
все `PoL__*Act.c`, `PoL__*Signal.c`, `PoL__*Task.c`, `Dialog.c` (40.4K), `RuntimeDialog.c` (40.2K),
`DialogScreen.c` (44.6K), `BaseDialog.c`, `ScriptSceneScreen.c` (40.3K),
`ScriptSceneScreen__Curtain.c`, `SSceneMgrImp.c` (15.3K), `SSceneMgr.c`,
`AIUtilsDetail__ScriptSceneHelper.c`, `GameLogicDetail__InitQuestServer.c`.

**Полное тело произвольной функции и точные вызывающие:**

```bash
python3 tools/recon_query.py --target kdgame func sub_XXXXXX
python3 tools/recon_query.py --target kdgame callers sub_XXXXXX
```

**Дизассемблер — когда псевдокод спорен (константы, порядок операндов, `sete`, потерянные `movss`):**

```bash
python3 tools/pe_disasm.py --target kdgame --va 0x5C38F0 --count 60
```

**Шипнутые данные — источник правды не меньший, чем код:**

```
/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/
  acts/            53 файла .act  (⚠️ 35 из них ЦЕЛИКОМ закомментированы — см. §2)
  pol/locale.txt   TSV: sys_id \t text \t sound \t description   — тексты реплик say()
  pol/locale2.txt  второй том локали
  pol/random_phrases.txt, sscene_obj.txt, unit_inv.txt
  Logic/*.txt      alignment, forces, people, traders, news, str_res …
  levels.txt       таблица уровней (enable_level/disable_level/level() бьют сюда)
```

Сток для сравнения — `/Volumes/T7/Games/PowerOfLawMissions/`.

## 2. ⚠️ Ловушка данных, на которой легко потерять раунд

**35 файлов `.act` из 53 закомментированы целиком** (`/* … */`) — это унаследованная кампания
Power of Law: Missions, уровней которой в `Maps/` нет вовсе. Эталоном их брать НЕЛЬЗЯ, но как
источник СИНТАКСИСА они полезны: в них видны конструкции, не встречающиеся в живых файлах.

**Живая кампания КДР — 19 файлов:** `__sys.act` (39.7K, главный) и 18 с префиксом `_`
(`_syndicate`, `_samlee`, `_trade_co`, `_beyker`, `_doors`, `_tom`, `_mila`, `_bartolomiu`,
`_rejoining`, `_helen`, `_monorail`, `_airbus`, `_amiem`, `_mary`, `_elizabeth`, `_bus_turn`,
`_sstation`, плюс полностью пустой `0_trigger.act`).

Замер координатора: 438 941 байт всего, 322 619 из них внутри комментариев.

## 3. Что уже знает проект — не переоткрывать

* `docs/inventory-engine-subsystems.md` §6 — список ~110 классов группы `PoL::` по ролям.
* `docs/inventory-game-data.md` — раздел `Scripts/acts/`: синтаксис, живые/мёртвые файлы.
* `docs/audit/m8/recon-journal.md` — **журнал уже РАЗОБРАН**: `addrec(key, header, entry)` =
  `0x5CB7C0`, `eraserec(key)` = `0x5CBCA0`, хеш ключей, карта `quest key → {theme_id, entry_id}`.
  ⛔ **Поправка координатора 2026-08-16: в ПОРТЕ его нет вовсе.** Замер: `QuestLog`, `addrec`,
  `add_rec`, `erase_rec` дают **0 совпадений** во всём `crates/kdgame/src`. Отчёт описывает
  ОРИГИНАЛ, реализации не было. ⇒ `JournalAct` придётся заводить с нуля (по готовому отчёту),
  а не «подключать существующее». То же касается всей группы `PoL::` — в порте её нет ни строки.
* `docs/audit/m8/recon-localization.md` — загрузка строк и CP1251.
* `docs/audit/recon-combat-mode-k1-k3.md` — `alignment.txt`, фракции, id **с единицы**;
  сюда же бьёт действие `alignment(a,b,relation)`.
* `crates/kdgame/src/logic/alignment.rs`, `logic/journal.rs`, `logic/spawn_runtime.rs` —
  что у порта УЖЕ есть.

⚠️ **«У порта это уже написано» — гипотеза, пока не проверен ВЫЗЫВАЮЩИЙ** (урок раунда 13:
`logic/alignment.rs` лежал в дереве с M7.2, и боевой режим его не спрашивал).

## 4. Что от тебя нужно на выходе

Файл `docs/audit/<имя из твоей задачи>.md`, на русском, со структурой:

1. **Ответ одной страницей** — что выяснено, чем доказано.
2. **Разбор по вопросам** твоей задачи, каждый пункт помечен источником:
   `[ДИЗ]` дизассемблер (VA + инструкции), `[ПСК]` псевдокод Hex-Rays, `[ДАН]` шипнутые данные,
   `[ВЫВ]` вывод (обязан быть подписан как вывод).
3. **UNRESOLVED** — честный список того, что не сошлось, с перечнем проверенного и лидом.
4. **Что это значит для порта** — какие сущности Rust нужны, где их место, какой контракт.
5. **Кандидаты в золотые таблицы** — что можно снять ДАННЫМИ или исполнением байтов
   (`tools/emu_oracle.py`), с указанием входов и ожидаемых выходов.

И запись в корпус, чтобы следующий агент не повторил путь:

```bash
python3 tools/recon_note.py add --target kdgame --ea 0xXXXXXX \
  --title "коротко что это" --body "чем именно доказано" \
  --tags pol,quest --status understood     # understood | partial | unresolved
```

## 5. Правила, нарушение которых обесценивает отчёт

* **Псевдокод — гипотеза.** Он уже дважды врал этому проекту (float-константы, SSE-цикл).
  Константы, пороги, знаки сравнений — подтверждать `pe_disasm.py`.
* **Отрицательный результат пишется так же подробно, как положительный.** Ненаписанный —
  означает, что следующий агент пройдёт твой путь заново.
* **Ничего не изобретать.** Если поле не нашлось — это UNRESOLVED, а не «возьмём константу».
  Выдуманное значение уже дважды тихо отключало готовую механику.
* **Кода не писать.** Этот раунд — только разведка и отчёт. Ни одной строки в `crates/`.
* Бюджет ориентировочный: если за ~25 запросов не сошлось — пиши UNRESOLVED и останавливайся.
