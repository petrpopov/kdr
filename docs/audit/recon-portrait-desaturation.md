# Recon: чёрно-белый портрет невыделенного бойца в стопке отряда

Дата: 2026-08-15. Цель: чем задана «чёрно-белость» аватарки бойца в HUD и по какому
событию она снимается.

Разметка: `[ДИЗ]` — доказано дизассемблером (`tools/pe_disasm.py`), `[ДАН]` — доказано
шипнутыми данными, `[ВЫВ]` — вывод/гипотеза.

---

## 0. Короткий вердикт

**Вариант (а): отдельная шипнутая картинка.** Движок ничего не обесцвечивает на лету и
не переключает прямоугольник в атласе — он **пересобирает путь к файлу** и грузит другой
`.tga`. Суффикс берётся из таблицы указателей в `.data`:

```
"pictures/interface/portraits/" + <sys_name> + suffix + ".tga"
suffix = ""       если state == 1   (выделен)
         "_gray"  если state == 0   (не выделен)      off_6F2100 -> 0x685764
         "_dead"  если state == 2   (труп)            off_6F2104 -> 0x68576C
```

Обесцвечивания в коде нет вообще: `_gray`-файлы нарисованы художником и лежат в паках. [ДАН]

---

## 1. Механизм — доказательство

### 1.1 Строки и таблица

Строки `_gray` (VA `0x685764`) и `_dead` (VA `0x68576C`) лежат подряд в `.rdata`.
Единственные ссылки на них — два слота указателей в `.data`: `0x6F2100` → `_gray`,
`0x6F2104` → `_dead`. [ДИЗ]

Соседи по таблице (тот же блок `.data`) показывают, что это общий «реестр имён» экранных
классов и картинок:

```
0x6F20E0  "pictures/interface/gamescreen/enemy_icon.tga"
0x6F20E4  "pictures/interface/gamescreen/enemy_icon_selected.tga"
0x6F20E8  "enemy_icon_"
0x6F20F4  "GameScreen"
0x6F20F8  "WeaponIcon"
0x6F20FC  "VehicleMonitor"
0x6F2100  "_gray"
0x6F2104  "_dead"
0x6F2108  "PersonMonitor"
0x6F210C  "pictures/interface/gamescreen/hv_icon.tga"
0x6F2110  "pictures/interface/gamescreen/hv_icon_selected.tga"
```
[ДИЗ]

Отдельно видно, что и у ВРАГОВ, и у ТЕХНИКИ выделение — тоже вторая картинка
(`enemy_icon_selected.tga`, `hv_icon_selected.tga`), а не эффект. [ДИЗ]

### 1.2 Место, где строится путь — `sub_4682A0` (`PersonMonitor::refresh`)

`sub_4682A0` @ `0x4682A0`, ветка «обновить портрет» (`flags & 2`):

```
0x004683e8  lea eax, [edi + 0x20]        ; edi = запись обновления, +0x20 = std::string sys_name
0x004683ef  call esi                     ; basic_string copy ctor -> локальная строка
0x004683f1  mov eax, dword ptr [edi + 4] ; state
0x004683fb  sub eax, 0
0x004683fe  je  0x46840d
0x00468400  sub eax, 2
0x00468403  jne 0x46841c                 ; state == 1 (или >2) -> без суффикса
0x00468405  push dword ptr [0x6f2104]    ; "_dead"
0x0046840b  jmp 0x468413
0x0046840d  push dword ptr [0x6f2100]    ; "_gray"
0x00468413  lea ecx, [ebp - 0x2c]
0x00468416  call dword ptr [0x6817cc]    ; basic_string::operator+=
...
0x00468435  push 0x686024                ; "pictures/interface/portraits/"
0x00468451  call 0x404050                ; operator+ (префикс + имя+суффикс)
0x00468456  push 0x684f40                ; ".tga"
0x00468464  call 0x404100                ; operator+
0x004684a4  lea ecx, [ebx + 0x6c]        ; кэш поверхностей монитора (map<string, Surface*>)
0x004684a7  call 0x4b8960                ; find
0x004684d8  call 0x415e90                ; insert (промах кэша)
0x004684f0  call 0x460010                ; загрузить поверхность по пути
0x004684cc  call dword ptr [edx + 0x4c]  ; widget "icon" -> setPicture(surface)
```
[ДИЗ]

