//! Общий список всего живого на карте — реестр сущностей (веха `R`, задача `R3`).
//!
//! `[ДИЗ 0x516550..0x516584]` `mov eax,[0x70FA48]; test al,1; jne 0x51657F; push 0x400; push 0;
//! push 0x70F648; call 0x63FBA4` (`memset`), затем `call 0x63FB77` (`atexit`) и
//! `mov eax,0x70F648; ret`. То есть реестр — **функция-локальный статик**: массив по `0x70F648`
//! длиной `0x400` байта, граница `0x70FA48`, заводится лениво и живёт до конца процесса. `0x400`
//! байта по четыре на указатель — ровно **256 слотов**.
//! `[ДАН]` подтверждение размера с другой стороны: разрушитель `sub_67EF10` идёт циклом
//! `0x70F648 .. 0x70FA48`, а `sub_515C40` («взять по номеру») бросает исключение при
//! `id == 0 || id >= 0x100`.
//!
//! ⇒ здесь это [`Registry`] — **массив на 256 слотов с дырами**, слот `0` добавлением не
//! занимается никогда, рабочий диапазон `1..=255`.
//!
//! ⛔ **Вектор с уплотнением был бы дефектом, а не стилем.** `sub_51F590` обнуляет слот прямо
//! посреди чужого обхода, и это законно ровно потому, что соседи не сдвигаются; уплотнение
//! утащило бы ещё не выданные записи и сломало бы обход молча. Снято ИСПОЛНЕНИЕМ:
//! `crates/kdgame/oracle/gold/registry_erase_during_walk.tsv`, 32 строки.
//!
//! # Слово вида (`сущность+8`) — три независимые группы битов
//!
//! `[ДИЗ 0x51173C: or eax, 0x10001; 0x51174E: mov [esi+8], eax]` — базовый конструктор
//! `sub_511710` пишет `слово = вид | 0x10001`.
//!
//! Режут это слово три аксессора `[ДИЗ]`:
//!
//! ```text
//! 0x516AC0  mov eax,[ecx+8] ; and eax,0x700     -- вид
//! 0x516670  movzx eax,byte ptr [ecx+8]          -- младший байт: чей
//! 0x515D40  mov eax,[ecx+8] ; and eax,0x3B0000  -- где
//! ```
//!
//! | группа | маска | значения |
//! |---|---|---|
//! | вид | `0x700` | [`KIND_PEOPLE`] `0x100`, [`KIND_VEHICLE`] `0x200`, [`KIND_TRADER`] `0x400` — и всё |
//! | чей | младший байт | `1` создана, `2` под ИИ, `4` отряд игрока, `8` отпущенная |
//! | где | `0x3B0000` | `0x10000` сама на карте, `0x20000` внутри носителя (взаимоисключающие) |
//!
//! Пару `0x10000`/`0x20000` переключает `sub_51FAD0` `[ПСК]`: при ненулевом аргументе ставит
//! `0x20000` и снимает `0x10000`, иначе наоборот. Имя есть только у первого бита
//! ([`PLACE_ON_MAP`]) — второй в порту пока никто не ставит, потому что переключателя у него нет,
//! и заводить имя без писателя значило бы обещать больше, чем сделано.
//!
//! Биты `0x80000`, `0x100000`, `0x200000` разведкой НЕ разобраны и держатся здесь
//! непрозрачными: смысла им не приписано, отдельных имён у них нет. Бит `0x40000` в маску
//! `0x3B0000` не входит вовсе — запись, у которой из состояния взведён только он, невидима
//! для любого обхода.
//!
//! ⛔ **`0x02` и `0x08` порт НЕ раздаёт.** Соответствие бита стороны строке `alignment.txt`
//! разведкой не закрыто (спека вехи `R` §7), поэтому здесь есть только `0x01` (умолчание
//! конструктора) и [`TEAM_PLAYER_SQUAD`] `0x04` (доказан тем, что заход на карту оставляет ровно
//! его, и вербовкой `sub_5287F0`). Записано и в `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
//!
//! # Счёт — `sub_50DD10`
//!
//! `[ПСК 0x50DD10]` счётчиков не держит: `sub_5205F0(it, маска_вида, 0xFF, 0x3B0000)`, затем
//! `while (it != end) { ++n; sub_513AF0(it); }`. `[ДИЗ 0x50DD1A push 0x3b0000; 0x50DD1F push 0xff]`
//! — две другие маски зашиты в «не сужать». То есть счёт — это ПРОХОД, и здесь он им и остаётся:
//! `walk(вид, ANY_TEAM, ANY_PLACE).count()`. Отдельной функции-счётчика в ядре нет нарочно —
//! заводить её без вызывающего значило бы завести код, которого игра не зовёт. Снято
//! ИСПОЛНЕНИЕМ: `crates/kdgame/oracle/gold/registry_count.tsv`, 20 строк.
//!
//! # Групповой снос — `sub_50B960`
//!
//! ⚠️ Отчёт разведки читается так, будто три аргумента уходят в `begin`. Они туда НЕ уходят —
//! `[ДИЗ 0x50B960..0x50B9FC]`:
//!
//! ```text
//! 0x50b969  push 0x3b0000 / push 0xff / push 0x700   ; обход ШИРОКИМИ масками, не аргументами
//! 0x50b980  call 0x5205f0                            ; begin(0x700, 0xFF, 0x3B0000)
//! 0x50b9aa  call 0x516ac0 ; слово & 0x700
//! 0x50b9af  test [ebp+8], eax    / je пропустить     ; аргумент 1
//! 0x50b9b6  call 0x516670 ; МЛАДШИЙ БАЙТ слова, расширенный нулями
//! 0x50b9bb  test [ebp+0xc], eax  / je пропустить     ; аргумент 2
//! 0x50b9c2  call 0x515d40 ; слово & 0x3B0000
//! 0x50b9ca  test [ebp+0x10], eax / je пропустить     ; аргумент 3
//! 0x50b9d1  call 0x5164e0 -> 0x546430                ; снять узел со сцены
//! 0x50b9e9  call 0x51f590                            ; удалить из реестра
//! 0x50b9f1  call 0x513af0                            ; ++ ПОСЛЕ удаления текущего слота
//! ```
//!
//! ⇒ снос идёт **широким обходом по всем живым**, а три маски применяются к каждой записи
//! ОТДЕЛЬНО, через три аксессора слова, и шаг делается ПОСЛЕ обнуления текущего слота. Механизм
//! повторён буквально в [`Registry::erase_matching`]; совпадение его результата с отбором
//! итератора на известных масках — следствие, а не устройство.
//!
//! Заход на карту `sub_5107C0` зовёт `sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)` — «снести всех,
//! у кого в младшем байте есть любой бит, кроме `0x04`», то есть через смену карты переживает
//! ровно отряд игрока.
//!
//! # Что здесь НЕ живёт
//!
//! `[ВЫВ]` группа `0x700` состоит ровно из трёх битов, и в реестре лежат только люди, техника и
//! торговцы. Двери, камеры, ящики и прочая обстановка — не в нём.
//!
//! `[ВЫВ]` второй реестр — серверный список скриптового движка, где метка вида лежит в старших
//! битах номера, — к этому отношения не имеет; сводить их в один нельзя (разбор и адреса:
//! `docs/audit/2026-08-22-registry-01-structure.md`, раздел 2). Адрес той функции здесь нарочно
//! не назван: цитата завела бы в реестре соответствий запись, по которой ЧУЖОЙ список числился
//! бы за этим модулем.

