# Звания и престиж «Власти Закона» (ВЗ 1.64) — разбор и перенос в порт

Этап 9 `multi-game.md`. Код движка ВЗ (`polmis.exe`) и КДР (`kdgame.exe`) общий, разбор — по
корпусу `kdgame`. Пометки: [ДИЗ] дизассемблер, [ПСК] псевдокод Hex-Rays (гипотеза), [ДАН]
данные игры, [ВЫВ] вывод.

## Коротко

* «Звание» — число в первом слове блока характеристик A тела; имена — `scripts/ranks.txt`.
* «Очки престижа» — НЕ механизм движка, а счётчик кампании `rank` из `a_system.act` [ДАН]:
  квесты пишут `inc(rank)`, `add(rank,N)`, `dec(rank)`; при `rank>=10` на `pd_5floor`
  появляется офицер протокола, разговор с ним — `add_rank(player) & reset(rank)`.
* Звание открывает: покупку предметов с `min_rank` (торговля) и вербовку героев с `rank` в
  `people.txt`. Отдельного механизма «подкреплений по званию» не найдено [ВЫВ]: все строки
  корпуса со словом `rank` (`hero_rank`, `buy_rank`, `_norank`, `min_rank`, `no_rank`,
  `pol_add_rank`, `gqs_cannot_add_hero_no_rank`, `scripts/ranks.txt`, `add_rank`) разобраны
  ниже; «подкрепление» в данных — вербовка (`add_hero`), и её проверяет звание.
* Показ: `hero_rank` на листе персонажа (`InventoryScreen`) и в окне торговли (`TradeScreen`);
  строка ленты `pol_add_rank` при повышении.

## Данные: ВЗ против КДР [ДАН]

| | ВЗ (`Scripts/`, `Data/Scripts.pak`, `PoLmis/Scripts.pak`) | КДР ремастер (2.04/2.05) |
|---|---|---|
| `scripts/ranks.txt` | 11 строк, 0..10: «отсутствует», «не известно», «рядовой» … «майор»; три копии одинаковы | 11 строк 0..10, **все имена пусты** |
| `people.txt` `rank` | у 60+ строк не ноль; `player` = 4 («сержант»), полиция 2–6 | 0 у всех 166 |
| `min_rank` (weapons/armors/equipment/grenades) | 2–9 у большинства | 0 везде |
| `hero_rank` в `InventoryScreen.txt`/`TradeScreen.txt` | прямоугольник `431,297,579,314` | `0,0,0,0` (виджет не виден) |
| `str_res`: `pol_add_rank`, `no_rank`, `ts_tip_rank`, `gqs_cannot_add_hero_no_rank` | есть | есть |
| счётчик `rank`, `add_rank(player)` в `.act` | `a_system.act`, `ann.act`, квесты | те же триггеры (`a_system.act:140`, `ann.act:92`) |

Вывод [ВЫВ]: на данных КДР механика работает тем же кодом, но ничего не открывает и не
показывается — кроме строки ленты «Получил(а) новое звание!» при `add_rank`, которую оригинал
печатает и на КДР (ключ `pol_add_rank` в `str_res.txt` КДР есть). Порт раньше этой строки не
печатал: это единственное видимое изменение на КДР, и оно приближает порт к оригиналу.

## Код оригинала

### Таблица званий

* `sub_5842D0` — ленивый синглтон (`dword_711018`, флаг `dword_711024`), строится
  `sub_583EE0` [ПСК].
* `sub_583EE0` — читатель: строка `"scripts/ranks.txt"` `{ДАН 0x694AF8}`; столбцы `sys_name` и
  `loc_name` ищутся по имени (`sub_5CC950`); `sys_name` → `sub_4060B0`
  (= `boost::lexical_cast<int>`, нечисло бросает `bad_lexical_cast`); вектор строк растёт до
  `номер + 1` (`sub_40A6C0`, дыры пустые), `[номер] = loc_name` [ПСК].

