# M8 БЛОК 3 — инвентарь как движок слотов + drag&drop (recon)

Автор: recon-сабагент, 2026-08-10. Только чтение корпуса + шипнутых данных, кода не писал.
Метод: `docs/06-spec-driven-porting.md`, шпаргалка `docs/RECON-CHEATSHEET.md`.

---

## 1. Итог одним абзацем

Блок 3 **не «надеть UI на существующую модель» и не «написать модель с нуля» — ровно посередине**.
Модель ХРАНЕНИЯ (плоский вектор слотов, разрезанный на группы 0..8, `sub_520630`/`sub_516F50`/
`sub_51F670`) в порте уже есть целиком — `logic::death::{Inventory, Group, GROUP_STARTS}`, и
`InventorySlots.txt` ложится на неё **один-в-один**. Чего в порте нет вообще: (а) сетка ячеек
`SlotsEngine` — 10×10-пиксельная решётка занятости с многоклеточными предметами; (б) шесть
стратегий приёма + пять декораторов; (в) главный предикат приёма `sub_527F80` с восемью кодами
отказа и MP-ценой подбора; (г) правило слипания стопок. Всё перечисленное разобрано в этом отчёте
до формул с адресами и подтверждено дизассемблером там, где есть арифметика. **UNRESOLVED осталось
одно: точный смысл битов типа предмета 32 / 256 / 512 / 1024** (биты 1, 2, 4, 8, 16, 64 доказаны).
Отдельно: **опровергнуты три записи проекта** — «восемь стратегий» (их шесть + пять декораторов),
«экран 640×480» (у InventoryScreen/TradeScreen — 800×600) и «таблица типов предметов не
восстановлена» (`docs/…/death.rs:143`) — она восстановлена наполовину прямо здесь.

---

## 2. Классы и слоты

### 2.1. `SlotsEngine`, `SESlot`, `SEItem`, `SEController`, `SlotEnv`, `SlotStrategy` — это ИНТЕРФЕЙСЫ

Все шесть в RTTI имеют vtable c одним не-`_purecall` слотом (деструктор) — чистые абстракции:

| класс | vtable | слотов | тело |
|---|---|--:|---|
| `SlotsEngine` | `0x688C3C` | 1 | `sub_4840D0` — только dtor |
| `SESlot` | `0x688B8C` | 1 | `sub_483FF0` |
| `SESlot::Iterator` | `0x694CB8` | 1 | `sub_587410` |
| `SEItem` | `0x688AE4` | 1 | `sub_483F30` |
| `SEController` | `0x6978A4` | 5 | 1 dtor + 4 `_purecall` |
| `SlotEnv` | `0x697928` | 10 | 1 dtor + 9 `_purecall` |
| `SlotStrategy` | `0x6978BC` | 8 | dtor + 6 `_purecall` + слот 6 = `sub_43D2D0` (`return 0`) |

Единственная реализация `SEController` **и** `SlotEnv` — `DragDropManager` (`_HIERARCHY.md:597,612`).

### 2.2. `SESlotView` / `SEItemView` — это на 95 % класс `Widget`

⚠️ **Первое, что надо знать перед реализацией.** «3440 байт, 39 слотов» у `SESlotView` — артефакт
`recon_classes.py`: он вклеивает тела ВСЕХ слотов, включая унаследованные. Диff трёх vtable
(`vtables.tsv`, слоты 0..38) даёт настоящую картину:

| слот | `Widget` `0x688CE4` | `SESlotView` `0x688B94` | `SEItemView` `0x688AEC` |
|--:|---|---|---|
| 0 | `sub_4BA5A0` | **`sub_484020`** | **`sub_483F60`** |
| 11 (`type()`) | `sub_461740` → `"widget"` | `sub_461740` | **`sub_4869C0`** |
| 13 | `sub_4BB260` | `sub_4BB260` | **`sub_485940`** |
| 24 | `sub_4BAC20` | `sub_4BAC20` | **`sub_4855E0`** |
| 33 | `sub_4DC160` (`return 1`) | **`sub_485990`** | `sub_4DC160` |
| 37 | `sub_630B80` (`return 1`) | **`sub_486870`** | **`sub_486800`** |

Все остальные 33 слота — байт-в-байт `Widget`. ⇒ **порт этих двух классов = порт `Widget` + 4–5
методов**, а не 3440 строк. Слот 33 у `SESlotView` — обработчик «курсор с перетаскиваемым
предметом над слотом» (см. §4.4), слот 37 — «курсор ушёл / кадр закончился».

### 2.3. `DragDropManager` — почему ТРИ vtable

Множественное наследование от трёх баз, вторичные vtable адресуют смещения `+4` и `+8`:

| vtable | база | доказательство |
|---|---|---|
| `0x697954` | `SEController` (primary) | `sub_5B04B0` — обычный dtor |
| `0x697980` | `SlotEnv` (`this+4`) | слот 0 = `sub_5B0497` = `return sub_5B04B0(this-4, a2)` |
| `0x697998` | `EntityObserver` = `Observer<BaseEntity*,int,void*>` (`this+8`) | слот 0 = `sub_5B049F` = `sub_5B04B0(this-8, a2)` |

Adjustor-thunk’и `-4` / `-8` — это и есть ответ на вопрос «почему три». Никакой третьей роли нет.
Такой же приём у `HandsSlotStrategy`: `0x697AD8` (primary) + `0x697B04` — вторичная vtable
`EntityObserver` по смещению `+20` (ctor `sub_5B02E0` пишет её в `*(this+5)`).

Слоты самого `DragDropManager` (primary, 10 штук):