/// Сколько слотов в массиве: `[ДИЗ 0x516550]` `push 0x400` (байт) по четыре на указатель.
pub const SLOTS: usize = 256;

/// С какого индекса добавление ищет дырку: `[ДИЗ 0x516EB7: mov eax, 1]`.
///
/// ⚠️ Обход при этом начинается со слота `0` — `begin` ставит текущий на «слот минус один»
/// (`[ДИЗ 0x52061A: lea ecx,[edx-4]]`), поэтому занятый слот `0` ВЫДАЁТСЯ. Два края одного
/// массива расходятся, и обе половины сняты одним прогоном (раскладка `edges` голденов).
pub const FIRST_ASSIGNED_SLOT: usize = 1;

/// Предел группы вида, ЗАШИТЫЙ в шаг итератора: `[ДИЗ 0x513B0D: test eax, 0x700]`.
///
/// ⚠️ Аргумент обхода может только СУЗИТЬ его. Маска вида `0xFFFFFFFF` ничего не расширяет:
/// запись, у которой в группе `0x700` ноль, невидима для любого обхода.
pub const KIND_LIMIT: u32 = 0x700;

/// Предел группы состояния, ЗАШИТЫЙ в шаг итератора: `[ДИЗ 0x513B1E: test eax, 0x3b0000]`.
///
/// ⚠️ Бит `0x40000` (бит 18) в него не входит вовсе.
pub const PLACE_LIMIT: u32 = 0x003B_0000;

/// Вид «человек»: `[ДИЗ]` `sub_511990` → `sub_511710(this, 0x100, имя)`, фабрика `sub_514E90`.
pub const KIND_PEOPLE: u32 = 0x100;

/// Вид «техника»: `[ДИЗ]` `sub_512290` → `sub_511710(this, 0x200, имя)`, фабрика `sub_5157D0`.
pub const KIND_VEHICLE: u32 = 0x200;

/// Вид «торговец»: `[ДИЗ]` `sub_511D30` → `sub_511710(this, 0x400, имя)`, фабрика `sub_5156A0`.
pub const KIND_TRADER: u32 = 0x400;

/// Младший байт по умолчанию: `[ДИЗ 0x51173C: or eax, 0x10001]` — конструктор ставит его всем.
pub const TEAM_CREATED: u8 = 0x01;

/// Младший байт отряда игрока.
///
/// `[ДИЗ]` заход на карту `sub_5107C0` зовёт `sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)`, то есть
/// сносит всех, у кого в младшем байте есть бит, отличный от `0x04`; переживает смену карты
/// ровно он. Второй источник — вербовка `sub_5287F0`.
pub const TEAM_PLAYER_SQUAD: u8 = 0x04;

/// «Сама на карте»: `[ДИЗ 0x51173C]` — конструктор ставит этот бит вместе с младшим байтом.
pub const PLACE_ON_MAP: u32 = 0x0001_0000;

/// «Вид не сужать»: то же число, что и предел, и это не совпадение — `[ДИЗ]` все 24 сайта
/// широкого обхода пишут `push 0x700`.
pub const ANY_KIND: u32 = KIND_LIMIT;

/// «Чей не сужать»: `[ДИЗ 0x50DD1F: push 0xff]`. Сравнение идёт МЛАДШИМ БАЙТОМ, поэтому `0xFF`
/// и есть «любой».
pub const ANY_TEAM: u32 = 0xFF;

/// «Где не сужать»: `[ДИЗ 0x50DD1A: push 0x3b0000]`.
pub const ANY_PLACE: u32 = PLACE_LIMIT;

/// Слово `сущность+8` целиком — три независимые группы битов в одном числе.
///
/// `[ДИЗ 0x51174E: mov [esi+8], eax]` — одно слово, а не три поля: и пишется оно одной
/// инструкцией, и режется тремя масками (`0x516AC0`, `0x516670`, `0x515D40`), а не читается
/// по частям.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityWord(u32);

impl EntityWord {
    /// Слово, каким его кладёт базовый конструктор: `[ДИЗ 0x51173C: or eax, 0x10001]` —
    /// `вид | 0x10001`, то есть младший байт `1` и «сама на карте».
    #[must_use]
    pub const fn created(kind: u32) -> Self {
        Self(kind | PLACE_ON_MAP | TEAM_CREATED as u32)
    }

    /// Слово из сырого числа — для голденов и для записей, чей младший байт уже переписан.
    #[must_use]
    pub const fn from_raw(word: u32) -> Self {
        Self(word)
    }

    /// То же слово с ДРУГИМ младшим байтом.
    ///
    /// `[ДИЗ 0x51FDF0..0x51FE1D]` — «стереть весь младший байт и записать новый», а не «дописать
    /// бит»:
    ///
    /// ```text
    /// 0x51fdf7  mov   ecx,[esi+8]      ; слово
    /// 0x51fdfa  movzx eax,cl           ; старый младший байт, расширенный нулями
    /// 0x51fdfd  not   eax
    /// 0x51fdff  and   eax,ecx          ; слово &= ~старый байт  -- младший байт обнулён
    /// 0x51fe03  mov   [esi+8],eax
    /// 0x51fe1a  mov   eax,[ebp+0xc]
    /// 0x51fe1d  or    [esi+8],eax      ; слово |= новый байт
    /// ```
    ///
    /// Вербовка ходит той же дорогой, только не встроенной: `[ДИЗ 0x528A3C..0x528A50]` внутри
    /// `sub_5287F0` — `call 0x516670` (старый байт), `call 0x515A30` (И-НЕ: `0x515A3A
    /// and [ecx+8],eax`), `call 0x518F80` (ИЛИ: `0x518F86 or [ecx+8],eax`).
    #[must_use]
    pub const fn with_team(self, team: u8) -> Self {
        Self((self.0 & !0xFF) | team as u32)
    }

