//! Пролёты камеры уровня: текстовый файл `models/<уровень>.cameras`.
//!
//! Читатели оригиналов — ОДИН формат по одному пути: kdgame `sub_41E3F0` (`{ДИЗ}` строки `"models/"`
//! и `".cameras"`, зовётся из загрузки уровня `sub_41EF70`), `game.exe` 1.8 `sub_4A5370`. Файлы
//! есть только у 1.8 (`models.pak`: `h_house`, `prison`); у ремастера и ВЗ их нет — нет файла, нет
//! пролётов, тихо (`sub_41E3F0`: `if (file && file->size)`).
//!
//! ```text
//! Cameras Number:1
//! Camera01
//! Angles Keys:5
//! Trans Keys:5
//! 0[-0.303759 -0.0356422 -0.110953 0.945595]1.5[…]…      ← n ключей поворота t[a b c d]
//! 0[8.89793 52.1773 10.0541]1.5[28.544 52.1773 10.0541]… ← m ключей места t[x y z]
//! ```
//!
//! `{ДИЗ}` разбор ключей `sub_440380` (kdgame): `ignore(12)` (`"Angles Keys:"`), `>> n`,
//! `ignore(11)` (`"Trans Keys:"`), `>> m`; ключ поворота — `>> t`, `ignore(1)` (`[`), `>> a >> b >>
//! c >> d`, `ignore(1)` (`]`), затем `sub_4B0680(q, d, a, b, c)` (`0x440484..0x44048E`: `d` уходит
//! первым аргументом): **в файле `x y z w`, в памяти `(w, x, y, z)`**. `game.exe` `sub_5BECA0`
//! делает то же (`0x5BED90..0x5BEDF2`: в `[eax]` ложится четвёртое прочитанное число). Ключ места —
//! `>> t`, `[`, `>> x >> y >> z`, `]`. Оба трека — вставка с сохранением порядка времени
//! (`lower_bound`), ключ с уже занятым временем отбрасывается (`{ДИЗ}` `0x440546..0x440581` для
//! места; `{ПСК}` `sub_4411D0` для поворота). Имя камеры — строка целиком, в нижнем регистре
//! (`tolower` в `sub_41E3F0`), ключ карты уровня.
//!
//! Смысл кватерниона — `{ПСК}` `Cameraman` `sub_4C65B0`: базис камеры (столбцы «вправо, вверх,
//! −вперёд») → кватернион (`sub_4B09C0`) → `w = −w` → в трек; обратно — `w = −w` и поворот
//! `(0, 0, −1)` (`sub_4B07C0`, `0x6F3B78..80` = `(0, 0, 1)` с минусом). Порт делает это в
//! [`CameraTrack::forward`].
//!
//! Терпимость `{ВЫВ ПОРТА}`: оригинал читает потоком с фиксированными пропусками, порт — по
//! лексемам (метки ищутся по тексту, `\r` не мешает). Битый файл даёт ошибку, а не мусор.

use super::keyanim::{AngleKey, KeyTracks, TransKey};
use std::collections::BTreeMap;
use std::fmt;

/// Логический путь файла пролётов уровня (`sub_41E3F0`: `"models/" + имя + ".cameras"`).
#[must_use]
pub fn logical_path(level: &str) -> String {
    format!("models/{level}.cameras")
}

/// Один пролёт: два трека как у `KeyAnimation` (≙ `sub_43FF30`), времена в секундах от нуля.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CameraTrack {
    pub keys: KeyTracks,
}

impl CameraTrack {
    /// Длина пролёта ≙ `CamSplineAct::start` `sub_631F90`: более позднее из последних времён двух
    /// треков.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn duration(&self) -> f32 {
        self.keys.duration()
    }

    /// Глаз камеры на `time` (`sub_440100`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn position(&self, time: f32) -> [f32; 3] {
        self.keys.sample_translation(time)
    }

    /// Направление взгляда на `time`: кватернион трека (`sub_440010`), `w = −w`, поворот
    /// `(0, 0, −1)` — `{ПСК sub_4C65B0}` хвост (`v45[0] = −v45[0]; sub_4B07C0(q, out, −(0,0,1))`);
    /// `{ДАН}` только так у всех ключей prison и h_house «верх» камеры над горизонтом.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn forward(&self, time: f32) -> [f32; 3] {
        let [w, x, y, z] = self.keys.sample_rotation(time);
        forward_of([-w, x, y, z])
    }
}

