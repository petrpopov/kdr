# M8 recon — откуда `JournalScreen` берёт записи

Вопрос задания: **откуда JournalScreen берёт записи, которые показывает?**
Каркас экрана и переключение вкладок уже разобраны в `recon-screens.md §7.4` — здесь только
содержимое.

Разметка доказательств в тексте: **[DISASM]** — адрес + инструкции, **[ДАННЫЕ]** — команда и её
вывод по шипнутым файлам, **[КОРПУС]** — псевдокод Hex-Rays (гипотеза), **[ВЫВОД]** — рассуждение.

---

## 1. Итог одним абзацем

Вкладка **`journal` — это НЕ «дневник, который пишет игрок», а квестовый лог, наполняемый
скриптами**. Хранилище — ленивый синглтон `AIUtilsDetail::DiaryManagerImp` по адресу
`0x70FC04` (геттер `sub_52B890`), кольцевой двусвязный список 32-байтных узлов, каждый —
запись из 24 байт `{int id, int parent, STL::string text, int flag}`; `parent == 0` означает
**тему**, иначе — id темы, к которой запись принадлежит (двухуровневая структура,
ровно под виджеты `theme_number` / `entry_number` из `JournalSheet.txt`). Писатель есть и он
достижим: `PoL::JournalAct` (`Do` = `sub_630AD0`) — скриптовые слова **`addrec(key, header_key,
entry_key)`** и **`eraserec(key)`**, 155 вызовов `addrec` в шипнутых `Scripts/acts/*.act`.
**Текст записи берётся из `Scripts/pol/locale.txt` + `locale2.txt` (НЕ из `str_res.txt` и НЕ из
`news.txt`), резолвится один раз в момент `addrec` и лежит в записи и в сейве.** Четвёртый лист
`NewsSheet` кормится отдельным синглтоном `AIUtilsDetail::NewsInfoPoolImp` (`0x70FBE8`,
геттер `sub_52BB00`): `news.txt` даёт метаданные (канал, картинка, эпизод, фаза), а сам текст —
из локали по ключу `news.<sys_name>.news`; писатель — скриптовое `add_news(<sys_name>)`
(`PoL::AddNewsAct`, 8 вызовов в 4 файлах). Листы `database` и `navigation` — **другие источники**
(справочники `logic_*_handbook` и карты + `Flags.txt`), к дневнику отношения не имеют; они
разобраны частично и вынесены в UNRESOLVED.

Реализуемо прямо сейчас: `journal` (полностью) и `NewsSheet` (полностью).
UNRESOLVED: наполнение `database`, отбор новостей по `episode`/`phase`, назначение поля `flag`.

---

## 2. Классы и слоты

### 2.1 Хранилище дневника

| класс | vtable | слот | адрес | что делает |
|---|---|---|---|---|
| `AIUtilsDetail::DiaryManagerImp` : `DiaryManager` | `0x69110C` | 0 | `0x52B180` | `Find(id)` → указатель на запись (`node+8`), либо `nullptr` |
| | | 1 | `0x529770` | `Remove(id)`: `id == 0` → очистить весь список; иначе снять узел и **все узлы, у которых `parent == id`** |
| | | 2 | `0x52C780` | `Add(record)` → новый id (`++this->last_id`), узел в хвост, сигнал `sub_50F660(&dword_70FB88, …)` + `sub_57CBF0()` |
| | | 3 | `0x52D560` | `Serialize(stream)` — сейв/лоад (см. §4.2) |
| | | 4 | `0x529260` | `CreateIterator()` → `new DiaryManagerImp::IteratorImp` |

*Источник: `~/.cache/kdr-recon/kdgame/classes/AIUtilsDetail__DiaryManagerImp.c`* **[КОРПУС]**

**Синглтон** — `sub_52B890` @ `0x52B890` **[КОРПУС]**:
ленивая инициализация под флагом `dword_70FC10`, объект по `&dword_70FC04`,
регистрация деструктора `sub_63FB77(sub_67F120)`; голова списка выделяется
`__node_alloc<1,0>::allocate(32)` и замыкается на себя.

