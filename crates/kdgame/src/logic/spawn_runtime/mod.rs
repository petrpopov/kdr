//! Превращает разобранный `Scripts/Spawn/<level>.txt` ([`super::spawn::SpawnTable`]) и `.grid`
//! ([`super::grid::Grid`]) в конкретный список персонажей, которых уровень должен поставить —
//! «фабрика спавна» оригинала `sub_54C000`
//! (одно тело за вызов). Чистая логика: ничего не рисует и не читает диск.
//!
//! # Порядок фабрики на одно тело (`sub_54C000`)
//!
//! ```text
//! find a free hex in the entry's zone -> none free: this body does not appear
//! create the entity by its `people` name
//! set its faction type (player=4 / enemy=2 / civilian=8 / none=1, sub_549160; anything else
//!   would be an exception in the original -- never seen in the shipped `team` corpus)
//! assign its `label` (ai.txt row)
//! assign its zone
//! resolve `direction` into one concrete facing (sub_54B1D0, see below)
//! place it on the hex and rotate it to that facing
//! ```
//!
//! [`populate`] делает это по разу на каждое запрошенное тело каждой [`SpawnEntry`], чей [фильтр
//! фазы](phase_matches) принимает `phase` вызывающего, беря гексы из [`super::grid::Grid::regions`]
//! в порядке сетки
//! и помечая занятые до конца вызова (бухгалтерия зон и мест, [`SpawnProblem`] — в доке [`populate`]).
//!
//! # Микроязык направления (`sub_54B1D0`)
//!
//! Ячейка `direction` — не один угол, а поток чисел, разбитый запятыми на группы: одиночное `a`
//! даёт пару `(a, 0)`, два числа — `(a, b - a)`. Все пары ячейки идут в один вектор; ОДНА
//! выбирается **равномерно случайно**
//! (целый жребий, [`Lehmer::next_below`]), итоговый курс — `base + f32_draw * span` (вещественный
//! жребий, [`Lehmer::next_f32`]): ячейка — набор кандидатных ДУГ циферблата, а не один курс.
//! Пустая ячейка даёт `0.0` и НЕ тратит ни одного жребия ([`resolve_direction`]).
//!
//! **Час циферблата превращается в угол при ТОКЕНИЗАЦИИ, а не после жребия.** Числа ячейки — часы
//! 12-часового циферблата, токенизатор оригинала `sub_54A140` переводит каждое сразу при чтении
//! (`-(h + 6) * 30` градусов, инвариант [`crate::logic::facing`]); `sub_54B1D0` выше видит только
//! углы. Порт так же: [`parse_direction_arcs`] переводит каждый конец, так что дуги, жребий и
//! [`PlacedCharacter::facing_degrees`] — в хранимых ГРАДУСАХ, а `"12-1, 4-6"` читается как `[(-540,
//! 330), (-300, -60)]`, не `[(12, -11), (4, 2)]`.
//! Порядок не косметика. Отображение аффинно, и до/после жребия угол тот же
//! (`converting_before_the_roll_matches_converting_after_it`), но только перевод ПЕРВЫМ сохраняет
//! честность значения пустой ячейки: «ячейка пуста» у `sub_54B1D0` —
//! литерал `0.0` **уже в хранимой конвенции** (`if (*this == v6) return 0.0;`), т.е. взгляд вдоль
//! `-Y`, тот же `0`, что пишет сброс тела (`sub_436830`). Протащи сырые часы дальше — этот `0`
//! встретит
//! [`crate::logic::facing::facing_degrees_from_clock_hour`] с её охраной `hour == 0 -> 12`, прочтёт
//! как двенадцать часов и повернёт тело на 180° не туда (регрессия жила один коммит).
//!
//! # Фильтр фазы (`sub_54AA10`)
//!
//! Список [`SpawnEntry::phase`] записи сверяется с `phase` вызывающего через [`phase_matches`]:
//! НЕпустой список должен содержать фазу; ПУСТОЙ принимается только при `phase == -1` — литерал,
//! который зашит в `sub_54B490`
//! (слот 12 vtable — скриптовое `spawnz(X)`, НЕ загрузка уровня). При фазе `>= 0` запись с пустой
//! фазой не ставится никогда, при `-1` ставятся только они (дизассемблер и почему `-1` — «строки
//! только для скрипта» — в [`phase_matches`]).
//!
//! # Правило сложности (`sub_50D980`)
//!
//! Колонка `quantity` записи — **не** число тел, которое ставит оригинал: каждая запись проходит
//! через `GameLogicDetail::DifficultyRespawnerRule` (`sub_50D980`), масштабирующую `quantity`
//! текущей сложностью; её `Applies`
//! (`sub_4DC160`) — константа `return 1`, так что она применяется КО ВСЕМ записям без исключения
//! ([`difficulty_respawner_adjust`], [`Difficulty`]). Без неё порт ставил **на 25 % больше врагов,
//! чем оригинал при сложности по умолчанию,
//! и в 2.5 раза больше, чем на лёгкой**.
//!
//! # Сопоставление колонок снаряжения
//!
//! Семь колонок предметов оригинала — **те же семь, что разбирает crate**, и каждая заполняет свой
//! диапазон плоского вектора слотов тела. `sub_54C000` парит их на стеке как `(группа слотов,
//! ординал колонки)`;
//! обе половины доказаны байтами в доке [`super::death`] (она владеет машиной слотов):
//!
//! | column | slot group | slots |
//! |--------------|------------|-----------|
//! | `head` | 1 | `1` |
//! | `body` | 2 | `2` |
//! | `hands` | 3 | `3` |
//! | `knee_left` | 4 | `4..8` |
//! | `knee_right` | 5 | `8..12` |
//! | `implants` | 6 | `12..22` |
//! | `backpack` | 7 | `22..` |
//!
//! Прежнее чтение (набор из `implants`, `grenades`, `weapons`, … без `backpack` и `head`) было
//! неверно: второе число пары принято за id слота, колонки названы чужим словарём (см.
//! [`super::death`], рекон `0x54C000`).
//! [`ITEM_SLOTS`] разрешает все 7 полей в порядке [`super::spawn::ITEM_COLUMNS`] (порядок колонок
//! файла, НЕ порядок массива пар — оригинал разрешает колонки по имени). Каждая ячейка `(~ …)`
//! тратит один целый жребий
//! ([`Lehmer::next_below`]); порядок на тело (сначала направление, затем 7 слотов в порядке
//! колонок) — выбор порта, у оригинала не восстановлен.

use super::death;
use super::facing::facing_degrees_from_clock_hour;
use super::grid::Grid;
use super::hex;
use super::people::PeopleTables;
use super::registry::{self, EntityWord, Registry};
use super::rng::Lehmer;
use super::spawn::{ItemCell, Section, SpawnEntry, SpawnTable};
use super::trade::{self, DeadTraders, StockEntry};
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

