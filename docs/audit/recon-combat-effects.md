# Recon — боевые визуальные эффекты (долг P2-20)

**Симптом**: бой в порте визуально нем. Урон считается, тело умирает и роняет вещи, граната
взрывается — на экране не появляется ни вспышки, ни крови, ни следа попадания.

**Итог разведки одной строкой**: эффекты — это **чистый рендер без игровой логики**, но у них
есть собственный CPU-тик и собственный владелец-менеджер, невидимый для RTTI-скана; задача
целиком лежит в `level/`, а не в `logic/`; в порте уже есть парсер данных и партикль-рендер,
но нет **менеджера событийных эффектов** и ни одного из ~15 боевых классов.

Разметка утверждений: **[ДИЗ]** — доказано дизассемблером, **[ДАН]** — доказано данными,
**[ВЫВ]** — вывод из псевдокода, не перепроверен.

---

## 1. Семейство: 49 классов, 64 439 байт кода

**[ДИЗ]** (таблицы vtable корпуса + `classes/_INDEX.md`).

Три независимых корня, не один:

| корень | vtable | слотов | потомков | что это |
|---|---|--:|--:|---|
| `BaseEffect` | `0x68B0D8` | 11 | 35 | сам визуальный эффект |
| `BaseDestructEffect` | `0x68B0A0` | 4 | 0 | разрушаемая модель (`GlassDestruct`, `ModelDestructEffect`) |
| `EffectPlayer` | `0x697DB8` | 5 | 2 | **не эффект**, а политика «какой эффект играть» у ShootManager |
| `BaseParticle` | `0x68B0D0` | 1 | 9 | одна частица, только деструктор — чистые данные |

### 1.1 Эффекты (потомки `BaseEffect`)

| класс | vtable | слотов | байт |
|---|---|--:|--:|
| `MeatEffect` | `0x68BAF4` | 12 | 3593 |
| `FlyCylinderEffect` | `0x68B1B0` | 11 | 3313 |
| `TailCircleEffect` | `0x689BD0` | 12 | 2799 |
| `TailEffect` | `0x68B6FC` | 12 | 2714 |
| `FireEffect` | `0x68B218` | 11 | 2590 |
| `TailParabolaEffect` | `0x68B730` | 12 | 2538 |
| `SpangleEffect` | `0x68B674` | 12 | 2448 |
| `FlyEffect` | `0x68B178` | 11 | 2443 |
| `RotateSpotEffect2` | `0x68B584` | 11 | 2347 |
| `SmokeEffect` | `0x68B110` | 11 | 2234 |
| `ModelDestructEffect` | `0x68BA94` | 11 | 2123 |
| `HeavySmokeEffect` | `0x68B140` | 11 | 2105 |
| `MultiTexFlashEffect` | `0x689C10` | 12 | 2058 |
| `RotateSpotEffect` | `0x68B554` | 11 | 1884 |
| `LineBallEffect` | `0x68B6A8` | 12 | 1851 |
| `ExplosionSmokeEffect` | `0x68B2FC` | 11 | 1842 |
| `GrenadeEffect` | `0x68B29C` | 11 | 1821 |
| `SelectionEffect` | `0x68B898` | 11 | 1780 |
| `ShieldEffect` | `0x68BA58` | 11 | 1776 |
| `SparkleEffect` | `0x68B2CC` | 11 | 1776 |
| `FlashEffect` | `0x68B93C` | 12 | 1741 |
| `HaloEffect` | `0x68B82C` | 12 | 1590 |
| `ShootSmokeEffect` | `0x68B980` | 12 | 1556 |
| `LightningEffect` | `0x68B47C` | 11 | 1422 |
| `BlinkingHaloEffect` | `0x68B860` | 12 | 1413 |
| `SimpleHaloEffect` | `0x68B7F8` | 12 | 1184 |
| `LineEffect` | `0x68B41C` | 11 | 1142 |
| `ShineSpotEffect` | `0x689B38` | 11 | 1037 |
| `LensEffect` | `0x68B794` | 11 | 1002 |
| `ExplosionEffect` | `0x68B26C` | 11 | 919 |
| `LineDLightEffect` | `0x68B90C` | 11 | 916 |
| `SpotEffect` | `0x68B524` | 11 | 842 |
| `PlasmaBeamEffect` | `0x68B44C` | 11 | 586 |
| `DLightEffect` | `0x68B8DC` | 11 | 415 |

Наследование внутри семейства мелкое: `ExplosionEffect` → {`ExplosionSmokeEffect`,
`GrenadeEffect`, `SparkleEffect`}; `FlashEffect` → `MultiTexFlashEffect`; `HaloEffect`,
`SimpleHaloEffect`, `BlinkingHaloEffect` → общий безымянный родитель; `SpotEffect` →
`ShineSpotEffect`; `TailEffect` → {`TailCircleEffect`, `TailParabolaEffect`};
`DLightEffect` → `LineDLightEffect`. Остальные — прямые потомки `BaseEffect`.

