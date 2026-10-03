//! Что делают вещи тела, когда оно гибнет: слот 3 `HumanDeathStrategy` (`sub_582180`) и учёт слотов, которым он пользуется.
//!
//! [`super::health::Health::is_dead`] отвечает, МЁРТВО ли тело; здесь — что с его ношей. Те же три функции,
//! что везде у инвентаря оригинала: `sub_520630` (итератор по группе слотов), `sub_516F50` (положить в группу),
//! `sub_51F670` (отвязать слот).
//!
//! # Инвентарь — один плоский вектор слотов, нарезанный на группы
//!
//! Именованных карманов нет: склад тела — один `vector<Thing*>`, «карман» — полуоткрытый диапазон индексов.
//! Границы — статическая таблица по VA `0x690014` (из сырого PE):
//!
//! ```text
//! 0, 1, 2, 3, 4, 8, 12, 22, -1
//! ```
//!
//! `sub_520630(storage, iter, g, mask)` превращает группу `g` в `[table[g], table[g + 1])` с двумя особыми
//! случаями: `g == 7` кончается на ТЕКУЩЕЙ длине вектора, `g == 8` не группа, а «всё» — со слота 1 до длины
//! ([`Group::range`]).
//!
//! # Какая группа какой карман
//!
//! Фабрика `sub_54C000` строит на стеке массив из семи пар `(группа, колонка)`; значения — настоящие
//! `mov dword ptr [ebp-N], imm` по `0x54C916..0x54C978` (дизассемблер):
//!
//! ```text
//! (1, 11) (2, 9) (3, 7) (4, 12) (5, 13) (7, 8) (6, 10)
//! ```
//!
//! Второе число пары индексирует массив описателей колонок спавн-таблицы по VA `0x704B88`: записи по 12 байт
//! `{const char *name; int cached_index; int ordinal}`, кэш на `+4`. Из PE ординалы называют колонки:
//!
//! ```text
//! 0 (people)  1 phase  2 zone  3 direction  4 quantity  5 label  6 team
//! 7 hands  8 backpack  9 body  10 implants  11 head  12 knee_left  13 knee_right
//! ```
//!
//! Подстановка даёт [`GROUPS`]:
//!
//! | group | slots      | spawn column | why the width fits            |
//! |-------|------------|--------------|-------------------------------|
//! | 1     | `1`        | `head`       | one hat                       |
//! | 2     | `2`        | `body`       | one suit of armour            |
//! | 3     | `3`        | `hands`      | one weapon                    |
//! | 4     | `4..8`     | `knee_left`  | a four-slot leg pouch         |
//! | 5     | `8..12`    | `knee_right` | the other one                 |
//! | 6     | `12..22`   | `implants`   | ten implant sockets           |
//! | 7     | `22..`     | `backpack`   | unbounded -- the vector grows |
//!
//! Это ЗАМЕНЯЕТ фразу об экипировке из заметки разведки `0x54C000` (`implants=1, grenades=2, weapons=3, ...`): она
//! берёт ВТОРОЕ число пары за id группы и подставляет колонки, которых в `Scripts/Spawn/*.txt` нет (`grenades`,
//! `weapons`, `armour`, `ammunition`). Заголовок там: `people phase zone quantity label direction team hands implants
//! backpack body head knee_left knee_right dont.spawn.if.no_space`. Та же ошибка была в доке `super::spawn_runtime`;
//! у `backpack` и `head` свои группы, у `backpack` единственная неограниченная.
//!
//! Подтверждение: `sub_516F50` даёт группе 6 единственный побочный эффект установки (предмет вида `8` регистрируется
//! `sub_516CD0(storage[19], ...)`, как и должно быть при ношении импланта), а `sub_51F670` даёт группам 2 и 3 свои
//! уведомления (`0x1E`, `0x1F`) и особый случай группы 3 с видом `1024` (оружие в руках).
//!
//! # Сама смерть (`sub_582180`)
//!
//! Два прохода, и оба НЕ дропы (`2047` в обоих — маска типов «принять всё», не id группы):
//!
//! 1. группа **6**, импланты: каждый слот отвязывается и вызывается `vtable[0]` предмета с `1` (скалярный удаляющий
//!    деструктор `Thing`, `sub_536630`), то есть импланты УНИЧТОЖАЮТСЯ;
//! 2. группа **8**, всё со слота 1: каждый слот отвязывается и отдаётся `sub_53DD60`, который дописывает его в мировой
//!    реестр по позиции, то есть настоящий ДРОП.
//!
//! Порядок важен, [`strip_on_death`] его хранит: импланты лежат внутри `[1, len)`, дроп первым положил бы их на землю.
//! Слот **0** не трогает ни один проход, и в него ничего не попадает: `sub_516F50` перенаправляет вставку в группу 0 (и
//! в псевдогруппу 8) в группу 7; писать туда может только [`Inventory::place`].
//!
//! # Куда падает предмет (`sub_546160`)
//!
//! Не в центр гекса: `sub_546900` переводит позицию трупа в гекс, `sub_546160` берёт его центр (`x + y * width`, 56 байт
//! на гекс) и РАЗБРАСЫВАЕТ тремя константами из `.data`, четыре случайных в таком порядке (`0x5461A6..0x546232`):
//!
//! ```text
//! magX = draw() * 0.45      // 0x692630 = 0x3EE66666
//! magY = draw() * 0.45
//! x = centre.x + (draw() < 0.5 ? -magX : magX)   // 0x682AB4 = 0.5, comiss/jbe
//! y = centre.y + (draw() < 0.5 ? -magY : magY)   // negation is xorps with the sign mask 0x682330
//! z = centre.z                                    // untouched -- items land at hex height
//! ```
//!
//! Предмет падает в квадрат `0.9 x 0.9` вокруг гекса, стоит ЧЕТЫРЕ выборки [`super::rng::Lehmer::next_f32`]
//! ([`scatter_drop`]); величина и знак отдельные, распределение симметрично, но не равномерно.
//!
//! Реестр (`sub_53DD60`, глобальный `dword_70FD10`) — вектор пар `(item, handle)`, ПЕРЕИСПОЛЬЗУЕТ первую освободившуюся
//! запись и пишет её индекс обратно в предмет, в то поле, где был индекс слота ([`WorldDrops`]).
//!
//! # Хвост, который описан, но не моделируется
//!
//! После проходов `sub_582180` оригинал зовёт `sub_548450(x, 1)` (пишет байт `+8`, передаёт `flag || (global & 2)` в `vtable[76]`
//! узла сцены) и ветвится по биту `0x200000` СУЩНОСТИ: взведён — `sub_546430` (снимает с регистрации, пишет `-1` в
//! id сцены, объект уходит из мира), нет — `storage->vtable[6](3)`, результат выбрасывается ([`corpse_fate`]).
//!
//! Бит ставит конвейер урона [`super::damage::tears_the_body_apart`]: `sub_584D60` суммирует снятое одним событием
//! и ставит `0x200000`, когда сумма достигает `explosion_damage_base` (`70`): «разорвано». Подробности — в доке `damage`.
//!
//! Бит убирает ТЕЛО, не добычу: оба прохода (в том числе `sub_53DD60`) идут ДО ветки, так что вещи уже на земле, когда
//! `sub_546430` снимает объект. Это держит `crate::level::scene::GameScene::retire_dead_body` и тест
//! `a_torn_apart_body_still_drops_its_loot_and_only_its_fate_changes`.
//!
//! Что рисует состояние `3`, не прочитано; тот же `vtable[6]` берёт `4` и `7` для лёгкой и тяжёлой реакций на удар
//! ([`super::damage::hit_reaction`]), так что `3` — один из семейства кодов состояний.
//!
//! Маски типов не моделируются: все вызовы на пути смерти передают `2047`, а таблица «предмет → бит типа» не
//! восстановлена, поэтому [`Inventory`] обходит группы целиком.