type ItemSlot = (&'static str, fn(&SpawnEntry) -> &ItemCell);

/// Каждое предметное поле [`SpawnEntry`] с именем слота, под которым его отдаёт
/// [`PlacedCharacter::items`]; порядок — [`super::spawn::ITEM_COLUMNS`] (порядок файла, не
/// 7-колоночный порядок оригинала).
const ITEM_SLOTS: [ItemSlot; 7] = [
    ("hands", |entry| &entry.hands),
    ("implants", |entry| &entry.implants),
    ("backpack", |entry| &entry.backpack),
    ("body", |entry| &entry.body),
    ("head", |entry| &entry.head),
    ("knee_left", |entry| &entry.knee_left),
    ("knee_right", |entry| &entry.knee_right),
];

/// Одно размещённое тело — результат одного вызова фабрики (`sub_54C000`).
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedCharacter {
    /// `sys_name`, из которого создано тело: `people.txt`, `tech.txt` или колонка торговца в
    /// `traders.txt` по [`Self::section`] (как у [`SpawnEntry::people`]).
    pub person: String,
    pub section: Section,
    /// Индекс в [`Grid`] (`Grid::hexes`).
    pub hex: usize,
    /// Мировая позиция, копия `Grid::hexes[hex].center`; пересчёта координат не нужно.
    pub position: [f32; 3],
    /// Результат [`resolve_direction`] по ячейке [`SpawnEntry::direction`]: ХРАНИМЫЙ курс в
    /// ГРАДУСАХ, уже снятый с циферблата — `RotZ(facing_degrees)` — его мировая трансформация, а
    /// [`crate::logic::facing::forward`] от неё — куда он СМОТРИТ (четверть оборота).
    /// Не час: через [`crate::logic::facing::facing_degrees_from_clock_hour`] второй раз пропускать нельзя.
    pub facing_degrees: f32,
    pub team: String,
    pub label: String,
    /// Регион `.grid`, где строка ставит тела, — третий ключ счётчиков убитых
    /// (`crate::logic::kills`), копия, чтобы смерть тела нашла свою строку спавна.
    /// `String::new()` для члена отряда, посаженного [`crate::logic::squad::land`] без строки
    /// таблицы.
    pub zone: String,
    /// 1-базный номер записи [`SpawnEntry`], как у [`SpawnEntry::record`]; несколько тел одной
    /// записи (`quantity > 1`) делят его.
    pub record: usize,
    /// Запись на каждый слот [`ITEM_SLOTS`], всегда все 7 (пустой слот — пустой `Vec`): список
    /// фиксированной формы удобнее индексировать, чем молча теряющий пустые слоты.
    pub items: Vec<(&'static str, Vec<String>)>,
}

/// Почему запись не поставила (все) запрошенные тела ([`populate`], гейт
/// [`SpawnEntry::dont_spawn_if_no_space`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpawnProblem {
    /// `zone` записи не называет ни одного региона [`Grid`] уровня.
    UnknownZone { record: usize, zone: String },
    /// Зона есть, но свободные гексы кончились до того, как поставили все запрошенные; `placed` —
    /// сколько встало (`0..wanted`).
    NoSpace {
        record: usize,
        zone: String,
        wanted: u32,
        placed: u32,
    },
    /// `people` записи — не `sys_name`, известный [`PeopleTables`] для её [`Section`]
    /// ([`Section::People`] по `people.txt`, [`Section::Vehicles`] по `tech.txt`;
    /// [`Section::Traders`] так не сообщается, см. [`populate`]).
    /// Не одна из двух веток `spawnerr.log` оригинала (те — `UnknownZone`/`NoSpace`), так что
    /// [`SpawnEntry::dont_spawn_if_no_space`] её не подавляет.
    UnknownPerson { record: usize, person: String },
}

impl std::fmt::Display for SpawnProblem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpawnProblem::UnknownZone { record, zone } => {
                write!(formatter, "record {record}: unknown zone {zone:?}")
            }
            SpawnProblem::NoSpace {
                record,
                zone,
                wanted,
                placed,
            } => write!(
                formatter,
                "record {record}: zone {zone:?} placed {placed} of {wanted} requested"
            ),
            SpawnProblem::UnknownPerson { record, person } => {
                write!(formatter, "record {record}: unknown person {person:?}")
            }
        }
    }
}

/// Результат одного [`populate`]: все посаженные тела и каждая запись, не поставившая всё, с причиной.
#[derive(Debug, Clone, PartialEq)]
pub struct Population {
    pub placed: Vec<PlacedCharacter>,
    pub problems: Vec<SpawnProblem>,
    /// Что продаёт каждый посаженный ТОРГОВЕЦ — жребий [`crate::logic::trade::assortment`] по
    /// колонке торговца `traders.txt`, делается при посадке тела (`TraderXlsSpawner`, `sub_54D270`,
    /// зовёт `TraderThingFactory` оттуда же).
    /// Ключ — индекс тела в [`Self::placed`]; лежит рядом с телами, а не в [`PlacedCharacter`],
    /// потому что у `people.txt`/`tech.txt` его не бывает, а поле, пустое у 99 % тел, провоцирует
    /// забыть, у каких 1 % не пусто.
    /// Торговец, чьей колонки нет в `traders.txt`, записи не получает ([`populate_into_with_difficulty`]).
    pub trader_stock: BTreeMap<usize, Vec<StockEntry>>,
    /// Общий список сущностей этого прохода — каждое посаженное тело записью реестра.
    /// `[ДАН, граф вызовов]` у оригинала `sub_516E90` (регистрация) зовут ровно три функции, и это
    /// последний вызов в каждой: `sub_514E90` (человек), `sub_5156A0` (торговец), `sub_5157D0`
    /// (техника) — слоты 1..3 `EntityBuilder`,
    /// тело попадает в реестр в момент создания; у порта — цикл посадки [`populate_with_rules`].
    /// Номер слота выдаёт реестр, нагрузка — индекс тела в [`Self::placed`]; он не обязан совпасть
    /// с номером у ВЫЗЫВАЮЩЕГО:
    /// `level::scene::load_population` приставляет приехавший отряд в голову и выбрасывает «своих»
    /// из таблицы карты, поэтому реестр там собирается заново, как и `trader_stock`.
    pub registry: Registry<usize>,
}

/// СТОРОНА, которую тело получает при расстановке, — младший байт слова записи.
///
/// `[ДИЗ]` единственный писатель этого байта у оригинала — `sub_51FDF0` («стереть весь младший байт
/// и записать новый», разбор у [`registry::EntityWord::with_team`]). Прямых вызовов нет: его зовёт
/// **слот 5 таблицы `EntityBuilder`**
/// из трёх мест расстановки, и каждое подаёт своё:
///
/// ```text
/// 0x54c89a  call 0x549160        ; ЛЮДИ  -- парсер колонки team -> [ebp-0x468]
/// 0x54c8ad  call [eax + 0x14]    ; ...слот 5 = sub_51FDF0
/// 0x54ecf3  call [eax + 0x14]    ; ТЕХНИКА -- тот же парсер, то же место
/// 0x54dae1  push 8               ; ТОРГОВЦЫ -- ЛИТЕРАЛ, колонка не читается вовсе
/// 0x54dae6  call [eax + 0x14]
/// ```
///
/// Таблица парсера `sub_549160` `[ДИЗ, аннотация корпуса]`: `mov [eax],4 @0x549219` (`player|p`),
/// `mov [eax],2 @0x54932F` (`enemy|e`), `mov [eax],8 @0x549324` (`civilian|c`), `mov [eax],1
/// @0x549319` (`none|n`); всё прочее — исключение в `spawnerr.log`.
/// ⇒ **литералом `2` не подаёт ни одно место в бинарнике**: сторона `ENEMY` бывает только из
/// данных. `[ДАН]` по всем файлам расстановки: `enemy` 438 строк, `civilian` 240, `none` 35,
/// `player` 8; пусто ровно на 15 строках секции торговцев
/// (где оригинал колонку не читает, [`super::spawn`]).
/// ОТСТУПЛЕНИЕ: **пустая и неизвестная ячейка → [`registry::TEAM_CREATED`]**: оригинал на
/// неизвестном значении бросает исключение и пишет в `spawnerr.log`, а проход порта построен на
/// «продолжать и записать проблему»; на данных ветка недостижима.
#[must_use]
pub fn team_byte_for(section: Section, team: &str) -> u8 {
    if section == Section::Traders {
        // `[ДИЗ 0x54DAE1: push 8]` — торговец рождается ГРАЖДАНСКИМ, что бы ни стояло в колонке.
        return registry::TEAM_CIVILIAN;
    }
    match team.trim() {
        "player" | "p" => registry::TEAM_PLAYER_SQUAD,
        "enemy" | "e" => registry::TEAM_ENEMY,
        "civilian" | "c" => registry::TEAM_CIVILIAN,
        _ => registry::TEAM_CREATED,
    }
}

/// Слово вида и стороны, с которым тело секции `section` попадает в реестр.
/// `[ДИЗ 0x51173C: or eax, 0x10001; 0x51174E: mov [esi+8], eax]` — базовый конструктор
/// `sub_511710(this, вид, имя)` пишет `слово = вид | 0x10001`, вид приходит от фабрики:
/// `sub_511990` → `0x100` (человек), `sub_512290` → `0x200` (техника),
/// `sub_511D30` → `0x400` (торговец); секции таблицы расстановки отвечают этим трём фабрикам один в один.
/// Следом слот 5 той же фабрики переписывает младший байт ([`team_byte_for`]); два шага оригинала
/// (конструктор кладёт `1`, слот 5 стирает и пишет сторону) здесь сведены в одно выражение: между
/// двумя инструкциями `sub_54C000` слово никому не отдаётся.
#[must_use]
pub fn entity_word_for(section: Section, team: &str) -> EntityWord {
    EntityWord::created(match section {
        Section::People => registry::KIND_PEOPLE,
        Section::Vehicles => registry::KIND_VEHICLE,
        Section::Traders => registry::KIND_TRADER,
    })
    .with_team(team_byte_for(section, team))
}

