# M8 БЛОК 5 — тринадцать менеджеров курсора и ворота ввода игрового экрана

Recon-отчёт. Кода не писал. Всё, что помечено «дизасм», прочитано из образа
`tools/pe_disasm.py`; остальное — Hex-Rays (гипотеза) + шипнутые данные.

---

## 1. Итог одним абзацем

Механизм разобран **полностью и до данных**, реализовывать можно прямо сейчас.
Менеджеров ровно **13** (`CursorManager` + 13 наследников, включая `NullCursorMgr`, которого
в задании не было). Каждый кадр `GameForm::updateCursor` (`sub_570DA0`) строит на стеке
снимок «что под курсором» (`CursorDeviceImp`, `sub_55D980`, 144 байта), спрашивает у
`UsualCursorSelector::select` (`sub_56ED30`) индекс режима, зовёт `managers[idx]->test(device)`
(слот 2) — тот пишет в снимок **вид курсора и до четырёх цветных строк-подсказок** — и, если ЛКМ
нажата, `managers[idx]->onClick()` (слот 1). Отрисовка курсора происходит **в деструкторе снимка**
(`sub_55F580`): он переводит «вид» (0..12) в индекс картинки (0..11) и отдаёт всё
`sub_47B760`. Картинки описаны шипнутым файлом `Scripts/Interface/Cursors.txt` — **12 строк,
колонки `name x y width height image text_xy_1..4 font text_size`**; анимации кадров нет.
Выбор режима делают `UsualCursorSelector` (6 слотов) + `UsualCursorAdviser` (7 слотов), и
адвайзер — это **чистые модификаторы клавиатуры**: `Alt`=использовать, `H`=взломать,
`Ctrl`=атаковать, `Shift`=повернуть, `G`=поменяться местами (база массива клавиш DirectInput
`0x70DC88`, доказана двумя независимыми способами). В порте есть
`logic::cursor_manager::choose_cursor_manager` — она моделирует **6 из 13** режимов,
не знает ни одного модификатора, и три её ветки — изобретения порта. UNRESOLVED осталось
немного (см. §7): точная семантика `sub_516670 & 0xD` (Shipment), потребитель 6-го слота
адвайзера, и `sub_5239C0`.

---

## 2. Точный список менеджеров курсора

**Менеджер курсора = класс, наследующий `CursorManager` (vtable `0x6937A0`, 3 слота).**
Это единственный работающий критерий: `sub_570DA0` умеет звать у элемента массива ровно
слоты 1 и 2, а массив (`sub_63FCE6(this+6, 4, 13, …)` в конструкторе `sub_55E890`) —
ровно 13 элементов по 4 байта.

Их **правда 13**, но список из задания надо поправить: там 12 + `NullCursorMgr`
(`0x693E88`) забыт, а `EntityHackManager`, `UsualCursorSelector`, `UsualCursorAdviser`,
`CursorDeviceImp`, `QuickSlotSelector` — **не менеджеры курсора** (другие базы).

Индекс в массиве = то, что возвращает селектор. Порядок из `sub_55E890` (поле `this+6+idx`):

| idx | класс | vtable | размер объекта | slot 1 = `onClick` | slot 2 = `test(device)` |
|---|---|---|---|---|---|
| 0 | `NullCursorMgr` | `0x693E88` | 4 | `nullsub_1` `0x491C00` | `sub_561140` → `return 0` |
| 1 | `UseCursorMgr` | `0x693EA8` | 0x18 | `sub_569380` | `sub_5663A0` |
| 2 | `MenuCursorMgr` | `0x693E98` | 4 | `nullsub_1` | `sub_5633C0` |
| 3 | `HackCursorMgr` | `0x694160` | 0x10 | `sub_568FB0` | `sub_562040` |
| 4 | `MoveCursorMgr` | `0x693EF8` (+`0x693F08` EntityVisitor) | 0x1C | `sub_569110` | `sub_563700` |
| 5 | `SelectCursorMgr` | `0x693F40` | 8 | `sub_5692D0` | `sub_5643A0` |
| 6 | `RotateCursorMgr` | `0x693F50` (+`0x693F60`) | 0x1C | `sub_5691D0` | `sub_563D70` |
| 7 | `AttackCursorMgr` | `0x69411C` (+`0x69412C`) | 0x34 | `sub_568EB0` | `sub_561730` |
| 8 | `LandingCursorMgr` | `0x693F80` | 0x10 | `sub_569020` | `sub_562B30` |
| 9 | `ShipmentCursorMgr` | `0x693FBC` | 0xC | `sub_5692F0` | `sub_564520` |
| 10 | `TreatmentCursorMgr` | `0x693FE4` | 0xC | `sub_569350` | `sub_5658F0` |
| 11 | `SwapCursorMgr` | `0x69403C` | 0xC | `sub_569320` | `sub_564D90` |
| 12 | `DebugCursorMgr` | `0x69405C` | 8 | `nullsub_1` | `sub_561A90` |

Сопутствующие классы (не менеджеры):

| класс | vtable | база | роль |
|---|---|---|---|
| `UsualCursorSelector` | `0x6941D4` + `0x6941E0` | `CursorSelector` + `EntityVisitor` | выбирает `idx` |
| `UsualCursorAdviser` | `0x6941B4` | `CursorAdviser` | 6 предикатов «модификатор зажат» |
| `CursorDeviceImp` | `0x6941F4` | `CursorDevice` | снимок «что под курсором» + приёмник вида/подсказок |
| `EntityHackManager` | `0x693C60` | `Approach2EntityManager` | **активность** взлома (не курсор) |
| `QuickSlotSelector` | `0x693D7C` | `EntityVisitor` | обновление HUD быстрых слотов (не курсор) |

У `MoveCursorMgr` / `RotateCursorMgr` / `AttackCursorMgr` / `UsualCursorSelector` **две vtable**
(множественное наследование от `EntityVisitor`): слот N одной ≠ слот N другой.

---

## 3. Кто выбирает активный менеджер — ГЛАВНОЕ

### 3.1 Кадровый цикл `sub_570DA0` — подтверждён дизассемблером

