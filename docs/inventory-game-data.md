# Инвентаризация шипнутых данных

Составлено **2026-07-31** по `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/` — 8 паков,
~5.2 ГБ, 15 276 файлов.

**Модель наложения: `datavz/` — базовый слой стока ВЗ 1.64, `kdr_*` — оверлеи мода.** Это merge, а
не replace: в `datavz/Scripts/species/` лежат `mortimer.txt`, `big_rat.txt`, `small_rat.txt`,
`destroyer.txt`, `art_master.txt`, которых в `kdr_scripts` нет — значит базовый слой реально
читается в рантайме.

## `kdr_scripts/` — 29 МБ, 203 файла

`Scripts/`: 141 `.txt` + 53 `.act` + 8 `.seng`.

### `Scripts/acts/` — язык триггеров, парсится ANTLR

⭐ **35 из 53 файлов целиком закомментированы `/* … */`** — это унаследованная кампания
Power of Law: Missions (уровни `pd_5floor`, `delichi_1`, `c_road44`, которых нет в `Maps/`).
Модеры КДР их выключили, но оставили в паке.

**Активная кампания КДР — 19 файлов, ~2100 строк живого кода:** `__sys.act` (792 строки, главный)
плюс 18 с префиксом `_`: `_syndicate.act` (237), `_samlee.act` (170), `_trade_co.act` (166),
`_beyker.act` (163), `_doors.act`, `_tom.act`, `_mila.act`, `_bartolomiu.act`, `_rejoining.act`,
`_helen.act`, `_monorail.act`, `_airbus.act`, `_amiem.act`, `_mary.act`, `_elizabeth.act`,
`_bus_turn.act`, `_sstation.act`.

⚠️ Тот, кто будет проверять парсер, легко возьмёт мёртвый файл за эталон. Активные — только эти.

Синтаксис (`__sys.act`):

```
counter nturns;
counter husky_join;

trigger inc_nturns = on_start_turn : inc(nturns);
trigger clear_nturns_a = on_leave_level(h_house) | on_leave_level(china_town) : reset(nturns);
strigger player_death = on_dead(player) : sscene(camfocus(player) | wait(3)) & loosegame.
```

Из выключенного `mortimer.act` виден полный словарь возможностей:

```
strigger mortimer_come = context(delichi_1) : mortimer_in_team.
mortimer_in_team = sscene(
        (camfocus(mortimer)|wait(2))
        & disable_level(delichi_2) & enable_level(pd_5floor)
        & say(mortimer, mortimer_talk_a_1)
        & add_hero(mortimer) & add_hero(morgan)
        & addrec(mortimer, mortimer_header, mortimer_entry)
        );
strigger new_destination = context(delichi_1) & (on_use(del_off_door_main02)) : new_zone.
strigger mortimer_angry = context(delichi_2) & nturns>3 & hero(bik14) : mortimer_vs_bik.
```

Грамматика: объявления `counter/trigger/strigger/quest`; условия `context(level, phase)`,
`nturns>N`, `hero(x)`, `on_use/on_dead/on_leave_level/on_start_turn`; действия из примитивов
`say camfocus cam wait add_hero destruct disable_level enable_level addrec phase(N) loosegame inc
reset`; операторы `&` (последовательно), `|` (параллельно), `:` (условие → действие); терминаторы
`.` и `;`.

### `Scripts/Logic/` — 18 TSV-таблиц, правила RPG

Все с заголовком-строкой имён колонок, кодировка **CP1251**, кавычки как в CSV.

