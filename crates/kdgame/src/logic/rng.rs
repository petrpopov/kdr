//! Генератор случайных чисел движка — ДВА независимых потока Lehmer/Park–Miller в одном объекте,
//! как в `.data` оригинала, плюс отдельный кубик библиотеки MSVC ([`CrtRand`]).
//!
//! * `sub_510BE0()` — ВЕЩЕСТВЕННЫЙ жребий. `state702B4C = sub_510E40(48271, state702B4C)`, затем
//!   `(state702B4C - 1) * dword_702B50`. 19 точек обращения.
//! * `sub_510C20(n)` — ЦЕЛОЧИСЛЕННЫЙ жребий на `0..n`: кладёт на стек `{0, n - 1, n - 1}` и зовёт
//!   `sub_50B750(диапазон, &dword_702B40)`, двигающий `dword_702B44`. 17 точек обращения.
//!
//! `sub_510E40(a, seed)` — метод Шрейга для `a * seed mod (2^31 - 1)`: разбиение, нужное 32-битной
//! арифметике оригинала и не нужное порту.
//!
//! # Устройство памяти оригинала, прочитанное из `.data`
//!
//! По `0x702B40` подряд четыре слова — ДВА объекта-генератора по паре `{модуль, состояние}`:
//!
//! ```text
//! 0x702B40  7F FF FF FF   модуль «шаблонного» объекта
//! 0x702B44  01 00 00 00   состояние ЦЕЛОЧИСЛЕННОГО потока   <- его двигает sub_50B750
//! 0x702B48  00 00 00 00   модуль «живого» объекта
//! 0x702B4C  00 00 00 00   состояние ВЕЩЕСТВЕННОГО потока    <- его двигает sub_510BE0
//! 0x702B50  00 00 00 30   = 2^-31, множитель вещественного жребия (REAL_SCALE)
//! ```
//!
//! # Кто их заводит
//!
//! Обе функции-посевщика — в таблице статической инициализации C++ (`.CRT$XC`): `_initterm` из
//! `MSVCR110.dll` вызывается из `_cinit` парой `push 0x682098; push 0x681B00; call _initterm`
//! ({ДИЗ} `0x6401D5`). Таблица идёт по возрастанию адресов:
//!
//! | адрес записи | функция | что делает |
//! |---|---|---|
//! | `0x681D78` | `sub_67B9D0` | `702B48 = 702B40`; **`702B4C = 702B44`**, а `702B44` в этот момент ещё `1` |
//! | `0x681D7C` | `sub_67B9A0` | **`702B44 = time64(NULL) % 0x7FFFFFFF`** |
//!
//! ⇒ **Вещественный поток ВСЕГДА стартует с `1`.** ⇒ **Целочисленный поток сеется ЧАСАМИ и
//! отличается при каждом запуске.** Оба живут весь процесс и НЕ сбрасываются при загрузке уровня.
//! Практический вывод: раскладка расстановки у оригинала **не повторяется от запуска к запуску**
//! (клетку выбирает целочисленный жребий); порт с одним потоком от хеша имени уровня показывал одну
//! раскладку вечно, в том числе неудачную (оба бронеавтобуса вступительной сцены `h_house` в одном
//! углу зоны `cyberspider`).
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
//! `sub_50B8E0({min, max}, gen)` ({ДИЗ} `0x50B8E0`–`0x50B95C`, `0xBC8F` = 48271):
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
//! Первая строка не мелочь: **`n <= 1` не тратит жребий вообще** — ячейка `(~ …)` с одним вариантом
//! и клетка направления с одной дугой не сдвигают поток, а всё, что тянет числа после них, от этого
//! зависит.
//!
//! # Что осталось неснятым
//!
//! Ветка `span > 0x7FFFFFFD` (`0x50B79F`–`0x50B87F`) прочитана только по псевдокоду и не
//! воспроизводится: нужен `n >= 0x7FFFFFFE`, а самый большой `n` в порте — число клеток зоны
//! (тысячи). [`Lehmer::next_below`] уходит на цикл отказов и помечает это в доке.
use std::num::NonZeroU32;