```
0x570DE1  call 0x55D980                       ; CursorDeviceImp device(&stack)  — трассировка мыши
0x570DE6  mov ecx, [esi+0x14]                 ; this+20 = selector
0x570DE9  push [esi+0x10]                     ; this+16 = adviser
0x570DFC  call [eax+4]                        ; selector slot 1 = sub_56ED30(device, adviser) -> idx
0x570DFF  mov ecx, [esi+eax*4+0x18]           ; managers[idx], массив с this+24
0x570E06  mov [esi+0xc], ecx                  ; this+12 = активный менеджер
0x570E11  mov eax, [eax+8]  / call eax        ; manager slot 2 = test(device)
          (== 0)  ->  mov [esi+0xc], 0        ; тест провалился — активного нет
0x570E2F  call 0x55F580                       ; ~CursorDeviceImp  == ОТРИСОВКА КУРСОРА
0x570E34  mov ecx, [esi+0xc]
          if (mgr && dword_70DA54 && !dword_70DA68 && !dword_70DA74)   ; ЛКМ (примечание корпуса)
0x570E9E      mov [esi+8], eax                ; this+8 = метка времени клика (dword_70D960*1000)
0x570EA9      call [eax+4]                    ; manager slot 1 = onClick()
```

Заметь порядок: **курсор рисуется ДО обработки клика**, потому что рисование сидит в
деструкторе снимка.

### 3.2 `UsualCursorSelector::select` — `sub_56ED30`

```c
if (device->widgetUnderCursor(nullptr))   return 2;   // MenuCursorMgr — курсор над UI
sel = GameForm()->selected;                            // sub_54F530(sub_54F5D0()) + 48
if (sel == nullptr)                        return 5;   // SelectCursorMgr — никто не выбран
if (adviser->rotate())                     return 6;   // RotateCursorMgr — зажат Shift
this->result = 0;  this->device = device;  this->adviser = adviser;
sel->accept(this /*EntityVisitor*/);                   // sel-vtable+16
return this->result;                                   // 0 (Null), если визитор ничего не записал
```

Визитор двухголовый: `sub_573360` (слот 3, **человек**) и `sub_573620` (слот 1, всё
остальное — техника/торговец). Поля визитора: `+4` result, `+8` device, `+12` adviser.

**`sub_573360` (выбранный — человек), в исходном порядке:**

```c
info = sub_538050(sel);
if (sub_515EE0(info)) {                    // выбранный СИДИТ В ТЕХНИКЕ
    e = device->entity();
    if (e == nullptr || team(e) != 4) result = 8;  // Landing  — «высадиться»
    else                             result = 5;  // Select
    return;
}
if (adviser->attack())  { result = sub_516A10(info, 32) ? 10 : 7; return; }  // Ctrl
                                            //  10 Treatment, если в руках вещь класса 32 (аптечка),
                                            //  иначе 7 Attack
if (adviser->swap())    { result = 11; return; }   // G
if (adviser->use())     { result =  1; return; }   // Alt
if (adviser->hack())    { result =  3; return; }   // H
e = device->entity();
if (e) {
    if (id(e) == id(sel)) return;                        // сам на себя -> result остаётся 0 (Null)
    sub_576080();
    if (sub_5767A0(sel, e)) { result = 7; return; }      // «e — враг для sel» -> Attack
    v = e->vtable[7]();                                  // «носитель/водитель/содержимое» e
    if (v) {
        if (sub_517300(sub_5B23E0(v)) && team(v) == 4) { result = 5; return; }   // свой в технике -> Select
        if (sub_517340(sub_5B23E0(v)) && (team(v) & 0xD)) result = 9;            // Shipment (см. UNRESOLVED)
        else                                             result = 4*(team(e)==4)+1;
    } else                                               result = 4*(team(e)==4)+1;
    //  4*(team==4)+1  =>  5 Select для своей команды, 1 Use для всех прочих
} else {
    if (device->hex(nullptr)) result = 4;                // есть гекс -> Move
    else {
        std::string name;
        if (device->name(&name)) result = sub_5239C0(name) ? 4 : 1;   // именованный объект
    }
}
```

**`sub_573620` (выбранный — НЕ человек, техника):** короче — `adviser->attack()` → 7;
иначе если под курсором сущность и это не она сама: `sub_5767A0` → 7 Attack, иначе
`team == 4` → 5 Select; если сущности нет, а гекс есть → 4 Move. **Ни `Use`, ни `Hack`,
ни `Landing`, ни `Shipment` техника не предлагает.**

### 3.3 `UsualCursorAdviser` — это МОДИФИКАТОРЫ КЛАВИАТУРЫ

Самая ценная находка блока. `byte_70DCxx` — массив состояний клавиш DirectInput с
**базой `0x70DC88`** (`byte_70DC88 + DIK`). Доказано двумя независимыми путями:

* пары левый/правый отличаются ровно на `0x80`, как и коды DIK:
  `LCTRL 0x1D`/`RCTRL 0x9D` → `70DCA5`/`70DD25`; `LALT 0x38`/`RALT 0xB8` → `70DCC0`/`70DD40`;
  `LSHIFT 0x2A`/`RSHIFT 0x36` → `70DCB2`/`70DCBE`;
* семантика: `sub_46BCE0` (пропуск ролика) проверяет `byte_70DCC1` = `DIK_SPACE 0x39`
  (следующий кадр) и `byte_70DC89` = `DIK_ESCAPE 0x01` (в конец).

| слот | адрес | клавиша | липкая альтернатива | что даёт |
|---|---|---|---|---|
| 1 | `sub_56DCE0` | **Alt** (левый или правый) | `GameForm+40 & 1` | `Use` (1) |
| 2 | `sub_56DA30` | **H** (`DIK_H 0x23`) | `GameForm+40 & 4` | `Hack` (3) |
| 3 | `sub_56D9D0` | **Ctrl** (левый или правый) | `GameForm+40 & 8` | `Attack` (7) / `Treatment` (10) |
| 4 | `sub_56DCB0` | **Shift** (левый или правый) | — | `Rotate` (6) |
| 5 | `sub_56DCD0` | **G** (`DIK_G 0x22`) | — | `Swap` (11) |
| 6 | `sub_56DA10` | **T** (`DIK_T 0x14`) **и** LCtrl | — | UNRESOLVED, селектором не зовётся |

