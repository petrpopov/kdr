# Аудит 2026-09-09 — езда на машине: UpdateMPDrv, пул очков машины (+0x40), маршрут и движение, что видит игрок

Чистая разведка `/tmp/kdgame_copy.exe` (kdgame.exe 1.64, base 0x400000), idalib + IDA 9.4
hexrays. Порт не правился. Все адреса VA. Данные:
`/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/`
(⚠️ CP1251 — только `iconv`/`rg -a`). Предыдущие отчёты:
`2026-09-08-kdr25-kdr30-31-driver-shipment.md`, `2026-09-08-kdr25-kdr36-second-pass.md`.

Терминология разведки: «контекст сущности» = `[entity+0x18]` (геттер `sub_538050`); у машины
это `VehicleContext` (vtable `0x6900F8`, ctor `sub_512240`), у человека `HumanContext`
(`0x6900E0`, ctor `sub_511880`), у которого `+0x4C` — «статор» 0x70 байт (ctor `sub_511DF0`,
см. KDR-30).

---

## 1. Декоратор UpdateMPDrv (sub_5BF9C0) — чьи и сколько очков

### Устройство класса

Объект 0x14 байт [ДИЗ 0x5BF9C0]:

| смещение | содержимое |
|---|---|
| +0x00 | vtable `??_7UpdateMPDrv@@6B@` = `0x698074` (Driver-интерфейс) |
| +0x04 | следующее звено цепочки Driver (деструктор `sub_5BF800` зовёт его vtbl[0]) |
| +0x08 | подобъект `EntityVisitor` (вторая vtable `0x698088`) |
| +0x0C | **цена** (int, аргумент ctor) |
| +0x10 | сущность e1 (аргумент ctor) |

Базовый интерфейс `Driver` (vtable `0x697FEC`): слоты 1/2/3 — purecall; `DecoratorDrv`
(`0x698000`) даёт форвардеры `sub_5BF290`/`sub_5BF220`/`sub_5BF200` на `+0x04`. Уточнение к
KDR-31: сигнатура ctor — `(this, e1, cost, next)`, т.е. `sub_5AE1B0` кладёт в +0x0C **цену**
`dword_703F4C`, а не «менеджер».

### Когда списывает

Тик активности зовёт цепочку: slot2 (update) — периодически, slot3 (finish) — в конце.
`UpdateMPDrv` переопределяет только finish = `sub_5BF9F0`: он делает
`e1->accept(this+8)` и форвардит дальше по цепочке. Accept двойной:

- `VehicleEntity::vft[4]` = `sub_4BA980` → `visitor->vtbl[+4]` = **visit-машина `sub_5BFA50`**;
- `HumanEntity::vft[4]` = `sub_5140B0` → `visitor->vtbl[+0xC]` = **visit-человек `sub_5BFA20`**.

### Что именно списывает

```
[ДИЗ 0x5BFA50] visit-машина: ctx=[e+0x18]; mp=sub_5164F0(ctx)   ; mov eax,[ecx+40h]
             → sub_518E70(ctx, mp − cost)                       ; Inc-сетатель пула МАШИНЫ
[ДИЗ 0x5BFA20] visit-человек: статор=sub_516680([e+0x18])       ; [ctx+0x4C]
             → sub_518DF0(статор, −cost)                        ; статор+0x0C, пул ЧЕЛОВЕКА
```

⇒ **списываются очки САМОЙ сущности e1** (той, которую фабрика декорирует): при езде это
машина, при перевозке пассажира — «груз»-человек, при использовании — юзер. Очки «водителя»
отдельно езда не трогает.

### Сколько списывает (аргумент cost по фабрикам)

| фабрика | активность | cost |
|---|---|---|
| `sub_5AE1B0` (флаг 0x…&1) | ShipmentActivity (`0x8083`) | `dword_703F4C` = **movepoints_for_shipment** |
| `sub_5AD740` | Landing (0x34, ctor `sub_5BCDF0`) | `dword_703F50` = **movepoints_for_landing** |
| `sub_5AE860` | Use (0x38, ctor `sub_5BB190`) | `dword_703F48` = **movepoints_for_use** = 3 |
| `sub_5ADFC0` | (0x44, ctor `sub_5BC980`) | константа **1** |
| `sub_5AD870` / `sub_5ADBC0` | **MoveActivity** / MultiMoveActivity | `sub_516510(ctx) = [ctx+0x38]->vft[4]()` = **цена шага** (для машины = speed, см. §2) |