### 1.2 Частицы (потомки `BaseParticle`)

`BloodParticle 0x68BAEC`, `ExplosionParticle 0x68B264`, `FireParticle 0x68B210`,
`FlyParticle 0x68B170`, `FlyCylinderParticle 0x68B1A8`, `ShootSmokeParticle 0x68B978`,
`SmokeParticle 0x68B108`, `SpangleParticle 0x68B66C`, `TailParticle 0x68B6F4`.

**[ДИЗ]** У каждой ровно 1 слот (деструктор) и 34–86 байт кода. Частица не тикает сама —
её двигает тик владеющего эффекта.

---

## 2. Форма базового класса: контракт **другой**, чем у активности

**[ДИЗ]** Карта слотов `BaseEffect` (`0x68B0D8`):

| слот | у базы | смысл | доказательство |
|--:|---|---|---|
| 0 | `sub_4D3B70` | deleting-деструктор (`this, char flags`) | стандартный MSVC-паттерн |
| 1 | `_purecall` | **тик**: `char __thiscall(this, float time)` | вызов из `0x4A24F7`, разбор ниже |
| 2 | `_purecall` | отрисовка | `MeatEffect::sub_4F0D00` |
| 3 | `_purecall` | — (не разобран) | |
| 4 | `sub_43D2D0` → `0` | **`isFinished()`** | `sub_4E58C0`: `return *(this+184)` |
| 5 | `sub_4ED350` → `0` | одинаков у ВСЕХ 36 классов | |
| 6 | `nullsub_1` | пусто у всех | |
| 7 | `nullsub_2(int)` | пусто у всех | |
| 8 | `nullsub_2(int)` | пусто у всех | |
| 9 | `nullsub_1` | пусто у всех | |
| 10 | `_purecall` | **`start(time)`** | `MeatEffect::sub_4F0CD0`: `this+148=t; this+96=-1; this+116=t` |
| 11 | — | есть только у 12 классов | |

**Четыре из одиннадцати слотов пустые или константные у всех наследников.** Ни хода, ни
гексов, ни ИИ, ни взаимодействия с сущностями у эффекта нет. **[ВЫВ]** Это рендер-объекты
с собственным CPU-тиком.

### 2.1 Контракт владения — **разнесён по двум слотам**

Проверено дизассемблером, `pe_disasm 0x4A24C0 0x4A2560` (`EffectManager::tick`, `0x4A2490`):

```
; проход 1 -- тик
0x4a24e8  mov  ecx, [esi + 0x14]        ; Effect* из узла RB-дерева
0x4a24eb  test ecx, ecx
0x4a24ed  je   0x4a24fa
0x4a24ef  mov  eax, [ecx]               ; vtable
0x4a24f1  push ecx
0x4a24f2  movss dword ptr [esp], xmm0   ; аргумент затирается на float time
0x4a24f7  call dword ptr [eax + 4]      ; СЛОТ 1: tick(this=ecx, time)

; проход 2 -- сбор мусора
0x4a2517  mov  ecx, [esi + 0x14]
0x4a251a  test ecx, ecx
0x4a251c  je   0x4a2533                 ; nullptr -> удалить узел
0x4a251e  mov  eax, [ecx]
0x4a2520  mov  eax, [eax + 0x10]        ; СЛОТ 4
0x4a2523  call eax                      ; isFinished()
0x4a2525  test al, al
0x4a2527  jne  0x4a2533                 ; ЗАКОНЧИЛ -> удалить
0x4a2529  ...                           ; иначе просто следующий
0x4a2533: ...
0x4a2544  mov  eax, [ecx]
0x4a2546  push 1
0x4a2548  call dword ptr [eax]          ; СЛОТ 0 с флагом 1 = delete this
```

> **Ответ на вопрос задачи: эффект устроен ИНАЧЕ, чем активность.**
> У активности (`crates/kdgame/src/logic/activity.rs`) тик сам возвращает «я ещё играю».
> У эффекта тик (слот 1) и признак завершения (слот 4) — **разные слоты**. `MeatEffect`
> слот 1 возвращает `1` **всегда**; сигналом служит поле `this+184`, которое тик выставляет
> сам, а владелец читает слотом 4 и только тогда зовёт слот 0.
> Копировать трейт `Activity` для эффектов **нельзя**.

