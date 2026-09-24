# Аудит: M2 — рендер уровня (материалы, стадии, свет, эффекты)

## Охват

**Порт (прочитано целиком, лично):** `crates/kdgame/src/level/{shader,basis,lightmap,document,
assets,mipmap,winding,skybox,effect_table,wave,halo_pass,particle_pass}.rs` полностью;
`particles.rs` (первые ~260/905 строк — три класса частиц и RNG, структура параметров);
`document.rs` (первые ~370/1444 строк — `ObjectPlacement`/`EffectPlacement`, ошибки, курсор).

**Порт (прочитано субагентами, инструктированными процитировать конкретные строки):**
`gpu.rs` (5276 строк — три драйвера/fold, render-state таблицы, `wave`-путь, гамма, cull/z-write/
z-bias), `camera.rs` (FOV/проекция), `halo.rs`/`halo_pass.rs` (независимо перепроверено против
`HALO-EFFECTS.md`).

**Не прочитано целиком, по бюджету:** `gpu.rs` (5276 строк) и `document.rs` (1444 строки) —
покрыты выборочно (я лично) + инструктированными субагентами (не 1:1 то же самое, что моё
собственное чтение, но с обязательным цитированием строк/адресов); `particles.rs` — вторая
половина (частицы «дым», update-цикл) не читана лично, но накрыта разведкой
`recon/annotations/kdgame.jsonl` цитатами в самом файле; `particle_pass.rs` — вторая половина
(pipeline construction) не читана, структура первой половины типовая (идентична `halo_pass.rs`).
`dds.rs` (1256 строк, BC1-3 декодер) не читан вовсе — это автономный кодек без «оригинального
поведения» для сверки (оригинал декодирует DDS аппаратно через D3D7), риск INVENTED там низкий,
но формальную корректность декодирования не проверял.

**Разведка (прочитана целиком):** `crates/kdgame/recon/{RECON.md,LEVEL-FORMAT.md,
SHADER-RENDER-STATE.md,SHADER-CORPUS-CENSUS.md,MULTIPASS-AND-SKY.md,LIGHTING-AND-GAMMA.md,
ANIMATION-AND-COLOR.md,ROOFS-AND-FLOORS.md,HALO-EFFECTS.md}`; `oracle/KNOWN_DIVERGENCES.md`
разделы M2.1–M2.7 (строки 1–940) целиком.

**Оригинал (через субагентов + лично):** `~/.cache/kdr-recon/kdgame/classes/ShdRecorder.c` и
соседние ANTLR-классы; `rtti Effect` (37 классов); `rtti Shd` (3 класса); `MeatEffect`/
`ExplosionSmokeEffect`/`ShootSmokeEffect` — только заголовки RTTI, не тела методов (см.
UNRESOLVED).

**Метод:** два фоновых субагента (эффекты/`ShdRecorder`/halo-формулы; `gpu.rs`/`wave.rs`/гамма/
render-state) получили точный эталон фактов из уже прочитанных мной recon-доков и были обязаны
цитировать порт построчно и оригинал по адресу. Их находки перепроверены мной лично там, где это
дёшево (см. F1 — я лично прочитал код, на который ссылается находка, прежде чем включать её сюда).

## Находки

### F1. `zbias` не форсируется в `1` для стадий после первой — `MISSING`, severity `low`

* **Порт:** `crates/kdgame/src/level/gpu.rs:928-935` —
  ```rust
  stages.push(PreparedStage { ..., zbias: input.zbias });
  ...
  // Design doc §2: every stage after the first has ZWRITEENABLE forced off, overriding
  // whatever its own `depthwrite`/blend resolution said.
  for stage in stages.iter_mut().skip(1) {
      stage.depth_write = false;
  }
  ```
  Только `depth_write` форсируется для `stages[1..]`; `zbias` каждой стадии остаётся тем, что
  вернул парсер (`shader.rs:775`, `None`, если директивы `zbias` в этой стадии нет).