Писатель глобалов — лоадер `scripts/pol/unit_inv.txt` `sub_531020`
(`[0x532128] mov dword_703F4C, eax`; ключ `"movepoints_for_shipment"`, соседи
`movepoints_for_use`/`_landing`/`_swap`).

[ДАН] В данных КДР `pol/unit_inv.txt` ключей `movepoints_for_shipment`, `movepoints_for_landing`,
`movepoints_for_swap` **НЕТ** (есть только `movepoints_for_use = 3`) → глобалы остаются 0 (BSS):
посадка/высадка/своп в КДР **бесплатны**, UI-гейт «не хватает очков» на них не срабатывает.
Стоковый unit_inv.txt ВЗ:ПИ на диске не найден — сравнить не с чем (не установлено).

### Guards сетателей очков

- Inc-форма машины `sub_518E70`: guard `[ctx+0x4C] → [entity+8] & 0x100000`, затем
  `sub_5C3800()` (`byte [dword_7112EC+16] == 0` — вне боя, как в порту), кламп `max(0,…)`,
  запись `[ctx+0x40]`, при изменении UI-notify `sub_50F660(entity,10,0)`.
- Inc-форма человека `sub_518DF0`: тот же guard через `[статор+0x6C]`, инкремент `статор+0x0C`.
- Set-формы: машина `sub_51FD00`, человек `sub_51FCC0` — рефилл начала хода (см. KDR-36).

---

## 2. Пул очков машины — полный цикл («core[+64]» = VehicleContext+0x40)

### Где живёт

`VehicleContext` ctor `sub_512240` [псевдокод]:

```
ctx+0x3C = [info+0x40]  // health
ctx+0x40 = [info+0x54]  // ТЕКУЩИЕ ОЧКИ ХОДА, старт = колонке movepoints tech.txt
ctx+0x44 = [info+0x68]  // shots
ctx+0x48 = 0            // «экипаж/стратегия» — заполняет спавн sub_5157D0
ctx+0x4C = entity
```

Две «морды» одного пула:

1. **Прямая**: get `sub_5164F0` = `[ctx+0x40]`; Inc `sub_518E70`; Set `sub_51FD00`.
2. **Через объект-стратегию движения `ctx+0x38`** (креатор `sub_580930(1, entity)` →
   `VehicleMoveStrategy`, ctor `sub_57F2C0`, 0x0C байт: +4 speed, +8 entity):
   - виртуальный «остаток» `vft[3]` = `sub_581B00`: **`[ctx+0x40] / speed`** — очки,
     выраженные в ШАГАХ (его читают `ctx->vft[3]` `sub_516750`, поле пути, UI-гейты);
   - `vft[4]` = `sub_59C750` = `[strat+4]` = **speed** — цена одного шага;
   - `speed = 4 − [VehicleInfo+0x64]/25`, кламп снизу 1 [ДИЗ 0x57F2C0]; `sub_4714C0` =
     `mov eax,[ecx+64h]` — колонка **dexterity** tech.txt (колонка 27).

[ДАН] tech.txt: dexterity 40..80 → speed 3/2/2/1 (целочисленное деление): `car_01` mp=70
dex=60 → speed 2 → 35 шагов на ход; `roby` dex=80 → speed 1. `movepoints` (колонка 5) —
машины 0..100, автобусы в этом же диапазоне.

### Полный цикл

1. **Рождение**: `ctx+0x40 := tech.movepoints` (ctor `sub_512240`).
2. **Начало хода**: Set-форма `sub_51FD00` := `tech.movepoints` — первый проход
   `sub_5573C0` (свои юниты стороны, `EntityTurnCalcer::visit VehicleEntity` `sub_5309B0`)
   и второй проход (чужие машины, гейт `capacity != 0`) — полностью разведено в
   KDR-36; здесь дополнение: это **SET**-форма с guard `0x100000` и UI-notify 10.
   Остаток прошлого хода не сохраняется (перекрывается рефиллом); отдельного обнуления
   в конце хода не найдено (не установлено).