| слот | адрес | что делает |
|--:|---|---|
| 0 | `sub_5B04B0` | dtor |
| 1 | `sub_5B23E0` | `return *(this+12)` — текущий владелец/персонаж |
| 2 | `sub_5B23F0` | `*(this+16) ? : *(this+12)` — «второй» владелец (торговец) |
| 3 | `sub_4FB390` | `return *(this+20)` — перетаскиваемый сейчас `SEItemView` |
| 4 | `sub_516340` | `return *(this+28)` |
| 5 | `sub_5B2E70` | имя предмета под курсором → tooltip |
| 6 | `sub_5B0E00` | «отпустили над сценой» — если `SlotEnv::CanDrop` разрешил, разослать всем стратегиям с `SlotId()==6` (земля) |
| 7 | `sub_5B0D90` | создать `SEItemView` для предмета (иконка + флаги) |
| 8 | `sub_5B2CA0` | **флаги отрисовки иконки**: `bit4` = требования не выполнены (`!sub_52D0B0`), `bit2` = предмет совместим с тем, что в руках (`sub_52D030`) → `sub_486360(view, flags)` |
| 9 | `sub_5B2400` | `strategies[item->slotIndex]->SlotId()` — в каком слоте лежит предмет; `slotIndex == -1` → 0 |

Вторичные (`SlotEnv`, `this+4`): слот 1 `sub_5B2740` (начать перетаскивание), слот 2 `sub_5B26D0`
(`strategies[view->+80]->slot5` — вынуть), слот 3 `sub_5B26F0` (`…->slot7` — положить), слот 4
`sub_5B2720`. Реестр стратегий — вектор в `DragDropManager+32..36`, индексируемый **номером строки**
`InventorySlots.txt`; заполняется `sub_5B2690(row, strategy)`.

### 2.4. Стратегий ШЕСТЬ, а не восемь. Декораторов пять (один роадмап не знает)

| # | класс | vtable | слотов | размер объекта |
|--:|---|---|--:|--:|
| 1 | `DragDropManagerDetails::HumanSlotStrategy` | `0x697A80` | 10 | `0x14` |
| 2 | `DragDropManagerDetails::BodySlotStrategy` | `0x697B10` | 10 | `0x14` |
| 3 | `DragDropManagerDetails::ImplantSlotStrategy` | `0x697AAC` | 10 | `0x14` |
| 4 | `DragDropManagerDetails::HandsSlotStrategy` | `0x697AD8` + `0x697B04` | 12 | `0x18` |
| 5 | `DragDropManagerDetails::GroundSlotStrategy` | `0x6979EC` | 9 | `0x10` |
| 6 | `DragDropManagerDetails::MarketSlotStrategy` | `0x697B3C` | 9 | `0x10` |

Декораторы (тоже наследники `SlotStrategy`, 8 слотов, оборачивают чужую стратегию в `+4`):

| класс | vtable | назначение |
|---|---|---|
| `SlotDecorator` | `0x6978E0` | базовый прозрачный форвардер (ctor `sub_5B0310`) |
| `DragDropManagerDetails::UsualSoundDecorator` | `0x6979A4` | два звука: `+8` при взятии, `+12` при укладке |
| `DragDropManagerDetails::GroundSoundDecorator` | `0x6979C8` | один звук `+8`, объект 12 байт |
| `MarketSlotDecorator` | `0x694CF4` | торговля: подменяет слоты 0,2,3,4,5,7 (`sub_587440`/`nullsub_1`/`sub_587780`/`sub_587F70`/`sub_587710`/`sub_587730`) — цена, деньги, `ShopFormImp` |
| **`UnloadingDecorator`** | `0x697904` | **в роадмапе НЕТ.** Отличается от `SlotDecorator` ровно одним слотом — 3 (`sub_5B23C0` вместо `sub_5B23B0`). Оборачивает `HandsSlotStrategy`; ctor `sub_5B0330`. Связан с кнопкой `unload` в `TradeScreen.txt` (разрядить оружие). |

`HumanSlotStrategy` / `BodySlotStrategy` / `ImplantSlotStrategy` / `HandsSlotStrategy` объявлены
наследниками общего `DragDropManagerDetails::CommonSlotStrategy` (заголовок класс-файла) и делят
слоты 2, 3, 4, 6, 8 буквально по адресам.

### 2.5. Семантика восьми (+2) слотов `SlotStrategy` — сводная таблица

| слот | Human | Body | Implant | Hands | Ground | Market | что делает |
|--:|---|---|---|---|---|---|---|
| 0 | `5B04E0` | `5B04E0` | `5B04E0` | `5B0510` | `5B04E0` | `5B04E0` | dtor |
| 1 | `5B23E0` | `5B23E0` | `5B23E0` | `5B23E0` | `5B23E0` | `5B23E0` | `SlotId()` = `*(this+12)` |
| 2 | `5B0870` | ← | ← | `5B0930` | ← | ← | `Clear()` — снять все `SESlot`, очистить сетку |
| 3 | `5B2190` | ← | ← | `5B2140` | `5B1FA0` | `5B1F80` | `Fill(engine, ddm)` — заполнить вид из группы хранилища |
| 4 | `5B2580` | ← | ← | ← | `5B2540` | `5B2600` | `Highlight(mode, item)` — подсветка «можно/нельзя» |
| 5 | `5B0FB0` | `5B0FB0` | `5B1020` | `5B0FB0` | `5B0EF0` | `5B1050` | `Take(view)` — вынуть предмет из слота |
| 6 | `5B1640` | ← | ← | ← | **`43D2D0` → 0** | **`43D2D0` → 0** | `AutoPlace()` — быстрый перенос; земля/рынок его не умеют |
| 7 | `5B1530` | `5B1100` | `5B16E0` | `5B1300` | `5B1190` | `5B17A0` | **`Drop(view, cell)`** — главный обработчик |
| 8 | `5B2B50` | ← | ← | ← | `5B2AD0` | `5B2A80` | `Consume(view)` — уничтожить/зачислить (деньги) |
| 9 | `5B0720` | **`5B06C0`** | `5B0720` | `5B0720` | — | — | **`CanAccept(fromGround, item, silent)`** — предикат приёма |

⚠️ У `GroundSlotStrategy` и `MarketSlotStrategy` слота 9 **нет вовсе** — земля и прилавок не
проверяют ничего: положить туда можно что угодно.

### 2.6. Фабрика стратегий `sub_5B0980(id)` — точная таблица привязок

Одна функция, девять веток, вся привязка «слот экрана → стратегия → группа хранилища → звуки».
Поля объекта стратегии: `+12` = `SlotId`, `+16` = **код группы хранилища** (`logic::death::Group`).

