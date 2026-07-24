# StartUp.exe → Rust: кроссплатформенный порт лаунчера + переиспользуемый toolkit скинованных окон

_Дизайн-спека. Дата: 2026-07-24. Автор-сессия: kdr. Статус: согласован пользователем (ждёт финального ревью спеки перед `writing-plans`)._

> Канонический флоу модуля: `docs/00-canonical-module-flow.md`. Мастер-план: `docs/current.md`.
> Это **первый executable** порта и **первый компонент, вводящий оконный/2D-рендер-стек**.

---

## 1. Цель и рамки

Сделать **полную функциональную копию `StartUp.exe`** — data-driven скинованного лаунчера КДР:
окно нестандартной формы, битмап-скин, кнопки-хотспоты с 4 состояниями и звуками, динамическое
слайдшоу фоновых картинок, панель «подсказки дня», запуск Options/игры/URL — **читая ШТАТНЫЙ
`Launcher/profile.lsf` и ассеты из `Launcher/`**.

Порт **функциональный, кроссплатформенный (Win/Mac/Linux), pure safe Rust** (`#![forbid(unsafe_code)]`
в логике), НЕ байт-в-байт Win32/GDI. Фиделити — к **результату** (выглядит и ведёт себя как оригинал),
не к реализации.

### Явные решения пользователя (2026-07-24)
1. **Полная копия**: форма окна, звуки, слайдшоу, запуск options/игры — всё воспроизводим.
2. **Реестр не трогаем**: вместо записи в реестр — извлечь все ключи и генерировать рядом импортируемый
   `.reg`; по умолчанию реестр чист; read-side install-check адаптируем. Мотив: реестр только под Windows,
   а цель — кроссплатформенность.
3. **Свой механизм скинованных окон**, не переиспользование движка и не порт Win32 байт-в-байт.
   Спроектировать **переиспользуемо**, чтобы позже на нём же собрать аналог `poweroflawenc`
   (эмулятор внутриигрового журнала), не завязываясь на Qt.
4. **Рендер-стек: `winit` + `softbuffer` + свой CPU-блиттер** (pure Rust).
5. **Оракл без Frida**: golden-парсер против штатного `profile.lsf` + визуальный PNG-гейт против
   скриншота оригинала под wine.
6. **Без зависимости от `muffle`** (обоснование ниже, §7).

### Не-цели (YAGNI)
- Ни пиксель-в-пиксель Win32-рендеринг, ни OS-level window region (форму даёт прозрачное окно + маска).
- Ни `.seng`/эмиттеры/3D-звук/темы (это игровой `muffle`; лаунчеру не нужно).
- Ни поддержка нескольких профилей/скинов сверх того, что описывает `profile.lsf`.
- Внутриигровой журнал (`poweroflawenc`-аналог) — **будущая отдельная фаза**, не в этой спеке; здесь
  лишь гарантируем, что API `skin_ui` его не исключает.

---

## 2. Recon-факты (грунт, из бинаря и данных)

**`StartUp.exe`** — проект `LauncherA` (PDB `D:\Sources\Projects\LauncherA\...`), VS2003, x86-32, 468K.
RTTI-классы: `xregistry_failure/_not_exist/_var_cast/_enroll`, `launcher_failure`,
`launcher_broken_installation`. Импорты — **только** `WINMM` (`PlaySoundA`), `KERNEL32`, `USER32`
(окно/сообщения), `GDI32` (`CreatePolygonRgn`/`SetWindowRgn`/`BitBlt`/`StretchDIBits`), `ADVAPI32`
(`RegOpenKeyA`/`RegQueryValueExA`/`RegSetValueExA`/`RegQueryInfoKeyA`/`RegCloseKey`), `SHELL32`
(`ShellExecuteA`). **Ни DDRAW/D3D, ни движковых DLL.**

