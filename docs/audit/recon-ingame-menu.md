# Recon: игровое меню с уровня (клавиша `M` / виджет 8)

Один вопрос — один агент. Кода не писал, `crates/` не трогал.
Разметка: **[ДИЗ]** — дизассемблер (`tools/pe_disasm.py`), **[ДАН]** — файлы игры,
**[ВЫВ]** — вывод из псевдокода Hex-Rays (гипотеза).

---

## 0. Ответ одним абзацем

По `M` открывается **тот же самый класс `OptionsScreen`**, что и из главного меню, но
**другой экземпляр**: он принадлежит `GameScreen` (экран уровня) и создаётся лениво в
`sub_465160`. Набор кнопок выбирает **режим `OptionsScreen+156`**, который ставится
`sub_4807E0(mode)`: `0` = «чистые опции» (`ok`/`cancel`, стартовая вкладка `Video`),
**`1` = внутриигровой** (`back`/`exit`/`save`/`load`, `ok`/`cancel` спрятаны, стартовая
панель — `TipOfTheDay`), `2` = «загрузка сохранения» (вкладки спрятаны, только список
`SaveLoad` + `ok`/`cancel`). Экземпляр `GameScreen` создаётся сразу с `mode = 1` **[ДИЗ]**
и при каждом открытии ему заново ставят `1` (потому что `M` зовёт открывалку с `NULL`)
**[ДИЗ]**. Пока меню открыто, `FormMgr::pump` (`sub_54F6E0`) **не тикает игровую форму
вообще** — тикается только оверлей-диалог `OptionsDlg`, а наверх рапортуется «ход не
закончен» ⇒ **логика уровня стоит**. Мир при этом продолжает рисоваться: рамка
`OptionsScreen` — 471×420 по центру, своего рендер-слота у неё нет, `Clear` в чёрный (как
у `HiddenMovementScreen`) не делается. `back` = вернуться на уровень, `exit` = вопрос
«Завершить игру и выйти в главное меню?» и, при «да», снос всего `GameScreen`.

---

## 1. Цепочка открытия (каждый шаг — дизасм)

```
DIK 0x32 'M' -> sub_56A420 (GameFormDetail::UsualInputManager)   ─┐
виджет 8     -> sub_56DEE0 (GameFormImp::onWidget) case 8         ─┴─> sub_56B350
```

`sub_56B350` **[ДИЗ]** (`0x56B350..0x56B3EB`):

| адрес | инструкции | смысл |
|---|---|---|
| `0x56B373` | `push 0` ×5; `call 0x47B760`; `add esp,0x14` | `MenuMgr::ic_State::set(0, nullptr×4)` — сброс строки подсказок |
| `0x56B385` | `push 0` ; `call 0x54F5D0` ; `mov ecx,eax` ; `call 0x550AC0` | `FormMgr::enter_options(mgr, **NULL**)` |
| `0x56B393` | ленивое `new(4)` -> `sub_481690` | синглтон `Screens` (`dword_70D7B8`) |
| `0x56B3CB` | `push 1; push 8; call 0x481B90; mov ecx,eax; call 0x466610` | `GameScreen`: пара HUD-виджетов №8 -> состояние 1 |

⚠️ Ловушка №8 из шпаргалки сработала: Hex-Rays печатает `sub_54F5D0()` и `sub_550AC0(v0, nullptr)`
как будто `push 0` принадлежит `sub_54F5D0`. По дизасму `push 0` — это **аргумент `sub_550AC0`**
(`sub_54F5D0` — cdecl без аргументов, `sub_550AC0` — `__thiscall ... ret 4`).

`sub_550AC0` (`FormMgr::enter_options`) **[ВЫВ]**: ставит `mgr[1]` (**ожидающая** форма) на
статический объект `OptionsDlg` по адресу `0x70FDCC` (два vptr: `BaseDialog` + `OptionsScreenController`)
и зовёт `sub_54FBC0`.

`sub_54FBC0` (`OptionsDlg::on_enter`) **[ДИЗ]** (`0x54FBC0..0x54FD1E`):