| файл | строк | что |
|---|---|---|
| `weapons.txt` | 50 | 34 колонки: `caliber, mp_to_shot, mp2reload, basic_damage, damage_type, range, basic_accuracy, max_scatter`, звуки, модели, `flash_effect_name`, **`barrel`/`shell` — 3D-оффсеты дула и выброса гильзы** |
| `ammunition.txt` | 62 | урон, `falloff_level`/`damage_falloff`, `damage_radius`, `trace_effect`/`hit_effect` |
| `armors.txt` | 14 | множители по зонам `body/legs/hands/head`, `rear_amplify`, `slots` |
| `grenades.txt` | 10 | тип траектории (`trace_parabola_gray`) |
| `equipment.txt` | 51 | медикиты, тулкиты, импланты: `status one-time`, `charge`, `basic_effect_type` |
| `tech.txt` | 62 | техника и роботы: `movepoints, shots, drive, capacity, sight_angle` |
| `people.txt` | 171 | 36 колонок статов, `animations`, `skin → species/*.txt`, шесть костюмов, **`shot_bone = "Bip01 Spine2,Bip01 Head"`, `view_bone = "Bip01 Head"`** |
| `item_sets.txt` | 255 | наборы: `amc4_normal → weapon(amc4, standart_shell, 5)` |
| `levelups.txt` | 19 | пороги опыта, 0…999998 |
| `traits_desc.txt` / `helper.txt` | 9 / 70 | описания статов и обучающих подсказок |
| `alignment.txt` | 15 | отношения фракций: `player → enemies: police mercenaries army s_service crusader` |
| `forces.txt` | 14 | фракции (`htpd = Полицейское управление, type goverment`) |
| `traders.txt` | 166 | **транспонирована**: колонки — торговцы, строки — ассортимент и цены |
| `news.txt` | 65 | новостные вставки по `episode/phase/channel/image` |
| `panic.txt` | 8 | пороги морали → `normal/shock/panic/berserk` |
| `logic_sounds.txt` | 32 | `event → sound` |
| `str_res.txt` | 340 | строковые ресурсы UI; **ключ = имя исходника движка** (`Activity.cpp`) — бесплатная подсказка по структуре кода |

### `Scripts/species/` — 32 файла, стейт-машина анимаций

Матрица «стойка × класс оружия × действие → список клипов»:

```
Simple Stand:  Freehands | Pistol | Rifle | Autocannon | Rocket | Special | Grenade | Cannon
Lazy      f_lazy_01..f_lazy_06    f_st_lazy_01..p_st_reload    rf_st_lazy_01..
Walk      f_st_civwalk            p_st_walk                    rf_st_walk
Shoot     -                       p_st_shoot                   rf_st_shoot
Death     new_death_01..new_death_08 (одинаково для всех колонок)
AimShoot  -                       p_st_ashoot                  rf_st_shoot
```

Стойки: `Simple Stand / Guard Stand / Sit / Suit Stand`. Действия: Lazy, Stay, Hurt, Walk, Turn,
Shoot, Shoot Recoil, Death, Run, Fall, Use, Knockout, reload, AimShoot (+Recoil).

**Это мост между `Logic/people.txt` и `kdr_animations/*.SKEL`.** Без него анимации — мешок файлов.

### `Scripts/Spawn/` — 32 файла (по одному на уровень) + `ai.txt`

```
people  phase  zone  quantity  label  direction  team  hands  implants  backpack  body  head  ...
police  0.3  police_light  2  p_p  1-12  enemy  (~ penta6_normal mag31_normal)  (+ strength_amplifier ir_filter)  ...
```

Микро-язык в ячейках: `(~ a b c)` — выбрать случайно, `(+ a b c)` — взять всё. `phase` = в каких
фазах кампании запись активна. `label` разрешается через `ai.txt`:

```
label  type        subteam
p_f    fixed       police
p_p    patrol      police
p_a    assault     police
pt_a   assaulttech police
```

Имена зон (`police_light`, `storm_main`, `aaron`) должны приходить из `.mllev`.

### `Scripts/interface/` — 43 таблицы экранов

Единый формат виджет-дерева, 25 колонок, разрешение зашито 800×600:

```
name  type  region  link  image  tip  button_image_normal/_selected/_pushed  ...  text_font  text_color  text_text  text_align
      (root)  0,0,800,600        pictures/interface/InventoryScreen/inventory.tga
info          button  103,63,156,79  is_tip_info  .../info_n.tga  .../info_s.tga  .../info_p.tga
experience    text    110,296,191,314                                msg_s  16666600  0  hcenter|vcenter
```

Типы виджетов: `button / static / text / widget`. Экраны: GameScreen, InventoryScreen, TradeScreen,
JournalScreen, DatabaseSheet, NavigationSheet, NewsSheet, DialogScreen, DescriptionScreen,
HeroInfoScreen, HelperScreen, HiddenMovementScreen, PersonMonitor, VehicleMonitor, MainMenu,
GameMenu, OptionsMenu, SaveLoad, Video, Audio, Camera, MessageWindow, QuestionBox, TipOfTheDay,
CreditsMenu, HotLine, Noise, Thunder, System, **MapEpisode1..4**, **Flags.txt**.

