//! Читатель `.SKEL` — собственного формата клипов анимации `kdgame.exe`, а не `vis_mesh.dll`.
//!
//! Несмотря на имя, `.SKEL` — НЕ скелет позы привязки с иерархией родителей, а клип анимации: одна безымянная «корневая» дорожка плюс именованная дорожка на кость, каждая — пара независимо привязанных ко времени массивов ключей (поворот, позиция). Иерархия костей и поза привязки живут в парном `.SKIN` (формат — `crates/vis_mesh/recon/SKN2-FORMAT.md`); они делят кости только по имени, а не по индексу.
//!
//! Дерево вызовов читателя, снятое с `kdgame.exe` (VA, база образа `0x400000`): `sub_43BB80` (диспетчер, проверка магии) -> `sub_455D50` (бинарный разборщик, который зеркалит этот модуль) -> `sub_440200` (читатель дорожки: один раз для корневой и по разу на каждую именованную кость). `sub_43CD60`/`sub_454A40` внутри `sub_455D50` только заранее выделяют контейнеры рантайма — ни один не принимает поток, так что ни один не потребляет ни байта файла.
//!
//! Проверено побайтово: все 2461 поставочный `.SKEL` (`datavz/Animations/Anims` + `kdr_animations/Animations/anims`) разбираются точно до конца файла (`tests/model_skel.rs`).

use std::error::Error;
use std::fmt;

/// `"SKEL\0"` — 5 байт, оканчивается NUL, как у родственных магий `SKN2`/`SKIN` (`sub_43BB80` пишет ровно это в `fwrite` на обратном пути; путь чтения `strcmp`-ит 5-байтовое чтение с 4-символьным литералом `"SKEL"`, что работает лишь потому, что пятый байт — завершающий NUL).
const MAGIC: [u8; 5] = *b"SKEL\0";
/// `sub_455D50` проверяет по этому значению весь разбор (`0x8001` = 32769); оно в каждом из 2461 поставочных файлов, а запасная ветка «наследия» с нулевой магией (другая ветка `sub_43BB80`) на поставочном корпусе не встречается.
const VERSION: u32 = 0x8001;
/// Размер одного дискового ключа поворота: `f32 time` + 4 × `f32` (компоненты кватерниона, порядок на диске `x, y, z, w`; см. [`RotationKey`]).
const ROT_KEY_BYTES: usize = 20;
/// Размер одного дискового ключа позиции: `f32 time` + `f32 x, y, z`.
const POS_KEY_BYTES: usize = 16;
/// Наименьшая возможная запись кости: имя нулевой длины и два нулевых счётчика (`u32` × 3).
const MIN_BONE_RECORD_BYTES: usize = 12;

/// Один ключ поворота, как хранится на диске.
///
/// `sub_440200` в `kdgame.exe` сразу после загрузки каждого массива таких ключей делает подтверждённую, но ЗДЕСЬ НЕ воспроизведённую перестановку `x, y, z, w` в `w, x, y, z`. Тип хранит порядок диска, чтобы оставаться точной транскрипцией байтов; потребитель, которому нужен порядок движка в памяти, применяет её сам.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotationKey {
    /// Секунды. В поставочном корпусе не убывает внутри дорожки ни на одном проверенном ключе.
    pub time: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

/// Один ключ позиции, как хранится на диске.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionKey {
    /// Секунды, та же конвенция, что у [`RotationKey::time`].
    pub time: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Одна дорожка анимации: массивы ключей поворота и позиции независимых размеров. Два счётчика читаются и хранятся раздельно, потому что на 4.9% поставочных покостных дорожек они расходятся — ничто здесь не предполагает `rotation.len() == position.len()`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Track {
    pub rotation: Vec<RotationKey>,
    pub position: Vec<PositionKey>,
}