| id | стратегия | `+12` | `+16` (Group) | декоратор | звук взять / положить |
|--:|---|--:|--:|---|---|
| 1 | `HumanSlotStrategy` | 1 | 1 `Head` | `UsualSound` | 0 `drag_from_head` / 1 `drop_to_head` |
| 2 | `BodySlotStrategy` | **8** ⚠ | 2 `Body` | `UsualSound` | 2 `drag_from_body` / 3 `drop_to_body` |
| 3 | `HandsSlotStrategy` (ctor `sub_5B02E0`) | 3 | 3 `Hands` | `UsualSound` | 4 `drag_from_hands` / 5 `drop_to_hands` |
| 4 | `HumanSlotStrategy` | 4 | 4 `KneeLeft` | `UsualSound` | 6 `drag_from_knees` / 7 `drop_to_knees` |
| 5 | `HumanSlotStrategy` | 5 | 5 `KneeRight` | `UsualSound` | 6 / 7 |
| 6 | `GroundSlotStrategy` | 6 | — | `GroundSound` (одно поле = 0) | 10 `drag_from_ground` / 11 `drop_to_ground` |
| 7 | `MarketSlotStrategy` | 7 | — | `UsualSound` | 12 `drag_from_market` / 13 `drop_to_market` |
| 8 | `ImplantSlotStrategy` | **8** | 6 `Implants` | `UsualSound` | 14 `drag_from_implants` / 15 `drop_to_implants` |
| 9 | `HumanSlotStrategy` | 9 | 7 `Backpack` | `UsualSound` | 16 `drag_from_backpack` / 17 `drop_to_backpack` |

⚠ **`BodySlotStrategy` получает `SlotId = 8`, а не 2 — это в образе, а не глюк Hex-Rays.**
Дизассемблер `0x5B09DF`: `mov dword ptr [eax+0xC], 8` / `mov dword ptr [eax+0x10], 2`. Похоже на
copy-paste из ветки 8 в исходнике оригинала. Совпадающий `SlotId` у брони и имплантов означает,
что `DragDropManager` слот 9 (`sub_5B2400`) для предмета из брони вернёт «8». **Порт обязан
воспроизвести это значение, а не «исправить»**, иначе разойдётся `CanAccept`’s первый аргумент.

Имена звуков — статическая таблица `sub_67C780` (18 записей, шаг 20 байт от `0x705DB8`); пары
подтверждены обратным ходом: `sub_5B1DB0` строит рюкзак и ставит `(16, 17)`, что даёт
`drag_from_backpack = 16`. Плюс запись 18 = `unsuitable_parameter`.

### 2.7. Кто зовёт фабрику — полная разводка обоих экранов

`sub_5B2690(row, strategy)` кладёт стратегию в вектор `DragDropManager+32` по индексу **строки
данных** таблицы слотов (0-based, заголовок не считается).

`InventoryFormImp3::ctor` = **`sub_5892F0`**, таблица `InventorySlots.txt`:

| строка | имя | ← `sub_5B0980(id)` |
|--:|---|---|
| 0 | `S_GROUND` | 6 |
| 1 | `S_BACKPACK` | 9 |
| 2 | `S_KNEE_LEFT` | 4 |
| 3 | `S_KNEE_RIGHT` | 5 |
| 4 | `S_HANDS` | 3, обёрнут `UnloadingDecorator` (`sub_5B0330`) |
| 5 | `S_BODY` | 2 |
| 6 | `S_IMPLANT` | 8 |
| 7 | `S_HEAD` | 1 |

`ShopFormImp::ctor` = **`sub_586EA0`**, таблица `TradeSlots.txt` (всё сдвинуто на +1, строка 0 —
прилавок):

| строка | имя | ← |
|--:|---|---|
| 0 | `S_TRADE` | 7, обёрнут `MarketSlotDecorator` (`sub_5B0310`-подобный ctor, поле `+16 = 0`) |
| 1 | `S_GROUND` | 6 |
| 2 | `S_BACKPACK` | 9 |
| 3 | `S_KNEE_LEFT` | 4 |
| 4 | `S_KNEE_RIGHT` | 5 |
| 5 | `S_HANDS` | 3 + `UnloadingDecorator` |
| 6 | `S_BODY` | 2 |
| 7 | `S_IMPLANT` | 8 |
| 8 | `S_HEAD` | 1 |

`ShopFormImp` дополнительно создаёт пять `anonymous namespace::UsualSheet` — **вкладки-фильтры
прилавка** по маске типа предмета: `(mask 1, tab 0)`, `(2, 1)`, `(2024, 2)`, `(4, 3)`, `(16, 4)`.
`2024 = 8|32|64|128|256|512|1024` — «всё остальное».

---

## 3. Данные

### 3.1. `Scripts/interface/InventorySlots.txt` и `TradeSlots.txt` — 16 колонок, не 25

Заголовок обоих файлов (первая колонка озаглавлена по-русски, CP1251):

```
<имя слота>  x  y  width  height  one_item  left_align  unlimited
selected_image  si_x  si_y  expansion_mode  always_busy  region0  region2  region3
```

Разбор — `sub_484E50(engine, row)`, где реально читается строка `row + 1` глобальной таблицы
`dword_7111F0`, загруженной один раз в `sub_5B1DB0`. Колонка → действие:

| кол. | имя | что делает в `sub_484E50` |
|--:|---|---|
| 1..4 | `x y width height` | `sub_4860E0(x, y, w, h)` — **x, y в ПИКСЕЛЯХ, width/height в ЯЧЕЙКАХ**; регион виджета = `(x, y, x+10*w, y+10*h)`; сетка `w × h` ячеек инициализируется нулями |
| 5 | `one_item` | `!= 0` → `engine[11] = 1` (режим «ровно один предмет») |
| 6 | `left_align` | `engine[12] = (atoi == 0)` — **ИНВЕРСИЯ**: поле истинно, когда в файле `0` |
| 7 | `unlimited` | `!= 0` → `engine[11] = 2` (режим «бесконечный», переопределяет 5) |
| 8..10 | `selected_image si_x si_y` | `sub_486240(img, si_x, si_y)` — картинка подсветки, регион = `(si_x, si_y, si_x+imgW, si_y+imgH)` |
| 11 | `expansion_mode` | `"to_right"` → `engine[10] = 0`; `"to_down"` → `engine[10] = 1`; пусто — поле не трогается |
| 12 | `always_busy` | **это СЧЁТЧИК**, а не флаг: сколько дальше идёт прямоугольников |
| 13.. | `region0 region2 region3` | каждый `sscanf("%d,%d,%d,%d")` → `sub_486080(x0, y0, x1, y1, 2)` — залить ячейки `[x0,x1) × [y0,y1)` значением **2 = навсегда занято** |

