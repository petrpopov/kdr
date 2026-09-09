# Разведка KDR-48 (шаг 3) + смерть техники — классы эффектов, фабрики, декали

Дата: 2026-09-09. Источники: граф диза (`codebase-memory-mcp`, проект
`Users-petrpopov-.cache-kdr-recon-kdgame-index_src`), данные КДР (`rg -a`, CP1251),
образ `/tmp/kdgame_copy.exe`. Разведчики: 3 сабагента + координатор. Разметка:
**[ДИЗ]** доказано дизассемблером/псевдокодом, **[ДАН]** доказано данными, **[ГИП]** гипотеза.

Это продолжение `docs/audit/recon-combat-effects.md` (шаги 1–2 сделаны в порту:
`EffectManager`, `preset_id`, проводка `name_for`/`play_hit_effect`/`play_tracer_effect`/
`fresh_meat`). Здесь — то, чего шагу 3 не хватало: маршрутизация фабрик, параметры
классов, декали, смерть техники, стекло.

---

## 1. Фабрик СЕМЬ, и у каждой свой набор type id [ДИЗ]

«Одного switch 1..44 нет». Перегрузки `EffectManager::play` и их ветки:

| функция | сигнатура/назначение | поддерживает id | кто зовёт (thunk) |
|---|---|---|---|
| `sub_49BF30` | `play(name, from, to)` двухточечная | **6, 18, 19, 20, 26, 28, 31, 42** | `sub_546DD0` ← `sub_5BA440` (по кости) |
| `sub_49CE60` | `play(name, pos, dir, up, params)` — самая полная | **2, 3, 4, 6, 11, 12, 13, 14, 15, 20, 26, 27, 28, 29, 31, 32, 33, 35, 40** | `sub_546EA0` ← `sub_5824F0` (смерть техники), `sub_5BA5E0`, `sub_5BE9C0` (взрыв гранаты), `sub_582180/5823E0`, `sub_529C10` |
| `sub_49F010` | `play → float` (длительность полёта) | **1, 7, 8, 9, 10, 11, 17, 25, 27, 28, 36, 37, 38, 39** | `sub_5474F0`/`sub_547520` ← `sub_5BA3B0` (попадание) / `sub_5BA690` (трассер) |
| `sub_49EA10` | `play` + handle (долгоживущие) | 14, 23, 24, 33, 44 | `sub_546DA0` ← куст 0x52 (огонь/взрывы земли) |
| `sub_49B820` | `play` + handle | 14, 15, 16, 21, 22, 23, 34 | `sub_420A50` (статические партикли уровня) |
| `sub_49CDD0` | **без switch**: всегда `GrenadeTracer` (ctor `sub_4EC460(from, dir, 10.0f)`) | — | `sub_546E00` ← `sub_5BE6C0`/`sub_5BEC50` (полёт брошенного) |
| `sub_4A0790` | destruct-фабрика | 2,3,4,6,12,13,14,15,20,28,29,31,32,35,40,**41**; GlassDestruct(30) через `sub_4D1400` | ← `sub_4A03B0` (разрушение объектов) |

**Правило порта: слой с id, которого НЕТ в наборе вызванной перегрузки, молча не
порождается** — как и у оригинала (`sub_49BF30` п.1: нет системы — тихий выход).
Практические следствия для боя:
- эффект ПОПАДАНИЯ идёт через `sub_49F010` — в его наборе НЕТ 29/32 (FlashEffect):
  `hit_*_sparks` играет свои DirectSparkles(20)+MarkEffect(31) **без** вспышек;
- трассер выстрела = `sub_49F010`: LineEffect(1)-слои систем `trace_*_line_*`
  [ДАН: standart_shell → trace_small_line_orange = LineEffect] и TracerLineModel(38);
- взрыв/попадание «в землю» (`sub_546EA0` → `sub_49CE60`) несёт и вспышки (29/32).

## 2. id → класс → ctor → параметры [ДИЗ]

