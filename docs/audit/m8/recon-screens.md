# M8 / БЛОК 4 — шесть экранов (recon)

Автор: recon-сабагент, 2026-08-10. Только чтение + этот отчёт, кода не писал.
Корпус: `~/.cache/kdr-recon/kdgame/`, данные `/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/`.

---

## 1. Итог одним абзацем

**Экран — это виджет.** Все шесть экранов — потомки `Dialog : Widget`; `Dialog` добавляет к 39
слотам `Widget` четыре своих (39..42) и получается те самые 43 слота, одинаковые у всех экранов.
Экран **не** конструирует виджеты сам: их строит `WidgetFactory` (`sub_48A6E0`, синглтон
`dword_70D8B4`, путь `"scripts/interface/" + <имя> + ".txt"`), конструктор экрана только
**находит** уже созданные виджеты по имени (`sub_48A730(this, "run_hot")`) и кладёт указатели
в свои поля. Разобрано полностью и готово к реализации: (а) `GameScreen` — все 41 виджет, карта
полей конструктора `sub_461C70`, диспетчер кликов `sub_4657B0` и **полная таблица «индекс кнопки
→ действие»** (`GameScreenController::onButton` = `sub_56DEE0`); (б) **клавиатурные хоткеи
оригинала** — найдена таблица состояния клавиатуры `byte_70DB88[256]` (DIK-скан-коды) и второй
массив `byte_70DC88[256]`, весь разбор `GameFormDetail::UsualInputManager::update`
(`sub_56A420`), плюс независимое подтверждение из `str_res.txt` (подсказки прямо содержат
клавиши); (в) состав виджетов и источники данных для `InventoryScreen`, `HeroInfoScreen`,
`DescriptionScreen`, `JournalScreen`+4 листа, `TradeScreen` (каркас), `MessageWindow`,
`PersonMonitor`, `VehicleMonitor`. **UNRESOLVED**: точный механизм стека экранов/модальности
(нашёл транспорт — событие `0xE` с id экрана через `sub_50F660`, но не разобрал приёмник),
клавиша `Y` («Вид из глаз» по подсказке) в массиве клавиатуры **не встречается вообще**,
и семантика `sub_547CC0(1, TAB)`.

---

## 2. Классы и слоты

### 2.1 Иерархия (из `_HIERARCHY.md`)

```
Widget                       vtable 0x68A3AC   39 слотов
└── Dialog                   vtable 0x684F54   43 слота   (+4: 39,40,41,42)
    ├── GameScreen           vtable 0x6857A4   43 слота, 6418 байт
    │   ├── GameScreen::MessageWindow            (тоже Dialog!)
    │   ├── GameScreen::PersonIconMgr::Monitor   (тоже Dialog!)
    │   └── GameScreen::VehicleMonitor           (тоже Dialog!)
    ├── InventoryScreen      vtable 0x6864C4
    ├── HeroInfoScreen       vtable 0x685174
    ├── DescriptionScreen    vtable 0x684E64
    ├── JournalScreen        vtable 0x686AC4
    │   └── JournalScreen::Sheet  0x686B74
    │       ├── DatabaseSheet   ├── JournalSheet
    │       ├── NavigationSheet └── NewsSheet
    ├── TradeScreen          vtable 0x68907C
    └── (ещё 20: MainMenu, GameMenu, OptionsScreen::*, QuestionBox, DialogScreen,
         FlagDescScreen, HelperScreen, HiddenMovementScreen, LoadingScreen, Console, …)
```

⇒ **Экран — это виджет-контейнер** (`Dialog`), а не отдельная сущность. Ровно те же 43 слота у
`MessageWindow` и у монитора бойца: вложенные панели HUD — полноценные экраны, загружаемые из
своих `.txt` (`MessageWindow.txt`, `PersonMonitor.txt`, `VehicleMonitor.txt`).

### 2.2 Назначение слотов базы (`Widget` 0..38, `Dialog` 39..42)

Подтверждено телами + местами вызова. Байтовые смещения в vtable = `4 × слот`.