use serde::{Deserialize, Serialize};

use super::rng::Lehmer;
use std::ops::Range;

/// Полуширина квадрата разброса предмета, VA `0x692630` (`0x3EE66666`, это `0.45` в одинарной точности).
pub const DROP_SCATTER: f32 = 0.45;

/// Порог, с которым `sub_546160` сравнивает выборку знака, VA `0x682AB4`; строго МЕНЬШЕ — смещение отрицательное
/// (`comiss` + `jbe`, равное не переворачивает).
pub const DROP_SIGN_THRESHOLD: f32 = 0.5;

/// Границы групп слотов, VA `0x690014` (из PE). Группа `g < 7` покрывает `[GROUP_STARTS[g], GROUP_STARTS[g + 1])`;
/// группа 7 открыта (её собственная ветка `g == 7` кончается на длине вектора).
pub const GROUP_STARTS: [usize; 8] = [0, 1, 2, 3, 4, 8, 12, 22];

/// Сколько слотов у свежего склада до роста рюкзака: `GROUP_STARTS[7]`.
pub const FIXED_SLOTS: usize = GROUP_STARTS[7];

/// Бит сущности, по которому `sub_582180` ветвится после опустошения склада: взведён — тело уходит из мира ([`corpse_fate`]).
pub const VANISH_BIT: u32 = 0x0020_0000;

/// Один карман склада: id группы, как его берут функции оригинала.
///
/// [`Group::Everything`] — псевдогруппа `8`: «слот 1 до конца», так `sub_582180` обметает труп.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    /// Группа 0, слот 0. Вставка сюда не делается (`sub_516F50` перенаправляет её в [`Group::Backpack`]), проходы смерти его не читают.
    Reserved,
    Head,
    Body,
    /// Один слот: оружие в руках.
    Hands,
    KneeLeft,
    KneeRight,
    /// Десять гнёзд; уничтожаются вместе с телом, не дропаются.
    Implants,
    /// Единственная неограниченная группа: когда диапазон полон, вектор растёт.
    Backpack,
    /// Псевдогруппа `8`: слот 1 до конца, то есть все группы кроме [`Group::Reserved`].
    Everything,
}

/// Каждый реальный карман с колонкой `Scripts/Spawn/*.txt`, которая его заполняет, в порядке стекового массива
/// `sub_54C000` (док модуля). [`Group::Reserved`] и [`Group::Everything`] колонки не называют.
pub const GROUPS: [(Group, &str); 7] = [
    (Group::Head, "head"),
    (Group::Body, "body"),
    (Group::Hands, "hands"),
    (Group::KneeLeft, "knee_left"),
    (Group::KneeRight, "knee_right"),
    (Group::Backpack, "backpack"),
    (Group::Implants, "implants"),
];

impl Group {
    #[must_use]
    pub const fn code(self) -> usize {
        match self {
            Group::Reserved => 0,
            Group::Head => 1,
            Group::Body => 2,
            Group::Hands => 3,
            Group::KneeLeft => 4,
            Group::KneeRight => 5,
            Group::Implants => 6,
            Group::Backpack => 7,
            Group::Everything => 8,
        }
    }

    /// Обратное к [`Group::code`]; `None` для всего, что оригинал не передаёт.
    #[must_use]
    pub const fn from_code(code: usize) -> Option<Self> {
        match code {
            0 => Some(Group::Reserved),
            1 => Some(Group::Head),
            2 => Some(Group::Body),
            3 => Some(Group::Hands),
            4 => Some(Group::KneeLeft),
            5 => Some(Group::KneeRight),
            6 => Some(Group::Implants),
            7 => Some(Group::Backpack),
            8 => Some(Group::Everything),
            _ => None,
        }
    }

    #[must_use]
    pub fn spawn_column(self) -> Option<&'static str> {
        GROUPS
            .iter()
            .find(|(group, _)| *group == self)
            .map(|(_, column)| *column)
    }

    /// Обратное к [`Group::spawn_column`], точное: оригинал резолвит колонку по имени, не по префиксу или позиции.
    #[must_use]
    pub fn from_spawn_column(column: &str) -> Option<Self> {
        GROUPS
            .iter()
            .find(|(_, name)| *name == column)
            .map(|(group, _)| *group)
    }

    /// Диапазон слотов группы в складе из `len` слотов: арифметика `sub_520630` с обоими особыми случаями.
    #[must_use]
    pub fn range(self, len: usize) -> Range<usize> {
        match self {
            Group::Everything => 1..len,
            Group::Backpack => GROUP_STARTS[7]..len,
            other => {
                let code = other.code();
                GROUP_STARTS[code]..GROUP_STARTS[code + 1]
            }
        }
    }

    /// Куда на самом деле ложится вставка: `sub_516F50` сначала переписывает группы 0 и 8 в группу 7.
    #[must_use]
    const fn insert_target(self) -> Self {
        match self {
            Group::Reserved | Group::Everything => Group::Backpack,
            other => other,
        }
    }
}

/// Группа без свободного слота. Оригинал бросает `CasusImprovisus` (ветка `v3 != 7` в `sub_516F50`); [`Group::Backpack`] растёт и этого не даёт.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupFull {
    pub group: Group,
}

impl std::fmt::Display for GroupFull {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "slot group {} ({:?}) has no free slot",
            self.group.code(),
            self.group
        )
    }
}

/// Склад тела: плоский вектор слотов, нарезанный [`GROUP_STARTS`]. Обобщён по предмету: проходы оригинала чисто учётные.
/// Serde: склад едет в сейве целиком; generic-вывод требует `T: Serialize`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory<T> {
    slots: Vec<Option<T>>,
}

impl<T> Default for Inventory<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Inventory<T> {
    /// Пустой склад: [`FIXED_SLOTS`] пустых слотов, рюкзак с первого индекса за ними растёт.
    #[must_use]
    pub fn new() -> Self {
        Self {
            slots: (0..FIXED_SLOTS).map(|_| None).collect(),
        }
    }

