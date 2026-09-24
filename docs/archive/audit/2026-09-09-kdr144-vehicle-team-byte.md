# KDR-144 разведка: какой team-байт получает техника из vehicles-секции Spawn/*.txt

**Дата:** 2026-09-09 · **Бинарь:** `/tmp/kdgame_copy.exe` (kdgame.exe, x86-32) · idalib IDA 9.4
**Вопрос:** читатель sub_516670 = `movzx byte [ecx+8]` — что лежит в младшем байте слова признаков @+8 у техники при расстановке из таблиц Spawn: литерал из колонки team, всегда 1, или иное?

## Вывод (выжимка)

1. **Техника из vehicles-секции получает байт ИЗ КОЛОНКИ `team`, а не «всегда 1».** Точная запись:
   парсер vehicles **sub_54E3B0** читает колонку `team` (указатель заголовка `0x704C78`→`"team"`),
   конвертирует строку вызовом **sub_549160** @ `0x54ECE0` (`"player"|"p"`→**4**, `"enemy"|"e"`→**2**,
   `"civilian"|"c"`→**8**, `"none"|"n"`→**1**, иное — исключение), и тут же применяет:
   `0x54ECE5: mov eax,[esi]` (vptr приёмника = EntityBuilder-vtable `0x68FB20`),
   `0x54ECEC: push [ebp+var_208]` (код), `0x54ECF2: push edi` (созданная сущность),
   **`0x54ECF3: call dword ptr [eax+14h]`** → слот +0x14 = **sub_51FDF0** (EntityBuilder::setTeam, слот в vtable @ `0x68FB34`).
   Тело sub_51FDF0: `v2=[a1+8]; [a1+8] = (v2 & ~(byte)v2) | a2` — перезаписывает **только младший байт**, сохраняя `kind|0x10001` из базового конструктора sub_511710, и кидает события side-change (`sub_50F660(a1,2,0)` и `(a1,3,0)`).
2. Значит для **(а) patrol_drone (h_house.txt, team=enemy) → байт 2** и **(б) city_bus_02 (china_town.txt, team=enemy) → байт 2**.
3. **Байт 1 («ничья») остаётся только там, где team не задан** — это скриптовый путь: `spawn`-команды уровня (sub_630730 `PoL::SpawnActDetails::SpawnOnlyWithSysId`, sub_630210 → слот +0xC спавнера sub_54BFD0 = «запомнить имя + событие») не имеют team-колонки → сущность остаётся с конструкторским `kind|0x10001` (байт 1). **Поэтому скриптовый трамвай = side 1, а табличные city_bus_02/дроны = 2.** Прошлый вывод «скриптовый трамвай city_bus side=1» корректен, но обобщать его на всю vehicles-секцию нельзя.
4. Люди (people-парсер **sub_54C000**, секция `"people"` `0x704A8C`): та же схема — sub_549160 @ `0x54C89A` → `call [eax+14h]` @ `0x54C8AD`. Торговцы (traders-парсер **sub_54D270**, секция `"traders"` `0x704A90`): team-колонки нет, **литерал `push 8` @ `0x54DAE1`** → байт 8 (civilian).
5. **Следствия для порта.** Маска посадочного курсора `test al,0xD` @ `0x573542` (после is_shipment sub_517340) пропускает side 1 (none) / 4 (player) / 8 (civilian) и **не пропускает 2 (enemy)**: вражеские дроны/автобусы не дают Shipment-курсор, ничья техника и трамвай — дают. То же в `visit_human`-обходах: `side_code & 0xD` в оригинале реально различает вражескую (2) технику. В порту `team_byte_for` обязан маппить по sub_549160: enemy→2, player→4, civilian→8, none→1, и применять set-team ПОСЛЕ конструктора (с сохранением старших байтов слова и с обоими событиями side-change).

## Точная цепочка спавна при загрузке уровня

```
GameLogicDetail::UsualLogicFrame::init sub_50C4C0
  └─ (dword_70FD74 = SpawnDetail::UsualSpawner, RTTI ".?AVUsualSpawner@SpawnDetail@@")
     call [vtable+44] sub_54DD60            ; спавн всего уровня (scripts/spawn/<level>.txt)
      └─ sub_549BC0(a2, a3, acceptors, last_name)
         ├─ sub_54E3B0  ← секция "vehicles" (сравнение @0x54E467 с off_704A94)
         ├─ sub_54C000  ← секция "people"   (off_704A8C)
         └─ sub_54D270  ← секция "traders"  (off_704A90)
```