Виджет, которому отдают поверхность, находится по имени `"icon"` (`sub_48A730(this,"icon")`),
слот `+0x4C` его vtable. [ВЫВ по псевдокоду `sub_4682A0`, имя строки — [ДИЗ]]

Поверхности кэшируются в `map` по ПОЛНОМУ пути (`this+0x6C`), т.е. цветной и серый
портреты живут в кэше как два независимых элемента. [ДИЗ]

### 1.3 Отрицательный результат

Никакой палитровой/множительной обработки нет:
* в `sub_4682A0` между загрузкой поверхности и `setPicture` нет ни одной арифметики над
  пикселями — только `find`/`insert`/`setPicture`; [ДИЗ]
* строк вида `%s_gray`/`grayscale`/`desaturate` в бинарнике нет; единственный другой
  «серый» литерал — `_grayed` (VA `0x688C5C`, ссылка из `0x484773`) и
  `textures.sys/grey.tga` — оба к портретам отношения не имеют. [ДИЗ]

---

## 2. Точная цепочка выделения / снятия

### 2.1 Хранилище флага — `ActiveContext::SetActive` `sub_51F950` @ `0x51F950`

```
0x0051f953  mov al, byte ptr [ebp + 8]
0x0051f956  cmp byte ptr [ecx + 0x30], al   ; текущий флаг
0x0051f959  je  0x51f96e                    ; НЕ изменился -> молчим
0x0051f95b  push 0
0x0051f95d  mov byte ptr [ecx + 0x30], al
0x0051f960  mov ecx, dword ptr [ecx + 0x34] ; владелец (Person)
0x0051f963  push 0xb                        ; событие 11
0x0051f965  push ecx
0x0051f966  add ecx, 0x1c                   ; список наблюдателей владельца
0x0051f969  call 0x50f660                   ; notify
```
[ДИЗ]

Чтение того же байта — `sub_633800` @ `0x633800`: `mov al, byte ptr [ecx+0x30]; ret`. [ДИЗ]

Контекст достаётся из тела виртуальным геттером `sub_538050` (`return *(this+0x18)`). [ДИЗ]

### 2.2 Кто дёргает флаг

| функция | vtable | что делает |
|---|---|---|
| `sub_5730C0` @ `0x5730C0` | `GameFormDetail::Selector` слот 1 | `SetActive(ctx, 1)` |
| `sub_572F80` @ `0x572F80` | `GameFormDetail::Selector` слот 3 | `SetActive(ctx, 1)` + то же для пассажира/водителя (`sub_515EE0`) |
| `sub_5720E0` @ `0x5720E0` | `GameFormDetail::Deselector` слот 1 | `SetActive(ctx, 0)` + `sub_567990()` |
| `sub_571F50` @ `0x571F50` | `GameFormDetail::Deselector` слот 3 | `SetActive(ctx, 0)` (+ для связанного тела), затем `sub_466550(dlg, {0,0,0,0,0})` — обнуление панели ранений — и `sub_567990()` |

Обе таблицы: `GameFormDetail::Selector` @ `0x693DCC`, `GameFormDetail::Deselector` @ `0x693E08`
(`vtables.tsv`). Прямых вызывающих у всех четырёх ноль — они зовутся только через vtable
(визитор). [ДАН: корпус]

### 2.3 Кто слушает событие 11 у ОТРЯДА

Это **не** тот же объект, что у техники. Слушатель отряда — класс `HumanIcons`
(`SpawnObserver` + `EntityObserver`, vtables `0x693814` / `0x693820`).
Обработчик сущностных событий — **`sub_570A30` @ `0x570A30`**, слот 1 второй vtable.

