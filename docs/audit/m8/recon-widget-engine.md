# M8 / БЛОК 2 — декларативный виджет-движок `Scripts/interface/*.txt`

Recon по `kdgame.exe`. Всё, что помечено «ДИЗАСМ», проверено `tools/pe_disasm.py`;
остальное — Hex-Rays, т.е. гипотеза.

---

## 1. Итог одним абзацем

Движок разобран почти целиком и **готов к реализации**. `WidgetFactory` (`sub_48B4D0`)
читает таблицу `scripts/interface/<Имя>.txt` тем же механизмом «колонка по имени», что уже
есть в порте (`logic::table`), первая строка данных описывает сам экран, остальные —
виджеты; колонка `type` через `sub_48C370` разводит на **восемь** классов
(`widget/button/static/text/textbox/edit/slider/multiedit`; девятый, `dialog`, молча
пропускается). `region` — это **список точек**, а не прямоугольник: две точки дают
прямоугольник, N точек — полигон, и попадание курсора считается настоящим even-odd
ray-crossing (`sub_466190`) — в шипнутых данных 14 полигонов, у трёх экранов полигоном
задан сам экран. Полностью разобран ⭐ главный вопрос — **перенос слов**: `sub_4C0980`
(одна строка) + `sub_4C0C50` (абзац), жадный алгоритм с откатом, растяжкой по `wide` и
28-байтовой записью строки; это готовый кандидат в золотую таблицу. Разобраны выравнивание
(таблица `0x689280`, битовые флаги), цвет (`atoi` → вершинный diffuse), подсказки
(`tip` → `sub_5230E0` → строковый ресурс), z-order, отсечка и обход дерева.
**UNRESOLVED два пункта:** (а) кто потребляет якорь `link` — он парсится
(`sub_48AA20`), передаётся во все конструкторы и нигде не читается; (б) как связаны
координатная система виджетов (данные: до 800×600, у каждого экрана свой бокс) и слой
`Lagoon`, который ДИЗАСМом делит на **1024.0 / 768.0**.

---

## 2. Классы и слоты

### 2.1. Дерево (`_HIERARCHY.md`)

```
Widget
 ├ Button, Static, Text(→Edit, TextBox→…), MultiEdit, Slide, CommodityItem,
 │  GraphWindow, MenuMgr, WeaponIcon, SEItemView, SESlotView, Edit::Caret,
 │  NavigationSheet::Flag, ScriptSceneScreen::Curtain,
 │  GameScreen::EnemyIconMgr::EnemyIconAsWidget, GameScreen::HackVehicleMgr::IconAsWidget
 └ Dialog  ← ЭКРАН
     ├ GameScreen, MainMenu, GameMenu, OptionsMenu, OptionsScreen(+Audio/Camera/Video/
     │  System/SaveLoad/TipOfTheDay), InventoryScreen, TradeScreen, JournalScreen
     │  (+Sheet→Database/Journal/Navigation/News), HeroInfoScreen, DescriptionScreen,
     │  DialogScreen, FlagDescScreen, HelperScreen, HiddenMovementScreen, LoadingScreen,
     │  LoadingMenu, PanicScreen, QuestionBox, Console, CreditsMenu, RuntimeDialog,
     │  ScriptSceneScreen, VideoMenu, VideoMenuImp, GameScreen::MessageWindow,
     │  GameScreen::VehicleMonitor, GameScreen::PersonIconMgr::Monitor
VFocus ├ WidgetMouseFocus  └ WidgetKeyboardFocus
самостоятельные: Widget::Location, Widget::Clipper, Widget::Iterator, WidgetFactory,
                 WidgetFocus, WidgetSoundMgr(+Reference/Sample/Player), WidgetImage(→DXImage),
                 WidgetView(→DXView)
```

### 2.2. Раскладка полей `Widget` (объект 64 байта, `operator new(0x40)` в `sub_48C1E0`)

Выведена из тел слотов и из `sub_48C2B0` (пишет `std::string` в `+44` и байт в `+56`,
что ровно упирается в 64).

| смещ. | тип | назначение | доказательство |
|---|---|---|---|
| +0 | vptr | `0x68A3AC` | |
| +4 | `std::string` (12 б) | **имя** | слот 10 `c_str(this+4)` |
| +16 | `Widget*` | родитель | слот 7 |
| +20 | `bool` | **visible** | слоты 17/18 |
| +21 | `bool` | **enabled** | слоты 25/26 |
| +24 | `WidgetImage*` | картинка (`image`) | слоты 19/20 |
| +28 | `Widget::Location*` | положение | слот 21 |
| +32 | `Widget::Clipper*` | отсечка | слот 22 |
| +36 | `WidgetFocus*` | пара фокусов | слот 31 |
| +40 | `void*` | звук/менеджер (get+set одним слотом) | слот 32 |
| +44 | `std::string` | **tip** (уже переведённый) | `sub_48C2B0` |
| +56 | `bool` | tip задан | `sub_48C2B0` |
| +60 | STL-list head | **дети** (узел 12 б: next, prev, `Widget*`) | все обходы |

`Widget::Location` (vtable `0x68A44C`): `+0` vptr, `+4` владелец-`Widget*`,
`+8` **`VRegion`** (vptr +8, массив точек +12, bbox `+16,+20,+24,+28`, число точек +32),
`+36`/`+40` — **абсолютное смещение**, накопленное от родителей.
`Widget::Clipper` (vtable `0x68A4B0`) — тот же макет, играет роль прямоугольника отсечки.
`WidgetFocus` (`0x68A4A8`): `+4` `WidgetMouseFocus*`, `+8` `WidgetKeyboardFocus*`
(деструктор удаляет ровно эти два).
`WidgetMouseFocus : VFocus` (`0x68A470`): слот 1 = `Set(w)` — отвергает `w==nullptr`,
невидимый, выключенный или экран без флага (`sub_4BB550`); слоты 2..4 = `Get()`
(`+8`), слот 5 = `Clear()`.

### 2.3. Карта слотов `Widget` (vtable `0x68A3AC`, 39 слотов)

| слот | байт | адрес | что делает |
|---|---|---|---|
| 0 | 0 | `sub_4BA5A0` | деструктор |
| 1 | 4 | `sub_4BAB00` | **AddChild(w)** — проверка уникальности имени, `w->parent=this`, наследование абсолютного смещения, `push_back` |
| 2 | 8 | `sub_4BA8F0` | **RemoveChild(name)** — снять фокусы, `delete` |
| 3 | 12 | `sub_4BB410` | **DetachChild(name)** → `Widget*` без удаления |
| 4 | 16 | `sub_4BA780` | **FindChild(name)** → `Widget*` или 0 |
| 5 | 20 | `sub_4BA6F0` | переставить ребёнка в конец списка (**наверх**) |
| 6 | 24 | `sub_4BA660` | переставить ребёнка в начало (**вниз**) |
| 7 | 28 | `sub_5164E0` | `Parent()` |
| 8 | 32 | `sub_4BAA50` | **HitTest(x,y) → самый верхний виджет**, рекурсивно, обход с хвоста |
| 9 | 36 | `sub_4BA9E0` | HitTest-вариант: последний совпавший ребёнок, без рекурсии |
| 10 | 40 | `sub_45B870` | `Name()` |
| 11 | 44 | `sub_461740` | `ClassName()` → `"widget"` |
| 12 | 48 | `nullsub_2` | (пусто) |
| 13 | 52 | `sub_4BB260` | Release: `image->vt[4]`, затем детям слот 13 |
| 14 | 56 | `sub_4BB2A0` | Restore: если `vt[37]()`, детям слот 14 |
| 15 | 60 | `sub_4BB4A0` | **Update(a)** — если visible: `vt[16](a)`, затем детям слот 15 |
| 16 | 64 | `sub_4BA980` | точка расширения Update: `a->vt[1](this)` (visitor) |
| 17 | 68 | `sub_4BB5B0` | **SetVisible(b)**; при `false` снимает оба фокуса через экран (`parent->vt[31]`) |
| 18 | 72 | `sub_62B300` | `IsVisible()` |
| 19 | 76 | `sub_5B2C80` | **SetImage** |
| 20 | 80 | `sub_538050` | `Image()` |
| 21 | 84 | `sub_516340` | **Location()** |
| 22 | 88 | `sub_45B5D0` | **Clipper()** |
| 23 | 92 | `sub_4BABC0` | **SetPos(dx,dy)** — сдвиг региона аффинно + `vt[38]` |
| 24 | 96 | `sub_4BAC20` | **MoveTo(x,y)** → `vt[23](x-loc[16], y-loc[20])` |
| 25 | 100 | `sub_4BA9A0` | **SetEnabled(b)** (тоже сбрасывает фокусы) |
| 26 | 104 | `sub_45B850` | `IsEnabled()` |
| 27 | 108 | `sub_4BB100` | **OnMouseMove(float pt[2])** — см. §6 |
| 28 | 112 | `sub_4BAD60` | **OnMouseButton/Key(a)** — см. §6 |
| 29 | 116 | `sub_630B80` | `CanTakeMouseFocus()` → 1 |
| 30 | 120 | `sub_630B80` | `CanTakeKeyboardFocus()` → 1 |
| 31 | 124 | `sub_516740` | `FocusMgr()` |
| 32 | 128 | `sub_4BB5A0` | get+set поля `+40` |
| 33 | 132 | `sub_4DC160` | «принимаю мышь в этой точке?» → 1 (переопределяют потомки) |
| 34 | 136 | `sub_4DC160` | то же для клавиатуры → 1 |
| 35 | 140 | `sub_4BB220` | взять мышиный фокус |
| 36 | 144 | `sub_4BADC0` | взять клавиатурный фокус |
| 37 | 148 | `sub_630B80` | → 1 |
| 38 | 152 | `sub_4BAE00` | **RecalcAbsolute+Clip** — пересечение с прямоугольником родителя (глобалы `dword_70E894/898/89C/8A0` = l,t,r,b), затем рекурсия в детей |

