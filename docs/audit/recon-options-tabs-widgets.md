# OptionsScreen: виджет вкладки → запись `OptionsWrapper` → ключ конфига, и обе формулы

Дата: 2026-08-13. Разведка по `kdgame.exe` 1.64. Продолжение `recon-options-screen-apply.md`
(карту 25 слотов `OptionsUpdater` оттуда не переоткрываю, а достраиваю).

Разметка: **[ДИЗ]** — доказано дизассемблером (адрес + инструкции здесь же),
**[ДАН]** — доказано данными игры, **[ВЫВ]** — вывод из псевдокода Hex-Rays (гипотеза).

---

## 0. Как устроена связь «виджет → запись» — три звена

**[ДИЗ]** `~/.cache/kdr-recon/kdgame/index_src/_vtables/vtable_OptionsWrapper.c` — у
`OptionsWrapper` есть **собственная** vtable из 28 слотов (не путать с vtable
`OptionsUpdater` `0x68264C` из прошлого отчёта — там функции `0x409xxx/0x40Axxx`,
здесь `0x480xxx`):

```
slot 0  = 0x4089B0            (не сеттер)
slot 1..25 = сеттеры записей 0..24     <-- байтовое смещение слота = 4*(rec+1)
slot 26 = 0x47E740  геттер game.mark_path
slot 27 = 0x47E730  геттер game.mark_wave_front
```

Соответствие «слот `OptionsWrapper` ↔ запись» доказано **[ДИЗ]** смещениями, которые
пишет каждый сеттер: запись `i` живёт по `+4+12*i` (значение) / `+12+12*i` (флаг), см.
§4. Все шесть известных из прошлой разведки сеттеров попадают ровно на свои записи
(`sub_480740`→`+0x58`=rec7 gamma, `sub_480520`→`+0x70`=rec9, `sub_480660`→`+0x7C`=rec10,
`sub_480C50`→`+0x88`=rec11, `sub_480590`→`+0xA0`=rec13, `sub_480BD0`→`+0xAC`=rec14).

Три звена цепочки:

```
клик/перетаскивание виджета
  -> обработчик диалога (slot 12 = onCommand для слайдеров, slot 42 = для static)
  -> (**(dlg+84))->slot_k (значение)          // OptionsWrapper::setX  = ЗАПИСЬ i
  -> OptionsWrapper[i].newValue = value, dirtyNew = 1
  -> (по ok/cancel)  OptionsUpdater->slot_(i+1)(value)   // преобразование + запись в реестр
```

Дочерние диалоги: `Video` `sub_47D810`, `Audio` `sub_47C850`, `System` `sub_47D520`,
`Camera` `sub_47C9C0`; у всех `this+21` (байт `+0x54`) = указатель на `OptionsWrapper`,
виджеты идут с `this+22` (`+0x58`) **[ВЫВ]** (ctor'ы) + **[ДИЗ]** (обратные функции
читают ровно эти же поля).

---

## 1. Полная таблица 25 виджетов

Тип виджета: `sl` = slider, `st` = static (2 состояния).
«слот WR» — байтовое смещение в vtable `OptionsWrapper`, «сеттер» — функция в этом слоте.

