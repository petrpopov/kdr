# Аудит 2026-09-08 — KDR-30 (навык вождения) и KDR-31 (срок ShipmentActivity)

Чистая разведка `/tmp/kdgame_copy.exe` (копия kdgame.exe 1.64, base 0x400000), idalib + IDA 9.4
hexrays. Порт не правился. Все адреса VA. Данные:
`/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/Logic/`.

---

## KDR-30 — навык вождения пассажира (+0x38): колонка и писатель

### Ответ коротко

**+0x38 заполняется колонкой `mechanics` из people.txt.** Никакой отдельной «drive»-колонки
у человека нет (36 колонок шапки people.txt её не содержат — проверено по заголовку).
Порог же носителя (`прототип+0x60`, читатель `sub_5165B0`) — по-прежнему tech.txt `drive`.

### Цепочка объектов

```
пассажир (Entity) --+0x18--> HumanContext (0x124 байта, ctor sub_511880)
HumanContext      --+0x4C--> объект-статор 0x70 байт (ctor sub_511DF0)  ← ЭТОТ объект
объект-статор     --+0x38 --> int «навык вождения» (читатель sub_5165A0: mov eax,[ecx+38h])
```

[ДИЗ 0x5165A0] `sub_5165A0: mov eax, [ecx+38h]; ret` — геттер навыка.
[ДИЗ 0x538050] `sub_538050: mov eax, [ecx+18h]` — геттер HumanContext из Entity
(подтверждает звено «пассажир+0x18»).
[ДИЗ 0x516680] `sub_516680: mov eax, [ecx+4Ch]` — геттер объекта-статора из HumanContext
(dword-индекс 19 = байт 0x4C).

### Писатель-инициализатор — конструктор статора sub_511DF0

`sub_511DF0` (запись `mov [esi+38h], eax` в двух местах: [ДИЗ 0x511E85] и [ДИЗ 0x511EDA])
копирует 8 параметров из HumanInfo в статор. Ветка по умолчанию (без загрузки из
сейва/скрипта) в псевдокоде:

```text
a1[7]  = v4[16];  // HumanInfo+0x40 = health
a1[8]  = v4[18];  // HumanInfo+0x48 = wisdom
a1[9]  = v4[17];  // HumanInfo+0x44 = morale
a1[10] = v4[21];  // HumanInfo+0x54 = accuracy
a1[11] = v4[19];  // HumanInfo+0x4C = strength
a1[12] = v4[20];  // HumanInfo+0x50 = reaction
a1[13] = v4[23];  // HumanInfo+0x5C = dexterity
a1[14] = v4[22];  // HumanInfo+0x58 = MECHANICS   ← наш +0x38
```

Смещения HumanInfo сверены с загрузчиком people.txt **sub_5193A0** (единственный потребитель
всех 38 кэш-пар колонок `dword_70302C..dword_703158`, заполняемых резолвером имён
`sub_51B8D0`): там каждая колонка пишется по фиксированному смещению, в том числе
`mechanics → *(a1+88)` ([псевдокод sub_5193A0], кэш-пара dword_70307C/703080).
HumanInfo+88 (88/4 = dword 22) = mechanics. ⇒ **+0x38 статора = mechanics из people.txt**.

Вторая ветка sub_511DF0 (тип сущности 1 или 4 + валидная запись) грузит те же поля из
структуры сохранения/скрипта спауна (`a1[14] = v7[12]`).

### Писатель-модификатор — sub_514430 (единственный инкрементатор)

Полный скан .text на `mov/add/inc/sub [reg+38h]` (201 функция с mov, 22 с немодами) даёт
для объекта-статора ровно одного писателя-модификатора:

[ДИЗ 0x51444c..0x514468] `sub_514430` (thiscall, this = статор, arg = дельта):

```asm
mov  ecx, [edx+6Ch]        ; менеджер (dword 27 статора)
mov  eax, [ecx+8]
shr  eax, 14h
test al, 1
jnz  exit                  ; флаг-блок: [менеджер+8] & 0x100000 → не менять
mov  eax, [ecx+18h]
mov  eax, [eax+50h]
mov  esi, [eax+18h]        ; MAX = *(*( *(stator+0x6C) + 0x18 ) + 0x50 ) + 0x18
mov  eax, [edx+38h]
add  eax, arg_0            ; навык += дельта
jns  short +               ; кламп снизу: <0 → 0
xor  eax, eax
+    cmp  eax, esi
     cmovg eax, esi        ; кламп сверху: >MAX → MAX
     mov  [edx+38h], eax   ; ЗАПИСЬ
     push 0; push 11h; ... call sub_50F660   ; notify(менеджер, событие 17, 0)
```

Вызовы sub_514430 (ровно два):