`case 11:` (псевдокод корпуса, поля подтверждены дизассемблером выше)

```c
ctx  = sub_538050(entity);                    // *(entity+0x18)
act  = sub_633800(ctx) != 0;                  // byte [ctx+0x30]
name = c_str( sub_52BD00( sub_5B23E0(entity) ) );  // *(entity+0x0C) + 4 == std::string sys_name
icon = sub_464B70( personIconMgr, entity );   // линейный поиск иконки по телу
sub_4668C0( icon, name, act );                // <-- запись состояния
```
[ВЫВ по Hex-Rays; все три геттера и `sub_4668C0` проверены дизассемблером]

`personIconMgr` = `*(sub_481B90() + 156)`, ленивый синглтон `sub_569D00`. [ВЫВ]

### 2.4 Запись состояния — `sub_4668C0` @ `0x4668C0`

```
0x004668c9  or   dword ptr [esi + 0x0c], 6   ; dirty-биты 2|4
0x004668cd  lea  ecx, [esi + 0x2c]
0x004668d0  call dword ptr [0x681810]        ; std::string::operator= (sys_name)
0x004668d9  mov  dword ptr [esi + 0x10], eax ; state  <-- ЭТО И ЕСТЬ «чёрно-белость»
0x004668de  ret  8
```
[ДИЗ]

Раскладка иконки совпадает с записью обновления из §1.2: `запись = icon + 0x0C`, тогда
`запись[+4] = icon+0x10 = state`, `запись[+0x20] = icon+0x2C = sys_name`. [ДИЗ]

### 2.5 Доставка до виджета

Запись кладётся в очередь монитора (`Monitor+0x7C`); её разбирает
**`sub_467800` @ `0x467800`** — слот 37 vtable `GameScreen::PersonIconMgr::Monitor`
(`0x685B64`), т.е. покадровый тик диалога. Тег команды лежит в `*(запись)`:

| тег | действие |
|---|---|
| 0 | `Monitor::OpenStrategy` |
| 1 | `Monitor::QuickCloseStrategy` |
| 2 | `Monitor::SlowCloseStrategy` (`sub_4637C0`) |
| 3 | **`sub_4682A0(запись+4)` — обновить содержимое монитора, в т.ч. портрет** |

[ВЫВ по Hex-Rays `sub_467800`; имена стратегий — из vtable-символов в корпусе]

### 2.6 Итоговая цепочка

```
клик по бойцу / Esc
  -> GameFormDetail::Selector::visit  (0x5730C0 / 0x572F80)
     GameFormDetail::Deselector::visit(0x5720E0 / 0x571F50)
       -> ActiveContext::SetActive     0x51F950   byte[ctx+0x30] = 1/0
          -> (если ИЗМЕНИЛСЯ) notify   0x50F660   событие 11
             -> HumanIcons::onEntityEvent 0x570A30  case 11
                -> Icon::setPortrait      0x4668C0  icon+0x10 = state, icon+0x0C |= 6
                   -> очередь монитора, тег 3
                      -> Monitor::tick    0x467800
                         -> PersonMonitor::refresh 0x4682A0
                            -> путь "…/portraits/<name>[_gray|_dead].tga"
                            -> Surface load (0x460010) -> widget "icon" setPicture
```

⚠️ `sub_51F950` шлёт событие **только при смене значения** — повторный `SetActive(ctx,1)`
на уже выделенном бойце портрет не трогает. [ДИЗ]

---

## 3. Файлы: они реально шипнуты

Шаблон пути подтверждён данными: в обоих наборах картинок лежит РОВНО тройка на каждого
из 13 нанимаемых героев. [ДАН]

`Data_unpacked/kdr_pictures/Pictures/Interface/Portraits/` (набор КДР, 248 файлов):

```
anna.tga  anna_gray.tga  anna_dead.tga
big_bob…  dinara…  husky…  jenny…  jerom…  job…  katrin…
mack_hero…  moru…  oilrill…  player…  tony…            (13 троек)
```