/// Стратегия гибели, с которой создаётся тело секции `section`; та же развилка и обоснование, что у [`entity_word_for`]: `[ДИЗ 0x514F03: push 0; 0x514F08: call 0x5806C0; 0x514F22: mov [esi+0x2c],
/// ebx]` — фабрика человека `sub_514E90`
/// кладёт стратегию в поле сущности последним действием создания, там же, где вид. Фабрику
/// стратегий `sub_5806C0` зовут ровно четверо `[ДАН, граф вызовов]`, три из них — те же три фабрики
/// `EntityBuilder`.
/// Четыре стратегии и почему четвёртую ([`death::DeathStrategy::FeralCar`]) порт не раздаёт — в
/// доке [`death::DeathStrategy`].
#[must_use]
pub fn death_strategy_for(section: Section) -> death::DeathStrategy {
    match section {
        Section::People => death::DeathStrategy::Human,
        Section::Vehicles => death::DeathStrategy::Vehicle,
        Section::Traders => death::DeathStrategy::Trader,
    }
}

/// Принимает ли список [`SpawnEntry::phase`] запрошенную `phase` (`sub_54AA10`).
///
/// [ДИЗ] `0x54AAB7 test al,al; 0x54AABB cmp dword ptr [ebp+8], -1; 0x54AABF je 0x54AC8E` (→
/// `0x54AC9E mov al,1`): ПУСТАЯ ячейка принимается для `-1` и только для него. Непустая режется по
/// `.,;:`, каждый токен сверяется точно —
/// [ДИЗ] `0x54AC0D call 0x4060B0` (`boost::lexical_cast<int>`); `0x54AC15 cmp eax, dword ptr
/// [ebp+8]; 0x54AC18 jne` — так что `-1` не совпадает и ни с одной перечисленной фазой
/// (отрицательных в данных нет).
/// ⚠️ **`-1` — не «загрузить уровень».** Это литерал ОДНОГО вызывающего: `sub_54B490` = слот 12 =
/// `PoL::SpawnAct::execute` (`sub_630730`), т.е. скриптовое `spawnz(X)`; загрузка уровня идёт
/// слотом 11 (`sub_54DD60`) и передаёт глобал фазы кампании `dword_70FD68`.
/// `-1` значит «строки, которые может ставить только скрипт», множества не пересекаются: фаза `N`
/// не даёт строк с пустой фазой, `-1` — строк с фазой. [ДАН] все 94 строки с пустой фазой в 33
/// таблицах `Scripts/Spawn/*.txt` — цели живого `spawnz()` в `.act`, 94 из 94.
#[must_use]
pub fn phase_matches(entry_phase: &[u32], phase: i32) -> bool {
    if entry_phase.is_empty() {
        phase == -1
    } else {
        u32::try_from(phase).is_ok_and(|phase| entry_phase.contains(&phase))
    }
}

/// Одна кандидатная дуга курса из ячейки `direction`: база — ХРАНИМЫЙ КУРС В ГРАДУСАХ, и разброс
/// для жребия, оба уже с циферблата ([`facing_degrees_from_clock_hour`]). Одиночный час `a` —
/// `(f(a), 0.0)`, пара `a b` — `(f(a), f(b) - f(a))`.
type DirectionArc = (f32, f32);

/// Режет ячейку `direction` по запятым и читает группу как поток чисел (любая серия не-цифр/не-`.`
/// — пробелы или тире — разделяет числа, как в `"12-1"`).
/// Группа должна дать ровно 1 или 2 числа; иначе пропускается, а не угадывается (в данных нет).
/// **Каждое число переводится из часа в хранимый курс ЗДЕСЬ**, по одному концу: так это делает
/// `sub_54A140` — `sub_54B1D0` получает углы, не часы.
fn parse_direction_arcs(cell: &str) -> Vec<DirectionArc> {
    cell.split(',')
        .filter_map(|group| {
            let numbers: Vec<f32> = group
                .split(|character: char| !(character.is_ascii_digit() || character == '.'))
                .filter(|token| !token.is_empty())
                .filter_map(|token| token.parse::<f32>().ok())
                .map(facing_degrees_from_clock_hour)
                .collect();
            match numbers[..] {
                [a] => Some((a, 0.0)),
                [a, b] => Some((a, b - a)),
                _ => None,
            }
        })
        .collect()
}

/// Разрешает ячейку `direction` в один ХРАНИМЫЙ КУРС В ГРАДУСАХ (`sub_54B1D0`): разбор дуг
/// ([`parse_direction_arcs`], перевод часов уже сделан), целый жребий выбирает ОДНУ, вещественный —
/// `base + draw * span`.
/// Пустая ячейка (или без разбираемых дуг) даёт `0.0` и НЕ тратит жребия — важно тому, кто считает
/// расход жребия на тело. Этот `0.0` — собственное `if (*this == v6) return 0.0;` `sub_54B1D0` и,
/// раз перевод уже сделан выше, готовый хранимый курс «смотрит вдоль `-Y`»,
/// НЕ час ноль. **Ни одна таблица данных до него не доходит** (725 строк с непустым `direction`,
/// `tests/logic_spawn.rs`), зато каждое тело [`crate::logic::squad::land`] идёт этой веткой: у
/// приехавшего отряда нет строки спавна.
#[must_use]
pub fn resolve_direction(cell: &str, rng: &mut Lehmer) -> f32 {
    let arcs = parse_direction_arcs(cell.trim());
    let Some(&(base, span)) = (!arcs.is_empty())
        .then(|| {
            let index = rng.next_below(arcs.len() as u32) as usize;
            arcs.get(index)
        })
        .flatten()
    else {
        return 0.0;
    };
    base + rng.next_f32() * span
}

/// Против какой таблицы проверяется имя [`SpawnEntry::people`], или `None` для [`Section::Traders`]
/// (таблицы для проверки здесь нет, см. [`populate`]).
fn person_is_known(people: &PeopleTables, section: Section, name: &str) -> bool {
    match section {
        Section::People => people.people.contains_key(name),
        Section::Vehicles => people.tech.contains_key(name),
        Section::Traders => true,
    }
}

/// Разрешает каждое поле [`ItemCell`] записи в порядке [`ITEM_SLOTS`], по одному целому жребию на
/// каждую ячейку `(~ …)` ([`ItemCell::resolve`]).
fn resolve_items(entry: &SpawnEntry, rng: &mut Lehmer) -> Vec<(&'static str, Vec<String>)> {
    ITEM_SLOTS
        .iter()
        .map(|&(slot, getter)| {
            let names = getter(entry).resolve(&mut |len| rng.next_below(len as u32) as usize);
            (slot, names)
        })
        .collect()
}

/// Какие гексы [`Grid`] уже несут тело — общий, по построению, для ВСЕХ вызывающих, ставящих тело
/// на гекс: [`crate::logic::squad::land`] (приехавший отряд на загрузке занимает свои гексы
/// ПЕРВЫМ),
/// спавн-проход `level::scene::load_population` ([`populate_into`], который устраивает население
/// вокруг них) и позднейший скриптовый спавн (`PoL::SpawnAct` идёт по ЖИВОЙ карте, не по свежему
/// набору).
/// **Почему общий набор, когда настоящая проверка «гекс свободен» оригинала (слот 8 `sub_54C000`)
/// тела не имеет**: оригинал не сажает два тела на один гекс ни по одной из этих осей, значит
/// какое-то состояние живёт между раздельными вызовами
/// его фабрики, пусть какое и как — рекон не восстановил. Это инженерная реконструкция порта, не
/// замер: один набор [`Occupancy`], который явно передают все согласующиеся вызывающие.
#[derive(Debug, Clone)]
pub struct Occupancy(Vec<bool>);

impl Occupancy {
    #[must_use]
    pub fn new(hex_count: usize) -> Self {
        Self(vec![false; hex_count])
    }

    #[must_use]
    pub fn is_free(&self, hex: usize) -> bool {
        !self.0[hex]
    }

    pub fn claim(&mut self, hex: usize) {
        self.0[hex] = true;
    }
}

