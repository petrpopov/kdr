# Переводчик данных доремастера 1.8 в формат ремастера — спецификация

Этапы 5–8 `multi-game.md`. Документ — задание для кода переводчика: что читать, во что
превращать, куда писать, где ремастер сделал по-своему. Кода здесь нет. Разбор 2026-10-12.

Пометки источника: `{ДИЗ}` дизассемблер, `{ПСК}` псевдокод Hex-Rays (гипотеза, пока не
подтверждена), `{ДАН}` данные игр, `{ВЫВ}` вывод. Псевдокод `game.exe` — корпус
`kdr-recon/game/code/<адрес>_<имя>.c`; таблицы данных exe сняты прямо с байтов `game.exe`
(PE-разбор по адресу, это `{ДИЗ}`-уровень: значения, не трактовка).

Входы (порядок слоёв 1.8: `upd1_08 > upd1_06 > upd1_04 > основные паки`, этап 4):

| вход | где у 1.8 | читатель `game.exe` |
|---|---|---|
| `scripts/quests/quests_1..4.txt` | `upd1_04.pak` (перекрывает `scripts.pak`) | `sub_57F610` |
| `scripts/sscenes/episode0..3.txt` | только `scripts.pak` | `sub_5B2B50` |
| `scripts/ssphrases.txt` | `upd1_04.pak` | `sub_5AD260` |
| `scripts/logic/phrases_1..4.txt` | `upd1_04.pak` | `sub_4FD0F0` |
| `scripts/logic/*.txt`, `scripts/levels.txt` (имена) | `upd1_04.pak` | читатели таблиц |
| `models/<карта>.cameras` | см. раздел 8 | `sub_4A5370` |
| `models/<карта>.bsp`, секция `LVLSPL` | `models.pak`, `upd1_04.pak` | `sub_4A57D0` |

Все тексты CP1251; таблицы — TSV, запись кончается CRLF, поле в кавычках может содержать голый
LF (так же читает `data::table`). `{ДАН}` в `upd1_04` 135 строк заданий на 4 файла, заголовок
одинаковый у всех четырёх.

---

## 1. Что получается на выходе

```
<игра>/kdrport_converted/            (нельзя писать — <кэш пользователя>/kdrport_converted/<отпечаток>/)
  kdrport_converted.stamp            версия переводчика + отпечаток входов (см. ниже)
  convert.log                        всё, что переводчик выбросил или поправил, по строке на случай
  Scripts/pol/locale.txt             реплики и журнал: задания + сцены (ssphrases)
  Scripts/pol/locale2.txt            имена из колонок таблиц 1.8
  Scripts/pol/random_phrases.txt     из logic/phrases_1..4.txt
  Scripts/acts/pc18_common.act       общие условия «эпизод/фаза», счётчики «задание идёт»
  Scripts/acts/pc18_quests_1.act     задания эпизода 1 (quests_1.txt) … pc18_quests_4.act
  Scripts/acts/pc18_sscenes.act      триггеры запуска сцен из sscenes/episode0..3.txt
```

Ручные файлы (пишутся людьми один раз, лежат в поставке):

```
kdrport_update/pc18/Scripts/acts/pc18_scenes.act     13 сцен: акты и проверки классов (разделы 6.5, 7) — СДЕЛАНО
kdrport_update/pc18/Scripts/Spawn/scripted/<карта>.txt  строки спавна только для spawnz сцен (раздел 7.y) — СДЕЛАНО
kdrport_update/pc18/Scripts/pol/{unit_inv,camera,…}  этап 4
```

Правила, общие для всех выходных файлов `{ВЫВ, решение порта}`:

- Переводчик **детерминирован**: одинаковые входы → байт-в-байт одинаковый выход (порядок строк
  = порядок входных строк, без хэшей-словарей в порядке вывода). Порядок объявлений в `.act`
  задаёт номера узлов реестра, а на номерах лежат сейвы (`runtime/state.rs`, `APPENDED_FILE`):
  смена вывода переводчика ломает сейвы 1.8 прежней версии. Версию переводчика повышать только
  при изменении вывода; **открытый вопрос владельцу**: хранить ли версию переводчика в сейве
  1.8 и отказывать в загрузке при несовпадении.
- Отпечаток = хэш содержимого всех входных файлов ПОСЛЕ наложения паков (не дат и не путей) +
  версия переводчика. Совпал с меткой — перевода нет. Метку писать последней (после всех
  файлов), чтобы оборванный перевод повторился.
- Имена выходных `.act` начинаются с `pc18_`, ручные — тоже, но другими словами: совпадение
  имени в слое `kdrport_update` полностью заменяет файл.
- Текстовые файлы — CP1251, CRLF между записями; поле с TAB, CR, LF или ведущей `"` — в кавычках,
  внутренняя `"` удваивается (`data::table`, тесты `doubled_quotes_…`, `a_bare_lf_…`).
- Идентификатор `.act` не может начинаться с цифры (`lex.rs`: цифра открывает число, тест
  `a_digit_cannot_open_an_identifier_so_0_trigger_is_two_tokens`). `{ДАН}` у 1.8 так начинаются 17
  системных имён (`1_01_quest` … `1_17_quest`, `1_06a_quest`, `1_06b_quest`) и три ссылки в
  условиях (`03_09`, `03_13`, `03_14`). Правило: имя, начинающееся с цифры, получает префикс `q_`
  везде — в имени квеста, ключах `locale.txt`, ссылках; исходное имя — комментарием рядом.
  Совпадений с ключевыми словами языка (102 слова `KEYWORDS`) у имён 1.8 нет `{ДАН}`. Слова
  состояний и отношений (`STARTED`, `ENEMY`) в выход попадают только в нижнем регистре.
- Всё выброшенное (опечатки, неизвестные функции, дубликаты) — строка в `convert.log`, игра не
  падает: `game.exe` такие места молча пропускает (раздел 3).

Подключение слоя (этап 1–3, не этот документ): `kdrport_converted` выше паков и файлов игры,
ниже `kdrport_update/common` и `kdrport_update/pc18`. Акты порт собирает со всех слоёв каталогом
(`PolRuntime::load` → `assets.list_directory("Scripts/acts")`), так что `pc18_quests_*.act` и
ручной `pc18_scenes.act` работают вместе. `kdrport_update/kdr/` (КДР-шные `__sys.act`,
`zzz_kdr_patches.act`) на 1.8 подключаться НЕ должен.

---

## 2. Имена: `locale2.txt` (этап 5)

`{ДАН}` `game.exe` берёт имена прямо из колонок таблиц; у порта колонка таблицы мертва, имя
берётся только из `Scripts/pol/locale2.txt` (`data/locale2.rs`, ключ
`<таблица>.<sys_name>.<колонка>`, ключ в нижний регистр при чтении). Переводчик пишет колонки
1.8 под ключами порта — результат совпадает с 1.8 по построению.

| таблица 1.8 | ключ строки | колонки → ключ `locale2` | строк 1.8 |
|---|---|---|---|
| `logic/people.txt` | `sys_name` | `name`, `description` | 107 |
| `logic/weapons.txt` | `sys_name` | `name`, `initials`, `description` | 49 |
| `logic/ammunition.txt` | `sys_name` | `name`, `initials`, `description` | 61 |
| `logic/equipment.txt` | `sys_name` | `name`, `initials`, `description` | 46 |
| `logic/armors.txt` | `sys_name` | `name`, `initials`, `description` | 13 |
| `logic/grenades.txt` | `sys_name` | `name`, `initials`, `description` | 9 |
| `logic/tech.txt` | `sys_name` | `name`, `description`, `ammo_info` | 34 |
| `logic/forces.txt` | `sys_name` | `name`, `description` | 13 |
| `logic/news.txt` | `sys_name` | `news` → `news.<sys>.news` | 63 |
| `logic/alignment.txt` | `subteam` | `name` → `alignment.<subteam>.name` | 14 |
| `logic/traits_desc.txt` | `sys_name` | `desc` | 8 |
| `logic/traders.txt` | **заголовок колонки** | строки `name`, `description` → `traders.<колонка>.name` | 13 торговцев |
| `levels.txt` | `level` | `LevelName` → `levels.<level>.LevelName` | 29 |

Тонкости `{ДАН}`:
- `traders.txt` повёрнут: строки — свойства (`properties`, `name`, `description`, …), колонки —
  торговцы. Ключ берётся из заголовка колонки.
- Пустые ячейки не пишутся (у `tech` `description` заполнен в 26 из 34, `ammo_info` в 19): у
  порта промах `locale2` — пустая строка, то же, что пустая ячейка.
- Строки `people.txt` без `sys_name` пропускаются (правка совместимости этапа 0).
- `helper.txt` (`message`, `desc`) у ремастера в `locale2` нет (1205 ключей, префикса `helper` 0),
  хотя `data/locale2.rs` упоминает `helper.<x>.message` у kdgame. Писать `helper.*` можно —
  вреда нет; нужно ли — решит тот, кто подключит помощника на 1.8 `{ВЫВ}`.
- Ремастер переписал многие тексты (у `people` 164 ключа против 107 строк 1.8) — это его
  содержание, не переводим.

Пример `{ДАН}`: `people.txt` 1.8, строка `samlee` → `people.samlee.name	Сам Ли`,
`people.samlee.description	…`. `traders.txt`: колонка `doshi`, строка `name` (`Доши`) →
`traders.doshi.name	Доши`.

---

## 3. Задания: `quests_N.txt` → `pc18_quests_N.act` + `locale.txt` (этап 6)

### 3.1 Как `game.exe` читает таблицу (`sub_57F610`)

`{ДИЗ}` Таблица колонок `0x6BEB40`, 22 записи по 12 байт `{id, имя, номер колонки}` (номер
заполняется при чтении); снято с байтов exe:

| id | колонка | куда в объекте задания (0x1E4 байт) `{ПСК}` |
|---|---|---|
| 0 | System Name | `+64` имя |
| 1 | Quest Name | `+452` заголовок журнала |
| 2 | Dependencies | `+48` список условий (`sub_5818C0`, вместе с Phase) |
| 3 | Quest Tasks | `+56` список задач (`sub_5821A0`) |
| 4 | Quest Holder | `+88` держатель; `+112` = «держатель не пуст» |
| 5 | Autostart | `+113` = ячейка ровно `yes` |
| 6 | Journal message | `+404` |
| 7 | Description | `+428` |
| 8 | Start message | `+116` текст, `+140` голос |
| 9 | Complete message | `+212` / `+236` |
| 10 | Inprogress message | `+356` / `+380` |
| 11 | Failed message | `+164` / `+188` |
| 12 | Passed message | `+260` / `+284` |
| 13 | Passed OK message | `+308` / `+332` |
| 14 | Complete Bonus | `+24` (`sub_580C40`) |
| 15 | Start Bonus | `+8` |
| 16 | Passed OK Bonus | `+40` |
| 17 | Failed Bonus | `+16` |
| 18 | Passed Bonus | `+32` |
| 19 | Phase | в `+48` как `PhaseDependency` |
| 20 | AutoFinish | `+114` = ячейка ровно `yes` |

- `{ПСК}` Нет колонки — исключение `CommonCasus` («logic2\questsparser.cpp»): все 21 колонка
  обязательны. Переводчику: нет колонки → файл не переводится, строка в журнал.
- `{ПСК}` `Autostart`/`AutoFinish`: сравнение с `"yes"` по точной длине, с учётом регистра
  (`Yes`, `yes ` — «нет»). В данных только `yes` и пусто `{ДАН}`.
- `{ПСК}` Файл эпизода грузится целиком при смене эпизода (`sprintf("scripts/quests/quests_%d.txt",
  эпизод+1)`), прежний список удаляется (`sub_579810`). Задания разных эпизодов в `game.exe` не
  живут одновременно: условия на задания другого эпизода невозможны.
- `{ДАН}` В `quests_4.txt` системное имя `quest_hacker_04_02` встречается дважды (две разные
  записи журнала). `{ПСК}` `game.exe` держит обе (вектор), поиск по имени (`sub_579710`) находит
  первую. Переводчику: второму дать суффикс `_2`, ссылки по имени — на первый, строка в журнал.

### 3.2 Тексты и голос (`sub_5827A0`)

`{ПСК}` Для шести сообщений (Start, Failed, Complete, Passed, Passed OK, Inprogress) — не для
журнала: если в тексте есть `$(`, голос = `"sounds/" + <между "$(" и ")"> + ".wav"`, текст
**обрезается до `$(`** (всё после голоса пропадает). `{ДАН}` голос есть у 58 Start, 50 Complete,
5 Passed OK, ни у одного Inprogress; текста после `$(…)` нет ни в одной строке.

`{ПСК}` Сообщение не показывается, если ячейка пуста или ровно `-` (`sub_426200(text, "-")`).
`{ДАН}` `-` стоит у 39 Passed, 34 Failed, 2 Passed OK; `Description` — `-` или пусто везде (не
переносится).

Перевод в `locale.txt` (`sys_id`, `text`, `sound`; порт сам приписывает `sounds/` и приводит путь
к нижнему регистру — `data/locale.rs`):

| сообщение 1.8 | ключ `locale.txt` | где звучит |
|---|---|---|
| Start message | `<q>_start` | `on start` |
| Complete message | `<q>_success` | `on success` |
| Failed message | `<q>_failed` | `on failure` |
| Inprogress message | `<q>_remind` | `on remind` |
| Passed OK message | `<q>_passed` | `on complons` |
| Passed message | `<q>_failons` | `on failons` |
| Quest Name | `<q>_header` | `addrec` заголовок |
| Journal message | `<q>_entry` | `addrec` текст |

Ключи — те же суффиксы, что у ремастера (`bartolomiu_1_start`, `bartolomiu_2_passed`,
`bartolomiu_5_failons`, `_header`, `_entry`) `{ДАН}`.

Пример `{ДАН}`: Start message `samlee_00` = `…Пять сотен. Очень сильно. … $(quests/samlee/sm_01)`
→ `samlee_00_start	…Пять сотен. Очень сильно. …	quests/samlee/sm_01.wav`.

### 3.3 Состояния задания `game.exe` и порта

`{ПСК}` Состояние `+476` (пишут `sub_57B260`, `sub_57AB60`), смысл снят по переходам:

| `game.exe` | когда | сообщение / награда | порт (`logic/pol/quest.rs`) |
|---|---|---|---|
| 0 | не выдано | — | `NotStarted` |
| 1 | выдано, идёт | Start / Start Bonus | `Started` (`on start`) |
| 2 | провалено | Failed / Failed Bonus | `Failed` (`on failure`) |
| 3 | сдано | Complete / Complete Bonus | `Completed` (`on success`) |
| 4 | «пропущено»: задача провалена до выдачи **или держатель мёртв** до выдачи | Passed / Passed Bonus | `Passed` через `ReadyToPassBad` (`on failons`) |
| 5 | задача выполнена до выдачи | Passed OK / Passed OK Bonus | `Completed` через `ReadyToPass` (`on complons`, `on success` не зовётся) |

Награда выбирается по новому состоянию: список `this + 8*состояние` (`sub_57B0F0`) — отсюда
привязка колонок к состояниям `{ПСК}`, совпадает с номерами из таблицы колонок.

Когда задание «обрабатывается» `{ПСК sub_57AB60}`: на каждом событии (`sub_579390`, режимы:
0 — разговор, 1 — тихий проход без сообщений, 2 — третий вход) для каждого задания, если
условия выполнены (`+480`, `sub_57AAE0`; после первой обработки замораживаются) и верно одно из:
нет держателя; разговор с держателем (режим 0/2); `Autostart` и не выдано; `AutoFinish` и уже
выдано. Тогда: задача провалена → 0→4, 1→2; не выполнена → 0→1 (выдача) или 1→1 (напоминание
Inprogress, только при держателе и разговоре); выполнена → 1→3, 0→5 (без `Autostart`/`AutoFinish`,
при разговоре) или 0→3 (`Autostart`/`AutoFinish`).
Отдельная ветка: держатель мёртв и задание не выдано → 4 с Passed-сообщением, **без проверки
условий** `{ПСК}`.

### 3.4 Таблица соответствий колонок

