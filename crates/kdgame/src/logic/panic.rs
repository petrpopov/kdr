//! `Scripts/Logic/panic.txt` и единственный бросок, выбирающий психическое состояние тела.
//!
//! # Таблица
//!
//! Семь строк, пять колонок: ПОРОГ `morale` и четыре процента в фиксированном порядке `normal`,
//! `shock`, `panic`, `berserk`. `sub_57EC90` превращает строку в 20-байтную запись: `int threshold`
//! и четыре float КУМУЛЯТИВНОГО распределения на `[0, 1]` (`* 0.01f`, константа `0x3C23D70A` по
//! байтам). Строка, чьи проценты суммируются выше `1.0 + 1 ulp` (`0x3F800001`), роняет игру
//! `CasusImprovisus`; все семь шипнутых строк дают ровно 100.
//!
//! # Выбор состояния (`sub_5834E0`, слот 3 `StrategyDetail::UsualPanicSelector`)
//!
//! В этом порядке; первые три ветки генератора не трогают:
//! 1. взведённый флаг тела (`+36`) сразу даёт `shock`;
//! 2. `sub_516670(body) == 8` или бит `0x20000` сразу даёт `normal`;
//! 3. ненулевой счётчик выдержки УМЕНЬШАЕТСЯ, и прежнее состояние берётся снова;
//! 4. иначе читается `morale` тела и бросает `sub_57FEE0`.
//! `sub_57FEE0` берёт первую строку с порогом `<= morale` (пороги убывают `60..0`), затем бросает
//! ОДИН раз и возвращает индекс первой кумулятивной границы `>= roll`.
//!
//! # Паника липкая, остальные три — нет
//!
//! `sub_583590` применяет результат: сохраняет состояние и **ставит счётчик выдержки в `4` только
//! для `panic`** — для `normal`, `shock` и `berserk` счётчик сбрасывается, и они перебрасываются
//! при каждой оценке. Асимметрия на уровне дизассемблера.
//!
//! # Что состояние делает с телом
//!
//! Из четырёх vtable `*Behaviour`; `BerserkBehaviour` наследует всё от `UsualPanicBehaviour`, кроме
//! последнего слота действия.
//! * `shock` — замереть примерно на секунду игровых часов (`sub_5B8B80` сравнивает прошедшее с
//!   `1.0` и отвечает «занят», пока не пройдёт).
//! * `panic` — бежать: при наличии патронов строит список кандидатов и ставит активность хода; при
//!   меньше одного патрона бросает намерение и не делает ничего (`sub_5B8C20`).
//! * `berserk` — атаковать: выбрать лучшее штурмовое оружие, при нужде переключиться, проверить
//!   патроны, действовать (`sub_5B8A40`).
//! * `normal` — объекта поведения для него нет вовсе.
//!
//! # Место назначения тела найдено: `sub_5AD060`
//!
//! Код `sub_5AD060` — не уголок движка, а **ворота, которыми открывает ход каждый мирный узел ИИ**:
//! одиннадцать вызывающих, среди них тики всех трёх классов ботов, `IndifferentNode` и
//! `AlarmistNode` ([`PanicPlayer`]).
//! Находка подтверждает модуль снаружи: `sub_5AD080` выбирает объект поведения по `this[state +
//! 2]`, а `this[2]` — слот, который индексирует `normal`, — конструктор синглтона (`sub_5AD200`)
//! инициализирует **нулём**. «Объекта поведения для `normal` нет» прочитано выше по четырём vtable;
//! байт, доказывающий это, — в совсем другой функции.

use serde::{Deserialize, Serialize};
use std::fmt;

use super::rng::Lehmer;
use super::table::{Table, TableError};