Живой список — STLport RB-дерево, узел 24 байта = 16 заголовок + `{float ключ @+16,
Effect* @+20}`; `deallocate(node, 24)` подтверждает размер. Ключ при вставке —
монотонный счётчик (**[ВЫВ]**, `++v4[4]` в `sub_49BF30` — Hex-Rays печатает
`addss xmm,1.0` как инкремент DWORD), то есть **порядок тика = порядок порождения**.

Тик зовётся из `sub_403810` — кадровый апдейт, соседняя строка `sub_4A8440("level.tick")`.

---

## 3. Кто и когда создаёт эффекты

### 3.1 Единственный вход — `EffectManager::play`

**[ДИЗ]** `sub_49BF30(this, name, from[3], to[3])`:

1. Ищет `name` в `this[139]` = `map<string, list<слой>>`. **Нет ключа — тихий выход,
   без ошибки и без лога.**
2. Для каждого слоя — `switch (слой[3])` по числовому type id (1..44).
3. В ветке: найти именованный набор параметров в **потипной** map (`this[55]` для типа 18,
   `this[58]` для 19, `this[61]` для 20, `this[76]` для 6, `this[79]` для 26, `this[85]`
   для 28, …), `operator new(<размер класса>)`, ctor(from, to, params), проставить vftable.
4. Зарегистрировать объект в живом списке менеджера.

Один слой пресета может породить **два** объекта: ветка `TailCircleEffect` конструирует
прямой и обратный экземпляры.

Есть перегрузки: `sub_49CE60` (6 аргументов, позиция вместо пары точек, 6302 байта),
`sub_49CDD0`, `sub_49EA10`, `sub_49F010`, `sub_4A0270`, `sub_49E780`.

### 3.2 Ловушка: менеджера эффектов **не видит RTTI-скан**

**[ДИЗ] ОТРИЦАТЕЛЬНЫЙ РЕЗУЛЬТАТ.** Ни `sub_49BF30`, ни `sub_49CE60`, ни `sub_49E780`,
ни `sub_4A2490` не встречаются **ни в одной** таблице `_vtables/`; в `classes/_INDEX.md`
нет класса `*EffectManager*` / `*EffectMgr*` / `*EffectInfo*`. Менеджер — невиртуальный
класс, **ровно та же ловушка, что проект уже поймал на `ParadiseExpMan`**.

Искать его надо по **тонким обёрткам** вида
`sub_403F60()` (синглтон `Game`) → `vtable[3]` → метод менеджера. Полная карта:

| thunk | метод менеджера | кто зовёт | что это в игре |
|---|---|---|---|
| `sub_546DD0` | `sub_49BF30` `play(name, from, to)` | `sub_5BA440` | эффект по кости стрелка/цели |
| `sub_547130` | `sub_49E780` `fresh_meat` | `sub_584C60` | **кровавый след раненого тела** |
| `sub_546F10` | `sub_49CE60` | `sub_584C10` | пятно/фонтан у ног тела |
| `sub_5474F0` | `sub_49F010` | `sub_5BA3B0` | **эффект попадания (`hit_effect`)** |
| `sub_547520` | `sub_49F010` | `sub_5BA690` | **трассер выстрела (`trace_effect`)** |
| `sub_546EA0` | `sub_49CE60` | `sub_5824F0`, `sub_5BA5E0`, `sub_5BE9C0` | |
| `sub_546E00` | `sub_49CDD0` | `sub_5BE6C0`, `sub_5BEC50` | **трассер полёта гранаты** |
| `sub_546CC0` | `sub_49CE60` | `sub_582180`, `sub_5823E0` | |
| `sub_546DA0` | `sub_49EA10` | `sub_524950`, `sub_52C8B0`, `sub_52D1A0`, `sub_52D410`, `sub_52E0C0` | куст 0x52 (взрывы/огонь) |
| `sub_546470` | `sub_4A0270` | `sub_525E10`, `sub_526480`, `sub_52C4C0`, `sub_52F7A0` | куст 0x52 |
| `sub_547660` | `sub_445B40` | 8 функций `0x5805B0`..`0x583BF0` | куст 0x58 |
| `sub_547070` | `sub_49CE60` | `sub_529C10` | |
| `sub_5479D0` | `sub_449430` | `sub_548020` | |

**Боевой визуал живёт в двух кустах**: `0x5BAxxx` (ShootManager — выстрел, попадание,
трассер) и `0x584Cxx` (EntityDamager — кровь); плюс `0x52xxxx` (взрывы) и `0x58[023]xxx`.

### 3.3 Урон → кровь: `EntityDamagerImpDetails::UsualHumanDriver`

**[ДИЗ]** vtable `0x694B30`, 4 слота — это **политика внутри `EntityDamagerImp`**, соседняя
с уже разобранным проектом `sub_584D60` (`EntityDamagerImp<0x694B68>` слот 3, три слота урона):