1. **sub_5C3770** [ДИЗ 0x5C37CF] — «перенос базовых статов из info-копии в статор».
   `delta = sub_538050(esi)` где esi = `HumanContext+0x50` — второй подобъект (0x28 байт,
   ctor sub_511B70), чьё поле +0x18 тоже копия `HumanInfo+88` (mechanics) [диз 0x5C37C7:
   `call sub_538050` = `mov eax,[ecx+18h]`... точнее `sub_538050` читает `[esi+6]` dword =
   байт +0x18]. Сам sub_5C3770 вызван из **sub_5C3AE0** (пересчёт статов по всем сущностям:
   сначала `sub_514BC0` — сброс бонусных dword 28..68 HumanContext, затем перенос) —
   это путь levelup/спауна: базовый mechanics доехал до статора.
2. **sub_589840** [ДИЗ 0x58996D..0x589972] — «применить бонусы надетого» (Suit/имплант):
   `push [esi+20h]` → дельта из поля +0x20 модификатора экипировки. Парный геттер бонуса
   по индексу — sub_589D00 (case 5 → sub_5165A0). Противоположный знак дельты подаёт
   снятие (sub_514310 с суммой полей).

Внешних писателей +0x38 больше нет (скан 0x50F000..0x560000 и всего .text: прочие
`mov [reg+38h]` — другие классы: стратегии HumanContext +0x38, слот экипажа и т.п.).

### Данные people.txt (колонка mechanics)

Файл: `Scripts/Logic/people.txt`, 166 строк бойцов, 13 `hero`.

- диапазон mechanics: **0..120** (все 166 значений числовые);
- ненулевой mechanics у 68 строк;
- герои: jerom 120, big_bob 80, moru 45, mack_hero 40, oilrill 40, tony 25, job 20,
  husky 10, player 0, katrin 0, anna 0, jenny 0, dinara 0.

Сравнение с порогами tech.txt `drive` (колонка 30): легковые 20–35, фургоны/танки 20–100,
`city_bus_*` — **800**. Т.е. «порог <= навык» (`carrier::takes_the_wheel`): на легковушку
сядут почти все с ненулевым mechanics; автобус 800 требует прокачки mechanics выше 120
(система levelup: базовые растут в HumanInfo, статор пересчитывается sub_5C3AE0→sub_5C3770).

### Следствие для порта (carrier.rs)

«навык пассажира» в `takes_the_wheel` — **не** аргумент-загадка, а значение `mechanics`
бойца: `people.txt: колонка mechanics → HumanInfo+0x58 → (spawn) статор+0x38` → сравнение
с `tech.txt: drive → прототип+0x60`. `None`-заглушку навыка можно заменить реальным
источником; «повышение» навыка (sub_514430) и бонусы экипировки — отдельная механика,
для базовой посадки не нужна.

---

## KDR-31 — ShipmentActivity: конструктор, писатель срока, создатель

### Конструктор

**`sub_5BD080` @ 0x5BD080** — единственный xref на vtable **0x697F70**
(`??_7ShipmentActivity@@6B@`; RTTI `??_R0?AVShipmentActivity@@` @ 0x708BFC).
Базовый класс Activity — vtable `0x697E48`, слот 1 (tick) там `_purecall`.

Раскладка объекта (0x38 байт, `operator new(0x38u)` в фабрике):

| смещение | тип | содержимое |
|---|---|---|
| +0x00 | vftable | `ShipmentActivity::vftable` (0x697F70) |
| +0x04, +0x08 | float | поля базы Activity (обнуляются) |
| +0x0C | ptr | декоратор-стратегия: `UpdateMPDrv` (sub_5BF9C0) или цепочка `StanceChangeDrv` (sub_5C07E0) |
| +0x10 | float | результат `CameramanImp` singleton vtable+36(e1, e2) (время маршрута) |
| **+0x14** | float | **срок**: `max(param11(e1), param11(e2))` — см. ниже |
| +0x18 | ptr | сущность №1 — «груз» |
| +0x1C | ptr | сущность №2 — «транспорт» |
| +0x20, +0x24 | ptr | два `ActivityStatusSender` (sub_5C1130, `PoL::EntityRef<BaseEntity>`, уведомление 43) |
| +0x28.. | векторы | подписки наблюдателей (метод slot 5 sub_5BD7A0) |

### Писатель +0x14 (срок)

Единственный писатель — сам конструктор [псевдокод sub_5BD080]:

```text
this[5] = 0.0;                        // +0x14 = 0
v7 = *(e1 + 0x10); a = v7->vtbl[6](v7, 11);   // GraphX::get(11)
v8 = *(e2 + 0x10); b = v8->vtbl[6](v8, 11);
this[5] = max(a, b);
```

«Параметр 11» — виртуальный геттер граф-представителя сущности
(`Entity+0x10` = GraphHuman/GraphVehicle/GraphThing, ctor-цепочка sub_5460E0 → sub_545720):

