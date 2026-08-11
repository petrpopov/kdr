# M8 БЛОК 6 — локализация: recon

> Дата: 2026-08-10. Только чтение образа и данных, кода не тронуто.
> Уже готовое и не переоткрытое: `Scripts/Logic/str_res.txt` → `crates/kdgame/src/logic/str_res.rs`.

---

## 1. Итог одним абзацем

Весь показываемый игроку текст КДР живёт в **пяти** источниках, и четыре из них порт не читает
вообще. `Scripts/pol/locale2.txt` (1201 ключ) — это **локализационный оверлей таблиц
`Scripts/Logic/`**: ключ имеет форму `<таблица>.<sys_name>.<колонка>`, и потребители в образе
(`sub_58A6B0`, `sub_518FB0`, `sub_524CC0`) читают текст **только оттуда**, одноимённую колонку
самой таблицы они не открывают — то есть `name`/`description`/`initials` в
`weapons.txt`/`people.txt`/`traits_desc.txt` — мёртвый груз, а показывается locale2.
`Scripts/pol/locale.txt` (821 ключ) — плоская таблица реплик `(text, sound)` для конструкции
`say(<кто>,<phrase_id>)` в `Scripts/acts/*.act`; промах по ключу оригинал **печатает на экран**
как `No such phrase: <key>`. Сверх них: `Scripts/interface/Tips.txt` (21 совет, файл БЕЗ шапки,
одна строка = один совет), `Scripts/credits.txt` (одна закавыченная ячейка на весь список
титров), `Scripts/interface/Flags.txt` (95 строк, `hint`+`description` — литеральная кириллица) и
`Scripts/interface/HotLine.txt` (41×16 подписей строки статуса). Колонка `tip` в
`Scripts/interface/*.txt` — это **ключ `str_res`** в 46 случаях из 74 и литеральная кириллица в
остальных 28 (все — `MapEpisode*.txt`); неразрешённых значений ноль. Кодировка — CP1251,
индекс глифа `.mlf` = **сырой байт**, без единой перекодировки (подтверждено дизассемблером:
`sub_4B9580` берёт `unsigned __int8` и адресует `this + 12*c + 4112` / `this + 16*c`).
Плейсхолдеры во ВСЕХ шипнутых строковых данных встречаются только в `str_res.txt`: `%s` ×55 и
`%i` ×5, максимум два на строку — **`%i` порт сейчас не подставляет**. Золотых таблиц тут нет и
быть не может: блок целиком про данные, ни одной формулы с плавающей точкой не найдено, и я не
придумываю кандидатов. Два UNRESOLVED — как рисуется многострочный абзац (это блок про виджеты,
не про локализацию) и живёт ли вообще экран `HelperScreen` при пустом `helper.*`.

**Одна находка ломает существующий код порта.** Грамматика TSV движка (`sub_4059F0`) кончает
ячейку **только** на `\t` или `\r\n`; голый `\n` внутри НЕкавыченной ячейки — обычный символ
данных. `crates/kdgame/src/logic/table.rs::split_records` считает голый LF концом записи. На 18
файлах `Scripts/Logic/` расхождения нет (там голых LF вне кавычек ноль), но в `locale.txt` таких
записей **5**, в `locale2.txt` — **1**, и порт разрежет их на фантомные строки, потеряв текст и
имя `.wav`. Подробности — §4.1.

---

## 2. Классы и слоты

Локализация в образе — не классы, а три свободных синглтона + читатели-функции. Ни одного
vtable-слота в цепочке нет.

| что | адрес | роль |
|---|---|---|
| `sub_5C2DC0` | 0x5C2DC0 | ctor: читает `scripts/pol/locale2.txt` в hash_map |
| `sub_5C31D0` | 0x5C31D0 | ленивый синглтон-аксессор locale2 (`dword_7112C4`, guard `dword_7112E8`) |
| `sub_5C31A0` | 0x5C31A0 | `locale2::get(key) -> const string&`, промах → пустая строка |
| `sub_5CB3B0` | 0x5CB3B0 | hash_map find; хэш `h = c + 5*h` (STLport `hash<const char*>`) |
| `sub_5C5A70` | 0x5C5A70 | ctor: читает `scripts/pol/locale.txt` в hash_map пар `(text, sound)` |
| `sub_5C5520` | 0x5C5520 | конструктор-обёртка (`dword_711320`), зовётся из `sub_5C1BE0` |
| `sub_5C6100` | 0x5C6100 | аксессор locale (`return dword_711320`) |
| `sub_5C5930` | 0x5C5930 | `locale::get(key) -> (text, sound)`; промах → `"No such phrase: " + key` |
| `sub_5CFA30` | 0x5CFA30 | `locale::get` через аксессор; **единственный вход в locale.txt** |
| `PoL::SayAct` | `classes/PoL__SayAct.c:177` | потребитель: `v14 = sub_5CFA30((int)v16, (int)(this + 24))`, `this+24` = phrase id |
| `sub_58A6B0` | 0x58A6B0 | `traits_desc.<x>.desc` → locale2 |
| `sub_518FB0` | 0x518FB0 | `forces.<x>.name` и `forces.<x>.description` → locale2 |
| `sub_524CC0` | 0x524CC0 | `helper.<x>.message` → locale2 |
| `sub_4059F0` | 0x4059F0 | **грамматика TSV: читает одну ячейку** (ядро всего формата) |
| `sub_405820` | 0x405820 | некавыченная ячейка: копит байты до `\t`(9) или `\r`(13) |
| `sub_4055D0` | 0x4055D0 | кавыченная ячейка: до `"` не за которым `"`; `""` → один `"` |
| `sub_406E40` | 0x406E40 | сборка записей файла из ячеек |
| `sub_5CC950` | 0x5CC950 | индекс колонки по ИМЕНИ из шапки |
| `sub_511F70` / `sub_4B77C0` | — | generic «загрузить xls по имени» / «взять ячейку (строка, колонка)» |
| `sub_4B9580` | 0x4B9580 | отрисовка одного глифа: `unsigned __int8 c` — прямой индекс |
| `sub_5230E0` / `sub_5231E0` | — | `str_res::get`, уже портировано |