«Липкая альтернатива» (слоты 1–3) — это HUD-кнопка режима: истинно, когда
`GameForm+40 & бит` **и** `GameForm+48 != nullptr` **и** `selected->vtable[5]() != 0`
(«выбранный вообще может действовать»). То есть режим включается либо удержанием
клавиши, либо нажатой кнопкой на панели.

---

## 4. Три слота у большинства менеджеров — что это за интерфейс

`CursorManager` (`0x6937A0`, 3 слота, обе рабочие — `_purecall`):

| слот | сигнатура | назначение |
|---|---|---|
| 0 | `~CursorManager(char flags)` | скалярный деструктор |
| 1 | `void onClick()` | **выполнить**: собрать активность и запустить её через `GameForm::runManager` |
| 2 | `bool test(CursorDevice* dev)` | **проверить применимость И нарисовать**: вернуть `false` ⇒ активного менеджера нет; попутно записать в `dev` вид курсора и 4 строки подсказки |

То есть «нарисовать курсор» — **не отдельный слот**: слот 2 совмещает проверку и подготовку
картинки. Сама отрисовка централизована в деструкторе снимка.

### Пример А — `NullCursorMgr` (idx 0), полностью

```
slot 1 -> nullsub_1 @0x491C00 : ret            ; клик по себе ничего не делает
slot 2 -> sub_561140 @0x561140 : xor al,al; ret ; test() == false  =>  активного менеджера нет
```
⇒ при `idx == 0` `sub_570DA0` обнуляет `this+12`, снимок уходит в деструктор с `kind == 4`
(значение из конструктора) → картинка **0 = CT_NORMAL**, подсказок нет.

### Пример Б — `SelectCursorMgr` (idx 5), полностью

`test` = `sub_5643A0`:
```c
e = dev->entity();  this->target = e;
if (e == nullptr || team(e) != 4) return false;      // выбирать можно только СВОЮ команду
dev->setCursor(/*kind*/ 2,                            // -> картинка 6 CT_SELECT
               { sub_52B5B0(sub_5B23E0(e)), 0x00FF00 },   // строка 0: ИМЯ бойца, зелёная
               { "", 0x00FF00 }, { "", 0x00FF00 }, { "", 0x00FF00 });
return true;
```
(пустые строки в деструкторе превращаются в `nullptr` и не рисуются вовсе).

`onClick` = `sub_5692D0`:
```c
GameForm* gf = sub_54F530(sub_54F5D0());
return sub_56B0E0(this->target, 1);                   // сделать target выбранным бойцом
```

### Пример В — `UseCursorMgr` (idx 1), полностью

`test` = `sub_5663A0`:
```c
this->targetName.clear();  this->actor = 0;  this->target = 0;
if (GameForm()->selected) this->actor = selected->vtable[5]();     // «может действовать»
if (this->actor == 0) {
    dev->setCursor(9, { str_res("gf_no_ent"), 0xFF0000 },          // 9 -> картинка 2 CT_CANNOTMOVE
                      {"",0x00FF00}, {"",0x00FF00}, {"",0x00FF00});
    return false;                                                   // КРАСНАЯ строка ошибки
}
if (!dev->name(&this->targetName)) {          // под курсором НЕ именованный объект
    this->target = dev->entity();
    if (this->target) return sub_566C20(this->target, dev);         // «использовать сущность»
    dev->setCursor(9, 4 пустые зелёные строки);  return false;
}
return sub_567540(&this->targetName, dev) && sub_561280(this, &this->targetName, dev);
```
`onClick` = `sub_569380`: если цель — сущность, `sub_56BE00(actor, target)` заполняет статический
`EntityUseManager` и `sub_56AE20` его запускает; иначе (именованный объект)
`sub_56C0F0(actor, &targetName)` + `sub_56AE20(dword_710C80)`.

Строки ошибок берутся из `str_res` (`sub_5230E0`): `gf_no_ent`, `gf_out_of_lvl`, `gf_no_driver`,
`gf_hack_failed`, `gf_hack_succeed` — то есть **уже портированный `logic::str_res`**.

---

## 5. `CursorDeviceImp` — снимок и отрисовка

### 5.1 Раскладка снимка (144 байта, стек `sub_570DA0`), строится `sub_55D980`

| смещение | что | флаг в `+140` |
|---|---|---|
| `+0` | vtable `0x6941F4` | |
| `+4 … +83` | 4 подсказки по 20 байт: `{char* c_str, int RGB, std::string}` | |
| `+84` | **kind** (вид курсора, 0..12), в ctor = `4` | |
| `+88` | имя объекта под курсором (`std::string`) | `0x01` |
| `+100` | сущность под курсором | `0x02` |
| `+104,+108` | гекс X, Y | `0x04` |
| `+112` | виджет UI под курсором | `0x08` |
| `+116,+120,+124` | точка мира (пересечение луча) | `0x10` |
| `+128` | ещё строка (тип поверхности?) | |
| `+140` | битовые флаги «что валидно» | |

Слоты (vtable `0x6941F4`): 0 `~`, 1 `entity()` (`sub_569740`), 2 `name(str*)` (`sub_569CA0`),
3 `point(vec3*)` (`sub_569E50`), 4 `hex(int2*)` (`sub_569C40`), 5 `widget(int*)` (`sub_569C70`),
6 `setCursor(kind, l0, l1, l2, l3)` (`sub_56EE90`, каждая строка — `{std::string, int RGB}`).

Порядок трассировки в `sub_55D980`: серия отказов (`sub_481FF0`/`sub_4821D0`/`sub_481CF0`/…
— панель, инвентарь, диалог и т.п.); если ни один слой мыши не съел позицию, зовётся
`sub_4993C0(..., 103)` — трассировка сцены, из результата берётся точка (`+116..124`), и по
`v29[16]` (вид попадания) выбирается: `2` → имя (`sub_569CD0`) + флаг `0x01`,
`3` → сущность (`sub_515C40`) + флаг `0x02`. Гекс считается из точки `sub_561220` (флаг `0x04`).
Если позицию съел UI — ставится флаг `0x08` и виджет.