/// Каждая клетка сетки, которую займёт тело с `rings` кольцами следа вокруг `hex` —
/// [`crate::logic::hex::footprint`] в индексы сетки, вне сетки отброшены. Одна клетка у человека и
/// `tiny`-техники, семь у `small`,
/// девятнадцать у `huge`/`large` ([`crate::logic::people::TechSize::occupied_rings`]). Та же форма,
/// что публикует `level::scene::GameScene::occupancy_by_hex` в рантайме, так что посаженное здесь и
/// занятость, которую потом читает поиск пути, согласуются по построению.
/// На какой гекс из `zone_hexes` садится тело — `sub_515B80`, слот 8 `EntityBuilder`, прочитан
/// целиком и воспроизведён ход в ход:
///
/// ```text
/// n = zone.size()
/// if n != 0:
///     repeat n times:                    # exactly n attempts, not "until it finds one"
///         i = sub_510C20(n)              # uniform integer draw, one per attempt
///         if seat_free(zone[i]): return zone[i]
/// scan zone from index 0: first seat_free hex wins        # the exhausted / empty fallback
/// return "nobody sits down"
/// ```
///
/// **Оба цикла и расход жребия сняты ИСПОЛНЕНИЕМ байтов**: золотая таблица
/// `crates/kdgame/oracle/gold/spawn_cell_draw.tsv` гоняет `0x515B80` целиком (от пролога до `ret
/// 0xc`, с настоящим `0x515BA1 call 0x510C20`), подменяя только проверку «клетка годится» (слот 9).
/// Доказано: первый цикл делает РОВНО `count` случайных попыток, второй (`0x515BF0`) идёт
/// сплошняком от нуля, зона из ОДНОЙ клетки жребия не тратит. Дифф —
/// `crates/kdgame/tests/oracle_spawn_cell.rs` через [`probe_order_for_tests`], генератор —
/// `tools/gen_gold_spawn_cell.py`.
/// Не воспроизведено: в первом цикле оригинал кладёт кандидата в приёмник ДО проверки (`0x515BB0`),
/// так что в ветке «ничего не нашлось» остаётся последняя случайная клетка; читателем результата
/// это не используется (итог различают по флагу).
/// Прежде порт брал гексы зоны в порядке сетки и отдавал первый свободный — из-за этого `r4`
/// посадил двух `armored_vechicle` `h_house` на гексы `1048` и `1049` рядом «по построению»; движок
/// их разбрасывает.
///
/// **Насколько широко смотрит проверка «клетка свободна», решает СЕКЦИЯ таблицы** (дизассемблер):
/// **третий** аргумент слота 8 — код размера, три загрузчика секций передают его по-разному.
/// (Аргументов на стеке три —
/// `{вектор клеток зоны, приёмник клетки, код размера}`, сам объект идёт четвёртым в `ecx`; порядок
/// и байты — в [`crate::logic::squad::land`], `[ДИЗ 0x510977…0x51097F]`.)
///
/// | секция | загрузчик | что передаёт |
/// |---|---|---|
/// | `people` | `sub_54C000` | литерал `4` |
/// | `traders` | `sub_54D270` | литерал `4` ([ДИЗ] `0x54D270`, строка вызова слота 8) |
/// | `vehicles` | `sub_54E3B0` | **`[запись tech + 0x30]`** — код размера из `tech.txt` |
///
/// [ДИЗ] место вызова у техники, `0x54EA6E`–`0x54EAE1`:
///
/// ```asm
/// 0x0054ea6e  mov  ecx, dword ptr [eax + 0x30]      ; размер из записи tech.txt
/// 0x0054ea71  mov  dword ptr [ebp - 0x1dc], ecx
/// 0x0054eabd  push dword ptr [ebp - 0x1dc]          ; 3-й аргумент = размер
/// 0x0054eae1  call eax                              ; слот 8 = sub_515B80
/// ```
///
/// Дальше `sub_55CB70(клетка, размер)`: при размере `4` отвечает по ОДНОЙ центральной клетке ([ДИЗ]
/// `0x55CB70`, `cmp a2, 4; je`), иначе зовёт `sub_55B250`, требующий пустоты у ВСЕГО следа: первое
/// кольцо при `размер != 0`, второе ещё и при `размер != 2`.
/// Коды те же, что у штампа `sub_55B580` и у [`crate::logic::people::TechSize::occupied_rings`]:
/// `tiny` — центр, `small` — 7 клеток, `large`/`huge` — 19.
/// ⇒ **Два бронеавтобуса не могут встать рядом**: второму нужно 19 свободных клеток, а первый их
/// занял (прежде порт проверял центр, и на `h_house` в трети запусков оба автобуса садились в один
/// куст зоны `cyberspider` в трёх клетках — модели пересекались; замер владельца: у оригинала
/// такого нет).
/// Каждая попытка тратит один жребий [`Lehmer::next_below`] — поток оригинала. ⚠️ `pub(crate)` ради
/// второго вызывающего: [`crate::logic::squad::land`] (`[ДИЗ 0x51096F]` — обработчик пересадки
/// зовёт ТОТ ЖЕ слот 8).
pub(crate) fn draw_free_hex(
    zone_hexes: &[usize],
    occupied: &Occupancy,
    rng: &mut Lehmer,
    grid: &Grid,
    test_rings: usize,
) -> Option<usize> {
    let count = zone_hexes.len();
    // Зона больше `u32` невозможна (самая большая сетка — 8134 гексов); `saturating` вместо
    // приведения, чтобы невозможная зона всё равно тянула жребий в своих границах.
    let draws = u32::try_from(count).unwrap_or(u32::MAX);
    let fits = |hex: usize| {
        occupied.is_free(hex)
            && footprint_hexes(grid, hex, test_rings)
                .into_iter()
                .all(|cell| occupied.is_free(cell))
    };
    for _ in 0..count {
        let hex = zone_hexes[rng.next_below(draws) as usize];
        if fits(hex) {
            return Some(hex);
        }
    }
    zone_hexes.iter().copied().find(|&hex| fits(hex))
}

/// Последовательность клеток, которую [`draw_free_hex`] опрашивает на зоне из `count` клеток, где
/// годной считается только `free` (или ни одна, если `free` вне диапазона) — то, что снимает
/// золотая таблица `spawn_cell_draw.tsv` заглушкой предиката оригинала.
/// Повторяет [`draw_free_hex`] шаг в шаг (адреса — в её доке); существует ради дифф-теста: сама
/// [`draw_free_hex`] отдаёт только ИТОГ, а расходится с оригиналом прежде всего ПОРЯДОК опроса и
/// число жребиев.
#[must_use]
pub fn probe_order_for_tests(count: usize, free: usize, rng: &mut Lehmer) -> Vec<usize> {
    // Структура та же, что у `draw_free_hex`; отличается предикатом — «годна только `free`» вместо
    // `Occupancy` и следа габарита (в таблице предикат оригинала тоже подменён).
    let draws = u32::try_from(count).unwrap_or(u32::MAX);
    let mut probed = Vec::new();
    for _ in 0..count {
        let hex = rng.next_below(draws) as usize;
        probed.push(hex);
        if hex == free {
            return probed;
        }
    }
    for hex in 0..count {
        probed.push(hex);
        if hex == free {
            return probed;
        }
    }
    probed
}

fn footprint_hexes(grid: &Grid, hex: usize, rings: usize) -> Vec<usize> {
    if rings == 0 {
        return vec![hex];
    }
    let Some((x, y)) = grid.coords(hex) else {
        return vec![hex];
    };
    hex::footprint(x, y, rings)
        .into_iter()
        .filter_map(|(cx, cy)| grid.index(cx, cy))
        .collect()
}

/// Сложность, которой `sub_50D980` масштабирует `quantity` записи — переменная конфига `game.type`,
/// и ЕДИНСТВЕННОЕ, чего касается настройка «сложность».
/// **Больше её не читает ничто**: у `dword_70FD70` ровно два читателя — геттер `sub_549F10` (его
/// единственный потребитель `sub_50D980`) и `UsualSpawner::Serialize` (`sub_54AE70`, кладёт уровень
/// в сейв). Урон, точность и ИИ от сложности
/// в стоковой 1.64 не зависят — доказано счётом перекрёстных ссылок. Значение приходит целым:
/// `sub_4908A0` регистрирует умолчание `sub_48FC80("game.type", 2)`, на старте уровня `sub_50E530`
/// кладёт `sub_48F550("game.type")` в спавнер слотом 6 (`sub_54BF90`).
/// Три уровня экрана настроек — `0`/`1`/`2` («Лёгкая»/«Нормальная»/«Сложная»,
/// `Options/faithful/src/win32/pages.cpp:175`), так что [`Self::Full`] **недостижим из UI** — карта
/// в игре всегда несёт МЕНЬШЕ тел, чем говорит `quantity`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Difficulty {
    /// `game.type == 0`, «Лёгкая»: 40 % `quantity`, убитые не возвращаются.
    Easy,
    /// `game.type == 1`, «Нормальная»: 60 % `quantity`.
    Normal,
    /// `game.type == 2`, «Сложная»: 80 % `quantity`.
    /// **Умолчание**: зарегистрированное умолчание `game.type` — `2` (`sub_48FC80("game.type",
    /// 2)`), в `system.cfg` кампании ключа нет, так играет нетронутая установка.
    #[default]
    Hard,
    /// `game.type >= 3`: полное `quantity` и вечно полная карта (`frac == 1.0`, нижняя граница =
    /// итогу, убитые всегда замещаются).
    /// Через UI недостижимо; смоделировано, потому что цепочка ветвей оригинала (`sub eax, 0` /
    /// `dec` / `dec`, затем провал)
    /// шлёт сюда ВСЕ остальные целые, в том числе отрицательные — **доказано дизассемблером**
    /// `0x50D980..0x50D9DC` (линейная цепочка сравнений, не таблица переходов).
    Full,
}