    /// Слово целиком.
    #[must_use]
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// Группа вида: `[ДИЗ 0x516AC0: mov eax,[ecx+8]; and eax,0x700]`.
    #[must_use]
    pub const fn kind(self) -> u32 {
        self.0 & KIND_LIMIT
    }

    /// Группа «чей»: `[ДИЗ 0x516670: movzx eax, byte ptr [ecx+8]]` — именно младший БАЙТ,
    /// расширенный нулями, а не слово под маской.
    #[must_use]
    pub const fn team(self) -> u8 {
        self.0 as u8
    }

    /// Группа «где»: `[ДИЗ 0x515D40: mov eax,[ecx+8]; and eax,0x3B0000]`.
    #[must_use]
    pub const fn place(self) -> u32 {
        self.0 & PLACE_LIMIT
    }
}

/// Отбор одной записи шагом итератора — `[ДИЗ 0x513B06..0x513B23]`:
///
/// ```text
/// 0x513b06  mov  ebx,[ebx+8]        ; слово сущности
/// 0x513b0b  and  eax,[ecx]          ; & маска вида
/// 0x513b0d  test eax,0x700          ; ... и внутри предела вида
/// 0x513b12  je   пропустить
/// 0x513b14  test [ecx+4],bl         ; ⚠️ ТОЛЬКО МЛАДШИЙ БАЙТ маски против младшего байта слова
/// 0x513b17  je   пропустить
/// 0x513b1c  and  eax,ebx            ; & маска состояния
/// 0x513b1e  test eax,0x3B0000       ; ... и внутри предела состояния
/// 0x513b23  jne  принять
/// ```
///
/// Все три пересечения обязаны быть непусты ОДНОВРЕМЕННО.
///
/// ⚠️ Средняя проверка — байтовая, и цена ошибки здесь — исчезающий отряд: маска захода на
/// карту `0xFFFFFFFB` против слова `0x10104` даёт по байту `0xFB & 0x04 == 0` (отказ), а по
/// полному слову дала бы `0xFFFFFFFB & 0x10104 == 0x10100` (приём) — и движок сносил бы
/// собственный отряд при каждой смене карты. Держится строкой голденов, а не чтением.
#[must_use]
pub fn selects(word: EntityWord, kind_mask: u32, team_mask: u32, place_mask: u32) -> bool {
    ((word.raw() & kind_mask) & KIND_LIMIT) != 0
        && ((team_mask as u8) & word.team()) != 0
        && ((word.raw() & place_mask) & PLACE_LIMIT) != 0
}

/// Одна занятая ячейка: слово вида и полезная нагрузка.
///
/// `[ДИЗ]` у оригинала в слоте лежит указатель на `BaseEntity` (таблица методов `0x690110`),
/// у которого `+4` номер (он же индекс слота), `+8` слово вида. Номер здесь не хранится: он и
/// ЕСТЬ индекс, дублировать его значило бы завести второй источник правды.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry<T> {
    word: EntityWord,
    payload: T,
}

impl<T> Entry<T> {
    /// Слово вида этой записи.
    #[must_use]
    pub const fn word(&self) -> EntityWord {
        self.word
    }

    /// Полезная нагрузка.
    #[must_use]
    pub const fn payload(&self) -> &T {
        &self.payload
    }
}

/// 256 слотов, каждый либо пуст, либо занят.
type SlotArray<T> = Box<[Option<Entry<T>>; SLOTS]>;