```
0x54fbe9  mov  [esi+0xC], eax        ; param := a1   (для M это 0)
0x54fbec  mov  byte [esi+8], 1       ; active := true
0x54fc28  push 7 ; call 0x4816D0     ; Screens::show(7) -> активный ребёнок GameScreen = "OptionsScreen"
0x54fc36  lea  edi, [esi+4]          ; &OptionsScreenController-подобъект
0x54fc6f  call 0x4827C0              ; MenuMgr -> "GameScreen" -> "OptionsScreen"
0x54fc76  call 0x480610              ; OptionsScreen.controller (+108) := edi
0x54fc7b  cmp  dword [esi+0xC], 0
0x54fcc7  push 1   / 0x54fcfe  push 2
0x54fd02  call 0x4827C0 ; 0x54fd09  call 0x4807E0   ; OptionsScreen::setMode(1 | 2)
```

`sub_4816D0(7)` — автомат внутриигровых экранов (уже описан в
`docs/audit/m8/recon-hidden-movement-screen.md` §3.1): `sub_465160(gameScreen)` (создать, если
надо) + `sub_466FC0(gameScreen, "OptionsScreen")` (сделать активным ребёнком).
Строка `"OptionsScreen"` — реальная C-строка по `0x68831C`, указатель `off_6F2C68` **[ДИЗ]**.

---

## 2. Вопрос 1 — какая форма открывается

**Класс тот же (`OptionsScreen`, vtable `0x688344`, 43 слота), экземпляр — другой.**

* Экземпляр главного меню живёт под `OptionsMenu` (`off_6F28B8` -> `"OptionsMenu"`),
  создаётся из `sub_475660` / `sub_4757D0`.
* Экземпляр уровня — **ребёнок `GameScreen`**, создаётся `sub_465160` **[ДИЗ]** (`0x465160..0x4651FC`):

```
0x465186  push 0xA8 ; call operator new ; call 0x47CCC0   ; new OptionsScreen (0xA8 = 168 байт)
0x4651b0  push 5 ; push ecx ; call [eax+0x9C]             ; GameScreen::addChild(child, 5)
0x4651c4  push [0x6F2C68] ; call [eax+0x10] ; call 0x45CAF0 ; найти + отцентрировать (800×600 vs 640×480)
0x4651d9  push 1 ; push [0x6F2C68] ; call [eax+0x10]      ; find("OptionsScreen") -> eax, ret 4
0x4651e6  mov ecx,eax ; call 0x4807E0                     ; setMode(child, 1)   <-- "push 1" остался аргументом
```

⚠️ Здесь та же ловушка: Hex-Rays выдал `sub_4807E0(5)`, потому что склеил `push 1` с
предыдущим вызовом. По дизасму **аргумент равен 1**, и это ключевой факт всего отчёта.

`OptionsDlg` — `anonymous namespace`-класс, **множественное наследование**
`BaseDialog` + `OptionsScreenController` (`classes/_HIERARCHY.md:76,567`). Три реализации
`OptionsScreenController` во всём бинарнике: `LoadingMenuController`, `OptionsMenuController`,
`OptionsDlg` — то есть «кто закрывает экран опций» и есть различитель контекста.

**`GameMenu.txt` к этому отношения не имеет** **[ДАН]**: это копия `MainMenu` с кнопками
`new`/`load`/`multiplayer`/`training`/`back` и тем же фоном `MainMenu/interface.tga` —
экран главного меню, а не внутриигровое меню. Ни один из разобранных путей его не открывает.

---

## 3. Вопрос 2 — кто выбирает набор кнопок

### 3.1. Карта полей `OptionsScreen` (из конструктора `sub_47CCC0`)

Конструктор берёт виджеты **по именам из `Scripts/interface/OptionsScreen.txt`** **[ДАН]**
через `sub_48A730(this, "имя")`:

| байт | dword-индекс | что |
|---|---|---|
| +84 | 21 | дочерний диалог `Video` (`sub_47D810`, `"Video"` = `off_6F2C6C`) |
| +88 | 22 | `Audio` (`sub_47C850`) |
| +92 | 23 | `System` (`sub_47D520`) |
| +96 | 24 | `Camera` (`sub_47C9C0`) |
| +100 | 25 | **`TipOfTheDay`** (`sub_47D6D0`, таблица `Scripts/Interface/Tips.txt` = `off_6F2C80`) |
| +104 | 26 | `SaveLoad` (`sub_47D1A0`) |
| +108 | 27 | **контроллер** (`OptionsScreenController*`), в ctor = 0 |
| +112 | 28 | `OptionsWrapper` (снимок настроек; `sub_4811A0` = применить, `sub_4800C0` = откатить) |
| +116 | 29 | виджет `"exit"` |
| +120 | 30 | `"back"` |
| +124 | 31 | `"save"` |
| +128 | 32 | `"load"` |
| +132 | 33 | `"audio"` |
| +136 | 34 | `"video"` |
| +140 | 35 | `"system"` |
| +144 | 36 | `"camera"` |
| +148 | 37 | `"ok"` |
| +152 | 38 | `"cancel"` |
| +156 | 39 | **режим** (0/1/2), в ctor = 0 |
| +160 | 40 | **флаг «уйти с уровня»**, в ctor = 0 |
| +164 | 41 | текущая видимая дочерняя панель |

Гипотеза проекта («набор зависит от того, идёт ли игра») **подтверждается, но в более
сильной форме**: это не проверка «идёт ли игра» в момент клика, а **трёхзначный режим,
записанный в экземпляр** — то есть каждый экземпляр `OptionsScreen` рождается со своим
набором кнопок.

### 3.2. `sub_4807E0` = `OptionsScreen::setMode(mode)` — целиком дизассемблирован (`0x4807E0..0x4809AF`)

Все `push 0` / `push 1` ниже прочитаны в дизасме, а не в псевдокоде. Слот `[vt+0x44]` (слот 17,
`sub_4BB5B0`) — «показать/спрятать».

| режим | `exit` `back` `save` `load` | `ok` `cancel` | вкладки `video/audio/system/camera` | стартовая панель | побочно |
|---|---|---|---|---|---|
| **0** (`0x480937`) | **0 0 0 0** | **1 1** | не трогает (видимы) | `+84` = `Video` | — |
| **1** (`0x4808C2`) | **1 1 1 1** | **0 0** | не трогает (видимы) | `+100` = `TipOfTheDay` | `SaveLoad::setStrategy(2)` (`0x480928`: `mov ecx,[esi+0x68]; push 2; call 0x4809B0`) |
| **2** (`0x480806`) | **0 0 0 0** | **1 1** | **все 0 — спрятаны** | `+104` = `SaveLoad` | `this->vt[31](1, SaveLoad)` -> `sub_4BB4E0`; `SaveLoad::setStrategy(2)` |

`sub_4809B0` = `SaveLoad::setStrategy(n)`: `n==1` -> `new SaveStrategy` (0xC байт),
`n==2` -> `new LoadStrategy` (8 байт), пишется в `SaveLoad+164/+168` **[ВЫВ]**.

### 3.3. Кто ставит какой режим

| режим | ставится | контекст |
|---|---|---|
| 0 | конструктор `sub_47CCC0` (`*(this+156)=0`, затем `sub_4807E0(this,0)`) | экран опций главного меню |
| **1** | `sub_465160` при создании ребёнка `GameScreen` **[ДИЗ]** и `sub_54FBC0`, когда `param == 0` **[ДИЗ]** | **меню по `M` с уровня** |
| 2 | `sub_54FBC0`, когда `param != 0` **[ДИЗ]** | единственный такой вызов — `sub_6332F0` (`sub_550AC0(mgr, 1)`), см. §5.3 |

### 3.4. Что реально видно в меню уровня (сверка с данными)

`Scripts/interface/OptionsScreen.txt` **[ДАН]**: лист `0,0,471,420`, фон
`pictures/interface/OptionsScreen/frame.tga`. Кнопки `ok` и `back` делят один и тот же
регион `118,378,209,416`, `cancel` и `exit` — `265,378,357,416`. То есть это **две пары,
наложенные друг на друга**, и режим выбирает, какая пара видима. `save` (`433,323,454,400`)
и `load` (`16,323,37,400`) — узкие вертикальные полосы по краям рамки, они видимы **только**
в режиме 1.

Итог для меню уровня (режим 1): сверху вкладки `video` `audio` `system` `camera`, по бокам
`save` и `load`, снизу `back` и `exit`, в центре — панель `TipOfTheDay` (единственный виджет
`tip`, текст из `Scripts/Interface/Tips.txt`, `Scripts/interface/TipOfTheDay.txt` **[ДАН]**).

---

## 4. Вопрос 3 — что происходит с уровнем

### 4.1. Логика: СТОИТ