### Общего кода с внутриигровым журналом НЕТ (доказано импортами)
| | `StartUp.exe` | внутриигровой журнал (внутри `kdgame.exe`) |
|---|---|---|
| Тулчейн | VS2003 (`LauncherA`) | VS2012 |
| Механизм окна | Win32/GDI (`CreatePolygonRgn`+`SetWindowRgn`+`BitBlt`) | движок поверх **DirectDraw** + UI-скрипты |
| Линкует движок | нет (ноль) | да (`vis`/`vis_mesh`/`mll_core`/`ddraw`/…) |

⇒ Байт-в-байт порт окна StartUp бессмысленен; строим свой toolkit (решение пользователя §1.3).

### Точная модель `Launcher/profile.lsf` (12 КБ, собственный brace-DSL, НЕ ANTLR)
```
options {
  registry { install = "SOFTWARE\MiST land\PowerOfLawMissions"
             error_message = strres {locale/strres.txt,broken_installation} }
  no_run_if_present { strres {…,application}, strres {…,installator} }   // не запускаться, если игра/инсталлятор уже открыты
}
background {
  image = images/main.tga        // 556×487, 24bpp, БЕЗ альфы
  sound = sounds/autorun.wav
  title = strres {locale/strres.txt,caption}
  region = { 263,0, 263,1, 260,1, … }   // ~1000 пар (x,y) → полигон = форма окна
}
hotspot × 6 {
  rectangle = {x1,y1,x2,y2}
  action    = execute | close | close|execute      // битфлаги
  action=execute { path=..., workdir=..., arguments=... }
  images { normal=…, selected=…, pressed=…, disabled=… }   // подмножество
  sounds { mouse_click=sounds/pressed.wav, mouse_over=sounds/selected.wav }
}
animation { delay=60, origin={253,52}, images={ picture_01.tga … picture_07.tga } }  // слайдшоу
tips_of_the_day { rectangle={287,263,477,434}, source=locale/tips.txt, font="Arial",90,0x0c9e4 }
```
**6 хотспотов:** `options.exe` {44,334,188,363} · `http://www.reality413.ru` {44,266,188,308} ·
`http://www.catswhoplay.com` {522,74,547,102} · `http://paradisecracked.ru` {44,365,188,395} ·
`kdgame.exe` {76,119,204,176} **`close|execute`** · exit {311,441,459,487} **`close`**.

`strres {file,key}` → значение из tab-separated `locale/strres.txt` (колонки `sysname value comment`).
`tips.txt` — по строке на подсказку (CP1251, кавычки как в CSV).

### Ассеты `Launcher/`
- `images/*.tga` — **uncompressed** TGA (тип 0x02); часть **24bpp opaque** (`main`,`options`,`cats`,
  `reality`,`picture_*`), часть **32bpp с альфой** (`game`,`exit`,`scroll_*`). Блиттер нужен на оба.
- `sounds/{autorun,pressed,selected}.wav` — WAV, играются fire-and-forget.
- `locale/{strres,tips}.txt` — CP1251.
- Форма окна берётся из `region`-полигона (у `main.tga` нет альфы), НЕ из альфа-канала.

### Реестр (для §6)
Известный ключ: `SOFTWARE\MiST land\PowerOfLawMissions`, значение (install-путь). Есть enroll (write)
путь (`RegSetValueExA` @ `sub_41AA70`, тип `REG_SZ`) и read (`RegQueryValueExA` @ `sub_41B310`).
**Открытый пункт recon (Phase 0 плана):** корневой куст (HKLM vs HKCU) и точный список записываемых
значений — снять по xref `RegOpenKeyA`/`RegSetValueExA`.

---

## 3. Архитектура — два крейта

```
crates/skin_ui   (переиспользуемый toolkit; нулевая логика лаунчера)
        ▲
        │ использует
crates/startup   (приложение-лаунчер; парсер profile.lsf + wiring)  →  бинарь `startup`
```

