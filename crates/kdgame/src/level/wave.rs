//! Вычислитель формы `rgbGen`/`alphaGen wave`, перенесённый дословно с декомпилированной `sub_4B4340`. Чистая математика на CPU без зависимости от GPU/парсера, чтобы её можно было проверить вручную отдельно.
//!
//! Каждая формула скопирована с декомпиляции, а не «исправлена» в сторону конвенции семейства Quake3. В частности: `raw = freq * time + phase`, `P = 1 / freq`, `m = raw mod P` (простой `%` с конвенцией знака `fmodf` из C, а НЕ [`f32::rem_euclid`]); форма [`WaveFunc::Triangle`] НЕ симметрична относительно нуля — она ходит между `+1.5` и `-0.5`, неся смещение `+0.5`, зашитое в собственную формулу движка (не «исправлять»); вычислитель сам НЕ зажимает значение — вызывающему, которому нужен байт `D3DCOLOR`, зажимать и округлять возвращённое значение самому (`sub_4B41E0`, покадровая оценка в `gpu.rs`).

/// Одно семейство форм волны, которое реализует переключатель декомпилированной `sub_4B4340`. Использование в поставочном корпусе: `Triangle` 136, `Square` 73, `InvSawtooth` 12, `Sawtooth`/`Sin` — по нулю вхождений.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaveFunc {
    Triangle,
    Square,
    InvSawtooth,
    /// Неинвертированный двойник [`Self::InvSawtooth`] («case 4, `1 - case5`»). Ноль поставочных вхождений.
    Sawtooth,
    /// Точный аргумент времени у этого case восстановить не удалось (Hex-Rays исказил место вызова SSE2), и вхождений в поставке ноль. [`evaluate`] возвращает собственное значение `default` декомпиляции (`1.0`) как задокументированную заглушку — НЕ угаданную формулу синуса.
    Sin,
}

impl WaveFunc {
    /// Распознаёт ключевое слово функции волны поставочного `.shader`. Без учёта регистра, как любое другое сравнение аргументов директив в этом крейте.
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

/// Хвостовые четыре числовых параметра `wave <func> <base> <amp> <phase> <freq>` в поставочном порядке аргументов (`a2 = &{base, amp, phase, freq}` у `sub_4B4340`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveParams {
    pub base: f32,
    pub amp: f32,
    pub phase: f32,
    pub freq: f32,
}

/// Перенесено дословно с `sub_4B4340`: `result = shape(func, phase, freq, time) * amp + base`. Без зажима. `freq == 0.0` даёт `P = f32::INFINITY`; каждый поставочный `freq` не меньше `0.01`, так что настоящими данными это не затрагивается, а деление `f32` на ноль даёт `inf`/`NaN`, а не панику.
#[must_use]
pub fn evaluate(func: WaveFunc, params: WaveParams, time: f32) -> f32 {
    let period = 1.0 / params.freq;
    let raw = params.freq * time + params.phase;
    // Простой `%`, как `fmodf` в C (знак делимого, НЕ евклидов) — именно это буквально зовёт декомпиляция.
    let m = raw % period;
    let shape = match func {
        // «Ровно +1 при m <= P/2, иначе -1».
        WaveFunc::Square => {
            if m <= period * 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        // «(|m - P/2| / (P/2)) * 2 - 0.5» — размах 2, центр в +0.5, НЕ в 0.
        WaveFunc::Triangle => ((m - period * 0.5).abs() / (period * 0.5)) * 2.0 - 0.5,
        // Неинвертированная пила: «case 4, `1 - case5`», то есть `m / P`.
        WaveFunc::Sawtooth => m / period,
        // «Выдаёт 1 - (m/P), линейный спад от 1 до 0 за период».
        WaveFunc::InvSawtooth => 1.0 - m / period,
        // Не решено (искажённое место вызова SSE2 sinf, 0 поставочных использований): собственное `default: v3 = 1.0` декомпиляции воспроизведено дословно как задокументированная заглушка, а не угаданная формула.
        WaveFunc::Sin => 1.0,
    };
    shape * params.amp + params.base
}

#[cfg(test)]
mod tests {
    use super::*;

    // Каждое ожидаемое значение ниже выведено вручную по формулам из дока этого модуля (сами перенесены с `sub_4B4340`), а не получено запуском реализации и копированием её вывода.

    #[test]
    fn square_steps_between_plus_and_minus_one_at_the_half_period() {
        // P = 1/freq = 1. raw = freq*time + phase = time (phase=0). m = raw mod 1. m <= 0.5 -> +1, иначе -1. result = shape*amp + base = shape*1 + 0.
        let params = WaveParams {
            base: 0.0,
            amp: 1.0,
            phase: 0.0,
            freq: 1.0,
        };
        // t=0: raw=0, m=0, 0<=0.5 -> shape=+1.
        assert_eq!(evaluate(WaveFunc::Square, params, 0.0), 1.0);
        // t=0.5: raw=0.5, m=0.5, 0.5<=0.5 -> shape=+1 (граница включительна по `<=` разведки).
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
        // t=0: m=0. |0-0.5|/0.5 = 1.0. 1.0*2 - 0.5 = 1.5 (задокументированный пик, не +1).
        assert_eq!(evaluate(WaveFunc::Triangle, params, 0.0), 1.5);
        // t=0.5: m=0.5. |0.5-0.5|/0.5 = 0. 0*2 - 0.5 = -0.5 (задокументированная впадина).
        assert_eq!(evaluate(WaveFunc::Triangle, params, 0.5), -0.5);
        // t=0.25: m=0.25. |0.25-0.5|/0.5 = 0.5. 0.5*2 - 0.5 = 0.5.
        assert_eq!(evaluate(WaveFunc::Triangle, params, 0.25), 0.5);
        // t=1.0 (полный период): fmodf(1.0, 1.0) = 0.0, как t=0 -> 1.5.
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
        // t=0.5 -> shape=-0.5 (из предыдущего теста) -> result = -0.5*2 + 1 = 0.0.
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
        // t=1.0: fmodf(1.0,1.0)=0.0 -> shape=1-0=1 (возврат к началу периода).
        assert_eq!(evaluate(WaveFunc::InvSawtooth, params, 1.0), 1.0);
    }

    #[test]
    fn sawtooth_is_the_un_inverted_counterpart() {
        // shape = m/P = m (P=1). Неинвертированная: растёт 0 -> 1, противоположно invsawtooth.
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
        // Аргумент выражения не восстановлен, поставочных использований 0; ветка `default: v3 = 1.0` декомпиляции воспроизведена дословно, а не угаданная формула синуса.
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
