//! The `rgbGen`/`alphaGen wave` shape evaluator, transcribed verbatim from the decompiled
//! `sub_4B4340` (recon `ANIMATION-AND-COLOR.md` Q1). This is pure CPU math with no GPU/parser
//! dependency so it can be hand-verified in isolation.
//!
//! Every formula here is copied from the decompile, not "corrected" toward a Quake3-family
//! convention. In particular:
//! - `raw = freq * time + phase`, `P = 1 / freq`, `m = raw mod P` (a plain `%`, matching C's
//!   `fmodf` sign convention -- NOT [`f32::rem_euclid`]).
//! - [`WaveFunc::Triangle`]'s shape is **not symmetric about zero**: it ramps between `+1.5` and
//!   `-0.5`, carrying a `+0.5` DC offset baked into the engine's own formula. Do not "fix" this.
//! - The evaluator applies **no clamping** of its own; a caller that needs a `D3DCOLOR` byte
//!   clamps and rounds the returned value itself (recon Q1's `sub_4B41E0`, `gpu.rs`'s per-frame
//!   evaluation).

/// One wave-shape family the decompiled `sub_4B4340` switch implements. Shipped-corpus usage
/// (`SHADER-CORPUS-CENSUS.md` §8): `Triangle` 136, `Square` 73, `InvSawtooth` 12, `Sawtooth`/`Sin`
/// zero occurrences each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaveFunc {
    Triangle,
    Square,
    InvSawtooth,
    /// The un-inverted counterpart of [`Self::InvSawtooth`] (recon: "case 4, `1 - case5`"). Zero
    /// shipped occurrences.
    Sawtooth,
    /// Recon could not recover this case's exact time-domain argument (Hex-Rays garbled the SSE2
    /// call site) and it has zero shipped occurrences. [`evaluate`] returns the decompile's own
    /// `default` value (`1.0`) as a documented stub -- NOT a guessed sine formula.
    Sin,
}

impl WaveFunc {
    /// Recognizes a shipped `.shader` wave-function keyword. Case-insensitive, matching every
    /// other directive-argument comparison in this crate.
    #[must_use]
    pub fn parse(word: &str) -> Option<Self> {
        if word.eq_ignore_ascii_case("triangle") {
            Some(Self::Triangle)
        } else if word.eq_ignore_ascii_case("square") {
            Some(Self::Square)
        } else if word.eq_ignore_ascii_case("invsawtooth") {
            Some(Self::InvSawtooth)
        } else if word.eq_ignore_ascii_case("sawtooth") {
            Some(Self::Sawtooth)
        } else if word.eq_ignore_ascii_case("sin") {
            Some(Self::Sin)
        } else {
            None
        }
    }
}

/// `wave <func> <base> <amp> <phase> <freq>`'s trailing four numeric parameters, in the shipped
/// argument order (`sub_4B4340`'s `a2 = &{base, amp, phase, freq}`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveParams {
    pub base: f32,
    pub amp: f32,
    pub phase: f32,
    pub freq: f32,
}