`sub_5C31D0` имеет **14 прямых вызывающих**: `sub_409410`, `sub_518FB0`, `sub_5193A0`,
`sub_51A610`, `sub_524CC0`, `sub_52F270`, `sub_53DE10`, `sub_53E580`, `sub_53FA70`, `sub_5401D0`,
`sub_544730`, `sub_576C80`, `sub_57D900`, `sub_58A6B0`. Это ровно те места, где показывается
локализованное имя/описание сущности.

---

## 3. Данные

### 3.1 `Scripts/pol/locale2.txt` — оверлей таблиц `Scripts/Logic/`

Шапка: `sys_id`, `text`. 1220 записей CRLF = 1 шапка + 18 пустых разделителей + **1201 ключ**.
296 голых LF (295 из них внутри кавычек, 1 — нет, см. §4.1). 186 327 байт, 124 359 кириллических
символов.

**Все 1201 ключа имеют ровно две точки** — `<таблица>.<sys_name>.<колонка>`:

| префикс | ключей | суффиксы, которые встречаются |
|---|---|---|
| `people` | 317 | `name`, `description` |
| `ammunition` | 183 | `name`, `initials`, `description` |
| `tech` | 167 | `name`, `ammo_info`, `description` |
| `equipment` | 150 | `name`, `initials`, `description` |
| `weapons` | 147 | `name`, `initials`, `description` |
| `news` | 64 | `news` |
| `armors` | 39 | `name`, `initials`, `description` |
| `levels` | 31 | `LevelName` |
| `traders` | 30 | `name`, `description` |
| `grenades` | 27 | `name`, `initials`, `description` |
| `forces` | 24 | `name`, `description` |
| `alignment` | 14 | `name` |
| `traits_desc` | 8 | `desc` |

Суффиксы по частоте: `name` 444, `description` 417, `initials` 182, `news` 64, `ammo_info` 55,
`LevelName` 31, `desc` 8.

Строковые литералы в образе дают **14 префиксов** и **8 суффиксов** — на один больше данных в
каждой оси: есть `helper.` и `.message`, которых в шипнутом `locale2.txt` нет вовсе. См. §4.4.

**Ключ лоуэркейсится при загрузке** (`sub_5C2DC0`, цикл `tolower` по `sys_id`). Это не
косметика: в данных колонка называется `LevelName`, а образ строит ключ из литерала
`levels.` + `.levelname` (**строчными**, проверено по строкам PE). Совпадение обеспечивает именно
`tolower` при загрузке. Поиск (`sub_5CB3B0`) сравнивает байт-в-байт, регистронезависимости в нём
нет.

**Промах → пустая строка.** `sub_5C31A0` при `find == 0` возвращает `this + 20` — поле
`std::string`, сконструированное пустым в `sub_5C2DC0` (`basic_string ctor(v1 + 5)`, то есть
`this+20`). Ровно та же семантика, что уже воспроизведена в `str_res::get`.

**locale2 ЗАМЕЩАЕТ колонку, а не дополняет.** `sub_58A6B0` открывает
`scripts/logic/traits_desc.txt` (`off_707AD0[0]`), но использует его **только чтобы проверить, что
такой `sys_name` (`off_707AD4` = `"sys_name"`) существует**; сам текст берётся из
`traits_desc.<x>.desc` в locale2. Колонку `desc` из файла он не читает ни разу. То же в
`sub_518FB0` (`forces.`) и `sub_524CC0` (`helper.`). Измеримое следствие: тексты `traits_desc.txt`
и locale2 **расходятся** — 5 из 8 записей различаются (`accuracy` 413 vs 464 байта, `strength`
265 vs 328, `dexterity`, `intelligence`, `mechanics`), и на экране должна быть версия из locale2.

### 3.2 `Scripts/pol/locale.txt` — реплики

Шапка: `sys_id`, `text`, `sound`, `description`. 966 записей CRLF = 1 шапка + 144 пустых +
**821 ключ**. 400 голых LF (395 в кавычках, 5 — нет). 200 877 байт.

Ширина записей: 582 по 3 поля, 239 по 2, 144 пустых, 1 шапка на 4 — то есть колонка `description`
в данных всегда отсутствует (Excel обрезал хвостовые пустые). Ключи **плоские**, ни одной точки.

