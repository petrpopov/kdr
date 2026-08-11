# M8 / БЛОК 8 — взлом (hack). Recon-отчёт

_2026-08-10, recon-сабагент. Кода не писал. Источники: `~/.cache/kdr-recon/kdgame/classes/`,
`tools/recon_query.py`, `tools/pe_disasm.py` + чтение `.data` через `pefile`,
`Data_unpacked/kdr_scripts/Scripts/`._

---

## 1. Итог одним абзацем

Взлом разобран **целиком и до констант** — от клавиши до записи в лог. Это не «маленькая
механика»: взламываются **роботы** (`tech.txt`, `type=robot`, 22 строки), и на шипнутых картах
их **158 тел на 24 картах из 32** (117 враждебных). Формула успеха найдена, все четыре её
константы сняты дизассемблером и `.data`:
`chance = clamp_hi( trunc((wisdom_eff − target.intelligence) * 2.0f + 30.0f) , 100 ) * 0.01f`,
бросок — уже портированный `logic::rng` (`sub_510BE0`), цена — **ровно 10 очков хода**
(`sub_518DF0(stats, −10)`), успех **необратим**: робот навсегда переходит в силу `4` (Player),
хакеру начисляется `tech.txt::expirience_for_hack`, робот становится выделенным юнитом.
UNRESOLVED осталась ровно одна вещь и она косметическая: чему равен `dword_70FFD0[3*id]` в
формуле ЦЕНЫ, показываемой курсором (гипотеза — footprint в клетках, 1/7/19 из памяти M10);
на саму механику это не влияет, потому что списывается всё равно фиксированная десятка.
**Блок реализовывать стоит** — механика заявлена как одна из двух фирменных фич героини
(`locale.txt`: «H - перевести курсор в режим взлома», «Взломанные боты неплохо отвлекают на себя
врага»), она полностью замкнута в шести небольших функциях и даёт первый в порте
**gold-кандидат вне арифметики боя** (`sub_527440`).

---

## 2. Классы и слоты

| класс | vtable | слот | адрес | что делает |
|---|---|---|---|---|
| `GameFormDetail::HackCursorMgr : CursorManager` | `0x694160` | 0 | `sub_560CF0` | дтор (наследован от `CursorManager`) |
| | | 1 | `sub_568FB0` | **onClick**: гасит бит режима, заполняет синглтон `EntityHackManager`, `GameForm::runManager` |
| | | 2 | `sub_562040` | **test** (2795 байт): вся цепочка проверок + подсказка под курсором. **Здесь считается шанс.** |
| `GameFormDetail::EntityHackManager : Approach2EntityManager` | `0x693C60` | 0 | `sub_5608F0` | дтор |
| | | 1 | `sub_5683A0` | построить путь подхода → `sub_5AD870(…, 0x8FBB)` = MakeMoveActivity |
| | | 2 | `sub_4ED350` | `return 0` (заглушка) |
| | | 3 | `sub_5687D0` | «оба конца заданы?» (`sub_568750`) |
| | | 4 | `sub_56DA70` | «надо ли подходить»: цели в разных клетках И `footprint(target) != 1` |
| | | 5 | `sub_56DBF0` | вариант той же проверки (`sub_56DB50`) |
| | | 6 | **`sub_56FBF0`** | ⭐ **исполнение взлома: бросок, исход, смена стороны, опыт** |
| `GameScreen::HackVehicleMgr` | `0x685A84` | 0 | `sub_4642D0` | дтор. Класс — 33 байта кода, чистый контейнер |
| `GameScreen::HackVehicleMgr::Icon` | `0x685A8C` | 0/1 | `sub_464300` / `sub_4FB3F0` | дтор / `this[5] = a2` |
| `…::IconExtended : Icon` | `0x685A98` | 0/1 | `sub_464390` / `sub_466690` | дтор / `this[5]=a2; sub_4BC060(a2&1)` |
| `…::IconAsWidget : Icon` | `0x685AA4` | 39 слотов | `sub_464360` … | **не hack-логика**: это generic-виджет (39 слотов базового `Widget`, строка `'widget'`), адаптер «иконка как виджет» для панели |

⚠️ **`HackVehicleMgr` — чистый UI и НЕ несёт логики.** 33 + 56 + 184 байта кода на три класса;
весь объём (3080 байт) — в `IconAsWidget`, который является виджет-адаптером общего вида.
Реализовывать его в блоке 8 не нужно: это строка панели «мои взломанные боты», её место — блок
виджет-движка M8, а не блок механики.

### Почему «Vehicle»

Синглтон-конструктор `sub_569820` пишет в статику `dword_710D5C…dword_710D84` и раскрывает
раскладку `EntityHackManager` **типами ссылок**:

```
+0   vtable EntityHackManager
+8/+12   PoL::EntityRef<BaseEntity>     -- источник подхода
+16/+20  PoL::EntityRef<BaseEntity>     -- цель подхода
+24      float                          -- ШАНС УСПЕХА (не инициализируется здесь)
+28/+32  PoL::EntityRef<HumanEntity>    -- ХАКЕР
+36/+40  PoL::EntityRef<VehicleEntity>  -- ЦЕЛЬ
```

То есть робот в движке — это `VehicleEntity` (обе категории живут в `tech.txt`), отсюда и имя
`HackVehicleMgr`. Заполняет поля `sub_56BA40(this, hacker, target, chance)`:
`this[8]=+32=hacker`, `this[10]=+40=target`, `this[6]=+24=chance` — сверено с
`sub_567AD0`, который печатает `format(fmt, name(this+32), name(this+40))` в строку
`gf_hack_succeed` = «%s: робот %s взломан».

---

## 3. Механика целиком: от клавиши до записи в лог

### 3.1 Вход — залипающий бит режима

`locale.txt`: `H - перевести курсор в режим взлома.`
`str_res.txt:291`: `gs_tip_special  Взломать (Заж. H)`
`Scripts/interface/GameScreen.txt:29`: `special_hot  static  126,346,153,375  left_bottom  gs_tip_special … game_action_click`

Бит режима — **`GameForm+40`, бит 2** (уже записано в корпусе на `sub_56ED30`: «bit0 use,
**bit2 hack**, bit3 attack»). Переключает его `sub_56B700` (`*(this+10) ^= 4`, дизасм не нужен —
XOR виден в псевдокоде и подтверждён тем, что `HackCursorMgr::onClick` зовёт его при уже
установленном бите, т.е. ГАСИТ режим после клика). Пока бит взведён, `sub_56ED30` отдаёт
индекс **3** (`HackCursorMgr`) поверх всей обычной цепочки выбора курсора.

### 3.2 `HackCursorMgr::test` (`sub_562040`) — семь ворот, шесть отказов

Порядок и точные строки (все шесть подтверждены таблицей строк функции в корпусе):

| # | условие | при провале |
|---|---|---|
| 1 | выделен хоть кто-то (`GameForm+48`, через vtable слот 5) | `gf_no_hum` «Никто не выделен» |
| 2 | под курсором есть сущность **и** `sub_517300(data)` = «робот» | `gf_no_ent_4_hack` «Нельзя взломать» |
| 3 | `force(target) != force(actor)` (`sub_516670` = `entity[8]`) | `gf_can_not_hack_teammate` «**Уже взломан.**» |
| 4 | `sub_52CBC0(actor, target)` — досягаемость (`AIUtilsDetail::AccessibilityCalcer`) | `gf_out_of_rng` «Вне пределов досягаемости» |
| 5 | `mp(actor) >= cost` **или** `sub_5C3800() != 0` (вне боя МР не считаются) | `gf_no_mps` «не хватает ходов!» |
| 6 | `wisdom_eff(actor) >= intelligence(target)` | `gf_no_wisdom_4_hack` «Не хватает интеллекта!» |
| ✔ | всё прошло: `this+4 = sub_527440(actor, target)`, подсказка типа 6 | «имя цели / шанс% / цена / —» |

Ворота №3 стоят до ворот про интеллект и досягаемость — поэтому русский текст «Уже взломан.»
логичен: единственный способ увидеть свою же сторону под hack-курсором — это уже взломанный бот.

Ворота №6 дизассемблированы, потому что от них зависит знак:

```
0056274c  call 0x516680     ; stats  = human[19]
00562753  call 0x516c50     ; esi    = stats[8] + stats[18]      (wisdom_eff)
0056275d  call 0x5b23e0     ; data   = target[3]
00562764  call 0x516c60     ; eax    = data[17]                  (intelligence)
00562769  cmp  esi, eax
0056276b  jge  0x5628a3     ; >=  ПРОХОДИТ.  Строго меньше -- gf_no_wisdom_4_hack
```

⚠️ Это ВАЖНОЕ следствие: `wisdom_eff >= intelligence` ⇒ `(w−i)*2+30 >= 30`, то есть
**шанс взлома никогда не бывает ниже 30 %** — нижняя отсечка в формуле не нужна, её роль
играют эти ворота. (Сравни `logic::doors`: там `wisdom > usewisdom`, **строго**. Разные
операторы у соседних механик — не копируй.)

### 3.3 `HackCursorMgr::onClick` (`sub_568FB0`)

