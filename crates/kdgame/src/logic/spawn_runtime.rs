//! Turns a parsed `Scripts/Spawn/<level>.txt` ([`super::spawn::SpawnTable`]) plus a `.grid`
//! ([`super::grid::Grid`]) into the concrete list of characters a level should place — the "spawn
//! factory" the original calls `sub_54C000` for one body at a time. Pure logic: nothing here
//! renders, and nothing here consults the disk (both inputs are already-parsed values).
//!
//! # The per-body factory order (`sub_54C000`)
//!
//! One call places one body:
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
//! [`populate`] runs this once per requested body of every [`SpawnEntry`] whose [`phase`
//! filter](phase_matches) accepts the caller's `phase`, taking hexes from
//! [`super::grid::Grid::regions`] in grid order and marking each one used for the rest of the
//! call — see [`populate`]'s own doc for the exact zone/space bookkeeping and the resulting
//! [`SpawnProblem`]s.
//!
//! # The direction micro-language (`sub_54B1D0`)
//!
//! `direction`'s cell is not a single angle: it is read as a stream of numbers, split on commas
//! into groups, each group either a lone number `a` (contributing the pair `(a, 0)`) or two
//! numbers (contributing `(a, b - a)`). All pairs a cell contains go into one vector; ONE pair is
//! picked **uniformly at random** (an integer draw, [`Lehmer::next_below`]), and the final facing
//! is `base + f32_draw * span` (a real draw, [`Lehmer::next_f32`]) -- so a direction cell is a set
//! of candidate clock-face ARCS, not one fixed heading. An empty cell short-circuits to `0.0` and
//! rolls NEITHER die (there is nothing to pick among) — see [`resolve_direction`].
//!
//! **The clock hour becomes an angle at TOKENIZE time, not after the roll.** The numbers in the
//! cell are hours on a 12-hour dial, and the original's tokenizer `sub_54A140` converts each one
//! the instant it reads it (`-(h + 6) * 30` degrees, [`crate::logic::facing`]'s own invariant and
//! its disassembly); `sub_54B1D0` above it only ever sees angles. This port does the same:
//! [`parse_direction_arcs`] converts every endpoint it reads, so the arcs, the roll and
//! [`PlacedCharacter::facing_degrees`] are all in stored DEGREES, and the shipped `"12-1, 4-6"`
//! reads as the pair-list `[(-540, 330), (-300, -60)]` rather than `[(12, -11), (4, 2)]`.
//!
//! Doing it in this order is not cosmetic. The mapping is affine, so converting before or after
//! the roll gives the same angle for the same RNG stream (pinned:
//! `converting_before_the_roll_matches_converting_after_it`) -- but only converting FIRST keeps
//! the empty-cell sentinel honest. `sub_54B1D0`'s own "this cell held nothing" answer is a literal
//! `0.0` **already in the stored convention** (`if (*this == v6) return 0.0;`), i.e. a body
//! looking along `-Y`; the same `0` a body reset writes into the field directly (`sub_436830`).
//! Carry raw hours downstream instead and that `0` meets
//! [`crate::logic::facing::facing_degrees_from_clock_hour`]'s own `hour == 0 -> 12` guard, which
//! reads it as twelve o'clock and points the body 180 degrees the wrong way. That regression
//! shipped for exactly one commit; see `docs/bugs/2026-08-04-walking-sideways.md`.
//!
//! # The phase filter (`sub_54AA10`)
//!
//! An entry's (possibly empty) [`SpawnEntry::phase`] list is checked against the caller's `phase`
//! by [`phase_matches`]: a NON-empty list must contain the requested phase; an EMPTY list is
//! accepted only when `phase == -1`, the literal `sub_54B490` (vtable slot 12 — the script action
//! `spawnz(X)`, NOT a level load) hardcodes. Requesting any phase `>= 0`, an empty-phase entry is
//! never placed; requesting `-1`, only empty-phase entries are. See [`phase_matches`]' own doc for
//! the disassembly and for why `-1` is the "script-only rows" selector rather than a load sentinel.
//!
//! # The difficulty rule (`sub_50D980`)
//!
//! A spawn record's `quantity` column is **not** the number of bodies the original places. Before
//! anything is seated, every record goes through `GameLogicDetail::DifficultyRespawnerRule`
//! (`sub_50D980`), which scales `quantity` by the current difficulty — and that rule's own
//! `Applies` predicate (`sub_4DC160`) is a constant `return 1`, so it is applied to EVERY record
//! without exception. See [`difficulty_respawner_adjust`] for the arithmetic and
//! [`Difficulty`] for where the level comes from.
//!
//! Consequence for the port, and the reason this exists: until 2026-08-08 [`populate_into`] took
//! `quantity` literally, which put **25 % more enemies on the map than the original at the shipped
//! default difficulty, and 2.5x more than it puts on the easiest one**. Recon:
//! `docs/audit/recon-respawn-difficulty.md`.
//!
//! # Equipment column mapping
//!
//! The original's 7 item columns are **the same 7 this crate parses**, and each one fills its own
//! range of the body's flat slot vector. `sub_54C000` pairs them on the stack as
//! `(slot group, column ordinal)`; both halves are proved from bytes in
//! [`super::death`]'s module doc, which owns the slot machine:
//!
//! | column       | slot group | slots     |
//! |--------------|------------|-----------|
//! | `head`       | 1          | `1`       |
//! | `body`       | 2          | `2`       |
//! | `hands`      | 3          | `3`       |
//! | `knee_left`  | 4          | `4..8`    |
//! | `knee_right` | 5          | `8..12`   |
//! | `implants`   | 6          | `12..22`  |
//! | `backpack`   | 7          | `22..`    |
//!
//! An earlier reading of the same pair array had the original packing a loadout into `implants`,
//! `grenades`, `weapons`, `knee_left`, `knee_right`, `armour`, `ammunition`, and had `backpack` and
//! `head` with no counterpart at all. That was wrong on both counts — it took each pair's second
//! number for a slot id and named the columns from a vocabulary the spawn table does not use. See
//! [`super::death`] and recon note `0x54C000` for the disassembly that replaced it.
//!
//! [`ITEM_SLOTS`] resolves all 7 fields in [`super::spawn::ITEM_COLUMNS`]'s order (the shipped
//! file's column order, which is NOT the pair array's order — the original resolves every column by
//! name, so neither order is binding). Each `(~ …)` cell resolved this way consumes one integer draw
//! ([`Lehmer::next_below`]); this port's own choice of per-body ordering (direction first, then the
//! 7 item slots in the table's column order) is not recovered from the original and is called out
//! here rather than presented as fact.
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