| колонка 1.8 | значение | порт (поле `quest` / акт) | основание |
|---|---|---|---|
| System Name | `x` | `quest x = … .` | имя; ссылки по нему |
| Quest Holder | `H` | `holder : H;` | `{ПСК}` `+88` |
| Quest Holder | пусто | без `holder`, без `start_task`, без `end_task` | без держателя задание обрабатывается на любом событии: выдаётся и сдаётся само `{ПСК}` |
| Autostart | `yes` | без `start_task` (пустой слот у порта = выполнен с начала — `job_join`, `quest.rs`) | `{ПСК}` 0→1 без разговора |
| Autostart | пусто, держатель есть | `start_task : talk(H);` | выдача — разговор с держателем |
| AutoFinish | `yes` | без `end_task` | сдача без разговора |
| AutoFinish | пусто, держатель есть | `end_task : talk(H);` | сдача — разговор |
| Inprogress message | есть и держатель есть | `remind : on_talk(H);` + `on remind : say(H,<q>_remind);` | `{ПСК}` `sub_57B260` случай 1→1 |
| Quest Tasks | см. 3.5 | `task : …;` | `sub_5821A0` |
| Dependencies + Phase | см. 3.6 | `depends_on : …;` | `sub_5818C0` |
| Start/Complete/… message | см. 3.2 | `say(<говорящий>,<ключ>)` в обработчике | |
| бонусы | см. 3.7 | акты в обработчике | `sub_580C40` |
| Quest Name + Journal message | Quest Name не пуст и не `-` | `on start: … & addrec(<rec>,<q>_header,<q>_entry)`; во всех концовках `eraserec(<rec>)` | `{ПСК}` `sub_57B260`: на 1 — слот 56 (добавить), на остальные — слот 52 (стереть) |
| Description | `-`/пусто | не переносится | `{ДАН}` |

Говорящий в `say`: держатель; если держателя нет — первый аргумент первой задачи `talk(…)`
(`job_join`: `talk(job)`), иначе `player`. `{ВЫВ}`: `game.exe` показывает сообщение через
`*a3`+32 — объект события (`sub_57EC00` заворачивает второй аргумент события); точно «кто»
не снято. Строки без держателя с текстом в данных одна — `job_join` `{ДАН}`.

Порядок актов в обработчике `{ПСК sub_57B260}`: сообщение → награды (`sub_57B0F0`) → журнал.
⇒ `on start : say(...) & <награды Start> & addrec(...)`; концовки:
`say(...) & <награды> & eraserec(...)`. Камера (`camfocus`) в 1.8 не трогается — у ремастера
`(camfocus(H) | wait(2))` своё, не переводим.

Идентификатор записи журнала `<rec>`: у `game.exe` ключ записи — **сам Quest Name**
(`+452`), задания с одинаковым заголовком делят одну запись `{ПСК}`. `{ДАН}` такие пары есть:
`syndicate_06a/06b`, `syndicate_07a/07b`, `samlee_09/09a`, `quest_hacker_02_00/00a`,
`quest_03_12/16`. Переводчик: `<rec>` = `<первое системное имя с этим заголовком в эпизоде>q`.

### 3.5 Задачи (`sub_5821A0`)

`{ПСК}` Разбор: удалить все пробелы/табы (`sub_49AB30`), затем поиск ПОДСТРОК `kill(`, `dead(`,
`use(`, `talk(`, `bring(` до `)`. Разделители между задачами не важны; выполнить нужно все.

| 1.8 | класс `game.exe` | выполнена / провалена `{ПСК}` | порт (`task :` — список без разделителей) |
|---|---|---|---|
| `kill(X)` | `KillSmbTask` флаг 1 | X убит отрядом (`sub_579DD0`) / X мёртв иначе | `kill(X)` (порт: Kill → выполнено, Dead → провал) |
| `dead(X)` | `KillSmbTask` флаг 0 | X мёртв (`sub_579E40`) / никогда | `dead(X)` |
| `talk(X)`, `use(X)` | `UseSmbTask` (оба) | с X говорили (`sub_579EB0`) / X мёртв, не поговорив | `talk(X)` (порт: Talk → выполнено, Dead → провал) |
| `bring(I)` | `BringItemsTask` | у отряда есть I / — ; при сдаче вопрос `qqs_want_give_item` | `bring(I,H)`, H — держатель |

`{ДАН}` В данных: `kill` 42, `dead` 40, `talk` 34, `bring` 24, `use` 0; у всех 24 `bring` есть
держатель; задание без задач — 0.

Ремастер `{ДАН}`: в 16 заданиях `kill(X)` заменён на `dead(X)` (`1_06_quest` → `beyker___1`:
`kill(dawn)` → `dead(dawn)`; `1_11_quest`: четыре `kill` → четыре `dead`); `1_05_quest` —
`money100000` → `money200000`; `quest_03_00` — `dead(jackov)` → `dead(jakov)`. Это правки
ремастера — переводим буквально 1.8. Замечание `{ДАН}`: в `spawn/energy.txt` 1.8 строка
`jakov … зона jackov` — у 1.8 задача `dead(jackov)` называет ЗОНУ, а не тело; похоже на ошибку
данных 1.8 (по правилу проекта ошибки данных правятся патчем данных в
`kdrport_update/pc18/`, не переводчиком; **решение владельца**).

Ещё три ошибки данных 1.8 `{ДАН}`: условия ссылаются на несуществующие задания —
`quest_03_13a` (`quest(03_13,started)`), `quest_03_14a` (`quest(03_14,started)`), `quest_03_11`
(`quest(03_09,gone)`); у задания имя `quest_03_13`, а поиск `sub_579710` — точное сравнение
`{ПСК}`. У `game.exe` эти три задания не выдаются никогда. Перевод буквальный (несуществующее
задание у порта: `started`/`passed` ложны, `not_started` истинно — как состояние 0 у `game.exe`);
исправление — патчем данных по решению владельца. Ремастер их починил (`dracco_dupe`,
`quest_hacker_33`, `quest_hacker_34`).

### 3.6 Условия и фаза (`sub_5818C0`)

`{ПСК}` Пробелы удаляются, поиск подстрок:

| 1.8 | класс | истинно при `{ПСК sub_580730/580820}` | порт |
|---|---|---|---|
| `hero_in_team(X)` | `HeroDependency` 1 | X в отряде | `hero(X)` |
| `hero_not_in_team(X)` | `HeroDependency` 0 | X не в отряде | `nohero(X)` |
| `script_scene_finished(S)` | `SSceneWaitDependency` | сцена S завершена | нет в данных `{ДАН}`; см. раздел 7 |
| `quest(Q,notstarted)` | `WaitQuestDependency` 0 | Q: 0 | `not_started(Q)` — точно |
| `quest(Q,started)` | 1 | Q: **ровно 1** (идёт) | см. ниже |
| `quest(Q,passed)` | 2 | Q: 4 | нет в данных; `failed(Q)` шире — в журнал |
| `quest(Q,failed)` | 3 | Q: 2 или 4 | `failed(Q)` (порт: `{Passed, Failed}`) — точно |
| `quest(Q,complete)` | 4 | Q: 3 или 5 | `completed(Q)` (порт: `Completed`, сюда же complons) — точно |
| `quest(Q,gone)` | 5 | Q: > 1 | `passed(Q)` («закончено с любым исходом») — точно |
| `quest(Q,<другое>)` | 2 по умолчанию | Q: 4 | как `passed` 1.8 |

Слово состояния ищется подстрокой в нижнем регистре, порядок проверки `complete`, `notstarted`,
`started`, `passed`, `gone`, `failed` `{ПСК}` (так `notstarted` не принимается за `started`).
Имя задания — до первой запятой, регистр сохраняется.

`quest(Q,started)` `{ДАН}` 11 раз. Предикат порта `started(Q)` = «не `NotStarted`», включая
законченные — шире. Точное выражение без отрицания `{ВЫВ}`: счётчик `pc18_run_<Q>`, переводчик
дописывает `inc(pc18_run_<Q>)` в `on start` задания Q и `dec(pc18_run_<Q>)` в его `on success`
и `on failure` (complons/failons идут мимо `Started`), условие — `pc18_run_<Q> = 1`. Счётчики
объявляются в `pc18_common.act`.

**Фаза.** `{ПСК}` Ячейка Phase режется по `.`, `;`, `,`, каждая часть — `atoi`
(`PhaseDependency`, истинно, если текущая фаза в наборе — `sub_580870`). Пустая ячейка даёт
`atoi("") = 0` → набор `{0}`. `{ДАН}` значения: `0;1;2;3` (86), `0,1,2,3` (30), `0;1;2` (5),
`2` (6), `2;3`, `0;1`, `1`, `3`, `0`. Фаза у `game.exe` и порта одна и та же величина: меняется
`changephase(N)`, обнуляется при смене эпизода (порт: `session/campaign.rs` `enter_level`;
эпизод — колонка `episode` `levels.txt`, у 1.8 те же 0..3 `{ДАН}`).

В языке актов нет условия «фаза = N» без уровня: есть только `context(<уровень>, <фаза>)`. Точное
выражение `{ВЫВ}`: «текущий уровень из эпизода E и фаза из набора S» =
`context(L1,p1) | context(L1,p2) | … ` по всем уровням эпизода E (`levels.txt`) и фазам S. Это же
даёт то, что у `game.exe` выходит само собой: задание живёт только в своём эпизоде (3.1).
Переводчик пишет такие условия один раз в `pc18_common.act` как именованные — имя
`pc18_e<эпизод порта>_ph<фазы>` (`condition pc18_e0_ph0123 = context(h_house,0) | … ;`, узел
`COND_DEFINE`; `quests_1` → `e0`) и ссылается по
имени в `depends_on`. `{ДАН}` живые `.act` ремастера `condition` не используют; порт ссылку
разрешает (`registry.rs` `build_bare_name`: голое имя → `CondKind::Ref` на объявленное условие,
неизвестное имя — `false` и строка в `unresolved`) — закрепить тестом переводчика.

`depends_on` = `<условие эпизода/фазы> & <условия из Dependencies через &>`.

Пример `{ДАН}` `mainline_00` (Phase `0;1;2;3`, Dependencies `quest(start_game,gone)`) →
`depends_on : pc18_e0_ph0123 & passed(start_game);`
`syndicate_06b` (`quest (syndicate_05a, gone), hero_in_team(job), quest(syndicate_06a,notstarted)`)
→ `depends_on : pc18_e0_ph0123 & passed(syndicate_05a) & hero(job) & not_started(syndicate_06a);`

### 3.7 Награды (`sub_580C40`)

`{ПСК}` Удалить пробелы и табы, затем для каждого ВИДА по очереди найти все подстроки
`<вид>(` … `)`. Порядок применения — порядок видов в функции, а не в ячейке:

| # | 1.8 | класс | что делает `{ПСК}` | порт |
|---|---|---|---|---|
| 1 | `add_hero(X)` | `HeroBonus` 1 | вопрос `gqs_add_hero`, затем в отряд | `add_hero(X)` |
| 2 | `remove_hero(X)` | `HeroBonus` 0 | из отряда | `remove_hero(X)` |
| 3 | `give_items(S)` | `ItemsBonus` | выдать набор `item_sets.txt` | `give(S)` |
| 4 | `add_news(N)` | `AddNewsBonus` | новость | `add_news(N)` |
| 5 | `experience(N)` | `ExperienceBonus` | опыт, `atoi` | `exp(N)` |
| 6 | `changephase(N)` | `ChangePhaseBonus` | фаза, `atoi` | `phase(N)` |
| 7 | `alignment(A,B,R)` | `ChangeAlignmentBonus` | разделители `;,.`; R в нижний регистр: `enemy`/`neutral`/`friend` = 1/0/2; ставится A→B и B→A | `alignment(A,B,<r>)` — порт тоже ставит в обе стороны (`act_world.rs`); R писать в нижнем регистре: порт сравнивает с учётом регистра |
| 8 | `enablelevel(L)` | `EnableLevelBonus` 1 | открыть уровень | `enable_level(L)` |
| 9 | `disablelevel(L)` | `EnableLevelBonus` 0 | закрыть | `disable_level(L)` |

Что `game.exe` молча пропускает (подстрока не находится) — переводчик выбрасывает со строкой в
журнал `{ДАН}`: `expirirnece(100)` (`samlee_03` Complete), `expirirence(…)` (1), `gie_items(…)`
(2), `give_itms(…)` (1), `items_set(…)` (2). **Не исправлять** — у 1.8 этих наград нет. Слово
отношения вне трёх (`R` не `enemy/neutral/friend`) у `game.exe` оставляет неинициализированное
поле — в данных нет; переводчик выбрасывает.

Две особенности `{ПСК}`, которые переводчик должен развернуть явно:
- **Start Bonus `add_hero(X)` — временный спутник**: при ЛЮБОМ уходе из состояния 1
  (`sub_57B260`: `v8 != 1` → слот 1 каждого Start-бонуса; у `HeroBonus` слот 1 — `sub_580B60`,
  снимает героя) X уходит из отряда. ⇒ в `on success` и `on failure` дописать `remove_hero(X)`.
  `{ДАН}` `samlee_02a` (`add_hero(moru)`), `samlee_08` (`add_hero(dinara)`).
- **Смена эпизода** (`sub_57F610` при `a2 != 0`): у всех заданий в состоянии 1 — тот же слот 1
  Start-бонусов; у всех заданий с заголовком — стереть запись журнала. ⇒ в `pc18_common.act`
  для файла `quests_N` `strigger pc18_leave_e<N-1> = episode(N) : eraserec(…все <rec> файла…)`
  и для заданий из первого пункта `… & remove_hero(X)`. Эпизоды порта считаются с нуля
  (`levels.txt` колонка `episode`, `Campaign::episode`): `quests_N` живёт в эпизоде N−1. `{ДАН}` у ремастера это сделано руками
  (`erase_lowcity`, `erase_highcity`, `erase_skycity` в `__sys.act`).

Привязка наград к обработчикам:

| колонка | обработчик |
|---|---|
| Start Bonus | `on start` |
| Complete Bonus | `on success` |
| Failed Bonus | `on failure` |
| Passed OK Bonus | `on complons` |
| Passed Bonus | `on failons` |

### 3.8 Расхождения машины порта с `game.exe`, которые переводчик не закрывает

1. **Смерть держателя до выдачи.** ~~`game.exe`: 0→4, Passed-сообщение и Passed Bonus~~ —
   поправка 2026-10-13 по дизассемблеру `{ДИЗ sub_57AB60}`: ветка «держатель есть и
   `world->vt[+3Ch](держатель)`» (`0x57ABBD..0x57ABDB`) в состоянии 0 показывает Passed-сообщение
   (`+104h`, если не `-` и режим ≠ 1, `0x57AC01..0x57AC15`), снимает Start-бонусы (`+8`, слот 1,
   `0x57AC49`), а **Passed Bonus НЕ платит**: перед списком `+20h` стоит та же проверка
   `vt[+3Ch]`, и в этой ветке она истинна — переход на `0x57ACE5` мимо наград (`0x57AC73..0x57AC89`);
   затем стирание журнала и состояние 4. Событие с двумя телами (`sub_57EDC0`, режим 1 — тихий
   проход; `{ВЫВ}` смерть) обрабатывает задание первым, поэтому сообщение на деле молчит. Порт:
   `start_task talk(H)` проваливается → `NotStarted → Passed` без `on failons` — то же поведение
   (тихо, без наград, `failed(Q)`/`passed(Q)` истинны). **Правка машины не нужна** (решение
   координатора «как game.exe» выполнено без изменений кода). Остаётся разница «без проверки
   условий»: у порта выключенное `depends_on` задание не двигается, пока условия не станут
   истинны; затем проваленная `talk(H)` даёт тот же `Passed`.
2. **Тихий режим.** `game.exe` не показывает сообщения, если задание сдвинулось в тихом проходе
   (режим 1): у `AutoFinish` с держателем (`job_revenge`) Complete-текст звучит, только если
   событие было разговором. Порт `say` показывает всегда `{ВЫВ}`.
3. **Вопрос перед вступлением в отряд** (`gqs_add_hero`) и перед отдачей предмета
   (`qqs_want_give_item`) у `game.exe` есть, у глаголов порта — нет `{ПСК}`; поведение порта
   для КДР то же — совпадает с ремастером, не трогаем.

### 3.9 Полный пример «вход → выход»

`{ДАН}` `quests_1.txt`, `mainline_00` (строка выше; голоса в его сообщениях нет):