| слот | функция | что делает |
|--:|---|---|
| 0 | `sub_584C60` | точка `this+20` → `sub_547130` → `spawnFreshMeat` — **`MeatEffect`** |
| 1 | `sub_584C10` | если `this+4 != 0`: позиция сущности (`sub_546990`), **z += 1.0**, → `sub_546F10` → `sub_49CE60` |
| 2 | `sub_584B90` | геометрический предикат (знак скалярного произведения) |
| 3 | `sub_584AF0` | **выбор корзины 1..4** по порогам глобальных float `dword_703EFC` / `703F00` / `703F04` против `sub_510BE0()` |

> **Важно для порта**: связь «урон → визуал» в оригинале идёт **не** из формулы урона, а из
> соседнего объекта-политики того же `EntityDamager`. Порт вывел эту формулу
> (`logic/damage.rs`) и не заметил рядом стоящий драйвер.

Слот 3 отдаёт номер корзины 1..4 — тот же диапазон, что принимает
`UsualEffectPlayer::effectNameFor` (см. ниже; там 2/3/4 → эффект попадания). **[ВЫВ]**
Это «тяжесть попадания» → какой из вариантов крови играть (`hit_small_blood` /
`hit_medium_blood` / `hit_large_blood` есть в данных).

### 3.4 Выстрел: `ShootManager` + `EffectPlayer`

**[ДИЗ]** `sub_5BA9C0` = `ShootManager::init(weapon)`. Заполняет числа урона в `this+28..60`
и **создаёт объект-проигрыватель эффектов**:

* берёт из инфо-предмета **две строки**: `sub_515CF0` → `item+140` и `sub_5388D0` → `item+152`;
* `operator new(0x1C)` + vftable `ShootManagerDetails::UsualEffectPlayer` (или
  `operator new(0x20)` + `SingleShotEffectPlayer`, если вид оружия == 2);
* раскладка: `+0` vftable, `+4` строка A (из `item+140`), `+16` строка B (из `item+152`).

Слоты `UsualEffectPlayer` (`0x697DD0`) / `SingleShotEffectPlayer` (`0x697DF8`):

| слот | функция | роль |
|--:|---|---|
| 0 | `sub_5B9CF0` | dtor |
| 1 | `sub_5B9D60` | **`effectNameFor(code)`**: `2/3/4` → строка A; `5` → захардкоженное `"hit_shield"`; `0/1` и default → **пустая строка** |
| 2 | `sub_5BA440` | сыграть по кости: скелет (`sub_516490`/`sub_5166F0`), матрица кости → `sub_546DD0` `play(name, from, to)`; и если `sub_516E20(skel) != 0` — ещё и `sub_5BA3B0` |
| 3 | `sub_5BA690` | **трассер**: играет строку `player+16` между двумя точками |
| 4 | `sub_5BA5E0` | слот 1 за именем + `sub_546EA0` |
| 5 | `sub_5BA680` / `sub_5BA650` | различие двух видов проигрывателя |

**[ДИЗ]** `sub_5BA3B0(entity, ?, matrix, name)`: если `name` пустая **или равна `"-"`** —
не играть ничего. Прочерк — штатное значение колонок эффектов в `Scripts/Logic/*.txt`.

### 3.5 Бросок гранаты

**[ДИЗ]** `sub_5BE6C0` и `sub_5BEC50` (различаются слотом инвентаря: 4 против 768) строят
`_GrenadeTracer` по (точка, направление, длина), затем: если `sub_54FD30() != 0` — эффект
**не** играется (фиксируется только время), иначе имя эффекта берётся из брошенного предмета
(`sub_537C50`) и играется через `sub_546E00` → `sub_49CDD0`; длительность пишется обратно
в активность. Обе функции ссылаются на `ParadiseExpMan`.

### 3.6 Смерть тела — **не найдено**

**ОТРИЦАТЕЛЬНЫЙ РЕЗУЛЬТАТ.** Отдельного «эффекта смерти» в карте thunk-ов нет. Разрыв тела
(`damage::tears_the_body_apart` в порте) в оригинале, **[ВЫВ]**, играется теми же
`hit_*_blood` из `EntityDamager`, а не отдельным вызовом. Не проверено — бюджет исчерпан.

---

## 4. Откуда берутся ассеты: `hit_effect` — **ключ в таблице**, не класс и не файл

**[ДИЗ] + [ДАН]** — доказано с двух сторон.

### 4.1 Код

`sub_4CF540` = `EffectInfo::load(<файл>)`. Читает TSV через табличный ридер mll
(`sub_4B7230` / `sub_4B73D0`); пустая таблица → `CasusImprovisus`
`"EffectInfo: Can't Load Effect Info File!"`. Разбор:

* `col 0` — **System Name**, ключ; строка с непустым `col 0` открывает группу;
* `col 2` — `N`, число последующих строк-слоёв;
* далее `N` строк: `col 3` → `sub_4CA8F0` → **числовой type id**, а `sub_4CAFC0(this, table,
  row, 4, typeId)` строит дескриптор слоя из `col >= 4`.

Результат — `map<string, list<слой>>` в `this[139]`, ровно та map, которую ищет
`EffectManager::play`.

`sub_4CA8F0` — `имя пресета → id`, 44 сравнения:

| id | имя | id | имя | id | имя | id | имя |
|--:|---|--:|---|--:|---|--:|---|
| 1 | `LineEffect` | 12 | `ExplosionSmokeEffect` | 23 | `BlinkingHaloEffect` | 34 | `FlyEffect` |
| 2 | `GrenadeEffect` | 13 | `ExplosionSmokeRing` | 24 | `SelectionEffect` | 35 | `DirectExplosion` |
| 3 | `BombSparkles` | 14 | `FireEffect` | 25 | `LineDLightEffect` | 36 | `PlasmaBeamEffect` |
| 4 | `SparkleEffect` | 15 | `SmokeEffect` | 26 | `ShootSmokeEffect` | 37 | `LightningEffect` |
| 5 | `SpotEffect` | 16 | `HeavySmokeEffect` | 27 | `LineBallEffect` | 38 | `TracerLineModel` |
| 6 | `WaveSpot` | 17 | `LensFlareEffect` | 28 | `TailCircleEffect` | 39 | `TracerParabolaModel` |
| 7 | `ShineSpotEffect` | 18 | `OneUpsizingSpot` | 29 | `FlashEffect` | 40 | `ShieldEffect` |
| 8 | `SpangleEffect` | 19 | `TwoUpsizingSpot` | 30 | `GlassDestruct` | 41 | `ModelDestructEffect` |
| 9 | `TailEffect` | 20 | `DirectSparkles` | 31 | `MarkEffect` | 42 | `WaveSpot2` |
| 10 | `TailParabolaEffect` | 21 | `HaloEffect` | 32 | `MultiTexFlashEffect` | 43 | **`MeatEffect`** |
| 11 | `RotateSpotEffect` | 22 | `SimpleHaloEffect` | 33 | `RotateSpotEffect2` | 44 | `FlyCylinderEffect` |

Неизвестное имя → `0`.

> **Имя в `col 3` — это ПРЕСЕТ, а не имя класса.** 13 из 44 имён (`BombSparkles`,
> `ExplosionSmokeRing`, `LensFlareEffect`, `OneUpsizingSpot`, `TwoUpsizingSpot`,
> `DirectSparkles`, `WaveSpot`, `WaveSpot2`, `GlassDestruct`, `MarkEffect`,
> `DirectExplosion`, `TracerLineModel`, `TracerParabolaModel`) не имеют одноимённого класса —
> они мапятся на существующие классы с другой параметризацией.

### 4.2 Данные

`/Volumes/T7/Games/ParadiseCrackedRemaster/Data_unpacked/kdr_scripts/Scripts/Effects/3DEffects.txt`,
762 строки, CP1251, TSV, шапка:

```
System Name  Name  Number  Effect names  Shader  Sound File  SndMov  Params...
```

совпадает с разбором `sub_4CF540` колонка-в-колонку. **173 системы эффектов.** Пример:

```
hit_small_blood   маленький фонтан крови   1
                  ShootSmokeEffect  hit_blood2   PartNum=8 StartSize=0.01 ... LifeTime=0.4
```

### 4.3 Смычка

`Scripts/Logic/ammunition.txt` — колонки `... trace_effect (17), hit_effect (18) ...`:

```
standart_shell  ...  trace_small_line_orange   hit_small_sparks  ...
```

**[ДАН]** Проверено: `hit_small_sparks`, `trace_small_line_orange`, `hit_blood`,
`hit_blood_spot` — все присутствуют как System Name в `3DEffects.txt`.

> **Ответ на вопрос 4: `hit_effect` — это ключ в колонке 0 (`System Name`) файла
> `3DEffects.txt`.** Не имя класса и не имя файла. Одна система = список слоёв; каждый слой
> = один пресет + материал + звук + позиционные параметры.

Колонки эффектов есть в `Scripts/Logic/{ammunition,grenades,tech}.txt`.

---

## 5. `MeatEffect` — кровавый след, полностью разобран

**[ДИЗ]** vtable `0x68BAF4`, 12 слотов, объект `0xBC` байт, ctor `sub_4EFBC0`.