`Flags.txt` (26 КБ) — точки интереса на стратегической карте:

```
level      color  xy       hint                        image  description
h_house    red    378,254  Выход в Китайский квартал.  hh_00  ...
h_house    white  316,153  Дом Хакера.                 hh_03  ...
```

### `Scripts/pol/` — локализация и озвучка

* `locale.txt` (1366 строк) + `locale2.txt` (1516) — **все реплики с привязкой к WAV**:
  `sys_id ⇥ текст ⇥ путь.wav ⇥ description`. Это те самые `mortimer_talk_a_1` из `.act`.
* `random_phrases.txt` (151) — болтовня по фазам.
* `sscene_obj.txt` (14) — объекты уровня для катсцен.
* `unit_inv.txt` (39) — кэпы статов (`strength+dexterity_max 190`).

### Корневые файлы `Scripts/`

`levels.txt` (граф уровней: до 8 пар exit/entry, `Longshot` = шейдер неба, звуки шагов, русское
имя, эпизоды 0–3 — **порт читает**) · `startlevel.txt` (`h_house`) · `camera.txt` (**читает**) ·
`grenade.txt` (`segment-length 0.25`) · `loadprogress.txt` · `progress.txt` · `ranks.txt`
(12 званий) · `credits.txt` · `ThemesManager/Themes.txt` (плейлисты музыки по эпизоду и уровню) ·
`Effects/3DEffects.txt` (**читает**).

## `kdr_animations/` — 336 МБ, 1847 файлов

* `Animations/anims/{characters,items,vehicles}` — **1263 `.SKEL` + 31 `.skel`** (клипы:
  `ac_gs_walk.SKEL`, `ac_st_reload_kdr.SKEL`, `p_st_ashootrec`, `new_death_0N`).
* `Animations/Skins/{Characters,items,vehicles}` — **265 `.SKIN` + 143 `.skin`**.
* **145 `.old`** — отключённые оригиналы, шипнутые как балласт.

Суффикс `_kdr` помечает клипы, добавленные модом. Скелет — 3ds Max Biped (`Bip01 Spine2`,
`Bip01 Head` из `people.txt`). В `datavz/` базовый слой: ещё 1147 `.SKEL` + 204 `.SKIN`.
**Итого ~2400 клипов и ~610 скинов.**

## `kdr_pictures/` — 236 МБ, 1275 файлов

`Pictures/Interface/`: 1081 `.tga` + 61 `.TGA` (+123 `.old`).

| папка | шт | что |
|---|---|---|
| `Inventory/` | 313 | иконки предметов (`ammunition/`, `equipment/`, `weapons/`) |
| `JournalScreen/` | 279 | журнал, база данных, новости |
| `Portraits/` | 248 | портреты говорящих; ключи совпадают с `sys_id` из `locale.txt` |
| `GameScreen/` | 79 | HUD: `aimshot_*`, `autoshot_*`, `backpack_*` (тройки `_n/_s/_p`) |
| `InventoryScreen/` | 79 | |
| `banners/` | 63 | гербы фракций |
| `Maps/` | 60 | карты эпизодов (обычная и подсвеченная версия) |

`fonts/` — **9 `.mlf` + 1 `.mlff`**: `msg_s, msg_b, mila_s, mila_b, biggest, smallest,
smallest_s, oskar, tip, debug`. Собственный формат: заголовок `18 00 00 00 "MiST land Font"`,
затем таблица глиф-метрик по 4×int. Имена ссылаются прямо из `interface/*.txt`.

## `kdr_maps/` — 173 МБ, 63 файла

* `Maps/` — **32 `.mllev`** (порт читает).
* `Models/` — **31 `.grid`**, и это **текстовый формат**:

```
Size:40 25
HexSize:1.000000
{(0.000000 0.000000 0.000000) (100 100 100 100 100 100) -1}
{(0.500000 0.866025 0.000000) (100 100 100 100 100 100) -1}
```

