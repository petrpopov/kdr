# M8 recon — чем наполняется лист `database` экрана журнала

Вопрос задания: **чем наполняется лист `database`?** (UNRESOLVED №1 из `recon-journal.md §6`).

Разметка доказательств: **[DISASM]** — адрес + инструкции (`tools/pe_disasm.py`), **[ДАННЫЕ]** —
команда и её вывод по шипнутым файлам, **[КОРПУС]** — псевдокод Hex-Rays (гипотеза),
**[ВЫВОД]** — рассуждение.

---

## 1. Итог одним абзацем

Лист `database` — это **энциклопедия из СОБРАННЫХ игроком записей, а не полный справочник**.
Хранилище — три односвязных списка-«архива» в памяти: `0x70F5C4` (силы), `0x70F5C8` (вещи),
`0x70F5CC` (сущности); узел 24 байта `{STL::string sys_name; int type_mask; int flags; next}`
**[DISASM 0x56E5C0]**. При старте новой игры все три обнуляются (`sub_50FD40` ×3 в `sub_50E530`
и `sub_510110`) **[КОРПУС]**, наполняются только в игре и **сохраняются в сейв** чанками
`logic_force_handbook` / `logic_thing_handbook` / `logic_entity_handbook` **[КОРПУС `sub_50EC10`]** —
то есть `logic_*_handbook` это **чанки сейва, а не файлы на диске** (проверено: файлов с таким
именем в `Data_unpacked/` нет **[ДАННЫЕ]**). Запись добавляется, когда игрок применяет предмет
`info(<вид>, <имя>)`: `GameFormDetail::HandbookAcceptor` (vtable `0x572780`) — слоты
`AddForce`/`AddEntity`/`AddThing` = `sub_5610B0`/`sub_561090`/`sub_561170`; если данных нет,
показывается строка str_res `no_data` **[КОРПУС]**. Четыре вкладки — это фильтр по виду:
`outfit` → архив вещей `0x70F5C8` (`weapon(11)`/броня/патроны/гранаты/снаряжение),
`tech` → архив сущностей `0x70F5CC` с маской «техника» + `Scripts/Logic/tech.txt`,
`forces` → архив сил `0x70F5C4` + `Scripts/Logic/forces.txt`,
`people` → архив сущностей `0x70F5CC` с маской «человек» + `Scripts/Logic/people.txt`.
Вкладка **выключается**, если её архив пуст (`sub_5913A0` → `sub_470E40(tabs, i, !IsEmpty)`)
**[КОРПУС]**; у каждой записи есть бит 0 «непрочитано», гасится при просмотре
(`and dword [eax+0x10], 0xFFFFFFFE`) **[DISASM 0x590E14]**.

⇒ **Наполнить лист «прямо сейчас» МОЖНО, но он будет пуст на старте — и это правильное
поведение.** Для непустого листа нужен путь «применить предмет `info(...)`» (M8/инвентарь).

---

## 2. Классы и слоты

### 2.1 Лист и его четыре юнита

| класс | роль | ключевые функции |
|---|---|---|
| `DatabaseSheet` (45.6 K) | сам лист: 4 кнопки-вкладки, `image_place`, `name`, `left`, `right`, `text` | `sub_470370` (ключ секции), `sub_472150` (показать запись) |
| `DatabaseSheet::Controller` | контроллер вкладок | — |
| `JournalDetail::JF_HandbookSheet` | держит 4 юнита (`this+4 … this+7`), включает/выключает вкладки | `sub_5913A0`, `sub_58D9B0`, `sub_58E5C0`, `sub_58EA60` |
| `JournalDetail::EquipmentUnit1` | вкладка `outfit` | архив `0x70F5C8`, `sub_590E20` |
| `JournalDetail::VehiclesUnit1` | вкладка `tech` | архив `0x70F5CC`, `sub_590D40` |
| `JournalDetail::ForcesUnit1` | вкладка `forces` | архив `0x70F5C4`, `sub_590DB0` |
| `JournalDetail::HumansUnit1` | вкладка `people` | архив `0x70F5CC`, `sub_590CD0` |

Общий базовый шаблон — `JournalDetail::CommonUnit<InfoHandbook, InfoArchive, <Info>, <type>, <Factory>>`,
слоты (байтовые смещения → номер слота) **[КОРПУС, файл класса `…ForceInfo_int_ForceInfoFactory…`]**:

| слот | offset | адрес (Forces) | роль |
|---|---|---|---|
| 1 | `+4` | `0x58CBD0` | `Clear()` — снести вектор тем |
| 2 | `+8` | `0x58D5D0` | `IsEmpty()` — `begin()==end()` по архиву |
| 3 | `+12` | `0x58D820` | `IsNotEmpty()` |
| 4 | `+16` | `0x591170` | `Activate(bool)` — если вектор тем пуст, сначала слот 7 |
| 5 | `+20` | `0x58FFA0` | навигация: 0 = следующая тема, 1 = предыдущая, 2 = следующая запись, 3 = предыдущая |
| 6 | `+24` | `0x58DE10` | `Serialize` — вектор тем в сейв (см. §4.3) |
| 7 | `+28` | `0x595670` | построить вектор тем (заголовки из str_res) |
| 8 | `+32` | `0x592060` | показать текущую запись |
| 9 | `+36` | `0x58DA70` | `begin(type_mask, flag_mask)` → `sub_5960E0` |

### 2.2 Архив (то, что игрок собрал)

| функция | адрес | роль | доказательство |
|---|---|---|---|
| `sub_5694C0` | `0x5694C0` | `Find(head, type, name)` — обход по `next` (`+0x14`), сравнение `node+0x0C == type` и строки `node+0` | **[КОРПУС]** + косвенно **[DISASM 0x590E04]** |
| `sub_56E5C0` | `0x56E5C0` | `Add` (силы): если найдено — no-op; иначе `new 0x18`, push-front | **[DISASM]** |
| `sub_56E540` | `0x56E540` | `Add` (сущности) — обёртка над `sub_56E490` | **[КОРПУС]** |
| `sub_56E670` | `0x56E670` | `Add` (вещи) — обёртка над `sub_518ED0` | **[КОРПУС]** |
| `sub_5960E0` | `0x5960E0` | `begin(it, type_mask, flag_mask)` с фильтрами-масками | **[DISASM]** |
| `sub_596180` | `0x596180` | `end()` — итератор из четырёх нулей | **[КОРПУС]** |
| `sub_58C6B0` | `0x58C6B0` | `operator++` итератора | **[КОРПУС]** |
| `sub_50FD40` | `0x50FD40` | очистить архив (новая игра) | **[КОРПУС `sub_50E530`, `sub_510110`]** |
| `sub_50E750` | `0x50E750` | сериализация архива в/из чанка сейва | **[КОРПУС `sub_50EC10`]** |

### 2.3 Писатели — ровно два места на каждый архив

`recon_query.py callers` **[КОРПУС]**:

```
sub_56E540 (сущности): sub_561090, sub_632800
sub_56E5C0 (силы):     sub_5610B0, sub_632830
sub_56E670 (вещи):     sub_561170, sub_632A20
```

| писатель | vtable | что это |
|---|---|---|
| `sub_5610B0` / `sub_561090` / `sub_561170` | `GameFormDetail::HandbookAcceptor`, слоты 2/3/4 | акцептор скрипта предмета; создаётся на стеке в `sub_572780` |
| `sub_632800` / `sub_632830` / `sub_632A20` | `PoL::GiveItemsActDetails::ThingsGiver` | выдача предметов скриптом; **условие `sub_516670(this[2]) == 4`** (байт `+8` объекта, предположительно «сторона = игрок») |

⚠️ Привязка `sub_632xxx` к `ThingsGiver` взята из склеенного файла класса — при включённой
склейке одинаковых функций это может быть артефакт. Условие `== 4` дизассемблером не проверялось.

`sub_572780` **[КОРПУС]**: строит `HandbookAcceptor` на стеке (`v24 = &vftable`), гоняет через него
скрипт предмета (`sub_5352F0` / `sub_53C890`); в ветке «нет данных» показывает str_res-строку
**`no_data`**.

---

## 3. Данные

### 3.1 Ответ на вопрос 1 — вкладка → источник

Порядок вкладок в образе (`sub_470370`, перебор виджетов `this+112`, шаг 8) **[КОРПУС]**
совпадает с порядком строк в `DatabaseSheet.txt` **[ДАННЫЕ]**:

| # | виджет | ключ секции | архив | каталог картинок (`sub_45C260`) | справочник на диске |
|---|---|---|---|---|---|
| 0 | `outfit` | `database.outfit` | `0x70F5C8` (вещи) | `pictures/interface/inventory/` | `weapons.txt`, `armors.txt`, `ammunition.txt`, `grenades.txt`, `equipment.txt` |
| 1 | `tech` | `database.tech` | `0x70F5CC` (сущности) | `pictures/interface/Banners/Tech/` | `Scripts/Logic/tech.txt` |
| 2 | `forces` | `database.forces` | `0x70F5C4` (силы) | `pictures/interface/Banners/Forces/` | `Scripts/Logic/forces.txt` |
| 3 | `people` | `database.people` | `0x70F5CC` (сущности) | `pictures/interface/Banners/People/` | `Scripts/Logic/people.txt` |
| — | ничего не выбрано | `database` | — | — | — |