Раскладка объекта (**[ВЫВОД]** из тел методов):

| смещение | что |
|---|---|
| `+0` | vptr = `0x69110C` |
| `+4` | `last_id` — счётчик выданных id |
| `+8` | голова кольцевого двусвязного списка |

**11 прямых вызывающих `sub_52B890`** (`recon_query.py callers`) **[КОРПУС]**:
`sub_50E530`, `sub_50EC10`, `sub_58B9C0`, `sub_58CCC0`, `sub_58E3C0`, `sub_58ED90`,
`sub_5910A0`, `sub_591210`, `sub_5CB7C0`, `sub_5CBCA0`, `sub_5CBCF0`.
Первые восемь — читатели (лист `JournalSheet`, сегменты `0x50E…` / `0x58B…`–`0x591…`,
не разбирались); последние три — писатели (§2.3).

### 2.2 Индекс `quest key → {theme_id, entry_id}`

Отдельный объект-синглтон `dword_711340` (`sub_5CBC90` — геттер, `sub_5CB4F0` — ctor,
хеш-таблица на 100 бакетов, `sub_5CD360(100, …)`) **[КОРПУС]**.
Узел: `+0` next, `+4` STL::string key, `+0x10` theme_id, `+0x14` entry_id **[DISASM 0x5CBCBF/0x5CBCCE]**.

| функция | адрес | роль |
|---|---|---|
| `sub_5CB3B0` | `0x5CB3B0` | `Find(key)` по хешу строки (общий помощник — им же пользуется локаль) |
| `sub_5CB7C0` | `0x5CB7C0` | `AddRec(key, header_text, entry_text)`: если key уже есть — no-op |
| `sub_5CBAC0` | `0x5CBAC0` | снять узел из хеш-таблицы |
| `sub_5CBCA0` | `0x5CBCA0` | `EraseRec(key)` |
| `sub_5CBCF0` | `0x5CBCF0` | `Clear()` — прогнать `EraseRec` по всем |

### 2.3 Писатели — есть и достижимы

| класс | vtable | `Do` (slot 6) | скриптовое слово |
|---|---|---|---|
| `PoL::JournalAct` : `PoL::Act` | `0x69A860` | `sub_630AD0` @ `0x630AD0` | `addrec(key, header_key, entry_key)` / `eraserec(key)` |
| `PoL::AddNewsAct` : `PoL::Act` | `0x69A834` | `sub_6308C0` @ `0x6308C0` | `add_news(sys_name)` |

Поля `PoL::JournalAct` **[DISASM + КОРПУС]**: `+8` string key, `+20` string header_key,
`+32` string entry_key, `+0x2C(44)` byte mode (`!=0` → add), `+0x2D(45)` byte «сработал»,
`+0x2E(46)` byte «завершён».

Поля `PoL::AddNewsAct`: `+8` byte, `+9` byte «завершён», `+0xC` string sys_name **[DISASM]**.

### 2.4 Пул новостей

| класс | vtable | слот | адрес | что делает |
|---|---|---|---|---|
| `AIUtilsDetail::NewsInfoPoolImp` : `NewsPool`, `SpawnObserver`, `NewsInfoReader::Acceptor` | `0x6910C0` | 0 | `0x526330` | dtor |
| | | 1 | `0x52C640` | ? (`sub_549830` ×2) |
| | | 2 | `0x52FB50` | размер/`begin` (`sub_549BA0`) |
| | | 3 | `0x52E930` | **`AddNews(sys_name)`** → `sub_52EA50(this+8, name)` + `sub_57CBF0()` |
| | | 4 | `0x52DC30` | `Serialize` |
| | | 5 | `0x5292D0` | `CreateIterator()` |
| `AIUtilsDetail::NewsInfo` : `NewsPool::Info` | `0x691034` | 0..4 | `0x5262A0`, `0x52BD00`, `0x52B5B0`, `0x516330`, `0x537F60` | dtor + 4 геттера строк `+4`, `+16`, `+28`, `+40` |