`sub_5C5A70` (доказано по псевдокоду + строкам):

* колонки берутся по имени: `sys_id`, `text`, `sound` — `description` не запрашивается;
* **ключ лоуэркейсится**;
* **путь звука лоуэркейсится**, и если `find("sounds/") != 0` — вставляется префикс `"sounds/"`
  в позицию 0. (В шипнутых данных пути записаны как `UNITS/Husky/cm_04.wav`,
  `quests2/gann/sm_01.wav` — то есть префикс дописывается практически всегда.)
* значение — пара `(text, sound)`.

**Промах → диагностика на экран.** `sub_5C5930` при `find == 0` возвращает
`text = "No such phrase: " + key`, `sound = ""`. Это единственный из трёх словарей, который
показывает свой промах игроку; `str_res` (`sub_5230E0` → `byte_6820FC` = 0) и `locale2`
(`sub_5C31A0`) отдают пустую строку.

**Потребитель — `.act`.** `PoL::SayAct` вызывает `sub_5CFA30(out, this+24)`. В шипнутых скриптах
это конструкция `say(<кто>,<phrase_id>)`, например из `acts/_bartolomiu.act`:
`say(bartolomiu,bartolomiu_1_start)`. Там же `addrec(bartolomiu_1q, bartolomiu_1_header,
bartolomiu_1_entry)` — ключи журнальной записи; `bartolomiu_1_entry` подтверждён в `locale.txt`.
`bartolomiu_1_header` — тоже (строка 192 файла).

**В `Scripts/acts/*.act` нет НИ ОДНОГО кириллического символа вне комментариев `//`** — проверено
на всех 53 файлах. Весь текст сюжета проходит через ключи locale.txt.

### 3.3 Почему файлов ДВА — измерено, а не додумано

Оба файла есть и в стоке «Власть закона» (`/Volumes/T7/Games/PowerOfLawMissions/Data/Scripts.pak`,
пароль тот же), то есть это конструкция ДВИЖКА, а не изобретение КДР:

| | ключи | форма ключа | значение | потребитель |
|---|---|---|---|---|
| `locale.txt` (сток 973 / KDR 821) | плоские | `bartolomiu_1_start` | `(text, sound)` | `PoL::SayAct` из `.act` |
| `locale2.txt` (сток 813 / KDR 1201) | точечные | `weapons.amc4.name` | `text` | 14 мест показа сущностей |

Пересечение сток↔KDR: у `locale.txt` — **0 общих ключей** (сюжет переписан целиком), у
`locale2.txt` — 323 общих ключа, из них 204 с идентичным текстом (справочник унаследован).
Для сравнения `Logic/str_res.txt`: 336 общих из 338, 305 идентичных.

### 3.4 `Scripts/Logic/traits_desc.txt`

9 записей = шапка `sys_name`, `desc` + 8 характеристик: `strength`, `dexterity`, `reaction`,
`accuracy`, `sight`, `health`, `intelligence`, `mechanics`. 2472 байта, голых LF нет.

Читает `sub_58A6B0` — но, как показано в §3.1, **только как список допустимых `sys_name`**; текст
идёт из `traits_desc.<x>.desc` в locale2. Если `sys_name` в файле не найден, `sub_58A6B0` не
падает, а собирает диагностическую строку через `ostringstream` с полем `"xls:\t"` и именем файла
и кладёт её в `this` (то есть на экране окажется отладочный текст), выставив `*(this+3) = 8`.

Показывается — в описании персонажа: порт этого экрана не имеет, ближайший кандидат
`Scripts/interface/HeroInfoScreen.txt` / `DescriptionScreen.txt`. Точное место UNRESOLVED
(см. §6).

### 3.5 `Scripts/interface/Tips.txt` и `TipOfTheDay.txt`

Это **два разных объекта**, их легко перепутать:

* **`Tips.txt`** — 22 записи CRLF, ни одного таба, **шапки НЕТ**. Одна строка = один совет
  целиком, литеральная кириллица (2603 символа). 21 непустая строка. В образе есть литерал
  `Scripts/Interface/Tips.txt` (со смешанным регистром — поэтому греп по нижнему регистру его
  не находил). В стоке — 12 советов, **пересечение с КДР нулевое**: советы переписаны.
* **`TipOfTheDay.txt`** — обычный виджет-экран из тех самых 43 файлов: 17 колонок, 2 виджета,
  окно `55,78,417,366`, внутри `tip` типа `text`, шрифт `mila_s`, цвет `65280`,
  `text_align = hcenter|vcenter`, а `text_text` = `tip of the day` — **плейсхолдер, который
  заменяется в рантайме**. Класс — `OptionsScreen::TipOfTheDay : public Dialog`, vtable
  `0x6886B4`, 43 слота, из них своих только 4: slot 0 `sub_47DBD0`, slot 13 `sub_4898A0`,
  slot 17 `sub_480E70` (775 байт — вот здесь и живёт выбор совета), slot 36 `nullsub_1`.
  Литерала `TipOfTheDay.txt` в образе нет — экран грузится по имени класса (`"TipOfTheDay"` в
  строках PE) через префикс `"scripts/interface/"`.

