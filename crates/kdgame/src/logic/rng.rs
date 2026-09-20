//! Генератор случайных чисел движка — ДВА независимых потока Lehmer/Park–Miller в одном объекте,
//! ровно как в `.data` оригинала, плюс отдельный кубик библиотеки MSVC ([`CrtRand`]).
//!
//! * `sub_510BE0()` — ВЕЩЕСТВЕННЫЙ жребий. `state702B4C = sub_510E40(48271, state702B4C)`, затем
//!   `(state702B4C - 1) * dword_702B50`. 19 точек обращения.
//! * `sub_510C20(n)` — ЦЕЛОЧИСЛЕННЫЙ жребий на `0..n`. Кладёт на стек `{0, n - 1, n - 1}` и зовёт
//!   `sub_50B750(диапазон, &dword_702B40)`, который двигает `dword_702B44`. 17 точек обращения.
//!
//! `sub_510E40(a, seed)` — метод Шрейга для `a * seed mod (2^31 - 1)`: разбиение, которое было
//! нужно 32-битной арифметике оригинала и не нужно порту.
//!
//! # Устройство памяти оригинала, прочитанное из `.data` (2026-08-21)
//!
//! По `0x702B40` лежат подряд четыре слова — ДВА объекта-генератора по паре `{модуль, состояние}`:
//!
//! ```text
//! 0x702B40  7F FF FF FF   модуль «шаблонного» объекта
//! 0x702B44  01 00 00 00   состояние ЦЕЛОЧИСЛЕННОГО потока   <- его двигает sub_50B750
//! 0x702B48  00 00 00 00   модуль «живого» объекта
//! 0x702B4C  00 00 00 00   состояние ВЕЩЕСТВЕННОГО потока    <- его двигает sub_510BE0
//! 0x702B50  00 00 00 30   = 2^-31, множитель вещественного жребия (REAL_SCALE)
//! ```
//!
//! # Кто их заводит — РАЗРЕШЕНО, было «не установлено»
//!
//! Обе функции-посевщика лежат в таблице статической инициализации C++ (`.CRT$XC`): `_initterm`
//! импортируется из `MSVCR110.dll` и вызывается из `_cinit` парой
//! `push 0x682098; push 0x681B00; call _initterm` ([ДИЗ] `0x6401D5`). Таблица идёт по возрастанию
//! адресов, и обе наши записи внутри неё:
//!
//! | адрес записи | функция | что делает |
//! |---|---|---|
//! | `0x681D78` | `sub_67B9D0` | `702B48 = 702B40`; **`702B4C = 702B44`**, а `702B44` в этот момент ещё `1` |
//! | `0x681D7C` | `sub_67B9A0` | **`702B44 = time64(NULL) % 0x7FFFFFFF`** |
//!
//! ⇒ **Вещественный поток ВСЕГДА стартует с `1`.** ⇒ **Целочисленный поток сеется ЧАСАМИ и
//! отличается при каждом запуске игры.** Оба живут весь процесс и НЕ сбрасываются при загрузке
//! уровня — своего генератора у уровня нет.
//!
//! ⭐ Отсюда и практический вывод, ради которого это разбиралось: раскладка расстановки у
//! оригинала **не повторяется от запуска к запуску**, потому что клетку выбирает целочисленный
//! жребий. Порт до 2026-08-21 заводил один поток от хеша имени уровня и потому показывал одну и
//! ту же раскладку вечно — в том числе неудачную (оба бронеавтобуса вступительной сцены
//! `h_house` в одном углу зоны `cyberspider`). Разбор — `docs/history/`.
//!
//! # Целочисленный жребий, снятый дизассемблером целиком
//!
//! `sub_510C20(n)` → `sub_50B750({min:0, max:n-1, span:n-1}, gen)`:
//!
//! ```text
//! span == 0            -> вернуть min, НЕ ТРОНУВ состояние      (0x50B760 test esi,esi; jne)
//! span == 0x7FFFFFFD   -> один шаг, вернуть min - 1 + state     (0x50B76E)
//! span <  0x7FFFFFFD   -> если 0x7FFFFFFD / span <= 4: цикл отказов, пока state-1 > span
//!                         иначе: sub_50B8E0                     (0x50B880..0x50B89E)
//! span >  0x7FFFFFFD   -> составной жребий из нескольких шагов  (в порте недостижим)
//! ```
//!
//! `sub_50B8E0({min, max}, gen)` ([ДИЗ] `0x50B8E0`–`0x50B95C`, `0xBC8F` = 48271):
//!
//! ```text
//! n = max - min + 1
//! делитель = 1
//! v = 0x7FFFFFFE
//! если 0x7FFFFFFE % n == 0:  делитель = 0x7FFFFFFE / n
//! иначе если (0x7FFFFFFE / n) / 32 >= n:
//!     повторять { v /= 2; делитель *= 2 } пока (v / n) / 32 >= n
//! state = 48271 * state mod (2^31 - 1)
//! вернуть min + ((state - 1) / делитель) % n
//! ```
//!
//! ⭐ Первая строка — не мелочь: **`n <= 1` не тратит жребий вообще**. Ячейка `(~ …)` с одним
//! вариантом и клетка направления с одной дугой не сдвигают поток, и всё, что тянет числа после
//! них, зависит от этого.
//!
//! # Что осталось неснятым
//!
//! Ветка `span > 0x7FFFFFFD` (`0x50B79F`–`0x50B87F`) прочитана только по псевдокоду и здесь не
//! воспроизводится: чтобы в неё попасть, вызывающему нужно `n >= 0x7FFFFFFE`, а самый большой
//! `n` в порте — число клеток зоны (тысячи). [`Lehmer::next_below`] честно уходит на цикл отказов
//! и помечает это в доке, а не делает вид, что ветки нет.
use std::num::NonZeroU32;