| вкладка | виджет | поле диалога | тип | слот WR | сеттер | rec# | ключ конфига |
|---|---|---|---|---|---|---|---|
| Video | `shadows` | `+0x58` | sl | +24 | `sub_480DF0` | 5 | `system.video.shadowquality` |
| Video | `effects` | `+0x5C` | sl | +28 | `sub_480640` | 6 | `system.video.effectsquality` |
| Video | `gamma` | `+0x60` | sl | +32 | `sub_480740` | 7 | `system.video.gamma` |
| Video | `marks` | `+0x64` | st | +4 | `sub_4807C0` | 0 | `game.marks_on_walls` |
| Video | `lights` | `+0x68` | st | +8 | `sub_480620` | 1 | `game.dynamic_lights` |
| Video | `environment` | `+0x6C` | st | +12 | `sub_480720` | 2 | `game.environment` |
| Audio | `voices` | `+0x58` | sl | +36 | `sub_481180` | 8 | `game.sound.voicesvol` |
| Audio | `ambient` | `+0x5C` | sl | +40 | `sub_480520` | 9 | `game.sound.ambientvol` |
| Audio | `effects` | `+0x60` | sl | +44 | `sub_480660` | 10 | `game.sound.effectsvol` |
| Audio | `music` | `+0x64` | sl | +48 | `sub_480C50` | 11 | `game.sound.musicvol` |
| System | `anima` | `+0x58` | sl | +52 | `sub_480570` | 12 | `game.anispeed` |
| System | `camera` | `+0x5C` | sl | +56 | `sub_480590` | 13 | `game.camera_speed` |
| System | `mouse` | `+0x60` | sl | +60 | `sub_480BD0` | 14 | `system.input.sensitivity` |
| System | **`path`** | `+0x64` | st | +16 | `sub_480D10` | **3** | **`game.mark_path`** |
| System | **`hexgrid`** | `+0x68` | st | +20 | `sub_4807A0` | **4** | **`game.mark_wave_front`** (+ ещё 2 ключа, §5) |
| Camera | `enemy_movement` | `+0x58` | st | +64 | `sub_4806F0` | 15 | `game.hidden_movement.enemy_related.move` |
| Camera | `enemy_fire` | `+0x5C` | st | +84 | `sub_4806C0` | 20 | `game.hidden_movement.enemy_related.shoot` |
| Camera | `neutral_movement` | `+0x60` | st | +68 | `sub_480CE0` | 16 | `game.hidden_movement.neutral_related.move` |
| Camera | `neutral_fire` | `+0x64` | st | +88 | `sub_480CB0` | 21 | `game.hidden_movement.neutral_related.shoot` |
| Camera | `ally_movement` | `+0x68` | st | +72 | `sub_4804F0` | 17 | `game.hidden_movement.friend_related.move` |
| Camera | `ally_fire` | `+0x6C` | st | +92 | `sub_4804C0` | 22 | `game.hidden_movement.friend_related.shoot` |
| Camera | `civilian_movement` | `+0x70` | st | +76 | `sub_4805E0` | 18 | `game.hidden_movement.civilian_humans_traders.move` |
| Camera | `civilian_fire` | `+0x74` | st | +96 | `sub_4805B0` | 23 | `game.hidden_movement.civilian_humans_traders.shoot` |
| Camera | `vehicle_movement` | `+0x78` | st | +80 | `sub_480E40` | 19 | `game.hidden_movement.civilian_vehicles.move` |
| Camera | `vehicle_fire` | `+0x7C` | st | +100 | `sub_480E10` | 24 | `game.hidden_movement.civilian_vehicles.shoot` |

### 1.1 Чем доказана каждая строка

**Имена виджетов → поля диалога** — **[ВЫВ]** ctor'ы (`sub_48A730(this,"<имя>")` в порядке
присваивания полей):

```
Video  (0x47D810): +22 shadows, +23 effects, +24 gamma, +25 marks, +26 lights, +27 environment
Audio  (0x47C850): +22 voices, +23 ambient, +24 effects, +25 music
System (0x47D520): +22 anima, +23 camera, +24 mouse, +25 path, +26 hexgrid
Camera (0x47C9C0): +22 enemy_movement, +23 enemy_fire, +24 neutral_movement, +25 neutral_fire,
                   +26 ally_movement, +27 ally_fire, +28 civilian_movement, +29 civilian_fire,
                   +30 vehicle_movement, +31 vehicle_fire
```

(индекс поля `n` = байт `4*n`; `+22` = `+0x58`).

**Поле диалога → слот `OptionsWrapper`** — **[ВЫВ]** обработчики (тела короткие, читаются
однозначно; проверены крест-накрест обратными функциями §3, которые **[ДИЗ]** трогают те
же самые поля с теми же ключами):

- `OptionsScreen::Video::onCommand` = `sub_47F5F0`: `+88→слот+24`, `+92→+28`, `+96→+32`.
- `OptionsScreen::Video` slot42 = `sub_47F990`: `+100→+4`, `+104→+8`, `+108→+12`.
- `OptionsScreen::Audio::onCommand` = `sub_47F410`: `+88→+36`, `+92→+40`, `+96→+44`, `+100→+48`.
- `OptionsScreen::System::onCommand` = `sub_47F580`: `+88→+52`, `+92→+56`, `+96→+60`.
- `OptionsScreen::System` slot42 = `sub_47F930`: `+100→+16` (**`path`→`mark_path`**),
  `+104→+20` (**`hexgrid`→`mark_wave_front`**).
- `OptionsScreen::Camera` slot42 = `sub_47F7C0`: линейный поиск виджета в массиве
  `this+22 … this+31`, затем `switch` по индексу `0..9` → слоты
  `+64, +84, +68, +88, +72, +92, +76, +96, +80, +100`.

**Слот → ключ** — **[ДИЗ]**: слот `OptionsWrapper` = запись (§4, смещения) → слот
`OptionsUpdater` `+4+4*rec` → строка ключа, `push`-нутая перед `sub_48FC80/48FFC0`
(адреса строк вытащены из PE, §2.3).

### 1.2 Ответ на две неоднозначные строки