/// Transcribed verbatim from `sub_4B4340`: `result = shape(func, phase, freq, time) * amp + base`.
/// No clamping. `freq == 0.0` produces `P = f32::INFINITY`; every shipped `freq` is `>= 0.01`
/// (`SHADER-CORPUS-CENSUS.md` §8), so this is not exercised by real data, and `f32` division by
/// zero yields `inf`/`NaN` rather than panicking.
#[must_use]
pub fn evaluate(func: WaveFunc, params: WaveParams, time: f32) -> f32 {
    let period = 1.0 / params.freq;
    let raw = params.freq * time + params.phase;
    // Plain `%`, matching C's `fmodf` (sign of the dividend, NOT Euclidean) -- this is what the
    // decompile literally calls.
    let m = raw % period;
    let shape = match func {
        // "outputs exactly +1 for m <= P/2, -1 otherwise" (recon Q1).
        WaveFunc::Square => {
            if m <= period * 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        // "(|m - P/2| / (P/2)) * 2 - 0.5" -- peak-to-peak amplitude 2, centered at +0.5, NOT 0.
        WaveFunc::Triangle => ((m - period * 0.5).abs() / (period * 0.5)) * 2.0 - 0.5,
        // Un-inverted sawtooth: "case 4, `1 - case5`" per recon -- i.e. `m / P`.
        WaveFunc::Sawtooth => m / period,
        // "outputs 1 - (m/P), a linear ramp from 1 down to 0 once per period".
        WaveFunc::InvSawtooth => 1.0 - m / period,
        // Recon UNRESOLVED (garbled SSE2 sinf call site, 0 shipped uses): the decompile's own
        // `default: v3 = 1.0` is reproduced verbatim as a documented stub, not a guessed formula.
        WaveFunc::Sin => 1.0,
    };
    shape * params.amp + params.base
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every expected value below is hand-derived from the formulas in this module's own doc
    // comment (which are themselves transcribed from `sub_4B4340`), not from running the
    // implementation and copying its printed output.

    #[test]
    fn square_steps_between_plus_and_minus_one_at_the_half_period() {
        // P = 1/freq = 1. raw = freq*time + phase = time (phase=0).
        // m = raw mod 1. m <= 0.5 -> +1, else -1. result = shape*amp + base = shape*1 + 0.
        let params = WaveParams {
            base: 0.0,
            amp: 1.0,
            phase: 0.0,
            freq: 1.0,
        };
        // t=0: raw=0, m=0, 0<=0.5 -> shape=+1.
        assert_eq!(evaluate(WaveFunc::Square, params, 0.0), 1.0);
        // t=0.5: raw=0.5, m=0.5, 0.5<=0.5 -> shape=+1 (boundary is inclusive per the recon's `<=`).
        assert_eq!(evaluate(WaveFunc::Square, params, 0.5), 1.0);
        // t=0.6: raw=0.6, m=0.6, 0.6>0.5 -> shape=-1.
        assert_eq!(evaluate(WaveFunc::Square, params, 0.6), -1.0);
        // t=0.99: raw=0.99, m=0.99>0.5 -> shape=-1.
        assert_eq!(evaluate(WaveFunc::Square, params, 0.99), -1.0);
    }

    #[test]
    fn square_freq_and_phase_shift_the_step_location() {
        // freq=2 -> P=0.5, P/2=0.25. raw = 2*time + 0.25.
        let params = WaveParams {
            base: 0.0,
            amp: 1.0,
            phase: 0.25,
            freq: 2.0,
        };
        // t=0: raw=0.25, m=0.25 mod 0.5 = 0.25 <= 0.25 -> shape=+1.
        assert_eq!(evaluate(WaveFunc::Square, params, 0.0), 1.0);
        // t=0.3: raw=2*0.3+0.25=0.85, m=0.85 mod 0.5=0.35 > 0.25 -> shape=-1.
        assert_eq!(evaluate(WaveFunc::Square, params, 0.3), -1.0);
    }

    #[test]
    fn triangle_ramps_between_plus_1_5_and_minus_0_5_not_symmetric_about_zero() {
        // P=1 (freq=1, phase=0). shape = (|m - 0.5| / 0.5) * 2 - 0.5.
        let params = WaveParams {
            base: 0.0,
            amp: 1.0,
            phase: 0.0,
            freq: 1.0,
        };
        // t=0: m=0. |0-0.5|/0.5 = 1.0. 1.0*2 - 0.5 = 1.5 (the documented peak, not +1).
        assert_eq!(evaluate(WaveFunc::Triangle, params, 0.0), 1.5);
        // t=0.5: m=0.5. |0.5-0.5|/0.5 = 0. 0*2 - 0.5 = -0.5 (the documented trough).
        assert_eq!(evaluate(WaveFunc::Triangle, params, 0.5), -0.5);
        // t=0.25: m=0.25. |0.25-0.5|/0.5 = 0.5. 0.5*2 - 0.5 = 0.5.
        assert_eq!(evaluate(WaveFunc::Triangle, params, 0.25), 0.5);
        // t=1.0 (one full period): fmodf(1.0, 1.0) = 0.0, same as t=0 -> 1.5.
        assert_eq!(evaluate(WaveFunc::Triangle, params, 1.0), 1.5);
    }

    #[test]
    fn triangle_with_amp_and_base_scales_and_offsets_the_raw_shape() {
        // amp=2, base=1: result = shape*2 + 1.
        let params = WaveParams {
            base: 1.0,
            amp: 2.0,
            phase: 0.0,
            freq: 1.0,
        };
        // t=0.5 -> shape=-0.5 (from the previous test) -> result = -0.5*2 + 1 = 0.0.
        assert_eq!(evaluate(WaveFunc::Triangle, params, 0.5), 0.0);
        // t=0 -> shape=1.5 -> result = 1.5*2 + 1 = 4.0.
        assert_eq!(evaluate(WaveFunc::Triangle, params, 0.0), 4.0);
    }

    #[test]
    fn invsawtooth_ramps_from_one_down_to_zero_and_wraps() {
        // P=1 (freq=1, phase=0). shape = 1 - m/P = 1 - m.
        let params = WaveParams {
            base: 0.0,
            amp: 1.0,
            phase: 0.0,
            freq: 1.0,
        };
        // t=0: m=0 -> shape=1-0=1.
        assert_eq!(evaluate(WaveFunc::InvSawtooth, params, 0.0), 1.0);
        // t=0.3: m=0.3 -> shape=1-0.3=0.7.
        assert!((evaluate(WaveFunc::InvSawtooth, params, 0.3) - 0.7).abs() < 1e-6);
        // t=1.0: fmodf(1.0,1.0)=0.0 -> shape=1-0=1 (wraps back to the period start).
        assert_eq!(evaluate(WaveFunc::InvSawtooth, params, 1.0), 1.0);
    }

    #[test]
    fn sawtooth_is_the_un_inverted_counterpart() {
        // shape = m/P = m (P=1). Un-inverted: ramps 0 -> 1, opposite of invsawtooth.
        let params = WaveParams {
            base: 0.0,
            amp: 1.0,
            phase: 0.0,
            freq: 1.0,
        };
        assert_eq!(evaluate(WaveFunc::Sawtooth, params, 0.0), 0.0);
        assert!((evaluate(WaveFunc::Sawtooth, params, 0.3) - 0.3).abs() < 1e-6);
    }

    #[test]
    fn sin_is_a_documented_stub_returning_the_decompiles_own_default_value() {
        // Recon: the argument expression is unrecovered and 0 shipped uses exist; the decompile's
        // `default: v3 = 1.0` branch is reproduced verbatim, not a guessed sine formula.
        let params = WaveParams {
            base: 0.0,
            amp: 1.0,
            phase: 0.0,
            freq: 1.0,
        };
        assert_eq!(evaluate(WaveFunc::Sin, params, 0.0), 1.0);
        assert_eq!(evaluate(WaveFunc::Sin, params, 123.456), 1.0);
    }

    #[test]
    fn parses_the_five_shipped_and_grammar_defined_keywords_case_insensitively() {
        assert_eq!(WaveFunc::parse("Triangle"), Some(WaveFunc::Triangle));
        assert_eq!(WaveFunc::parse("SQUARE"), Some(WaveFunc::Square));
        assert_eq!(WaveFunc::parse("invsawtooth"), Some(WaveFunc::InvSawtooth));
        assert_eq!(WaveFunc::parse("SawTooth"), Some(WaveFunc::Sawtooth));
        assert_eq!(WaveFunc::parse("sin"), Some(WaveFunc::Sin));
        assert_eq!(WaveFunc::parse("bogus"), None);
    }
}