/// `2^31 - 1`, модуль Park–Miller: простое, поэтому ненулевое состояние никогда не возвращается в `0`.
const MODULUS: u32 = 0x7FFF_FFFF;
/// Множитель `sub_510E40`: `48271` (ревизия Park–Miller–Carta, не старые `16807`) — снят с
/// дизассемблера, см. модульный док.
const MULTIPLIER: u64 = 48_271;
/// `dword_702B50`: множитель `sub_510BE0` для `(state - 1)`, в `.data` битовая картина `0x30000000`
/// = `2^-31`; читано из PE, а не из Hex-Rays.
/// Это НЕ `1 / (MODULUS - 1)` (точное отображение на `[0, 1)`): оригинал делит на `2^31`, а
/// состояние доходит лишь до `2^31 - 2`, и одинарная точность округляет верх вверх, так что жребий
/// замкнут на единице ([`Lehmer::next_f32`]). Порт берёт константу оригинала, чтобы числа совпали.
pub const REAL_SCALE: f32 = f32::from_bits(0x3000_0000);

/// Состояние вещественного потока на старте — `dword_702B4C` после `sub_67B9D0`, копирующего
/// `dword_702B44`, в `.data` там `1`.
pub const REAL_START_STATE: u32 = 1;

/// Переменная окружения, подменяющая посев часами известным числом — отладочный шов ПОРТА (как флаг
/// `-rngseed N`); см. [`Lehmer::at_wall_clock`].
pub const SEED_ENV: &str = "KDR_RNG_SEED";

/// «Ничего не закреплено» — часы. `u32` целиком занят настоящими зёрнами, поэтому сторож в `u64`.
const NO_PINNED_SEED: u64 = u64::MAX;

/// Зерно ПО УМОЛЧАНИЮ — закреплённое, а не часы. Часы читает только настоящая игра
/// ([`crate::shell::app::run`] зовёт `pin_seed(None)` без флага `-rngseed`); проверки, примеры и
/// зонды получают одну раскладку. ⛔ Иначе каждая проверка, грузящая уровень без `pin_seed`, —
/// лотерея: 29 файлов проверок зовут `GameScene::load`, а оружие тел разыгрывается ячейкой `(~ …)`
/// (так флакал `logic_hold::a_rifle_body_plays_the_rifle_column_clip_not_the_freehands_one`).
pub const DEFAULT_PINNED_SEED: u32 = 1;

thread_local! {
    /// Закреплённое зерно: [`DEFAULT_PINNED_SEED`], флаг `-rngseed N` или снятое закрепление.
    /// ⚠️ Потоковое, а не глобальное: у игры поток один, проверки идут ПАРАЛЛЕЛЬНО, и глобальное
    /// закрепление одной меняло бы расстановку под соседней.
    static PINNED_SEED: std::cell::Cell<u64> =
        const { std::cell::Cell::new(DEFAULT_PINNED_SEED as u64) };
}

/// Закрепить зерно для текущего потока — `-rngseed N` и проверки со СВОЕЙ повторяемой раскладкой.
/// `None` снимает закрепление и отдаёт поток ЧАСАМ (так делает только настоящая игра,
/// [`DEFAULT_PINNED_SEED`]).
pub fn pin_seed(seed: Option<u32>) {
    PINNED_SEED.with(|cell| cell.set(seed.map_or(NO_PINNED_SEED, u64::from)));
}

/// Что [`Lehmer::at_wall_clock`] вернёт вместо часов, если зерно закреплено.
#[must_use]
pub fn pinned_seed() -> Option<u32> {
    PINNED_SEED.with(|cell| match cell.get() {
        NO_PINNED_SEED => None,
        value => u32::try_from(value).ok(),
    })
}

/// `0x7FFFFFFE` — домен одного шага, сдвинутого к нулю (`state - 1` в `0..=0x7FFFFFFD`); иммедиат
/// `mov esi, 0x7ffffffe` в `sub_50B8E0` (`0x50B8F1`).
const DOMAIN: u32 = 0x7FFF_FFFE;