    /// Текущее число слотов, `(this[16] - this[15]) >> 2` из `sub_520630` и `sub_516F50`; растёт только когда рюкзак переполняет
    /// фиксированный диапазон. Не `len`: слотов всегда не меньше [`FIXED_SLOTS`], и `is_empty` отвечал бы только `false`; смысл у [`Inventory::is_empty_of_items`].
    #[must_use]
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    #[must_use]
    pub fn is_empty_of_items(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    #[must_use]
    pub fn slot(&self, slot: usize) -> Option<&T> {
        self.slots.get(slot).and_then(Option::as_ref)
    }

    /// Изменяемый доступ к слоту. Оригинал хранит указатели (`AmmoDec`, `sub_5BA990`, пишет счётчик магазина прямо через
    /// сущность), а порт владеет предметами, поэтому «изменить, не двигая» идёт через слот, отдельно от [`Inventory::place`], который ЗАМЕНЯЕТ.
    pub fn slot_mut(&mut self, slot: usize) -> Option<&mut T> {
        self.slots.get_mut(slot).and_then(Option::as_mut)
    }

    /// Записать слот напрямую, вернув прежнее. Точки входа в оригинале нет (всё идёт через [`Inventory::insert`], слот 0 всегда пуст);
    /// нужна для сейва, тестов и слота 0; вектор не растит, индекс за концом отклоняется.
    /// Дорастить вектор слотов до `count` пустыми.
    ///
    /// Расти умеет только рюкзак ([`Inventory::insert`], `sub_516F50`), поэтому копии «слот в слот» (например
    /// [`super::carried::carry`]) обязаны сперва дорастить приёмник, иначе [`Inventory::place`] вернёт предмет, и вызывающий, игнорируя возврат, его потеряет.
    pub fn grow_to(&mut self, count: usize) {
        while self.slots.len() < count {
            self.slots.push(None);
        }
    }

    pub fn place(&mut self, slot: usize, item: T) -> Option<T> {
        match self.slots.get_mut(slot) {
            Some(cell) => cell.replace(item),
            None => Some(item),
        }
    }

    /// `sub_516F50`: положить `item` в первый свободный слот `group`, вернуть слот. Группы 0 и 8 сначала переписываются
    /// в рюкзак ([`Group::insert_target`]); полный рюкзак растёт на слот, любая другая полная группа — `CasusImprovisus`, здесь [`GroupFull`].
    pub fn insert(&mut self, group: Group, item: T) -> Result<usize, GroupFull> {
        let target = group.insert_target();
        let range = target.range(self.slot_count());
        if let Some(free) = range.clone().find(|slot| self.slots[*slot].is_none()) {
            self.slots[free] = Some(item);
            return Ok(free);
        }
        if target == Group::Backpack {
            self.slots.push(Some(item));
            return Ok(self.slot_count() - 1);
        }
        Err(GroupFull { group: target })
    }

    /// `sub_51F670`: опустошить слот и вернуть содержимое.
    pub fn take(&mut self, slot: usize) -> Option<T> {
        self.slots.get_mut(slot).and_then(Option::take)
    }

    /// Занятые слоты группы по порядку индексов: `sub_520630` плюс пропуск пустых из `sub_513B40`, маска типов `2047` (всё).
    pub fn iter_group(&self, group: Group) -> impl Iterator<Item = (usize, &T)> {
        group
            .range(self.slot_count())
            .filter_map(|slot| self.slots[slot].as_ref().map(|item| (slot, item)))
    }

    /// ВСЕ занятые слоты по порядку, без границ групп: `sub_520630` с `a3 == 8` (слот `1` до `(this[16] - this[15]) >> 2`);
    /// так `sub_566F50` ищет ключ от двери. Маска типов (`a4`) не применяется: категорий у порта нет, вызывающему нужны `key(...)`, он узнаёт их по варианту.
    pub fn iter_items(&self) -> impl Iterator<Item = (usize, &T)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(slot, item)| item.as_ref().map(|item| (slot, item)))
    }

    /// Занятые слоты ВНЕ `group` по порядку: то, что читает скан Finder/Taker тракта доставки. Предмет в гнезде — часть тела, а не
    /// ноша: гнёзда группы 6 «уничтожаются вместе с телом» ([`strip_on_death`]), и глагола «вынуть имплант» в игре нет.
    /// ОТСТУПЛЕНИЕ: скан сужен до свободных слотов (оригинальный `sub_628D50` читает ранг 6 со склада не-гражданского
    /// владельца), чтобы установленный имплант базы данных не отдавался Тору; см. [`crate::logic::bring`].
    pub fn iter_items_outside(&self, group: Group) -> impl Iterator<Item = (usize, &T)> {
        let excluded = group.range(self.slot_count());
        self.slots
            .iter()
            .enumerate()
            .filter(move |(slot, item)| !excluded.contains(slot) && item.is_some())
            .map(|(slot, item)| (slot, item.as_ref().expect("filtered above")))
    }

    /// Опустошить группу в порядке [`Inventory::iter_group`].
    pub fn drain_group(&mut self, group: Group) -> Vec<T> {
        let slots: Vec<usize> = group
            .range(self.slot_count())
            .filter(|slot| self.slots[*slot].is_some())
            .collect();
        slots
            .into_iter()
            .filter_map(|slot| self.slots[slot].take())
            .collect()
    }
}

/// Что два прохода `sub_582180` сделали с вещами тела.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Spoils<T> {
    /// Проход 1, группа 6: импланты удалены.
    pub destroyed: Vec<T>,
    /// Проход 2, группа 8: всё остальное отдано миру.
    pub dropped: Vec<T>,
}

/// Инвентарная половина `sub_582180`: уничтожить импланты, затем дропнуть остальное. Порядок обязателен: группа 8 содержит группу 6.
pub fn strip_on_death<T>(inventory: &mut Inventory<T>) -> Spoils<T> {
    let destroyed = inventory.drain_group(Group::Implants);
    let dropped = inventory.drain_group(Group::Everything);
    Spoils { destroyed, dropped }
}