- **`System/path` = `game.mark_path`**, **`System/hexgrid` = `game.mark_wave_front`.**
  Двойное доказательство: (а) прямое — `sub_47F930` шлёт `+100`(`path`) в слот `+16`
  (= rec3 = `mark_path`), `+104`(`hexgrid`) в `+20` (= rec4 = `mark_wave_front`);
  (б) обратное **[ДИЗ]** `sub_47FED0`: `0x47FF97 call [eax+0x68]` (слот-геттер +104 =
  `mark_path`) → `0x47FFA5 call 0x4BC060` с `ecx = [esi+0x64]` (виджет `path`);
  `0x47FFAF call [eax+0x6C]` (геттер +108 = `mark_wave_front`) → `ecx = [esi+0x68]`
  (виджет `hexgrid`).
- **Порядок десяти галок `Camera`** — см. таблицу. Схема: `ally` = `friend_related`,
  `civilian` = `civilian_humans_traders`, `vehicle` = `civilian_vehicles`; `_movement` =
  `.move`, `_fire` = `.shoot`. Обратное подтверждение **[ДИЗ]** `sub_47FDB0` (порядок
  «поле → строка ключа» построчно):

```
0x47FDB1 push 0x6827BC ("...enemy_related.move")               -> ecx=[esi+0x58] enemy_movement
0x47FDC9 push 0x68289C ("...enemy_related.shoot")              -> ecx=[esi+0x5C] enemy_fire
0x47FDDF push 0x6827E4 ("...neutral_related.move")             -> ecx=[esi+0x60] neutral_movement
0x47FDF5 push 0x6828C8 ("...neutral_related.shoot")            -> ecx=[esi+0x64] neutral_fire
0x47FE0B push 0x682810 ("...friend_related.move")              -> ecx=[esi+0x68] ally_movement
0x47FE21 push 0x6828F4 ("...friend_related.shoot")             -> ecx=[esi+0x6C] ally_fire
0x47FE37 push 0x68283C ("...civilian_humans_traders.move")     -> ecx=[esi+0x70] civilian_movement
0x47FE4D push 0x682920 ("...civilian_humans_traders.shoot")    -> ecx=[esi+0x74] civilian_fire
0x47FE63 push 0x682870 ("...civilian_vehicles.move")           -> ecx=[esi+0x78] vehicle_movement
0x47FE79 push 0x682954 ("...civilian_vehicles.shoot")          -> ecx=[esi+0x7C] vehicle_fire
```

(строки прочитаны из PE по этим VA, см. §2.3 — **[ДИЗ]**).

---

## 2. Формулы: положение ползунка ↔ значение ключа

### 2.0 Диапазон ползунка — строго `0.0 … 1.0`

**[ДИЗ]** `sub_4BD980` (`Slider::setValue`, `__thiscall(float)`), поля виджета:
`+0x40` = **значение (float)**, `+0x44` = **шаг квантования (float)**.

```
0x4BD98D movss xmm2,[edi+0x44]        ; step
0x4BD992 comiss xmm2, xmm3(0)
0x4BD995 jbe 0x4BD9F9                 ; step<=0 -> значение НЕ меняется вообще
0x4BD99C divss xmm1, xmm2             ; q = v/step
0x4BD9A0 cvttss2si eax, xmm1          ; n = trunc(q)
0x4BD9AB subss  xmm1, xmm0            ; frac = q - n
0x4BD9AF comiss xmm1, [0x682ab4]      ; frac > 0.5 ?
0x4BD9B6 jbe .. ; 0x4BD9B8 inc eax    ;   да -> n++   (ровно 0.5 округляет ВНИЗ)
0x4BD9C3 mulss xmm0, xmm2             ; x = n*step
0x4BD9CA/0x4BD9D1/0x4BD9DD            ; if (x > 1.0) x = 1.0
0x4BD9E7/0x4BD9F1                     ; if (!(x > 0.0)) x = 0.0
0x4BD9F6 mov [edi+0x40], eax          ; значение
0x4BD9FE.. rect = getRect(); knob_px = cvttss2si((rect.right-rect.left) * value)
```

⇒ **значение ползунка — float, зажатый в `[0,1]` и квантованный к кратным `step`**;
пиксели — производная величина (`trunc(ширина * value)`), не хранилище.

**[ДИЗ]** `sub_4BD950` (`Slider::setStep`, `__thiscall(float)`): `[ecx+0x44] = step;
sub_4BD980([ecx+0x40])` — установка шага немедленно переквантовывает текущее значение.

**[ДАН]** `slide_step` из таблицы (`Video.txt`: `shadows` 0.1, `gamma` 0.3, `effects` —
пусто; в `System.txt`/`Audio.txt`/`Camera.txt` колонки `slide_step` вообще нет) —
**мёртвый параметр для экрана настроек**: каждый ctor диалога заканчивается вызовом своей
обратной функции **[ВЫВ]** (`sub_47D810→sub_47FFE0`, `sub_47C850→sub_47FCD0`,
`sub_47D520→sub_47FED0`, `sub_47C9C0→sub_47FDB0`), а та первым делом **[ДИЗ]** зовёт
`sub_4BD950` с жёстко зашитой константой, затирая табличную. Реальные шаги:

| ползунок | шаг из кода | инструкция |
|---|---|---|
| `gamma` | `0x3CCCCCCD` = **0.025** | `0x47FFEB mov dword [esp], 0x3ccccccd` |
| `effects` (Video) | `0x3CCCCCCD` = **0.025** | `0x480022` |
| `shadows` | `0x3E2AAAAB` = **0.16666667** (=1/6) | `0x480047` |
| `voices/ambient/effects/music` | `0x3C23D70A` = **0.01** | `sub_47FCD0`, 4 раза **[ВЫВ]** |
| `mouse`, `camera`, `anima` | `0x3A83126F` = **0.001** | `0x47FEDB`, `0x47FF1A`, `0x47FF59` |

### 2.1 Константы (все прочитаны из PE — **[ДИЗ]**)

```
[0x682ab4] = 0x3F000000 = 0.5
[0x682ab8] = 0x40400000 = 3.0
[0x682abc] = 0x40900000 = 4.5
[0x682ac0] = 0x40C00000 = 6.0
[0x682ac4] = 0x42C80000 = 100.0
[0x6822ec] = 0x3C23D70A = 0.009999999776482582
[0x682108] = 0x3EAAAAAB = 0.3333333432674408
[0x68210c] = 0x3F800000 = 1.0
[0x688a3c] = 0x3E2AAAAB = 0.1666666716337204
[0x688a40] = 0x3E638E39 = 0.2222222238779068
```

### 2.2 Таблица формул

`p` — положение ползунка (`0..1`, кратно шагу), `v` — значение ключа в реестре/файле.

| ползунок | ключ | тип в реестре | ПРЯМАЯ `p → v` | ОБРАТНАЯ `v → p` | эфф. диапазон `v` |
|---|---|---|---|---|---|
| `gamma` | `system.video.gamma` | float | `v = p * 3.0` | `p = v * 0.33333334` | 0 … 3.0 (41 позиция, шаг 0.075) |
| `effects` (Video) | `system.video.effectsquality` | float | `v = p` (без преобразования) | `p = v` | 0 … 1.0 (41 позиция) |
| `shadows` | `system.video.shadowquality` | **int** | `v = (int)trunc(p * 6.0)` | `p = (float)v * 0.16666667` | 0 … 6 (7 позиций) |
| `voices` | `game.sound.voicesvol` | **int** | `v = (int)trunc(p * 100.0)` | `p = (float)v * 0.01` | 0 … 100 (101 позиция) |
| `ambient` | `game.sound.ambientvol` | **int** | `v = (int)trunc(p * 100.0)` | `p = (float)v * 0.01` | 0 … 100 |
| `effects` (Audio) | `game.sound.effectsvol` | **int** | `v = (int)trunc(p * 100.0)` | `p = (float)v * 0.01` | 0 … 100 |
| `music` | `game.sound.musicvol` | **int** | `v = (int)trunc(p * 100.0)` | `p = (float)v * 0.01` | 0 … 100 |
| `mouse` | `system.input.sensitivity` | float | `v = p * 6.0 + 0.5` | `p = (v - 0.5) * 0.16666667` | 0.5 … 6.5 (1001 позиция) |
| `camera` | `game.camera_speed` | float | `v = clamp01(p) * 4.5 + 0.5` | `p = (v - 0.5) * 0.22222222` | 0.5 … 5.0 |
| `anima` | `game.anispeed` | float | `v = clamp01(p) * 4.5 + 0.5` | `p = (v - 0.5) * 0.22222222` | 0.5 … 5.0 |

Формула `x*4.5+0.5` из брифа **подтверждена дизассемблером** — и она относится к **двум**
ползункам: `game.camera_speed` (`sub_409DD0`) и `game.anispeed` (`sub_409D70`), тела
побайтово идентичны с точностью до ключа и глобалов.

### 2.3 Прямые формулы — инструкции

Все прямые преобразования живут **в слотах `OptionsUpdater`** (то есть срабатывают по
`ok`/`cancel`), а не в сеттерах `OptionsWrapper`. Исключение — пять «немедленных» настроек
из §5 прошлого отчёта: они дублируют то же преобразование inline, чтобы применить эффект
к движку сразу (см. §5 ниже).