/// `PanicPlayerDetails::PanicPlayerImp` — ЕДИНСТВЕННЫЙ объект, ведущий паникующее тело.
/// ДОКАЗАНО ДИЗАССЕМБЛЕРОМ + ПСЕВДОКОДОМ (`sub_5AD200`, `sub_5AD060`, `sub_5AD080`, `sub_5AD010`).
/// Ленивый глобальный синглтон — шесть dword по `0x7111B8`: `[0]` vtable, `[1]` назначенное тело,
/// `[2] = 0`, `[3]`/`[4]`/`[5]` три объекта поведения, построенные
/// `sub_5B89A0`/`sub_5B8970`/`sub_5B8930`. На всю игру он один — поэтому тип, а не поле узла.
///
/// # Ворота так, как их используют одиннадцать вызывающих
///
/// ```text
/// if the turn has just started:
///     sub_5AD060(my entity)        -- assign, and start the behaviour my state selects
/// while waiting:
///     if not in combat: give the turn back
///     if sub_5AD010(): return "still busy"   -- the reaction is playing, the node does NOT think
///     waiting = false
/// ...the node's own state machine...
/// ```
///
/// Для тела в `normal` ворота ничего не стоят: `sub_5AD080` читает `this[0 + 2]`, находит
/// записанный конструктором ноль, поведения не запускает, а `sub_5AD010` на следующей строке
/// отвечает `0`. Паникующему телу они съедают весь ход.
///
/// # ⚠️ `reaction_playing` у порта всегда `false` — это недостающая подсистема
///
/// `sub_5AD010` спрашивает у выбранного объекта поведения его слот 2 — «моя реакция ещё идёт?»: это
/// секундный таймер `ShockBehaviour` (`sub_5B8B80`), активность бегства (`sub_5B8C20`) и атака
/// берсерка (`sub_5B8A40`). Ни одна не существует у порта как играемая АКТИВНОСТЬ; есть
/// [`crate::logic::ai_turn::Mood`], разрешающий те же три состояния в один акт за кадр. Ворота
/// воспроизведены верно, шов честно `false`: ход он не удерживает, исход тела решает `Mood`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PanicPlayer {
    /// `[1]` — переданное тело или никто.
    assigned: Option<usize>,
    /// Какой из `[3]`/`[4]`/`[5]` выбрал `sub_5AD080`.
    /// `None` покрывает и «не назначено», и «назначено тело в `normal`» — сам движок их тоже
    /// смешивает: указателя поведения в обоих случаях нет.
    behaviour: Option<PanicState>,
}

impl PanicPlayer {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `[1]` — тело, которое сейчас ведёт синглтон.
    #[must_use]
    pub fn assigned(&self) -> Option<usize> {
        self.assigned
    }

    /// Какой объект поведения выбрал `sub_5AD080`, если выбрал.
    #[must_use]
    pub fn behaviour(&self) -> Option<PanicState> {
        self.behaviour
    }

    /// Есть ли у тела в этом состоянии объект поведения?
    /// ДОКАЗАНО ДИЗАССЕМБЛЕРОМ: `sub_5AD080` индексирует `this[sub_51F980(data) + 2]`, а
    /// `sub_5AD200` пишет `dword_7111C0 = 0` — слот, в который попадает индекс `0`. Остальные три —
    /// результаты `sub_5B89A0`, `sub_5B8970`, `sub_5B8930`, все ненулевые.
    #[must_use]
    pub const fn has_behaviour(state: PanicState) -> bool {
        !matches!(state, PanicState::Normal)
    }

    /// `sub_5AD060(entity)` = `sub_5AD080(sub_5AD200(), entity)` — передать тело и запустить
    /// поведение его состояния паники.
    /// Шаги движка по порядку: взять объект данных тела через слот 5 сущности; сохранить;
    /// подписаться (`sub_514900(body, this, 6)`); выбрать `this[state + 2]`; вызвать слот 1
    /// (старт); затем `sub_5AD0F0`. Возвращает, запущено ли поведение — то есть «стоят ли ворота
    /// мне хода».
    pub fn assign(&mut self, body: usize, state: PanicState) -> bool {
        self.assigned = Some(body);
        self.behaviour = Self::has_behaviour(state).then_some(state);
        self.behaviour.is_some()
    }

