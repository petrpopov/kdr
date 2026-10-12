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
kdrport_update/pc18/Scripts/acts/pc18_scenes.act     13 сцен как именованные акты (раздел 7)
kdrport_update/pc18/Scripts/acts/pc18_sys.act        системные счётчики (nturns и т.п.), транспорт (раздел 8)
kdrport_update/pc18/Scripts/Spawn/<карта>.txt        недостающие строки отряда сцен (раздел 7)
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
Переводчик пишет такие условия один раз в `pc18_common.act` как именованные
(`condition pc18_ep1_ph0123 = context(h_house,0) | … ;`, узел `COND_DEFINE`) и ссылается по
имени в `depends_on`. `{ДАН}` живые `.act` ремастера `condition` не используют — **проверить
тестом**, что порт разрешает ссылку на `condition` из `depends_on` (`CondKind::Ref`).

`depends_on` = `<условие эпизода/фазы> & <условия из Dependencies через &>`.

Пример `{ДАН}` `mainline_00` (Phase `0;1;2;3`, Dependencies `quest(start_game,gone)`) →
`depends_on : pc18_ep1_ph0123 & passed(start_game);`
`syndicate_06b` (`quest (syndicate_05a, gone), hero_in_team(job), quest(syndicate_06a,notstarted)`)
→ `depends_on : pc18_ep1_ph0123 & passed(syndicate_05a) & hero(job) & not_started(syndicate_06a);`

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
  для каждого эпизода E `strigger pc18_leave_epE = episode(E+1) : eraserec(…все <rec> эпизода…)`
  и для заданий из первого пункта `… & remove_hero(X)`. `{ДАН}` у ремастера это сделано руками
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

1. **Смерть держателя до выдачи.** `game.exe`: 0→4, Passed-сообщение и Passed Bonus, даже при
   невыполненных условиях. Порт: `start_task` `talk(H)` проваливается → `NotStarted → Passed`
   напрямую, **без** `on failons` (`quest.rs`, ветка `NotStarted`). Награда Passed в этом случае
   теряется. `{ДАН}` Passed Bonus есть у 24 заданий (`husky_revenge`: `add_hero(husky)`;
   `samlee_03`: `alignment(player,samlee,ENEMY)`). Варианты: (а) триггер `on_dead(H)` с
   наградами — гонка с переходом квеста; (б) правка машины порта для 1.8. **Решение владельца.**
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
	depends_on	:	pc18_ep1_ph0123 & passed(start_game);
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
	depends_on	:	pc18_ep1_ph0123;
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
	depends_on	:	pc18_ep1_ph0123;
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
	depends_on	:	pc18_ep1_ph0123;
	task		:	kill(gorn4);
	on start	:	addrec(quest_hacker_01_00q,quest_hacker_01_00_header,quest_hacker_01_00_entry);
.
```

Запись стирается на смене эпизода (`pc18_leave_ep1`). Ремастер сделал то же триггерами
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
  в сейве (`logic_first_phrase`). Когда зовётся — не прочитано.

### 4.3 Порт и соответствие

`random_phrases.txt` порта (`logic/ui/random_phrases.rs`): `sys_name  phases  phrases`, списки
через `.`, `phrases` — ключи `locale.txt`; выбор корзины по номеру, `rand() % size`.

| вход 1.8 | выход |
|---|---|
| `phrases_E`, строка `S`, `phaseP`, фраза №i | `locale.txt`: `pc18_phr_<E>_<S>_<P>_<i>`, `text` = фраза без `$(…)` с обрезанными краями, `sound` = путь + `.wav` (без `sounds/`) |
| `first phrase` | `locale.txt`: `pc18_phr_<E>_<S>_first` |
| строка `S`, `phaseP` | `random_phrases.txt`: `S  P  key1.key2…` (по строке на фазу) |
| `entity_type` | пропустить |
| повтор `sys_name` в файле | только первая строка |
| `hero/enemy/civilian/antihero` | писать как есть; запасного выбора по классу у порта нет — без правки порта молчат |

Открыто (решение владельца):
1. **Эпизод.** У 1.8 два измерения (эпизод — файл, фаза — колонка), у `random_phrases.txt` одно.
   Предложение `{ВЫВ, решение порта}`: добавочная колонка `episode` (0..3); порт, если она есть,
   кладёт ключ в корзину (эпизод, фаза); у ремастера колонки нет — поведение прежнее.
2. **Первая фраза** в порте не сделана. Ремастер перенёс часть первых фраз в сцены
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