```
; rec7 gamma -- 0x409FC0                                        [ДИЗ]
0x409FC8  mulss xmm0, [0x682ab8]        ; * 3.0
0x409FD6  push 0x68277c                 ; "system.video.gamma"
0x409FE0  call 0x48ffc0                 ; float-писатель реестра
0x409FF2  call 0x4acda0                 ; применить гамма-рампу

; rec6 effectsquality -- 0x409EC0                               [ДИЗ]
0x409ED5  movss [eax+0x18], xmm0        ; в объект движка КАК ЕСТЬ
0x409EDF  push 0x682760                 ; "system.video.effectsquality"
0x409EE4  call 0x48ffc0                 ; float, без единого mulss

; rec5 shadowquality -- 0x40A230                                [ДИЗ]
0x40A238  mulss xmm0, [0x682ac0]        ; * 6.0
0x40A240  cvttss2si eax, xmm0           ; ТРУНКАЦИЯ к нулю
0x40A245  push 0x682744                 ; "system.video.shadowquality"
0x40A24A  call 0x48fc80                 ; int-писатель
0x40A252  call 0x451680

; rec8/9/10/11 громкости -- 0x40A2A0 / 0x409D30 / 0x409EF0 / 0x40A0E0   [ДИЗ]
mulss xmm0, [0x682ac4]  (=100.0) ; cvttss2si eax, xmm0 ; push "<ключ>" ; call 0x48fc80
   ключи: 0x682248 voicesvol, 0x68221c ambientvol, 0x682204 effectsvol, 0x682234 musicvol
   и (кроме voicesvol) применение к движку сырым p: call 0x40CD30 / 0x40CD60 / 0x40CF50

; rec14 sensitivity -- 0x40A090                                 [ДИЗ]
0x40A098  mulss xmm0, [0x682ac0]        ; * 6.0
0x40A0A6  addss xmm0, [0x682ab4]        ; + 0.5
0x40A0B3  push 0x6827a0                 ; "system.input.sensitivity"
0x40A0BD  call 0x48ffc0                 ; float
0x40A0D5  call 0x4ad680                 ; применить (ecx = [0x70da34])

; rec12 anispeed -- 0x409D70   (rec13 camera_speed -- 0x409DD0 идентична) [ДИЗ]
0x409D78  xorps  xmm0, xmm0
0x409D7B  comiss xmm0, xmm1
0x409D7E  ja  0x409D90                  ; p < 0  -> взять 0.0
0x409D80  movss xmm0, [0x68210c]        ; 1.0
0x409D88  comiss xmm1, xmm0
0x409D8B  ja  0x409D90                  ; p > 1  -> взять 1.0
0x409D8D  movaps xmm0, xmm1
0x409D90  mulss xmm0, [0x682abc]        ; * 4.5
0x409D99  addss xmm0, [0x682ab4]        ; + 0.5
0x409DA6  push 0x682790                 ; "game.anispeed"     (0x68226c для camera_speed)
0x409DAB  movss [0x70c378], xmm0        ; глобалы движка       (0x6f1008 / 0x6f1004)
0x409DB3  movss [0x6f1eac], xmm0
0x409DBB  call 0x48ffc0                 ; float
```

⚠️ У `anispeed`/`camera_speed` clamp `[0,1]` **встроен в апдейтер** — единственные две
настройки, где он есть дважды (ползунок и так зажат). У `sensitivity`, `gamma`,
`shadowquality`, громкостей clamp'а в апдейтере нет.

### 2.4 Обратные формулы — инструкции

**Video, `sub_47FFE0`** **[ДИЗ]**:

```
0x47FFE8 ecx=[esi+0x60] (gamma)   ; step=0.025
0x47FFF7 push 0x68277c "system.video.gamma" ; call 0x48F3F0 (float-геттер)
0x480001 fstp [ebp-4]             ; <-- FPU-возврат (ловушка №8 шпаргалки)
0x480009 mulss xmm0, [0x682108]   ; * 0.33333334
0x480019 call 0x4bd980            ; setValue

0x48001F ecx=[esi+0x5C] (effects) ; step=0.025
0x48002E push 0x682760 ; call 0x48F3F0
0x480038 fstp dword [esp]         ; БЕЗ умножения -- значение = позиция
0x48003E call 0x4bd980

0x480044 ecx=[esi+0x58] (shadows) ; step=0.16666667
0x480053 push 0x682744 ; call 0x48F550  (int-геттер!)
0x480064 cvtdq2ps xmm0, xmm0
0x480067 mulss xmm0, [0x688a3c]   ; * 0.16666667
0x480074 call 0x4bd980

0x480079/0x48008F/0x4800A5: int-геттеры marks_on_walls / dynamic_lights / environment
                            -> call 0x4bc060 с ecx = [esi+0x64] / [esi+0x68] / [esi+0x6C]
```

**System, `sub_47FED0`** **[ДИЗ]**:

```
0x47FED8 ecx=[esi+0x60] (mouse)  step=0.001 ; key 0x6827a0 sensitivity (float)
0x47FEF9 subss xmm0, [0x682ab4]  ; - 0.5
0x47FF04 mulss xmm0, [0x688a3c]  ; * 0.16666667
0x47FF17 ecx=[esi+0x58] (anima)  step=0.001 ; key 0x682790 anispeed (float)
0x47FF38 subss xmm0, [0x682ab4]  ; - 0.5
0x47FF43 mulss xmm0, [0x688a40]  ; * 0.22222222
0x47FF56 ecx=[esi+0x5C] (camera) step=0.001 ; key 0x68226c camera_speed (float)
0x47FF77 subss / 0x47FF82 mulss [0x688a40]
0x47FF94 геттеры-слоты wrapper +0x68/+0x6C -> статики [esi+0x64] / [esi+0x68]
```

**Audio, `sub_47FCD0`** **[ВЫВ]** (тело тривиально и структурно совпадает с уже
дизассемблированными соседями; константа `0.01` = `[0x6822ec]` подтверждена **[ДИЗ]** в
сеттерах `sub_480520/0x480541`, `sub_480660/0x480681`, `sub_480C50/0x480C74`):

```
для каждой из voices/ambient/effects/music:
   setStep(0.01); v = getInt("<ключ>"); setValue((float)v * 0.01)
```

**Camera, `sub_47FDB0`** **[ДИЗ]** — 10 раз `getInt(ключ)` → `sub_4BC060(state)`, см. §1.2.

Бонус **[ДИЗ]**: `sub_47FEA0` — «пересинхронизировать все четыре вкладки» (зовёт
`sub_47FFE0/47FCD0/47FED0/47FDB0` с `ecx` из `[esi+0x54/0x58/0x5C/0x60]`); в `cancel`
(`sub_47EFE0`) те же четыре вызова развёрнуты по месту.

---

## 3. Виджеты: что именно они хранят

### 3.1 `slider`

**[ДИЗ]** (§2.0). Поля: `+0x40` значение `float ∈ [0,1]`, `+0x44` шаг `float`.
Значение всегда кратно шагу (округление к ближайшему, ровно `.5` — вниз), зажато в `[0,1]`.
Если шаг `<= 0`, `setValue` **молча ничего не делает** — поэтому порядок
`setStep(); setValue()` в обратных функциях обязателен.
Отдаёт значение обработчику через поле `+0x40`: **[ВЫВ]** `sub_47F5F0/47F410/47F580`
передают в сеттер `OptionsWrapper` ровно `*(widget + 64)`.
Пиксельная позиция бегунка — производная: `trunc((rect.right-rect.left) * value)`,
`0x4BDA1E mulss xmm0,[edi+0x40]; 0x4BDA23 cvttss2si` **[ДИЗ]**. Ширина региона всех
ползунков экрана **[ДАН]** = `402-272 = 130` px.

### 3.2 `static` с `static_states = 2`

**[ДИЗ]** `sub_4BC060` (`Static::setState`, `__thiscall(int)`):

```
0x4BC063 eax = [ecx+0x44] - [ecx+0x40]; sar eax,2   ; количество состояний = (end-begin)/4
0x4BC06F cmp edx, eax ; jae -> выход БЕЗ изменений  ; индекс вне диапазона игнорируется
0x4BC076 mov [ecx+0x4C], edx                        ; <-- ХРАНИЛИЩЕ: индекс состояния, int
0x4BC079 mov eax, [eax + edx*4] ; 0x4BC07C mov [ecx+0x18], eax  ; текущая картинка
```

⇒ static хранит **int-индекс состояния** в `+0x4C` (для `static_states=2` это `0` или `1`),
а `+0x40/+0x44` — вектор картинок (`static_image0`, `static_image1`), `+0x18` — активная.
Флоатов в галке нет вообще.

**[ВЫВ]** обработчик клика (`sub_47F990`/`sub_47F930`/`sub_47F7C0`, все три одинаковы):

```
if (*(widget + 80) == 3) {          // +0x50 -- код типа/события виджета, значение 3
    widget->setState(*(widget+76) == 0);        // ИНВЕРСИЯ текущего состояния
    ... wrapper->setX(*(widget+76) != 0);       // в сеттер уходит УЖЕ НОВОЕ состояние, как bool
}
```

⚠️ Смысл `+0x50 == 3` не проверен (см. UNRESOLVED-1).

### 3.3 Что кладётся в запись `OptionsWrapper` — всегда float

**[ДИЗ]** шаблон сеттера-галки (все 15 штук байт-в-байт одинаковы, меняются только
смещения), пример `sub_4807C0` (rec0):

```
0x4807C3 movzx eax, byte ptr [ebp+8]   ; аргумент -- БАЙТ (bool)
0x4807C7 movd  xmm0, eax
0x4807CB cvtdq2ps xmm0, xmm0           ; -> 0.0f / 1.0f
0x4807CE mov byte ptr [ecx+0xC], 1     ; dirtyNew
0x4807D2 movss [ecx+4], xmm0           ; newValue
0x4807D7 ret 4
```

