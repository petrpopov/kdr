# KDR Reverse-Engineering — Session Handoff

_Updated: **2026-07-31**. Поверх merge `3f0f2f2` (halo-спрайты влиты). **Пункты 1 и 2 порядка работ
ЗАКРЫТЫ**: баннер (причина — лайтмап на размещённых объектах) и частицы (все четыре шипнутые
системы разобраны и нарисованы). Гейт: fmt / clippy `-D warnings` / `cargo test --workspace` =
**630 passed, 0 failed, 2 ignored, 66 сьютов** (было 593)._

## ✅ (2026-07-31) Пункт 2 — частицы ЗАКРЫТ

Recon целиком в `recon/annotations/kdgame.jsonl`: `0x4D71E0` + `0x4D7860` (FireEffect),
`0x4D4AA0` (SmokeEffect), `0x4D4910` (HeavySmokeEffect), `0x4D4740` (FlyEffect), `0x409EC0`
(density). Разбор вели четыре независимых сабагента; три факта совпали у всех — это их лучшее
подтверждение.

**Что размещено на картах:** ровно 11 экземпляров 5 систем на 3 картах из 32 — `small_flame` (1),
`firefly` (5), `vapour_1` (3), `vapour_2` (1), `heavy_smoke_1` (1). Против 584 halo — на два
порядка меньше.

**Три разных закона, общего Particle НЕТ:**
* `FireEffect` — радиальная XY-скорость + вертикальная, **ускорения нет вовсе**, цвет ТЁПЛЫЙ
  `R:G:B = 1 : 0.7 : 0.5`, альфа = яркость, материал `fire` = `src_alpha one`.
* `SmokeEffect`/`HeavySmokeEffect` — **аналитическая баллистика** `p0 + v*t + a*t²/2`, цвет чисто
  серый. `HeavySmokeEffect` = `SmokeEffect` минус три опции (ходы, ReduceTime-фейд, кубический
  рост); отрисовка у них побайтово одна и та же. В порту это один тип.
* `FlyEffect` — **вечные** частицы, ни рождения, ни смерти; три несинхронных синуса, радиус
  `R*sin(az)` знакопеременный и протыкает центр. **Цвет константный белый — мерцания в коде нет**,
  оно чисто геометрическое.

**Общее для всех (включая halo):** множитель полуразмера спрайта `1600/(pi/3*420) = 3.6378` — это
НЕ свойство halo, а константа спрайтового пути движка, и в ней зашиты FOV 60° и far 420 (**зацепка
к открытому вопросу про FOV**). Каждая текстура — **атлас 2×2**, квадрант выбирается один раз при
рождении и при перерождении НЕ меняется. **Сортировки нет нигде** — для дыма это значимо (у него
обычный `blend`), оригинал ею пренебрегает, порт тоже.

**Число частиц не в таблице:** `MaxPartNum * density + base`, где `density` =
`system.video.effectsquality`, дефолт 1.0 ⇒ огонь 60, пар 20, дым 40, светлячки 22.
⚠️ **Баг оригинала:** сохранённое значение при старте не применяется (экран опций скармливает его
только виджету-ползунку, `sub_47FFE0` → `sub_4BD980` возвращается, не вызвав обработчик), поэтому
оригинал всегда бежит на 1.0. Порт читает файл — строгое надмножество, при дефолте идентично.

**Faithful-странности, которые НЕ надо «чинить»** (все измерены): `BirthRange` не влияет вообще
(позиция каждый кадр пересчитывается от origin), `SizeRnd` живёт один кадр по той же причине,
`Vel.y` не читается никогда. Плюс дефект ДАННЫХ КДР: у `vapour_1/2` пропущена колонка `ReduceTime`,
из-за чего `bExp` съезжает в чужой слот (оба нуля, безвредно) — парсер это терпит.

**Построено:** `level/particles.rs` (чистые формулы + MSVC-совместимый LCG, 10 тестов) ·
`level/particle_pass.rs` + `particles.wgsl` (билборд 6 вершин по осям камеры, per-vertex цвет и UV,
блендинг из материала, группировка по материалу) · чтение размещений и резолв материалов в
`scene.rs`/`effect_table.rs`/`gpu.rs` · `system.video.effectsquality` в `core/config.rs` ·
корпусные гейты + GPU-тесты (проверены мутацией: снятие `draw` и снятие `update` роняют тесты).

**(ЗАКРЫТО в тот же день) Огонь рисовался РЯДОМ с бочкой, а светлячки — под фонарём.** Причина —
не в частицах: запись `BoxNN` это **единичный куб редактора**, и эффект спавнится в его **ЦЕНТРЕ**.
Оригинал (`sub_4385F0`) не берёт трансляцию, а прогоняет через матрицу записи точку `(0.5,0.5,0.5)`
(`sub_41A4B0`, обычный point-transform с делением на `w`). Смещение **по всем трём осям**, Z в том
числе. Измерено: у всех 1033 записей корпуса матрица 3×3 единичная, `m15=1`, поэтому на шипнутых
данных это ровно `+0.5` по каждой оси. Порт теперь считает так же — правка одна и покрывает halo
тоже. Проверено картинкой: огонь в бочке, светлячки вокруг плафона, как на скриншотах оригинала.
Меши не трогали — их загрузчик через этот трансформ не проходит (проверено по всем вызывающим).

### 🔎 Новый лид с плей-теста: в оригинале СВЕТЯТСЯ сетчатые заборы у верхней кромки `h_house`

У нас те же заборы тёмные. Проверено и ОТВЕРГНУТО: материалы заборов светиться не могут — все
(`MSGridShad`, `HHLGridShad`, `HHMMetFermShad`, `HHLMFermShad`, `MSRail_*`, `HHLRail_*`,
`MSRailing_*`) это обычная база `ONE ZERO` + `$lightmap` `DST_COLOR SRC_COLOR`, ни одной аддитивной
стадии, ни одного `rgbGen`/`alphaGen`; сами текстуры тёмные и серо-коричневые (средний RGB порядка
(40,38,46)), бирюзы в них нет. Пять записей `light(128,7)` рядом (`y≈53.5, z≈8.6`) — **не причина**:
они инертны (см. выше).

**Первый кандидат — лайтмап-атлас.** В нём там вполне может быть яркая лужа, а порт мог её
потерять: либо на UV1 этих граней, либо потому, что забор идёт объектным путём, который лайтмап
теперь (справедливо) не получает. Проверять сэмплом атласа по UV1 центроидов именно этих граней,
а не поиском динамического света.

**Следующий шаг по порядку работ:** ПОВТОРИТЬ замер интерьера `h_house` (был 22.5 против 30.9 у
оригинала, R/B 0.99 против 1.19) — теперь, когда тёплый огонь есть, и посмотреть, закрылась ли
разница целиком. Это и есть вход в пункт 4.

## ✅ (2026-07-31) Пункт 1 — «билборд справа темнее оригинала» ЗАКРЫТ

**Причина не в баннере, а в лайтмапе размещённых объектов.** Recon (заметка на `0x4B3900`):
у оригинала ТРИ драйвера отрисовки стадий, и они не равнозначны.
* `general/basis` (геометрия уровня) → `sub_41E260` (vslot 15, рядом с `LongShot::update`) →
  `sub_416BB0` → `sub_4B3AB0` → `sub_4B4020`: рисует ЛЮБУЮ стадию, включая тип 3 (`$lightmap`).
* меши/объекты → `sub_496860` → `sub_4B3900` и `sub_496A50` → `sub_4B3B10` → `sub_4B40D0`: **оба
  пропускают стадию типа 3 целиком** и ставят полю материала `+1836` значение `-1` — тот самый
  флаг, по которому `sub_4B36B0` отказывает ещё и свёрнутой паре base+lightmap.
⇒ **ни один размещённый объект в оригинале лайтмап не получает**, как бы ни был написан его материал.

Порт применял. У мешей второго UV-набора нет (`RenderPiece::lightmap_uv` пуст — все 7324 шипнутых
`[Vis.Shape]` несут ровно один `TexCoord2`), поэтому `lm_uv` нулевые и весь объект умножался на ОДИН
тексель атласа в углу `(0,0)`: на `h_house` это `[21,24,40]`, т.е. множитель `(0.16,0.19,0.31)` под
2× overbright — **в 3–6 раз темнее и с синим уклоном**. Масштаб замерен: **5478 draws / 122053
треугольника на 32 картах**, после фикса — **0**.

Видимый случай: `h_house` @ (41.3, 32.1, 4.5) — щит `PosterPic_2Shad` («NPD POLICE / ВЛАСТЬ ЗАКОНА»,
4 стадии, `$lightmap` последняя) против соседнего `PosterPic_1Shad` @ (3.8, 33.7, 4.5) («МЕДИКА
КОРТ», те же три стадии БЕЗ `$lightmap`), который всегда выглядел правильно. Заодно посветлели опоры
щитов, ящики, заборы и прочий реквизит на всех картах.

**Фикс** (`level/scene.rs`): признак берётся из данных, а не из драйверов — `general/basis` это
единственный контейнер со вторым UV-набором, поэтому пустой `lightmap_uv` = «оригинал рисовал бы это
меш-драйвером». Такой piece не получает ни свёрнутую лайтмапу, ни стадию `$lightmap`.
**Гейт:** `level_corpus.rs::no_lightmapped_draw_is_built_from_geometry_without_a_second_uv_set`
(весь корпус, проверен саботажем) + 3 юнит-теста в `scene.rs`, включая контрольный «basis со вторым
UV лайтмапу СОХРАНЯЕТ» — регрессия там расплющила бы все стены и полы игры.

⚠️ Это **отменяет прошлую половинчатую починку** («гейтить по наличию стадии `$lightmap`, а не по
`surfaceparam nolightmap`»): она покрывала только объекты, у чьего материала стадии нет.

Не проверено против оригинала вживую (wine пользователь запускает сам) — сравнение кадра остаётся
за ним.

## ▶ ПОРЯДОК РАБОТ, заданный пользователем 2026-07-31

Пользователь посмотрел `h_house` вживую после halo и задал последовательность. Она НЕ линейная:
два пункта — жёсткие предусловия, остальное идёт по порядку.

1. ~~**Баннер (билборд) справа — разобраться, почему темнее оригинала.**~~ **ЗАКРЫТО 2026-07-31** —
   раздел выше. Гипотеза пользователя («отдельный дополнительный алгоритм») подтвердилась в
   неожиданном месте: отдельный не алгоритм баннера, а отдельный ДРАЙВЕР ОТРИСОВКИ для мешей,
   который лайтмап-стадию не рисует вовсе.
2. ~~**Частицы: бочка, светлячки, пар, дым.**~~ **ЗАКРЫТО 2026-07-31** — раздел выше.
3. **Blob-тени персонажей** — рецепт восстановлен полностью, нового recon не нужно.
4. **⛔ ПРЕДУСЛОВИЕ: до конца разобраться с освещением ВНУТРИ ЗДАНИЙ.** Пользователь прямым
   текстом: «я на это ответов так и не получил». Что известно и что осталось — раздел ниже.
5. **Предметы на уровнях** (лежащая винтовка, граната в ящике и т.п.) — блокируются пунктом 4.
6. **Персонажи на уровне** — блокируются пунктом 5.

FOV оригинала и M3 — после этого; зацепка по FOV появилась в halo (константа `1600/(pi/3*420)`).

## ⛔ Освещение внутри зданий — что известно и что НЕ отвечено

**Ответы, которые уже есть (не переоткрывать):**
* Динамических источников света в движке НЕТ вообще: ноль настоящих `SetLight`/`LightEnable` во
  всём `.text`, проверено двумя способами. `SetMaterial` зовётся один раз при reset, ambient белый.
* ⚠️ **ИСПРАВЛЕНО 2026-07-31 (заметка `0x41E660`): записи `light(A,B)` ИНЕРТНЫ.** Прежняя
  формулировка «они кормят `sub_451990`/`sub_451BB0`, то есть blob-тень персонажа» **неверна** —
  механика теней описана верно, но недостижима. Загрузчик берёт светозапись, только если у узла
  есть свойство с ИМЕНЕМ `light` (+`light_power`/`light_dist`), а в шипнутых данных таких **ноль на
  всех 32 картах**; имя же `light(128,7)` фабрика ищет в реестре `3DEffects.txt` целиком, скобки
  никто не парсит, поэтому она возвращает 0 и объект не создаётся. Следствие: список источников
  теней **всегда пуст**, и blob-тень всегда берёт запасное направление и непрозрачность 0.95 —
  это упрощает будущий пункт 3. Порт их пропускает, и это **точное соответствие**, а не пробел.
  437 таких записей на 24 картах из 32 — редакторское наследие, как `transient/real_light`.