/// `0x7FFFFFFD` — граница, по которой `sub_50B750` разводит ветки ({ДИЗ} `0x50B76E cmp esi,
/// 0x7ffffffd`, `0x50B880 mov eax, 0x7ffffffd`).
const SPAN_LIMIT: u32 = 0x7FFF_FFFD;

/// Оба генератора движка — пара `{0x702B44, 0x702B4C}` из `.data`.
/// Потоки НЕЗАВИСИМЫ: [`Self::next_below`] двигает целочисленный, [`Self::next_f32`] —
/// вещественный.
/// ⛔ Имя `Lehmer` оставлено, чтобы не переименовывать десятки сигнатур; тип держит два состояния, а не одно.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lehmer {
    /// ≙ `dword_702B44`; всегда в `1..=MODULUS - 1`.
    integer_state: u32,
    /// ≙ `dword_702B4C`; всегда в `1..=MODULUS - 1`.
    real_state: u32,
}

impl Lehmer {
    /// Поза, в которой оригинал выходит из статической инициализации: целочисленный поток от
    /// `seed`, вещественный от [`REAL_START_STATE`].
    /// `0` (поглощающая точка: `48271 * 0 mod MODULUS` навсегда `0`) и `MODULUS` приводятся к `1`;
    /// остальное `u32` берётся `% MODULUS`.
    #[must_use]
    pub fn new(seed: u32) -> Self {
        Lehmer {
            integer_state: Self::normalize(seed),
            real_state: REAL_START_STATE,
        }
    }

    /// Поза у ИГРОКА: целочисленный поток посеян часами (`sub_67B9A0`: `time64(NULL) %
    /// 0x7FFFFFFF`), вещественный — единицей.
    /// Поэтому расстановка у оригинала не повторяется от запуска к запуску; `-rngseed N`
    /// подставляет число для повтора.
    #[must_use]
    pub fn at_process_start(clock_seconds: i64) -> Self {
        // Знак как у `idiv`: остаток от отрицательного в Rust отрицателен, и приведение к `u32`
        // дало бы мусор.
        let seconds = clock_seconds.unsigned_abs();
        let seed = (seconds % u64::from(MODULUS)) as u32;
        Self::new(seed)
    }

    /// [`Self::at_process_start`] от системных часов — то, что делает `sub_67B9A0` вызовом
    /// `time64(NULL)`; часы читает только эта функция, остальное чистая арифметика.
    /// ОТСТУПЛЕНИЕ (шов порта): [`SEED_ENV`] и флаг `-rngseed N` подменяют часы числом, чтобы
    /// запуск можно было повторить (снимок, проверка, разбор жалобы); без него игра каждый раз
    /// другая, как оригинал.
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

    /// Оба состояния явно — только для проверок с известным потоком.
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

    /// Оба состояния разом — в кусок `rng` сейва ([`crate::logic::saves::SaveRng`]).
    /// ОТСТУПЛЕНИЕ: оригинал генератор не пишет, порт пишет — иначе «сравнить следующий ход через
    /// новый процесс» невыполнимо. Пара с [`Self::with_states`].
    #[must_use]
    pub const fn states(&self) -> (u32, u32) {
        (self.integer_state, self.real_state)
    }

    /// `sub_510E40(48271, state)` — шаг рекуррентности.
    fn step(state: &mut u32) -> u32 {
        // Произведение `u64` не переполняется, разбиение Шрейга (нужное 32-битной арифметике
        // оригинала) не требуется.
        let next = (u64::from(*state) * MULTIPLIER) % u64::from(MODULUS);
        // `0` возможен только при `state == 0`, а его исключают `normalize` и каждый прошлый шаг;
        // запасной путь держит инвариант на будущее.
        *state = NonZeroU32::new(next as u32).map_or(1, NonZeroU32::get);
        *state
    }