Разделение по назначению: `skin_ui` знает про «скинованное окно нестандартной формы с хотспотами,
слоями картинок, звуками, текстом» и ничего про КДР; `startup` знает про `profile.lsf`/реестр/запуск
и ничего про пиксели. Это тот самый шов, который позволит будущему `poweroflawenc`-аналогу быть
третьим тонким consumer'ом `skin_ui`.

---

## 4. `crates/skin_ui` — toolkit (Track: pure Rust, кроссплатформенный)

### 4.1 Модули
- **`raster`** — CPU-фреймбуфер `Rgba` (`Vec<u32>` ARGB) + примитивы: `blit_opaque`, `blit_alpha`
  (premultiplied over), `fill`, sub-rect копирование, клиппинг по прямоугольнику и по **маске**.
- **`shape`** — растеризация полигона (even-odd scanline fill) → `Mask` (битовая/`Vec<bool>` по пикселям)
  + `point_in_polygon` (для hit-test и перетаскивания). Bbox полигона = размер окна.
- **`tga`** — декодер uncompressed TGA (тип 2), 24 и 32 bpp, нижний-левый origin → верхний-левый
  (учёт бита 5 дескриптора). Только то, что реально в ассетах (RLE тип 10 — не встречается, не пишем).
- **`text`** — растеризатор строк через `fontdue` (или `ab_glyph`): загрузка бандл-шрифта, отрисовка
  строки цветом RGB в фреймбуфер, перенос по ширине прямоугольника (для tips).
- **`window`** — обёртка `winit`: безрамочное (`with_decorations(false)`) прозрачное
  (`with_transparent(true)`) окно; presentation фреймбуфера через `softbuffer`; ручное перетаскивание
  (`drag_window`/эмуляция) по hit-тесту маски.
- **`widget`** — виджеты (см. 4.2).
- **`audio`** — трейт `SoundPlayer` + дефолт `CpalSoundPlayer` (feature `cpal-audio`, §6).
- **`app`** — `SkinApp`: держит фреймбуфер, композитит слои, гоняет event-loop, диспатчит ввод.

### 4.2 Виджеты (данные + поведение, рендер-агностично к содержимому)
- **`SkinnedWindow`** — фон-`Image`, `Mask` (из полигона), заголовок, опц. стартовый звук. Композит:
  фон → анимация-слой → хотспоты (текущее состояние) → текст-панели. Клиппинг всего по `Mask`.
- **`Hotspot`** — `rect`, до 4 `Image` (`normal/selected/pressed/disabled`), звуки `mouse_over`/
  `mouse_click`, «полезная нагрузка» `action: A` (generic; StartUp подставит свой enum). Конечный
  автомат: `Normal → (hover) Selected → (press) Pressed → (release-in) fire(action) → Normal`;
  `disabled` игнорирует ввод. `mouse_over` звук — один раз на вход в hover.
- **`SlideShow`** — набор `Image`, `origin`, `delay` (сек); таймер листает; рисуется под хотспотами.
- **`TextPanel`** — `rect`, строки, шрифт+цвет, скролл (авто-цикл или по кнопкам-хотспотам); перенос слов.

Все виджеты — **generic по типу события** (`Hotspot<A>`), чтобы toolkit не знал про домен consumer'а.

### 4.3 Публичный контракт (эскиз)
```rust
pub struct Image { pub w: u32, pub h: u32, pub px: Vec<u32> } // ARGB, premultiplied
pub trait SoundPlayer { fn play_oneshot(&self, path: &Path); fn play_hover(&self, path: &Path); }
pub struct SkinnedWindow<A> { /* bg, mask, title, slideshow, hotspots: Vec<Hotspot<A>>, tips */ }
impl<A: Clone> SkinnedWindow<A> {
    pub fn run(self, sound: impl SoundPlayer, on_action: impl FnMut(A) -> Flow);
}
pub enum Flow { Continue, Close }
```
`on_action(A)` — колбэк: consumer решает, что делать (StartUp → spawn/URL/close). `Flow::Close` рвёт loop.