* Слот 19 (`sub_420A40`) — не подсветка интерьера, а `maxVisibleFloor` для culling.
* Второй лайтмапы нет, литерал `lightmap` в бинаре ровно один; `root/transient/real_light`
  движком не читается вовсе (источники редактора, атлас запечён оффлайн).
* Композиция пикселя (свёрнутый путь и N-pass) проверена целиком и совпадает.

**Что НЕ отвечено — это и есть задача:**
* **Насколько разницу объясняет отсутствующий огонь.** Замер прошлой сессии: интерьер у нас 22.5
  против 30.9 у оригинала и холоднее (R/B 0.99 против 1.19). В интерьере `h_house` лежит ровно
  один `small_flame` и один `redlamp`. После пункта 2 замер надо ПОВТОРИТЬ и посмотреть, закрылась
  ли разница целиком или осталась.
* **Одинаково ли читается лайтмапа для интерьерных граней.** Атлас читается снизу вверх и BGR
  (починено), но отдельно интерьер не проверялся: те же ли UV-острова, не попадают ли внутренние
  грани в нефинитные UV (26 из 32 карт их несут).
* **Все ли стадии интерьерных материалов рисуются.** Для фасадов, окон и ламп это проверено
  поимённо; для внутренних стен/полов — нет.
* Метод: вырезка одинаковых областей из двух кадров и сравнение чисел, как делалось для окон и
  граффити. Скриншоты оригинала есть у пользователя.


## Что сделано: halo-спрайты (2026-07-31)

Recon целиком в `crates/kdgame/recon/HALO-EFFECTS.md`, заметки в
`recon/annotations/kdgame.jsonl` (0x4E89C0, 0x4E8650, 0x4E8E60, 0x4385F0, 0x4E7F90).

**Что восстановлено из оригинала, не выдумано:**
* Размер и цвет по дистанции (`sub_4E89C0`): ближе `NearDist` — `SmallSize` и цвет БЕЗ множителя
  (ветка не применяет `NearColorFactor`; на шипнутых данных совпадает, т.к. он везде 1.0), между —
  линейная интерполяция, дальше `FarDist` — `LargeSize` и `FarColorFactor`.
* **Параметры в `3DEffects.txt` разбираются ПОЗИЦИОННО.** Ни одной строки имени параметра
  (`SmallSize`, `FarDist`, `LifeTime`) в бинаре нет — проверено; имена в файле это комментарии.
* Билборд (`sub_4E8650`): 6 вершин по осям камеры, полуразмер `size * 1600/(pi/3*420)` = ×3.6378.
  Константа завязана на FOV — **зацепка для открытого вопроса про FOV оригинала**.
* Цвет вершины (= `rgbgen vertex` материала `halo`) берётся из свойства `color` вида
  `vector3(r,g,b)` 0..255, **дефолт 255,255,255** (`sub_4385F0`).
* Перекрытие (`sub_4E8E60`): луч камера→ореол не чаще раза в 0.2 c; загорожен — гаснет за 0.1 c,
  открылся — разгорается за 0.5 c. Состояния: 0 скрыт, 1 виден, 2 гаснет, 3 разгорается.

**Что построено:** `level/halo.rs` (чистые формулы + автомат, 14 тестов) · `level/effect_table.rs`
(разбор таблицы, 8 тестов) · `level/occlusion.rs` (BVH по треугольникам, any-hit, 9 тестов) ·
`level/halo_pass.rs` + `halo.wgsl` (динамический буфер, один draw call) · чтение
`general/floors/*/effect/*` в `document.rs` · корпусный гейт + два GPU-теста.

**Измерено на корпусе:** 1033 effect-записи, 0 нечитаемых, 584 halo на 22 картах
(`halo_middle` 480 / `halo_top` 61 / `redlamp` 19 / `halo_bottom` 15 / `halo_new` 9), 150 записей
с явным цветом. Вклад в кадр `h_house`: 1045 пикселей ярче, **0 темнее** (чистое сравнение — тот же
кадр с ореолами и без). Перекрытие: 6 из 24 ореолов видны с обзорной камеры, преград 17161 треуг.

### ⚠️ Гипотеза прошлой сессии про «тёплые блики» НЕ подтвердилась — не искать её заново

Ожидалось, что ореолы объяснят разницу тона на `h_house` (у оригинала R/B 1.41 в верхнем
перцентиле против нашего 1.27). **Не могут.** Ни одно из 24 размещений `h_house` не несёт свойства
`color` — все белые, а белый аддитив тянет отношение к 1.0, а не вверх. Цветные ореолы есть только
на `spaceport`, `spaceport_temp`, `science`, `gigamarket`, `prison`, `stone_park` (150 штук:
жёлтые 235,228,119; красные 220,20,20; голубые 20,255,255; оранжевые 252,68,27). Теплота
`h_house` идёт откуда-то ещё — самый вероятный кандидат тот самый `small_flame` в интерьере,
который пока не реализован.

### Что осталось незакрытым в этой теме

* **Частицы не реализованы:** `firefly` (5), `vapour_1/2` (4), `small_flame` (1), `heavy_smoke_1`
  (1) — 11 размещений на трёх картах. Среди них огонь в бочке в интерьере `h_house`, которым
  прошлая сессия объясняла тёмный интерьер (22.5 против 30.9). Классы `FireEffect`, `FlyEffect`,
  `SmokeEffect`; параметры в `3DEffects.txt` те же позиционные. Все непонятые системы считаются
  и печатаются при загрузке уровня.
* **Маска трассировки 23 разобрана наполовину** (заметка на 0x425B50). `sub_425B50` пропускает
  треугольник, если `(flags & mask) != 0` — маска перечисляет то, что луч ИГНОРИРУЕТ. Флаг 4
  ставится граням второго этажа (`sub_41DB40`), входит в маску ⇒ **крыша не загораживает ореол
  никогда**; это уже реализовано и дало утроение вклада ореолов. Не разобрано, какие директивы
  шейдера ставят флаги 1 и 2 (поля материала +1841/+1848) — там порт подставляет своё правило
  (прозрачные/аддитивные и `nonsolid` не загораживают).
* **`BlinkingHaloEffect` не реализован** — в шипнутых картах не размещён ни разу, воспроизводить
  его синус было бы непроверяемой выдумкой.
* **Дифф против оригинала под wine не делался** — по решению пользователя (2026-07-31): только
  тесты, сравнение с оригиналом он проводит сам. Снимки порта для сравнения:
  `KDR_CAPTURE_DIR=... cargo test -p kdgame --test level_capture --release shipped_levels_render`.
  ⚠️ Захват теперь рисует ДВА кадра: за один ореолы ещё не разгорелись (fade-in 0.5 c) и в PNG их
  не видно вовсе — на это уже потрачено время однажды.

## (ЗАКРЫТО 2026-07-31) Исходный план по halo-спрайтам — оставлен как контекст

### Почему это, а не что-то другое

После сегодняшних фиксов тон и цвет практически сошлись с оригиналом. Замер по `h_house`
(медиана кадра 19 у оригинала против 23 у нас; R/B в средней полосе 1.07 против 1.14) — расхождение
осталось ровно в **верхнем перцентиле**: у оригинала R/B 1.41, у нас 1.27. Верхний перцентиль — это
и есть тёплые аддитивные блики, которых у нас нет. То есть «у оригинала теплее», «фонари горят»,
«внутри домов светло» и «билборд ярче» — это одна причина, а не четыре.

### Что именно надо построить

`general/floors/*/effect/*` — это **видимые размещения эффектов**, а не только список источников для
blob-теней. Запись: свойства `Effect=<имя>`, `floor=<n>`, `name=<id>`, `object=effect`, затем
64-байтовая мировая матрица. Имя разрешается через `Scripts/Effects/3DEffects.txt` —
tab-separated таблицу:

```
halo_middle   HaloEffect  halo  0  SmallSize=0.13 LargeSize=0.7 NearDist=4.0 FarDist=10.0
                                   NearColorFactor=1.0 FarColorFactor=0.5
halo_top      HaloEffect  halo  0  SmallSize=0.08 LargeSize=0.5 NearDist=1.5 FarDist=5.0 ...
halo_new      SimpleHaloEffect halo 0 Size=0.2
halo_blink    BlinkingHaloEffect halo 0 Size=0.5 Color=0.3,0.3,1.0 sin_a=45.0
```

Семантика читается прямо из параметров: камероориентированный спрайт, размер интерполируется от
`SmallSize` на `NearDist` до `LargeSize` на `FarDist`, цвет — от `NearColorFactor` к
`FarColorFactor`. Материал `halo`. Классы в корпусе: `HaloEffect`, `SimpleHaloEffect`,
`BlinkingHaloEffect`; плюс именованные эффекты `firefly`, `small_flame`, `redlamp`.

Количество: `h_house` — 22 `halo_middle` + `halo_top` + `redlamp` + `small_flame` + 2 `firefly`;
`china_town` — 15 `halo_middle`; `suburbia` — 12.

**Чего ещё нет и что идёт следом в той же теме — blob-тени персонажей.** Рецепт восстановлен
полностью (`sub_451990` направление, `sub_451BB0` непрозрачность `min(0.95,|Σ|)`, вес
`max(0,(1−sqrt(d²/D²))·power)`, текстура `textures.sys/simpleshadow.tga`, `blendfunc blend` +
`alphagen vertex`, конфиг `system.video.shadowquality` дефолт 6 / `shadowrate` 0.1). Правка к
старой заметке: поля `[2..4]` узла источника — это **позиция**, а не цвет; тени монохромные.

### Проверено: «не горят окна», «блеклое граффити», «темно внутри» — НЕ отдельные баги

Заявка после плей-теста звучала как три разных дефекта. Проверено, все три сводятся к отсутствующим
эффектам, отдельной ошибки освещения поверхностей там нет — **не начинать её искать заново**.

* Материалы окон рендерятся ПОЛНОСТЬЮ: `hhb1window_1shad` и `hhb2window_1shad` дают все три стадии
  (отражение + стекло + лайтмапа) с верными блендами; граффити `graf1shad`/`graf2shad` — одна
  альфа-стадия без лайтмапы; ламповые квады `llight_1..3shad`, `stllamp_1shad` — непрозрачная
  стадия без лайтмапы, то есть полная яркость текстуры. Ни одна стадия не теряется.
* Замер по одинаковым вырезкам из скриншотов: фасад со стеклом — средняя яркость 36.2 у оригинала
  против **37.0** у нас, p90 69.2 против **92.0**. Окна у нас не темнее, они ярче и площе.
  Граффити у нас не тусклое, а высветленное: в оригинале панель темнее и рисунок контрастнее.
* На вырезках однозначно видно, ЧТО именно отличается: у оригинала вокруг неоновой вывески
  **ореол свечения**, у нас вывеска резкая, без него. Это halo-спрайт.
* Интерьер — единственное место, где мы действительно темнее: 22.5 против 30.9 и холоднее
  (R/B 0.99 против 1.19). На оригинальном кадре внутри здания горит **огонь в бочке**, которого у
  нас нет вовсе; в `h_house` в секции эффектов лежит ровно один `small_flame` и один `redlamp`.

### ⚠️ Перед любым сравнением с wine — поставь гамму 1.0

```bash
echo 'system.video.gamma 1.0' > /Volumes/T7/Games/ParadiseCrackedRemaster/system.cfg
```

Измерено: `оригинал ≈ наше^1.2`, а в `system.cfg` стоит `gamma 1.2` — то есть картинка оригинала
равна нашей **без рампы**. Рампа аппаратная (`SetGammaRamp` на дисплей), и wine её игнорирует. Наш
дефолт 0.8 воспроизводит настоящий дефолт оригинала, поэтому на живом Windows оригинал темнее, чем
показывает wine. Файл `system.cfg` игрой не поставляется — это остаток от сессий.