⚠️ `crates/startup/src/tips.rs` — это **не оно**. Тот модуль читает `locale/tips.txt` из ресурсов
лаунчера `StartUp.exe` (`crates/startup/src/app.rs:108`), другой файл и другой формат. Правило
брифа №5 («проверь грепом, прежде чем писать»): `Scripts/interface/Tips.txt` в `crates/` не
упомянут нигде.

### 3.6 Полный реестр строковых таблиц игры

Прошёл по `kdr_scripts/Scripts/` (203 файла) и `datavz/Scripts/` (38 файлов). Кириллицу содержат
**49 файлов из 240**; из них 53 `.act` отсеиваются (кириллица только в `//`-комментариях), а часть
`Logic/*.txt` содержит колонки, которые движок не читает (см. §3.1). Итоговый список
показываемого игроку текста:

| файл | записей | голых LF | кириллицы | читает ли порт |
|---|---|---|---|---|
| `pol/locale.txt` | 966 | 400 | 131 186 | **нет** |
| `pol/locale2.txt` | 1220 | 296 | 124 359 | **нет** |
| `interface/Flags.txt` | 95 | 10 (в кавычках) | 19 361 | **нет** |
| `Logic/helper.txt` | 11 | 58 (в кавычках) | 7 431 | таблица грузится (`LOGIC_TABLES`), текст не показывается |
| `Logic/str_res.txt` | 340 / 338 ключей | 0 | 4 160 | **да** — `logic::str_res` |
| `interface/Tips.txt` | 21 | 0 | 2 603 | **нет** |
| `credits.txt` | 1 ячейка | 259 (в кавычках) | 2 528 | **нет** |
| `Logic/traits_desc.txt` | 8 | 0 | 1 997 | таблица грузится, текст мёртвый (см. §3.1) |
| `interface/HotLine.txt` | 41×16 | 0 | 1 225 | **нет** |
| `Logic/people.txt` | 170 | 0 | 1 271 | таблица грузится, колонки `name`/`description` мёртвые |
| `levels.txt` (`LevelName`) | 62 | 0 | 766 | грузится, `LevelName` мёртвая |
| `Logic/tech.txt` | 61 | 0 | 554 | грузится, тексты мёртвые |
| `pol/unit_inv.txt` | 38 | 0 | 548 | **да**, но кириллица там — колонка-комментарий |
| `Logic/equipment.txt` | 50 | 0 | 398 | грузится, тексты мёртвые |
| `Logic/news.txt` | 64 | 0 | 320 | грузится, `news` мёртвая |
| `Logic/weapons.txt` | 49 | 0 | 312 | грузится, тексты мёртвые |
| `Logic/alignment.txt` | 14 | 0 | 157 | грузится, `name` мёртвая |
| `Logic/armors.txt` | 13 | 0 | 156 | грузится, тексты мёртвые |
| `Logic/forces.txt` | 13 | 0 | 122 | грузится, тексты мёртвые |
| `Logic/grenades.txt` | 9 | 0 | 121 | грузится, тексты мёртвые |
| `interface/MapEpisode1..4.txt` | 10+10+10+6 | 0 | 115+110+99+41 | **нет** (колонка `tip`) |
| `Logic/traders.txt` | транспонирована | 0 | 61 | грузится, тексты мёртвые |
| `interface/*.txt` (`tip`) | 46 значений | — | — | **нет** (это ключи `str_res`) |

Файлов БЕЗ показываемого текста, вопреки ожиданию: `Logic/ammunition.txt` и `Logic/item_sets.txt`
(0 кириллицы вообще), `ranks.txt` (колонка `loc_name` **пустая** во всех 11 строках, 64 байта на
файл), `pol/random_phrases.txt` (150 строк, кириллицы 0 — это имена wav-ов),
`pol/seeker.txt`, `pol/sscene_obj.txt`, `interface/CreditsTiles.txt`, `ThemesManager/Themes.txt`
(русская шапка, данные — имена тем), `Effects/3DEffects.txt` (3208 кириллических символов, но это
комментарии в колонке описания).

**Что мы не переводим сейчас** — короткий ответ: locale.txt, locale2.txt, Tips.txt, credits.txt,
Flags.txt, HotLine.txt, MapEpisode*.txt. Это ~283 000 кириллических символов против 4 160,
которые порт уже читает.

### 3.7 Колонка `tip` в `Scripts/interface/*.txt` — это ключ `str_res`

Измерено по всем 43 файлам: 74 непустых значения `tip`, из них
**46 — точные ключи `str_res.txt`** (`gs_tip_visibility`, `gs_tip_roof`, `gs_tip_eyes`,
`gs_tip_aimshot`, `gs_tip_snapshot`, …), **28 — литеральная кириллица** (все в `MapEpisode1..4`:
`Мэрия`, `Промышленная зона`, `Китайский квартал`, …). **Неразрешённых значений — ноль.**
⇒ Реализация: сначала `str_res.get(tip)`; непустой ответ — текст, пустой — показать `tip` как есть.