---

## 3. Загрузчик

### 3.1. Цепочка

```
WidgetFactory ctor   sub_48A6E0 : this[1]="scripts/interface/", this[2]=".txt"
                     синглтон   dword_70D8B4
WidgetFactory::Load  sub_48B4D0 (this=factory, a2=Dialog*, a3=имя экрана)
```

`sub_48B4D0` по шагам:

1. `path = "scripts/interface/" + a3 + ".txt"`; `factory[12]=factory[16]=0`.
2. `sub_4AAE60(path)` + `sub_4B79C0` — открыть; `sub_4AB860(path)` — распарсить.
   `sub_4B72B0()` / `sub_4B7320()` — **push/pop текущей таблицы** (стек таблиц).
3. `sub_4B7620(<std::string имени колонки>, 0, &idx)` → индекс колонки (bool-успех),
   `sub_4B73D0(row, col)` → `std::string` ячейки. **Это ровно `logic::table`.**
4. Цикл `for (i = 1; i < rowCount; ++i)`, `rowCount = (end-begin)/12`
   (строка таблицы = 12-байтовый `vector<string>`). Строка 0 — заголовок.
5. **`i == 1` — сам экран**: `region` → `Dialog->Location()`, `image` → `Dialog->SetImage`,
   и `factory[12]/[16] = Location->{+16,+20}` — начало координат экрана; на него
   потом сдвигаются регионы всех детей.
6. `i >= 2`: `sub_48C370(cell(i, type))` → 1..9, `switch`; созданный виджет добавляется
   `a2->vt[156]` (= `Dialog::AddChild`), при неудаче — `CasusImprovisus`.

### 3.2. Словарь колонок (адреса статических `std::string`, ДИЗАСМ по `.data`)

| VA | строка | VA | строка |
|---|---|---|---|
| `0x6F3060` | `name` | `0x6F3084` | `button_sound_normal` |
| `0x6F3064` | `type` | `0x6F3088` | `button_sound_selected` |
| `0x6F3068` | `region` | `0x6F308C` | `button_sound_pushed` |
| `0x6F306C` | `link` | `0x6F3090` | `static_states` |
| `0x6F3070` | `image` | `0x6F3094` | `static_image` (**префикс**, `sprintf("%s%d")`) |
| `0x6F3074` | `tip` | `0x6F3098` | `static_sound_click` |
| `0x6F3078` | `button_image_normal` | `0x6F309C` | `text_font` |
| `0x6F307C` | `button_image_selected` | `0x6F30A0` | `text_color` |
| `0x6F3080` | `button_image_pushed` | `0x6F30A4` | `text_text` |
| | | `0x6F30A8` | `text_align` |

Типы (`sub_48C370`, сравнение `strcmp` со статиками `0x6F303C..0x6F305C`):

| код | `type` | конструктор | размер объекта |
|---|---|---|---|
| 1 | `widget` | `sub_48C1E0` | `0x40` |
| 2 | `button` | `sub_48AF60` | `0x60` |
| 3 | `static` | `sub_48BA10` | `0x58` |
| 4 | `text` | `sub_48BBD0` | `0x88` |
| 5 | `textbox` | `sub_48BE00` | — |
| 6 | `edit` | `sub_48B0E0` | — |
| 7 | `slider` | `sub_48B910` | — |
| 8 | `multiedit` | `sub_48B340` | — |
| 9 | `dialog` | — | **строка пропускается** (`default: continue`) |

### 3.3. Что делает каждый конструктор

* **`widget`** (`sub_48C1E0`): регион → `image` → `SetEnabled(false)` (слот 25 с 0, ДИЗАСМ
  `call [eax+0x64]` с `push 0`) → `tip`. То есть `widget` — **декоративный контейнер, не
  принимающий ввод** (`metal`, `metal2` в `GameScreen.txt`).
* **`button`** (`sub_48AF60`): регион → три картинки `button_image_{normal→0,
  selected→2, pushed→1}` (`sub_4BD660(state, img)`) → три звука в те же слоты
  (`sub_4BD680`) → менеджер звука `dword_70D8D8` (`sub_48C830`) в слот 32 → `tip`.
  ⚠️ Порядок состояний: normal=0, **pushed=1, selected=2**.
* **`static`** (`sub_48BA10`): регион → `n = atoi(static_states)`, цикл
  `sprintf(buf, "%s%d", "static_image", k)` для `k = 0..n-1`, каждая — `sub_4BBEA0` →
  `sub_4BC060(0)` (состояние 0) → `static_sound_click` → менеджер звука → `tip`.
  То есть `static_states` — это **число картинок-состояний**, и колонок `static_imageK`
  ровно столько, сколько сказано в `static_states`.
* **`text`** (`sub_48BBD0`): берёт **bbox** региона (`region[2..5]`) и отдаёт
  `vt[156](x1,y1,x2,y2,0)`; `text_font`+`text_color` → `vt[160]`; `text_align` → `vt[188]`;
  `text_text` → `vt[164]`; `tip`.
* **`tip`** (`sub_48C2B0`, общий для всех): читает колонку `tip`, если непусто —
  `sub_5230E0(key)` (**подстановка строкового ресурса**, аналог `logic::str_res`) →
  `widget+44`, `widget+56 = 1`.

### 3.4. `region` — список точек, а не прямоугольник

`sub_48AB90(factory, …, row)`:

```
pts = []
s = cell(row, "region")
loop:  if sscanf(s, "%d,%d", &x, &y) != 2: break
       pts.push((x,y))
       s = после ВТОРОЙ запятой (strchr дважды); если её нет — break
if len(pts) == 2:  sub_4763E0(region, p0.x, p0.y, p1.x, p1.y)   // прямоугольник
else:              sub_48A8A0(region, pts, len(pts))            // ПОЛИГОН
sub_4773C0(region, 1,0,-factory[12], 0,1,-factory[16])          // сдвиг в СК экрана
```

`sub_48A8A0` копирует точки в `region+4`, кладёт число в `region+24` и зовёт `sub_476360`
(пересчёт bbox). Результат — общий буфер `dword_70D8B8` (один на процесс, потом
копируется в `Location` через `sub_4BA890` → `sub_45C0D0`).

Применение региона к виджету:
```
loc = w->vt[84]()          // Location()
sub_4BA890(loc, region)    // sub_45C0D0(loc+8, region); loc->owner->vt[152]()
```

---

## 4. Формулы и константы

### 4.1. ⭐ Перенос слов — кандидат в **золотую таблицу**

Точка входа: `sub_48DC20` (elText, слот 10) →
`if (elText[384] == 0) sub_48DA20(this)` → `sub_4C0C50`. `elText+384` — флаг «раскладка
актуальна», сбрасывается при смене текста/шрифта/региона.

`sub_48DA20` собирает аргументы:
```
halign = clamp(elText[144], 0, 3)      // 0 left, 1 right, 2 center, 3 wide
valign = clamp(elText[148], 0, 2)      // 0 top,  1 bottom, 2 vcenter
font   = FontMgr(dword_70E848)->Get(elText+372)      // sub_4B9130
sub_4C0C50(paragraph = elText+336, text = elText+324, font, halign, valign,
           w = elText+12, h = elText+16)
elText[384] = 1
```

**`sub_4C0980` — одна строка** (`font`, `&text[i]`, `width`, `&line`):
```
spaceW  = font.metric(' ')[0] + [1] + [2]      // sub_4B9D80
acc     = -spaceW                              // unsigned, сознательно
line.words.clear(); line.extra = 0; line.x = 0; line.width = 0; line.eol = 0
j = 0
while j < len:
    word = "" ; j += tokenize(&s[j], word)     // sub_4C0BA0
    if word.len != 0:
        wW = measure(font, word)               // sub_4B9DC0 = Σ (m0+m1+m2)
        acc += spaceW + wW
        if acc > width:                        // строго больше
            j += -1 - word.len                 // откат на начало слова минус 1
            acc -= spaceW + wW
            goto done
        line.words.push(word)
    if s[j] == '\n': line.eol = 1; goto done
    if ++j >= len: goto done
done:
    if line.words.empty():                     // одно слово шире бокса
        j += word.len
        line.words.push(word)                  // кладём с переполнением
    if acc < width and line.words.len > 1:
        line.extra = (width - acc) / (line.words.len - 1)   // растяжка
    line.width = min(acc, width)
    return min(j, len)
```

