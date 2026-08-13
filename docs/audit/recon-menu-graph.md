# Recon: как кнопка главного меню превращается в следующий экран (`kdgame.exe` 1.64)

Дата: 2026-08-13. Разметка: **[ДИЗ]** — доказано дизассемблером, **[ДАН]** — доказано
файлами игры, **[ВЫВ]** — вывод из псевдокода Hex-Rays (гипотеза до подтверждения).

---

## Ответ одной строкой

Соответствие «кнопка → следующий экран» задано **КОДОМ**, в два шага и в двух РАЗНЫХ
функциях: сначала виртуальный слот 41 формы переводит **имя кнопки → маленький int-код**
(цепочка `strcmp`), потом отдельный обработчик состояния меню переводит **int-код → имя
формы** (`switch` по jump-таблице) и зовёт `MenuMgr::SetActiveForm(имя)`. Данными задано
только одно: **имя формы == имя таблицы интерфейса** (`Dialog` грузит
`scripts/interface/<имя>.txt`).

Никакой колонки «куда ведёт кнопка» в `*.txt` нет [ДАН] — в `MainMenu.txt` 15 колонок и
все они про геометрию, картинки, звуки, тултип и текст.

---

## 1. Цепочка целиком

```
клик по виджету-кнопке
  -> MainMenu vtable слот 41 = sub_476B40      "имя кнопки -> код 1..5" в поле формы +84
  -> this->слот7 () = sub_5164E0 = return this[4]   (= родитель = MenuMgr)
  -> MenuMgr vtable слот 12 = sub_47A080            (передаёт форму дальше)
  -> MenuMgr+80 (текущее состояние, vtable External) слот 1 = sub_479E10
  -> sub_479E10: strcmp по ИМЕНИ ФОРМЫ -> обработчик конкретной формы
  -> sub_47A5E0 (обработчик MainMenu): switch (форма+84) -> sub_47B240(MenuMgr, "имя формы")
```

### 1.1. Слот 41 — «имя кнопки → код». `sub_476B40 @ 0x476B40`

[ДИЗ] `python3 tools/pe_disasm.py … 0x476B40 0x476CB1`:

```
0x00476b4f  mov  esi, 0x687ce8              ; литерал "game"
0x00476b54  call dword ptr [eax + 0x28]     ; слот 10 виджета = GetName()
…инлайненный strcmp…
0x00476b80  mov  dword ptr [edi + 0x54], 1  ; поле формы +84 (dec 84) := 1
0x00476b8c  mov  esi, 0x687cf0              ; "options"
0x00476bc1  mov  dword ptr [edi + 0x54], 2
0x00476bcd  mov  esi, 0x687cf8              ; "cinematic"
0x00476c09  mov  dword ptr [edi + 0x54], 3
…                                           ; "credits" @0x687d04 -> 4, "exit" -> 5
0x00476c90  mov  eax,[edi]; call [eax+0x1c] ; слот 7 -> родитель
0x00476ca7  push edi; call [edx+0x30]       ; родитель->слот 12 (форма как аргумент)
```

[ДАН] `strings.tsv`: `0x687CF0 "options"`, `0x687CF8 "cinematic"`, `0x687D04 "credits"` —
все с xref именно на `sub_476B40`.

Итог: `game=1, options=2, cinematic=3, credits=4, exit=5`, записывается в `MainMenu+84`.
Размер объекта `MainMenu` = `operator new(0x58)` = 88 байт [ВЫВ, `sub_477860`], то есть
+84 — последнее поле класса, «код нажатой кнопки».

⚠️ Ловушка №5 шпаргалки в чистом виде: в псевдокоде это `*(this + 21)`, в дизасме
`[edi + 0x54]`. Греп по `+ 84)` находит не всё.

### 1.2. Код → форма. `sub_47A5E0 @ 0x47A5E0` (обработчик результата MainMenu)

[ДИЗ] `python3 tools/pe_disasm.py … 0x47A5E0 0x47A64A`:

```
0x0047a5e6  mov  eax, dword ptr [eax + 0x54]   ; форма+84
0x0047a5e9  dec  eax
0x0047a5ea  cmp  eax, 4
0x0047a5ed  ja   0x47a646                      ; коды вне 1..5 -> ничего
0x0047a5ef  jmp  dword ptr [eax*4 + 0x47a64c]  ; jump-таблица
0x0047a5f6  push dword ptr [0x6f28a4]; mov ecx,[ecx+4]; call 0x47b240
0x0047a608  push dword ptr [0x6f28b8]; mov ecx,[ecx+4]; call 0x47b240
0x0047a61a  push dword ptr [0x6f28a8]; mov ecx,[ecx+4]; call 0x47b240
0x0047a62c  push dword ptr [0x6f28ac]; mov ecx,[ecx+4]; call 0x47b240
0x0047a63e  mov  ecx,[ecx+4];          call 0x4799f0   ; выход из игры
```