Отдельно: в строках PE лежит группа `tip_health`, `tip_sight`, `tip_strength`, `tip_reaction`,
`tip_wisdom`, `tip_accuracy`, `tip_shock`, `tip_flame`, `tip_electric`, `tip_unknown` — ключи,
зашитые в код, а не пришедшие из таблицы. В шипнутом `str_res.txt` их нет; какой словарь их
разрешает — UNRESOLVED (§6).

### 3.8 `datavz/` против `kdr_scripts/` — НЕ сток против мода

Проверено пофайлово: **коллизий имён ноль**.

* `kdr_scripts/Scripts/interface/` — 43 файла, `datavz/Scripts/Interface/` — 33 файла,
  пересечение имён (без учёта регистра) **пусто**.
* `kdr_scripts/Scripts/species/` — 32 файла, `datavz/Scripts/species/` — 5
  (`art_master`, `big_rat`, `destroyer`, `mortimer`, `small_rat`), пересечение **пусто**.
* `datavz/Scripts/` вообще не содержит ни `Logic/`, ни `pol/`, ни `acts/` — только `Interface/`
  и `species/`.

⇒ Это не две версии одного набора, а **две непересекающиеся половины одного набора**. Порядок
паков для `Scripts/` не имеет значения — конфликтовать нечему. Обе половины живые: образ
явно грузит `scripts/interface/cursors.txt`, а `Cursors.txt` есть **только** в `datavz`.
Пути в VFS нормализуются в нижний регистр (`crates/mll_fs/src/fs_path.rs`), поэтому
`Scripts/Interface` и `Scripts/interface` — один каталог.

Важная поправка к брифу: «`Scripts/interface/` — 43 файла» верно для одного пака, но движок
видит **76**. 33 «лишних» — экраны «Власти закона» (`MultiplayerMenu`, `ChatMenu`, `Console`,
`NetListbox`, `ShopMenu`, `LoadMenu`, `SaveMenu`, `Loading`, `Journal`, …), и часть из них
адресуется по классу, а не по литералу.

Настоящий сток для диффа — `PowerOfLawMissions/Data/Scripts.pak` (169 файлов, распаковывается
тем же паролем; распакован в `/tmp/polscripts`). В нём `Scripts/Interface/` = 76 файлов, то есть
ровно объединение KDR-набора и datavz-набора. Ещё в стоке есть `Scripts/Logic/plaza.txt`,
`Scripts/Logic/unit_inv.txt`, `Interface/GameMenu_bak.txt`, `Interface/PersonMonitor_old.txt`,
которых в КДР нет.

### 3.9 Полный список `*.txt`, которые образ адресует литералом

Собран из строк PE (не из псевдокода — там смешанный регистр теряется):

```
scripts/camera.txt          scripts/effects/3deffects.txt   scripts/giveit.txt (не шипнут)
scripts/grenade.txt         scripts/levels.txt              scripts/loadprogress.txt
scripts/progress.txt        scripts/ranks.txt               scripts/startlevel.txt
scripts/version.txt (не шипнут)                             Scripts/Credits.txt
scripts/interface/          scripts/interface/cursors.txt   scripts/interface/InventorySlots.txt
scripts/interface/Flags.txt scripts/interface/HotLine.txt   scripts/interface/noise.txt
scripts/interface/thunder.txt  scripts/interface/TradeSlots.txt
Scripts/Interface/Tips.txt  Scripts/Interface/CreditsTiles.txt
scripts/logic/{alignment,ammunition,armors,equipment,forces,grenades,helper,item_sets,levelups,
               logic_sounds,news,people,str_res,tech,traders,traits_desc,weapons}.txt
scripts/spawn/ai.txt        scripts/spawn/item_sets.txt
scripts/pol/{locale,locale2,random_phrases,seeker,sscene_obj,unit_inv}.txt
scripts/species/{sounds,vehicle}.txt                        scripts/ThemesManager/Themes.txt
```

`scripts/giveit.txt` и `scripts/version.txt` в шипнутых данных отсутствуют — мёртвые пути.
`Scripts/Logic/panic.txt` литералом не адресуется (строится из имени), но порт его читает.

---

## 4. Формулы и константы

Формул тут нет — блок про данные. Есть четыре константы поведения, каждая подтверждена
дизассемблером или строками PE, а не одним проходом Hex-Rays.

### 4.1 Грамматика TSV движка (`sub_4059F0`) — **ломает `logic::table`**

```
cell:
  if peek == '"' (34)  -> sub_4055D0   // кавыченная
  else                 -> sub_405820   // некавыченная
  then peek:
    '\t' (9)                     -> ещё поле в этой записи   (flag = 1)
    '\r' (13) + обязательно '\n' -> конец записи             (flag = 0)
    '\r' без '\n'                -> throw "wrong format of txt: no \n after \r"
    что угодно другое            -> throw "wrong format of txt: unexpected symbol at end of cell"
    EOF внутри ячейки            -> throw "wrong format of txt: unexpected eof"
  (исключение mll::utils::wrong_format)

sub_405820 (некавыченная): копит байты, пока не увидит 9 или 13.
  ⇒ байт 10 (LF) — ОБЫЧНЫЙ СИМВОЛ ДАННЫХ.
sub_4055D0 (кавыченная): всё до '"', за которым НЕ '"'; "" -> один литеральный ".
  ⇒ совпадает с портом.
```