```
quest mainline_00 =
	depends_on	:	pc18_e0_ph0123 & passed(start_game);
	task		:	talk(moru);
	start_task	:	talk(bartolomiu);
	end_task	:	talk(bartolomiu);
	holder		:	bartolomiu;
	remind		:	on_talk(bartolomiu);
	on start	:	say(bartolomiu,mainline_00_start) & addrec(mainline_00q,mainline_00_header,mainline_00_entry);
	on success	:	say(bartolomiu,mainline_00_success) & exp(200) & eraserec(mainline_00q);
	on failure	:	say(bartolomiu,mainline_00_failed) & exp(-100) & eraserec(mainline_00q);
	on remind	:	say(bartolomiu,mainline_00_remind);
	on complons	:	say(bartolomiu,mainline_00_passed) & exp(200) & eraserec(mainline_00q);
	on failons	:	say(bartolomiu,mainline_00_failons) & alignment(player,syndicate,neutral) & eraserec(mainline_00q);
.
```

Ремастер (`_bartolomiu.act`, `bartolomiu_2`) — то же по смыслу: держатель, задача, награды
совпадают; отличия ремастера: `(camfocus(bartolomiu) | wait(2))` перед репликой, `on failons`
говорит Failed-текст (у 1.8 — Passed-текст «Ну что, помог Мору?»), фазового условия нет.
`strigger bartolomiu_2_pass = on_talk(moru) : qsend(…)` у ремастера — его подстраховка; у 1.8
`talk(moru)` — обычная задача, переводим как задачу.

`start_game` (без Autostart, держатель bartolomiu, у ремастера `bartolomiu_1` с
`start_task : stub` и вступительной сценой в `on start`) — у 1.8 выдача по разговору с
держателем, сцену запускает таблица сцен (раздел 7). Переводим по общим правилам.

`job_join` (Autostart, AutoFinish, без держателя, `talk(job)`, Complete Bonus `add_hero(job)`):

```
quest job_join =
	depends_on	:	pc18_e0_ph0123;
	task		:	talk(job);
	on success	:	say(job,job_join_success) & add_hero(job);
.
```

Ремастер сделал своё: сцена `job_join_act` по `context(china_town,0) & nturns = 1` и квест
`job_join` с держателем — не переводим.

`system_01` (Autostart, AutoFinish, без держателя, `dead(motty)`, Complete
`changephase(1), alignment(player,samlee,ENEMY), alignment(player,mercenaries,ENEMY);
add_news(news_06_ug)`, Failed `add_news(news_06_ug)`):

```
quest system_01 =
	depends_on	:	pc18_e0_ph0123;
	task		:	dead(motty);
	on success	:	add_news(news_06_ug) & phase(1) & alignment(player,samlee,enemy) & alignment(player,mercenaries,enemy);
	on failure	:	add_news(news_06_ug);
.
```

(`dead(X)` у 1.8 не проваливается, `on failure` недостижим — у `game.exe` так же; переводить
буквально.) Ремастер переписал «системные» задания триггерами (`strigger dead_motty =
on_dead(motty) : phase(1) & …` в `__sys.act`) — по смыслу совпадает, переводим заданием.

Дневник героя `quest_hacker_01_00` (Autostart, без держателя, `kill(gorn4)` — тела `gorn4` нет
ни в одной таблице `{ДАН}`, задача не выполнится никогда; есть Quest Name и Journal):

```
quest quest_hacker_01_00 =
	depends_on	:	pc18_e0_ph0123;
	task		:	kill(gorn4);
	on start	:	addrec(quest_hacker_01_00q,quest_hacker_01_00_header,quest_hacker_01_00_entry);
.
```

Запись стирается на смене эпизода (`pc18_leave_e0`). Ремастер сделал то же триггерами
(`strigger start_game = context(h_house,0) & hero(player) : addrec(quest_hacker_1q,…)`,
`erase_lowcity`) — совпадает по поведению.

### 3.10 Сверка с ремастером по всем 4 эпизодам `{ДАН}`

Сопоставление по текстам реплик (`quests_N` ↔ ключи `locale.txt` ремастера): из 135 строк 91
нашли `quest` ремастера, 44 — нет (ремастер сделал их триггерами или убрал). Ремастер
переименовал все задания (`start_game` → `bartolomiu_1`, `trade_a_00` → `trade_doshi_0`,
`1_06_quest` → `beyker___1`, `quest_03_02` → `crazy_mary_1`), поэтому переводчик пишет
СВОИ имена (системные 1.8) и ни на что ремастера не ссылается.

| что сделал ремастер | сколько | переводить? |
|---|---|---|
| `kill(X)` → `dead(X)` | 16 | нет, 1.8 буквально |
| `start_task : stub` + сцена/триггер вместо разговора (`start_game`, `syndicate_00`, `job_revenge`, `quest_03_20`) | 4 | нет |
| свои триггеры выдачи/напоминаний со счётчиками (`samlee___0`: `samlee___remind_counter > 5`), задание без `start_task` | 21 | нет |
| `context(<уровень>)` в `depends_on` | 9 | нет (у нас эпизод/фаза) |
| `phase(N)` в обработчиках, которого нет в наградах 1.8 (`beyker___1` `phase(1)`) | 4 | нет |
| сцены в обработчиках (`troy_brave` `on start`: `spawnz(chill)`, `open(mhdoor_2l)`, …) | 6 | нет; сцены 1.8 — раздел 7 |
| голос у напоминаний (`quests2/…/rm_*.wav`) | все `_remind` | нет, у 1.8 голоса напоминаний нет |
| системные задания (`system_*`) → триггеры `on_dead`/`on_kill` | 22 | поведение совпадает; переводим заданиями |
| дневник героя → `addrec` в триггерах по `context(<уровень>,0)` | 13 | поведение совпадает; переводим заданиями |

Полный построчный список — `tools/` переводчика должен уметь его печатать (`--compare-remaster`)
`{ВЫВ}`; снят скриптом при разборе, в документ не вставлен.

---

## 4. Болтовня: `logic/phrases_1..4.txt` → `random_phrases.txt` + `locale.txt` (этап 6)

### 4.1 Вход `{ДАН}`

- `phrases_<эпизод+1>.txt`; `upd1_04` совпадает с основными для 1, 2, 4, для 3 отличается (брать
  `upd1_04`). Строк 33 / 28 / 22 / 16, фраз всего 1335, голосов `$(…)` 13.
- Колонки `sys_name, phase0, phase1, phase2, phase3, first phrase`; ячейка — фразы через `##`;
  голос `$(путь)` в начале или в конце фразы. Вторая строка `entity_type phase0 …` — повтор
  заголовка. В `phrases_2` строка `guard` дважды. Особые имена `hero`, `enemy`, `civilian`,
  `antihero` — запасные.

Пример: `phrases_1`, `street_trader`, `phase0` =
`$(units/street_trader/lazy_01) Хот доги, …## $(units/street_trader/lazy_02b) Подходим, …`.

### 4.2 Как выбирает `game.exe` `{ПСК}`

- `sub_4FD0F0(out, колонка, sys_name)`: файл по эпизоду, первая строка, где колонка 0 точно
  (с регистром) равна `sys_name`; нет — пусто.
- `sub_4FCD00`: ячейка режется по `##` (`{ДИЗ}` строка `0x650C60`), случайный элемент
  (`sub_50E330`), `$(…)` → звук `sounds/<путь>.wav`, остальное — текст.
- Обычная болтовня (`UsePhraseManagerImp`, vtable `0x656B44`, `sub_4FDDD0` → `sub_4FDF40`):
  колонка = фаза + 1; если по имени пусто — запасная строка по классу сущности (`+320`: 1 `hero`,
  2 `enemy`, 3 `civilian`, 4 `antihero`).
- Первая фраза (`FirstPhraseManagerImp`, vtable `0x656B20`, `sub_4FD9F0`): колонка 5, состояние
  в сейве (`logic_first_phrase`). Когда зовётся — разобрано (2026-10-13), полностью в
  доккомментарии `crates/kdgame/src/logic/ui/first_phrase.rs`: наблюдатель `FirstPhraseDrv`
  (`sub_4E8150`/`sub_4E85E0`, бит `0x400` только у слова игрока `0x8FBB`) на ходьбе игрока →
  поворот NPC к ходоку → разговор вида 2 `sub_57EEE0` (тот же обход заданий, что по клику) →
  `sub_57D9A0(1)` на первой встрече. «Фраза есть» = строка найдена и ячейка ≠ `-`
  {ДИЗ `sub_4FD4B0`}.

### 4.3 Порт и соответствие

`random_phrases.txt` порта (`logic/ui/random_phrases.rs`): `sys_name  phases  phrases`, списки
через `.`, `phrases` — ключи `locale.txt`; выбор корзины по номеру, `rand() % size`.

| вход 1.8 | выход |
|---|---|
| `phrases_E`, строка `S`, `phaseP`, фраза №i | `locale.txt`: `pc18_phr_<E>_<S>_<P>_<i>`, `text` = фраза без `$(…)` с обрезанными краями, `sound` = путь + `.wav` (без `sounds/`) |
| `first phrase` | `locale.txt`: `pc18_phr_<E>_<S>_first_<i>` (ячейка тоже режется по `##`) |
| строка `S`, `phaseP` | `random_phrases.txt`: `S  P  key1.key2…  <E-1>  <ключи first>` (по строке на фазу; колонки `sys_name phases phrases episode first`) |
| `entity_type` | пропустить |
| повтор `sys_name` в файле | только первая строка |
| `hero/enemy/civilian/antihero` | писать как есть; запасного выбора по классу у порта нет — без правки порта молчат |

Открыто (решение владельца):
1. **Эпизод.** У 1.8 два измерения (эпизод — файл, фаза — колонка), у `random_phrases.txt` одно.
   Предложение `{ВЫВ, решение порта}`: добавочная колонка `episode` (0..3); порт, если она есть,
   кладёт ключ в корзину (эпизод, фаза); у ремастера колонки нет — поведение прежнее.
2. **Первая фраза** — сделана (2026-10-13, см. 4.2): прочерк `-` ключа не даёт. Ремастер перенёс часть первых фраз в сцены
   (`loris_in_ambush_tale` ≙ `loris` first phrase, `roby_hello_world`, …). Ключи писать всегда;
   акт `on_talk(S) : say(S,…)` — только по решению (порядок против заданий держателя не снят).
3. Регистр путей голоса (`units/…` в тексте против `UNITS/…` в паке) — поиск звука порта должен
   не различать регистр; путь в переводчике не менять.

**Замечание к порту (не к переводчику)** `{ДИЗ-уровень}`: порт выбирает корзину болтовни по
эпизоду (`level/scene/ui/say_window.rs`, `play_random_phrase`; доккомментарий
`logic/ui/random_phrases.rs`: «episode = sub_5C6B30()»), а `sub_5C6B30` kdgame — слот `+8`
объекта `dword_70FD74`, который сам порт (`session/campaign.rs`, `phase()`) называет `GetPhase`.
На ремастере не видно: у всех строк фазы `0.1.2.3.4.5`. Передано координатору.

Ремастер: 150 строк, у каждой один ключ `<имя>_talk` с озвучкой; 107 имён только у ремастера
(`police_n`, `soldier_b…e`, `specops_1..3`, …). Ремастеровы `*_talk` в вывод не попадают.

## 5. Реплики сцен: `ssphrases.txt` → `locale.txt` (этап 6)


{ДАН} `scripts/ssphrases.txt` в `scripts.pak` и в `upd1_04.pak` — побайтно одинаковы (md5
`478eaba0…`). Колонки `name`, `content`; 14 строк, все используются сценами выше (`episode1.scene6.troy`,
`episode1.scene7.{moru1,moru2,moru3,tomas1,tomas2,hacker}`, `episode3.scene3.{hacker1,hacker2,tony1,tony2,tony3,job}`,
`episode4.scene1.roby`).
{ПСК `sub_5AD260`} Каждый вызов перечитывает файл, ищет строку по колонке 0, отдаёт колонку 1;
нет — `"<no phrase>"`. Голос — та же разметка `$(путь)`, что в квестах (`sub_5827A0`: текст до
`$(`, звук `sounds/<путь>.wav`) {ВЫВ: тот же разбор у `sub_5AF960`→`sub_4FCD00`; не проверено}.

Перевод — строки ПЕРЕВОДЧИКА (не ручные: тексты из данных пользователя) в
`kdrport_converted/Scripts/pol/locale.txt` (колонки ремастера `sys_id`, `text`, `sound`, `description`):

| вход | выход |
|---|---|
| `episode1.scene6.troy` / `Ну что скажешь, герой? $(script_scenes/guard/ssphrase_01)` | `ss_e1_scene6_troy` / `Ну что скажешь, герой?` / `script_scenes/guard/ssphrase_01.wav` |
| `episode4.scene1.roby` / `"Ты прошел этот тест … $(script_scenes/roby/ss_phrase)"` | `ss_e4_scene1_roby` / текст без `$(…)`, кавычки CSV сняты / `script_scenes/roby/ss_phrase.wav` |

Правило ключа: `ss_` + `episodeN.sceneM.who` с `episodeN`→`eN`, точки → `_`. Звук: путь без
`sounds/`, с `.wav` (как третья колонка `locale.txt` ремастера). {ДАН} файлы лежат в
`sounds_.pak` как `sounds/script_scenes/Guard/…` (заглавные) — поиск звука в порте должен быть
без регистра. Ремастер {ДАН}: те же звуки под своими ключами (`troy_brave_guard`,
`moru_tomas_win_01..05`, `moru_tomas_hacker`, `episode3_cyber_hacker1`, …) с правленым текстом —
ключи ремастера НЕ берём, иначе на 1.8 пришлось бы тащить его тексты.


## 6. Запуск сцен: `sscenes/episode0..3.txt` → `pc18_sscenes.act` (этап 6)

### 6.1 Файлы и перекрытия {ДАН}

Только в `scripts.pak` (`scripts/sscenes/episode0..3.txt`); в `upd1_04/06/08` их нет — перекрытий
нет. Номер файла = индекс эпизода 0..3 (`sprintf("%s%d.txt", "scripts/sscenes/episode", ep)`,
`sub_5B2B50`), т.е. `episode0.txt` = эпизод 1 (классы `Episode1::*`).

Колонки (TSV, CP1251, строка 0 — заголовок, читается ПО НОМЕРУ колонки, не по имени):

| № | заголовок | смысл |
|---|---|---|
| 0 | `scene` | имя сцены для фабрики (`_stricmp`, регистр не важен) |
| 1 | `start level` | `x` → тип события 1 «загрузка уровня» |
| 2 | `exit to level` | `x` → тип 2 «уход с уровня в уровень» |
| 3 | `kill` | `x` → тип 3 «смерть» |
| 4 | `use` | `x` → тип 4 «использование/разговор» |
| 5 | `quest finished` | `x` → тип 5 «квест закончен» |
| 6 | `object` | имя тела/объекта события |
| 7 | `level` | уровень события |
| 8 | `to level` | целевой уровень (для типа 2) |
| 9 | `quest` | системное имя квеста (для типа 5) |
| 10 | `phase` | маска фаз `"%d.%d.%d.%d"` |

{ПСК `sub_5B2B50`} Тип — номер ПЕРВОЙ непустой колонки 1..5 (любое непустое значение, не только
`x`); нет ни одной — тип 0 (сцена не запустится никогда). Строка с пустой колонкой 0
пропускается. Фаза: `sscanf("%d.%d.%d.%d")`; разобралось 0 чисел (пусто) → все четыре фазы
(`0x01010101`); иначе ставятся биты фаз `<4` из списка. ⚠️ Разделитель — ТОЧКА (в квестах `;`/`,`).
Во всех 17 строках колонка `phase` пуста → все фазы.

Все строки {ДАН}:

| файл | scene | тип | object | level | to level | quest |
|---|---|---|---|---|---|---|
| episode0 | scene1 | 4 use | bartolomiu | h_house | | |
| episode0 | scene4 | 3 kill | loris | (любой) | | |
| episode0 | scene6 | 4 use | troy | cityhall | | |
| episode0 | scene7a | 3 kill | lor | freezone | | |
| episode0 | scene7b | 1 start level | | freezone | | |
| episode0 | finalvideo | 2 exit | | cityhall | lift | |
| episode1 | scene1 | 1 start level | | prison | | |
| episode1 | scene2 | 5 quest | | lift | | 1_11_quest |
| episode1 | scene3 | 3 kill | rg | science | | |
| episode1 | finalvideo1 | 2 exit | | gigamarket | hall | |
| episode1 | finalvideo2 | 2 exit | | police_dept | hall | |
| episode2 | scene1 | 4 use | gem | cybercenter | | |
| episode2 | scene2 | 4 use | helen | radar | | |
| episode2 | scene3 | 3 kill | mortimer | (любой) | | |
| episode2 | scene4 | 3 kill | gann | spaceport | | |
| episode2 | finalvideo | 2 exit | | spaceport | dock | |
| episode3 | scene1 | 3 kill | roby | reactor | | |

### 6.2 Как game.exe запускает {ПСК}

- `sub_4F19A0` (слушатель загрузки уровня; вызывающих в корпусе нет — вызывается через vtable):
  при смене эпизода перечитывает таблицу `sub_5B2B50(ep)`, затем шлёт событие типа 1 с текущим
  уровнем и фазой.
- `sub_4F1690` (тот же слушатель, шина событий): событие шины 3 (смерть тела, `a4[2]==0`) → тип 3;
  6 (использование, имя объекта или тела) → тип 4; 17 (уход с уровня, цель в событии) → тип 2;
  18 (квест закончен) → тип 5. В событие кладутся текущий уровень (`sub_516050`) и фаза.
- `sub_5B2120(type, event)`: ищет в списке ТЕКУЩЕГО эпизода первую строку, где тип совпал, каждое
  НЕПУСТОЕ поле (object, level, to level, quest) равно полю события (`sub_443B30`), и бит фазы
  стоит; фаза `>=4` — ничего. Затем фабрика `sub_5B25E0(scene, ep)`.
- **Повтор гасит вычёркивание строки** (поправка 2026-10-13, `{ДИЗ}`; прежняя запись «защиты от
  повтора нет» неверна): `sub_5B2120` запоминает событие в общем `Eraser` менеджера
  (`ScriptSceneManager+16`, `*(+4) = тип`, `sub_5B1E10(+8, событие)`) и кладёт его в сцену `+16`.
  Деструктор `ScriptScene` `sub_5B3990` при байте `+20` (`0x5B3A2C cmp byte [edi+0x14],0`) зовёт
  слот 1 `Eraser` (`0x5B3A3B call [eax+4]`; vtable `ScriptSceneManager::Eraser` `0x65E394`: слот 1 =
  `sub_5B1F10`) → `sub_5B2410`: строка текущего эпизода с тем же типом и полями события удаляется
  из списка. Ctor каждой сцены ставит `+20 = 1`; снимают его только старты, вернувшие 0 (проверка
  класса не прошла: `sub_5B5AA0` сцена 6, `sub_5B6550` сцена 7, `sub_5B70E0` E2 сцена 1) и пропуск
  сцены 7 без объекта (`sub_5B6860`) — тогда строка остаётся. Итог: каждая строка таблицы играет
  сцену ОДИН раз; «use bartolomiu» — только первый разговор. Список перечитывается на смене эпизода
  (`sub_4F19A0` → `sub_5B2B50`) и едет в сейве (`sub_5B2FE0`). «Сцена закончена» для
  `script_scene_finished(x)` (`sub_4F2230` → `sub_5B3890`) = «строки сцены в списке эпизода нет».

### 6.3 Фабрика `sub_5B25E0` {ПСК}

| эп. | имя в таблице | класс (RTTI) | ctor |
|---|---|---|---|
| 0 | Scene1 | Episode1::Scene1 | `sub_5B49A0` |
| 0 | Scene2 | Episode1::Scene2 | `sub_5B4E00` — **в таблице нет** |
| 0 | Scene3 | Episode1::Scene3 | `sub_5B5240` — **в таблице нет** |
| 0 | Scene4 | Episode1::Scene4 | `sub_5B5410` |
| 0 | Scene5 | Episode1::Scene5 | `sub_5B5840` — **в таблице нет** |
| 0 | Scene6 | Episode1::Scene6 | `sub_5B5A20` |
| 0 | Scene7a / Scene7b | Episode1::Scene7 (один класс) | `sub_5B64D0` |
| 0 | FinalVideo | VideoScriptScene(`e2_1.bik`) | `sub_5B6FF0` |
| 1 | Scene1/2/3 | Episode2::Scene1/2/3 | `sub_5B7060` / `sub_5B7690` / `sub_5B8BB0` |
| 1 | FinalVideo1, FinalVideo2 | VideoScriptScene(`e3_1.bik`) | `sub_5B8E00` |
| 2 | Scene1..4 | Episode3::Scene1..4 | `sub_5B8E70` / `sub_5B9270` / `sub_5B9E00` / `sub_5BA750` |
| 2 | FinalVideo | VideoScriptScene(`e4_1.bik`) | `sub_5BA900` |
| 3 | Scene1 | Episode4::Scene1 | `sub_5BA970` |

13 классов = 12 `EpisodeN::SceneM` в таблицах + `VideoScriptScene`.
**«E1::Scene2/3/5 — мёртвый код» ПОДТВЕРЖДЕНО**: {ДАН} их имён нет ни в одной таблице; {ПСК}
у фабрики один вызывающий (`sub_5B2120`), имя берётся только из таблицы. (Что в них: Scene2 —
player + samlee + полёт `Camera01`; Scene3 — полёт `Camera02` + анимация из
`animations/anims/scriptscenes/`; Scene5 — три `soldier`. Не переносим.)

### 6.4 Модель сцены {ПСК `sub_5B3AD0`, `sub_5B3CB0`}

vtable сцены: слот 1 — старт (вернул 0 → сцена отменена), слот 2 — нормальный конец, слот 3 —
пропуск игроком, слот 4 — «объект освободился» (камера долетела, таймер истёк, тело дошло),
слот 5 — каждый кадр. Сцена идёт, пока слот 4 возвращает 1. Пока сцена идёт, показан экран
`ScriptSceneScreen` (шторки, `sub_5ACF30`/`sub_5AD0B0`). Почти все сцены ставят
`World+2208 = 0` (переключатель «крыши» уровня, см. раздел `.bsp` — флаг грани 1).

Словарь примитивов `ScriptSceneAPI` {ПСК}, рядом — глагол порта:

| примитив 1.8 | что делает | порт |
|---|---|---|
| `sub_5AE1C0(name, 0)` | взять тело по имени (`name`+индекс, напр. `player0`, `moru0`) | имя в глаголе |
| `sub_5AE1C0(name, 1)` → `sub_53FAA0` | СОЗДАТЬ новое тело по строке `people.txt` | `spawnz(<label>)` + строка spawn |
| `sub_5AD680(name)` | взять машину/робота (`mini_truck`, `gem`, `roby`) | имя |
| `sub_5AF050(cell)` / `sub_5AECF0(cell)` | идти к гексу (режим 1 / 2; шаг или бег — не установлено) | `walk(x,cx,cy)` / `run(x,cx,cy)` |
| `sub_5AF2C0(who, door)` | дойти до двери и пройти её | `walkz(x,zone)` (нужна зона) или `walk` к гексу |
| `sub_5AF450` / `sub_5AEF70(who, target)` | подойти к телу | `walk(x, cx, cy)` (координаты считать заранее) |
| `sub_5AF800(who, point)` | повернуться к точке | **нет глагола** |
| `sub_5AEC30(cell)` | переставить тело на гекс (EntityBuilder) | **нет глагола** (только при пропуске) |
| `sub_5AF960(who, text)` | реплика с голосом (`ssphrases.txt`) | `say(x, key)` |
| `sub_5AE0F0(vehicle, text)` | реплика машины/робота | `say(x, key)` |
| `sub_4787C0(cam, t, pos)`, `sub_5B0EA0(t, pos)` | перелёт камеры к точке за `t` с | `camfocus(x)` (+ `wait(t)`) |
| слот 5 → `sub_4787C0` каждый кадр | камера ведёт тело | `camfollow(x)` параллельно |
| `sub_5B0D30("Camera01")` | пролёт по `.cameras` | `cam(Camera01, t)` |
| `sub_5B1690(door)` | открыть дверь, вернуть время открытия | `open(door)` |
| `sub_5B1910(door, 1000.0)` | открыть и держать | `open(door)` |
| Timer (`+36` = длительность) | пауза | `wait(t)` |
| `sub_5AD180(cell)` | уйти с уровня через выход (Joint гекса) | `level(<цель выхода>)` |
| `sub_5B0510`+`sub_4FF5C0(...,1)` | убрать тело с уровня | `disappear(x)` |
| `sub_5AFB30/5AFE50/5B00F0/5AFFB0/5AFD10` | выдать оружие, патроны, импланты, гранату | колонки строки spawn |
| `sub_5AFA50(who, "s_a")` | подкоманда тела | колонка `label` строки spawn |
| `sub_5AD3D0(name)` | тело живо/есть | условие `alive(x)` |
| `sub_5ADB40()` | на уровне есть `mini_truck` | условие `alive(mini_truck)` / `hero(...)` {ВЫВ} |
| VideoScriptScene: `sub_49C000`+`sub_4C7610(bik)` | ролик | `movie(<имя>[, level])` |


### 6.5 Раздел между переводчиком и ручным файлом {ВЫВ, решение порта}

Условие запуска лежит в ДАННЫХ (`episodeN.txt`, мод мог его поменять), тело сцены — в КОДЕ
`game.exe` (класс по имени). Поэтому:

- переводчик по каждой строке таблицы пишет в `kdrport_converted/Scripts/acts/pc18_sscenes.act`
  `strigger pc18_ss_e<N>_<i> = <условие строки> & pc18_guard_<класс> : pc18_scene_<класс>.`
  (`<i>` — номер строки, `<класс>` — `e1_scene1`, `e1_finalvideo`, … по фабрике `sub_5B25E0`;
  имя сцены сравнивается без регистра, как `_stricmp`; неизвестное имя — строка в журнал, без
  триггера: у `game.exe` фабрика вернёт пусто);
- ручной `kdrport_update/pc18/Scripts/acts/pc18_scenes.act` объявляет для каждого из 13 классов
  `condition pc18_guard_<класс> = …;` (проверка слота 1 сцены: `alive(chill)`, `dead(lor) &
  alive(moru)`, …; где проверки нет — `1`) и `pc18_scene_<класс> = sscene(…) [& хвост];`.

**Имена классов (сделано, закреплено тестом `tests/unit/pc18_scenes_act.rs`)** — переводчику
писать ровно эти `<класс>`:

| таблица 1.8 (`scene`, без регистра) | файл | `<класс>` |
|---|---|---|
| `scene1`, `scene4`, `scene6` | `episode0.txt` | `e1_scene1`, `e1_scene4`, `e1_scene6` |
| `scene7a`, `scene7b` (один класс `Episode1::Scene7`) | `episode0.txt` | `e1_scene7` |
| `finalvideo` | `episode0.txt` | `e1_finalvideo` |
| `scene1`, `scene2`, `scene3` | `episode1.txt` | `e2_scene1`, `e2_scene2`, `e2_scene3` |
| `finalvideo1`, `finalvideo2` (один ролик `e3_1`) | `episode1.txt` | `e2_finalvideo` |
| `scene1`..`scene4`, `finalvideo` | `episode2.txt` | `e3_scene1`..`e3_scene4`, `e3_finalvideo` |
| `scene1` | `episode3.txt` | `e4_scene1` |

Неизвестное фабрике имя (`scene2` в `episode0.txt` и т.п.) — строка в журнал, без триггера.

Условие строки = условие по типу события (таблица 7.0) `&` условие эпизода/фазы
`pc18_e<ep>_ph<фазы>` из 3.6: `sub_5B2120` ищет только в таблице ТЕКУЩЕГО эпизода и проверяет бит
фазы. Колонка `phase` — маска через ТОЧКУ; пустая — все фазы (`ph0123`) `{ДАН}` у всех 17 строк.
Ссылка на задание в типе 5 — по правилу имён (раздел 1: `1_11_quest` → `q_1_11_quest`). Тип 2
(уход L → T): **условие есть** — `on_leave_level(L,T)`: второй аргумент сигнала ухода у порта —
НАЗНАЧЕНИЕ (`runtime/flow.rs` `leave_level(level, destination)`, `signal.rs` `SignalSpec::matches`;
так пишет ВЗ: `a_system.act` `on_leave_level(pd_5floor,plaza)`). Прежняя запись «второй аргумент —
кто» неверна. Переводчик (этапы 5–6) пишет `context(T) & episode(N)` — ролик после входа в T;
`on_leave_level(L,T)` ближе к `game.exe` (ролик в момент ухода): акт `movie(e2_1)` многотактный,
его доигрывает очередь уже на карте T в первых кадрах (`flush_instant_since` берёт только
мгновенные акты) `{ВЫВ}`. Переключение — правка одной строки переводчика, по решению владельца.

Вид триггера (2026-10-13, по вычёркиванию строки — 6.2): **все строки — `strigger`** (версия вывода
переводчика 3). Проверка класса `pc18_guard_<класс>` стоит в условии: ложная не тратит триггер (как
снятый `+20` у `game.exe`), сыгранная сцена его тратит (как вычеркнутая строка). Тип 2 (уход L → T)
— `strigger … = context(T) & episode(<эпизод файла>+1)`: ролик после входа в T (вариант (а)), строки с
тем же условием и классом (`finalvideo1/2` → `hall`) пишутся один раз. Расхождение `{ВЫВ}`: тип 1
(загрузка уровня) у порта — состояние `context(L)`, а не событие загрузки; строка, чья проверка
класса станет истинной посреди визита, у порта сыграет сразу, у `game.exe` — на следующей загрузке.
Так у сцены 7: смерть lor во freezone делает истинными строки 7a и 7b в одном кадре — тело сцены
стоит за счётчиком `pc18_e1_scene7_go` (ручной файл), и сцена играет один раз.

Пример `{ДАН}` `episode1.txt`, строка `scene2 / quest finished / level lift / quest 1_11_quest` →
`strigger pc18_ss_e1_1 = context(lift) & passed(q_1_11_quest) & pc18_e1_ph0123 & pc18_guard_e2_scene2 : pc18_scene_e2_scene2.`

Номер эпизода в именах сцен у `game.exe` с единицы (`Episode1::*` ↔ `episode0.txt`); в именах
порта `pc18_scene_e1_*` держим нумерацию классов, в `pc18_ss_e<N>` — номер файла.

## 7. 13 сцен: сценарии и запись актами (этап 7)

**Статус (2026-10-13): файл написан** — `kdrport_update/pc18/Scripts/acts/pc18_scenes.act`, у каждой
сцены в комментарии источник и потери. Ниже — исходные черновики разбора; где файл отличается,
верен файл. Подтверждено дизассемблером при написании `{ДИЗ}`: режимы ходьбы (`sub_5AF050` =
режим 1 = БЕГ, `0x5AF1EB push 1`; `sub_5AECF0` = 2 = шаг, `0x5AEE8B push 2`; оба перед
`sub_564440`, который пишет `+44` с вето бега — как у kdgame), гексы `(8,15)` (`0x5B4AE7`),
`(24,3)`/`(24,4)` (`0x5B6EC8`/`0x5B6F6C`, оба бегом), `(13|50,67)` (`0x5B72D5..0x5B72ED`),
`(32,56)` (`0x5B7302`), `(32,50)` (`0x5B7618`), таблица целей radar `0x6C0570` = `(15,36) (24,9)
(25,20) (46,50) (46,65)`. Гексы подхода к дверям и к troy сняты по сетке 1.8 (`{ДАН}`, в файле).
Ветвление E3 scene3 — счётчик `pc18_e3_scene3_said` и два `strigger` в том же файле.
Сцены «разговор с X» (E1 scene1/6, E3 scene1/2) `{ВЫВ ПОРТА}` идут ПОСЛЕ актов задания того же
разговора: акт класса поднимает счётчик `pc18_<класс>_go`, тело сцены — отдельный триггер на нём и
встаёт в очередь за репликой выдачи (иначе E1 scene1 уводила отряд на china_town раньше реплики
Бартоломью; `{ДАН}` ремастер говорит её до ухода). E1 scene7 — счётчик «сыграна»: `alive()` порта
не видит ушедшего актом `disappear` moru. Харнесс сквозь переводчик:
`pc18_h_house_e1_scene1_talk.kdr`.