/// Кто решает, уходит ли запись сущности, когда тело гибнет: не «всегда удалять», а «спросить стратегию гибели».
///
/// `[ДИЗ 0x518C04..0x518C16]` — `sub_518BC0` («сущность выбывает») берёт объект по `начинка+0x2C`, зовёт его **слот 3**
/// и кладёт ответ в `bl`:
///
/// ```text
/// 0x518c04  mov  ecx, [esi + 0x2c]     ; обработчик = стратегия гибели
/// 0x518c07  test ecx, ecx / je         ; нет обработчика -> итог остаётся ложью
/// 0x518c0b  mov  eax, [ecx]            ; таблица методов
/// 0x518c0e  push dword [esi + 0x1c]    ; сама сущность
/// 0x518c11  mov  eax, [eax + 0xc]      ; +0xC = СЛОТ 3
/// 0x518c14  call eax
/// 0x518c16  mov  bl, al                ; итог = ответ слота 3
/// ```
///
/// и `[ДИЗ 0x518C28..0x518C63]` — `test bl,bl; je выход`, при ненулевом `mov ecx, 0x70F648; call 0x51F590`: обнуление слота
/// реестра плюс удаляющий деструктор.
///
/// # Четыре стратегии и их ответы
///
/// Слоты 3 всех четырёх таблиц прочитаны до `ret`
///
/// | стратегия | слот 3 | ответ | доказательство |
/// |---|---|---|---|
/// | [`Self::Human`] | `sub_582180` | **1** | `[ДИЗ 0x5823BB: mov al,1]` — единственное присваивание `al` на всю функцию, единственный `ret 8` на `0x5823CE` |
/// | [`Self::Trader`] | `sub_5823E0` | **1** | `[ДИЗ 0x5824DB: mov al,1]`, единственный `ret 8` на `0x5824EC` |
/// | [`Self::Vehicle`] | `sub_5824F0` | **1** | `[ДИЗ 0x5826AB: mov al,1]`, единственный `ret 8` на `0x5826BE` |
/// | [`Self::FeralCar`] | `sub_582050` | **0** | `[ДИЗ 0x582164: xor al,al]`, единственный `ret 8` на `0x582175`, `mov al` в теле нет |
///
/// Отказывает ровно один обработчик, и такая сущность после гибели остаётся в реестре, с целой наглядной частью, в позе смерти.
///
/// # Кто какую стратегию несёт
///
/// `[ДИЗ 0x514EDE, 0x514F03, 0x514F08, 0x514F22]` — фабрика человека `sub_514E90` кладёт стратегию в поле сущности при
/// СОЗДАНИИ: `push 0` (вид), `call 0x5806C0` (фабрика стратегий), `mov [esi + 0x2c], ebx`. Фабрику стратегий зовут
/// четверо `[ДАН, граф вызовов]`: `sub_514E90` (человек), `sub_5156A0` (торговец), `sub_5157D0` (техника) и `sub_596E20`.
/// Первые три — те же фабрики `EntityBuilder`, что раздают вид записи ([`super::spawn_runtime::entity_word_for`]), поэтому
/// стратегия берётся от секции расстановки: [`super::spawn_runtime::death_strategy_for`].
///
/// Соответствие «фабрика → стратегия» снято дизассемблером у всех трёх: `[ДИЗ 0x514F03: push 0]` человек (`sub_514E90`),
/// `[ДИЗ 0x5156F2: push 1]` торговец (`sub_5156A0`), `[ДИЗ 0x515864: push 2]` техника (`sub_5157D0`), следом у каждого
/// `call 0x5806C0`. Сама фабрика — таблица переходов: `[ДИЗ 0x5806C6: cmp eax, 3]`, `[ДИЗ 0x5806CB: jmp dword [eax*4 + 0x580730]]`,
/// по `0x580730` четыре адреса `0x5806D2 / 0x5806E8 / 0x5806FE / 0x580714`, каждый пишет свою таблицу методов:
/// `[ДИЗ 0x5806E0: mov [eax], 0x694764]`, `[ДИЗ 0x5806F6: 0x694808]`, `[ДИЗ 0x58070C: 0x6947AC]`, `[ДИЗ 0x580722: 0x694858]`.
///
/// # [`Self::FeralCar`] порт никому не раздаёт
///
/// Четвёртую стратегию подменяют на живой сущности: `sub_51FB70(начинка, стратегия)` — «удалить старую, записать новую» в
/// `начинка+0x2C` `[ПСК 0x51FB70]`, и единственный, кто зовёт `sub_5806C0(3)`, — `sub_596E20` `[ДАН, граф вызовов]`, его зовут
/// разборщики ключевых слов поведения (`nonstop`, `a_bot`, `t_bot`, `r_bot`, `fixednpc`, …). Какому слову это соответствует,
/// разведкой не установлено: отчёт ставит `[ВЫВ]` по соседству строк и оговаривает «Соседство строк — не доказательство
/// назначения; проверять надо по данным уровней». Выбрать писателя значило бы решить за разведку (запрет 2 регламента),
/// поэтому порт стратегию заводит и её ответ переносит, а раздаёт только шов проверок.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DeathStrategy {
    /// `StrategyDetail::HumanDeathStrategy`, таблица `0x694764`.
    Human,
    /// `StrategyDetail::TraderDeathStrategy`, таблица `0x694808`.
    Trader,
    /// `StrategyDetail::VehicleDeathStrategy`, таблица `0x6947AC`.
    Vehicle,
    /// `StrategyDetail::FeralCarDeathStrategy`, таблица `0x694858`; единственная, что отказывает.
    FeralCar,
}

impl DeathStrategy {
    /// Ответ слота 3: уходит ли запись из реестра, когда тело гибнет (таблица и доказательства в [`DeathStrategy`]).
    #[must_use]
    pub const fn erases_the_registry_entry(self) -> bool {
        match self {
            Self::Human | Self::Trader | Self::Vehicle => true,
            Self::FeralCar => false,
        }
    }
}

/// Что остаётся от тела после опустошения склада.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CorpseFate {
    /// `sub_546430`: снято со сцены, id затёрт `-1`; тела нет.
    RemovedFromScene,
    /// `storage->vtable[6](3)`: объект остаётся и принимает состояние `3`. Что оно значит, не установлено; вариант называет ветку, не эффект.
    CorpseState,
}

/// Закрывающая ветка `sub_582180` по [`VANISH_BIT`] умирающей СУЩНОСТИ (не склада).
#[must_use]
pub const fn corpse_fate(entity_flags: u32) -> CorpseFate {
    if entity_flags & VANISH_BIT != 0 {
        CorpseFate::RemovedFromScene
    } else {
        CorpseFate::CorpseState
    }
}

/// У трупа свой дом, потому что запись сущности его не переживёт.
///
/// `[ДИЗ 0x518C5B..0x518C63]`: на пути смерти между `push dword [esi+0x1c]` и `call 0x51f590` нет ни одной инструкции,
/// узел показа со сцены не снимается; у двух других путей удаления (`sub_50B960`, `sub_5C6960`) там `sub_546430`
/// («освободить место в складе сцены»). `[ДИЗ 0x545AD0..0x545B5D]`: разрушитель `GraphHuman` место тоже не освобождает, среди
/// 141 байта нет обращений к `[esi+4]` (номер места в складе). `[ДИЗ 0x5823B0..0x5823B9]`: наглядной части велят играть
/// движение №3 (`mov eax,[ebx]; push 3; mov eax,[eax+0x18]; call eax`).
///
/// Труп у оригинала — не сущность, а осиротевший узел показа: сущность уничтожена (`sub_51F590` обнуляет слот и зовёт
/// удаляющий деструктор), объект показа живёт в складе сцены сам, застыв на движении смерти.
///
/// # Что дом несёт
///
/// Только показ: после смерти у оригинала ничего другого не остаётся. Читатели мёртвого тела бывают двух видов:
///
/// * логические (сторона, имя, гекс, здоровье, очки хода, склад, занятость клетки): порт читает их обходом общего списка,
///   у оригинала такого чтения нет, список трупа его не содержит. Они перестанут видеть труп вместе со снятием записи;
/// * показ: три разовых пуша, которые порт переустанавливает после каждой пересборки уровня (`GameScene::all_body_transforms`,
///   `..._stance_pools`, `..._held_kinds`; пересборку гоняет `Scripts/acts/_bus_turn.act` каждый ход на `china_town`). Они ходят
///   обходом общего списка и исчезли бы вместе с записью, а фигура трупа уехала бы туда, где тело стояло при загрузке.
///
/// Нагрузка параметр `D`, как у [`WorldDrops`]: состав показа вселяет `crate::level::scene`.
///
/// # Номер переиспользуется, поэтому дом список, а не таблица по номеру
///
/// `[ДИЗ 0x516EB7..0x516ECC]`: добавление отдаёт первый свободный слот с единицы, метки поколения нет ни одного бита, так что
/// освободившийся номер достаётся следующему телу. У оригинала труп не спутать с новым жильцом по устройству: он лежит в
/// складе сцены с независимой нумерацией (`sub_401460` кладёт объект показа в первую дырку своего массива `[ПСК 0x401460]`).
/// Поэтому [`Corpse::was_number`] — память о прежнем номере, не ключ: новое тело с тем же номером лежащий труп не трогает.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Corpse<D> {
    was_number: usize,
    display: D,
}