    /// Один вещественный жребий — `sub_510BE0` (19 точек обращения): шаг ВЕЩЕСТВЕННОГО потока,
    /// затем `(state - 1) * `[`REAL_SCALE`]. Диапазон `[0.0, 1.0]` ЗАКРЫТ сверху — поведение
    /// оригинала: `cvtdq2ps` (одно округление `state - 1`) и точный `mulss` на степень двойки, так
    /// что 62 наибольших состояния дают ровно `1.0f`.
    #[must_use]
    pub fn next_f32(&mut self) -> f32 {
        let state = Self::step(&mut self.real_state);
        // Считается в `f64`: `MODULUS` не влезает в 24-битную мантиссу `f32`, и прямое приведение
        // округлило бы вход до умножения.
        (f64::from(state - 1) * f64::from(REAL_SCALE)) as f32
    }

    /// Целочисленный жребий на `0..n` — `sub_510C20(n)` → `sub_50B750` → `sub_50B8E0` шаг в шаг;
    /// двигает ЦЕЛОЧИСЛЕННЫЙ поток (ветки — модульный док).
    /// **`n <= 1` не тратит жребий**: `sub_50B750` при `span == 0` возвращает `min` до обращения к
    /// генератору ({ДИЗ} `0x50B760`) — от этого зависит всё, что тянет числа следом. `n == 0` —
    /// ошибка вызывающего, обрабатывается как `n == 1`; пустой диапазон в пакете не встречается.
    #[must_use]
    pub fn next_below(&mut self, n: u32) -> u32 {
        let span = n.saturating_sub(1);
        if span == 0 {
            return 0;
        }
        if span == SPAN_LIMIT {
            // `0x50B776`: один шаг, ответ `min - 1 + state`, `min` здесь `0`.
            return Self::step(&mut self.integer_state) - 1;
        }
        if span > SPAN_LIMIT {
            // Составная ветка `0x50B79F` прочитана только по псевдокоду и недостижима (нужно `n >=
            // 0x7FFFFFFE`): уходим на цикл отказов и говорим об этом.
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

    /// `sub_50B8E0` целиком; `span = n - 1`, `min` у всех вызывающих порта `0`.
    fn divisor_draw(state: &mut u32, span: u32) -> u32 {
        let n = span + 1;
        let mut divisor: u32 = 1;
        // `is_multiple_of` вместо `% n == 0`: у оригинала `idiv` и проверка остатка (`0x50B901 test
        // edx,edx`), смысл тот же; `clippy` требует эту запись.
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

/// **Кубик реплик отряда — НЕ [`Lehmer`], а `rand()` из библиотеки MSVC.** {ДИЗ} `sub_445AD0`
/// (`0x445AD0`), решение «звучать или молчать»:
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
/// `0x681248` — импорт `rand` из `msvcrt`, `sub_4FAB30` — `rand() * (1/32767)`. Генератор MSVC —
/// линейный конгруэнтный: `seed = seed*214013 + 2531011`, ответ — `(seed >> 16) & 0x7FFF`. ⛔
/// Отдельный тип, а не «ещё один `Lehmer`»: это ДРУГОЙ генератор, подмена дала бы правдоподобную,
/// но чужую последовательность голосов, и ни один голден не сошёлся бы. Поэтому же его поток
/// отдельный от кубика сцены (`crate::logic::sound`'s `SOUND_SEED`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrtRand {
    seed: u32,
}

/// `RAND_MAX` библиотеки MSVC.
pub const CRT_RAND_MAX: u32 = 0x7FFF;

/// Зерно, с которого стартует `rand()` MSVC без `srand`.
/// Импорта `srand` в образе НЕТ — оригинал играет с этого числа, поток детерминирован.
pub const CRT_RAND_START_SEED: u32 = 1;

thread_local! {
    /// **ОДИН `rand()` на весь запуск** — единственное глобальное состояние библиотеки MSVC: у
    /// движка болтовня, звук и экран загрузки тянут числа из одного `rand()`, поэтому реплика
    /// прохожего сдвигает картинку следующего экрана загрузки.
    /// ⚠️ Потоковое, а не глобальное, по той же причине, что [`PINNED_SEED`]: проверки идут
    /// параллельно. Каждый поток стартует с [`CRT_RAND_START_SEED`], позы оригинала.
    static CRT_STATE: std::cell::Cell<u32> = const { std::cell::Cell::new(CRT_RAND_START_SEED) };
}

/// `rand()` — общий кубик библиотеки; каждый вызов ДВИГАЕТ состояние.
#[must_use]
pub fn crt_rand() -> u32 {
    CRT_STATE.with(|cell| {
        let mut rng = CrtRand::new(cell.get());
        let value = rng.next_rand();
        cell.set(rng.seed);
        value
    })
}

/// `rand() % n` — выбор варианта из списка (`sub_5CF490`, `sub_474D10`, `sub_445AD0`).
/// ⛔ **Жребий тратится ВСЕГДА, даже при `n == 1`**: деление стоит ПОСЛЕ вызова, тогда как ветка
/// `Lehmer` на один вариант поток не двигает ([`Lehmer::next_below`]); подмена одного другим
/// сдвигала бы всё следом. `n == 0` — ошибка вызывающего: вернуть нечего, но жребий потрачен, как у
/// оригинала.
#[must_use]
pub fn crt_rand_below(n: u32) -> u32 {
    let value = crt_rand();
    if n == 0 {
        0
    } else {
        value % n
    }
}

/// `sub_4FAB30` — `rand() * (1/32767)`, доля в `[0, 1]` из ОБЩЕГО состояния.
#[must_use]
pub fn crt_rand_unit() -> f32 {
    CRT_STATE.with(|cell| {
        let mut rng = CrtRand::new(cell.get());
        let value = rng.next_unit();
        cell.set(rng.seed);
        value
    })
}

/// `srand(seed)` — ОТСТУПЛЕНИЕ (шов порта): в образе оригинала импорта `srand` нет, поток никогда
/// не пересевается.
/// Нужен проверкам с известной последовательностью.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn crt_srand(seed: u32) {
    CRT_STATE.with(|cell| cell.set(seed));
}

impl CrtRand {
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        CrtRand { seed }
    }

    /// `rand()` — `0..=32767`. ⚠️ Имя не `next`: у `clippy` оно за итератором.
    pub fn next_rand(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(214_013).wrapping_add(2_531_011);
        (self.seed >> 16) & CRT_RAND_MAX
    }

    /// `sub_4FAB30` — `rand() * (1/32767)`.
    /// ⚠️ Делитель `32767`, а не `32768`: край домена даёт ровно `1.0`, поэтому сравнение в
    /// `sub_445AD0` строгое.
    pub fn next_unit(&mut self) -> f32 {
        self.next_rand() as f32 * (1.0 / CRT_RAND_MAX as f32)
    }

    /// `rand() * 0.000030517578` — запись оригинала для `rand()/32768`, доля в `[0, 1)` (частицы,
    /// джиттер болтовни). Делитель `32768`, в отличие от [`Self::next_unit`] (`sub_4FAB30`, `32767`).
    pub fn next_unit_open(&mut self) -> f32 {
        self.next_rand() as f32 * CRT_RAND_TO_UNIT_OPEN
    }
}

/// `1/32768` записью оригинала (`rand() * 0.000030517578`): перевод `rand()` в `[0, 1)`.
pub const CRT_RAND_TO_UNIT_OPEN: f32 = 0.000_030_517_578;

#[cfg(test)]
mod tests {
    use super::*;