/// Дорожка одной именованной кости.
#[derive(Debug, Clone, PartialEq)]
pub struct Bone {
    /// Имя кости, например `"Bip01 L Forearm"`. ASCII в каждом поставочном файле; декодируется с потерями, чтобы модифицированное имя с не-ASCII байтами всё равно разбиралось, а не падало.
    pub name: String,
    pub track: Track,
}

/// Разобранный клип анимации `.SKEL`.
#[derive(Debug, Clone, PartialEq)]
pub struct Skel {
    /// Для разобранного [`Skel`] всегда `0x8001` — [`SkelError`] отвергает всё остальное, как `sub_455D50`.
    pub version: u32,
    /// Безымянная дорожка, читаемая один раз перед именованными костями (первый вызов `sub_440200`).
    pub root: Track,
    /// По записи на кость, в порядке файла.
    pub bones: Vec<Bone>,
}

impl Skel {
    /// Разбирает один файл `.SKEL`. `name` нужен только для сообщений об ошибках.
    pub fn parse(name: &str, bytes: &[u8]) -> Result<Self, SkelError> {
        let mut cursor = Cursor {
            name,
            bytes,
            pos: 0,
        };

        let magic = cursor.take(MAGIC.len())?;
        if magic != MAGIC {
            let mut found = [0u8; 5];
            found.copy_from_slice(magic);
            return Err(cursor.error(SkelErrorKind::BadMagic { found }));
        }

        let payload_size = cursor.u32()?;
        let expected_payload = (bytes.len() - cursor.pos) as u32;
        if payload_size != expected_payload {
            return Err(cursor.error(SkelErrorKind::PayloadSizeMismatch {
                declared: payload_size,
                actual: expected_payload,
            }));
        }

        let version = cursor.u32()?;
        if version != VERSION {
            return Err(cursor.error(SkelErrorKind::UnsupportedVersion { found: version }));
        }

        let bone_count = cursor.u32()? as usize;
        cursor.reserve(bone_count, MIN_BONE_RECORD_BYTES)?;

        let root = cursor.track()?;

        let mut bones = Vec::with_capacity(bone_count);
        for _ in 0..bone_count {
            let name = cursor.string()?;
            let track = cursor.track()?;
            bones.push(Bone { name, track });
        }

        if cursor.pos != bytes.len() {
            return Err(cursor.error(SkelErrorKind::TrailingBytes {
                at: cursor.pos,
                total: bytes.len(),
            }));
        }

        Ok(Skel {
            version,
            root,
            bones,
        })
    }
}