Строки каталогов сняты из PE **[ДАННЫЕ]**:

```
0x6f2e38 -> 0x688a80 'pictures/interface/inventory/'
0x6f268c -> 0x686a2c 'pictures/interface/Banners/Tech/'
0x6f2690 -> 0x686a50 'pictures/interface/Banners/Forces/'
0x6f2694 -> 0x686a74 'pictures/interface/Banners/People/'
```

⚠️ На диске каталоги в НИЖНЕМ регистре (`Banners/tech`, `Banners/forces`, `Banners/people`) —
под чувствительной к регистру ФС порту нужен case-insensitive lookup **[ДАННЫЕ]**.

### 3.2 ⭐ Подтверждение данными: каждый ключ `info(...)` имеет баннер (но НЕ наоборот)

`Scripts/Logic/item_sets.txt`, regex `info\s*\(\s*([a-z_]+)\s*,\s*([^)]+)\)` **[ДАННЫЕ]**:

| вид | вхождений | уникальных | вкладка | резолвится в баннер | всего файлов в каталоге |
|---|---|---|---|---|---|
| `human` | 66 | **25** | `people` | **25 из 25** | 50 |
| `vehicle` | 58 | **28** | `tech` | **28 из 28** | 47 |
| `organization` | 14 | **10** | `forces` | **10 из 10** | 16 |
| `weapon` | 11 | **11** | `outfit` | — | `inventory/` (313 файлов) |

⛔ **ПОПРАВКА 2026-08-13 (главный агент перемерил).** Первая редакция этого раздела утверждала
совпадение **1:1** — «в каталоге ровно 25 файлов». Это НЕВЕРНО: файлов баннеров примерно вдвое
больше, чем ключей (50 / 47 / 16 против 25 / 28 / 10), считая оба оверлея и подкаталоги.

Верное и более сильное утверждение: **каждый ключ `info()` резолвится в существующий баннер, без
единого промаха** — это и доказывает таблицу §3.1. А вот обратное неверно: множество картинок
ШИРЕ множества собираемых записей, поэтому «полный контент энциклопедии = множество
`info()`-предметов» из первой редакции тоже не доказано и вычеркнуто.

Команда перемера — сопоставление множеств, а не подсчёт файлов (именно на подсчёте и вышла
ошибка: файлы лежат в подкаталогах обоих оверлеев `datavz/Pictures/interface/banners/*` и
`kdr_pictures/Pictures/Interface/banners/*`).

Полные списки:

```
human       : agent belly bodyguard commando controller crusader gann guard lor loris
              mercenaries mortimer motty police police_driver police_sniper propper sniper
              soldier spacemarine specops squad14 stormtrooper stream troy
vehicle     : advert_bot armored_vechicle atheist cyber_spider cyber_spider_small factory_bot
              gem gorn_4 gorn_5 guard_bot guard_drone guardian loader mark_a_bot mini_truck
              patrol_drone pleasure_machine police_car rc_tank repair_bot roby
              rocket_tank_army rocket_tank_police service_bot spaceship_01 super_trade_bot
              trade_bot walking_death
organization: army crusaders freehunters goverment htpd red_eye securityservice syndicate
              trade_coalition wild_cat
weapon      : atomic_flower beyker energic henric_funder k16 k34 k52 mark4 mirk14 mirk26 wolf2
```

⚠️ Из пяти групп вкладки `outfit` шипнутыми данными наполняется **только `jf_weapons`** —
`info(armor,…)`, `info(ammo,…)`, `info(grenade,…)`, `info(equipment,…)` в данных отсутствуют
**[ДАННЫЕ]**. Остальные четыре группы будут пустыми всегда.

`info(...)` встречается **только** в `Scripts/Logic/item_sets.txt` — ни в одном другом
шипнутом скрипте **[ДАННЫЕ]**.

### 3.3 Справочники на диске — колонки

**[ДАННЫЕ]** (CP1251, TSV, первая строка — заголовок):

```
Scripts/Logic/people.txt   171 строка, 36 колонок:
  sys_name name type health strength dexterity reaction accuracy morale wisdom mechanics
  sight_radius sight_angle experience flame_res electric_res shock_res base_levelup
  levelup_rise fibre force description animations skin Suit1..Suit4 Scuba danger_points
  shot_bone view_bone rank cannot_dismiss can_swap can_use_scuba

Scripts/Logic/tech.txt      62 строки, 46 колонок:
  sys_name name size type movepoints basic_damage additional_damage … capacity dexterity
  reaction sight_radius sight_angle drive intelligence armor health expirience_for_kill
  expirience_for_hack … description danger_points shot_bone view_bone

Scripts/Logic/forces.txt    14 строк,  4 колонки:  sys_name  name  type  description
Scripts/Logic/weapons.txt   50 строк, 34 колонки:  sys_name name initials basic_cost …
                                                    basic_damage additional_damage … description
```