/// One [`ITEM_SLOTS`] entry: a slot name paired with the accessor that reads it off a
/// [`SpawnEntry`]. Factored out purely to keep [`ITEM_SLOTS`]'s own type simple.
type ItemSlot = (&'static str, fn(&SpawnEntry) -> &ItemCell);

/// Every item-bearing field of [`SpawnEntry`], paired with the slot name [`PlacedCharacter::items`]
/// reports it under. Order matches [`super::spawn::ITEM_COLUMNS`] (the shipped column order) — see
/// the module doc's equipment-mapping table for why this is not the original's own 7-column order.
const ITEM_SLOTS: [ItemSlot; 7] = [
    ("hands", |entry| &entry.hands),
    ("implants", |entry| &entry.implants),
    ("backpack", |entry| &entry.backpack),
    ("body", |entry| &entry.body),
    ("head", |entry| &entry.head),
    ("knee_left", |entry| &entry.knee_left),
    ("knee_right", |entry| &entry.knee_right),
];

/// One concrete, placed body — the result of one factory call ([`sub_54C000` in the module doc]).
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedCharacter {
    /// `sys_name` this body was created from — into `people.txt`, `tech.txt`, or a trader column
    /// of `traders.txt`, per [`Self::section`] (matching [`SpawnEntry::people`]'s own convention).
    pub person: String,
    pub section: Section,
    /// Index into the [`Grid`] this body was placed against (`Grid::hexes`).
    pub hex: usize,
    /// World-space position, copied verbatim from `Grid::hexes[hex].center` — no coordinate
    /// transform is needed, per the task brief.
    pub position: [f32; 3],
    /// Result of [`resolve_direction`] on this entry's [`SpawnEntry::direction`] cell: this body's
    /// STORED facing, in DEGREES, already converted off the clock face — `RotZ(facing_degrees)` is
    /// its world transform and [`crate::logic::facing::forward`] of it is the direction it LOOKS,
    /// a quarter turn away. Not a clock hour: no consumer may run this through
    /// [`crate::logic::facing::facing_degrees_from_clock_hour`] a second time.
    pub facing_degrees: f32,
    pub team: String,
    pub label: String,
    /// The `.grid` region this row seats its bodies in — the third key column of the kill
    /// counters (`crate::logic::kills`), copied verbatim so a dead body's death can find the
    /// spawn row it came from. `String::new()` for a squad member [`crate::logic::squad::land`]
    /// placed without a table row.
    pub zone: String,
    /// 1-based record number of the [`SpawnEntry`] this body came from, matching
    /// [`SpawnEntry::record`] — several bodies from the same entry (`quantity > 1`) share one.
    pub record: usize,
    /// One entry per slot in [`ITEM_SLOTS`], always all 7 (an [`ItemCell::Empty`] slot still gets
    /// an entry, with an empty `Vec` — a fixed-shape list is easier for a caller to index into than
    /// one that silently drops empty slots).
    pub items: Vec<(&'static str, Vec<String>)>,
}

/// Why an entry did not place (all of) its requested bodies. See [`populate`]'s doc for exactly
/// when each variant fires and how [`SpawnEntry::dont_spawn_if_no_space`] gates it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpawnProblem {
    /// The entry's `zone` names no region on this level's [`Grid`].
    UnknownZone { record: usize, zone: String },
    /// The zone exists but ran out of free hexes before every requested body could be placed.
    /// `placed` is how many actually landed (`0..wanted`).
    NoSpace {
        record: usize,
        zone: String,
        wanted: u32,
        placed: u32,
    },
    /// The entry's `people` name is not a `sys_name` [`PeopleTables`] knows about for its
    /// [`Section`] ([`Section::People`] against `people.txt`, [`Section::Vehicles`] against
    /// `tech.txt`; [`Section::Traders`] is never reported this way — see [`populate`]'s doc). Not
    /// one of the original's two spawnerr.log branches (those are `UnknownZone`/`NoSpace`), so
    /// [`SpawnEntry::dont_spawn_if_no_space`] never suppresses it.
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

/// The result of one [`populate`] call: every body placed, and every entry that did not fully
/// place, with why.
#[derive(Debug, Clone, PartialEq)]
pub struct Population {
    pub placed: Vec<PlacedCharacter>,
    pub problems: Vec<SpawnProblem>,
    /// M8 block 7: what each seated TRADER has for sale — [`crate::logic::trade::assortment`]'s
    /// roll over that trader's own column of `traders.txt`, made as the body is seated
    /// (`TraderXlsSpawner`, `sub_54D270`, calls `TraderThingFactory` from exactly there).
    ///
    /// Keyed by the body's index in [`Self::placed`]. It lives beside the bodies rather than on
    /// [`PlacedCharacter`] because a `people.txt` or `tech.txt` body can never have one and a
    /// field that is empty on 99 % of bodies invites a caller to forget which 1 % it is not.
    /// A trader whose column `traders.txt` does not carry gets no entry at all — see
    /// [`populate_into_with_difficulty`].
    pub trader_stock: BTreeMap<usize, Vec<StockEntry>>,
    /// ⭐ `R3`: общий список сущностей этого прохода — каждое посаженное тело записью реестра.
    ///
    /// `[ДАН, граф вызовов]` у оригинала `sub_516E90` (регистрация) зовут ровно три функции, и
    /// это последний вызов в каждой: `sub_514E90` (человек), `sub_5156A0` (торговец),
    /// `sub_5157D0` (техника) — слоты 1..3 таблицы `EntityBuilder`, то есть тело попадает в
    /// реестр в тот же момент, когда создаётся. Здесь тот же момент — [`populate_with_rules`]'
    /// цикл посадки.
    ///
    /// Номер слота выдаёт сам реестр; нагрузка записи — индекс тела в [`Self::placed`]. Он не
    /// обязан совпасть с номером тела у ВЫЗЫВАЮЩЕГО: `level::scene::load_population`
    /// приставляет приехавший отряд в голову списка и выбрасывает «своих» из таблицы карты,
    /// поэтому там реестр собирается заново, в порядке итогового списка — ровно так же, как
    /// там же перекладывается `trader_stock`.
    pub registry: Registry<usize>,
}

/// ⭐ **`R5b`: СТОРОНА, которую тело получает при расстановке** — младший байт слова записи.
///
/// `[ДИЗ]` единственный писатель этого байта у оригинала — `sub_51FDF0` («стереть весь младший
/// байт и записать новый», разбор инструкций — у [`registry::EntityWord::with_team`]). Прямых
/// вызовов у него ноль: его зовёт **слот 5 таблицы `EntityBuilder`** ровно из трёх мест
/// расстановки, и каждое подаёт своё:
///
/// ```text
/// 0x54c89a  call 0x549160        ; ЛЮДИ  -- парсер колонки team -> [ebp-0x468]
/// 0x54c8ad  call [eax + 0x14]    ; ...слот 5 = sub_51FDF0
/// 0x54ecf3  call [eax + 0x14]    ; ТЕХНИКА -- тот же парсер, то же место
/// 0x54dae1  push 8               ; ТОРГОВЦЫ -- ЛИТЕРАЛ, колонка не читается вовсе
/// 0x54dae6  call [eax + 0x14]
/// ```
///
/// Таблица парсера `sub_549160` `[ДИЗ, аннотация корпуса 2026-08-05]`: `mov [eax],4 @0x549219`
/// (`player|p`), `mov [eax],2 @0x54932F` (`enemy|e`), `mov [eax],8 @0x549324` (`civilian|c`),
/// `mov [eax],1 @0x549319` (`none|n`); всё прочее — исключение в `spawnerr.log`.
///
/// ⇒ **литералом `2` не подаёт ни одно место в бинарнике**: сторона `ENEMY` бывает только из
/// данных. `[ДАН]` замер по всем файлам расстановки игры: `enemy` 438 строк, `civilian` 240,
/// `none` 35, `player` 8; других значений в колонке нет, а пусто ровно на 15 строках секции
/// торговцев ([`super::spawn`], док модуля) — то есть там, где оригинал колонку и не читает.
///
/// ⚠️ **Пустая и неизвестная ячейка → [`registry::TEAM_CREATED`], и это решение порта.** Оригинал
/// на неизвестном значении бросает исключение и пишет в `spawnerr.log`; проход расстановки порта
/// построен на «продолжать и записать проблему», ронять его здесь было бы хуже. На шипнутых
/// данных ветка недостижима — см. замер выше.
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
///
/// `[ДИЗ 0x51173C: or eax, 0x10001; 0x51174E: mov [esi+8], eax]` — базовый конструктор
/// `sub_511710(this, вид, имя)` пишет `слово = вид | 0x10001`, а вид приходит от той фабрики,
/// которая его позвала: `sub_511990` → `0x100` (человек), `sub_512290` → `0x200` (техника),
/// `sub_511D30` → `0x400` (торговец). Секции таблицы расстановки отвечают этим трём фабрикам
/// один в один.
///
/// ⭐ **`R5b`: следом слот 5 той же фабрики переписывает младший байт** — [`team_byte_for`]. У
/// оригинала это два шага (конструктор кладёт `1`, слот 5 его стирает и пишет сторону), здесь они
/// сведены в одно выражение: наблюдаемой разницы между «положить `1` и тут же переписать» и
/// «положить сразу» нет — между этими двумя инструкциями `sub_54C000` слово никому не отдаёт.
#[must_use]
pub fn entity_word_for(section: Section, team: &str) -> EntityWord {
    EntityWord::created(match section {
        Section::People => registry::KIND_PEOPLE,
        Section::Vehicles => registry::KIND_VEHICLE,
        Section::Traders => registry::KIND_TRADER,
    })
    .with_team(team_byte_for(section, team))
}

/// ⭐ `R4c`: стратегия гибели, с которой тело секции `section` создаётся.
///
/// Та же развилка и то же обоснование, что у [`entity_word_for`]: `[ДИЗ 0x514F03: push 0;
/// 0x514F08: call 0x5806C0; 0x514F22: mov [esi+0x2c], ebx]` — фабрика человека `sub_514E90`
/// кладёт стратегию в поле сущности последним действием создания, ровно там же, где ставит вид.
/// Фабрику стратегий `sub_5806C0` зовут ровно четверо `[ДАН, граф вызовов]`, и три из них — те же
/// три фабрики `EntityBuilder`, которым секции таблицы расстановки отвечают один в один.
///
/// Разбор четырёх стратегий, их ответов и того, почему четвёртую ([`death::DeathStrategy::FeralCar`])
/// порт не раздаёт, — в доке [`death::DeathStrategy`].
#[must_use]
pub fn death_strategy_for(section: Section) -> death::DeathStrategy {
    match section {
        Section::People => death::DeathStrategy::Human,
        Section::Vehicles => death::DeathStrategy::Vehicle,
        Section::Traders => death::DeathStrategy::Trader,
    }
}

/// Whether an entry's [`SpawnEntry::phase`] list accepts the requested `phase` (`sub_54AA10`).
///
/// [ДИЗ] `0x54AAB7 test al,al; 0x54AABB cmp dword ptr [ebp+8], -1; 0x54AABF je 0x54AC8E` (→
/// `0x54AC9E mov al,1`): an EMPTY cell is accepted for `-1` and for nothing else. A non-empty cell
/// is cut on `.,;:` and each token compared exactly — [ДИЗ] `0x54AC0D call 0x4060B0`
/// (`boost::lexical_cast<int>`); `0x54AC15 cmp eax, dword ptr [ebp+8]; 0x54AC18 jne` — so `-1`
/// matches no listed phase either (no shipped cell holds a negative number).
///
/// ⚠️ **`-1` is not a "load the level" sentinel.** It is a literal passed by ONE caller,
/// `sub_54B490` = vtable slot 12 = `PoL::SpawnAct::execute` (`sub_630730`), i.e. the script action
/// `spawnz(X)`; a level load takes slot 11 (`sub_54DD60`) and passes the campaign-phase global
/// `dword_70FD68`. So `-1` means "the rows only a script may place", and the two sets are disjoint:
/// asking for phase `N` never yields an empty-phase row, and asking for `-1` never yields a
/// phase-`N` one. [ДАН] confirmation over the shipped data: all 94 empty-phase rows in the 33
/// `Scripts/Spawn/*.txt` tables are targets of a live `spawnz()` in the shipped `.act` files, 94 of
/// 94. Recon: `docs/audit/recon-script-09-spawn-phase-and-scripted-spawn.md`.
#[must_use]
pub fn phase_matches(entry_phase: &[u32], phase: i32) -> bool {
    if entry_phase.is_empty() {
        phase == -1
    } else {
        u32::try_from(phase).is_ok_and(|phase| entry_phase.contains(&phase))
    }
}

/// One candidate facing arc from a `direction` cell: a base STORED FACING IN DEGREES and a span to
/// roll within, both already off the clock face ([`facing_degrees_from_clock_hour`]). A lone hour
/// `a` is `(f(a), 0.0)`; a pair `a b` is `(f(a), f(b) - f(a))` — see [`resolve_direction`].
type DirectionArc = (f32, f32);

/// Splits a `direction` cell on commas, then reads each comma-separated group as a stream of
/// numbers (any run of non-digit, non-`.` characters — spaces or a dash — separates numbers within
/// a group, matching the shipped `"12-1"` shape). A group must yield exactly 1 or 2 numbers to
/// become an arc; a group that parses to 0 or more than 2 numbers is skipped rather than guessed
/// at (never seen in the shipped corpus, per the task brief's own description of the shape).
///
/// **Every number is converted from a clock hour to a stored facing right here**, one endpoint at
/// a time, because that is where `sub_54A140` does it — it hands `sub_54B1D0` angles, never hours.
/// See the module doc for why nothing downstream may be left holding a raw hour.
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

/// Resolves a `direction` cell into one concrete STORED FACING IN DEGREES (`sub_54B1D0`): parses
/// the candidate arcs ([`parse_direction_arcs`], which is where the clock-hour conversion already
/// happened), rolls an integer draw to pick ONE of them, then a real draw in `base + draw * span`.
///
/// An empty cell (or one with no parseable arcs) returns `0.0` and rolls NEITHER die: there is
/// nothing to pick among, so nothing is drawn, which matters for a caller trying to reason about
/// how many RNG draws one body's placement consumes. That `0.0` is `sub_54B1D0`'s own
/// `if (*this == v6) return 0.0;`, and — because the conversion already happened above it — it is a
/// finished stored facing meaning "looks along `-Y`", NOT a clock hour of zero. **No shipped table
/// reaches it**: measured over all 31 shipped `Scripts/Spawn/*.txt`, all 725 data rows carry a
/// non-empty `direction` (`tests/logic_spawn.rs`'s own corpus gate). It is still the branch every
/// [`crate::logic::squad::land`] body takes, since a carried squad has no spawn row at all.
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

/// Which table a [`SpawnEntry::people`] name is checked against, or `None` for
/// [`Section::Traders`] (no table is available here to check it against — see [`populate`]'s doc).
fn person_is_known(people: &PeopleTables, section: Section, name: &str) -> bool {
    match section {
        Section::People => people.people.contains_key(name),
        Section::Vehicles => people.tech.contains_key(name),
        Section::Traders => true,
    }
}

/// Resolves every [`ItemCell`] field of `entry`, in [`ITEM_SLOTS`] order, rolling one integer draw
/// per `(~ …)` cell it encounters ([`ItemCell::resolve`]'s own contract).
fn resolve_items(entry: &SpawnEntry, rng: &mut Lehmer) -> Vec<(&'static str, Vec<String>)> {
    ITEM_SLOTS
        .iter()
        .map(|&(slot, getter)| {
            let names = getter(entry).resolve(&mut |len| rng.next_below(len as u32) as usize);
            (slot, names)
        })
        .collect()
}

/// Which of a [`Grid`]'s hexes already carry a placed body — shared, by construction, across
/// EVERY caller that can put a body on a hex: [`crate::logic::squad::land`] (a carried-in squad,
/// which on a level load claims its crossing hexes FIRST), `level::scene::load_population`'s own
/// spawn pass ([`populate_into`], which then has to settle the map's own population around them),
/// and any later scripted spawn (`PoL::SpawnAct` — the original runs it against the LIVE map, not
/// a fresh set).
///
/// **Why a shared set, when the original's real per-body "is this hex free" check
/// (`sub_54C000`'s vtable slot 8) has no recovered body:** the original never visibly seats two
/// bodies on one hex, across either of these two axes (a later spawn, or a level's own population
/// settling around an already-seated arriving squad) — so SOME state must survive across whatever
/// separate calls
/// the original's own factory makes for them, even though which state and how it is threaded
/// through is not recon-recovered. This is this port's own engineering reconstruction of that
/// implied shared state, not a measured fact: a single [`Occupancy`] set, threaded explicitly by
/// every caller that needs to agree on which hexes are already spoken for.
#[derive(Debug, Clone)]
pub struct Occupancy(Vec<bool>);

impl Occupancy {
    /// A fresh, all-free set sized for `hex_count` hexes.
    #[must_use]
    pub fn new(hex_count: usize) -> Self {
        Self(vec![false; hex_count])
    }

    /// Whether `hex` has not yet been claimed by anybody sharing this set.
    #[must_use]
    pub fn is_free(&self, hex: usize) -> bool {
        !self.0[hex]
    }

    /// Marks `hex` as claimed, for every future [`Self::is_free`] check against this set.
    pub fn claim(&mut self, hex: usize) {
        self.0[hex] = true;
    }
}

/// M10: every grid cell a body of `rings` footprint rings centred on `hex` would take —
/// [`crate::logic::hex::footprint`] resolved to grid indices, off-grid cells dropped.
///
/// One cell for a person or a `tiny` vehicle, seven for a `small` one, nineteen for `huge`/`large`
/// ([`crate::logic::people::TechSize::occupied_rings`]). The same shape
/// `level::scene::GameScene::occupancy_by_hex` publishes at runtime, so a body seated here and the
/// occupancy the pathfinder later reads agree by construction.
/// M10: which hex of `zone_hexes` this body sits down on — `sub_515B80`, `EntityBuilder`'s slot 8,
/// read in full and reproduced move for move:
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
/// ⭐ **Оба цикла и расход жребия сняты ИСПОЛНЕНИЕМ байтов** (2026-08-22, задача U2): золотая
/// таблица `crates/kdgame/oracle/gold/spawn_cell_draw.tsv` гоняет `0x515B80` целиком — от пролога
/// до `ret 0xc`, вместе с настоящим `0x515BA1 call 0x510C20`, — подменяя только проверку «клетка
/// годится» (слот 9). Ею доказано, что первый цикл делает РОВНО `count` случайных попыток, что
/// второй цикл (`0x515BF0`) идёт сплошняком от нуля, и что зона из ОДНОЙ клетки не тратит жребия
/// вовсе. Дифф с портом — `crates/kdgame/tests/oracle_spawn_cell.rs` через
/// [`probe_order_for_tests`]; генератор — `tools/gen_gold_spawn_cell.py`.
///
/// Оттуда же ещё одно поведение, которое здесь не воспроизводится, потому что у порта нет
/// приёмника-аргумента: в первом цикле оригинал кладёт кандидата в приёмник ДО проверки
/// (`0x515BB0`), поэтому в ветке «ничего не нашлось» там остаётся последняя случайная клетка.
/// Читателем результата это не используется — итог различают по возвращаемому флагу.
///
/// **This replaces a documented guess with the recovered algorithm.** Until M10 this port took the
/// zone's hexes in grid order and handed out the first free one, which [`Occupancy`]'s own doc
/// still calls "this port's own engineering reconstruction" — and grid order is precisely why the
/// `r4` live run seated `h_house`'s two `armored_vechicle`s on hexes `1048` and `1049`, adjacent by
/// construction rather than by chance. The engine scatters them.
///
/// ⭐ **Насколько широко смотрит проверка «клетка свободна» — решает СЕКЦИЯ таблицы, и это снято
/// дизассемблером 2026-08-21** (прежняя запись «всегда только центр» была неполной и стоила
/// проекту слипшихся автобусов вступительной сцены).
///
/// **Третий** аргумент слота 8 — код размера, и три загрузчика секций передают его по-разному.
/// (Аргументов на стеке три — `{вектор клеток зоны, приёмник клетки, код размера}`, — а сам объект
/// приходит четвёртым, в `ecx`; разбор порядка и байты — в доке
/// [`crate::logic::squad::land`], `[ДИЗ 0x510977…0x51097F]`. До 2026-08-22 здесь стояло
/// «четвёртый»: `ecx` считали позицией стека.)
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
/// Дальше `sub_55CB70(клетка, размер)`: при размере `4` он возвращает ответ по ОДНОЙ центральной
/// клетке ([ДИЗ] `0x55CB70`, `cmp a2, 4; je`), при любом другом — зовёт `sub_55B250`, и тот
/// требует пустоты у ВСЕГО следа: первое кольцо при `размер != 0`, второе ещё и при `размер != 2`.
/// Коды те же, что у штампа `sub_55B580`, то есть те же, что уже знает
/// [`crate::logic::people::TechSize::occupied_rings`]: `tiny` — центр, `small` — 7 клеток,
/// `large`/`huge` — 19.
///
/// ⇒ **Два бронеавтобуса физически не могут встать рядом:** второму нужно 19 свободных клеток, а
/// первый их уже занял. Раньше порт проверял центр у всех подряд, и на `h_house` в трети запусков
/// оба автобуса садились в один куст зоны `cyberspider` в трёх клетках друг от друга — модели
/// пересекались. Замер владельца по оригиналу: такого не бывает никогда.
///
/// Каждая попытка тратит один жребий [`Lehmer::next_below`] — это поток оригинала, не надбавка.
/// ⚠️ `pub(crate)`, а не приватна, ровно ради одного второго вызывающего: [`crate::logic::squad::land`]
/// (`U5`, `[ДИЗ 0x51096F]` — обработчик пересадки зовёт ТОТ ЖЕ слот 8). Наружу пакета не выходит.
pub(crate) fn draw_free_hex(
    zone_hexes: &[usize],
    occupied: &Occupancy,
    rng: &mut Lehmer,
    grid: &Grid,
    test_rings: usize,
) -> Option<usize> {
    let count = zone_hexes.len();
    // A zone with more hexes than `u32` cannot exist (the largest shipped grid is 8134 hexes) --
    // `saturating` rather than a cast so an impossible zone still draws inside its own bounds.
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

/// Последовательность клеток, которую [`draw_free_hex`] опрашивает на зоне из `count` клеток,
/// где годной считается только `free` (или ни одна, если `free` вне диапазона), — ровно то,
/// что снимает золотая таблица `spawn_cell_draw.tsv` заглушкой предиката оригинала.
///
/// Повторяет структуру [`draw_free_hex`] шаг в шаг; адреса оригинала и их разбор — в её доке.
/// Существует ради дифф-теста: сама [`draw_free_hex`] отдаёт только ИТОГ, а расходится с
/// оригиналом в первую очередь ПОРЯДОК опроса и число потраченных жребиев.
#[must_use]
pub fn probe_order_for_tests(count: usize, free: usize, rng: &mut Lehmer) -> Vec<usize> {
    // Структура повторяет `draw_free_hex` один в один: тот же `saturating` перевод размера
    // зоны в число вариантов жребия, те же два цикла, тот же ранний выход. Отличается ровно
    // предикатом — вместо `Occupancy` и следа габарита здесь «годна только `free`», потому что
    // в таблице предикат оригинала тоже подменён.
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

/// The difficulty level `sub_50D980` scales a spawn record's `quantity` by — the config variable
/// `game.type`, and the ONLY thing this engine's "difficulty" setting touches.
///
/// **Nothing else in the original reads it.** `dword_70FD70` (the stored level) has exactly two
/// readers: its getter `sub_549F10`, whose sole consumer is `sub_50D980`, and
/// `UsualSpawner::Serialize` (`sub_54AE70`), which puts the chosen level in the save. Damage,
/// accuracy and AI are difficulty-independent in stock 1.64 — proved by that cross-reference count,
/// not assumed.
///
/// The value arrives as an integer: `sub_4908A0` registers the default with
/// `sub_48FC80("game.type", 2)`, and at level start `sub_50E530` pushes
/// `sub_48F550("game.type")` into the spawner through slot 6 (`sub_54BF90`). The three levels the
/// shipped options screen offers are `0`/`1`/`2` ("Лёгкая"/"Нормальная"/"Сложная",
/// `Options/faithful/src/win32/pages.cpp:175`), so [`Self::Full`] is **unreachable from the
/// shipped UI** — in the shipped game a map therefore always holds FEWER bodies than its
/// `quantity` column says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Difficulty {
    /// `game.type == 0`, "Лёгкая": 40 % of `quantity`, and killed bodies never come back.
    Easy,
    /// `game.type == 1`, "Нормальная": 60 % of `quantity`.
    Normal,
    /// `game.type == 2`, "Сложная": 80 % of `quantity`. **The default** — `game.type`'s own
    /// registered default is `2` (`sub_48FC80("game.type", 2)`), and no shipped `system.cfg`
    /// carries the key at all, so this is what an untouched install plays at.
    #[default]
    Hard,
    /// `game.type >= 3`: the full `quantity`, and a permanently full map (`frac == 1.0`, so the
    /// floor equals the total and killed bodies are always replaced). Not reachable through the
    /// shipped options screen; modelled because the original's branch chain
    /// (`sub eax, 0` / `dec` / `dec`, then fall through) sends every OTHER integer here, negative
    /// ones included — **proved by disassembly**, `0x50D980..0x50D9DC`, which is a linear compare
    /// chain and not a bounded jump table.
    Full,
}

/// The `game.type` value an install that has never touched the options screen plays at:
/// `sub_4908A0` registers it with `sub_48FC80("game.type", 2)`, and no shipped `system.cfg` carries
/// the key at all. [`populate_into`] runs [`Difficulty::from_config_int`] on THIS, rather than
/// naming [`Difficulty::Hard`] directly, so that a caller which has actually read `system.cfg` only
/// has to substitute the integer.
pub const DEFAULT_GAME_TYPE: i64 = 2;

impl Difficulty {
    /// Which [`Difficulty`] a raw `game.type` integer means (`sub_54BF90` stores it,
    /// `sub_549F10` hands it to `sub_50D980`). Everything outside `0..=2` — including negatives —
    /// is [`Self::Full`], matching the original's fall-through branch (see [`Self::Full`]).
    #[must_use]
    pub fn from_config_int(value: i64) -> Self {
        match value {
            0 => Self::Easy,
            1 => Self::Normal,
            2 => Self::Hard,
            _ => Self::Full,
        }
    }

    /// This level's `(scale, frac)` pair, exactly as `sub_50D980` loads it: `scale` multiplies
    /// `quantity`, `frac` sets the floor the count never drops below however many bodies died.
    ///
    /// **Both columns are proved by disassembly and by the bytes in the image**
    /// (`0x50D9A0..0x50D9DC` loads `xmm1 = scale`, `xmm0 = frac`):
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

/// `GameLogicDetail::DifficultyRespawnerRule::Adjust` (`sub_50D980`): how many bodies a spawn
/// record whose column says `quantity` actually places, given the difficulty and how many of that
/// record's bodies have already been killed on this map.
///
/// ```text
/// total   = ceil((double)((float)quantity * scale))     # scale from Difficulty
/// floor_n = (int)floorf((float)total * frac)            # frac  from Difficulty
/// alive   = (int)((float)total - (float)killed)
/// return  alive >= floor_n ? alive : floor_n            # cmovge
/// ```
///
/// **The multiply is `f32` and the ceiling is `f64` — that split is load-bearing, not pedantry.**
/// `0x50D9EC mulss` / `0x50D9F0 cvtps2pd` / `0x50D9F8 call ceil`: `quantity * scale` is rounded to
/// `f32` FIRST, and only the rounded product is ceiled. `5 * 0.8f` is exactly `4.0` in `f32`
/// (the error is under half an ulp at that magnitude) but `4.0000000596…` in `f64`, so doing the
/// whole thing in `f64` would ceil it to `5` and put an extra body on the map for every such
/// record. Pinned by `the_multiply_rounds_to_f32_before_the_ceiling`.
///
/// `killed` is `RespawnerDeadList`'s count for this record (`sub_578FA0`, reached through
/// `[eax+0x10]` at `0x50DA6E`). **С 2026-09-02 (KDR-44) аргумент ЖИВОЙ**: счётчик ведёт синглтон
/// [`crate::logic::kills`], его пополняет смерть ([`crate::logic::kills::KillCounters::on_death`],
/// слот 2 `sub_57A1A0`), а читает расстановка через [`SpawnRules::quantity_for`] — find-or-create
/// `[ДИЗ 0x579199]`. Персистентность (`saves\levels.dat`) по-прежнему не перенесена, поэтому
/// счётчик переживает смену карты в памяти процесса, но не сохранение. При `killed == 0` вторая
/// половина формулы инертна — `alive == total >= floor_n` для каждого `frac <= 1.0`. Параметр
/// изначально был оставлен реальным и покрыт тестами именно затем, чтобы подключение списка
/// убитых стало сменой АРГУМЕНТА, а не арифметики — так и вышло. Recon and the split into slices:
/// `docs/audit/recon-respawn-difficulty.md`.
#[must_use]
pub fn difficulty_respawner_adjust(difficulty: Difficulty, killed: u32, quantity: u32) -> u32 {
    let (scale, frac) = difficulty.spawn_scale_and_floor();
    // mulss in f32, THEN cvtps2pd + ceil in f64 -- see the doc: collapsing these two into one f64
    // multiply changes the answer.
    let total = f64::from(quantity as f32 * scale).ceil() as f32;
    let floor_count = (total * frac).floor() as i64;
    let alive = (total - killed as f32) as i64;
    // `cmovge` is a plain max; the extra clamp at 0 is this port's own guard -- `floor_count` is
    // never negative, so it cannot fire, but the cast target is unsigned and a silent wrap would
    // be a catastrophic way to learn otherwise.
    alive.max(floor_count).max(0) as u32
}

/// The rule list one spawn pass runs every table record through — ≙ the
/// `std::list<Spawner::Rule*>` that BOTH public entries of `SpawnDetail::UsualSpawner` build and
/// hand to `sub_549BC0`. There are exactly two such lists in the whole binary, one per entry, and
/// they have nothing in common.
///
/// # The rule protocol, taken from the loop that applies it
///
/// `[ДИЗ]` `0x54C4D4`, inside `sub_54C000`, walks the list and calls slot 2 of each rule
/// (`mov ecx,[esi+8]; mov eax,[ecx]; mov eax,[eax+8]; call eax`). The FIRST rule whose slot 2
/// answers non-zero wins (`test al,al; jne 0x54C600`), and only that one rule's slot 1 runs, at
/// `0x54C600`, to produce the record's new `quantity`; a record no rule claims keeps the column
/// untouched. So a rule is the pair "does this rule take the record" / "how many bodies then", at
/// most one rule ever speaks per record — which is why this is one enum with one method rather than
/// a chain of adjustments.
///
/// Recon: `docs/audit/recon-script-09-spawn-phase-and-scripted-spawn.md` §1, §4.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpawnRules<'a> {
    /// ≙ the five rules `sub_50C4C0` (`GameLogicDetail::UsualLogicFrame`'s constructor) builds
    /// before it calls vtable slot 11 `sub_54DD60` — the level load.
    ///
    /// `[ПСК]` the list is `DoNotSpawnTeammateRule`, two `DoNotSpawnKilledEntityRule`s (heroes,
    /// traders), `DoNotSpawnKilledVehiclesRule`, and last `DifficultyRespawnerRule`, whose own
    /// `Applies` (`sub_4DC160`) is a constant `return 1` — a catch-all that therefore speaks for
    /// every record the four vetoes ahead of it did not claim. The chain runs here in the
    /// original's order, one branch of [`Self::quantity_for`] per rule:
    ///
    /// ⭐ **`teammates` — первое правило списка, `DoNotSpawnTeammateRule`.**
    ///
    /// `[ДИЗ 0x50C4C0:127]` конструктор зовётся как `sub_50BC40(rule, 256, 4)`, то есть маской
    /// «люди (`0x100`) стороны `4`». `[ПСК 0x50BC40]` он обходит реестр этой маской и складывает
    /// ИМЕНА найденных в своё дерево. Слот 2 (`sub_50E720`) — «правило берёт запись»:
    ///
    /// ```c
    /// if (*record == this[5])                       // вид записи == сохранённые 256 (люди)
    ///     if (sub_4B8960(this + 2, record + 1) != end)   // её имя ЕСТЬ в дереве
    ///         return true;
    /// ```
    ///
    /// а слот 1 у этого правила — `sub_52AD50`, то есть `return 0`: взятая запись ставит НОЛЬ тел.
    ///
    /// ⛔ **Замер владельца 2026-08-29** и повод завести это правило: взять Джоба в команду на
    /// `china_town`, увести отряд на `h_house` и вернуться — на карте стояла ВТОРАЯ копия Джоба,
    /// с которой можно говорить, но нельзя взять в отряд. Расстановка прогоняется заново каждый
    /// заход (слот 11 безусловен), и без этого правила строка `job` ставит его снова.
    ///
    /// ⭐ **KDR-44: `dead_heroes` — второе правило, `dead_traders` — третье.** Оба —
    /// `DoNotSpawnKilledEntityRule`: слот 2 (`sub_50E6C0`) сравнивает kind записи с маской правила
    /// и спрашивает у поимённого списка, есть ли имя. Герои — маска 256 и
    /// [`crate::logic::kills::DeadHeroes`], торговцы — 1024 и
    /// [`crate::logic::trade::DeadTraders`]; хранилища обоих — синглтон
    /// [`crate::logic::kills`], который сцена передаёт сюда при загрузке. Четвёртое правило
    /// (`DoNotSpawnKilledVehicles`, kind 512, `[ДИЗ 0x50E6F6]`) списка у порта нет: убитая
    /// техника поимённо не запоминается, и killed техники в формуле всегда ноль.
    LevelLoad {
        difficulty: Difficulty,
        /// `sys_id` каждого человека, уже стоящего на стороне игрока, — то самое дерево имён.
        teammates: &'a [String],
        /// Имена торговцев, убитых в этой партии (`DeadListImp1<IsTrader>`), — второе вето.
        dead_traders: &'a DeadTraders,
        /// Имена убитых героев (`DeadListImp1<IsHero>`) — первое поимённое вето.
        dead_heroes: &'a crate::logic::kills::DeadHeroes,
    },
    /// ≙ the ONE rule `PoL::SpawnAct::execute` (`sub_630730`) puts in its list before it calls
    /// vtable slot 12 `sub_54B490` — the script action `spawnz(X)`.
    ///
    /// `[ДИЗ]` `sub_630710`, the rule's slot 2, is `operator!=` on two `std::string`s:
    /// `0x630713 lea eax,[ecx+4]` (the name copied off the script) against `0x63071A add eax, 4`
    /// (the candidate record's `sys_id` column), through `0x63071E call 0x403FE0`. So the rule
    /// TAKES a record whose `sys_id` did NOT match, and its slot 1 is `sub_52AD50` = `return 0` —
    /// that record places nothing. A record whose `sys_id` DID match is claimed by no rule at all
    /// (the list holds one element) and keeps the table's own `quantity`.
    ///
    /// ⚠️ **The five standing rules are absent from this list**, and that is the original's shape
    /// rather than an omission of the port: scripted spawn is NOT scaled by difficulty, does NOT
    /// consult any "killed earlier" list, and does not skip teammates.
    OnlyWithSysId(&'a str),
}

impl SpawnRules<'_> {
    /// How many bodies this record places under these rules, or `None` when it places nothing at
    /// all because a veto rule claimed it and answered `0`.
    ///
    /// `None` and `Some(0)` are deliberately different: `None` means the record never reaches the
    /// seating loop, so it raises no [`SpawnProblem`] about a zone it was never going to use.
    ///
    /// `counters` — вектор записей [`RespawnerDeadList`][crate::logic::kills] (`dword_710E74`),
    /// который формула сложности читает слотом 4 Count (`[ДИЗ 0x50DA6E: call [eax+0x10]]`) и
    /// ДОПОЛНЯЕТ при промахе (find-or-create, `[ДИЗ 0x579199]`). Уровневая загрузка проходит с
    /// живым счётчиком сцены; `spawnz` — с пустой заглушкой, до ветки формулы дело не доходит
    /// (пятого правила в его списке нет). `level`/`phase` — ключи Count: имя карты (добавка
    /// порта вместо секций `saves\levels.dat`) и поколение — фаза кампании.
    fn quantity_for(
        self,
        entry: &SpawnEntry,
        level: &str,
        phase: i32,
        counters: &mut crate::logic::kills::KillCounters,
    ) -> Option<u32> {
        match self {
            Self::LevelLoad {
                difficulty,
                teammates,
                dead_traders,
                dead_heroes,
            } => {
                // `sub_50D980` scales the column by the difficulty before a single body is seated.
                // `killed` — слот 4 Count той же цепочки правил, см. доку варианта.
                // `DoNotSpawnTeammateRule` стоит ПЕРВЫМ в списке и берёт запись целиком: её слот 1
                // отвечает нулём, то есть строка не ставит никого. Условие вида (`sub_50E720`:
                // `*record == 256`) здесь — секция `people`: техника и торговцы в отряд не входят
                // и под маску `(0x100, 4)` не попадают.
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
                // Третье правило: то же с маской 1024 — торговцы. `[ДИЗ 0x50E6C0]` — та же
                // функция с другим полем маски; [`DeadTraders::blocks`] несёт оба сравнения.
                if dead_traders.blocks(entry) {
                    return None;
                }
                // Четвёртое (`DoNotSpawnKilledVehicles`, kind 512) списком не переносилось:
                // убитая техника поимённо не запоминается, killed техники всегда 0.
                let killed = counters.count(
                    level,
                    crate::logic::kills::spawn_kind_of(entry.section),
                    &entry.people,
                    &entry.label,
                    &entry.zone,
                    phase,
                );
                // ⭐ Диагностика живого дефекта «Лор снова жив» (2026-09): вычитание из
                // расстановки. Печатается ТОЛЬКО когда счётчик ненулевой — обычные загрузки
                // не шумят, а случай «строка снова ставит убитого» в run.log виден тем же
                // кортежем, каким его писала смерть (`kill counter on_death`).
                if killed > 0 {
                    eprintln!(
                        "kdr level {level}: kill counter -- {}.{}/{} gen {phase} killed \
                         {killed}: {} -> {}",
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
            // The column verbatim: no rule in a one-element list claims a matching record.
            Self::OnlyWithSysId(sys_id) => (entry.people == sys_id).then_some(entry.quantity),
        }
    }
}

/// ⭐ The script's own way onto the map: `spawnz(X)` — ≙ vtable slot 12 `sub_54B490` of
/// `SpawnDetail::UsualSpawner`, the entry `PoL::SpawnAct::execute` (`sub_630730`) calls and the
/// only caller that entry has in the whole binary.
///
/// Every row of ALL THREE sections (`people`, `vehicles`, `traders`) whose `phase` cell is EMPTY
/// and whose `sys_id` column equals `sys_id` is seated, with the `quantity` the table states.
///
/// # Why those two filters and no others
///
/// * **the empty phase** — `[ПСК]` `sub_54B490` hands `sub_549BC0` the phase as a LITERAL `-1`,
///   not out of the campaign-phase global `dword_70FD68` that the level load (slot 11
///   `sub_54DD60`) reads. `-1` is [`phase_matches`]' "the rows only a script may place" selector,
///   and the two sets are disjoint, so a row that carries a phase cell is unreachable from here;
/// * **the `sys_id`** — the one-element rule list [`SpawnRules::OnlyWithSysId`] documents.
///
/// No difficulty, no "killed earlier" list, no teammate skip: those five rules belong to the level
/// load's list and are simply not in this one. Hence no [`Difficulty`] parameter — adding one would
/// invent a rule the original does not install here.
///
/// # Two consequences the shipped data leans on
///
/// * **One `sys_id` may name SEVERAL rows, and one act seats all of them.** `[ДАН]` `h_house.txt`
///   carries `specops` twice (zone `mercenaries`, quantity 4; zone `cyberspider`, quantity 3), so
///   `spawnz(specops)` puts **7** bodies on the map in one go.
/// * **A `sys_id` whose row on THIS map carries a phase places nothing, silently.** `[ДАН]`
///   `spawnz(job)` is written for `prison`, where `job`'s row has an empty phase; the same name on
///   `china_town` carries `0.1.2.3`, and there the same call would place nothing. That is not an
///   error condition, and the original reports none.
///
/// `occupied` is the LIVE occupancy of the running map, not a fresh set: the original's scripted
/// spawn runs against the level's own entity registry, so a body cannot sit down where somebody is
/// already standing. Recon: `docs/audit/recon-script-09-spawn-phase-and-scripted-spawn.md` §4, §9.
#[must_use]
pub fn spawn_by_sys_id(
    table: &SpawnTable,
    grid: &Grid,
    people: &PeopleTables,
    sys_id: &str,
    rng: &mut Lehmer,
    occupied: &mut Occupancy,
) -> Population {
    // Пятого правила в списке `spawnz` нет (`sub_630730` строит список из ОДНОГО элемента), так
    // что счётчиков убитых этот проход не касается — здесь им держать нечего, и заглушка пуста.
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

/// Turns a level's spawn table into placed characters against its grid, starting from a fresh,
/// all-free [`Occupancy`] — the single-call convenience wrapper every existing caller that only
/// ever ran one spawn pass at a time keeps using. See [`populate_into`] for the shared-occupancy
/// version [`crate::level::scene::load_population`] needs, so that a carried-in squad lands beside
/// the population rather than on top of it.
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

/// Turns a level's spawn table into placed characters against its grid, drawing from (and adding
/// to) a caller-supplied [`Occupancy`] rather than starting fresh — this is what lets separate
/// seatings of the same map ([`crate::logic::squad::land`] first, then
/// `level::scene::load_population`'s spawn pass) agree on which hexes are already taken, instead of
/// each independently claiming the same hex for two different bodies. [`populate`] is the same
/// function starting from an empty [`Occupancy`] of its own.
///
/// # Zone and space bookkeeping
///
/// ⛔ **Прежняя редакция этого абзаца УСТАРЕЛА и вычеркнута 2026-08-22 (задача `U9`):**
/// ~~«Which hex a zone hands out is not recovered from the original (the factory's zone-to-hex
/// slot is a vtable call with no RTTI name). This port takes `Grid::regions`'s hex list IN GRID
/// ORDER and hands out the first hex not yet claimed…»~~ — неверно и по знанию, и по коду.
///
/// **Жребий клетки восстановлен.** `sub_515B80` (слот 8 `EntityBuilder`) прочитан целиком, а
/// задача `U2` сняла его поведение **исполнением байтов**: голдены
/// `crates/kdgame/oracle/gold/spawn_cell_draw.tsv`, порт сошёлся на всех 39 строках
/// (дифф — `crates/kdgame/tests/oracle_spawn_cell.rs`). Разбор алгоритма и адресов — в доке
/// [`draw_free_hex`], которую этот цикл и зовёт: ровно `zone.len()` случайных попыток
/// (`0x515BA1 call 0x510C20` на каждую), затем сплошной проход от нуля (`0x515BF0`).
/// Грид-порядок остался только ВТОРЫМ проходом, как в оригинале, а не единственным правилом.
///
/// Общая [`Occupancy`] по-прежнему делится между вызовами ([`crate::logic::squad::land`], затем
/// спавн-проход `level::scene::load_population`), поэтому две записи или два вызова на одной зоне
/// соперничают за одни и те же клетки — это и есть проверка оригинала «есть ли на клетке место».
///
/// For each entry that passes [`phase_matches`] and whose `people` name resolves
/// ([`person_is_known`] — unresolved names push [`SpawnProblem::UnknownPerson`] and place nothing,
/// see the module doc's equipment-mapping section for why [`Section::Traders`] is exempt):
///
/// * an unknown `zone` pushes [`SpawnProblem::UnknownZone`] and places nothing, UNLESS
///   [`SpawnEntry::dont_spawn_if_no_space`] is set (the original gates BOTH its "zone not found"
///   and "no space" `spawnerr.log` branches on this same flag — see the task brief);
/// * otherwise up to `quantity` bodies — **as adjusted for the difficulty**,
///   [`difficulty_respawner_adjust`] — are placed, one per still-free hex, each hex drawn by
///   [`draw_free_hex`] (`sub_515B80`), not taken in grid order; if fewer
///   than that many hexes were free, the shortfall pushes [`SpawnProblem::NoSpace`] unless
///   `dont_spawn_if_no_space` is set. The flag never changes how many bodies actually get a hex —
///   only whether the shortfall is reported — matching `sub_54C000`'s per-body "no free hex: this
///   body does not appear" (a body without a hex cannot exist regardless of the flag).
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
        // Свежая загрузка без переезда: отряд ещё не сформирован, брать нечего.
        &[],
        // Изолированный прогон (тесты, оракулы): счётчиков убитых нет вовсе, то есть killed == 0
        // — ровно то поведение, которое этот вход держал до появления синглтона.
        &mut crate::logic::kills::Kills::new(),
    )
}

/// [`populate_into`] with the difficulty stated instead of defaulted: every record's `quantity` is
/// first put through [`difficulty_respawner_adjust`] (`sub_50D980`, applied to EVERY record — its
/// `Applies` is a constant true), and the adjusted number is what the seating loop tries to place.
///
/// [`populate_into`] passes `Difficulty::from_config_int(`[`DEFAULT_GAME_TYPE`]`)` =
/// [`Difficulty::Hard`], which is what an install with no `game.type` in its `system.cfg` plays at
/// — so the caller that does not care still gets the original's behaviour rather than the raw
/// column. A caller that has actually READ `game.type` off `system.cfg` should call THIS with
/// [`Difficulty::from_config_int`] of the stored integer; substituting that integer is the one
/// remaining difference, and the only reason the player-facing difficulty combo is not yet honoured
/// end to end.
///
/// ⭐ **KDR-44: `kills` — синглтон [`crate::logic::kills`] целиком.** Формула читает из него
/// killed (слот 4 Count, find-or-create), а вето героев и торговцев (правила 2 и 3 цепочки
/// `sub_50C4C0`) смотрят в его поимённые множества. Сцена передаёт СВОЙ живой синглтон
/// ([`crate::logic::kills::with`]), изолированные прогоны — свежий пустой: с пустым синглтоном
/// поведение этого входа байт в байт прежнее (killed == 0, вета пусты).
///
/// The shortfall diagnostic reports the ADJUSTED count ([`SpawnProblem::NoSpace::wanted`]), not the
/// raw column — CONCLUSION, not recon: the original's `spawnerr.log` line is written by the seating
/// loop, which by then only knows the number the rule handed it.
#[must_use]
// Один аргумент на один настоящий вход: таблица, сетка, справочники, фаза, генератор, занятость и
// три правила уровневой загрузки (сложность, список отряда и состояние убитых).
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
///
/// `[ДИЗ]` хвост `sub_549BC0`: три вызова подряд, `0x549C89 call 0x54E3B0` (техника),
/// `0x549C93 call 0x54C000` (люди), `0x549C9D call 0x54D270` (торговцы). Порядок держится
/// ИСПОЛНЕНИЕМ, а не чтением: `crates/kdgame/oracle/gold/spawn_section_order.tsv` снята
/// заглушками этих трёх адресов.
///
/// `[ДАН]` в файлах игры секции лежат в порядке СТРОК ФАЙЛА — люди, техника, торговцы, то есть
/// первые две переставлены относительно кода, — и до 2026-08-22 порт шёл по файлу. Разница видна
/// там, где машина и человек делят зону: техника проверяет годность на весь свой след, поэтому
/// севшая первой забирает другие клетки.
pub const SECTION_ORDER: [Section; 3] = [Section::Vehicles, Section::People, Section::Traders];

/// `sub_549BC0` plus its three section loaders: one pass over the table with ONE phase and ONE
/// rule list, seating whatever survives both. The two public entries of the original's spawner
/// differ in exactly those two arguments and in nothing else, so they differ here in exactly those
/// two arguments too — [`populate_into_with_difficulty`] (level load, slot 11) and
/// [`spawn_by_sys_id`] (`spawnz`, slot 12).
///
/// ⭐ **Проход один, но обходов таблицы три** — по одному на секцию, в порядке [`SECTION_ORDER`].
/// `sub_549BC0` строит три объекта-загрузчика и зовёт их подряд, каждый со СВОИМ обходом строк.
///
/// `[ДИЗ]` **что доказано байтами: во все три вызова уходят одни и те же ЧЕТЫРЕ значения** —
/// не три, и что именно каждое из них означает, НЕ установлено:
/// * `[ebp+0x14]` → `ebx` (`0x549C39`) пишется в каждый из трёх объектов — `0x549C4C`,
///   `0x549C5F`, `0x549C72`;
/// * `[ebp+0x10]` → `edi` (`0x549C3C`) — туда же: `0x549C4F`, `0x549C62`, `0x549C75`;
/// * `[ebp+8]` → `esi` и `[ebp+0xC]` → `edi` (перезагружаются на `0x549C7D`/`0x549C7A`) идут
///   аргументами `push edi; push esi` перед КАЖДЫМ вызовом: `0x549C80`/`0x549C81`,
///   `0x549C8E`/`0x549C8F`, `0x549C98`/`0x549C99`.
///
/// ⚠️ Отсюда следует ровно одно: у трёх обходов общее состояние есть. КАКОЕ именно — вопрос
/// открытый, и ставить в соответствие этим четырём значениям занятость клеток, поток жребия и
/// накопитель товара НЕЛЬЗЯ. Про поток жребия это к тому же почти наверняка неверно: генератор
/// оригинала глобальный (`dword_702B44`, см. [`crate::logic::rng`]), и общий он не потому, что
/// его передали аргументом.
///
/// ⭐ **А вот у ПОРТА** общими на все три обхода сделаны именно `occupied`, `rng` и
/// `trader_stock` — это утверждение о нашем коде, оно верное и видно прямо ниже. С байтами оно
/// совместимо, но ими не доказано.
///
/// `[ДИЗ]` **порядок строк ВНУТРИ секции — прямой, от нулевой строки вверх.** У всех трёх
/// загрузчиков это один и тот же счётчик: он же индекс строки, уходящий в разборщик ячейки
/// `sub_4B77C0`, и растёт он на единицу за оборот.
///
/// * `sub_54C000` (люди): счётчик `edi` в `[ebp-0x3BC]`, `0x54C39D push edi` →
///   `0x54C3A4 call 0x4B77C0`, `0x54D023 inc edi`, обратная дуга `0x54D02E jl 0x54C394`;
/// * `sub_54D270` (торговцы): `edi` в `[ebp-0x1EC]`, `0x54D5C9 push edi` →
///   `0x54D5D0 call 0x4B77C0`, `0x54DB8F inc edi`, дуга `0x54DB9A jl 0x54D5C0`;
/// * `sub_54E3B0` (техника): `ebx` в `[ebp-0x1F4]`, `0x54E6C9 push ebx` →
///   `0x54E6D0 call 0x4B77C0`, `0x54ED9B inc ebx`, дуга `0x54EDA6 jl 0x54E6C0`.
///
/// Дуга во всех трёх случаях `jl`/вверх при `счётчик < число строк` — то есть индекс растёт
/// монотонно от нуля, и никакого обратного или переставленного обхода нет.
///
/// See [`populate_into`] for the zone/space bookkeeping and [`SpawnRules`] for the rule protocol.
// Один аргумент на один настоящий вход: таблица, сетка, справочники, фаза, генератор, занятость,
// правила прохода и счётчики убитых — по одному на каждую сущность оригинальной подписи.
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
    // ⭐ `R3`: реестр этого прохода. Пустой, а не «продолженный»: у оригинала массив один на весь
    // запуск, но проход расстановки в него только ДОБАВЛЯЕТ, а хозяин массива — уровень
    // (`level::scene::load_population`), и он собирает свой из этого — см. `Population::registry`.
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
            // The rule list speaks first, exactly as `0x54C4D4` runs it before anything is
            // seated: a record a veto rule claims places nothing and never reaches the zone
            // lookup below. Порядок правил — оригинальный: teammates, heroes, traders,
            // vehicles (не переносилось), формула сложности — всё внутри [`SpawnRules::quantity_for`].
            let Some(wanted) = rules.quantity_for(entry, &table.level, phase, counters) else {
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

            // M10: тело из `tech.txt` стоит не на одной своей клетке -- `small` накрывает семь,
            // `huge`/`large` девятнадцать (`TechSize::occupied_rings`). Это ЗАНЯТИЕ клеток, оно
            // растёт у любой техники.
            let rings = people
                .tech
                .get(&entry.people)
                .map_or(0, |tech| tech.size.occupied_rings());

            // ⭐ А вот ширина ПРОВЕРКИ «клетка свободна» -- по СЕКЦИИ: у людей и торговцев
            // загрузчик передаёт слоту 8 сентинел `4` (только центр), у техники -- код размера из
            // `tech.txt`, и тогда проверяется весь след. Разбор в `draw_free_hex`.
            //
            // ⛔ Прежняя редакция этого комментария гласила «the seat TEST stays centre-only,
            // because that is what the original does» -- это устарело 2026-08-21, когда
            // `sub_54E3B0` разобрали и увидели, что размер он передаёт. Код под комментарием уже
            // тогда делал правильно; текст правится задачей `U3`.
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
                // `TraderThingFactory` (`sub_54A260`), called by the trader spawner as the body is
                // seated: ten sections of the trader's own `traders.txt` column, each row
                // rolled for presence and quantity off THIS stream. A `traders` row whose column
                // the table does not carry throws `CasusImprovisus` in the original; this port
                // records no stock and seats the body anyway, the same "keep going" discipline
                // the rest of this loop uses.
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
                // ⭐ `R3`: тело попадает в общий список СРАЗУ, как у оригинала — регистрация там
                // последний вызов фабрики (`sub_514E90`/`sub_5156A0`/`sub_5157D0` →
                // `sub_516E90`), а не отдельный поздний проход. Номер выдаёт реестр,
                // нагрузка — индекс тела в `placed`.
                // ⭐ `R5b`: вид И СТОРОНА разом — фабрика `EntityBuilder` кладёт вид, а её слот 5
                // тут же переписывает младший байт по колонке `team` ([`entity_word_for`]).
                // ⭐ KDR-144: скриптовый проход (`spawnz`, phase `-1`) у оригинала идёт СЛОТОМ
                // спавнера БЕЗ чтения колонки team — техника остаётся «ничьей» (байт `1` от
                // конструктора `sub_511710`); потому в скриптовый трамвай `city_bus_02`
                // (строка с `team=enemy`, [ДАН] `_bus_turn.act`) оригинал сажает пассажиром:
                // маска курсора `0x0D` пускает `1` и не пускает `2`. Табличная загрузка
                // применяет team как раньше (`sub_549160`, [ДИЗ 0x54ECE0..0x54ECF3]).
                // Скриптовые ЛЮДИ не трогаются: их скриптовая сторона не разведана —
                // `docs/audit/2026-09-09-kdr144-vehicle-team-byte.md`.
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::grid::{Hex, HexProperty};
    use crate::logic::items::DamageType;
    use crate::logic::people::{PersonInfo, PersonRole, TechDamage, TechInfo, TechKind, TechSize};
    use std::collections::BTreeMap;

    fn person(name: &str) -> PersonInfo {
        PersonInfo {
            sys_name: name.to_owned(),
            name: name.to_owned(),
            role: PersonRole::Unknown,
            health: 0,
            strength: 0,
            dexterity: 0,
            reaction: 0,
            accuracy: 0,
            morale: 0,
            wisdom: 0,
            mechanics: 0,
            sight_radius: 0,
            sight_angle: 0,
            experience: 0,
            flame_res: 0,
            electric_res: 0,
            shock_res: 0,
            base_levelup: 0,
            levelup_rise: 0,
            fibre: 0.0,
            force: String::new(),
            description: None,
            animations: String::new(),
            skin: String::new(),
            suits: [String::new(), String::new(), String::new(), String::new()],
            scuba: None,
            danger_points: 0,
            shot_bones: Vec::new(),
            view_bone: String::new(),
            rank: 0,
            cannot_dismiss: false,
            can_swap: false,
            can_use_scuba: false,
        }
    }

    fn tech(name: &str) -> TechInfo {
        TechInfo {
            sys_name: name.to_owned(),
            name: name.to_owned(),
            size: TechSize::Unknown,
            kind: TechKind::Unknown,
            movepoints: 0,
            basic_damage: TechDamage {
                amount: 0,
                damage_type: DamageType::None,
            },
            additional_damage: TechDamage {
                amount: 0,
                damage_type: DamageType::None,
            },
            death_damage: TechDamage {
                amount: 0,
                damage_type: DamageType::None,
            },
            death_radius: 0.0,
            death_effect: String::new(),
            range: 0.0,
            radius: 0.0,
            accuracy: 0,
            shots: 0,
            quality: 0,
            mp_shot: 0,
            shells_effect: String::new(),
            fall_off: 0,
            weapon_icon: String::new(),
            ammo_info: String::new(),
            skin: String::new(),
            flash_effect: String::new(),
            trace_effect: String::new(),
            hit_effect: String::new(),
            shell: String::new(),
            capacity: 0,
            dexterity: 0,
            reaction: 0,
            sight_radius: 0,
            sight_angle: 0,
            drive: 0,
            intelligence: 0,
            armor: DamageType::None,
            health: 0,
            experience_for_kill: 0,
            experience_for_hack: 0,
            shot_sound: String::new(),
            move_sound: String::new(),
            lazy_sound: String::new(),
            damage_sound: String::new(),
            explode_sound: String::new(),
            engine_sound: String::new(),
            description: None,
            danger_points: 0,
            shot_bones: Vec::new(),
            view_bone: None,
        }
    }

    fn people_tables() -> PeopleTables {
        PeopleTables {
            people: BTreeMap::from([("loris".to_owned(), person("loris"))]),
            tech: BTreeMap::from([("patrol_drone".to_owned(), tech("patrol_drone"))]),
            // Placement never reads the animation join -- `person_is_known` only checks
            // `people`/`tech` -- so these unit tests need no `vehicle.txt` rows.
            vehicles: BTreeMap::new(),
            // A trader column only matters to the assortment roll; the tests that need one build
            // their own (`a_seated_trader_gets_its_column_rolled_into_stock`).
            traders: crate::logic::trade::TraderTable::default(),
        }
    }

    /// A minimal 3-hex, 1-region grid: 3 hexes in a row, all in zone `"loris1"`, at distinct
    /// positions so a placement test can tell hexes apart.
    fn grid_with_zone_of(count: usize) -> Grid {
        let hexes: Vec<Hex> = (0..count)
            .map(|index| Hex {
                center: [index as f32, 0.0, 0.0],
                costs: [100; 6],
                property: Some(0),
            })
            .collect();
        Grid {
            level: "test".to_owned(),
            width: count,
            height: 1,
            hex_size: 1.0,
            hexes,
            properties: vec![HexProperty {
                region_name: "loris1".to_owned(),
                ..HexProperty::default()
            }],
        }
    }

    /// M10: a rectangular `width * height` grid, every hex in zone `"loris1"` -- the 3-hex row
    /// [`grid_with_zone_of`] builds is one hex tall, so a footprint's rings all fall off it.
    fn grid_of(width: usize, height: usize) -> Grid {
        let hexes: Vec<Hex> = (0..width * height)
            .map(|index| Hex {
                center: [index as f32, 0.0, 0.0],
                costs: [100; 6],
                property: Some(0),
            })
            .collect();
        Grid {
            level: "test".to_owned(),
            width,
            height,
            hex_size: 1.0,
            hexes,
            properties: vec![HexProperty {
                region_name: "loris1".to_owned(),
                ..HexProperty::default()
            }],
        }
    }

    fn entry(overrides: impl FnOnce(&mut SpawnEntry)) -> SpawnEntry {
        let mut entry = SpawnEntry {
            section: Section::People,
            people: "loris".to_owned(),
            phase: Vec::new(),
            zone: "loris1".to_owned(),
            quantity: 1,
            label: "ss_p".to_owned(),
            direction: String::new(),
            team: "enemy".to_owned(),
            hands: ItemCell::Empty,
            implants: ItemCell::Empty,
            backpack: ItemCell::Empty,
            body: ItemCell::Empty,
            head: ItemCell::Empty,
            knee_left: ItemCell::Empty,
            knee_right: ItemCell::Empty,
            dont_spawn_if_no_space: false,
            record: 1,
        };
        overrides(&mut entry);
        entry
    }

    fn table_of(entries: Vec<SpawnEntry>) -> SpawnTable {
        SpawnTable {
            level: "test".to_owned(),
            entries,
        }
    }

    // -----------------------------------------------------------------------------------------
    // phase_matches -- mutation (a): must NOT accept an empty phase at every phase
    // -----------------------------------------------------------------------------------------

    #[test]
    fn empty_phase_is_accepted_only_by_the_scripted_spawn_selector() {
        assert!(
            phase_matches(&[], -1),
            "empty phase must match -1, the literal `spawnz` passes"
        );
        assert!(!phase_matches(&[], 0), "empty phase must NOT match phase 0");
        assert!(
            !phase_matches(&[], 3),
            "empty phase must NOT match any other phase"
        );
    }

    #[test]
    fn a_nonempty_phase_list_only_matches_its_own_members() {
        assert!(phase_matches(&[0, 1, 2], 1));
        assert!(!phase_matches(&[0, 1, 2], 3));
        assert!(
            !phase_matches(&[0, 1, 2], -1),
            "a real phase list never matches the scripted-spawn selector"
        );
    }

    // -----------------------------------------------------------------------------------------
    // resolve_direction -- mutation (b): an empty cell must give exactly 0.0 and roll no die
    // -----------------------------------------------------------------------------------------

    /// The "no direction in the data" sentinel, in FINISHED units. `sub_54B1D0` returns a literal
    /// `0.0` for a cell that tokenized to no arc, and by then `sub_54A140` has already converted
    /// everything it read, so that `0.0` is a stored facing (looking along `-Y`) and not an hour.
    ///
    /// Reproducing it here only works because [`parse_direction_arcs`] converts too. Move the
    /// conversion downstream of this function again and the `0.0` becomes a clock hour of zero,
    /// which [`facing_degrees_from_clock_hour`]'s own `hour == 0 -> 12` guard turns into twelve
    /// o'clock -- a body facing `+Y`, 180 degrees from what the original does.
    #[test]
    fn an_empty_direction_cell_is_the_stored_zero_facing_and_consumes_no_draw() {
        let mut rng = Lehmer::new(99);
        let before = rng;
        let facing_degrees = resolve_direction("", &mut rng);
        assert_eq!(
            facing_degrees, 0.0,
            "an empty cell must yield the stored facing 0.0, not a clock hour"
        );
        let looking = crate::logic::facing::forward(facing_degrees.to_radians());
        assert!(
            (looking - glam::Vec2::new(0.0, -1.0)).length() < 1.0e-5,
            "the empty-cell body must look along -Y, got {looking:?}"
        );
        assert_eq!(
            rng, before,
            "an empty cell must not advance the generator at all"
        );
    }

    #[test]
    fn a_single_number_cell_is_a_zero_span_arc() {
        // (f(a), 0) -- the float draw always multiplies by a 0 span, so the result is always
        // exactly `f(a)` regardless of which f32 comes back.
        let mut rng = Lehmer::new(1);
        assert_eq!(
            resolve_direction("12", &mut rng),
            facing_degrees_from_clock_hour(12.0)
        );
    }

    #[test]
    fn a_two_number_cell_stays_within_its_own_arc() {
        // Hours 4..6 convert to DESCENDING degrees (-300 down to -360), so the arc's own bounds
        // are the converted endpoints, not the raw ones.
        let low = facing_degrees_from_clock_hour(6.0);
        let high = facing_degrees_from_clock_hour(4.0);
        for seed in 1..200u32 {
            let mut rng = Lehmer::new(seed);
            let value = resolve_direction("4-6", &mut rng);
            assert!(
                (low..=high).contains(&value),
                "{value} outside [{low}, {high}]"
            );
        }
    }

    /// Converting each endpoint at parse time (what the original does) and converting the rolled
    /// result afterwards (what this port briefly did) must agree exactly, for the same RNG stream
    /// -- the mapping `f(h) = -30h - 180` is affine, so interpolating then converting equals
    /// converting then interpolating, and the roll consumes the same two draws either way.
    ///
    /// This is the regression that makes the B1 fix free: it is the ONLY reason the old order
    /// looked harmless, and it is why the fix could be made without re-deriving any shipped angle.
    #[test]
    fn converting_before_the_roll_matches_converting_after_it() {
        /// The old order: raw-hour arcs, roll, then convert.
        fn resolve_in_raw_hours(cell: &str, rng: &mut Lehmer) -> f32 {
            let arcs: Vec<(f32, f32)> = cell
                .split(',')
                .filter_map(|group| {
                    let numbers: Vec<f32> = group
                        .split(|character: char| !(character.is_ascii_digit() || character == '.'))
                        .filter(|token| !token.is_empty())
                        .filter_map(|token| token.parse::<f32>().ok())
                        .collect();
                    match numbers[..] {
                        [a] => Some((a, 0.0)),
                        [a, b] => Some((a, b - a)),
                        _ => None,
                    }
                })
                .collect();
            if arcs.is_empty() {
                return facing_degrees_from_clock_hour(0.0);
            }
            let index = rng.next_below(arcs.len() as u32) as usize;
            let (base, span) = arcs[index];
            facing_degrees_from_clock_hour(base + rng.next_f32() * span)
        }

        for cell in ["12-1", "4-6", "1-12", "9", "12-1, 4-6", "3-3"] {
            for seed in 1..200u32 {
                let mut new_order = Lehmer::new(seed);
                let mut old_order = Lehmer::new(seed);
                let converted_first = resolve_direction(cell, &mut new_order);
                let converted_last = resolve_in_raw_hours(cell, &mut old_order);
                assert!(
                    (converted_first - converted_last).abs() < 1.0e-3,
                    "{cell:?} seed {seed}: converting first gave {converted_first}, converting \
                     last gave {converted_last}"
                );
                assert_eq!(
                    new_order, old_order,
                    "{cell:?} seed {seed}: the two orders must consume the same draws"
                );
            }
        }
    }

    #[test]
    fn parse_direction_arcs_reads_the_shipped_clock_face_shape() {
        // `f(12) = -540`, `f(1) = -210`, `f(4) = -300`, `f(6) = -360`, `f(9) = -450`: the arcs are
        // already stored degrees, and the spans are differences of converted endpoints.
        assert_eq!(
            parse_direction_arcs("12-1, 4-6"),
            [(-540.0, 330.0), (-300.0, -60.0)]
        );
        assert_eq!(parse_direction_arcs("9"), [(-450.0, 0.0)]);
        assert!(parse_direction_arcs("").is_empty());
    }

    // -----------------------------------------------------------------------------------------
    // The difficulty rule (`sub_50D980`)
    // -----------------------------------------------------------------------------------------

    #[test]
    fn game_type_maps_onto_the_four_branches_of_the_compare_chain() {
        assert_eq!(Difficulty::from_config_int(0), Difficulty::Easy);
        assert_eq!(Difficulty::from_config_int(1), Difficulty::Normal);
        assert_eq!(Difficulty::from_config_int(2), Difficulty::Hard);
        assert_eq!(Difficulty::from_config_int(3), Difficulty::Full);
        assert_eq!(
            Difficulty::from_config_int(99),
            Difficulty::Full,
            "the original's chain falls through for every integer past 2"
        );
        assert_eq!(
            Difficulty::from_config_int(-1),
            Difficulty::Full,
            "`sub eax, 0` / `dec` / `dec` sends a negative game.type down the same fall-through"
        );
        assert_eq!(
            Difficulty::from_config_int(DEFAULT_GAME_TYPE),
            Difficulty::Hard,
            "`sub_48FC80(\"game.type\", 2)` -- an untouched install plays at 2"
        );
        assert_eq!(
            Difficulty::default(),
            Difficulty::from_config_int(DEFAULT_GAME_TYPE),
            "the derived Default must agree with the registered config default"
        );
    }

    /// The six constants, straight off the image (`0x6849D8`, `0x683710`, `0x689F04`, `0x68210C`,
    /// `0x685650`, `0x682AB4`). Guards against a transcription slip that a formula test would only
    /// catch indirectly.
    #[test]
    fn the_scale_and_floor_pairs_are_the_constants_the_image_loads() {
        assert_eq!(Difficulty::Easy.spawn_scale_and_floor(), (0.4, 0.0));
        assert_eq!(Difficulty::Normal.spawn_scale_and_floor(), (0.6, 0.3));
        assert_eq!(Difficulty::Hard.spawn_scale_and_floor(), (0.8, 0.5));
        assert_eq!(Difficulty::Full.spawn_scale_and_floor(), (1.0, 1.0));
    }

    /// Slice 1's whole observable effect: with nobody dead yet the rule is `ceil(quantity * scale)`.
    /// The table is the `f32` product's ceiling for every difficulty, computed the way
    /// `0x50D9EC..0x50D9F8` computes it.
    #[test]
    fn with_nobody_dead_the_rule_is_the_ceiling_of_the_scaled_column() {
        // (quantity, [easy, normal, hard, full])
        let table: [(u32, [u32; 4]); 9] = [
            (0, [0, 0, 0, 0]),
            (1, [1, 1, 1, 1]),
            (2, [1, 2, 2, 2]),
            (3, [2, 2, 3, 3]),
            (4, [2, 3, 4, 4]),
            (5, [2, 3, 4, 5]),
            (7, [3, 5, 6, 7]),
            (10, [4, 6, 8, 10]),
            (13, [6, 8, 11, 13]),
        ];
        let levels = [
            Difficulty::Easy,
            Difficulty::Normal,
            Difficulty::Hard,
            Difficulty::Full,
        ];
        for (quantity, expected) in table {
            for (level, want) in levels.into_iter().zip(expected) {
                assert_eq!(
                    difficulty_respawner_adjust(level, 0, quantity),
                    want,
                    "quantity {quantity} at {level:?}"
                );
            }
        }
    }

    /// A body is never scaled out of existence: the ceiling means a record asking for one body
    /// still gets one, at every difficulty. (This is why the shipped maps keep their unique
    /// characters even on "Лёгкая".)
    #[test]
    fn a_single_body_survives_every_difficulty() {
        for level in [
            Difficulty::Easy,
            Difficulty::Normal,
            Difficulty::Hard,
            Difficulty::Full,
        ] {
            assert_eq!(difficulty_respawner_adjust(level, 0, 1), 1, "{level:?}");
        }
    }

    /// **The `f32`-then-`f64` split, pinned.** `mulss` rounds the product to `f32` BEFORE
    /// `cvtps2pd`/`ceil` sees it, and the two orders genuinely disagree in both directions:
    ///
    /// * `5 * 0.8f` is exactly `4.0` in `f32` but `4.0000000596…` in `f64` -- an all-`f64` port
    ///   would place a fifth body;
    /// * `100 * 0.6f` is `60.0000038…` in `f32` (the stored `0.6f` is above `0.6`) but exactly
    ///   `60.0` if the constant is taken as a `f64` literal -- an all-`f64` port would place 60.
    ///
    /// So neither "just use doubles" nor "just use the decimal constants" reproduces the original.
    #[test]
    fn the_multiply_rounds_to_f32_before_the_ceiling() {
        assert_eq!(difficulty_respawner_adjust(Difficulty::Hard, 0, 5), 4);
        assert_ne!(
            (5.0_f64 * f64::from(0.8_f32)).ceil() as u32,
            4,
            "the all-f64 route must actually differ here, or this test proves nothing"
        );

        assert_eq!(difficulty_respawner_adjust(Difficulty::Normal, 0, 100), 61);
        assert_eq!(
            (100.0_f64 * 0.6_f64).ceil() as u32,
            60,
            "the decimal-constant route must actually differ here too"
        );
    }

    /// The half of the formula slice 1 cannot reach from the game (no `RespawnerDeadList` exists in
    /// the port yet) but which is implemented and must stay correct: the count never falls below
    /// `floor(total * frac)`, however many died.
    #[test]
    fn the_floor_bounds_how_far_deaths_can_thin_a_record() {
        // Hard: total = ceil(10*0.8f) = 8, floor = floor(8*0.5) = 4.
        assert_eq!(difficulty_respawner_adjust(Difficulty::Hard, 0, 10), 8);
        assert_eq!(difficulty_respawner_adjust(Difficulty::Hard, 2, 10), 6);
        assert_eq!(difficulty_respawner_adjust(Difficulty::Hard, 4, 10), 4);
        assert_eq!(
            difficulty_respawner_adjust(Difficulty::Hard, 8, 10),
            4,
            "the floor holds even when every body of the record is dead"
        );
        assert_eq!(
            difficulty_respawner_adjust(Difficulty::Hard, 99, 10),
            4,
            "more deaths than bodies must not underflow the unsigned result"
        );

        // Easy: frac is 0.0, so deaths are permanent -- the map really does empty out.
        assert_eq!(difficulty_respawner_adjust(Difficulty::Easy, 0, 10), 4);
        assert_eq!(difficulty_respawner_adjust(Difficulty::Easy, 4, 10), 0);

        // Full (game.type >= 3): frac is 1.0, so the floor equals the total -- a permanently full
        // map. This is the branch the shipped options screen cannot reach.
        assert_eq!(difficulty_respawner_adjust(Difficulty::Full, 7, 10), 10);
    }

    // -----------------------------------------------------------------------------------------
    // The difficulty rule, as wired: `populate_into` must place the ADJUSTED count
    // -----------------------------------------------------------------------------------------

    /// The regression this whole task exists for: the port used to expand `quantity` verbatim.
    /// A record asking for 10 bodies must place 4/6/8/10 by difficulty, not 10 always -- and this
    /// goes through [`populate_into_with_difficulty`], so it fails if the rule is merely *defined*
    /// next to the placement loop instead of being called by it.
    #[test]
    fn populate_places_the_difficulty_adjusted_count_and_not_the_raw_column() {
        let grid = grid_with_zone_of(40);
        let table = table_of(vec![entry(|entry| entry.quantity = 10)]);
        for (level, expected) in [
            (Difficulty::Easy, 4),
            (Difficulty::Normal, 6),
            (Difficulty::Hard, 8),
            (Difficulty::Full, 10),
        ] {
            let mut rng = Lehmer::new(11);
            let mut occupied = Occupancy::new(grid.hexes.len());
            let population = populate_into_with_difficulty(
                &table,
                &grid,
                &people_tables(),
                -1,
                &mut rng,
                &mut occupied,
                level,
                &[],
                &mut crate::logic::kills::Kills::new(),
            );
            assert!(population.problems.is_empty(), "{:?}", population.problems);
            assert_eq!(
                population.placed.len(),
                expected,
                "a `quantity 10` record at {level:?}"
            );
        }
    }

    /// The default path -- the one `level::scene::load_population` takes today, with no `game.type`
    /// plumbed through -- must already be the original's behaviour at the shipped default (2), NOT
    /// the raw column. If this ever equals 10 again, the wiring has been undone.
    #[test]
    fn the_default_populate_path_already_applies_the_hard_difficulty_scale() {
        let grid = grid_with_zone_of(40);
        let table = table_of(vec![entry(|entry| entry.quantity = 10)]);
        let mut rng = Lehmer::new(11);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(
            population.placed.len(),
            8,
            "`populate` must default to Difficulty::Hard (game.type 2), not to the raw quantity"
        );
    }

    /// The shortfall diagnostic must be measured against the ADJUSTED count: a `quantity 10` record
    /// on an "Лёгкая" run wants 4 bodies, so a zone with 4 free hexes is NOT short.
    #[test]
    fn the_no_space_diagnostic_counts_against_the_adjusted_quantity() {
        let grid = grid_with_zone_of(4);
        let table = table_of(vec![entry(|entry| entry.quantity = 10)]);
        let mut rng = Lehmer::new(3);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let easy = populate_into_with_difficulty(
            &table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
            Difficulty::Easy,
            &[],
            &mut crate::logic::kills::Kills::new(),
        );
        assert_eq!(easy.placed.len(), 4);
        assert!(
            easy.problems.is_empty(),
            "4 free hexes fully satisfy a 10-column record on Easy: {:?}",
            easy.problems
        );

        let mut rng = Lehmer::new(3);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let hard = populate_into_with_difficulty(
            &table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
            Difficulty::Hard,
            &[],
            &mut crate::logic::kills::Kills::new(),
        );
        assert_eq!(
            hard.problems,
            [SpawnProblem::NoSpace {
                record: 1,
                zone: "loris1".to_owned(),
                wanted: 8,
                placed: 4
            }],
            "the report states the 8 the rule asked for, not the 10 in the column"
        );
    }

    // -----------------------------------------------------------------------------------------
    // populate: hex occupancy -- mutation (c): two bodies must not land on the same hex
    // -----------------------------------------------------------------------------------------

    #[test]
    fn two_bodies_from_one_entry_take_two_distinct_hexes() {
        let grid = grid_with_zone_of(3);
        let table = table_of(vec![entry(|entry| entry.quantity = 2)]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert!(population.problems.is_empty());
        assert_eq!(population.placed.len(), 2);
        let hexes: std::collections::BTreeSet<usize> =
            population.placed.iter().map(|body| body.hex).collect();
        assert_eq!(hexes.len(), 2, "two bodies must occupy two different hexes");
    }

    // -----------------------------------------------------------------------------------------
    // M10: the seat search (`sub_515B80`) -- a draw, not grid order
    // -----------------------------------------------------------------------------------------

    /// The regression this replaced: taking `zone_hexes` in grid order made the FIRST body of an
    /// uncontested zone land on the zone's first hex every single time, whatever the RNG said.
    /// That is what put `h_house`'s two `armored_vechicle`s on hexes `1048`/`1049` -- adjacent
    /// because the algorithm handed out adjacent indices, not because a draw happened to.
    #[test]
    fn a_body_is_seated_by_a_draw_and_not_by_grid_order() {
        let grid = grid_of(16, 1);
        let zone: Vec<usize> = (0..16).collect();
        let occupied = Occupancy::new(16);
        let seats: std::collections::BTreeSet<usize> = (1u32..40)
            .map(|seed| {
                let mut rng = Lehmer::new(seed);
                draw_free_hex(&zone, &occupied, &mut rng, &grid, 0)
                    .expect("an empty zone seats everybody")
            })
            .collect();
        assert!(
            seats.len() > 1,
            "grid order would answer {:?} for every seed; the draw must not",
            zone.first()
        );
    }

    /// One [`Lehmer::next_below`] per attempt, and the attempt stops at the first free hex --
    /// `sub_515B80`'s loop shape. A caller that later resolves a direction or an item cell reads
    /// the stream AFTER these draws, so getting the count wrong desynchronises every body behind
    /// this one.
    #[test]
    fn the_seat_draw_costs_exactly_one_draw_when_the_first_attempt_lands() {
        let grid = grid_of(8, 1);
        let zone: Vec<usize> = (0..8).collect();
        let occupied = Occupancy::new(8);
        let mut drawn = Lehmer::new(7);
        let seat = draw_free_hex(&zone, &occupied, &mut drawn, &grid, 0).expect("free zone");
        let mut expected = Lehmer::new(7);
        assert_eq!(seat, zone[expected.next_below(8) as usize]);
        assert_eq!(
            drawn, expected,
            "an immediately-successful seat search burns exactly one draw"
        );
    }

    /// `sub_515B80` gives up after exactly `n` random attempts and then scans from index `0` --
    /// so a zone whose only free hex is the LAST one is still filled, deterministically, however
    /// unlucky the draws were.
    #[test]
    fn an_exhausted_draw_falls_back_to_a_linear_scan() {
        let grid = grid_of(4, 1);
        let zone: Vec<usize> = (0..4).collect();
        let mut occupied = Occupancy::new(4);
        for hex in 0..3 {
            occupied.claim(hex);
        }
        for seed in 1u32..20 {
            let mut rng = Lehmer::new(seed);
            assert_eq!(
                draw_free_hex(&zone, &occupied, &mut rng, &grid, 0),
                Some(3),
                "the one free hex must be found whatever the draws did (seed {seed})"
            );
        }
    }

    /// ⭐ **Связывает золотую таблицу с РАБОЧЕЙ функцией.** Дифф-оракл
    /// (`crates/kdgame/tests/oracle_spawn_cell.rs`) сверяет с таблицей шов
    /// [`probe_order_for_tests`], а не [`draw_free_hex`]: шов лежит в этом же файле, но это
    /// ВТОРАЯ реализация того же алгоритма. Без этого теста порча самой [`draw_free_hex`]
    /// (скажем, `0..count` на `0..count - 1`) прошла бы молча — соседние проверки пиннят либо
    /// итоговую клетку, либо попадание с первой попытки, а точных клеток по фиксированному зерну
    /// не сверяет ни одна. Здесь обе реализации сводятся к одной строке таблицы: зона `0..count`,
    /// занято всё, кроме годной клетки, и сверяются И итог, И конечное состояние генератора.
    ///
    /// Живёт в модуле, а не рядом с диффом, потому что [`draw_free_hex`] не выходит за пакет
    /// (`pub(crate)`, и второй её вызывающий — [`crate::logic::squad::land`]): делать её публичной
    /// ради проверки — расширять поверхность пакета без нужды.
    #[test]
    fn the_gold_table_binds_draw_free_hex_itself_and_not_only_the_probe() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("oracle/gold/spawn_cell_draw.tsv");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let rows: Vec<Vec<String>> = text
            .lines()
            .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
            .skip(1) // шапку сверяет разборщик дифф-теста
            .map(|line| line.split('\t').map(str::to_owned).collect())
            .collect();
        assert!(rows.len() >= 39, "таблица усохла: {} строк", rows.len());
        for row in rows {
            let seed: u32 = row[1].parse().expect("зерно");
            let count: usize = row[2].parse().expect("размер зоны");
            let free: Option<usize> = (row[3] != "none").then(|| row[3].parse().expect("клетка"));
            let last_probe: usize = row[5].rsplit(',').next().expect("опросы").parse().unwrap();
            let rng_after: u32 = row[8].parse().expect("состояние потока");
            let label = format!("{} seed={seed} count={count} free={:?}", row[0], free);

            let grid = grid_of(count, 1);
            let zone: Vec<usize> = (0..count).collect();
            let mut occupied = Occupancy::new(count);
            for hex in zone.iter().copied().filter(|hex| Some(*hex) != free) {
                occupied.claim(hex);
            }
            let mut rng = Lehmer::with_states(seed, seed);
            let seat = draw_free_hex(&zone, &occupied, &mut rng, &grid, 0);

            assert_eq!(seat, free, "{label}: итог рабочей функции");
            assert_eq!(
                seat,
                seat.map(|_| last_probe),
                "{label}: итог обязан быть ПОСЛЕДНЕЙ опрошенной клеткой"
            );
            assert_eq!(
                rng,
                Lehmer::with_states(rng_after, seed),
                "{label}: состояние генератора после рабочей функции"
            );
        }
    }

    /// M10: a `large` vehicle takes nineteen cells, not one (`TechSize::occupied_rings`), so
    /// nothing else can be seated anywhere inside its two rings -- the shape `sub_55B580` stamps
    /// into the cell table at link time, mirrored here at seat time.
    #[test]
    fn a_large_vehicle_claims_two_rings_so_nobody_sits_inside_them() {
        let grid = grid_of(7, 7);
        let mut people = people_tables();
        people.tech.insert("tank".to_owned(), {
            let mut tech = tech("tank");
            tech.size = TechSize::Large;
            tech
        });
        let table = table_of(vec![
            entry(|entry| {
                entry.section = Section::Vehicles;
                entry.people = "tank".to_owned();
                entry.record = 1;
            }),
            entry(|entry| entry.record = 2),
        ]);
        let mut rng = Lehmer::new(3);
        let population = populate(&table, &grid, &people, -1, &mut rng);
        assert_eq!(population.placed.len(), 2, "{:?}", population.problems);

        let vehicle = population.placed[0].hex;
        let person = population.placed[1].hex;
        let (vx, vy) = grid.coords(vehicle).expect("vehicle coords");
        let footprint: Vec<usize> = hex::footprint(vx, vy, 2)
            .into_iter()
            .filter_map(|(x, y)| grid.index(x, y))
            .collect();
        // Not `== 19`: where the draw seats the vehicle is a seed's business, and a corner seat
        // legitimately loses the cells that fall off the grid. What must hold is that the
        // footprint is a REGION and that nothing else got seated inside it.
        assert!(
            footprint.len() > 1,
            "a large vehicle covers more than its own cell"
        );
        assert!(
            !footprint.contains(&person),
            "the person landed on hex {person}, inside the vehicle's footprint {footprint:?}"
        );
    }

    /// ⭐ Проверка «клетка свободна» у ТЕХНИКИ смотрит весь след, а не центр: `sub_54E3B0` передаёт
    /// слоту 8 код размера из `tech.txt`, и `sub_55CB70` при любом коде, кроме сентинела `4`, зовёт
    /// `sub_55B250` по кольцам. Один и тот же центр с одной и той же занятостью: при `rings = 0`
    /// он годится, при `rings = 2` — нет, потому что занята его СОСЕДКА.
    #[test]
    fn a_vehicle_seat_test_rejects_a_hex_whose_ring_is_taken() {
        let grid = grid_of(9, 9);
        let centre = grid.index(4, 4).expect("centre");
        let neighbour = hex::footprint(4, 4, 1)
            .into_iter()
            .filter_map(|(x, y)| grid.index(x, y))
            .find(|&hex| hex != centre)
            .expect("a neighbour on the grid");
        let zone = vec![centre];
        let mut occupied = Occupancy::new(grid.hexes.len());
        occupied.claim(neighbour);
        let mut rng = Lehmer::new(11);
        assert_eq!(
            draw_free_hex(&zone, &occupied, &mut rng, &grid, 0),
            Some(centre),
            "у человека (сентинел 4) проверяется только своя клетка"
        );
        let mut rng = Lehmer::new(11);
        assert_eq!(
            draw_free_hex(&zone, &occupied, &mut rng, &grid, 2),
            None,
            "у large-техники занятая соседка отменяет посадку"
        );
    }

    /// ⭐ Дефект вступительной сцены `h_house`, замер владельца: два бронеавтобуса никогда не
    /// стоят рядом. Со следом в проверке второй `large` либо садится так, что его 19 клеток не
    /// пересекаются с чужими, либо не садится вовсе — «рядом» стать нечем.
    #[test]
    fn two_large_vehicles_never_share_a_footprint() {
        let grid = grid_of(11, 11);
        let mut people = people_tables();
        people.tech.insert("bus".to_owned(), {
            let mut tech = tech("bus");
            tech.size = TechSize::Large;
            tech
        });
        let table = table_of(vec![entry(|entry| {
            entry.section = Section::Vehicles;
            entry.people = "bus".to_owned();
            entry.quantity = 2;
        })]);
        for seed in 1u32..60 {
            let mut rng = Lehmer::new(seed);
            let population = populate(&table, &grid, &people, -1, &mut rng);
            if population.placed.len() < 2 {
                continue;
            }
            let prints: Vec<Vec<usize>> = population
                .placed
                .iter()
                .map(|body| {
                    let (x, y) = grid.coords(body.hex).expect("coords");
                    hex::footprint(x, y, 2)
                        .into_iter()
                        .filter_map(|(cx, cy)| grid.index(cx, cy))
                        .collect()
                })
                .collect();
            assert!(
                prints[0].iter().all(|cell| !prints[1].contains(cell)),
                "зерно {seed}: следы автобусов пересеклись, {:?} и {:?}",
                population.placed[0].hex,
                population.placed[1].hex
            );
        }
    }

    #[test]
    fn a_fully_occupied_zone_seats_nobody() {
        let grid = grid_of(3, 1);
        let zone: Vec<usize> = (0..3).collect();
        let mut occupied = Occupancy::new(3);
        for hex in 0..3 {
            occupied.claim(hex);
        }
        let mut rng = Lehmer::new(5);
        assert_eq!(draw_free_hex(&zone, &occupied, &mut rng, &grid, 0), None);
    }

    #[test]
    fn two_entries_sharing_a_zone_do_not_double_book_a_hex() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![
            entry(|entry| entry.record = 1),
            entry(|entry| entry.record = 2),
        ]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(population.placed.len(), 1, "only one hex exists");
        assert_eq!(
            population.problems,
            [SpawnProblem::NoSpace {
                record: 2,
                zone: "loris1".to_owned(),
                wanted: 1,
                placed: 0
            }]
        );
    }

    // -----------------------------------------------------------------------------------------
    // populate_into: shared occupancy across two calls -- mutation (e): a second call sharing the
    // same Occupancy as a first must not repeat a hex the first call already claimed
    // -----------------------------------------------------------------------------------------

    #[test]
    fn two_populate_into_calls_sharing_one_occupancy_never_repeat_a_hex() {
        let grid = grid_with_zone_of(2);
        let first_table = table_of(vec![entry(|entry| entry.record = 1)]);
        let second_table = table_of(vec![entry(|entry| entry.record = 2)]);
        let mut rng = Lehmer::new(1);
        let mut occupied = Occupancy::new(grid.hexes.len());

        let first = populate_into(
            &first_table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
        );
        let second = populate_into(
            &second_table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
        );

        assert_eq!(first.placed.len(), 1);
        assert_eq!(
            second.placed.len(),
            1,
            "the zone's second hex is still free"
        );
        assert_ne!(
            first.placed[0].hex, second.placed[0].hex,
            "two populate_into calls sharing one Occupancy must not both claim the same hex"
        );
    }

    #[test]
    fn a_second_populate_into_call_reports_no_space_once_the_shared_occupancy_is_exhausted() {
        let grid = grid_with_zone_of(1);
        let first_table = table_of(vec![entry(|entry| entry.record = 1)]);
        let second_table = table_of(vec![entry(|entry| entry.record = 2)]);
        let mut rng = Lehmer::new(1);
        let mut occupied = Occupancy::new(grid.hexes.len());

        let first = populate_into(
            &first_table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
        );
        let second = populate_into(
            &second_table,
            &grid,
            &people_tables(),
            -1,
            &mut rng,
            &mut occupied,
        );

        assert_eq!(first.placed.len(), 1);
        assert!(second.placed.is_empty(), "the only hex is already claimed");
        assert_eq!(
            second.problems,
            [SpawnProblem::NoSpace {
                record: 2,
                zone: "loris1".to_owned(),
                wanted: 1,
                placed: 0
            }]
        );
    }

    #[test]
    fn populate_starts_from_its_own_fresh_occupancy_each_call() {
        // The single-call convenience wrapper must NOT persist occupancy across two independent
        // `populate` calls -- only `populate_into` shares state, and only when the CALLER shares
        // one `Occupancy` across both calls explicitly.
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|_| {})]);
        let mut rng_a = Lehmer::new(1);
        let first = populate(&table, &grid, &people_tables(), -1, &mut rng_a);
        let mut rng_b = Lehmer::new(1);
        let second = populate(&table, &grid, &people_tables(), -1, &mut rng_b);
        assert_eq!(first.placed.len(), 1);
        assert_eq!(
            second.placed.len(),
            1,
            "a fresh `populate` call must see hex 0 as free again"
        );
    }

    // -----------------------------------------------------------------------------------------
    // dont_spawn_if_no_space -- mutation (d): must silence NoSpace/UnknownZone, not the shortfall
    // -----------------------------------------------------------------------------------------

    #[test]
    fn dont_spawn_if_no_space_silences_the_no_space_diagnostic_but_not_the_shortfall() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.quantity = 3;
            entry.dont_spawn_if_no_space = true;
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(
            population.placed.len(),
            1,
            "the shortfall itself is unaffected by the flag"
        );
        assert!(
            population.problems.is_empty(),
            "the flag must suppress the NoSpace diagnostic"
        );
    }

    #[test]
    fn dont_spawn_if_no_space_silences_unknown_zone_too() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.zone = "does_not_exist".to_owned();
            entry.dont_spawn_if_no_space = true;
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert!(population.placed.is_empty());
        assert!(population.problems.is_empty());
    }

    #[test]
    fn without_the_flag_an_unknown_zone_is_reported() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.zone = "does_not_exist".to_owned()
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(
            population.problems,
            [SpawnProblem::UnknownZone {
                record: 1,
                zone: "does_not_exist".to_owned()
            }]
        );
    }

    // -----------------------------------------------------------------------------------------
    // Section-specific identity resolution, and the Traders exemption
    // -----------------------------------------------------------------------------------------

    #[test]
    fn an_unknown_people_name_is_reported_and_places_nothing() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| entry.people = "nobody".to_owned())]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert!(population.placed.is_empty());
        assert_eq!(
            population.problems,
            [SpawnProblem::UnknownPerson {
                record: 1,
                person: "nobody".to_owned()
            }]
        );
    }

    #[test]
    fn a_vehicles_entry_resolves_against_tech_not_people() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.section = Section::Vehicles;
            entry.people = "patrol_drone".to_owned();
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(population.placed.len(), 1);
        assert!(population.problems.is_empty());
    }

    #[test]
    fn a_traders_entry_is_never_reported_as_an_unknown_person() {
        // No table backs a trader's identity here (see the module doc) -- this must not surface as
        // a false-positive UnknownPerson just because it is absent from both `people` and `tech`.
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.section = Section::Traders;
            entry.people = "samlee".to_owned();
            entry.team = String::new();
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(population.placed.len(), 1);
        assert!(population.problems.is_empty());
    }

    // -----------------------------------------------------------------------------------------
    // Item resolution
    // -----------------------------------------------------------------------------------------

    #[test]
    fn every_item_slot_is_reported_even_when_empty() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.hands = ItemCell::Fixed("mag31_normal".to_owned());
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        let body = &population.placed[0];
        assert_eq!(body.items.len(), 7);
        let hands = body
            .items
            .iter()
            .find(|(slot, _)| *slot == "hands")
            .expect("hands slot present");
        assert_eq!(hands.1, ["mag31_normal"]);
        let implants = body
            .items
            .iter()
            .find(|(slot, _)| *slot == "implants")
            .expect("implants slot present");
        assert!(implants.1.is_empty());
    }

    #[test]
    fn a_choice_item_cell_resolves_through_the_injected_rng() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.hands = ItemCell::Choice(vec![
                Some("a".to_owned()),
                Some("b".to_owned()),
                Some("c".to_owned()),
            ]);
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        let hands = &population.placed[0]
            .items
            .iter()
            .find(|(slot, _)| *slot == "hands")
            .unwrap()
            .1;
        assert_eq!(
            hands.len(),
            1,
            "a Choice cell always resolves to exactly one name"
        );
        assert!(["a", "b", "c"].contains(&hands[0].as_str()));
    }

    // -----------------------------------------------------------------------------------------
    // Determinism
    // -----------------------------------------------------------------------------------------

    #[test]
    fn the_same_seed_reproduces_the_same_population_byte_for_byte() {
        let grid = grid_with_zone_of(5);
        let table = table_of(vec![entry(|entry| {
            entry.quantity = 3;
            entry.direction = "12-1, 4-6".to_owned();
            entry.hands = ItemCell::Choice(vec![
                Some("a".to_owned()),
                Some("b".to_owned()),
                Some("c".to_owned()),
            ]);
        })]);
        let people = people_tables();

        let mut rng_a = Lehmer::new(20260801);
        let population_a = populate(&table, &grid, &people, -1, &mut rng_a);
        let mut rng_b = Lehmer::new(20260801);
        let population_b = populate(&table, &grid, &people, -1, &mut rng_b);

        assert_eq!(population_a, population_b);
    }

    #[test]
    fn position_is_copied_verbatim_from_the_hex_center() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|_| {})]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables(), -1, &mut rng);
        assert_eq!(population.placed[0].position, grid.hexes[0].center);
    }

    // -----------------------------------------------------------------------------------------
    // M8 block 7 -- the two trade facts that are wired into placement
    // -----------------------------------------------------------------------------------------

    /// A `PeopleTables` whose trader table carries one column with one certain-to-stock row.
    fn people_tables_with_a_trader() -> PeopleTables {
        let traders = crate::logic::trade::TraderTable::parse(
            "traders.txt",
            &crate::logic::table::encode_cp1251(concat!(
                "sys_name\tdoshi\r\n",
                "weapons\t\r\n",
                "amc4\t2;0.6;1;2-3\r\n",
            )),
            &crate::logic::locale2::Locale2::default(),
        )
        .expect("trader table");
        PeopleTables {
            traders,
            ..people_tables()
        }
    }

    fn trader_entry() -> SpawnEntry {
        entry(|entry| {
            entry.section = Section::Traders;
            entry.people = "doshi".to_owned();
            entry.team = String::new();
        })
    }

    /// `TraderXlsSpawner` (`sub_54D270`) rolls `TraderThingFactory` as the body is seated, so a
    /// seated trader arrives WITH its stock and everyone else arrives without one.
    #[test]
    fn a_seated_trader_gets_its_column_rolled_into_stock() {
        let grid = grid_with_zone_of(2);
        let table = table_of(vec![entry(|_| {}), trader_entry()]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables_with_a_trader(), -1, &mut rng);
        assert_eq!(population.placed.len(), 2);
        assert_eq!(population.placed[1].section, Section::Traders);
        // Body 0 is a `people.txt` body: no stock entry at all, not an empty one.
        assert!(!population.trader_stock.contains_key(&0));
        let stock = population.trader_stock.get(&1).expect("the trader's stock");
        assert_eq!(stock.len(), 1);
        assert_eq!(stock[0].sys_name, "amc4");
        // "2-3" can only ever be 2 -- the draw is [0, max-min-1].
        assert_eq!(stock[0].count, 2);
    }

    /// A trader whose column `traders.txt` does not carry throws `CasusImprovisus` in the original
    /// (`sub_54A260`); this port seats the body with no stock rather than dropping the level.
    #[test]
    fn an_unknown_trader_column_seats_the_body_without_stock() {
        let grid = grid_with_zone_of(1);
        let table = table_of(vec![entry(|entry| {
            entry.section = Section::Traders;
            entry.people = "nobody".to_owned();
        })]);
        let mut rng = Lehmer::new(1);
        let population = populate(&table, &grid, &people_tables_with_a_trader(), -1, &mut rng);
        assert_eq!(population.placed.len(), 1);
        assert!(population.trader_stock.is_empty());
    }

    /// `DoNotSpawnKilledEntityRule` (`sub_50E6C0`): the veto is real and it is confined to the
    /// `traders` section by the kind test. The call site passes an EMPTY list for now -- same
    /// reason `difficulty_respawner_adjust` is passed `killed = 0` -- so this exercises the
    /// predicate directly, which is exactly what the empty argument leaves untested.
    #[test]
    fn the_dead_list_vetoes_a_trader_record_and_nothing_else() {
        let mut dead = DeadTraders::new();
        dead.record_death("doshi");
        assert!(dead.blocks(&trader_entry()));
        // The same name in the `people` section is a different rule's business (mask 256).
        assert!(!dead.blocks(&entry(|entry| {
            entry.section = Section::People;
            entry.people = "doshi".to_owned();
        })));
        // ...and an unknown trader is not blocked.
        assert!(!dead.blocks(&entry(|entry| {
            entry.section = Section::Traders;
            entry.people = "toru".to_owned();
        })));
    }

    // -----------------------------------------------------------------------------------------
    // KDR-44: the kill counters and the two named vetoes, as wired through the level load
    // -----------------------------------------------------------------------------------------

    /// A death between two loads must shrink the placed count: OnDeath bumped the record the
    /// first load created (Count is find-or-create, `[ДИЗ 0x579199]`), and the second load's
    /// Count reads 1 back. The keys -- `people`/`label`/`zone`/level/generation -- are exactly
    /// the entry's columns, which is the point of [`PlacedCharacter::zone`] and
    /// `PopulationPlacement`'s `label`/`spawn_zone` snapshots.
    #[test]
    fn a_death_between_loads_is_subtracted_by_the_formula() {
        let grid = grid_with_zone_of(40);
        let table = table_of(vec![entry(|entry| {
            entry.quantity = 2;
            entry.phase = vec![0];
        })]);
        let mut kills = crate::logic::kills::Kills::new();

        let mut rng = Lehmer::new(11);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let first = populate_into_with_difficulty(
            &table,
            &grid,
            &people_tables(),
            0,
            &mut rng,
            &mut occupied,
            Difficulty::Hard,
            &[],
            &mut kills,
        );
        assert_eq!(first.placed.len(), 2, "total = ceil(2 * 0.8)");

        // One body dies on this map.
        kills
            .counters
            .on_death("test", "loris", "ss_p", "loris1", 0);

        let mut rng = Lehmer::new(11);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let second = populate_into_with_difficulty(
            &table,
            &grid,
            &people_tables(),
            0,
            &mut rng,
            &mut occupied,
            Difficulty::Hard,
            &[],
            &mut kills,
        );
        assert_eq!(
            second.placed.len(),
            1,
            "alive = total - killed = 2 - 1, and the floor of 1 does not move it"
        );
    }

    /// The heroes veto (rule 2, mask 256): a name in `dead_heroes` claims the `people` record, and
    /// the trader veto (rule 3, mask 1024) does NOT touch it -- different rules, different lists.
    #[test]
    fn the_dead_heroes_veto_claims_a_people_record() {
        let grid = grid_with_zone_of(8);
        let table = table_of(vec![entry(|entry| entry.phase = vec![0])]);
        let mut kills = crate::logic::kills::Kills::new();
        kills.dead_heroes.record_death("loris");

        let mut rng = Lehmer::new(11);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let population = populate_into_with_difficulty(
            &table,
            &grid,
            &people_tables(),
            0,
            &mut rng,
            &mut occupied,
            Difficulty::Hard,
            &[],
            &mut kills,
        );
        assert_eq!(
            population.placed.len(),
            0,
            "a dead hero's record must place nothing at all"
        );
        assert!(
            population.problems.is_empty(),
            "a veto is not a failure: {:?}",
            population.problems
        );
    }

    /// The traders veto (rule 3, mask 1024) claims the WHOLE record -- and this is the one place
    /// a test can TELL it from the kill counter: with `quantity = 2` and both bodies dead, the
    /// counter alone would give the guaranteed tail back (`floor(2 * 0.5) = 1`), while a name in
    /// `dead_traders` places nothing at all. On the shipped `china_town` the named traders carry
    /// `quantity = 1`, where veto and counter answer the same 0 -- which is why
    /// `a_dead_named_trader_stays_dead_and_his_neighbours_stand` is behaviour, not this test.
    #[test]
    fn the_dead_traders_veto_claims_the_whole_record_even_where_the_tail_would_give_one_back() {
        let grid = grid_with_zone_of(8);
        let table = table_of(vec![{
            let mut entry = trader_entry();
            entry.quantity = 2;
            entry.phase = vec![0];
            entry
        }]);
        let people = people_tables_with_a_trader();

        // The counter path: both bodies died, and the tail returns ONE.
        let mut counter_only = crate::logic::kills::Kills::new();
        counter_only.counters.count(
            "test",
            crate::logic::kills::TRADERS_SPAWN_KIND,
            "doshi",
            "ss_p",
            "loris1",
            0,
        );
        counter_only
            .counters
            .on_death("test", "doshi", "ss_p", "loris1", 0);
        counter_only
            .counters
            .on_death("test", "doshi", "ss_p", "loris1", 0);
        let mut rng = Lehmer::new(11);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let tailed = populate_into_with_difficulty(
            &table,
            &grid,
            &people,
            0,
            &mut rng,
            &mut occupied,
            Difficulty::Hard,
            &[],
            &mut counter_only,
        );
        assert_eq!(tailed.placed.len(), 1, "the tail returns exactly one body");

        // The veto path: the NAME is dead, and the record places nothing.
        let mut vetoed = crate::logic::kills::Kills::new();
        vetoed.dead_traders.record_death("doshi");
        let mut rng = Lehmer::new(11);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let dead = populate_into_with_difficulty(
            &table,
            &grid,
            &people,
            0,
            &mut rng,
            &mut occupied,
            Difficulty::Hard,
            &[],
            &mut vetoed,
        );
        assert_eq!(
            dead.placed.len(),
            0,
            "a dead named trader's record places nothing"
        );
        assert!(
            dead.problems.is_empty(),
            "a veto is not a failure: {:?}",
            dead.problems
        );
    }

    // -----------------------------------------------------------------------------------------
    // C2: `spawn_by_sys_id` -- the scripted spawn, vtable slot 12
    // -----------------------------------------------------------------------------------------

    /// The two filters of `spawnz(X)`, each one able to fail on its own: the row must carry an
    /// EMPTY phase cell AND its `sys_id` must be the one asked for. Three rows, one answer.
    #[test]
    fn spawn_by_sys_id_takes_the_named_empty_phase_rows_and_nothing_else() {
        let grid = grid_with_zone_of(20);
        let table = table_of(vec![
            // asked for, empty phase -> seated
            entry(|entry| {
                entry.people = "loris".to_owned();
                entry.record = 1;
            }),
            // asked for, but the row carries a phase -> unreachable from a script
            entry(|entry| {
                entry.people = "loris".to_owned();
                entry.phase = vec![0, 1, 2];
                entry.record = 2;
            }),
            // empty phase, but a different `sys_id` -> vetoed by `SpawnOnlyWithSysId`
            entry(|entry| {
                entry.people = "patrol_drone".to_owned();
                entry.section = Section::Vehicles;
                entry.record = 3;
            }),
        ]);
        let mut rng = Lehmer::new(5);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let population = spawn_by_sys_id(
            &table,
            &grid,
            &people_tables(),
            "loris",
            &mut rng,
            &mut occupied,
        );
        assert_eq!(population.placed.len(), 1);
        assert_eq!(population.placed[0].record, 1);
        assert!(
            population.problems.is_empty(),
            "a vetoed record must not be diagnosed as a failure: {:?}",
            population.problems
        );
    }

    /// ⭐ **The scripted spawn is NOT scaled by difficulty**, because the five standing rules are
    /// not in `PoL::SpawnAct`'s one-element list at all. A `quantity 10` row seats 10 bodies here,
    /// where a level load at the shipped default (`Hard`) would seat 8.
    #[test]
    fn spawn_by_sys_id_uses_the_column_verbatim_and_never_the_difficulty() {
        let grid = grid_with_zone_of(40);
        let table = table_of(vec![entry(|entry| entry.quantity = 10)]);

        let mut rng = Lehmer::new(11);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let scripted = spawn_by_sys_id(
            &table,
            &grid,
            &people_tables(),
            "loris",
            &mut rng,
            &mut occupied,
        );
        assert_eq!(scripted.placed.len(), 10);

        // The level-load entry through the SAME table must still scale, or this test proves
        // nothing about which rule list ran.
        let mut rng = Lehmer::new(11);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let loaded = populate_into(&table, &grid, &people_tables(), -1, &mut rng, &mut occupied);
        assert_eq!(loaded.placed.len(), 8);
    }

    /// A `sys_id` nobody's row names places nothing, raises no problem and burns no draw: the
    /// original's `spawnz` of a name the table does not carry is silent (`docs/audit/
    /// recon-script-09-spawn-phase-and-scripted-spawn.md` §4.3).
    #[test]
    fn spawn_by_sys_id_of_an_unknown_name_is_silent_and_costs_nothing() {
        let grid = grid_with_zone_of(4);
        let table = table_of(vec![entry(|_| {})]);
        let mut rng = Lehmer::new(3);
        let before = rng;
        let mut occupied = Occupancy::new(grid.hexes.len());
        let population = spawn_by_sys_id(
            &table,
            &grid,
            &people_tables(),
            "nobody_here",
            &mut rng,
            &mut occupied,
        );
        assert!(population.placed.is_empty());
        assert!(population.problems.is_empty());
        assert_eq!(rng, before, "a vetoed record must not roll a die");
    }

    /// The occupancy handed in is the LIVE map's: a scripted body cannot sit where somebody is
    /// already standing, and the hexes it takes are marked for whoever spawns next.
    #[test]
    fn spawn_by_sys_id_seats_into_the_live_occupancy() {
        let grid = grid_with_zone_of(3);
        let table = table_of(vec![entry(|entry| entry.quantity = 3)]);
        let mut occupied = Occupancy::new(grid.hexes.len());
        occupied.claim(0);
        occupied.claim(1);
        let mut rng = Lehmer::new(7);
        let population = spawn_by_sys_id(
            &table,
            &grid,
            &people_tables(),
            "loris",
            &mut rng,
            &mut occupied,
        );
        assert_eq!(
            population.placed.len(),
            1,
            "only one hex of the zone was free"
        );
        assert_eq!(population.placed[0].hex, 2);
        assert!(!occupied.is_free(2), "the scripted body must claim its hex");
    }
}