Измерение по шипнутым данным (кол-во многострочных ячеек «в кавычках / без кавычек»):

| файл | в кавычках | БЕЗ кавычек |
|---|---|---|
| `Logic/helper.txt` | 10 | **0** |
| `interface/Flags.txt` | 10 | **0** |
| `credits.txt` | 1 | **0** |
| `pol/locale.txt` | 151 | **5** |
| `pol/locale2.txt` | 67 | **1** |

Шесть пострадавших записей: `bartolomiu_talk`, `bartolomiu_5_remind`, `bartolomiu_3_start`,
`bartolomiu_4_start`, `one_manual_entry` (locale.txt) и `equipment.cyberegg.description`
(locale2.txt). Пример: `bartolomiu_talk` — 5 физических строк, порт увидит вместо одной реплики
пять записей, из которых первая даст текст `"Э-э-э, "` без звука, а `quests2/bartolomiu/rm_04.wav`
потеряется.

Правка одной строкой в `split_records`: убрать `'\n'` из ветви `'\r' | '\n'`, оставив только `\r`
(и, если нужно, `\r\n`). Документация модуля («A bare LF outside quotes never occurs in the
corpus») верна для `Scripts/Logic/`, но неверна для `Scripts/pol/`. Второе расхождение —
строгость: оригинал бросает исключение там, где порт молча продолжает; это не влияет на
шипнутые данные, но стоит записать.

### 4.2 Индекс глифа = сырой байт CP1251 (`sub_4B9580`)

Сигнатура `sub_4B9580(int this, int a2, int a3, int a4, unsigned __int8 a5, ...)`, где `a5` —
символ. Адресация в теле:

```
*(_DWORD *)(this + 12 * a5 + 4112)   // метрики: 3 int на глиф, база 4112 = 16 + 256*16
*(_DWORD *)(this + 16 * a5 + 24/28)  // прямоугольник: {x,y,w,h}, 16 байт на глиф
```

Прямой умноженный индекс, **никакой таблицы перекодировки, никакого `tolower`/`toupper`,
никакого диапазонного `if`**. Тип `unsigned __int8` — значит байты `0x80..0xFF` (кириллица
CP1251) индексируют глифы 128..255 напрямую. Смещения сходятся с уже портированным
`crates/kdgame/src/model/font.rs` (заголовок 16 байт → 256×16 прямоугольников → 256×12 метрик).

Порт делает ровно это: `Font::glyph(c)` = `encode_cp1251(c).and_then(|b| self.glyphs.get(b))`.
**Расхождений нет, менять нечего.** Единственная разница — порт молча выбрасывает символ,
которого нет в CP1251 (`None`); оригиналу такой ситуации не бывает, он работает на байтах.

### 4.3 Плейсхолдеры — только `%s` и `%i`, только в `str_res.txt`

Просканированы **все** файлы под `kdr_scripts/Scripts/` и `datavz/Scripts/` регуляркой
`%[-+ #0-9.]*[a-zA-Z]|\{\d+\}|\$\w+|<\w+>`. Результат:

```
'%s' × 55, '%i' × 5   — все в Scripts/Logic/str_res.txt
больше НИЧЕГО, нигде.
```

В `locale.txt`, `locale2.txt`, `Tips.txt`, `traits_desc.txt`, `Flags.txt`, `HotLine.txt`,
`credits.txt` подстановок нет ни одной.

Максимум **2** плейсхолдера в строке. Строки с двумя: `first_phrase`, `talk_phrase`
(`%s: %s`), `aiu_entity_damaged`, `gf_key_used`, `gf_hack_succeed`, `gf_hack_failed`,
`lgc_enemies`, `lgc_neutrals`, `lgc_friends`, `aiu_got_exp` (`%s получил(а) %i опыта`),
`aiu_got_health` (`%s: здоровье увеличено на %i.`).

Строки с `%i`: `aiu_got_health`, `aiu_got_exp`, `team_got_exp`, `gqs_got_money`,
`gqs_got_experience`.

Оригинал форматирует настоящим `vsprintf` (`sub_492000`), поэтому `%i` работает. Порт
(`str_res::format1`/`format2`) подставляет **только `%s`** → пять шипнутых строк выведутся с
литеральным `%i`. Правка: подставлять первый попавшийся токен `%[a-z]`, а не именно `%s`.
Полноценный printf по-прежнему не нужен — типов ровно два и оба печатаются как строка.

### 4.4 `helper.*` в locale2 отсутствует полностью

Образ строит ключ `"helper." + <sys_name> + ".message"` (`sub_524CC0`, строки 101–103) и идёт в
locale2 **без отката** к колонке `message` файла `Scripts/Logic/helper.txt`. В шипнутом
`locale2.txt` префикса `helper` нет — ни в КДР (13 префиксов), ни в стоке (13 префиксов).
⇒ `HelperScreen` в оригинале должен показывать пустоту, при том что `helper.txt` содержит 11
подробных подсказок на 9405 байт.

Это либо шипнутый баг данных (родной для 1.64, согласно CLAUDE.md таких искать в коде нельзя),
либо экран недостижим. Требуется проверка глазами на оригинале — записано в §6.

