# M8 / БЛОК 9 — `HiddenMovementScreen` + инвентарь остальных экранов

Recon-отчёт. Кода не писал. Всё, что помечено «дизасм», проверено `tools/pe_disasm.py`.

---

## 1. Итог одним абзацем

**Экран скрытого хода разобран целиком и готов к реализации.** Это `Dialog` из двух виджетов
(`background` — набор из 13 полноэкранных .tga, `progress` — полоска внизу), который во время
чужого хода **закрывает картинку мира**: слот рендера сначала чистит устройство в чёрный
(`Clear(color=0, z=1.0)`), потом рисует фон и полосу. Он показывается на **старте хода
компьютерной стороны** (`ComputerPlayer`/`EnemyPlayer`/`CivilianPlayer` → `FormMgr::enter_hm`),
полоса двигается **той же стороной** по мере обработки её юнитов, и снимается, когда ход
возвращается игроку (`FormMgr::enter_game`) или когда включается паника
(`FormMgr::enter_panic`). Порт (`crates/kdgame/src/logic/hidden_movement.rs`, M7) содержит
**только маску камеры и матчер** — ни экрана, ни форм-автомата, ни полосы, ни звука в нём нет.
Заодно найден **весь автомат внутриигровых экранов** (`sub_4816D0`, 11 состояний) — это вход
для всей вехи M8, а не только для блока 9. Найдены **две шипнутые аномалии**: неинициализированный
байт, по которому `HMForm` раз в 3 секунды пере-утверждает видимость занавеса, и рассинхрон
между 13 картинками фона и делением набора пополам. UNRESOLVED осталась ровно одна вещь —
соответствие десяти галочек `Camera.txt` десяти битам маски M7 (нужен `sub_50DC20`).

---

## 2. Часть 1 — `HiddenMovementScreen`

### 2.1. Чего именно не хватает порту

`crates/kdgame/src/logic/hidden_movement.rs` (403 строки, M7) — это `CameraMask` + `matches()` +
`shows()`, то есть **решение «показывать ли данное тело»**. В его собственном doc-комментарии
честно написано: *«This module reproduces the MASK and the MATCHER. It drives no camera»*.
Для показа экрана не хватает **всего остального**:

| нужно | есть в порте? |
|---|---|
| сам экран (фон + полоса) | нет |
| форм-автомат `HMForm` / `GameForm` / `PanicForm` | нет |
| точка входа «начался ход стороны N» → показать занавес | нет |
| движение полосы по прогрессу хода | нет |
| глушение групп звука на время занавеса | нет |
| выбор картинки фона по стороне | нет |
| конфигуратор маски `sub_50DC20` | нет (M7 явно оставил) |

Маска и экран — **два независимых механизма**: маска решает, на что навести камеру внутри
хода, экран решает, видно ли вообще картинку. Они встречаются только в том, что оба живут
внутри чужого хода.

### 2.2. Классы и слоты

| класс | vtable | что | код |
|---|---|---|---|
| `HiddenMovementScreen` | `0x687484`, 43 слота | `: public Dialog`, 3 override | 3730 б |
| `HMForm` | `0x692B50`, 5 слотов | `: public BaseForm`, 4 override, объект **16 байт** | 507 б |
| `Dialog` | `0x684F54`, 43 слота | база всех экранов | 3826 б |
| `BaseForm` | `0x692B18`, 5 слотов | 4 из 5 — `_purecall` | 40 б |

`HiddenMovementScreen` — три собственных слота, остальные 40 унаследованы от `Dialog`:

| слот | адрес | что делает |
|---|---|---|
| 0 | `0x474A90` | dtor (`OVERRIDE of Dialog::sub_45CA50`) |
| 13 | `0x4898A0` → `0x4BB260` | thunk; `Dialog`-овый «сбросить/переинициализировать детей» |
| **15** | **`0x474CC0`** | **рендер** (`OVERRIDE of Dialog::sub_4BB4A0`) |

Не-виртуальные члены (все в `seg_00470000`, все зовутся из форм-слоя):

| адрес | что |
|---|---|
| `0x473E10` | конструктор; единственный вызывающий — фабрика экранов `sub_461C70` |
| `0x474D10` | `pick_backdrop(side)` — случайная картинка фона из нужной половины набора |
| `0x475000` | `set_progress(float)` — ширина полосы |
| `0x482490` | акцессор синглтона: `Screens → "GameScreen" → "HiddenMovementScreen"` |

Слоты `BaseForm` (выведены из насоса `sub_54F6E0`, дизасм не требовался — чистая логика вызовов):
**0** dtor, **1** `on_enter()`, **2** `tick(out)` (у ожидающей формы используется как предикат
готовности), **3** пусто, **4** `on_event(payload*)`.

`HMForm`: слот 1 = `0x5502B0`, слот 2 = `0x54F740`, слот 3 = `nullsub_2`, слот 4 = `0x54FAE0`.

### 2.3. Данные

`Scripts/interface/HiddenMovementScreen.txt` — **27 колонок**, 2 виджета. Заголовок листа
(вторая строка, пустое `name`) — `region = 0,0,640,480`.

| виджет | тип | region | `static_states` | картинки |
|---|---|---|---|---|
| `background` | `static` | `0,0,640,480`, `link=center` | `12` | **13 штук** в `static_image0..12` |
| `progress` | `static` | `172,437,625,452` | `1` | `pictures/interface/HiddenMovement/progress.tga` |

Список `static_image0..12` по порядку:
`back_c, back_c0, back_c1, back_c2, back_e, back_e0, back_e1, back_e2, back_e, back_e0, back_e1, back_e2, back_e0`.

На диске (`Data_unpacked/kdr_pictures/pictures/interface/HiddenMovement/`) лежит
**восемь** уникальных файлов по 900 K (`back_c`, `back_c0..2`, `back_e`, `back_e0..2`) +
`progress.tga` 20 K. Остальные пять записей таблицы — повторы.

### 2.4. Формулы и константы (каждая — дизассемблером)

**Рендер, `0x474CC0`** (дизасм `0x474CC0..0x474D10`):

```
mov  eax,[esi]; call [eax+0x48]      ; vt слот 18 = isVisible  (sub_62B300: return this[20] (byte))
test al,al; je  ret
cmp  byte ptr [0x70D3CA], 0
jne  .only_bar
call 0x492910                        ; получить устройство
push 0 / 1.0f / 0 / 1 / 0 / 0 / this ; -> device->vt[0x28/4 = 10](0, 0, 1, 0, 1.0f, 0)
push a2; mov ecx,esi; call 0x4BB4A0  ; Dialog::render
.only_bar:
mov  ecx,[esi+0x5C]; jmp [ [ecx] + 0x3C ]   ; слот 15 виджета this+23 -- ТОЛЬКО полоса
```