### 3.4 Тексты интерфейса листа — `Scripts/Logic/str_res.txt`, НЕ `pol/locale*.txt`

**[ДАННЫЕ]** — все `jf_*` есть в `str_res.txt` (340 строк) и **отсутствуют** в
`pol/locale.txt` + `pol/locale2.txt`:

```
jf_wisdom     Уровень интеллекта:      jf_health     Живучесть:
jf_accuracy   Точность стрельбы:       jf_dexterity  Подвижность:
jf_strength   Сила:                    jf_exp4kill   Опыт за уничтожение:
jf_exp4hack   Опыт за взлом:           jf_drive      Знание вождения:
jf_armor      Тип брони:               jf_capacity   Вместимость:
jf_mps        Ходов:                   tp_bdmg       Баз. повреждение:
jf_tech       Техника                  jf_robot      Робот
jf_private    Частные                  jf_goverment  Правительственные
jf_weapons    Оружие                   jf_armours    Броня
jf_ammunition Амуниция                 jf_grenades   Гранаты
jf_equipment  Снаряжение               jf_vehicles   Техника
```

⇒ Локальный резолвер `sub_5230E0` = **str_res**, а не `pol/locale`. Порт уже умеет это
(`logic::str_res`, `Scripts/Logic/str_res.txt`).

### 3.5 ⛔ Отрицательный результат: ключи `database.*` не найдены НИГДЕ

Ключей `database`, `database.outfit`, `database.tech`, `database.forces`, `database.people`
нет ни в `str_res.txt`, ни в `pol/locale.txt`, ни в `pol/locale2.txt`, ни в любом другом
файле `Scripts/**` (поиск по первой колонке всех TSV) **[ДАННЫЕ]**.
Единственное вхождение слова `database` первой колонкой:

```
interface/HotLine.txt   database  Отобразить Базу Данных   Отобразить Новости
interface/JournalScreen.txt  database  static  547,503,…   (кнопка листа)
Logic/equipment.txt     database  …  amplifier  …  wisdom  …  equipment/database  (имплант)
Logic/item_sets.txt     database  implant (database)
Logic/traders.txt       database  "1;0.1;0"  …
```

⇒ Виджет `section` при шипнутых данных покажет либо пустоту, либо fallback резолвера.
Для порта это значит: **не выдумывать текст секции, повторить поведение «ключ не найден»**.
`sub_470370` возвращает СЫРОЙ ключ (`basic_string(a2, "database.outfit")`, без вызова резолвера);
кто и через какой резолвер его прогоняет — не проверено (см. §6).

### 3.6 `DatabaseSheet.txt` — реальный состав виджетов (13 строк)

**[ДАННЫЕ]**, ширина заголовка — 27 колонок:

| # | name | type | region | заметки |
|---|---|---|---|---|
| 1 | *(пусто)* | | 32 точки полигона | сам экран |
| 2 | `back` | widget | полигон | `JournalScreen/database_back.tga` |
| 3 | `section` | text | `453,81,646,96` | шрифт `msg_s`, цвет `1881123`, `hcenter\|vcenter` |
| 4 | `outfit` | static | `164,48,285,72` | 3 состояния, `outfit_{n,s,p}.tga` |
| 5 | `tech` | static | `286,48,407,72` | `tech_{n,s,p}.tga` |
| 6 | `forces` | static | `408,48,529,72` | `forces_{n,s,p}.tga` |
| 7 | `people` | static | `530,48,651,72` | `people_{n,s,p}.tga` |
| 8 | `image_place` | widget | `144,126,329,241` | 185×115 — сюда грузится баннер |
| 9 | `name` | text | `144,246,329,301` | шрифт `smallest`, цвет **`65280`** (зелёный), `hcenter\|top` |
| 10 | `left` | text | `334,126,506,310` | цвет `1881123`, **`right\|top`** |
| 11 | `right` | text | `509,126,588,310` | цвет `1881123`, **`left\|top`** |
| 12 | `text` | **textbox** | `82,311,640,417` | `wide\|top`, скролл `scroll_{up,down}_n.tga`, 13×13 |

⛔ **Опровержение брифа задачи:** в списке виджетов есть ПЯТЫЙ элемент содержимого —
`text` (textbox со скроллом), про который в задании не сказано. Именно он несёт описание.

---