/// `2^31 - 1`, the modulus of the Park–Miller "minimal standard" generator: prime, so every nonzero
/// residue class mod `MODULUS` cycles without ever landing back on `0`.
const MODULUS: u32 = 0x7FFF_FFFF;
/// The multiplier `sub_510E40` uses (Park–Miller–Carta's revised "minimal standard II" constant,
/// not the older `16807` — measured directly from the disassembly, see the module doc).
const MULTIPLIER: u64 = 48_271;
/// `dword_702B50`, the scale `sub_510BE0` multiplies `(state - 1)` by: bit pattern `0x30000000` in
/// the shipped `.data`, i.e. exactly `2^-31`. Read from the PE, not from Hex-Rays.
///
/// Note this is NOT `1 / (MODULUS - 1)`, the mathematically exact map onto `[0, 1)`: the original
/// divides by `2^31` while its state only reaches `2^31 - 2`, and single precision then rounds the
/// top of that range up, so the draw is closed at one (see [`Lehmer::next_f32`]). This port uses the
/// original's constant, so its draws are the original's draws and not a tidier rescaling of them.
pub const REAL_SCALE: f32 = f32::from_bits(0x3000_0000);

/// Состояние вещественного потока при старте процесса — `dword_702B4C` после `sub_67B9D0`,
/// который копирует в него `dword_702B44`, а там в `.data` лежит `1`. См. модульный док.
pub const REAL_START_STATE: u32 = 1;

/// Переменная окружения, подменяющая посев часами известным числом — отладочный шов ПОРТА.
/// Тот же смысл у флага запуска `-rngseed N`. См. [`Lehmer::at_wall_clock`].
pub const SEED_ENV: &str = "KDR_RNG_SEED";

/// «Ничего не закреплено» — часы. Диапазон `u32` целиком занят настоящими зёрнами, поэтому сторож
/// живёт в `u64`.
const NO_PINNED_SEED: u64 = u64::MAX;

/// ⭐ **Зерно ПО УМОЛЧАНИЮ, и умолчание тут — закреплённое, а не часы.**
///
/// Часы читает только настоящая игра, и она об этом просит явно: [`crate::shell::app::run`] зовёт
/// `pin_seed(None)`, если флага `-rngseed` не было. Всё остальное — проверки, примеры, зонды —
/// получает ОДНУ И ТУ ЖЕ раскладку, не прося ни о чём.
///
/// ⛔ Умолчание перевёрнуто 2026-08-21 и это исправление дефекта, а не удобство. Пока умолчанием
/// были часы, каждая проверка, грузящая уровень без `pin_seed`, стала лотереей: 29 файлов проверок
/// зовут `GameScene::load` и ни один из них зерна не закреплял. Поймано на
/// `logic_hold::a_rifle_body_plays_the_rifle_column_clip_not_the_freehands_one` — падает примерно
/// раз на десяток прогонов, потому что оружие тел разыгрывается ячейкой `(~ …)`. Зелёное дерево,
/// зависящее от секунды запуска, гейтом не является.
pub const DEFAULT_PINNED_SEED: u32 = 1;

thread_local! {
    /// Закреплённое зерно: [`DEFAULT_PINNED_SEED`], флаг `-rngseed N` или снятое закрепление.
    ///
    /// ⚠️ Именно ПОТОКОВОЕ, а не глобальное на процесс, и это осознанно: у игры поток один
    /// (уровень грузится там же, где крутится окно), а проверки идут ПАРАЛЛЕЛЬНО, и глобальное
    /// закрепление одной проверки меняло бы расстановку под соседней.
    static PINNED_SEED: std::cell::Cell<u64> =
        const { std::cell::Cell::new(DEFAULT_PINNED_SEED as u64) };
}

/// Закрепить зерно для текущего потока — `-rngseed N` при старте и проверки, которым нужна
/// СВОЯ повторяемая раскладка.
///
/// `None` снимает закрепление и отдаёт поток ЧАСАМ. Это то, что делает настоящая игра, и больше
/// никто: см. [`DEFAULT_PINNED_SEED`].
pub fn pin_seed(seed: Option<u32>) {
    PINNED_SEED.with(|cell| cell.set(seed.map_or(NO_PINNED_SEED, u64::from)));
}

/// Что вернёт [`Lehmer::at_wall_clock`] вместо часов, если зерно закреплено.
#[must_use]
pub fn pinned_seed() -> Option<u32> {
    PINNED_SEED.with(|cell| match cell.get() {
        NO_PINNED_SEED => None,
        value => u32::try_from(value).ok(),
    })
}