### Открыто: фон кадрируется не так, и поворотом это НЕ лечится

Две поправки уже применены (таблица граней из дизассемблера, затем ещё 180° по картинке
оригинала), панорама стала сильно ближе. Но полоса города у оригинала на совпадающем ракурсе стоит
**выше**, чем у нас, а вертикаль никаким поворотом вокруг Z не получить.

Матчинг фонового патча оригинала против шести шипнутых граней 1024² **не различает**: лучшая
корреляция 0.785 при трёх конкурентах внутри 0.05 — фон при отрисовке сильно затуманен.

**Лид — не грани, а FOV.** Куб центрирован на камере, значит фон зависит только от направления
взгляда и поля зрения, и НИКОГДА от позиции камеры. Ракурс сводился по уровню, то есть движением
камеры — при несовпадающем FOV уровень сойдётся, а фон разъедется. Вертикальный FOV оригинала не
восстановлен; в `Scripts/camera.txt` только `near-clip-plane-person 0.1`, `near-clip-plane-free 1.0`,
`far-clip-plane 600.0`. Ищи FOV, потом проверяй грани.

Дешёвый способ проверить грани отдельно, когда дойдут руки: временный режим, красящий шесть граней
в шесть разных цветов, и один вопрос пользователю — какой цвет там, где в оригинале конкретный
ориентир.

### Что было починено сегодня (каждое — измерением, не глазом)

1. **Атлас лайтмапы читался сверху вниз как RGB; он снизу вверх и BGR.** Родной формат движка — это
   формат TGA, и обычные текстуры чинит декодер, а сырой блоб `general/lightmap/dat` не чинило
   ничто. Порядок строк установлен по корпусу: непрерывность через общие рёбра компланарных граней,
   тождественное отображение проигрывает на **32 картах из 32**, V-флип втрое снижает относительный
   разрыв И одновременно поднимает среднюю выборку. Порядок каналов — против оригинала под wine:
   его света дают R/B 1.41 в верхнем перцентиле `h_house`, чтение канала 0 как красного даёт 0.62,
   как синего — 1.60. Гейт `the_baked_atlas_is_read_bottom_up`, проверен саботажем.
2. **Размещённые объекты умножались на атлас.** Порт гейтил по `surfaceparam nolightmap` — это
   подсказка запекателю; рантайм-признак другой: есть ли у материала стадия `$lightmap`. У мешей
   объектов второго UV-набора нет, их `lm_uv` занулены, и каждый предмет затемнялся одним
   произвольным текселем. Оригинал так не может: его `$lightmap` читает `TEXCOORDINDEX = 1`.
3. **464 из 3420 размещений (13.6%) молча выбрасывались** правилом «остаток ровно 112 байт» —
   `reactor` 58%, `dock` 45%, `stone_park` 33%. Правило расширено до минимума с игнорированием
   хвоста; доказано: все 3420 разбираются, все индексы в диапазоне, у всех 3420 матриц точная
   последняя колонка `(0,0,0,1)`. Пропущенные теперь считаются и печатаются.
4. **Грани скайбокса сидели не на тех осях.** Ориентации сняты дизассемблером (108 констант позиций
   из `sub_413E40`, 72 UV из таблицы `0x70BF28`). Заодно подтвердилось то, что раньше было нашей
   выдумкой: куб действительно центрирован на камере, полуразмер `far_clip/sqrt(3)*0.99`,
   `far_clip` = `far-clip-plane` из `Scripts/camera.txt` (в КДР 600).

### Закрыто попутно

* **Подсветки интерьера в движке НЕТ.** Слот 19 разрезолвен: `sub_570080 → sub_522570 →
  ParadiseWorld → PoLGameLevel` слот 19 = `sub_420A40`, тело целиком `byte_70C048 = a1`. Единственный
  потребитель `sub_420F30` считает `maxVisibleFloor` и отдаёт в culling. Гипотезу можно закрывать.
* **Бит 4 — маска трассировки, не рендера.** Фильтр отрисовки `sub_417F40` сравнивает само поле `+12`,
  а бит 4 живёт в коллизионных треугольниках (`+40`) и читается только `sub_425B50` как маска
  исключения луча. Последний открытый roof-вопрос закрыт.
* **`blendfunc add ⇒ (one, one)` ПОДТВЕРЖДЁН** (не поддавался трём заходам recon): пара
  SRCBLEND=ONE/DESTBLEND=ONE отображается в `D3DTOP_ADD` в таблице свёртки `sub_4B4980`.
* **Второй лайтмапы нет**, литерал `lightmap` в бинаре ровно один. `root/transient/real_light`
  (100–250 источников на карту) движком не читается вообще — строка отсутствует в exe и во всех 13
  DLL; это источники редактора, из которых атлас запечён оффлайн. Атлас регистрируется под именем
  `":lm"`, не по имени уровня.
* **Композиция пикселя проверена целиком и совпадает.** Свёрнутый путь и общий N-pass — точные
  алгебраические двойники (4 из 4 операций свёртки), 2× не теряется. `TEXTUREFACTOR`, `D3DTA_TFACTOR`,
  `MODULATE4X`, `ADDSIGNED` в бинаре отсутствуют; текстурных стадий физически две (`for i < 2` в
  `sub_402790`); третьего прохода/glow-стадии нет.

### Ruled out by measurement — do NOT re-investigate these

1. **Динамических источников света в движке нет вообще.** Ноль настоящих `SetLight`/`LightEnable`
   во всём `.text`, проверено двумя независимыми способами. `SetMaterial` зовётся один раз при
   reset устройства, material ambient белый, `D3DRENDERSTATE_AMBIENT` по умолчанию непрозрачно-белый,
   скрытых множителей/тонмапов/bloom/HDR нет. Записи `general/floors/*/effect` типа `light(...)`
   реальны и кормят `sub_451990`/`sub_451BB0` — blob-тень персонажа, не освещение сцены.
   → `crates/kdgame/recon/LIGHTING-AND-GAMMA.md`
2. **Гамма реализована и не является причиной.** `ramp[i] = pow(i/255, 1/gamma) * 65535`
   (`sub_4ACDA0`), экспонента `1/gamma`, дефолт 0.8 **затемняет**. Проверено по сырому дизассемблеру.
3. **Атлас цел.** Дампится в PNG, структурные UV-острова; всего 25 из 14530 граней действительно
   чёрные (0.08% площади, один материал `testgroundshad`). Гипотеза «нефинитные UV сэмплят чёрный
   угол» проверена численно и **отвергнута**. Методическая заметка: сэмплировать нутро грани, а не
   углы — усреднение по трём вершинам давало 1779 ложных «чёрных» граней вместо 25.
4. **«Приклеенные плоские фигуры» на небе — не дефект**, а рисунок в исходной текстуре 2001 года.
   Соседние грани куба не образуют непрерывной панорамы, и у стока ВЗ:ПИ 1.64 тот же разрыв.
5. **Поле вершины `+24` — НЕ цвет** (452757 вершин всех 32 карт: ноль значений `0xFFFFFFFF`, 58
   различных значений, 99.8% граней одинаковы во всех трёх углах). `rgbGen vertex` живёт только в
   `effects.shader` (частицы/VFX), ни одного на материалах стен и полов.

### Инструменты: recon теперь идёт через ГРАФ

Весь `kdgame.exe` — **10041/10041 функций** — лежит в графе `codebase-memory-mcp`, проект
`Users-petrpopov-.cache-kdr-recon-kdgame-index_src`. У каждой функции `docstring`-паспорт: адрес,
размер, кто зовёт, какие строки, что уже выяснили. Плюс **864 класса / 7496 слотов vtable** из MSVC
RTTI — то, чего прямой call-граф не видит в принципе. Знания копятся в git
(`recon/annotations/kdgame.jsonl`, через `tools/recon_note.py`) и переживают пересборку.

* **Шпаргалка для сабагента — `docs/RECON-CHEATSHEET.md`.** Вставлять в промпт целиком; без неё
  сабагент начнёт грепать вслепую.
* Порядок: **граф → `recon_query.py` за полным телом → IDA только за тем, чего нет ни там, ни там.**
* Ловушки, каждая проверена: BM25 (`search_graph(query=…)`) ищет по ИМЕНАМ, а не по `docstring`;
  `path_filter` обязателен; `callers: NONE` значит «зовётся через vtable», а не «мёртвый код»;
  Hex-Rays печатает смещения полей ДЕСЯТИЧНО (`+0xCC` → `+ 204`); после `recon_normalize.py`
  обязателен `index_repository`, иначе граф молча отдаёт старый индекс.
* Полные ограничения: `docs/04-recon-corpus.md`. Спека и план с журналом замеров:
  `docs/superpowers/specs/2026-07-30-recon-graph-index-design.md`,
  `docs/superpowers/plans/2026-07-30-recon-graph-index.md`.

**Честно про пределы.** Граф вызовов восстановлен из ТЕКСТА псевдокода и покрывает 80.2% прямых
вызовов IDA; точные — в паспорте функции и в `recon_query.py callers`. Vtable не дают рёбер графа,
отвечает только текстовый `search_code`. И всё это — надстройка над ОДНИМ непроверенным проходом
Hex-Rays, который уже дважды врал проекту: находка из графа не факт, пока не подтверждена
дизассемблером или данными.

### Что сделано 2026-07-30 (одной строкой каждое)

* `system.video.gamma` — гамма-рампа `pow(i/255, 1/gamma)`, дефолт 0.8 **затемняет**; яркость на
  `h_house` строго монотонна: `1.47 / 8.05 / 15.06 / 55.64` при гамме `0.5 / 0.8 / 1.0 / 2.0`.
* Триаж неба: «приклеенные плоские фигуры» — рисунок в исходной текстуре 2001 года, не дефект.
* Recon-корпус: `recon_index.py` + `recon_query.py` (выгрузка бинарника один раз, запросы без IDA).
* Граф recon: `recon_normalize.py` + `recon_vtables.py` + `recon_note.py`, 48 тестов.

### Recon-граф: обоснование цифрами, окупаемость и что отменено

_Как им пользоваться — выше, в «Инструменты: recon теперь идёт через ГРАФ». Здесь только то,
что не нужно в повседневной работе, но нужно, чтобы не переоткрывать закрытые решения._

Spec: `docs/superpowers/specs/2026-07-30-recon-graph-index-design.md`.
Plan + measurements: `docs/superpowers/plans/2026-07-30-recon-graph-index.md`.
How to use it day to day: `docs/04-recon-corpus.md`.

**Что построено.** См. раздел выше. Один факт стоит отдельно: `GameScreen` дал **43 слота**, ровно столько, сколько предыдущая сессия насчитала вручную в GUI, — метод обхода RTTI подтверждён независимо.

**Why normalization is not cosmetic.** Measured on a 300-function slice: raw pseudocode yields
**217/300** Function nodes — 28 % vanish on `__usercall` / `@<eax>`, and among the casualties is
`sub_4ACDA0`, the gamma ramp. On the full corpus the un-normalized baseline is about **7200 of
10041**; the regexes bring it to **10041 / 10041**. The losses concentrate in SSE/float and in
STL/exception frames — exactly where this project has already been misled twice and exactly where a
crash trace lands.

**Does it actually pay off.** Yes, on the question that had beaten static recon three times: the
`"roof"` HUD widget's click handler was found in **6 queries out of a 15 budget** (`sub_570080`, via
the HUD dispatcher `sub_4657B0` = slot 42 of `GameScreen`); the previous round on the same question
made 71 tool calls and reported nothing. Three of those six queries were *negative* answers that each
killed a whole direction — that is where the saving is. Note that half of open follow-up 6 is now
closed and half is not: the draw-time consumer of flag bit 4 was never touched.

**What was CANCELLED from the original six-point plan, and why.** The from-scratch SQLite schema
(`functions/xrefs/vtables/fields/immediates/strings`) is dropped: the server already provides the
graph, BM25, full text, Cypher with recursive traversals and complexity metrics. Forking the server
is dropped: the 28 % loss is fixed from OUTSIDE by regexes, and a vtable sidecar outside is cheaper
than a private binary plus a permanent rebase on upstream. The field / immediate / data-xref indices
are deferred: in pseudocode those are `*(_DWORD *)(a1 + 0xCC)`, `dword_6F3640` and plain literals,
already reachable by full-text search with a `path_filter`. They stay cancelled until a measurement
demands them.