/// `R(q)·(0, 0, −1)` по формулам `sub_4B07C0` (`q` = `(w, x, y, z)`): минус третий столбец матрицы.
#[must_use]
pub fn forward_of(q: [f32; 4]) -> [f32; 3] {
    let [w, x, y, z] = q;
    [
        -(2.0 * (x * z + w * y)),
        -(2.0 * (y * z - w * x)),
        -(1.0 - 2.0 * (x * x + y * y)),
    ]
}

/// Все пролёты уровня по имени в нижнем регистре.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelCameras {
    pub by_name: BTreeMap<String, CameraTrack>,
}

impl LevelCameras {
    /// Пролёт по имени без учёта регистра (ключ карты — нижний регистр).
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&CameraTrack> {
        self.by_name.get(&name.to_ascii_lowercase())
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

/// Почему файл не разобран.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CamerasError {
    pub what: String,
}

impl fmt::Display for CamerasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, ".cameras: {}", self.what)
    }
}

impl std::error::Error for CamerasError {}

fn fail(what: impl Into<String>) -> CamerasError {
    CamerasError { what: what.into() }
}

/// Курсор по тексту файла.
struct Cursor<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn skip_ws(&mut self) {
        let rest = &self.text[self.pos..];
        self.pos += rest.len() - rest.trim_start().len();
    }

    /// Пропустить метку вида `Angles Keys:` (`ignore(n)` оригинала).
    fn label(&mut self, label: &str) -> Result<(), CamerasError> {
        self.skip_ws();
        if self.text[self.pos..].starts_with(label) {
            self.pos += label.len();
            Ok(())
        } else {
            Err(fail(format!(
                "ожидалась метка {label:?} на байте {}",
                self.pos
            )))
        }
    }

    fn punct(&mut self, ch: char) -> Result<(), CamerasError> {
        self.skip_ws();
        if self.text[self.pos..].starts_with(ch) {
            self.pos += ch.len_utf8();
            Ok(())
        } else {
            Err(fail(format!("ожидался {ch:?} на байте {}", self.pos)))
        }
    }

    /// Число до пробела, `[` или `]` (`operator>>` потока).
    fn number<T: std::str::FromStr>(&mut self) -> Result<T, CamerasError> {
        self.skip_ws();
        let rest = &self.text[self.pos..];
        let len = rest
            .find(|c: char| c.is_whitespace() || c == '[' || c == ']')
            .unwrap_or(rest.len());
        let token = &rest[..len];
        let value = token
            .parse::<T>()
            .map_err(|_| fail(format!("не число {token:?} на байте {}", self.pos)))?;
        self.pos += len;
        Ok(value)
    }

    /// Остаток строки (`getline`), без `\r`.
    fn line(&mut self) -> &'a str {
        self.skip_ws();
        let rest = &self.text[self.pos..];
        let len = rest.find('\n').unwrap_or(rest.len());
        self.pos += len;
        rest[..len].trim_end_matches('\r')
    }
}

/// Вставка ключа с сохранением порядка времени; ключ с уже занятым временем отбрасывается
/// (`lower_bound` + `if (it == end || it->t != t) insert`).
fn insert_sorted<T>(keys: &mut Vec<T>, key: T, time_of: impl Fn(&T) -> f32) {
    let t = time_of(&key);
    let at = keys.partition_point(|k| time_of(k) < t);
    if keys.get(at).is_some_and(|k| time_of(k) == t) {
        return;
    }
    keys.insert(at, key);
}

