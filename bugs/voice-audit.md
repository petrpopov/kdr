# Аудит голосовых фраз героев (2026-10-05)

Источники: `scratch/kdr_scripts_unpacked/Scripts/species/sounds.txt` (30 строк-событий),
`Data_unpacked/kdr_sounds/Sounds/UNITS/<Герой>/*.wav` (12 героев, 900 файлов),
таблица событий в образе `kdgame.exe` по адресу `0x683E68` (снята побайтно, 36 записей),
`sub_546540` (номер → ключ банка), порт `crates/kdgame/src`.

Схемы героев (колонки) совпадают с `sys_name` в `people.txt` один к одному: `player` (Хакер), `job`,
`moru`, `husky`, `jerom`, `anna`, `dinara`, `katrin`, `jenny`, `big_bob`, `mack_hero`, `tony`. Порт ищет
схему по `sys_name`, поэтому до звуков доходят все 12.

Процент или кубик после `=` порт бросает внутри `SoundBridge::play_body_cue` → `roll_cue`, приоритет
берётся из колонки `Priority`. Пути ниже даны относительно `crates/kdgame/src/`.

## Таблица событий

| Событие (sounds.txt) | Код шины / ключ банка | Пример файлов (Job / Хакер) | Героев с фразами | Отправитель в порте | Заметки |
|---|---|---|---|---|---|
| random sound | таймер, ключ 0 (`2d:`) | job/rs_01…rs_07 / hacker/rs_01, rs_02 | 12 | `level/scene/audio/voices.rs:46` `pump_scheme_chatter`, вызов `gpu_scene.rs:365` | **В РАБОТЕ у другого агента** (зацикливание у Хакера). После `=` стоит период в секундах (Хакер 600, остальные 300), это не процент. Запись `3d:` пуста у всех. |
| lazy | ключ 2 | — | 0 | `level/scene/audio/voices.rs` `play_lazy_voices`, вызов `gpu_scene.rs` после `gpu.render` | Подключено: реплика на переходе `Stay -> Lazy` рендер-инстанса (`SkinPass::take_lazy_entries`), только при нарисованном теле ({ПСК sub_448B40} бит 1). У героев строки нет, говорят NPC (охрана, мирные, торговцы). |
| walk / run | ключи 3/4 (termoscanner) | — | 0 | НЕ ПОДКЛЮЧЕНО | Ячейки пусты у всех схем. Движок вместо них ставит жёсткие записи «termoscanner». |
| hurt | ключ 5, позиционная | job/hurt_01…04 / hacker/hurt_01…03 | 12 | `level/scene/tactical/body_transforms.rs:147` | Играется только при смене клипа на `Action::Hurt` (хвост `sub_448B40`). 40%. |
| critical hurt | код 39 → ключ 6, позиционная | job/churt_* / hacker/churt_* | 12 | `level/scene/combat/hits.rs:379` | Только попадание в голову (зона 1). 100%. |
| lucky strike | код 38 → ключ 7 | job/ls_* / hacker/ls_* | 12 | `level/scene/combat/hits.rs:382` | Стреляющему, при попадании в голову врага (гейт враждебности в `death_strategies.rs:224`). У Хакера `ls_01` записан в ячейке дважды, так и в данных. |
| death | ключ 8, позиционная | job/death / hacker/death_* | 12 | `level/scene/world/death.rs:130` (`play_voice`) | Подключено напрямую, без наблюдателя: код события разведка не нашла (см. комментарий там же). |
| enemy sighted | ключ 9 | job/es_* / hacker/es_* | 12 | `level/scene/state/voices.rs:47` ← `death_strategies.rs:265` `vis_snd_player_notices` ← `tactical/vision.rs:142`, `tactical/movement.rs:663` | Срабатывает при первой встрече с врагом, если сумма опасности не выросла. 40%. |
| pretty girl | ключ 10 | job/pg_* / hacker/pg_* | 12 | `level/scene/audio/death_strategies.rs:287` ← `tactical/vision.rs:151` | «Публичный дом». Реагирует только на схемы `stripper` и `high_stripper` с точным совпадением. В people.txt есть `stripper2`, `stripper3`, `prostitute*`, на них молчит. Порт сравнивает `sys_name`, а оригинал сравнивает строку из `sub_52BD00(sub_5B23E0(..))`. Что это за строка (вид или sys_name), не проверено: возможное расхождение. |
| selection | код 41 (0x29) → ключ 11 | job/sel_* / hacker/sel_* | 12 | `level/scene/tactical/selection.rs:220`; зовут `tactical/click.rs:38`, `ui/hud_icons.rs:160,200`, `ui/screen_click.rs:285`, `input/events.rs:459` | 50%. |
| move command | код 40 → ключ 12 | job/mc_* / hacker/mc_* | 12 | `level/scene/tactical/click.rs:75` | Безусловно после приказа идти. |
| attack command | код 42 (0x2A) → ключ 13 | job/ac_* / hacker/ac_* | 12 | `level/scene/tactical/click.rs:302` | Если в руке граната, реплики нет (так и в оригинале). |
| critical miss | ключ 14 | job/cm_* / hacker/cm_* | 12 | `level/scene/audio/death_strategies.rs:402` ← `combat/shots.rs:768` | Третий подряд промах по той же цели. 70%. |
| under fire | ключ 15 | job/uf_* / hacker/uf_* | 12 | `level/scene/audio/death_strategies.rs:325` ← `combat/shots.rs:756` | Говорит цель выстрела. 10%. |
| treatment low/med/high | ключи 16/17/18 | job/tr_low_*, tr_med_*, tr_high_* / hacker/tr_* | 12 | `level/scene/state/voices.rs:51` (там же, где enemy sighted) | Несмотря на название, это не «лечение»: фраза звучит вместо enemy sighted, когда суммарная опасность видимых врагов выросла (пороги 30/80). Опасность считается только для стороны игрока. |
| teammate come/new/dismiss/leave | коды 0x2E/0x2F/0x2C/0x2D → ключи 19–22 | job/team_* / hacker/team_* | 12 | `level/scene/script_world.rs:850` (вступление), `:1501` (уход) → `audio/voices.rs:186` → `death_strategies.rs:198-206` | Последовательная очередь. |
| enemy died | ключ 23 (`sub_546540(18)`) | job/ed_01…05 / hacker/ed_01…04 | 12 | `level/scene/audio/death_strategies.rs:386` (ветка `3d:`) ← `world/death.rs:153` | Срабатывает только на собственное убийство, пока «стреляю». После убийства гранатой молчит (в коде это оговорено). |
| **enemy exploded** | ключ 24 (`sub_546540(19)`) | job/eex_01…05 / hacker/eex_01, 02 | 10 (нет у husky, mack_hero) | **НЕ ПОДКЛЮЧЕНО (ошибка перевода)** | См. раздел «Ошибка» ниже. Ветка «враг разорван на куски» в порте играет `enemy died 2d:`, а такой ячейки нет ни у одной схемы, поэтому всегда тишина. 80%. |
| open failed | код 48 (0x30) → ключ 26 | job/of_* / hacker/of_* | 12 | `level/scene/world/objects.rs:492` → `:381` | Любой отказ проверки использования. |
| open succeed | код 49 (0x31) → ключ 25 | job/os_01 / hacker/os_* | 12 | `level/scene/world/objects.rs:504` → `:381` | Только ключом или взломом. Порог 0 и «уже открыто» молчат. |
| car drive failed | код 51 (0x33) → ключ 27 | job/carfailed / hacker/carfailed | 12 | `level/scene/tactical/click.rs:369` | Шлётся пассажиру машины без водителя. |
| levelup | код 50 (0x32) → ключ 28 | job/levelup_* / hacker/levelup_01 | 12 | `level/scene/audio/cues.rs:19` (все начисления опыта) и `world/objects.rs:389` | |
| got rocket launcher | ключ 29 | job/rocket_* / hacker/rocket_* | 11 (нет у dinara) | `level/scene/audio/voices.rs:104` `check_weapon_voices` (каждый кадр, `gpu_scene.rs:367`) | Определяется по калибру 3.1. Один раз на тело. Только сторона игрока. |
| got autocannon | ключ 30 | job/autocannon_* / hacker/autocannon_01 | 9 (нет у moru, dinara, jenny) | то же | Калибр 1.1. |
| got shotgun | ключ 31 | job/shotgun_* / hacker/shotgun_01 | 10 (нет у dinara, jenny) | то же | Калибр 1.8. |
| got energy gun | ключ 32 | job/energy_01 / hacker/energy_01 | 10 (нет у dinara, jenny) | то же | Калибр 2.0. |
| using plasma grenade | код 52 (0x34) → ключ 33 | job/grenade_01 / hacker/grenade_01 | 10 (нет у anna, dinara) | `level/scene/combat/throw.rs:405` | Только предмет `plasma_bomb`. Это и есть «граната». Обычные гранаты своей фразы не имеют ни в данных, ни в движке. |
| saw termoplasma exlosion | ключ 34 | job/comment / hacker/comment | 10 (нет у moru, anna) | `level/scene/audio/death_strategies.rs:340` ← `combat/shots.rs:760`, `combat/throw.rs:651` | Эффект `hit_large_plasma_explosion` от собственного выстрела или броска. 90%. |
| no line of fire | код 19 → ключ 36 | job/nlof_* / hacker/nlof_* | 12 | `level/scene/combat/shots.rs:1090` | Только сторона игрока. 40%. |