### 5.2 Отрисовка — `sub_55F580` (деструктор), kind → картинка

Таблица переходов `0x55F7AC` прочитана из образа, значения — из `mov [ebp-0x64], imm`:

| kind | картинка | имя из `Cursors.txt` | кто ставит |
|---|---|---|---|
| 0 | 5 | `CT_CANUSE` / `canusecursor` | `sub_561280`, `sub_566C20`, `sub_567540` (Use) |
| 1 | 10 | `CT_PICKUP` / `pickupcursor` | `sub_5633C0` (Menu), `sub_5658F0` (Treatment) |
| 2 | 6 | `CT_SELECT` / `selectcursor` | `sub_5643A0` (Select) |
| 3 | 7 | `CT_UNLOAD` / `unloadcursor` | `sub_562B30` (Landing) |
| 4 | 0 | `CT_NORMAL` / `normalcursor` | значение по умолчанию из ctor |
| 5 | 10 | `CT_PICKUP` | нигде не встречено |
| 6 | 9 | `CT_SPECIAL` / `pickupcursor` | нигде не встречено |
| 7 | 8 | `CT_SHIPMENT` / `shipmentcursor` | `sub_564520` (Shipment) |
| 8 | 1 | `CT_CANMOVE` / `canmovecursor` | `sub_563700` (Move ОК), `sub_563D70` (Rotate ОК) |
| 9 | 2 | `CT_CANNOTMOVE` / `cannotmovecursor` | **39 мест** — универсальный «нельзя» |
| 10 | 3 | `CT_CANATTACK` / `canattackcursor` | `sub_56F360`, `sub_5633C0` |
| 11 | 4 | `CT_CANNOTATTACK` / `cannotattackcursor` | `sub_561730`, `sub_571250`, `sub_571990` (Attack) |
| 12 | 11 | `CT_SWAP` / `swapcursor` | нигде не встречено напрямую |
| >12 | 0 | `CT_NORMAL` | `cmp eax,0xC / ja` |

Плюс: если `sub_5C3800()` (боевой режим, известен по M5), для kind 8/9 строки 0,1,2
заменяются на `"--"`, для kind 10/11/12 — строка 2. Это «в бою числовые подсказки скрыты».

Затем `sub_47B760(img, l0..l3)` копирует в глобалы `dword_70D778..70D794` и
`sub_47B060(dword_70D3EC) → sub_47AF90(cursor->pending)` пишет в
`MenuMgr::ic_MouseCursor::Params` (88 байт): `+4` индекс картинки, затем 4 блока по 20 байт
`{bool present, std::string, int RGB}` на `+8/+28/+48/+68`.

### 5.3 Где картинки и есть ли анимация

`MenuMgr::ic_MouseCursor::ctor` = **`sub_478430`**, читает
**`scripts/interface/cursors.txt`**. Шипнут как
`Data_unpacked/datavz/Scripts/Interface/Cursors.txt` (`kdr_pictures/` тут ни при чём —
в нём курсоров НЕТ, я проверил всё дерево). 12 строк данных + заголовок:

```
name  x  y  width  height  image  text_xy_1  text_xy_2  text_xy_3  text_xy_4  font  text_size
CT_NORMAL          1   1   32   32  normalcursor        0,-10  32,16  0,42   32,42  mila_s  300,30
CT_CANMOVE         1   1   48   48  canmovecursor      30,26   32,16  0,42   32,42  mila_s  300,30
CT_CANNOTMOVE      1   1   48   48  cannotmovecursor   30,26   32,16  0,42   32,42  mila_s  300,30
CT_CANATTACK      13  14  128  128  canattackcursor    34,29   34,42  34,54  34,66  mila_s  300,30
CT_CANNOTATTACK   13  14   64   64  cannotattackcursor 34,29   34,42  34,54  34,66  mila_s  300,30
CT_CANUSE          2   2   32   32  canusecursor        0,-10  32,16  0,42   32,42  mila_s  300,30
CT_SELECT          4   5   64   64  selectcursor       28,31   32,16  0,42   32,42  mila_s  300,30
CT_UNLOAD          1   1   32   32  unloadcursor        0,-10  32,16  0,42   32,42  mila_s  300,30
CT_SHIPMENT        1   1   32   32  shipmentcursor      0,-10  32,16  0,42   32,42  mila_s  300,30
CT_SPECIAL         2   2   64   64  pickupcursor       34,28   34,41  34,53  34,51  mila_s  300,30
CT_PICKUP          2   2   64   64  pickupcursor       34,28   34,41  34,53  34,51  mila_s  300,30
CT_SWAP           12  12   64   64  swapcursor         34,31   32,16  34,45  32,42  mila_s  300,31
```

Порядок строк **и есть** индекс картинки 0..11 (доказано: `sub_63FCE6(this+2, 60, 12, …)`
— вектор ровно на 12 элементов по 60 байт, цикл заполнения идёт со строки 1 подряд).

Раскладка элемента (60 байт, база `this+8`), восстановлена по `sub_478430` и перепроверена по
использованию в `sub_47AB80`:
`+0..11` путь картинки = `<каталог интерфейса> + image + ".tga"` (`sub_404100`);
`+12` width; `+16` height; `+20` x; `+24` y; `+28..59` четыре пары `(dx, dy)` = `text_xy_1..4`,
парсятся `sscanf("%d,%d")`, при неудаче `0,0`.

`font` и `text_size` — **общие для всех строк файла** (берутся только из последней прочитанной
строки): `mila_s`, `300,30` (при неудаче парсинга `200,30`). Хранятся в `this+796` (шрифт) и
`this+788/792` (размер текстового виджета).

**Отрисовка — `sub_47AB80`:**
* при смене индекса: старая текстура освобождается (`sub_4BC8F0`), новая грузится
  (`sub_4BCAF0`), и считается обрезка у краёв экрана:
  `w' = min(screenW - mouseX, elem.width)`, `h' = min(screenH - mouseY, elem.height)`;