Гексагональная сетка: размер W×H, размер гекса, затем на каждый гекс — центр `(x y z)`,
**шесть стоимостей по рёбрам** (`0` = свободно, `100` = стена — не наоборот, как ошибочно писалось
здесь раньше; доказано дизассемблером `sub_55C3F0`/`sub_55AC80`, порог движения 80, отдельный порог
"гекс сплошной" при загрузке — 50, см. `crates/kdgame/src/logic/hex.rs`) и int-флаг (индекс
property-блока). `command.grid` = 40×25 = 1000 гексов / 77 КБ; `china_town.grid` — 496 КБ. Файл
хранит гексы X-major (`n = x*height + y`), не построчно.

Описания переходов и стартовых позиций живут не здесь, а в `Scripts/levels.txt` и
`Scripts/startlevel.txt`.

## `datavz/` — 770 МБ, базовый слой стока 1.64

Полное зеркало структуры: `Animations/` (1147 SKEL + 204 SKIN), `Pictures/` (1148 TGA),
`Sounds/` (1549 WAV + 14 OGG), `Textures/` + `Textures.sys/` (182 DDS), `Scripts/` (38 txt) и
`Compat/`.

Два интересных куска:

1. **`datavz/Scripts/Interface/` содержит экраны, которых в КДР нет:** `MultiplayerMenu.txt`,
   `ChatMenu.txt`, `NetListbox.txt`, `Console.txt`, `PanicScreen.txt`, `ShopMenu`, `BookSheet`,
   `QuestSheet`, `MapSheet`, `LoadMenu`/`SaveMenu`. В стоке 1.64 были мультиплеер и консоль.
2. **`datavz/Compat/{release.types, patch1beta.types}`** — плоский список идентификаторов
   скриптовой системы с путями по AST:
   ```
   q  nturns  inc_nturns:condition  inc_nturns  clear_nturns:condition:left  ...
   ```
   Похоже на зафиксированную **схему сериализации состояния скриптов для совместимости сейвов
   между патчами**.

## Звук

* `kdr_sounds/` (917 МБ): **2516 WAV + 22 OGG**, 29 категорий: `UNITS/` (реплики по типам юнитов),
  `quests/`, `script_scenes/`, `voices/`, `weapons/`, `explodes/`, `doors/`, `ambient/`, `city/`,
  `themes/` (музыка), `alarm/`, `horror/`.
* `kdr_sounds_new/` (197 МБ): **213 WAV**, только `Sounds/quests2/<имя>/` — новая озвучка квестов
  мода, на неё ссылается `locale.txt`.

## Текстуры

`kdr_textures/` (2.4 ГБ): **2349 `.tga` + 226 `.TGA` + 19 dds**, 26 тематических папок.
**45 `.shader`**: по одному на уровень (31) + `Shaders.sys/environment{,_new}/` (небеса, на которые
ссылается колонка `Longshot` в `levels.txt`). Порт читает. Ещё 117 `.old` — балласт.

## Видео

* `Video/` — **8 `.bik`, ~177 МБ**: `intro.bik`, `mist_logo.bik`, `pub_logo.bik`,
  `episode1..4.bik`, `add_final.bik`.
* `binks-kdr/` — **7 `.bik`, ~3.1 МБ**: `logo, sign, bink1..3, heartbeat0, rain` — короткие
  внутриигровые и UI-ролики (дождь как оверлей, пульс).

⚠️ Рядом с каждым `.bik` лежат `*.h264`, `*.ogg`, `*.fps` — **это не часть дистрибутива**, а
артефакты нашего же транскодинга из прошлых сессий (`tools/transcode_videos.sh`).

## Сохранения

**Ни одного примера сейва в дистрибутиве нет.** Нет папки `Saves`, нет `*.sav`. Экраны
`SaveLoad.txt` есть, `Compat/*.types` намекает на версионируемую схему. Формат придётся выводить из
`kdgame.exe` или из живого запуска под wine.

## Прочее в корне игры

`Data/*.pak` (8 запароленных ZIP) и рядом **`Data/password.txt`** — пароль шипнут открытым
текстом. `Mods/modmake.txt` + `Mods/vz_grenades/mod.pak` — штатная система модов-оверлеев.
`Launcher/{profile.lsf, images/, locale/, sounds/}`.

## Данные, которые порт не читает вообще