/// `game.type` нетронутой установки: `sub_4908A0` регистрирует `sub_48FC80("game.type", 2)`, в
/// `system.cfg` ключа нет.
/// [`populate_into`] прогоняет [`Difficulty::from_config_int`] по ЭТОМУ, а не называет
/// [`Difficulty::Hard`], чтобы вызывающему, прочитавшему `system.cfg`, оставалось подставить целое.
pub const DEFAULT_GAME_TYPE: i64 = 2;

impl Difficulty {
    /// Какая [`Difficulty`] у сырого `game.type` (`sub_54BF90` хранит, `sub_549F10` отдаёт `sub_50D980`).
    /// Всё вне `0..=2`, в том числе отрицательные, — [`Self::Full`] (провал ветки оригинала).
    #[must_use]
    pub fn from_config_int(value: i64) -> Self {
        match value {
            0 => Self::Easy,
            1 => Self::Normal,
            2 => Self::Hard,
            _ => Self::Full,
        }
    }

    /// Пара `(scale, frac)` этого уровня, как её грузит `sub_50D980`: `scale` умножает `quantity`,
    /// `frac` задаёт нижнюю границу, ниже которой счёт не падает, сколько бы тел ни погибло.
    /// **Оба столбца доказаны дизассемблером и байтами образа** (`0x50D9A0..0x50D9DC` грузит `xmm1
    /// = scale`, `xmm0 = frac`):
    ///
    /// | `game.type` | `scale` | VA | `frac` | VA |
    /// |---|---|---|---|---|
    /// | 0 | `0.4` | `0x6849D8` = `3ECCCCCD` | `0.0` | `xorps` (no constant) |
    /// | 1 | `0.6` | `0x683710` = `3F19999A` | `0.3` | `0x685650` = `3E99999A` |
    /// | 2 | `0.8` | `0x689F04` = `3F4CCCCD` | `0.5` | `0x682AB4` = `3F000000` |
    /// | else | `1.0` | `0x68210C` = `3F800000` | `1.0` | `0x68210C` (the same load) |
    #[must_use]
    pub fn spawn_scale_and_floor(self) -> (f32, f32) {
        match self {
            Self::Easy => (0.4, 0.0),
            Self::Normal => (0.6, 0.3),
            Self::Hard => (0.8, 0.5),
            Self::Full => (1.0, 1.0),
        }
    }
}

/// `GameLogicDetail::DifficultyRespawnerRule::Adjust` (`sub_50D980`): сколько тел реально ставит
/// запись с `quantity` по сложности и числу уже убитых на этой карте тел записи.
///
/// ```text
/// total   = ceil((double)((float)quantity * scale))     # scale from Difficulty
/// floor_n = (int)floorf((float)total * frac)            # frac  from Difficulty
/// alive   = (int)((float)total - (float)killed)
/// return  alive >= floor_n ? alive : floor_n            # cmovge
/// ```
///
/// **Умножение в `f32`, потолок в `f64` — несущее разделение.** `0x50D9EC mulss` / `0x50D9F0
/// cvtps2pd` / `0x50D9F8 call ceil`: `quantity * scale` сперва округляется до `f32`, потолок
/// берётся от округлённого. `5 * 0.8f` в `f32` ровно `4.0`
/// (ошибка меньше полу-ulp), а в `f64` `4.0000000596…`: всё в `f64` дало бы потолок `5` и лишнее
/// тело на каждой такой записи (`the_multiply_rounds_to_f32_before_the_ceiling`).
/// `killed` — счёт `RespawnerDeadList` для записи (`sub_578FA0`, через `[eax+0x10]` на `0x50DA6E`);
/// аргумент ЖИВОЙ: счётчик ведёт синглтон [`crate::logic::kills`], пополняет смерть
/// ([`crate::logic::kills::KillCounters::on_death`], слот 2 `sub_57A1A0`),
/// читает расстановка через [`SpawnRules::quantity_for`] (find-or-create `[ДИЗ 0x579199]`).
/// Персистентность (`saves\levels.dat`) не перенесена: счётчик переживает смену карты в памяти
/// процесса, но не сохранение. При `killed == 0` вторая половина формулы инертна.
#[must_use]
pub fn difficulty_respawner_adjust(difficulty: Difficulty, killed: u32, quantity: u32) -> u32 {
    let (scale, frac) = difficulty.spawn_scale_and_floor();
    // `mulss` в f32, ПОТОМ `cvtps2pd` + `ceil` в f64: слитие в одно умножение в f64 меняет ответ.
    let total = f64::from(quantity as f32 * scale).ceil() as f32;
    let floor_count = (total * frac).floor() as i64;
    let alive = (total - killed as f32) as i64;
    // `cmovge` — обычный max; зажим на 0 — собственная охрана порта (`floor_count` неотрицателен,
    // сработать не может, но целевой тип беззнаковый, и молчаливое заворачивание было бы
    // катастрофой).
    alive.max(floor_count).max(0) as u32
}

/// Список правил, через который один проход расстановки гонит каждую запись таблицы ≙
/// `std::list<Spawner::Rule*>`, который строят ОБА публичных входа `SpawnDetail::UsualSpawner` и
/// отдают `sub_549BC0`; в бинарнике ровно два таких списка, по одному на вход, общего у них ничего
/// нет.
///
/// # Протокол правил — по циклу, который их применяет
///
/// `[ДИЗ]` `0x54C4D4` в `sub_54C000` обходит список и зовёт слот 2 каждого правила (`mov
/// ecx,[esi+8]; mov eax,[ecx]; mov eax,[eax+8]; call eax`). Побеждает ПЕРВОЕ правило, чей слот 2
/// ответил не нулём (`test al,al; jne 0x54C600`),
/// и только его слот 1 на `0x54C600` даёт новое `quantity` записи; запись, которую не взяло ни одно
/// правило, сохраняет колонку. Правило — пара «берёт ли запись» / «сколько тел тогда», говорит
/// максимум одно, поэтому один enum с одним методом, а не цепочка поправок.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpawnRules<'a> {
    /// ≙ пять правил, которые строит `sub_50C4C0` (конструктор `GameLogicDetail::UsualLogicFrame`)
    /// до вызова слота 11 `sub_54DD60` — загрузки уровня.
    ///
    /// `[ПСК]` список: `DoNotSpawnTeammateRule`, два `DoNotSpawnKilledEntityRule` (герои,
    /// торговцы), `DoNotSpawnKilledVehiclesRule` и последним `DifficultyRespawnerRule`, чей
    /// `Applies` (`sub_4DC160`) — константа `return 1`,
    /// т.е. говорит за каждую запись, которую не взяли четыре вето впереди. Цепочка идёт в порядке
    /// оригинала, по ветке [`Self::quantity_for`] на правило:
    ///
    /// **`teammates` — первое правило, `DoNotSpawnTeammateRule`.** `[ДИЗ 0x50C4C0:127]` конструктор
    /// зовётся как `sub_50BC40(rule, 256, 4)` — маска «люди (`0x100`) стороны `4`». `[ПСК
    /// 0x50BC40]` обходит реестр этой маской и складывает ИМЕНА найденных в своё дерево.
    /// Слот 2 (`sub_50E720`) — «правило берёт запись»:
    ///
    /// ```c
    /// if (*record == this[5])                       // вид записи == сохранённые 256 (люди)
    ///     if (sub_4B8960(this + 2, record + 1) != end)   // её имя ЕСТЬ в дереве
    ///         return true;
    /// ```
    ///
    /// а слот 1 — `sub_52AD50` = `return 0`: взятая запись ставит НОЛЬ тел. ⛔ Замер владельца:
    /// взять Джоба в команду на `china_town`, увести отряд на `h_house` и вернуться — на карте
    /// стояла ВТОРАЯ копия Джоба,
    /// с которой можно говорить, но нельзя взять в отряд. Расстановка идёт заново каждый заход
    /// (слот 11 безусловен), и без правила строка `job` ставит его снова.
    ///
    /// **`dead_heroes` — второе, `dead_traders` — третье.** Оба — `DoNotSpawnKilledEntityRule`:
    /// слот 2 (`sub_50E6C0`) сравнивает kind записи с маской правила и спрашивает у поимённого
    /// списка, есть ли имя. Герои — маска 256 и [`crate::logic::kills::DeadHeroes`],
    /// торговцы — 1024 и [`crate::logic::trade::DeadTraders`]; хранилища обоих — синглтон
    /// [`crate::logic::kills`], который сцена передаёт при загрузке. Четвёртого правила
    /// (`DoNotSpawnKilledVehicles`, kind 512, `[ДИЗ 0x50E6F6]`) у порта нет:
    /// убитая техника поимённо не запоминается, killed техники в формуле всегда ноль.
    LevelLoad {
        difficulty: Difficulty,
        /// `sys_id` каждого человека, уже стоящего на стороне игрока, — дерево имён.
        teammates: &'a [String],
        /// Имена убитых в этой партии торговцев (`DeadListImp1<IsTrader>`) — второе вето.
        dead_traders: &'a DeadTraders,
        /// Имена убитых героев (`DeadListImp1<IsHero>`) — первое поимённое вето.
        dead_heroes: &'a crate::logic::kills::DeadHeroes,
    },
    /// ≙ ЕДИНСТВЕННОЕ правило, которое `PoL::SpawnAct::execute` (`sub_630730`) кладёт в список
    /// перед вызовом слота 12 `sub_54B490` — скриптового `spawnz(X)`.
    /// `[ДИЗ]` `sub_630710`, слот 2 правила — `operator!=` на двух `std::string`: `0x630713 lea
    /// eax,[ecx+4]` (имя из скрипта) против `0x63071A add eax, 4` (колонка `sys_id`
    /// записи-кандидата) через `0x63071E call 0x403FE0`.
    /// Правило БЕРЁТ запись, чей `sys_id` НЕ совпал, и его слот 1 — `sub_52AD50` = `return 0`:
    /// такая запись ничего не ставит. Запись с СОВПАВШИМ `sys_id` не берёт ни одно правило (в
    /// списке один элемент) и сохраняет `quantity` таблицы.
    /// ⚠️ **Пяти постоянных правил в этом списке НЕТ** — это форма оригинала: скриптовый спавн НЕ
    /// масштабируется сложностью, НЕ смотрит ни в какие списки убитых и НЕ пропускает тиммейтов.
    OnlyWithSysId(&'a str),
}