## 4. Формулы, раскладки и константы

### 4.1 Узел архива — 24 байта **[DISASM `pe_disasm.py 0x56E5C0 0x56E66F`]**

```
0x0056e5f0  call 0x514bb0            ; identity: &name
0x0056e5f8  call 0x4ed350            ; type_mask (для ForceInfo = 0: xor eax,eax; ret)
0x0056e600  call 0x5694c0            ; Find(head, type, name)
0x0056e607  jne  0x56e65b            ; уже есть -> НИЧЕГО НЕ ДЕЛАТЬ
0x0056e609  call 0x57cbf0            ; «мир изменился» / инвалидация UI
0x0056e60e  push 0x18                ; sizeof(node) = 24
0x0056e610  call 0x63fa60            ; operator new
0x0056e640  call dword ptr [0x681788]; string ctor  -> node+0x00 (12 байт)
0x0056e649  mov  dword ptr [esi+0x14], ebx   ; node+0x14 = next  (ebx = старая голова)
0x0056e64f  mov  dword ptr [esi+0x0c], edi   ; node+0x0C = type_mask
0x0056e652  mov  dword ptr [esi+0x10], eax   ; node+0x10 = flags (вызыватели передают 1)
0x0056e659  mov  dword ptr [ebx], esi        ; голова = новый узел (push_front)
0x0056e66c  ret  8                           ; 2 стековых аргумента, this в ecx
```

| смещение | тип | что |
|---|---|---|
| `+0x00` | `STL::string` (12) | `sys_name` записи |
| `+0x0C` | `int` | **маска** вида (`entity_type` / `thing_type`; для сил всегда `0`) |
| `+0x10` | `int` | флаги, бит 0 = «непрочитано»; при добавлении `1` |
| `+0x14` | `node*` | следующий (список в порядке, обратном добавлению) |

⚠️ Hex-Rays показывал у `sub_56E5C0` три аргумента; `ret 8` доказывает два (правило 8 брифа).

### 4.2 Итератор с фильтром **[DISASM `pe_disasm.py 0x5960E0 0x59612C`]**

```
0x005960fd  mov dword ptr [esi + 4], edx      ; it+4  = type_mask
0x00596100  mov dword ptr [esi + 8], ecx      ; it+8  = flag_mask
0x00596103  mov dword ptr [esi + 0xc], eax    ; it+12 = head
0x0059610e  test dword ptr [eax + 0xc], edx   ; node.type & type_mask
0x00596111  je   0x59611c                     ;   == 0 -> шаг вперёд
0x00596117  test dword ptr [eax + 0x10], ecx  ; node.flags & flag_mask
0x0059611a  jne  0x596123                     ;   != 0 -> принять
0x0059611e  call 0x58c6b0                     ; operator++
0x00596129  ret  0xc                          ; 3 стековых аргумента
```

⇒ отбор записей вкладки — **побитовое пересечение масок**, а не равенство. Нулевая маска
означает «фильтр выключен» (`test edx,edx; je`), поэтому силы (`type_mask = 0`) проходят все.

### 4.3 Отметка «прочитано» **[DISASM `pe_disasm.py 0x590DB0 0x590E1C`]**

```
0x00590dc3  lea edx, [eax*8]  /  sub edx, eax  /  lea esi, [eax + edx*4]
                                             ; records + 28 * cur   (шаг записи темы = 28)
0x00590de1  call dword ptr [0x681778]        ; record+4 = sys_name текущей записи
0x00590e04  mov ecx, 0x70f5c4                ; АРХИВ СИЛ
0x00590e09  call 0x5694c0                    ; Find
0x00590e14  and dword ptr [eax + 0x10], 0xfffffffe   ; сбросить бит 0 (= «прочитано»)
0x00590e19  ret 4
```

Шаг вектора «тем» у четырёх юнитов разный **[КОРПУС]**: Forces 28, Vehicles 28,
Equipment 32, Humans 36 байт.

### 4.4 Показ записи — `sub_472150` @ `0x472150` **[КОРПУС]**

Вход: массив из пяти `const char*` (`a2[0..4]`) и индекс каталога `a3` (0..3):

```c
widget[24]->SetText(a2[2]);           // left   — подписи
widget[25]->SetText(a2[3]);           // right  — значения
widget[26]->SetText(a2[1]);           // name
widget[27]->SetText(a2[4]);           // text (textbox)
widget[27]->slot220(2, 0);            // сброс скролла
img = FindChild("image_place")…;
path = sub_45C260(a3) + a2[0] + ".tga";   // каталог по вкладке + sys_name
widget[23]->SetImage(LoadTexture(path));
```