struct Cursor<'a> {
    name: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], SkelError> {
        if self.remaining() < n {
            return Err(self.error(SkelErrorKind::Truncated {
                at: self.pos,
                need: n,
                have: self.remaining(),
            }));
        }
        let slice = &self.bytes[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    fn u32(&mut self) -> Result<u32, SkelError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f32(&mut self) -> Result<f32, SkelError> {
        let b = self.take(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// `u32 length` + сырые байты, без NUL — строковая конвенция семейства `SKN2`.
    fn string(&mut self) -> Result<String, SkelError> {
        let len = self.u32()? as usize;
        let bytes = self.take(len)?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }

    /// Падает быстро, до выделения памяти, когда заявленное число элементов не может быть подкреплено реально оставшимися байтами: превращает битый/усечённый счётчик в чистый [`SkelErrorKind::Truncated`], а не попытку огромной аллокации.
    fn reserve(&self, count: usize, element_bytes: usize) -> Result<(), SkelError> {
        let need = count.checked_mul(element_bytes).ok_or_else(|| {
            self.error(SkelErrorKind::Truncated {
                at: self.pos,
                need: usize::MAX,
                have: self.remaining(),
            })
        })?;
        if need > self.remaining() {
            return Err(self.error(SkelErrorKind::Truncated {
                at: self.pos,
                need,
                have: self.remaining(),
            }));
        }
        Ok(())
    }

    fn rotation_key(&mut self) -> Result<RotationKey, SkelError> {
        Ok(RotationKey {
            time: self.f32()?,
            x: self.f32()?,
            y: self.f32()?,
            z: self.f32()?,
            w: self.f32()?,
        })
    }

    fn position_key(&mut self) -> Result<PositionKey, SkelError> {
        Ok(PositionKey {
            time: self.f32()?,
            x: self.f32()?,
            y: self.f32()?,
            z: self.f32()?,
        })
    }

    /// `sub_440200`: 2 × `u32` счётчика, затем столько ключей поворота, затем столько ключей позиции.
    fn track(&mut self) -> Result<Track, SkelError> {
        let rot_count = self.u32()? as usize;
        let pos_count = self.u32()? as usize;
        self.reserve(rot_count, ROT_KEY_BYTES)?;
        self.reserve(pos_count, POS_KEY_BYTES)?;

        let mut rotation = Vec::with_capacity(rot_count);
        for _ in 0..rot_count {
            rotation.push(self.rotation_key()?);
        }
        let mut position = Vec::with_capacity(pos_count);
        for _ in 0..pos_count {
            position.push(self.position_key()?);
        }
        Ok(Track { rotation, position })
    }

    fn error(&self, kind: SkelErrorKind) -> SkelError {
        SkelError {
            name: self.name.to_owned(),
            kind,
        }
    }
}

/// Причина, по которой файл `.SKEL` не удалось прочитать точно.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkelErrorKind {
    BadMagic { found: [u8; 5] },
    PayloadSizeMismatch { declared: u32, actual: u32 },
    UnsupportedVersion { found: u32 },
    Truncated { at: usize, need: usize, have: usize },
    TrailingBytes { at: usize, total: usize },
}

/// Контекстная ошибка читателя `.SKEL`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkelError {
    pub name: String,
    pub kind: SkelErrorKind,
}

impl fmt::Display for SkelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.SKEL: ", self.name)?;
        match &self.kind {
            SkelErrorKind::BadMagic { found } => {
                write!(f, "bad magic {found:02X?}, expected {MAGIC:02X?}")
            }
            SkelErrorKind::PayloadSizeMismatch { declared, actual } => write!(
                f,
                "payloadSize {declared} does not match the {actual} bytes actually following it"
            ),
            SkelErrorKind::UnsupportedVersion { found } => {
                write!(f, "unsupported version {found:#X}, expected {VERSION:#X}")
            }
            SkelErrorKind::Truncated { at, need, have } => {
                write!(
                    f,
                    "truncated at offset {at}: need {need} bytes, have {have}"
                )
            }
            SkelErrorKind::TrailingBytes { at, total } => {
                write!(f, "{} trailing bytes after offset {at}", total - at)
            }
        }
    }
}

impl Error for SkelError {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Собирает минимальный корректный `.SKEL`: пустая корневая дорожка, затем `bones`, у каждой пустая дорожка. Поля заголовка (`payloadSize`) считаются по собранному телу, чтобы тесты могли менять отдельные части, не пересчитывая байты вручную.
    fn build(bones: &[&str]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&(bones.len() as u32).to_le_bytes());
        // Пустая корневая дорожка: rotCount=0, posCount=0.
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        for name in bones {
            body.extend_from_slice(&(name.len() as u32).to_le_bytes());
            body.extend_from_slice(name.as_bytes());
            body.extend_from_slice(&0u32.to_le_bytes()); // rotCount
            body.extend_from_slice(&0u32.to_le_bytes()); // posCount
        }