### Где лежит звание тела

* `sub_5166A0`: `return **(this + 19)` — первое слово блока A (`+76` контекста человека,
  он же `sub_516680`) [ПСК].
* Конструктор блока A `sub_511DF0` [ДИЗ]:
  * `0x511E0F mov eax,[edi+0x2C]; 0x511E12 mov [esi],eax` — колонка `rank` строки `people.txt`
    (`HumanInfo+0x2C`);
  * у героя с записью: `0x511EA6 mov eax,[edx+0x44]; 0x511EA9 mov [esi],eax` — звание из записи.
* Запись героя `sub_57C640` [ПСК]: `+68 = sub_5166A0(тело)`. Сериализатор `sub_57B220` пишет
  слово `+84` узла карты (= `+68` записи) последним (у порта в разборе MSAV это `word84`).

### Повышение — `add_rank`

* Глагол `add_rank` (токен 238, `ADDRANK_ACT` 33), класс `PoL::AddRankAct`, тело `sub_630C60`
  [ДИЗ]: `sub_5C6A50(+12)` (тело по имени) → слот `+0x14` сущности (контекст человека; нет —
  ничего) → `sub_538050` → `sub_514510`; `0x630C97 mov byte [esi+9],1` — акт мгновенный.
* `sub_514510` [ДИЗ]:
  ```text
  0x514540  mov eax,[ebx+0x4c] ; mov edi,[eax]        ; старое звание
  0x514545  call 0x5842d0                              ; таблица
  0x51454a  mov edx,[eax+4] ; sub edx,[eax]            ; байты вектора
  0x514552  mov eax,0x2aaaaaab ; imul edx ; sar edx,1 ; ... ; dec eax ; add edx,eax
                                                       ; edx = строк - 1
  0x514565  inc ecx                                    ; звание + 1
  0x514566  cmp edx,ecx
  0x51457a  cmovge eax,ecx                             ; min(звание+1, строк-1)
  0x514585  mov [esi],eax
  0x51458a  cmp edi,[eax] ; je 0x51467a                ; не изменилось -- выход
  0x514597  push 0x35 ; ... call 0x50f660              ; событие 53 по шине тела
  0x5145af  push 0x690894                              ; "pol_add_rank"
  0x5145d9  call 0x5230e0                              ; текст str_res
  0x5145f1  mov ecx,[ebx+0x114] ; mov ecx,[ecx+0xc] ; add ecx,0x10   ; отображаемое имя
  0x514603  call 0x511180                              ; %s
  0x514620  call 0x56e350                              ; строка в ленту
  ```
* Событие 53 слушает форма инвентаря `sub_58A140` (подписка `sub_514900(…, 53)`) — перерисовка.

### Показ

* Лист персонажа: `sub_58AD60` кладёт в снимок `*sub_5842D0() + 12 * *sub_516680(тело)` (без
  проверки границ), `sub_46D580` пишет его в виджет `hero_rank` [ПСК].
* Торговля: `sub_587CC0`/`sub_587FB0` → `sub_48A330(экран, 3, имя_звания)`; `sub_48A330`
  переключает индекс `0 hero_name / 1 hero_money / 2 sale_cost / 3 hero_rank` [ПСК]. Звание —
  героя, чьи вещи показаны, а не игрока.
* `buy_rank` (`sub_489950`) только очищается при пустом товаре; виджета нет ни в ВЗ, ни в КДР
  [ДАН] — не переносилось.
* Иконка `_norank` (`sub_484960`, белая заливка) строится для товара (`CommodityItem`), но кто
  выбирает этот вариант — не найдено (запись индекса `+0x54` идёт через общий сеттер с десятью
  вызывающими). Остаётся открытым, как и было записано в `logic/gear/slot_view.rs`.

### Что звание открывает (было в порте до этапа)

