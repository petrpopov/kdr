//! Декодер Bink Audio (wiki multimedia.cx «Bink Audio»).
//!
//! Пакет дорожки в кадре: 4 байта числа сэмплов, дальше блоки, каждый выровнен на 32 бита.
//! Блок на канал: два первых коэффициента — «плавающие» 29-битные числа (5 бит порядок, 23 бита
//! мантисса, знак), затем по 8 бит на полосу множителя `10^(0.0664·min(v,95))`, затем
//! коэффициенты сериями: флаг серии (1 — длина из [`tables::AUDIO_RLE`] ×8, 0 — 8), 4 бита
//! ширины, у ненулевой ширины по значению на коэффициент + знак у ненулевого. Обратное
//! преобразование — DCT-III или вещественное обратное ДПФ (флаг 0x1000 дорожки), и
//! перекрытие с прошлым блоком на 1/16 длины линейной сменой весов.
//!
//! У вещественного ДПФ стерео идёт ОДНИМ потоком уже чередующихся сэмплов (Л, П, Л, …),
//! длина блока удваивается. У DCT каждый канал — свой блок.
//!
//! {ДАН}: в роликах игр встречаются три вида дорожек — `0xE000` (стерео, ДПФ, 44100 и 22050),
//! `0x7000` (стерео, DCT) и `0x5000` (моно, DCT, 22050). Масштаб выхода и длины блоков
//! {ВЫВ, сверено эталоном `tests/reference.rs`}.

// Цифровая обработка сигнала: индексы — номера сэмплов/гармоник, циклы по ним читаются прямее.
#![allow(clippy::needless_range_loop)]

use crate::bits::BitReader;
use crate::container::{AudioTrack, Error, Result};
use crate::tables;

/// Декодер одной дорожки. Выход — чередующиеся `f32` в диапазоне ±1.
pub struct AudioDecoder {
    sample_rate: u32,
    out_channels: usize,
    /// Число преобразуемых «каналов»: у ДПФ всегда 1 (стерео уже чередуется в блоке).
    channels: usize,
    use_dct: bool,
    frame_len: usize,
    overlap: usize,
    bands: Vec<usize>,
    quant_table: [f32; 96],
    root: f32,
    prev: Vec<Vec<f32>>,
    first: bool,
    fft: Fft,
    coeffs: Vec<Vec<f32>>,
}

impl AudioDecoder {
    pub fn new(track: &AudioTrack) -> Result<Self> {
        let rate = track.sample_rate;
        let out_channels = track.channels() as usize;
        if rate == 0 {
            return Err(Error::Corrupt("частота звука 0".into()));
        }
        let use_dct = track.uses_dct();
        let mut bits = if rate < 22050 {
            9
        } else if rate < 44100 {
            10
        } else {
            11
        };
        let (channels, eff_rate) = if use_dct {
            (out_channels, rate)
        } else {
            // ДПФ: стерео — один поток вдвое длиннее с удвоенной «частотой».
            if out_channels == 2 {
                bits += 1;
            }
            (1, rate * out_channels as u32)
        };
        let frame_len = 1usize << bits;
        let overlap = frame_len / 16;
        let half_rate = eff_rate.div_ceil(2);
        // Общий масштаб: выход в ±1 при 16-битном исходнике {ВЫВ, сверено эталоном: у обоих
        // преобразований один и тот же множитель 2/√N}.
        let root = 2.0 / ((frame_len as f32).sqrt() * 32768.0);
        let quant_table = std::array::from_fn(|i| (i as f32 * 0.152_891_64_f32).exp() * root);
        // Полосы: 1 + столько критических частот, сколько ниже половины частоты.
        let mut nbands = 1;
        while nbands < 25 {
            match tables::CRITICAL_FREQS.get(nbands - 1) {
                Some(&f) if half_rate <= f => break,
                None => break,
                _ => nbands += 1,
            }
        }
        let mut bands = Vec::with_capacity(nbands + 1);
        bands.push(2);
        for i in 1..nbands {
            bands.push(
                ((tables::CRITICAL_FREQS[i - 1] as usize * frame_len) / half_rate as usize) & !1,
            );
        }
        bands.push(frame_len);
        Ok(Self {
            sample_rate: rate,
            out_channels,
            channels,
            use_dct,
            frame_len,
            overlap,
            bands,
            quant_table,
            root,
            prev: vec![vec![0.0; overlap]; channels],
            first: true,
            fft: Fft::new(if use_dct { frame_len * 2 } else { frame_len }),
            coeffs: vec![vec![0.0; frame_len]; channels],
        })
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.out_channels as u16
    }