**Что это на самом деле**: НЕ эффект попадания. Это **система из 15 источников кровотечения,
привязанных к костям раненого тела**, которая непрерывно роняет капли, пока тело живёт и
двигается. Спавнится ровно из одного места — `UsualHumanDriver` слот 0.

Тик (`sub_4F0930`, слот 1):

1. Если `this+76 != 0` — одноразово вызвать слот 10 (`start`) и сбросить флаг.
2. Пока `time - this[37] < this[38]` (жизнь эффекта):
   пройти **массив из 15 источников по 64 байта** (смещения `0..960` шагом `64`, поле
   `this+120`); у источника — флаг «иссяк» `@+56` и время конца `@+60`; `sub_440100`
   интерполирует его текущую позицию.
3. Родить `N` частиц, где `N` = целая часть от `(time - this[29]) * this[28]` (частота).
   Каждая — `BloodParticle` (vftable `0x68BAEC`) в **интрузивном двусвязном списке**
   `this+84`; поля: позиция / скорость / ускорение, время рождения `@+56`, время жизни
   `@+60`, случайный кадр текстуры `(int)(rand() * 0.000030517578 * 4.0)` — **4 кадра**.
4. Второй проход по живым частицам: размер линейно между `this[25]` и `this[26]`;
   позиция `p0 + v*t`; **цвет = серый, все 4 канала = `(1 - age/life) * 255`**
   (единая затухающая яркость+альфа).
5. Просроченная частица удаляется своим слотом 0 и `deallocate(68)` (**частица = 68 байт**).
6. Когда список **пуст** И время вышло — `this+184 = 1`, и владелец удалит эффект.

Спавн (`sub_49E780`): захардкожен ключ **`"fresh_meat"`** (он есть в `3DEffects.txt`);
берётся первый слой системы, и он **обязан** иметь type id `43`, иначе выход.
Две константы ctor переданы как int-литералы `1092616192` и `1086324736` — **[ВЫВ]** это
`10.0f` и `6.0f`; **перед портированием перепроверить `pe_disasm`**.

---

## 6. Что из этого уже есть в порте, а чего нет

| часть | в порте | файл |
|---|---|---|
| парсер `3DEffects.txt` | **есть**, колонки совпадают | `crates/kdgame/src/level/effect_table.rs` (492 строки) |
| партикль-рендер (GPU) | **есть** | `level/particles.rs` (907), `level/particle_pass.rs` (578), `level/particles.wgsl` |
| halo | **есть** | `level/halo.rs` (534) |
| классы эффектов | **4 из 34**: `FireEffect`, `SmokeEffect`, `HeavySmokeEffect`, `FlyEffect` — все декоративные, **ни одного боевого** | `level/particles.rs:587` |
| **менеджер событийных эффектов** | **НЕТ** | — |
| `play(name, from, to)` | **НЕТ** | — |
| живой список + тик + сбор по слоту 4 | **НЕТ**: партикли только статические, засеваются при загрузке уровня (`collect_particle_systems`, `particle_seed`) | `level/scene.rs:6620, 6697` |
| `hit_effect` / `trace_effect` | **читаются и выбрасываются** | `logic/items.rs:180, 312, 338` |

Ни `MarkEffect` (декали: `splash`, `blood_spot`, `blackmark`), ни `ShootSmokeEffect`
(фонтан крови), ни `MeatEffect`, ни `SparkleEffect`, ни `GrenadeEffect`, ни
`ExplosionSmokeEffect`/`Ring`, ни `FlashEffect`, ни `LineEffect`/`TailEffect` (трассеры),
ни `LightningEffect` в порте нет.

---

## 7. Ответ на «это рендер или логика»

**Это рендер.** Обоснование:

1. **[ДИЗ]** 4 из 11 слотов `BaseEffect` пустые/константные у всех 34 наследников; ни один
   слот не касается гексов, хода, инвентаря или сущностей.
2. **[ДИЗ]** `MeatEffect` — самый большой класс семейства — целиком CPU-партикль-симуляция:
   позиция, размер, альфа, кадр текстуры. Никакого влияния на игровое состояние.
3. **[ДИЗ]** Эффект **не** возвращает результат в вызывающего. Единственное исключение —
   бросок (`sub_5BE6C0`): в активность возвращается только **длительность**, чтобы граната
   не взорвалась раньше, чем долетит трассер.

⇒ Работа лежит в `crates/kdgame/src/level/`, не в `logic/`. Оценивать её надо как
**рендер-задачу**: менеджер + ~10 классов частиц + декали + трассеры + вспышки.

---

## 8. UNRESOLVED