| id | класс | ctor | параметры из 3DEffects.txt (позиционно!) |
|--:|---|---|---|
| 1 | LineEffect | `sub_4DCBD0` | Length, WidthFirst, WidthSecond, VelFactor |
| 2 | GrenadeEffect | `sub_4D8240` (z+0.2) | Vel(3), Accel(3), SizeBegin, SizeRnd, SizeRange, LifeTime |
| 3 | BombSparkles | `sub_4DA210` | (как Sparkle — см. строки систем) |
| 4 | SparkleEffect | `sub_4D8520` | Vel(3), Accel(3), SizeBegin, SizeRnd, SizeRange, LifeTime, PartNum, bFull |
| 6 | WaveSpot | `sub_4DFE00` | (по строке системы) |
| 8 | SpangleEffect | `sub_4E33D0` | — |
| 9 | TailEffect | `sub_4E4A10` | — |
| 12 | ExplosionSmokeEffect | `sub_4D7D00` (z+0.8) | — |
| 13 | ExplosionSmokeRing | `sub_4D7FE0` | — |
| 15 | SmokeEffect | `sub_4D3390` | (уже в порте) |
| 18/19 | One/TwoUpsizingSpot | один ctor `sub_4DF850`, разные vtable | — |
| 20 | DirectSparkles | `sub_4DB560(from, dir=to−from норм.)` | SeqNum, PartNum, VelDisp(3) [ДАН hit_small_sparks] |
| 26 | ShootSmokeEffect | `sub_4EB700(from, to)` | PartNum, StartSize, SlowSizeVel, FastSizeVel, SlowVel(3), FastVel(3), Accel(3), LifeTime |
| 28 | TailCircleEffect | ctor TailEffect + перезапись vtable; **2 объекта** (прямой+обратный) | — |
| 29 | FlashEffect | `sub_4EA0B0` (4 скаляра params[7..10] + pos) | SizeBegin, SizeEnd, SwitchTime, LifeTime |
| 31 | MarkEffect | см. §3 | Radius, kind(constmark/splash/dmark/blood), Color(3), LifeTime, SwitchTime |
| 32 | MultiTexFlashEffect | ctor FlashEffect + перезапись | — |
| 38 | TracerLineModel | `sub_4DD260` + `sub_4D2690` | полёт МОДЕЛИ по прямой |
| 39 | TracerParabolaModel | `sub_4E4F60` + `sub_4D2690` | полёт МОДЕЛИ по параболе |
| 41 | ModelDestructEffect | `sub_4EE760` + `sub_4D2690` | только destruct-фабрика |
| 42 | WaveSpot2 | `sub_4DFAE0` | — |
| 43 | MeatEffect | `sub_4EFBC0(ent, from, to, params, 10.0f, 6.0f)` | SizeBegin, SizeEnd, LifeTime, Frequency [ДАН fresh_meat: 0.05/0.2/0.8/5] |
| 5 | SpotEffect | **МЁРТВЫЙ пресет**: ветки нет ни в одной фабрике | — |

Параметры разбираются **позиционно** (`sub_4CAFC0`, ноль строковых литералов): имена
`Vel=` живут только в колонках TSV. У MeatEffect константы 1092616192/1086324736 =
`10.0f`/`6.0f` (int-биты).

## 3. MarkEffect (31) — ЧЕТЫРЕ подвида по строке-параметру [ДИЗ]

Дискриминатор — первая строка-параметр слоя:
- `constmark` — БЕЗ объекта: рендерер-декаль (vtbl+36) + узел `sub_4A32A0` в список
  менеджера `this[145]`;
- `splash` — объект `Splash` (ctor `sub_414B50`);
- `dmark` / `blood` — `new 0x64`, ctor `sub_414B50` + vtable DMark, `[2]=−1`,
  `[24]=LifeTime`; kind=`blood` кладёт декаль на `a5+0.1` (z+0.1 над точкой).

Декали в порте пока не имеют прохода рендера — см. §7 (расхождение записать).

## 4. «Тяжесть крови» — НА САМОМ ДЕЛЕ ЗОНА попадания [ДИЗ]

`sub_584AF0` (слот 3 `EntityDamagerImpDetails::UsualHumanDriver`) возвращает код
ЗОНЫ, не корзину крови: `roll = sub_510BE0()` (LCG 48271); `≤0.1→1 ГОЛОВА`,
`≤0.3→3 РУКИ`, `≤0.6→4 НОГИ`, иначе `2 ТЕЛО`; код → поле брони (`sub_537790`:
1→+116, 2→+108, 3→+120, 4→+112). Пороги прочитаны из образа:
`0x703EFC=0.1, 0x703F00=0.2, 0x703F04=0.3, 0x703F08=0.5` (не в сумме; писатель —
`sub_531020`, ключи unit_inv.txt `head/hands/legs/body_hit_prb`, в шипнутом файле
ключей НЕТ → работают дефолты бинаря).
Система крови (`hit_*_blood`) играется `sub_584C10` (слот 1) ИМЕНЕМ из `this+20`
политики — **источник строки НЕ НАЙДЕН** (открытый хвост; не выдумывать).

## 5. Смерть техники = взрыв + урон по площади, тело исчезает [ДИЗ+ДАН]

Владелец прав: «дроны и роботы взрываются».
1. `sub_518BC0` (диспетчер смерти) → слот 3 стратегии: `VehicleDeathStrategy`
   `sub_5824F0` (фабрика `sub_5806C0` case 2).
2. `sub_5824F0`: vt[7] AsVehicle; снимает тело с сетки/списков; **убивает экипаж**
   (обход масок 256/255/0x20000, рекурсивный `sub_518BC0` по клетке); затем
   `sub_546990(entity,&pos)` + **`sub_546EA0(v22, pos, pos)` — играет эффект**, масштаб
   `1071225242 = 1.8f`; `sub_546430` — освобождает слот показа, **тело исчезает
   полностью, останков НЕТ** (у человека `sub_582180` — труп остаётся).