    /// Три первых числа MSVC от нулевого зерна — эталон `38 7719 21238` (сходится с
    /// `seed*214013+2531011` вручную).
    #[test]
    fn the_crt_generator_matches_the_msvc_sequence() {
        let mut rng = CrtRand::new(0);
        assert_eq!(
            (0..3).map(|_| rng.next_rand()).collect::<Vec<_>>(),
            vec![38, 7719, 21238]
        );
        let mut unit = CrtRand::new(0);
        // `38/32767`, а не `38/32768`.
        assert!((unit.next_unit() - 38.0 / 32767.0).abs() < f32::EPSILON);
    }

    /// Частицы, болтовня `random sound` и тикер `sub_44A570` раньше несли по своей копии
    /// `rand()` MSVC; теперь у каждого свой [`CrtRand`]. Последовательность и доли `[0, 1)` обязаны
    /// совпасть с прежней ручной формулой бит в бит на любом зерне.
    #[test]
    fn private_crt_streams_repeat_the_hand_written_copies() {
        for seed in [0_u32, 1, 7, 4242, 0xDEAD_BEEF, u32::MAX] {
            let mut rng = CrtRand::new(seed);
            let mut hand = seed;
            for _ in 0..1000 {
                hand = hand.wrapping_mul(214_013).wrapping_add(2_531_011);
                let expected_u15 = (hand >> 16) & 0x7FFF;
                let expected_unit = expected_u15 as f32 * 0.000_030_517_578;
                let mut probe = rng;
                assert_eq!(probe.next_rand(), expected_u15, "зерно {seed}");
                assert_eq!(
                    rng.next_unit_open().to_bits(),
                    expected_unit.to_bits(),
                    "зерно {seed}"
                );
            }
        }
    }