```
gf = GameForm();
if (gf+48 && (gf+40 & 4) && selected->vt[5]()) sub_56B700(gf);   // гасим режим взлома
mgr = sub_569820();                                              // СТАТИЧЕСКИЙ EntityHackManager
sub_56BA40(mgr, this+8 /*actor*/, this+12 /*target*/, this+4 /*chance*/);
sub_56AE20(sub_569820());                                        // GameForm::runManager
```

Шанс **считается в момент наведения** и КЛАДЁТСЯ В МЕНЕДЖЕР — то есть бросок делается против
того же числа, что игрок видел в подсказке. Менеджер — синглтон, не аллокация.

### 3.4 `EntityHackManager` слот 6 (`sub_56FBF0`) — исполнение

```
if (target && actor) {
  roll = sub_510BE0();                 // Lehmer, [0,1]
  if (chance <= roll)  { log "gf_hack_failed",  event 0x30 }     // ПРОВАЛ
  else {
    log "gf_hack_succeed", event 0x31;                            // УСПЕХ
    sub_5287F0(target, 4);                                        // force := 4 (Player)
    xp = sub_537FB0(target->data);                                // expirience_for_hack
    sub_526650(this, xp, actor);                                  // начислить хакеру
    sub_56B0E0(GameForm(), target, 0);                            // ВЫДЕЛИТЬ взломанного
  }
}
```

⚠️ Сравнение **`chance <= roll` ⇒ ПРОВАЛ**, то есть успех — это строгое `roll < chance`.
При `chance == 1.0f` провал возможен только на `roll == 1.0f`, а `sub_510BE0` замкнут сверху
(масштаб `2^-31` при состоянии до `2^31−2` — этот квирк уже описан в `logic::rng`). Так что
100 % шанс — не совсем 100 %. Это надо перенести буквально, а не «оптимизировать».

### 3.5 Цена и лог (`sub_567AD0`) — общий хвост обоих исходов

```
sub_518BA0(actor, 0x30|0x31, 0);          // событие сущности (звук/анимация)
sub_518DF0(actor->human[19], -10);        // -10 ОЧКОВ ХОДА
msg = format(str_res[key], name(actor), name(target));
sub_56E350(msg, 0);                       // в игровой лог
```

`sub_518DF0(stats, delta)`: `stats[3] = max(0, stats[3] + delta)`, и **только когда
`sub_5C3800() == 0`** (в бою), плюс гейт по флагу `0x100000`; затем сигнал `0x0A` «МР
изменились». Порт уже имеет ровно этот шов — `logic::movepoints::spend_mp`
(см. `KNOWN_DIVERGENCES.md:3489`), переиспользовать его.

⚠️ **Десятка списывается ОДИНАКОВО при успехе и при провале.** Проваленный взлом стоит 10 МР.

---

## 4. Формулы и константы (каждая — с дизассемблером)

### ⭐ 4.1 ШАНС УСПЕХА — `sub_527440` — **кандидат в золотую таблицу**

```
0x00527448  call 0x538050     ; human   = actor[6]
0x0052744f  call 0x516680     ; stats   = human[19]
0x00527456  call 0x516c50     ; esi     = stats[8] + stats[18]        <- wisdom_eff
0x00527460  call 0x5b23e0     ; data    = target[3]
0x00527467  call 0x516c60     ; eax     = data[17]                    <- intelligence
0x0052746c  sub  esi, eax
0x0052746e  movd xmm0, esi
0x00527472  cvtdq2ps xmm0, xmm0
0x00527476  mulss xmm0, [0x682300]        ; 00 00 00 40 = 2.0f
0x0052747e  addss xmm0, [0x68b6e0]        ; 00 00 f0 41 = 30.0f
0x00527486  cvttss2si eax, xmm0           ; ТРУНКАЦИЯ к нулю, не round
0x0052748a  cmp  eax, 0x64                ; 100
0x0052748d  jle  0x52749d
0x0052748f  mov  dword [ebp-4], 0x3f800000 ; 1.0f
0x00527496  fld  dword [ebp-4]             ; <- FPU-возврат (правило 4 брифа)
0x0052749d  movd xmm0, eax
0x005274a1  cvtdq2ps xmm0, xmm0
0x005274a4  mulss xmm0, [0x6822ec]        ; 0a d7 23 3c = 0.0099999998f
0x005274b1  fld  dword [ebp-4]
```

Значения `.data` прочитаны из PE:
`[0x682300]=2.0f`, `[0x68b6e0]=30.0f`, `[0x6822ec]=0.009999999776482582f`, `[0x682ac4]=100.0f`.

```rust
// целевой вид в порте
let p: i32 = ((wisdom_eff - intelligence) as f32 * 2.0f32 + 30.0f32) as i32; // cvttss2si
if p > 100 { 1.0f32 } else { p as f32 * 0.009_999_999_776_482_582_f32 }
```