`sub_4C0BA0` — токенайзер слова: `'\t'` разворачивается в `this[8]` пробелов
(размер табуляции — поле абзаца); разделители — `' '` (только после того, как в слово уже
попал непробельный символ) и `'\n'`; возвращает число съеденных символов.

**`sub_4C0C50` — абзац**:
```
paragraph[4] = halign; paragraph[8] = valign     // dword-индексы 1 и 2
lines.clear()
i = 0
while i < strlen(text):
    consumed = sub_4C0980(font, &text[i], width, &line)
    if halign == 1: line.x = width - line.width
    if halign == 2: line.x = (width - line.width) >> 1      // БЕЗЗНАКОВЫЙ сдвиг
    if halign != 3: line.extra = 0
    lines.push(line)                                        // запись 28 байт
    i += consumed + 1                                       // +1 съедает ' ' или '\n'
paragraph[12] = font.lineHeight * lines.len       // общая высота
paragraph[16] = 0
if paragraph[12] <= height:
    if valign == 1: paragraph[16] = height - paragraph[12]
    if valign == 2: paragraph[16] = (height - paragraph[12]) >> 1
```
ДИЗАСМ `0x4C0D34..0x4C0D4C`: цикл по словам действительно N раз присваивает **одно и то же**
значение `line.x` — избыточен, семантически эквивалентен одному присваиванию.

**Запись строки — 28 байт**: `{ vector<string> words @+0,+4,+8; int extra @+12;
int x @+16; int width @+20; byte endsWithNewline @+24 }`.
**Абзац**: `{ ? @+0; int halign @+4; int valign @+8; int totalHeight @+12;
int yOffset @+16; vector<Line> @+20,+24,+28; int tabSize @+32 }`.

### 4.2. Отрисовка абзаца

`sub_48DB70` (ДИЗАСМ `0x48DBDB..0x48DC05` — реальный порядок аргументов):
```
sub_48D310(this)                              // caps + render state устройства
font = FontMgr(dword_70E848)->Get(c_str(this+0x174))
sub_4B9F50(ecx = font,
           surface = [this+0x11C],            // DD-поверхность, в которую пишем
           paragraph = this+0x150,
           y0 = [this+0x184],
           clipW = [this+0x0C], clipH = [this+0x10])
```
`sub_4B9F50`:
```
y = y0 + paragraph.yOffset
for line in paragraph.lines:
    if y >= clipH: break
    if y + font.lineHeight > 0:
        x = line.x
        for k, word in enumerate(line.words):
            for ch in word: sub_4B9580(font, surface, x, y, ch, &x, clipW, clipH)
            if k != line.words.len - 1:
                sub_4B9580(font, surface, x, y, ' ', &x, clipW, clipH)  // пробел рисуется сам
            x += line.extra                    // растяжка wide
    y += font.lineHeight
```

`sub_4B9580` — вывод одного глифа (`font` в памяти: `+4` поверхность-атлас,
`+8` флаг загрузки, `+12` высота строки, `+16 + 16*code` = `{x,y,w,h}` прямоугольник в
атласе, `+4112 + 12*code` = `{m0, m1, m2}`):
```
gx = pen + m0 ; dst = { max(gx,0), max(y,0), min(gx+w, clipW), min(y+h, clipH) }
src = прямоугольник атласа, подрезанный теми же величинами
surface->vt[20](dst, font.surface, src, 0x8000 /*DDBLT_KEYSRC*/, 0)
pen_out = gx + m1 + m2                       // = pen + m0 + m1 + m2
```
Это совпадает с уже портированным `model::font` («глиф в `x + метрика[0]`, перо на сумму трёх»).
Новое: блит идёт **с source colour key**, т.е. индекс-0 прозрачен.

### 4.3. `text_align` — битовые флаги, таблица `0x689280` (ДИЗАСМ по `.rdata`)

| строка | флаг |
|---|---|
| `top` | `0x00` |
| `bottom` | `0x01` |
| `left` | `0x00` |
| `right` | `0x02` |
| `hcenter` | `0x04` |
| `vcenter` | `0x08` |
| `wide` | `0x10` |

Парсер (`sub_48BBD0`, 7 записей): идёт по строке, на каждом шаге ищет **первое совпадение по
префиксу** `strncmp` в порядке таблицы, ORит флаг, пропускает совпавшую длину и один
разделитель. То есть `hcenter|vcenter` = `0x0C`. Дальше `widget->vt[188](flags)` переводит
битовую маску в пару перечислений `halign 0..3` / `valign 0..2`, с которой работает §4.1
(`left→0, right→1, hcenter→2, wide→3`; `top→0, bottom→1, vcenter→2`).
Последние две записи таблицы (`0x6892B8 normal=0`, `0x6892C0 console=1`) — это словарь
`textbox_mode`, не выравнивания.

### 4.4. Цвет

`sub_48BBD0`, ДИЗАСМ `0x48BCB4..0x48BCDD`:
```
color = atoi(cell(row, "text_color"))      // ДЕСЯТИЧНОЕ целое
push color ; push c_str(cell(row,"text_font")) ; call [esi+0xA0]   // vt[160](font, color)
```
⚠️ **Hex-Rays соврал в пятый раз:** в псевдокоде результат `atoi` не используется, а
`vt[160]` вызывается с одним аргументом. В машинном коде аргумента **два**.

Дальше цвет ложится в `elText+320` (по умолчанию `-1` = `0xFFFFFFFF`) и оттуда
покомпонентно в **diffuse четырёх вершин** (`elText+168/200/232/264`,
`sub_48D3B0` / `sub_48D700`). Формат в данных — `0x00RRGGBB` (см. §5), альфа = 0.

### 4.5. Попадание в полигон — `sub_466190`, кандидат в **золотую таблицу**

```
if points == null or x < minX or x > maxX or y < minY or y > maxY: return false
inside = false ; j = n-1
for i in 0..n-1:
    if (p[i].y <= y and y < p[j].y) or (p[j].y <= y and y < p[i].y):
        if x < p[i].x + (p[j].x - p[i].x) * (y - p[i].y) / (p[j].y - p[i].y):
            inside = !inside
    j = i
return inside
```
Деление **целочисленное со срезанием к нулю** — воспроизводить точно, иначе граничные
пиксели разойдутся.

### 4.6. Базовое разрешение — ДИЗАСМ

`sub_473910` (`Lagoon`, пересчёт четырёх вершин), `0x473939` / `0x47396C`:
```
divss xmm0, dword ptr [0x682344]     ; [0x682344] = 768.0f
divss xmm1, dword ptr [0x682340]     ; [0x682340] = 1024.0f
```
множители — `sub_493130()` / `sub_493140()` = младший/старший dword `qword_70D988`
(ширина/высота экрана). `sub_473BE0` строит тот же `XFORM` для `HRGN`, но **под условием
`byte [Lagoon+0x48] != 0`**, иначе масштаб `1.0`.

⇒ **база слоя `Lagoon` — 1024×768.** Ни 800×600, ни 640×480.

---

## 5. Данные — измерено по всем 43 файлам

* **Ширина заголовка** различается у каждого экрана: 21 различное значение (от 1 до 37).
  ⇒ читать строго по имени колонки.
* **Типы виджетов**: `static` 132, `text` 65, `button` 61, `widget` 60, `slider` 10,
  `textbox` 10, `edit` 2, `multiedit` 1. Тип `dialog` в данных не встречается.
* **Строка-1 (сам экран)** — у каждого экрана СВОЯ и вовсе не всегда `0,0,640,480`:

  | region строки-1 | файлы |
  |---|---|
  | `0,0,800,600` | CreditsMenu, GameMenu, InventoryScreen, MainMenu, OptionsMenu, TradeScreen, VideoMenu |
  | `0,0,640,480` | GameScreen, HiddenMovementScreen |
  | `0,0,713,574` | JournalScreen |
  | `0,0,611,480` / `0,0,500,600` / `0,0,500,300` / `0,0,480,320` / `0,0,471,420` / `0,0,344,308` / `0,0,313,127` / `0,0,108,56` | Description / HeroInfo / DialogScreen / HelperScreen / OptionsScreen+VideoMenuImp / FlagDesc / QuestionBox / PersonMonitor |
  | не с нуля | Audio/Camera/System/Video/TipOfTheDay `55,78,417,366`, SaveLoad `53,77,415,365`, MessageWindow `230,215,630,480`, MapEpisode1..4 `2,117,447,427`, NavigationSheet `128,0,669,428`, VehicleMonitor `485,0,639,66` |
  | **полигон** | DatabaseSheet (16 точек), JournalSheet (20), NewsSheet (10) |

  **Максимум координат по всем регионам всех файлов = 800 × 600.**