`sub_54F6E0` = `FormMgr::pump(out)` **[ВЫВ, структура однозначна]**:

```c
if ( mgr[1] != nullptr )                 // есть ожидающая (оверлейная) форма
{
    if (out) *out = 0;                   // наверх: "ход не завершён"
    if ( pending->vt[2]() )              // OptionsDlg::vt[2] = sub_630B90 = return this[8] (active)
        pending->vt[1]();                // тикается ТОЛЬКО оверлей
    else {                               // active стал 0
        cur = mgr[0];
        mgr[1] = nullptr;                // снять оверлей
        if (cur) cur->vt[1]();           // GameForm::on_enter()
    }
}
else
{
    cur = mgr[0];
    if (cur) cur->vt[2](out);            // обычный кадр: тик игровой формы
}
```

Пока `OptionsDlg` висит в `mgr[1]`, ветка `cur->vt[2](out)` **не выполняется ни разу**.
Для `GameForm` (= `GameFormImp`, vtable `0x693868`) это слот 2 = `sub_569F30` — тот самый
покадровый тик формы уровня. Плюс в `out` пишется 0, а единственный вызывающий
`sub_54F6E0` — `sub_557090` (тик игрока, `callers: NONE` ⇒ vtable-слот) — использует `out`
как «ход обработан». **⇒ Уровень не тикает, ход не двигается: это и есть пауза.**

`OptionsDlg::vt[1]` = `sub_54F770` **[ДИЗ]** (`0x54F770..0x54F782`) — весь тик оверлея:

```
cmp  byte [0x70DB89], 0        ; массив "нажата с прошлого опроса" + DIK 0x01 = ESCAPE
je   ret
mov  eax,[ecx+4]               ; vptr подобъекта OptionsScreenController
add  ecx,4
jmp  [eax+4]                   ; controller->slot1()  == "меню закончило работу"
```

То есть **ESC внутри меню закрывает меню** — и это единственное, что делается за кадр.

### 4.2. Картинка: МИР ПОД МЕНЮ РИСУЕТСЯ

* `sub_4816D0(7)` не меняет активный экран `MenuMgr` — он лишь делает `"OptionsScreen"`
  активным **ребёнком `GameScreen`** (`sub_466FC0(gameScreen, "OptionsScreen")`). Тот же
  механизм, что у `InventoryScreen`/`JournalScreen`/`TradeScreen` (состояния 1–3).
* У `OptionsScreen` **нет собственного рендер-слота**: слот 15 = `sub_4BB4A0`, унаследован
  от `Dialog` (`classes/OptionsScreen.c`, карта слотов). Сравнить с `HiddenMovementScreen`,
  который переопределяет слот 15 и делает `Clear(TARGET, color=0, z=1.0)` — вот там мир
  действительно закрывается. Здесь этого нет.
* Лист таблицы — `0,0,471,420` **[ДАН]**, то есть рамка занимает меньше половины экрана.

⇒ мир виден вокруг рамки; специального затемнения/паузы-картинки нет.

### 4.3. Побочные эффекты открытия

* `sub_47B760(0, nullptr×4)` -> `MenuMgr::ic_State::set` — обнуляет 4 строки подсказок
  интерфейса (`sub_47AF90` пишет `this+4 = 0` и сбрасывает 4 флага «строка задана»).
* `sub_466610(gameScreen, 8, 1)` **[ДИЗ]** (`0x466610..0x46663E`):
  `ecx = [gs + 8*idx + 0xA8]`; если `ecx->vt[26]()` (видим) — то
  `sub_4BC060([gs + 8*idx + 0xA4], state)`, а `sub_4BC060` переключает индекс картинки
  у `static`-виджета. Это пара «обычный/подсвеченный» HUD-кнопок №8; обратный вызов
  `sub_466610(gs, 8, 0)` стоит в `GameForm::on_enter` (`sub_56F9F0`). По индексу это
  почти наверняка `menu`/`menu_hot` из `GameScreen.txt` (строки 14/15) — **[ВЫВ]**,
  соответствие индекса и строки таблицы не доказано.
* Звук **не глушится**: ни `sub_522510/522520/522560(0)` в этом пути нет (в отличие от
  входа в скрытый ход). Обратный `enter_game` (`sub_550490`) зовёт `sub_522560(1)`,
  `sub_522510(1)`, `sub_522520(1)` безусловно.

