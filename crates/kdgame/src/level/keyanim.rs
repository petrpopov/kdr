//! Встроенная `KeyAnimation` размещения объекта `.mllev`: две дорожки ключей, двигающие створку двери, и выборка, которую оригинал выполняет над ними.
//!
//! Формат в файле ([ДАН], подтверждён байт в байт на хвостах поставочных `.mllev`):
//!
//! ```text
//! u32 nTrans;   nTrans × { f32 t; f32 x, y, z; }      // TransKey, 16 bytes
//! u32 nAngles;  nAngles × { f32 t; f32 w, x, y, z; }  // AngleKey,  20 bytes
//! ```
//!
//! Читатель живёт там, где разбирается запись ([`super::document`]); модуль владеет РЕЗУЛЬТАТОМ и выборкой, каждая функция привязана к оригиналу. [`KeyTracks::duration`] ≙ `DynObject::AnimDuration` (`sub_4369A0`): БОЛЕЕ ПОЗДНЕЕ из последних времён ключей двух дорожек. [`KeyTracks::sample_translation`] ≙ `sub_440100` (дизассемблирована целиком): двоичный поиск первого ключа с `t > time`; до первого ключа отвечает первый, после последнего — последний, между двумя — простой ЛИНЕЙНЫЙ lerp (`out = prev·(1−s) + next·s`, `s = (time−t0)/(t1−t0)`; `1.0` берётся из `0x68210C` = 1.0f). Сплайнов нигде нет.
//! [`KeyTracks::sample_rotation`] ≙ `sub_440010` + `sub_4B0B70`: то же зажатие по краям, а между ключами SLERP кватернионов по (w, x, y, z) — по кратчайшей дуге (отрицательное скалярное произведение инвертирует второй кватернион), и при `1 − dot ≤ 0.001` ([ДАН `0x682CE4`] = 0.001f) простые веса `(1−s, s)` БЕЗ перенормировки; иначе `ω = acos(dot)`, веса `sin((1−s)·ω)/sin(ω)` и `sin(s·ω)/sin(ω)`.
//! [`KeyTracks::sample_matrix`] ≙ `sub_4282E0`: матрица 4×4, чей блок поворота пишет из выбранного кватерниона `sub_4B0EA0` — ровно `m[0]=1−2(y²+z²), m[1]=2xy−2wz, m[2]=2xz+2wy, m[4]=2xy+2wz, m[5]=1−2(x²+z²), m[6]=2yz−2wx, m[8]=2xz−2wy, m[9]=2yz+2wx, m[10]=1−2(x²+y²)` — а перенос — выбранная позиция в элементах `12..14`. Эти биты — ТРАНСПОНИРОВАННЫЕ к `vis_mesh::quat_to_matrix` (там `m[1]=2xy+2wz`): путь DynObject и путь скиннинговых мешей конвенцию НЕ делят, а модуль воспроизводит конвенцию DynObject. Время, подаваемое сэмплерам, — `phase × duration` ([ДИЗ `0x428090`: `mulss xmm0, xmm1` перед `call 0x4282E0`], а покадровый вызывающий `sub_427EE0` сэмплирует `((u·Δ + phase) · duration)`).
//! Матрица — ПОЛНАЯ матрица детали: оригинал при сборке перезаписывает матрицу записи размещения выбранной ([ДИЗ `0x43290E`: `call 0x428090` сразу после копирования матрицы записи в `DynObject+2380`]), поэтому ключи лежат в том же (мировом) пространстве, что матрица записи, и второй композиции на этом пути нигде нет.

use vis::algebra::Matrix3;

/// Один ключ переноса: время, затем позиция. 16 байт в файле.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransKey {
    pub t: f32,
    pub pos: [f32; 3],
}

/// Один ключ поворота: время, затем кватернион как хранится (`w` ПЕРВЫМ — тот же порядок в памяти, который текстовый дамп самой `KeyAnimation` печатает последним, `sub_440FE0`). 20 байт в файле.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AngleKey {
    pub t: f32,
    /// `(w, x, y, z)`.
    pub rot: [f32; 4],
}