* **Полигональные регионы** (14 штук):
  `GameScreen/metal` 7 точек; `JournalScreen/{power,database,journal}` 8,
  `navigation` 10, `{up,down,left,right}` 5; `DatabaseSheet/{экран 16, back 12}`;
  `JournalSheet/{экран 20, back 14}`; `NewsSheet/экран 10`.
* **`link`**: 61 непустое, 5 значений — `left_bottom` 35, `left_top` 11,
  `right_bottom` 10, `right_top` 3, `center` 2. (Порт обязан знать все пять.)
* **`text_align`**: 74 непустых, 8 комбинаций — `hcenter|vcenter` 35, `right|vcenter` 18,
  `left|vcenter` 13, `hcenter|top` 2, `right|top` 2, `left|top` 2, `wide|top` 1,
  `right|bottom` 1. `textbox_align`: `wide|top` 7, `hcenter|vcenter` 2, `left|top` 2.
  ⇒ **`wide` (растяжка) реально используется — 8 раз.**
* **`text_color`**: 6 значений — `16666600` (`0xFE4FE8`) ×46, `65280` (`0x00FF00`) ×12,
  `1881123` (`0x1CB423`) ×9, `5353334` (`0x51AF76`) ×4, `16746632` (`0xFF8888`) ×2,
  `16777215` (`0xFFFFFF`) ×1. `textbox_color` — те же плюс `1881100`.
  ⚠️ `0xFE4FE8` в трактовке RGB — розово-пурпурный, и это самое частое значение;
  либо порядок каналов не `RRGGBB`, либо цвет чем-то домножается. **Проверить глазами.**
* **`static_states`**: `2` ×52, `3` ×48, `0` ×22, `4` ×4, `11` ×2, `12`, `1`, `5`.
  Колонки `static_image0..12` (до `static_image12` в одном файле).
* **`text_font`**: `msg_s` 51, `mila_s` 8, `oskar` 7, `smallest` 6, `msg_b` 1, `mila_b` 1;
  `textbox_font` добавляет `biggest`. Итого 7 имён — все девять `.mlf` не нужны.
* **Звуки**: `static_sound_click` 9 значений, `button_sound_{normal,selected,pushed}`
  1/2/8 значений. Файлы — `sounds/interface/...` (см. `Noise.txt`, `Thunder.txt`).
* **Файлы без `type`/`region`** — не экраны, а вспомогательные таблицы с собственной схемой:
  `Tips.txt` (одна колонка текста), `Flags.txt` (25.8K, `x/y/level/color/hint/description`),
  `HotLine.txt`, `Noise.txt`, `Thunder.txt`, `CreditsTiles.txt`,
  `InventorySlots.txt`/`TradeSlots.txt` (`название слота, x, y, width, height,
  one_item, left_align, unlimited, selected_image, si_x, si_y, expansion_mode, always_busy`).
* Картинки — `pictures/interface/<Экран>/<имя>.tga`, ровно как в колонках.

---

## 6. Ввод, порядок обхода, z-order, отсечка

**Порядок рисования / z-order.** Дети хранятся в двусвязном списке (`Widget+60`).
Обходы Update/Release/Restore/Recalc идут **с головы к хвосту** — значит хвост рисуется
последним и лежит **сверху**. Слот 5 (`sub_4BA6F0`) переносит ребёнка в хвост
(«наверх»), слот 6 (`sub_4BA660`) — в голову («вниз»).

**Hit test (слот 8, `sub_4BAA50`)** — обход **от хвоста к голове**, т.е. сверху вниз:
```
if not PointInRegion(self.loc.region, x - self.loc.absX, y - self.loc.absY): return 0
for child in reversed(children):
    if child.visible and PointInRegion(child.loc.region, x - child.loc.absX, y - child.loc.absY):
        r = child.vt[8](x, y)          // рекурсия
        return r if r != 0 else child
return 0
```
Слот 9 (`sub_4BA9E0`) — плоский вариант: идёт по всем детям вперёд и возвращает
**последний** совпавший (тот же «верхний»), без рекурсии.

**Событие мыши (слот 27, `sub_4BB100`)**, аргумент — `float pt[2]`:
```
if not self.vt[33](pt): return true            // «не моя точка» -> пропустить дальше
for child (от хвоста):
    loc = child.vt[84]()                       // Location
    if child.visible and child.enabled and PointInRegion(loc.region, pt - loc.abs):
        mf = self.focusMgr.mouse
        if mf.Get() != child: mf.Set(child)
        if mf.Get(): mf.Get()->vt[27](pt)      // событие ушло вниз
        return false                           // ПОГЛОЩЕНО
// никто не подошёл:
if focusMgr.mouse.Get(): focusMgr.mouse.Get()->vt[35]()
focusMgr.mouse.Clear()
return true
```
**Клавиатура / нажатие (слот 28, `sub_4BAD60`)**: если виджет невидим или выключен — вернуть
`true` (пропустить); иначе `vt[34](a)` и, если да, отдать `focusMgr.keyboard.Get()->vt[28](a)`.
Возврат `false` = событие поглощено, `true` = всплывает дальше.

`WidgetMouseFocus::Set` (`sub_4BB550`) дополнительно требует, чтобы у ЭКРАНА
(`w->vt[31]()`, т.е. `parent->FocusMgr()`) был взведён байт `+12`, иначе фокус не берётся —
это глобальный «принимать ли мышь» на экране.

**Отсечка (`sub_4BAE00`, слот 38)** — единственное место, где `Clipper` считается:
глобальные `dword_70E894/898/89C/8A0` = текущий прямоугольник отсечки (l, t, r, b);
если у виджета включён флаг (`clipper+44`), берётся прямоугольник родителя, иначе —
собственный регион; результат — **покомпонентное пересечение** (`max` левых/верхних,
`min` правых/нижних) через `sub_4763E0`, и `clipper+36/+40` = смещение относительно
собственного региона. Затем детям выставляются `loc.absX/absY = self.loc.x + self.loc.absX`
и рекурсивно вызывается слот 38.

**Подсказки.** `tip` — это КЛЮЧ, а не текст: `sub_5230E0(key)` переводит его через
строковый ресурс, и в виджете лежит уже готовая строка (`widget+44`, флаг `+56`).
Значения ключей в данных вида `gs_tip_visibility`, `gs_tip_roof`, `gs_tip_end_turn`.
`Tips.txt` к этому **отношения не имеет** — это одноколоночный список «совет дня» для
`OptionsScreen::TipOfTheDay`, у него нет ни `name`, ни `type`.
Классы `MenuMgr::ic_Tip` / `MenuMgr::ic_InterfaceTip` — рисователи всплывающего окошка
(в этот заход не разбирались).

---

## 7. Что уже есть в порте — проверено ГРЕПОМ

| порт | что даёт | пригодность |
|---|---|---|
| `crates/kdgame/src/logic/table.rs` | `column_index(&str)`, `row(usize)`, `cell(row,&str)`, `cell_i32`, `cell_f32` | **1-в-1** соответствует `sub_4B7620`/`sub_4B73D0`. Переиспользовать как есть. |
| `crates/kdgame/src/model/font.rs` | `Font::parse`, `Glyph`, `advance()`, `measure(&str)`, `layout_line(text,x,y) -> Vec<PlacedGlyph>` | `measure` = `sub_4B9DC0`, `advance` = `sub_4B9D80`, `layout_line` = внутренний цикл `sub_4B9F50` по ОДНОЙ строке. **Переноса слов нет** — его надо дописать поверх (§4.1). |
| `crates/kdgame/src/level/text_pass.rs` | `TextLine`, `TextPass::{create,set_lines,draw}` на wgpu | Готовый транспорт для §4.2. Заменяет DD-блит с колор-кеем на альфу текстуры. |
| `crates/kdgame/src/logic/str_res.rs` | `Scripts/Logic/str_res.txt` | Кандидат в реализацию `sub_5230E0` для `tip` — **проверить, тот ли это словарь** (ключи `gs_tip_*` в `str_res.txt` не искал). |

Интерфейса как такового в порте нет: в `crates/kdgame/src/` только
`core / level / logic / model / shell`, ни одного файла с «widget».

---

## 8. Спека — строки будущего реестра