Синглтон пула — `sub_52BB00` @ `0x52BB00`, объект `&dword_70FBE8` **[КОРПУС]**:
три vptr'а (`+0`, `+4`, `+8` — множественное наследование), `vector<NewsInfo>` с `+12`
(begin `+12`, end `+16`, cap `+20`). Размер элемента **52 байта** —
доказано делением `(v2[4] - v2[3]) / 52` в `sub_52DC30` **[КОРПУС]** и раскладкой
`vptr + 4 × basic_string(12)` **[ВЫВОД]**.

---

## 3. Данные

### 3.1 `Scripts/pol/locale.txt` и `locale2.txt` — где лежит ВЕСЬ текст журнала

```
$ python3 -c "..."   # CP1251
kdr_scripts/Scripts/pol/locale.txt   1366 строк, колонки: sys_id  text  sound  description
kdr_scripts/Scripts/pol/locale2.txt  1516 строк, колонки: sys_id  text
```
**[ДАННЫЕ]**

Загрузчик — `sub_5C5A70` @ `0x5C5A70` (единственная функция в корпусе, ссылающаяся на строки
`"scripts/pol/locale.txt"` и `"scripts/pol/locale2.txt"`) **[КОРПУС]**.

Поиск — `sub_5C5A20` @ `0x5C5A20` **[КОРПУС]**:

```c
v2 = sub_5CB3B0(/*this в ecx*/, key);          // тот же хеш-поиск, что и у карты quest-ключей
if (v2) return string(v2 + 16);                // значение лежит в узле по +16
else    return "No such string: " + key;       // ⚠️ промах виден игроку как текст
```

⚠️ Промах ключа **не падает и не молчит** — в журнал попадает строка
`No such string: <ключ>`. Это то, что игрок увидит, если локаль неполна.

### 3.2 `Scripts/Logic/news.txt`

```
$ wc -l news.txt        -> 65
$ head -1 (CP1251)      -> sys_name  news  episode  phase  channel  image
$ строка 1              -> news_01_rt  -  0  2.3  Канал: RT16  news_01_rt
```
**[ДАННЫЕ]**

6 колонок, 64 записи (строка 0 — заголовок). Колонка `phase` — **список фаз через точку**
(`2.3`, `0.1`, `0.1.2.3`, иногда пустая); `episode` — целое (в шипнутом файле везде `0`);
`channel` — уже готовая русская подпись (`Канал: RT16`), не ключ; `image` — базовое имя
картинки в `pictures/interface/JournalScreen/News/` (см. `recon-screens.md §7.4`, строка
`0x686A04`).

Загрузчик таблицы — `sub_52C0A0` @ `0x52C0A0`: читает путь из глобальной строки `unk_70FB30`
(инициализируется в `sub_67BF60` литералом `"scripts/logic/news.txt"`), парсит через
`PoL::VFileBuf` в объект `byte_703854`, затем вызывает `sub_52EDA0` **[КОРПУС]**.

Байндер колонок — `sub_52EDA0` @ `0x52EDA0`: связывает по ИМЕНИ ровно пять колонок и падает
исключением `CasusImprovisus`, если какой-то нет **[КОРПУС]**:

| колонка | пара глобалов `{rows, col_index}` | используется |
|---|---|---|
| `sys_name` | `dword_703814` / `dword_703818` | да — ключ поиска и поле `NewsInfo+4` |
| `phase`    | `dword_70381C` / `dword_703820` | связана, но `sub_52F270` её не читает — **UNRESOLVED** |
| `episode`  | `dword_703824` / `dword_703828` | то же — **UNRESOLVED** |
| `channel`  | `dword_70382C` / `dword_703830` | да — `NewsInfo+40` |
| `image`    | `dword_703834` / `dword_703838` | да — `NewsInfo+28` |