[ДИЗ] jump-таблица `0x47A64C` = `[0x47a5f6, 0x47a608, 0x47a61a, 0x47a62c, 0x47a63e]` —
порядок кейсов ровно как в псевдокоде, перестановки нет.

[ДИЗ] содержимое таблицы указателей на имена (чтение секции по VA):

| VA | указатель | строка |
|---|---|---|
| `0x6F28A0` | `0x6877F4` | `MainMenu` |
| `0x6F28A4` | `0x6877C4` | `GameMenu` |
| `0x6F28A8` | `0x6877B8` | `VideoMenu` |
| `0x6F28AC` | `0x687770` | `CreditsMenu` |
| `0x6F28B8` | `0x6877D0` | `OptionsMenu` |
| `0x6F28BC` | `0x6877DC` | `LoadingMenu` |
| `0x6F28C0` | `0x6877E8` | `QuestionBox` |
| `0x6F28C4` | `0x687760` | `VideoMenuImp` |

**Итоговая таблица переходов `MainMenu`:**

| кнопка (`MainMenu.txt`) | код в +84 | что открывается |
|---|---|---|
| `game` | 1 | форма **`GameMenu`** |
| `options` | 2 | форма **`OptionsMenu`** |
| `cinematic` | 3 | форма **`VideoMenu`** |
| `credits` | 4 | форма **`CreditsMenu`** |
| `exit` | 5 | `sub_4799F0` — выход, не форма |

⚠️ **Порт был ПРАВ, а не выдумывал.** `crates/kdgame/src/core/boot.rs::next_menu`
открывает на `options` именно `OptionsMenu` — это совпадает с оригиналом [ДИЗ, `0x47a608`
→ `[0x6f28b8]` → `"OptionsMenu"`]. Выдумкой было бы `OptionsScreen`.

### 1.3. Почему `OptionsMenu.txt` «декоративный» — и где тогда настоящие настройки

[ВЫВ] `sub_4757D0` = ctor класса `OptionsMenu`: он берёт имя `off_6F28B8` = `"OptionsMenu"`
(⇒ фон грузится из `OptionsMenu.txt`), а затем создаёт ребёнка `operator new(0xA8)` →
`sub_47CCC0` и вкладывает его через `sub_45CDC0(this, child, 5)` + `sub_45CAF0`.

[ДИЗ/ДАН] `sub_47CCC0` строит `Dialog` с именем `off_6F2C68` = `0x68831C` = **`OptionsScreen`**,
а его дети — `off_6F2C6C..0x6F2C94` = `Video`, `Audio`, `System`, `Camera`, `TipOfTheDay`,
`SaveLoad` (+ `Scripts/Interface/Tips.txt`). То есть `OptionsMenu` — это ОБЁРТКА-подложка,
а настоящий диалог настроек `OptionsScreen` живёт внутри неё как дочерняя форма. Поэтому
`OptionsMenu.txt` состоит из одних `widget` [ДАН] — это фон и остатки арта, кнопки рисует
уже `OptionsScreen.txt`.

[ВЫВ] Тот же `sub_47CCC0` вызывается из `sub_475660` (`LoadingMenu`) — экран загрузки
переиспользует `OptionsScreen` (вкладка `SaveLoad`).

### 1.4. Кто такой `MenuMgr` и что такое `Shell+24`/`FormMgr`

[ВЫВ] `sub_477860` (ctor класса с `External__vftable`) создаёт ШЕСТЬ форм и добавляет
каждую в `this[1]` через слот 1 (`sub_4BAB00` = `Widget::AddChild`, который делает
`child[4] = parent`):

| ctor | класс | имя-таблица |
|---|---|---|
| `sub_475750` | `MainMenu` | `MainMenu` |
| `sub_4755E0` | `GameMenu` | `GameMenu` |
| `sub_4758F0` | `VideoMenu` | `VideoMenu` |
| `sub_475270` | `CreditsMenu` | `CreditsMenu` |
| `sub_4757D0` | `OptionsMenu` | `OptionsMenu` |
| `sub_475660` | `LoadingMenu` | `LoadingMenu` |

`this[1]` — это `MenuMgr` (RTTI-имя настоящее, vtable `0x687E8C`, 39 слотов, ctor
`sub_477CF0`, размер `0x9C`, синглтон в `dword_70D3F4`). Он и есть «менеджер форм»,
которому порт придумал имя `FormMgr`. Формы — его ДЕТИ-виджеты, ключ поиска — имя виджета
(`sub_48A730(parent, name)` = FindChild by name).