Исправлено в порте по ходу: начальный счёт условий (`cond_init_all`) оставлял ложным
именованное `condition X = …;` с неизменным телом (`1`, `alive(x)`, `hero(x)`) — алиас заведён
раньше тела; теперь проход повторяется до неподвижности (тест `tests/unit/pc18_scenes_act.rs`).
Без этого ни одна проверка класса сцен не была истинной и сцены 1.8 не запускались.
Харнесс: `crates/harness/scenarios/pc18/pc18_e1_scene1.kdr` (сцена ставится швом `sandbox act`,
пока условий запуска переводчика нет в master).

`{ВЫВ}` Записи ниже — черновики для РУЧНОГО `pc18_scenes.act`: шаги сняты по псевдокоду; координаты `<X>,<Y>` снимаются по сетке 1.8 при написании файла. Условия в записях даны слитно (как в итоговом триггере); в файле условие строки таблицы уходит в `pc18_sscenes.act`, проверка класса — в `pc18_guard_<класс>`.


### 7.0 Условие по типу события


| тип 1.8 | условие порта |
|---|---|
| 1 start level L | `context(L)` (фаза — второй аргумент, если колонка задана; здесь пуста) |
| 2 exit L → T | переводчик: `context(T) & episode(N)`; точнее — `on_leave_level(L,T)`, второй аргумент порта = назначение (см. 6.5) |
| 3 kill X [L] | `on_dead(X)` [`& context(L)`] — событие шины 3 = смерть, не «убит игроком» {ПСК `sub_4F1690`}; ремастер тоже везде `on_dead` {ДАН} |
| 4 use X L | `context(L) & on_talk(X)` для людей (bartolomiu, troy, helen); для `gem` — `on_talk(gem)` или `on_use(gem)`: что шлёт шина 6 на машину, не установлено |
| 5 quest Q [L] | `passed(Q)` [`& context(L)`] (квест «закончен» = любое состояние ≥2, `passed` порта) |

`strigger` (однократный) у всех строк — по вычёркиванию строки `game.exe` (6.2, 6.5); сцена 1 — только
на первом разговоре (вопрос владельцу закрыт его замечанием 2026-10-13).

Ключи реплик — раздел 5 (`ss_<эпизод>_<сцена>_<кто>`).

### E1 scene1 — `use bartolomiu` в h_house (`sub_5B4A10`, слоты 2/3/5 `sub_5B4BB0`/`sub_5B4C70`/`sub_5B4D60`)

{ПСК} Камера на игрока; `player` идёт к гексу (8,15) {ДИЗ-данные: константы 8, 15 в
`sub_5B4A10`}; камера ведёт; дошёл (слот 4: объект ≠ `player0` → продолжать) → конец: игрок
ставится на (8,15) и уходит с уровня через выход этого гекса (`sub_5AD180`). Пропуск: то же сразу.
{ДАН} `h_house.grid` (8,15): `Joint:0x1` → `levels.txt` h_house `exit_1 = china_town`.

```
strigger pc18_e1_scene1 = context(h_house) & on_talk(bartolomiu) :
    sscene((walk(player,8,15) | camfollow(player))) & level(china_town).
```

Ремастер {ДАН}: то же внутри `on start` квеста `bartolomiu_1` (`_bartolomiu.act:7`), но идёт к
(23,15), реплики `shturm_start_game_05`, `bartolomiu_1_start`, `runz(player,hacker_leave)` —
реплики и зона `hacker_leave` — добавка ремастера, НЕ переводим. Совпадает: уход в china_town.
⚠️ Порядок с квестом `start_game` (держатель bartolomiu): в 1.8 разговор и стартует квест
(сообщение Start), и запускает сцену; кто первый — не установлено.

### E1 scene4 — смерть loris (`sub_5B5410` ctor, `sub_5B5510`, слот 4 `sub_5B5700`)

{ПСК} ctor запоминает место тела loris. Камера летит к месту смерти за 2 с; долетела → пауза
1 с → камера к игроку за 2 с → конец.

```
strigger pc18_e1_scene4 = on_dead(loris) :
    sscene((camfocus(loris) | wait(2)) & wait(1) & (camfocus(player) | wait(2))).
```

Ремастер `kill_loris` (`__sys.act:180`) {ДАН}: то же + `say(player,player_welcome_to)` —
реплика ремастера, НЕ переводим. Засада loris (`loris_in_ambush_*`) — ремастер, НЕ переводим.
Порт: `camfocus` на мёртвое тело — `logic/pol/death_place.rs`.

### E1 scene6 — `use troy` в cityhall (`sub_5B5AA0`, слоты 4/5 `sub_5B5F60`/`sub_5B5E60`, конец/пропуск `sub_5B5DE0`/`sub_5B5E20`→`sub_5B61D0`)

{ПСК} Только если `chill` жив, иначе сцена отменена. Камера на chill. Chill по очереди
проходит открытые двери `mhdoor_2l` → `mhdoor_5r` → `mhdoor_4l` (каждую открывает и ждёт время
открытия), подходит к troy, поворачивается к нему; камера на troy; **troy** (`this+44`) говорит
`episode1.scene6.troy` («Ну что скажешь, герой?», голос `script_scenes/guard/ssphrase_01`).
Пропуск/конец: chill ставится на свободный соседний с troy гекс.
{ДАН} двери есть в `cityhall.bsp`; chill — `spawn/cityhall.txt` (зона `chill`, label `p_a`).

```
strigger pc18_e1_scene6 = context(cityhall) & on_talk(troy) & alive(chill) :
    sscene(camfocus(chill)
        & open(mhdoor_2l) & open(mhdoor_5r) & open(mhdoor_4l)
        & (walk(chill,<X>,<Y>) | camfollow(chill))
        & camfocus(troy) & say(troy,ss_e1_scene6_troy)).
```

Не хватает: точки подхода (`<X>,<Y>` — соседний с troy гекс; troy стоит в зоне `governor`
`cityhall.grid` — снять гекс при переводе), поворота к troy, путь «через двери» — у порта
маршрут сам проходит двери (если `walk` открывает их — проверить). Ремастер `troy_brave` (квест,
`__sys.act:203`) — спавнит chill/bodyguard, `runz(chill,chi2)`, говорит chill
`troy_brave_guard` — своя постановка; совпадает только текст реплики. НЕ переводим как есть.

### E1 scene7 (7a — смерть lor во freezone, 7b — вход во freezone) (`sub_5B6550`, слоты 3/4/5 `sub_5B6860`/`sub_5B6A50`/`sub_5B69C0`)

{ПСК} Условия внутри: lor МЁРТВ, moru жив, player жив — иначе отмена (поэтому 7b на входе
срабатывает только после смерти lor). Камера на moru. Шаги:
1. moru проходит дверь `depot_s`; камера к `depot01a`;
2. moru проходит `depot01a` (ждёт открытия), tomas подходит к moru;
3. реплики: moru1, tomas1, moru2, tomas2, moru3 (`episode1.scene7.*`);
4. moru идёт к (24,3); через 1 с tomas к (24,4); {ДАН} оба гекса — `Joint:0x1` (выход
   `freezone.exit_1`);
5. moru дошёл → игрок говорит `episode1.scene7.hacker`; moru и tomas убираются с уровня.
Пропуск: двери открыть, moru/tomas убрать. ctor/старт делает tomas «своим» (`sub_4FF5C0(tomas,1)`).

```
strigger pc18_e1_scene7 = context(freezone) & dead(lor) & alive(moru) :
    sscene(camfocus(moru) & open(depot_s) & (walk(moru,<dx>,<dy>) | camfollow(moru))
        & open(depot01a) & walk(tomas,<mx>,<my>)
        & say(moru,ss_e1_scene7_moru1) & say(tomas,ss_e1_scene7_tomas1)
        & say(moru,ss_e1_scene7_moru2) & say(tomas,ss_e1_scene7_tomas2)
        & say(moru,ss_e1_scene7_moru3)
        & (walk(moru,24,3) | camfollow(moru)) & wait(1) & walk(tomas,24,4)
        & say(player,ss_e1_scene7_hacker))
    & disappear(moru) & disappear(tomas).
```

Одна запись покрывает 7a и 7b: условие-состояние `dead(lor)` и `context(freezone)` истинны и
после смерти lor на этом уровне, и при входе. ⚠️ moru в 1.8 — член отряда? (в `spawn/freezone.txt`
его нет {ДАН}; в `lift.grid` есть зона `moru`) — если герой, нужен `remove_hero(moru)` как у
ремастера; проверить по квестам `quests_1` (`add_hero(moru)`). Ремастер `moru_win_act`
(`__sys.act:121`) — та же сцена {ДАН}: зоны `moru1`, `moru2`, `moru_leave`, `destruct(depot01a)`
вместо открытия, реплики `moru_tomas_win_01..05` (тексты правлены) — совпадает по смыслу; зоны
ремастера в сетке 1.8 отсутствуют, переводим по гексам 1.8.

### E1 FinalVideo — уход cityhall → lift (`sub_5B6FF0`, `VideoScriptScene` `sub_5B1B90`)

{ПСК} Сразу ролик `e2_1.bik`, сцена кончается. {ДАН} файл `video/e2_1.bik` (15,9 МБ) = ремастеру
`Video/episode2.bik` того же размера.

Порт: события «уход в уровень T» нет. Варианты (решает владелец):
- (а) `strigger pc18_e1_final = context(lift,0) & episode(1) : movie(e2_1).` — ролик ПОСЛЕ загрузки
  lift (у 1.8 — до); простейшее;
- (б) расширить `on_leave_level` целью (изменение языка, не перевод).
Ремастер {ДАН}: отдельная карта `lift_temp` + `movie(episode2,lift)` — НЕ переводим (карты нет).
Плюс: порт играет `video/<имя>.bik` напрямую (`Assets::film` ищет без учёта регистра каталога,
декодер `crates/bink`; ролики 1.8 проверены сверкой с эталоном) — перекодировка не нужна.

### E2 scene1 — вход в prison (`sub_5B70E0`, слоты 2/3/4 `sub_5B73A0`/`sub_5B7440`/`sub_5B74D0`)

{ПСК} Только если на уровне есть машина `mini_truck` (`sub_5ADB40`; {ВЫВ} грузовик отряда).
Машина ставится на (13,67) или (50,67) (по стороне входа), едет к (32,56); пролёт `Camera01`
(`.cameras` prison); открывается `door_entr_01`; машина едет к (32,50); открывается
`door_entrance02`; пауза на время открытия; конец. Конец/пропуск: машина на (32,50), обе двери
открыты, камера на машине.
{ДАН} `prison.bsp`: `Door_Entr_01`, `Door_Entrance02` есть (регистр другой — сравнение имён у порта
без регистра?); зоны под грузовик в `prison.grid` нет; строки `mini_truck` в `spawn/prison.txt` 1.8
нет (у ремастера есть, зоны `truck1/2`, пустая фаза).

```
strigger pc18_e2_scene1 = context(prison) & alive(mini_truck) :
    sscene(cam(Camera01,<t>) | (walk(mini_truck,32,56) | camfollow(mini_truck)))
    & open(door_entr_01) & (walk(mini_truck,32,50) | camfollow(mini_truck)) & open(door_entrance02).
```

Не хватает: постановки машины на гекс (у 1.8 — вход из gigamarket/science даёт (13|50,67));
если грузовик — герой, порт сам ставит его на вход. Ремастер {ДАН} `prison_*_act_a/b`
(`__sys.act:412..489`) — тот же проезд (32,56)→(32,48) и те же двери, но с героями jerom/tony/job
и спавном `mini_truck`/`mini_truck_2` — расширение ремастера, НЕ переводим.

### E2 scene2 — квест `1_11_quest` закончен, lift (`sub_5B7710`, `sub_5B8870`, `sub_5B8A30`, слоты 2..5 `sub_5B7900`/`sub_5B79A0`/`sub_5B83A0`/`sub_5B8320`)

{ДАН} `1_11_quest` (в выходе `q_1_11_quest`; «Анархия», держатель tom). {ПСК} Предательство Тома:
1. создаются 6 тел из `people.txt` `soldier` и ставятся на первые свободные гексы (4, 21..40);
   {ДАН} это зона `syndicate` (`lift.grid`, 14 гексов (4,21..)); каждому: `penta2` + 28
   `standart_police_shell`, граната `fiery_grenade`, патроны `advanced_police_shell`×6+4,
   `shock_police_shell`×4, `light_police_shell`×4, импланты `strength_amplifier`×3,
   `accuracy_implant`, подкоманда `s_a`, ИИ включён (`sub_4F26B0(...,3)`);
2. камера на первом солдате за 1 с; `tom` (торговец) — `sub_5B0B80` (не разобрано; {ВЫВ} убирает/
   переставляет tom);
3. все 6 бегут к гексам вокруг игрока (смещения ±1..2 от гекса игрока), поворачиваются к нему;
   конец — когда все встали.

```
strigger pc18_e2_scene2 = context(lift) & passed(q_1_11_quest) :
    sscene(spawnz(pc18_soldier) & (camfocus(pc18_soldier) | wait(1))
        & (run(pc18_soldier,<x>,<y>) | ...)).
```

Не хватает: (1) «бежать к игроку» — цели гексов вычисляются от игрока, в языке только
константы → брать `run` к фиксированным гексам у прилавка tom или к зоне игрока; (2) поворота;
(3) адресовать 6 одинаковых тел из одной строки spawn — у порта имя = label/people; ремастер
сделал 4 строки `soldier`, `soldier_b`, `soldier_d`, `soldier_e` с отдельными `people`.
Нужны строки spawn (7.y). Ремастер `mad_mad_tom_run_act` (`_tom.act:72`) — Том убегает, солдаты,
реплики — своя постановка, НЕ переводим; совпадает: условие (lift, квест 5 Тома закончен) и
солдаты в зоне `syndicate`.

### E2 scene3 — смерть rg в science (`sub_5B8C20`, слот 4 `sub_5B8DB0`)

{ПСК} Открыть `door_01`, камера к двери за 1 с, конец. {ДАН} `Door_01` в `science.bsp`.

```
strigger pc18_e2_scene3 = context(science) & on_dead(rg) : sscene((camfocus(door_01) | wait(1)) & open(door_01)).
```

Ремастер `dead_rg` + `dead_rg_door_act` (`__sys.act:352`) {ДАН} — то же открытие + фаза, журнал,
отношения — добавки ремастера НЕ переводим.

### E2 FinalVideo1/2 — gigamarket → hall, police_dept → hall (`sub_5B8E00`)

Ролик `e3_1.bik` (= ремастеру `episode3.bik`). Порт: как E1 FinalVideo, вариант (а):
`strigger pc18_e2_final = context(hall) & episode(2) : movie(e3_1).` Ремастер: `hall_temp` +
`movie(episode3,hall)` — НЕ переводим.

### E3 scene1 — `use gem` в cybercenter (`sub_5B8EF0`, слот 4 `sub_5B9220`)

{ПСК} Открыть все двери `door_1`..`door_9` и `door_entr_01`..`door_entr_04`; камера к `door_2`;
пауза на время открытия `door_2`; конец. {ДАН} `cybercenter.bsp`: `door_1`, `door_9` есть,
`door_entr_04` — НЕТ (открытие несуществующей двери у 1.8 — пустая операция; у порта проверить,
что `open` неизвестного объекта не рушит сцену). `gem` — строка `spawn/cybercenter.txt` 1.8
(`people=gem`, зона `gem`, фазы 0.1).

```
strigger pc18_e3_scene1 = context(cybercenter) & on_talk(gem) :
    sscene(open(door_1) & ... & open(door_9) & open(door_entr_01) & ... & (camfocus(door_2) | wait(<t>))).
```

Ремастер `gem_start_act`/`gem_boom_act` (`__sys.act:602..636`) — gem выходит, говорит, взрывается
— своя постановка, НЕ переводим.

### E3 scene2 — `use helen` в radar (`sub_5B92F0`, слоты 2..5 `sub_5B96F0`/`sub_5B97B0`/`sub_5B9AB0`/`sub_5B9A20`)