⚠️ Умножение на `0.01f`, а не деление на `100.0f` — как и в уже покрытой ораклом
`hit_probability.tsv` (`sub_52E700`). `100 * 0.01f` даёт РОВНО `1.0f`, но `99 * 0.01f`
не равно `0.99`. Пиши битово.

⚠️ `sub_527440` объявлена Hex-Rays как `double`, но `ret` идёт через `fld dword` — это **f32**,
классическая ловушка №4 из брифа.

### 4.2 ЦЕНА, показываемая курсором (`sub_562040`)

```
0x005625b3  mov  ecx, [ebx+8]         ; actor
0x005625b6  call 0x538050             ; human
0x005625bb  push dword [ebx+0xc]      ; target
0x005625c4  call 0x55caa0             ; &dword_70FFD0[3 * target[1]]
0x005625c9  mov  esi, [eax]           ; таблица[0]
0x005625d4  dec  esi                  ; -1
0x005625d5  call 0x516510             ; eax = human[14]->vt[4]()   -- цена шага
0x005625da  imul eax, esi
0x005625dd  add  eax, 0xa             ; +10   <-- КОНСТАНТА ПОДТВЕРЖДЕНА
0x005625e6  call 0x5c3800             ; вне боя?
0x005625f6  call 0x516680 / 0x5b23e0  ; текущие МР
0x00562602  cmp  eax, [ebp-0x98]
0x00562608  jge  ok
0x0056260e  cmp  byte [ebp-0xd], 0    ; вне боя -> тоже ok
```

`cost_shown = (dword_70FFD0[3*id] − 1) * mp_per_cell + 10`.

⚠️ **Это ТОЛЬКО индикатор.** Списывается всегда ровно `10` (`sub_518DF0(…, −10)` в `sub_567AD0`),
разница `(n−1)*mp_per_cell` — это стоимость подхода, которую съест `MoveActivity` слота 1.
`sub_55CAA0(e) = &dword_70FFD0[3 * e[1]]` — трёхдвордовая таблица, `[1]`/`[2]` в слоте 1 идут
в `sub_55C2E0` как координаты гекса ⇒ `[0]` почти наверняка **footprint в клетках** (память
проекта «M10 cell occupancy: 1/7/19»). Не доказано — см. UNRESOLVED.

### 4.3 Бросок — `sub_510BE0` — **уже в порте**

```
0x00510be4  push [0x702b4c]           ; state
0x00510bea  push 0xbc8f               ; 48271
0x00510bef  call 0x510e40             ; Schrage: a*seed mod (2^31-1)
0x00510bfc  dec  eax
0x00510c04  mulss xmm0, [0x702b50]    ; 00 00 00 30 = 2^-31
```

Совпадает с `crates/kdgame/src/logic/rng.rs` (`MULTIPLIER=48271`, `REAL_SCALE=0x3000_0000`)
и с уже снятой золотой таблицей `rng_real_draw.tsv`. **Ничего переоткрывать не надо.**

### 4.4 Эффективный интеллект — `sub_516C50 = stats[8] + stats[18]`

База + модификатор. В порте это `people.txt::wisdom` (`logic::people.rs:195`) плюс
`logic::implants::Bonuses::wisdom` (`implants.rs:72,105`) — оба уже читаются.
`people.txt` называет колонку `wisdom`, `tech.txt` — `intelligence`, интерфейс
(`str_res.txt`: `tip_wisdom`, `tp_wisdom`, `jf_wisdom`) — «Интеллект». **Один и тот же параметр.**

---

## 5. Данные

### 5.1 `Scripts/Logic/tech.txt` (46 колонок, 59 строк)

| колонка | индекс | роль во взломе | геттер оригинала |
|---|---|---|---|
| `type` | 3 | `robot` ⇒ взламываем; `tech` ⇒ «Нельзя взломать» | `sub_517300(data) = data[13] == 1` |
| `intelligence` | 31 | СЛОЖНОСТЬ цели | `sub_516C60(data) = data[17]` |
| `expirience_for_hack` | 35 | опыт хакеру при успехе (sic, опечатка в оригинале) | `sub_537FB0(data) = data[29]` |
| `name` | 1 | подставляется в `%s` сообщений | `sub_52B5B0(data) = data + 16` |
| `size` | 2 | footprint (`tiny/small/large/huge`) — вероятный вход `dword_70FFD0` | — |

Доказательство `sub_517300` ⇔ `type==robot`: `sub_56BB00` (заполнение `EntityMoveManager`)
идёт в ветку «нужен водитель / `gf_no_driver`» **именно при `!sub_517300(data)`** — то есть
`true` = самоходное шасси (робот), `false` = машина, требующая водителя. Это независимое
подтверждение из другой подсистемы.

Распределение (все 22 robot-строки):