3. **Езда**: за каждый завершённый шаг (см. §3) Inc-форма `sub_518E70` снимает
   `speed` очков (`cost` из UpdateMPDrv-посетителя).
4. **Бюджет/отображение**: «сколько шагов ещё можно» = `[ctx+0x40] / speed` (vft[3]);
   гейт «а можно ли вообще шаг» = `MP >= price` (MPLimitDrv-visit, §3).

### Связь с очками водителя

При езде тратится **только пул машины** (`ctx+0x40`). Пул водителя (`статор+0x0C`,
Set `sub_51FCC0` / Inc `sub_518DF0`) расходуется на его собственные действия — в т.ч.
на посадку/высадку пассажиром-«грузом» (`movepoints_for_shipment`/`_landing`; в данных
КДР = 0, т.е. фактически ничего не тратится). Портированная модель «у тела один баланс
`current_mp` = `stats[+0x0C]`» (`movepoints.rs`) для людей подтверждается; для техники в
порту баланса нет (`current_mp: None`) — вот его оригинальное устройство: `VehicleContext+0x40`
пул + `speed` цена шага + рефилл из колонки `movepoints`.

---

## 3. Движение управляемой машины

### Приказ и маршрут

`EntityMoveManager@GameFormDetail` (vtable `0x693CA0`; синглтон `dword_710D8C`):

- `vft[1]` = `sub_568480` — исполнение приказа движения:
  - мультивыбор (`byte_70DCA6`): сбор выбранных → `sub_5ADBC0` → **MultiMoveActivity**
    (0x48, ctor `sub_5BD4B0`, декораторы те же, флаги 0x8FBB);
  - одиночное: поле проходимости `sub_55C270` (визитор
    `PassFieldCalcer@PathUtilsDetail` vtable `0x6935B8`): **радиус поля = текущий остаток
    шагов** `ctx->vft[3]()`; для техники отдельный визитор `sub_55D4C0` → `sub_55A3D0`
    (передаёт сущность — учёт габарита; внутренности не разобраны; tech.txt колонка
    `size` tiny/small/large/huge ↔ порт `TechSize::occupied_rings` — согласуется);
  - путь `sub_55C2E0` (`PathCalcer` vtable `0x693608`, визитор `sub_55D570` → `sub_55A720`);
  - если длина пути > остатка (`ctx->vft[3]()`) → флаг `|= 4` → добавится **MPLimitDrv**
    (обрезка по очкам);
  - `sub_5AD870(entity, path, 0x8FBB)` → **MoveActivity** (0x50, ctor `sub_5BB5D0`).
- Проверка водителя при взятии машины — `sub_56BB00` (зовут `sub_568070`/`sub_569110`):
  `VehicleInfo+0x34 == 0` (`sub_517340`) → техника требует водителя; `== 1` (`sub_517300`)
  → самодвижущаяся (роботы). «Водитель за рулём» = `[ctx+0x48]->vft[8]` = `sub_516360`.
  Если водителя нет и в реестре не нашлось человека, чья текущая активность (`ctx+0x118`)
  указывает на эту машину — игроку показывается **«gf_no_driver»** (строка `0x693CBC`).
  Порт уже моделирует (`carrier.rs NO_DRIVER_KEY`, `scene.rs warn_if_the_move_order_has_no_driver`).

### MoveActivity (sub_5BB5D0) и пошаговый цикл

Поля: +0x0C цепочка Driver, +0x14 `MovementController` (вторая база, vtable `0x697E9C`),
+0x28 состояние, +0x38 entity (EntityRef), +0x4C флаг вида движения.

- Тик `sub_5BB8B0`: на первом тике — notify(entity,7), запрос цепочке slot2 `(act,1)`; если 0
  → отмена (`sub_55CD10`) и финиш. Иначе граф `[e+0x10]` = GraphVehicle:
  `vft[7]`/`vft[8]` (`sub_547700`/`sub_5475A0`) кладут задание (kind 8) в менеджер анимаций
  (`sub_403F60`), передав `act+0x28` (состояние) и `act+0x14` (контроллер).