| `rva_fn` | `ours` | `role` | `verified` | **откуда зовётся** |
|---|---|---|---|---|
| `0x48A6E0` | `logic::widget::WidgetFactory::new` | префикс `scripts/interface/` + `.txt` | `test` | `logic::screen::Screen::load` |
| `0x48B4D0` | `logic::widget::WidgetFactory::load` | таблица → дерево виджетов, строка 1 = экран | `test` | `shell/app.rs::App::new` (загрузка `GameScreen`) и `logic::screen::Screen::open` |
| `0x48C370` | `logic::widget::WidgetKind::parse` | `type` → 8 классов, `dialog` пропускается | `test` | `WidgetFactory::load` |
| `0x48AB90` | `logic::widget::region::parse` | `region` → точки; 2 → прямоугольник, N → полигон; сдвиг на начало экрана | **`gold`** | `WidgetFactory::load` |
| `0x48A8A0`+`0x476360` | `logic::widget::region::Region::from_points` | bbox по точкам | `test` | `region::parse` |
| `0x466190` | `logic::widget::region::Region::contains` | even-odd ray-crossing, целочисленное деление | **`gold`** | `Widget::hit_test`, `Widget::on_mouse_move` |
| `0x48AA20` | `logic::widget::Link::parse` | `link` → 0..5 | `test` | `WidgetFactory::load` — **но потребитель значения НЕ НАЙДЕН, см. §9** |
| `0x48C2B0` | `logic::widget::Widget::set_tip_from_row` | `tip` → строковый ресурс → `widget.tip` | `test` | все восемь конструкторов |
| `0x48C1E0` | `logic::widget::make_container` | `widget`: регион + `image`, `enabled=false` | `test` | `WidgetFactory::load` |
| `0x48AF60` | `logic::widget::make_button` | `button`: 3 картинки + 3 звука, состояния normal=0/pushed=1/selected=2 | `test` | `WidgetFactory::load` |
| `0x48BA10` | `logic::widget::make_static` | `static`: `static_states` картинок `static_image0..N-1`, состояние 0 | `test` | `WidgetFactory::load` |
| `0x48BBD0` | `logic::widget::make_text` | `text`: bbox региона, шрифт+цвет, выравнивание, текст | `test` | `WidgetFactory::load` |
| `0x48BCFA`(в `0x48BBD0`) | `logic::widget::Align::parse` | `text_align` → битовая маска по таблице `0x689280` | `test` | `make_text`, `make_textbox` |
| `0x48BCB4`(в `0x48BBD0`) | `logic::widget::parse_color` | `atoi` десятичного, `0x00RRGGBB` | `test` | `make_text`, `make_textbox` |
| `0x4C0BA0` | `model::text::next_word` | токенайзер: TAB→N пробелов, разделители `' '`/`'\n'` | **`gold`** | `wrap_line` |
| `0x4C0980` | `model::text::wrap_line` | жадный перенос одной строки + растяжка | **`gold`** | `layout_paragraph` |
| `0x4C0C50` | `model::text::layout_paragraph` | абзац: строки, `line.x` по halign, `y_offset` по valign | **`gold`** | `logic::widget::Text::relayout` (по флагу «грязно») |
| `0x4B9D80` | `model::font::Font::advance` | **уже есть** | — | `wrap_line` |
| `0x4B9DC0` | `model::font::Font::measure` | **уже есть** | — | `wrap_line` |
| `0x4B9580` | `level::text_pass::push_glyph` | глиф: dst/src с подрезкой, перо `+m0+m1+m2` | `test` | `draw_paragraph` |
| `0x4B9F50` | `level::text_pass::draw_paragraph` | обход строк/слов, пробел между словами, `+= line.extra` | `test` | `logic::widget::Text::draw` |
| `0x4B9130` | `model::font::FontMgr::get` | кэш `<prefix><name>.mlf` | `test` | `Text::relayout`, `Text::draw` |
| `0x4BAB00` | `logic::widget::Widget::add_child` | уникальность имени + наследование смещения | `test` | `WidgetFactory::load` |
| `0x4BA780` | `logic::widget::Widget::find_child` | поиск по имени | `test` | все `*Screen::…` |
| `0x4BAA50` | `logic::widget::Widget::hit_test` | сверху вниз, рекурсивно | `test` | `shell/app.rs::App::input` (движение мыши) |
| `0x4BB100` | `logic::widget::Widget::on_mouse_move` | всплытие + мышиный фокус | `test` | `shell/app.rs::App::input` |
| `0x4BAD60` | `logic::widget::Widget::on_mouse_button` | всплытие + клавиатурный фокус | `test` | `shell/app.rs::App::input` |
| `0x4BAE00` | `logic::widget::Widget::recalc_absolute` | абсолютные координаты + пересечение отсечки | `test` | `add_child`, `set_pos`, `WidgetFactory::load` |
| `0x4BB5B0`/`0x4BA9A0` | `Widget::set_visible` / `set_enabled` | + сброс фокусов | `test` | игровая логика M8 |
| `0x4BA6F0`/`0x4BA660` | `Widget::raise` / `lower` | z-order в списке детей | `test` | `Dialog::open` |
| `0x4BB550` | `logic::widget::MouseFocus::set` | отказ для nullptr/невидимого/выключенного | `test` | `Widget::on_mouse_move` |

Всё, кроме строки `link`, имеет конкретное «откуда зовётся».
**Строка `link` к реализации НЕ ГОТОВА** — см. §9.

---

## 9. Что НЕ разобрано (UNRESOLVED)

1. **Кто применяет якорь `link`.** `sub_48AA20` его вычисляет (единственный вызывающий —
   `sub_48B4D0`), значение уходит последним аргументом во все восемь конструкторов, а
   оттуда — в `sub_48AB90` и `sub_48A940`. Ни одна из них его не читает: `sub_48AB90`
   сдвигает регион только на `(-factoryX, -factoryY)`, `sub_48A940` использует свой
   аргумент как индекс строки. Места, где якорь сохранялся бы в виджете, не нашлось.
   Мешает окончательно развести аргументы то, что `sub_4B7620`/`sub_4B73D0` работают
   и с `ecx`, и со стековым «текущей таблицей» одновременно.
   **Лиды:** (а) снять `ret N` у `sub_4B7620` и `sub_4B73D0` и решить, значим ли `ecx`
   (это разведёт аргументы `sub_48AB90` за один запрос); (б) разобрать ctor `GameScreen`
   `sub_461C70` и `Dialog` — возможно, экран доразмещается после загрузки, и якорь
   применяется там; (в) `Widget::SetPos` слот 23 — кто его зовёт вне `MoveTo`.
2. **Как координаты виджета попадают в 1024×768 слоя `Lagoon`.** ДИЗАСМ доказал делители
   `1024.0`/`768.0` (`0x682340`/`0x682344`) и гейт `byte [Lagoon+0x48]`. Данные же
   говорят: у каждого экрана свой бокс, максимум 800×600. Прямого пересчёта
   «виджет → Lagoon» в этот заход не найдено; `text` отдаёт bbox региона в `vt[156]`
   без масштабирования. **Лид:** разобрать `Text::vt[156]` (`sub_486C40`-класс) и
   `Lagoon` ctor `sub_473130` — где взводится `Lagoon+0x48`.
3. **Конструкторы `textbox` (`sub_48BE00`), `edit` (`sub_48B0E0`), `slider` (`sub_48B910`),
   `multiedit` (`sub_48B340`)** — не читались. Колонки известны из `.rdata`
   (`textbox_*`, `edit_*`, `slider_step`, `multiedit_*`, `slide_step`), в данных их
   немного (10+2+10+1 виджет). Для первого прохода M8 можно не делать.
4. **Всплывающая подсказка** — есть строка в виджете и классы `MenuMgr::ic_Tip` /
   `MenuMgr::ic_InterfaceTip`, но кто и когда её показывает (задержка, позиция, рамка) не
   разбиралось.
5. **Курсоры** — `scripts/interface/cursors.txt` упоминается в образе, но в
   `Data_unpacked` такого файла нет (в списке 43 файлов его нет). Проверить, не лежит ли
   он в другом паке.

---

## 10. Опровергнутые записи проекта

1. **«Базовое разрешение 800×600» (роадмап) и «вторая строка файлов говорит
   `0,0,640,480`» (BRIEF §Данные) — оба утверждения неполны.**
   `0,0,640,480` — это строка-1 **только `GameScreen.txt` и `HiddenMovementScreen.txt`**.
   У каждого экрана своя: семь файлов дают `0,0,800,600`, `JournalScreen` — `0,0,713,574`,
   `QuestionBox` — `0,0,313,127`, `PersonMonitor` — `0,0,108,56`, у пяти экранов бокс
   вообще не начинается в нуле (`55,78,417,366`), а у трёх задан **полигоном**.
   Максимум координат по всем 43 файлам — 800×600. В самом образе константа
   разрешения одна и другая: **`1024.0` / `768.0`** (`0x682340`/`0x682344`, ДИЗАСМ).
2. **«Вход в виджет-движок — `sub_48DB70`» (BRIEF) — это вход в ОТРИСОВКУ, а не в движок.**
   Вход в движок — `WidgetFactory::Load` `sub_48B4D0`; `sub_48DB70` вызывается один раз из
   `sub_45AF00` и рисует уже готовый абзац `elText`.