Внутри vehicles-парсера sub_54E3B0 (на каждую строку, quantity раз):

| шаг | адрес | что делает |
|---|---|---|
| create | `call [esi+0Ch]` (EntityBuilder vslot +0xC = sub_5156A0) | создаёт сущность; база sub_511710 пишет `dword[+8] = kind \| 0x10001` → **байт = 1** |
| team read | `0x54ECD2–0x54ECE0` | колонка `team` (dword_704C7C) → строка → **sub_549160** → код 1/2/4/8 |
| **team apply** | **`0x54ECEC–0x54ECF3`** | `push code; push entity; call [EntityBuilder-vptr+14h]` = **sub_51FDF0** → `byte[entity+8] = code` |
| zone/label | `0x54ED02 / 0x54ED11` | `[vptr+18h]`, `[vptr+1Ch]` |
| direction | `call [esi+2Ch]` после sub_54B1D0 (float) | направление |

Люди: то же в sub_54C000 (sub_549160 @ `0x54C89A`, apply @ `0x54C8AD`, слоты `+4` create / `+20` setTeam / `+24` zone / `+28` label / `+44` direction / `+16` finalize). Торговцы: sub_54D270, `0x54DADf–0x54DAE6: push 8; push edi; call [edx+14h]` — хардкод civilian.

## Конвертер team-строки — sub_549160 @ 0x549160

```
"player"/"p" → 4        (свой)
"enemy"/"e"  → 2        (враг)
"civilian"/"c" → 8      (гражданский)
"none"/"n"   → 1        (ничей)
иначе        → CasusImprovisus "<str>> !"
```
(Доклад 2026-09-09 §1.1 ошибочно называл 8 «вражеской» стороной — по дизасму 8 = civilian, 2 = enemy. Маска `0xD` = {1,4,8}.)

## Сущность и её слово @+8

- Vtable интерфейса **EntityBuilder** (RTTI `.?AVEntityBuilder@@`): COL `0x6A2E2C`, функции с `0x68FB20`;
  слот **+0x14 = 0x51FDF0 setTeam(entity, code)**; слот +0x0C = 0x5156A0 createEntity; `+0x38`-область — геттеры (sub_516670 = `movzx byte [ecx+8]`).
- Базовый конструктор **sub_511710**: `dword[this+8] = a2 | 0x10001` (a2 = kind, у техники 0x200 → слово `0x0002xx01…`, младший байт 1). Старшие байты переживают setTeam (он маскирует только байт 0).
- Прототипы: sub_514CD0(256=people→HumanInfo 0x511A90, **512=vehicle→VehicleInfo 0x512390**, 1024=item→0x57CD40).
- Скриптовый спавн (без team): sub_630730 (SpawnOnlyWithSysId) и sub_630210 (слот +0xC спавнера sub_54BFD0) — team не применяют → байт остаётся 1.

## Данные (Spawn/*.txt, формат: `имя phase zone quantity label direction team`)

- `h_house.txt:28` — `patrol_drone 0.1.2 patroldrone 2 pt_p 1-12 enemy` → **байт 2**
- `china_town.txt:43–48` — `city_bus_02 … enemy` (и `_02a/_02b/_02_2*`) → **байт 2**; `patrol_drone/cyber_spider → enemy(2)`, `trade_bot/advert_bot → civilian(8)`, `jeep/police_car → none(1)`.
- Скриптовые трамваи `china_train1/2` (bus train01/train02) — не из таблицы → **байт 1**.

## Для порта (чек-лист)

1. Парсер vehicles: колонки `phase zone quantity label direction team` (+`dont.spawn.if.no_space`); team обязателен (throw при неизвестном значении).
2. `team_byte_for`: enemy→2, player→4, civilian→8, none→1; traders — литерал 8.
3. Порядок: создать сущность (слово @+8 = `kind|0x10001`), затем set-team маскировкой младшего байта + события side-change #2 и #3 (`sub_50F660`).
4. Курсор/обходы: `side & 0xD != 0` ⇔ {none, player, civilian} → Shipment-курсор; enemy (2) — нет. Не сводить «не-свой» к 1.