impl SpawnRules<'_> {
    /// Сколько тел ставит запись при этих правилах, либо `None`, если ничего: её взяло вето и ответило `0`.
    /// `None` и `Some(0)` различаются намеренно: `None` не доходит до цикла посадки и не поднимает
    /// [`SpawnProblem`] о зоне, которой не собирались пользоваться.
    /// `counters` — вектор записей [`RespawnerDeadList`][crate::logic::kills] (`dword_710E74`),
    /// который формула сложности читает слотом 4 Count (`[ДИЗ 0x50DA6E: call [eax+0x10]]`) и
    /// ДОПОЛНЯЕТ при промахе (find-or-create, `[ДИЗ 0x579199]`).
    /// Уровневая загрузка идёт с живым счётчиком сцены; `spawnz` — с пустой заглушкой (пятого
    /// правила в его списке нет). Ключ Count — `(kind, people, label, zone)` без имени карты и
    /// поколений: список глобален на процесс, поле поколения — константа спящего события 4
    /// **[ВЕЩ]**.
    fn quantity_for(
        self,
        entry: &SpawnEntry,
        level: &str,
        counters: &mut crate::logic::kills::KillCounters,
    ) -> Option<u32> {
        match self {
            Self::LevelLoad {
                difficulty,
                teammates,
                dead_traders,
                dead_heroes,
            } => {
                // `sub_50D980` масштабирует колонку сложностью до посадки хотя бы одного тела;
                // `killed` — слот 4 Count той же цепочки правил. `DoNotSpawnTeammateRule` стоит
                // ПЕРВЫМ и берёт запись целиком (слот 1 даёт ноль: строка никого не ставит).
                // Условие вида (`sub_50E720`: `*record == 256`) — секция `people`: техника и
                // торговцы в отряд не входят и под маску `(0x100, 4)` не попадают.
                if entry.section == Section::People
                    && teammates.iter().any(|name| name == &entry.people)
                {
                    return None;
                }
                // Второе правило: `DoNotSpawnKilledEntityRule` с маской 256 (`sub_50C4C0` строит
                // его для героев) — имя в поимённом списке героев, строка людей не ставит никого
                // (`sub_52AD50`). `[ДИЗ 0x50E6C8: cmp eax, [ecx+8]]` — kind, `[ДИЗ 0x50E6D3]` —
                // Contains.
                if entry.section == Section::People && dead_heroes.contains(&entry.people) {
                    return None;
                }
                // Третье правило: то же с маской 1024 — торговцы (`[ДИЗ 0x50E6C0]`, та же функция с
                // другим полем маски); [`DeadTraders::blocks`] несёт оба сравнения.
                if dead_traders.blocks(entry) {
                    return None;
                }
                // Четвёртое (`DoNotSpawnKilledVehicles`, kind 512) списком не переносилось: убитая
                // техника поимённо не запоминается, killed техники всегда 0.
                let killed = counters.count(
                    crate::logic::kills::spawn_kind_of(entry.section),
                    &entry.people,
                    &entry.label,
                    &entry.zone,
                );
                // Диагностика дефекта «Лор снова жив»: вычитание из расстановки; печатается ТОЛЬКО
                // при ненулевом счётчике, тем же кортежем, каким писала смерть (`kill counter
                // on_death`).
                if killed > 0 {
                    eprintln!(
                        "kdr level {level}: kill counter -- {}.{}/{} killed {killed}: {} -> {}",
                        entry.people,
                        entry.label,
                        entry.zone,
                        entry.quantity,
                        difficulty_respawner_adjust(difficulty, killed, entry.quantity)
                    );
                }
                Some(difficulty_respawner_adjust(
                    difficulty,
                    killed,
                    entry.quantity,
                ))
            }
            // Колонка как есть: в списке из одного элемента совпавшую запись не берёт ни одно правило.
            Self::OnlyWithSysId(sys_id) => (entry.people == sys_id).then_some(entry.quantity),
        }
    }
}

/// Путь скрипта на карту — `spawnz(X)` ≙ слот 12 `sub_54B490` `SpawnDetail::UsualSpawner`, вход,
/// который зовёт `PoL::SpawnAct::execute` (`sub_630730`) и единственный его вызывающий в бинарнике.
/// Ставится каждая строка ВСЕХ ТРЁХ секций (`people`, `vehicles`, `traders`), у которой ячейка
/// `phase` ПУСТА и колонка `sys_id` равна `sys_id`, с `quantity` таблицы.
///
/// # Почему именно эти два фильтра
///
/// * **пустая фаза** — `[ПСК]` `sub_54B490` отдаёт `sub_549BC0` фазу ЛИТЕРАЛОМ `-1`, а не из
///   глобала `dword_70FD68`, который читает загрузка уровня (слот 11 `sub_54DD60`); `-1` — селектор
///   [`phase_matches`] «строки, которые ставит только скрипт», множества не пересекаются, строка с
///   фазой отсюда недостижима;
/// * **`sys_id`** — правило из одного элемента [`SpawnRules::OnlyWithSysId`].
///
/// Без сложности, без «убитых раньше», без пропуска тиммейтов: те пять правил принадлежат списку
/// загрузки уровня и здесь не установлены; параметр [`Difficulty`] выдумал бы правило, которого
/// оригинал тут не ставит.
///
/// # Два следствия, на которые опираются данные
///
/// * **Один `sys_id` может называть НЕСКОЛЬКО строк, и один акт ставит все.** `[ДАН]` в
///   `h_house.txt` `specops` дважды (зона `mercenaries`, quantity 4; зона `cyberspider`, quantity
///   3): `spawnz(specops)` ставит **7** тел разом.
/// * **`sys_id`, чья строка на ЭТОЙ карте несёт фазу, молча не ставит ничего.** `[ДАН]`
///   `spawnz(job)` написан для `prison`, где у `job` пустая фаза; на `china_town` то же имя несёт
///   `0.1.2.3`, и там тот же вызов ничего не поставил бы — не ошибка, оригинал её не сообщает.
///
/// `occupied` — ЖИВАЯ занятость идущей карты, а не свежий набор: скриптовый спавн оригинала идёт по
/// реестру сущностей уровня, тело не встанет туда, где уже кто-то стоит.
#[must_use]
pub fn spawn_by_sys_id(
    table: &SpawnTable,
    grid: &Grid,
    people: &PeopleTables,
    sys_id: &str,
    rng: &mut Lehmer,
    occupied: &mut Occupancy,
) -> Population {
    // Пятого правила в списке `spawnz` нет (`sub_630730` строит список из ОДНОГО элемента), так что
    // счётчики убитых этот проход не касаются; заглушка пуста.
    let mut no_counters = crate::logic::kills::KillCounters::default();
    populate_with_rules(
        table,
        grid,
        people,
        -1,
        rng,
        occupied,
        SpawnRules::OnlyWithSysId(sys_id),
        &mut no_counters,
    )
}