    /// `sub_5AD010()` — «реакция назначенного тела ещё играет?», и при `false` она ОТЦЕПЛЯЕТ тело.
    /// Отцепление не уборка: `sub_515A20(this)` отписывается, `this[1] = 0` отпускает тело, и
    /// `sub_5AD060` следующего хода стартует с чистого синглтона. Вызывающий, прочитавший только
    /// булево, оставил бы последнее паникующее тело уровня прикреплённым навсегда. Почему
    /// `reaction_playing` сегодня везде `false` — док типа.
    pub fn busy(&mut self, reaction_playing: bool) -> bool {
        if self.assigned.is_none() {
            return false;
        }
        if self.behaviour.is_some() && reaction_playing {
            return true;
        }
        self.assigned = None;
        self.behaviour = None;
        false
    }
}

/// Что может пойти не так при чтении `panic.txt`.
/// Ветка переполнения есть, потому что у оригинала здесь свой отказ — строка с неправильной суммой
/// процентов роняет игру `CasusImprovisus`, — а [`TableError`] такого не называет: «не число»
/// назвало бы неверно реальный восстановленный режим отказа.
#[derive(Debug, Clone, PartialEq)]
pub enum PanicError {
    /// The table itself would not read.
    Table(TableError),
    /// A row's four percentages summed past [`CUMULATIVE_CEILING`].
    CumulativeOverflow { record: usize, total: f32 },
}

impl fmt::Display for PanicError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PanicError::Table(error) => write!(formatter, "{error}"),
            PanicError::CumulativeOverflow { record, total } => write!(
                formatter,
                "panic.txt record {record}: the four percentages total {total}, past 1.0"
            ),
        }
    }
}

impl std::error::Error for PanicError {}

impl From<TableError> for PanicError {
    fn from(error: TableError) -> Self {
        PanicError::Table(error)
    }
}

/// The four states, in the order the table's own columns run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PanicState {
    Normal,
    Shock,
    Panic,
    Berserk,
}

/// How many evaluations a chosen `Panic` survives before it is rolled again.
pub const PANIC_ENDURANCE: u32 = 4;

/// Ключи строки, которую `sub_550B40` кладёт в ленту сообщений при состоянии с поведением.
/// Формат `%s <текст>`, `%s` — отображаемое имя бойца (`sub_52B5B0`), текст из `str_res.txt`: «%s в
/// шоке» / «%s в панике» / «%s в ярости». Для `normal` строки НЕТ. Экран паники этот путь не
/// открывает (в поставке КДР `PanicScreen.txt` нет; владелец: «просто в игровом логе справа внизу
/// пишется»).
pub const LOG_KEY_SHOCK: &str = "aiu_shock_panic";
pub const LOG_KEY_PANIC: &str = "aiu_usual_panic";
pub const LOG_KEY_BERSERK: &str = "aiu_berserk_panic";

/// Наибольшая кумулятивная сумма строки: `1.0` плюс один ulp — допуск самого оригинала.
pub const CUMULATIVE_CEILING: f32 = f32::from_bits(0x3F80_0001);

/// Превышает ли кумулятивная сумма допуск оригинала?
/// Вынесено из [`PanicTable::parse`], чтобы допуск в один ulp проверялся на значениях вокруг него —
/// проценты из текста так не попадут.
#[must_use]
pub fn overshoots(total: f32) -> bool {
    total > CUMULATIVE_CEILING
}

/// Одна строка: порог морали и кумулятивные границы, между которыми она выбирает.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanicRow {
    pub morale_threshold: i32,
    /// Кумулятивные, по возрастанию, на каждой шипнутой строке кончаются `1.0`.
    pub bounds: [f32; 4],
}