- **За шаг**: контроллер slot3 = `sub_5BBA40` [ДИЗ 0x5BBA44: `mov ecx,[edi-8]` = цепочка]:
  сначала chain slot3 (finish → UpdateMPDrv-visit **списывает speed** из `ctx+0x40`),
  если 0 → стоп; затем chain slot2 (update → лимитёры решают, можно ли ещё шаг:
  MPLimitDrv `sub_5BF8E0`/`sub_5BF880` при флаге 0 шлют notify(7,0) и подменяют ответ на
  «стоп»; бюджет «MP/цена» — `sub_581A90`). Порядок **списание → бюджет** совпадает с
  портом (`movement.rs MovingBody::advance`).
- MPLimitDrv (`sub_5BF7C0`, ctor-флаг=1): visit-машина `sub_5BF980`:
  `flag = ([ctx+0x40] >= cost)`; visit-человек `sub_5BF940`: `статор+0xC >= cost`.
- Прочие декораторы 0x8FBB: `UpdateVisMapDrv` (бит 2, `sub_5C0B00`), `PathShowDrv` (бит
  0x10, `sub_5C0190`), `StepLimitDrv` (бит 8, `sub_5C03A0`), `ReactionDrv` (бит 0x200,
  `sub_5BFA80`), `StanceChangeDrv` (бит 0x80, `sub_5C07E0`).
- «Автобус»: отдельного класса «управляемой езды» нет — машину водит обычный MoveActivity;
  `BusCrewStrategy` (`0x694704`) и `BusyCrewStrategy` — стратегии ИИ-перевозки: фабрика
  `sub_580650`: 0 = Usual (игрок, ставит спавн `sub_5157D0`), 1 = Busy
  (FeralCarNode `sub_596E20` — «дикая машина»), 2 = Bus (BusNode `sub_596BD0`);
  их slot3 (`sub_5804D0`/`sub_580470`) — гейты посадки (упомянуты в KDR-36).
- `VehicleMoveStrategy+4` (speed) используется и как множитель анимации
  (`turn_angle_for_1mp = 90.0°` → `dword_703F64` в радианах, лоадер `sub_531020` —
  повороты машины тоже стоят очки; читатели не искались).

### Пассажиры при езде

Ездит **один** MoveActivity на машину; пассажиры — груз машины (`ctx+0x48` экипаж).
Кода, автоматически сажающего группу при приказе езды, не найдено (не установлено): посадка
индивидуальна — на каждого пассажира UI `HumanShipmentManager` создаёт отдельный
`ShipmentActivity` (см. KDR-31), списывая `movepoints_for_shipment` с пассажира. «Вся группа
в машине едет» = сели те, кого посадили; едут они пассивно.

---

## 4. Что видит игрок (сообщения и гейты)

| сообщение | где | условие |
|---|---|---|
| `gf_no_ent` | `sub_563D70` | нет выделенной сущности |
| `gf_in_crew` | `sub_563D70` [0x563FBE] | выбранный боец занят активностью (`ctx+0x118 != 0`, геттер `sub_515EE0`) — в т.ч. сидит в машине/едет |
| `gf_no_mps` | `sub_563D70` | путь до точки длиннее остатка шагов (`path_len > this+8` при `!sub_5C3800()`) |
| `gf_no_mps` | `sub_564520` [0x564B00] | посадка: `*(*(ctx(груз)+0x4C)+0xC) < dword_703F4C` (в КДР цена 0 → не срабатывает) |
| `gf_no_hum` / `gf_no_veh` | `sub_564520` | не выбраны груз/транспорт |
| `gf_out_of_rng` | `sub_564520` → `sub_52CBC0` (`AccessibilityCalcer`) | транспорт вне досягаемости |
| `gf_full_veh` | `sub_564520` → `sub_514A40` | `[ctx+0x48]->vft[3]` — нет свободного места |
| `gf_no_driver` | `sub_56BB00` [0x564CBC-область] | техника требует водителя (`VehicleInfo+0x34==0`), за рулём никого |

Выделение машины с экипажем: приказ езды берёт **машину** (e1 = транспорт как «груз»-идентичность
`vft[5]`/`vft[7]` = `sub_514BB0 return this`); выбранный внутри боец недоступен для отдельных
приказов (`gf_in_crew`).

---

## 5. Сверка с портом (без правок)