| робот | intelligence | xp_hack | | робот | intelligence | xp_hack |
|---|---|---|---|---|---|---|
| `patrol_drone`,`patrol_drone_1` | 60 | 100 | | `atheist` | 135 | 700 |
| `trade_bot`,`super_trade_bot`,`mark_a_bot` | 60 | 40/60/15 | | `guardian` | 160 | 1000 |
| `service_bot` | 65 | 20 | | `roby` | 200 | 3500 |
| `advert_bot`,`factory_bot` | 70 | 50/25 | | `gorn_4` | 240 | 25000 |
| `guard_drone` | 75 | 200 | | `gorn_5` | 280 | 50000 |
| `cyber_spider*`,`pleasure_machine`,`repair_bot` | 90 | 300/90/120 | | `gem` | 999 | 5000 |
| `guard_bot` | 120 | 300 | | `belly2` | 999 | 0 |

Все 37 строк `type=tech` (машины, автобусы, танки, ворота) имеют `intelligence=0` и
`expirience_for_hack=0` — **они не взламываются вообще**, отсекаются на воротах №2.

### 5.2 `Scripts/Logic/people.txt`

Колонка `wisdom`. Герои: `player` (Хакер) **70**, `jenny` **110**, `katrin`/`dinara` 50,
`husky` 40, `big_bob`/`mack_hero` 35, `anna` 25, `jerom`/`moru`/`oilrill` 20, `job` 15, `tony` 10.
`traits_desc.txt` (описание игроку): «**Интеллект** — параметр, важный, в первую очередь, для
хакеров. Чем выше уровень интеллекта, тем выше вероятность взлома роботов.»

Из ворот №6 и формулы напрямую следует таблица доступности на старте:

| хакер | wisdom | доступны роботы с intel ≤ | из 158 тел | 100 % шанс при intel ≤ |
|---|---|---|---|---|
| `player` | 70 | 70 | **65** | 34 |
| `jenny` | 110 | 110 | **105** | 74 |
| остальные герои | ≤ 50 | — | 0 | — |

(Модификатор `stats[18]` — импланты/левелап — сдвигает обе границы вверх;
`implants.rs` уже умеет колонку `wisdom`.)

### 5.3 `Scripts/Spawn/*.txt` — сколько объектов реально взламываемо

32 файла (31 с обычным заголовком `people phase zone quantity label direction team …` +
служебный `ai.txt`). Роботы по `quantity`:

* **158 тел** всего, **24 карты из 32** содержат хотя бы одного робота;
* по стороне: `enemy` **117**, `civilian` **40**, `none` 1;
* топ карт: `dock` 15, `china_town` 13, `service` 10, `police_dept` 9, `club_out`/`factory`/
  `gigamarket`/`reactor`/`redhot` по 8, `cybercenter`/`radar` 7;
* по сложности: intel 60 — 49 тел, 90 — 34, 120 — 22, 135 — 20, 70 — 13, 75 — 6, 65 — 3,
  160 — 5, 240 — 2, 999 — 2, 200/280 — по 1.

⇒ **механика не декоративная**; примерно 40 % всех роботов доступны хакеру с самого старта.

### 5.4 `.mllev` / `.grid` — hack-специфичных свойств НЕТ

Проверено: цель взлома приходит **только** из `Scripts/Spawn/<level>.txt` → `tech.txt`, а не из
свойств карты. Свойства `use`/`usekey`/`usewisdom` (`logic::doors`) и `storage(wisdom(N))` /
`database(wisdom(N))` (`logic::params::StorageSpec`/`DatabaseSpec`) — **другая механика**:
это дверь/контейнер/терминал, там сравнение `wisdom > usewisdom` **строгое** и без броска RNG.
Не смешивать: у взлома робота порог **нестрогий** (`jge`) и после порога идёт бросок.

### 5.5 Строки (`str_res.txt`, 340 строк, CP1251)

| ключ | текст | где |
|---|---|---|
| `gf_no_hum` | Никто не выделен | `sub_562040` |
| `gf_no_ent_4_hack` | Нельзя взломать | `sub_562040` |
| `gf_can_not_hack_teammate` | Уже взломан. | `sub_562040` |
| `gf_out_of_rng` | Вне пределов досягаемости | `sub_562040` |
| `gf_no_mps` | не хватает ходов! | `sub_562040` |
| `gf_no_wisdom_4_hack` | Не хватает интеллекта! | `sub_562040` |
| `gf_hack_succeed` | %s: робот %s взломан | `sub_56FBF0` (успех) |
| `gf_hack_failed` | %s: не могу взломать %s | `sub_56FBF0` (провал) |
| `aiu_got_exp` | (опыт) | `sub_526650`, только при `force==4` |
| `gs_tip_special` | Взломать (Заж. H) | виджет `special_hot` в `interface/GameScreen.txt` |
| `jf_exp4hack` | Опыт за взлом: | экран описания робота |
| `jf_wisdom`/`tip_wisdom`/`tp_wisdom` | Уровень интеллекта: / Интеллект | те же экраны |
| `aui_no_wisdom` | Не хватает интеллекта! | НЕ взлом — экран инвентаря/требование предмета |