### 4.4 Зависимости
`winit`, `softbuffer`, `fontdue` (или `ab_glyph`), опц. `cpal`+`symphonia` (feature `cpal-audio`).
Всё pure Rust, кроссплатформенно, `cargo test` на Mac. Никаких движковых крейтов.

---

## 5. `crates/startup` — лаунчер

### 5.1 Парсер `profile.lsf` (главная «логика», под golden-оракл)
Рукописный tokenizer + recursive-descent для brace-DSL (§2). Токены: идентификатор, `{ } = , |`,
строка `"..."`, число, `//`-комментарий до EOL. Конструкции: `key = value`, `block { … }`,
`list = { a, b, … }`, `strres { file , key }` (function-ref), флаги `a|b`.
Результат — типизированная модель:
```rust
struct LauncherProfile {
  options: Options,                 // registry{install,error_message}, no_run_if_present:Vec<StrRes>
  background: Background,            // image, sound, title, region: Vec<(i32,i32)>
  hotspots: Vec<Hotspot>,           // rect, action:ActionFlags, exec:Option<Exec>, images, sounds
  animation: Option<SlideShow>,     // delay, origin, images
  tips: Option<Tips>,               // rect, source, font(name,size,rgb)
}
enum ActionFlag { Execute, Close }  // bitflags; "close|execute" → {Close,Execute}
struct Exec { path:String, workdir:String, arguments:String }  // path = exe ИЛИ http(s)://URL
```
`strres`-ссылки резолвятся через загрузчик `locale/strres.txt`; `tips.source` → `locale/tips.txt`.

### 5.2 Gate-логика (адаптированная, за платформенным швом `settings`)
- **install-check**: оригинал читает `SOFTWARE\MiST land\PowerOfLawMissions`. У нас реестр по умолчанию
  чист ⇒ **assume installed** (мы и есть установка) + опц. локальный маркер-файл; если помечено «не
  установлено» — показываем `error_message` (strres `broken_installation`). Реализация — трейт
  `InstallProbe` (Windows-impl может реально читать реестр; кроссплатформенный — маркер/always-true).
- **`no_run_if_present`**: single-instance через именованный lock-файл (кроссплатформенно) + под Windows
  опц. проверка окна по заголовкам (`application`/`installator`) за платформенным швом; на Mac/Linux —
  no-op (документируем).

### 5.3 Разрешение запуска (кроссплатформенно)
`on_action(HotspotAction)`:
- `Exec` с `path` = URL (`http(s)://`) → открыть в браузере (`open`-крейт или платформенный `open`/
  `xdg-open`/`start`).
- `Exec` с `path` = exe → `std::process::Command` относительно папки игры, с `workdir`/`arguments`.
  **Алиас-мапа** (конфиг): `kdgame.exe`→наш `kdr`, `options.exe`→наш Options (по мере готовности).
  По умолчанию faithful: запускает `path` как есть (на Windows со штатными exe — сразу работает).
- Флаг `Close` (в т.ч. `close|execute`) → после действия вернуть `Flow::Close`.

### 5.4 Реестр → `.reg` (решение пользователя §1.2)
- **Нулевые записи в реестр.** Модуль `reg_export`: собирает ключи/значения, которые оригинал бы записал
  (из recon Phase 0), и пишет рядом `install.reg`:
  ```
  Windows Registry Editor Version 5.00

  [HKLM\SOFTWARE\MiST land\PowerOfLawMissions]     ; куст уточнить recon'ом
  "install"="<путь к игре>"
  ```
- По умолчанию генерация `.reg` — по флагу/действию (не на каждый старт), чтобы не мусорить. Точный
  список значений — из Phase 0. Экранирование путей по правилам `.reg` (двойные `\\`).