* блит: `sub_4928F0()->vtable[7](max(mouseX,0), max(mouseY,0), texture, &rect{744..756}, 17)`;
* четыре текстовых виджета (`this+772..787`) ставятся в `(mouseX + dx_i, mouseY + dy_i)`,
  шрифт `this+796`, текст — `i`-я строка из `Params`; если строка отсутствует или пуста —
  виджет скрывается (`vtable[17](0)`).

**Анимации кадров НЕТ.** Одна `.tga` на индекс, ни счётчика кадров, ни таймера в структуре нет.
`x`/`y` из файла в `sub_47AB80` не читаются — колонки `+20/+24` заполняются, но потребитель
в найденном коде отсутствует (кандидат: горячая точка, применяется где-то ещё; см. UNRESOLVED).

⛔ **ИСПРАВЛЕНО 2026-08-13 (блок B).** Здесь стояло: «файлы `normalcursor.tga` и т.д. **не
найдены**, реализатору надо сначала их найти». **Это было неверно** — искали только в оверлее
`kdr_pictures`. Все одиннадцать различных картинок шипнуты в оверлее `datavz`:

```
Data_unpacked/datavz/Pictures/interface/Cursors/{NormalCursor,CanMoveCursor,CanNotMoveCursor,
  CanAttackCursor,CanNotAttackCursor,CanUseCursor,SelectCursor,UnloadCursor,ShipmentCursor,
  PickupCursor,SwapCursor}.tga
```

(дубль — `datavz/Textures.sys/Cursors/`). Имена на диске в СМЕШАННОМ регистре, в `Cursors.txt` —
строчными; индекс ассетов порта нормализует и то и другое. Двенадцать строк файла дают
одиннадцать файлов: `CT_SPECIAL` и `CT_PICKUP` делят `pickupcursor`.

⚠️ `off_6F2A54` (строка-каталог) так и НЕ прочитан из образа — каталог выше **измерен по
данным**. То же самое записано в `crate::logic::cursors::PICTURE_PREFIX`.

---

## 6. Ворота ввода — что НИЖЕ `sub_569F30`

Цепочка целиком (то, что уже портировано в B0.1, помечено ✅):

```
GameFormImp::slot2  sub_569F30   ✅ (if a2 != nullptr; кольцо хода sub_557150)
   └─ ... ─> sub_56A420          GameForm::tick — большой кадровый обработчик,
      │                          прямых вызывающих 0 (зовётся через слот vtable)
      └─ sub_570DA0              GameForm::updateCursor — §3.1, ЕДИНСТВЕННЫЙ вызывающий 570DA0
            ├─ sub_55D980        трассировка мыши -> CursorDeviceImp
            ├─ sub_56ED30        selector -> idx
            ├─ mgr->test(dev)    slot 2
            ├─ ~CursorDeviceImp  sub_55F580 -> sub_47B760 (отрисовка)
            └─ mgr->onClick()    slot 1, только при ЛКМ
                  └─ sub_56AE20  GameForm::runManager(activityManager)
```

`sub_56A420` дополнительно сама читает модификаторы (`byte_70DCA5||70DD25` = Ctrl,
`byte_70DD40||70DCC0` = Alt) — то есть режимы влияют не только на курсор.

### `GameForm::runManager` — `sub_56AE20`

```c
sub_47B760(0, nullptr, nullptr, nullptr, nullptr);   // сбросить курсор в CT_NORMAL без подсказок
sub_52C620(); sub_52C600();                          // (сброс подсветки/оверлея)
this->activeManager = mgr;                           // this+20
sub_466650(hud, 0);                                  // выключить HUD на время активности
this->state = 2;                                     // this+16 = «идёт активность»
if (mgr->vtable[4]())                                // «надо сначала подойти»
    this->pendingActivity = mgr->vtable[1]();        // this+44 = запущенная MakeMoveActivity
```

То есть **менеджер курсора не создаёт активность сам** — он заполняет статический
*activity manager* (`EntityMoveManager` `dword_710D8C`, `EntityUseManager` `dword_710C80`,
`EntityHackManager`, …) и передаёт его в `runManager`.

Семейство `Approach2EntityManager`, 7 слотов (разобрано на `EntityHackManager` `0x693C60`):

| слот | у `EntityHackManager` | роль |
|---|---|---|
| 0 | `sub_5608F0` | деструктор |
| 1 | `sub_5683A0` | построить путь `sub_55C2E0` и запустить `sub_5AD870(…, 0x8FBB)` = MakeMoveActivity |
| 2 | `sub_4ED350` | `return 0` |
| 3 | `sub_5687D0` | предикат «на месте» (`sub_568750` между актёром и целью) |
| 4 | `sub_56DA70` | «нужно подходить»: цель есть, не совпадает с актёром, путь `sub_55C270(…,3)` |
| 5 | `sub_56DBF0` | второй предикат (`sub_56DB50`) |
| 6 | `sub_56FBF0` | **выполнить**: бросок `sub_510BE0()` против `this+24`; провал → `str_res("gf_hack_failed")` + событие `0x30`; успех → `gf_hack_succeed` + событие `0x31`, `sub_5287F0(target, 4)`, `sub_526650`, `sub_56B0E0` (перевыбор) |

### `HumanPlayer::tick` — `sub_557090`

К мыши отношения не имеет. Это **автопрокрутка гекс-курсора клавиатурой/логикой**: пока
целевой гекс (`this+24/28`) не совпал с текущим гексом (`sub_5206F0`) и `sub_5AD010()`
(«активность в полёте») ложно — шагать `sub_513AF0(this+12)`; при совпадении
`sub_550490(player, 1)`; иначе `sub_5AD060` + при `sub_5ACFE0()` → `sub_550B40`.
В конце всегда `sub_54F6E0(GameForm(), a2)`. Это цикл «ход игрока», а не тракт мыши;
для курсора он нужен только тем, что `sub_5AD010()` — тот самый предикат
«игрок ввод не принимает», который порт назвал `player_input_locked()`.