/// `0x7FFFFFFE` — размер домена одного шага, сдвинутого к нулю (`state - 1` пробегает
/// `0..=0x7FFFFFFD`). Иммедиат `mov esi, 0x7ffffffe` в `sub_50B8E0` (`0x50B8F1`).
const DOMAIN: u32 = 0x7FFF_FFFE;

/// `0x7FFFFFFD` — граница, по которой `sub_50B750` разводит свои ветки
/// ([ДИЗ] `0x50B76E cmp esi, 0x7ffffffd`, `0x50B880 mov eax, 0x7ffffffd`).
const SPAN_LIMIT: u32 = 0x7FFF_FFFD;

/// Оба генератора движка в одном значении — пара `{0x702B44, 0x702B4C}` из `.data` оригинала.
/// Потоки НЕЗАВИСИМЫ: [`Self::next_below`] двигает только целочисленный, [`Self::next_f32`] —
/// только вещественный. Модульный док разбирает, откуда это снято.
///
/// ⛔ Имя `Lehmer` оставлено прежним, чтобы не переименовывать три десятка сигнатур, но это уже
/// не «один поток»: до 2026-08-21 тип держал одно состояние на оба жребия, и это было выдумкой
/// порта.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lehmer {
    /// ≙ `dword_702B44`. Всегда в `1..=MODULUS - 1`.
    integer_state: u32,
    /// ≙ `dword_702B4C`. Всегда в `1..=MODULUS - 1`.
    real_state: u32,
}

impl Lehmer {
    /// Генератор в позе, в которой оригинал выходит из статической инициализации: целочисленный
    /// поток от `seed`, вещественный — от [`REAL_START_STATE`].
    ///
    /// `0` (поглощающая точка рекуррентности: `48271 * 0 mod MODULUS` навсегда `0`) и сам
    /// `MODULUS` (рекуррентность его не выдаёт, но передать никто не мешает) приводятся к `1`;
    /// любое другое `u32`, в том числе `>= MODULUS`, складывается в диапазон через `% MODULUS`.
    #[must_use]
    pub fn new(seed: u32) -> Self {
        Lehmer {
            integer_state: Self::normalize(seed),
            real_state: REAL_START_STATE,
        }
    }

    /// ⭐ Поза, в которой генератор оказывается у ИГРОКА: целочисленный поток посеян часами
    /// (`sub_67B9A0`: `time64(NULL) % 0x7FFFFFFF`), вещественный — единицей.
    ///
    /// Ровно поэтому расстановка у оригинала не повторяется от запуска к запуску. Отладочный флаг
    /// `-rngseed N` подставляет сюда своё число, чтобы запуск можно было повторить.
    #[must_use]
    pub fn at_process_start(clock_seconds: i64) -> Self {
        // Знак сохраняется так же, как у `idiv`: до 1970 года часы не заходят, но остаток от
        // отрицательного числа в Rust отрицателен, и приведение к `u32` дало бы мусор.
        let seconds = clock_seconds.unsigned_abs();
        let seed = (seconds % u64::from(MODULUS)) as u32;
        Self::new(seed)
    }

    /// [`Self::at_process_start`] от системных часов — то, что делает `sub_67B9A0` вызовом
    /// `time64(NULL)`. Отдельная функция, потому что часы читать умеет только она: всё остальное
    /// в этом модуле — чистая арифметика.
    ///
    /// ⚠️ **Отладочный шов ПОРТА, у оригинала его нет:** переменная окружения [`SEED_ENV`] (и
    /// равный ей флаг запуска `-rngseed N`) подменяет часы своим числом. Он нужен ровно затем,
    /// зачем раньше существовало зерно из имени уровня: чтобы запуск можно было повторить —
    /// снимок, проверка, разбор жалобы. Без него игра каждый раз другая, как оригинал.
    #[must_use]
    pub fn at_wall_clock() -> Self {
        if let Some(pinned) = pinned_seed().or_else(|| {
            std::env::var(SEED_ENV)
                .ok()
                .and_then(|value| value.trim().parse::<u32>().ok())
        }) {
            return Self::new(pinned);
        }
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        Self::at_process_start(i64::try_from(seconds).unwrap_or(i64::MAX))
    }

    /// Оба состояния явно — для проверок, которым нужен известный поток, и только для них.
    #[must_use]
    pub fn with_states(integer_state: u32, real_state: u32) -> Self {
        Lehmer {
            integer_state: Self::normalize(integer_state),
            real_state: Self::normalize(real_state),
        }
    }

    fn normalize(value: u32) -> u32 {
        let folded = value % MODULUS;
        if folded == 0 {
            1
        } else {
            folded
        }
    }

    /// ⭐ KDR-147 P9 волна 2: оба состояния разом — то, что уходит в кусок `rng` сейва
    /// ([`crate::logic::saves::SaveRng`]; отступление R-1 проекта
    /// `docs/superpowers/specs/2026-09-20-saves-design.md`: оригинал генератор НЕ пишет,
    /// порт пишет — иначе «сравнить следующий ход через новый процесс» невыполнимо).
    /// Пара с [`Self::with_states`].
    #[must_use]
    pub const fn states(&self) -> (u32, u32) {
        (self.integer_state, self.real_state)
    }