**Honest limits.**
* The index's `CALLS` edges are recovered from pseudocode TEXT: **22492 against 28044 direct calls in
  IDA = 80.2 %**. Exact direct calls stay in each function's header and in `recon_query.py callers`.
* **Vtables are not in the graph, only in the text.** The indexer only makes nodes from function
  definitions, so the vtable arrays produce zero edges; "slot N of class X" is a `search_code` call,
  and its `path_filter` is mandatory — without it the pattern also matches the 19 nested
  `GameScreen::*` classes and returns the wrong class. 125 of the 990 tables belong to classes with
  more than one vftable (multiple inheritance) and get an address-suffixed file name.
* RTTI does not cover every class: 7 of 990 vftables recovered 0 slots (all 7 explained in the plan's
  journal, none of them a walker bug).
* `docstring` is truncated at ~500 characters and only takes a whole `/* … */` block, which is why
  the knowledge marker sits at the very top of each header.
* The whole thing is a layer over ONE unreviewed Hex-Rays pass. Nothing from the graph becomes a fact
  without confirmation from disassembly or from data.

### Also worth knowing

* **`cargo test --workspace` fails while the game is running** —
  `shell::instance::tests::rejects_a_second_guard_while_the_first_is_alive` takes the *real*
  single-instance lock at a fixed path (`shell/instance.rs:11`). Environmental, not a regression;
  skip it with `-- --skip rejects_a_second_guard_while_the_first_is_alive`. Worth scoping the test to
  a temp path — small, and the user hit it.
* **Red hex exit markers are not missing** — entry/exit zones live with ACT scripts and triggers in
  **M4**. Do not file them as a renderer defect.

## Milestone 2 reference — start here for anything else

The canonical per-module playbook is `docs/00-canonical-module-flow.md`; plans live in
`docs/superpowers/plans/`.

**Before anything:** mount the T7 drive, and note that `KDR_GAME_DIR/system.cfg` does not ship —
if a previous session left one behind it may still be disabling lightmaps
(`system.video.lightmaps 0`). Delete it to get default behaviour.

```bash
# full gate (what "green" means here)
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace                      # 66 suites

# run a level   (F cycles floor visibility: all floors <-> ground floor only)
KDR_GAME_DIR=/Volumes/T7/Games/ParadiseCrackedRemaster \
  cargo run -p kdr-game --bin kdr --release -- -nointro -nofilms -windowed -level h_house

# offscreen capture (writes PNGs; no window)
KDR_CAPTURE_DIR=/tmp/kdr_capture \
  cargo test -p kdgame --test level_capture --release -- --nocapture
# aim the camera at something specific, and/or hide the upper floor:
KDR_CAPTURE_POSE="25.1,20.0,55.0,0,-65" KDR_CAPTURE_FLOORS=ground \
  KDR_CAPTURE_DIR=/tmp/kdr_capture cargo test ...
```

⚠️ **`cargo test --workspace` fails while the game is running.**
`shell::instance::tests::rejects_a_second_guard_while_the_first_is_alive` acquires the *real*
single-instance lock at a fixed path (`temp_dir()/kdr_poweroflaw.lock`, `shell/instance.rs:11`), so a
live `kdr` process makes it fail. That is environmental, not a regression — but the test should be
scoped to a temp path instead of the production one. **Small, worth fixing early next session.**

### M3 — objects, entities, SKN2/animation (next milestone)

The M2 renderer draws static levels only. M3 owns the long-tail runtime objects and entities, the
`SKN2 → MASCEV04` skin/skeleton conversion, and animation. That conversion is also what finally
**unblocks `vis_mesh`'s deferred differential oracle**
(`crates/vis_mesh/oracle/DEFERRED-ORACLE.md`): feed the converter's MASCEV04 bytes to both the
original `vis_mesh.dll` under wine (the load-spike already proved that transport) and our
`Mesh::from_masce`, then diff `traceRay`/`traceRayWithGroup`.
Format note preserved at `crates/vis_mesh/recon/SKN2-FORMAT.md`.

### Open follow-ups carried out of M2 — read before starting M3

> ⚠️ **Список частично устарел за 2026-07-30.** Закрыты: №3 (`blendfunc add ⇒ (one, one)` —
> подтверждён), №6 (обе половины roof-вопроса), и половина №1 (цветовой баланс сведён с оригиналом
> под wine; абсолютная яркость по-прежнему без пиксельного оракла). Актуальное состояние — в
> начале файла.

1. **The pixel-fidelity gate is DEFERRED, and absolute brightness is still unverified.** This is the
   single biggest open fidelity question in the whole renderer. Every capture looks very dark, and
   the gamma-space blend, the 2× overbright neutral point and the reflection component convention
   are all pinned by internal reasoning only — never by comparison with the original.
   **Why it is blocked, with new evidence:** `kdgame.exe` *and* the stock ВЗ:ПИ 1.64 `polmis.exe`
   crash **identically** under Parallels — `0xc0000005` at fault offset `0x001231ea`, same PE
   timestamp `0x55901c15` — so this is stock-engine behaviour, **not** the KDR password patch. The
   fault was traced locally (idalib, no VM) to `sub_5231E0`, a small STL-container helper faulting on
   its first dereference: the shape of an uninitialised/null container read. No `report.html` or logs
   appeared. Two follow-ups were not run (an `HKLM` install-probe registry key; a scheduled-task
   interactive session-1 launch to rule out a session-0 confound) — those are the concrete next
   steps. Full write-up: `crates/kdgame/oracle/DEFERRED-PIXEL-GATE.md`.
   **Nothing synthetic was substituted. Do not fabricate a reference.**
2. **`rgbGen vertex` / `alphaGen vertex` are not wired — the `+24` vertex field is NOT a colour.**
   Recon called it a strong structural match for the `D3DCOLOR` diffuse those directives read, so it
   was measured across all 32 maps (452757 basis vertices): **zero** are `0xFFFFFFFF`, the byte a
   `D3DCOLOR` alpha would occupy is only ever `0x00`–`0x03`, there are just 58 distinct values, and
   99.8% of faces carry the identical value at all three corners. That is a flat per-face scalar, not
   per-vertex colour. The hypothesis is rejected; the directives render as identity and are recorded
   UNRESOLVED. Object meshes carry no equivalent channel at all.
3. **`blendfunc add ⇒ (one, one)` is still UNVERIFIED** after three independent recon attempts. It
   governs 47 shipped definitions, 46 of them the whole `effects.shader` tracer/muzzle-flash/hit
   vocabulary. Settle it before effects rendering matters.
4. **The frame-budget gate is now opt-in.** `heaviest_map_render_time_is_far_under_frame_budget` was
   wall-clock dependent, so its assertion is gated behind `KDR_ASSERT_FRAME_BUDGET`; it always
   measures and prints, but by default nothing fails. Net effect: **the O(n²) protection is off
   unless that variable is set.** Measured baseline: 12410 draw calls across 32 maps, 854 at the
   worst map (`final`), mean frame ≈2.7–3.1 ms.
5. **Mirrored placements are culled from the wrong side.** The per-asset front face votes in local
   space and never consults `sign(det(model))`; 16 of ~126236 placed-object triangles sit under a
   negative-determinant matrix. Harmless under the old blanket two-sidedness, live now that M2.7
   culls. Recorded in `KNOWN_DIVERGENCES.md`, no code written.
6. **Of the two roof recon questions, the HUD one is now ANSWERED; the flag-bit-4 one is still
   UNRESOLVED.** Answered (2026-07-30, using the new graph index, 6 queries out of a 15 budget after
   three previous rounds failed — the last of them burned 71 tool calls for nothing): the `"roof"`
   widget's click handler is **`sub_570080`** @ `0x570080`, reached from **`sub_4657B0`** @
   `0x4657B0`, the dispatcher for all HUD buttons and **slot 42 of the `GameScreen` vftable**. It
   matches the clicked widget pointer against 14 `*_hot` fields (`168..272`, stride 8), turns that
   into index 5, and calls `controller->slot1(5)` → `sub_56DEE0` → `case 5: sub_570080()`. The
   controller is the `GameScreenController` sub-object at `+12` inside `GameFormImp`, i.e. that
   class's **fourth** vftable `0x693898`. Chain and arithmetic are written up in the annotation on
   `0x570080` in `recon/annotations/kdgame.jsonl`. **Still open:** the original's draw-time consumer
   of flag bit 4 — untouched by that round. Also not proven inside the answered half: `sub_570080`
   ends in `sub_522570(!state)`, whose vslot 19 was never resolved, so "hides the roof" vs "hides the
   upper floor" is inferred from the widget NAME, not read out of a setter, and nothing was confirmed
   dynamically on the original. Not blocking — the port's own toggle works.
7. **`Shaders.sys/tip.shader`'s `TipLayer` uses `depthfunc always`**, which the port does not model;
   it is counted as an `unmodeled` directive rather than silently defaulting.
8. **`suburbia_night` / `hall_temp` / `lift_temp` still render mostly untextured, and that is
   correct.** Recon settled it: there is **no implicit texture fallback** — `sub_496EC0` looks up a
   fallback shader named `"noshader"` and throws `CasusImprovisus` if that is missing too. It never
   loads a texture by material name, and `"noshader"` is not in the shipped corpus. The original
   would have thrown on these levels. Keep the checkerboard; do not "fix" this.

## What landed in M2.5 / M2.6 / M2.7 (2026-07-29)

Plans: `docs/superpowers/plans/2026-07-29-kdgame-m2.{5,6,7}-*.md`.
Recon: `crates/kdgame/recon/{MULTIPASS-AND-SKY,ANIMATION-AND-COLOR,SHADER-CORPUS-CENSUS}.md`.

**M2.5 — multipass, reflection, `clampmap`, sky.**
* **The original really is N-pass** (`sub_4B3AB0`/`sub_4B3B10`/`sub_4B3900` → `sub_4B36B0`, one draw
  per stage) — *except* for the dominant case: `sub_4B4980`, gated by a hardcoded flag, **folds** an
  eligible base+lightmap pair into a single two-stage multitexture draw with `MODULATE2X`. That is
  exactly M2.1's existing lightmap shader, which independently confirms `base × light × 2`. The port
  keeps that folded fast path and adds the general N-pass path around it. Corpus routing today:
  3836 folded / 2617 general multipass / 1092 single-or-none, of 7545 prepared draws.
* **The whole level render path moved to a non-sRGB, gamma-encoded target.** Multipass moves the
  multiply into the hardware blender, which on an sRGB target works in *linear* space — and M2.1 had
  already proved that renders levels near-black. The original is a D3D7 fixed-function device
  blending 8-bit gamma bytes, so the port now matches it byte for byte.
* **`tcGen reflection`** (589 occurrences) is recon-pinned to
  `D3DTSS_TCI_CAMERASPACEREFLECTIONVECTOR` + `D3DTTFF_COUNT3` — a camera-space reflection vector,
  no matrix, no CPU UVs. `GpuVertex` grew a normal to support it.
* **The sky was a scene-assembly gap, not a renderer gap.** There is no sky subsystem and no `T_SKY`
  token: the `PoLGameLevel` constructor (`sub_41BE60`/`sub_41C090`) unconditionally builds a
  `LongShot` member (`sub_4133C0`) that string-constructs six `env/down|up|right|left|front|back`
  faces, gated by a `game.environment` config check. **The geometry was never in `.mllev`**, which is
  why the port drew nothing. 31 of 32 maps now get a skybox (`suburbia_night` has no `levels.txt`
  row). Its extent/centring/depth behaviour is **reconstructed, not recovered** — labelled as such.
* **The black mass is shipped, deliberate content**, not a defect and not `groundfon` as a material:
  `*blackshad` materials (9 in `h_house`, 7 in `china_town`) using `textures/surface/groundfon.tga`,
  a genuine 4×4 all-zero-byte TGA, `blendFunc ONE ZERO`, `surfaceParam nolightmap`. The earlier
  "opaque `groundfon` boundary material" description was wrong — the census found no material by
  that name at all.