`Data_unpacked/datavz/Pictures/interface/Portraits/` (сток 1.62/1.64, 203 файла):

```
alin, arthur, bik14, bik22, charly, fich, katrin,
maxim, morgan, mortimer, newb, player, sintu          (13 троек)
```

Ни у одного `*_big`/`*_talk` (портреты диалога/инвентаря) варианта `_gray` нет — суффикс
относится ровно к 34×34 (КДР) / 38×43 (сток) аватаркам стопки отряда. [ДАН]

**Пиксельная проверка** (TGA type 2, без RLE):

| файл | размер | средняя насыщенность `max−min` | доля пикселей `r==g==b` |
|---|---|---|---|
| `kdr_pictures/…/Anna.tga` | 34×34, 24bpp | 29.8 | 0.24 |
| `kdr_pictures/…/Anna_gray.tga` | 34×34, 24bpp | **0.0** | **1.00** |
| `kdr_pictures/…/tony_gray.tga` | 34×34, 24bpp | — | **1.00** |
| `datavz/…/alin.tga` | 38×43, 24bpp | 23.1 | 0.008 |
| `datavz/…/alin_gray.tga` | 38×43, 24bpp | 14.0 | 0.008 |

Портреты КДР — **буквально в оттенках серого** (`r==g==b` на всех пикселях). Стоковые
`_gray` — не строгая серая шкала, а вручную приглушённый вариант. Это разная РИСОВКА, но
механизм один и тот же. [ДАН]

Есть и второе семейство `_gray` вне портретов — `pictures/interface/GameScreen/run_gray.tga`,
`sit_gray.tga`, `special_gray.tga`, `use_gray.tga`: там серая картинка — это второй
`static_image` кнопки режима, а не результат этой цепочки. Не путать. [ДАН]

---

## 4. Сколько состояний у портрета отряда

**Ровно три**, поле одно — `dword [icon+0x10]` (в записи обновления `запись[+4]`):

| state | суффикс | кто пишет |
|---|---|---|
| `0` | `_gray` | `sub_4668C0(icon, name, 0)` из `sub_570A30` case 11, когда `byte[ctx+0x30] == 0` |
| `1` | — (цветной) | то же место, когда `byte[ctx+0x30] == 1` |
| `2` | `_dead` | `sub_56E780` @ `0x56E780`: `sub_4668C0(icon, name, 2)`, вызывается из `sub_570A30` **case 6** (смерть) с `a3 == 1` |

[ДИЗ для сравнений в `sub_4682A0`; [ВЫВ] по Hex-Rays для источников значений]

`sub_4682A0` сравнивает только с 0 и 2; любое другое значение даёт цветной портрет. [ДИЗ]

«Ранен» отдельным состоянием портрета **не является** — здоровье рисуется другими
виджетами (`sub_4666D0` → `health`, `sub_466790`, шкала ранений `sub_466550` по
`head/body/hands/legs/electric/shock/flame`). [ВЫВ]

Начальное состояние при (пере)сборке стопки: `sub_56C440` @ `0x56C440` для каждого из 8
слотов пересчитывает всё поле иконки заново и в конце делает
`sub_4668C0(rec, sys_name, IsActive(ctx))` — т.е. **свежесозданная иконка сразу серая**,
если тело не выделено. [ВЫВ по Hex-Rays]

⚠️ Побочный вывод: полная пересборка (`sub_56C440`) считает state как `bool`, т.е. теряет
`_dead`. Значит `_dead` держится только до следующей пересборки стопки, либо порядок
событий это исключает. Не проверено. [ВЫВ]

---

## 5. Что происходит, когда не выделен НИКТО

Отдельного «пустого» состояния нет. Выделение одиночное: снятие выделения — это
`Deselector::visit` по ранее выделенному телу, `SetActive(ctx, 0)` → событие 11 →
`state = 0` → `_gray`. Итог: **все портреты стопки чёрно-белые**, ни один не цветной. [ВЫВ]