⛔ **Колонка `news` движком НЕ связывается** и во всех 64 строках равна `-` **[ДАННЫЕ]** —
мёртвая колонка. Текст новости приходит из локали (§4.3).

### 3.3 `Scripts/acts/*.act` — источник вызовов

```
addrec(...)   : 155 вызовов, 149 уникальных ключей
add_news(...) :   8 вызовов,   6 уникальных sys_name
```
**[ДАННЫЕ]** (regex `addrec\s*\(([^)]*)\)` / `add_news\s*\(([^)]*)\)` по `Scripts/acts/*.act`)

Примеры **[ДАННЫЕ]**:
```
ann.act:26      &addrec(ann_execution,ann_header,ann_entry)
aqua.act:121    &eraserec(aqua_choose)&addrec(aqua_choose_martians,aqua_choose_martians_header,aqua_choose_martians_entry)
__sys.act:168   strigger dead_toru = on_dead(toru) : add_news(news_07_rt) & add_news(news_08_ug).
_samlee.act:120 ... & add_news(news_07_ug) & alignment(...)
```

Разрешимость ключей в локали **[ДАННЫЕ]**:

| | всего | резолвится в `locale.txt`+`locale2.txt` |
|---|---|---|
| `addrec` header-ключи | 155 | **101** |
| `addrec` entry-ключи | 155 | **101** |
| `add_news` → `news.<sys>.news` | 6 уник. | **6/6** |

Разбивка непокрытых по файлам (см. §7, это важный отрицательный результат):

* **резолвится:** `__sys.act` 28, `_syndicate.act` 17, `_samlee.act` 12, `_trade_co.act` 12,
  `_beyker.act` 5, `_bartolomiu.act` 5, `_tom.act` 5, `_mila.act` 4, `_elizabeth.act` 3,
  `_helen.act` 3, `_mary.act` 3, `_amiem.act` 2, `_sstation.act` 2 — **все файлы с `_` в начале**;
* **не резолвится:** `lower.act` 15, `beyker.act` 6, `robo_lover.act` 6, `law.act` 5,
  `betrayers.act` 4, `aqua.act` 3, `mayor_house.act` 3, `ann.act` 2, и по одному в
  `biks`, `mayor`, `mortimer`, `police_under_attack`, `publish_1..3`, `roy`, `synd`,
  `trash` — **ровно все файлы без `_`**.

---

## 4. Формулы, раскладки и константы

### 4.1 Запись дневника — раскладка, доказанная дизассемблером

`sub_5CB7C0` строит на стеке два кадра и передаёт их в `Add` (слот 2, `call [edx+8]`):

```
0x005cb7f2  call 0x5cb3b0                  ; Find(key)
0x005cb7f7  test eax, eax
0x005cb7f9  jne  0x5cb9a4                  ; ключ уже есть -> ничего не делать
0x005cb802  push ebx                       ; ebx = arg header_text (ebp+0xC)
0x005cb806  mov  dword ptr [ebp - 0x28], eax   ; record.id     = 0
0x005cb809  mov  dword ptr [ebp - 0x24], eax   ; record.parent = 0   <-- ТЕМА
0x005cb80c  call dword ptr [0x681788]      ; string ctor -> [ebp-0x20]  (12 байт)
0x005cb812  mov  dword ptr [ebp - 0x14], 1 ; record.flag   = 1
0x005cb820  call 0x52b890                  ; DiaryManager
0x005cb82d  call dword ptr [edx + 8]       ; слот 2 = Add  -> eax = theme_id
0x005cb833  mov  esi, eax
0x005cb838  mov  dword ptr [ebp - 0x6c], 0 ; record.id     = 0
0x005cb83f  mov  dword ptr [ebp - 0x68], esi   ; record.parent = theme_id  <-- ЗАПИСЬ
0x005cb842  call dword ptr [0x681788]      ; string ctor -> [ebp-0x64] из arg entry_text
0x005cb848  mov  dword ptr [ebp - 0x58], 1 ; record.flag   = 1
0x005cb860  call dword ptr [edx + 8]       ; слот 2 = Add  -> eax = entry_id
0x005cb870  mov  dword ptr [ebp - 0x8c], esi  ; в узел карты: theme_id
0x005cb876  mov  dword ptr [ebp - 0x88], eax  ; в узел карты: entry_id
```
**[DISASM `pe_disasm.py 0x5CB7C0 0x5CB880`]**