«Смерть», «промах», «выстрел по мне», «граната», «публичный дом» и остальные категории, о которых
спрашивал владелец, есть в таблице выше. Все они подключены, кроме `enemy exploded`.

## Ошибка: `enemy exploded` не звучит никогда, ветка «разорван» молчит

`{ДИЗ/ПСК}` `sub_5832E0` вызывает `sub_547660(тело, 19)` для разорванной видимой враждебной жертвы и
`sub_547660(тело, 18)` для собственного убийства в стрельбе. `sub_546540` переводит **19 → ключ 24**
и **18 → ключ 23**. Побайтовый дамп `0x683E68` (сделан в этом аудите):

```
21 enemy died      2d: key 23 flat=1
22 enemy died      3d: key 23 flat=0
23 enemy exploded  2d: key 24 flat=1
24 enemy exploded  3d: key 24 flat=0
```

Получается, что ключ 24 — это `enemy exploded`, а не «enemy died 2d:». В порте
`death_strategies.rs:368-376` ветка «разорван» играет `EVENT_ENEMY_DIED` с подключом `2d:`. Доки
констант `ENEMY_DIED_2D`/`ENEMY_DIED_3D` (`logic/audio/sound/mod.rs:478-484`, «ключи 18/19 → записи
23/24») перепутали номер записи с ключом банка. Во всём `sounds.txt` нет ни одной ячейки `2d:` в
строках `enemy died` и `enemy exploded` (данные есть только в `3d:`), поэтому `cue_with_key` возвращает
`None`, и ветка всегда молчит. Константы `EVENT_ENEMY_EXPLODED` в порте нет вовсе. Сейчас без звука
остаются 10 героев × 2–5 файлов `eex_*`.