* **Оригинал:** `SHADER-RENDER-STATE.md` §8 / `ANIMATION-AND-COLOR.md` Q4 —
  `sub_4B36B0` @ `0x4b36b0`: `v6 = (v3 != 0) ? 1 : this[80]` — z-bias стадии 0 берётся из блоба
  материала, а **для любой стадии с индексом >0 значение безусловно форсируется в `1`**,
  независимо от того, что написано в `.shader`.
* **В чём расхождение:** порт не воспроизводит правило «z-bias стадий после первой = 1»;
  вместо этого стадия >0 без собственной директивы `zbias` получает `wgpu::DepthBiasState::
  default()` (нулевой bias) через `depth_bias_for` (`gpu.rs:2227-2236`).
* **Confidence:** `note` (факт из recon уже был установлен проектом до этого аудита;
  сверку с текущим кодом `gpu.rs:890-935` и `depth_bias_for` я прочитал лично).
* **Практическое значение — почти нулевое сегодня.** Сам порт документирует (и я
  перепроверил): **все 38 шипнутых occurrences `zbias` живут в `Shaders.sys/effects.shader`**,
  который `MULTIPASS-AND-SKY.md` Q4 и `Assets::level_shader_bytes` (`assets.rs:210-213`)
  никогда не резолвят для статического уровня — только `Shaders/<level>.shader`.
  `KNOWN_DIVERGENCES.md`:717 сам фиксирует «zero prepared draws ever carry a zbias» на всём
  32-карточном корпусе. Т.е. это реальный, но сейчас полностью спящий пробел — он оживёт только
  когда порт начнёт грузить `effects.shader` для эффектов выстрелов/взрывов (M7).
* **Что делать:** в `from_multistage_pieces` после цикла, форсирующего `depth_write=false`,
  добавить `stage.zbias = stage.zbias.or(Some(1))` для `stages[1..]` — тот же паттерн, что уже
  применён к `depth_write`.
* **Цена:** S

### F2. Боевые/оружейные визуальные эффекты не реализованы (`MeatEffect` и 30 других `*Effect`-классов) — `MISSING`, severity `medium`, уже задокументировано как граница M2→M7

* **Порт:** `grep -rn "MeatEffect\|ExplosionSmokeEffect\|ShootSmokeEffect\|ExplosionSmokeRing"
  crates/kdgame/src/` — 0 совпадений где бы то ни было. `logic/damage.rs`, `logic/shot.rs` — 0
  упоминаний частиц/эффектов вообще. `effect_table.rs:9-12` прямо документирует: «The remaining
  systems — explosions, weapon VFX, and the inert `light(...)` editor leftovers... are parsed
  and counted so their absence is reported rather than silently invisible, but nothing is built
  from them.»
* **Оригинал:** `rtti Effect` даёт 37 классов; `MeatEffect` (3593 байта кода),
  `ExplosionSmokeEffect : ExplosionEffect` (1842 байта), `ShootSmokeEffect`,
  `ExplosionSmokeRing`, `GrenadeEffect`, плюс `DLightEffect`/`LineDLightEffect`/`FlashEffect`
  (вспышки), `SparkleEffect`/`TracerLineModel`-family, `ShieldEffect`, `ModelDestructEffect` и
  т.д. — все они диспетчеризуются `EffectPlayer`/`ShootManagerDetails::UsualEffectPlayer`,
  привязанным к выстрелам и взрывам.
* **В чём расхождение:** оригинал рисует дым/искры/кровь/трассеры/вспышки при выстреле и
  взрыве; порт — нет. Комбат (`M6`/`M7` из истории проекта) работает логически (урон, паника,
  ИИ), но визуально «немой».
* **Confidence:** `proved-by-data` (grep по всему порту + список классов оригинала из RTTI).
* **Что делать:** это уже сознательно оставлено как граница вехи — `KNOWN_DIVERGENCES.md`
  строка 887: «Runtime effects, dynamic lights, AI/spawners, and mission phases are inactive...
  Destination: M7.» Моя добавка к этому — **конкретный, проверенный список** непортированных
  классов (выше), которого раньше не было зафиксировано построчно; полезно как чек-лист для
  следующей M7-сессии, а не как открытие нового дефекта.
* **Цена:** L (реализация всех 5 запрошенных классов + привязка к weapon/damage-коду —
  отдельная веха, не патч)