### Кандидаты в золотую таблицу

**Их нет.** Ни одной формулы с плавающей точкой, ни одного вычисления с константой в блоке не
обнаружено: локализация — это чтение TSV, `tolower`, хэш-поиск и конкатенация строк. Единственное,
что имеет смысл проверять ораклом, — это **парсер TSV** на голых данных (`verified: test`
против шипнутых файлов), и то не через эмулятор.

---

## 5. Спека

| `rva_fn` | `ours` | `role` | `verified` | откуда зовётся |
|---|---|---|---|---|
| 0x4059F0 / 0x405820 | `logic::table::split_records` (правка) | голый `\n` вне кавычек — символ данных, а не конец записи | `test` (голден: 6 многострочных записей `locale.txt`/`locale2.txt`) | уже вызывается: `logic::tables::load`, `logic::str_res::parse` |
| — | `logic::str_res::format1/2` (правка) | подставлять первый `%[a-z]`, а не только `%s` — иначе 5 шипнутых строк печатают `%i` | `test` (5 строк с `%i` из `str_res.txt`) | уже вызывается везде, где порт показывает `str_res` |
| 0x5C2DC0 | `logic::locale2::Locale2::parse` | читает `Scripts/pol/locale2.txt` (`sys_id`,`text`), **лоуэркейсит ключ** | `test` (1201 ключ, 13 префиксов, 7 суффиксов) | `level/scene.rs` — там же, где грузится `logic::tables` |
| 0x5C31A0 | `logic::locale2::Locale2::get` | `get(key) -> &str`, промах = **пустая строка** | `test` | все места показа имени/описания сущности |
| — | `logic::locale2::Locale2::field` | сахар: `field("weapons","amc4","name")` → строит `<t>.<n>.<c>` **в нижнем регистре** и зовёт `get` | `test` (`levels.h_house.levelname` обязан находить строку `levels.h_house.LevelName`) | см. строку ниже |
| 0x58A6B0 | `logic::traits::description` | описание характеристики: `traits_desc.<x>.desc`; `traits_desc.txt` — только список допустимых `sys_name` | `test` | будущий `HeroInfoScreen`/`DescriptionScreen`. ⛔ **экрана в порте нет — задача не готова к реализации без блока «экраны»** |
| 0x518FB0 | `logic::forces::name/description` | `forces.<x>.name` / `.description` | `test` | будущий `JournalScreen`, лист `database.forces`. ⛔ **экрана нет** |
| 0x524CC0 | `logic::helper::message` | `helper.<x>.message`; в шипнутых данных ключей нет → пустая строка | `test` (проверяет именно пустоту) | будущий `HelperScreen`. ⛔ **экрана нет** |
| 0x5C5A70 | `logic::locale::Locale::parse` | читает `Scripts/pol/locale.txt` (`sys_id`,`text`,`sound`), **лоуэркейсит ключ И путь звука**, дописывает `sounds/` если его нет в позиции 0 | `test` (821 ключ; проверить, что `UNITS/Husky/cm_04.wav` → `sounds/units/husky/cm_04.wav`) | `level/scene.rs`, рядом с `logic::tables` |
| 0x5C5930 | `logic::locale::Locale::say` | `get(key) -> (text, sound)`; промах → `("No such phrase: <key>", "")` | `test` | `logic/act.rs` — обработчик `say(...)`. ⛔ **интерпретатора `.act` в порте нет — задача не готова** |
| — | `logic::tips::Tips::parse` | `Scripts/interface/Tips.txt`: **шапки нет**, одна строка = один совет, пустые пропускать; кавычки по правилам ячейки (`""` → `"`) | `test` (21 совет) | `shell/scenes.rs` — экран `TipOfTheDay`. ⛔ **экрана нет** |
| 0x480E70 | `shell::tip_of_the_day` | slot 17 `OptionsScreen::TipOfTheDay` — выбор совета (индекс/рандом ещё не разобран) | `none` | ⛔ **UNRESOLVED, см. §6** |
| — | `logic::credits::parse` | `Scripts/credits.txt`: файл целиком = ОДНА кавыченная ячейка без шапки; внутри голые LF | `test` (259 переводов строки) | будущий `CreditsMenu`. ⛔ **экрана нет** |
| — | `logic::flags::Flags::parse` | `Scripts/interface/Flags.txt`: `level color xy hint image description`, `hint`/`description` — **литеральный текст**, не ключи | `test` (95 строк) | будущий `FlagDescScreen` / карта эпизода. ⛔ **экрана нет** |
| — | `logic::hotline::HotLine::parse` | `Scripts/interface/HotLine.txt`: 41 строка × 16 контекстов; ячейка = литеральная подпись строки статуса | `test` | будущая строка подсказки `GameScreen`. ⛔ **экрана нет** |
| — | `logic::widget::tip_text` | значение колонки `tip`: сначала `str_res.get`, непусто — текст; пусто — показать как есть (46 ключей / 28 литералов, неразрешённых 0) | `test` | будущий движок виджетов, вход `sub_48DB70` (блок «виджеты») |