---

## 7. `QuickSlotSelector` — что это на самом деле

**Это НЕ выбор предмета цифрами.** `GameFormDetail::QuickSlotSelector : EntityVisitor`
(`0x693D7C`, 4 слота) — член семейства `GameFormDetail::*Selector`
(`WeaponSelector`, `ReloadButtonSelector`, `BodySelector`, `MovepntsSelector`,
`ButtonStateSelector`, `Deselector`): визиторы, которые **каждый кадр синхронизируют
виджеты HUD с выбранным бойцом**.

```c
slot 0  sub_5B9C90                    ~EntityVisitor
slot 1  sub_572E00 -> sub_568950      не-человек: спрятать группу
slot 2  sub_572E00 -> sub_568950      то же
slot 3  sub_572D00                    человек:
        body = sub_538050(e); inv = sub_516450(body);
        if (!inv->vtable[5]()) return sub_568950();     // нечего показывать -> спрятать
        hud = sub_481B90();
        v = sub_516C40(body);                           // состояние быстрого слота
        sub_464830(hud, 13, 1);                         // группа виджетов 13 — включить
        sub_4647E0(hud, 1, v == 1);                     // виджет 1 — состояние
        sub_4647E0(hud, 2, v == 1);                     // виджет 2 — состояние
        return sub_466610(hud, 13, v != 0);             // группа 13 — видимость
```

Никакого чтения клавиатуры и никакой активности он не порождает. Для М8 это задача
**HUD-панели**, а не ввода. `sub_516C40` (что именно за состояние — «граната взведена»?)
не разобран.

---

## 8. Что уже есть в порте, и насколько верно

### `crates/kdgame/src/logic/cursor_manager.rs`

⛔ **Главное: `choose_cursor_manager` — не мёртвый код, но её единственный живой вызов
только один** — `level::scene.rs::GameScene::handle_tactical_click` (строка 3100).
`tools/check_wiring.py` про неё молчит. То есть проводка есть, но она — **только по клику**;
кадрового обновления курсора (`sub_570DA0` без клика) в порте нет вообще:
курсор мыши в порте системный, картинок из `Cursors.txt` порт не рисует.

Смоделировано **6 из 13**: `Null(0)`, `Use(1)`, `Menu(2)`, `Move(4)`, `Select(5)`, `Attack(7)`.
Отсутствуют: `Hack(3)`, `Rotate(6)`, `Landing(8)`, `Shipment(9)`, `Treatment(10)`,
`Swap(11)`, `Debug(12)`.

Что **верно** (проверил построчно против `sub_56ED30`/`sub_573360`):

* `over_ui → Menu` — верно, и это действительно первая проверка;
* `!has_selection → Select` — верно, и вторая;
* `target == selected → Null` — верно по смыслу (в оригинале визитор просто выходит,
  оставив `result = 0`);
* «враг → Attack» — верно;
* `4*(team==4)+1` → `Select` для своей команды, `Use` для прочих — верно;
* «нет сущности, есть гекс → Move» — верно.

Что **надо переделать** (не дополнить — именно исправить порядок и предпосылки):

1. **Модификаторы отсутствуют целиком.** В оригинале `Rotate` проверяется в `sub_56ED30`
   ТРЕТЬИМ (сразу после «никто не выбран»), а `Attack`/`Treatment`/`Swap`/`Use`/`Hack` —
   в самом начале визитора, **до** любой классификации цели. Сейчас порт классифицирует
   цель и никогда не может выдать 7 из 13 режимов. Это и есть замена временных клавиш.
2. **Ветка «выбранный сидит в технике» пропущена.** Она в оригинале САМАЯ первая в визиторе
   и перекрывает всё, включая модификаторы: → `Landing(8)` или `Select(5)`.
3. **`CursorTarget::Nothing → Null` — изобретение порта.** В оригинале при отсутствии и
   сущности, и гекса спрашивается ИМЯ объекта, и режим = `Move(4)` либо `Use(1)`.
   `Null` получается только если имени тоже нет. Модуль это честно оговаривает в доке,
   но реализация всё равно расходится.
4. **Нет разделения визитора человек / не-человек.** Для выбранной техники набор режимов
   заметно у́же (§3.2).
5. **`test()` не моделируется вовсе.** Порт выбирает менеджера и сразу действует; в оригинале
   `test()` может вернуть `false` и погасить менеджера (а заодно именно `test()` рисует
   курсор и подсказку). `MoveCursorMgr::test` (`sub_563700`) при этом уже считает стоимость
   пути и красит курсор зелёным/красным — в порте это есть отдельно, в оверлее пути.
6. `TargetSide::Enemy` до сих пор недостижим из живых данных (собственная запись модуля,
   `KNOWN_DIVERGENCES.md`) — таблица команд так и не восстановлена.

### `crates/kdgame/src/shell/app.rs`

Тракта ввода там **нет**: ни `KeyCode`, ни `MouseButton`, ни курсора — 303 строки, поиск
даёт ноль. ⚠️ Утверждение задания «`shell/app.rs` — текущий тракт ввода порта» **неверно**.
Весь ввод сидит в `crates/kdgame/src/level/scene.rs::GameScene::on_event`
(строки ~10780–11190): временные клавиши, `MouseButton::Left → handle_tactical_click`,
`CursorPosition → cursor_pick_dirty = true`, `Wheel`, `RelativeMouseMotion`.

---

## 9. Какая ОРИГИНАЛЬНАЯ мышиная механика заменит каждую временную клавишу