    /// Общий `rand()` — ОДИН поток на болтовню, звук и экран загрузки: три подряд числа не
    /// повторяются, состояние общее, а не копия на потребителя.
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
        // Классическая тройка MSVC от незасеянного `rand()` — как печатает любая программа на
        // Visual C++ без `srand`; считана вне этого кода.
        assert_eq!(shared, vec![41, 18467, 6334], "это последовательность MSVC");
    }

    /// ⛔ `rand() % 1` ТРАТИТ жребий: деление после вызова (`sub_5CF490`: `v10 = rand() % v9`); у
    /// `Lehmer` ветка на один вариант поток не двигает.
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

    /// Последовательность ЦЕЛОЧИСЛЕННОГО потока: им `Lehmer::new` сеет, а вещественный у любого
    /// зерна одинаков (`1`).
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
        // `MODULUS % MODULUS == 0` — та же ветка «привести к 1», что и явный ноль.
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

    /// Потоки НЕЗАВИСИМЫ: зерно двигает только целочисленный, вещественный у всех один — следствие
    /// порядка статической инициализации (`sub_67B9D0` кладёт `1` ДО того, как `sub_67B9A0` посеет
    /// целочисленный часами).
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

    /// Целочисленный жребий не трогает вещественное состояние и наоборот: в оригинале это два
    /// разных слова памяти.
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

    /// Снятое закрепление уходит к ЧАСАМ, умолчание — нет: без просьбы поток повторяем, по
    /// `pin_seed(None)` (только `shell::app::run`) читает часы.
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

    /// Часы задают только целочисленный поток: разные секунды — разная раскладка, как у оригинала
    /// (`sub_67B9A0`).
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

    /// Эталонный вектор «minimal standard II» (множитель `48271`, модуль `2^31 - 1`): зерно `1`,
    /// 10000 шагов дают `399268537` (L'Ecuyer, пересчитано в Python независимо). Не из
    /// `kdgame.exe`: доказывает лишь, что пара множитель/модуль — учебник Park–Miller–Carta, а не
    /// старые `16807`.
    #[test]
    fn ten_thousandth_draw_from_seed_one_matches_the_published_minstd2_vector() {
        let mut state = 1u32;
        let mut last = 0u32;
        for _ in 0..10_000 {
            last = Lehmer::step(&mut state);
        }
        assert_eq!(last, 399_268_537);
    }

    /// [`REAL_SCALE`] — слово `dword_702B50` с картиной `0x30000000` = `2^-31`; проверка по ЧИСЛУ и
    /// против `1 / (MODULUS - 1)`, который он заменил.
    #[test]
    fn the_real_scale_is_the_dword_in_the_binary() {
        assert_eq!(f64::from(REAL_SCALE), 1.0 / 2_147_483_648.0);
        assert_eq!(REAL_SCALE, 2.0f32.powi(-31));
        assert_ne!(f64::from(REAL_SCALE), 1.0 / f64::from(MODULUS - 1));
    }