/// Превращает таблицу спавна уровня в размещённых персонажей по его сетке, начиная со свежей
/// свободной [`Occupancy`] — однозвонковая обёртка для вызывающих, делающих один проход. Общая
/// занятость, нужная [`crate::level::scene::load_population`],
/// чтобы приехавший отряд встал рядом с населением, а не на него, — [`populate_into`].
#[must_use]
pub fn populate(
    table: &SpawnTable,
    grid: &Grid,
    people: &PeopleTables,
    phase: i32,
    rng: &mut Lehmer,
) -> Population {
    let mut occupied = Occupancy::new(grid.hexes.len());
    populate_into(table, grid, people, phase, rng, &mut occupied)
}

/// Превращает таблицу спавна уровня в размещённых персонажей, беря из переданной [`Occupancy`] и
/// дополняя её, а не начиная заново — так раздельные посадки одной карты
/// ([`crate::logic::squad::land`], затем спавн-проход `level::scene::load_population`)
/// согласуют занятые гексы вместо того, чтобы независимо занять один гекс двумя телами.
/// [`populate`] — та же функция со своей пустой [`Occupancy`].
///
/// # Бухгалтерия зон и мест
///
/// ⛔ Прежняя редакция этого абзаца УСТАРЕЛА («порт берёт список гексов `Grid::regions` В ПОРЯДКЕ
/// СЕТКИ и отдаёт первый незанятый…» — неверно и по знанию, и по коду).
/// **Жребий клетки восстановлен.** `sub_515B80` (слот 8 `EntityBuilder`) прочитан целиком и снят
/// **исполнением байтов**: голдены `crates/kdgame/oracle/gold/spawn_cell_draw.tsv`, порт сошёлся на
/// всех 39 строках
/// (`crates/kdgame/tests/oracle_spawn_cell.rs`). Разбор алгоритма и адресов — в [`draw_free_hex`],
/// которую этот цикл зовёт: ровно `zone.len()` случайных попыток (`0x515BA1 call 0x510C20` на
/// каждую), затем сплошной проход от нуля (`0x515BF0`).
/// Порядок сетки остался только ВТОРЫМ проходом, как в оригинале.
/// Общая [`Occupancy`] делится между вызовами ([`crate::logic::squad::land`], затем спавн-проход
/// `level::scene::load_population`), поэтому две записи или два вызова на одной зоне соперничают за
/// одни клетки — это проверка оригинала «есть ли на клетке место».
///
/// Для каждой записи, прошедшей [`phase_matches`], чьё имя `people` разрешается
/// ([`person_is_known`]; неразрешённое — [`SpawnProblem::UnknownPerson`] и ничего не ставится;
/// почему [`Section::Traders`] изъят — в доке модуля):
/// * неизвестная `zone` — [`SpawnProblem::UnknownZone`] и ничего, КРОМЕ случая, когда задан
///   [`SpawnEntry::dont_spawn_if_no_space`] (оригинал гейтит ОБЕ ветки `spawnerr.log` — «зона не
///   найдена» и «нет места» — этим одним флагом);
/// * иначе до `quantity` тел — **с поправкой на сложность** ([`difficulty_respawner_adjust`]) — по
///   одному на ещё свободный гекс, каждый гекс тянет [`draw_free_hex`] (`sub_515B80`), а не порядок
///   сетки; если свободных меньше — [`SpawnProblem::NoSpace`],
///   кроме `dont_spawn_if_no_space`. Флаг не меняет, сколько тел реально получит гекс, — только
///   сообщается ли недобор (как «нет гекса — тело не появляется» `sub_54C000`).
#[must_use]
pub fn populate_into(
    table: &SpawnTable,
    grid: &Grid,
    people: &PeopleTables,
    phase: i32,
    rng: &mut Lehmer,
    occupied: &mut Occupancy,
) -> Population {
    populate_into_with_difficulty(
        table,
        grid,
        people,
        phase,
        rng,
        occupied,
        Difficulty::from_config_int(DEFAULT_GAME_TYPE),
        // Свежая загрузка без переезда: отряд не сформирован, брать нечего.
        &[],
        // Изолированный прогон (тесты, оракулы): счётчиков убитых нет, killed == 0 — поведение
        // этого входа до появления синглтона.
        &mut crate::logic::kills::Kills::new(),
    )
}

/// [`populate_into`] со сложностью, заданной, а не умолчанной: `quantity` каждой записи сперва
/// проходит [`difficulty_respawner_adjust`] (`sub_50D980`, ко ВСЕМ записям — `Applies` константа
/// true), и цикл посадки пробует поставить скорректированное число.
/// [`populate_into`] передаёт `Difficulty::from_config_int(`[`DEFAULT_GAME_TYPE`]`)` =
/// [`Difficulty::Hard`] — как играет установка без `game.type` в `system.cfg`. Вызывающему,
/// прочитавшему `game.type`, надо звать ЭТО с [`Difficulty::from_config_int`] от сохранённого
/// целого;
/// подстановка этого целого — единственное оставшееся отличие и причина, почему комбо сложности
/// пока не доведено до конца.
/// **`kills` — весь синглтон [`crate::logic::kills`]**: формула читает killed (слот 4 Count,
/// find-or-create), вето героев и торговцев (правила 2 и 3 цепочки `sub_50C4C0`) смотрят в его
/// поимённые множества. Сцена передаёт СВОЙ живой синглтон ([`crate::logic::kills::with`]),
/// изолированные прогоны — пустой (поведение байт в байт прежнее: killed == 0, вета пусты).
/// Диагностика недобора сообщает СКОРРЕКТИРОВАННОЕ число ([`SpawnProblem::NoSpace::wanted`]), не
/// сырую колонку — вывод, не рекон: строку `spawnerr.log` пишет цикл посадки, знающий уже только
/// число, выданное правилом.
#[must_use]
// Один аргумент на один настоящий вход: таблица, сетка, справочники, фаза, генератор, занятость и
// три правила уровневой загрузки (сложность, список отряда, убитые).
#[allow(clippy::too_many_arguments)]
pub fn populate_into_with_difficulty(
    table: &SpawnTable,
    grid: &Grid,
    people: &PeopleTables,
    phase: i32,
    rng: &mut Lehmer,
    occupied: &mut Occupancy,
    difficulty: Difficulty,
    teammates: &[String],
    kills: &mut crate::logic::kills::Kills,
) -> Population {
    let crate::logic::kills::Kills {
        counters,
        dead_traders,
        dead_heroes,
    } = kills;
    populate_with_rules(
        table,
        grid,
        people,
        phase,
        rng,
        occupied,
        SpawnRules::LevelLoad {
            difficulty,
            teammates,
            dead_traders,
            dead_heroes,
        },
        counters,
    )
}

/// Порядок, в котором расстановка обходит секции таблицы — **техника, люди, торговцы**.
/// `[ДИЗ]` хвост `sub_549BC0`: три вызова подряд, `0x549C89 call 0x54E3B0` (техника), `0x549C93
/// call 0x54C000` (люди), `0x549C9D call 0x54D270` (торговцы).
/// Порядок держится ИСПОЛНЕНИЕМ: `crates/kdgame/oracle/gold/spawn_section_order.tsv` снята
/// заглушками этих адресов. `[ДАН]` в файлах секции лежат в порядке СТРОК — люди, техника, торговцы
/// (первые две переставлены относительно кода), и порт шёл по файлу.
/// Разница видна, где машина и человек делят зону: техника проверяет годность по всему своему
/// следу, севшая первой забирает чужие клетки.
pub const SECTION_ORDER: [Section; 3] = [Section::Vehicles, Section::People, Section::Traders];