Шипнутые значения (обе таблицы, кроме первой строки `TradeSlots.txt`, идентичны):

| слот | x | y | w×h (ячеек) | пикселей | one_item | left_align | unlimited | expansion | always_busy |
|---|--:|--:|---|---|--:|--:|--:|---|---|
| `S_TRADE` (только Trade) | 111 | 245 | 22×14 | 220×140 | 0 | 1 | 1 | `to_down` | 0 |
| `S_GROUND` | 410 | 430 | 27×13 | 270×130 | 0 | 1 | 1 | `to_right` | 0 |
| `S_BACKPACK` | 420 | 309 | 29×10 | 290×100 | 0 | **0** | 0 | — | 1 → `0,0,21,6` |
| `S_KNEE_LEFT` | 430 | 265 | 4×4 | 40×40 | 0 | 1 | 0 | — | 0 |
| `S_KNEE_RIGHT` | 500 | 265 | 4×4 | 40×40 | 0 | 1 | 0 | — | 0 |
| `S_HANDS` | 430 | 220 | 16×4 | 160×40 | **1** | 1 | 0 | — | 0 |
| `S_BODY` | 450 | 122 | 6×7 | 60×70 | **1** | 1 | 0 | — | 0 |
| `S_IMPLANT` | 405 | 120 | 2×16 | 20×160 | 0 | 1 | 0 | — | 0 |
| `S_HEAD` | 462 | 91 | 4×3 | 40×30 | **1** | 1 | 0 | — | 0 |

Проверка сходимости: `S_GROUND` доходит до `(680, 560)`, `S_BACKPACK` — до `(710, 409)`. Всё
влезает в **800×600** и НЕ влезло бы в 640×480 → размер ячейки 10 подтверждён данными, а не только
кодом. У рюкзака прямоугольник `0,0,21,6` навсегда занят: свободна Г-образная зона
`8×6 + 29×4 = 164` ячейки из 290.

### 3.2. `InventoryScreen.txt` / `TradeScreen.txt`

25 и 34 колонки соответственно; строка 1 (пустое `name`) — сам экран:
`region = 0,0,800,600`, `image = pictures/interface/InventoryScreen/inventory.tga` (для торговли —
`trade.tga`). Строк: 67 и 32.

### 3.3. `Scripts/pol/unit_inv.txt`

`pick_up_mps_per_kg` в шипнутом файле **отсутствует** ⇒ остаётся дефолт образа `1.0f`
(`0x703F1C`, читано из PE). `max_weight_factor = 2.5` в файле есть и в порте уже разобран
(`logic::unit_inv`) — но **к приёму предмета в слот он не относится вообще** (см. §4.1).

---

## 4. Формулы и константы

### 4.1. Главный предикат приёма — `sub_527F80` (сердце блока 3)

```c
bool CanTake(int a1 /*0 = предмет лежит на ЗЕМЛЕ*/, Person* who, Thing* item,
             int group /*код группы 1..7*/, int* reason_out, char extra /*+2 MP*/)
```

Порядок проверок (каждая — с кодом отказа):

1. `sub_52D0E0(item, group) == 0` → **reason 3** (`aui_unsuitable_pack`) — тип не подходит слоту.
2. Если `group != 2`: `mp = who->storage->stats->mp` (`sub_538050` → `sub_516680` → `sub_5B23E0`,
   поля `+24`, `+76`, `+12`), `cost = sub_5275C0(a1, item, group, extra)`.
   `if (mp < cost && sub_5C3800() == 0)` → **reason 6** (`aui_no_movepnts`).
   `sub_5C3800() == 0` = «идёт бой» (запись корпуса `0x5C3800`) ⇒ **вне боя MP не проверяются**,
   ровно как уже записано в `KNOWN_DIVERGENCES.md:3040` про движение.
3. Если `sub_52E620(item, group)` (то есть это НАДЕВАЕМЫЙ слот: 1, 2, 3, 6):
   * `sub_52CC90` (интеллект) `== 0` → **reason 4** (`aui_no_wisdom`);
   * `sub_52CC20` (сила) `== 0` → **reason 5** (`aui_no_strength`).
   Для слотов-контейнеров (4, 5, 7 и всё, что `sub_52E620` не знает) обе проверки **пропускаются**.
4. Скафандр: `group == 2 && kind(item) == 16 && sub_53BC40(info) && !sub_514BA0(who)`
   → **reason 1** (`aui_can_not_use_scuba`).
5. Иначе **reason 0**, `return 1`.

Коды отказа → ключи `str_res` (`sub_52BD10`, тот же файл, что уже читает `logic::str_res`):

| код | ключ |
|--:|---|
| 1 | `aui_can_not_use_scuba` |
| 2 | `aiu_pack_is_full` (опечатка авторов — `aiu`, не `aui`) |
| 3 | `aui_unsuitable_pack` |
| 4 | `aui_no_wisdom` |
| 5 | `aui_no_strength` |
| 6 | `aui_no_movepnts` |
| 7 | `aui_cannon_spacesuit` |
| 8 | `aui_spacesuit_cannon` |

`sub_5B27D0(reason)` показывает сообщение: звук `str_res[18]`, а для кодов 7 и 8 — `str_res[19]`.
`BodySlotStrategy::CanAccept` (`sub_5B06C0`) **глотает коды 7 и 8** — возвращает «можно» вместо
отказа; остальные стратегии (`sub_5B0720`) — нет. Коды 2, 7, 8 сам `sub_527F80` не выдаёт;
их источник не найден (см. §6).