| смещение в записи | тип | что | доказательство |
|---|---|---|---|
| `+0` | `int` | `id` — **входное значение игнорируется**, `Add` кладёт `++last_id` | `sub_52C780`: `v7 = *(this+1)+1; *(*(v6+4)+8) = v7` **[КОРПУС]** |
| `+4` | `int` | `parent`: `0` = тема, иначе id темы | **[DISASM]** выше |
| `+8` | `STL::string` (12 б) | **текст** | **[DISASM]** + `basic_string(v9+4)` в `sub_52D560` **[КОРПУС]** |
| `+20` | `int` | флаг, у скриптовых записей всегда `1` | **[DISASM]** `mov dword [ebp-0x14], 1` |

Размер узла списка = **32 байта** (`next`, `prev` + 24-байтная запись) —
`__node_alloc<1,0>::deallocate(v4, 32)` в `sub_529770` **[КОРПУС]**.

### 4.2 Формат сериализации дневника (`sub_52D560`, слот 3)

Сохранение (`IsStoring()` = слот 12 потока, `call [*stream+12]`):
1. `int last_id` (`this+4`);
2. `int count` — посчитан обходом списка;
3. на каждую запись: `int id`, `int parent`, строка (`size` + `c_str`, метод `[*stream+4]`), `int flag`.

Загрузка (метод `[*stream+8]`): `last_id`, `count`, затем `count` раз —
`id`, `parent`, строка **как байты до `\0`**, `flag`. **[КОРПУС]** — не проверялось дизассемблером.

### 4.3 Текст новости — ключ локали

`sub_52F270` @ `0x52F270` (`NewsInfo::Fill(row, info)`) **[КОРПУС]**:

```c
info+4  = news_table[row][col sys_name];
key     = "news." + info->sys_name + ".news";     // sub_404920 / sub_404100
info+16 = Locale(key);                            // sub_5C31D0 / sub_5C31A0
info+28 = news_table[row][col image];             // dword_703834/38
info+40 = news_table[row][col channel];           // dword_70382C/30
```

Подтверждение данными **[ДАННЫЕ]** — `locale2.txt`, строка 501:

```
news.news_01_rt.news	"Компания Нохомото, специализирующаяся на средствах индивидуальной защиты, ..."
```

Обращение к таблице: `*(DWORD*)(12*row + *dword_703814) + 12*dword_703818`
⇒ таблица = `vector<vector<string>>`, строка — 12-байтный вектор, ячейка — 12-байтная строка,
строка 0 пропускается (`v3 = 1`) как заголовок **[КОРПУС]**.

Промах имени в `AddNews` (`sub_52EA50` @ `0x52EA50`) — **бросается исключение**
`CasusImprovisus` с сообщением `NewsInfoReader…<name>` **[КОРПУС]**.

### 4.4 Хеш строки (общий для локали и карты quest-ключей)

`h = 0; for (c : s) h = c + 5 * h;` — `sub_5CB3B0` и `sub_5CBAC0` **[КОРПУС]**.
⚠️ Hex-Rays печатает `*(char*)`, т.е. знаковый байт; для CP1251-ключей это меняет результат.
**Дизассемблером не проверено** — но для порта не важно: бакеты воспроизводить не нужно,
достаточно `HashMap<String, _>`.

### 4.5 Диспетчер записи — дизассемблер