Соответствие индексов виджетов именам — **[ВЫВОД]** по геометрии и выравниванию
`DatabaseSheet.txt`: `a2[2]` строится из одних только str_res-подписей и попадает в виджет
шириной 172 с выравниванием `right|top` (= `left`), `a2[3]` — из одних чисел, в виджет
шириной 79 с `left|top` (= `right`); `a2[4]` — единственный, кому шлют команду скролла
(= `text`, textbox). Порядок членов `DatabaseSheet` дизассемблером не проверялся.

### 4.5 Ответ на вопрос 2 — что показывается для одной записи

Разобрана `sub_592140` @ `0x592140` (`HumansUnit::ShowInfo`) **[КОРПУС]**:

```c
a2[0] = Info+4;    // sys_name  -> имя .tga в каталоге вкладки
a2[1] = Info+16;   // display name -> виджет `name`
a2[4] = Info+28;   // description  -> виджет `text`
a2[2] = ostream:  str_res("jf_wisdom") "\n" str_res("jf_health") "\n" … ;   // `left`
a2[3] = ostream:  wisdom "\n" health "\n" … ;                              // `right`
sub_472150(sheet, a2, /*каталог*/ 3);   // 3 = People
```

Геттеры `Info`: `sub_52BD00` = `this+4`, `sub_52B5B0` = `this+16`, `sub_516330` = `this+28`
**[КОРПУС]** ⇒ `EntityInfo` = `{+4 sys_name, +16 name, +28 description}`
(подтверждается дтором `EntityInfo::~EntityInfo`, разрушающим строки `+28`, `+16`, `+4`).

**Пары «подпись → колонка справочника»** (порядок = порядок вывода в `left`/`right`):

| вкладка | подпись str_res | геттер | колонка справочника **[ВЫВОД по именам колонок]** |
|---|---|---|---|
| `people` | `jf_wisdom` | `sub_516C40` | `people.txt:wisdom` |
| | `jf_health` | `sub_5164F0` | `health` |
| | `jf_accuracy` | `sub_516640` | `accuracy` |
| | `jf_dexterity` | `sub_4714E0` | `dexterity` |
| | `jf_strength` | `sub_516680` | `strength` |
| | `jf_exp4kill` | `sub_581850` | `experience` |
| `tech` | `jf_drive` `jf_armor` `jf_wisdom` `jf_health` `jf_accuracy` `jf_capacity` `jf_dexterity` `jf_mps` `tp_bdmg` `tp_admg` `jf_exp4kill` `jf_exp4hack` | — | `tech.txt`: `drive armor intelligence health accuracy capacity dexterity movepoints basic_damage additional_damage expirience_for_kill expirience_for_hack` |
| `forces` | — (только группы) | — | `forces.txt`: `name`, `description` |
| `outfit` | — (только группы) | — | `weapons.txt` и соседние |

У `tech` значения урона печатаются как `<число> (<тип>)` — в `sub_5921xx` после `tp_bdmg` и
`tp_admg` идут литералы `" ("` и `")"` **[КОРПУС `VehiclesUnit1`]**; в `tech.txt` эти колонки
и правда вида `41,shock` **[ДАННЫЕ]**.

**Группы (темы) внутри вкладки** — заголовки из str_res, слот 7:

| вкладка | группы | колонка-источник |
|---|---|---|
| `tech` | `jf_tech`, `jf_robot` | `tech.txt:type` (`robot` / …) |
| `forces` | `jf_private`, `jf_goverment` | `forces.txt:type` (`private` / `goverment`) |
| `outfit` | `jf_armor`, `jf_weapons`, `jf_ammunition`, `jf_grenades`, `jf_equipment` | `thing_type` |
| `people` | нет строк-групп | — |

### 4.6 Ответ на вопрос 4 — `logic_*_handbook`

**Это чанки САЙВА**, не файлы. `sub_50EC10` (загрузка сейва) **[КОРПУС]**:

```c
if ( *(DWORD*)(stream + 36) <= 3u )          // версия сейва <= 3
    sub_50FD40(&dword_70F5C4);               //   архива сил ещё не было -> очистить
else {
    v27 = sub_491090(buf, stream, "logic_force_handbook", 128);
    sub_50E750((int*)&dword_70F5C4, v27);
}
v28 = sub_491090(buf, stream, "logic_thing_handbook",  128); sub_50E750(&dword_70F5C8, v28);
v29 = sub_491090(buf, stream, "logic_entity_handbook", 128); sub_50E750(&dword_70F5CC, v29);
```

Проверка диска **[ДАННЫЕ]**: `find /Volumes/T7/.../Data_unpacked -iname '*handbook*'` → **пусто**.
Строки `logic_*_handbook` встречаются в корпусе ровно в одной функции — `sub_50EC10`
(grep по всему `index_src`) **[ДАННЫЕ]**.