    /// `sub_510E40(48271, state)` — один шаг рекуррентности над переданным состоянием.
    fn step(state: &mut u32) -> u32 {
        // `state` и `MULTIPLIER` умещаются в `u64`, так что произведение не переполняется и
        // разбиение Шрейга, нужное 32-битной арифметике оригинала, здесь не требуется.
        let next = (u64::from(*state) * MULTIPLIER) % u64::from(MODULUS);
        // `next` был бы `0` только при `state == 0`, что исключают `normalize` и каждый прошлый
        // шаг; запасной путь держит инвариант на случай будущей правки.
        *state = NonZeroU32::new(next as u32).map_or(1, NonZeroU32::get);
        *state
    }

    /// Один вещественный жребий — `sub_510BE0`: шаг ВЕЩЕСТВЕННОГО потока, затем
    /// `(state - 1) * `[`REAL_SCALE`].
    ///
    /// Диапазон `[0.0, 1.0]`, ЗАКРЫТЫЙ сверху, и это поведение оригинала, а не промах округления:
    /// `sub_510BE0` — это `cvtdq2ps` (одно округление `state - 1` в одинарную точность) и `mulss`
    /// на степень двойки (точная), так что 62 самых больших состояния дают ровно `1.0f`.
    #[must_use]
    pub fn next_f32(&mut self) -> f32 {
        let state = Self::step(&mut self.real_state);
        // `state` в `1..=MODULUS - 1`, значит `state - 1` в `0..=MODULUS - 2`; считается в `f64`,
        // потому что `MODULUS` не влезает в 24-битную мантиссу `f32` и прямое приведение
        // округлило бы вход до умножения.
        (f64::from(state - 1) * f64::from(REAL_SCALE)) as f32
    }

    /// Один целочисленный жребий на `0..n` — `sub_510C20(n)` → `sub_50B750` → `sub_50B8E0`,
    /// воспроизведённые шаг в шаг. Двигает ЦЕЛОЧИСЛЕННЫЙ поток. Разбор веток — в модульном доке.
    ///
    /// ⭐ **`n <= 1` не тратит жребий**: `sub_50B750` при `span == 0` возвращает `min` до первого
    /// обращения к генератору ([ДИЗ] `0x50B760`). От этого зависит всё, что тянет числа следом.
    ///
    /// `n == 0` — ошибка вызывающего (возвращать нечего); обрабатывается так же, как `n == 1`,
    /// а не паникой: в этом пакете пустой диапазон не встречается (`ItemCell::Choice` без
    /// вариантов не бывает, список дуг направления к этому месту непуст).
    #[must_use]
    pub fn next_below(&mut self, n: u32) -> u32 {
        let span = n.saturating_sub(1);
        if span == 0 {
            return 0;
        }
        if span == SPAN_LIMIT {
            // `0x50B776`: ровно один шаг, ответ `min - 1 + state`, а `min` здесь `0`.
            return Self::step(&mut self.integer_state) - 1;
        }
        if span > SPAN_LIMIT {
            // Составная ветка `0x50B79F` прочитана только по псевдокоду и в порте недостижима
            // (нужно `n >= 0x7FFFFFFE`). Уходим на цикл отказов ниже и говорим об этом вслух,
            // вместо того чтобы делать вид, что ветки нет.
            return Self::rejection_draw(&mut self.integer_state, span);
        }
        if SPAN_LIMIT / span <= 4 {
            // `0x50B8AB`: тянуть, пока `state - 1` не уложится в `span`.
            return Self::rejection_draw(&mut self.integer_state, span);
        }
        Self::divisor_draw(&mut self.integer_state, span)
    }

    /// `0x50B8AB`–`0x50B8C8`: шагать, пока `state - 1 <= span`, и вернуть `state - 1`.
    fn rejection_draw(state: &mut u32, span: u32) -> u32 {
        loop {
            let value = Self::step(state) - 1;
            if value <= span {
                return value;
            }
        }
    }

    /// `sub_50B8E0` целиком. `span` = `n - 1`, `min` у всех вызывающих порта равен нулю.
    fn divisor_draw(state: &mut u32, span: u32) -> u32 {
        let n = span + 1;
        let mut divisor: u32 = 1;
        // `is_multiple_of`, а не `% n == 0`: у оригинала здесь `idiv` и проверка остатка в `edx`
        // (`0x50B901 test edx,edx`), смысл тот же, а `clippy` требует именно эту запись.
        if DOMAIN.is_multiple_of(n) {
            divisor = DOMAIN / n;
        } else if (DOMAIN / n) / 32 >= n {
            let mut window = DOMAIN;
            loop {
                window /= 2;
                divisor *= 2;
                if (window / n) / 32 < n {
                    break;
                }
            }
        }
        let value = Self::step(state) - 1;
        (value / divisor) % n
    }
}