```
0x00630ad3  cmp  byte ptr [esi + 0x2c], 0
0x00630ad7  je   0x630ae6                 ; mode == 0 -> ERASE
0x00630ad9  call 0x630a00                 ; mode != 0 -> ADD
0x00630ade  mov  byte ptr [esi + 0x2e], 1
...
0x00630ae6  lea  eax, [esi + 8]           ; key
0x00630ae9  push eax
0x00630aea  call 0x5cbc90                 ; менеджер quest-ключей (dword_711340)
0x00630af1  call 0x5cbca0                 ; EraseRec(key)
```
**[DISASM `pe_disasm.py 0x630AD0 0x630AFE`]**

```
0x006308c4  lea  edi, [esi + 0xc]         ; sys_name
0x006308c9  call dword ptr [0x6819d0]     ; string::empty()
0x006308d1  jne  0x6308e0                 ; пусто -> ничего
0x006308d3  call 0x52bb00                 ; NewsPool singleton
0x006308dd  call dword ptr [edx + 0xc]    ; слот 3 = AddNews(&sys_name)
```
**[DISASM `pe_disasm.py 0x6308C0 0x6308EA`]**

`EraseRec` снимает **сначала запись, потом тему** **[DISASM `0x5CBCA0`]**:
```
0x005cbcbf  push dword ptr [esi + 0x14]   ; entry_id
0x005cbcc4  call dword ptr [edx + 4]      ; слот 1 = Remove
0x005cbcce  push dword ptr [esi + 0x10]   ; theme_id
0x005cbcd3  call dword ptr [edx + 4]      ; слот 1 = Remove
```
Поскольку `Remove(theme_id)` сносит ещё и всех детей с `parent == theme_id`,
`eraserec` удаляет **тему целиком**, а не одну запись. Кандидат в **`gold`**: поведение
`addrec ×2 → eraserec` на одном ключе.

---

## 5. Спека — будущие строки реестра порта

| `rva_fn` | `ours` | `role` | `verified` | откуда зовётся |
|---|---|---|---|---|
| `0x52B890` | `logic::journal::Diary::global()` | ленивый синглтон дневника (`0x70FC04`) | `test` | `logic/journal/mod.rs`, из `PoL`-акта и из `shell/screens/journal_sheet.rs` |
| `0x52C780` | `logic::journal::Diary::add` | добавить запись `{parent, text, flag}`, вернуть новый id (`++last_id`) | `test` | `Diary::add_rec` (`0x5CB7C0`) |
| `0x52B180` | `logic::journal::Diary::find` | найти запись по id | `test` | отрисовка листа `journal` |
| `0x529770` | `logic::journal::Diary::remove` | `id == 0` → очистить всё; иначе снять запись **и всех детей** | `gold` | `Diary::erase_rec` (`0x5CBCA0`) |
| `0x529260` | `logic::journal::Diary::iter` | итератор по списку в порядке вставки | `test` | отрисовка листа `journal` |
| `0x52D560` | `logic::journal::Diary::serialize` | сейв/лоад: `last_id`, `count`, затем `{id, parent, string, flag}` | `test` | `logic::save::Save::write/read` |
| `0x5CB7C0` | `logic::journal::QuestLog::add_rec` | `addrec(key, header, entry)`: дубль key → no-op; иначе Add(тема) + Add(запись), запомнить пару id | `gold` | `logic::pol::act::JournalAct::run` |
| `0x5CBCA0` | `logic::journal::QuestLog::erase_rec` | `eraserec(key)`: Remove(entry_id), Remove(theme_id), снять из карты | `gold` | `logic::pol::act::JournalAct::run` |
| `0x5CBCF0` | `logic::journal::QuestLog::clear` | снять все ключи | `test` | загрузка новой игры |
| `0x630AD0` | `logic::pol::act::JournalAct::run` | `mode != 0` → add, иначе erase; резолвит header/entry через локаль | `test` | интерпретатор `.act`, `logic::pol::script::exec` |
| `0x5C5A20` | `logic::locale::Locale::get` | ключ → текст; промах → `"No such string: " + key` | `gold` | `JournalAct`, `AddNewsAct`, `say(...)` |
| `0x5C5A70` | `logic::locale::Locale::load` | прочитать `pol/locale.txt` (4 кол.) и `pol/locale2.txt` (2 кол.), CP1251 | `test` | `logic/mod.rs::init` |
| `0x52BB00` | `logic::news::NewsPool::global()` | синглтон пула новостей (`0x70FBE8`) | `test` | `logic/news/mod.rs` |
| `0x52C0A0` | `logic::news::news_table` | прочитать `Scripts/Logic/news.txt`, связать 5 колонок по имени | `test` | ленивo из `NewsPool::add` |
| `0x52EA50` | `logic::news::NewsPool::add` | найти строку по `sys_name`; нет — ошибка; есть — `Fill` + `push_back` | `test` | `logic::pol::act::AddNewsAct::run` |
| `0x52F270` | `logic::news::NewsInfo::fill` | `{sys_name, Locale("news.<sys>.news"), image, channel}` | `gold` | `NewsPool::add` |
| `0x52DC30` | `logic::news::NewsPool::serialize` | сейв/лоад: `count` + список `sys_name` (метаданные перечитываются) | `test` | `logic::save::Save::write/read` |
| `0x6308C0` | `logic::pol::act::AddNewsAct::run` | если `sys_name` не пуста → `NewsPool::add` | `test` | интерпретатор `.act` |
| — | `shell::screens::journal::JournalSheet::fill` | построить дерево тема→записи из `Diary::iter` по `parent` | `none` | `shell/screens/journal.rs::JournalScreen::on_tab(journal)` |
| — | `shell::screens::journal::NewsSheet::fill` | `channel` / `image_place` / `content` из `NewsPool` | `none` | `shell/screens/journal.rs` — ⛔ **кнопки нет**, точка входа не найдена (см. §6) |