### 4.2. MP-цена — `sub_5275C0`. ⭐ КАНДИДАТ В ЗОЛОТУЮ ТАБЛИЦУ

Подтверждено дизассемблером `0x5275C0..0x527676`:

```
cost = 0
if group == 2 && kind == 16   : cost = sub_537B50(info)   // надеть броню
if group == 3 && kind == 1024 : cost = sub_4714C0(info)   // взять «оружие 1024» в руки
if group == 6 && kind == 8    : cost = sub_516430(info)   // вживить имплант
if a1 == 0:                                               // предмет ПОДНИМАЮТ С ЗЕМЛИ
    w   = item->vtable[5]()                               // вес, float, ВОЗВРАТ ЧЕРЕЗ FPU
    add = (int)ceilf(w * pick_up_mps_per_kg)
    cost += (add != 0 ? add : 1)                          // минимум 1
return extra ? cost + 2 : cost
```

Инструкции, на которые это опирается (ловушки 4, 7 шпаргалки — обе сработали):
* `0x527623 call eax` + `0x527625 fstp dword ptr [ebp+0x10]` — **вес возвращается через x87,
  Hex-Rays выдал это за `double`**. Аргументов у геттера нет.
* `0x52762D movss xmm0, dword ptr [0x703F1C]` — SSE-константа, `fld` в теле нет.
* `0x527640 call [0x6812B8]` (`ceil`), `0x527655 cvttss2si`, `0x527659..0x527660
  mov eax,1 / test ecx,ecx / cmovne eax,ecx` — «ноль превращается в единицу», отрицательных нет.
* `0x527669 lea eax, [esi+2]` под `cmp byte ptr [ebp+0x14], 0`.

`pick_up_mps_per_kg` = `dword_703F1C`, дефолт образа `0x3F800000 = 1.0f`
(`sub_531020`, ключ `"pick_up_mps_per_kg"`; в шипнутом `unit_inv.txt` ключа нет ⇒ 1.0).
Соседи в том же блоке: `0x703F18 react_prb_factor = 25.0`, `0x703F20 snapshot_mps_factor = 2.5`.

**a1 = «предмет НЕ с земли»**: вызывающий считает его как
`a1 = (held == 0 || ddm->SlotIdOf(held) != 6)`, а `SlotId == 6` — это `GroundSlotStrategy`
(§2.6). Значит вес добавляется в цену **только при подъёме с земли**. Ветка `a1 == 2` (полный
пропуск проверки MP) в drag&drop не встречается — её используют только AI-пути
`sub_582F50`, `sub_5830C0`, `sub_599EA0`.

### 4.3. Тип предмета против типа слота — `sub_52D0E0` / `sub_52E620`

`kind = *(Info + 20)` (`Info = sub_5164E0(item) = item->+16`; геттер `sub_4FB390`).
`group` — тот самый код группы хранилища, что уже живёт в `logic::death::Group`.

| group | `sub_52D0E0` (можно положить) | `sub_52E620` (надеваемый ⇒ проверять требования) |
|--:|---|:--:|
| — | `kind == 64` → **всегда false** (деньги нельзя положить никуда) | — |
| 1 `Head` | `kind == 16 && sub_53BBD0(info)` | да |
| 2 `Body` | `kind == 16 && !sub_53BBD0(info)` | да |
| 3 `Hands` | `kind ∈ {1, 4, 32, 256, 512, 1024}` | да |
| 4 `KneeLeft` | всегда true | нет |
| 5 `KneeRight` | всегда true | нет |
| 6 `Implants` | `kind == 8` | да |
| 7 `Backpack` | всегда true | нет |
| прочее | false | нет |

⇒ `sub_53BBD0(armorInfo)` — единственный разделитель шлема и брони корпуса.

Биты типа, что удалось доказать:

| бит | смысл | чем доказан |
|--:|---|---|
| 1 | огнестрел | `sub_52D030`: `kind(a)==2 && kind(b)==1` и калибры `sub_537850(a) == sub_537860(b)` ⇒ b — ствол |
| 2 | боеприпас | `sub_5B2F50` (слипание стопок только у 2); `carried.rs:350` уже пишет «маска 2 — вся амуниция» |
| 4 | граната | `carried.rs:584` (`sub_516A10(storage, 4)`) |
| 8 | имплант | `sub_52D0E0` group 6; `sub_516F50` регистрирует `kind 8` через `sub_516CD0` (`death.rs:66`) |
| 16 | броня (шлем/корпус по `sub_53BBD0`) | `sub_52D0E0` groups 1/2, `sub_5275C0` group 2 |
| 64 | деньги | `sub_52D0E0` отвергает сразу; `HumanSlotStrategy::Take` (`sub_5B0FB0`) для `kind 64` вызывает слот 8, а тот зовёт `sub_52C360` (строка `"money"`, `0x686820`) |
| 2047 | «все типы» | 11 бит: 1,2,4,8,16,32,64,128,256,512,1024 |

Не доказаны: **32, 256, 512, 1024** — см. §6.

### 4.4. Сетка ячеек — `SlotsEngine`

* **Размер ячейки = 10 пикселей.** `sub_485EE0`: `cellX = (mx - region.left - abs.x) / 10`,
  `cellY = (my - region.top - abs.y) / 10`. То же «10» в `sub_4860E0` при вычислении региона.
* Сетка — `vector<vector<int>>`: строки в `engine+20..24` (шаг 12 байт на строку),
  ячейка `rows[y][x]`. Значение `2` = занято навсегда; `0` = свободно.
* `sub_486080(x0, y0, x1, y1, v)` — залить прямоугольник `[x0,x1) × [y0,y1)` значением `v`
  (порядок циклов: внешний по x, внутренний по y).
* `sub_485470(engine, mx, my)` — «точка в сетке и ячейка не `2`»:
  `0 <= cx < cols && 0 <= cy < rows && rows[cy][cx] != 2`.
* `sub_484100(engine, item, cellHint)` — **укладка многоклеточного предмета**. Ветвится по
  `engine[13]` (0 = обычный, 1 = «one_item»-как-стек), `engine[11]` (0 = обычный, 1 = one_item,
  2 = unlimited) и `engine[10]` (0 = `to_right`, 1 = `to_down`). В режиме `unlimited` сетка
  **растёт**: `engine[10]==1` добавляет по строке на каждый предмет, иначе по столбцу.
  В режиме `one_item` возвращает 1 и обнуляет позицию.