| слот | смещ. | Widget | Dialog | GameScreen | что делает |
|---|---|---|---|---|---|
| 0 | 0 | `sub_4BA5A0` | `sub_45CA50` | **`sub_464230`** | деструктор (`char a2` = флаг delete) |
| 1 | 4 | `sub_4BAB00` | — | — | **добавить дочерний виджет** (21 прямой вызывающий: все ctor'ы экранов) |
| 2 | 8 | `sub_4BA8F0` | `sub_45CD40` | — | скрыть/закрыть (зовётся `sub_4654D0` при закрытии) |
| 3 | 12 | `sub_4BB410` | — | — | геометрия/пересчёт региона |
| 4..9 | 16..36 | | | | аксессоры региона/родителя (`+16` = `getChild(name)`, см. `sub_48A730`) |
| 10 | 40 | `sub_45B870` | — | — | **`getName()`** (сравнивается с `"message_up"` в `sub_4657B0`) |
| 11 | 44 | `sub_461740` → `"widget"` | `sub_45BDD0` | — | **`getTypeName()`**; у `Static` = `sub_4BC090` → `"static"` |
| 12 | 48 | `nullsub` | **`sub_45CE40`** | **`sub_4654D0`** | **приём события от дочернего виджета** |
| 13 | 52 | `sub_4BB260` | `sub_45CF10` | **`sub_465DE0`** | подготовка к показу |
| 16 | 64 | `sub_4BA980` | | | видимость |
| 26 | 104 | `sub_45B850` | | | `isVisible()` (проверяется в `sub_466610`) |
| 27 | 108 | `sub_4BB100` | | | попадание точки в регион (в т.ч. полигональный) |
| 33 | 132 | `sub_4DC160` | `sub_45D0A0` | **`sub_465EC0`** | **drag&drop: отпускание над экраном** |
| 34 | 136 | `sub_4DC160` | `sub_45CF30` | — | обработка мыши/движения |
| 36 | 144 | `sub_4BADC0` | `sub_45CF00` | — | |
| 37 | 148 | `sub_630B80` | — | **`sub_467360`** | **тик кадра** (возвращает `1` = экран жив, `0` = закрыться) |
| 38 | 152 | `sub_4BAE00` | — | — | отрисовка/клиппинг (пишет `dword_70E894..70E8A0` = clip rect) |
| **39** | 156 | — | `sub_45CDC0` | — | **добавить дочерний виджет с ролью** (`sub_45CDC0(this, w, role)`) |
| **40** | 160 | — | `sub_45CC10` | — | **перекомпоновка / финализация после построения** |
| **41** | 164 | — | `nullsub_2` | — | **приход события от виджета типа `button`** (type=2) |
| **42** | 168 | — | `nullsub_2` | **`sub_4657B0`** | **приход события от виджета типа `static`** (type=3) |

**Механика диспетчеризации** (`Dialog::sub_45CE40`, 0x45CE40 — подтверждено телом):

```
type = sub_48C370( child->getTypeName() )     // строка -> enum
if (type == 2 /*button*/) this->vtable[164](child);   // слот 41
if (type == 3 /*static*/) this->vtable[168](child);   // слот 42
```

Таблица типов `sub_48C370` (0x48C370), строки прочитаны из PE напрямую:

| enum | строка | адрес строки |
|---|---|---|
| 1 | `widget` | 0x6854B4 |
| 2 | `button` | 0x689444 |
| 3 | `static` | 0x686AB8 |
| 4 | `text` | 0x684E54 |
| 5 | `textbox` | 0x688EE4 |
| 6 | `edit` | 0x68559C |
| 7 | `slider` | 0x68944C |
| 8 | `multiedit` | 0x688280 |
| 9 | `dialog` | 0x684D38 |

⚠️ Это опровергает подсчёт брифа «типы виджетов на всём наборе: static/text/button/widget».
Движок знает **девять** типов; в шести разобранных экранах реально встречаются ещё
`textbox` (`HeroInfoScreen.content`, `JournalSheet.content`, `DatabaseSheet.text`,
`NewsSheet.content`, `TradeScreen.description`, `MessageWindow.message_box`),
`edit` (`JournalSheet.theme_edit`) и `multiedit` (`JournalSheet.content_edit`).

### 2.3 Ключевые сервисные функции

| RVA | роль | доказательство |
|---|---|---|
| `0x48A6E0` | ctor `WidgetFactory`; поля: префикс `"scripts/interface/"`, суффикс `".txt"` | тело из 3 присваиваний |
| `dword_70D8B4` | синглтон `WidgetFactory` (ленивая инициализация повсюду) | 20+ мест `if (dword_70D8B4==0) …` |
| `0x48A730` | `findWidget(screen, name)` — зовёт слот 4 (`+16`), при промахе собирает строку ошибки и бросает исключение | тело |
| `0x4BC060` | **`Static::setState(n)`**: `vector<Image*>` в байтах 64/68/72, индекс состояния в 76, текущая картинка в 24 | тело |
| `0x466610` | `GameScreen::setToggle(k, state)` = `if (hot[k]->isVisible()) hot[k]->setState(state)` | тело + `*(this + 2*k + 42)` (dword) = байт `168 + 8k` |
| `0x4649D0` | `GameScreen::getToggle(k)` (парный геттер, используется `sub_570080`) | вызов из `sub_570080` |
| `0x466550` | `GameScreen::setBodyState(int st[5])` — см. §4.2 | тело |
| `0x466820` | `GameScreen::setMovePoints(int)` — `itoa` в `byte_70D1E0`, затем `findWidget("movepoints")->setText()` (слот 41, `+164`) | тело |
| `0x466B30` | `GameScreen::setWeapon(name)` — заполняет `weapon_icon` (грузит `<…>.tga`) и текст `ammo_desc` | тело |

---

## 3. Данные

### 3.1 Разрешение экранов — роадмап неверен, и бриф тоже не полностью прав

Вторая строка каждого `.txt` — сам экран. Измерено по всем 43 файлам:

| экран | region |
|---|---|
| `GameScreen` | `0,0,640,480` |
| `HiddenMovementScreen` | `0,0,640,480` |
| `InventoryScreen`, `TradeScreen`, `MainMenu`, `GameMenu`, `OptionsMenu`, `CreditsMenu`, `VideoMenu` | `0,0,800,600` |
| `JournalScreen` | `0,0,713,574` |
| `HeroInfoScreen` | `0,0,500,600` |
| `DescriptionScreen` | `0,0,611,480` |
| `DialogScreen` | `0,0,500,300` |
| `FlagDescScreen` | `0,0,344,308` |
| `OptionsScreen`, `VideoMenuImp` | `0,0,471,420` |
| `QuestionBox` | `0,0,313,127` |
| `MessageWindow` | `230,215,630,480` |
| `PersonMonitor` | `0,0,108,56` |
| `VehicleMonitor` | `485,0,639,66` |
| `NavigationSheet` | `128,0,669,428` |

⇒ **Единого «разрешения интерфейса» нет.** Меню и инвентарь — 800×600, HUD — 640×480,
диалоги — свои размеры. Роадмапное «800×600» верно только для меню.

### 3.2 Колонка `link` — якорь к углу экрана. Это и есть механизм масштабирования HUD

`GameScreen.txt`: у всех виджетов `link` = `left_bottom` кроме `metal2`, `message_control`,
`message_down`, `message_up`, `journal` — у них `right_bottom`.
`PersonMonitor.txt` — `left_top`; `VehicleMonitor.txt` — `right_top`;
`MessageWindow.txt` — `right_bottom`. У экранов-диалогов колонка пустая.

⇒ HUD 640×480 не растягивается: элементы **прибиваются к углам** реального окна. Координаты в
`.txt` заданы в системе 640×480, при link=`right_bottom` смещение считается от правого-нижнего
угла (например `metal2` = `592,358,640,480` — ровно прижат к правому-нижнему углу 640×480).

### 3.3 `region` может быть ПОЛИГОНОМ, а не прямоугольником

Не 4 числа, а произвольное чётное количество пар:

* `GameScreen.metal` — 14 чисел (7 вершин): `0,13,48,317,92,317,153,351,355,351,355,480,0,480`
* `JournalScreen.power` — 16 чисел, `JournalScreen.database/journal/navigation` — 16/18/20 чисел
* `JournalScreen.up/down/left/right` — 10 чисел (5 вершин, стрелки-треугольники)
* Сами листы журнала: `JournalSheet` — 36 чисел, `DatabaseSheet` — 32, `NewsSheet` — 20

⇒ Хит-тест виджета (`Widget` слот 27, `sub_4BB100`, 280 байт) обязан быть **point-in-polygon**,
а не сравнением с bbox. Иначе кнопки-«лохмотья» журнала будут перехватывать друг друга.
Прямоугольник — вырожденный случай из 4 чисел.

### 3.4 Файлы `Scripts/interface/`, которые НЕ являются экранами

`Tips.txt` (одна колонка, 24 совета «дня»), `Flags.txt`, `HotLine.txt`, `Noise.txt`,
`Thunder.txt`, `CreditsTiles.txt`, `InventorySlots.txt`, `TradeSlots.txt` (описание
инвентарных слотов), `MapEpisode1..4.txt`. Из 43 файлов экранов ~31.

### 3.5 `InventorySlots.txt` / `TradeSlots.txt` — сетки слотов инвентаря

Колонки (первые): `name x y width | height one_item left_align unlimited selected_image si_x si_y …`

| слот | x | y | w | h | one_item | unlimited |
|---|---|---|---|---|---|---|
| `S_GROUND` | 410 | 430 | 27 | 13 | 0 | 1 |
| `S_BACKPACK` | 420 | 309 | 29 | 10 | 0 | 0 |
| `S_KNEE_LEFT` | 430 | 265 | 4 | 4 | 0 | 0 |
| `S_KNEE_RIGHT` | 500 | 265 | 4 | 4 | 0 | 0 |
| `S_HANDS` | 430 | 220 | 16 | 4 | 1 | 0 |
| `S_BODY` | 450 | 122 | 6 | 7 | 1 | 0 |
| `S_IMPLANT` | 405 | 120 | 2 | 16 | 0 | 0 |
| `S_HEAD` | 462 | 91 | 4 | 3 | 1 | 0 |

`TradeSlots.txt` = то же самое + `S_TRADE` (111,245,22×14, unlimited). Загружаются по
строкам-путям `scripts/interface/InventorySlots.txt` (0x686474, xref `sub_5B1DB0`) и
`scripts/interface/TradeSlots.txt` (0x689044).

---

## 4. `GameScreen` (HUD) — разобран полностью

### 4.1 Конструктор `sub_461C70` (0x461C70, 4010 байт) — карта полей

```
this+0    vtable = GameScreen
this+84   MessageWindow*          (sub_463200, new 0x74)   ← роль 4 в sub_45CDC0
this+88 ..+135  PersonIconMgr::Monitor* mon[6], имена "vm0".."vm5"  (sub_4637F0, new 0x6C)
                шаг 8 байт: {Monitor*, bool activeFlag}
                каждый смещается по Y на i*(region.h+2) — вертикальная колонка мониторов
this+136  GameScreenController*   (== GameFormImp, ставится извне; 0 => HUD «мёртвый»)
this+140  VehicleMonitor*         (sub_463990, new 0x48)  ← роль 2
this+144  WORD = 1
this+148  EnemyIconMgr*           (new 0xC)
this+152  HackVehicleMgr*         (new 0xC)
this+156  PersonIconMgr*          (sub_463640, new 0x14)
this+160  0
this+164 .. +296  указатели на виджеты (см. таблицу ниже)
```

Дальше ctor создаёт 9 безымянных виджетов (курсоры/оверлеи) с ролью 5:
`sub_46C640(0xE4)`, `sub_488BD0(0xAC)`, `sub_46ECB0(0xB8)`, `sub_45D0F0(0x68)`,
`sub_45D4C0(0x64)`, `sub_45D2F0(0x88)`, `sub_45D1B0(0x80)`, `sub_473E10(0x68)`,
`sub_474800(0x58)`, `sub_45BDE0(0xA4)`.

**Пары полей `(base, hot)` — индекс `k` кнопки = `(offset − 168) / 8`:**

| k | `base` = 164+8k | `hot` = 168+8k | имя `base` | имя `hot` |
|---|---|---|---|---|
| 0 | 164 | 168 | `run` | `run_hot` |
| 1 | 172 | 176 | `sit` | `sit_hot` |
| 2 | 180 | 184 | `special` | `special_hot` |
| 3 | 188 | 192 | `use` | `use_hot` |
| 4 | 196 | 200 | `eyes` | `eyes` *(тот же виджет)* |
| 5 | 204 | 208 | `roof` | `roof` |
| 6 | 212 | 216 | `journal` | `journal` |
| 7 | 220 | 224 | `endturn` | `endturn_hot` |
| 8 | 228 | 232 | `menu` | `menu_hot` |
| 9 | 236 | 240 | `visibility` | `visibility` |
| 10 | 244 | 248 | `autoshot` | `autoshot` |
| 11 | 252 | 256 | `snapshot` | `snapshot` |
| 12 | 260 | 264 | `aimshot` | `aimshot` |
| 13 | 268 | 272 | `backpack` | `backpack` |

Одиночные поля: `276=reload`, `280=up_arrow`, `284=down_arrow`,
`288=aimshot_mp`, `292=snapshot_mp`, `296=autoshot_mp`.
Без сохранения указателя (ищутся заново каждый раз): `head`, `body`, `hands`, `legs`,
`electric`, `shock`, `flame`, `weapon_icon`, `ammo_desc`, `metal`, `movepoints`.

⚠️ Половина «пар» — это **один и тот же виджет дважды**. У `run/sit/special/use` и
`endturn/menu` в `.txt` две строки (нижняя картинка + прозрачный «hot» слой сверху),
у остальных — одна.

### 4.2 Что именно показывается — таблица «виджет → источник данных»

`GameScreen.txt`, 41 виджет (кроме служебной строки экрана). Регионы приведены как в файле.

| виджет | тип | states | откуда значение |
|---|---|---|---|
| `metal` | widget | — | статичная рамка HUD `GameScreen/metal.tga`, **полигон** из 7 вершин |
| `metal2` | widget | — | правая нижняя рамка `metal2.tga` |
| `message_control` | static | 3 | столбик ВЫДВИЖЕНИЯ окна сообщений; state 1 = `message_down.tga`, 2 = `message_up.tga`. Ставится из `sub_4657B0` |
| `message_up` / `message_down` | static | 0 | невидимые хит-зоны выдвижения; звуки `game_mw_scroll_up/down`. Клик → цель `MessageWindow` (`this+84`) на `(max−min)*0.5` (верхняя зона — выдвинуть, нижняя — утопить), см. `sub_464BA0`/`sub_4647A0` |
| `visibility` | static | 3 | зоны видимости вкл/выкл. Кнопка k=9 → `sub_56B670` |
| `roof` | static | 3 | крыши вкл/выкл. k=5 → `sub_570080` (тот же код, что клавиша `Home`) |
| `eyes` | static | 3 | вид из глаз. k=4 → `sub_56FF10` |
| `aimshot`/`snapshot`/`autoshot` | static | 3 | режим стрельбы выбранного бойца. k=12/11/10 → `sub_56B3F0`/`sub_56B530`/`sub_56B440` |
| `aimshot_mp`/`snapshot_mp`/`autoshot_mp` | **text** | — | **стоимость выстрела в ОХ** для каждого режима, шрифт `oskar`, цвет `65280` (=`0x00FF00` зелёный), выравнивание hcenter\|vcenter |
| `endturn` + `endturn_hot` | static 3 / 0 | | конец хода. k=7 → `controller[+12] = 6` (состояние сессии «конец хода») |
| `menu` + `menu_hot` | static 3 / 0 | | k=8 → `sub_56B350` = открыть `OptionsDlg` |
| `reload` | static | 3 | i0=`reload_s`, i1=`reload_n`, i2=`reload_p`. Клик (событие 3) → `controller[+8](0)` = `sub_56DE20(0)` = перезарядка |
| `up_arrow` / `down_arrow` | static | 3 | листание предмета в руках; `controller[+8](1)` / `(2)` → `sub_56EFF0(hero, 0/1)` |
| `backpack` | static | 3 | k=13 → `sub_56B780` |
| `run` + `run_hot` | static 3 / 0 | | бег: state 1 = `run.tga`, state 2 = `run_gray.tga` (недоступно). k=0 → `sub_56CB50(0) ? sub_56B580 : sub_56B490` |
| `sit` + `sit_hot` | static | 3 / 0 | присед, `sit.tga`/`sit_gray.tga`. k=1 → `sub_56CB50(1) ? sub_56B580 : sub_56B4E0` |
| `use` + `use_hot` | static | 3 / 0 | использовать, `use.tga`/`use_gray.tga`. k=3 → `sub_56B7B0` |
| `special` + `special_hot` | static | 3 / 0 | взлом, `special.tga`/`special_gray.tga`. k=2 → `sub_56B700` |
| `flame` | static | 2 | горение. Бит 2 маски в `sub_466550` |
| `electric` | static | 2 | удар током. Бит 0 маски |
| `shock` | static | 2 | шок/оглушение. Бит 1 маски |
| `head` | static | **4** | **состояние головы**: `head2.tga`(1)/`head1.tga`(2)/`head.tga`(3), 0 = не показывать |
| `body` | static | 4 | состояние торса, `body2/body1/body` |
| `hands` | static | 4 | состояние рук, `hand2/hand1/hand` |
| `legs` | static | 4 | состояние ног, `foot2/foot1/foot` |
| `journal` | static | 3 | i1 = `sign.tga`, **i2 = `binks-kdr/sign.bik`** (видеоролик как «картинка» состояния!). k=6 → `sub_56B2B0` |
| `weapon_icon` | static | — | иконка оружия в руках; картинка **грузится по имени в рантайме** в `sub_466B30` (склейка `<имя>` + `".tga"`). Клик → `controller[+16]` = `sub_56E1A0` → открыть `DescriptionScreen` предмета из слота `sub_516A10(hero, 2047)` |
| `ammo_desc` | **text** | — | тип боеприпаса, шрифт `mila_s`, цвет `65280`; текст ставит `sub_466B30`, при пустых руках — строка `unk_6820FC` |

**`sub_466550` (0x466550) — единственный «пакетный» апдейтер повреждений:**

```c
setBodyState(GameScreen*, int st[5]):
    head ->setState(st[0]);   body->setState(st[1]);
    hands->setState(st[2]);   legs->setState(st[3]);
    electric->setState( st[4] & 1 );
    shock   ->setState((st[4] & 2) != 0);
    flame   ->setState((st[4] & 4) != 0);
```
Вызывающие: `sub_56BEC0`, `sub_571B50`, `sub_571F50` (все — `GameFormImp`/боевой слой).
`st[0..3]` ∈ {0,1,2,3} — 4 состояния из `static_states=4`, т.е. **три степени повреждения
части тела + «скрыто»**.

**Очки хода** — `sub_466820`: `itoa(n)` → виджет **`movepoints`**. Но такого виджета в
`GameScreen.txt` НЕТ — он в `PersonMonitor.txt`. ⇒ функция вызывается на мониторе бойца
(`this` = `Monitor*`), не на `GameScreen`. Вызывающий один: `sub_4669B0`.

### 4.3 Монитор бойца — `PersonMonitor.txt` (`GameScreen::PersonIconMgr::Monitor`, ×6)

| виджет | тип | источник |
|---|---|---|
| `icon` | static (0) | портрет бойца, грузится из `pictures/interface/portraits/` (строка 0x686024, xref `sub_4682A0`) |
| `invehicle` | widget | оверлей «в машине», `invehicle.tga` |
| `inmovement` | widget | оверлей «идёт», `inmovement.tga` |
| `inpanic` | widget | оверлей «паника», `inpanic.tga` |
| `levelup` | widget | оверлей «есть очки уровня», `levelup.tga` |
| `heartbeat` | static (**5**) | `binks-kdr/heartbeat0.bik` — **анимация пульса, 5 состояний, видео** |
| `heartbeatmask` | widget | маска поверх пульса |
| `health` / `maxhealth` | text | HP / maxHP, шрифт `oskar`, цвет `16746632` (`0xFF9008`) |
| `movepoints` / `maxmovepoints` | text | ОХ / maxОХ, шрифт `oskar`, цвет `65280` (зелёный). Пишет `sub_466820` |

Три стратегии анимации панели (`Monitor::Strategy`, vtable-полиморфизм):
`OpenStrategy` `sub_4679D0`, `SlowCloseStrategy` `sub_467D00`, `QuickCloseStrategy` `sub_467BC0`.
Все три читают глобальное время `dword_70D960` (float), скорость `100.0`, предел
`1093664768` = `0x41300000` = **11.0f** (число кадров-1 берётся из `image->count()−1`).
⚠️ константу `11.0f` **не проверял дизассемблером** — это целочисленный литерал из
псевдокода; перед реализацией прогнать `tools/pe_disasm.py`.

Клик по монитору обрабатывает `GameScreen::sub_4654D0` (слот 12): сравнивает
`child->getTypeName()` с `"personmonitor"` / `"vehiclemonitor"`, находит индекс 0..5 и зовёт
`controller[+20](idx, mode)` = `sub_56E140`, где `mode`: `3` (`dword_70DA78`) → камера к бойцу,
`1` (`dword_70DA58`) → выбрать бойца, `4` (`dword_70DA7C`) → …, `2` (`dword_70DA64`) → …, иначе `0`.

### 4.4 Монитор машины — `VehicleMonitor.txt` (`GameScreen::VehicleMonitor`, `this+140`)

`health` (text, `msg_s`, `0xFE4A28`), `movepoints` (text), `icon` (static 2 состояния,
`car_push.tga`), фон `car.tga`. Регион `485,0,639,66`, `link=right_top`.

### 4.5 Окно сообщений — `MessageWindow.txt` (`GameScreen::MessageWindow`, `this+84`)

`message_box` — **textbox**, шрифт `smallest`, цвет `16746632`, align `left|top`,
`textbox_scrollrequire=0`. Прокрутка: `message_scroll` (static 3), `message_scroll_up/down`
(static 0, звуки `mw_scroll_up`/`mw_scroll_down`). Фон `GameScreen/message.tga`.

⭐ **Уточнение 2026-09-23 (TD-L04, разбор волны ленты):** у окна ДВЕ независимые оси, и
`this+84`-поля (`dword` #21 = min, #22 = max, #24 = target) — это НЕ скролл текста, а
**ВЫДВИЖЕНИЕ окна** (drawer):

* `sub_463200` (ctor): `f21 = y1` (развёрнуто, окно поднято), `f22 = y2` (утоплено, лист
  уезжает за нижний край), старт `f24 = f22` — **окно утоплено**;
* `sub_464BA0` / `sub_4647A0`: цель `f24 ∓ (max−min)·0.5` с клампами — полшага
  развёрнуть/утопить. Те же вызовы — в `sub_4657B0` (зоны `message_up`/`message_down` правого
  столбика `GameScreen.txt`) и в `sub_56A420` (`Num +`/`Num −`, DIK 0x4E/0x4A →
  `byte_70DBD6`/`0x70DBD2`);
* `sub_467620` (кадровый): везёт `f23` к `f24` со скоростью `this+100 = 0x4310F5C3 ≈ 144.96
  px/s`, сдвигает лист вниз (`vtable+96`: НИЖНИЙ край листа уезжает за низ экрана — окно
  прижато к нижнему краю и растёт ВВЕРХ), по пути ПЕРЕЗАДАЁТ регион `message_box`
  (`vtable+204`: видимая высота `this+112 − (f23 − f21)`) — текстбокс НЕ едет с листом, его
  строки прижаты к низу окна. Стоп-точки: утоплено / пол-окна / развёрнуто;
* `sub_56E350` (пост строки): если `f24 == f22` (утоплено) → `sub_464BA0` — **первое
  сообщение уровня поднимает ленту на пол-окна** («по умолчанию уменьшенный размер»); затем
  `sub_464590`: добавить строку и слотом `+220` с кодом `3` **прижать показ к концу**.

Скролл САМОГО ТЕКСТА — построчный, слот `+220` (шаг 1) у textbox'а: стрелки
`message_scroll_up`/`message_scroll_down` левого столбика (`sub_465BD0`: Press (код 2) и
событие 4 скроллят, Leave (10) гасит подсветку `message_scroll`).

Геометрия (640×480): лист `230,215,630,480`, текстбокс `270,240,595,470` (высота 230 px,
`smallest` line height = 14 → **16 строк** развёрнуто, пол-окна ≈ 7 видимых строк), левый
столбик `246,270,261,315`. Лист рисуется ПОД строками `GameScreen` (metal2 `592,358` и
правый столбик `614,385` лежат ПОВЕРХ его края).

### 4.6 Иконки врагов — `GameScreen::EnemyIconMgr` (`this+148`)

Картинки `pictures/interface/gamescreen/enemy_icon.tga` (0x685684) и
`enemy_icon_selected.tga` (0x6856B4). Аналогично `HackVehicleMgr` (`this+152`):
`hv_icon.tga` (0x6856F8), `hv_icon_selected.tga` (0x685724). Отдельного `.txt` у них нет —
иконки создаются кодом (`EnemyIconAsWidget`, 34.6 КБ псевдокода). Инициализация в конце
ctor: `sub_468060(this+148)`, `sub_4681A0(this+152)`.
Ещё в `GameScreen.txt` нет, а в коде есть: `GameScreen/place.tga` и `place_empty.tga`
(0x685F24 / 0x685EF4, xref `sub_4637F0` = ctor монитора) — «пустая ячейка монитора».

### 4.7 Диспетчер кликов `sub_4657B0` (слот 42, 0x4657B0, 1012 байт)

```
onStaticEvent(GameScreen* this, Widget* w):
  # 1) линейный поиск среди 14 hot-виджетов (this+168, шаг 8)
  k = index_of(w in hot[0..13])
  if (k != 14):
      if (w->field_80 == 2) controller->vtable[+4](k)     # sub_56DEE0
      return
  # 2) три «повторяемых» кнопки: reload(0), up_arrow(1), down_arrow(2) — this+276/280/284
  if (w in {reload, up_arrow, down_arrow} as j):
      switch (w->field_80):
        case 2:  w->setState(1)                     # нажата
        case 3:  w->setState(0); controller->vtable[+8](j)   # sub_56DE20 — действие
        case 4:  if (w->field_76 == 0) w->setState(1)        # наведение
        case 10: w->setState(0)                     # уход курсора
      return
  # 3) по имени
  if (w->name == "message_up"   && w->field_80 == 2) { message_control->setState(2); scrollUp();   }
  if (w->name == "message_down" && w->field_80 == 2) { message_control->setState(1); scrollDown(); }
  if (w->name in {"message_up","message_down"} && field_80 in {3,10}) message_control->setState(0)
  if (w->name == "weapon_icon" && !this->field_35_68 && w->field_80 in {2,5})
      controller->vtable[+16]()                     # sub_56E1A0 — описание предмета
```

`w->field_80` — код события виджета: **2 = нажатие ЛКМ, 3 = отпускание/клик, 4 = наведение
курсора, 5 = второй тип нажатия (для `weapon_icon`), 10 = уход курсора**.
⚠️ Смещение 80 у виджета я НЕ подтвердил дизассемблером и не нашёл места записи. Это
единственная существенная дырка в разборе HUD: значения кодов выведены из формы ветвлений
(`case 2` ставит «нажато», `case 3` выполняет действие, `case 4` подсвечивает, `case 10`
гасит), а не измерены. **Лид**: `Widget` слот 34 (`Dialog::sub_45CF30`, 0x45CF30, 356 байт)
— обработчик мыши, там должно быть присвоение.

### 4.8 Кнопка → действие: `GameScreenController::onButton` = `sub_56DEE0` (0x56DEE0)

Vtable контроллера — `GameFormImp` таблица **0x693898** (`GameScreenController`, 8 слотов):

| слот | смещ. | функция | роль |
|---|---|---|---|
| 1 | +4 | `sub_56DEE0` | клик по одной из 14 кнопок HUD (аргумент = `k`) |
| 2 | +8 | `sub_56DE20` | `reload`/`up_arrow`/`down_arrow` (аргумент 0/1/2) |
| 3 | +12 | `sub_56E0A0` | drop предмета на иконку бойца (из `sub_465EC0`) |
| 4 | +16 | `sub_56E1A0` | клик по `weapon_icon` |
| 5 | +20 | `sub_56E140` | клик по монитору бойца/машины `(idx, mode)` |
| 6 | +24 | `sub_56E030` | ? |
| 7 | +28 | `sub_56E060` | ? |

Тело `sub_56DEE0` — прямой `switch (k)`:

| k | виджет | действие |
|---|---|---|
| 0 | `run` | `sub_56CB50(0) ? sub_56B580(form) : sub_56B490(form)` — бег ↔ стоя *(только если боец выбран)* |
| 1 | `sit` | `sub_56CB50(1) ? sub_56B580(form) : sub_56B4E0(form)` — присед ↔ стоя *(только если выбран)* |
| 2 | `special` | `sub_56B700(form)` — режим взлома |
| 3 | `use` | `sub_56B7B0(form)` — режим использования |
| 4 | `eyes` | `sub_56FF10()` — вид из глаз |
| 5 | `roof` | `sub_570080()` — крыши |
| 6 | `journal` | `sub_56B2B0()` — журнал |
| 7 | `endturn` | `*(controller+12) = 6` — состояние сессии «конец хода» |
| 8 | `menu` | `sub_56B350()` — `OptionsDlg` |
| 9 | `visibility` | `sub_56B670(form)` — зоны видимости |
| 10 | `autoshot` | `sub_56B440(form)` *(только если выбран)* |
| 11 | `snapshot` | `sub_56B530(form)` *(только если выбран)* |
| 12 | `aimshot` | `sub_56B3F0(form)` *(только если выбран)* |
| 13 | `backpack` | `sub_56B780(form)` *(только если выбран)* |

`sub_56CB50(0/1)` — предикат «уже бежит / уже сидит»; `sub_56B580` = встать.
`form = controller − 12` (тот же `GameFormImp`, база `BaseForm`).

---

## 5. Клавиатурные хоткеи оригинала — НАЙДЕНЫ

### 5.1 Механизм

Состояние клавиатуры лежит в **двух массивах по 256 байт, индексируемых DIK-скан-кодом**:

* `byte_70DB88[256]` — «клавиша нажата в этом кадре» (edge / just-pressed);
* `byte_70DC88[256]` — «клавиша удерживается» (level / held).

Доказательство базы (не гипотеза): `sub_569D80` (0x569D80) возвращает индекс бойца по цифре и
читает **`byte_70DB8A` … `byte_70DB93`** — это ровно `base+0x02 … base+0x0B` =
`DIK_1 … DIK_0`; и «конец хода» читает `byte_70DBA4` (`base+0x1C` = `DIK_RETURN`) **вместе с**
`byte_70DC24` (`base+0x9C` = `DIK_NUMPADENTER`). Две независимые пары совпадают с DIK
побайтово. Модификаторы читаются из второго массива: `byte_70DCA5` = `0x1D` `LCONTROL`,
`byte_70DD25` = `0x9D` `RCONTROL`, `byte_70DCC0` = `0x38` `LMENU`, `byte_70DD40` = `0xB8` `RMENU`.

Весь игровой ввод — одна функция: **`GameFormDetail::UsualInputManager::update` = `sub_56A420`
(0x56A420, 2483 байта, слот 1 vtable 0x693D3C)**. Есть два соседних менеджера с той же ролью:
`EmptyInputManager` (0x693D30, ввод заблокирован) и `ActivityInputManager` (0x693D48,
ввод во время проигрывания активности). Переключение между ними = модальность геймплея.

### 5.2 Независимое подтверждение из данных

`Scripts/Logic/str_res.txt` (уже в порте, `logic::str_res`), строки 287–303 — подсказки HUD
**содержат клавиши прямым текстом**. Совпадает с кодом во всех проверяемых пунктах:

```
gs_tip_menu        Меню
gs_tip_end_turn    Передать ход (Enter)
gs_tip_run         Бежать (R)
gs_tip_sit         Сидеть (S)
gs_tip_use         Использовать (заж. Alt)
gs_tip_special     Взломать (Заж. H)
gs_tip_reload      Перезарядить (E)
gs_tip_aimshot     Прицельная стрельба (/)
gs_tip_snapshot    Стрельба навскидку (>)
gs_tip_autoshot    Стрельба очередью(<)
gs_tip_visibility  Зоны видимости (Заж. L)
gs_tip_roof        Крыши (Home)
gs_tip_eyes        Вид из глаз (Y)
gs_tip_backpack    Рюкзак (B)
gs_tip_weapon      Оружие в руках (Заж. Ctrl)
gs_tip_ammo        Тип амуниции
gs_tip_journal     Журнал (J)
is_tip_back        Закрыть (Esc)
```
`Tips.txt` (совет №24) добавляет: «Следите за обновлениями в журнале (J)».

### 5.3 Полная таблица хоткеев

| клавиша | DIK | символ в коде | действие | функция |
|---|---|---|---|---|
| `Enter` / `NumEnter` | 0x1C / 0x9C | `byte_70DBA4`, `byte_70DC24` | **конец хода** (если виджет `endturn_hot` видим) | `session->state = 6` |
| `1`…`9`, `0` | 0x02…0x0B | `byte_70DB8A..93` | выбрать бойца 0..8 (`0` → 9) | `sub_569D80` → `sub_56B8F0` |
| `Ctrl`+цифра | 0x1D/0x9D held | `byte_70DCA5`/`byte_70DD25` | `sub_56B830(n)` — камера к бойцу без выбора | |
| `Alt`+цифра | 0x38/0xB8 held | `byte_70DCC0`/`byte_70DD40` | `sub_56B990(n)` | |
| `J` | 0x24 | `byte_70DBAC` | **журнал** | `sub_56B2B0` |
| `M` | 0x32 | `byte_70DBBA` | **игровое меню** (`OptionsDlg`) | `sub_56B350` |
| `Esc` | 0x01 | `byte_70DB89` | отмена текущего режима, снятие выделения; если отменять нечего → **меню** | `sub_56B700`/`sub_56B5D0`/`sub_56B7B0`/`Deselector`/`sub_56B350` |
| `Home` | 0xC7 | `byte_70DC4F` | **крыши вкл/выкл** | `sub_570080` |
| `R` | 0x13 | `byte_70DB9B` | **бег ↔ стоя** | `Switch2Run` / `Switch2Stand` |
| `S` | 0x1F | `byte_70DB88[31]` | **присед ↔ стоя** (по умолчанию) | `Switch2Sit` / `Switch2Stand` |
| `C` | 0x2E | `byte_70DB88[46]` | присед, **если включён `alternate-sit-key`** | тот же |
| `W` | 0x11 | `byte_70DB99` | **встать** (безусловно) | `Switch2Stand` |
| `E` | 0x12 | `byte_70DB9A` | **перезарядка** | `sub_566AD0` → `sub_568A90` |
| `/` | 0x35 | `byte_70DB88[53]` | **прицельный выстрел** (по умолчанию) | `Switch2Aimshot` |
| `.` (`>`) | 0x34 | `byte_70DBBC` | **выстрел навскидку** (всегда) | `Switch2Snapshot` |
| `,` (`<`) | 0x33 | `byte_70DB88[51]` | **очередь** (по умолчанию) | `Switch2Autoshot` |
| `,` / `/` | | | ⚠️ прицельный и очередь **меняются местами** при `alternate-sit-key` | |
| `N` | 0x31 | `byte_70DBB9` | **следующий боец** (`GameFormHeroScroller`) | `sub_56B0E0` + камера |
| `I` | 0x17 | `byte_70DB9F` | **инвентарь** выбранного бойца | `sub_56B270` → `sub_550850` |
| `B` | 0x30 | `byte_70DBB8` | **рюкзак** — переключает флаг (dword #18) на сущности, событие `0x1F` | `sub_51FC00` |
| `[` | 0x1A | `byte_70DBA2` | предыдущий предмет ⛔ (= HUD **`down_arrow`**, см. поправку) | `sub_56EFF0(hero, 1)` |
| `]` | 0x1B | `byte_70DBA3` | следующий предмет ⛔ (= HUD **`up_arrow`**, см. поправку) | `sub_56EFF0(hero, 0)` |
| `Space` | 0x39 | `byte_70DBC1` | **камера к выделенному бойцу** (t = 0.2 с, `0x3E4CCCCD`) | `sub_52B850()[+8]` |
| `C` или `T` | 0x2E / 0x14 | `byte_70DB88[46/20]` | `sub_56AE20` — режим-2 менеджер (см. UNRESOLVED). `T`, если `alternate-sit-key` | |
| `Num +` | 0x4E | `byte_70DBD6` | окно сообщений — **выдвинуть** на полшага (см. §4.5) | `sub_464BA0` |
| `Num −` | 0x4A | `byte_70DBD2` | окно сообщений — **утопить** на полшага | `sub_4647A0` |
| `F5` | 0x3F | `byte_70DBC7` | **быстрое сохранение** | `sub_465200(gs, 0, 1)` |
| `F9` | 0x43 | `byte_70DBCB` | **быстрая загрузка** | `sub_465200(gs, 0, 0)` |
| `L` (**удерж.**) | 0x26 held | `byte_70DCAE` | **зоны видимости** пока держишь | `sub_547CC0(0, on)` |
| `Tab` (**удерж.**) | 0x0F held | `byte_70DC97` | второй оверлей (см. UNRESOLVED) | `sub_547CC0(1, on)` |
| `H` (**удерж.**) | 0x23 held | `sub_56DA30` | модификатор «взлом» (подтверждено `gs_tip_special`) | предикат |
| `Alt` (**удерж.**) | 0x38/0xB8 held | `sub_56DCE0` | модификатор «использовать» (`gs_tip_use`) | предикат |
| `Ctrl` (**удерж.**) | 0x1D/0x9D held | `sub_56D9D0` | модификатор «оружие в руках» (`gs_tip_weapon`) | предикат |
| `Shift` (**удерж.**) | 0x2A/0x36 held | `sub_56DCB0`, `sub_402CF0`, `sub_4BCC20` | модификатор + ускорение камеры | предикат |
| `G` (**удерж.**) | 0x22 held | `sub_56DCD0` | модификатор (не идентифицирован) | предикат |
| `T` (**удерж.**) | 0x14 held | `sub_56DA10` (вместе с Ctrl) | модификатор (не идентифицирован) | предикат |
| колесо мыши | — | `dword_70DA50` (float) | приблизить/отдалить камеру | `sub_56ADE0` / `sub_56AEF0` |
| стрелки, PgUp/PgDn (**удерж.**) | 0xC8,0xD0,0xCB,0xCD,0xC9,0xD1 | `sub_402CF0` | **движение/вращение камеры** | |
| `Backspace`,`Enter`,`Home`,`End`,`←`,`→`,`Del` | | `sub_460BE0` | редактирование текста в `edit`/`multiedit` (журнал) | |
| `Esc`,`Enter`,`Space` | | `sub_45F6F0/7E0/8C0/9A0`, `sub_477230` | подтверждение/отмена в `QuestionBox` и меню | |

### 5.4 `alternate-sit-key` — конфигурационный флаг, о котором проект не знал

`sub_55D7B0` (0x55D7B0) **читает `scripts/version.txt`** и ищет в нём токен
`"alternate-sit-key"`; результат — глобальный `byte_710BF0` (ленивая инициализация под
`dword_710BF4`, вызывается 5 раз внутри `sub_56A420`).

Влияние (все три подтверждены телом `sub_56A420`):

| действие | `alternate-sit-key` выкл (по умолч.) | вкл |
|---|---|---|
| присед | `S` (0x1F) | `C` (0x2E) |
| `sub_56AE20` | `C` (0x2E) | `T` (0x14) |
| прицельный выстрел | `/` (0x35) | `,` (0x33) |
| очередь | `,` (0x33) | `/` (0x35) |
| навскидку | `.` (0x34) | `.` (0x34) |

⚠️ **В шипнутых данных КДР файла `Scripts/version.txt` НЕТ** (проверено `find` по всему
`Data_unpacked`). ⇒ `byte_710BF0` = `false`, действует левая колонка. Для порта: реализовать
левую колонку, флаг — опционально.

### 5.5 Что это значит для порта

Текущие временные клавиши порта (`crates/kdgame/src/level/scene.rs`, ~строки 10787–11061:
`X`/`V`/`M`/`H`/`L`/`B`/`C`/`N`/`U`/`T`/`R`/`F`/`G`/`P`/`Tab`/`WASDQE`) заменяются на таблицу
§5.3. **Конфликты, которые надо развести при замене:**

| клавиша | сейчас в порте | должно быть |
|---|---|---|
| `X` | выстрел | нет такой клавиши; выстрел = режим `/` `.` `,` + клик |
| `V` | граната | нет; граната через слот/курсор |
| `M` | режим | **меню** |
| `H` | медкомплект | **удержание = взлом** |
| `L` | перезарядка | **удержание = зоны видимости**; перезарядка → `E` |
| `B` | бег | **рюкзак**; бег → `R` |
| `C` | присед | **`sub_56AE20`**; присед → `S` |
| `N` | ход | **следующий боец**; конец хода → `Enter` |
| `U` | использовать | **удержание `Alt`** |
| `T` | выбор бойца | цифры `1..9`, `0` и `N` |
| `WASD` | камера | `W` = встать (!); камера — стрелки + PgUp/PgDn |
| `E`/`Q` | камера вверх/вниз | `E` = **перезарядка** |

---

## 6. Открытие/закрытие экранов и модальность

Разобрано **частично**.

* Синглтон сессии: `sub_54F5D0()` → `dword_70FDE0`; `sub_54F530(session)` → «данные формы»
  (в `sub_56A420` это `v1`: `+40` флаги, `+48` выделенная сущность, `+24` состояние сессии
  (`= 6` — конец хода), `+52` контейнер бойцов, `+168 + 8i` — 6 мониторов, `+252` счётчик).
* Открытие экрана — метод сессии, каждый ставит `session[+4] = &<Dlg>::vftable` и зовёт общий
  «показать»:

| функция | экран | vtable-стаб |
|---|---|---|
| `sub_550960` | **JournalScreen** | `sub_58CC50(&unk_70FDB4)`, событие `0xE` payload `4` |
| `sub_550850(hero,…)` | **InventoryScreen** | `sub_589A80(&unk_70FDB4)`, событие `0xE` payload `5` |
| `sub_550410(item)` | **DescriptionScreen** | ``anonymous namespace'::DescDlg``, `sub_54F8F0` |
| `sub_550AC0` | **OptionsDlg** (игровое меню) | ``anonymous namespace'::OptionsDlg``, `sub_54FBC0` |

* Транспорт: `sub_50F660(sub_52B9D0(), 0, 0xE, &screenId)` — постановка **события `0xE`**
  («сменить экран») в конечный автомат приложения с полезной нагрузкой = id экрана
  (`4` = журнал, `5` = инвентарь). Плюс **`sub_522510(0)`** — судя по паре с `sub_522570` в
  `sub_570080` (крыши), это переключатель подсистемы рендера/симуляции: **аргумент `0`
  ставится ровно перед открытием экрана**, т.е. мир под открытым экраном перестаёт
  обновляться/рисоваться.
* `sub_54FBC0` (общий «show modal»): пишет `form[+12] = arg`, `form[+8] = 1` (флаг «активна»),
  затем `sub_4816D0(7)`, `sub_480610(mgr, form+4)` и `sub_4807E0(mgr, 1 или 2)` — 1, если
  аргумента нет, 2, если есть. Это регистрация формы у менеджера и переход в режим 1/2.
* Тик HUD `GameScreen::sub_467360` (слот 37) возвращает `1` («живу») или `0` («закрыться»,
  когда `this[145] != 0`) и перед этим прячет себя `this->vtable[8](off_6F2C68)`.

**UNRESOLVED**: сам стек (кто хранит текущий экран, LIFO ли это, что происходит с
`GameScreen` под открытым инвентарём). Лид: приёмник события `0xE` — `sub_52B9D0()` и
`sub_50F660` (0x50F660), а также `BaseForm` (5 слотов, все `_purecall`) и его наследники
`GameFormImp`/`InventoryFormImp3`/`ShopFormImp`/`HMForm`/`PanicForm` — это и есть «контроллеры
экранов», по одному на экран.

---

## 7. Остальные пять экранов

### 7.1 `InventoryScreen` (0x6864C4) — `InventoryScreen.txt`, 800×600, фон `InventoryScreen/inventory.tga`

Контроллер: `InventoryFormImp3` (`InventoryScreenController` → `BaseForm`).
Слоты предметов — из `InventorySlots.txt` (§3.5), перетаскивание — `DragDropManager`.

| виджет | тип | источник значения |
|---|---|---|
| `hero_portrait` | widget | портрет из `pictures/interface/portraits/` |
| `hero_name` | text (`msg_s`) | имя бойца |
| `hero_rank` | text (`mila_s`), регион `0,0,0,0` | звание (регион нулевой ⇒ скрыт в 1.64) |
| `info` | button | открыть `HeroInfoScreen`; tip `is_tip_info` |
| `dismiss` | button | выгнать бойца; tip `is_tip_dismiss` |
| `back` | button | закрыть (tip `is_tip_back` = «Закрыть (Esc)») |
| `unload` | button | разрядить оружие; tip `is_tip_unload` |
| `prev_hero` / `next_hero` | button | листание бойцов |
| `ground_to_left` / `ground_to_right` | static 3 | прокрутка кучи на земле |
| `experience` | text | текущий опыт |
| `next_level` | text | опыт до следующего уровня |
| `level` | text | уровень |
| `level_up_points` | text | нераспределённые очки |
| `strength`…`health` (8 шт.) | text, align `right` | **текущие** параметры: сила, ловкость, реакция, точность, интеллект, механика, зрение, здоровье |
| `maxstrength`…`maxhealth` (8) | text, align `left` | **максимумы** тех же |
| `<param>_flash_minus` / `_flash_plus` (16 кнопок) | button | распределение очков уровня |
| `<param>_place` (8) | static, `static_states=0` | подпись-место (невидимый статик с текстом) |
| `shock_res` / `electric_res` / `fire_res` | text, `0%` | сопротивления |
| `move` | text, `000/000` | очки хода тек./макс. |
| `moral` | text, `000/000` | мораль тек./макс. |
| `weight_diagram` | static, **11 состояний** | шкала нагрузки `weight01.tga`…`weight10.tga`; tip `is_tip_weight_diagram` |
| `weight` | text, `00/00` | вес/лимит |
| `money` | text | деньги; tip `is_tip_money` |
| `max` | static, states 0, регион `0,0,0,0` | служебный |

Цвет всех текстов — `16666600` = `0xFE5C68`; шрифт `msg_s`.

### 7.2 `HeroInfoScreen` (0x685174) — 500×600, фон `HeroInfoScreen/heroscreen.tga`

Всего 3 виджета: `ok` (button), `portrait` (widget), **`content` (textbox**, шрифт `smallest`,
цвет `65280`, align `wide|top`, регион `148,62,427,506`). Текст биографии бойца.

### 7.3 `DescriptionScreen` (0x684E64) — 611×480, фон `DialogScreen/description.tga`

Открывается `sub_550410(session, item)`; из HUD — кликом по `weapon_icon`
(`sub_56E1A0` → `sub_516A10(hero, 2047)` = предмет в руках).

| виджет | тип | источник |
|---|---|---|
| `image_place` | widget `41,20,241,221` | картинка предмета |
| `text_place` | widget `300,29,562,440` | область текста |
| `name` | text `mila_b`, цвет `5353334`, hcenter\|top | название предмета |
| `left` | text `mila_s`, align `right\|top` | **левая колонка — названия характеристик** |
| `right` | text `mila_s`, align `left\|top` | **правая колонка — значения** |
| `text` | text `mila_s`, align `wide\|top` | описание |

Паттерн «`left` = подписи справа-выровнены, `right` = значения слева-выровнены» повторяется
в `DatabaseSheet` — это общая двухколоночная карточка предмета.

### 7.4 `JournalScreen` (0x686AC4) + `JournalScreen::Sheet` (0x686B74)

Экран: 713×574, фон `JournalScreen/journal.tga`. Контроллеры — `JournalScreen::Controller`
(→ `JournalFormImp3`) и `JournalScreen::SheetController`; есть `JournalScreen::HotLineControl`.

| виджет | тип | источник |
|---|---|---|
| `power` | button, **полигон 8 вершин** | выход из журнала |
| `database` / `journal` / `navigation` | static, полигоны 8/8/10 вершин, звук `journal_button_selected` | **переключение вкладок** |
| `database_update` / `journal_update` / `navigation_update` | static 3 | индикаторы «есть обновления» |
| `up` / `down` / `left` / `right` | button, полигоны 5 вершин | прокрутка |
| `hot_line` | text `msg_s`, цвет `1881123` | бегущая строка; данные из **`Scripts/interface/HotLine.txt`** (строка 0x6869C8) |

**Четыре листа** — потомки `JournalScreen::Sheet`, каждый со своим `.txt`
(⚠️ бриф называет `JournalSheet.txt` вкладкой — на самом деле это лист *записей игрока*):

1. **`JournalSheet.txt`** → класс `JournalSheet` — редактируемые заметки:
   `newtheme`/`deltheme`/`newentry`/`delentry` (static 3), `theme_name` (text) и
   **`theme_edit` (edit**, `edit_length=100`, каретка `JournalScreen/…`), `theme_number`
   и `entry_number` (text `00/00`), **`content` (textbox)** + **`content_edit` (multiedit)**,
   `ok`/`cancel` (static 3), `back` (widget, полигон 26 вершин).
2. **`DatabaseSheet.txt`** → `DatabaseSheet` — база данных, 4 раздела-кнопки
   `outfit`/`tech`/`forces`/`people` (static 3); `section` (text), `image_place` (widget),
   `name` (text `smallest`, цвет `65280`), `left`/`right` (двухколоночная карточка),
   `text` (textbox). Баннеры разделов: `pictures/interface/Banners/Tech|Forces|People/`
   (0x686A2C / 0x686A50 / 0x686A74).
3. **`NavigationSheet.txt`** → `NavigationSheet` — карты: `localmap` / `citymap`
   (static 2), `name` (text), `level_map` (widget `130,117,575,427`),
   фон `JournalScreen/navigation_back.tga`. Данные:
   `pictures/interface/JournalScreen/Levels/` (0x686968),
   `…/Levels/Flags/` (0x686928), `…/Levels/Places/` (0x687158, xref `sub_46E790`),
   таблица флагов `Scripts/interface/Flags.txt` (0x686994).
4. **`NewsSheet.txt`** → `NewsSheet` — новости: `channel` (text), `image_place` (widget),
   `content` (textbox). Картинки `pictures/interface/JournalScreen/News/` (0x686A04).

Названия эпизодов для навигации — в `str_res.txt`: `js_episode0..3` («Нижний город»,
«Верхний город», «Небесный город», «Орбитальная станция»).

⇒ **Ответ на вопрос брифа «5 вкладок»: вкладок ТРИ** (`database`, `journal`, `navigation`),
а `.txt`-файлов листов четыре, потому что `JournalSheet.txt` — это содержимое вкладки
`journal`, а не отдельная вкладка. Пятого нет.

### 7.5 `TradeScreen` (0x68907C) — только каркас (логика торговли — у другого агента)

800×600, фон **`InventoryScreen/trade.tga`** (тот же каталог, что у инвентаря).
Контроллер `TradeScreenController` → `ShopFormImp`. Слоты — `TradeSlots.txt`.
Экран — расширенная копия `InventoryScreen`: `unload`, `back`, `prev_hero`, `next_hero`,
`ground_to_left/right`, `weight_diagram` (11 состояний), `weight`, `hero_money`,
`hero_name`, `hero_rank`, `max` — те же имена, те же регионы, те же картинки.

Добавлено торговое:

| виджет | тип | источник |
|---|---|---|
| `trader` | widget `84,394,194,523` | портрет торговца |
| `guns`/`ammo`/`equip`/`gren`/`armor` | static 3 | фильтр категории; tips `ts_tip_guns/ammo/equip/gren/armor` |
| `commodity` | text `msg_s`, цвет `65280`, align `right\|bottom` | название/список товара |
| `quantity` | text | количество; tip `ts_tip_quantity` |
| `cost` | text | цена покупки; tip **`ts_tip_rank`** ⚠️ (в данных подставлен `ts_tip_rank` = «Требуемое звание», хотя есть неиспользуемый `ts_tip_cost` = «Стоимость») |
| `sale_cost` | text | цена продажи; tip `ts_tip_sale_cost` |
| `buy` / `sell` | button | купить / продать |
| `up_buy` / `down_buy` | button (только `button_image_pushed`) | листание списка покупки |
| `up_sell` / `down_sell` | static 3 | листание списка продажи |
| `description` | **textbox** `201,455,355,572` | описание выбранного товара |
| `hero_money` | text | деньги бойца; tip `is_tip_money` |

---

## 8. Строки подписей — сопоставление ключей

| источник | что там | как связано с виджетами |
|---|---|---|
| **`Scripts/Logic/str_res.txt`** (340 строк, CP1251, уже в порте `logic::str_res`) | всё UI-текстовое | Колонка `tip` виджета = **ключ** в `str_res`: `gs_tip_*` → `GameScreen.txt`, `is_tip_*` → `InventoryScreen.txt`, `ts_tip_*` → `TradeScreen.txt`, `mm_tip_*` → `MainMenu.txt`. Проверено: **все 18 ключей из `.txt` шести экранов есть в `str_res`**, лишних два (`ts_tip_cost`, `js_episode*`). Плюс диалоги `mm_quit`, `mm_resaving`, `mm_exitfromgame`, `mm_gamesaved` для `QuestionBox` (`mm_quit` явно используется в `GameScreen::sub_467360`) |
| **`Scripts/interface/Tips.txt`** | 24 совета, **одна колонка, без ключей** | пул для `TipOfTheDay.txt` (`OptionsScreen::TipOfTheDay`), выбор по индексу |
| **`Scripts/pol/locale*.txt`** | — | ⚠️ **не проверял**: в `Scripts/` есть каталог `pol/`, но времени на него не осталось. UNRESOLVED |
| `text_text` в самом `.txt` | значения-плейсхолдеры (`0`, `00/00`, `Hero Name`, `content`) | это **не** локализация, а стартовое значение поля до первого апдейта |

---

## 9. Формулы и константы

| что | значение | адрес | подтверждено |
|---|---|---|---|
| выдвижение окна сообщений | цель `f24 ± (max − min) * 0.5`, кламп в `[min, max]` | `0x464BA0`, `0x4647A0`, `0x4657B0`, `0x56A420` | псевдокод ×4 независимо. **Кандидат в `gold`** |
| скорость выдвижения ленты | `this+100 = 0x4310F5C3 ≈ 144.96 px/s`, dt от `dword_70D960` | `0x467620` | псевдокод |
| построчный скролл текста ленты | textbox-слот `+220`, шаг `1`, код `3` = прижать к концу | `0x465BD0`, `0x464590` | псевдокод |
| время «камера к бойцу» | `0x3E4CCCCD` = `0.2f` | `0x56A420`, `0x56E140` | целочисленный литерал (безопасно) |
| предел анимации монитора | `1093664768` = `0x41300000` = `11.0f` | `0x4679D0`, `0x467BC0`, `0x467D00` | ⚠️ **нужен `pe_disasm`** перед реализацией |
| скорость анимации монитора | `× 100.0` от `dword_70D960` (текущее время, float) | там же | ⚠️ то же |
| смещение i-го монитора по Y | `i * (region.bottom − region.top + 2)`, i = 0..5 | `0x461C70` | псевдокод |
| маска статусов | bit0 = `electric`, bit1 = `shock`, bit2 = `flame` | `0x466550` | тело |
| индекс кнопки HUD | `k = (fieldOffset − 168) / 8`, 0..13 | `0x4657B0`, `0x466610` | две независимые функции |
| DIK-база клавиатуры | `byte_70DB88` (edge), `byte_70DC88` (held), по 256 | `0x56A420`, `0x569D80` | 4 независимых совпадения с DIK (`1..0`, `Enter`+`NumEnter`, `F5`/`F9`, `Ctrl`/`Alt`) |

---

## 10. Спека — таблица будущих строк реестра

| `rva_fn` | `ours` | `role` | `verified` | **откуда зовётся** |
|---|---|---|---|---|
| — (данные) | `logic::menu::Screen::load` *(есть)* | расширить парсер `interface/*.txt`: полигональный `region`, колонки `textbox_*`/`edit_*`/`multiedit_*`, `link` | `test` | `core/menu.rs` (уже вызывается из `shell/scenes.rs`) |
| `0x4BB100` | `logic::widget::Widget::hit_test` | point-in-polygon по `region` (4 числа = прямоугольник, >4 = многоугольник) | `test` | `shell/app.rs::App::input` → `Screen::pick` |
| — | `logic::widget::Anchor::resolve` | `link` = `left_bottom`/`right_bottom`/`left_top`/`right_top` → сдвиг координат от угла реального окна | `test` | `level/scene.rs::GameScene::layout_hud` |
| `0x48C370` | `logic::widget::WidgetKind::parse` | строка типа → enum из 9 значений | `test` | `Screen::load` |
| `0x4BC060` | `logic::widget::Static::set_state` | индекс состояния → текущая картинка; кламп по `len` | `gold` (эмулятор, 35 байт) | все апдейтеры HUD |
| `0x48A730` | `logic::menu::Screen::widget` *(есть)* | поиск виджета по имени | — | везде |
| `0x45CE40` | `logic::widget::Dialog::on_child_event` | `button`→`on_button`, `static`→`on_static` | `test` | `shell/app.rs::App::input` |
| `0x461C70` | `level::hud::Hud::new` | построить HUD из `GameScreen.txt`, разложить 14 пар кнопок, 6 мониторов, `MessageWindow`, `VehicleMonitor` | `test` | `level/scene.rs::GameScene::new` |
| `0x4657B0` | `level::hud::Hud::on_static_event` | клик по статику: 14 кнопок → `on_button(k)`, 3 повторяемых → `on_repeat(j)`, `message_up/down`, `weapon_icon` | `test` | `shell/app.rs::App::input` |
| `0x56DEE0` | `level::hud::HudController::on_button` | `switch(k)` из §4.8 — 14 действий | `test` | `Hud::on_static_event` |
| `0x56DE20` | `level::hud::HudController::on_repeat` | 0 = перезарядка, 1/2 = предыдущий/следующий предмет в руках | `test` | `Hud::on_static_event` |
| `0x56E1A0` | `level::hud::HudController::on_weapon_icon` | открыть `DescriptionScreen` предмета из слота `2047` | `test` | `Hud::on_static_event` |
| `0x56E140` | `level::hud::HudController::on_monitor` | `(idx<6, mode)`: 1 = выбрать бойца, 3 = камера к бойцу | `test` | `Hud::on_child_event` |
| `0x466550` | `level::hud::Hud::set_body_state` | 4 состояния частей тела + маска `electric/shock/flame` | `gold` | `logic::damage` → `GameScene::sync_hud` |
| `0x466820` | `level::hud::Monitor::set_movepoints` | `itoa` → текст виджета `movepoints` | `test` | `logic::movepoints` → `GameScene::sync_hud` |
| `0x466B30` | `level::hud::Hud::set_weapon` | `weapon_icon` (загрузка `<имя>.tga`) + текст `ammo_desc` | `test` | `logic::unit_inv` → `GameScene::sync_hud` |
| `0x466610` / `0x4649D0` | `level::hud::Hud::set_toggle` / `get_toggle` | состояние k-й кнопки-переключателя | `test` | `on_button`, `sub_570080`-аналог |
| `0x464BA0` / `0x4647A0` | `level::hud::MessageWindow::{expand,collapse}` | цель выдвижения `f24 ∓ (max−min)*0.5` с клампом | **`gold`** | `Hud::on_static_event`, `Input::update` (Num±) |
| `0x465BD0` | `level::hud::MessageWindow::on_static_event` | левые стрелки: скролл текста на строку + подсветка `message_scroll` | `test` | `Hud::on_static_event` |
| `0x467620` | `level::hud::MessageWindow::tick` | анимация выдвижения (~145 px/s) + сжатие текстбокса | `test` | (порт: мгновенные ступени) |
| `0x4679D0` / `0x467BC0` / `0x467D00` | `level::hud::Monitor::{Open,QuickClose,SlowClose}Strategy::tick` | анимация выезда панели бойца | `test` | `GameScene::update` |
| `0x56A420` | `level::input::UsualInputManager::update` | **вся клавиатура геймплея** — таблица §5.3 | `test` | `shell/app.rs::App::input` (заменяет временные клавиши `scene.rs:10787..11061`) |
| `0x569D80` | `level::input::hero_digit` | цифра `1..9`,`0` → индекс бойца 0..8, 9 | `test` | `UsualInputManager::update` |
| `0x55D7B0` | `logic::config::alternate_sit_key` | чтение `scripts/version.txt` (файла нет ⇒ `false`) | `test` | `UsualInputManager::update` |
| `0x550960` / `0x550850` / `0x550410` / `0x550AC0` | `level::screens::Session::open_{journal,inventory,description,menu}` | открытие экрана: событие `0xE` + payload, `sub_522510(0)` = стоп мира | `none` | `HudController::on_button`, `UsualInputManager::update` |
| — | `level::screens::ScreenStack` | ⛔ **НЕ готово к реализации** — приёмник события `0xE` не разобран (см. §11) | — | **нет ответа** |
| `0x467360` | `level::hud::Hud::tick` | тик HUD: закрыться при `field_145`, обработка `mm_quit`, пометка «грязных» иконок при смене боевого режима (`sub_5C3800`) | `test` | `GameScene::update` |
| — | `logic::str_res::tip` *(есть)* | `tip`-ключ виджета → строка подсказки | — | `Hud::draw_tooltip` |

---

## 11. Что НЕ разобрано (UNRESOLVED)

1. **Стек экранов и модальность.** Знаю транспорт (`sub_50F660(sub_52B9D0(), 0, 0xE, &id)`,
   id 4 = журнал, 5 = инвентарь) и что перед открытием вызывается `sub_522510(0)`.
   Не знаю: кто хранит текущий экран, LIFO ли, что происходит с `GameScreen` под инвентарём.
   **Лид**: `sub_50F660` (0x50F660), `sub_52B9D0`, класс `BaseForm` (5 слотов, 4 из них
   `_purecall`) и его пять наследников — `GameFormImp`, `InventoryFormImp3`, `ShopFormImp`,
   `HMForm`, `GameFormDetail::PanicForm`. Проверять их слот 1/2/3 (`show`/`hide`/`update`).
2. **`Widget::field_80` — код события (2/3/4/5/10).** Значения выведены из формы ветвлений в
   `sub_4657B0`, места записи не нашёл (грепал `+ 80) =` по всему `index_src` — 30 попаданий,
   ни одного в диапазоне виджетов `0x45B000–0x45E000` / `0x4BA000–0x4BC500`).
   **Лид**: `Dialog::sub_45CF30` (0x45CF30, слот 34, 356 байт) — обработчик мыши;
   `WidgetMouseFocus` (0x68A48C).
3. **Клавиша `Y` («Вид из глаз»).** `str_res` обещает `Y`, но `byte_70DB9D`/`byte_70DC9D`
   (arr1/arr2 индекс 0x15) **не встречаются нигде в образе**. Проверено скриптом по всему
   `index_src`. Либо подсказка устарела с 1.62, либо переключение обрабатывается вне
   `byte_70DB88` (третий массив/другое устройство). **Лид**: `sub_56FF10` (действие
   кнопки `eyes`) — посмотреть его вызывающих.
4. **`sub_547CC0(1, Tab_held)`** — второй рендер-оверлей. Первый (`0`) точно «зоны видимости»
   (совпадает с `gs_tip_visibility` «Заж. L»). Про `Tab` в подсказках ничего.
   **Лид**: `sub_401EB0(renderer, on, id)`.
5. **`sub_56AE20`** (клавиша `C`, при `alternate-sit-key` — `T`). Ставит режим `2`, зовёт
   `sub_466650(gameScreen, 0)`, работает через `sub_568180(form+52, entity)`.
   Тип менеджера не определён. **Лид**: `sub_466650` и кто ещё ставит `*(this+4) = 2`.
6. **`sub_51FC00` (клавиша `B`, «Рюкзак»)** — переключает поле dword #18 сущности и шлёт
   событие `0x1F`. Что именно означает поле — не выяснил (`sub_516C40` — парный геттер,
   он же гейтит `[`/`]`).
7. **`Scripts/pol/locale*.txt`** — не открывал вообще. Бриф просил сопоставить; времени нет.
8. **`Widget` слоты 3..9, 14..32, 35..36** — назначение не установлено (аксессоры региона,
   родителя, шрифта). На реализацию HUD не влияет, но понадобится для полного `Widget`.

---

## 12. Опровергнутые записи проекта

1. **«Роадмап говорит 800×600»** — неверно как общее утверждение. `GameScreen` = **640×480**,
   `InventoryScreen`/`TradeScreen`/меню = 800×600, ещё 8 разных размеров у остальных экранов.
   Единого разрешения интерфейса в движке нет; HUD прибивается к углам через колонку `link`.
2. **«Типы виджетов на всём наборе: `static` 132, `text` 65, `button` 61, `widget` 60»** —
   подсчёт неполон. Движок знает **девять** типов (`sub_48C370`), и в шести разобранных
   экранах реально встречаются ещё `textbox`, `edit` и `multiedit`. Реализация только четырёх
   типов оставит пустыми окно сообщений, биографию бойца, описание товара и весь журнал.
3. **`region` — не всегда прямоугольник.** Бриф молчаливо предполагает 4 числа. В журнале
   регионы до **26 вершин**; хит-тест обязан быть полигональным.
4. **`JournalScreen` — не «5 вкладок».** Вкладок три (`database`, `journal`, `navigation`);
   `JournalSheet.txt` — содержимое вкладки `journal`, а не отдельная вкладка.
   Файлов листов четыре, потому что `DatabaseSheet` и `NewsSheet` — разные листы одной
   области, а `NewsSheet` вообще не имеет собственной вкладки-кнопки на `JournalScreen.txt`.
5. **Клавиши порта угаданы почти все неверно, и хуже — с коллизиями.** `M`, `H`, `L`, `B`,
   `C`, `N`, `T`, `W`, `E` в оригинале означают другое (§5.5). Особенно опасны `L` (в порте
   перезарядка, в оригинале — удержание для зон видимости) и `B` (в порте бег, в оригинале —
   рюкзак).
6. **Существует конфигурационный флаг `alternate-sit-key`** из `scripts/version.txt`, который
   переставляет четыре клавиши. Файла в шипнутых данных КДР **нет**, но код его читает — это
   объясняет, почему в разных источниках по игре встречаются разные раскладки.
7. **`GameScreen.journal` рисует Bink-видео как состояние статика** (`static_image2 =
   binks-kdr/sign.bik`), и `PersonMonitor.heartbeat` — тоже (`binks-kdr/heartbeat0.bik`,
   5 состояний). ⇒ движок виджетов умеет ролики в качестве «картинки состояния»; порт,
   рисующий только `.tga`, потеряет пульс бойцов и мигающий значок журнала.

---

# Поправки реализатора (блок 4, 2026-08-11)

Всё ниже проверено `tools/pe_disasm.py` при переносе; псевдокод из корпуса читался только как
подсказка. Правки к разделам выше НЕ вносил — оставил их как есть, чтобы ссылки не поехали.

## 1. 🔴 §2.3 и §4.7 неверны: `sub_466610` пишет состояние в `base[k]`, а не в `hot[k]`

Заметка описывает `0x466610` как `if (hot[k]->isVisible()) hot[k]->setState(state)`. Байты:

```asm
0x0046661a  mov ecx, [esi + edi*8 + 0xa8]   ; hot[k]  -- у НЕГО спрашивают isVisible (слот 26)
0x00466623  mov eax, [eax + 0x68]
0x00466626  call eax
0x0046662a  je  0x46663b
0x0046662f  mov ecx, [esi + edi*8 + 0xa4]   ; base[k] -- ЕМУ ставят состояние
0x00466636  call 0x4bc060
```

Это важно: у шести из четырнадцати `hot`-виджетов `static_states = 0`, картинок нет вовсе, и по
описанию заметки половина переключателей HUD была бы мёртвой.

## 2. 🔴 Пропущен второй сеттер — `sub_464830`, и это половина «включено/выключено»

В разборе его нет. `0x464837..0x46485E`:

```asm
cmp byte [ebp+0xc], 0
mov ecx, [edi + esi*8 + 0xa4]   ; base[k]
jne .on
push 2                          ; выключено -> серая картинка (run_gray.tga)
jmp .set
.on: push 0                     ; включено   -> ПУСТАЯ колонка static_image0
.set: call 0x4bc060
mov ecx, [edi + esi*8 + 0xa8]   ; hot[k]
push [ebp+0xc]
call [eax + 0x64]               ; слот 25 = SetEnabled
```

⇒ у кнопки ТРИ вида, и колонки шипнутых данных ложатся на них ровно: `static_image0` пусто
(включена и не нажата — виден гравированный значок самой `metal.tga`), `static_image1` — горит,
`static_image2` — серая. Парный `sub_4647E0` (`this + 276 + 4j`) делает то же для `reload` /
`up_arrow` / `down_arrow`.

⚠️ **Порядок вызовов важен и контринтуитивен.** `sub_571D00` (выделили бойца) зовёт четыре
`sub_464830`, а ПОТОМ четыре `sub_466610` — и переключатель затирает серую картинку. Значит на
пути ВЫДЕЛЕНИЯ серый `run_gray` не показывается никогда. Что это не ошибка чтения, доказывает
`sub_56BEC0` (сняли выделение): там те же два вызова идут в ОБРАТНОМ порядке, и серый остаётся.

## 3. ✅ §4.2 «head/body/hands/legs — 4 состояния» дополнено: найден источник чисел

`sub_571B50` (в §4.2 упомянут только как вызывающий) — это и есть заполнитель массива:

```
st[0..3] = f(sub_515D60(person, zone)) для zone = 1 head, 2 body, 3 hands, 4 legs
f(n): n <= 1 -> 1 ; n <= 5 -> 2 ; n <= 15 -> 3 ; иначе 4
```

Пороги дизассемблированы (`0x571BC8 cmp ecx,1`, `0x571BD6 cmp ecx,5`,
`0x571BE6 cmp ecx,0xf` + `setg`). `sub_515D60(this, a2) = *(this + 23 + a2)` — тот же пятидвордовый
блок `pool+23..+27`, который порт уже моделирует как `StatPenalties`.

⚠️ **Состояния `4` не существует**: `static_states = 4`, колонки `static_image0..3`, и
`Static::SetState(4)` отбрасывается собственной проверкой границ. Верхняя ступень счётчика
недостижима в самом оригинале.

Маска: `sub_516DF0(person, 2) -> бит 1 shock`, `(…, 4) -> бит 0 electric`, `(…, 6) -> бит 2 flame`;
2/4/6 — это коды `DamageType` `shock`/`electric`/`flame`.

## 4. ✅ §4.2 «`aimshot_mp` — стоимость выстрела»: найден и цвет

`sub_55E4B0` собирает запись для `sub_4668F0`: текст + цвет, где цвет = `65280` (зелёный), если
`mp >= цена ИЛИ sub_5C3800() != 0` (то есть ВНЕ боя), иначе `16711680` (красный).

## 5. ✅ §4.2 «`weapon_icon` — картинка грузится по имени»: имя и префикс прочитаны

Префикс — `off_6F2E38[0]` = `"pictures/interface/inventory/"` (прочитан из образа), имя —
`sub_537FC0(item) = item + 64`. По данным это колонка **`item_model`**: у `amc4` она
`weapons/maca`, и файл `Pictures/Interface/Inventory/WEAPONS/maca.tga` существует, тогда как его
`item_shader` (`weapons/amcmk4`) файла не имеет вовсе. Картинка ставится через `SetImage` (слот 19)
и ЦЕНТРИРУЕТСЯ: регион виджета ужимается до размера картинки (`sub_4BA8C0`).

## 6. ⚠️ §5.5 «`X` — нет такой клавиши, `V` — нет» — принято с одним исключением

`X` убран (Ctrl+клик — родной путь оригинала, порт его уже разрешает). `V` **оставлен**: бросок
гранаты в оригинале начинается с панели через `GrenadeThrowManager`, которого в порте нет, и снятие
клавиши сделало бы гранаты недостижимыми. Записано в `KNOWN_DIVERGENCES.md` как единственная
осознанная «добавка вместо замены».

---

## ⛔ Поправка 2026-08-14 (внесена при закрытии F5): соответствие клавиш `[`/`]` HUD-стрелкам было обратным

В §5.3 стояло «`[` … (= HUD `up_arrow`)» и «`]` … (= HUD `down_arrow`)». Аргументы
`sub_56EFF0(hero, 1)` / `sub_56EFF0(hero, 0)` названы верно, а привязка к виджетам — нет.

`docs/audit/recon-keyboard-bindings.md` даёт отображение «случай → аргумент» дважды и оба раза
согласованно: §2.2 — «`[` … дубль **виджета 2**», «`]` … дубль **виджета 1**»; §3.2 —
«`sub_56DE20` (слот 2): case **1** → `sub_56EFF0(e,0)`, case **2** → `sub_56EFF0(e,1)`».

⇒ **виджет 1 (`up_arrow`) = СЛЕДУЮЩИЙ предмет, виджет 2 (`down_arrow`) = ПРЕДЫДУЩИЙ.**
Обе стороны — `[ВЫВ]` (псевдокод), но keyboard-разведка цитирует само отображение case→аргумент,
а этот отчёт его не показывал: «= HUD `up_arrow`» читалось как естественное допущение
«вверх = назад». Порядок полей конструктора (`276=reload`, `280=up_arrow`, `284=down_arrow`,
§4.x) под подозрение не попадает — если бы ошибка была там, она примирила бы оба отчёта.

Порт с 2026-08-14 (`69a3f3b`) следует keyboard-разведке; проигравшая версия оставлена в
док-комментарии `hud::repeat_action`, чтобы следующий агент не «починил» её обратно.