**M2.6 — animation and colour.** All formulas transcribed exactly as decompiled, deliberately *not*
normalised toward Quake 3: the wave evaluator `sub_4B4340` uses `P = 1/freq`, `raw = freq·time +
phase`, and its `triangle` shape is **asymmetric**, ramping between `+1.5` and `−0.5`. `rgbGen wave`
resolves to a uniform greyscale tint written to `D3DRENDERSTATE_AMBIENT` with `LIGHTING = 1` — not
vertex colour, not `TEXTUREFACTOR`. `tcMod scroll`/`rotate` are a real D3D texture matrix
(`rotate: angle = speed·time·π/180`, `scroll: offset = speed·time`); `tcMod scale` has no dynamic
case and stays baked into the UVs. The clock is a pinnable seconds value so every test stays
deterministic. Corpus: 236 colour-animated and 265 UV-animated draws.

**M2.7 — quality.** Per-asset front faces finish the object-culling debt from M2.2: polarity is voted
per asset (the earlier 80/20 aggregate turned out to be a **bimodal per-asset** split, 79.84% one way
/ 14.06% the other / 6.10% genuinely mixed — the smoothing-artefact hypothesis was tested and
rejected), and 71.69% of object triangles now honour `cull back` while ambiguous assets stay
two-sided. Mipmaps + trilinear filtering, generated in gamma space, preferring shipped DDS chains
(present in the decoder and unit-tested, but **no shipped level actually references a multi-level
DDS**). Batching/culling was **measured and deliberately not implemented** — 854 draws at the worst
map and ≈3 ms frames left nothing worth optimising.

An apparent "texture detail loss" after mipmaps was investigated and **triaged as correct**: shipped
materials tile heavily via baked `tcMod scale`, so at the default framing one texel covers less than
a pixel and a coarse mip is the right answer — the previous sharpness was aliasing. Confirmed by
close-range captures showing full detail.

### Review findings fixed before the merge

* **`clampmap` was silently dropped for every single-stage material** — which is every one of the 48
  shipped skybox faces, so the entire sky sampled with REPEAT and blended the opposite edge into all
  four sides of every face. Same class of bug as the fold dropping stages, in a new place. Fixed and
  verified by a seam-targeted capture diff (46 pixels differing in exactly one column at a vertical
  seam, 344 in one row at a horizontal one).
* A malformed DDS `dwMipMapCount` **panicked the process** at texture creation; now bounded to
  wgpu's `max_mips` with a diagnostic, and `validate_texture` now rejects mip chains that do not
  halve.
* The fold predicate did not exclude `tcGen`, so the reflection-drop bug was prevented only by a data
  coincidence — now structural.
* The skybox vanished with no diagnostic on `suburbia_night`.
* Four tests could not fail (a tautology left by the gamma migration, a mip test that never read back
  what its name claimed, a skybox test that re-implemented the production logic inline, and a
  wall-clock assertion), plus two stale doc claims — including `LessEqual`, which this batch's own
  recon promoted from assumption to recon-confirmed fact (`sub_4B2E00`).

## What landed in M2.2 / M2.3 / M2.4 (2026-07-29)

Plans: `docs/superpowers/plans/2026-07-28-kdgame-m2.{2,3,4}-*.md`.
Recon: `crates/kdgame/recon/SHADER-RENDER-STATE.md`, `crates/kdgame/recon/ROOFS-AND-FLOORS.md`.

**M2.3 — DDS + texture resolution.** A hand-written decoder (`crates/kdgame/src/level/dds.rs`, no new
dependency): BC1/BC2/BC3 plus uncompressed 16/24/32-bpp with channel masks, mip 0 only, CPU-decoded
to RGBA8 so the port needs no `TEXTURE_COMPRESSION_BC` wgpu feature. The shipped corpus is 201 `.dds`
— 150 DXT1, 43 DXT5, 7 uncompressed A8R8G8B8, 1 DXT3; no DX10/cube/volume headers anywhere. Plus an
ordered path fallback in the assets layer. **All 20 previously-missing textures resolved by one rule**
(same stem, alternate extension: the shader asks `.tga`, the disk ships `.dds`), and the corpus gate
went from 20 to **0** missing. The 20 fallback hits are now reported and their shape asserted.

**M2.2 — per-material draw state.** `MaterialState` (blend, cull, alpha test, depth write/compare,
`nolightmap`, `trans`, `nonsolid`) is extracted from the selected stage plus the material-level
directives, plumbed to `PreparedDraw`, and applied through a pipeline cache keyed on the state.
Recording is split into an opaque pass and a transparent pass sorted back-to-front per frame.
Alpha test and `nolightmap` are per-draw uniforms, not pipeline permutations (`light = 0.5` under
the `base × light × 2` multiply reproduces `base` exactly). Live permutations on real levels: 4
(h_house), 6 (cityhall), 8 (china_town).

* **The renderer of the original is a real D3D7 fixed-function device**, not the software rasterizer
  `recon/RECON.md` claimed. It `QueryInterface`s DDraw7 for `IID_IDirect3D7` and drives
  `SetRenderState`/`SetTextureStageState`. Corrected in the recon docs.
* **Device default culling is `D3DCULL_NONE`** — two-sided is the correct default, and only an
  explicit `cull back` culls. The port's pre-M2.2 unconditional two-sidedness was right for silent
  materials.
* **Winding was settled by measurement, not by lore** (recon left the `cull back` → `D3DCULL_CW/CCW`
  mapping UNRESOLVED): `FrontFace::Cw`. See open follow-up #1 for the object-geometry caveat.
* The keyword census in the plan was **re-measured with the port's own parser** after a review found
  the original crude text scan wrong in most rows (it ignored `/* */` comments and stage selection).
  Unrecognised `blendfunc`/`cull`/`alphaFunc`/`depthfunc` spellings are now **counted as `unmodeled`**
  instead of silently collapsing into a plausible default, and the corpus histogram is pinned by
  assertion.

**M2.4 — per-floor visibility (the "roofs" item). The original premise was wrong.**
Play-test item #2 was filed as "roof geometry lives in a section the port does not read". It does
not. The `general/basis` face field at `+12`, previously catalogued as "a small enum, range `0..=2`",
is the **floor index**, real range `{1,2}` on all 32 maps; every map's `root/general/floors` has
exactly `floor1` and `floor2`; the original tags them at load in `sub_41DB40` (`0x41DB40`) with
`if (face[+12] > 1) flags |= 4`; and the toggle is a `GameScreen` HUD widget named `"roof"`
(ctor `0x461C70`), not a config key. **The port was already drawing all of it** — confirmed by
capture. What was missing was the ability to *hide* the upper floor. Draws are now bucketed by
`(material, floor)`, placed objects get an explicit always-visible `Unassigned` floor, and `F`
cycles visibility. Corpus: 280044 floor-1 faces / 51106 floor-2; 7359 draws (+152 over a
material-only split, from materials used on both floors).

**Product decision (user, 2026-07-28), honoured:** the original only revealed roofs when the camera
zoomed far enough out; that restriction is deliberately NOT reproduced.

### Review findings fixed before the merge