/// Реестр сущностей: массив на [`SLOTS`] слотов с дырами, где индекс слота ЕСТЬ номер сущности.
///
/// `[ДИЗ 0x516550]` один массив по `0x70F648` на весь запуск; обобщённость по `T` — уже решение
/// порта: само ядро про тела ничего не знает, полезную нагрузку в него вселяет вызывающий.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registry<T> {
    slots: SlotArray<T>,
}

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Registry<T> {
    /// Пустой реестр: `[ДИЗ 0x51656D: call 0x63FBA4]` — ленивый запуск обнуляет все `0x400` байта.
    ///
    /// ⛔ **Слоты собираются СРАЗУ В КУЧЕ, а не через `Box::new(array::from_fn(…))`.** У оригинала
    /// слот — четыре байта (указатель), и весь массив это `0x400` байт; у порта в слоте лежит само
    /// тело, поэтому массив весит больше мегабайта. `Box::new(array::from_fn(…))` сначала собрал бы
    /// его НА СТЕКЕ и только потом переложил в кучу: замер отладочной сборки — три кадра примерно
    /// по 322 КБ, 322 КБ и 966 КБ, итого около 1,6 МБ. У потока проверки стек 2 МБ, то есть запас
    /// был около десятой доли, и `RUST_MIN_STACK=1500000` роняет загрузку карты переполнением
    /// стека. Собирать через `Vec` — значит не иметь этого кадра вовсе.
    #[must_use]
    pub fn new() -> Self {
        let slots: Box<[Option<Entry<T>>]> = (0..SLOTS).map(|_| None).collect();
        let slots: SlotArray<T> = slots
            .try_into()
            .unwrap_or_else(|_| unreachable!("собрано ровно {SLOTS} слотов"));
        Self { slots }
    }

    /// Занят ли слот.
    #[must_use]
    pub fn is_occupied(&self, slot: usize) -> bool {
        self.entry(slot).is_some()
    }

    /// Запись слота целиком, либо `None` для дырки и для номера вне массива.
    #[must_use]
    pub fn entry(&self, slot: usize) -> Option<&Entry<T>> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    /// Нагрузка слота на чтение — то, ЧЕМ сущность является, без её слова вида.
    ///
    /// `[ДИЗ 0x516F38: mov [edx+eax*4], ecx]` у оригинала в слоте лежит сам объект, а слово `+8` —
    /// одно из его полей. Здесь слово отделено от нагрузки типом, поэтому дверей две; эта — к
    /// нагрузке.
    #[must_use]
    pub fn payload(&self, slot: usize) -> Option<&T> {
        self.entry(slot).map(Entry::payload)
    }

    /// [`Registry::payload`] на запись.
    ///
    /// ⛔ Слово вида отсюда НЕ достать, и это нарочно: единственный его писатель у живой записи —
    /// [`Registry::set_team`] (`sub_51FDF0`/`sub_5287F0`). Отдай эта дверь `&mut Entry`, и слово
    /// правилось бы мимо него.
    pub fn payload_mut(&mut self, slot: usize) -> Option<&mut T> {
        self.slots
            .get_mut(slot)?
            .as_mut()
            .map(|entry| &mut entry.payload)
    }

    /// Сколько слотов занято. Не путать со счётом по маске — тот идёт обходом.
    #[must_use]
    pub fn occupied(&self) -> usize {
        self.slots.iter().filter(|slot| slot.is_some()).count()
    }

    /// Положить запись в ЗАДАННЫЙ слот — шов для голденов, не игровой путь.
    ///
    /// Рабочий путь один — [`Registry::add`], и номер он выдаёт сам. Здесь номер задаётся,
    /// потому что голдены задают раскладку занятости: генератор `tools/gen_gold_registry.py`
    /// сеет массив в памяти образа напрямую (`harness.seed`), и дифф обязан повторить ровно ту
    /// же раскладку, включая занятый слот `0`, которого добавление не выдаёт никогда.
    ///
    /// ⛔ **Боевому коду здесь делать нечего**, оттого `#[doc(hidden)]`: рабочих путей ровно два —
    /// [`Registry::add`] (номер выдаётся) и [`Registry::erase`] (номер освобождается). Занятый
    /// слот эта функция не затирает, а роняет проверку: молчаливая перезапись мимо `erase`
    /// потеряла бы нагрузку, и «удалили не ту запись» осталось бы незаметным.
    ///
    /// # Паника
    ///
    /// Номер вне массива либо слот уже занят.
    #[doc(hidden)]
    pub fn seed_for_tests(&mut self, slot: usize, word: EntityWord, payload: T) {
        let cell = self
            .slots
            .get_mut(slot)
            .unwrap_or_else(|| panic!("номер сущности {slot} вне реестра (0..{SLOTS})"));
        assert!(
            cell.is_none(),
            "слот {slot} уже занят: засев не заменяет запись, для этого есть erase"
        );
        *cell = Some(Entry { word, payload });
    }

    /// Добавить сущность и вернуть её номер — `[ДИЗ 0x516E90..0x516F49]`:
    ///
    /// ```text
    /// 0x516eb7  mov  eax, 1             ; ищем с ИНДЕКСА 1
    /// 0x516ec0  cmp  dword [edx+eax*4], 0
    /// 0x516ec4  je   0x516F32           ; нашли дырку
    /// 0x516ec6  inc  eax
    /// 0x516ec7  cmp  eax, 0x100
    /// 0x516ecc  jl   0x516EC0
    ///           ... CasusImprovisus, строка 0x6908DC ...
    /// 0x516f32  mov  ecx, [ebp+8]       ; сущность
    /// 0x516f35  mov  [ecx+4], eax       ; сущность.номер = индекс
    /// 0x516f38  mov  [edx+eax*4], ecx   ; реестр[индекс] = сущность
    /// ```
    ///
    /// ⇒ номер — **первый свободный слот, начиная с единицы**, а не счётчик и не хеш. Номера
    /// **переиспользуются**: освободили слот 7 — следующая созданная получит 7. Монотонный
    /// счётчик здесь был бы дефектом, и голдены (`registry_add_slot.tsv`, раскладка `hole_at_3`)
    /// его валят.
    ///
    /// # Паника
    ///
    /// Все `1..=255` слоты заняты. У оригинала это `CasusImprovisus`, то есть исключение, а не тихая
    /// порча, — и здесь тоже громкий отказ. `[ДАН]` предел недостижим: максимум тел на карте
    /// среди 32 карт игры — 66 (`redhot`), плюс отряд.
    pub fn add(&mut self, word: EntityWord, payload: T) -> usize {
        for slot in FIRST_ASSIGNED_SLOT..SLOTS {
            if self.slots[slot].is_none() {
                self.slots[slot] = Some(Entry { word, payload });
                return slot;
            }
        }
        // Слот 0 добавление не занимает никогда, поэтому выдаётся 255 номеров, а не 256.
        panic!(
            "реестр сущностей переполнен: заняты все {} слотов ({FIRST_ASSIGNED_SLOT}..{SLOTS})",
            SLOTS - FIRST_ASSIGNED_SLOT
        );
    }

    /// Убрать сущность из слота и вернуть её нагрузку — `[ДИЗ 0x51F5B5..0x51F5CD]`:
    ///
    /// ```text
    /// 0x51f5b5  mov  eax,ecx           ; база массива
    /// 0x51f5b7  mov  ecx,[ebp+8]       ; сущность
    /// 0x51f5ba  mov  edx,[ecx+4]       ; её номер
    /// 0x51f5bd  cmp  [eax+edx*4],ecx   ; сверка «слот действительно мой»
    /// 0x51f5c0  jne  0x51F5E0          ; ...иначе CasusImprovisus
    /// 0x51f5c2  mov  dword [eax+edx*4],0   ; слот ОБНУЛЯЕТСЯ
    /// 0x51f5c9  mov  eax,[ecx]
    /// 0x51f5cb  push 1
    /// 0x51f5cd  call [eax]             ; удаляющий деструктор
    /// ```
    ///
    /// Слот именно **обнуляется**, а не выкидывается со сдвигом: на этом держится законность
    /// удаления во время чужого обхода. Деструктор здесь — обычное владение: нагрузка отдаётся
    /// вызывающему и роняется, когда тот её уронит.
    ///
    /// # Паника
    ///
    /// Слот пуст или лежит вне массива — у оригинала на этом месте исключение (сверка
    /// `реестр[номер] == сущность`, `0x51F5BD`), а не тихий возврат.
    pub fn erase(&mut self, slot: usize) -> T {
        let cell = self
            .slots
            .get_mut(slot)
            .unwrap_or_else(|| panic!("номер сущности {slot} вне реестра (0..{SLOTS})"));
        cell.take()
            .unwrap_or_else(|| panic!("в слоте {slot} нет сущности"))
            .payload
    }

    /// ⭐ Переписать МЛАДШИЙ БАЙТ слова живой записи — `[ДИЗ 0x528A3C..0x528A50]`, хвост вербовки
    /// `sub_5287F0`:
    ///
    /// ```text
    /// 0x528a3c  mov  ecx, ebx
    /// 0x528a3e  call 0x516670   ; movzx eax, byte [ecx+8]   -- старый младший байт
    /// 0x528a43  push eax
    /// 0x528a46  call 0x515a30   ; not eax; and [ecx+8], eax -- старый байт СНЯТ
    /// 0x528a4b  push [ebp+0xc]  ; новый байт (у приёма в отряд -- 4)
    /// 0x528a50  call 0x518f80   ; or  [ecx+8], eax          -- новый байт положен
    /// ```
    ///
    /// ⇒ смена стороны у оригинала — это правка слова ЖИВОЙ записи на месте: номер, вид и место
    /// у тела остаются прежними, вторая запись не заводится. То же одним выражением делает
    /// [`EntityWord::with_team`], и это её единственный боевой вызывающий.
    ///
    /// ⛔ **Без этого мутатора узкая маска отбирает неверно.** Пока все обходы порта идут широкой
    /// маской `0xFF`, завербованный со старым байтом `0x01` всё равно выдаётся; обход
    /// `walk(вид, 0x04, где)` его пропустит. Такие обходы вносят `R5`–`R9`.
    ///
    /// # Паника
    ///
    /// Слот пуст или лежит вне массива — как и у [`Registry::erase`]: `sub_5287F0` получает
    /// сущность из реестра, так что правая часть у оригинала всегда живая.
    pub fn set_team(&mut self, slot: usize, team: u8) {
        let entry = self
            .slots
            .get_mut(slot)
            .unwrap_or_else(|| panic!("номер сущности {slot} вне реестра (0..{SLOTS})"))
            .as_mut()
            .unwrap_or_else(|| panic!("в слоте {slot} нет сущности"));
        entry.word = entry.word.with_team(team);
    }

    /// Начало обхода — `[ДИЗ 0x5205F0..0x52062B]`: записать три маски, поставить
    /// `it[3] = база - 4`, `it[4] = база + 0x400` и СРАЗУ шагнуть на первый подходящий.
    ///
    /// ⚠️ «База минус четыре» — это не пустая предосторожность: первый же шаг попадает в слот
    /// `0`, и занятый слот `0` действительно выдаётся (раскладка `edges` голденов), хотя
    /// добавление его не занимает никогда.
    #[must_use]
    pub fn begin(&self, kind_mask: u32, team_mask: u32, place_mask: u32) -> Cursor {
        let mut cursor = Cursor {
            kind_mask,
            team_mask,
            place_mask,
            slot: 0,
            end: SLOTS,
        };
        cursor.settle(self);
        cursor
    }

    /// Обход как обычный итератор — удобство поверх [`Cursor`], не второй источник правды.
    ///
    /// Носителем истины остаётся курсор: он `Copy`, его можно сохранить между кадрами, и
    /// реестр между шагами свободен. Этот адаптер держит реестр взаймы и потому годится только
    /// там, где обход укладывается в одно выражение.
    pub fn walk(&self, kind_mask: u32, team_mask: u32, place_mask: u32) -> Walk<'_, T> {
        Walk {
            registry: self,
            cursor: self.begin(kind_mask, team_mask, place_mask),
        }
    }

    /// Групповой снос по трём маскам — разбор, адреса и инструкции в доке модуля, раздел
    /// «Групповой снос».
    ///
    /// Обход идёт ШИРОКИМИ масками, а три аргумента применяются к каждой записи ОТДЕЛЬНО, через
    /// три аксессора слова; шаг делается ПОСЛЕ того, как текущий слот обнулён. Возвращает,
    /// сколько записей снесено.
    ///
    /// ⛔ **Игрой пока не зовётся, и это названо вслух, а не спрятано.** Её вызывающий у
    /// оригинала — заход на карту, а у порта реестр сегодня заводится заново на каждую загрузку,
    /// так что сносить на заходе нечего. Вызывающий появится задачей `R8` вместе с тем, что
    /// заставит реестр пережить смену карты; адреса обеих сторон — в доке модуля, чтобы запись
    /// без вызывающего не завелась в реестре соответствий раньше самого вызывающего.
    pub fn erase_matching(&mut self, kind_mask: u32, team_mask: u32, place_mask: u32) -> usize {
        let mut cursor = self.begin(ANY_KIND, ANY_TEAM, ANY_PLACE);
        let mut removed = 0;
        while let Some(slot) = cursor.slot() {
            let word = self
                .entry(slot)
                .expect("курсор стоит на занятом слоте")
                .word();
            let hit = (word.kind() & kind_mask) != 0
                && (u32::from(word.team()) & team_mask) != 0
                && (word.place() & place_mask) != 0;
            if hit {
                self.erase(slot);
                removed += 1;
            }
            cursor.step(self);
        }
        removed
    }
}