impl PanicRow {
    /// Какое состояние выбирает бросок. Вынесено, чтобы каждую границу проверять точным значением.
    #[must_use]
    pub fn state_of_roll(&self, roll: f32) -> PanicState {
        for (i, &bound) in self.bounds.iter().enumerate() {
            if bound >= roll {
                return match i {
                    0 => PanicState::Normal,
                    1 => PanicState::Shock,
                    2 => PanicState::Panic,
                    _ => PanicState::Berserk,
                };
            }
        }
        PanicState::Berserk
    }
}

/// The parsed table.
#[derive(Debug, Clone, Default)]
pub struct PanicTable {
    rows: Vec<PanicRow>,
}

impl PanicTable {
    /// The four state columns, in the order the file writes them.
    const COLUMNS: [&'static str; 4] = ["normal", "shock", "panic", "berserk"];

    /// Разобрать `panic.txt` из сырых байт.
    /// Ошибка на строке, чьи проценты превышают [`CUMULATIVE_CEILING`] (модульный док). Идёт через
    /// [`Table`] крейта, а не делит строки здесь, поэтому кодировка, разделители и пустые записи —
    /// те же, что у любой другой таблицы порта.
    pub fn parse(bytes: &[u8]) -> Result<Self, PanicError> {
        let table = Table::parse("panic.txt", bytes)?;
        let mut rows = Vec::with_capacity(table.len());
        for row in table.rows() {
            let morale_threshold = row.i32("morale")?;
            // Кумулятивно, слева направо, в `f32`: оригинал так же суммирует масштабированные
            // проценты, а не выводит каждую границу из сырой колонки.
            let mut cumulative = 0.0_f32;
            let mut bounds = [0.0_f32; 4];
            for (bound, column) in bounds.iter_mut().zip(Self::COLUMNS) {
                cumulative += row.f32(column)? * 0.01;
                *bound = cumulative;
            }
            if overshoots(cumulative) {
                return Err(PanicError::CumulativeOverflow {
                    record: row.number(),
                    total: cumulative,
                });
            }
            rows.push(PanicRow {
                morale_threshold,
                bounds,
            });
        }
        Ok(PanicTable { rows })
    }

    /// The first row whose threshold is `<= morale`, or `None` when no row applies.
    #[must_use]
    pub fn row_for(&self, morale: i32) -> Option<&PanicRow> {
        self.rows.iter().find(|row| row.morale_threshold <= morale)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn rows(&self) -> impl ExactSizeIterator<Item = &PanicRow> {
        self.rows.iter()
    }
}

/// A body's own panic selector: it remembers the last state and how long it stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PanicSelector {
    state: PanicState,
    endurance: u32,
    /// ≙ байт `+36` тела, единственный писатель — `sub_59C6C0` (узел тревожного гражданского
    /// шокирует сам себя), читатель — ПЕРВАЯ ветка `sub_5834E0` («флаг отвечает шоком без броска»).
    /// Порт хранит флаг здесь и читает однократно: [`Self::take_forced_shock`] после взятия
    /// сбрасывает. ОТСТУПЛЕНИЕ: у оригинала сброс не разведан, а вечный флаг держал бы шок
    /// бесконечно и противоречил бы перебросам шока каждый ход (`normal`/`shock`/`berserk`
    /// перекатываются, выдержка только у `panic`); однократное чтение — названное решение порта.
    forced_shock: bool,
}

impl Default for PanicSelector {
    fn default() -> Self {
        Self {
            state: PanicState::Normal,
            endurance: 0,
            forced_shock: false,
        }
    }
}

impl PanicSelector {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Поставить флаг `+36`: следующая оценка отвечает шоком без броска.
    pub fn force_shock(&mut self) {
        self.forced_shock = true;
    }

    /// Прочитать и сбросить флаг `+36` — однократное чтение (см. поле).
    pub fn take_forced_shock(&mut self) -> bool {
        std::mem::take(&mut self.forced_shock)
    }

    /// The state chosen last time.
    #[must_use]
    pub fn state(&self) -> PanicState {
        self.state
    }