* Подсветка при перетаскивании — `SESlotView` слот 33 (`sub_485990`) → `sub_485680(engine, x, y, mode)`:

  | `mode` | когда | что |
  |--:|---|---|
  | 0 | курсор вне сетки | сброс |
  | 1 | ушли с сетки | `sub_486400(0, …)` — снять подсветку |
  | 2 | обычное наведение | `sub_4864A0` — показать «влезет / не влезет» (зелёный/красный прямоугольник под предметом) |
  | 3 | `drag_event[+20] != 0` | вызвать `controller->slot3` (подготовка укладки) |
  | 4 | `drag_event[+32] != 0` | `SlotEnv::slot4` |

  Событие перетаскивания `a2`: `+0` float x, `+4` float y, `+16` держимый предмет,
  `+20` и `+32` — два флага режима.
* Наведение мыши на «дочерний слот» без перетаскивания (`sub_485680` вторая половина) имеет
  **задержку на tooltip: 2.0 секунды** — `(*(float*)&dword_70D960 - *(float*)(this+72)) > 2.0`,
  где `dword_70D960` — глобальные часы, `this+72` — момент наведения, `this+68` — предмет под
  курсором, `this+76` — «tooltip ещё не показан». ⚠️ Константа `2.0` взята из псевдокода и
  **дизассемблером не проверена** — проверить перед реализацией (SSE-ловушка).

### 4.5. Слипание стопок — `sub_5B2F50(this, src, dst)`. ⭐ КАНДИДАТ В ЗОЛОТУЮ ТАБЛИЦУ

```
if (!src || !dst) return 0
if (kind(src) != 2 || kind(dst) != 2) return 0            // только боеприпасы
if (name(src) != name(dst)) return 0                       // sub_537F80, строковое равенство
cap = sub_53BB60(srcInfo)                                  // максимум в стопке
if (count(dst) >= cap) return 0
free = cap - count(dst)
if (free >= count(src)) { count(dst) += count(src); notify(dst); return 1 }   // источник исчез
count(dst) = cap; count(src) -= free; notify(dst); notify(src); return 0      // ЧАСТИЧНОЕ слияние
```

`count` = `sub_538050(thing)` (поле `+24`), запись — `sub_544DC0(thing, n)`.
**Возврат 0 при частичном слиянии не значит «ничего не произошло»** — предметы уже изменены,
и вызывающий (`sub_5B1530`) уходит в ветку «положить остаток в сетку» (`sub_5B0650`).
Это ровно та ловушка, на которой легко ошибиться при портировании.

⚠️ `sub_53BB60` = «вместимость стопки» здесь, но тот же адрес в `sub_52CC90` даёт «требуемый
интеллект» для типов 1 и 4. Это один offset у РАЗНЫХ подклассов `ThingInfo`, а не одна величина.
Порт обязан читать его из соответствующей таблицы (`AmmoInfo::stack_cap` уже есть,
`items.rs:242`).

### 4.6. Совместимость патрона и ствола — `sub_52D030`

```
if (kind(a)==2 && kind(b)==1 && sub_537850(ammoInfo) == sub_537860(weaponInfo)) return true
return sub_528780(b, a)
```
Сравнение калибров — равенство float'ов **как есть** (`==`, не epsilon). Используется
`DragDropManager` слотом 8 для флага `bit2` иконки (подсветка «этот патрон подходит стволу
в руках»).

### 4.7. Требования предмета — `sub_52CC90` (интеллект) и `sub_52CC20` (сила)

```
sub_52CC90: need = { kind∈{1,4}: sub_53BB60 ; kind==8: sub_537F40 ; kind==32: sub_4714D0
                     kind∈{256,512}: sub_537F40 ; kind==1024: sub_4714D0 ; иначе 0 }
            return sub_516C50(who->storage->stats) >= need
sub_52CC20: need = { kind==1: sub_4607D0 ; kind==4: sub_537B50 ; kind==16: sub_537F70 ; иначе 0 }
            return sub_516760(who->storage->stats) >= need
sub_52D0B0(who, item) = sub_52CC90 && sub_52CC20        // «иконку не гасить»
```
`sub_516C50` и `sub_516760` — два поля статов персонажа (интеллект и сила соответственно, по
сообщениям `aui_no_wisdom` / `aui_no_strength`). **Никакого суммарного веса рюкзака в приёме
предмета нет** — `max_weight_factor` работает только в расчёте MP за ход
(`mps_for_turn = 1.5*strength - 1.1*weight`), к слотам отношения не имеет.

---

## 5. Спека — строки будущего реестра

Поле «откуда зовётся» указывает КОНКРЕТНОЕ место живой игры. У порта сейчас нет экрана инвентаря
вовсе, поэтому цепочка начинается с новой сцены; она указана явно, чтобы `check_wiring.py` мог её
проверить.

### 5.1. Готово к реализации