/// Обе дорожки одного размещения как есть.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct KeyTracks {
    pub trans: Vec<TransKey>,
    pub angles: Vec<AngleKey>,
}

impl KeyTracks {
    /// ≙ `sub_4369A0` (`[ДИЗ]`: время читается из последнего ЭЛЕМЕНТА каждого вектора, а не максимум по дорожке — ключи записаны в порядке времени): более позднее из последних времён двух дорожек, `0.0` при пустых.
    #[must_use]
    pub fn duration(&self) -> f32 {
        let trans = self.trans.last().map_or(0.0, |key| key.t);
        let angles = self.angles.last().map_or(0.0, |key| key.t);
        trans.max(angles)
    }

    /// ≙ `sub_440100`: линейная интерполяция по дорожке переноса, зажатая по первому/последнему ключу вне её.
    #[must_use]
    pub fn sample_translation(&self, time: f32) -> [f32; 3] {
        let Some(next) = self.trans.iter().find(|key| key.t > time) else {
            // После последнего ключа (или вовсе без ключей): оригинал отвечает ПОСЛЕДНИМ ключом, читая `[end-12..end]`. У пустой дорожки последнего ключа нет; нулевой ответ — собственный выбор порта для этого случая (оригинал читает неразмеченную память).
            return self.trans.last().map_or([0.0; 3], |key| key.pos);
        };
        let Some(prev) = self.trans.iter().rev().find(|key| key.t <= time) else {
            // До первого ключа: позиция первого ключа (ветка `0x440166`).
            return next.pos;
        };
        // `0x440185..0x4401F4`: s = (time - t0) / (t1 - t0), out = prev*(1-s) + next*s.
        let span = next.t - prev.t;
        let s = (time - prev.t) / span;
        [
            prev.pos[0] * (1.0 - s) + next.pos[0] * s,
            prev.pos[1] * (1.0 - s) + next.pos[1] * s,
            prev.pos[2] * (1.0 - s) + next.pos[2] * s,
        ]
    }

    /// ≙ `sub_440010` + `sub_4B0B70`: slerp по дорожке поворота, зажатый по первому/последнему ключу вне её. Отвечает `(w, x, y, z)` точно как хранится.
    #[must_use]
    pub fn sample_rotation(&self, time: f32) -> [f32; 4] {
        let Some(next) = self.angles.iter().find(|key| key.t > time) else {
            return self
                .angles
                .last()
                .map_or([1.0, 0.0, 0.0, 0.0], |key| key.rot);
        };
        let Some(prev) = self.angles.iter().rev().find(|key| key.t <= time) else {
            return next.rot;
        };
        let span = next.t - prev.t;
        let s = (time - prev.t) / span;
        slerp(prev.rot, next.rot, s)
    }

    /// ≙ `sub_4282E0`: матрица детали на `time` — поворот из [`Self::sample_rotation`] (по точным формулам элементов `sub_4B0EA0`), перенос из [`Self::sample_translation`].
    #[must_use]
    pub fn sample_matrix(&self, time: f32) -> Matrix3 {
        let [w, x, y, z] = self.sample_rotation(time);
        let (xx, yy, zz) = (x * x, y * y, z * z);
        let (xy, xz, yz) = (x * y, x * z, y * z);
        let (wx, wy, wz) = (w * x, w * y, w * z);
        let pos = self.sample_translation(time);
        Matrix3([
            1.0 - 2.0 * (yy + zz),
            2.0 * (xy - wz),
            2.0 * (xz + wy),
            0.0,
            2.0 * (xy + wz),
            1.0 - 2.0 * (xx + zz),
            2.0 * (yz - wx),
            0.0,
            2.0 * (xz - wy),
            2.0 * (yz + wx),
            1.0 - 2.0 * (xx + yy),
            0.0,
            pos[0],
            pos[1],
            pos[2],
            1.0,
        ])
    }

    /// Пусты ли обе дорожки: такой объект не несёт клипа вовсе (статичный предмет: хвост `Bench_01` в 44 байта).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.trans.is_empty() && self.angles.is_empty()
    }
}