Исправление: в ветке «разорван» играть строку `enemy exploded`. Ключ 24 стоит на двух записях,
`2d:` (плоская) и `3d:` (позиционная). Какую из них выбирает `sub_445B40` при одном ключе на две
записи, не проверено. Данные есть только в `3d:`, поэтому на практике это позиционная `eex_*`.

## Файлы героев, не упомянутые ни в одном событии

Проверены все 900 `.wav` 12 героев против всех ссылок `sounds.txt`.

| Файл | Почему не звучит | Есть ли в скриптах `.act` |
|---|---|---|
| `Moru/tr_high_02.wav` | В ячейке `treatment high:` у moru записано `moru/tr_high_01, moru/tr_high_01`: опечатка в данных, файл не играет и в оригинале | нет |
| `Mack/carfailed_a.wav` | В ячейке указан `mack/carfailed_01` (файл есть), а `carfailed_a` — лишний дубль | нет |

Других непокрытых файлов нет. Обратная проверка тоже чистая: все файлы, на которые ссылаются ячейки
героев, на диске есть. Ни один скрипт `.act` в `scratch/kdr_scripts_unpacked` не обращается к файлам
каталогов героев напрямую. Сюжетная озвучка лежит в других местах.

## Неподключённое, по тому, как часто это слышит игрок

1. **enemy exploded** (10 героев). Ошибка перевода ключа, описана выше. Слышно часто: разрыв на куски
   от взрывчатки, ракет и тяжёлого оружия случается в каждом бою. Ветка «разорван» сейчас полностью
   немая.
2. **random sound**: в работе у другого агента (зацикливание у Хакера).
3. **enemy died после убийства гранатой**: порт молчит намеренно, потому что не установлено, держит
   ли активность броска флаг «стреляю» (`death_strategies.rs:356`). Слышно редко.
4. **pretty girl**: срабатывает только на `stripper`/`high_stripper`. Что именно сравнивает оригинал
   (`sub_52BD00`), стоит проверить. Если там вид, а не sys_name, у порта может быть другой набор целей.
5. `lazy`, `walk`, `run`: у героев фраз нет, игрок разницы не услышит.