1. ✅ **ЗАКРЫТО 2026-08-13, доказано дизассемблером: `140 = hit_effect`, `152 = trace_effect`.**

   Заполнитель найден — `sub_53DE10` (`AmmoInfoCacheImp`), регистратор колонок — `sub_540CE0`
   (кладёт `{индекс колонки, индекс строки}` в пары глобалов: `trace_effect` → `dword_704204`,
   `hit_effect` → `dword_70420C`). **[ДИЗ]** `pe_disasm 0x53E1D0 0x53E290`:

   ```
   0x53e1ec  mov  eax, [0x704204]      ; trace_effect
   0x53e202  lea  ecx, [esi + 0x98]    ; = +152
   0x53e20e  mov  eax, [0x70420c]      ; hit_effect
   0x53e224  lea  ecx, [esi + 0x8c]    ; = +140
   ```
   Что `esi` — это `AmmoInfo`, подтверждает соседняя `lea eax,[esi+0x78]` (`basic_quality`).

   Почему прежний `search_code` давал ноль — **ловушка 5 шпаргалки**: Hex-Rays печатает оба
   присваивания ТОЛЬКО в dword-индексной форме (`v1 + 35` и `v1 + 38`), байтовой формы в
   псевдокоде нет вообще.

   ⚠️ Порядок полей в структуре **обратен** порядку колонок TSV (`col 17 trace → +152`,
   `col 18 hit → +140`) — именно это и мешало вывести пару «по порядку».

   ⚠️ Отдельно: `sub_515CF0` — **COMDAT-склеенный** аксессор `return this + 140`, его зовут ещё
   `sub_527160`, `sub_5926E0` и `sub_5BABF0`, причём последняя читает результат как пару int'ов
   урона на другом классе. Аксессор сам по себе не доказывает ничего; доказывает парсер.

   Патрон для различающей проверки запуском — **`standart_missile`**
   (`trace_large_tail_gray` / `hit_huge_g_explosion`): при перепутанной паре огромный взрыв
   рисовался бы линией вдоль траектории. [ДАН] прочерков `-` в этих колонках нет ни у одного из
   61 патрона, так что тест «через прочерк» не существует.
2. **Поля менеджера.** `sub_49BF30` пишет в `this+12` / `this+16`, `sub_4A2490` читает
   `this+0` (корень дерева), `this+4` (счётчик), `this+20` (время). Смещения не сходятся —
   либо `sub_4A2490` работает с вложенным подобъектом, либо Hex-Rays потерял базу.
   Поведенческий контракт доказан дизассемблером, раскладка полей — нет.
3. **Слот 3 `BaseEffect`** — назначение не установлено.
4. **Эффект смерти** — отдельного вызова не найдено (см. §3.6).
5. **Кусты `0x52xxxx` и `0x58[023]xxx`** (взрывы, огонь, ещё 12 точек порождения) —
   не разобраны, бюджет исчерпан. Именно там живёт визуал взрыва, которого сейчас нет.
6. **Константы ctor `MeatEffect`** `1092616192` / `1086324736` — прочитаны как `10.0f` /
   `6.0f` по псевдокоду, дизассемблером **не** перепроверены.

---

## 9. Черновик спеки (`docs/06-spec-driven-porting.md`)

Порядок реализации — сверху вниз; каждая строка проводится **тем же коммитом**.

### Шаг 1 — менеджер и его тик (без него остальное некуда класть)

| `rva_fn` | `ours` | `role` | `verified` | **откуда зовётся** |
|---|---|---|---|---|
| `0x4A2490` | `level::effects::EffectManager::tick` | тикнуть все живые эффекты слотом 1, удалить те, чей слот 4 вернул true | `test` | **`scene.rs::Scene::tick` (`level/scene.rs:8635`)** — исполняется каждый кадр, рядом с существующим `update_listener` |
| `0x49BF30` | `level::effects::EffectManager::play` | породить все слои системы эффектов по имени между двумя точками | `test` | **`level::effects::EffectManager::tick`** не зовёт; зовут строки шага 2 |
| `0x4CA8F0` | `level::effect_table::preset_id` | имя пресета из `3DEffects.txt` → числовой type id 1..44 | `gold` | **`level::effect_table::EffectTable::parse`** — уже вызывается из `scene.rs:1562` при загрузке уровня |

*Замечание к `0x4CA8F0`*: порт сейчас сравнивает **имя класса строкой**
(`particles.rs:587`). Переход на числовой id обязателен: без него 13 пресетов без
одноимённого класса (`BombSparkles`, `MarkEffect`, `DirectExplosion`, …) невоспроизводимы.

### Шаг 2 — проводка боевых событий (тонкая, вся в `scene.rs`)