{ПСК} Предательство Хелен: создаются 5 тел `specops` (`people.txt`), ставятся на свободные гексы,
перебирая (54+i/5, 34−i%5) — {ДАН} в `radar.grid` зоны там нет; каждому `k16` + 30
`standart_army_shell`; каждый идёт на 6 гексов западнее; камера на третьем; затем по таймерам
бегут к (24,9), (25,20), (46,50), (15,36), (46,65) {ДИЗ-данные: таблица `0x6C0570`}; конец —
подкоманда `ss_a`, ИИ включён.

```
strigger pc18_e3_scene2 = context(radar) & on_talk(helen) :
    sscene(spawnz(pc18_specops_a) & ... & (walk(pc18_specops_a,<x-6>,<y>) | camfocus(...))
        & run(pc18_specops_a,24,9) | run(pc18_specops_b,25,20) | ...).
```

Не хватает: ЗОНЫ спавна в радаре (самое серьёзное: `spawnz` ставит в зону сетки, у 1.8 там зоны
нет; варианты — ближайшая существующая зона (`specops` 23 гекса — в другом месте карты) или
глагол «поставить на гекс»). Ремастер `treason_hln_act` (`_helen.act:15`) — своя постановка,
НЕ переводим.

### E3 scene3 — смерть mortimer (`sub_5B9E00` ctor, `sub_5B9F50`, слоты 3/4/5 `sub_5BA110`/`sub_5BA200`/`sub_5BA1B0`)

{ПСК} 1 с пауза; камера к машине `gem` (`sub_5ADD20`), `sub_53C630(gem,0)` (не разобрано);
пауза; игрок: `episode3.scene3.hacker1`; если в отряде tony — tony идёт к точке у места смерти,
реплики tony1, hacker2, tony2; если ещё и job — job: `job`, tony: tony3.

```
strigger pc18_e3_scene3 = on_dead(mortimer) :
    sscene(wait(1) & (camfocus(gem) | wait(1)) & say(player,ss_e3_scene3_hacker1)).
strigger pc18_e3_scene3_tony = on_dead(mortimer) & hero(tony) :
    sscene(walk(tony,<x>,<y>) & say(tony,ss_e3_scene3_tony1) & say(player,ss_e3_scene3_hacker2)
        & say(tony,ss_e3_scene3_tony2)).
strigger pc18_e3_scene3_job = on_dead(mortimer) & hero(tony) & hero(job) :
    sscene(say(job,ss_e3_scene3_job) & say(tony,ss_e3_scene3_tony3)).
```

⚠️ Три отдельных триггера на один сигнал — порядок их сцен не гарантирован; надёжнее один
триггер с ветвлением, которого в языке нет → три варианта условия
(`nohero(tony)` / `hero(tony)&nohero(job)` / `hero(tony)&hero(job)`), каждый с полной цепочкой.
Ремастер {ДАН}: `cybr_tony_act_a/b` (`__sys.act:638..664`) — та же схема «tony+job / tony без
job», но запуск по зачистке уровня, свои реплики; `dead_mortimer` — фаза/журнал ремастера. НЕ
переводим, кроме совпадающей схемы ветвления.

### E3 scene4 — смерть gann в spaceport (`sub_5BA7C0`, слот 4 `sub_5B8DB0`)

{ПСК} Открыть `ffield_01`, камера к нему за 1 с, конец. {ДАН} `FField_01` в `spaceport.bsp`.

```
strigger pc18_e3_scene4 = context(spaceport) & on_dead(gann) : sscene((camfocus(ffield_01) | wait(1)) & open(ffield_01)).
```

Ремастер `dead_gann` (`__sys.act:687`) — то же открытие + реплики katrin/player, фаза — добавки НЕ
переводим.

### E3 FinalVideo — spaceport → dock (`sub_5BA900`)

Ролик `e4_1.bik`. Порт: `strigger pc18_e3_final = context(dock) & episode(3) : movie(e4_1).`
Ремастер `start_yacht_act` + `movie(episode4,dock)` на карте `spaceport_temp` — НЕ переводим.

### E4 scene1 — смерть roby в reactor (`sub_5BA970` ctor, `sub_5BAAE0`, слоты 3/4 `sub_5BAC80`/`sub_5BAD20`)

{ПСК} ctor: робот roby говорит `episode4.scene1.roby` (голос `script_scenes/roby/ss_phrase`),
запоминается его место. Камера к месту roby за 2 с; затем к `door_16` за 1 с; дверь открывается;
пауза на время открытия; конец. Пропуск: открыть `door_16`.
{ДАН} `door_16` в `reactor.bsp`; roby — `spawn/reactor.txt` 1.8 (`people=roby`, зона `roby`).

```
strigger pc18_e4_scene1 = context(reactor) & on_dead(roby) :
    sscene(say(roby,ss_e4_scene1_roby) & (camfocus(roby) | wait(2)) & (camfocus(door_16) | wait(1)) & open(door_16)).
```

Ремастер `dead_roby_act` (`__sys.act:776`) — `roby_soul`, реплики отряда, журнал — НЕ переводим;
`roby_ambush_act` — ремастер. ⚠️ `say` от мёртвого тела: у 1.8 реплика звучит в момент смерти
(ctor); у порта проверить, что `say(roby,…)` для мёртвого roby показывается.

**Доводка (2026-10-13).** E2 scene2: `sub_5B0B80` — снять сущность с уровня (`sub_574EA0`,
менеджеры, `sub_53F870`) = `disappear(tom)`; солдаты идут ШАГОМ (`sub_5AECF0`), не бегом, к клеткам
`(0,+1) (+2,0) (+1,+2) (−1,−1) (−2,−1) (−1,+1)` от игрока `{ДИЗ 0x5B7AA8..0x5B7CD3}`, недоступная
пропускается (`sub_5AF790`), затем поворот к игроку (`sub_5AF800`). E3 scene2: клетки specops
`(54+i/5, 34+i%5)` `{ДИЗ 0x5B9470..0x5B949F}` (запись выше «34−i%5» неверна), `sub_5AEC30` —
поставить на клетку. E3 scene3: `sub_53C630(gem,0)` — гибель без виновника (события 6/5, стратегия
гибели) = `die(gem)`; tony бежит (`sub_5AF050`) к клетке места смерти mortimer. Недостающее языку —
глаголы порта `kdr_face`, `kdr_place`, `kdr_surround`, `kdr_runto` (`logic/pol/act_port.rs`).

### 7.x Сводка: чего не хватает языку актов

1. Поставить тело на гекс без зоны (E2S1 грузовик, E2S2/E3S2 пропуск, E3S2 спавн в радаре).
2. Цели «к игроку/к телу» вычисляемые, а не константы (E1S6, E1S7, E2S2, E3S3).
3. Поворот к точке (E1S6, E2S2).
4. Событие «уход с уровня L в уровень T» — есть: `on_leave_level(L,T)` (6.5).
5. Ветвление внутри одной сцены (E3S3) — только раздельными триггерами.
6. Пропуск сцены с «доведением до конечного состояния» (слот 3) — у порта своя логика `sscene`,
   конечные постановки 1.8 (телепорт, открыть двери) надо дописывать после `sscene(...)` вне
   сцены, как сделано у E1S7.
7. Имена ключей с точкой нельзя: `say` принимает `.` как разделитель аргументов
   (`parse.rs` `dot_sep`) → ключи `ssphrases` переименовать (раздел 5).


### 7.y Строки spawn для сцен

Формат строки {ДАН} (одинаков у 1.8 и ремастера): `people phase zone quantity label direction
team hands implants backpack body head knee_left knee_right`. Пустая `phase` у ремастера —
строка только для `spawnz` скрипта (`soldier` в `lift.txt`, `mini_truck` в `prison.txt`).

Наличие {ДАН} (`/tmp/conv18/spawnq.py`):

| нужно сцене | 1.8 | ремастер |
|---|---|---|
| E2S2 lift: 6 × `soldier`, зона `syndicate` | строки нет; `people.txt` `soldier` есть; зона `syndicate` в `lift.grid` есть (14 гексов) | `soldier` ×3 зона `syndicate` label `s_a`, + `soldier_b/d/e` |
| E3S2 radar: 5 × `specops` | строки с пустой фазой нет; `specops` есть только как фазы 0 с зонами `specops*` | своя постановка |
| E2S1 prison: `mini_truck` | нет строки, нет зоны | `mini_truck`, `mini_truck_2` (зоны `truck1/2`) |
| E1S7 freezone: moru | строки нет (герой? см. сцену) | как герой |
| остальные (bartolomiu, loris, troy, chill, lor, tomas, rg, gem, mortimer, gann, roby, helen, tom) | есть, зоны в сетках есть | есть |

**Сделано иначе, чем предлагалось (2026-10-13)** `{ВЫВ ПОРТА}`: строки только для `spawnz` лежат
в ДОБАВОЧНОМ файле `Scripts/Spawn/scripted/<карта>.txt` (формат таблицы спавна) слоя
`kdrport_update/pc18/`; порт дописывает его к таблице карты ТОЛЬКО на проходе `spawnz`
(`GameScene::scripted_spawn_rows`), загрузочный проход строк с пустой фазой не ставит. Переводчику
spawn-таблицы писать НЕ нужно (и данных игры в поставке нет). Сейчас:

- `soldier` для lift (×6, зона `syndicate`, метка `s_a`) пишет переводчик в переведённый
  `Scripts/spawn/lift.txt` (раздел 12) — в добавочном файле его нет, иначе `spawnz(soldier)`
  поставил бы двенадцать;
- `radar.txt`: `specops` ×5, `k16_normal`, `add_16_normal`, `armor_1`, метка `ss_a` — **в зону
  `specops` 1.8** (зоны у `(54,30..34)` нет; потеря места появления, см. 7.x п.1);
- `mini_truck` для prison — не нужен: `{ДАН}` грузовик 1.8 стоит на lift/gigamarket с командой
  `none`, отряд его забирает и привозит сам; проверка класса — `hero(mini_truck)`.

## 8. Пролёты камеры и транспорт (этап 8)

### 8.1 `.cameras` — переводчику писать нечего

`{ДАН}` Файлы `models/h_house.cameras` (1 камера `Camera01`, 100/100 ключей, 16.33 с) и
`models/prison.cameras` (`Camera01`, 5/5, 10.93 с) в `models.pak`; в `upd1_*` и у ремастера
файлов `.cameras` нет.

Формат — текст `{ДАН}`+`{ПСК}`:

```
Cameras Number:1
Camera01
Angles Keys:5
Trans Keys:5
0[-0.303759 -0.0356422 -0.110953 0.945595]1.5[-0.312272 -0.0642475 -0.191006 0.928373]...
0[8.89793 52.1773 10.0541]1.5[28.544 52.1773 10.0541]...
```

На камеру: имя, `Angles Keys:n`, `Trans Keys:m`, строка n ключей поворота `t[a b c d]`, строка m
ключей места `t[x y z]`; `t` — секунды. Порядок кватерниона `x y z w` `{ПСК}` — снят с писателя
`sub_5BEEF0` (печатает поля узла `+6 +7 +8 +5`); **до кода сверить читатель `sub_5BECA0`**.
Координаты — мира уровня, как в `.bsp` `{ДАН}`.

**Сделано (2026-10-13).** Порядок сверен дизассемблером: kdgame `sub_440380` читает `t`, `[`, `a b
c d`, `]` и зовёт `sub_4B0680(q, d, a, b, c)` (`0x440484..0x44048E`) — в памяти `(w, x, y, z)` =
`(d, a, b, c)`; `game.exe` `sub_5BECA0` — то же (`0x5BED90..0x5BEDF2`). Смысл: `Cameraman`
`sub_4C65B0` кладёт в трек кватернион базиса камеры (столбцы «вправо, вверх, −вперёд») с `w = −w`,
взгляд = `R(w=−w)·(0,0,−1)` `{ПСК}`; `{ДАН}` только так «верх» камеры над горизонтом на всех 105
ключах обоих файлов. Код: читатель `data/level/cameras.rs`, пролёт `Camera::play_spline`
(ключ текущей позы на `−0.1`, выровненный конец на `+0.05`, как `sub_4C65B0`), глагол
`camspline`/`cam` (`act_cam::spline_start`, `PoL::CamSplineAct` `sub_631F90`/`sub_632150`), пролёты
уровня лениво при первом обращении. Ремастер и ВЗ файлов не несут — читатель отвечает пустотой
(тест `tests/scene/pc18_cameras_and_routes.rs`). Харнесс: `pc18_prison_camera01.kdr`. Флаг
интерфейса пролёта прочитан и перенесён (2026-10-13): объект `sub_403F60()+32` — уровень
(`PoLGameLevel`, слот 32 мира), слоты 72/76 — `sub_41E3E0`/`sub_420A40` `{ДИЗ}` (`mov al,
[0x70c048]` / `mov [0x70c048], al`), байт «все этажи» (тот же, что `Home`; лимит этажа рисовки
`(byte != 0) + 1`, `sub_420F30` → `oct_tree_drawer` `sub_417F40`). `start` запоминает и ставит 1,
конец возвращает — на пролёте видны крыши. Порт: `ScriptWorld::show_all_floors` → `floor_visibility`. Глазами владельца: пролёт prison (сцена `Episode2::Scene1`).

Читатели `{ПСК}`: `game.exe` `sub_4A5370` (`"models/" + уровень + ".cameras"`, нет файла — тихо;
карта имя → два трека в объекте уровня `+2196`, зовётся из загрузки уровня `sub_4A3FC0`). kdgame
читает ТОТ ЖЕ формат по тому же пути: `sub_41E3F0` (`{ДИЗ}` строка `0x6832B4`) из `sub_41EF70`,
проигрыватель `PoL::CamSplineAct` (vtable `0x69AA2C`, `sub_631F90`/`sub_632150`): камера по
имени, `t == 0` — оба трека целиком, иначе стоять в начальной позе `t` секунд; конец акта —
последний ключ.

Кто проигрывает в 1.8 `{ДИЗ: строки, vtable; ПСК: логика}`: живой пролёт один — prison
`Camera01` во вступлении `Episode2::Scene1` (`sub_5B70E0`). h_house `Camera01` зовёт только
`Episode1::Scene2` (мёртвая сцена), `Camera02` — мёртвая `Episode1::Scene3`, в данных её нет.

`{ВЫВ}` Это общий движок, а не особенность 1.8: файл уже лежит там, где его ищет движок kdgame.
Работа в ПОРТЕ, не в переводчике: (1) читатель `.cameras` при загрузке уровня (≙ `sub_41E3F0`);
(2) глагол `camspline(name[, t])` ≙ `CamSplineAct` — сейчас заглушка (`logic/pol/act_cam.rs`);
интерполяцию брать у `Cameraman` kdgame, не выдумывать. Сцена `Episode2::Scene1` в ручном
`pc18_scenes.act` зовёт `camspline(Camera01)`. Соглашение осей камеры сверить на prison
(проверка глазами владельца).

### 8.2 `LVLSPL` — маршруты автобусов

Раскладка `{ПСК sub_4A57D0}`, `{ДАН}` размеры сходятся байт в байт на всех 28 картах:

```
u32 n
n × { имя до NUL; u32 kind; u32 npts; npts × { f32 p[3]; f32 t[3]; u8 flag } }   ; точка 25 байт
```

- `p = (x, y, s)`: x, y — мир; `s` 0..1 — не высота (похоже на параметр хода `{ВЫВ}`); `t` —
  касательная.
- `kind 0` `{ПСК}`: точки режутся на куски до точки с `flag != 0` включительно, кусок
  растеризуется в список клеток (`sub_4A0FA0` мир → клетка); карта `имя → куски клеток` в
  объекте уровня `+2180`; читает ИИ `bus(<имя>)` — `SimpleBusRoute` (`sub_5172C0`, строка
  `"SimpleBusRoute: "`, `logic2\DirtyLinks.cpp`).
- `kind 1`: сплайн контрольных точек (`+2188`), ИИ `setednpc(<имя>)` (`SimpleCheckPoints`,
  `sub_517BB0`). В данных никем не используется.
- `LVLMONORAIL` пуста везде, строки `LVLMONORAIL` в `game.exe` нет `{ДИЗ}`.