---

## 5. Вопрос 4 — что делают кнопки

`OptionsScreen::onWidget` = слот 41 = **`sub_47EFE0`** (1061 байт, OVERRIDE `Dialog::nullsub_2`).
Ветки `exit`/`back`/`ok`/`cancel` целиком лежат внутри `if (controller /*+108*/ != 0)` —
без контроллера экран этих кнопок не обрабатывает вовсе.

### 5.1. `back` (+120)

```c
if ( v3 == *(this + 30) )                        // "back"
    return (*(int (__thiscall **)(int))(*(_DWORD *)v12 + 4))(v12);   // controller->slot1()
```

Для меню уровня контроллер — это `OptionsDlg`, его слот 1 = `sub_5500F0`:

```c
v1 = (*(DWORD*)(this+8) == 0);   // this = подобъект-контроллер => OptionsDlg+12 = param
*(BYTE*)(this+4) = 0;            // OptionsDlg+8: active := false
if ( !v1 ) { ... sub_481A70(screens); }   // только если param != 0
```

Для `M`-пути `param == 0` ⇒ выполняется **только** `active := false`. Дальше на следующем
кадре `FormMgr::pump` видит `pending->vt[2]() == 0`, снимает оверлей и зовёт
`GameForm::on_enter` = `sub_56F9F0`, а тот делает `sub_466610(gs, 8, 0)` и **`sub_4816D0(0)`**
= «снять все дочерние экраны `GameScreen`» + `sub_47B860(1)` + `sub_468050(gameScreen)`.

**⇒ `back` = вернуться на уровень.** Подпись в данных подтверждает: `gm_tip_back` =
«Вернуться назад» (`Scripts/Logic/str_res.txt:286`, cp1251) **[ДАН]**.

`ESC` даёт ровно то же самое, но минуя виджет — через `sub_54F770` (§4.1).

### 5.2. `exit` (+116)

```c
if ( v3 == *(this + 29) )                        // "exit"
{
    ... строка "mm_exitfromgame" -> sub_479AC0 (локализация) -> sub_47A9C0 (вопрос да/нет) ...
    if ( v15 != 0 )                              // ответ "да"
    {
        *(this + 40) = 1;                        // OptionsScreen+160 := 1
        v17 = this->vt[7]();                     // sub_5164E0: return *(this+16) = родитель
        if (v17) return v17->vt[12](this);       // GameScreen::slot12(OptionsScreen)
    }
}
```

* `"mm_exitfromgame"` -> `Scripts/Logic/str_res.txt:256` = **«Завершить игру и выйти в
  главное меню?»** **[ДАН]**. Диалог рисуется таблицей `QuestionBox.txt` (кнопки `yes`/`no`,
  `pictures/interface/MessageBox/ask.tga`) **[ДАН]**.
* `GameScreen` слот 12 = `sub_4654D0` (OVERRIDE `Dialog::sub_45CE40`). Начало **[ДИЗ]**
  (`0x4654D0..0x46550B`):

```
push [0x6F2C68] ; call [eax+0x10]   ; this->find("OptionsScreen")
cmp  edi, eax                        ; событие пришло именно от него?
mov  eax, [edi + 0xa0]               ; OptionsScreen + 160  = флаг ухода
dec  eax
cmp  eax, 1
ja   .skip                           ; проходят ТОЛЬКО значения 1 и 2
call [eax + 0x1c]                    ; GameScreen->vt[7]() = его родитель
push ebx ; call [edx + 0x30]         ; parent->vt[12](GameScreen)  -- снести весь GameScreen
```

**⇒ `exit` = выйти в главное меню** (с подтверждением), а не выход из игры и не возврат
на уровень. Механизм: флаг `+160`, который `GameScreen` конвертирует в «закройте меня
целиком».

Во всём бинарнике `OptionsScreen+160` пишется ровно в трёх местах:
`sub_47CCC0` (ctor, `0`), `sub_47EFE0` (`1`, кнопка `exit`), `sub_47FA60` (`2`).

### 5.3. `ok` / `cancel` / `save` / `load` — для полноты

