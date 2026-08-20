//! Stand-in for the original's Lehmer/Park–Miller PRNG. There are TWO entry points, and they are
//! two separate generators, each with its own state word:
//!
//! * `sub_510BE0()` — the REAL-valued draw. `state702B4C = sub_510E40(48271, state702B4C)`, then
//!   `(state702B4C - 1) * dword_702B50`. 19 call sites.
//! * `sub_510C20(n)` — the INTEGER draw over `0..n`. Builds `{0, n - 1, n - 1}` on the stack and
//!   hands it to `sub_50B750(range, &dword_702B40)`, which advances `dword_702B44`. 17 call sites.
//!
//! `sub_510E40(a, seed)` is Schrage's method for `a * seed mod (2^31 - 1)` — the split the original's
//! 32-bit arithmetic needed and this port does not.
//!
//! # What is measured, and what is an honest approximation
//!
//! Measured (from the disassembly, not just the decompile — Hex-Rays is known to lie about float
//! constants in this binary, see `docs/04-recon-corpus.md`): the state transition is
//! `seed = 48271 * seed mod (2^31 - 1)`, the textbook Park–Miller "minimal standard" multiplier and
//! modulus, and the real-valued scale `dword_702B50` is `0x30000000` read straight out of the PE's
//! `.data`, i.e. exactly `2^-31` ([`REAL_SCALE`]).
//!
//! **UNRESOLVED, and deliberately left that way rather than guessed:**
//! * What seeds either generator at process/level start. `dword_702B4C` sits in `.data` as a literal
//!   ZERO, which is the recurrence's absorbing fixed point, so something must write it before the
//!   first draw; the only candidate seeder (`sub_67B9A0`) has no `CALL` anywhere in `.text`.
//!   [`Lehmer::new`] takes an explicit seed for exactly this reason — this module does not invent a
//!   "the game always starts from seed X" fact it cannot back up.
//! * The exact bit-for-bit algorithm of `sub_50B750`, the integer-in-range routine.
//!
//! The original's two states (`dword_702B4C` for the real draw, `dword_702B44` for the integer one)
//! are now proved to be distinct words, so it runs two INDEPENDENT streams. Given the seeding gap
//! above, this module makes one explicit simplifying choice: **[`Lehmer`] is a single stream.**
//! [`Lehmer::next_below`] does not reach for a second, separately-seeded Lehmer
//! state; it draws from the SAME stream [`Lehmer::next_f32`] uses, via honest rejection sampling
//! (see below) rather than a biased `% n`. This means a replay built on this module cannot be
//! expected to reproduce the original's exact random SEQUENCE call-for-call (that would need the
//! unread `sub_50B750` and the unread seeding), but every individual draw this module hands out is
//! still a properly uniform sample of its stated range — the property [`super::spawn_runtime`]
//! actually needs (a fair pick among options), as opposed to a byte-exact replay this port cannot
//! honestly claim yet.
//!
//! [`Lehmer::next_below`]'s rejection sampling: naively computing `raw % n` is measurably biased
//! whenever `n` does not evenly divide the generator's output range (small values become very
//! slightly more likely than large ones). With a Park–Miller stream, that range is enormous
//! (`2^31 - 2`) relative to any `n` this port ever calls with (`ItemCell::Choice` options, direction
//! clock-face pairs — single digits), so the bias would be unmeasurably small either way; the
//! rejection loop is here purely so the method is honestly uniform by construction rather than
//! "probably fine in practice", matching this crate's general preference for measured/proven
//! behaviour over "close enough".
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

/// One Lehmer/Park–Miller generator stream. See the module doc for what this approximates and
/// where the approximation is honest about a gap in the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lehmer {
    /// Always in `1..=MODULUS - 1` — `0` and `MODULUS` are both fixed/unreachable points of the
    /// multiplicative recurrence and are normalized away on construction (see [`Self::new`]).
    seed: u32,
}

impl Lehmer {
    /// Builds a stream from a raw seed. `0` (the recurrence's absorbing fixed point: `48271 * 0
    /// mod MODULUS` is `0` forever) and `MODULUS` itself (not a valid residue — the recurrence never
    /// produces it, but nothing stops a caller from passing it in) are both normalized to `1` rather
    /// than accepted as-is, matching the brief's "reject/normalize forbidden values" requirement.
    /// Any other `u32`, including one `>= MODULUS`, is folded into range with `% MODULUS`.
    #[must_use]
    pub fn new(seed: u32) -> Self {
        let normalized = seed % MODULUS;
        Lehmer {
            seed: if normalized == 0 { 1 } else { normalized },
        }
    }