| `rva_fn` | `ours` | `role` | `verified` | откуда зовётся |
|---|---|---|---|---|
| `sub_484E50` | `logic::slots::SlotDef::from_row` | разбор строки `InventorySlots.txt`/`TradeSlots.txt` в описание слота (16 колонок, §3.1) | `test` (голден — обе шипнутые таблицы) | `shell/scenes.rs::InventoryScene::open` при загрузке экрана |
| `sub_4860E0` | `logic::slots::Grid::new` | создать сетку `w × h` ячеек и пиксельный регион `(x, y, x+10w, y+10h)` | `test` | `SlotDef::from_row` |
| `sub_486080` | `logic::slots::Grid::fill_rect` | залить `[x0,x1)×[y0,y1)` значением (2 = навсегда занято) | `test` | `SlotDef::from_row` (колонки `region*`) |
| `sub_485EE0` | `logic::slots::Grid::pixel_to_cell` | `(mx - left - absX)/10`, `(my - top - absY)/10` | **`gold`** (арифметика) | `level/scene.rs::GameScene::on_mouse_move` через `InventoryScene` |
| `sub_485470` | `logic::slots::Grid::cell_is_open` | точка внутри сетки и ячейка `!= 2` | `test` | `SESlotView::on_drag_over` |
| `sub_484100` | `logic::slots::Grid::try_place` | уложить предмет `w×h` ячеек; режимы `one_item` / `unlimited` / `to_right` / `to_down` | `test` | `SlotStrategy::fill`, `SlotStrategy::drop` |
| `sub_5275C0` | `logic::slots::pickup_mp_cost` | MP-цена операции: базовая по слоту + `max(1, ceil(вес × pick_up_mps_per_kg))` при подъёме с земли + 2 | **`gold`** (арифметика, float) | `logic::slots::can_take` |
| `sub_527F80` | `logic::slots::can_take` | главный предикат приёма, 8 кодов отказа (§4.1) | **`gold`** (ветвление на арифметике MP) | `SlotStrategy::can_accept` (слот 9) |
| `sub_52D0E0` | `logic::slots::group_accepts_kind` | тип предмета против кода группы (§4.3) | `test` | `can_take` шаг 1 |
| `sub_52E620` | `logic::slots::group_is_worn` | надеваемый ли слот (проверять ли силу/интеллект) | `test` | `can_take` шаг 3 |
| `sub_52CC90` | `logic::slots::meets_wisdom` | требуемый интеллект по типу vs стат персонажа | **`gold`** (сравнение чисел) | `can_take`, `DragDropManager::icon_flags` |
| `sub_52CC20` | `logic::slots::meets_strength` | требуемая сила по типу vs стат персонажа | **`gold`** | там же |
| `sub_52D0B0` | `logic::slots::meets_requirements` | `meets_wisdom && meets_strength` | `test` | `DragDropManager::icon_flags` |
| `sub_52D030` | `logic::slots::ammo_fits_weapon` | равенство калибров (float `==`) | **`gold`** | `DragDropManager::icon_flags` (`bit2`) |
| `sub_5B2F50` | `logic::slots::merge_stacks` | слипание стопок боеприпасов, включая частичное (§4.5) | **`gold`** (арифметика количеств) | `HumanSlotStrategy::drop` |
| `sub_52BD10` | `logic::slots::refusal_message` | код отказа → ключ `str_res` (8 ключей, §4.1) | `test` | `SlotStrategy::can_accept` при `silent == 0` |
| `sub_5B27D0` | `logic::slots::show_refusal` | проиграть `str_res[18]` (или `[19]` для кодов 7/8) и показать текст | `none` | там же |
| `sub_5B0980` | `logic::slots::strategy_for_id` | фабрика: id 1..9 → (стратегия, группа, звуки) — таблица §2.6, включая `SlotId=8` у брони | `test` | `InventoryScene::new` |
| `sub_5892F0` (часть) | `logic::slots::INVENTORY_SLOT_BINDINGS` | строка `InventorySlots.txt` → id стратегии (§2.7) | `test` | `InventoryScene::new` |
| `sub_586EA0` (часть) | `logic::slots::TRADE_SLOT_BINDINGS` | то же для `TradeSlots.txt` | `test` | `TradeScene::new` |
| `sub_5B2400` | `logic::slots::DragDrop::slot_id_of` | `strategies[item.slot_index].slot_id()`, `-1 → 0` | `test` | `SlotStrategy::drop` (первый аргумент `can_accept`) |
| `sub_5B2CA0` | `logic::slots::DragDrop::icon_flags` | `bit4` = требования не выполнены, `bit2` = патрон подходит стволу в руках | `test` | `SEItemView::render` |
| `sub_485680` | `logic::slots::Grid::hover` | подсветка ячеек и tooltip (режимы 0..4) | `test` | `SESlotView::on_drag_over` (слот 33) |
| `sub_485990` | `crate::level::widget::SlotView::on_drag_over` | слот 33 `SESlotView`: выбрать режим подсветки 0/2/3/4 | `test` | движок виджетов, каждый кадр при активном перетаскивании |
| `sub_5B2190` | `logic::slots::HumanSlotStrategy::fill` | заполнить вид из группы: 4 прохода по типам 1, 4, 32, остальное; не влезшее — `sub_53DD60` (на землю) | `test` | `InventoryScene::refresh` |
| `sub_5B0FB0` | `logic::slots::CommonSlotStrategy::take` | вынуть предмет; `kind == 64` (деньги) уходит в `consume` | `test` | `SlotEnv::slot2` |
| `sub_5B2B50` | `logic::slots::CommonSlotStrategy::consume` | отвязать, зачислить деньги (`sub_52C360`), удалить вид, событие `0x21` | `test` | `take` для денег, `drop` для рынка |
| `sub_5B1530` | `logic::slots::HumanSlotStrategy::drop` | приём: `can_accept` → уложить в ячейку/слить стопку → `sub_516F50` в группу | `test` | `SlotEnv::slot3` ← отпускание мыши в `InventoryScene` |
| `sub_5B1640` | `logic::slots::CommonSlotStrategy::auto_place` | быстрый перенос (двойной клик); земля/рынок возвращают `false` | `test` | `InventoryScene::on_double_click` |

### 5.2. ⛔ НЕ готово к реализации до решения §6

| `rva_fn` | почему |
|---|---|
| `sub_5B16E0` (`ImplantSlotStrategy::drop`) | зависит от неизвестного смысла битов 32/256/512/1024 при выборе сокета |
| `sub_5B1300` (`HandsSlotStrategy::drop`) | `HandsSlotStrategy` — ещё и `EntityObserver`; неизвестно, на какое событие сущности он подписан |
| `MarketSlotDecorator` слоты 3/4/5/7 (`sub_587780`, `sub_587F70`, `sub_587710`, `sub_587730`) | цены/деньги — это блок ТОРГОВЛИ, отдельная задача; здесь только зафиксировано, что декоратор существует и где он вешается |
| `UnloadingDecorator` слот 3 (`sub_5B23C0`) | разрядка оружия при укладке — не прочитан |

---

## 6. Что НЕ разобрано (UNRESOLVED) и лиды