### 5.5 Аудио
`CpalSoundPlayer` из `skin_ui` (§6): `autorun.wav` при старте, `selected.wav` на hover, `pressed.wav`
на клик. Fire-and-forget; hover-звук не наслаивается (стоп предыдущего hover-голоса).

### 5.6 `main`
Читает `Launcher/profile.lsf` (путь = рядом с бинарём/аргумент) → парсит → строит `LauncherProfile`
→ мапит в `skin_ui::SkinnedWindow<HotspotAction>` (грузит TGA/шрифт/звуки) → `run(...)`.

---

## 6. Зависимость от `muffle` — НЕ берём (ответ на вопрос пользователя)

`muffle` — **игровой** аудио-движок: `.seng`-скрипты, эмиттеры, 3D-затухание, кроссфейд-темы, façade
`ISound::emitSound(path)`. Лаунчеру нужно ровно «сыграть этот WAV один раз» (что в оригинале —
`PlaySoundA`). Тащить весь `muffle` (с его seng/emitter/theme-слоями) ради трёх UI-звуков —
оверинжиниринг, и это **связало бы generic-toolkit с игровым крейтом** (ломает переиспользуемость для
`poweroflawenc`). Поэтому: трейт `SoundPlayer` + тонкий `CpalSoundPlayer` (~сотня строк: `cpal`-девайс +
`symphonia` WAV-декод + микс 1–2 голосов). `cpal`/`symphonia` уже в workspace-депах (от `muffle`) —
новых тяжёлых зависимостей нет. Возможный будущий рефактор — вынести общий `audio_io` (низкоуровневый
backend+decode) и переиспользовать в обоих; **не сейчас**.

---

## 7. Верификация (без Frida — решение пользователя §1.5)

StartUp почти не имеет «вычислительных» экспортов (это UI-glue + `ShellExecute`), поэтому канонический
Frida-дифф-оракл малоценен и **отложен/не применяется** (честно документируем, как отложенный оракл
`vis_mesh`). Проверяем то, что имеет смысл:

1. **Golden-парсер** (`crates/startup/tests/lsf_parse_golden.rs`): парсим **штатный `Launcher/profile.lsf`**
   → ассертим точную модель: 6 хотспотов с ровно этими `rect`/`action`/`path`/наборами `images`;
   `region` = N пар с bbox 556×487; `animation` = 7 картинок, delay 60, origin {253,52}; `tips` rect +
   font. Ground truth = сам файл (константы выверены вручную). Sabotage-check (сломать значение → тест
   падает).
2. **strres/tips** (`strres_tips.rs`): ключ→значение goldens (`application`/`caption`/`broken_installation`
   и т.д.); число строк tips.
3. **`skin_ui` unit-тесты**: TGA-декод 24/32bpp против известных пикселей; растеризация полигона +
   `point_in_polygon`; альфа-композит (over) на синтетике; перенос текста.
4. **Gate + launch-resolution** (`gate.rs`): `no_run` lock, install-probe, разрешение
   URL-vs-exe, флаг `close`.
5. **`.reg`** (`reg_export.rs`): golden ключей + валидный синтаксис `.reg`.
6. **Визуальный fidelity-гейт** (`crates/startup/tests/visual_gate.rs`, env-gated): рендерим
   `LauncherProfile` в offscreen-фреймбуфер → PNG; сравниваем со **скриншотом оригинального StartUp,
   снятым один раз под wine** (закоммичен как reference). Сравнение — с допуском (tolerance на пиксель +
   доля расхождения), задокументированным; это «выглядит как оригинал», не байт. Референс снимается
   отдельно (offline), тест скипается чисто без него.

**Порт-леджер:** классический `tools/check_exports.py <dll> portmap.json` **не применим** (StartUp —
exe без осмысленных экспортов). Вместо него — `crates/startup/oracle/portmap.json` как карта
**recon-функция → наш символ → как проверено** (парсер/gate/launch/reg/окно), + `oracle/map/StartUp.json`
(RVA целевых функций из recon). Это «Розеттский камень» модуля, но не export-gated.