    /// Жребий ЗАМКНУТ сверху: наибольшие состояния округляются в `1.0` ([`Lehmer::next_f32`]);
    /// потребитель, считающий `[0, 1)`, ошибается.
    #[test]
    fn the_top_of_the_range_is_exactly_one_and_is_reachable() {
        let scaled = |value: u32| (f64::from(value) * f64::from(REAL_SCALE)) as f32;
        // `MODULUS - 1` — наибольшее состояние, значит `MODULUS - 2` — наибольшее `state - 1`.
        assert_eq!(scaled(MODULUS - 2), 1.0);
        // `2^31 - 64`: с него одинарная точность округляет вверх (полшага последнего разряда ниже
        // единицы `2^-25`, а `2^-25 * 2^31` = 64).
        let first_one = 2_147_483_584;
        assert_eq!(scaled(first_one), 1.0);
        assert!(scaled(first_one - 1) < 1.0);
        // Размер этой полосы — число из модульного дока.
        assert_eq!((MODULUS - 2) - first_one + 1, 62);
    }

    /// Один жребий, посчитанный по рекуррентности (не записан с кода): от зерна `1` состояние
    /// `48271 * 1 mod (2^31 - 1) = 48271`, а `sub_510BE0` вычитает ОДНО перед масштабом. Закрепляет
    /// `- 1`: `+ 1` или потерянное вычитание сдвигает каждый жребий игры.
    #[test]
    fn the_first_draw_from_seed_one_is_the_state_minus_one_scaled() {
        let mut rng = Lehmer::new(1);
        assert_eq!(rng.next_f32(), 48_270.0 * REAL_SCALE);
        // Соседи, которые дала бы испорченная вычитанием правка, — чтобы сообщение показало направление.
        assert_ne!(48_270.0 * REAL_SCALE, 48_272.0 * REAL_SCALE);
        assert_ne!(48_270.0 * REAL_SCALE, 48_271.0 * REAL_SCALE);
    }

    /// Другой конец того же `- 1`: состояние `1` даёт ровно ноль.
    /// Достигается зерном `48271^-1 mod (2^31 - 1)`, посчитанным вне кода.
    #[test]
    fn the_state_that_lands_on_one_draws_exactly_zero() {
        // Через `with_states`: вещественным потоком `new` не управляет.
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

    /// Четыре целочисленных жребия, посчитанных по формуле `sub_50B8E0` ВНЕ кода: состояния от
    /// зерна `1` — `48271`, `182605794`, `1291394886`, `1914720637`; при `n = 7` делитель
    /// `0x7FFFFFFE / 7 = 306783378`, ответ `((состояние - 1) / делитель) % 7`.
    /// ⛔ Деление на делитель стоит ПЕРЕД остатком — это меняет каждое число (раньше было `vec![5,
    /// 6, 4, 3]` от выдуманного `(состояние - 1) % n`).
    #[test]
    fn the_first_integer_draws_from_seed_one_follow_the_engine_formula() {
        let mut rng = Lehmer::new(1);
        let drawn: Vec<u32> = (0..4).map(|_| rng.next_below(7)).collect();
        assert_eq!(drawn, vec![0, 0, 4, 6]);
    }

    /// Делитель считается как в `sub_50B8E0`: нацело — частное, иначе удвоение, пока `(окно / n) / 32 >= n`.
    /// Два случая: зона `cyberspider` на `h_house` (22 клетки, делится нацело) и пять вариантов
    /// (`0x7FFFFFFE % 5 == 1`, ветка с удвоением).
    #[test]
    fn the_divisor_matches_the_engine_for_both_branches() {
        let mut state = 12345u32;
        let expect = |n: u32, divisor: u32, state: &mut u32| {
            let mut probe = *state;
            let value = Lehmer::step(&mut probe) - 1;
            let wanted = (value / divisor) % n;
            assert_eq!(Lehmer::divisor_draw(state, n - 1), wanted);
        };
        // `0x7FFFFFFE / 22` — деление нацело.
        expect(22, 97_612_893, &mut state);
        // `0x7FFFFFFE % 5 == 1` — ветка с удвоением, делитель `2^22`.
        expect(5, 4_194_304, &mut state);
    }

    /// `n <= 1` не тратит жребий: `sub_50B750` при `span == 0` возвращает `min` до обращения к генератору.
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