/// Итератор реестра — пять слов: три маски, текущий слот, граница.
///
/// `[ДИЗ 0x5205F0]` `ret 0x10` при реестре в `ecx` — пять аргументов, а не четыре; Hex-Rays
/// теряет приёмник на всех сайтах, и в псевдокоде их видно четыре.
///
/// ⛔ **Это ЗНАЧЕНИЕ, а не заимствующий `Iterator`, и это несущее свойство.** `sub_557510`
/// кладёт пятёрку в поля объекта, а `sub_557090` двигает её по одной записи за КАДР: ход игрока
/// у движка — это обход реестра, растянутый по кадрам. Заодно отсюда естественно разрешается
/// удаление во время обхода: между шагами реестр никем не занят.
#[derive(Debug, Clone, Copy)]
pub struct Cursor {
    kind_mask: u32,
    team_mask: u32,
    place_mask: u32,
    slot: usize,
    end: usize,
}

/// Сравнение курсоров — ТОЛЬКО текущий слот и граница, `[ДИЗ 0x50DD4B: cmp eax,[ecx+0xc];
/// 0x50DD53: cmp eax,[ecx+0x10]]`: счёт `sub_50DD10` держит свой курсор в `[ebp-0x14]`, то есть
/// маски лежат по `+0`, `+4`, `+8`, а сверяются с концом только два последних поля.
///
/// ⚠️ Производное сравнение здесь было бы ловушкой, а не буквальностью: у [`Cursor::end`] маски
/// обнулены, и исчерпанный обход НЕ равнялся бы ей — `while курсор != Cursor::end()` крутился бы
/// вечно. Оригинал так и пишет (`0x50DD36..0x50DD61` — цикл именно по этому сравнению).
impl PartialEq for Cursor {
    fn eq(&self, other: &Self) -> bool {
        self.slot == other.slot && self.end == other.end
    }
}

impl Eq for Cursor {}