impl<D> Corpse<D> {
    /// Номер сущности, который тело носило при жизни: память, не ключ ([`Corpses`]).
    #[must_use]
    pub const fn was_number(&self) -> usize {
        self.was_number
    }

    /// Показ трупа: единственное, что от него осталось.
    #[must_use]
    pub const fn display(&self) -> &D {
        &self.display
    }

    /// [`Corpse::display`] на запись: список рисуемых тел плотный, и сдвиг доходит до трупа (`GameScene::undraw_bodies`).
    pub fn display_mut(&mut self) -> &mut D {
        &mut self.display
    }
}

/// Все трупы карты: склад сцены оригинала в том виде, в каком его видит порт (см. [`Corpse`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Corpses<D> {
    entries: Vec<Corpse<D>>,
}

impl<D> Default for Corpses<D> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D> Corpses<D> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Положить труп, вернув место в списке. Дырок и переиспользования мест нет: у оригинала место в складе сцены после смерти не
    /// освобождается (`[ДИЗ 0x545AD0..0x545B5D]`); склад либо пересоздаётся на уровень, либо места копятся до конца запуска, у порта дом живёт одну карту.
    pub fn lay(&mut self, was_number: usize, display: D) -> usize {
        self.entries.push(Corpse {
            was_number,
            display,
        });
        self.entries.len() - 1
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Все трупы в порядке гибели.
    pub fn iter(&self) -> impl Iterator<Item = &Corpse<D>> {
        self.entries.iter()
    }

    /// [`Corpses::iter`] на запись.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Corpse<D>> {
        self.entries.iter_mut()
    }

    /// Трупы под прежним номером `number`: их может быть несколько, номер выдаётся заново.
    pub fn of_number(&self, number: usize) -> impl Iterator<Item = &Corpse<D>> {
        self.entries
            .iter()
            .filter(move |corpse| corpse.was_number == number)
    }
}

/// Переворачивает ли выборка знака смещение в отрицательную сторону: `sub_546160` сравнивает `comiss` с [`DROP_SIGN_THRESHOLD`] и
/// пропускает отрицание на `jbe`, порог не переворачивает (строго меньше).
#[must_use]
pub fn sign_flips(draw: f32) -> bool {
    draw < DROP_SIGN_THRESHOLD
}

/// Разброс `sub_546160`: куда падает ОДИН предмет с центром гекса `hex_centre`. Четыре выборки в порядке оригинала (обе величины, затем
/// оба знака); высота как есть; арифметика в `f32` (`mulss`, `xorps` со знаковой маской, `addss`).
pub fn scatter_drop(hex_centre: [f32; 3], rng: &mut Lehmer) -> [f32; 3] {
    let magnitude_x = rng.next_f32() * DROP_SCATTER;
    let magnitude_y = rng.next_f32() * DROP_SCATTER;
    let offset_x = if sign_flips(rng.next_f32()) {
        -magnitude_x
    } else {
        magnitude_x
    };
    let offset_y = if sign_flips(rng.next_f32()) {
        -magnitude_y
    } else {
        magnitude_y
    };
    [
        hex_centre[0] + offset_x,
        hex_centre[1] + offset_y,
        hex_centre[2],
    ]
}

/// Предмет на земле, как его пишет `sub_53DD60`: предмет и куда упал.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GroundItem<T> {
    pub item: T,
    pub position: [f32; 3],
}

/// Мировой реестр упавших вещей: `sub_53DD60` над глобальным `dword_70FD10`.
///
/// Вектор с дырками: изъятие освобождает запись, следующий дроп переиспользует самую раннюю, и возвращаемый индекс осмыслен;
/// оригинал пишет его обратно в предмет. Serde: разбросанное по полу едет в сейве вместе с дырками (индексы повторных дропов).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldDrops<T> {
    entries: Vec<Option<GroundItem<T>>>,
}

impl<T> Default for WorldDrops<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> WorldDrops<T> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Положить предмет на землю; вернуть индекс записи: самой ранней свободной или новой в конце.
    pub fn add(&mut self, item: T, position: [f32; 3]) -> usize {
        let ground = GroundItem { item, position };
        match self.entries.iter().position(Option::is_none) {
            Some(free) => {
                self.entries[free] = Some(ground);
                free
            }
            None => {
                self.entries.push(Some(ground));
                self.entries.len() - 1
            }
        }
    }

    /// Поднять предмет, освободив запись для следующего дропа.
    pub fn take(&mut self, index: usize) -> Option<GroundItem<T>> {
        self.entries.get_mut(index).and_then(Option::take)
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<&GroundItem<T>> {
        self.entries.get(index).and_then(Option::as_ref)
    }

    /// Число записей вместе с дырками: `(end - begin) / 8` оригинала.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Предметы на земле с индексами; дырки пропускаются.
    pub fn iter(&self) -> impl Iterator<Item = (usize, &GroundItem<T>)> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.as_ref().map(|ground| (index, ground)))
    }
}