[ВЫВ] `MenuMgr` слот 12 = `sub_47A080 @ 0x47A080`: первым делом делает
`(*(*this[20] + 4))(this[20], form)` — то есть отдаёт событие текущему СОСТОЯНИЮ,
лежащему в `MenuMgr+80`, слот 1 vtable `External` (`0x687F78`) = `sub_479E10`.

### 1.5. `sub_479E10 @ 0x479E10` — маршрутизатор «какая форма закончилась»

[ВЫВ] цепочка `strcmp(form->GetName(), <имя>)`:

| имя формы | обработчик |
|---|---|
| `MainMenu` (`off_6F28A0`) | `sub_47A5E0` |
| `GameMenu` (`off_6F28A4`) | `sub_47A1F0` |
| `VideoMenu` (`off_6F28A8`) | назад в `MainMenu` |
| `CreditsMenu` (`off_6F28AC`) | назад в `MainMenu` |
| `OptionsMenu` (`off_6F28B8`) | назад в `MainMenu` |
| `LoadingMenu` (`off_6F28BC`) | `sub_47A4F0` |

То есть у `VideoMenu` / `CreditsMenu` / `OptionsMenu` вообще нет своей логики выхода —
любое их «я закончила» безусловно возвращает в `MainMenu`.

### 1.6. `sub_47B240 @ 0x47B240` = `MenuMgr::SetActiveForm(const char* name)`

[ДИЗ] на всех пяти вызовах в `sub_47A5E0` видно `mov ecx, [ecx+4]` перед `call 0x47b240`:
`this` для `sub_47B240` — это `External+4` = указатель на `MenuMgr`, а имя формы идёт
push'ем как единственный аргумент (`ret 4`). Hex-Rays напечатал сигнатуру
`sub_47B240(void *this, int a2)` и ввёл в заблуждение, будто имя — это `this`.

[ВЫВ] тело: `this->слот31(1)` (скрыть текущую), `sub_48A730(this, name)` (найти ребёнка по
имени), `child->слот17(1)` (показать), `this->слот31()`.

---

## 2. Побочный вопрос: `multiplayer` / `training`

**Никак не гасятся — обработчика просто нет.** [ДИЗ] `sub_47A1F0 @ 0x47A1F0` (обработчик
результата `GameMenu`):

```
0x0047a219  mov  eax, dword ptr [esi + 0x54]   ; GameMenu+84
0x0047a21c  dec  eax
0x0047a21d  je   0x47a276      ; код 1 = new    -> старт игры (sub_5C28F0, "game.helper")
0x0047a21f  dec  eax
0x0047a220  je   0x47a24c      ; код 2 = load   -> SetActiveForm("LoadingMenu")
0x0047a222  sub  eax, 3
0x0047a225  jne  0x47a2e9      ; ВСЁ ОСТАЛЬНОЕ -> выход без действия
0x0047a22b  push dword ptr [0x6f28a0]          ; код 5 = back -> "MainMenu"
```

[ВЫВ] `sub_4769C0 @ 0x4769C0` (слот 41 `GameMenu`) исправно раскладывает
`new=1, load=2, multiplayer=3, training=4, back=5`, но кодов 3 и 4 в `sub_47A1F0` нет —
`sub eax,3 / jne` уводит их в пустой возврат. Кнопки при этом остаются нормальными,
кликабельными, со звуком и подсветкой; ни ctor `GameMenu` (`sub_4755E0`), ни таблица не
делают их серыми.

[ДАН] Косвенное подтверждение из данных: в `GameMenu.txt` у строк `multiplayer` и
`training` пустая колонка `tip`, тогда как у `new`/`load`/`back` стоят
`gm_tip_new`/`gm_tip_load`/`gm_tip_back`. То есть у нерабочих кнопок нет даже тултипа.

---

## 3. Что осталось UNRESOLVED

- **Точный тип сообщения, по которому вызывается слот 41.** Установлено только, что слот 41
  получает виджет-кнопку и что цепочка «слот 7 → родитель → слот 12» — это всплытие
  события к `MenuMgr`. Кто именно дёргает слот 41 (`sub_4BB100` слот 27 / `sub_4BAE00`
  слот 38 и enum `msg+0x50`) — не разбиралось, вопрос не про это.
- **`sub_4799F0`** (кнопка `exit`) прочитан только по имени вызова, тело не смотрел.
- **`LoadingMenu` / `sub_47A4F0`** — ветка сохранений/загрузки, вне вопроса.