impl Cursor {
    /// Конец обхода — `[ДИЗ 0x5206F0..0x520717]`: три маски обнулены, текущий равен границе.
    /// Строится у оригинала ЗАНОВО каждую итерацию, отсюда почти одинаковые списки вызывающих
    /// у `begin` и `end`.
    #[must_use]
    pub const fn end() -> Self {
        Self {
            kind_mask: 0,
            team_mask: 0,
            place_mask: 0,
            slot: SLOTS,
            end: SLOTS,
        }
    }

    /// Дошёл ли обход до границы.
    #[must_use]
    pub const fn is_end(self) -> bool {
        self.slot >= self.end
    }

    /// Номер слота, на котором стоит курсор, либо `None` на границе.
    #[must_use]
    pub const fn slot(self) -> Option<usize> {
        if self.is_end() {
            None
        } else {
            Some(self.slot)
        }
    }

    /// Шаг — `[ДИЗ 0x513AF0]`: `+1` слот, пропуск пустых (`0x513B02 test ebx,ebx`), проверка
    /// трёх масок ([`selects`]); за границей текущий становится границей.
    pub fn step<T>(&mut self, registry: &Registry<T>) {
        self.slot += 1;
        self.settle(registry);
    }

    /// Довести курсор до ближайшего подходящего слота, начиная с текущего. Это вторая половина
    /// шага, вынесенная отдельно затем, что начало обхода делает ровно её же — оттого оно и
    /// ставит текущий на «слот минус один».
    fn settle<T>(&mut self, registry: &Registry<T>) {
        while self.slot < self.end {
            let matched = registry.entry(self.slot).is_some_and(|entry| {
                selects(
                    entry.word(),
                    self.kind_mask,
                    self.team_mask,
                    self.place_mask,
                )
            });
            if matched {
                return;
            }
            self.slot += 1;
        }
        self.slot = self.end;
    }
}

/// Адаптер [`Registry::walk`]: выдаёт подходящие записи по возрастанию слота, парой
/// «номер слота и запись».
///
/// Пара, а не голый номер: у оригинала шаг `sub_513AF0` уже держит УКАЗАТЕЛЬ на запись (`0x513B02
/// test ebx,ebx`, `0x513B06 mov ebx,[ebx+8]`), а разыменование итератора его просто отдаёт, —
/// так что второго обращения к массиву по номеру там нет вовсе. У порта голый номер заставлял
/// каждого вызывающего дописывать `entry(slot).expect(...)`: недостижимая паника, размноженная
/// по четырём местам.
#[derive(Debug)]
pub struct Walk<'a, T> {
    registry: &'a Registry<T>,
    cursor: Cursor,
}