/// ⭐ **Кубик реплик отряда — НЕ [`Lehmer`], а `rand()` из библиотеки MSVC.**
///
/// [ДИЗ] `sub_445AD0` (`0x445AD0`), решение «звучать или молчать»:
///
/// ```text
/// 0x445ADC  call 0x4FAB30                 ; r = случайное в [0,1]
/// 0x445AE4  movss xmm0, [edi + 8]         ; шанс = процент * 0.01
/// 0x445AE9  comiss xmm0, [ebp - 4]
/// 0x445AED  jbe  0x445B38                 ; шанс <= r -> МОЛЧАТЬ (сравнение строгое)
/// 0x445B06  call [0x681248]               ; rand()
/// 0x445B0E  div  esi                      ; индекс = rand() % количество имён
/// ```
///
/// `0x681248` — импорт `rand` из `msvcrt`, а `sub_4FAB30` — `rand() * (1/32767)`. Генератор
/// MSVC — линейный конгруэнтный: `seed = seed*214013 + 2531011`, ответ — `(seed >> 16) & 0x7FFF`.
/// Разбор — `docs/audit/recon-recruit-phrases.md` §3.2.
///
/// ⛔ Заведён отдельным типом, а не «ещё одним `Lehmer`», ровно потому, что это ДРУГОЙ генератор:
/// подмена его на `Lehmer` дала бы правдоподобную, но чужую последовательность голосов, и ни один
/// голден с оригиналом не сошёлся бы. Это же и причина держать его отдельным потоком от кубика
/// сцены — см. `crate::logic::sound`'s `SOUND_SEED`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrtRand {
    seed: u32,
}

/// `RAND_MAX` библиотеки MSVC.
pub const CRT_RAND_MAX: u32 = 0x7FFF;

/// Зерно, с которого стартует `rand()` у любой программы MSVC, не звавшей `srand`. Импорта `srand`
/// в образе НЕТ вовсе, значит оригинал играет именно с этого числа и его поток детерминирован.
pub const CRT_RAND_START_SEED: u32 = 1;

thread_local! {
    /// ⭐ **ОДИН `rand()` на весь запуск** — ровно как единственное глобальное состояние библиотеки
    /// MSVC. До 2026-08-21 порт держал вместо него три отдельных потока (болтовня, звук, экран
    /// загрузки), и это была выдумка: у движка все они тянут числа из одного и того же `rand()`,
    /// поэтому реплика прохожего действительно сдвигает картинку следующего экрана загрузки.
    ///
    /// ⚠️ Потоковое, а не глобальное на процесс, по той же причине, что и [`PINNED_SEED`]: у игры
    /// поток один, а проверки идут параллельно, и общее состояние путало бы их между собой. Каждый
    /// поток стартует с [`CRT_RAND_START_SEED`], то есть с позы оригинала.
    static CRT_STATE: std::cell::Cell<u32> = const { std::cell::Cell::new(CRT_RAND_START_SEED) };
}

/// `rand()` — общий кубик библиотеки. Каждый вызов ДВИГАЕТ состояние.
#[must_use]
pub fn crt_rand() -> u32 {
    CRT_STATE.with(|cell| {
        let mut rng = CrtRand::new(cell.get());
        let value = rng.next_rand();
        cell.set(rng.seed);
        value
    })
}

/// `rand() % n` — то, чем движок выбирает вариант из списка (`sub_5CF490`, `sub_474D10`,
/// `sub_445AD0`).
///
/// ⛔ **Жребий тратится ВСЕГДА, даже при `n == 1`**, и это не мелочь: у `Lehmer` ветка на один
/// вариант поток не двигает ([`Lehmer::next_below`]), а `rand()` двигает, потому что деление стоит
/// ПОСЛЕ вызова. Порт до 2026-08-21 пропускал вызов при одном варианте и тем сдвигал всё, что
/// тянуло числа следом. `n == 0` — ошибка вызывающего: вернуть нечего, но жребий уже потрачен, как
/// и у оригинала.
#[must_use]
pub fn crt_rand_below(n: u32) -> u32 {
    let value = crt_rand();
    if n == 0 {
        0
    } else {
        value % n
    }
}

/// `sub_4FAB30` — `rand() * (1/32767)`, доля в `[0, 1]` включительно, из ОБЩЕГО состояния.
#[must_use]
pub fn crt_rand_unit() -> f32 {
    CRT_STATE.with(|cell| {
        let mut rng = CrtRand::new(cell.get());
        let value = rng.next_unit();
        cell.set(rng.seed);
        value
    })
}

/// `srand(seed)` — **отладочный шов ПОРТА**: в образе оригинала импорта `srand` нет, движок никогда
/// не пересевает этот поток. Нужен проверкам, которым нужна известная последовательность, и
/// перезапуску потока в начале теста.
pub fn crt_srand(seed: u32) {
    CRT_STATE.with(|cell| cell.set(seed));
}

impl CrtRand {
    #[must_use]
    pub fn new(seed: u32) -> Self {
        CrtRand { seed }
    }