1. **Биты типа предмета 32, 256, 512, 1024.** Доказаны 1 (огнестрел), 2 (патроны), 4 (граната),
   8 (имплант), 16 (броня), 64 (деньги). Оставшиеся четыре занимают слот `Hands` наравне с
   1 и 4. Лид: в `sub_52CC90` они разбиты по геттерам — `{32, 1024} → sub_4714D0` (регион
   `0x4714xx`, там же `sub_4714C0` = «MP чтобы взять в руки», то есть это `WeaponInfo`),
   `{256, 512} → sub_537F40` (регион `0x537xxx` = общий `ThingInfo`/`EquipmentInfo`). ⇒ гипотеза:
   32 и 1024 — два подкласса оружия, 256/512 — снаряжение (сканер/камера/щит/ключи из списка
   `sub_57D580`). Следующий шаг: прочитать конструкторы `WeaponInfo` (`0x691A80`), `AmmoInfo`
   (`0x691A74`), `ArmorInfo` (`0x691A98`), `ImplantInfo` (`0x691A8C`), `MoneyInfo` (`0x691AB0`),
   `GrenadeInfo` (`0x691A68`) — поле `+20` пишется где-то в них или в
   `ThingDetails::UsualThingFactory` (`0x69243C`).
2. **Коды отказа 2, 7, 8** (`aiu_pack_is_full`, `aui_cannon_spacesuit`, `aui_spacesuit_cannon`)
   `sub_527F80` не выдаёт никогда. Лид: `sub_52BD10` зовут ещё из `sub_5B1300`
   (`HandsSlotStrategy::drop`) — там же, где `sub_52D030`; искать там.
3. **Задержка tooltip 2.0 с** (`sub_485680`, `dword_70D960`) — только из псевдокода,
   дизассемблером не проверена. Обязательно проверить (`comiss`, ловушка 7).
4. **`SEItemView` слоты 13/24/37** (`sub_485940`, `sub_4855E0`, `sub_486800`) — рисование иконки
   и её позиционирование; не читались, потому что это уже блок «движок виджетов», не слоты.
5. **На какое событие подписан `HandsSlotStrategy` как `EntityObserver`** — вторичная vtable
   `0x697B04`, слоты 0 (`sub_5B04A7`, thunk `this-8`... точнее `this-?`) и 1 (`sub_5B2E40`).
   Не читано.
6. **Начальный экран и путь открытия инвентаря из игры** (какая клавиша/кнопка `GameScreen.txt`
   поднимает `InventoryFormImp3`) — не искал, это задача блока про экраны.

---

## 7. Опровергнутые записи проекта

1. **«Восемь стратегий `DragDropManagerDetails::*`»** (роадмап M8, и текст моей же задачи) —
   **неверно**. Конкретных стратегий **шесть**: Human, Body, Implant, Hands, Ground, Market.
   Остальное в списке — декораторы, и их **пять**, а не четыре: список забыл
   **`UnloadingDecorator` (`0x697904`)**, который реально вешается на слот рук на обоих экранах.
   `SlotDecorator` при этом не абстрактный — все 8 его слотов заполнены, это рабочий
   прозрачный форвардер.

2. **«Вторая строка каждого файла `Scripts/interface/` — это сам экран: `region = 0,0,640,480`»**
   (`docs/audit/m8/BRIEF.md:55`) — **неверно как общее правило**. Измерено по всем 43 файлам:
   `0,0,800,600` у `InventoryScreen`, `TradeScreen`, `MainMenu`, `GameMenu`, `OptionsMenu`,
   `VideoMenu`, `CreditsMenu`; `0,0,640,480` только у `GameScreen` и `HiddenMovementScreen`;
   у остальных 34 — свои произвольные прямоугольники (`0,0,500,300`, `55,78,417,366`,
   многоугольники из 20 чисел в `JournalSheet`/`DatabaseSheet`/`NewsSheet`). **Роадмап с 800×600
   был прав для экранов инвентаря**, и это принципиально: координаты `InventorySlots.txt`
   (до `x = 680`, `y = 560`) в 640×480 не помещаются.
   Заодно: «25 колонок» верно ровно для `InventoryScreen.txt`; у `TradeScreen.txt` их 34,
   у `InventorySlots.txt`/`TradeSlots.txt` — 16.

3. **«Таблица, сопоставляющая предмет его биту типа, не восстановлена»**
   (`crates/kdgame/src/logic/death.rs:143-145`) — **больше не так**: шесть из одиннадцати битов
   доказаны (§4.3), и, что важнее, `sub_52D0E0` показывает, что маска типа и код группы связаны
   ЖЁСТКИМ правилом, которое можно портировать уже сейчас, не зная оставшихся четырёх битов.

4. **«Блок 3 — это в основном надеть UI на существующую модель»** (гипотеза в постановке задачи) —
   **наполовину неверно**. Модель ХРАНЕНИЯ есть (`logic::death::Inventory` + `Group`, ровно те же
   `sub_520630`/`sub_516F50`/`sub_51F670`), и `InventorySlots.txt` ложится на неё один-в-один
   (`+16` каждой стратегии — буквально `Group::code()`). Но модели РАЗМЕЩЕНИЯ (сетка 10×10 px,
   многоклеточные предметы, `always_busy`, `to_right`/`to_down`, рост `unlimited`-сетки) в порте
   нет ни в каком виде, как нет и всей логики приёма (`sub_527F80` и шести стратегий). Это
   примерно поровну новый код логики и новый код UI.

5. **`BodySlotStrategy` имеет `SlotId = 8`, а не 2.** Дизассемблировано (`0x5B09DF`). Это
   расхождение самого оригинала; порт обязан его повторить, иначе первый аргумент `can_take`
   («предмет с земли?») будет вычисляться иначе, чем в игре.

6. **`always_busy` — не флаг, а счётчик** прямоугольников в последующих колонках; из-за имени
   его легко прочитать как булев. У `S_BACKPACK` значение `1` и один прямоугольник `0,0,21,6`.

7. **`left_align` попадает в поле инвертированным**: `engine[12] = (atoi(cell) == 0)`
   (`sub_484E50`, `0x484EFB`-район). У всех слотов, кроме `S_BACKPACK`, в файле стоит `1`.