Дополнительно `sub_571F50` в том же вызове:
* `sub_466550(dlg, {0,0,0,0,0})` — обнуляет виджеты `head`/`body`/`hands`/`legs`/
  `electric`/`shock`/`flame` панели ранений;
* `sub_567990()` — общий сброс «ничего не выделено» (в порте это `Hud::sync`,
  см. `crates/kdgame/src/level/hud.rs:20`).

[ВЫВ по Hex-Rays]

---

## 6. Что это значит для порта (диагноз, не правка)

Механизм **уже реализован** в порте и даже правильно задокументирован:

* `crates/kdgame/src/level/hud.rs:340` — `enum PortraitState { Gray = 0, Normal = 1, Dead = 2 }`,
  дискриминанты совпадают с оригиналом;
* `crates/kdgame/src/level/hud.rs:387` — `portrait_path()` собирает ровно
  `"pictures/interface/portraits/" + sys_name + suffix + ".tga"`;
* `crates/kdgame/src/level/hud.rs:336` — комментарий прямо называет `off_6F2100`/`off_6F2104`.

Не хватает ровно ПРОВОДКИ. `crates/kdgame/src/level/scene.rs:5750`:

```rust
portrait: if placement.health.is_some_and(|health| health.current > 0) {
    crate::level::hud::PortraitState::Normal
} else {
    crate::level::hud::PortraitState::Dead
},
```

Строкой выше, в том же литерале структуры, уже вычислено `selected: self.selected == Some(index)`
(`scene.rs:5744`), но в ветку портрета оно не заходит. `PortraitState::Gray` во всём
`crates/` встречается только в `hud.rs` (определение + юнит-тесты) — рантайм его не
производит ни разу. Отсюда и «после Esc портрет не меняется вовсе».

Соответствие оригиналу: живой + выделен → `Normal`; живой + не выделен → `Gray`;
мёртвый → `Dead` (приоритет смерти над выделением — в оригинале выделить труп нельзя).

---

## 7. Адреса одним списком

| адрес | роль |
|---|---|
| `0x4682A0` | `PersonMonitor::refresh` — строит путь портрета, ЗДЕСЬ выбор `_gray`/`_dead` |
| `0x4683FB` | сама развилка по `state` (`sub eax,0` / `sub eax,2`) |
| `0x4668C0` | `Icon::setPortrait(name, state)` — `[icon+0x10] = state`, `[icon+0x0C] \|= 6` |
| `0x467800` | `PersonIconMgr::Monitor` слот 37 — тик, тег 3 → `sub_4682A0` |
| `0x570A30` | `HumanIcons::onEntityEvent` — слот 1 vtable `0x693820`; case 11 = выделение, case 6 = смерть |
| `0x56E780` | ставит `state = 2` (`_dead`) |
| `0x56C440` | полная пересборка стопки, начальное `state = IsActive` |
| `0x51F950` | `ActiveContext::SetActive` — `byte[ctx+0x30]`, шлёт событие `0x0B` только при смене |
| `0x633800` | `ActiveContext::IsActive` |
| `0x538050` | `Entity::getActiveContext` = `*(this+0x18)` |
| `0x5B23E0` / `0x52BD00` | `*(entity+0x0C)` / `+4` → `std::string sys_name` |
| `0x5730C0`, `0x572F80` | `GameFormDetail::Selector` (vtable `0x693DCC`) |
| `0x5720E0`, `0x571F50` | `GameFormDetail::Deselector` (vtable `0x693E08`) |
| `0x464B70` | поиск иконки по телу в `PersonIconMgr` |
| `0x685764` / `0x68576C` | строки `"_gray"` / `"_dead"` |
| `0x6F2100` / `0x6F2104` | указатели на них (`off_6F2100`, `off_6F2104`) |
| `0x686024` | `"pictures/interface/portraits/"` |
| `0x684F40` | `".tga"` |