/// Вся смерть тела: опустошить склад, затем разложить уцелевшее вокруг `hex_centre`, по одному [`scatter_drop`] на предмет.
/// Возврат — индексы дропнутых по порядку и уничтоженные импланты (они `world` не касаются и выборок не тратят).
pub fn die_over_hex<T>(
    inventory: &mut Inventory<T>,
    world: &mut WorldDrops<T>,
    hex_centre: [f32; 3],
    rng: &mut Lehmer,
) -> (Vec<T>, Vec<usize>) {
    let spoils = strip_on_death(inventory);
    let indices = spoils
        .dropped
        .into_iter()
        .map(|item| {
            let position = scatter_drop(hex_centre, rng);
            world.add(item, position)
        })
        .collect();
    (spoils.destroyed, indices)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Таблица границ с VA `0x690014` литералом: правка [`GROUP_STARTS`] красная здесь, а не молча перекраивает карманы.
    #[test]
    fn group_starts_match_the_table_in_the_binary() {
        assert_eq!(GROUP_STARTS, [0, 1, 2, 3, 4, 8, 12, 22]);
        assert_eq!(FIXED_SLOTS, 22);
    }

    /// Точный диапазон каждой ограниченной группы и ширины из дока модуля: по слоту на голову/тело/руки, по четыре на колено, десять гнёзд.
    #[test]
    fn each_bounded_group_covers_its_own_range() {
        let len = FIXED_SLOTS;
        assert_eq!(Group::Reserved.range(len), 0..1);
        assert_eq!(Group::Head.range(len), 1..2);
        assert_eq!(Group::Body.range(len), 2..3);
        assert_eq!(Group::Hands.range(len), 3..4);
        assert_eq!(Group::KneeLeft.range(len), 4..8);
        assert_eq!(Group::KneeRight.range(len), 8..12);
        assert_eq!(Group::Implants.range(len), 12..22);
        assert_eq!(Group::Implants.range(len).count(), 10);
    }

    /// Два диапазона до ДЛИНЫ вектора, не до записи таблицы: рюкзак и «всё»; на выросшем векторе, чтобы ловить конец на `GROUP_STARTS[7]`.
    #[test]
    fn open_ended_groups_follow_the_vector_length() {
        let len = FIXED_SLOTS + 3;
        assert_eq!(Group::Backpack.range(len), 22..25);
        assert_eq!(Group::Everything.range(len), 1..25);
    }

    /// «Всё» начинается со слота 1: резервный слот вне любого обхода.
    #[test]
    fn everything_skips_the_reserved_slot() {
        assert_eq!(Group::Everything.range(FIXED_SLOTS).start, 1);
        assert!(!Group::Everything
            .range(FIXED_SLOTS)
            .contains(&Group::Reserved.range(FIXED_SLOTS).start));
    }

    /// Id групп туда-обратно с числами вызовов оригинала; 9 не группа.
    #[test]
    fn group_codes_round_trip_and_stop_at_eight() {
        for code in 0..=8 {
            let group = Group::from_code(code).expect("0..=8 are all groups");
            assert_eq!(group.code(), code);
        }
        assert_eq!(Group::from_code(9), None);
    }

    /// Исправленное соответствие колонок, по карманам вручную, а не циклом по [`GROUPS`], чтобы правка таблицы краснела независимо.
    #[test]
    fn each_pocket_names_its_spawn_column() {
        assert_eq!(Group::Head.spawn_column(), Some("head"));
        assert_eq!(Group::Body.spawn_column(), Some("body"));
        assert_eq!(Group::Hands.spawn_column(), Some("hands"));
        assert_eq!(Group::KneeLeft.spawn_column(), Some("knee_left"));
        assert_eq!(Group::KneeRight.spawn_column(), Some("knee_right"));
        assert_eq!(Group::Backpack.spawn_column(), Some("backpack"));
        assert_eq!(Group::Implants.spawn_column(), Some("implants"));
        assert_eq!(Group::Reserved.spawn_column(), None);
        assert_eq!(Group::Everything.spawn_column(), None);
    }

    /// Поиск колонки точный и обратен [`Group::spawn_column`]; `knee` префикс двух колонок и не резолвится ни в одну.
    #[test]
    fn column_lookup_is_exact_and_inverse() {
        for (group, column) in GROUPS {
            assert_eq!(Group::from_spawn_column(column), Some(group));
        }
        assert_eq!(Group::from_spawn_column("knee"), None);
        assert_eq!(Group::from_spawn_column("implant"), None);
        assert_eq!(Group::from_spawn_column("team"), None);
    }

    /// Свежий склад: 22 пустых слота.
    #[test]
    fn a_fresh_inventory_is_all_fixed_slots_and_no_items() {
        let inventory: Inventory<&str> = Inventory::new();
        assert_eq!(inventory.slot_count(), FIXED_SLOTS);
        assert!(inventory.is_empty_of_items());
        // «Нет предметов» не «нет слотов»: все 22 на месте, свободны.
        assert_eq!(inventory.iter_group(Group::Everything).count(), 0);
    }

    /// Вставка ложится в первый свободный слот своего диапазона, вторая в четырёхслотовую группу берёт следующий.
    #[test]
    fn insert_fills_the_first_free_slot_of_the_group() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.insert(Group::Hands, "mag31"), Ok(3));
        assert_eq!(inventory.insert(Group::KneeLeft, "clip_a"), Ok(4));
        assert_eq!(inventory.insert(Group::KneeLeft, "clip_b"), Ok(5));
        assert_eq!(inventory.slot(3), Some(&"mag31"));
        assert_eq!(inventory.slot(4), Some(&"clip_a"));
        assert_eq!(inventory.slot(5), Some(&"clip_b"));
    }

    /// Однослотовая группа отказывает второму предмету, как бросает `sub_516F50`, и называет группу.
    #[test]
    fn a_full_bounded_group_is_refused() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.insert(Group::Body, "combat_suit"), Ok(2));
        assert_eq!(
            inventory.insert(Group::Body, "second_suit"),
            Err(GroupFull { group: Group::Body })
        );
        assert_eq!(inventory.slot(2), Some(&"combat_suit"));
    }

    /// Рюкзак не отказывает: за слотом 21 вектор растёт по слоту на предмет.
    #[test]
    fn the_backpack_grows_instead_of_refusing() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.insert(Group::Backpack, "first"), Ok(22));
        assert_eq!(inventory.slot_count(), FIXED_SLOTS + 1);
        assert_eq!(inventory.insert(Group::Backpack, "second"), Ok(23));
        assert_eq!(inventory.slot_count(), FIXED_SLOTS + 2);
        assert_eq!(inventory.slot(23), Some(&"second"));
    }

    /// Освободившийся слот рюкзака заполняется до роста вектора: оригинал сначала ищет дырку.
    #[test]
    fn a_freed_backpack_slot_is_reused_before_growing() {
        let mut inventory = Inventory::new();
        inventory.insert(Group::Backpack, "first").expect("empty");
        inventory.insert(Group::Backpack, "second").expect("grows");
        assert_eq!(inventory.take(22), Some("first"));
        assert_eq!(inventory.insert(Group::Backpack, "third"), Ok(22));
        assert_eq!(inventory.slot_count(), FIXED_SLOTS + 2);
    }

    /// Обе не-цели перенаправляются в рюкзак (начальная перепись `sub_516F50`), в слот 0 вставить нельзя.
    #[test]
    fn group_zero_and_group_eight_insert_into_the_backpack() {
        let mut inventory = Inventory::new();
        assert_eq!(inventory.insert(Group::Reserved, "a"), Ok(22));
        assert_eq!(inventory.insert(Group::Everything, "b"), Ok(23));
        assert_eq!(inventory.slot(0), None);
    }

    /// Итерация даёт занятые слоты по порядку и пропускает дырки.
    #[test]
    fn iteration_walks_occupied_slots_in_order() {
        let mut inventory = Inventory::new();
        inventory.insert(Group::KneeLeft, "a").expect("free");
        inventory.insert(Group::KneeLeft, "b").expect("free");
        inventory.insert(Group::KneeLeft, "c").expect("free");
        inventory.take(5);
        let seen: Vec<(usize, &str)> = inventory
            .iter_group(Group::KneeLeft)
            .map(|(slot, item)| (slot, *item))
            .collect();
        assert_eq!(seen, vec![(4, "a"), (6, "c")]);
    }

    /// Тело с одним предметом каждого вида по порядку слотов.
    fn loaded_body() -> Inventory<&'static str> {
        let mut inventory = Inventory::new();
        inventory.insert(Group::Head, "helmet").expect("free");
        inventory.insert(Group::Body, "combat_suit").expect("free");
        inventory.insert(Group::Hands, "mag31").expect("free");
        inventory.insert(Group::KneeLeft, "clip").expect("free");
        inventory.insert(Group::KneeRight, "grenade").expect("free");
        inventory
            .insert(Group::Implants, "electric_implant")
            .expect("free");
        inventory.insert(Group::Backpack, "medikit").expect("free");
        inventory
    }

    /// Инвентарная половина `sub_582180` целиком: импланты уничтожены, остальное дропнуто по порядку слотов, склад пуст.
    #[test]
    fn death_destroys_the_implants_and_drops_the_rest_in_slot_order() {
        let mut inventory = loaded_body();
        assert!(
            !inventory.is_empty_of_items(),
            "a loaded body carries items"
        );
        let spoils = strip_on_death(&mut inventory);
        assert_eq!(spoils.destroyed, vec!["electric_implant"]);
        assert_eq!(
            spoils.dropped,
            vec![
                "helmet",
                "combat_suit",
                "mag31",
                "clip",
                "grenade",
                "medikit"
            ]
        );
        assert!(inventory.is_empty_of_items());
    }

    /// Порядок проходов отдельно: имплант не должен упасть на землю (при перестановке красен этот тест, а тест выше всё ещё учитывает все предметы).
    #[test]
    fn an_implant_never_reaches_the_ground() {
        let mut inventory = loaded_body();
        let spoils = strip_on_death(&mut inventory);
        assert!(!spoils.dropped.contains(&"electric_implant"));
        assert_eq!(spoils.destroyed.len(), 1);
    }

    /// Все десять гнёзд умирают вместе, ни одно не дропается.
    #[test]
    fn every_implant_socket_is_destroyed() {
        let mut inventory = Inventory::new();
        for _ in 0..10 {
            inventory.insert(Group::Implants, "implant").expect("free");
        }
        assert_eq!(
            inventory.insert(Group::Implants, "eleventh"),
            Err(GroupFull {
                group: Group::Implants
            })
        );
        let spoils = strip_on_death(&mut inventory);
        assert_eq!(spoils.destroyed.len(), 10);
        assert!(spoils.dropped.is_empty());
    }

    /// Ни один проход не читает слот 0; оригинал положить туда не может, поэтому нижняя граница обхода проверяется через [`Inventory::place`].
    #[test]
    fn the_reserved_slot_survives_death() {
        let mut inventory = loaded_body();
        assert_eq!(inventory.place(0, "reserved"), None);
        let spoils = strip_on_death(&mut inventory);
        assert!(!spoils.dropped.contains(&"reserved"));
        assert!(!spoils.destroyed.contains(&"reserved"));
        assert_eq!(inventory.slot(0), Some(&"reserved"));
    }

    /// Тело без вещей умирает, ничего не производя.
    #[test]
    fn an_empty_body_yields_no_spoils() {
        let mut inventory: Inventory<&str> = Inventory::new();
        let spoils = strip_on_death(&mut inventory);
        assert!(spoils.destroyed.is_empty());
        assert!(spoils.dropped.is_empty());
    }

    /// Содержимое рюкзака за фиксированными слотами тоже дропается: обход идёт до длины вектора, не до слота 21.
    #[test]
    fn grown_backpack_slots_are_dropped_as_well() {
        let mut inventory = Inventory::new();
        for name in ["a", "b", "c"] {
            inventory.insert(Group::Backpack, name).expect("grows");
        }
        assert_eq!(inventory.slot_count(), FIXED_SLOTS + 3);
        let spoils = strip_on_death(&mut inventory);
        assert_eq!(spoils.dropped, vec!["a", "b", "c"]);
    }

    /// [`Inventory::place`] отказывает индексу за концом, не растит вектор и возвращает предмет.
    #[test]
    fn place_refuses_a_slot_past_the_end() {
        let mut inventory: Inventory<&str> = Inventory::new();
        assert_eq!(inventory.place(FIXED_SLOTS, "nowhere"), Some("nowhere"));
        assert_eq!(inventory.slot_count(), FIXED_SLOTS);
    }

    /// Ответ стратегии гибели логический, не правило: красная и на «всегда удалять» (`FeralCar` ответит `true`), и на «никогда» (остальные `false`).
    #[test]
    fn the_death_strategy_answers_and_exactly_one_of_the_four_refuses() {
        assert!(DeathStrategy::Human.erases_the_registry_entry());
        assert!(DeathStrategy::Trader.erases_the_registry_entry());
        assert!(DeathStrategy::Vehicle.erases_the_registry_entry());
        assert!(
            !DeathStrategy::FeralCar.erases_the_registry_entry(),
            "sub_582050 отвечает 0 [ДИЗ 0x582164: xor al,al] -- такая сущность ОСТАЁТСЯ в реестре"
        );
        // Отказ ровно один: «всегда удалять» и «никогда не удалять» здесь одинаково красные.
        let all = [
            DeathStrategy::Human,
            DeathStrategy::Trader,
            DeathStrategy::Vehicle,
            DeathStrategy::FeralCar,
        ];
        assert_eq!(
            all.iter()
                .filter(|strategy| strategy.erases_the_registry_entry())
                .count(),
            3
        );
    }

    /// Закрывающая ветка по собственному биту сущности.
    #[test]
    fn the_vanish_bit_decides_the_corpse() {
        assert_eq!(VANISH_BIT, 0x0020_0000);
        assert_eq!(corpse_fate(VANISH_BIT), CorpseFate::RemovedFromScene);
        assert_eq!(corpse_fate(0), CorpseFate::CorpseState);
        assert_eq!(corpse_fate(!VANISH_BIT), CorpseFate::CorpseState);
        assert_eq!(corpse_fate(VANISH_BIT | 0x1), CorpseFate::RemovedFromScene);
    }

    /// Обе константы разброса — dword из бинарника, закреплены по БИТАМ, чтобы десятичный литерал с близким округлением упал.
    #[test]
    fn the_scatter_constants_are_the_dwords_in_the_binary() {
        assert_eq!(DROP_SCATTER.to_bits(), 0x3EE6_6666);
        assert_eq!(DROP_SIGN_THRESHOLD.to_bits(), 0x3F00_0000);
    }

    /// Дроп остаётся внутри квадрата `0.9 x 0.9` вокруг центра гекса и не двигается по z.
    #[test]
    fn a_drop_lands_within_the_scatter_square_at_hex_height() {
        let mut rng = Lehmer::new(99);
        let centre = [10.0, -4.0, 2.5];
        for _ in 0..500 {
            let landed = scatter_drop(centre, &mut rng);
            assert!((landed[0] - centre[0]).abs() <= DROP_SCATTER);
            assert!((landed[1] - centre[1]).abs() <= DROP_SCATTER);
            assert_eq!(landed[2], centre[2]);
        }
    }

    /// Ровно четыре выборки на предмет в порядке оригинала (величина x, величина y, знак x, знак y); воспроизведено вручную по поток с тем же зерном.
    #[test]
    fn the_scatter_spends_four_draws_in_the_originals_order() {
        let mut rng = Lehmer::new(4242);
        let landed = scatter_drop([0.0, 0.0, 0.0], &mut rng);

        let mut mirror = Lehmer::new(4242);
        let magnitude_x = mirror.next_f32() * DROP_SCATTER;
        let magnitude_y = mirror.next_f32() * DROP_SCATTER;
        let sign_x = mirror.next_f32();
        let sign_y = mirror.next_f32();
        let expected_x = if sign_flips(sign_x) {
            -magnitude_x
        } else {
            magnitude_x
        };
        let expected_y = if sign_flips(sign_y) {
            -magnitude_y
        } else {
            magnitude_y
        };
        assert_eq!(landed, [expected_x, expected_y, 0.0]);

        // Съедено четыре выборки и не больше: потоки остаются в ногу.
        assert_eq!(rng.next_f32(), mirror.next_f32());
    }

    /// Достижимы оба знака: закрепление одной ветки упало бы здесь.
    #[test]
    fn the_scatter_reaches_both_sides_of_the_hex() {
        let mut rng = Lehmer::new(7);
        let mut left = false;
        let mut right = false;
        for _ in 0..200 {
            let landed = scatter_drop([0.0, 0.0, 0.0], &mut rng);
            if landed[0] < 0.0 {
                left = true;
            }
            if landed[0] > 0.0 {
                right = true;
            }
        }
        assert!(left && right, "left {left}, right {right}");
    }

    /// Порог исключающий снизу, как `comiss` + `jbe`: ровно `0.5` не переворачивает, ulp ниже переворачивает, верхняя половина нет. Проверка на самом правиле, зерна с точным `0.5` не гарантированы.
    #[test]
    fn only_a_draw_strictly_below_the_threshold_flips_the_sign() {
        assert!(!sign_flips(DROP_SIGN_THRESHOLD));
        assert!(sign_flips(f32::from_bits(
            DROP_SIGN_THRESHOLD.to_bits() - 1
        )));
        assert!(sign_flips(0.0));
        assert!(!sign_flips(1.0));
    }

    /// Реестр дописывает, пока дырок нет.
    #[test]
    fn world_drops_append_in_order() {
        let mut world = WorldDrops::new();
        assert!(world.is_empty());
        assert_eq!(world.add("a", [0.0; 3]), 0);
        assert!(!world.is_empty());
        assert_eq!(world.add("b", [1.0; 3]), 1);
        assert_eq!(world.len(), 2);
        assert_eq!(world.get(1).map(|ground| ground.item), Some("b"));
    }

    /// Изъятие оставляет дырку, следующий дроп берёт САМУЮ РАННЮЮ, а не конец: `sub_53DD60` сканирует с начала до роста.
    #[test]
    fn world_drops_reuse_the_earliest_hole_before_growing() {
        let mut world = WorldDrops::new();
        for name in ["a", "b", "c"] {
            world.add(name, [0.0; 3]);
        }
        assert_eq!(world.take(2).map(|ground| ground.item), Some("c"));
        assert_eq!(world.take(0).map(|ground| ground.item), Some("a"));
        assert_eq!(world.add("d", [0.0; 3]), 0);
        assert_eq!(world.add("e", [0.0; 3]), 2);
        assert_eq!(world.add("f", [0.0; 3]), 3);
        assert_eq!(world.len(), 4);
    }

    /// Повторное изъятие той же записи или за концом даёт `None`, не панику.
    #[test]
    fn taking_a_free_or_missing_entry_is_none() {
        let mut world = WorldDrops::new();
        world.add("a", [0.0; 3]);
        assert!(world.take(0).is_some());
        assert!(world.take(0).is_none());
        assert!(world.take(9).is_none());
    }

    /// Итерация пропускает дырки и сообщает уцелевшие индексы.
    #[test]
    fn world_drop_iteration_skips_holes() {
        let mut world = WorldDrops::new();
        for name in ["a", "b", "c"] {
            world.add(name, [0.0; 3]);
        }
        world.take(1);
        let seen: Vec<(usize, &str)> = world
            .iter()
            .map(|(index, ground)| (index, ground.item))
            .collect();
        assert_eq!(seen, vec![(0, "a"), (2, "c")]);
    }

    /// Смерть целиком: импланты уничтожены без выборок, остальное падает вокруг гекса трупа.
    #[test]
    fn dying_over_a_hex_scatters_the_drops_and_burns_four_draws_each() {
        let mut inventory = loaded_body();
        let mut world = WorldDrops::new();
        let mut rng = Lehmer::new(2026);
        let centre = [5.0, 6.0, 1.0];

        let (destroyed, indices) = die_over_hex(&mut inventory, &mut world, centre, &mut rng);

        assert_eq!(destroyed, vec!["electric_implant"]);
        assert_eq!(indices, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(world.iter().count(), 6);
        assert!(world
            .iter()
            .all(
                |(_, ground)| (ground.position[0] - centre[0]).abs() <= DROP_SCATTER
                    && ground.position[2] == centre[2]
            ));

        // Шесть дропнутых по четыре выборки, имплант не тратил ни одной.
        let mut mirror = Lehmer::new(2026);
        for _ in 0..24 {
            let _ = mirror.next_f32();
        }
        assert_eq!(rng.next_f32(), mirror.next_f32());
    }

    /// Труп ложится в дом с прежним номером, и номер память, не ключ.
    #[test]
    fn a_corpse_remembers_the_number_it_had_while_alive() {
        let mut corpses: Corpses<&str> = Corpses::new();
        assert!(corpses.is_empty());
        assert_eq!(corpses.lay(7, "hacker"), 0);
        assert_eq!(corpses.lay(3, "gaper"), 1);
        assert_eq!(corpses.len(), 2);
        assert!(!corpses.is_empty());
        let laid: Vec<(usize, &str)> = corpses
            .iter()
            .map(|corpse| (corpse.was_number(), *corpse.display()))
            .collect();
        assert_eq!(laid, vec![(7, "hacker"), (3, "gaper")]);
    }

    /// Труп ПЕРЕЖИВАЕТ выдачу его прежнего номера новому телу: дом-отображение «номер → труп» красное двояко (второй труп под `7` затёр бы первого, а живое тело с `7` спуталось бы с обоими).
    #[test]
    fn a_reused_number_neither_displaces_a_corpse_nor_merges_with_it() {
        let mut corpses: Corpses<&str> = Corpses::new();
        corpses.lay(7, "hacker");
        // Слот 7 освободился и достался новому телу; оно погибло следующим, тот же номер.
        corpses.lay(7, "new_tenant");
        corpses.lay(9, "gaper");
        assert_eq!(corpses.len(), 3, "ни один труп не затёрт");
        let under_seven: Vec<&str> = corpses
            .of_number(7)
            .map(|corpse| *corpse.display())
            .collect();
        assert_eq!(under_seven, vec!["hacker", "new_tenant"]);
        assert_eq!(corpses.of_number(9).count(), 1);
        assert_eq!(corpses.of_number(8).count(), 0, "под 8 никто не гиб");
    }

    /// Показ трупа правится на месте: список рисуемых тел плотный, и сдвиг доходит до трупа.
    #[test]
    fn a_corpses_display_can_be_edited_in_place() {
        let mut corpses: Corpses<usize> = Corpses::new();
        corpses.lay(7, 4);
        corpses.lay(3, 9);
        for corpse in corpses.iter_mut() {
            *corpse.display_mut() -= 1;
        }
        let shifted: Vec<usize> = corpses.iter().map(|corpse| *corpse.display()).collect();
        assert_eq!(shifted, vec![3, 8]);
        // Номера не тронуты: сдвигается показ, а не память о номере.
        let numbers: Vec<usize> = corpses.iter().map(Corpse::was_number).collect();
        assert_eq!(numbers, vec![7, 3]);
    }

    /// Полная группа сообщает о себе словами, которые можно унести в лог.
    #[test]
    fn a_full_group_says_which_one() {
        let full = GroupFull {
            group: Group::Hands,
        };
        assert_eq!(full.to_string(), "slot group 3 (Hands) has no free slot");
    }
}