    /// Декодировать пакет дорожки из кадра (с 4 байтами числа сэмплов в начале), дописав
    /// чередующиеся сэмплы в `out`.
    pub fn decode_packet(&mut self, packet: &[u8], out: &mut Vec<f32>) -> Result<()> {
        if packet.len() < 4 {
            return Ok(());
        }
        let mut br = BitReader::new(&packet[4..]);
        while br.left() > 0 {
            self.decode_block(&mut br, out);
            br.align32();
            if br.overrun() {
                return Err(Error::Corrupt("пакет звука кончился посреди блока".into()));
            }
        }
        Ok(())
    }

    fn read_float(br: &mut BitReader) -> f32 {
        let power = br.read(5) as i32;
        let mant = br.read(23) as f32;
        let f = mant * (2.0f32).powi(power - 23);
        if br.bit() {
            -f
        } else {
            f
        }
    }

    fn decode_block(&mut self, br: &mut BitReader, out: &mut Vec<f32>) {
        if self.use_dct {
            br.skip(2);
        }
        let mut quant = [0f32; 26];
        for ch in 0..self.channels {
            let coeffs = &mut self.coeffs[ch];
            coeffs[0] = Self::read_float(br) * self.root;
            coeffs[1] = Self::read_float(br) * self.root;
            let nb = self.bands.len() - 1;
            for q in quant.iter_mut().take(nb) {
                *q = self.quant_table[(br.read(8) as usize).min(95)];
            }
            let mut k = 0usize;
            let mut q = quant[0];
            let mut i = 2usize;
            while i < self.frame_len {
                let j = if br.bit() {
                    i + tables::AUDIO_RLE[br.read(4) as usize] as usize * 8
                } else {
                    i + 8
                };
                let j = j.min(self.frame_len);
                let width = br.read(4);
                if width == 0 {
                    coeffs[i..j].fill(0.0);
                    i = j;
                    while self.bands[k] < i {
                        q = quant[k];
                        k += 1;
                    }
                } else {
                    while i < j {
                        if self.bands[k] == i {
                            q = quant[k];
                            k += 1;
                        }
                        let c = br.read(width);
                        coeffs[i] = if c == 0 {
                            0.0
                        } else if br.bit() {
                            -q * c as f32
                        } else {
                            q * c as f32
                        };
                        i += 1;
                    }
                }
                if br.overrun() {
                    break;
                }
            }
            if self.use_dct {
                self.fft.dct3(coeffs);
            } else {
                self.fft.inverse_rdft(coeffs);
            }
        }
        // Перекрытие с хвостом прошлого блока: веса меняются линейно по ЧЕРЕДУЮЩЕМУСЯ номеру
        // сэмпла (у DCT-стерео шаг весов — число каналов).
        let count = self.overlap * self.channels;
        for ch in 0..self.channels {
            let cur = &mut self.coeffs[ch];
            if !self.first {
                let mut j = ch;
                for i in 0..self.overlap {
                    cur[i] =
                        (self.prev[ch][i] * (count - j) as f32 + cur[i] * j as f32) / count as f32;
                    j += self.channels;
                }
            }
            self.prev[ch].copy_from_slice(&cur[self.frame_len - self.overlap..]);
        }
        self.first = false;
        let n = self.frame_len - self.overlap;
        if self.channels == 1 {
            out.extend_from_slice(&self.coeffs[0][..n]);
        } else {
            out.reserve(n * self.channels);
            for i in 0..n {
                for ch in 0..self.channels {
                    out.push(self.coeffs[ch][i]);
                }
            }
        }
    }
}

/// Комплексное БПФ по основанию 2 и два нужных звуку преобразования поверх него.
struct Fft {
    n: usize,
    /// e^{+2πik/n}, k < n/2.
    twiddle: Vec<(f32, f32)>,
    rev: Vec<usize>,
    buf: Vec<(f32, f32)>,
}

impl Fft {
    fn new(n: usize) -> Self {
        assert!(n.is_power_of_two() && n >= 2);
        let bits = n.trailing_zeros();
        let twiddle = (0..n / 2)
            .map(|k| {
                let a = 2.0 * std::f64::consts::PI * k as f64 / n as f64;
                (a.cos() as f32, a.sin() as f32)
            })
            .collect();
        let rev = (0..n)
            .map(|i| i.reverse_bits() >> (usize::BITS - bits))
            .collect();
        Self {
            n,
            twiddle,
            rev,
            buf: vec![(0.0, 0.0); n],
        }
    }