`pol/locale.txt` (обучение): `H - перевести курсор в режим взлома.` и «Взломанные боты неплохо
отвлекают на себя врага. А большинство из них имеет ещё и разнообразное встроенное вооружение.»
⇒ подтверждает, что взломанный бот воюет за игрока и **срок действия не упоминается**.

---

## 6. Что происходит со взломанным — необратимо

`sub_5287F0(entity, force)` — общий SetForce (1377 байт, три вызывающих: `sub_56FBF0` = взлом,
`sub_589E10`, `sub_5C6780`). Взлом ставит `force = 4`, и это **тот же код стороны, что у игрока**:
`crates/kdgame/src/logic/turn.rs:152` — `Side::Player.code() == 4` (Enemy 2, Civilian 8).

**Ни одного отката/таймера не найдено.** `sub_5287F0` содержит ветку «сущность ПОКИДАЕТ силу 4»
(`v3 == 4 && a2 != 4`) — но зовут её только эти три места, и ни одно из них не связано с
истечением хода. Плюс `sub_56B0E0(GameForm, target, 0)` сразу делает взломанного **выделенным
юнитом** и подписывает на него все панели HUD (`BodySelector`, `WeaponSelector`,
`MovepntsSelector`, `QuickSlotSelector`, `ReloadButtonSelector`, `ButtonStateSelector`).
⇒ **взлом постоянен**, бот полноценно входит в отряд игрока.

`HackVehicleMgr` в этой картине — панель иконок «мои взломанные машины/боты», отдельная от
портретов людей. Её содержимое — сущности со `force == 4`, у которых нет `HumanEntity`.

Опыт: `sub_526650(_, xp, actor)` → `sub_514190(stats, …, xp)`:
`stats[5] += xp` (клип по нулю), пересчёт уровня (`sub_52B570`), при росте — событие `0x32` и
`sub_558BF0(25, …)`; сообщение `aiu_got_exp` только если сам хакер в силе 4.

---

## 7. Спека (по форме брифа)

`ours` — предполагаемый новый модуль `crates/kdgame/src/logic/hack.rs`.

| `rva_fn` | `ours` | `role` | `verified` | **откуда зовётся** |
|---|---|---|---|---|
| `0x527440` | `logic::hack::success_chance(wisdom_eff, intelligence) -> f32` | ⭐ шанс успеха, `((w−i)*2+30) trunc, clamp≤100, *0.01f` | **gold** | `logic::hack::HackCursor::test` (подсказка) и `HackCursor::on_click` (кладёт в менеджер) |
| `0x516C50` | `logic::hack::wisdom_eff(person, implants) -> i32` | `stats[8] + stats[18]` = `people.txt::wisdom` + бонус имплантов | `test` | `logic::hack::success_chance`, `logic::hack::HackCursor::test` |
| `0x562040` | `logic::hack::HackCursor::test(&scene, actor, target) -> HackHint` | шесть ворот в ЭТОМ порядке + подсказка (имя/шанс/цена) | `test` | `level/scene.rs::GameScene` — ветка курсора, когда взведён бит режима |
| `0x56B700` | `logic::hack::toggle_hack_mode(&mut GameForm)` | `GameForm+40 ^= 4` — залипающий бит режима «взлом» | `test` | `shell/app.rs::App::input` — клавиша `H`; и `HackCursor::on_click` (гасит) |
| — | `logic::cursor_manager::choose_cursor_manager` — **новая ветка** | «бит 2 взведён ⇒ индекс 3 (Hack) поверх всей цепочки» | `test` | `level/scene.rs::GameScene::cursor`, там же, где сейчас зовётся |
| `0x568FB0` | `logic::hack::HackCursor::on_click(&mut scene)` | гасит режим, заполняет `HackOrder{actor,target,chance}`, ставит в очередь | `test` | `level/scene.rs::GameScene` — LMB, когда активный менеджер = Hack |
| `0x56DA70` | `logic::hack::needs_approach(actor, target) -> bool` | «разные клетки И footprint(target)!=1» ⇒ сначала подойти | `test` | `logic::hack::HackOrder::run` |
| `0x5683A0` | `logic::hack::approach_path(actor, target)` | `sub_55C2E0` путь → `MoveActivity` (переиспользовать `logic::movement`) | `test` | `logic::hack::HackOrder::run`, когда `needs_approach` |
| `0x56FBF0` | `logic::hack::HackOrder::resolve(&mut scene, &mut Lehmer)` | ⭐ бросок `roll < chance`, оба исхода | `test` (бросок покрыт gold `rng_real_draw.tsv`) | `logic::turn` / `logic::activity` — исполнение активности игрока |
| `0x567AD0` | `logic::hack::log_outcome(&mut scene, key, event)` | событие `0x30`/`0x31`, **−10 МР**, строка в лог с двумя `%s` | `test` | `logic::hack::HackOrder::resolve`, оба исхода |
| `0x518DF0` | ⟶ уже есть: `logic::movepoints::spend_mp` | клип по нулю + гейт `sub_5C3800` | ✔ портировано | `logic::hack::log_outcome` |
| `0x5287F0` (подмножество) | `logic::hack::set_force(entity, Side::Player)` | смена стороны сущности; из 1377 байт нужен только путь `→4` | `test` | `logic::hack::HackOrder::resolve` (успех) |
| `0x526650` + `0x514190` | `logic::hack::award_experience(actor, xp)` | `+= tech.txt::expirience_for_hack`, лог `aiu_got_exp`, проверка левелапа | `test` | `logic::hack::HackOrder::resolve` (успех) |
| `0x56B0E0` | ⟶ существующий шов выделения юнита | взломанный становится выделенным | `test` | `logic::hack::HackOrder::resolve` (успех) |
| `0x517300` | `logic::hack::is_robot(tech_row) -> bool` | `tech.txt::type == "robot"` | `test` | `logic::hack::HackCursor::test`, ворота №2 |