impl<'a, T> Iterator for Walk<'a, T> {
    type Item = (usize, &'a Entry<T>);

    fn next(&mut self) -> Option<(usize, &'a Entry<T>)> {
        let slot = self.cursor.slot()?;
        let entry = self
            .registry
            .entry(slot)
            .expect("курсор останавливается только на занятом слоте");
        self.cursor.step(self.registry);
        Some((slot, entry))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ⛔ Пустой реестр собирается В КУЧЕ и не строит массив на стеке.
    ///
    /// Держит правку, сделанную после того, как `RUST_MIN_STACK=1500000` уронил загрузку карты
    /// переполнением стека: слот у порта несёт само тело, и `Box::new(array::from_fn(…))` собирал
    /// больше мегабайта во временном кадре. Здесь нагрузка нарочно взята крупной, а поток —
    /// нарочно с маленьким стеком: вернись `array::from_fn`, и он не поместится.
    ///
    /// ⚠️ Переполнение стека роняет процесс целиком, а не одну проверку, — это и есть отказ,
    /// просто шумный.
    #[test]
    fn an_empty_registry_is_built_on_the_heap_and_fits_a_small_stack() {
        /// Нагрузка размером с тело: у порта запись сцены — сотни байт, а не указатель.
        struct Bulky(#[allow(dead_code)] [u8; 1024]);

        let built = std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(|| Registry::<Bulky>::new().occupied())
            .expect("поток не завёлся")
            .join()
            .expect("сборка пустого реестра не поместилась в 128 КиБ стека");
        assert_eq!(built, 0, "свежий реестр обязан быть пуст");
    }

    /// Раскладка `mixed` голденов: две дырки в занятом диапазоне, занятый слот 255, слово без
    /// вида, слово с битом 18, слово с командой 0.
    fn mixed() -> Registry<usize> {
        let mut registry = Registry::new();
        for (slot, word) in [
            (2usize, 0x1_0101u32),
            (3, 0x1_0102),
            (4, 0x1_0104),
            (6, 0x2_0108),
            (7, 0x1_020A),
            (8, 0x1_0401),
            (9, 0x2_0204),
            (10, 0x4_0104),
            (11, 0x1_0100),
            (12, 0x1_0004),
            (13, 0x1_0404),
            (255, 0x2_0208),
        ] {
            registry.seed_for_tests(slot, EntityWord::from_raw(word), slot);
        }
        registry
    }

    fn walk(registry: &Registry<usize>, masks: (u32, u32, u32)) -> Vec<usize> {
        registry
            .walk(masks.0, masks.1, masks.2)
            .map(|(slot, _)| slot)
            .collect()
    }

    // -- мутация 1: маска команды по полному слову вместо младшего байта ---------------------

    /// ⭐ Заход на карту `sub_50B960(0x700, 0xFFFFFFFB, 0x3B0000)` НЕ выдаёт отряд.
    ///
    /// Реализация, которая пересекает маску со всем словом, слот 4 приняла бы
    /// (`0xFFFFFFFB & 0x10104 == 0x10100`), и движок сносил бы собственный отряд при каждой
    /// смене карты.
    #[test]
    fn the_team_mask_is_compared_byte_wise_so_the_squad_survives_a_map_change() {
        let registry = mixed();
        let yielded = walk(&registry, (ANY_KIND, 0xFFFF_FFFB, ANY_PLACE));
        assert!(
            !yielded.contains(&4),
            "слот 4 (слово 0x10104, отряд) выдан: маска сравнивается словом, а не байтом -- {yielded:?}"
        );
        assert_eq!(yielded, vec![2, 3, 6, 7, 8, 255]);
    }

    // -- мутация 2: вектор с уплотнением вместо массива с дырами -----------------------------

    /// ⭐ Удаление ТЕКУЩЕГО слота посреди обхода не меняет выдачу ничем.
    ///
    /// При уплотнении соседи сдвинулись бы и следующая запись выпала бы из выдачи.
    #[test]
    fn erasing_the_current_slot_mid_walk_changes_nothing_because_the_array_has_holes() {
        let masks = (ANY_KIND, ANY_TEAM, ANY_PLACE);
        let baseline = walk(&mixed(), masks);
        for step_at in 0..baseline.len() {
            let mut registry = mixed();
            let mut cursor = registry.begin(masks.0, masks.1, masks.2);
            let mut yielded = Vec::new();
            let mut index = 0;
            while let Some(slot) = cursor.slot() {
                yielded.push(slot);
                if index == step_at {
                    registry.erase(slot);
                    assert!(!registry.is_occupied(slot), "слот {slot} не обнулён");
                }
                cursor.step(&registry);
                index += 1;
            }
            assert_eq!(yielded, baseline, "удаление текущего на шаге {step_at}");
        }
    }

    /// Вторая половина того же: удалённый ВПЕРЕДИ выпадает из выдачи, и ровно он один.
    #[test]
    fn erasing_a_slot_ahead_of_the_walk_drops_exactly_that_slot() {
        let masks = (ANY_KIND, ANY_TEAM, ANY_PLACE);
        let baseline = walk(&mixed(), masks);
        for step_at in 0..baseline.len() - 1 {
            let victim = baseline[step_at + 1];
            let mut registry = mixed();
            let mut cursor = registry.begin(masks.0, masks.1, masks.2);
            let mut yielded = Vec::new();
            let mut index = 0;
            while let Some(slot) = cursor.slot() {
                yielded.push(slot);
                if index == step_at {
                    registry.erase(victim);
                }
                cursor.step(&registry);
                index += 1;
            }
            let expected: Vec<usize> = baseline.iter().copied().filter(|s| *s != victim).collect();
            assert_eq!(
                yielded, expected,
                "удаление слота впереди на шаге {step_at}"
            );
        }
    }

    // -- мутация 3: монотонный счётчик вместо первого свободного слота ------------------------

    /// ⭐ Номера ПЕРЕИСПОЛЬЗУЮТСЯ: дырка отдаётся раньше хвоста.
    ///
    /// Монотонный счётчик отдал бы здесь 4 и 5, а не 3 и 1.
    #[test]
    fn a_freed_slot_is_handed_out_again_before_the_tail() {
        let mut registry = Registry::new();
        for _ in 0..5 {
            registry.add(EntityWord::created(KIND_PEOPLE), 0usize);
        }
        registry.erase(3);
        assert_eq!(registry.add(EntityWord::created(KIND_PEOPLE), 1usize), 3);
        registry.erase(1);
        assert_eq!(registry.add(EntityWord::created(KIND_PEOPLE), 2usize), 1);
        assert_eq!(registry.add(EntityWord::created(KIND_PEOPLE), 3usize), 6);
    }

    /// Слот 0 не занимается никогда, хотя обход его выдаёт.
    #[test]
    fn slot_zero_is_never_assigned_but_is_still_walked() {
        let mut registry = Registry::new();
        assert_eq!(registry.add(EntityWord::created(KIND_PEOPLE), 0usize), 1);
        registry.seed_for_tests(0, EntityWord::created(KIND_PEOPLE), 99usize);
        assert_eq!(walk(&registry, (ANY_KIND, ANY_TEAM, ANY_PLACE)), vec![0, 1]);
    }

    // -- мутация 4: потеря зашитых пределов 0x700 / 0x3B0000 ---------------------------------

    /// ⭐ Пределы живут в шаге, а не в аргументе: самая широкая маска ничего не расширяет.
    #[test]
    fn the_hard_limits_live_in_the_step_and_no_argument_widens_them() {
        let registry = mixed();
        let by_kind = walk(&registry, (0xFFFF_FFFF, ANY_TEAM, ANY_PLACE));
        assert!(
            !by_kind.contains(&12),
            "слот 12 (слово 0x10004, в группе вида ноль) выдан -- предел 0x700 потерян"
        );
        let by_place = walk(&registry, (ANY_KIND, ANY_TEAM, 0xFFFF_FFFF));
        assert!(
            !by_place.contains(&10),
            "слот 10 (слово 0x40104, только бит 18) выдан -- предел 0x3B0000 потерян"
        );
        // Спутники: обход не пуст, значит «не выдан» объясняется пределом, а не немотой обхода.
        assert!(by_kind.contains(&2) && by_place.contains(&2));
    }

    // -- мутация 5: «все три пересечения» заменено на «любое из трёх» -------------------------

    /// ⭐ Нужны ВСЕ ТРИ пересечения одновременно.
    ///
    /// Слот 2 (`0x10101`) проходит по виду и по состоянию и НЕ проходит по команде `0x04`;
    /// «любое из трёх» выдало бы его.
    #[test]
    fn all_three_intersections_are_required_at_once() {
        let registry = mixed();
        let yielded = walk(
            &registry,
            (ANY_KIND, u32::from(TEAM_PLAYER_SQUAD), ANY_PLACE),
        );
        assert!(
            !yielded.contains(&2),
            "слот 2 выдан при маске команды 0x04 -- отбор стал «любое из трёх»: {yielded:?}"
        );
        assert!(yielded.contains(&4), "слот 4 (отряд) обязан быть выдан");
        assert_eq!(yielded, vec![4, 9, 13]);
    }

    // -- прочее ------------------------------------------------------------------------------

    /// Слово конструктора: `вид | 0x10001`, и три аксессора режут его тремя масками.
    #[test]
    fn the_constructor_word_is_kind_or_0x10001() {
        let word = EntityWord::created(KIND_VEHICLE);
        assert_eq!(word.raw(), 0x1_0201);
        assert_eq!(word.kind(), KIND_VEHICLE);
        assert_eq!(word.team(), TEAM_CREATED);
        assert_eq!(word.place(), PLACE_ON_MAP);
        let squad = word.with_team(TEAM_PLAYER_SQUAD);
        assert_eq!(squad.raw(), 0x1_0204, "младший байт переписывается целиком");
    }

    /// Счёт — это проход: `0x700` не равен сумме трёх одиночных видов, если в группе вида не
    /// ровно один бит.
    #[test]
    fn counting_is_a_walk_and_0x700_is_not_the_sum_of_three_kinds() {
        let mut registry = Registry::new();
        for (slot, word) in [(1usize, 0x1_0301u32), (2, 0x1_0001), (3, 0x1_0701)] {
            registry.seed_for_tests(slot, EntityWord::from_raw(word), slot);
        }
        let count = |kind| registry.walk(kind, ANY_TEAM, ANY_PLACE).count();
        assert_eq!(
            count(ANY_KIND),
            2,
            "слово без битов вида не считается вовсе"
        );
        // Слово с двумя битами вида считается дважды, с тремя -- трижды: равенство
        // «0x700 == 0x100 + 0x200 + 0x400» ломается в обе стороны.
        assert_eq!(
            count(KIND_PEOPLE) + count(KIND_VEHICLE) + count(KIND_TRADER),
            5
        );
    }

    /// Групповой снос ходит ШИРОКО и применяет три маски к каждой записи отдельно, а шаг делает
    /// после обнуления текущего слота.
    #[test]
    fn the_group_sweep_keeps_only_the_player_squad() {
        let mut registry = mixed();
        let removed = registry.erase_matching(ANY_KIND, 0xFFFF_FFFB, ANY_PLACE);
        assert_eq!(removed, 6, "снесены 2,3,6,7,8,255");
        let left = walk(&registry, (ANY_KIND, ANY_TEAM, ANY_PLACE));
        assert_eq!(left, vec![4, 9, 13], "переживает ровно младший байт 0x04");
        // Записи, невидимые для обхода (10 -- бит 18, 12 -- без вида), сносом не тронуты:
        // он ходит тем же шагом, что и обход.
        assert!(registry.is_occupied(10) && registry.is_occupied(12));
    }

    /// Курсор — сохраняемое значение: его можно отложить, реестр между шагами свободен.
    #[test]
    fn a_cursor_can_be_stored_between_steps_while_the_registry_is_edited() {
        let mut registry = mixed();
        let mut cursor = registry.begin(ANY_KIND, ANY_TEAM, ANY_PLACE);
        let stored = cursor;
        assert_eq!(stored.slot(), Some(2));
        registry.add(EntityWord::created(KIND_PEOPLE), 0usize);
        cursor.step(&registry);
        assert_eq!(cursor.slot(), Some(3));
        assert_eq!(stored.slot(), Some(2), "отложенный курсор не двигался");
        assert!(Cursor::end().is_end());
    }

    /// ⭐ Исчерпанный обход РАВЕН [`Cursor::end`], хотя маски у них разные.
    ///
    /// Производное сравнение сверяло бы и три маски, и `while курсор != Cursor::end()` крутился
    /// бы вечно — ровно то, к чему приглашает док у `end`. Оригинал сверяет два поля
    /// (`0x50DD4B`, `0x50DD53`).
    #[test]
    fn an_exhausted_cursor_equals_the_end_so_the_obvious_loop_terminates() {
        let registry = mixed();
        let mut cursor = registry.begin(ANY_KIND, ANY_TEAM, ANY_PLACE);
        let mut guard = 0;
        while cursor != Cursor::end() {
            cursor.step(&registry);
            guard += 1;
            assert!(guard <= SLOTS, "обход не сошёлся к Cursor::end()");
        }
        assert_eq!(cursor, Cursor::end());
        assert!(cursor.is_end());
        // Разные маски равенству не мешают, а разный слот -- мешает.
        assert_ne!(registry.begin(ANY_KIND, ANY_TEAM, ANY_PLACE), Cursor::end());
    }

    /// Переполнение — громкий отказ, а не тихая порча.
    #[test]
    #[should_panic(expected = "переполнен")]
    fn a_full_registry_refuses_loudly() {
        let mut registry = Registry::new();
        for _ in FIRST_ASSIGNED_SLOT..SLOTS {
            registry.add(EntityWord::created(KIND_PEOPLE), 0usize);
        }
        registry.add(EntityWord::created(KIND_PEOPLE), 0usize);
    }

    /// Удаление сверяет, что слот занят: расхождение слота и номера у оригинала — исключение.
    #[test]
    #[should_panic(expected = "нет сущности")]
    fn erasing_an_empty_slot_is_an_error() {
        let mut registry = Registry::<usize>::new();
        registry.erase(7);
    }

    /// ⭐ Вербовка правит слово ЖИВОЙ записи, и узкая маска сразу отвечает по-новому.
    ///
    /// Реализация, которая меняет только сторону тела и слово не трогает, здесь красная: слот 2
    /// не выйдет из обхода `0x04`, а номер, вид и место обязаны остаться прежними.
    #[test]
    fn recruiting_rewrites_the_low_byte_of_the_living_entry() {
        let mut registry = mixed();
        assert_eq!(walk(&registry, (ANY_KIND, 0x04, ANY_PLACE)), vec![4, 9, 13]);
        registry.set_team(2, TEAM_PLAYER_SQUAD);
        assert_eq!(
            walk(&registry, (ANY_KIND, 0x04, ANY_PLACE)),
            vec![2, 4, 9, 13],
            "завербованный не выдан узкой маской 0x04"
        );
        let word = registry.entry(2).expect("слот 2 занят").word();
        assert_eq!(word.raw(), 0x1_0104, "переписан ровно младший байт");
        assert_eq!(*registry.entry(2).expect("слот 2 занят").payload(), 2);
        // Прежний младший байт снят целиком, а не дополнен битом.
        assert_eq!(word.team(), TEAM_PLAYER_SQUAD);
    }

    /// Слот без записи менять некому: у оригинала сущность приходит из реестра.
    #[test]
    #[should_panic(expected = "нет сущности")]
    fn recruiting_an_empty_slot_is_an_error() {
        let mut registry = Registry::<usize>::new();
        registry.set_team(7, TEAM_PLAYER_SQUAD);
    }

    /// ⭐ `R4a2`: нагрузка правится НА МЕСТЕ, и слово вида этим не трогается.
    ///
    /// Дырка и номер вне массива отвечают `None`, а не паникой: у этой двери есть вызывающие,
    /// которые спрашивают про освободившийся номер (`GameScene::try_body_mut`).
    #[test]
    fn the_payload_is_edited_in_place_and_the_word_is_untouched() {
        let mut registry = mixed();
        *registry.payload_mut(4).expect("слот 4 занят") = 42;
        assert_eq!(registry.payload(4), Some(&42));
        assert_eq!(
            registry.entry(4).expect("слот 4 занят").word().raw(),
            0x1_0104,
            "правка нагрузки переписала слово вида"
        );
        assert_eq!(registry.payload(5), None, "дырка");
        assert_eq!(registry.payload_mut(5), None);
        assert_eq!(registry.payload(SLOTS), None, "номер вне массива");
        assert_eq!(registry.payload_mut(SLOTS), None);
    }
}