A single end-of-batch review (rather than one per task) found three HIGH issues, all fixed:
object-geometry culling (follow-up #1 above); a **zero-dimension DDS denial-of-service** that also
escalated to a whole-level load failure (a `width = 0, height = 0xFFFFFFFF` header passed the
`width * height` size gate, then looped 4.29 billion times — measured at 1.09 s on a 128-byte input);
and **zero GPU-level test coverage for M2.2's render state** behind a comment that wrongly claimed
the tests did not exercise it. Also fixed: `dwPitchOrLinearSize` was ignored, non-contiguous channel
masks decoded to silent garbage, a panic on the render hot path, `#![forbid(unsafe_code)]` was
missing from the crate root (it sat only in `src/core/mod.rs`, so `level/` and `shell/` were never
covered), and several stale or false comments.

### Traps this codebase has already sprung — do not re-learn them

1. **Two compensating bugs can look correct.** M2 rendered the world mirrored on Y/Z *and* flipped
   texture V; on screen it looked right. Fixing one exposed the other. When a visual looks fine,
   that is not evidence that either half is right — measure against the data.
2. **Prefer a corpus measurement to an eyeball.** Both the quaternion order and the UV origin were
   settled by counting over all 32 maps, not by looking at a render. Throwaway probes under
   `crates/kdgame/examples/` are the cheap way to do this (delete them afterwards).
3. **The MASCEV04 floor repositories are NOT the rendered geometry** — `general/basis` is. They
   hold the same geometry and still decode, but only to feed tracing and the corpus gate.
4. **Shipped data is not always well-formed.** `gigamarket`'s lightmap `size` field is corrupt;
   26 of 32 maps carry non-finite lightmap UVs. Deriving values from structure and recording the
   anomaly beats trusting a header field — and beats rejecting a map the original loads.
5. **`suburbia_night` / `hall_temp` / `lift_temp` render untextured** because their per-level
   `.shader` is absent or has empty material bodies. Data property, not a port defect; do not
   "fix" it.

## TL;DR — where we are
Reverse-engineering the fan remaster **Код Доступа: Рай (Paradise Cracked)**. Goal =
**complete cross-platform PORT** of the stock ВЗ:ПИ **1.64** engine (functional reimpl à la
DevilutionX). KDR is a **pure data/resource mod** — engine 100% stock 1.64.

## M2.1 lightmaps (2026-07-28) — COMPLETE

Branch `feat/kdgame-m2.1-lightmaps`, 6 commits `875d2f6..90a0ddb`. Plan:
`docs/superpowers/plans/2026-07-28-kdgame-m2.1-lightmaps.md`.

**The load-bearing discovery.** The plan's Chunk 1 decision gate asked where the port gets a second
UV set. A per-`[Vis.Shape]` census over the whole corpus answered it decisively: **7324 shapes, every
one owning exactly one `TexCoord2`**. The lightmap UV is not in the geometry M2 rendered at all. It
lives only in `root/general/basis/dat` — the 44-byte 2-UV stream the ORIGINAL renders from (load
step 7, `sub_418890`). With the user's approval the milestone widened to include that reader.

**What shipped:**
1. `crates/kdgame/src/level/basis.rs` — the `general/basis` reader. Decompiled the three header
   helpers to pin the layout: name table, **20-byte** on-disk face records (`sub_4182C0` reads 5
   dwords and sets the 6th in-memory dword to `-1`, so the stride is 20, not the 24 `sub_419C30`
   reserves), then 44-byte vertices carrying both UV sets. Verified on all 32 maps.
2. `crates/kdgame/src/level/lightmap.rs` — the 1024×1024×24bpp atlas, RGB→RGBA.
3. `crates/kdgame/src/level/lightmap.wgsl` + a second pipeline — `base × light × 2` in **gamma
   space**, config-gated, falling back to the untouched M2 base-only pipeline.
4. `crates/kdgame/tests/level_capture.rs` — offscreen real-level render capture (`KDR_CAPTURE_DIR`
   dumps PNGs) used for the visual gate.

**Two engine-level bugs found:**
- **Quaternion component order** (`crates/vis/src/algebra.rs`). The stream stores `(w,x,y,z)`; the
  port read `(x,y,z,w)`. All 3162 shipped nodes carry `1,0,0,0`, which that misreading turns into a
  180° rotation about X on every mesh — so M2 had been rendering the world mirrored on Y and Z. It
  hid because floors and objects mirrored together. Proof: the floor repositories' RAW vertices
  match `general/basis` exactly, so their rest rotation must be the identity. The byte-exact
  `.mllev` oracle still passes (read/write reordered symmetrically).
- **`gigamarket`'s lightmap `size` field** is `0x17300000` where `0x00300000` is correct, with a
  correct payload. `sub_41E040` sizes its buffer from width/height/bpp but reads `size` bytes into
  it → the STOCK engine reads toward 389 MB into a 3 MB allocation. A concrete candidate for the
  project's unexplained crashes. Written up in `crates/kdgame/recon/LEVEL-FORMAT.md`.

**Gamma vs linear.** The multiply must run on gamma-encoded values, matching the original's
fixed-function 8-bit DirectDraw blend. Under the 2× overbright a lightmap texel of 128 is NEUTRAL,
which only holds in gamma space; a first pass multiplying linearized samples rendered every level
near-black. Pinned by test.

**Not verified:** absolute brightness against the original (no pixel oracle yet — M2.7).

### Post-merge manual play-test (2026-07-28)

The user drove `h_house` and `china_town` natively and reported nine observations. Three were
defects in already-completed work and were fixed on `main`; the rest are routed to later
milestones. Full triage table: `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.

**Fixed:**
- `16163a7` — **file UV V origin is TOP-left; the port was flipping V.** Every sign and billboard
  rendered upside down. This is the second half of the compensating-error pair: M2 looked right
  only because it *also* rendered the world mirrored on Z. Settled by counting, over all
  near-vertical faces in three maps, whether the vertex higher in the world carries the higher or
  lower file V — 5135 vs 80 on `h_house`, and every container (basis UV0, basis UV1, MASCEV04
  floors, shared props) agrees. Confirmed visually afterwards: the "МЕДИКА КОРТ" billboard and the
  level-exit signs now read correctly.
- `450723e` — resizing the window aborted the process. The device used
  `Limits::downlevel_defaults()`, whose 2048 texture ceiling is smaller than a HiDPI window, and
  `Surface::configure` fails validation inside a non-unwinding callback.
- `9f9a76d` — Escape now releases the mouse before leaving the level; previously the only key that
  freed the pointer also discarded the level.

## M2 current status (2026-07-28) — COMPLETE, base texture

**Status: base-texture static-level M2 complete + verified + merged into `main`** (18 commits
`93978f9..d870d18`). An independent code review + full real-data re-run (T7 mounted) confirmed the work
is faithful to the plan and regression-free: the storage/vis/vis_mesh "fallible decode" refactor touches
only the READ path (write/serialization byte-identical; byte-exact `.mllev` oracles still pass on all 32
maps). Two robustness gaps (missing/short TexCoord2 channel, unrecognised object leaf) were hardened to
skip-with-fallback in `d870d18`. fmt / clippy `-D warnings` / whole-workspace `cargo test` all green.

**Implemented base-texture static-level M2:** an exact full `.mllev` reader; renderer-neutral geometry;
the shader subset with overlays/TGA; one shared GPU host; bounds camera; depth-tested unlit base TGA
with static `tcMod scale`; New Game and `-level` routing; the all-map/shader corpus oracle; transient
floor basis; safe static-object placements whose post-property record is exactly 112 bytes; and game-root
auto-discovery. Longer runtime tails are deferred; dynamic/animated objects and entities remain M3.

**Evidence and visual interpretation:** the latest native `h_house` run reports `static_repos=2`,
`placed_objects=95`, `pieces=244`, `triangles=17681`, `textures=74`, `fallback=2`. After the placement
correction, the full real T7 corpus is **32 maps PASS in 117.58s** with `missing_textures=20`
and deterministic diagnostics/checkerboard fallback; focused parser coverage is 18/18, the transform
test passes, and `fmt` plus kdgame clippy pass. The dominant black `h_house` shell is
intentional: fully opaque `groundfon` boundary material (13 draws / 896 triangles), not missing walls or
alpha leakage. Its remaining flat look is the expected base-texture-only gap: lightmaps and multistage
rendering are not yet implemented. These are targeted results, **not final workspace verification**.

**Original-trace constraint:** the Frida level-stage agent/map/test are ready and Parallels+Frida
instrumentation is verified, but the original currently crashes before the loader with `Power Of Law:
Missions Exception` and emits zero callbacks. The authentic original trace is externally blocked; do
not fabricate one. Retry only when the original reaches the loader.

### Remaining base-M2 closure gates

1. Run fresh `cargo test --workspace`, workspace `cargo fmt --check`, and workspace clippy.
2. Manually verify interactive camera, resize, and Escape (automated/headless coverage exists only).
3. Finish Task 12 documentation/review/branch integration, including the stale follow-ups:
   `crates/kdgame/README.md`, `NEXT-SESSION-KICKOFF.md`, the master-roadmap spec, and
   `KNOWN_DIVERGENCES`/reference metrics after the corrected placements.
4. Keep the original trace blocked rather than substituting synthetic evidence; retry it only after the
   original reaches the loader.

### Follow-on M2 fidelity order (after base closure)

> Superseded by "Next session — start here" at the top of this file; kept for context.
> Renumbered 2026-07-28 when the play-test added DDS and roofs.

1. **M2.1:** lightmaps / base×light — **COMPLETE**, merged `2bd2bc1`.
2. **M2.2:** alpha/blend/depth/cull/`trans`/`nonsolid` — **COMPLETE** (`z-bias` deferred to M2.5/M2.6).
3. **M2.3:** DDS decoder + texture-resolution fallback — **COMPLETE**.
4. **M2.4:** per-floor visibility ("roofs") — **COMPLETE**.
5. **M2.5:** multipass, reflection, `clampmap`, stage ordering, and sky — **COMPLETE**.
6. **M2.6:** animated UV, waves, `rgbGen`, `alphaGen` — **COMPLETE**.
7. **M2.7:** mipmaps/filtering/batching/culling — **COMPLETE**; the pixel visual gate is DEFERRED.

**M3+ (not M2):** long-tail runtime objects/entities, SKN2/animation, ACT/grid/combat, and the other
runtime gameplay systems.

Run a native static level without setting `KDR_GAME_DIR` (game-root auto-discovery):

```bash
cargo run -p kdr-game --bin kdr -- -nointro -nofilms -windowed -level h_house
```


### ⭐ ARCHITECTURE (decided 2026-07-22 — this is the current plan)
**Full port is written in Rust.** Model = **rebuild everything + verify by oracle**, NOT an
ABI-compatible drop-in (we rewrite `kdgame.exe` too, so our modules talk through new clean Rust
interfaces; the oracle is a dev-time output-compare, never a runtime bridge → no STLport, no MSVC,
no ABI constraint). **📖 Authoritative spec:**
`docs/superpowers/specs/2026-07-22-full-port-rust-architecture-and-mll_fs.md`.
- **Cargo workspace, one crate per engine module (`crates/<module>/`), one final `game` binary**
  (static-linked; no runtime DLL boundaries between our modules).
- **7 engine modules to reimplement:** `mll_fs` (started) → `mll_core`/`storage`/`mutual` →
  `muffle`(audio)/`vis`/`vis_mesh`(3D) → then the exe (`kdgame`).
- **6 third-party libs are REPLACED, not ported:** stlport→`std`, boost_regex→`regex`,
  zlib→`miniz_oxide`, antlr→a Rust parser, ijl10→`jpeg-decoder`/drop (no JPEG assets exist),
  BINKW32→`ffmpeg` runtime decode (all `.bik` are Bink1 `BIKi`). `ijl10`/`BINKW32` are
  `kdgame.exe`-level only (no engine DLL uses them).
- **Port ledger** per crate (`oracle/portmap.json`): maps each original **mangled export** → our
  Rust symbol → oracle → status. It is the cross-session **Rosetta Stone** for porting `kdgame`
  later AND the **completeness checklist** (all N exports).
- Pure **safe** Rust for logic (`#![forbid(unsafe_code)]`), pure-Rust deps, `cargo test` on macOS
  (no VM/Frida/C toolchain for the everyday loop).

> **Note:** `CLAUDE.md` still describes the earlier C++/mingw "Track-A Windows-only" approach — for
> the **engine port going forward, the Rust spec above supersedes it.** (Options + the oracle
> framework below were done in C++ and are kept as completed history.)

**DONE so far:**
- `Options/` faithful reconstruction (exe, **C++**) + the **differential-oracle framework** — both
  merged to `main` (historical; the exe track).
- **`mll_fs` — FULLY ported + FULL direct-call oracle** (`crates/mll_fs/`, **all classes**): pak read
  (ZipCrypto+deflate+CRC), `fs_path`, `mask`, `SubFs` trait, `hdd_sub_fs` (disk), `zip_sub_fs`
  (read-only `SubFs`), `file_id`, `system`, `cache`, `fs_guider`, iterators. All suites green incl.
  byte-exact oracle **203/203** + **direct-call oracle vs the ORIGINAL `mll_fs.dll`** under wine:
  `fs_path` (14), **`mask_regex` (50)**, **`zip_sub_fs` (19)**, **`hdd_sub_fs` (9)** goldens. `date()`
  resolved (zip = host-local time → our UTC; hdd = exact mtime; `oracle/KNOWN_DIVERGENCES.md`). The
  first-pass mll_fs merged at `94d7bd1`; the full oracle is `feat/mll_fs-oracle-full`.

**Repo:** `github.com/petrpopov/kdr` (private). Dir `/Users/petrpopov/Developer/projects/main/kdr`.
`main` clean/pushed with everything (Options C++ + the full Rust engine stack: mll_fs, mll_core,
Storage, muffle, `vis`, `vis_mesh` + the `StartUp.exe` launcher: `skin_ui`+`startup` + `kdgame`
Milestone 1). Current `main` = merge `8948742` (`kdgame` M1), pushed to origin. Branches
`feat/startup`, `fix/skin_ui-wgpu-transparent-window`, and `feat/kdgame` are merged & pushed
(kept on origin).

---

# ▶ NEXT SESSION

**📋 Master plan & current position: `docs/current.md`** — the full component inventory (13 DLLs +
3 exe), the port/replace decisions, the dependency graph, and the bottom-up tier order. Start there.

**`mll_fs`, `mll_core`, and `Storage` are COMPLETE and merged to `main`** (each with an oracle vs the
original: mll_fs/mll_core direct-call under wine; Storage byte-exact vs real `.mllev`). **`muffle` is
COMPLETE and merged to `main`** (merge commit `4c3bd18`; summary below). **All 6 engine DLLs are done;
`StartUp.exe` (first executable) is DONE + MERGED to `main` + PUSHED too** (merge `c3cc7e7` — below).
**`kdgame.exe` M1 boot→films→MainMenu is DONE + MERGED + PUSHED** (merge `8948742`).
**M2 base static-level implementation is complete / closure pending** on `codex/kdgame-m2-level-renderer`;
see the authoritative M2 block above for exact remaining work and follow-on fidelity order.

### Run the current native build

```bash
cd /Users/petrpopov/Developer/projects/main/kdr
export PATH="$HOME/.cargo/bin:$PATH"
cargo run -p kdr-game --bin kdr -- -nointro -nofilms -windowed -level h_house
```

The plain native command uses game-root auto-discovery; it needs no `KDR_GAME_DIR`. For the
offline-transcoded intro queue, create the `.h264`/`.ogg`/`.fps` sidecars with
`tools/transcode_videos.sh /Volumes/T7/Games/ParadiseCrackedRemaster`.

### ✅ `StartUp.exe` (launcher) DONE — merged to `main` (`4107a08` + polish `c3cc7e7`, pushed)
The KDR launcher, ported cross-platform as **two pure-safe-Rust crates**. The original is a
**data-driven** MiST Land "Universal Launcher" (VS2003 project `LauncherA`) configured for KDR entirely
by `Launcher/profile.lsf` + assets; it links **ZERO engine DLLs** (pure Win32/GDI + ADVAPI32 + WINMM +
SHELL32) — so it does NOT depend on `muffle`/`vis`/etc.
- **`crates/skin_ui/`** — a **reusable cross-platform skinned shaped-window toolkit** (winit + **wgpu**),
  deliberately generic (knows nothing about launchers/`profile.lsf`): `raster` (ARGB Canvas+blits),
  `shape` (polygon `Mask`+hit-test), `tga`, `text` (fontdue + bundled DejaVu Sans), `audio`
  (`SoundPlayer` seam + `CpalSoundPlayer`), `widget` (`Hotspot<A>` state machine + `SlideShow` +
  `TextPanel`), `app` (`SkinnedWindow<A>` deterministic `render()`), `window` (live loop + a generic
  `icon_png` seam). **★ Presents through wgpu (composite `alpha_mode`) for a TRUE transparent
  shaped window** on macOS/Windows/Linux — **softbuffer was dropped** (its macOS backend hardcodes
  `NoneSkipFirst` → ignores per-pixel alpha → an opaque black box around the skin). Safe Rust except
  **one** small `#[cfg(macos)]` `objc2` block that sets the Dock icon (the only `unsafe` in the crate).
  **★ Earmarked as the foundation for a future `poweroflawenc`-style in-game journal window** in the
  `kdgame` port (its intended second consumer) — and as the project's **first GPU-rendering component**,
  a seed for `kdgame`'s renderer. 20 tests.
- **`crates/startup/`** — the `startup` launcher binary (`#![forbid(unsafe_code)]`): `lsf`
  tokenizer+recursive-descent parser+model of the brace-DSL `profile.lsf` (NOT ANTLR), `strres`/`tips`
  (CP1251), `gate` (install probe + `fs2` single-instance lock), `launch` (URL/exe/alias/close),
  `reg_export` (`.reg`), `app` (Profile→`SkinnedWindow`; **random tip-of-the-day + random starting
  picture per launch**, recon-faithful tip font size = profile `90` = 9pt ≈ 12px) + `main`
  (+`--export-reg`). Bundles the **launcher icon** (extracted from the exe `.rsrc`) applied
  cross-platform (macOS Dock + Windows/Linux window). 21 tests.
- **★ Recon finding:** the original **never writes the registry** (the `RegSetValueExA` write wrapper
  `sub_41AA70` is dead — zero callers); it only READS `HKLM\SOFTWARE\MiST land\PowerOfLawMissions`
  (existence ⇒ installed). So the port writes nothing by default; the install-check is a read-side
  `InstallProbe`, and an importable `install.reg` is emitted only on the opt-in `--export-reg` flag.
- **Oracle & done-check:** golden parse of the SHIPPED `profile.lsf` to its exact model
  (`tests/lsf_golden.rs`) + a `build_smoke` headless wiring gate against the real Launcher dir +
  `skin_ui` unit suites; `cargo test --workspace` green (no engine regression), `fmt`/`clippy -D
  warnings` clean. The **visual-fidelity gate is DEFERRED** (`tests/visual_gate.rs` ready + green —
  skips with no reference, activates when one lands; the reference screenshot needs a manual
  Screen-Recording-permitted wine capture, recipe `crates/startup/oracle/CAPTURE.md`) — mirrors the
  `vis_mesh` deferred-oracle convention. Ledger `crates/startup/oracle/portmap.json` (NOT export-gated —
  an exe has no exports; maps recon target-functions → Rust symbols → verification); divergences
  `crates/startup/oracle/KNOWN_DIVERGENCES.md`; recon `crates/startup/recon/RECON.md`; READMEs
  `crates/startup/README.md` + `crates/skin_ui/README.md`.

### ✅ `vis_mesh` DONE (merged to `main`, merge `e36c04a`, pushed)
Ported to `crates/vis_mesh/` (pure safe Rust, `#![forbid(unsafe_code)]`, built on `crates/vis/` +
`crates/storage/` + `crates/mll_core/`). The **runtime mesh + ray/OBB tracing layer** that consumes the
serialized `[Vis.*]` geometry objects and turns them into a **posable, ray-traceable** model —
**NOT a renderer** (imports no DDRAW/D3D/GDI): pure math + data.
- **The classes:** `Mesh` (a MASCEV04 skin) · `MeshPiece` (per-shape triangles + local OBB +
  material-gated trace) · `MeshState` (a per-bone world-matrix tree + world OBB;
  `traceRay`/`traceRayWithGroup`/TraceType; whole-mesh reject → bone-local invert → piece OBB reject →
  ray-vs-triangle nearest hit) · `MeshStateAnim` (keyframe playback; **faithful stale world OBB** — no
  `calc_obb` after an anim tick) · `MeshMgr`/`AnimMgr` (owned caches behind a `MeshSource` file seam).
  geometry primitives (`Ray3`/`Obb3` + ray-vs-OBB slab + ray-vs-triangle + 4×4 mul/inverse/transform)
  reuse `vis::algebra`; matrix element order + `getTransformationPure` compose order are **recon-pinned**
  (RECON §6/§6b, row-vector convention — `pre_rotate·R·pre_translate·T·post_transform`).
- **★ Foundational finding (the seam):** `vis_mesh.dll` loads meshes/animations as **MASCEV04
  `Storage::Repository`s** of `[Vis.*]` objects (RECON §3) — the SAME Storage format
  `crates/storage`+`crates/vis` already read/write byte-exact — so the mesh/anim loaders are **pure
  reuse** (`Repository::restore` via `vis::register_all` + a typed-object walk:
  `Mesh::from_masce`/`MeshAnim::from_masce`), NOT a bespoke byte parser. The shipped
  `.SKIN`(`SKN2`)/`.SKEL` are **kdgame's** raw formats (`Data_unpacked/` = 0 `.masce`, 614 `.SKIN`;
  `vis_mesh.dll` has no `SKN2` string), so their parsers **and the `SKN2→MASCEV04` conversion belong to
  the future `kdgame` port**. The SKN2 note is preserved (git, header-annotated as kdgame's) in
  `crates/vis_mesh/recon/SKN2-FORMAT.md`.
- **Oracle & done-check:** **40 tests, fully hermetic** (geometry/mesh/piece/state/anim/mgr unit tests +
  synthetic-but-real-format MASCEV04 load/pose/trace round-trips built in-memory with the `vis` crate;
  no `.masce` ships to gate on). `check_exports.py` **PASS (114 exports → 8 classes)**, no regression on
  vis/Storage/muffle/mll_fs/mll_core; `cargo test -p vis_mesh`/`-p vis`/`-p storage` green; `fmt`/`clippy`
  clean. The **differential-vs-original oracle is DEFERRED to the `kdgame` port**
  (`crates/vis_mesh/oracle/DEFERRED-ORACLE.md`): tracing the original DLL needs a MASCEV04 mesh, which
  only exists once kdgame's `SKN2→MASCEV04` converter is built — an optional **non-verifying wine
  load-spike** (`oracle/harness/direct_call/`) has already proved the original `vis_mesh.dll` + its 5
  deps `LoadLibrary` under wine-11.0 (`MeshMgr::instance` resolved+called, no crash), de-risking that
  transport. Ledger `crates/vis_mesh/oracle/portmap.json`; ABI map `oracle/map/VisMesh.json`;
  divergences `oracle/KNOWN_DIVERGENCES.md`; README `crates/vis_mesh/README.md`; recon
  `crates/vis_mesh/recon/RECON.md`; plan `docs/superpowers/plans/2026-07-23-vis_mesh-port.md`.
- **Seam recap:** `vis` = geometry **DATA** (serialized object model); `vis_mesh` = the runtime mesh +
  tracing built from it; `kdgame` owns the `SKN2→MASCEV04` conversion. **The whole engine data stack
  (`mll_fs`→`mll_core`→`Storage`→`vis`→`vis_mesh`, + `muffle`) is now ported** — the remaining work is
  the executables (`StartUp.exe`, then `kdgame.exe`).

### ✅ `vis` DONE (merged to `main`, merge `0029a8b`, pushed)
Ported to `crates/vis/` (pure safe Rust, `#![forbid(unsafe_code)]`, on `crates/storage/`). **NOT a
graphics renderer** — it is the **serializable `[Vis.*]` scene/geometry object model on `Storage`**
("Storage part 2"): the 13 concrete `PersistentBase` subclasses (`Node`, `Shape`, `Particles`,
`Material`, `PolyGroup`, `AnimTrack`, 7× `Channel<T>`, embedded `OptionSet`) + 2 abstract bases
(`Piece`, `ChannelBase`) whose bodies fill Storage's opaque `RawPersistent` blobs in real `.mllev`.
`vis.dll` imports ONLY `Storage`+`mutual`+stlport+CRT — no DDRAW/D3D/mll_core/mll_fs (the old
"backend → wgpu" framing was wrong; rasterization + ray/OBB tracing are `vis_mesh`/kdgame).
- **The seam:** `vis` = geometry **DATA** (the serialized object model); `vis_mesh` = the runtime mesh
  + `traceRay`/OBB tracing (the aim-bug locus) built from these `vis` objects. `vis_mesh` is next.
- **Foundational finding (baked in):** a reference (`PtrJunction`) in an object body is a single
  little-endian **`u32` junction id, null `0xFFFFFFFF`** (solved from 3098 real `[Vis.*]` bodies +
  Storage slot decompile — Storage had left bodies opaque; exposed as `storage::slot::Ref`,
  oracle-validated). `OptionSet` = order-preserving `Vec<(name, value)>`, byte-exact by construction —
  **empirically confirmed on all 5750 non-empty `[Vis.Shape]` OptionSets** in the shipped maps (it
  reproduces the original STLport hash wire-order); Node/Material OptionSets + every `Material.body`
  are empty. `AnimTrack` version = `{0,1}` (globals `0x10025050/54`). Type-table order = alphabetical
  (`register_all` in alpha order reproduces every shipped repo's type table).
- **Oracle & done-check:** byte-exact typed `.mllev` round-trip on **32/32** real maps (~362 `[Vis.*]`
  objects per map's first repo + all 216 repos of `bar.mllev`) via the typed factories + all-13
  synthetic round-trip (`crates/vis/tests/mllev_vis_oracle.rs` + `synthetic_roundtrip.rs`);
  `check_exports.py` **PASS (395 exports → 13 classes)**; `cargo test -p vis`/`-p storage` green;
  `fmt`/`clippy` clean. Ledger `crates/vis/oracle/portmap.json`; ABI map `oracle/map/Vis.json`;
  divergences `oracle/KNOWN_DIVERGENCES.md`; README `crates/vis/README.md`; recon
  `crates/vis/recon/RECON.md`; plan `docs/superpowers/plans/2026-07-23-vis-port.md`.

**✅ `mll_core` DONE (branch `feat/mll_core`).** Ported scope: `utils::time`/`timer` (→ `Instant`/
`Duration`, elapsed-seconds; raw ticks not reproduced), `utils::named_vars` (exact text `{ "k" "v" }`
+ binary `u32`+cstr), `io::printf`/`vprintf` (C-printf → String), `io` quoted/token manipulators
(`text.rs`). `debug` log/report/crash = **idiomatic** (Rust panic hook + logging; no faithful
report.html). **Deferred:** `debug::renderer` (needs geometry; kdgame doesn't import it),
`debug::profiler`/`query`. **25 tests** incl. a **direct-call printf oracle** — 61 goldens captured
value-for-value from the original `mll_core.dll` under wine (only divergence = MSVCR110's
min-3-digit exponent `e+004`, documented; `%f`/`%g` matched exactly). `check_exports.py` PASS
(110/110; the tool is now **namespace-generic** + backward-compatible with `mll_fs`). Crate:
`crates/mll_core/`; plan `docs/superpowers/plans/2026-07-22-mll_core-port-utils-io-debug.md`.

**✅ `Storage` DONE (branch `feat/storage`).** 58 exports — the engine's serialization framework,
ported to `crates/storage/` (pure safe Rust, depends on `mll_core`). Reproduces the `Repository`
stream format **byte-exact**: `[tag][version{0,2}][type table = class names in ordinal order][RLE
class-index][per-object [u32 len][blob]]`. Encoding: u32 LE, NUL-terminated strings. **Absorbed
`mutual`'s RTTI role** → `Registry`/`ClassInfo` (name↔class, parent/level/`is_a`); the data-dependent
question is answered **YES** — serialized blobs DO encode `class_info::name()` strings (`[Ns.Class<T>]`).
Object bodies stay **opaque** (`RawPersistent`) until `vis`/`vis_mesh` register the `[Vis.*]` classes —
same as the original, whose base `store` is empty. **Keystone oracle** = byte-exact round-trip of the
real `.mllev` maps: **32/32** maps' first mesh repo byte-identical (362 objects); `bar.mllev` **all
216/216** embedded repositories byte-exact (`tests/mllev_ground_truth.rs`, sabotage-checked). 14 tests;
`check_exports.py` PASS (58/58, tool extended for the `Storage` namespace); `fmt`/`clippy` clean.
Plan: `docs/superpowers/plans/2026-07-22-storage-port-rust.md`. Deferred: direct-call oracle (follow-up).

**✅ `muffle` DONE (merged to `main`, merge commit `4c3bd18`).** 12 exports — the whole engine (DirectSound8 + winmm +
OGG/WAV + ANTLR sound-script) behind the thin `Muffle::ISound` façade, ported to `crates/muffle/`
(pure safe Rust, `#![forbid(unsafe_code)]`, no C deps → iPad-clean). Kept the exported `ISound`
contract (`initInstance`/`instance`/`isInitialized`/`shutInstance`, `emitSound`×2, `createEmitter`×2)
as `api::Sound`; replaced the platform internals with modern crates and reimplemented only muffle's own
DSP:
- **Replaced wholesale:** DirectSound buffers/COM → **`cpal`** (WASAPI/CoreAudio incl. **iOS**/ALSA/
  AAudio, behind a `Backend` trait); `OggDecoder`/`WaveDecoder` → **`symphonia`** (WAV + OGG/Vorbis,
  pure Rust); `FileMgmt` → our **`mll_fs`** (behind a `FileSource` trait); the `Worker` thread →
  `std` threads + the cpal callback.
- **Reimplemented (ours):** the mixer (sum N voices → cpal), per-voice gain/pan/3D-distance-atten/fade,
  loop, one-shot vs emitter lifecycle, the theme/music layer, and a hand-written **`.seng` parser** +
  name→sound resolution. The gain law is proven from the decompile: `script.volume × api_vol × fade ×
  distance_atten`. The unexported `IEmitter`/`SndServices`/`IThemeSession` seams became
  `emitter::Emitter` / the `Backend` trait / `theme::ThemeSession`.

**Oracle** (audio isn't cross-backend byte-comparable, so: decode = ground truth, parse = golden,
mixer = behavioral): golden `.seng` parse — **52 blocks** across the real corpus, sabotage + freshness
checked (`tests/seng_parse.rs`); WAV **sample-exact** vs an independent RIFF parser on **40** real game
WAVs (`tests/wav_decode.rs`); OGG **tolerant** vs an ffmpeg reference — max per-sample diff **~3.6e-7**
on 6 real OGGs, EPS 2e-4 (`tests/ogg_decode.rs`; symphonia clamps to [-1,1] so the ffmpeg reference is
clamped before comparing — see KNOWN_DIVERGENCES #6); behavioral mixer/voice/kernel suites +
end-to-end `tests/sound_api.rs`. **Done-check green:** `cargo test -p muffle` = **59 passed + 1
ignored** (the cpal live-device test); `tools/check_exports.py …/muffle.dll
crates/muffle/oracle/portmap.json` = **PASS 12/12** (namespace `Muffle` now handled by the shared
checker); `cargo fmt --check` + whole-workspace `cargo clippy --all-targets -- -D warnings` clean; the
live `cargo run -p muffle --example play` smoke opens the default cpal device (44100/2) and plays a
real KDR sound.

Ledger `crates/muffle/oracle/portmap.json`; ABI map `oracle/map/Muffle.json`; divergences
`oracle/KNOWN_DIVERGENCES.md`; README `crates/muffle/README.md`; recon `crates/muffle/recon/RECON.md`;
design spec `docs/superpowers/specs/2026-07-23-muffle-audio-port-design.md`; plan
`docs/superpowers/plans/2026-07-23-muffle-audio-port.md`. The Phase-1 open questions were resolved in
the port: `IEmitter`'s 9-method vtable recovered; the 2-string `emitSound`/`createEmitter` selector =
the VFS file path (empty ⇒ default), re-verify at kdgame; theme streaming = one active session,
0.5 s crossfade; the full `.seng` keyword set is covered by the parser. **Deferred (documented):** DS3D
inverse-rolloff exact curve (ours is linear), a user EQ (faithful default = none), and direct-call/
kdgame-driven verification of the variant-string convention + the unexported virtuals (master volume /
listener / themes).

---

**▶ CURRENT: M2 base-texture static level is COMPLETE, verified, and merged into `main`.**
Next code task = **M2.1 lightmaps**. M2 added static-level loading + base-texture rendering (32-map
corpus verified). The authoritative M2 block near the top lists the remaining M2.1–M2.5 fidelity order.
`StartUp.exe` is ✅ done; all engine modules + the launcher are ported.
(The full kdgame port still owns later gameplay/rendering work and `ijl10`/`BINKW32` replacement.)
**All 7 engine modules + the launcher are now ported**
(`mll_fs`, `mll_core`, `Storage`, `muffle`, `vis`, `vis_mesh`; `mutual` absorbed; `StartUp.exe` =
`skin_ui`+`startup`). The remaining `kdgame` milestones still own the
`SKN2→MASCEV04` skin/skel conversion (`crates/vis_mesh/recon/SKN2-FORMAT.md`) that will finally UNBLOCK
`vis_mesh`'s **deferred** differential oracle (`crates/vis_mesh/oracle/DEFERRED-ORACLE.md`: feed the
converter's MASCEV04 bytes to BOTH the original `vis_mesh.dll` under wine — the load-spike proved the
transport — and our `Mesh::from_masce`, then diff `traceRay`/`traceRayWithGroup`). Recipe = the same
per-module flow (create a new M2 feature branch, idalib recon via `tools/ida_dump.py`,
`superpowers:writing-plans`, `docs/00-canonical-module-flow.md`; exe ⇒ **Frida** transport).

**⏸️ `mutual` DEFERRED (2026-07-23).** Reconned in full (`crates/mutual/recon/RECON.md`) then skipped:
it's a hand-rolled **cross-DLL RTTI** + resource registry that exists only because old C++ can't do
`dynamic_cast`/`typeid` across DLL boundaries — a problem that **vanishes** in our single
static-linked Rust binary. `class_info`→Rust type system, `get_rtti_service`→a Rust registry,
`MlResourceMgr`→a resource collection (`slice()`/cast-matrix/`<=`/`>` are imported by no consumer =
dead). Its services get built **where consumers need them, co-designed with `Storage`** (the only
data-dependent risk = `Storage` serializing via `class_info::name()` — resolve when porting Storage).
Excluded from the cargo workspace. See `docs/current.md` → "Why `mutual` is deferred".

**Recipe (reuse `crates/mll_fs/` as the template):** `git checkout -b feat/<m>`, recon with idalib
(`tools/ida_dump.py`), `superpowers:writing-plans`, follow `docs/00-canonical-module-flow.md`. The
STLport-arg **direct-call harness** (`crates/mll_fs/oracle/harness/direct_call/`) now builds STLport
strings and drives original object methods — copy it. A module is **done** when the 4-point check
passes (spec §13): `cargo test` · oracle · **`tools/check_exports.py <dll> <portmap.json>` PASS** ·
`fmt`/`clippy`.

**Only deferred in `mll_fs`:** driving `new_iterator`/`sub_fs_iter` from the original to confirm
iteration order value-for-value (auto_ptr RVO + undiscovered iterator vtable slots + `file_id` ABI =
a fresh recon pass; crash/hang risk under wine). Already covered by the decompiled `new_iterator`
(central-directory order) + the central-directory ground truth. See `oracle/portmap.json` `deferred`.

## How `mll_fs` was done (reuse this recipe)
Recon in `crates/mll_fs/recon/RECON.md`. Insights: the `.pak` read path is **standard ZIP
(ZipCrypto + method 0/8 deflate)** and `Data_unpacked/` is **byte-exact ground truth** → primary
oracle needs no VM/original-DLL. `.pak` is **read-only** (`zip_sub_fs` writes throw). The
**direct-call oracle works, in full**: a mingw harness `LoadLibrary`s the original `mll_fs.dll` under
wine, **constructs STLport `basic_string` args** (ctor @ `stlport.dll` RVA `0x6F40`, dummy
allocator; `c_str` @ `0x8DD0`), and drives the original's object methods — `fs_path`, `mask_regex`,
`zip_sub_fs`, `hdd_sub_fs` — dumping JSON goldens replayed in pure Rust. Findings this pass:
`is_valid(name)`=match (not "compiles"); `file_exists` true for dirs (exact case-insensitive lookup,
dirs stored `foo/`); zip `date()`=DOS-as-**local**-time (host-TZ) vs our UTC; hdd `date()`=exact
mtime; missing paths give clean/garbage per fs. All in `oracle/KNOWN_DIVERGENCES.md`.

---

# ✅ DONE (context / reference)

## mll_fs — FULLY ported + full direct-call oracle
`crates/mll_fs/` — cargo crate, pure safe Rust (`#![forbid(unsafe_code)]`). **All classes:**
`crc32`, `zipcrypto` (PKWARE), `inflate` (`miniz_oxide`), `zip_archive`, `pak` (read; +read-only
`SubFs` w/ CI exact lookup + central-dir iteration), `fs_path`, `mask`, `SubFs` trait, `hdd_sub_fs`
(disk + iterator), `file_id`, `system` (mounts/resolve/iterate), `cache`, `fs_guider`. **`cargo test`
green**: byte-exact `data_unpacked_oracle` **203/203** (sabotage-checked) · `hdd` (real temp-dir) ·
`system`/`cache`/`file_id` (behavioral) · **`direct_call_replay` (4 tests)** vs the ORIGINAL
`mll_fs.dll`: `fs_path` (14) · `mask` (50) · `zip` (19, env-gated) · `hdd` (9, hermetic). `fmt`/`clippy
-D warnings` clean. Ledger `oracle/portmap.json`; divergences `oracle/KNOWN_DIVERGENCES.md`;
STLport-arg harness + capture scripts `oracle/harness/direct_call/`.
Recon: `recon/RECON.md`. ABI map: `oracle/map/mll_fs.json`.

## Options faithful reconstruction (C++, merged to main)
`Options/faithful/` — finished C++ project (config, mod_scan CP1251, video_modes; Win32 UI; CMake
presets; Frida oracle). The exe track / worked example of the Frida flow. Historical.

## Differential-oracle framework (C++, merged to main)
`call the original, diff outputs`. Module-local (`<module>/faithful/oracle/`). 3 stages: **map**
(`tools/ida_dump.py` MAP_EMIT) · **capture** (Frida for exe / direct-call for DLL) · **replay**.
Conventions (still apply, language-agnostic): never fabricate goldens; functional compare; tolerate
documented platform artifacts via `KNOWN_DIVERGENCES.md`, sabotage-checked; defer honestly. Frida
capture env details: `Options/faithful/oracle/README.md`, memory `kdr-frida-capture-env`.

## Toolchain quick reference (all verified)
- **Rust / cargo** (NEW — the port toolchain): install via `rustup` (`~/.cargo/bin`, `source
  ~/.cargo/env`). `cargo build|test|run`, `cargo fmt`, `cargo clippy -- -D warnings`. Native on Mac,
  no VM. Workspace at repo root (`Cargo.toml` `members=["crates/*"]`). `/target` gitignored.
- **idalib** (headless recon, still used per module): venv `.venv-ida` (py3.10, `idapro`). `import
  idapro` first → `open_database(path, True)` → `ida_auto.auto_wait()` → `ida_hexrays.decompile`.
  Work on a **/tmp copy**. Tools: `tools/ida_dump.py` (decompile by name/addr/xref + MAP_EMIT).
  **IDA demangles MSVC C++ names** → clean signatures. DLL image base `0x10000000` (add to RVAs).
- **objdump** (`objdump -p`) reads PE exports/imports on Mac (who-imports-what, deps).
- **mingw-w64** (brew, `i686-w64-mingw32-*`) — only for the C++ Options/oracle history and the
  future direct-call wine harness; NOT for the Rust port.
- **wine** (`/Applications/Wine Stable.app/...`) — runs Windows exes/DLLs on Mac (Plan 4 harness).

## Facts & watch-outs
- Original binaries: `/Volumes/T7/Games/ParadiseCrackedRemaster/` (KDR) and
  `/Volumes/T7/Games/PowerOfLawMissions/` (stock 1.64 — identical DLLs).
- Pak password `[removed]*******************`; extracted → `.../Data_unpacked/<pak>/<entry>`
  (byte-exact ground truth). `.pak` = standard ZIP (ZipCrypto + method 0/8).
- ❗ Functional reimpl, verify by diffing **OUTPUTS not bytes**. ❗ Never fabricate goldens.
- The port is **NOT ABI drop-in** — do not chase STLport/MSVC layout for our code (only the throwaway
  wine harness touches the original's ABI). Rust interops via C ABI, but our modules link at the
  Rust level (no boundary), so this doesn't arise.

## Memory
engram project `kdr` + memory files in
`~/.claude/projects/-Users-petrpopov-Developer-projects-main-kdr/memory/`. Read `CLAUDE.md`
(note the Rust supersession above) + the Rust spec first.