**Готово к реализации прямо сейчас, без экранов** — четыре верхних строки (правка парсера,
правка форматтера, `Locale2`, `Locale`) плюс парсеры `Tips`/`credits`/`Flags`/`HotLine`.
Всё остальное упирается в блок «экраны»: у порта нет ни одного экрана оригинала, и поле «откуда
зовётся» у этих функций честно пустое.

---

## 6. Что НЕ разобрано (UNRESOLVED)

1. **Как `OptionsScreen::TipOfTheDay` выбирает совет.** Slot 17 = `sub_480E70` (775 байт) — не
   читал. Лид: искать там обращение к `Scripts/Interface/Tips.txt` и к сохранённому индексу в
   `system.cfg`/реестре; строка `TipOfTheDay` в PE и `text_text = "tip of the day"` в таблице
   говорят, что подстановка идёт по имени виджета `tip`.
2. **`tip_health`, `tip_sight`, `tip_strength`, `tip_reaction`, `tip_wisdom`, `tip_accuracy`,
   `tip_shock`, `tip_flame`, `tip_electric`, `tip_unknown`** — 10 ключей, зашитых в код. В
   шипнутом `str_res.txt` их нет, в `locale2.txt` тоже. Лид: найти функцию, ссылающуюся на
   `tip_unknown`, и посмотреть, в какой словарь она идёт; возможно, это имена ВИДЖЕТОВ на
   `HeroInfoScreen.txt`, а не ключи словаря.
3. **Живёт ли `HelperScreen` при пустом `helper.*`** (§4.4). Проверяется только глазами на
   оригинале. Пока порт эти подсказки не показывает, вопрос не блокирующий.
4. **`Logic/news.txt` vs `news.<x>.news` в locale2** — оба содержат по 64 записи с кириллицей.
   По аналогии с `traits_desc` побеждать должен locale2, но конкретный вызывающий
   (`AIUtilsDetail::NewsInfoReader`?) не прочитан.
5. **Где именно рисуется `traits_desc`** — `HeroInfoScreen.txt` или `DescriptionScreen.txt`.
   Не искал: без движка виджетов ответ всё равно нельзя реализовать.
6. **Переносы строк на экране.** Многострочный текст в данных есть (`helper.txt`, `credits.txt`,
   `locale2` описания), а как оригинал ломает абзац по ширине — это `sub_4B9F50` (раскладка
   абзаца, упомянут в брифе как часть `sub_48DB70`). Это блок «виджеты», не мой.

---

## 7. Опровергнутые записи проекта

1. **«`Scripts/interface/` — 43 файла».** Движок видит **76**: 43 из `kdr_scripts.pak` +
   33 из `datavz.pak`, имена не пересекаются ни в одном случае, каталог в VFS один (пути
   лоуэркейсятся в `mll_fs`). Один из адресуемых литералом файлов —
   `scripts/interface/cursors.txt` — существует **только** в `datavz`.

2. **«`datavz/` — это сток, `kdr_scripts/` — мод».** Нет. Это **две непересекающиеся половины**
   одного набора: пересечение имён и в `interface/`, и в `species/` пусто, а `datavz/Scripts/`
   вообще не содержит `Logic/`, `pol/` и `acts/`. Порядок паков для `Scripts/` ни на что не
   влияет. Настоящий сток для диффа — `PowerOfLawMissions/Data/Scripts.pak` (тот же пароль,
   169 файлов), где `Scripts/Interface/` = ровно объединение обеих половин.

3. **`crates/kdgame/src/logic/table.rs`, docs модуля: «A bare LF outside quotes never occurs in
   the corpus, but is accepted as a record end anyway».** Первая половина верна только для
   `Scripts/Logic/`. В `Scripts/pol/locale.txt` таких ячеек 5, в `locale2.txt` — 1, и «принять
   как конец записи» — прямое расхождение с `sub_405820`, который считает LF данными.

4. **`crates/kdgame/src/logic/str_res.rs`, docs модуля: «Only `%s` occurs in the shipped
   lines».** В `str_res.txt` есть ещё `%i` — пять строк (`aiu_got_health`, `aiu_got_exp`,
   `team_got_exp`, `gqs_got_money`, `gqs_got_experience`). `format1`/`format2` их не подставят.
   При этом сам вывод «полноценный printf не нужен» остаётся верным: типов два, максимум два
   слота на строку, оба печатаются как текст.

5. **Неочевидное, но важное: `name`/`description`/`initials` в `Scripts/Logic/*.txt` — мёртвые
   колонки.** Естественное предположение «таблица даёт текст, locale2 его переопределяет» не
   подтвердилось: три прочитанных потребителя (`sub_58A6B0`, `sub_518FB0`, `sub_524CC0`) строят
   ключ и идут **только** в locale2, отката к колонке нет. И тексты действительно расходятся —
   5 из 8 записей `traits_desc` в файле и в locale2 разные. Порт, который начнёт показывать
   `weapons.txt::name`, покажет не то, что показывает оригинал.

6. **`crates/startup/src/tips.rs` ≠ `Scripts/interface/Tips.txt`.** Одноимённый модуль читает
   `locale/tips.txt` лаунчера `StartUp.exe`. Игровой файл советов в `crates/` не упомянут нигде —
   не принять один за другой.