| карта `{ДАН}` | пути | кто ездит в 1.8 |
|---|---|---|
| china_town | `train01`, `train02` (kind 0, 4 точки, флаги `0110`) | `city_bus_02` ×2, зоны/метки `china_train1/2` → `bus(train01/02)` |
| police_dept | `train01`, `train02` (то же) | `city_bus_01` ×2 |
| gigamarket | `train01` (6 точек, `010010`) | `city_bus_01` (зона `bus`) |
| bar | `train01`, `train02` | никто |
| science, suburbia | `car04`/`car01` | никто |

Флаги режут маршрут на ТРИ куска: **кусок кончается точкой с флагом, следующий начинается С НЕЁ**
`{ДИЗ}` (`v101 = прочитано − 1`): `0110` → `[p0→p1]`, `[p1→p2]`, `[p2→p3]`; `010010` → `[p0→p1]`,
`[p1→p4]`, `[p4→p5]`. Шаг растра — `s += 1/(|b−a|·4)` по ТРЁМ компонентам (`sub_4248E0` = `sqrt`,
`0x661528` = `4.0`, `0x4A5AD0..0x4A5B8D`), конец отрезка не берётся, повтор клетки подряд
выкидывается. (Прежняя запись `[p0,p1],[p2],[p3]` неверна.)

Ремастер `{ДАН}`: оставил `bus(train01/02)` в `spawn/ai.txt`, но строкам автобусов дал ПУСТУЮ
фазу и по три имени (`city_bus_02/02a/02b`, …), добавил в `.grid` новые зоны (china_town
`china_train3/5/6/7/8`, police_dept `china_train3/5/6/8`, gigamarket `bus_start/bus_go1/bus_go2`)
и `_bus_turn.act`: по ходам `spawnz(bus)` → `disappear & spawnz(bus_a)` → `bus_b` →
`disappear`. Т.е. езда по маршруту заменена «прыжком по трём остановкам за ход» — те же три
куска `LVLSPL`. `{ВЫВ}` kdgame умеет `SimpleBusRoute` (`sub_5220D0`, `sub_522C60`), но маршрут
берёт у уровня, а в `.mllev` маршрутов нет — отсюда замена у ремастера.

`_monorail.act` (объекты `train_11/12`) и `_airbus.act` (`ship_1`) — своё ремастера: объектов в
`.bsp` 1.8 нет, монорельса в `game.exe` нет `{ДИЗ: поиск строк}`. **Не переводим.**

**Сделано (2026-10-13):** `data/level/bsp.rs` читает `LVLSPL` вместе с картой (`LevelDocument::routes`,
`bsp::routes`), куски вида 0 в клетках (`Route::cells_by_chunk`) лежат у уровня
(`LevelData::bus_routes` ≙ карта `+2180`); тесты на выдержке и на всех картах 1.8, харнесс
`pc18_china_town_routes.kdr` (`china_town`: `train01` куски 10/41/25 клеток, `train02` 10/53/13).

**Модель «как ремастер» не сделана** — несоразмерно без нового устройства: `_bus_turn.act`
двигает автобус `disappear(X) & spawnz(X_a)`, т.е. держит на каждую остановку СВОЁ тело
(`city_bus_02/02a/02b` — три строки `tech.txt` ремастера). У 1.8 тело одно (`city_bus_01/02`), а
`spawnz(X)` ставит ВСЕ строки с пустой фазой и этим `people`, `disappear(X)` снимает все тела `X`;
на `china_town` два автобуса с одним `sys_id`. Чтобы повторить ремастер, нужно одно из: (1)
строки `tech.txt` под каждую остановку (замена всего `tech.txt` 1.8 в поставке); (2) зоны
остановок из кусков (синтетические зоны сетки) плюс глагол «переставить тело в зону»; (3) — ближе
к движку — подключить готовый узел `BusNode` порта (`logic/ai/ai_bus.rs`, швы `BusWorld`:
`cell_kind`, `entry_cell`, `next_leg`) к `LevelData::bus_routes` по `SimpleBusRoute` `game.exe`
(`sub_5172C0`, строка `"SimpleBusRoute: "`; не прочитан). Узел и данные есть, нет только
`SimpleBusRoute`. Решение — координатору/владельцу.

**Сделано путь 3 (2026-10-13, по задаче координатора):** `SimpleBusRoute` `game.exe` прочитан
`{ДИЗ}`: слот 3 `sub_517050` — номер куска, на ПОСЛЕДНЕЙ клетке которого стоит автобус: последний →
3 (конечная), предпоследний → 2 (остановка), другой → 0, не конец куска → 1; слот 4 `sub_517130` —
с `1` первая клетка первого куска, с `0` (конструктор `sub_50F590`) случайная: кусок
`(int)((N−1)·r)`, клетка `(int)((len−2)·r)` + курс на следующую; слот 5 `sub_5172C0` — с конца
куска `k` весь кусок `k+1`, из середины — остаток куска, ответ развёрнут (путь движка хранится с
конца), вне маршрута — исключение. Порт: `ai_bus::BusRoute`, швы сцены `world/bus_routes.rs`,
размещение конструктора при входе в уровень. Харнесс `pc18_china_town_bus.kdr`. Два `city_bus_02`
различаются меткой → `ai.txt`. Предложения А/Б ниже больше не нужны.

**Решение владельца** (было; закрыто путём 3):
- **А** (ближе к движку): порт читает `LVLSPL` в данные уровня и делает `SimpleBusRoute` по kdgame
  (`sub_522C60`); переводчик ничего не пишет.
- **Б** (как ремастер): ручной файл `kdrport_update/pc18/` = своя версия `_bus_turn.act` + строки
  спавна с пустой фазой; но зон трёх остановок в `.grid` 1.8 нет — их пришлось бы строить из
  кусков `LVLSPL`, это новое устройство.
## 9. Что сейчас подмешивается и что положить в `pc18/`

{ДАН} `kdrport_update/Scripts/acts/__sys.act` — это `__sys.act` ремастера с правкой порта
(строка 21 и `prison_*_trigger_*`: счётчик `prison_scene_played`), `zzz_kdr_patches.act` — три
триггера дверей prison ремастера. Оба про кампанию ремастера (`first_scene_act` со
`spawnz(armored_vechicle)`/`spawnz(specops*)`, квесты ремастера, карты `lift_temp`/`hall_temp`).
`PolRuntime::from_sources` сливает все `.act` в одно пространство имён (`runtime/state.rs:91`).
На 1.8 они частично срабатывают (например `start_game = context(h_house,0) & hero(player)` →
`first_scene_act` — «чужой штурм» из этапа 3) → для `pc18/` НИЧЕГО из нынешних файлов не
переносим; оба — в `kdr/` (этап 3 `multi-game.md`).

`kdrport_update/pc18/Scripts/acts/pc18_scenes.act` (ручной, наш текст) — 13 сцен из раздел 7.
Переводчик генерирует: реплики `ssphrases` в `locale.txt`, дописанные строки spawn. Видео —
перекод `video/e{2,3,4}_1.bik` (имена для `movie(...)` — `e2_1`, `e3_1`, `e4_1`).


## 10. Что делает код переводчика, что — ручной файл

| что | кто | файл |
|---|---|---|
| имена из колонок таблиц | код | `kdrport_converted/Scripts/pol/locale2.txt` |
| задания `quests_1..4` (квесты, тексты, журнал, условия эпизода/фазы, счётчики `started`, стирание на смене эпизода) | код | `pc18_common.act`, `pc18_quests_N.act`, `locale.txt` |
| болтовня `phrases_1..4` | код | `random_phrases.txt`, `locale.txt` |
| реплики сцен `ssphrases.txt` | код | `locale.txt` (ключи `ss_e<N>_scene<M>_<кто>`) |
| триггеры запуска сцен `sscenes/episode0..3.txt` | код | `pc18_sscenes.act` |
| строки spawn для сцен | ручной добавочный файл (только для `spawnz`) | `kdrport_update/pc18/Scripts/Spawn/scripted/<карта>.txt` |
| тела 13 сцен + проверки классов | ручной | `kdrport_update/pc18/Scripts/acts/pc18_scenes.act` |
| системные счётчики, нужные сценам (`nturns` и т.п., если сцены их используют) | ручной | `kdrport_update/pc18/Scripts/acts/pc18_sys.act` |
| ролики `e2_1`/`e3_1`/`e4_1.bik` | играются напрямую (`crates/bink`), перевод не нужен | каталог игры |
| `.cameras` | порт (читатель + `camspline`), не переводчик — сделано | — |
| автобусы `LVLSPL` | порт читает пути и куски; движение — открыто (8.2) | — |
| `unit_inv.txt`, `camera.txt`, `grenade.txt`, `loadprogress.txt` | ручные, этап 4 | `kdrport_update/pc18/Scripts/pol/` |
| исправления ошибок данных 1.8 (`dead(jackov)`, `quest(03_13,…)`, `quest(03_09,…)`) | ручной патч, только по решению владельца | `kdrport_update/pc18/…` |

Переводчик НЕ пишет ничего, что есть только у ремастера (сцены `first_scene_act`, засада loris,
`_monorail`, `_airbus`, карты `*_temp`, голоса напоминаний, правленые тексты, переименования
заданий).

Тесты переводчика (до кода, по правилам проекта; без зашитых чисел одной версии данных):
- разбор → вывод → разбор парсером порта: ни одного `skipped`, ни одного `unresolved`, кроме
  ожидаемых несуществующих заданий из 3.5 (их список — из данных, не константой);
- каждое задание 1.8 даёт `quest` с тем же числом задач, что `sub_5821A0` нашёл бы подстрокой;
- опечатки наград (подстрока не найдена) — в журнале, не в выводе;
- `Phase` пустая → набор `{0}`; `0,1,2,3` и `0;1;2;3` дают одно условие;
- голос: текст обрезан до `$(`, звук `путь.wav`;
- повторный запуск при той же метке ничего не пишет; изменённый вход — пишет заново;
- интеграционный: старт порта на 1.8 — реестр собирается, `on_talk(bartolomiu)` на h_house
  выдаёт `start_game` и запускает `pc18_scene_e1_scene1`.

## 11. Открытые вопросы владельцу (сводно)

Решения координатора 2026-10-13 (этапы 5–6 сделаны по ним; итог — раздел 12):
1. держатель умер до выдачи — как `game.exe` (оказалось: тихо и без наград, правки машины не
   нужно, см. 3.8 п.1);
2. метка переводчика пишется в сейв (`SaveHeader::converter`), при несовпадении — предупреждение в
   журнал, сейв грузится;
3. ошибки данных 1.8 переводятся буквально, исправления — отдельным будущим патчем (список —
   раздел 12);
4. болтовня — как `game.exe`: колонка `episode`, выбор по (эпизод, фаза), запасная строка роли;
   первая фраза — ключи пишутся, показа в порте пока нет;
5. повтор сцен — как `game.exe` (виды триггеров — раздел 6.5);
6. ролики — после входа в целевой уровень (вариант (а)); 7. глаголы сцен — агенту этапа 7.


1. Смерть держателя до выдачи: награда Passed у порта теряется (3.8 п.1).
2. Версия переводчика и сейвы 1.8 (раздел 1).
3. Ошибки данных 1.8 — переводить буквально (как сейчас) или чинить патчем (3.5).
4. Болтовня: колонка `episode` в `random_phrases.txt`; первая фраза (4.3).
5. ~~Повтор сцен~~ — закрыто: у `game.exe` сыгранная сцена вычёркивает строку таблицы (6.2), все
   строки — `strigger` (раздел 13).
6. Ролики эпизодов: сейчас после входа (`context(T) & episode(N)`); `on_leave_level(L,T)` у порта
   уже различает назначение — можно ставить в момент ухода, как `game.exe` (6.5).
7. Глаголы, которых нет в языке актов (7.x): поставить тело на гекс, цель «к игроку»,
   поворот, ветвление. Без них E2 scene2 и E3 scene2 переводятся с потерями.
8. Автобусы: координатор выбрал «как ремастер» (Б); пути читаются, движение не сделано — три
   пути в 8.2.
9. ~~`.cameras`: порядок кватерниона~~ — сверено дизассемблером (8.1).

Неснятое разведкой (не решения, а дочитать до кода): ~~режимы ходьбы~~ (снято: 1 = бег,
2 = шаг, раздел 7); `sub_5B0B80` (E2 scene2, tom); `sub_53C630` (E3 scene3, gem); что шлёт событие
«использование» на машину `gem`; в отряде ли `mini_truck` у 1.8; кто говорит сообщения задания
без держателя (3.4); первая фраза — когда зовётся `FirstPhraseManagerImp`.

## 12. Итог кода этапов 5–6 (2026-10-13)

Код: `crates/kdgame/src/data/convert_pc18/` (`mod.rs` — механизм, метка, запись; `names.rs` —
`locale2.txt`; `phrases.rs` — болтовня; `quests.rs` — задания; `scenes.rs` — `ssphrases` и
триггеры сцен; `spawn.rs` — строка `soldier`). Подключение — `data::vfs` (`Assets::converted`),
`CONVERTER_VERSION = 1`. Порт: `logic::ui::random_phrases` читает колонку `episode` (корзина по
эпизоду и фазе, `bucket_at`), `GameScene::play_random_phrase` берёт фазу кампании и строку роли
тела (`hero`/`enemy`/`civilian`/`antihero`, `{ПСК sub_4FDDD0}`) — только у таблицы 1.8; сейв —
`SaveHeader::converter` + `logic::saves::converter_mismatch`.

**Договорённость с ручным `pc18_scenes.act` (этап 7).** Переводчик ссылается на имена, которые
объявляет ручной файл, по классу фабрики `sub_5B25E0`:
`e1_scene1 e1_scene4 e1_scene6 e1_scene7 e1_finalvideo e2_scene1 e2_scene2 e2_scene3
e2_finalvideo e3_scene1 e3_scene2 e3_scene3 e3_scene4 e3_finalvideo e4_scene1` (плюс мёртвые
`e1_scene2/3/5` — в таблицах их нет). Для каждого: `condition pc18_guard_<класс> = …;` и именованный
акт `pc18_scene_<класс> = …;`. Реплики — ключи `ss_e<N>_scene<M>_<кто>` в переведённом `locale.txt`
(`ss_e1_scene6_troy`, `ss_e1_scene7_moru1` …, `ss_e4_scene1_roby`). Отряд E2 scene2 — строка
`soldier` (пустая фаза, зона `syndicate`, 6 тел, подкоманда `s_a`) в переведённом
`Scripts/spawn/lift.txt`: сцена зовёт `spawnz(soldier)` (у порта `spawnz` ищет строку по
`people`, имени `pc18_soldier` в `people.txt` нет). Для radar `specops` и `mini_truck` строк нет
(раздел 7.y).

**Журнал перевода на данных 1.8.0 (`convert.log`) — ошибки данных, переведённые буквально**
(исправлять — будущим патчем `kdrport_update/pc18/`, по решению владельца):
- награды, которых у `game.exe` нет (подстрока не находится): `samlee_03` Complete
  `expirirnece(100)`; `trade_a_02` Complete `give_itms(penta6_normal)`; `stuffquest_03` Complete
  `expirirence(400)`; `1_15_quest` Complete и Passed OK `gie_items(shield)`; `quest_03_11` Failed и
  Passed `items_set(money14500)`;
- `quests_4.txt`: `quest_hacker_04_02` дважды — вторая запись `quest_hacker_04_02_2`;
- `phrases_2.txt`: строка `guard` дважды — берётся первая;
- ссылки на несуществующие задания (`game.exe` их не выдаёт никогда, у порта так же):
  `quest_03_13a` → `quest(03_13,started)`, `quest_03_14a` → `quest(03_14,started)` (счётчики
  `pc18_run_q_03_13/14` никто не поднимает), `quest_03_11` → `quest(03_09,gone)`;
- `dead(jackov)` у `quest_03_00` называет зону, а не тело (раздел 3.5).

**Первая фраза** — сделана (2026-10-13, раздел 4.2): `FirstPhraseDrv` ставится не каждому телу,
а только ходьбе по приказу игрока (бит `0x400` слова `0x8FBB` в `sub_4EEF80`). Открыто: пустая
ячейка (`phrases_3`, `jenny`) у `game.exe` — «фраза есть» с пустым текстом, у порта — фразы нет.

**Не сделано / открыто.** Тихий режим (3.8 п.2) и вопросы `gqs_add_hero`/`qqs_want_give_item`
(3.8 п.3) — как было. Замечание к порту из раздела 4 (корзина ремастера по эпизоду, а не по фазе)
исправлено в master отдельно (`random_phrases::bucket_index` — фаза); у таблицы 1.8 корзина — по
эпизоду и фазе.