⭐ Побочная находка: **архив сил появился в версии сейва 4** — на более старых сейвах вкладка
`forces` обязана быть пустой.

Отдельно: `sub_58DE10` (слот 6 юнита) сериализует ВЕКТОР ТЕМ юнита — `{int cur; int count;
count × (int key, string, string)}`, запись 28 байт **[КОРПУС]**. Это другой поток, не
`logic_*_handbook`; чанк не установлен (см. §6).

---

## 5. Спека — будущие строки реестра порта

| `rva_fn` | `ours` | `role` | `verified` | откуда зовётся |
|---|---|---|---|---|
| `0x56E5C0` | `logic::handbook::Archive::add` | добавить `{sys_name, type_mask, flags=1}` в голову, дубль → no-op | `test` | `logic::handbook::HandbookAcceptor::accept` |
| `0x5694C0` | `logic::handbook::Archive::find` | найти по `(type_mask, sys_name)` | `test` | `add`, `mark_read` |
| `0x5960E0` | `logic::handbook::Archive::iter` | итератор с фильтрами-масками `type`/`flags`, нулевая маска = «не фильтровать» | `gold` | все четыре юнита листа |
| `0x50FD40` | `logic::handbook::Archive::clear` | очистить (новая игра) | `test` | `logic::game::new_game` |
| `0x50E750` | `logic::handbook::Archive::serialize` | чанки `logic_{force,thing,entity}_handbook`; версия сейва ≤ 3 → сил нет | `test` | `logic::save::Save::read/write` |
| `0x572780` | `logic::handbook::use_info_item` | применить предмет `info(...)`; нет данных → str_res `no_data` | `none` ⛔ | **не найдено** — см. §6 п.1 |
| `0x5610B0` | `logic::handbook::Acceptor::add_force` | `organization` → архив сил | `test` | `use_info_item` |
| `0x561090` | `logic::handbook::Acceptor::add_entity` | `human` / `vehicle` → архив сущностей | `test` | `use_info_item` |
| `0x561170` | `logic::handbook::Acceptor::add_thing` | `weapon`/… → архив вещей | `test` | `use_info_item` |
| `0x595670` | `logic::journal::DatabaseUnit::build_topics` | собрать список групп из str_res | `test` | `DatabaseUnit::activate` |
| `0x58D5D0` | `logic::journal::DatabaseUnit::is_empty` | архив по маске вкладки пуст | `test` | `JF_HandbookSheet::update_tabs` |
| `0x5913A0` | `shell::screens::database::Sheet::update_tabs` | включить/выключить 4 вкладки по `!is_empty` | `test` | `shell/screens/journal.rs`, вход на лист `database` |
| `0x58FFA0` | `logic::journal::DatabaseUnit::navigate` | 0 след. группа, 1 пред. группа, 2 след. запись, 3 пред. запись | `gold` | обработчики стрелок листа |
| `0x590DB0` | `logic::journal::DatabaseUnit::select` | записать sys_name в тему и сбросить бит 0 флагов | `gold` | `navigate`, `activate` |
| `0x592140` | `shell::screens::database::show_human` | собрать 5 строк (`sys_name`,`name`,подписи,значения,`description`) | `gold` | `Sheet::show_record` |
| `0x472150` | `shell::screens::database::Sheet::show_record` | разложить 5 строк по `name`/`left`/`right`/`text` + баннер `<каталог><sys_name>.tga` | `test` | `show_human` и три её аналога |
| `0x45C260` | `shell::screens::database::banner_dir` | 0 → `inventory/`, 1 → `Banners/Tech/`, 2 → `Banners/Forces/`, 3 → `Banners/People/` | `test` | `show_record` |
| `0x470370` | `shell::screens::database::section_key` | ключ секции по активной вкладке (`database.<tab>`, иначе `database`) | `test` | `Sheet::update` |
| `0x58DE10` | `logic::journal::DatabaseUnit::serialize` | `{cur, count, count × (int, string, string)}` | `test` | `logic::save` — ⛔ чанк не установлен |

⛔ Не готовы к реализации: `use_info_item` (нет ответа «откуда зовётся» — не найден вызыватель
`sub_572780`) и `DatabaseUnit::serialize` (не установлен чанк сейва).

**Что можно делать прямо сейчас** (все поля закрыты): архив + четыре юнита + отрисовка листа
+ баннеры + str_res-подписи. Лист будет корректно пустым, пока нет применения `info()`-предметов.

---

## 6. Что НЕ разобрано (UNRESOLVED) + лиды