### F3. `depthfunc always` и `alphaFunc lt128` не смоделированы — `PARTIAL`, severity `low`, оба уже честно задокументированы

* **Порт:** `shader.rs`'s `depthfunc_equal()` (используется в `render_stage`/`state`) сводит
  всё, что не `equal`, к `depth_equal=false` (⇒ рендерится как `LessEqual`, не как реальный
  `D3DCMP_ALWAYS`); `alpha_test()` (`shader.rs:1004-1019`) распознаёт только `gt0`/`ge128`,
  `lt128` попадает в `_ => (None, true)`.
* **Оригинал:** `ANIMATION-AND-COLOR.md` Q5 подтверждает компилятором `always`→`D3DCMP_ALWAYS=8`
  как отдельное от default значение; §4 того же дока даёт `lt128`→`(LESS=2, ref=128)`.
* **В чём расхождение:** `depthfunc always` — 4 occurrences во всём 3603-материальном корпусе
  (единственный шипнутый случай: `Shaders.sys/tip.shader::TipLayer`), помечено флагом
  `unmodeled.depth_compare` (не тихо путается с default — уже честный трекинг).
  `alphaFunc lt128` — **0 occurrences** в шипнутом корпусе.
* **Confidence:** `proved-by-disasm` (сам проект это уже установил и явно задокументировал в
  `KNOWN_DIVERGENCES.md`:166-190 и в докстрингах `shader.rs`).
* **Что делать:** ничего срочного; `depthfunc always` — тривиально добавить
  `wgpu::CompareFunction::Always`, если понадобится точный вид одного HUD-виджета (`TipLayer`);
  `lt128` не нужен, пока в данных нет ни одного случая.
* **Цена:** S (если делать) / не требуется сейчас

## Проверено и расхождений НЕТ

* **Полнота словаря шейдерных директив.** `SHADER-CORPUS-CENSUS.md` §9 актуален и совпадает с
  `shader.rs`: все директивы, встречающиеся в 45 шипнутых `.shader`-файлах (3603 определения),
  либо читаются (`blendfunc`/`cull`/`alphafunc`/`depthfunc`/`depthwrite`/`surfaceparam`/`map`/
  `clampmap`/`tcgen`/`tcmod scale`), либо явно парсятся-и-не-используются с зафиксированной
  причиной (`nomipmap`/`nopicmip`/`zbias`/`rgbgen`/`alphagen` — последние два фактически уже
  вписаны в рендер через M2.6, комментарий в census устарел на этот счёт, но сам код актуален).
  Директивы из полного ANTLR-словаря (`T_FILLMODE`, `T_ANIMMAP`, `T_DEFORMVERTS`,
  `T_AUTOSPRITE*`, `T_EMBOSS`, `T_STRETCH`, `T_IDENTITY`, `T_LIGHTINGDIFFUSE`, `T_ENVIROMENT`,
  `T_LIGHTSPOT`/`T_SPHERE`, `T_SIN`/`T_SAWTOOTH` вне халф-кейсов) имеют **0 occurrences** в
  шипнутых данных — их отсутствие в порте не MISSING, это честная граница по данным, не по коду.
* **Три драйвера отрисовки стадий.** Оригинал реализует их как три call-пути к общему
  `sub_4B36B0`/`sub_4B4CF0` с одним и тем же multitexture-fold для base+lightmap пары
  (`sub_4B4980`). Порт не воспроизводит этот D3D7-специфичный двухпроходный fold буквально —
  вместо этого `StageList::folds_to_lightmap_pair` (`shader.rs:210-267`) распознаёт ровно ту же
  пару и рендерит её через отдельный, специализированный `lightmap.wgsl`-путь, а прочие
  комбинации — через общий multipass с честным alpha-blend (`BlendFactor::DstColor/SrcColor`
  корректно замаплены на `wgpu::BlendFactor`). Алгебраически оба пути дают `base*light*2`.
  Разница в МЕХАНИЗМЕ (fold ограничен именно `$lightmap`-парой, тогда как в оригинале критерий —
  чисто по blend-факторам и сработал бы для любой совпадающей пары) не создаёт наблюдаемого
  визуального расхождения на реальных 3603 материалах — не INVENTED, а иной, документированный
  путь к тому же результату.