- `GraphThing` vtable 0x692500, слот 6 = `sub_4ED350` — **константа 0**;
- `GraphHuman` vtable 0x692534, слот 6 = `sub_545F00` → при аргументе != 1 зовёт `sub_545CF0(11)`;
- `GraphVehicle`/`GraphEntity` слот 6 = `sub_545CF0` — switch по индексу 0..15; **cases 10 и 11
  уходят в default → `fldz`** [ДИЗ 0x545EB0: `fldz; ret 4`].

⇒ **при текущем коде движка срок +0x14 всегда 0.0** (обе ветки max дают 0.0).
Внешних писателей +0x14 не найдено: скан «пишут [reg+14h] и читают часы dword_70D960» дал
11 функций, каждая относится к другим классам активностей (sub_5BB470 — иная раскладка,
+0x18; sub_5BEC50/sub_5BEEE0/sub_5BA230 — трассеры/диспетчер, не ShipmentActivity).
Т.е. «срок» здесь — **константа 0 из конструктора** (ни часы+дельта, ни поле приказа),
а осмысленное время маршрута лежит рядом, в **+0x10** (результат
`CameramanImp::vtable+36(e1,e2)` — singleton `sub_52B850`, глобал dword_70FBBC).

Интерпретация тика согласуется: `[tick sub_5BD230]`:

```text
if (стратегия+0x0C) strategy->vtbl[2](this, tick);
if (clock dword_70D960 > this+0x14)              // 0.0 → истинно сразу
    if (sub_515EE0(HumanContext(e1)) == 0)       // ctx+280 (dword 70) == 0 — «свободен»
        strategy->vtbl[3](this, tick);           // финал стратегии
        sub_55D000(e1); sub_538050(e2); sub_516E60(e1);   // notify(сущность, событие 7)
return Activity::vtbl[2](this, this+0x14 > clock);  // sub_5BB430: «жива ли» = false
```

Геттер часов `sub_5C6A00` = `fld dword_70D960` — глобальное игровое время.

### Кто и когда создаёт

Единственный caller конструктора — фабрика **`sub_5AE1B0`** [ДИЗ 0x5AE2A9]:

```text
sub_5AE1B0(e1, e2, flags):
  if (flags < 0)        v3 = StanceChangeDrv(e2, StanceChangeDrv(e1, 0))    // 0x18-байт
  if (flags & 1)        v3 = UpdateMPDrv(e1, dword_703F4C, v3)             // 0x14-байт
  v6 = CameramanImp()->vtbl[9](e1, e2)                                     // время маршрута
  return new(0x38) ShipmentActivity(e1, e2, v3, v6)
```

Вызов из игры: `sub_567DF0` — **слот 2 (vtable+8) класса `HumanShipmentManager@GameFormDetail`**
(vtable `0x693E68`, RTTI `.?AVHumanShipmentManager@GameFormDetail@@`):

```text
sub_567DF0(this):  return sub_5AE1B0(this+0x1C, this+0x24, 32899 /*0x8083*/);
```

т.е. активность создаёт **UI-менеджер перевозки GameFormDetail** из двух выбранных в форме
сущностей (`this+0x1C` = груз, `this+0x24` = транспорт) в момент подтверждения действия
игрока «перевозка» (метод vtable+8 менеджера). Флаги 0x8083: бит 0 → создаётся только
декоратор `UpdateMPDrv`; ветка `flags < 0` (StanceChangeDrv) не выполняется.

### Следствие для порта (activity.rs)

- Срок ShipmentActivity — не «поле приказа» и не «часы+дельта»: конструктор кладёт
  `max(get_param11(груз), get_param11(транспорт))`, и все реализации get_param11 в 1.64
  возвращают 0.0 → активность истекает на первом же тике при свободном контексте
  (`HumanContext+280 == 0`, геттер sub_515EE0).
- Если в порту хочется «настоящего» срока — это +0x10 (CameramanImp vtable+36), а не +0x14.

---

## Метод и воспроизводимость

- Инструмент: `.venv-ida/bin/python` + idapro.open_database('/tmp/kdgame_copy.exe', True).
- Скрипты разведки: /tmp/kdr_recon_a*.py, /tmp/kdr_recon_b*.py (эвристика скана писателей:
  `ida_ua.print_insn_mnem == mov/add/inc/...` + `insn.ops[0].type == o_displ && addr == смещение`).
- Ключевые функции-якоря: sub_5165A0/5165B0 (геттеры навыка/порога) → sub_516770 (ленивая
  загрузка people.txt) → sub_51B8D0 (резолвер колонок) → sub_5193A0 (HumanInfo из people.txt)
  → sub_511DF0/sub_511B70 (статоры HumanContext) → sub_514430 (писатель +0x38);
  0x697F70 → sub_5BD080 → sub_5AE1B0 → sub_567DF0 → HumanShipmentManager vtable 0x693E68.