1. **Кто вызывает `sub_572780`** (применение `info`-предмета). `callers: 0` ⇒ vtable-слот.
   **Лид:** `sub_572780` лежит в сегменте `GameFormDetail::*Manager` (`0x570160`, `0x5702B0`,
   `0x526650` — соседи); искать её в `_vtables/vtable_GameFormDetail__Entity*Manager.c`,
   вероятнее всего `EntityUseManager`.
2. **Условие `sub_516670(this[2]) == 4`** у `sub_632800/632830/632A20`. `sub_516670` = байт `+8`
   объекта. Гипотеза «сторона == игрок» НЕ проверена. **Лид:** дизассемблировать `0x632800`
   и посмотреть, что кладётся в `this[2]` конструктором `ThingsGiver` (`sub_6325A0`).
3. **Чем резолвится ключ `database.<tab>`** и что показывает `section` при отсутствии ключа.
   `sub_470370` отдаёт сырой ключ. **Лид:** найти вызывателя `sub_470370` (тоже vtable) и
   посмотреть, идёт ли ключ в `sub_5230E0` (str_res) или в `sub_5C31D0` (pol/locale).
4. **Откуда `EntityInfo`/`ThingInfo`/`ForceInfo` берут `name`/`description`/статы.**
   Фабрика — `sub_5155F0(&dword_70F634, type, node)` (кэш `shared_ptr`), конструктор —
   `sub_514DF0`. Что именно он читает (`people.txt` / `tech.txt` / уже загруженные в память
   таблицы вида) — НЕ прослежено; сопоставление колонок в §4.5 сделано **по именам**, а не по коду.
   **Лид:** `sub_514DF0` и `sub_515B00`.
5. **Маски `entity_type` / `thing_type`** — конкретные битовые значения для «человек», «техника»,
   «оружие», «броня», «патроны», «граната», «снаряжение». Геттеры: `sub_516AD0` (сущность),
   `sub_4FB390` (вещь), `sub_4ED350` (сила, константа `0`, **[DISASM]** `xor eax,eax; ret`).
   **Лид:** дизассемблировать `sub_516AD0`/`sub_4FB390` и слот 7 каждого юнита (`sub_595670`).
6. **Чанк сейва для вектора тем юнита** (`sub_58DE10`). В `sub_50EC10` такого чанка рядом с
   `logic_*_handbook` не видно. **Лид:** искать вызывателя слота 6 `JF_HandbookSheet`.
7. **`sub_57CBF0`** — вызывается и при `Diary::add`, и при `Archive::add`. По-прежнему не
   разобрана (лид из `recon-journal.md §6 п.5` остаётся открытым).

---

## 7. Опровергнутые записи проекта

1. ⭐ **`logic_entity_handbook` / `logic_thing_handbook` / `logic_force_handbook` — НЕ файлы
   и НЕ ресурсы**, а имена чанков в потоке сейва (`sub_491090(buf, stream, "…", 128)`).
   На диске их нет **[ДАННЫЕ]**. Формулировка «справочники `logic_*_handbook`» из
   `recon-journal.md §6` вводит в заблуждение: справочные ДАННЫЕ лежат в
   `Scripts/Logic/{people,tech,forces,weapons,…}.txt`, а `logic_*_handbook` — это ЛИЧНЫЙ АРХИВ игрока.
2. ⭐ **Тексты листа `database` идут из `Scripts/Logic/str_res.txt`, а не из `Scripts/pol/locale*.txt`.**
   Утверждение из брифа задачи «тексты игры лежат в `pol/locale.txt`, а не в `str_res.txt`»
   верно ТОЛЬКО для дневника/новостей. Ни один `jf_*` в `pol/locale*` не встречается **[ДАННЫЕ]**.
3. **У листа пять виджетов содержимого, а не четыре:** кроме `name`/`left`/`right`/`image_place`
   есть `text` — **textbox со скроллом** (`82,311,640,417`), куда идёт `description`.
4. **Префиксы локали `"equipment."` / `"forces."` из `recon-journal.md §6 п.1` не подтвердились**
   как ключи энциклопедии: ключей `database.*` нет нигде в шипнутых данных, а подписи —
   плоские `jf_*` без точек.
5. **Вкладка `outfit` практически мертва:** из пяти её групп шипнутые данные наполняют только
   `jf_weapons` (11 предметов); `info(armor|ammo|grenade|equipment, …)` в `item_sets.txt`
   отсутствуют **[ДАННЫЕ]**.
6. **Каталоги баннеров на диске в нижнем регистре** (`Banners/tech`), в бинарнике — с заглавной
   (`Banners/Tech/`). Порт обязан искать без учёта регистра.