* `1065353216 = 0x3F800000 = 1.0f` — глубина в `Clear`. **Сигнатура `Clear` — D3D7:**
  `(dwCount=0, lpRects=0, dwFlags=1 /*TARGET*/, dwColor=0, dvZ=1.0f, dwStencil=0)`.
* `byte_70D3CA` — **BSS, по умолчанию 0**. Ставится ровно в одном месте: `sub_46A8C0`,
  обработчик консольной команды **`hm <аргумент>`**: `byte_70D3CA = (arg == "0")`.
  То есть в обычной игре занавес полный, а `hm 0` в консоли оставляет только полоску поверх
  живой картинки. **Это отладочный тумблер, а не опция меню.**

**Конструктор, `0x473E10`** — раскладка полей (индексы в dword'ах от `this`):

| поле | байт | что |
|---|---|---|
| `this[21]` | `+0x54` | виджет `background` (найден `sub_48A730(this,"background")`) |
| `this[22]` | `+0x58` | виджет `progress` из `.txt`; **вынут из списка детей** диалога (`sub_4BB410` по имени) |
| `this[23]` | `+0x5C` | **новый** `Widget("progress")`, `operator new(0x40)`, добавлен ребёнком к `background`; `this[22]` становится ребёнком уже его |
| `this[24]` | `+0x60` | полная ширина региона `this[23]` (`x2 - x1`) |
| `this[25]` | `+0x64` | `(int)(n * 0.5f)`, где `n` — число картинок `background` |

То есть полоса — классическая «обрезающая обёртка»: неподвижная картинка внутри виджета,
которому режут ширину.

**Полоса, `0x475000`**:

```
region = this[23]->getRegion()
if (region.valid) { x1,y1,x2,y2 = region }        else берём кэш dword_70D3DC..E8
x2 = (int)( (float)this[24] * f + (float)x1 )
this[23]->setRegion(x1, y1, x2, y2)               ; sub_4BA8C0
```

⇒ `progress_width = full_width * f`, `f ∈ [0,1]`. Кандидат в **золотую таблицу**: пара
(`full_width`, `f`) → `x2`, ловит и порядок округления, и то, что `x1` прибавляется ПОСЛЕ
умножения.

**Картинка фона, `0x474D10`** (дизасм `0x474D10..0x474D57`, `this` — реально `ecx`):

```
esi = [edi+0x64]              ; half = this[25]
a2 == 1: rand() % half + half ; ecx = [edi+0x54] (background) -> sub_4BC060(idx)
a2 == 0: rand() % half        ; ecx = [edi+0x54]
иначе:   ничего
```

`sub_4BC060(static, i)` = `Static::set_state(i)`: `this[19]=i; this[6]=images[i]`, с проверкой
`i < count`.

⇒ при 13 (или 12) картинках `half = 6`, и половины получаются:
* нижняя `[0..6)` = `back_c, back_c0, back_c1, back_c2, **back_e, back_e0**`
* верхняя `[6..12)` = `back_e1, back_e2, back_e, back_e0, back_e1, back_e2`

**Это шипнутая аномалия.** Судя по именам (`c` = civil, `e` = enemy) авторы хотели «шесть
картинок мирных / шесть картинок врага», но уникальных файлов всего 4+4, а падding поставлен
так, что в «мирную» половину попали две «вражеские». Практически: ветка `a2 == 0` с
вероятностью 1/3 покажет вражескую картинку. Ветка `a2 == 1` всегда даёт «e». Порт должен
воспроизвести **ровно этот список из 13 записей и ровно это деление**, а не «правильное».

**Видимость + звук, `0x54F490`**:

```
sub_522560(v == 0)   ; byte_70BC94 = !visible
sub_522520(v == 0)   ; внутри: ISound::instance()->vt[13](ch, arg == 0) для ch = 3, 5, 2
screen->vt[68/4 = 17](v)   ; sub_4BB5B0: this[20] = v, и при v == 0 -- уведомление двух слушателей
```

Сверка с `FormMgr::enter_game` (`0x550490`), где вызывается `sub_522560(1); sub_522510(1);
sub_522520(1)`, и с `HMForm::on_enter`, где `sub_522560(0); sub_522520(0)`, даёт непротиворечивое
чтение: **занавес поднят ⇒ `byte_70BC94 = 0` и группы звука 2, 3, 5 переведены в состояние
`true`** (по смыслу — заглушены; точное имя слота 13 `Muffle::ISound` не проверял — см. §5).

### 2.5. Жизненный цикл: кто открывает и кто убирает

```
ComputerPlayer / EnemyPlayer / CivilianPlayer          (vtable2 слот 1 = sub_5574D0)
  событие {side, flag}; flag == 0 (ход начался) и side == собственная сторона
    └─> FormMgr::enter_hm   sub_550550(mgr, side)
          *mgr = mgr[2] (HMForm; new 0x10 = {vptr, next_time = 0, period = 3.0f, ???})
          HMForm->on_enter()      sub_5502B0
              sub_522560(0); sub_522520(0)          звук
              screen->set_visible(true)             слот 17
              next_time = 0
              Screens::show(8)    sub_4816D0(8)     -> активный дочерний экран = HiddenMovementScreen
          HMForm->on_event(&side) sub_54FAE0
              side == 2 -> screen.pick_backdrop(1)   (верхняя половина)
              side == 8 -> screen.pick_backdrop(0)   (нижняя половина)
          sub_522510(0); broadcast(event 0xE, payload 3)

каждый кадр:  FormMgr::pump  sub_54F6E0  ->  HMForm->tick()  sub_54F740
                  если now >= next_time: next_time = now + 3.0f; sub_54F490(*(u8*)(this+0xC))

ход идёт:  ComputerPlayer слот 2  sub_557040(this, unit)
                 done  = this[3]->vt[8](unit)      (double)
                 total = this[3]->vt[16]()         (double)
                 FormMgr::set_progress(done/total) sub_5511D0
                     только если *mgr == mgr[2]  ->  screen.set_progress(f)  sub_475000

конец:  sub_556CA0 / sub_557090  (активный юнит снова свой)
            └─> FormMgr::enter_game  sub_550490(mgr)     *mgr = mgr[4] (GameForm)
                    GameForm->on_enter(); размьют; broadcast(0xE, 1)
        паника:  sub_550B40(mgr, entity)                 *mgr = mgr[5] (PanicForm)
                    screen->set_visible(false)  ← ЯВНО гасит HM-экран
                    ключ текста паники: "aiu_usual_panic" / "aiu_shock_panic" / "aiu_berserk_panic"
                    по sub_516650(entity) - 1
```

### 2.6. Сверка с находкой M7 «оригинал скрытый ход ПРОИГРЫВАЕТ, а не проматывает»

Находка M7 подтверждается и получает объяснение. Ход действительно **проигрывается покадрово**:
активности исполняются, `ComputerPlayer` тикает, полоса ползёт кадр за кадром. Но
`HiddenMovementScreen` в это время **закрывает картинку целиком** — `Clear` в чёрный и
полноэкранный `background` поверх. Игрок видит заставку и полосу, а не мир. Отсюда и
«камера не наводится»: наводить не на что, картинки нет.

⚠️ Что при этом делает маска камеры M7 — из моего материала **не следует**. Логично, что
`Cameraman` при попадании в маску временно снимает занавес (то есть где-то есть третий вызов
`set_visible(false)` со стороны `CameramanImp`), но я такого вызова не нашёл: прямых
вызывающих у `sub_54F490`/`sub_4BB5B0` со стороны `0x52xxxx` (Cameraman) нет. Это записано
в §6 как UNRESOLVED-1 — единственная дырка в блоке 9.

### 2.7. Шипнутый дефект: `HMForm` читает неинициализированный байт

Дизасм `0x54F740`:

```
movss xmm0, [ecx+4]          ; next_time
movss xmm1, [0x70D960]       ; now
comiss xmm0, xmm1
ja    ret
movss xmm0, [ecx+8]          ; period = 3.0f
movzx eax, byte ptr [ecx+0xC]   ; <-- флаг
addss xmm0, xmm1
push  eax
movss [ecx+4], xmm0
call  0x54F490                  ; глушение звука + set_visible(флаг)
```

`HMForm` создаётся тремя одинаковыми инлайн-конструкторами (`0x54FDD0`, `0x5511D0`, `0x550B40`).
Дизасм `0x55120D..0x551221` показывает ровно три записи в объект из `operator new(0x10)`:

```
mov dword ptr [esi],     0x692B50    ; vtable
mov dword ptr [esi+4],   0
mov dword ptr [esi+8],   0x40400000  ; 3.0f
```

**`[esi+0xC]` не пишет никто** — ни конструктор, ни один из пяти слотов `HMForm`. Раз в 3
секунды занавес пере-утверждается по мусору из кучи. Для порта: воспроизводить мусор
бессмысленно; правильное решение — поле `bool`, инициализированное `true`, и запись в
`KNOWN_DIVERGENCES`.

### 2.8. Спека (часть 1)

| `rva_fn` | `ours` | `role` | `verified` | **откуда зовётся** |
|---|---|---|---|---|
| `0x4816D0` | `logic::screens::Screens::show(GameScreenState)` | активный дочерний экран `GameScreen` по номеру состояния (11 состояний, §3.1) | `test` | `logic::forms::HmForm::on_enter`, и все остальные формы M8 |
| `0x473E10` | `logic::screens::hidden_movement::HiddenMovementScreen::new(&Screen)` | собрать экран из `HiddenMovementScreen.txt`: вынуть `progress` из детей, обернуть его в новый виджет-клип, повесить клип ребёнком `background`, запомнить полную ширину и `half = n/2` | `test` | `shell/scenes.rs` при загрузке уровня, рядом с фабрикой прочих экранов (оригинал: `sub_461C70`) |
| `0x474CC0` | `…::HiddenMovementScreen::render(&mut Frame)` | слот 15: если видим — `Clear(color 0, z 1.0)` + `Dialog::render`; в режиме `hm` — только клип полосы | `test` | `level/text_pass.rs`-подобный проход поверх кадра, после мира и до HUD |
| `0x474D10` | `…::HiddenMovementScreen::pick_backdrop(side_half: u8, rng)` | `side_half==1 → set_state(half + rng % half)`, `0 → set_state(rng % half)` | `test` (RNG подставной) | `logic::forms::HmForm::on_event` |
| `0x475000` | `…::HiddenMovementScreen::set_progress(f: f32)` | `x2 = (full_width as f32 * f) as i32 + x1`, затем `set_region` | **`gold`** | `logic::players::ComputerPlayer::tick` |
| `0x4BC060` | `logic::widget::Static::set_state(i)` | `state = i; image = images[i]` с проверкой границы | `test` | `pick_backdrop` (и весь виджет-движок M8) |
| `0x4BB5B0` | `logic::widget::Widget::set_visible(bool)` | слот 17: поле `visible`, и при `false` — уведомление двух слушателей | `test` | `set_curtain` |
| `0x54F490` | `logic::forms::set_curtain(v: bool)` | глушение групп звука 2, 3, 5 + `byte_70BC94 = !v` + `screen.set_visible(v)` | `test` | `HmForm::tick` |
| `0x5502B0` | `logic::forms::HmForm::on_enter` | звук, `set_visible(true)`, `next_time = 0`, `Screens::show(8)` | `test` | `FormMgr::enter_hm` |
| `0x54F740` | `logic::forms::HmForm::tick` | каждые `3.0` с: `set_curtain(self.flag)`; **`flag` в оригинале неинициализирован** — в порте `true` + запись в `KNOWN_DIVERGENCES` | `none` | `FormMgr::pump` каждый кадр |
| `0x54FAE0` | `logic::forms::HmForm::on_event(side)` | `side == 2 → pick_backdrop(1)`, `side == 8 → pick_backdrop(0)`, прочее — ничего | `test` | `FormMgr::enter_hm` |
| `0x550550` | `logic::forms::FormMgr::enter_hm(side)` | текущая форма := `HmForm`, `on_enter`, `on_event(side)`, `broadcast(0xE, 3)` | `test` | `logic::players::ComputerPlayer::on_turn_event` (старт хода стороны) |
| `0x5511D0` | `logic::forms::FormMgr::set_progress(f)` | только если текущая форма — `HmForm`: `screen.set_progress(f)` | `test` | `ComputerPlayer::tick` |
| `0x557040` | `logic::players::ComputerPlayer::tick` | `FormMgr::set_progress(done / total)` | `test` | цикл хода, `logic/turn` |
| `0x5574D0` | `logic::players::ComputerPlayer::on_turn_event` | `{side, 0}` и `side == own` → `FormMgr::enter_hm(side)` | `test` | шина событий хода (`sub_557150`) |
| `0x550490` | `logic::forms::FormMgr::enter_game()` | текущая форма := `GameForm`, размьют, `broadcast(0xE, 1)` | `test` | `sub_556CA0`/`sub_557090` — активный юнит снова свой |
| `0x54F6E0` | `logic::forms::FormMgr::pump()` | если есть ожидающая форма — её `tick()` как предикат готовности, потом `on_enter()`; иначе `tick()` текущей | `test` | `shell/app.rs::App::update` каждый кадр |

Все строки имеют ответ на «откуда зовётся» ⇒ **блок 9 готов к реализации**, кроме UNRESOLVED-1.

---

## 3. Часть 2 — инвентарь остальных экранов

### 3.1. ⭐ Автомат внутриигровых экранов `sub_4816D0` (нашлось попутно, нужно всей M8)

`Screens::show(state)` берёт синглтон менеджера (`dword_70D3F4`), достаёт из него дочерний
экран `"GameScreen"` и делает активным его ребёнка по имени. Имена — реальные C-строки,
каждая совпадает с файлом `Scripts/interface/<имя>.txt`:

| state | экран | побочное действие |
|---|---|---|
| 0 | — (снять всё) | `sub_47B860(1)`, `sub_468050(gameScreen)` |
| 1 | `InventoryScreen` | |
| 2 | `TradeScreen` | |
| 3 | `JournalScreen` | |
| 4 | `DialogScreen` | |
| 5 | `HeroInfoScreen` | |
| 6 | `HelperScreen` | |
| 7 | `OptionsScreen` | `sub_465160(gameScreen)` |
| 8 | **`HiddenMovementScreen`** | `sub_47B860(0)` |
| 9 | `PanicScreen` | `sub_47B860(0)` |
| 10 | `DescriptionScreen` | |

Вызывающие: `sub_54F7A0`, `sub_54F8F0`, `sub_54FBC0`, `sub_5502B0` (формы) и `sub_56F9F0`,
`sub_56FB10`, `sub_588C30`, `sub_58AB00`, `sub_591A70` (игровая логика).

Фабрика всех экранов уровня — **`sub_461C70`** (единственный вызывающий — `sub_477A90`), она
же зовёт `sub_473E10` (HM) и `sub_474800` (по адресу — PanicScreen).

Реестр форм `FormMgr` (`sub_54F5D0`, синглтон `dword_70FDE0`), поля и строки конфигурации из
`sub_54FDD0`:

| поле | форма | строка настройки | фабрика |
|---|---|---|---|
| `mgr[0]` | текущая форма | — | — |
| `mgr[1]` | ожидающая форма | — | — |
| `mgr[2]` | `HMForm` | `logic_forms_hidden_movement` | inline `new 0x10` |
| `mgr[3]` | `ShopForm` | `logic_forms_shop` | `sub_5876A0` |
| `mgr[4]` | `GameForm` | `logic_forms_game` | `sub_5681F0` |
| `mgr[5]` | `PanicForm` | `logic_forms_panic` | `sub_568730` |
| `mgr[6]` | `JournalForm` | `logic_forms_journal` | `sub_589A80` |
| `mgr[7]` | `InventoryForm` | `logic_forms_inventory` | `sub_58CC50` |

### 3.2. Экраны из задания

| класс | vtable | база | `.txt` | что показывает / когда открывается |
|---|---|---|---|---|
| `PanicScreen` | `0x687534`, 43 сл., 3705 б | `Dialog` | **в KDR НЕТ**, только `datavz/Scripts/Interface/PanicScreen.txt` (один `text`-виджет «PANIC», `640×480`) | занавес паники. Открывается `FormMgr::enter_panic` = `sub_550B40(mgr, entity)` из `sub_556CA0`/`sub_557090`; текст берётся по ключу `aiu_usual_panic` / `aiu_shock_panic` / `aiu_berserk_panic` (выбор по `sub_516650(entity) - 1`); акцессор `sub_4828D0`; `Screens::show(9)`. При входе **явно гасит** HM-экран |
| `LoadingScreen` | `0x6873D4`, 43 сл., 3891 б | `Dialog` | **в KDR НЕТ**, только `datavz/…/LoadingScreen.txt` — один `widget` `background` с `pictures/interface/Loading/loading_00.tga`, **`region 0,0,800,600`** | экран загрузки уровня. Отдельно есть класс `LoadingMenu` (`0x687B74`) для меню |
| `ScriptSceneScreen` | `0x6875E4`, 43 сл., 3779 б | `Dialog` | **нет ни в KDR, ни в datavz** (в `datavz` есть только `ScriptScreen.txt` — пустой, один лист `0,0,640,480`) | скриптовая сцена (катсцена). Помощник — `AIUtilsDetail::ScriptSceneHelper` |
| `ScriptSceneScreen::Curtain` | `0x687694`, 39 сл., 2811 б | **`Widget`** (не `Dialog`) | — | «шторка» скриптовой сцены; чёрные полосы/затемнение |
| `HelperScreen` | `0x685234` + `0x6852E4`, 45 сл., 4143 б | `Dialog`, **`ModalLoop`** | `HelperScreen.txt`, 9 строк | обучающие подсказки. Виджеты: `ok`, `content[textbox]`, `image_place[widget]`, `show_this_message[static]`, `show_helper[static]` + два `text`. `Screens::show(6)`. Связан с ключом `game.helper` из `system.cfg` |
| `FlagDescScreen` | `0x6852F4` + `0x6853A4`, 45 сл., 4115 б | `Dialog`, `ModalLoop` | `FlagDescScreen.txt`, 5 строк: `ok`, `content[textbox]`, `image_place[widget]` | описание флажка на карте эпизода. Данные — `Flags.txt` (см. ниже) и класс `NavigationSheet::Flag` (`0x6870BC`) |
| `DialogScreen` | `0x6850B4` + `0x685164`, 45 сл., 4319 б | `Dialog`, `ModalLoop` | `DialogScreen.txt`, 7 строк: `back[button]`, `content[textbox]`, `portrait[widget]`, `up[static]`, `down[static]` | диалог с NPC. `Screens::show(4)`. Рядом — классы `Dialog`(экран-база!), `RuntimeDialog` (`0x6871B4`), `BaseDialog`, `_anonymous_namespace_::DescDlg` |
| `GameScreen::MessageWindow` | `0x685854`, 43 сл., 4399 б | `Dialog` | `MessageWindow.txt`, 6 строк: `message_scroll`, `message_scroll_down`, `message_scroll_up`, `message_box[textbox]` | лог сообщений в углу игрового экрана; вложенный класс `GameScreen`, значит живёт постоянно, а не через `Screens::show` |
| `QuestionBox` | `0x687C24` + `0x687CD4`, 45 сл., 3932 б | `Dialog`, `ModalLoop` | `QuestionBox.txt`, 5 строк: `yes[button]`, `no[button]`, `text[text]` | модальный «да/нет» |
| `OptionsScreen::TipOfTheDay` | `0x6886B4`, 43 сл., 4414 б | `Dialog` | `TipOfTheDay.txt` (1 виджет `tip[text]`) + **`Tips.txt`** (3.1 K, тексты) | «совет дня» на экране опций/загрузки |
| `MainMenu` | `0x687804`, 43 сл., 4088 б | `Dialog` | `MainMenu.txt`, 12 строк: `game/options/cinematic/credits/exit[button]`, `bink1..3[widget]`, `logo[widget]`, `rain[widget]` | главное меню. `rain` + `Noise.txt`/`Thunder.txt` — фоновая атмосфера |
| `GameMenu` | `0x6878B4`, 43 сл., 4088 б | `Dialog` | `GameMenu.txt`, 12 строк: `new/load/multiplayer/training/back[button]` + те же `bink1..3`, `logo`, `rain` | подменю «Игра» главного меню. **Галочек скрытого хода тут НЕТ** (см. §3.4) |
| `OptionsMenu` | `0x687AC4`, 43 сл., 3772 б | `Dialog` | `OptionsMenu.txt`, 12 строк — те же пять пунктов, но типом `widget`, а не `button` | меню опций из главного меню (не путать с внутриигровым `OptionsScreen`) |
| `CreditsMenu` | `0x687A14`, 43 сл., 4420 б | `Dialog` | `CreditsMenu.txt` (1 виджет `content[textbox]`) + **`CreditsTiles.txt`** (22 плитки `pictures/interface/credits/*.tga`) | титры: бегущий текст поверх плиточного фона |
| `OptionsScreen::SaveLoad` | `0x688764`, 43 сл., 3543 б | `Dialog` | `SaveLoad.txt`, 5 строк: `slot[widget]`, `selection[widget]`, `edit[edit]` — **единственное место с типом `edit`** | сохранение/загрузка. Есть отдельная стратегия `OptionsScreen::SaveLoad::Strategy` |
| `OptionsScreen` | `0x688344`, 43 сл., 4343 б | `Dialog` | `OptionsScreen.txt`: `video/audio/system/camera/ok/cancel/back/exit/save/load` — все `button` | внутриигровые опции, `Screens::show(7)`; корень шести вкладок |

Вкладки `OptionsScreen` (все — `Dialog`, все имеют свой `.txt` в KDR):

| класс | vtable | `.txt` | виджеты |
|---|---|---|---|
| `OptionsScreen::Video` | `0x6883F4` | `Video.txt` | — |
| `OptionsScreen::Audio` | `0x6884A4` | `Audio.txt` | — |
| `OptionsScreen::System` | `0x688554` | `System.txt` | `hexgrid[static]`, `path[static]`, `mouse[slider]`, `camera[slider]`, `anima[slider]` — **единственное место с типом `slider`** |
| `OptionsScreen::Camera` | `0x688604` | **`Camera.txt`** | десять `static`: `enemy_movement`, `neutral_movement`, `ally_movement`, `civilian_movement`, `vehicle_movement`, `enemy_fire`, `neutral_fire`, `ally_fire`, `civilian_fire`, `vehicle_fire` |
| `OptionsScreen::SaveLoad` | `0x688764` | `SaveLoad.txt` | см. выше |
| `OptionsScreen::TipOfTheDay` | `0x6886B4` | `TipOfTheDay.txt` | см. выше |

### 3.3. Данные без очевидного класса

| файл | размер | структура | кому нужен |
|---|---|---|---|
| **`Flags.txt`** | 25.8 K, **106 строк, 6 колонок** | `level  color  xy  hint  image  description` — это **НЕ таблица виджетов**, а база флажков карты: строка на локацию | `NavigationSheet::Flag` (`0x6870BC`, `: Widget`), `FlagDescScreen`. Самый большой файл каталога, потому что `description` — длинные тексты CP1251 |
| `HotLine.txt` | 2.9 K, 42 строки | путь виджета → русский текст подсказки; ключи вида `NewsSheet.channel`, `DatabaseSheet.outfit`, `JournalSheet.theme_edit`, а также плоские `database`, `journal`, `up`, `down` | `JournalScreen::HotLineControl` (`0x…`, 1.3 K); питает «горячую строку» подсказок журнала |
| `Noise.txt` | 516 B, 14 строк | плейлист `sounds/interface/noise/*.wav` (car, Glass2, goast, shooting2, groan, helicopter, horor, police, shooting, racija2, racija3, ohrana_perimetra2) | фоновые случайные шумы меню (`MainMenu`) |
| `Thunder.txt` | 143 B, 4 строки | `sounds/interface/thunder/thunder2.wav`, `thunder3.wav` | гром к виджету `rain` меню |
| `CreditsTiles.txt` | 990 B, 24 строки | 22 пути к `pictures/interface/credits/*.tga` (первые четыре — по два раза) | фон `CreditsMenu` |
| `MapEpisode1..4.txt` | 1.8 / 1.5 / 1.4 / 0.85 K | обычные таблицы виджетов: `background[widget]` + по одному `static` на локацию (напр. в 4-м: `reactor`, `service`, `spacetrade`, `dock`) | карта эпизода в `NavigationSheet`; кликабельные точки |
| `PersonMonitor.txt` | 1.2 K, 13 строк | `icon[static]`, `invehicle`, `inmovement`, `inpanic`, `levelup` (`widget`), `heartbeat[static]`, `heartbeatmask[widget]`, `health`, `maxhealth`, `movepoints`, `maxmovepoints` (`text`) | `GameScreen::PersonIconMgr::Monitor` (`0x685B64`) + три стратегии открытия/закрытия (`OpenStrategy`, `QuickCloseStrategy`, `SlowCloseStrategy`) |
| `VehicleMonitor.txt` | 535 B, 5 строк | `health[text]`, `movepoints[text]`, `icon[static]` | `GameScreen::VehicleMonitor` (`0x685904`) |
| `Tips.txt` | 3.1 K | тексты советов | `OptionsScreen::TipOfTheDay` |

### 3.4. ⚠️ Где на самом деле живут десять галочек скрытого хода

Бриф M7 и `hidden_movement.rs` говорят «в игровом меню десять галочек». Найдены: это вкладка
**«Камера» внутриигрового `OptionsScreen`**, класс `OptionsScreen::Camera` (`0x688604`), данные
`Scripts/interface/Camera.txt`. Порядок виджетов в файле:

```
1 enemy_movement   2 neutral_movement  3 ally_movement  4 civilian_movement  5 vehicle_movement
6 enemy_fire       7 neutral_fire      8 ally_fire      9 civilian_fire     10 vehicle_fire
```

Пять категорий × {движение, огонь} — ровно та структура, что описал M7. **Но порядок виджетов
не согласуется с именами битов в `hidden_movement.rs`.** Порт нумерует биты
`0x100 enemy_move, 0x200 enemy_shoot, 0x400 friend_move, 0x800 friend_shoot, 0x1000 neutral_move,
0x2000 neutral_shoot, 0x4000 tech_crewed, 0x8000 ?, 0x10000 tech_empty, 0x20000 ?`, а порядок
виджетов дал бы `0x100..0x1000` = все пять `*_movement` и `0x2000..0x20000` = все пять `*_fire`.
Обе версии не могут быть верны. Разрешает конфликт только `sub_50DC20` — сборщик слова галочек,
который M7 **сознательно не переносил** и в котором, по его же документу
`docs/bugs/2026-08-06-hidden-movement-enemy-shoot-checkbox.md`, сидит шипнутый дефект с
дублированным указателем. См. §6, UNRESOLVED-2.

### 3.5. Что уже покрыто другими агентами — не дублирую

На момент отчёта в `docs/audit/m8/` лежит **только `BRIEF.md`**; перечисленные в задании отчёты
(`recon-screens.md`, `recon-widget-engine.md`, `recon-trade.md`, `recon-hack.md`,
`recon-cursor-managers.md`, `recon-slots-engine.md`, `recon-localization.md`) ещё не написаны, так
что «не дублировать» я мог только по темам. Оставляю соседям и НЕ разбираю:
`Dialog`/`Widget`/`Static`/`textbox`/`slider`/`edit` внутри (виджет-движок),
`TradeScreen`+`TradeSlots`+`ShopFormImp` (торговля), `GameFormDetail::*CursorMgr`
(курсоры), `InventoryScreen`+`InventorySlots`+`DragDropManagerDetails` (слоты),
`JournalScreen`/`NewsSheet`/`DatabaseSheet`/`NavigationSheet`/`JournalSheet` (журнал),
`str_res`/CP1251 (локализация), `GameScreen.txt` целиком (главный HUD).

### 3.6. `Options.exe` против внутриигрового `OptionsScreen` — это РАЗНЫЕ вещи

**Ответ: другое.** Два независимых куска кода в двух разных бинарниках, на двух разных
тулкитах, с разным набором экранов.

| | `Options.exe` (портирован, `Options/`) | внутриигровой `OptionsScreen` |
|---|---|---|
| бинарник | `Options.exe`, 172 K | внутри `kdgame.exe` |
| тулкит | нативный **Win32-диалог** (`DialogBox`, вкладки, комбобоксы) + DirectDraw для перечисления режимов | собственный движок движка: `Dialog : Widget`, дерево виджетов, рендер на устройство D3D7 |
| вкладки | Видео / Игра / Управление / **Моды** | Video / Audio / System / **Camera** / SaveLoad / TipOfTheDay |
| запускает игру | да | нет |
| скан `Mods/*/info.txt` | да | нет |
| галочки скрытого хода | **нет** (нет таких ключей среди 34) | **да**, вкладка Camera |
| сохранение/загрузка игры | нет | да (`SaveLoad`) |

**Что из `Options/` переиспользуемо для M8:**

1. ⭐ **`Options/faithful/src/core/config.{hpp,cpp}` — модель `system.cfg`.** Оба пишут ОДИН И
   ТОТ ЖЕ файл. Оттуда переносятся дословно: список из 34 ключей
   (`system.video.{width,height,bpp,freq,gamma,windowed,driver,device,mipmap,lightmaps,reflection,
   triple,intel,texquality,effectsquality,shadowquality,tl_optimization,usecompressing}`,
   `system.input.sensitivity`, `system.sound.type`, `system.net.refreshtime`,
   `game.{type,mod,anispeed,animaquality,camera_speed,dynamic_lights,environment,helper,
   mark_exit_zone,mark_lands,mark_path,mark_wave_front,marks_on_walls}`), значения по умолчанию,
   формат сериализации и **`Options/faithful/tests/golden/Options/KNOWN_DIVERGENCES.md`**
   (округление `%f`). Порт уже имеет `crates/kdgame/src/core/config.rs` (277 строк) — сверить
   его с этим списком нужно ДО того, как вкладки начнут писать в cfg.
2. **Голдены как оракл вкладок.** `Options/faithful/tests/golden/Options/set_save/fuzz_0000..0031`
   — 32 пары `input.values → expected.cfg`, снятые с оригинала. Любой экран `OptionsScreen::*`,
   который пишет те же ключи, можно проверять этими же голденами без нового захвата.
3. **`Options/faithful/oracle/` как шаблон** — `map/Options.json` (адреса + ABI), `harness/fuzz.py`,
   фазовая разбивка. Это ровно тот модуль-локальный оракл, о котором говорит `CLAUDE.md`.
4. `core/video_modes.cpp` — перечисление видеорежимов; вкладка `Video` показывает тот же список.
5. `core/mod_scan.cpp` (CP1251 → UTF-8) — **лаунчерное**, в игре списка модов нет; полезен только
   декодер CP1251, а он в порте уже есть (`logic::str_res`).

**Не переиспользуемо:** весь `Options/faithful/src/win32/` — `main_dialog`, `pages`, `video_enum`,
`win_util`. Это Win32-специфика Track A, а внутриигровой экран рисуется движком.

---

## 4. Кандидаты в золотую таблицу

| что | вход | выход | почему стоит золота |
|---|---|---|---|
| `0x475000` ширина полосы | `full_width`, `f` | `x2` | ловит порядок «умножить, потом прибавить `x1`» и точку округления `(int)(float)` |
| `0x474D10` выбор кадра | `half`, значение `rand()`, ветка | индекс кадра | ловит `+ half` и то, что `rand()` берётся ДО `idiv` |
| `sub_4816D0` таблица состояний | `state` 0..10 | имя экрана | 11 строк, дёшево, защищает от перепутанных номеров |

---

## 5. Что НЕ разобрано (UNRESOLVED) и лиды

**UNRESOLVED-1 — снимает ли `Cameraman` занавес, чтобы показать конкретное действие.**
Проверено: прямые вызывающие `sub_54F490` (только `sub_54F740`), `sub_4BB5B0` (13 штук, все
из `0x45B..0x48A` — виджет-слой), `sub_482490` (8 штук, все — формы и CRT). Ни одного вызова
из сегмента `0x52xxxx`, где живёт `AIUtilsDetail::CameramanImp`. Значит либо занавес НЕ
снимается вовсе (и «показ» M7 — это показ БЕЗ картинки, только звук и время), либо снятие идёт
через `Screens::show(0)` из ещё не прочитанного места.
**Лид:** прочитать `AIUtilsDetail::CameramanImp` (`classes/AIUtilsDetail__CameramanImp.c`, 12.9 K)
слоты 3 и 4 целиком и `AIUtilsDetail::CameraworkDecorator` (2.7 K); искать вызов
`sub_4816D0`/`sub_54F490` или запись в `this[20]` HM-экрана.

**UNRESOLVED-2 — соответствие «виджет `Camera.txt` → бит маски».** См. §3.4.
**Лид:** `sub_50DC20` (упомянут в заметке `0x5104A0`) плюс обработчик кликов
`OptionsScreen::Camera` (`vtable 0x688604`); искать обе формы смещений (`+ N)` и `+ N/4)`) по
правилу 5 брифа.

**UNRESOLVED-3 — точная семантика `ISound::vt[13](channel, bool)`** и номера групп 2, 3, 5.
Проверено только относительное согласование трёх вызывающих. **Лид:** `muffle` уже
портирован — сверить слот 13 `Muffle::ISound` по `crates/`/`muffle/`.

**UNRESOLVED-4 — что за флаг `byte_70BC94`** (`sub_4037F0`), меняемый вместе с занавесом.
**Лид:** грепнуть читателей `byte_70BC94`.

**UNRESOLVED-5 — откуда `PanicScreen` / `LoadingScreen` / `ScriptSceneScreen` берут разметку в
KDR.** Измерено: в `kdr_scripts.pak` их `.txt` НЕТ; в `datavz.pak` (269 M, монтируется рядом)
`PanicScreen.txt` и `LoadingScreen.txt` есть, но принадлежат другому, более старому набору UI
(`Game.txt`, `LoadMenu.txt`, `MessageBox.txt`, `MediateMenu.txt` — имена, которых нет ни в
одном классе `kdgame.exe`). **Лид:** прочитать конструкторы `sub_474800` (Panic) и ctor
`LoadingScreen` — там будет либо имя файла, либо целиком код-разметка.

**UNRESOLVED-6 — сколько картинок реально грузит `static`:** `static_states = 12` при 13
заполненных колонках `static_image0..12`. На поведение `pick_backdrop` это не влияет
(`half = 6` в обоих случаях), но на «а какие вообще кадры есть» — влияет.
**Лид:** загрузчик таблицы в `sub_46A…`/`Widget::load`; вопрос принадлежит виджет-движку.

---

## 6. Опровергнутые записи проекта

1. ⛔ **«Интерфейса оригинала в порте НЕТ вовсе» (BRIEF.md, §"Данные, которые уже измерены") —
   неверно.** Проверено грепом: есть `crates/kdgame/src/core/menu.rs` (278 строк) — парсер и
   модель РОВНО этих таблиц (`Region`, `WidgetKind`, `Widget`, `Screen`, доступ к колонкам по
   имени заголовка), и есть целый крейт `crates/skin_ui/` (3412 строк): `widget.rs`
   (`Rect`, `Hotspot` с состояниями normal/selected/pushed, `SlideShow`, `TextPanel`),
   `scene.rs`, `raster.rs`, `tga.rs` (458 строк), `text.rs`, `window.rs`, `audio.rs`. Плюс тест
   `crates/kdgame/tests/menu_golden.rs`. Верное утверждение: **в порте нет ИГРОВЫХ экранов, но
   табличный парсер и виджет-тулкит уже написаны** — начинать M8 с нуля не надо.

2. 🔴 **ЭТОТ ПУНКТ БЫЛ НЕВЕРЕН И ОТОЗВАН ГЛАВНЫМ АГЕНТОМ 2026-08-10.** Оставлен зачёркнутым,
   а не удалён, чтобы следующий агент не пошёл по нему заново.

   ~~«Все 43 файла `kdr_scripts/Scripts/interface/` объявляют лист `0,0,640,480`; 800×600
   существует ровно в одном файле всего образа данных, `datavz/…/LoadingScreen.txt`».~~

   **Факт, измеренный командой `awk -F'\t' 'FNR==2 && $3 ~ /800,600/ {print FILENAME}' *.txt`
   в `kdr_scripts/Scripts/interface/`: 800×600 объявляют СЕМЬ файлов KDR** — `MainMenu.txt`,
   `GameMenu.txt`, `OptionsMenu.txt`, `VideoMenu.txt`, `CreditsMenu.txt`,
   **`InventoryScreen.txt`** и **`TradeScreen.txt`**. Ещё восемь размеров — свои:
   `JournalScreen` `0,0,713,574`, `DescriptionScreen` `0,0,611,480`, `HeroInfoScreen`
   `0,0,500,600`, `DialogScreen` `0,0,500,300`, `HelperScreen` `0,0,480,320`,
   `FlagDescScreen` `0,0,344,308`, `QuestionBox` `0,0,313,127`, `PersonMonitor` `0,0,108,56`,
   `VehicleMonitor` `485,0,639,66`; у трёх (`DatabaseSheet`, `JournalSheet`, `NewsSheet`)
   лист задан ПОЛИГОНОМ на 18 вершин. `0,0,640,480` — только `GameScreen` и
   `HiddenMovementScreen`.

   Подтверждено независимо ещё дважды: `docs/audit/m8/recon-widget-engine.md` («семь дают
   800,600») и `docs/audit/m8/recon-screens.md` («HUD 640×480, инвентарь/торговля/меню
   800×600, ещё восемь разных размеров»).

   ⇒ **Единого разрешения интерфейса не существует**, и вывод «800×600 — это старый UI
   „Власти закона“» не следует ни из чего. Верное следствие для порта: у каждого экрана свой
   лист, а HUD держится по углам якорем `link`, а не растяжением.

3. ⛔ **«Ширина заголовка у каждого экрана своя, 21 различное значение» — верно, но
   `HiddenMovementScreen.txt` даёт конкретику: 27 колонок**, из них `static_image0..static_image12`
   (13 штук). Читать по имени — обязательно.

4. ⚠️ **Уточнение к M7.** Формулировка «оригинал скрытый ход проигрывает, просто не наводит
   камеру» верна по механике, но **создаёт ложную картинку**: игрок в это время вообще не видит
   мира — экран закрыт `Clear`-ом и полноэкранной заставкой. «Не наводит камеру» и «нечего
   показывать» — разные утверждения, и второе сильнее.

5. ⚠️ **`sub_550490` — НЕ «переключить форму по индексу».** Псевдокод принимает `int a2`, но
   аргумент **нигде не используется**: функция всегда переключает на `GameForm` (`mgr[4]`).
   Вызовы `sub_550490(mgr, 1)` и `sub_550490(0)` делают одно и то же. Кто прочитает `a2` как
   индекс — построит несуществующий автомат.

6. ⚠️ **`PanicScreen` и `HiddenMovementScreen` — близнецы по раскладке полей.** `sub_474D60`
   (`this[21]->vt[41]()`) вызывается в `sub_550B40` на результат `sub_4828D0()` (PanicScreen),
   хотя лежит вплотную к коду HM-экрана. Не считать соседние по адресу функции методами одного
   класса — здесь два класса чередуются в одном диапазоне `0x473E10..0x475170`.

---

## 7. Записано в корпус

```
0x4816D0  understood  Screens::show(state) -- полный автомат экранов внутри игры
0x474CC0  understood  HiddenMovementScreen -- занавес чужого хода: Clear + фон + полоса
0x550550  understood  FormMgr: вход в HMForm и весь цикл занавеса скрытого хода
0x54F740  partial     HMForm::tick читает НЕинициализированный байт (шипнутый дефект)
0x688604  partial     OptionsScreen::Camera -- те самые десять галочек скрытого хода
```

Аннотации добавлены в `recon/annotations/kdgame.jsonl`. Чтобы граф их увидел, следующему агенту
надо выполнить `python3 tools/recon_normalize.py --target kdgame` и переиндексировать
`index_repository(repo_path=".../index_src", mode="fast")` — сам по себе файл аннотаций графу
не виден (ловушка из шпаргалки).

---

## 8. UNRESOLVED-2 ЗАКРЫТ (2026-08-11, при реализации блока 9)

**Конфликта не было.** §3.4 предполагала, что порядок виджетов в `Camera.txt` — это и есть порядок
индексов, по которым `sub_50DC20` читает флаги. Это неверно: `sub_50DC20` читает **не порядок
виджетов, а таблицу указателей `off_7035F8`**, и её порядок — попарный по категориям, а не
«сначала все movement, потом все fire».

Дизассемблер `0x50DC20..0x50DD05` (полностью): аргумент обязан быть `2` или `8`, иначе возврат `0`;
дальше `esi = 0xFF` и ровно десять одинаковых блоков `push <i>; call sub_522910; test eax,eax;
or esi, <бит>` для `i = 9..18` и битов `0x100 … 0x20000` по порядку, один к одному, без
перестановок. `sub_522910(i)` — это `sub_48F550(off_7035F8[i])` (`0x522930`).

Содержимое `off_7035F8[9..18]`, прочитанное сырыми байтами из PE:

| индекс | бит | ключ конфига | имя в `logic/hidden_movement.rs` |
|---|---|---|---|
| 9 | `0x100` | `game.hidden_movement.enemy_related.move` | `ENEMY_MOVE` ✅ |
| 10 | `0x200` | `game.hidden_movement.enemy_related.move` ⚠️ **дубль** | `ENEMY_SHOOT` ✅ (имя по РОЛИ, дефект тот самый) |
| 11 | `0x400` | `game.hidden_movement.friend_related.move` | `FRIEND_MOVE` ✅ |
| 12 | `0x800` | `game.hidden_movement.friend_related.shoot` | `FRIEND_SHOOT` ✅ |
| 13 | `0x1000` | `game.hidden_movement.neutral_related.move` | `NEUTRAL_MOVE` ✅ |
| 14 | `0x2000` | `game.hidden_movement.neutral_related.shoot` | `NEUTRAL_SHOOT` ✅ |
| 15 | `0x4000` | `game.hidden_movement.civilian_vehicles.move` | `TECH_CREWED` ⚠️ |
| 16 | `0x8000` | `game.hidden_movement.civilian_vehicles.shoot` | — |
| 17 | `0x10000` | `game.hidden_movement.civilian_humans_traders.move` | `TECH_EMPTY` ⚠️ |
| 18 | `0x20000` | `game.hidden_movement.civilian_humans_traders.shoot` | — |

Дубль в элементе 10 — это ровно `docs/bugs/2026-08-06-hidden-movement-enemy-shoot-checkbox.md`;
строка `…enemy_related.shoot` в бинаре есть (`0x68289C`), но в таблицу не попала.

⇒ **Восемь из десяти имён в `hidden_movement.rs` подтверждены байтами и переименования не требуют.**
Ничего не переименовано.

### Что осталось открытым — УЖЕ ДРУГОЙ вопрос (UNRESOLVED-2b)

Две последние строки не сходятся с матчером. M7 читает `sub_5284D0` так: у тела типа 8 (техника)
проверяется `0x4000`, если слот `+28` ЗАНЯТ, и `0x10000`, если пуст. Но по ключам `0x4000` — это
*«гражданская техника, движение»*, а `0x10000` — *«гражданские люди и торговцы, движение»*. Либо
`+28` различает не «есть экипаж / нет экипажа», а «техника / человек», либо чтение `sub_5284D0`
неточно. Разрешается перечитыванием `sub_5284D0`; до тех пор `TECH_CREWED`/`TECH_EMPTY` оставлены
как есть — они названы по РОЛИ в матчере, что этому чтению не противоречит, а `0x8000`/`0x20000`
по-прежнему без констант, потому что матчер их не читает.