* **Render states.** Таблица блендинга (все 8 D3DBLEND-факторов), alpha-test пороги (`gt0`/
  `ge128`), cull default (`None`), z-write per-stage правило (stage0 = опаково-зависимый default,
  stage>0 форсировано в `false`), z-func default (`LessEqual`, подтверждено компилятором через
  `sub_4B2E00`, не просто D3D7-device-default по аналогии) — всё сверено буква-в-букву и
  совпадает.
* **Гамма.** `core/config.rs::VideoConfig::gamma` (default `0.8`, clamp `[0.5,6.0]`) и
  `present_blit.wgsl`'s гамма-рампа реализуют `pow(x, 1/gamma)` — экспонента `1/gamma`, а не
  `gamma`, подтверждена самим проектом через **сырое дизассемблирование** `sub_4ACDA0`
  (`divss xmm4, dword_6F3640` перед `powf`), не через Hex-Rays. Единственное сознательное
  отличие — отброшен аддитивный `-1/65535` bias (ниже порога квантования 8 бит), задокументировано.
* **Динамическое освещение.** Grep по `SetLight`/`LightEnable`/`PointLight`/`SpotLight`/
  `DynamicLight`/`sun_dir`/`light_dir`/`N·L`-паттернам во всём уровневом рендер-коде и WGSL-шейдерах
  — 0 совпадений. Атрибут `normal` в `GpuVertex` используется исключительно для `tcGen reflection`.
  Оригинал тоже не имеет ни одного `SetLight`-вызова (дважды перепроверено самим проектом) — порт
  ничего не выдумал взамен.
* **`rgbGen`/`alphaGen wave` формулы (`wave.rs`).** `square`/`triangle`/`invsawtooth` совпадают
  буква-в-букву с формулами `sub_4B4340`, включая намеренно несимметричный `triangle` (`+1.5..-0.5`,
  DC-offset `+0.5`) и C-семантику `%` (не `rem_euclid`). Никакой «нормализации» не внесено.
* **`ShdRecorder` (48 методов, 6046 байт) — методологическая, не кодовая находка.** Класс —
  часть ANTLR2 lexer/parser/token-buffer триплета (`ShdLexer`/`ShdRecorder`/`ShdParser`,
  наследники `ANTLRParser`/`ANTLRTokenBuffer`), конструируемого только при загрузке
  `"shaders.sys/error.shader"` — т.е. это парсер `.shader`-файлов, а не отдельная
  графическая/эффектная подсистема. Порт **уже** переимплементировал его поведение
  функционально — `shader.rs` (собственный токенизатор/парсер), верифицированный на всех 45
  шипнутых файлах/3603 материалах. То, что порт не цитирует ни один метод `ShdRecorder` как
  класса — ожидаемо: сверка идёт на уровне поведения парсера (директивы/render-state), а не
  один-в-один класс/метод. Это не MISSING.
* **Halo-эффекты (`HaloEffect`/`SimpleHaloEffect`/`BlinkingHaloEffect`), все 4 проверенных
  пункта:**
  1. `SimpleHaloEffect` (`HaloResponse::Fixed`) корректно отделён от `HaloEffect`
     (`HaloResponse::Distance`) — не слиты в одну эвристику.
  2. Константа `k` = `SIZE_SCALE = 1600.0 / (1.732_050_4 * 420.0) = 2.199_43` — значение с
     дизассемблера, НЕ ошибочное значение Hex-Rays (`3.63783`), с явным комментарием про баг и
     дату исправления (2026-07-31).
  3. Near-branch `HaloResponse::evaluate` буквально не умножает цвет на `near_color_factor`
     (`color_factor: 1.0` в ближней ветке) — воспроизводит код оригинала, а не «исправляет»
     несогласованность.
  4. `BlinkingHaloEffect` осознанно не смоделирован, с явным комментарием, что он ни разу не
     размещён ни на одной из 32 карт — задокументированное решение, не пропуск.