        let mut file = Vec::new();
        file.extend_from_slice(&MAGIC);
        let payload_size = (4 /* version */ + body.len()) as u32;
        file.extend_from_slice(&payload_size.to_le_bytes());
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&body);
        file
    }

    #[test]
    fn reads_a_minimal_file_with_no_bones_to_exact_eof() {
        let bytes = build(&[]);
        let skel = Skel::parse("test", &bytes).expect("parse");
        assert_eq!(skel.version, VERSION);
        assert!(skel.root.rotation.is_empty());
        assert!(skel.root.position.is_empty());
        assert!(skel.bones.is_empty());
    }

    #[test]
    fn reads_bone_names_and_track_shape() {
        let bytes = build(&["Bip01 Head", "Bip01 Spine"]);
        let skel = Skel::parse("test", &bytes).expect("parse");
        assert_eq!(skel.bones.len(), 2);
        assert_eq!(skel.bones[0].name, "Bip01 Head");
        assert_eq!(skel.bones[1].name, "Bip01 Spine");
    }

    #[test]
    fn reads_rotation_and_position_keys_in_on_disk_field_order() {
        // Собранный вручную файл из одной кости с одним ключом поворота и одним ключом позиции, значения подобраны так, чтобы перестановка полей (например, x и y) была видна в проверке.
        let mut body = Vec::new();
        body.extend_from_slice(&1u32.to_le_bytes()); // boneCount
                                                     // корневая дорожка: пустая
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        // имя кости
        let name = b"Bip01 L Foot";
        body.extend_from_slice(&(name.len() as u32).to_le_bytes());
        body.extend_from_slice(name);
        // один ключ поворота: time=0.5, x=1.0, y=2.0, z=3.0, w=4.0
        body.extend_from_slice(&1u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        for value in [0.5f32, 1.0, 2.0, 3.0, 4.0] {
            body.extend_from_slice(&value.to_le_bytes());
        }
        // ключей позиции нет: пара выше — (rotCount=1, posCount=0), уже верна.

        let mut file = Vec::new();
        file.extend_from_slice(&MAGIC);
        let payload_size = (4 + body.len()) as u32;
        file.extend_from_slice(&payload_size.to_le_bytes());
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&body);

        let skel = Skel::parse("test", &file).expect("parse");
        let key = skel.bones[0].track.rotation[0];
        assert_eq!(
            key,
            RotationKey {
                time: 0.5,
                x: 1.0,
                y: 2.0,
                z: 3.0,
                w: 4.0
            }
        );
        assert!(skel.bones[0].track.position.is_empty());
    }

    #[test]
    fn reads_position_keys() {
        let mut body = Vec::new();
        body.extend_from_slice(&1u32.to_le_bytes()); // boneCount
        body.extend_from_slice(&0u32.to_le_bytes()); // root rotCount
        body.extend_from_slice(&0u32.to_le_bytes()); // root posCount
        let name = b"root_track";
        body.extend_from_slice(&(name.len() as u32).to_le_bytes());
        body.extend_from_slice(name);
        body.extend_from_slice(&0u32.to_le_bytes()); // rotCount
        body.extend_from_slice(&1u32.to_le_bytes()); // posCount
        for value in [0.25f32, 10.0, 20.0, 30.0] {
            body.extend_from_slice(&value.to_le_bytes());
        }

        let mut file = Vec::new();
        file.extend_from_slice(&MAGIC);
        let payload_size = (4 + body.len()) as u32;
        file.extend_from_slice(&payload_size.to_le_bytes());
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&body);

        let skel = Skel::parse("test", &file).expect("parse");
        let key = skel.bones[0].track.position[0];
        assert_eq!(
            key,
            PositionKey {
                time: 0.25,
                x: 10.0,
                y: 20.0,
                z: 30.0
            }
        );
    }

    #[test]
    fn a_wrong_magic_is_an_error() {
        let mut bytes = build(&[]);
        bytes[0] = b'X';
        let error = Skel::parse("test", &bytes).unwrap_err();
        assert!(matches!(error.kind, SkelErrorKind::BadMagic { .. }));
    }

    #[test]
    fn a_wrong_version_is_an_error() {
        let mut bytes = build(&[]);
        // поле версии — по смещению 9..13
        bytes[9..13].copy_from_slice(&1u32.to_le_bytes());
        let error = Skel::parse("test", &bytes).unwrap_err();
        assert_eq!(error.kind, SkelErrorKind::UnsupportedVersion { found: 1 });
    }

    /// Переписывает поле `payloadSize` (смещение 5..9) под реальную длину `bytes`, как внутренне согласован каждый из 2461 поставочных файлов. Тесты, меняющие длину файла после этой точки, используют её, чтобы искомый ими отказ (усечение, лишние байты) был первым, на который наткнётся `Skel::parse`, а не случайное несовпадение размера нагрузки.
    fn fix_payload_size(bytes: &mut [u8]) {
        let payload_size = (bytes.len() - 9) as u32;
        bytes[5..9].copy_from_slice(&payload_size.to_le_bytes());
    }

    #[test]
    fn a_wrong_payload_size_is_an_error() {
        let mut bytes = build(&[]);
        // поле payloadSize — по смещению 5..9
        bytes[5..9].copy_from_slice(&999u32.to_le_bytes());
        let error = Skel::parse("test", &bytes).unwrap_err();
        assert_eq!(
            error.kind,
            SkelErrorKind::PayloadSizeMismatch {
                declared: 999,
                actual: (bytes.len() - 9) as u32
            }
        );
    }

    #[test]
    fn a_truncated_bone_name_is_an_error_not_a_panic() {
        let mut bytes = build(&["Bip01 Head"]);
        bytes.truncate(bytes.len() - 4); // cut off the last 4 bytes of the name
        fix_payload_size(&mut bytes);
        let error = Skel::parse("test", &bytes).unwrap_err();
        assert!(matches!(error.kind, SkelErrorKind::Truncated { .. }));
    }

    #[test]
    fn a_declared_count_past_the_end_of_the_file_is_truncated_not_an_oversized_allocation() {
        // rotCount заявляет гораздо больше ключей, чем файл мог бы вместить; должно падать чисто, а не пытаться аллоцировать гигабайты.
        let mut body = Vec::new();
        body.extend_from_slice(&0u32.to_le_bytes()); // boneCount
        body.extend_from_slice(&u32::MAX.to_le_bytes()); // root rotCount: absurd
        body.extend_from_slice(&0u32.to_le_bytes()); // root posCount

        let mut file = Vec::new();
        file.extend_from_slice(&MAGIC);
        let payload_size = (4 + body.len()) as u32;
        file.extend_from_slice(&payload_size.to_le_bytes());
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&body);

        let error = Skel::parse("test", &file).unwrap_err();
        assert!(matches!(error.kind, SkelErrorKind::Truncated { .. }));
    }

    #[test]
    fn trailing_bytes_after_the_last_bone_are_an_error() {
        let mut bytes = build(&[]);
        bytes.push(0xAA);
        fix_payload_size(&mut bytes);
        let error = Skel::parse("test", &bytes).unwrap_err();
        match error.kind {
            SkelErrorKind::TrailingBytes { at, total } => {
                assert_eq!(total - at, 1);
            }
            other => panic!("expected TrailingBytes, got {other:?}"),
        }
    }

    #[test]
    fn a_non_ascii_bone_name_decodes_lossily_instead_of_failing() {
        let mut body = Vec::new();
        body.extend_from_slice(&1u32.to_le_bytes()); // boneCount
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());
        let name_bytes = [0xFF, 0xFE]; // invalid UTF-8
        body.extend_from_slice(&(name_bytes.len() as u32).to_le_bytes());
        body.extend_from_slice(&name_bytes);
        body.extend_from_slice(&0u32.to_le_bytes());
        body.extend_from_slice(&0u32.to_le_bytes());

        let mut file = Vec::new();
        file.extend_from_slice(&MAGIC);
        let payload_size = (4 + body.len()) as u32;
        file.extend_from_slice(&payload_size.to_le_bytes());
        file.extend_from_slice(&VERSION.to_le_bytes());
        file.extend_from_slice(&body);

        let skel = Skel::parse("test", &file).expect("parse");
        assert_eq!(skel.bones[0].name, "\u{FFFD}\u{FFFD}");
    }
}