3. **«`sub_4B9F50` получает раскладку готовой» (BRIEF) — верно, и строитель найден:**
   `sub_48DC20` → (по флагу `elText+384`) `sub_48DA20` → **`sub_4C0C50` → `sub_4C0980`**.
   Кэш раскладки — байтовый флаг «грязно», а не пересчёт каждый кадр.
4. **`region` — не четыре числа.** Это список точек; 14 регионов в шипнутых данных —
   полигоны, у трёх экранов полигоном задан сам экран. Хит-тест — настоящий
   even-odd ray-crossing, не bbox.
5. **Hex-Rays соврал в пятый раз** (`sub_48BBD0`): в псевдокоде `atoi(text_color)`
   отброшен и `vt[160]` вызывается с одним аргументом; в машинном коде (`0x48BCC6`)
   цвет пушится и аргументов **два**. Не верить псевдокоду в вопросах цвета.
6. **`static_states` — это не битовая маска состояний, а ЧИСЛО картинок.**
   `sub_48BA10`: `n = atoi(static_states)`, дальше цикл `k = 0..n-1` по
   `static_image<k>`. Значения в данных 0..12 подтверждают.
7. **`tip` — ключ строкового ресурса, а не текст**, и `Tips.txt` к нему не относится
   (`Tips.txt` — «совет дня» для `OptionsScreen::TipOfTheDay`, одна колонка, без `name`/`type`).
8. **Тип `widget` создаётся ВЫКЛЮЧЕННЫМ** (`vt[25](0)`, ДИЗАСМ `0x48C27B`), т.е. это
   декорация, не принимающая ввод. Порт не должен слать в такие виджеты события.

---

# Добивка UNRESOLVED (заход 2)

Оба UNRESOLVED §9 закрыты. Всё ниже подтверждено `tools/pe_disasm.py`, псевдокод только
как подсказка. Ничего из §1–§8 не переоткрывалось.

## A. Итог одним абзацем

**Якорь `link` ЖИВОЙ, читатель найден.** Предыдущий заход искал его не в том месте: значение
уходит не в конструктор виджета, а мимо него — это **второй аргумент `Dialog::AddChild`**
(слот 39, `sub_45CDC0`, `ret 8`), который кладёт пару `{Widget*, код}` в `std::map` по
`Dialog+0x40`. Применяет её **`sub_45CC10` — слот 40 `Dialog`**: считает `dx = ScreenW-640`,
`dy = ScreenH-480` и двигает зарегистрированные виджеты `SetPos`/`MoveTo`. **База интерфейса —
640×480, зашита `mov [esi+0x4C],0x280 / mov [esi+0x50],0x1E0` в конструкторе `Dialog`
(`sub_45C8F0` @ `0x45C9AD`)**, а не 800×600 и не 1024×768. Координатная система виджета —
**абсолютные пиксели устройства, 1:1, без единого пересчёта во всём образе**; единственная
адаптация к большему экрану — тот самый якорь плюс принудительный регион экрана `(0,0,W,H)`.
`Lagoon` к виджетам отношения не имеет — это самостоятельный класс с собственным холстом
1024×768, лид заход-1 был ложным.

## B. Вопрос 1 — кто применяет якорь `link`

### B.1. Почему заход 1 его не нашёл (ловушка 8, а не ловушка 5)

Ловушка оказалась не «поле в двух формах», а **`ret N`**. ДИЗАСМ всех восьми конструкторов:

| ctor | `ret` | стековые аргументы |
|---|---|---|
| `sub_48C1E0` widget | `ret 0xC` | 3 |
| `sub_48AF60` button | `ret 0xC` | 3 |
| `sub_48BA10` static | `ret 0xC` | 3 |
| `sub_48BBD0` text | `ret 0xC` | 3 |
| `sub_48BE00` textbox | `ret 0xC` | 3 |
| `sub_48B0E0` edit | `ret 0xC` | 3 |
| `sub_48B910` slider | `ret 0xC` | 3 |
| `sub_48B340` multiedit | `ret 0xC` | 3 |

Ни один не читает `[ebp+0x14]`. **Реальная сигнатура всех восьми:**
`ctor(ecx = factory, [ebp+8] = c_str(name), [ebp+0xC] = Table*, [ebp+0x10] = row)`.

Разводка аргументов, ДИЗАСМ `0x48C1E0` + `0x48B5EB`:
`sub_4B73D0` = **`ret 8`** → `cell(ecx = table, row, col)`; `sub_4B7620` = **`ret 0xC`** →
`column_index(ecx = table, name, 0, &out)`; `sub_48AA20` = **`ret 8`** →
`parse_link(ecx = factory, table, row)`. Внутри `sub_48C1E0`
(`0x48C239..0x48C24B`: `mov ebx,[ebp+0x10]; mov edi,[ebp+0xC]; push ebx; push edi; call 0x48AB90`)
`sub_48AB90` получает `(ecx = factory, table, row)` — ровно то же, что и при прямом вызове
для строки-1 (`0x48B5EB`: `push edi(=1); lea eax,[ebp-0x58]; push eax; call 0x48AB90`).
⇒ `[ebp-0x58]` — это сам объект таблицы (`+4` begin, `+8` end, строка 12 байт), и заход-1
принял его за фантомный аргумент.

**Что происходит со значением якоря** (ДИЗАСМ `0x48B681..0x48B832`, case 1; остальные семь
идентичны):

```
0x48B684  push edi                ; row
0x48B68A  push &table
0x48B68D  call sub_48AA20         ; ret 8 -> link в eax
0x48B692  push eax                ; <-- LINK кладётся на стек И ОСТАЁТСЯ ТАМ
0x48B693  push edi                ; row      \
0x48B697  push &table             ;           }  аргументы ctor'а
0x48B698  push [ebp-0x14]         ; col "name"
0x48B69D  push edi                ; row
0x48B69E  call sub_4B73D0         ; ret 8  -> съедает (row, col)
0x48B6A5  call c_str
0x48B6AB  push eax                ; name    /
0x48B6AE  call sub_48C1E0         ; ret 0xC -> съедает (name, table, row); LINK НЕ ТРОНУТ
0x48B82E  push eax                ; готовый Widget*
0x48B832  call [esi+0x9C]         ; Dialog::AddChild -- ret 8, съедает (Widget*, LINK)
```

Стек сходится **только** если `[esi+0x9C]` берёт два аргумента. Так и есть.

### B.2. Цепочка

| шаг | адрес | что |
|---|---|---|
| парсинг | `sub_48AA20` | колонка `link` → код |
| регистрация | `Dialog` слот **39** (байт `0x9C`) = `sub_45CDC0`, `ret 8` | `map[Dialog+0x40] += {Widget*, код}` |
| применение | `Dialog` слот **40** (байт `0xA0`) = `sub_45CC10` | сдвиг по дельте разрешения |

`sub_45CDC0(this = Dialog, w, link)`:
```
if (w != 0 && link != 0):
    if (find(map, w) != end) throw CasusImprovisus     // дубль запрещён
    insert(map @ Dialog+0x40, pair{w, link})           // sub_435AD0
return Widget::AddChild(w)                             // sub_4BAB00
```
⚠️ **`link == 0` не регистрируется вовсе** — пустая колонка ведёт себя ровно как `left_top`.
Узел `std::map` (STLport `_Rb_tree_node`): `+0x10` = `Widget*`, `+0x14` = код;
голова дерева — `Dialog[0x40]`, обход `_Rb_global<bool>::_M_increment` от `*(head+8)`.

### B.3. Коды якоря — точный список (`sub_48AA20`)

| строка в `link` | код | встречается в данных |
|---|---|---|
| (колонки нет / значение неизвестно / пусто) | **0** | — |
| `left_top` | **1** | 11 |
| `left_bottom` | **2** | 35 |
| `right_top` | **3** | 3 |
| `right_bottom` | **4** | 10 |
| `center` | **5** | 2 |

Порядок сравнений в теле: `left_top` → `left_bottom` → `right_top` → `right_bottom` →
`center` → иначе 0.

### B.4. ⭐ Арифметика пересчёта — ДИЗАСМ `0x45CC10..0x45CD2E` целиком

```
ScreenW() = sub_493130 = dword_70D988          // 0x493130: mov eax,[0x70D988]; ret
ScreenH() = sub_493140 = dword_70D98C          // 0x493140: mov eax,[0x70D98C]; ret

dx = ScreenW() - this[0x4C]                    // this[0x4C] = 640 из ctor
dy = ScreenH() - this[0x50]                    // this[0x50] = 480 из ctor
this[0x4C] = ScreenW();  this[0x50] = ScreenH()
if (dx == 0 && dy == 0) return                 // test esi,esi / test edi,edi

// сам экран всегда растягивается на весь экран:
sub_4BA8C0(ecx = this->Location(), 0, 0, ScreenW(), ScreenH())   // ret 0x10
   -> sub_4763E0(loc+8 /*VRegion*/, 0,0,W,H);  loc->owner->vt[0x98] /*слот 38 recalc+clip*/

for node in map(this[0x40]):                   // node+0x10 = Widget*, node+0x14 = код
    switch (код):                              // add eax,-2; cmp eax,3; ja default
      case 2 left_bottom : w->vt[0x5C](0,  dy)             // слот 23 SetPos(dx,dy)
      case 3 right_top   : w->vt[0x5C](dx, 0)
      case 4 right_bottom: w->vt[0x5C](dx, dy)
      case 5 center      : loc = w->vt[0x54]()             // слот 21 Location()
                           h  = loc[0x1C] - loc[0x14]      // bottom - top
                           wd = loc[0x18] - loc[0x10]      // right  - left
                           w->vt[0x60]( (ScreenW()-wd)/2,
                                        (ScreenH()-h )/2 ) // слот 24 MoveTo(x,y)
      default (0, 1)     : ничего
```