3. Имя системы — колонка **tech.txt `death_effect`** (`sub_516310 = this+296`).
   [ДАН]: patrol_drone/guard_drone → `hit_small_explosion`; guard_bot →
   `hit_tiny_explosion`; cyber_spider → `hit_large_g_explosion`; car_01..05/jeep →
   `hit_large_g_explosion`; mini_bus/city_bus_02* → `hit_huge_g_explosion`.
4. Урон при смерти (отдельно от визуала): `sub_585100` (EntityDamagerImp слот 1) при
   бите 0x20 берёт `death_damage` (+148, вид «12,strike») и `death_radius` (+168) →
   `sub_518BC0` + ParadiseExpMan → `sub_430BD0` — **настоящий взрыв по площади**.
   Порт: `death_damage`/`death_radius`/`death_effect` уже парсятся (people.rs:701–703)
   и не имеют читателя.
5. Персистентность: чанк `level_vehicles_dead_list` в levels.dat — убитая техника не
   респавнится (сейвов в порту нет — вне скоупа).

## 6. Стекло и разрушаемые модели [ДИЗ+ДАН]

- Системы: `model_destruct` (9 слоёв ModelDestructEffect), `glass_destruct`
  (GlassDestruct, звук crush/glass_crash_04), `wood_destruct` (GlassDestruct-слой).
- Путь урона: пуля в именованный объект уровня (исход трассировки 4) →
  ParadiseExpMan vt[4] `sub_40D4D0` → ядро `sub_430BD0`: дистанция до AABB,
  затухание 1/dist³, **порог: прочность `obj+0x64` < доспешенного урона — объект
  разрушается ОДНОРАЗОВО** (не копится). Скриптовый акт `destruct(имя)` (DestructAct,
  слот 6, сила 10000.0f) — тот же вход.
- Визуал `sub_4A03B0` по материалу `obj+88`: 1 → система `wood_destruct`, из её слоёв
  фильтруются пресеты id==30 (GlassDestruct, ctor `sub_4D1400`, объект DestructObject
  0x830 байт); 2/3/4 → `model_destruct` (обломки-скины
  `Animations/skins/items/{metal,wood,stone}_1..5.skin`); при `obj+96==1` —
  дополнительно `hit_medium_g_explosion` в центре AABB.
- НЕ НАЙДЕНО: кто прячет исходную статичную модель после разрушения (гипотеза: флаги
  `obj+400/401`); источник прочности `obj+0x64` (гипотеза: данные карты).
- Уровни со стёклами [ДАН]: club_out (91 вхождений glass), china_town (83),
  cityhall (82), final (49), police_dept (46).
- Строка `glass_destruct` в бинаре отсутствует — стекло идёт веткой material==1
  функции `sub_4A03B0`, играющей систему `wood_destruct` с фильтром слоёв id 30.

## 7. Область реализации в порту и порядок

1. **Спрайтовые классы** (billboard-партикли, каркас `EventEffect`/`ParticleSystem`
   уже есть): SparkleEffect(4), GrenadeEffect(2), ExplosionSmoke(12),
   ExplosionSmokeRing(13), BombSparkles(3), DirectSparkles(20), ShootSmoke(26),
   FlashEffect(29), MultiTexFlash(32 — перезапись vtable), WaveSpot(6), WaveSpot2(42),
   One/TwoUpsizingSpot(18/19), MeatEffect(43 — 15 источников, частицы BloodParticle,
   цвет = затухающая яркость 1−age/life).
2. **Линии-трассеры**: LineEffect(1) — двухточечный (`from→to`), менеджер должен
   наконец передавать `to` (сейчас `play` его игнорирует — признано в доке самой
   функции). TailEffect(9)/TailCircle(28)/Spangle(8)/ShineSpot(7)/LensFlare(17)/
   LineDLight(25)/RotateSpot(11/33) — очередь за первыми.
3. **Декали** MarkEffect(31): нужен плоский (лежащий на земле) квад в партикль-пассе
   или отдельный декаль-пасс; до него — записанное расхождение.
4. **Смерть техники** (§5): играть `death_effect` масштабом 1.8 + `death_damage` в
   `death_radius` (existing blast-механика порта), тело исчезает (уже делает),
   экипаж гибнет (уже делает).
5. **Модели полёта** TracerLineModel(38)/TracerParabolaModel(39) и GrenadeTracer —
   волна KDR-49 (см. отдельный аудит гранаты).
6. Стекло/разрушение (§6) — отдельная подзадача после классов: нужен урон по
   именованным объектам уровня + прочность; аудит записан здесь.

## 8. Открытые хвосты

- источник имени системы крови `this+20` политики (§4);
- кто прячет статичную модель разрушенного объекта и откуда прочность `obj+0x64` (§6);
- слот 3 `BaseEffect` — назначение не установлено (наследие старого аудита);
- точные параметры «медленных/быстрых» частиц ShootSmoke по байтам ctor (взять из
  данных: `hit_small_blood` → PartNum=8, StartSize=0.01, LifeTime=0.4).