    /// Advances the state one step and returns the new seed (`1..=MODULUS - 1`). Private: callers
    /// only ever want [`Self::next_f32`] or [`Self::next_below`], not the raw integer state.
    fn step(&mut self) -> u32 {
        // `seed` and `MULTIPLIER` both fit comfortably in `u64`, so the product never overflows and
        // no Schrage-style split is needed the way the original x86 code likely needed one.
        let next = (u64::from(self.seed) * MULTIPLIER) % u64::from(MODULUS);
        // `next` is `0` only if `seed` were `0`, which `new` and every previous `step` already rule
        // out, but the fallback keeps the invariant airtight against a future refactor.
        self.seed = NonZeroU32::new(next as u32).map_or(1, NonZeroU32::get);
        self.seed
    }

    /// One draw — `sub_510BE0`, exactly: advance, then `(seed - 1) * `[`REAL_SCALE`].
    ///
    /// The range is `[0.0, 1.0]`, CLOSED at the top, and that is the original's own behaviour rather
    /// than a rounding slip here. `sub_510BE0` is `cvtdq2ps` (one rounding of `state - 1` into
    /// single precision) followed by `mulss` by a power of two (exact), so the 62 largest states all
    /// land on exactly `1.0f`. Computing the product in `f64` and rounding once at the end, as this
    /// does, is the same value for every state, because scaling by `2^-31` is exact in both.
    #[must_use]
    pub fn next_f32(&mut self) -> f32 {
        let seed = self.step();
        // `seed` is `1..=MODULUS - 1`, so `seed - 1` is `0..=MODULUS - 2`, computed in `f64` first
        // since `MODULUS` does not fit `f32`'s 24-bit mantissa exactly and a direct `u32 as f32`
        // cast would silently round the input before it is ever scaled.
        (f64::from(seed - 1) * f64::from(REAL_SCALE)) as f32
    }

    /// One draw in `0..n`, approximating the integer form (`sub_510C20(n)` / `sub_50B750`).
    ///
    /// `n == 0` is a caller error (there is no value to return); it is treated defensively as "no
    /// draw, answer 0" rather than panicking, since nothing in this crate ever calls it with an
    /// empty range in practice (`ItemCell::Choice` never has zero options; `spawn_runtime`'s
    /// direction-pair list is never empty when this is reached).
    #[must_use]
    pub fn next_below(&mut self, n: u32) -> u32 {
        let Some(n) = NonZeroU32::new(n) else {
            return 0;
        };
        // Domain size of one `step()` output shifted to start at 0: `seed - 1` ranges over
        // `0..=MODULUS - 2`, `MODULUS - 1` distinct values.
        let domain = MODULUS - 1;
        // Rejection sampling to remove modulo bias -- see the module doc. `limit` is the largest
        // multiple of `n` that still fits in `domain`; any draw at or past it is discarded and
        // re-rolled instead of being folded back in unevenly.
        let limit = domain - (domain % n.get());
        loop {
            let value = self.step() - 1;
            if value < limit {
                return value % n;
            }
        }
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

    #[test]
    fn seed_zero_is_normalized_to_one() {
        let mut a = Lehmer::new(0);
        let mut b = Lehmer::new(1);
        assert_eq!(a.next_f32(), b.next_f32(), "seed 0 must behave like seed 1");
    }

    #[test]
    fn seed_at_the_modulus_is_normalized() {
        // MODULUS % MODULUS == 0, which must fall into the same "normalize to 1" branch as an
        // explicit 0 -- not left at the unreachable residue MODULUS.
        let mut a = Lehmer::new(MODULUS);
        let mut b = Lehmer::new(1);
        assert_eq!(a.next_f32(), b.next_f32());
    }

    #[test]
    fn a_seed_past_the_modulus_is_folded_into_range() {
        let mut a = Lehmer::new(MODULUS + 5);
        let mut b = Lehmer::new(5);
        assert_eq!(a.next_f32(), b.next_f32());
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
        let mut rng = Lehmer::new(1);
        let mut last = 0u32;
        for _ in 0..10_000 {
            last = rng.step();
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
        let mut rng = Lehmer::new(1_899_818_559);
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

    /// Four concrete integer draws, worked out from the recurrence outside this code: the states
    /// from seed `1` are `48271`, `182605794`, `1291394886`, `1914720637`, and each draw is
    /// `(state - 1) mod 7` (none of them is anywhere near the rejection limit). Pins the `- 1` on
    /// the integer path the way [`the_first_draw_from_seed_one_is_the_state_minus_one_scaled`] pins
    /// it on the real one -- with `+ 1` this sequence reads `0, 1, 6, 5` instead.
    #[test]
    fn the_first_integer_draws_from_seed_one_follow_the_recurrence() {
        let mut rng = Lehmer::new(1);
        let drawn: Vec<u32> = (0..4).map(|_| rng.next_below(7)).collect();
        assert_eq!(drawn, vec![5, 6, 4, 3]);
    }

    #[test]
    fn next_below_one_always_returns_zero() {
        let mut rng = Lehmer::new(42);
        for _ in 0..64 {
            assert_eq!(rng.next_below(1), 0);
        }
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