    /// Evaluations remaining before the current state is rolled again.
    #[must_use]
    pub fn endurance(&self) -> u32 {
        self.endurance
    }

    /// Одна оценка в порядке ветвей оригинала (модульный док).
    /// `forced_shock` и `forced_normal` — два флага, замыкающие ветку до генератора; `morale`
    /// читается только на ветке, которая бросает.
    pub fn evaluate(
        &mut self,
        table: &PanicTable,
        morale: i32,
        forced_shock: bool,
        forced_normal: bool,
        rng: &mut Lehmer,
    ) -> PanicState {
        // ⚠️ Обе принудительные ветки СБРАСЫВАЮТ счётчик выдержки — это чтение порта, а не
        // восстановленное: разведка установила, что они отвечают без броска, но не доходят ли до
        // шага, пишущего счётчик. Видимое различие: отменяет ли принудительный шок остаток оценок
        // липкой паники — здесь отменяет.
        if forced_shock {
            self.state = PanicState::Shock;
            self.endurance = 0;
            return PanicState::Shock;
        }
        if forced_normal {
            self.state = PanicState::Normal;
            self.endurance = 0;
            return PanicState::Normal;
        }
        if self.endurance > 0 {
            self.endurance -= 1;
            return self.state;
        }
        let state = match table.row_for(morale) {
            Some(row) => {
                let roll = rng.next_f32();
                row.state_of_roll(roll)
            }
            None => PanicState::Normal,
        };
        self.state = state;
        self.endurance = if state == PanicState::Panic {
            PANIC_ENDURANCE
        } else {
            0
        };
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANIC_TXT: &str = "morale\tnormal\tshock\tpanic\tberserk\r\n\
        60\t100\t0\t0\t0\r\n\
        50\t90\t0\t10\t0\r\n\
        40\t70\t10\t20\t0\r\n\
        30\t40\t20\t30\t10\r\n\
        20\t30\t20\t30\t20\r\n\
        10\t10\t30\t40\t20\r\n\
        0\t0\t25\t50\t25\r\n";

    fn encode_cp1251(text: &str) -> Vec<u8> {
        text.chars()
            .map(|character| match character {
                '\u{0}'..='\u{7F}' => character as u8,
                'А'..='я' => (character as u32 - 0x0410 + 0xC0) as u8,
                'Ё' => 0xA8,
                'ё' => 0xB8,
                other => panic!("no CP1251 byte for {other:?}"),
            })
            .collect()
    }

    fn parse_shipped() -> PanicTable {
        PanicTable::parse(&encode_cp1251(PANIC_TXT)).expect("parse shipped table")
    }

    // A1 -- parsing

    #[test]
    fn shipped_table_has_seven_rows() {
        assert_eq!(parse_shipped().len(), 7);
    }

    #[test]
    fn row_40_bounds_are_exact() {
        let table = parse_shipped();
        let row = table.row_for(40).expect("row for morale 40");
        assert_eq!(row.morale_threshold, 40);
        let expected = [0.7, 0.8, 1.0, 1.0];
        for (i, (got, want)) in row.bounds.iter().zip(expected.iter()).enumerate() {
            let diff = (got - want).abs();
            assert!(
                diff < 1e-6,
                "bounds[{i}]: got {got}, want {want}, diff {diff}"
            );
        }
    }

    #[test]
    fn row_60_bounds_are_all_one() {
        let table = parse_shipped();
        let row = table.row_for(60).expect("row for morale 60");
        assert_eq!(row.morale_threshold, 60);
        for (i, &b) in row.bounds.iter().enumerate() {
            assert_eq!(b, 1.0, "bounds[{i}] must be exactly 1.0");
        }
    }

    // A2 -- row selection, both sides of each boundary

    #[test]
    fn morale_60_selects_threshold_60() {
        let table = parse_shipped();
        assert_eq!(table.row_for(60).unwrap().morale_threshold, 60);
    }

    #[test]
    fn morale_100_selects_threshold_60() {
        let table = parse_shipped();
        assert_eq!(table.row_for(100).unwrap().morale_threshold, 60);
    }

    #[test]
    fn morale_59_selects_threshold_50() {
        let table = parse_shipped();
        assert_eq!(table.row_for(59).unwrap().morale_threshold, 50);
    }

    #[test]
    fn morale_0_selects_threshold_0() {
        let table = parse_shipped();
        assert_eq!(table.row_for(0).unwrap().morale_threshold, 0);
    }

    #[test]
    fn morale_negative_selects_nothing() {
        let table = parse_shipped();
        assert!(table.row_for(-1).is_none());
    }

    // A3 -- state_of_roll on row 60 (all bounds 1.0)

    #[test]
    fn state_of_roll_on_row_60_always_normal() {
        let table = parse_shipped();
        let row = table.row_for(60).unwrap();
        assert_eq!(row.state_of_roll(0.0), PanicState::Normal);
        assert_eq!(row.state_of_roll(0.5), PanicState::Normal);
        assert_eq!(row.state_of_roll(1.0), PanicState::Normal);
        assert_ne!(row.state_of_roll(0.5), PanicState::Berserk);
    }

    // A4 -- state_of_roll on row 0 (bounds [0.0, 0.25, 0.75, 1.0])

    #[test]
    fn state_of_roll_on_row_0_boundaries() {
        let table = parse_shipped();
        let row = table.row_for(0).unwrap();
        // boundary: 0.0 >= 0.0 -> Normal
        assert_eq!(row.state_of_roll(0.0), PanicState::Normal);
        // just above 0.0 -> Shock
        assert_eq!(row.state_of_roll(0.000_000_1), PanicState::Shock);
        // exactly at Shock/Panic boundary: 0.25 >= 0.25 -> Shock
        assert_eq!(row.state_of_roll(0.25), PanicState::Shock);
        // just above Shock/Panic boundary -> Panic
        assert_eq!(row.state_of_roll(0.250_000_04), PanicState::Panic);
        // exactly at Panic/Berserk boundary: 0.75 >= 0.75 -> Panic
        assert_eq!(row.state_of_roll(0.75), PanicState::Panic);
        // just above Panic/Berserk boundary -> Berserk
        assert_eq!(row.state_of_roll(0.750_000_1), PanicState::Berserk);
        // exactly 1.0 -> Berserk
        assert_eq!(row.state_of_roll(1.0), PanicState::Berserk);
    }

    // A5 -- rejected strictness at the 0.25 boundary

    #[test]
    fn boundary_025_is_not_strict() {
        let table = parse_shipped();
        let row = table.row_for(0).unwrap();
        assert_ne!(
            row.state_of_roll(0.25),
            row.state_of_roll(0.250_000_04),
            "the two rolls must differ across the boundary"
        );
    }

    // A6 -- stickiness of Panic, four rounds of no-advance

    #[test]
    fn panic_is_sticky_for_four_rounds() {
        // Artificial table: 100% Panic, so the roll cannot pick anything else.
        let txt = "morale\tnormal\tshock\tpanic\tberserk\r\n0\t0\t0\t100\t0\r\n";
        let table = PanicTable::parse(&encode_cp1251(txt)).expect("parse");
        let mut rng = Lehmer::new(42);
        let mut sel = PanicSelector::new();
        // First call: rolls, gets Panic, endurance = 4.
        let s1 = sel.evaluate(&table, 0, false, false, &mut rng);
        assert_eq!(s1, PanicState::Panic);
        assert_eq!(sel.endurance(), 4);

        // Capture RNG state after the roll by cloning.
        let mut rng_copy = rng;

        // Four calls: endurance 3, 2, 1, 0 -- no RNG advance.
        for expected_endurance in (0..4).rev() {
            let s = sel.evaluate(&table, 0, false, false, &mut rng);
            assert_eq!(s, PanicState::Panic);
            assert_eq!(sel.endurance(), expected_endurance);
        }
        // RNG must not have moved.
        let bits_now = rng.next_f32().to_bits();
        let bits_copy = rng_copy.next_f32().to_bits();
        assert_eq!(
            bits_now, bits_copy,
            "RNG must not advance during endurance countdown"
        );

        // Fifth call: rolls again.
        let _ = sel.evaluate(&table, 0, false, false, &mut rng);
        assert_eq!(sel.endurance(), 4);
    }

    // A7 -- non-stickiness of Normal

    #[test]
    fn normal_resets_endurance() {
        let txt = "morale\tnormal\tshock\tpanic\tberserk\r\n0\t100\t0\t0\t0\r\n";
        let table = PanicTable::parse(&encode_cp1251(txt)).expect("parse");
        let mut rng = Lehmer::new(99);
        let mut sel = PanicSelector::new();
        let s = sel.evaluate(&table, 0, false, false, &mut rng);
        assert_eq!(s, PanicState::Normal);
        assert_eq!(sel.endurance(), 0);
        // Second call rolls again -- clone before, compare after.
        let mut rng_before = rng;
        let _ = sel.evaluate(&table, 0, false, false, &mut rng);
        assert_eq!(sel.endurance(), 0);
        // rng advanced past rng_before: their next draws differ.
        let mut rng_after = rng;
        assert_ne!(
            rng_after.next_f32().to_bits(),
            rng_before.next_f32().to_bits(),
            "second evaluate must advance the generator"
        );
    }

    // A8 -- forced flags do not touch the generator

    #[test]
    fn forced_flags_do_not_advance_rng() {
        let mut rng = Lehmer::new(77);
        let mut sel = PanicSelector::new();
        let txt = "morale\tnormal\tshock\tpanic\tberserk\r\n0\t100\t0\t0\t0\r\n";
        let table = PanicTable::parse(&encode_cp1251(txt)).expect("parse");

        // forced_shock
        let mut rng_before = rng;
        let s = sel.evaluate(&table, 0, true, false, &mut rng);
        assert_eq!(s, PanicState::Shock);
        let mut rng_after = rng;
        assert_eq!(
            rng_after.next_f32().to_bits(),
            rng_before.next_f32().to_bits(),
            "forced_shock must not advance RNG"
        );

        // forced_normal
        let mut rng_before2 = rng;
        let s2 = sel.evaluate(&table, 0, false, true, &mut rng);
        assert_eq!(s2, PanicState::Normal);
        let mut rng_after2 = rng;
        assert_eq!(
            rng_after2.next_f32().to_bits(),
            rng_before2.next_f32().to_bits(),
            "forced_normal must not advance RNG"
        );

        // Both flags: shock wins.
        let s3 = sel.evaluate(&table, 0, true, true, &mut rng);
        assert_eq!(s3, PanicState::Shock);
    }

    // A9 -- overshoot error

    #[test]
    fn row_exceeding_cumulative_ceiling_is_error() {
        let bad = "morale\tnormal\tshock\tpanic\tberserk\r\n0\t60\t60\t0\t0\r\n";
        let result = PanicTable::parse(&encode_cp1251(bad));
        // Названо точно: этот отказ — `CasusImprovisus` оригинала, а не ошибка разбора; так назвав,
        // мы не скрываем восстановленный режим отказа.
        match result {
            Err(PanicError::CumulativeOverflow { record, total }) => {
                assert_eq!(record, 1);
                assert!((total - 1.2).abs() < 1e-6, "total was {total}");
            }
            other => panic!("expected a cumulative overflow, got {other:?}"),
        }
    }

    /// Допуск — `1.0` плюс ОДИН ulp, проверены обе стороны этого шага: правка на простое `1.0` или
    /// `>` на `>=` здесь упадёт.
    #[test]
    fn the_ceiling_is_exactly_one_ulp_above_one() {
        assert_eq!(CUMULATIVE_CEILING.to_bits(), 0x3F80_0001);
        assert_eq!(
            f32::from_bits(CUMULATIVE_CEILING.to_bits() - 1),
            1.0,
            "the tolerance is exactly one representable step above 1.0"
        );
        // Сумма ровно НА допуске принимается, следующий шаг вверх — нет.
        assert!(!overshoots(1.0), "exactly 1.0 must pass");
        assert!(
            !overshoots(CUMULATIVE_CEILING),
            "a total equal to the ceiling must pass"
        );
        assert!(
            overshoots(f32::from_bits(CUMULATIVE_CEILING.to_bits() + 1)),
            "one representable step past the ceiling must not"
        );
    }

    #[test]
    fn row_at_exactly_100_is_ok() {
        let exact = "morale\tnormal\tshock\tpanic\tberserk\r\n0\t100\t0\t0\t0\r\n";
        let result = PanicTable::parse(&encode_cp1251(exact));
        assert!(result.is_ok(), "exactly 100% must be accepted");
    }

    // A11 -- the panic player singleton

    #[test]
    fn a_normal_body_gets_no_behaviour_object_at_all() {
        let mut player = PanicPlayer::new();
        assert!(!player.assign(3, PanicState::Normal), "slot [2] is zero");
        assert_eq!(player.assigned(), Some(3), "the body is still stored");
        assert_eq!(player.behaviour(), None);
        assert!(!PanicPlayer::has_behaviour(PanicState::Normal));
    }

    #[test]
    fn the_other_three_states_each_select_a_behaviour() {
        for state in [PanicState::Shock, PanicState::Panic, PanicState::Berserk] {
            let mut player = PanicPlayer::new();
            assert!(player.assign(1, state), "{state:?} must select a behaviour");
            assert_eq!(player.behaviour(), Some(state));
            assert!(PanicPlayer::has_behaviour(state));
        }
    }

    #[test]
    fn busy_detaches_the_body_the_moment_the_reaction_stops() {
        let mut player = PanicPlayer::new();
        player.assign(7, PanicState::Shock);
        assert!(player.busy(true), "the reaction is still playing");
        assert_eq!(player.assigned(), Some(7));
        assert!(!player.busy(false));
        assert_eq!(player.assigned(), None, "`sub_515A20` + `this[1] = 0`");
        assert_eq!(player.behaviour(), None);
    }

    #[test]
    fn a_normal_body_is_released_on_the_very_next_question() {
        // Ворота, которые порт реально гоняет в каждый мирный ход: назначение ничего не стоит, и
        // `busy` отвечает `0` на следующей строке.
        let mut player = PanicPlayer::new();
        assert!(!player.assign(2, PanicState::Normal));
        assert!(
            !player.busy(true),
            "no behaviour, so nothing can be playing"
        );
        assert_eq!(player.assigned(), None);
    }

    #[test]
    fn busy_on_an_empty_singleton_is_false_and_harmless() {
        let mut player = PanicPlayer::new();
        assert!(!player.busy(true));
        assert_eq!(player.assigned(), None);
    }

    // A10 -- row_for returning None does not touch the generator

    #[test]
    fn none_row_for_does_not_advance_rng() {
        let table = parse_shipped();
        let mut rng = Lehmer::new(55);
        let mut sel = PanicSelector::new();
        // Clone BEFORE evaluate to get the true pre-state.
        let mut rng_before = rng;
        let s = sel.evaluate(&table, -1, false, false, &mut rng);
        assert_eq!(s, PanicState::Normal);
        assert_eq!(sel.endurance(), 0);
        // rng must not have moved: their next draws are identical.
        let mut rng_after = rng;
        assert_eq!(
            rng_after.next_f32().to_bits(),
            rng_before.next_f32().to_bits(),
            "None row_for must not advance RNG"
        );
    }
}