/// ≙ `sub_4B0B70`: slerp двух кватернионов `(w, x, y, z)`. Кратчайшая дуга (отрицательное скалярное произведение инвертирует `next`); `1 − dot ≤ 0.001` ([ДАН `0x682CE4`]) откатывается на простые веса без перенормировки; иначе тригонометрические веса.
#[must_use]
fn slerp(prev: [f32; 4], mut next: [f32; 4], s: f32) -> [f32; 4] {
    let dot: f32 = prev.iter().zip(next).map(|(a, b)| a * b).sum();
    if dot < 0.0 {
        for slot in &mut next {
            *slot = -*slot;
        }
    }
    let (weight_prev, weight_next) = if 1.0 - dot.abs().min(1.0) <= 0.001 {
        // `0x4B0C50`: v12 = s, v11 остаётся 1 - s — линейные веса, без нормализации.
        (1.0 - s, s)
    } else {
        let omega = dot.abs().min(1.0).acos();
        let inverse_sin = 1.0 / omega.sin();
        (
            ((1.0 - s) * omega).sin() * inverse_sin,
            (s * omega).sin() * inverse_sin,
        )
    };
    [
        prev[0] * weight_prev + next[0] * weight_next,
        prev[1] * weight_prev + next[1] * weight_next,
        prev[2] * weight_prev + next[2] * weight_next,
        prev[3] * weight_prev + next[3] * weight_next,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Средняя ветка `sub_440100` вручную: два ключа, выборка посередине.
    #[test]
    fn translation_interpolates_linearly_between_keys() {
        let tracks = KeyTracks {
            trans: vec![
                TransKey {
                    t: 0.0,
                    pos: [1.0, 2.0, 3.0],
                },
                TransKey {
                    t: 2.0,
                    pos: [5.0, 4.0, 3.0],
                },
            ],
            angles: vec![],
        };
        assert_eq!(tracks.sample_translation(0.0), [1.0, 2.0, 3.0]);
        assert_eq!(tracks.sample_translation(1.0), [3.0, 3.0, 3.0]);
        assert_eq!(tracks.sample_translation(2.0), [5.0, 4.0, 3.0]);
        // Вне диапазона оба ответа зажимаются на краевые ключи.
        assert_eq!(tracks.sample_translation(-5.0), [1.0, 2.0, 3.0]);
        assert_eq!(tracks.sample_translation(9.0), [5.0, 4.0, 3.0]);
    }

    /// `sub_440100` никогда не экстраполирует: выбранная позиция может быть только между двумя соседними ключами (или на одном).
    #[test]
    fn translation_stays_between_the_bracketing_keys() {
        let low = [0.5_f32, 1.0, 1.5];
        let high = [3.0_f32, 2.0, 1.0];
        let tracks = KeyTracks {
            trans: vec![
                TransKey {
                    t: 0.0,
                    pos: [0.0; 3],
                },
                TransKey { t: 1.0, pos: low },
                TransKey { t: 3.0, pos: high },
            ],
            angles: vec![],
        };
        let pos = tracks.sample_translation(2.0);
        for axis in 0..3 {
            assert!(pos[axis] >= low[axis].min(high[axis]) - 1e-5);
            assert!(pos[axis] <= low[axis].max(high[axis]));
        }
    }

    /// Почти тождественная ветка `sub_4B0B70`: два РАВНЫХ кватерниона отвечают собой, а не делением на ноль в sin.
    #[test]
    fn rotation_of_identical_keys_is_the_key_itself() {
        let quat = [0.5_f32, 0.5, 0.5, 0.5];
        let tracks = KeyTracks {
            trans: vec![],
            angles: vec![
                AngleKey { t: 0.0, rot: quat },
                AngleKey { t: 1.0, rot: quat },
            ],
        };
        let [w, x, y, z] = tracks.sample_rotation(0.5);
        assert!((w - 0.5).abs() < 1e-5 && (x - 0.5).abs() < 1e-5);
        assert!((y - 0.5).abs() < 1e-5 && (z - 0.5).abs() < 1e-5);
    }

    /// Правило кратчайшей дуги `sub_4B0B70`: отрицательное скалярное произведение инвертирует второй кватернион, поэтому slerp от `q` к `-q` отвечает `q` при любом параметре, а не крутит длинным путём к той же ориентации.
    #[test]
    fn rotation_takes_the_short_arc_to_the_negated_quaternion() {
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let quat = [s, 0.0, 0.0, s];
        let negated = quat.map(|value| -value);
        let tracks = KeyTracks {
            trans: vec![],
            angles: vec![
                AngleKey { t: 0.0, rot: quat },
                AngleKey {
                    t: 1.0,
                    rot: negated,
                },
            ],
        };
        for &t in &[0.25_f32, 0.5, 0.75] {
            let [w, x, y, z] = tracks.sample_rotation(t);
            assert!(
                w > 0.0 && z > 0.0 && x.abs() < 1e-4 && y.abs() < 1e-4,
                "t={t}: [{w} {x} {y} {z}] must stay on the short arc"
            );
        }
    }

    /// Четверть оборота вокруг Z, записанная по точным формулам `sub_4B0EA0`, должна выйти этим оборотом на концах дорожки и оставаться единичной между ними.
    #[test]
    fn matrix_rotation_block_matches_the_quaternion() {
        // (w, x, y, z) = (cos45, 0, 0, sin45): поворот на +90° вокруг Z. Конвенция матрицы DynObject — `sub_4B0EA0` оригинала, транспонированная к `vis_mesh::quat_to_matrix`, поэтому направление (1,0) уходит в (0,-1,0) для ROW-векторного преобразования, которое применяет конвейер порта.
        let (c, s) = (0.5_f32.sqrt(), 0.5_f32.sqrt());
        let tracks = KeyTracks {
            trans: vec![TransKey {
                t: 0.0,
                pos: [7.0, 8.0, 9.0],
            }],
            angles: vec![
                AngleKey {
                    t: 0.0,
                    rot: [1.0, 0.0, 0.0, 0.0],
                },
                AngleKey {
                    t: 1.0,
                    rot: [c, 0.0, 0.0, s],
                },
            ],
        };
        let start = tracks.sample_matrix(0.0);
        assert_eq!(
            start.0[12..15],
            [7.0, 8.0, 9.0],
            "translation from the track"
        );
        assert_eq!(start.0[3], 0.0, "affine last column, top");
        assert_eq!(start.0[15], 1.0, "affine last column, bottom");
        let mid = tracks.sample_matrix(0.5);
        let [w, _, _, z] = tracks.sample_rotation(0.5);
        // Slerp на полпути: 45° вокруг Z. Знаки `sub_4B0EA0`: m[1]=2xy-2wz (здесь отрицателен), m[4]=2xy+2wz (положителен).
        let expected_c = (w * w - z * z).abs();
        let expected_s = (2.0 * w * z).abs();
        assert!((mid.0[0] - expected_c).abs() < 1e-4, "m[0] {}", mid.0[0]);
        assert!((mid.0[1] + expected_s).abs() < 1e-4, "m[1] {}", mid.0[1]);
        assert!((mid.0[4] - expected_s).abs() < 1e-4, "m[4] {}", mid.0[4]);
    }

    /// ≙ `sub_4369A0`: длительность — более позднее из двух последних времён ключей.
    #[test]
    fn duration_is_the_later_of_the_two_tracks() {
        let tracks = KeyTracks {
            trans: vec![
                TransKey {
                    t: 0.0,
                    pos: [0.0; 3],
                },
                TransKey {
                    t: 100.0 / 30.0,
                    pos: [1.0; 3],
                },
            ],
            angles: vec![
                AngleKey {
                    t: 0.0,
                    rot: [1.0, 0.0, 0.0, 0.0],
                },
                AngleKey {
                    t: 2.0,
                    rot: [1.0, 0.0, 0.0, 0.0],
                },
            ],
        };
        assert_eq!(tracks.duration(), 100.0 / 30.0);
        assert!(KeyTracks::default().duration() == 0.0);
        assert!(KeyTracks::default().is_empty());
    }
}