| виджет | режим 0 | режим 1 | режим 2 |
|---|---|---|---|
| `ok` (+148) | применить (`sub_4811A0`) + `controller->slot1()` | если открыт `SaveLoad` — `sub_47FA60` (собственно сохранить/загрузить); иначе применить и вернуться на `TipOfTheDay` | применить, ничего не закрывать |
| `cancel` (+152) | откатить (`sub_4800C0`) 4 вкладки + `controller->slot1()` | откатить и вернуться на `TipOfTheDay` | откатить + `controller->slot1()` |
| `save` (+124) | — (спрятан) | `SaveLoad::setStrategy(1)`, панель `SaveLoad` | — |
| `load` (+128) | — (спрятан) | `SaveLoad::setStrategy(2)`, панель `SaveLoad` | — |

`sub_47FA60` при удачной загрузке ставит `OptionsScreen+160 = 2` — то есть **загрузка
сохранения уходит с уровня тем же механизмом, что и `exit`**, только без вопроса.

**Второй вход в это же меню с уровня** — `sub_6332F0` (`callers: NONE` ⇒ vtable-слот):
прячет `HiddenMovementScreen`, `sub_522520(1)`, `sub_47B230(MenuMgr, 1)`, затем
`sub_550AC0(mgr, **1**)` ⇒ `param != 0` ⇒ **режим 2**: только список сохранений в режиме
Load плюс `ok`/`cancel`. По окружению (`sub_5C3960()+18 = 1`, `sub_4037F0(1)`, снятие
занавеса скрытого хода) это **экран проигрыша/конца игры «загрузись или уходи»** — **[ВЫВ]**,
точная точка вызова не доказана.

---

## 6. Сводка адресов

| адрес | роль |
|---|---|
| `0x56B350` | обработчик `M`/виджета 8 — открыть игровое меню |
| `0x550AC0` | `FormMgr::enter_options(param)` — ставит `OptionsDlg` ожидающей формой |
| `0x54FBC0` | `OptionsDlg::on_enter` — `Screens::show(7)`, привязка контроллера, `setMode(1|2)` |
| `0x54F770` | `OptionsDlg::tick` — ESC -> контроллер |
| `0x5500F0` | `OptionsDlg::onDone` (слот `OptionsScreenController`) — `active := false` |
| `0x54F6E0` | `FormMgr::pump` — **пауза уровня**, пока есть ожидающая форма |
| `0x4816D0` | `Screens::show(state)`, `7` = `OptionsScreen` |
| `0x465160` | `GameScreen` создаёт свой `OptionsScreen` и ставит ему `mode = 1` |
| `0x47CCC0` | ctor `OptionsScreen` (карта полей §3.1) |
| `0x4807E0` | `OptionsScreen::setMode(0/1/2)` — **выбор набора кнопок** |
| `0x47EFE0` | `OptionsScreen::onWidget` (слот 41) |
| `0x4809B0` | `SaveLoad::setStrategy(1=Save, 2=Load)` |
| `0x4811A0` / `0x4800C0` | `OptionsWrapper`: применить / откатить настройки |
| `0x4654D0` | `GameScreen` слот 12 — читает флаг `+160`, сносит `GameScreen` |
| `0x56F9F0` | `GameForm::on_enter` — `sub_4816D0(0)`, возврат к чистому HUD |
| `0x6332F0` | второй вход: режим 2 (только загрузка) |

---

## 7. UNRESOLVED

1. **Индекс пары HUD-виджетов в `sub_466610(gs, 8, x)`.** Механика доказана дизасмом
   (`[gs+8i+0xA4]` / `[gs+8i+0xA8]`), но соответствие `i = 8` строкам `menu`/`menu_hot`
   таблицы `GameScreen.txt` — догадка. Лид: разобрать конструктор `GameScreen` (`sub_461C70`,
   882 строки) и выписать порядок заполнения массива с `+0xA4`.
2. **Точка вызова `sub_6332F0`** (режим 2 с уровня). `callers: NONE`, слот в vtable не искал —
   бюджет. Лид: `grep -rn "sub_6332F0," ~/.cache/kdr-recon/kdgame/index_src/_vtables/`.
3. **Живой прогон не делался.** Всё выше — статика; что видит игрок (в частности, что в
   центре рамки действительно `TipOfTheDay`, а не пустота) не проверено глазами.
4. **`sub_47A9C0`** (вопрос да/нет) разобран только по имени таблицы `QuestionBox.txt`;
   что он возвращает и как крутит собственный модальный цикл — не проверял.