⛔ У `NewsSheet::fill` поле «откуда зовётся» не закрыто — эта строка **не готова к реализации**,
пока не найден вызыватель показа новостей.

---

## 6. Что НЕ разобрано (UNRESOLVED) + лиды

1. **Лист `database`.** Классы есть: `DatabaseSheet` (45.6 K),
   `DatabaseSheet::Controller`, четыре инстанциации шаблона
   `JournalDetail::CommonUnit<InfoHandbook, InfoArchive, EntityInfo, entity_type, EntityInfoFactory>`
   (+ `ForceInfo`, `ThingInfo`) и `JournalDetail::{HumansUnit1, VehiclesUnit1, ForcesUnit1,
   EquipmentUnit1}`. В корпусе есть имена ресурсов `logic_entity_handbook`,
   `logic_thing_handbook`, `logic_force_handbook` **[КОРПУС]** и префиксы локали
   `"equipment."`, `"forces."`. **Лид:** начать с `classes/DatabaseSheet.c` и грепа
   `logic_*_handbook`; ключи локали, скорее всего, строятся как `"<раздел>.<sys_name>.<поле>"`
   по образцу `news.<sys>.news`. Это ОТДЕЛЬНАЯ задача, к дневнику отношения не имеет.
2. **Лист `navigation`.** Частично закрыт в `recon-screens.md §7.4` (каталоги
   `JournalScreen/Levels/`, `…/Flags/`, `…/Places/`, таблица `Scripts/interface/Flags.txt`,
   классы `NavigationSheet`, `NavigationSheet::Flag`). Наполнение не разбиралось.
3. **Колонки `episode` и `phase` в `news.txt`.** Байндятся `sub_52EDA0`, но `sub_52F270` их не
   читает. **Лид:** грепнуть `dword_70381C` и `dword_703824` — потребитель должен фильтровать
   выдачу новостей по текущему эпизоду/фазе (значение `phase` — список через точку).
4. **Поле `flag` (`+20`) записи дневника.** Скрипт всегда кладёт `1`; сериализуется.
   Гипотеза — «непрочитано», кормит индикатор `journal_update` из `JournalScreen.txt`.
   **Лид:** восемь читателей `sub_52B890` в сегментах `0x50E…` / `0x58B…`–`0x591…`.