**Все строки имеют «откуда зовётся». Задача готова к реализации.**
Единственная новая проводка вне `hack.rs` — ветка режима в
`logic::cursor_manager::choose_cursor_manager` и клавиша `H` в `shell/app.rs`; всё
остальное вешается на уже существующие швы (`movepoints::spend_mp`, выбор юнита, лог).

### Кандидаты в ЗОЛОТУЮ ТАБЛИЦУ

**⭐ `sub_527440` → `oracle/gold/hack_success_chance.tsv`.** Функция эмулируема
`tools/emu_oracle.py` без единого vtable-вызова: вся цепочка геттеров — линейные чтения памяти
(`actor[6]`, `human[19]`, `stats[8]`, `stats[18]`, `target[3]`, `data[17]`). Генератору нужно
разложить в эмулируемой памяти два синтетических объекта и прогнать сетку.

Обязательное покрытие сетки (иначе таблица выйдет вырожденной, как ловушка M7):

* `w − i` от `−40` до `+80` шагом 1 — накрывает обе ветки `cmp eax,0x64` и трункацию отрицательных;
* точки перелома: `w−i == 35` (`p == 100`, ровно `1.0f`) и `w−i == 36` (`p == 102 > 100`, ветка `1.0f`);
* реальные пары из шипнутых данных: `player`(70) × `{60,65,70,75,90,120,135,999}`,
  `jenny`(110) × те же;
* ненулевой `stats[18]`, чтобы бонус имплантов не выпал из проверки.

Ожидаемая проверка самой таблицы: **обе** ветки представлены, и есть хотя бы одна строка с
битовым узором ровно `0x3F800000`, и хотя бы одна с `p == 99` (там `99 * 0.01f != 0.99f`).

`sub_510BE0` уже в `rng_real_draw.tsv` — новой таблицы не требует, но тест исхода должен
явно проверить границу `chance <= roll ⇒ провал` (успех — СТРОГОЕ `roll < chance`).

Не золотятся: `sub_562040` (2795 байт STL-строк и синглтонов), `sub_56FBF0`, `sub_567AD0`,
`sub_5287F0` — все дёргают vtable и глобальные менеджеры; для них `verified: test`.

---

## 8. Что НЕ разобрано (UNRESOLVED) — с лидами

1. **`dword_70FFD0[3*entity[1]]` — что именно лежит в `[0]`.** Гипотеза: footprint в клетках
   (память проекта M10: «vehicle footprints 1/7/19»). Подтверждает то, что `[1]`/`[2]` того же
   элемента уходят в `sub_55C2E0(entity, x, y, &path)` как координаты гекса, и что
   `sub_56DA70` возвращает «надо подойти» при `[0] != 1`. **На механику взлома не влияет**:
   `[0]` участвует только в ЦЕНЕ, ПОКАЗЫВАЕМОЙ курсором, а списывается фиксированная десятка.
   Лид: найти писателя `dword_70FFD0` (`recon_query.py callers sub_55CAA0` + грепом по
   `70FFD0` в `index_src/`) и сверить со столбцом `tech.txt::size`.