    /// `rand()` — `0..=32767`. ⚠️ Имя не `next`: у `clippy` оно зарезервировано за итератором.
    pub fn next_rand(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.seed >> 16) & CRT_RAND_MAX
    }

    /// `sub_4FAB30` — `rand() * (1/32767)`. ⚠️ Делитель `32767`, а не `32768`: край домена даёт
    /// ровно `1.0`, и потому сравнение в `sub_445AD0` строгое.
    pub fn next_unit(&mut self) -> f32 {
        self.next_rand() as f32 * (1.0 / CRT_RAND_MAX as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Три первых числа генератора MSVC от нулевого зерна — известная эталонная тройка
    /// (`38 7719 21238`), она же получается из `seed*214013+2531011` вручную.
    #[test]
    fn the_crt_generator_matches_the_msvc_sequence() {
        let mut rng = CrtRand::new(0);
        assert_eq!(
            (0..3).map(|_| rng.next_rand()).collect::<Vec<_>>(),
            vec![38, 7719, 21238]
        );
        let mut unit = CrtRand::new(0);
        // `38/32767` -- и это НЕ `38/32768`.
        assert!((unit.next_unit() - 38.0 / 32767.0).abs() < f32::EPSILON);
    }

    /// ⭐ Общий `rand()` — ОДИН поток на всё: болтовню, звук и картинку экрана загрузки. Проверка
    /// ровно того, что раньше было неверно: три подряд взятых числа не повторяются, потому что
    /// состояние общее, а не по копии на каждого потребителя.
    #[test]
    fn the_shared_crt_stream_is_one_stream_for_everybody() {
        crt_srand(CRT_RAND_START_SEED);
        let shared: Vec<u32> = (0..3).map(|_| crt_rand()).collect();
        let mut private = CrtRand::new(CRT_RAND_START_SEED);
        let expected: Vec<u32> = (0..3).map(|_| private.next_rand()).collect();
        assert_eq!(
            shared, expected,
            "общий поток идёт тем же ходом, что rand()"
        );
        // Классическая тройка MSVC от незасеянного `rand()` — та, что печатает любая программа на
        // Visual C++, не звавшая `srand`. Считана вне этого кода, а не записана с него.
        assert_eq!(shared, vec![41, 18467, 6334], "это последовательность MSVC");
    }

    /// ⛔ `rand() % 1` ТРАТИТ жребий: деление стоит после вызова (`sub_5CF490`:
    /// `v10 = rand() % v9`). У `Lehmer` ветка на один вариант поток не двигает, и подмена одного
    /// другим сдвигала всё, что читало числа следом.
    #[test]
    fn a_single_choice_still_burns_a_crt_draw() {
        crt_srand(CRT_RAND_START_SEED);
        for _ in 0..4 {
            assert_eq!(crt_rand_below(1), 0);
        }
        let after_ones = crt_rand();
        crt_srand(CRT_RAND_START_SEED);
        for _ in 0..4 {
            let _ = crt_rand();
        }
        assert_eq!(
            after_ones,
            crt_rand(),
            "четыре холостых броска всё же сделаны"
        );
    }

    /// Одна и та же последовательность ЦЕЛОЧИСЛЕННОГО потока — проверять надо именно его:
    /// `Lehmer::new` сеет им, а вещественный поток у любого зерна одинаков (всегда `1`).
    fn integer_run(mut rng: Lehmer) -> Vec<u32> {
        (0..8).map(|_| rng.next_below(1000)).collect()
    }

    #[test]
    fn seed_zero_is_normalized_to_one() {
        assert_eq!(
            integer_run(Lehmer::new(0)),
            integer_run(Lehmer::new(1)),
            "зерно 0 должно вести себя как зерно 1"
        );
    }

    #[test]
    fn seed_at_the_modulus_is_normalized() {
        // MODULUS % MODULUS == 0, то есть та же ветка «привести к 1», что и явный ноль, а не
        // недостижимый вычет MODULUS.
        assert_eq!(
            integer_run(Lehmer::new(MODULUS)),
            integer_run(Lehmer::new(1))
        );
    }

    #[test]
    fn a_seed_past_the_modulus_is_folded_into_range() {
        assert_eq!(
            integer_run(Lehmer::new(MODULUS + 5)),
            integer_run(Lehmer::new(5))
        );
    }

    /// ⭐ Два потока НЕЗАВИСИМЫ: зерно двигает только целочисленный, вещественный у всех один и
    /// тот же. Это прямое следствие порядка в таблице статической инициализации
    /// (`sub_67B9D0` кладёт в вещественный `1` ДО того, как `sub_67B9A0` посеет целочисленный
    /// часами) — модульный док.
    #[test]
    fn the_seed_moves_only_the_integer_stream() {
        let mut a = Lehmer::new(1);
        let mut b = Lehmer::new(123_456);
        assert_eq!(
            (0..8).map(|_| a.next_f32()).collect::<Vec<_>>(),
            (0..8).map(|_| b.next_f32()).collect::<Vec<_>>(),
            "вещественный поток стартует с 1 при любом зерне"
        );
        assert_ne!(
            integer_run(Lehmer::new(1)),
            integer_run(Lehmer::new(123_456))
        );
    }

    /// Целочисленный жребий не должен трогать вещественное состояние, и наоборот — иначе один
    /// поток «съедал» бы числа другого, а в оригинале это два разных слова памяти.
    #[test]
    fn one_stream_never_consumes_the_other() {
        let mut mixed = Lehmer::new(2024);
        let mut only_real = Lehmer::new(2024);
        // Перемежаем целочисленные жребии с вещественными...
        let mixed_reals: Vec<f32> = (0..6)
            .map(|_| {
                let _ = mixed.next_below(13);
                mixed.next_f32()
            })
            .collect();
        // ...и сравниваем с чистым вещественным прогоном.
        let plain_reals: Vec<f32> = (0..6).map(|_| only_real.next_f32()).collect();
        assert_eq!(mixed_reals, plain_reals);
    }

    /// ⭐ Снятое закрепление действительно уходит к ЧАСАМ, а умолчание — нет. Проверка держит обе
    /// половины перевёрнутого умолчания: без просьбы поток повторяем, по просьбе `pin_seed(None)`
    /// (её делает только `shell::app::run`) — читает часы.
    #[test]
    fn the_default_is_pinned_and_only_an_explicit_unpin_reaches_the_clock() {
        assert_eq!(
            pinned_seed(),
            Some(DEFAULT_PINNED_SEED),
            "по умолчанию зерно закреплено -- иначе каждая проверка становится лотереей"
        );
        assert_eq!(
            integer_run(Lehmer::at_wall_clock()),
            integer_run(Lehmer::new(DEFAULT_PINNED_SEED))
        );
        pin_seed(None);
        assert_eq!(pinned_seed(), None);
        pin_seed(Some(DEFAULT_PINNED_SEED));
    }

    /// Часы задают только целочисленный поток. Разные секунды — разная раскладка расстановки,
    /// ровно как у оригинала (`sub_67B9A0`).
    #[test]
    fn the_process_start_pose_seeds_the_integer_stream_from_the_clock() {
        let early = Lehmer::at_process_start(1_000_000_000);
        let late = Lehmer::at_process_start(1_000_000_001);
        assert_ne!(integer_run(early), integer_run(late));
        let mut real = Lehmer::at_process_start(1_000_000_000);
        let mut reference = Lehmer::new(REAL_START_STATE);
        assert_eq!(
            real.next_f32(),
            reference.next_f32(),
            "вещественный поток стартует с 1 и при посеве часами"
        );
    }

    /// The well-known "minimal standard II" reference vector for multiplier `48271`, modulus
    /// `2^31 - 1`: seed `1`, iterated 10000 times, lands on `399268537` (L'Ecuyer's published test
    /// vector for this exact generator, reproduced independently in Python before writing this
    /// test). This is NOT extracted from `kdgame.exe` — the seeding source is unread (module doc) —
    /// it only proves this module's multiplier/modulus are the textbook Park–Miller–Carta pair
    /// rather than, say, the older `16807` "minimal standard I" multiplier, which produces a
    /// different sequence from the same seed.
    #[test]
    fn ten_thousandth_draw_from_seed_one_matches_the_published_minstd2_vector() {
        let mut state = 1u32;
        let mut last = 0u32;
        for _ in 0..10_000 {
            last = Lehmer::step(&mut state);
        }
        assert_eq!(last, 399_268_537);
    }

    /// [`REAL_SCALE`] is the shipped `.data` word `dword_702B50`, whose bit pattern `0x30000000` is
    /// `2^-31` exactly -- checked against the NUMBER rather than restating the bits it is built
    /// from, and against `1 / (MODULUS - 1)`, the tidier constant this replaced.
    #[test]
    fn the_real_scale_is_the_dword_in_the_binary() {
        assert_eq!(f64::from(REAL_SCALE), 1.0 / 2_147_483_648.0);
        assert_eq!(REAL_SCALE, 2.0f32.powi(-31));
        assert_ne!(f64::from(REAL_SCALE), 1.0 / f64::from(MODULUS - 1));
    }

    /// The draw is CLOSED at the top: the largest states round to exactly `1.0`. See
    /// [`Lehmer::next_f32`]'s own doc -- this is the original's arithmetic, not a rounding accident
    /// of the port, and a consumer that assumes `[0, 1)` is assuming something false.
    #[test]
    fn the_top_of_the_range_is_exactly_one_and_is_reachable() {
        let scaled = |value: u32| (f64::from(value) * f64::from(REAL_SCALE)) as f32;
        // `MODULUS - 1` is the largest state, so `MODULUS - 2` is the largest `state - 1`.
        assert_eq!(scaled(MODULUS - 2), 1.0);
        // `2^31 - 64` is where single precision starts rounding up: half an ulp below one is
        // `2^-25`, and `2^-25 * 2^31` is 64.
        let first_one = 2_147_483_584;
        assert_eq!(scaled(first_one), 1.0);
        assert!(scaled(first_one - 1) < 1.0);
        // The size of that band, which the module doc quotes.
        assert_eq!((MODULUS - 2) - first_one + 1, 62);
    }

    /// One concrete draw, worked out from the recurrence rather than recorded from this code: from
    /// seed `1` the state advances to `48271 * 1 mod (2^31 - 1)` = `48271`, and `sub_510BE0`
    /// subtracts ONE before scaling. Pins the `- 1` -- mutation testing found nothing else did, and
    /// `+ 1` or a dropped subtraction shifts every draw in the game by one step of the scale.
    #[test]
    fn the_first_draw_from_seed_one_is_the_state_minus_one_scaled() {
        let mut rng = Lehmer::new(1);
        assert_eq!(rng.next_f32(), 48_270.0 * REAL_SCALE);
        // The neighbours a mutated subtraction would produce, spelled out so the failure message
        // says which way it went.
        assert_ne!(48_270.0 * REAL_SCALE, 48_272.0 * REAL_SCALE);
        assert_ne!(48_270.0 * REAL_SCALE, 48_271.0 * REAL_SCALE);
    }

    /// The other end of the same `- 1`: a state of `1` draws exactly zero. Reached from the seed
    /// `48271^-1 mod (2^31 - 1)`, computed outside this code.
    #[test]
    fn the_state_that_lands_on_one_draws_exactly_zero() {
        // Через `with_states`, а не через `new`: вещественным потоком `new` не управляет.
        let mut rng = Lehmer::with_states(1, 1_899_818_559);
        assert_eq!(rng.next_f32(), 0.0);
    }

    #[test]
    fn next_f32_stays_in_zero_one() {
        let mut rng = Lehmer::new(12345);
        for _ in 0..2000 {
            let value = rng.next_f32();
            assert!((0.0..=1.0).contains(&value), "{value} out of range");
        }
    }

    #[test]
    fn next_below_stays_in_range_and_visits_every_value_over_many_draws() {
        let mut rng = Lehmer::new(777);
        let mut seen = [false; 5];
        for _ in 0..5000 {
            let value = rng.next_below(5);
            assert!(value < 5);
            seen[value as usize] = true;
        }
        assert!(
            seen.iter().all(|&hit| hit),
            "every value in 0..5 must appear"
        );
    }

    /// Четыре конкретных целочисленных жребия, посчитанных по формуле `sub_50B8E0` ВНЕ этого кода:
    /// состояния от зерна `1` — `48271`, `182605794`, `1291394886`, `1914720637`; при `n = 7`
    /// делитель равен `0x7FFFFFFE / 7 = 306783378` (остаток нулевой), и ответ —
    /// `((состояние - 1) / делитель) % 7`.
    ///
    /// ⛔ До 2026-08-21 здесь стояло `vec![5, 6, 4, 3]` — ответ выдуманного порт-алгоритма
    /// «`(состояние - 1) % n` с отбраковкой». У движка деление на делитель СТОИТ ПЕРЕД остатком,
    /// и это меняет каждое число.
    #[test]
    fn the_first_integer_draws_from_seed_one_follow_the_engine_formula() {
        let mut rng = Lehmer::new(1);
        let drawn: Vec<u32> = (0..4).map(|_| rng.next_below(7)).collect();
        assert_eq!(drawn, vec![0, 0, 4, 6]);
    }

    /// Делитель считается ровно так, как его считает `sub_50B8E0`: нацело — частное, иначе —
    /// удвоение, пока `(окно / n) / 32 >= n`. Два случая из шипнутых данных: зона `cyberspider`
    /// на `h_house` (22 клетки, `0x7FFFFFFE` делится на 22 нацело) и выбор из пяти вариантов
    /// (`0x7FFFFFFE % 5 == 1`, значит работает ветка с удвоением).
    #[test]
    fn the_divisor_matches_the_engine_for_both_branches() {
        let mut state = 12345u32;
        let expect = |n: u32, divisor: u32, state: &mut u32| {
            let mut probe = *state;
            let value = Lehmer::step(&mut probe) - 1;
            let wanted = (value / divisor) % n;
            assert_eq!(Lehmer::divisor_draw(state, n - 1), wanted);
        };
        // 0x7FFFFFFE / 22 -- деление нацело.
        expect(22, 97_612_893, &mut state);
        // 0x7FFFFFFE % 5 == 1 -> ветка с удвоением, делитель 2^22.
        expect(5, 4_194_304, &mut state);
    }

    /// ⭐ `n <= 1` не тратит жребий: `sub_50B750` при `span == 0` возвращает `min` до первого
    /// обращения к генератору. Раньше порт всё равно делал шаг, и всё, что тянуло числа следом,
    /// сдвигалось.
    #[test]
    fn next_below_one_returns_zero_without_touching_the_stream() {
        let mut rng = Lehmer::new(42);
        let before = rng;
        for _ in 0..64 {
            assert_eq!(rng.next_below(1), 0);
        }
        assert_eq!(rng, before, "жребий на один вариант не двигает состояние");
    }

    #[test]
    fn next_below_zero_is_a_defensive_zero_not_a_panic() {
        let mut rng = Lehmer::new(42);
        assert_eq!(rng.next_below(0), 0);
    }

    #[test]
    fn same_seed_reproduces_the_same_sequence() {
        let mut a = Lehmer::new(2024);
        let mut b = Lehmer::new(2024);
        let sequence_a: Vec<f32> = (0..50).map(|_| a.next_f32()).collect();
        let sequence_b: Vec<f32> = (0..50).map(|_| b.next_f32()).collect();
        assert_eq!(sequence_a, sequence_b);
    }
}