⇒ **в записи `OptionsWrapper` значение всегда `float`**, даже для галок; и **всегда в
«ползунковых» единицах** (`0..1`), а не в единицах ключа конфига. Это и делает `Revert`
корректным: бэкапы `oldValue` пяти «немедленных» настроек тоже пересчитаны в единицы
ползунка (`gamma`: `cfg*0.33333334`; громкости: `cfg_int*0.01`; `sensitivity`:
`(cfg-0.5)*0.16666667` — `0x480C1B subss [0x682ab4]`, `0x480C2F mulss [0x688a3c]`).

Смещения записей, подтверждённые сеттерами **[ДИЗ]** (значение/флаг):
`+4/+0xC` rec0, `+0x10/+0x18` rec1, `+0x1C/+0x24` rec2, `+0x28/+0x30` rec3,
`+0x34/+0x3C` rec4, `+0x40/+0x48` rec5, `+0x4C/+0x54` rec6, `+0x58/+0x60` rec7,
`+0x64/+0x6C` rec8, `+0x70/+0x78` rec9, `+0x7C/+0x84` rec10, `+0x88/+0x90` rec11,
`+0x94/+0x9C` rec12, `+0xA0/+0xA8` rec13, `+0xAC/+0xB4` rec14, `+0xB8/+0xC0` rec15,
`+0xC4/+0xCC` rec16, `+0xD0/+0xD8` rec17, `+0xDC/+0xE4` rec18, `+0xE8/+0xF0` rec19,
`+0xF4/+0xFC` rec20, `+0x100/+0x108` rec21, `+0x10C/+0x114` rec22, `+0x118/+0x120` rec23,
`+0x124/+0x12C` rec24 — ровно `+4+12*i` / `+12+12*i`, как и в прошлом отчёте.

---

## 4. Галки: значение в конфиге — int `0`/`1`

**Подтверждено [ДИЗ].** Все 15 «галочных» слотов `OptionsUpdater` устроены одинаково:

```
0x4806.. movzx eax, byte ptr [ebp+8]   ; 0 или 1
         push eax
         push <адрес строки ключа>
         call 0x48fc80                 ; INT-писатель реестра (не 0x48ffc0!)
```

Пример целиком, `0x409CF0` (`friend_related.shoot`):
`0x409CF3 movzx eax, byte [ebp+8]; 0x409CF7 push eax; 0x409CF8 push 0x6828f4;
0x409CFD call 0x48fc80`.

`sub_48FC80` — int-ветка реестра ⇒ в `system.cfg` уходит `%s "%d"\n`, то есть
`game.hidden_movement.friend_related.shoot "1"`. **Float в галках не участвует нигде,
кроме промежуточного хранения в `OptionsWrapper`** (§3.3), и обратно читается int-геттером
`sub_48F550`. Диапазон строго `{0,1}`: источник — `*(widget+76) != 0`, то есть `bool`.

---

## 5. Три находки, которых бриф не ожидал

### 5.1 Галка `hexgrid` пишет ТРИ ключа, а не один

**[ДИЗ]** слот rec4 (`0x40A000`):

```
0x40A004 movzx esi, byte [ebp+8]
0x40A009 push 0x682708   ; "game.mark_wave_front"
0x40A014 push 0x682720   ; "game.mark_exit_zone"
0x40A01F push 0x682734   ; "game.mark_lands"
         (три раза call 0x48fc80 с одним и тем же esi)
0x40A029 mov ecx,[0x70be2c]; call [eax+4]    ; толчок движку
```

Строки прочитаны из PE. То есть одна галка «сетка» синхронно включает/выключает
подсветку волнового фронта, зоны выхода и «земель». Обратно (`sub_47FED0` через геттер
`sub_47E730`) читается **только** `game.mark_wave_front` — рассинхрон трёх ключов в файле
экран не покажет.

Для сравнения, rec3 (`0x40A200`, `path`) пишет один ключ `game.mark_path` (`0x6826f8`)
и делает тот же толчок движку `[0x70be2c]->slot+4`.

### 5.2 Громкости теряют единицу и в ПРЯМОМ направлении, не только в `cancel`

Прошлый отчёт нашёл потерю `−1` на откате. **[ДИЗ]+[ДАН]** она есть и на обычном
применении: позиция ползунка = `n * 0.01f` (float32), в конфиг уходит
`trunc(pos * 100.0f)`. Механический пересчёт в float32 для `n = 0..100` даёт `cfg != n`
для **22 значений**: `5, 10, 15, 20, 23, 27, 30, 40, 43, 46, 49, 53, 54, 59, 60, 67, 73,
80, 86, 92, 98, 99` (везде на 1 меньше). ⇒ оригинал физически не может записать в
`game.sound.*vol` значение 5, 10, 15 …; поставив ползунок на 5-е деление и переоткрыв
экран, игрок увидит 4-е. Порт обязан считать в `f32` и усекать, а не округлять.