Порт сейчас читает: `.mllev`, `.shader`, TGA/DDS, `3DEffects.txt`, `system.cfg`, `camera.txt`,
`.seng`, `profile.lsf`, `levels.txt`, `startlevel.txt`, `MainMenu.txt` (частично).

| # | Что | Объём | Подсистема | Кусок |
|---|---|---|---|---|
| 1 | `.act` (ANTLR), 19 активных, ~2100 строк | небольшой по байтам | квесты, триггеры, катсцены, диалоги, счётчики, фазы, win/lose | **крупный**: парсер грамматики + интерпретатор ~30 действий и ~10 условий |
| 2 | `Logic/*.txt`, 18 TSV, ~1400 строк | 180 КБ | правила RPG целиком | **крупный**: парсер тривиален, за ним вся боевая математика |
| 3 | `.grid`, 31 файл | 8 МБ | гекс-сетка: перемещение, поиск пути, зона хода | **крупный**: формат уже разобран, читается за час, но тянет всю тактику |
| 4 | `species/*.txt`, 32 файла | 300 КБ | стейт-машина анимаций | **средний**, обязательное звено к 2400 клипам |
| 5 | `Spawn/*.txt` + `ai.txt`, 33 файла | 200 КБ | расстановка юнитов по фазам + роли ИИ | **средний** |
| 6 | `interface/*.txt`, 42 из 43 | 250 КБ | декларативный UI, 25+ экранов | **крупный** |
| 7 | `.mlf`/`.mlff` шрифты, 10 файлов | 1 МБ | битмап-шрифты MiST land | **малый формат, блокирующий весь UI** |
| 8 | `pol/locale*.txt` + `str_res.txt` + `random_phrases.txt` | 400 КБ | локализация и привязка реплик к WAV | **малый** технически, нужен вместе с `.act` |
| 9 | `.SKIN`/`.SKEL`, ~2400 клипов + ~610 скинов | 1.1 ГБ | скелетная анимация | **крупный**: скиннинг, блендинг, крепление оружия к костям |
| 10 | `Flags.txt` + `MapEpisode1..4` + `Pictures/Maps/` | 90 КБ + 60 TGA | стратегическая карта города | **средний** |
| 11 | портреты, иконки, журнал, баннеры (~900 TGA) | 200 МБ | контент под UI | **малый** (нулевой код сверх п. 6) |
| 12 | `Themes.txt` + `themes/*.ogg` | — | динамическая музыка | **малый** |
| 13 | `.bik`, 15 файлов | 180 МБ | заставки и UI-оверлеи | **средний**, `crates/video` начат |
| 14 | сейвы + `Compat/*.types` | — | сериализация мира и скриптов | **крупный и неизученный**, примеров нет |
| 15 | `Mods/*.pak` + `modmake.txt` | — | оверлей-система модов | **малый** |

## Странное и подозрительное

1. **35 из 53 `.act` закомментированы** — старая кампания Power of Law: Missions. Скриптовый слой
   КДР втрое меньше, чем выглядит; но эталон для проверки парсера легко взять мёртвый.
2. **Балласт `.old`**: 123 в pictures, 117 в textures, 145 в animations, плюс
   `Portraits/albert_talk__________________kdr.tga`. Проверить, не читает ли оригинал `*.old` как
   fallback.
3. **`Data/password.txt` шипнут рядом с паками** — «секретный» пароль лежал в открытую.
4. **Мультиплеер был в стоке 1.64** — влияет на то, какие ветки `kdgame.exe` считать мёртвыми.
5. **`suburbia_night.mllev` есть в `Maps/`, но строки в `levels.txt` нет** — либо включается только
   скриптом, либо мёртвый ассет.
6. **`*_temp` уровни** (`hall_temp`, `lift_temp`, `spaceport_temp`) имеют
   `Longshot = shaders.sys/environment/black` — технические переходники между эпизодами.
   Порт должен уметь их грузить, иначе кампания не пойдёт дальше первого эпизода.
7. **`traders.txt` транспонирован** относительно остальных Logic-таблиц — отдельный парсер.
8. **`people.txt` содержит `shot_bone` и `view_bone`** — точки трассировки выстрела и обзора берутся
   ИЗ ДАННЫХ, не из кода. Если баг прицела всплывёт, это первое место для проверки, и это объясняет,
   почему код `vis_mesh` идентичен стоку.