| врем. клавиша порта | что делает сейчас | чем заменяется в оригинале |
|---|---|---|
| `X` выстрел | немедленный выстрел по цели | **ЛКМ по врагу** → селектор даёт `Attack(7)`; либо **Ctrl + ЛКМ по кому угодно**. `AttackCursorMgr::test` (`sub_561730`) рисует `CT_CANATTACK`/`CT_CANNOTATTACK` и подсказки (шанс/AP), `onClick` (`sub_568EB0`) запускает активность выстрела |
| `V` граната | бросок гранаты | тот же `Attack(7)`, но с гранатой в активном слоте: выбор оружия — HUD-виджеты (`WeaponSelector`, `QuickSlotSelector`), не курсор. **Отдельной мышиной механики у гранаты нет** |
| `M` режим огня | цикл snapshot/aimshot/autoshot | HUD-кнопки `snapshot_*.tga` / `aimshot_*.tga` / `autoshot_*.tga` + визиторы `Switch2Snapshot`/`Switch2Aimshot`/`Switch2Autoshot`. **Не курсор** |
| `H` медкомплект | лечение | **Ctrl + ЛКМ, когда в руках предмет класса 32** → `sub_516A10(info,32)` даёт `Treatment(10)` вместо `Attack(7)`. `TreatmentCursorMgr` (`sub_5658F0`) |
| `L` перезарядка | перезарядка | HUD-кнопка `reload_*.tga` + `ReloadButtonSelector`. **Не курсор** |
| `B` бег | переключение походки | HUD-кнопка `run*.tga` + `Switch2Run`. **Не курсор** |
| `C` присед | стойка | HUD-кнопки `sit*.tga` + `Switch2Sit`/`Switch2Stand`. **Не курсор** |
| `N` конец хода | завершить ход | HUD-кнопка `endturn*.tga` |
| `U` использовать | «использовать» объект | **Alt + ЛКМ** (адвайзер слот 1) или ЛКМ по чужой/нейтральной сущности (`4*(team==4)+1 == 1`), или ЛКМ по именованному объекту, не проходящему `sub_5239C0`. `UseCursorMgr` (`sub_5663A0`/`sub_569380`) |
| `T` выбор бойца | циклический выбор | **ЛКМ по своему бойцу** → `Select(5)`, `SelectCursorMgr::onClick` = `sub_56B0E0(target, 1)`. Плюс портреты в HUD |
| `WASDQE` камера | свободная камера | камера в оригинале не свободная; отдельная задача M8 |

Дополнительно **появляются** механики, у которых временной клавиши в порте нет вовсе:
**Shift** → `Rotate(6)` (поворот бойца мышью), **H** → `Hack(3)` (взлом),
**G** → `Swap(11)` (поменяться местами), плюс контекстные `Landing(8)` (высадка из техники)
и `Shipment(9)` (погрузка).

---

## 10. Спека

| `rva_fn` | `ours` | `role` | `verified` | откуда зовётся |
|---|---|---|---|---|
| — (данные) | `model::cursors::CursorTable::load` | парсер `Scripts/Interface/Cursors.txt` (12 строк, колонки по имени, как `logic::table`) | `test` (голден — 12 записей шипнутого файла) | `level::scene::GameScene::new` (единожды при загрузке уровня) |
| `0x55F580` | `logic::cursor::cursor_kind_to_image` | `kind 0..12 → индекс картинки 0..11`, `>12 → 0` | **`gold`** (13 входов, таблица из §5.2 — идеальный кандидат) | `level::cursor_pass::draw` |
| `0x56ED30` | `logic::cursor_manager::select_manager` | верхние три проверки: UI → `Menu`, нет выбора → `Select`, `Shift` → `Rotate`; иначе визитор | `test` | `level::scene::GameScene::render` (каждый кадр) **и** `handle_tactical_click` |
| `0x573360` | `logic::cursor_manager::visit_human` | полная цепочка §3.2 для выбранного-человека | `test` | `select_manager` |
| `0x573620` | `logic::cursor_manager::visit_vehicle` | укороченная цепочка для выбранной техники | `test` | `select_manager` |
| `0x56DCE0` `0x56DA30` `0x56D9D0` `0x56DCB0` `0x56DCD0` | `logic::cursor_manager::Adviser::{use_,hack,attack,rotate,swap}` | предикаты «модификатор зажат ИЛИ включён липкий режим HUD» | `test` | `select_manager`, вход — `GameScene::modifiers` из `on_event` |
| `0x55D980` | `logic::cursor::CursorDevice::probe` | снимок «что под курсором»: сущность / имя / гекс / точка / виджет + флаги | `test` | `GameScene::render` (заменяет нынешний `refresh_cursor_pick_if_dirty`) |
| `0x5643A0` | `logic::cursor::SelectCursorMgr::test` | `team(e)==4` иначе `false`; kind 2 + имя бойца зелёным | `test` | `select_manager` → `mgr.test()` |
| `0x5692D0` | `logic::cursor::SelectCursorMgr::on_click` | `sub_56B0E0(target,1)` — сделать бойца выбранным | `test` | `GameScene::handle_tactical_click` |
| `0x5663A0` | `logic::cursor::UseCursorMgr::test` | §4 пример В, включая красную `gf_no_ent` | `test` | `select_manager` |
| `0x569380` | `logic::cursor::UseCursorMgr::on_click` | заполнить `EntityUseManager`, отдать в `run_manager` | `test` | `handle_tactical_click` |
| `0x563700` | `logic::cursor::MoveCursorMgr::test` | уже аннотирован корпусом; kind 8 (ОК) / 9 (нельзя) + стоимость пути | `test` | `select_manager` |
| `0x569110` | `logic::cursor::MoveCursorMgr::on_click` | уже аннотирован; `EntityMoveManager` + `run_manager` | `test` | `handle_tactical_click` (сегодня `start_move_to_cursor`) |
| `0x56AE20` | `logic::game_form::run_manager` | сброс курсора, выключение HUD, `state = 2`, `if mgr.needs_approach() { mgr.start_approach() }` | `test` | `*CursorMgr::on_click` |
| `0x47AB80` | `level::cursor_pass::draw` | блит `.tga` по индексу в `(max(mx,0), max(my,0))`, обрезка `min(screen-mouse, w/h)`, 4 текстовых строки в `mouse + (dx,dy)` | `none` (глазами) | `level::scene::GameScene::render`, после `text_pass` |
| `0x561140` | — | `NullCursorMgr::test == false` | — | тривиально, инлайнится |