## 13. Замечания владельца после игры на 1.8 (2026-10-13)

По каждому замечанию: причина, правка, проверка.

### 13.1 Первый заход (журнал `18.log`, корень основного репозитория)

1. **Курсор над мирным NPC.** Менеджер «использовать» и картинка `CT_CANUSE` у порта выбирались и
   на 1.8 (харнесс: `hover body bartolomiu` → `manager=Use kind=CanUse`, снимок кадра — «веер»), но
   не рисовалось ИМЯ тела рядом с курсором. `{ДИЗ}` ctor `MenuMgr::ic_MouseCursor` `game.exe`
   `sub_4D6120` читает шрифт и размер подсказки из ПЕРВОЙ строки данных `Cursors.txt`
   (`sub_46DDA0(file,1,9)`, `(file,1,10)`), kdgame `sub_478430` — из последней. `{ДАН}` в
   `Cursors.txt` 1.8 шрифт `mila_s` есть только у `CT_NORMAL`: правило kdgame давало пустой шрифт.
   Порт: `cursors::FontRow` (1.8 — `First`). Харнесс `pc18_h_house_cursor_hint.kdr`.
2. **Сцена 1 на втором задании Бартоломью** (`18.log` ~3440: разговор #5, `pc18_ss_e0_0 fired`).
   Строки сцен были повторяемыми `trigger` по неверному чтению «у `sub_5B2120` защиты от повтора
   нет». `{ДИЗ}` сыгранная сцена вычёркивает свою строку (6.2: `sub_5B3990` → `sub_5B1F10` →
   `sub_5B2410`). Порт: все строки `strigger` (версия вывода 3). Колонка `phase` у всех строк
   `episode0.txt` пуста — фаза ни при чём. Тесты: unit `pc18_scenes_act`, харнесс
   `pc18_h_house_e1_scene1_once.kdr`.
3. **Двери к Сам Ли закрыты на каждом входе.** У порта — механизм kdgame: открытость между заходами
   не переносится. `{ДИЗ}` у kdgame каталог секций `levels.dat` пишется с ошибкой (`sub_524390`: 16
   байт значения, читатель `sub_524090` берёт 4), секция карты на входе не находится — поэтому у
   ремастера «навсегда открытые» двери делают ДАННЫЕ (`_doors.act`). У `game.exe` 1.8 каталог
   верный (`sub_519710`: 4 байта + имя с нулём; читатель `sub_5194B0`), уход пишет имя + байт
   открытости (`sub_55B390(1)` → `sub_501400`, байт `sub_516880` = фаза > 0.5), вход ставит фазу
   (`sub_516B80`). В множество попадают клик (`ObjectUseManager` слот 6 `sub_546550`) и дверь сцены
   (`sub_5B1690`). Порт: `door_memory::kept_open` (по картам), `GameScene::remember_open_doors_on_leave`
   / `restore_kept_open_doors` — только на данных 1.8; смена эпизода забывает (пустой файл).
   Харнесс `pc18_china_town_door_stays_open.kdr`.
4. **Мору уходит после задания Лора** (`18.log` ~5767). Это ДАННЫЕ 1.8: `quests_1.txt` (и
   `scripts.pak`, и `upd1_04`) `syndicate_02`, Start Bonus = `remove_hero(moru)` (задача Лора —
   `dead(moru)`). `{ДИЗ/ПСК}` `game.exe` исполняет так же: выдача (0→1) — `sub_57B0F0` применяет
   список `+8` (Start Bonus) слотом 0; `HeroBonus` (vtable `0x65C4E0`) слот 0 `sub_580930` с флагом
   0 → `sub_57F530`: тело стороны 4 переводится в сторону 8. Правило переводчика «временный
   спутник» (3.7) тут ни при чём: оно снимает `samlee_02a` `add_hero(moru)` на конце задания, а у
   `samlee_02a` `remove_hero(moru)` и так стоит в Complete/Passed OK. Ремастер правил данные
   (у него Мору остаётся). Не правится.
5. **Сцена 7 дважды** (`18.log` 6304–6451). Строки 7a (`on_dead(lor) & context(freezone)`) и 7b
   (`context(freezone)`) стали истинны в одном кадре смерти lor; обе встали в очередь до
   `inc(pc18_e1_scene7_done)` первой. Порт: тело сцены за счётчиком `pc18_e1_scene7_go` и одним
   триггером `pc18_e1_scene7_run`. Тест unit `e1_scene7_plays_once_when_both_of_its_rows_fire_in_one_frame`.

### 13.2 Второй заход (журнал `kdrport_logs/kdr_2026-10-13_18-38-15.log`, 10.5 тыс. строк)

6. **Сдача предмета: предмет забирается раньше, чем NPC говорит** (журнал 392–397: вопрос, «да»,
   «предмет взят», потом `say(samlee,samlee_00_success)`; так же Тору 2371–2385). Не регрессия
   1.8: так было с первого коммита переводчика (`056c4b29`). `{ДИЗ}` `sub_57B260` при переходе в
   «выполнено»: сообщение Complete (`+32` слот), затем для `BringItemsTask` (vtable `0x65C42C`)
   вопрос «отдать?» (`sub_580620`, `qqs_want_give_item`; «нет» — выход без наград), затем снятие
   стартовых бонусов и `sub_57B0F0` (награды, изъятие `sub_580710`, журнал). Переводчик клал
   реплику в `on success` — у машины порта он идёт после «да» и изъятия. Порт: у заданий с `bring`
   реплика Complete — в `on pre_success` (версия вывода 4). Харнесс
   `pc18_china_town_bring_order.kdr`.
   **Ремастер — настоящая регрессия рядом:** `f6c4948d` (21.09) добавил `settle_bring_claims` в
   `PolRuntime::talk`; он снимал заявку задания, выданного ЭТИМ ЖЕ разговором (его `on start` ещё
   в очереди за окном реплики, задание выключено) — у Тролля пропадали вторая реплика и вопрос.
   Сценарий `kdr104_bring_order.kdr` после этого не прогонялся (ни к одному тесту не был
   подключён) и был красным на 2.04/2.05. Порт: снимаются только непронесённые заявки, живость
   перечитывает `pump_bring_deliveries`; `kdr104` подключён к `pilots.rs`. Порядок у Сам Ли на
   ремастере («вопрос → предмет → реплика») — данные ремастера (у `samlee___0` нет
   `on pre_success`), подтверждён владельцем в KDR-123.
7. **Томас снова во freezone** (журнал 4711, 5713; и Мору снова на china_town — 1279, 1615, 1934).
   `{ДИЗ}` конец/пропуск E1 scene7 (`sub_5B6A50`/`sub_5B6860`) убирают обоих через `sub_5B03E0`:
   имя в список убитых героев (`0x5B048F`/`0x5B049C`, `0x6CDE0C` =
   `DeadListImp1<IsHeroCondition>`), затем снятие; расстановка (`DoNotSpawnKilledEntityRule`)
   их больше не ставит до конца партии. `levels.dat` тут ни при чём. То же у Тома в E2 scene2
   (`sub_5B0B80`, `0x5B0C2F` — список убитых торговцев). Ремастер держит их убранными данными
   (`moru_disappear`/`tomas_disappear` в `__sys.act`). Порт: глагол `kdr_vanish(X, heroes|traders)`
   (`{ВЫВ ПОРТА}`: запись в список + `disappear`) в `pc18_scenes.act`. Харнесс
   `pc18_freezone_e1_scene7_vanish.kdr` (с простым `disappear` краснеет). Не перенесено: Мору
   выкладывает вещи на землю (`sub_5B0510` → `sub_5A2FC0`).
8. **Динара: повторный вопрос после задания на Лорис и пропажа на переходе** (журнал 7576–7588,
   7742). `{ДАН}` `quests_1.txt` `samlee_08` (держатель motty, `dead(loris)`): `add_hero(dinara)`
   и в Start, и в Complete Bonus. Переводчик (правило «временный спутник», 3.7) писал
   `remove_hero(dinara)` в КОНЕЦ `on success` — после `add_hero`: Динара вступала и тут же
   уходила. `{ДИЗ}` `sub_57B260` снимает стартовые бонусы (у `add_hero` — `sub_580B60` →
   `sub_57F530`) ДО наград `sub_57B0F0`. Порт: снятие спутников перед наградами. Тест
   `a_start_companion_is_removed_before_the_rewards_that_add_it_again`.
   Повторный вопрос — у `game.exe` тоже: `sub_580930` спрашивает, если героя нет в отряде и имени
   нет во множестве «спрошен» `0x6CC0CC`, а множество чистится в начале каждого разговора
   (`sub_579390`); после снятия Динары её в отряде нет. **Вопрос владельцу:** так ли в оригинале
   (вопрос при сдаче `samlee_08`)? Порт следует `game.exe`. Сборка владельца была старше
   `96cc429e` («add_hero без вопроса»), поэтому вопрос в журнале шёл при Динаре в отряде.
9. **Шкафы в кабинете Стрима — «серверные стойки»** (карта `command`, кабинет за `doorboss`,
   объекты `HTCase07/08`, повёрнуты на 90° вокруг z). Модель верная; ломалась лицевая сторона.
   `{ДАН}` `.bsp` хранит нормали объектов в осях объекта, `.mllev` ремастера — повёрнутыми в мир
   (тот же кусок `comshelf_fshad`: `.bsp` `(-1,0,0)`, `.mllev` `(0,1,0)`, позиции побайтно равны).
   С `c6b250a2` («у серверных стоек police_dept снова видны фасады») порт выбирает лицевую сторону
   куска по мировым нормалям — у повёрнутого шкафа сторона с ящиками (`Case_1.tga`) отсекалась,
   сквозь синие бока (`CaseSide_1.tga`) была видна стена. Порт: `bsp::read_objects` поворачивает
   нормали матрицей размещения. Харнесс `pc18_command_cabinets.kdr` + проверка кадра.
10. **Ни один ролик не показался** («ролик episode1.bik не открылся»). Две причины:
    (а) порт звал имена kdgame. `{ДАН/ДИЗ}` 1.8: `video/` — `buka mistland intro e1_1 e2_1 e3_1
    e4_1 outro` (+ `binks/` — анимации меню); заставки `sub_4C7910` (`buka`, `mistland`, `intro`),
    новая игра `sub_4D4100` (`e1_1.bik`, если уровень — литерал `h_house`), видеотека — 8 пар
    `vmi_*` (`0x653694..0x653740`), FinalVideo `sub_5B6FF0`/`sub_5B8E00`/`sub_5BA900`
    (`e2_1`/`e3_1`/`e4_1`), финал `sub_4F1E90` (`outro`). Порт: `logic::movies::movies()` по игре;
    проигрыватель Bink открывает все 15 файлов 1.8.
    (б) `episode(N)` в живой игре был ложен всегда: эпизод в реестр писали только сейв и импорт
    `.sav` (`Registry::set_episode` никто не звал, удалён в `12463a35` как мёртвый код). Не играли
    ролики `FinalVideo`, не срабатывали проводы эпизода (`pc18_leave_e*`: стирание журнала,
    уход временных спутников). Порт: эпизод кампании ставится на входе в уровень
    (`enter_level_in_episode`). В скриптах ремастера и ВЗ `episode()` нет. Харнесс
    `pc18_films.kdr`, unit `the_episode_one_finalvideo_row_fires_on_entering_lift_in_episode_one`.
    Открыто: финал `outro.bik` (`sub_4F1E90`, тела `gorn_4/gorn_5`) в `pc18_scenes.act` не заведён.
11. **Разбор журнала целиком.**
    - E1 scene6 (8179): `run(chill,54,70)` — «hex 4066 is unreachable»: на фиксированном гексе
      подхода стоял игрок, говоривший с troy; chill не шёл. `{ПСК}` `game.exe` подводит к телу
      (`sub_5AF450`). Порт: `kdr_runto` к живому телу — ближайший свободный сосед;
      `kdr_runto(chill,troy)`. Харнесс `pc18_cityhall_e1_scene6.kdr`.
    - «1 unresolved name» при загрузке скриптов: теперь называется — `Quest "q_03_09"` в
      `quest_03_11` (ошибка данных, раздел 12).
    - Данные, у `game.exe` так же: `sounds/liquid/deep_water_01.wav.wav` (имя в `.bsp` уже с
      `.wav`, `sub_4A1FD0` дописывает `.wav` безусловно), `levels\sewer\metalbeat*.wav`,
      `liquid/flow2.wav`, `none.wav` (файлов нет в паках); материалы эффектов `*.skel` нет в
      `effects.shader`; `scripts/ranks.txt` у 1.8 нет (строка журнала на каждом уровне, без
      последствий).
    - Сам Ли и Луиза молчат в болтовне («нечего сказать», 14 раз): торговцев нет в `people.txt`,
      строки по имени в `phrases_*` нет; строка `trader` в таблицах есть — открыто, берёт ли её
      `game.exe` для торговцев (`sub_4FDDD0`).
    - Отладочная строка `PROBE nodes` (полёт гранаты, `combat/throw.rs`) пишется в журнал на
      каждый бросок — остаток диагностики.


### 13.3 Взорванные ворота тюрьмы снова целы (журнал `kdr_2026-10-13_18-38-15.log`)

12. **Ворота `prison` после взрыва при новом заходе стоят закрытыми** (журнал 9880, 9929: взрыв
    форсировал `door_entr_01` и `door_entrance02`; уход 10406 унёс только кликнутые двери; вход
    10503 ворот не открыл). Взорванная дверь у порта не попадала ни в `kept_open` (13.1 п.3 —
    только кликнутые и открытые сценой), ни в память разрушенного: `blow_doors_open` по правилу
    kdgame («взорванная запирается снова») её не записывал.
    `{ДИЗ}` `game.exe` 1.8: кусок `level_objects_data` (`sub_501400`) несёт ДВА множества —
    открытые `dword_6CDD88` (имя + байт фазы) и разрушенные `dword_6CDD90` (имена). Взрыв
    `sub_4A80A0` (объект `off_6BEF50`, vtable `0x650A44`, → `sub_4A0B70`) отбирает
    пробитые разрушаемые объекты (флаг `+2216`, прочность ниже урона), открывает их клетки
    (`sub_4A8EB0(1.0)`), снимает показ и отдаёт каждое имя слушателю
    `DamagerImp::DSBridge` (vtable `0x6576CC`, слот 2 `sub_518CC0`): тот убирает имя из ящиков
    (`sub_5A5EC0`) и переносит из открытых в разрушенные (`sub_5015A0`). Вход по каждому
    разрушенному имени зовёт `sub_4AA0D0`: клетки открыты (`sub_4A8EB0(1.0)`), объект стёрт из
    реестра сцены (`sub_4AA800` → деструктор `DynObject` `sub_4AFC10`). Отдельного «форсирования»
    двери, как `sub_4368E0` у kdgame, в этом пути нет: дверь — такой же разрушаемый объект.
    Порт (только данные 1.8): `blow_doors_open` пишет выбитую дверь в
    `destroyed_memory`; вход её снимает (`restore_destroyed_objects`: флаг, меш, клетки);
    `remember_open_doors_on_leave` не пишет разрушенное имя открытым (`sub_5015A0`); смена
    эпизода на 1.8 стирает память разрушенного, как `kept_open` (`levels.dat` пересоздаётся
    пустым). Харнесс `pc18_prison_blown_gate_stays_open.kdr` (без правки краснеет на последней
    строке).
    **Полный состав `levels.dat` 1.8 и порт.** Уход (`sub_55B2A0(0)` → `sub_55B390(1)`) пишет
    секцию карты из четырёх кусков: `level_bureau_data` — ящики и консоли (`sub_5A5BA0`, порт —
    `container_shelves`, по картам), `level_objects_data` — открытые (`kept_open`) и разрушенные
    (`destroyed_memory`), `level_vehicles_dead_list` и `level_all_dead_list` — убитые (`kills`).
    Трупов и вещей на полу в файле нет. Расхождения, оставленные как есть: ящики порта смена
    эпизода не стирает; при входе на карту без секции `game.exe` не чистит множества
    (`sub_55B390`: чтение только при найденной секции) — на следующем уходе в секцию новой карты
    попадают имена прежней; порт держит память по картам.