Пять значений в порт-нотации (`W`,`H` — текущий режим, `dx = W-640`, `dy = H-480`):

| `link` | код | что делает |
|---|---|---|
| `left_top` | 1 | **ничего** — виджет остаётся на авторских координатах |
| `left_bottom` | 2 | `SetPos(0, dy)` — сдвиг ТОЛЬКО по Y |
| `right_top` | 3 | `SetPos(dx, 0)` — сдвиг ТОЛЬКО по X |
| `right_bottom` | 4 | `SetPos(dx, dy)` |
| `center` | 5 | `MoveTo((W - width)/2, (H - height)/2)` — абсолютная установка, не сдвиг |

Три детали, которые обязаны совпасть побитово:

1. `SetPos` — **относительный** сдвиг (слот 23, `sub_4BABC0`), `MoveTo` — **абсолютный**
   (слот 24, `sub_4BAC20` = `SetPos(x - loc[0x10], y - loc[0x14])`). Смешивать нельзя.
2. Деление в `center` — `cdq; sub eax,edx; sar eax,1`, т.е. **знаковое деление на 2 с
   усечением к нулю**, а НЕ `>> 1`. При отрицательной разнице (виджет шире экрана) результат
   разойдётся на единицу.
3. Функция **инкрементальная**: она хранит последнее виденное разрешение и работает по
   дельте, а не по абсолютной величине. Повторный вызов при неизменном режиме — no-op.

### B.5. База 640×480 — ДИЗАСМ

`Dialog::Dialog` = `sub_45C8F0`, хвост `0x45C9AD`:
```
0x45C9A8  call 0x4BB5B0            ; SetVisible(false)
0x45C9AD  mov dword [esi+0x4C], 0x280   ; 640
0x45C9B4  mov dword [esi+0x50], 0x1E0   ; 480
```
Выставляется **после** `sub_48B4D0` (загрузки таблицы) ⇒ значение из файла на это не влияет.
Первый же вызов слота 40 даёт `dx = W-640`, `dy = H-480` для ЛЮБОГО экрана, включая те семь,
у которых строка-1 объявлена `0,0,800,600`.

### B.6. Кто и когда зовёт слот 40

Прямые вызывающие `sub_45CC10`: `sub_461C70` (**ctor `GameScreen`** — лид (б) заход-1 был
верен), `sub_475660` (**ctor `LoadingMenu`**), `sub_4757D0`, `sub_4758F0`. Шаблон конца
конструктора экрана виден в `sub_475660`:
```
sub_45C8F0(this, ...)            // Dialog ctor -> WidgetFactory::Load
...
sub_45CDC0(this, ctrl, 5)        // ЯКОРЬ ЗАДАЁТСЯ И КОДОМ, не только таблицей: center
...
sub_45CC10(this)                 // применить якоря прямо сейчас
```
⇒ регистрация якоря — публичный API экрана, а не только колонка таблицы. Порт обязан дать
`Screen::add_child(widget, link)`.
Отдельный ручной центровщик того же вида — `sub_45B990` (глобальный виджет `dword_70CD70`,
`MoveTo((W-wd)/2, (H-h)/2)`).

## C. Вопрос 2 — как координаты виджета попадают на устройство

### C.1. Ответ реализатору одной строкой

**Виджеты 1.64 живут в абсолютных пикселях текущего видеорежима. Авторская база — 640×480.
Никакого масштабирования нет нигде в образе. Разница между авторской базой и реальным
разрешением компенсируется ТОЛЬКО якорем `link` (§B.4) и растяжкой региона самого экрана
до `(0,0,W,H)`.**

Доказательство отсутствия масштаба — линейный проход, как просили: греп по всему
декомпилированному корпусу (`~/.cache/kdr-recon/kdgame/code/`, 10041 функция) по
`/ (1024\.0|768\.0|800\.0|600\.0|640\.0|480\.0)`:

| делитель | вхождений | где |
|---|---|---|
| `/ 1024.0` | 6 | `sub_473910`, `sub_473BE0` (оба — `Lagoon`), `sub_4F42C0` |
| `/ 768.0` | 6 | там же |
| `/ 800.0`, `/ 600.0`, `/ 640.0`, `/ 480.0` | **0** | — |

Ни один из трёх файлов не принадлежит виджетному дереву.

### C.2. Что такое `Lagoon` и почему его 1024×768 — ложный лид

`Lagoon` — **самостоятельный корневой класс** (`classes/_HIERARCHY.md` строка 373: без
базовых классов и без потомков; vtable `0x6872F4`, 22 слота, `rtti.tsv: Lagoon vftable
0x6872F4`). Не `Widget`, не `Dialog`, не в дереве §2.1.
* `sub_473BE0` (слот 5): строит `XFORM` `{eM11 = ScreenW()/1024.0, eM22 = ScreenH()/768.0}`
  и гоняет через него **GDI-регион** (`GetRegionData` → `ExtCreateRegion`), поле `this+24`
  (`HRGN`). Гейт `byte [this+72]` (=`+0x48`) переключает на единичный `XFORM`.
* `sub_473910` (слот 21): пишет **четыре вершины** по указателю `this[29]`:
  `x = ScreenW()*this[k]/1024.0`, `y = ScreenH()*this[k]/768.0`.

То есть 1024×768 — собственный холст `Lagoon`, а не устройство и не интерфейс. **К M8 он
отношения не имеет.** Заход-1 связал его с виджетами по соседству адресов.

### C.3. Откуда берётся реальное разрешение

`dword_70D988` (ширина) / `dword_70D98C` (высота) — **текущий видеорежим**, не константа:

| писатель | режим | откуда числа |
|---|---|---|
| `sub_492940` | полноэкранный | `dword_70D988 = a4; dword_70D98C = a5`, те же `a4/a5` идут в `IDirectDraw7::SetDisplayMode(w, h, bpp, refresh)` (vt+84) |
| `sub_492B30` | оконный | `qword_70D988 = a4`, затем клиентский прямоугольник через `ClientToScreen` |

Цепочка выбора: `sub_48E250(this, mode, …)` → `sub_492DF0` → `sub_492940`. Дескриптор режима
`mode`: `[3]` = ширина, `[4]` = высота, `[7]` = `1` полноэкранный / `2` оконный;
`sub_48E250` сравнивает его с текущим и пересоздаёт устройство только при отличии. То есть
разрешение задаётся настройками (порт `Options/`), и `Dialog` слот 40 существует именно
затем, чтобы после смены режима переразложить интерфейс.

### C.4. Тракт «виджет → пиксели»

Масштабирующего звена в тракте нет ни одного:
```
Location.region  (пиксели, из колонки region, сдвинут на начало экрана factory[12]/[16])
  -> Widget::RecalcAbsolute слот 38 sub_4BAE00  (абсолютные пиксели; отсечка = пересечение
     прямоугольников в тех же пикселях, глобалы dword_70E894/898/89C/8A0 = l,t,r,b)
  -> ElText: bbox региона -> vt[156](x1,y1,x2,y2,0), поля elText+12/+16 = ширина/высота
  -> sub_48DB70: sub_4B9F50(font, surface = [this+0x11C], paragraph = this+0x150,
                            y0 = [this+0x184], clipW = [this+0x0C], clipH = [this+0x10])
  -> sub_4B9580: DirectDraw Blt, dst = {max(gx,0), max(y,0), min(gx+w, clipW), min(y+h, clipH)}
```
`clipW/clipH` — те же пиксели, `Blt` берёт `RECT` в пикселях поверхности. Ни `/ W`, ни `* W`,
ни нормализованных координат нигде: **система координат вершин/блита = пиксели поверхности**.

### C.5. `Widget::Clipper` (`this+3`/`this+4` в `sub_48DB70`) — в каких координатах

В **абсолютных пикселях экрана**. Считается ровно в одном месте — слот 38 `sub_4BAE00`
(§6 заход-1): глобальный текущий прямоугольник отсечки `dword_70E894/898/89C/8A0` (l,t,r,b),
покомпонентное пересечение с прямоугольником родителя или собственным регионом через
`sub_4763E0`; `clipper+36/+40` — смещение относительно собственного региона.
Заход 2 добавляет подтверждение, что это именно экранные пиксели: `sub_4BA8C0` (`ret 0x10`)
ставит региону экрана прямоугольник `(0, 0, ScreenW, ScreenH)` и сразу зовёт
`Location.owner->vt[0x98]` = слот 38 — пересчёт отсечки в новых пикселях экрана.
В `sub_48DB70` `[this+0x0C]`/`[this+0x10]` — ширина/высота бокса `ElText`, тоже пиксели.