* Торговля: `sub_5882C0` — `thing.min_rank <= rank` тела с именем `player`; отказ — `no_rank`
  (`sub_5888C0`) — `logic/gear/trade/mod.rs` (`rank_allows`), `level/scene/ui/trade.rs`.
* Вербовка: `sub_5C6800` — звание игрока ниже звания кандидата → `gqs_cannot_add_hero_no_rank` —
  `level/scene/bodies/squad.rs` (`rank_refusal`).

### Престиж (скрипт, не движок) [ДАН]

`a_system.act` ВЗ:
```
counter rank;
trigger protocol_officer_spawn = rank>=10 & (context (pd_5floor) | context(pd_5floor_aft)) : spawnz(protocol_officer)&say(protocol_officer,protocol_officer_award_b).
trigger new_rank = rank>=10 & on_talk(protocol_officer) : add_rank(player) & reset (rank) & say(protocol_officer,protocol_officer_award_a).
trigger trust_rank_inc = state_temp>2:inc(rank)&reset(state_temp).
```
Писатели счётчика — награды квестов (`beyker.act`, `law.act`, `lower.act`, `betrayers.act`,
`mayor_house.act`, …), в том числе отрицательные (`add(rank,-3)`). В интерфейсе ВЗ счётчик не
показывается (виджета нет ни в одной форме). Скриптовый движок порта ведёт его как любой
счётчик; сохраняется вместе с кампанией.

## Порт

| что | где |
|---|---|
| таблица званий, `promote`, строка ленты | `crates/kdgame/src/logic/units/ranks.rs` |
| глагол `add_rank` | `logic/pol/act_entity.rs` → `ScriptWorld::add_rank` (`logic/pol/world.rs`) → `GameScene::promote_rank` (`level/scene/bodies/ranks.rs`) |
| таблица на сцене (лениво, как синглтон) | `LevelData::ranks` (`level/scene/state/level_data.rs`) |
| `hero_rank` на листе персонажа и в торговле | `level/scene/ui/screens.rs` |
| звание в записи героя | `logic/units/hero_records.rs` (`HeroRecord::rank`, `serde(default)` — старые сейвы читаются) |
| звание из сейва оригинала (MSAV) | `level/scene/load/population/msav_import.rs` (`A[0]` тела, `word84` записи) |
| сейв порта | звание — поле `PopulationPlacement::rank` куска `entities`; отдельного куска не нужно |

Отступления [ВЫВ ПОРТА]:
* имя звания за пределами таблицы — пустая строка (оригинал читал бы чужую память);
* отрицательный `sys_name` в `ranks.txt` — ошибка разбора таблицы (оригинал писал бы мимо);
* нет файла `ranks.txt` (данные доремастера) — `add_rank` ничего не делает;
* событие 53 не шлётся: экраны порта перечитывают звание каждый кадр.

## Проверки

* `cargo test -p kdgame --lib logic::units::ranks` — таблица, предел, строка ленты.
* `cargo test -p kdgame --features scene --lib level::scene::tests::ranks` — на ВЗ (`KDR_STOCK_DIR`,
  пропуск без каталога): `add_rank` из скрипта на `pd_5floor`, лента, лист и торговля, сейв;
  предел таблицы; запись героя; на КДР — звание растёт, показ пуст.
* Прогонщик: `KDR_GAME_DIR=/Volumes/T7/Games/PowerOfLawMissions target/debug/kdr-harness run
  crates/harness/scenarios/vz_ranks.kdr` — новая игра через меню → `pd_5floor`, «Звание:
  сержант» → «ст. сержант» → престиж 10 → офицер протокола → «мл. лейтенант».

## Открытое

* Кто выбирает иконку `_norank` у товара (см. выше).
* В прогоне на `pd_5floor` офицер протокола стоит на гексе, до которого игрок из стартовой
  комнаты не доходит («Вне пределов досягаемости»); в сценарии игрок ставится рядом. Проверить на
  оригинале, открыт ли путь в зал совещаний.