* **`effect_table.rs`/`particles.rs` (halo/particle placement).** Позиционные параметры
  (`Name=` только для чтения человеком), 5 реализованных систем (`FireEffect`/`SmokeEffect`/
  `HeavySmokeEffect`/`FlyEffect` + halo-классы) сверены с `HALO-EFFECTS.md`/данными
  `3DEffects.txt` — колонки, дефолты, división по системам корректны.
* **`basis.rs`/`lightmap.rs`.** Layout (44/20/16-байтные записи), floor-index `+12` (`{1,2}`),
  bottom-up BGR лайтмап, corrupt `gigamarket` size field — всё совпадает с `LEVEL-FORMAT.md`.
* **`winding.rs`.** Per-asset front-face polarity voting (90% majority threshold, идентичный
  порогу самого recon-измерения) корректно реализует решение M2.7 item 1, не изобретает новый
  порог.
* **`skybox.rs`.** Face orientation table и camera-centering совпадают с найденным в
  `sub_413E40`/`sub_4133C0`; известные, задокументированные допущения (depth-state, где именно в
  кадре рисуются грани) честно помечены как реконструкция, а не факт.
* **`mipmap.rs`.** Все три расхождения генератора мипов (truncation not rounding, 2×2 окно с
  дублированием края, chain останавливается на 2×2 не на 1×1) взяты с дизассемблера
  `sub_4F59E0`/`sub_4F5870`/`sub_4BF530` и реализованы точно; собственные unit-тесты проверяют
  каждое поведение отдельно.
* **`camera.rs` FOV.** `VERTICAL_FOV_RADIANS = FRAC_PI_3` (60°) совпадает с `pi/3`,
  обнаруженным внутри halo/particle scale-константы `k`.

## UNRESOLVED

1. **`sub_4B3900` (surface-list driver) — использует ли он тот же multitexture-fold-skip, что и
   `sub_4B4020`/`sub_4B40D0`?** Не установлено ни в recon, ни в этом аудите (сам recon отмечает
   это как открытый вопрос). Не блокирует порт — см. F-раздел выше про эквивалентность fold.
2. **`blendfunc add`/`filter`/`modulate2x` численные раскрытия** остаются неподтверждёнными
   (recon: три независимые попытки, все отрицательные) — уже задокументированное ограничение,
   влияющее на ~47 материалов трассеров/вспышек (`Shaders.sys/effects.shader`), которые всё
   равно не загружаются для статического уровня сегодня (см. F1/F2 — тот же файл).
3. **`MeatEffect`/`ExplosionSmokeRing`/`ShootSmokeEffect` — точные формулы анимации/тайминга**
   не читаны (только заголовки RTTI/список классов) — нужна отдельная recon-сессия перед
   реализацией F2.
4. **`dds.rs` (1256 строк, BC1/BC2/BC3/R5G6B5 декодер)** не проверялся в этом аудите вообще.
   Риск INVENTED низкий (стандартные, спецификацией заданные форматы блочного сжатия, не
   специфика движка), но формальная корректность декодирования (побитовая) не подтверждена.
5. **Документация `ROOFS-AND-FLOORS.md` устарела в одном месте, не код.** Строка ~388 того
   документа утверждает: «the pipeline's cull mode is a single global `None`, not selected per
   material» — это было верно на момент написания (до M2.2/M2.7), но `gpu.rs`'s
   `effective_cull`/`effective_front_face` (`gpu.rs:2327-2358`) сегодня honoring материальный
   `cull` для `Floor::Numbered` (и с M2.7 — для `Floor::Unassigned` по per-asset голосованию).
   Не дефект порта — рекомендую поправить эту строку в recon-доке, чтобы не сбить с толку
   следующего агента, который будет искать причину отсутствия культинга.
6. **`particles.rs` update-цикл для дыма (SmokeSystem) и вторая половина `particle_pass.rs`**
   не читаны лично в этом аудите (инструктированы для субагента 1, но его отчёт фокусировался на
   halo/эффектах боя, не на этом коде подробно) — низкий риск, тот же паттерн что и `FireSystem`/
   `FlySystem`, которые я читал и которые хорошо задокументированы, но не верифицировано напрямую.