/// Разобрать файл пролётов (байты CP1251/ASCII).
pub fn parse(bytes: &[u8]) -> Result<LevelCameras, CamerasError> {
    let text = String::from_utf8_lossy(bytes);
    let mut cur = Cursor {
        text: &text,
        pos: 0,
    };
    cur.label("Cameras Number:")?;
    let count: usize = cur.number()?;
    let mut out = LevelCameras::default();
    for _ in 0..count {
        let name = cur.line().trim().to_ascii_lowercase();
        if name.is_empty() {
            return Err(fail("пустое имя камеры"));
        }
        cur.label("Angles Keys:")?;
        let angles: usize = cur.number()?;
        cur.label("Trans Keys:")?;
        let trans: usize = cur.number()?;
        let mut keys = KeyTracks::default();
        for _ in 0..angles {
            let t: f32 = cur.number()?;
            cur.punct('[')?;
            let a: f32 = cur.number()?;
            let b: f32 = cur.number()?;
            let c: f32 = cur.number()?;
            let d: f32 = cur.number()?;
            cur.punct(']')?;
            // В файле `x y z w`, в памяти `(w, x, y, z)` — `sub_4B0680(q, d, a, b, c)`.
            insert_sorted(
                &mut keys.angles,
                AngleKey {
                    t,
                    rot: [d, a, b, c],
                },
                |k| k.t,
            );
        }
        for _ in 0..trans {
            let t: f32 = cur.number()?;
            cur.punct('[')?;
            let x: f32 = cur.number()?;
            let y: f32 = cur.number()?;
            let z: f32 = cur.number()?;
            cur.punct(']')?;
            insert_sorted(&mut keys.trans, TransKey { t, pos: [x, y, z] }, |k| k.t);
        }
        out.by_name.insert(name, CameraTrack { keys });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Начало `models/prison.cameras` 1.8 (`models.pak`), два ключа из пяти.
    const PRISON_HEAD: &str = "Cameras Number:1\nCamera01\nAngles Keys:2\nTrans Keys:2\n\
        0[-0.303759 -0.0356422 -0.110953 0.945595]1.5[-0.312272 -0.0642475 -0.191006 0.928373]\n\
        0[8.89793 52.1773 10.0541]1.5[28.544 52.1773 10.0541]\n";

    #[test]
    fn the_file_quaternion_is_x_y_z_w_and_lands_w_first() {
        let cameras = parse(PRISON_HEAD.as_bytes()).unwrap();
        let track = cameras.get("Camera01").unwrap();
        assert_eq!(
            track.keys.angles[0].rot,
            [0.945_595, -0.303_759, -0.035_642_2, -0.110_953]
        );
        assert_eq!(track.keys.trans[1].pos, [28.544, 52.1773, 10.0541]);
        assert!((track.duration() - 1.5).abs() < 1e-6);
    }

    /// Камера пролёта стоит прямо (вверх смотрит её «верх»), а взгляд — вниз: так выходит только при
    /// `w = −w` перед поворотом `(0,0,−1)`. Без смены знака «верх» уходил бы под горизонт
    /// (`z < 0`), а взгляд у всех пяти ключей prison был бы строго вдоль `−Y`.
    #[test]
    fn the_engine_flips_w_before_rotating_minus_z() {
        let cameras = parse(PRISON_HEAD.as_bytes()).unwrap();
        let track = cameras.get("camera01").unwrap();
        let f = track.forward(0.0);
        assert!(f[2] < -0.7, "взгляд вниз: {f:?}");
        assert!(f[1] > 0.5, "к середине тюрьмы (+Y): {f:?}");
        let len = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt();
        assert!((len - 1.0).abs() < 1e-3);
    }

    #[test]
    fn crlf_and_unsorted_keys_are_tolerated_and_duplicates_dropped() {
        let text = "Cameras Number:1\r\nCam\r\nAngles Keys:2\r\nTrans Keys:3\r\n\
            1[0 0 0 1]0[0 0 0 1]\r\n2[3 3 3]0[1 1 1]0[9 9 9]\r\n";
        let cameras = parse(text.as_bytes()).unwrap();
        let track = cameras.get("CAM").unwrap();
        let times: Vec<f32> = track.keys.trans.iter().map(|k| k.t).collect();
        assert_eq!(times, [0.0, 2.0]);
        assert_eq!(track.keys.trans[0].pos, [1.0, 1.0, 1.0]);
        assert_eq!(track.keys.angles[0].t, 0.0);
    }

    #[test]
    fn a_broken_file_is_an_error_not_garbage() {
        assert!(parse(b"Cameras Number:1\nCam\nAngles Keys:1\nTrans Keys:0\n0[1 2 3]\n").is_err());
        assert!(parse(b"garbage").is_err());
        assert!(parse(b"Cameras Number:0\n").unwrap().is_empty());
    }
}