Тот же пересчёт для `shadowquality` (`trunc(n*0.16666667f * 6.0f)`, `n=0..6`) и для
`gamma` (`p*3` → `*0.33333334` → квантование шагом 0.025) расхождений **не** даёт —
там round-trip точен.

### 5.3 `voicesvol` — единственная громкость без немедленного применения

Подтверждает асимметрию из §5.1 прошлого отчёта, теперь с причиной: **[ДИЗ]** сеттер
`sub_481180` — это чистые `movss [ecx+0x64], xmm0; mov byte [ecx+0x6C], 1` (три
инструкции), тогда как `sub_480520/480660/480C50` дополнительно зовут
`sub_40CD30/40CD60/40CF50`. И в самом слоте `0x40A2A0` (voicesvol) после записи в реестр
тоже нет вызова движка — в отличие от трёх остальных громкостей. ⇒ громкость голосов
меняется только при следующем перечитывании настройки движком.

---

## 6. Сухой остаток для порта

```
Slider  { value: f32 in [0,1], step: f32 }
   set_step(s)  { step = s; set_value(value) }
   set_value(v) { if step <= 0 { return }
                  let q = v/step; let mut n = trunc(q) as i32;
                  if (q - n as f32) > 0.5 { n += 1 }
                  let mut x = n as f32 * step;
                  if x > 1.0 { x = 1.0 }
                  if !(x > 0.0) { x = 0.0 }
                  value = x }
   knob_px = trunc((rect.w) as f32 * value)

Static  { state: i32 }         // 0/1 при static_states = 2
   клик: state = (state == 0) as i32; dialog -> wrapper.set(rec, state != 0)

OptionsWrapper[rec] .new_value : f32   // ВСЕГДА в единицах ползунка (0..1), галка = 0.0/1.0

прямая (в OptionsUpdater, срабатывает по ok/cancel):
   gamma            cfg_f = p * 3.0
   effectsquality   cfg_f = p
   shadowquality    cfg_i = trunc_f32(p * 6.0)
   *vol (4 шт.)     cfg_i = trunc_f32(p * 100.0)
   sensitivity      cfg_f = p * 6.0 + 0.5
   anispeed         cfg_f = clamp01(p) * 4.5 + 0.5
   camera_speed     cfg_f = clamp01(p) * 4.5 + 0.5
   галки (15 шт.)   cfg_i = p as u8 (0/1)
   hexgrid пишет 3 ключа: mark_wave_front, mark_exit_zone, mark_lands

обратная (перед показом вкладки и по cancel):
   gamma            step 0.025 ; p = cfg_f * 0.33333334
   effectsquality   step 0.025 ; p = cfg_f
   shadowquality    step 1/6   ; p = cfg_i as f32 * 0.16666667
   *vol             step 0.01  ; p = cfg_i as f32 * 0.01
   sensitivity      step 0.001 ; p = (cfg_f - 0.5) * 0.16666667
   anispeed         step 0.001 ; p = (cfg_f - 0.5) * 0.22222222
   camera_speed     step 0.001 ; p = (cfg_f - 0.5) * 0.22222222
   галки                       ; state = cfg_i (напрямую, без сравнения с нулём)
```

---

## 7. UNRESOLVED

**UNRESOLVED-1 — смысл `*(widget + 80) == 3`** в трёх обработчиках static'ов
(`sub_47F990`, `sub_47F930`, `sub_47F7C0`). Похоже на код типа виджета либо на код
события мыши (`3` = «клик отпущен»?). Не проверено: поле `+0x50` в ctor виджета
(`sub_48A730` → фабрика по таблице `.txt`) и разбор колонки `type`.
Следующий лид: `search_code(pattern="\\+ (80|20)\\)", path_filter="^seg_004B")` по классу
виджета (`sub_4BC060` живёт в `0x4BC000`-окрестности, статики и слайдеры — соседние классы).

**UNRESOLVED-2 — где ползунок получает значение от мыши.** Формулу «пиксель → value»
(обратную к `knob_px = trunc(w * value)`) я не искал: обработчик перетаскивания не
входил в вопрос. Для оракула это важно (округление при перетаскивании), лид —
`sub_4BA8C0` (двигает бегунок) и класс, чей vtable-слот `+0x54` возвращает rect.

**UNRESOLVED-3 — `sub_47FCD0` (Audio) не дизассемблирован**, взят по псевдокоду.
Риск низкий: все четыре константы (`0.01`) подтверждены [ДИЗ] в парных сеттерах и в
паре Video/System дизассемблированных функций, структура тела совпадает. Если оракул
разойдётся именно на аудио — начинать отсюда (`0x47FCD0`, 221 байт).