- `logic/movepoints.rs`: воспроизводит человеческую арифметику (`sub_57EA80`, `sub_518DF0`,
  `sub_51FCC0`, бюджет `sub_581A90`) — подтверждается; заявленное «оригинал держит баланс в
  `stats[+0x0C]`» точно. Для техники баланса нет — новое знание: пул `VehicleContext+0x40`,
  цена шага `speed = 4 − dexterity/25 (min 1)`, остаток в шагах `pool/speed`, рефилл из
  `tech.movepoints` (KDR-36).
- `logic/movement.rs`: `MovingBody::advance` «spend → budget» на каждом milestone — ровно
  порядок `sub_5BBA40`.
- `logic/activity.rs`: таблица активностей и биты декораторов (UpdateMPDrv/MPLimitDrv/
  StepLimitDrv) — подтверждены (+`ReactionDrv` 0x200, `PathShowDrv` 0x10,
  `UpdateVisMapDrv` 0x2).
- `logic/carrier.rs`: `capacity`-гейт, `takes_the_wheel`, `NO_DRIVER_KEY` — подтверждены;
  местоположение «needs driver» в оригинале — `VehicleInfo+0x34 == 0`, «водитель за рулём» —
  `sub_516360` (объект экипажа `ctx+0x48`, vft[8]).
- `level/scene.rs`: `board_carrier`, `start_move_along`,
  `warn_if_the_move_order_has_no_driver` — соответствуют найденному контуру.
- `logic/people.rs` `TechSize::occupied_rings` — колонка `size` tech.txt; поле проходимости
  для техники в оригинале строится отдельным visit'ом (`sub_55A3D0`) — согласуется, детали
  поля не разобраны.

## 6. Ключевые адреса

| что | адрес |
|---|---|
| UpdateMPDrv ctor / vtable / EntityVisitor vtable | `sub_5BF9C0` / `0x698074` / `0x698088` |
| finish (accept+forward) | `sub_5BF9F0` |
| visit-машина / visit-человек | `sub_5BFA50` / `sub_5BFA20` |
| accept Vehicle/Human | `sub_4BA980` (vft[4]+4) / `sub_5140B0` (vft[4]+0xC) |
| get/Inc/Set пула машины | `sub_5164F0` (+0x40) / `sub_518E70` / `sub_51FD00` |
| get/Inc/Set пула человека (статор+0x0C) | (vft[3] `sub_516750`) / `sub_518DF0` / `sub_51FCC0` |
| VehicleContext ctor (+0x3C/+0x40/+0x44/+0x48/+0x4C) | `sub_512240` |
| спавн машины: экипаж Usual, стратегия движения | `sub_5157D0` → `sub_580650(0)`, `sub_580930(1,e)` |
| VehicleMoveStrategy ctor / vtable / get-остаток / цена | `sub_57F2C0` / `0x694928` / `sub_581B00` / `sub_59C750` |
| speed = 4 − VehicleInfo+0x64/25 | `sub_57F2C0` (+геттер `sub_4714C0`) |
| лоадер unit_inv.txt (movepoints_for_shipment/use/…) | `sub_531020` (запись `0x532128`) |
| EntityMoveManager vtable / приказ / выбор | `0x693CA0` / `sub_568480` (vft1) / `sub_568070`,`sub_569110` |
| проверка водителя + gf_no_driver | `sub_56BB00`; `sub_517340`(+0x34==0)/`sub_517300`(==1)/`sub_516360` |
| PassField / Path / радиус=очки | `sub_55C270`(`0x6935B8`,`sub_55D4C0` veh) / `sub_55C2E0`(`0x693608`) / `ctx->vft[3] sub_516750` |
| MoveActivity ctor / тик / per-step | `sub_5BB5D0` / `sub_5BB8B0` / `sub_5BBA40` (controller slot3) |
| MPLimitDrv ctor/visit/steps | `sub_5BF7C0` / `sub_5BF980`,`sub_5BF940` / `sub_5BF8E0`,`sub_5BF880` |
| граф-постановка движения (kind 8) | GraphVehicle vft[7]/vft[8] `sub_547700`/`sub_5475A0` |
| UI-гейты | `sub_564520` (посадка), `sub_563D70` (gf_in_crew/gf_no_mps), `sub_514A40` (full), `sub_52CBC0` (range) |
| CrewStrategy фабрика / Bus / Busy(дикая) | `sub_580650` / `sub_596BD0` BusNode / `sub_596E20` FeralCarNode |