5. **Точка показа `NewsSheet`.** Кнопки нет (см. `recon-screens.md §7.4`). Предположительно
   лист всплывает сам при `add_news` (в `AddNews` есть `sub_57CBF0()` — тот же вызов, что и в
   `Diary::add`). **Лид:** `sub_57CBF0` и сигнал `dword_70FB88` / `sub_50F660`.
6. **Редактируемость журнала игроком.** В `JournalSheet.txt` есть `theme_edit` (edit,
   `edit_length=100`), `content_edit` (multiedit), `newtheme` / `deltheme` / `newentry` /
   `delentry`, `ok` / `cancel`. Модель данных это позволяет (`Add` берёт произвольный текст),
   но код обработчиков кнопок не смотрел. **Лид:** `classes/JournalSheet.c` (46 K) и остальные
   восемь вызывающих `sub_52B890`.
7. **Загружаются ли непрефиксные `.act`** (см. §7.1). Не проверено, чем именно движок
   перечисляет `Scripts/acts/`.

---

## 7. Опровергнутые записи и отрицательные результаты

### 7.1 ⭐ `.act` без `_` в начале имени — похоже, мёртвые остатки стока

Ни одного пропуска локали среди `_*.act` и `__sys.act` (101/101) и **ни одного попадания**
среди непрефиксных (0/54) **[ДАННЫЕ]**. При этом файлы идут парами на одного персонажа:
`_beyker.act` (5 ключей резолвятся) / `beyker.act` (6 не резолвятся),
`_syndicate.act` (17 / резолвятся) / `syndicate.act`, `synd.act` (1 / нет).

⇒ **[ВЫВОД]** непрефиксные `.act` — наследие стока «Власть Закона», КДР возит собственные
`_*.act`. Порту нельзя просто «загрузить всё из `Scripts/acts/`»: половина квестового лога
покажет `No such string: …`. Проверять надо, чем движок перечисляет каталог — **UNRESOLVED**.

### 7.2 Колонка `news` в `news.txt` мертва

Движок связывает по имени пять колонок (`sys_name`, `phase`, `episode`, `channel`, `image`) и
`news` среди них нет **[КОРПУС `sub_52EDA0`]**; в шипнутом файле она во всех 64 строках равна
`-` **[ДАННЫЕ]**. Текст живёт в `locale2.txt` под ключом `news.<sys_name>.news`.

### 7.3 Текст журнала — НЕ в `str_res.txt`

Бриф M8 отмечает, что `logic::str_res` читает `Scripts/Logic/str_res.txt` (340 строк).
К записям журнала это отношения не имеет: и `addrec`, и `add_news` резолвятся через
`sub_5C5A20` по таблицам `Scripts/pol/locale.txt` / `locale2.txt` **[КОРПУС + ДАННЫЕ]**.
`recon-screens.md §8` помечал `Scripts/pol/locale*.txt` как «не проверял, UNRESOLVED» —
**закрыто этим отчётом**: это основная текстовая база игры (2882 строки на две таблицы),
а `str_res.txt` — только подписи UI.

### 7.4 «Дневник пишет игрок» — неверно как основная механика

Виджеты редактирования в `JournalSheet.txt` действительно есть, но записи, которые экран
показывает по умолчанию, кладут скрипты: 155 `addrec` в шипнутых данных **[ДАННЫЕ]**.
Это квестовый лог с двухуровневой структурой тема→запись.

### 7.5 Писатели существуют — отрицательного результата «писателя нет» НЕ получилось

`Add` (`sub_52C780`) имеет **0 прямых вызывающих** в графе — классическая ловушка №3
из шпаргалки. Реальный путь: `PoL::JournalAct::Do` (слот 6 vtable `0x69A860`) →
`sub_630A00` → `sub_5CB7C0` → `[edx+8]` = слот 2 `DiaryManagerImp`. Подтверждено
дизассемблером и шипнутыми скриптами.