---

## 8. Задокументированные дивергенции (`KNOWN_DIVERGENCES.md`)
1. **Реестр не пишется** → `.reg`-файл; read install-check → assume-installed/маркер (кроссплатформенно).
2. **Шрифт**: бандл-шрифт (fontdue) вместо Windows-`Arial` → tips не пиксель-в-пиксель.
3. **Форма окна**: прозрачное окно + маска-полигон вместо OS-level `SetWindowRgn` (визуально
   эквивалентно; клики вне маски игнорируются/просачиваются — уточним поведение).
4. **`no_run_if_present`**: проверка окна по заголовку — Windows-only за швом; на Mac/Linux no-op
   (single-instance lock работает везде).
5. **Запуск**: `ShellExecuteA` → кроссплатформенный spawn/open + алиас-мапа на наши бинари.

---

## 9. Фазировка (вход для `writing-plans`)

- **Phase 0 — recon-доводка**: xref `RegOpenKeyA`/`RegSetValueExA` → куст (HKLM/HKCU) + точные значения
  для `.reg`; подтвердить формат звука; переписать recon-заметку в `crates/startup/recon/RECON.md`
  (+ `crates/skin_ui`? нет — recon только про StartUp).
- **Phase 1 — `crates/skin_ui`**: `raster` → `shape` → `tga` → `text` → `window`(winit+softbuffer) →
  `widget`(SkinnedWindow/Hotspot/SlideShow/TextPanel) → `audio`(SoundPlayer+CpalSoundPlayer). Unit-тесты
  на каждом слое. TDD.
- **Phase 2 — `crates/startup`**: парсер `profile.lsf` + модель + strres/tips loaders → gate
  (install/no_run) → launch-resolution + `.reg` → wiring в `skin_ui` → `main`. Golden-тесты.
- **Phase 3 — fidelity + finish**: снять reference-скриншот под wine → визуальный PNG-гейт;
  `KNOWN_DIVERGENCES.md`, `README.md` (обоих крейтов), `oracle/portmap.json`+`oracle/map/StartUp.json`,
  обновить `HANDOFF.md`+`docs/current.md`; `finishing-a-development-branch`.
- Добавить `skin_ui` и `startup` в members workspace; `startup` — новый бинарь (у нас уже есть
  `crates/game`→`kdr`; `startup` отдельно, он запускает `kdr`).

## 10. Определение «done» (адаптированный self-check §174 current.md)
1. `cargo test -p skin_ui` + `cargo test -p startup` зелёные (unit + golden; env-gated визуал скипается чисто).
2. Golden-парсер против штатного `profile.lsf` проходит и sabotage-checked; визуальный PNG-гейт (с
   reference под wine) проходит с задокументированным допуском.
3. `oracle/portmap.json` покрывает recon-функции (парсер/gate/launch/reg/окно) → наши символы (не
   export-gated, т.к. exe).
4. `cargo fmt --check` + `cargo clippy --all-targets -- -D warnings` чисто; `#![forbid(unsafe_code)]`
   в логических крейтах (в `skin_ui` — где winit/softbuffer требуют unsafe, изолировать в узкий модуль
   с явным `# Safety`, остальное — forbid).

## 11. Открытые вопросы (снять в Phase 0 / по ходу)
- Куст реестра (HKLM vs HKCU) и полный список значений для `.reg`.
- Точная семантика кликов вне маски (просачивать в окна под лаунчером или глотать).
- Есть ли в оригинале скролл-кнопки tips как хотспоты (в `profile.lsf` их нет — tips, вероятно,
  авто-цикл; `scroll_*` TGA присутствуют, но не привязаны) — уточнить, нужен ли скролл.
- `poweroflawenc`: опц. бегло изучить репозиторий пользователя перед фиксацией публичного API `skin_ui`,
  чтобы журнальные окна (многостраничный текст, энциклопедия) точно легли на toolkit.