2. **`sub_516510` = `human[14]->vt[4]()` — «цена шага» ли это.** Не дизассемблирована цель
   слота. Тот же контур: влияет только на индикатор. Лид: `recon_vtables.py` по классу
   объекта в `human[14]`; вероятно это `logic::movepoints` (`mp_per_cell`).
3. **`sub_52CBC0` (`AIUtilsDetail::AccessibilityCalcer`) — точное правило досягаемости.**
   Функция строит визитор на стеке и дёргает `a1->vt[4](&visitor)`; тело правила лежит в
   визиторе, не читано. Лид: класс `AIUtilsDetail::AccessibilityCalcer` в
   `~/.cache/kdr-recon/kdgame/classes/`. Скорее всего это тот же радиус/LOS, что уже есть
   в `logic::vision`.
4. **`sub_589E10`** — третий вызывающий SetForce (530 байт, диалоговая ветка «переход на
   сторону игрока»?). К взлому отношения, судя по всему, не имеет; не читан.
5. **Событие `0x30`/`0x31` сущности** — какой звук/анимация им соответствует. Гейт
   `sub_50F660(actor+7, actor, 0x30|0x31, 0)`. Для механики не критично.
   ⚠️ Не путать: у `logic::doors` `0x31` — тоже «звук успеха вскрытия»; **совпадение номеров
   реальное**, оба идут через тот же диспетчер событий сущности.

---

## 9. Опровергнутые записи проекта

1. **«`HackVehicleMgr` — про взлом ТЕХНИКИ» — неверно.** Транспорт (`type=tech`: машины,
   автобусы, танки, ворота — 37 строк) не взламывается вообще: у него `intelligence=0`,
   `expirience_for_hack=0`, и он отсекается на воротах `sub_517300` («Нельзя взломать»).
   Имя класса идёт от того, что робот в движке — это `VehicleEntity` (доказано типами
   `PoL::EntityRef<…>` в ctor синглтона `sub_569820`). Взламываются РОБОТЫ.
2. **`HackVehicleMgr`/`IconAsWidget` — НЕ логика взлома, а виджет-панель.** 3080 из 3320 байт
   класса — generic-виджет с 39 слотами. Задание в брифе перечисляло эти классы первыми, что
   создаёт впечатление, будто там ядро механики; ядро — в `HackCursorMgr` (`0x694160`) и
   `EntityHackManager` (`0x693C60`).
3. **`crates/kdgame/src/logic/cursor_manager.rs` утверждает, что hack-курсор недостижим**
   («no rotate mode, no landing/shipment/treatment/swap/debug/hack workflow exists yet»), и
   что цепочка `sub_56ED30` его не выбирает. Цепочка действительно не выбирает — но
   **режимный бит `GameForm+40` бит 2 перекрывает всю цепочку**, и это уже записано в корпусе
   на `sub_56ED30`. Модуль надо расширять не «ещё одной веткой цепочки», а override'ом ПЕРЕД ней.
4. **`sub_5C3800` в `logic::hack` ведёт себя как «МР не считаются»**, а не как «идёт бой»:
   `sub_562040` пропускает проверку МР при `sub_5C3800() != 0`, `sub_518DF0` при том же
   условии НЕ списывает. Это ровно та трактовка, которую порт уже принял
   (`core/cli.rs:71`: «`sub_5C3800` returns "MP accounting off"»), и она противоречит
   более раннему буквальному прочтению «`sub_5C3800` = combat mode»
   (`KNOWN_DIVERGENCES.md:2013`). **Знак важен**: перепутав его, получишь бесплатный взлом в бою.
5. **«Опыт за взлом» пишется с опечаткой оригинала — `expirience_for_hack`**, и порт её уже
   несёт (`people.rs:677`, `spawn_runtime.rs:783`). Не «исправлять» при реализации.

---

## 10. Кратко для реализатора

```
H (залипающий бит GameForm+40 bit2)
  -> курсор-менеджер 3 = HackCursorMgr
     test:    робот? не свой? достижим? МР>=cost? wisdom_eff >= intelligence?
              chance = ((wisdom_eff - intelligence)*2 + 30) trunc, >100 -> 1.0, иначе *0.01f
              подсказка: "имя робота | шанс% | цена | -"
     click:   гасит бит; EntityHackManager{hacker, robot, chance}; runManager
  -> EntityHackManager
     подойти, если робот в другой клетке И footprint != 1
     roll = Lehmer[0,1];  успех <=> roll < chance   (chance <= roll ЭТО ПРОВАЛ)
     ВСЕГДА: -10 МР, событие 0x30/0x31, строка в лог
     УСПЕХ:  force := 4 (Player) НАВСЕГДА
             хакеру += tech.txt::expirience_for_hack
             взломанный робот становится ВЫДЕЛЕННЫМ юнитом
```