| `rva_fn` | `ours` | `role` | `verified` | **откуда зовётся** |
|---|---|---|---|---|
| `0x5BA9C0` | `level::effects::ShotEffects::for_weapon` | взять у оружия/патрона пару имён (эффект попадания, трассер) при подготовке выстрела | `test` | **`scene.rs::Scene::fire_between` (`4450`)** |
| `0x5B9D60` | `level::effects::ShotEffects::name_for` | код исхода → имя системы: 2/3/4 → эффект попадания, 5 → `"hit_shield"`, иначе ничего | `test` | **`scene.rs::Scene::fire_between`** |
| `0x5BA3B0` | `level::effects::ShotEffects::play_hit` | сыграть эффект попадания; пустое имя и `"-"` — не играть | `test` | **`scene.rs::Scene::fire_between`**, там же, где сейчас `note_shot_landed` (`5761`) |
| `0x5BA690` | `level::effects::ShotEffects::play_tracer` | сыграть трассер между дулом и целью | `test` | **`scene.rs::Scene::fire_between`** |
| `0x584C60` | `level::effects::blood::trail` | кровавый след `fresh_meat` у раненого тела | `test` | **`scene.rs::Scene::fire_between`**, в точке, где уже применяется `damage::` |
| `0x584C10` | `level::effects::blood::spot` | пятно/фонтан у ног тела, `z += 1.0` | `test` | **`scene.rs::Scene::fire_between`** |
| `0x584AF0` | `level::effects::blood::severity` | тяжесть попадания 1..4 по трём глобальным порогам | `gold` | **`level::effects::blood::trail`** |
| `0x5BE6C0` | `level::effects::throw_tracer` | трассер полёта брошенного предмета, возвращает длительность | `test` | **`scene.rs::Scene::throw_between` (`4918`)** |

### Шаг 3 — классы эффектов (собственно рендер, самая объёмная часть)

| `rva_fn` | `ours` | `role` | `verified` | **откуда зовётся** |
|---|---|---|---|---|
| `0x4F0930` | `level::particles::MeatSystem::tick` | 15 источников крови по костям роняют `BloodParticle`; альфа и яркость = `1 - age/life` | `gold` | **`EffectManager::tick`** (слот 1) |
| `0x4E58C0` | `level::particles::MeatSystem::is_finished` | закончил, когда список частиц пуст И время вышло | `test` | **`EffectManager::tick`** (слот 4) |
| `0x4F0CD0` | `level::particles::MeatSystem::start` | зафиксировать время старта | `test` | **`MeatSystem::tick`**, одноразово |
| — | `level::particles::ShootSmokeSystem` (`0x68B980`, id 26) | фонтан крови/дыма в точке попадания | `gold` | **`EffectManager::play`** |
| — | `level::decals::MarkSystem` (id 31) | декали: `splash`, `blood_spot`, `blackmark` | `gold` | **`EffectManager::play`** |
| — | `level::particles::SparkleSystem` (`0x68B2CC`, id 4) | искры от попадания по неживому | `gold` | **`EffectManager::play`** |
| — | `level::particles::GrenadeSystem` (`0x68B29C`, id 2) | дым/шар взрыва | `gold` | **`EffectManager::play`** |
| — | `level::effects::LineSystem` (`0x68B41C`, id 1) | трассер-линия | `gold` | **`EffectManager::play`** |
| — | `level::effects::FlashSystem` (`0x68B93C`, id 29) | дульная вспышка | `gold` | **`EffectManager::play`** |

### Честная оговорка по «откуда зовётся»

Для **шагов 1 и 2 ответ настоящий**: `Scene::tick`, `Scene::fire_between`,
`Scene::throw_between` — места, которые игра исполняет каждый кадр и каждый выстрел, они
уже существуют и уже содержат применение урона. `EffectTable::parse` тоже уже вызывается.
**Задача к реализации готова.**

Для **шага 3 «откуда зовётся» = `EffectManager::play`**, то есть код шага 1. Это **не**
запрещённое «позже подключим»: шаг 1 создаётся в той же работе и до шага 3. Но если шаг 3
будет делаться **раньше или отдельно** от шага 1, честный ответ — «звать неоткуда», и такая
задача к реализации **не готова**; она обязана уйти в `UNWIRED_WAIVERS.md` тем же коммитом.

Порядок 1 → 2 → 3 обязателен ещё и потому, что после шага 2 бой перестаёт быть немым уже на
существующих четырёх классах (`play` найдёт систему, слои с нереализованными классами просто
не породятся — оригинал в этом месте тоже молчит, §3.1 п.1) — то есть шаг 6 цикла («глазами»)
становится возможен до того, как написан весь рендер.

### Что НЕ надо переносить

* Трейт `Activity` на эффекты — контракт другой (§2.1).
* Слоты 5–9 `BaseEffect` — пустые у всех 34 наследников.
* `BaseParticle` как полиморфный класс — у частиц один слот (деструктор), это `struct`.