## D. Дополнение к спеке §8

Строка `link` из §8 (`0x48AA20`, помеченная «потребитель НЕ НАЙДЕН») **готова к реализации**.
Заменить её на пять строк:

| `rva_fn` | `ours` | `role` | `verified` | откуда зовётся |
|---|---|---|---|---|
| `0x48AA20` | `logic::widget::Link::parse` | `link` → `0..5` (`—/left_top/left_bottom/right_top/right_bottom/center`) | `test` | `WidgetFactory::load` |
| `0x45CDC0` | `logic::widget::Dialog::add_child_anchored` | `Widget::AddChild` + регистрация `{widget, link}` в map экрана; `link==0` не регистрируется; дубль = ошибка | `test` | `WidgetFactory::load`, `Screen::new` (программные виджеты, как `sub_475660`) |
| `0x45CC10` | `logic::widget::Dialog::apply_anchors` | дельта разрешения → `SetPos`/`MoveTo` по таблице §B.4 + регион экрана `(0,0,W,H)` | **`gold`** | конец `Screen::new` (все экраны) и `shell/app.rs::App::on_resize` |
| `0x45C8F0` @ `0x45C9AD` | `logic::widget::Dialog::BASE_W/BASE_H` | константы `640`/`480` — авторская база интерфейса | `test` | инициализация `Dialog` |
| `0x493130`/`0x493140` | `shell::video::screen_size()` | текущий видеорежим (`dword_70D988/98C`), пишется при `SetDisplayMode` | — | `apply_anchors`, `Dialog::apply_anchors` |

Уточнение к §2.3 и §3.1: `vt[156]` у `Dialog` (`a2->vt[156]` в §3.1) — это **не**
`Widget::AddChild` слот 1, а **`Dialog::AddChild(Widget*, link)` слот 39 = `sub_45CDC0`**,
который делегирует в `sub_4BAB00`. Слот 40 = `sub_45CC10` = `ApplyAnchors`.

## E. Опровергнутые записи проекта (в дополнение к §10)

9. **`crates/kdgame/src/level/text_pass.rs` зашил виртуальные 800×600 со словами «интерфейс
   авторен под 800×600» — НЕВЕРНО.** Авторская база движка — **640×480**, зашитая
   `mov [esi+0x4C],0x280 / mov [esi+0x50],0x1E0` в конструкторе `Dialog` (`0x45C9AD`,
   ДИЗАСМ), одинаковая для всех 43 экранов. `region` строки-1 (`0,0,800,600` у семи файлов,
   `0,0,713,574` у `JournalScreen` и т.д.) — это стартовый регион конкретного экрана,
   который слот 40 при первом же вызове перетирает на `(0,0,ScreenW,ScreenH)`. И виртуального
   холста нет вообще: масштабирования виджетов в образе нет ни одного.
10. **§9 п.1 заход-1 («якорь `link` парсится и нигде не читается») — опровергнут.** Читатель
    есть; его скрыла ловушка 8 (`ret N`), а не ловушка 5: все восемь конструкторов —
    `ret 0xC`, и якорь остаётся на стеке ВЫЗЫВАЮЩЕГО, где его забирает `ret 8`-овый
    двухаргументный оверрайд `Dialog::AddChild`. Вывод «якорь мёртв» был бы неверным.
11. **§9 п.2 / §4.6 заход-1 («база слоя `Lagoon` — 1024×768» как ответ про виджеты) —
    ложный лид.** `Lagoon` — корневой класс вне дерева `Widget` (`_HIERARCHY.md:373`,
    RTTI `Lagoon vftable 0x6872F4`), возится с `HRGN`/`ExtCreateRegion` и своими четырьмя
    вершинами. Делители `1024.0`/`768.0` встречаются в образе ровно 6+6 раз и только в
    `sub_473910`/`sub_473BE0`/`sub_4F42C0`; делителей `800/600/640/480` нет ни одного.
12. **`sub_4B73D0` — `ret 8`, `sub_4B7620` — `ret 0xC`, `sub_48AA20` — `ret 8`, и у всех
    троих значим `ecx` (объект таблицы).** Заход-1 не смог их развести и принял указатель на
    таблицу за фантомный аргумент Hex-Rays. Реальная сигнатура фабричных конструкторов —
    `(ecx = factory, name_cstr, Table*, row)`, ровно три стековых аргумента.

---

# Добивка (заход 3, 2026-08-11) — писал реализатор рисующей половины

Два уточнения к §1–§E, оба нужны, чтобы картинки виджетов вообще появились на экране.

## F. ⭐ Прозрачность картинок: колор-кей = ЧИСТЫЙ ЦИАН (ДИЗАСМ)

Разведка заходов 1–2 этот вопрос не ставила, а без него HUD рисуется сплошной циановой плитой:
**все 774 шипнутые 24-битные `.tga` интерфейса без альфа-канала**, и у 300 из них одна краска
занимает больше 15% площади.

Ставит ключ `SurfaceMgr::Load` = `sub_4BC680`. ДИЗАСМ `0x4BC7EA..0x4BC82F`:

```
0x4bc7ea  xorps xmm0, xmm0                  ; обнулить DDPIXELFORMAT на [ebp-0x30]
0x4bc801  mov dword [ebp-0x30], 0x20        ; dwSize = 32
0x4bc808  call 0x492930                     ; первичная поверхность
0x4bc814  call [ecx+0x54]                   ; слот 21 = GetPixelFormat
0x4bc817  mov eax, [ebp-0x18]               ; +24 = dwBBitMask
0x4bc81a  or  eax, [ebp-0x1c]               ; +20 = dwGBitMask
0x4bc820  mov [ebp-0x40], eax               ; DDCOLORKEY.dwColorSpaceLowValue
0x4bc823  mov [ebp-0x3c], eax               ; ...HighValue -- ключ ОДНОцветный
0x4bc82c  push 8                            ; DDCKEY_SRCBLT
0x4bc82f  call [ecx+0x74]                   ; слот 29 = SetColorKey
```

`dwGBitMask | dwBBitMask`, **красный исключён** ⇒ ключ — циан при любой глубине
(`0x0000FFFF` в 32 bpp, `0x07FF` в 565). Данные подтверждают независимо: доминирующая краска
тех самых 300 файлов — байтовая тройка `FF FF 00`, то есть в порядке TGA (B,G,R) это
R=0, G=255, B=255.

⇒ Порт обязан выкидывать пиксель, точно равный циану, и только его (`level/ui.wgsl`).

Побочно закрыт вопрос §5 «`0xFE4FE8` в трактовке RGB — розово-пурпурный… **Проверить глазами**»:
**проверено, порядок каналов верный.** В самой картинке `GameScreen/menu.tga` есть краска
`e147fc` (BGR) = RGB `(0xFC,0x47,0xE1)` — тот же розово-пурпурный, что и самый частый
`text_color` `16666600` = `0xFE4FE8`. Интерфейс КДР действительно розово-пурпурный; ни домножения,
ни перестановки каналов нет. Видно на снимке `cargo run -p kdgame --example hud`.

## G. Мелкие поправки к цифрам

* `recon-screens.md` §4.2 говорит «`GameScreen.txt`, 41 виджет». **Их 40** (строк в файле 42:
  заголовок + строка экрана + 40). Измерено парсером на шипнутом файле, гейт —
  `tests/interface_corpus.rs::the_shipped_hud_becomes_a_clipped_draw_list_at_any_resolution`.
* Якорь есть у **всех 40** виджетов HUD: 35 `left_bottom` + 5 `right_bottom`
  (`metal2`, `message_control`, `message_down`, `message_up`, `journal`). Пустой колонки `link` в
  `GameScreen.txt` нет ни одной.
* Ячеек с картинками в `GameScreen.txt` — **49**, из них 48 `.tga` (все на диске) и одна
  `binks-kdr/sign.bik` (видео, на диске отсутствует). ⚠️ Отдавать `.bik` в загрузчик текстур
  нельзя: у порта есть fallback по расширению, и он молча подставит соседний `sign.tga`.
* Картинка кладётся в bbox региона **1:1, без растяжения**, и подрезается им. Единственный
  шипнутый случай, где это видно: `GameScreen/metal` — полигон шириной 355, картинка 360.
* **`static_image0` пуст у 20 из 35 `static`-строк HUD'а**, поэтому свежепостроенный `GameScreen`
  рисует ровно пять картинок: `metal`, `metal2`, `reload_s`, `inv_up_s`, `inv_down_s`. Остальное
  появляется только после `Static::SetState` из игровой логики.