    /// На месте: `buf[m] = Σ_k buf[k]·e^{+2πikm/n}` (без нормировки).
    fn inverse_in_place(&mut self) {
        let n = self.n;
        for i in 0..n {
            let j = self.rev[i];
            if i < j {
                self.buf.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let step = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..len / 2 {
                    let (wr, wi) = self.twiddle[k * step];
                    let (ar, ai) = self.buf[start + k];
                    let (br, bi) = self.buf[start + k + len / 2];
                    let (tr, ti) = (br * wr - bi * wi, br * wi + bi * wr);
                    self.buf[start + k] = (ar + tr, ai + ti);
                    self.buf[start + k + len / 2] = (ar - tr, ai - ti);
                }
            }
            len <<= 1;
        }
    }

    /// DCT-III длины `N = n/2`: `y[m] = Σ_k x[k]·cos(πk(2m+1)/2N)`, через комплексное
    /// преобразование вдвое большей длины.
    fn dct3(&mut self, x: &mut [f32]) {
        let len = x.len();
        debug_assert_eq!(len * 2, self.n);
        for k in 0..self.n {
            self.buf[k] = if k < len {
                let a = std::f64::consts::PI * k as f64 / (2 * len) as f64;
                (x[k] * a.cos() as f32, x[k] * a.sin() as f32)
            } else {
                (0.0, 0.0)
            };
        }
        self.inverse_in_place();
        for m in 0..len {
            x[m] = self.buf[m].0;
        }
    }

    /// Обратное вещественное ДПФ длины `n`. Вход упакован: `x[0]` — нулевая гармоника,
    /// `x[1]` — гармоника n/2, далее пары (Re, Im) гармоник 1..n/2. Выход:
    /// `y[m] = ½·(X0 + (−1)^m·X_{n/2}) + Σ_{k=1}^{n/2−1} (Re X_k·cos + Im X_k·sin)(2πkm/n)`
    /// (знак при мнимой части {ВЫВ, сверено эталоном}).
    fn inverse_rdft(&mut self, x: &mut [f32]) {
        let n = self.n;
        debug_assert_eq!(x.len(), n);
        self.buf[0] = (x[0] * 0.5, 0.0);
        self.buf[n / 2] = (x[1] * 0.5, 0.0);
        for k in 1..n / 2 {
            let (re, im) = (x[2 * k] * 0.5, x[2 * k + 1] * 0.5);
            self.buf[k] = (re, -im);
            self.buf[n - k] = (re, im);
        }
        self.inverse_in_place();
        for m in 0..n {
            x[m] = self.buf[m].0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dct3_matches_the_direct_sum() {
        let n = 64;
        let mut fft = Fft::new(n * 2);
        let x: Vec<f32> = (0..n).map(|i| ((i * 37 % 11) as f32 - 5.0) / 3.0).collect();
        let mut y = x.clone();
        fft.dct3(&mut y);
        for m in 0..n {
            let direct: f64 = (0..n)
                .map(|k| {
                    x[k] as f64
                        * (std::f64::consts::PI * k as f64 * (2 * m + 1) as f64 / (2 * n) as f64)
                            .cos()
                })
                .sum();
            assert!(
                (y[m] as f64 - direct).abs() < 1e-3,
                "m={m}: {} vs {direct}",
                y[m]
            );
        }
    }

    #[test]
    fn rdft_inverse_matches_the_direct_sum() {
        let n = 32;
        let mut fft = Fft::new(n);
        let x: Vec<f32> = (0..n).map(|i| ((i * 13 % 7) as f32 - 3.0) / 2.0).collect();
        let mut y = x.clone();
        fft.inverse_rdft(&mut y);
        for m in 0..n {
            let mut s = 0.5 * (x[0] as f64 + if m % 2 == 0 { x[1] } else { -x[1] } as f64);
            for k in 1..n / 2 {
                let a = 2.0 * std::f64::consts::PI * (k * m) as f64 / n as f64;
                s += x[2 * k] as f64 * a.cos() + x[2 * k + 1] as f64 * a.sin();
            }
            assert!((y[m] as f64 - s).abs() < 1e-3, "m={m}: {} vs {s}", y[m]);
        }
    }

    #[test]
    fn frame_lengths_follow_rate_and_transform() {
        let t = |rate, flags| {
            AudioDecoder::new(&AudioTrack {
                sample_rate: rate,
                flags,
                id: 0,
            })
            .unwrap()
        };
        assert_eq!(t(44100, 0x7000).frame_len, 2048);
        assert_eq!(t(22050, 0x5000).frame_len, 1024);
        assert_eq!(t(44100, 0xE000).frame_len, 4096);
        assert_eq!(t(22050, 0xE000).frame_len, 2048);
    }
}