Отдельно **не готовы к реализации** (нет ответа на «откуда зовётся» или не разобрана логика):
`HackCursorMgr` (`sub_562040`, 2795 байт), `LandingCursorMgr`, `ShipmentCursorMgr`,
`TreatmentCursorMgr`, `SwapCursorMgr`, `RotateCursorMgr`, `DebugCursorMgr`,
`EntityHackManager` — их можно вписать в селектор (индексы и модификаторы известны),
но их `test`/`onClick` требуют собственного захода: они опираются на инвентарь, технику
и активности, которых в порте ещё нет.

---

## 11. Что НЕ разобрано (UNRESOLVED) — с лидами

1. ✅ **ЗАКРЫТО 2026-08-13 (блок B). Где лежат `normalcursor.tga` и остальные.** Пункт был
   сформулирован неверно: поиск шёл по оверлею `kdr_pictures`, а файлы лежат в `datavz` —
   `Data_unpacked/datavz/Pictures/interface/Cursors/` (см. §5, там список из одиннадцати имён).
   Открытым остаётся только чтение самой строки-каталога `off_6F2A54` из образа: каталог выше
   измерен по данным, а не по дизассемблеру.
2. **`sub_516670(v9) & 0xD` в ветке Shipment** — маска по ЗНАЧЕНИЮ команды, а не битовое поле;
   выглядит как остаток switch. Требует дизассемблера `sub_573360` в районе `LABEL_24`.
3. **`sub_5239C0(name)`** — предикат по имени объекта, решающий `Move(4)` против `Use(1)`
   (и он же встречается в `sub_55D980`). Не разобран. Лид: его вызывающие + строки.
4. **Слот 6 адвайзера `sub_56DA10` (T + LCtrl)** — селектором не вызывается. Лид: грепнуть
   вызовы `adviser->vtable[6]` (`+ 24))(` по объекту адвайзера) внутри `sub_56A420`.
5. **Колонки `x`/`y` из `Cursors.txt`** (элемент `+20/+24`) заполняются, но в `sub_47AB80`
   не читаются. Почти наверняка горячая точка. Лид: грепнуть `+ 20)`/`+ 24)` относительно
   `dword_70D3EC`-объекта в `sub_47B340`/`sub_4928F0`-слое.
6. **`sub_516C40`** — что за состояние быстрого слота возвращает (`QuickSlotSelector`).
7. **`vtable[7]` сущности (`+28`)** в `sub_573360` — «носитель/водитель/содержимое»; точное
   имя не установлено, но ветвление от него уже описано.

---

## 12. Опровергнутые записи проекта

1. ⛔ **«`shell/app.rs` — текущий тракт ввода порта»** (формулировка задания) — **неверно**.
   В `crates/kdgame/src/shell/app.rs` нет ни одного упоминания `KeyCode`, `MouseButton`
   или курсора. Весь ввод — в `crates/kdgame/src/level/scene.rs::GameScene::on_event`.
2. ⛔ **Список из 13 менеджеров в задании неполон**: пропущен `GameFormDetail::NullCursorMgr`
   (`0x693E88`), который занимает **индекс 0** — то есть именно он получает управление при
   наведении на самого себя. Зато в список ошибочно попали `EntityHackManager`,
   `UsualCursorSelector`, `UsualCursorAdviser`, `CursorDeviceImp`, `QuickSlotSelector`,
   не наследующие `CursorManager`.
3. ⛔ **«`QuickSlotSelector` — быстрые слоты, предметы по цифрам»** — **неверно**. Это
   визитор обновления HUD (группа виджетов 13), клавиатуру не читает и активностей не
   создаёт (§7).
4. ⛔ **«Картинки курсоров в `Data_unpacked/kdr_pictures/`»** (формулировка задания) —
   **неверно**: там их нет. И описание, и сами картинки лежат в оверлее `datavz`:
   `datavz/Scripts/Interface/Cursors.txt` и `datavz/Pictures/interface/Cursors/*.tga`
   (второе установлено 2026-08-13, при первом прогоне этой разведки было ошибочно записано как
   «файлов нет вовсе» — см. §5).
5. ⚠️ **«Три слота — проверить / нарисовать / выполнить»** — слотов действительно три, но
   разбиение другое: `test()` **совмещает** проверку с подготовкой картинки и подсказок,
   а рисование вынесено в **деструктор снимка устройства** (`sub_55F580`), общий для всех
   тринадцати. Отдельного слота «нарисовать» не существует.
6. ℹ️ **Разрешение экрана.** `MenuMgr::ctor` (`sub_477CF0`) зовёт `sub_4BA8C0(0, 0, 800, 600)`.
   Роадмаповские 800×600 для оболочки меню подтверждаются, при том что таблицы
   `Scripts/interface/` описывают экраны как `0,0,640,480`. Это не противоречие, а два
   разных пространства — реализатору виджетов надо это учесть (не моя задача, отмечаю как
   попутную находку).
7. ℹ️ **`callers: NONE` у всех тринадцати `test`/`onClick`** — ожидаемо (vtable), но и
   `sub_56A420` имеет 0 вызывающих: он сам сидит в слоте. Не мёртвый код.

---

## 13. Инструментальная проблема (для следующего агента)

Шесть находок записаны в корпус (`recon/annotations/kdgame.jsonl`):
`0x478430`, `0x55F580`, `0x56DCE0`, `0x570DA0`, `0x573360` — `understood`;
`0x572D00`, `0x47AB80` — `partial`.

⛔ **`python3 tools/recon_normalize.py --target kdgame` падает на macOS**, три запуска подряд:

```
OSError: [Errno 66] Directory not empty: 'seg_004E0000'   # каждый раз ДРУГОЙ каталог
```

Падает `shutil.rmtree` внутри пересборки `index_src` — гонка с чем-то, что держит файлы
в `~/.cache` (вероятно Spotlight/`mds`). Аннотации при этом **целы** — они в `.jsonl`,
а не в дереве. Но пока нормализация не пройдёт и не будет вызвано
`index_repository(repo_path=".../index_src", mode="fast")`, граф будет отдавать эти функции
как `UNANNOTATED`, ровно как предупреждает шпаргалка. Кто следующий тронет корпус — пусть
повторит нормализацию (возможно, после `mdutil -i off` на `~/.cache`).