/// `sub_549BC0` плюс три загрузчика секций: один проход по таблице с ОДНОЙ фазой и ОДНИМ списком
/// правил, ставит то, что прошло оба.
/// Два публичных входа спавнера оригинала отличаются ровно этими двумя аргументами:
/// [`populate_into_with_difficulty`] (загрузка уровня, слот 11) и [`spawn_by_sys_id`] (`spawnz`, слот 12).
///
/// **Проход один, обходов таблицы три** — по одному на секцию в порядке [`SECTION_ORDER`]:
/// `sub_549BC0` строит три объекта-загрузчика и зовёт подряд, каждый со СВОИМ обходом строк.
/// `[ДИЗ]` **доказано байтами: во все три вызова уходят одни и те же ЧЕТЫРЕ значения** (что каждое
/// значит — НЕ установлено):
/// * `[ebp+0x14]` → `ebx` (`0x549C39`) пишется в каждый из трёх объектов — `0x549C4C`, `0x549C5F`,
///   `0x549C72`;
/// * `[ebp+0x10]` → `edi` (`0x549C3C`) — туда же: `0x549C4F`, `0x549C62`, `0x549C75`;
/// * `[ebp+8]` → `esi` и `[ebp+0xC]` → `edi` (перезагружаются на `0x549C7D`/`0x549C7A`) идут
///   аргументами `push edi; push esi` перед КАЖДЫМ вызовом: `0x549C80`/`0x549C81`,
///   `0x549C8E`/`0x549C8F`, `0x549C98`/`0x549C99`.
///
/// ⚠️ Следует ровно одно: у трёх обходов общее состояние есть; КАКОЕ — открыто, и сопоставлять этим
/// значениям занятость клеток, поток жребия и накопитель товара НЕЛЬЗЯ (про жребий почти наверняка
/// неверно: генератор оригинала глобальный `dword_702B44`, [`crate::logic::rng`]).
/// **У ПОРТА** общими на все три обхода сделаны `occupied`, `rng` и `trader_stock` — это
/// утверждение о нашем коде; с байтами совместимо, ими не доказано.
///
/// `[ДИЗ]` **порядок строк ВНУТРИ секции прямой, от нулевой строки вверх.** У всех трёх загрузчиков
/// один счётчик, он же индекс строки в разборщик ячейки `sub_4B77C0`, растёт на единицу за оборот:
/// * `sub_54C000` (люди): счётчик `edi` в `[ebp-0x3BC]`, `0x54C39D push edi` → `0x54C3A4 call
///   0x4B77C0`, `0x54D023 inc edi`, обратная дуга `0x54D02E jl 0x54C394`;
/// * `sub_54D270` (торговцы): `edi` в `[ebp-0x1EC]`, `0x54D5C9 push edi` → `0x54D5D0 call
///   0x4B77C0`, `0x54DB8F inc edi`, дуга `0x54DB9A jl 0x54D5C0`;
/// * `sub_54E3B0` (техника): `ebx` в `[ebp-0x1F4]`, `0x54E6C9 push ebx` → `0x54E6D0 call 0x4B77C0`,
///   `0x54ED9B inc ebx`, дуга `0x54EDA6 jl 0x54E6C0`.
///
/// Дуга везде `jl`/вверх при `счётчик < число строк`: индекс растёт монотонно от нуля, обратного
/// или переставленного обхода нет. Бухгалтерия зон и мест — [`populate_into`], протокол правил —
/// [`SpawnRules`].
// Один аргумент на один настоящий вход: таблица, сетка, справочники, фаза, генератор, занятость,
// правила прохода и счётчики убитых.
#[allow(clippy::too_many_arguments)]
fn populate_with_rules(
    table: &SpawnTable,
    grid: &Grid,
    people: &PeopleTables,
    phase: i32,
    rng: &mut Lehmer,
    occupied: &mut Occupancy,
    rules: SpawnRules<'_>,
    counters: &mut crate::logic::kills::KillCounters,
) -> Population {
    let regions = grid.regions();
    let mut placed = Vec::new();
    let mut problems = Vec::new();
    let mut trader_stock = BTreeMap::new();
    // Реестр этого прохода. Пустой, а не «продолженный»: у оригинала массив один на весь запуск, но
    // проход только ДОБАВЛЯЕТ, а хозяин массива — уровень (`level::scene::load_population`),
    // собирающий свой из этого (`Population::registry`).
    let mut registry = Registry::new();

    for section in SECTION_ORDER {
        for entry in table
            .entries
            .iter()
            .filter(|entry| entry.section == section)
        {
            if !phase_matches(&entry.phase, phase) {
                continue;
            }
            // Правила говорят первыми, как `0x54C4D4` до посадки: запись, взятая вето, ничего не
            // ставит и до поиска зоны не доходит. Порядок правил — оригинальный (teammates, heroes,
            // traders, vehicles (не перенесено), формула сложности) — всё в
            // [`SpawnRules::quantity_for`].
            let Some(wanted) = rules.quantity_for(entry, &table.level, counters) else {
                continue;
            };
            if !person_is_known(people, entry.section, &entry.people) {
                problems.push(SpawnProblem::UnknownPerson {
                    record: entry.record,
                    person: entry.people.clone(),
                });
                continue;
            }
            let Some(zone_hexes) = regions.get(entry.zone.as_str()) else {
                if !entry.dont_spawn_if_no_space {
                    problems.push(SpawnProblem::UnknownZone {
                        record: entry.record,
                        zone: entry.zone.clone(),
                    });
                }
                continue;
            };

            // Тело из `tech.txt` стоит не на одной клетке — `small` накрывает семь, `huge`/`large`
            // девятнадцать (`TechSize::occupied_rings`). Это ЗАНЯТИЕ клеток, оно растёт у любой
            // техники.
            let rings = people
                .tech
                .get(&entry.people)
                .map_or(0, |tech| tech.size.occupied_rings());

            // Ширина ПРОВЕРКИ «клетка свободна» — по СЕКЦИИ: у людей и торговцев загрузчик передаёт
            // слоту 8 сентинел `4` (только центр), у техники — код размера из `tech.txt`,
            // проверяется весь след (разбор — `draw_free_hex`).
            // Загрузчик техники — `sub_54E3B0`.
            let test_rings = match entry.section {
                Section::Vehicles => rings,
                Section::People | Section::Traders => 0,
            };

            let mut spawned = 0u32;
            while spawned < wanted {
                let Some(hex) = draw_free_hex(zone_hexes, occupied, rng, grid, test_rings) else {
                    break;
                };
                for cell in footprint_hexes(grid, hex, rings) {
                    occupied.claim(cell);
                }
                let facing_degrees = resolve_direction(&entry.direction, rng);
                let items = resolve_items(entry, rng);
                // `TraderThingFactory` (`sub_54A260`), которую трейдер-спавнер зовёт при посадке
                // тела: десять секций колонки торговца в `traders.txt`, каждая строка — жребий
                // присутствия и количества ИЗ ЭТОГО потока.
                // Строка `traders`, чьей колонки нет в таблице, у оригинала бросает
                // `CasusImprovisus`; порт не пишет склад и тело всё равно садит («продолжать», как
                // весь цикл).
                let stock = match entry.section {
                    Section::Traders => people
                        .traders
                        .get(&entry.people)
                        .map(|trader| trade::assortment(trader, rng)),
                    Section::People | Section::Vehicles => None,
                };
                if let Some(stock) = stock {
                    trader_stock.insert(placed.len(), stock);
                }
                // Тело попадает в общий список СРАЗУ, как у оригинала: регистрация — последний
                // вызов фабрики (`sub_514E90`/`sub_5156A0`/`sub_5157D0` → `sub_516E90`), а не
                // отдельный поздний проход. Номер выдаёт реестр, нагрузка — индекс тела в `placed`.
                // Вид И СТОРОНА разом: фабрика `EntityBuilder` кладёт вид, её слот 5 тут же
                // переписывает младший байт по колонке `team` ([`entity_word_for`]).
                // Скриптовый проход (`spawnz`, phase `-1`) у оригинала идёт СЛОТОМ спавнера БЕЗ
                // чтения колонки team — техника остаётся «ничьей» (байт `1` от конструктора
                // `sub_511710`); поэтому в скриптовый трамвай `city_bus_02` (строка с `team=enemy`,
                // [ДАН] `_bus_turn.act`)
                // оригинал сажает пассажиром: маска курсора `0x0D` пускает `1` и не пускает `2`.
                // Табличная загрузка применяет team как раньше (`sub_549160`, [ДИЗ
                // 0x54ECE0..0x54ECF3]). Скриптовые ЛЮДИ не трогаются: их скриптовая сторона не
                // разведана.
                let word = if phase == -1 && entry.section == Section::Vehicles {
                    entity_word_for(entry.section, "none")
                } else {
                    entity_word_for(entry.section, &entry.team)
                };
                registry.add(word, placed.len());
                placed.push(PlacedCharacter {
                    person: entry.people.clone(),
                    section: entry.section,
                    hex,
                    position: grid.hexes[hex].center,
                    facing_degrees,
                    team: entry.team.clone(),
                    label: entry.label.clone(),
                    zone: entry.zone.clone(),
                    record: entry.record,
                    items,
                });
                spawned += 1;
            }
            if spawned < wanted && !entry.dont_spawn_if_no_space {
                problems.push(SpawnProblem::NoSpace {
                    record: entry.record,
                    zone: entry.zone.clone(),
                    wanted,
                    placed: spawned,
                });
            }
        }
    }

    Population {
        placed,
        problems,
        trader_stock,
        registry,
    }
}
