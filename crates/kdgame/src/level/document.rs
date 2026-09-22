//! Exact reader for the outer recursive `.mllev` archive.
//!
//! `root/general/shared/mesh/<n>` holds reusable asset repositories.  Rendered static geometry
//! instead comes from the declared `root/transient/floors/*/basis/mesh` payloads; neither class
//! of repository is discovered by scanning the enclosing level file for a magic tag.

use super::basis::BasisGeometry;
use super::lightmap::LightmapAtlas;
use mll_core::io::IbinStream;
use mll_core::text::decode_cp1251;
use std::error::Error;
use std::fmt;
use std::ops::Range;
use storage::registry::Registry;
use storage::{Repository, StorageError};
use vis::algebra::Matrix3;
use vis_mesh::mesh::{Mesh, MASCE_TAG};

/// Волна 2 (сток ВЗ): обе версии внешнего архива, которые несёт стоковая поставка.
/// 1.0 — пять карт КДР-эры (`c_road44`, `pd_5floor*`); 1.1 — двенадцать карт ВЗ:ПИ
/// (`academy`, `metro`, …). Разбор probe'а `docs/audit/probes/2026-09-22-mllev-10-vs-11.py`:
/// фрейминг (имя-CStr, kind, payload, count — рекурсивно) у обеих версий ИДЕНТИЧЕН
/// (оба представителя проходятся ровно до EOF), внутренний формат `general/basis`
/// тоже; единственное ФОРМАТНОЕ различие — 1.1 не пишет `root/transient` вовсе.
const ARCHIVE_VERSIONS: [(u32, u32); 2] = [(1, 0), (1, 1)];
const MAX_DEPTH: usize = 256;
/// Corpus maximum is 788 archive nodes/map; 8192 leaves more than tenfold headroom.
const MAX_ENTRIES: usize = 8_192;
/// Names in shipped maps are short; 4 KiB allows modded names without unbounded allocations.
const MAX_NAME_BYTES: usize = 4 * 1024;
/// Sum of display paths across all SectionRecords; 8 MiB is far above the shipped corpus.
const MAX_TOTAL_PATH_BYTES: usize = 8 * 1024 * 1024;
const MIN_ENTRY_BYTES: usize = 13; // empty name + kind + payload_size + child_count
const MAX_OBJECT_PROPERTIES: usize = 4 * 1024;
/// The archive leaf holding the level's primary render geometry (load step 7, `sub_418890`).
const BASIS_PATH: &str = "root/general/basis/dat";
/// The archive leaf holding the baked lightmap atlas (load step 14, `sub_41E040`).
const LIGHTMAP_PATH: &str = "root/general/lightmap/dat";
/// The smallest trailing record that can hold the static prefix: `u32` mesh index, a 4x4 matrix,
/// and the 44 bytes that follow it in the narrowest shipped form. See [`ObjectPlacement`] for the
/// corpus measurement behind treating this as a MINIMUM rather than an exact size.
const STATIC_OBJECT_MIN_REMAINDER_BYTES: usize = 112;

/// A parsed named entry, including generic/deferred sections that M2 intentionally does not activate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionRecord {
    /// Lossy display path, rooted at `root`; use `name_bytes` for exact identity.
    pub path: String,
    /// Exact raw C-string bytes for this entry name (without its NUL terminator).
    pub name_bytes: Vec<u8>,
    /// The outer archive version inherited by the entry.
    pub version: (u32, u32),
    /// Declared direct-child count.
    pub count: u32,
    /// Full entry byte range, including its recursively framed children.
    pub range: Range<usize>,
}

/// A `general/floors/*/object/*` placement: which shared mesh, and where.
///
/// After the property C-strings every entry begins with the same `u32` mesh index plus a 4x4
/// row-vector world matrix; whatever follows is runtime behavior this port does not model yet.
/// M2 originally required the remainder to be EXACTLY 112 bytes, which silently discarded every
/// entry carrying such behavior -- **464 of the corpus's 3420 placements, 13.6%**, concentrated on
/// a few maps (`reactor` 58%, `dock` 45%, `stone_park` 33%).
///
/// Widening it to "at least 112 bytes, read the prefix, ignore the tail" is not a guess: with the
/// wider rule all 3420 placements across all 32 shipped maps parse, every mesh index lands in
/// range (an out-of-range one is a hard error here, so this is a real check, not an assumption),
/// and **all 3420 matrices have an exact `(0, 0, 0, 1)` last column** -- the row-vector affine
/// invariant, which arbitrary bytes reinterpreted as 16 floats would not satisfy.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectPlacement {
    /// Exact archive display path, including the object entry name.
    pub path: String,
    /// Direct index into [`LevelDocument::shared_meshes`], not the object entry's name.
    pub shared_mesh_index: usize,
    /// Row-vector world transform decoded from the static prefix.
    pub world: Matrix3,
    /// ⭐ KDR-90/KDR-97: ПОЛНЫЕ дорожки ключей детали — перемещение и поворот
    /// (`level::keyanim::KeyTracks`). Дорожки лежат прямо в записи объекта ПОСЛЕ матрицы
    /// ([ДАН], прибавка 2026-09-05 в `docs/audit/recon-door-animation.md`):
    /// `u32 nTrans; nTrans × {f32 t; f32 x, y, z}`; `u32 nAngles;
    /// nAngles × {f32 t; f32 w, x, y, z}`. Выборка ключей — методы `KeyTracks`
    /// (`sub_440100`/`sub_440010`/`sub_4282E0`), длительность — `KeyTracks::duration`
    /// (`sub_4369A0`); пустые дорожки дают `0.0`.
    pub anim: super::keyanim::KeyTracks,
    /// The record's property strings, in archive order.
    ///
    /// M2 read past these because a renderer needs none of them. They are what makes an object an
    /// object rather than scenery: `Name` is the editor identity the tactical `.grid` addresses
    /// (`ManObjName:Door4` ↔ `Name=Door4`), and `crushtype`/`hitpoints`/`box_size` describe
    /// behaviour. Kept verbatim — including duplicate or unknown keys — so a consumer decides what
    /// a key means, not the reader.
    pub properties: Vec<(String, String)>,
}

impl ObjectPlacement {
    /// First value for a property key, or `None`. Keys are compared exactly, as the archive
    /// spells them.
    #[must_use]
    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// The editor identity a `.grid` property block references through `ManObjName`/`HeightObjName`.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.property("Name")
    }

    /// ⭐ KDR-90: длительность клипа детали — `KeyTracks::duration` (`sub_4369A0`).
    #[must_use]
    pub fn anim_seconds(&self) -> f32 {
        self.anim.duration()
    }
}

/// A `general/floors/*/effect/*` placement: which effect system, where, and in what colour.
///
/// Same record shape as [`ObjectPlacement`] — property C-strings then a 64-byte row-vector world
/// matrix — but the properties are what carry the meaning here, so unlike the object reader this
/// one keeps them instead of skipping past them. The original reads the same two
/// (`sub_4385F0`): `Effect` names a system in `Scripts/Effects/3DEffects.txt`, and the optional
/// `color` overrides the sprite's tint.
///
/// Corpus: 1033 such records across the 32 shipped maps, 883 with the bare
/// `Effect`/`floor`/`name`/`object` set and 150 also carrying `color`. See
/// `recon/HALO-EFFECTS.md`.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectPlacement {
    /// Exact archive display path, including the effect entry name.
    pub path: String,
    /// The `Effect` property: a system name to be resolved against `3DEffects.txt`.
    pub system: String,
    /// The `floor` property, when present and numeric. Effects are not floor-culled by this port
    /// (the original does not cull them either), but the tag is kept for diagnostics.
    pub floor: Option<u32>,
    /// The `color` property decoded from `vector3(r,g,b)` and divided by 255, or `None` when the
    /// placement does not carry one.
    ///
    /// `None` is NOT the same as white by accident: the original defaults this to `255,255,255`
    /// (`sub_4385F0`'s `1132396544`), so a consumer substituting `[1.0; 3]` is faithful — but the
    /// distinction is preserved here so a caller can tell "authored white" from "unspecified".
    pub color: Option<[f32; 3]>,
    /// Row-vector transform of the level editor's UNIT BOX, not of the effect itself. The effect
    /// sits at the box's centre — see [`EffectPlacement::position`].
    pub world: Matrix3,
}

impl EffectPlacement {
    /// World position of the effect: the CENTRE of the placement's box, not the matrix's
    /// translation.
    ///
    /// `sub_4385F0` (`0x4385F0`) never reads the translation row. It pushes the point
    /// `(0.5, 0.5, 0.5)` through the record's matrix with `sub_41A4B0` and stores the result as
    /// the effect's position, then pushes `(0,0,1)`, `(0,1,0)` and `(1,0,0)` through the same
    /// function for the three basis axes. So a `BoxNN` effect entry is not "an object with a
    /// transform": it is the level editor's unit cube, and the effect burns in the middle of it.
    /// That is where the 0.5 comes from — nothing to do with the tactical grid.
    ///
    /// Why this matters: reading the translation put this port's `h_house` fire *next* to the
    /// barrel (`23.515, 13.336, 0.560`, while the barrel's bbox starts at `23.62, 13.47, 0.15`)
    /// and its fireflies *under* the street lamp instead of around the bulb. With the box centre
    /// both land where the original puts them.
    ///
    /// The full transform is computed rather than the constant `+0.5` even though all 1033 effect
    /// records on the 32 shipped maps carry an exact identity 3x3 with `m15 == 1` (so on shipped
    /// data the two agree exactly, including in Z): a modded map may scale or rotate the box, and
    /// the original would then spawn at that box's real centre.
    #[must_use]
    pub fn position(&self) -> [f32; 3] {
        transform_point(&self.world, [0.5, 0.5, 0.5])
    }

    /// The colour to tint with, applying the original's `255,255,255` default.
    #[must_use]
    pub fn color_or_default(&self) -> [f32; 3] {
        self.color.unwrap_or([1.0, 1.0, 1.0])
    }
}

/// Источник звука `general/floors/*/sound/*` — то, чем карта шумит сама по себе: гул улицы,
/// капли, сирена вдалеке.
///
/// `[ДИЗ 0x420CA5]` `add ebx, 0x48` — запись занимает **72 байта**, и обход вектора уровня идёт
/// именно этим шагом. `[ДИЗ 0x421123]` `mov edi, [ebx+0x8e0]` / `[ДИЗ 0x421129]`
/// `cmp edi, [ebx+0x8e4]` — вектор лежит в поле уровня `+0x8E0`.
///
/// Форма записи в архиве — брат [`EffectPlacement`]: свойства строками, затем ровно 64 байта
/// матрицы. `[ПСК 0x41FED0]`: `mll::utils::operator>>` вынимает свойства узла, следом
/// `basic_istream::read(поток, буфер, 64)`. `[ДАН]` у всех 233 записей поставки хвост после
/// свойств равен ровно 64 байтам.
///
/// Разбор одной записи — `sub_4387F0` (`0x4387F0`), полный разбор в
/// `docs/audit/2026-08-22-level-sounds.md`.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundPlacement {
    /// Полный путь записи в архиве, включая имя узла.
    pub path: String,
    /// Сырое значение свойства имени, до резки по `##` — поле записи `+0x0C`.
    pub source: String,
    /// Имена файлов после резки `sub_438CF0` (`0x438CF0`) — поле записи `+0x00`.
    ///
    /// Пусто, когда запись не несёт ни одного из четырёх написаний ключа: у оригинала строка
    /// `+0x0C` остаётся пустой, вектор — тоже, и `sub_438560` возвращает саму пустую строку.
    pub names: Vec<String>,
    /// Код типа — поле записи `+0x1C`. Это БИТОВАЯ МАСКА, см. [`Self::FLAG_FLAT`].
    pub kind: u32,
    /// Период `Frequency` — поле записи `+0x20`. `[ДИЗ 0x438C3F]` `movss xmm0, [0x68210c]`,
    /// байты `00 00 80 3F`: умолчание ровно `1.0`.
    pub frequency: f32,
    /// Свойство `floor`, когда оно есть и число. Оригинал источники звука по этажам не режет;
    /// метка хранится ради диагностики, как и у [`EffectPlacement::floor`].
    pub floor: Option<u32>,
    /// Матрица записи. Положение источника — НЕ строка переноса, а центр ящика:
    /// [`SoundPlacement::position`].
    pub world: Matrix3,
}

impl SoundPlacement {
    /// Бит 1 — «плоский» (без положения в мире). `[ДИЗ 0x420AAD]` `mov al, [ebx+0x1c]` +
    /// `[ДИЗ 0x420AB2]` `and al, 1`; сохранённый байт потом выбирает пресет
    /// (`[ДИЗ 0x420B0E]` `cmove esi, edi`) и в тике — тоже (`[ДИЗ 0x42118F]`
    /// `test byte [edi+0x1c], 1`).
    pub const FLAG_FLAT: u32 = 1;
    /// Бит 2 — «случайный»: играет покадровый тик. `[ДИЗ 0x421140]` `test byte [edi+0x1c], 2`.
    pub const FLAG_RANDOM: u32 = 2;
    /// Бит 4 — «зацикленный»: заводится один раз при активации уровня.
    /// `[ДИЗ 0x420AA3]` `test byte [ebx+0x1c], 4` / `je 0x420c74`.
    pub const FLAG_CYCLED: u32 = 4;

    /// `Type = random` — `[ДИЗ 0x438B73]` `mov dword [edi+0x1c], 2`.
    pub const RANDOM_3D: u32 = Self::FLAG_RANDOM;
    /// `Type = random2d` — `[ДИЗ 0x438B98]` `mov dword [edi+0x1c], 3`.
    pub const RANDOM_2D: u32 = Self::FLAG_RANDOM | Self::FLAG_FLAT;
    /// `Type = cycled2d` — `[ДИЗ 0x438BE8]`, где ветка «равно» даёт `5`.
    pub const CYCLED_2D: u32 = Self::FLAG_CYCLED | Self::FLAG_FLAT;
    /// ⛔ **Зацикленный 3D — код, которого разбор не выдаёт НИКОГДА.**
    ///
    /// Третья проверка типа сравнивает `random2d` повторно, тем же литералом, что и вторая, —
    /// адреса и инструкции у [`sound_type_code`]. Из-за этого мертвы две вещи оригинала: плоский
    /// пресет выбирается зацикленному всегда, а ветка, задающая зацикленному голосу положение в
    /// мире, не выполняется ни разу (`crate::level::sounds`'s `start_cycled`).
    ///
    /// Константа заведена не «на будущее», а чтобы проверке было на что сослаться: если
    /// когда-нибудь порт начнёт выдавать `4`, он разойдётся с оригиналом.
    pub const CYCLED_3D: u32 = Self::FLAG_CYCLED;
    /// Незнакомая строка типа. `[ДИЗ 0x438BDE]` `neg/sbb/and 0xfffffffc/add 5` — при несовпадении
    /// `cycled2d` получается ровно `1`. Ни бита «случайный», ни бита «зацикленный»: такая запись
    /// читается, но не звучит никогда.
    pub const SILENT: u32 = Self::FLAG_FLAT;

    /// Положение источника: ЦЕНТР ящика записи, а не строка переноса матрицы.
    ///
    /// `[ДИЗ 0x438C71]` кладёт три раза `0x3f000000` (= `0.5`) и зовёт `0x41A4B0` с матрицей
    /// записи; результат уходит в `+0x28…+0x30` (`[ДИЗ 0x438C99]`). То же самое, что делает
    /// `sub_4385F0` для эффекта, — и та же причина считать преобразование целиком, а не
    /// прибавлять `0.5`: наклонённый или растянутый ящик модификации оригинал озвучит из своего
    /// настоящего центра.
    #[must_use]
    pub fn position(&self) -> [f32; 3] {
        transform_point(&self.world, [0.5, 0.5, 0.5])
    }

    /// Плоский ли источник — бит 1 кода типа.
    #[must_use]
    pub fn is_flat(&self) -> bool {
        self.kind & Self::FLAG_FLAT != 0
    }

    /// Случайный ли — бит 2 ([`Self::FLAG_RANDOM`]). Такие играет покадровый тик уровня.
    #[must_use]
    pub fn is_random(&self) -> bool {
        self.kind & Self::FLAG_RANDOM != 0
    }

    /// Зацикленный ли — бит 4. Такие заводит активация уровня `sub_420A50`.
    #[must_use]
    pub fn is_cycled(&self) -> bool {
        self.kind & Self::FLAG_CYCLED != 0
    }
}

/// Код типа по строке свойства `Type`, `[ДИЗ 0x438B57 … 0x438BE8]` дословно:
///
/// ```text
/// 0x438b57  push 0x68373c   ; "random"      -> 0x438b73  mov [edi+0x1c], 2
/// 0x438b7c  push 0x683744   ; "random2d"    -> 0x438b98  mov [edi+0x1c], 3
/// 0x438ba1  push 0x683744   ; "random2d" ЕЩЁ РАЗ -> 0x438bbd  mov [edi+0x1c], 5   (недостижимо)
/// 0x438bc6  push 0x683750   ; "cycled2d"    -> равно 5, иначе 1
/// ```
///
/// Третьей проверки здесь нет как ветки кода: она не может сработать (тот же литерал, что и во
/// второй), и живая ветка `else if` с недостижимым телом была бы ложью о порядке.
/// Её след — [`SoundPlacement::CYCLED_3D`] и проверка, что этот код не выдаётся.
///
/// Сравнение — `stricmp`; для ASCII (а все значения поставки ASCII) это
/// [`str::eq_ignore_ascii_case`].
fn sound_type_code(value: &str) -> u32 {
    if value.eq_ignore_ascii_case("random") {
        SoundPlacement::RANDOM_3D
    } else if value.eq_ignore_ascii_case("random2d") {
        SoundPlacement::RANDOM_2D
    } else if value.eq_ignore_ascii_case("cycled2d") {
        SoundPlacement::CYCLED_2D
    } else {
        SoundPlacement::SILENT
    }
}

/// Резка имени по `##` — `sub_438CF0` (`0x438CF0`), снятая дизассемблером, а не псевдокодом.
///
/// ```text
/// 0x438d88  call find(строка, "##", esi)   ; esi = позиция
/// 0x438d8e  mov  ebx, eax                  ;   ebx = ИНДЕКС разделителя
/// 0x438d90  cmp  ebx, -1
/// 0x438d98  call size(строка)              ; не нашлось ->
/// 0x438d9e  mov  ebx, eax
/// 0x438da0  sub  ebx, esi                  ;   ebx = ДЛИНА остатка (размер - позиция)
/// 0x438da6  mov  eax, ebx
/// 0x438da8  sub  eax, esi                  ; ДЛИНА КУСКА = ebx - позиция
/// 0x438db3  call substr(строка, вывод, позиция, длина)
/// 0x438dc9  test eax, eax / je             ; пустой кусок пропускается
/// 0x438e1b  lea  esi, [ebx + eax]          ; позиция = ebx + размер("##") = ebx + 2
/// ```
///
/// ⚠️ **У последнего куска длина считается неверно, и это поведение оригинала, а не описка
/// порта.** Когда `##` больше не находится, `ebx` становится ДЛИНОЙ остатка, а вычитание
/// `eax = ebx - позиция` вычитает позицию второй раз: длина выходит `размер - 2 × позиция`.
/// При `2 × позиция > размер` она отрицательна, беззнаковый `substr` зажимает её по остатку
/// строки, и кусок получается целым; иначе последнее имя ОБРЕЗАЕТСЯ.
///
/// `[ДАН]` на поставке это ни разу не проявляется: все девять записей с `##` (`dock`, `final`,
/// `gigamarket`, `police_dept`, `reactor`, `service`, `spaceport`, `spaceport_temp`,
/// `spacetrade`) дают ровно тот же список, что и обычная резка. Формула перенесена буквально,
/// потому что модификация может попасть в обрезающий случай, а совпавшее поведение при
/// выдуманном обосновании — дефект.
///
/// ⛔ Обрезающий случай СТЕРЕЖЁТ проверка
/// `the_double_hash_cut_truncates_the_last_name_exactly_as_the_original_does`
/// (`tests/level_document.rs`): `"a##bcdefghij"` -> `["a", "bcdefg"]`. Наивная резка
/// (`raw.split("##").filter(непусто)`) даёт там `["a", "bcdefghij"]` и краснеет. Без этой строки
/// «упрощение» проходило зелёным. Тот же разбор — `docs/audit/2026-08-22-level-sounds.md` §7.
fn split_sound_names(raw: &str) -> Vec<String> {
    /// Что оригинал держит в `ebx` между `0x438D8E` и `0x438DA8`.
    ///
    /// ⛔ **Тип заведён ровно ради того, чтобы разные величины назывались по-разному.** Ошибка
    /// оригинала в том и состоит, что одно машинное слово хранит то ИНДЕКС разделителя, то ДЛИНУ
    /// остатка, а следующая инструкция вычитает из него позицию, не разбирая, что там лежит.
    /// Пока обе величины назывались одним именем, «упрощение» выражения выглядело безобидным.
    enum InEbx {
        /// `0x438D8E` `mov ebx, eax` после `find` — АБСОЛЮТНЫЙ индекс разделителя.
        SeparatorAt(usize),
        /// `0x438D9E`/`0x438DA0` `mov ebx, eax` + `sub ebx, esi` — ДЛИНА остатка, `размер - позиция`.
        TailLength(usize),
    }

    const SEPARATOR: &[u8] = b"##";
    // По байтам, а не по символам: у оригинала это `std::string`, и `find`/`substr` там считают
    // байты. Значение приходит из архива через `from_utf8_lossy`, так что резать `&str` по
    // произвольному смещению нельзя — граница символа не гарантирована.
    let bytes = raw.as_bytes();
    let size = bytes.len();
    let mut out: Vec<String> = Vec::new();
    let mut pos = 0usize;
    loop {
        let found = bytes[pos..]
            .windows(SEPARATOR.len())
            .position(|window| window == SEPARATOR);
        let (in_ebx, last) = match found {
            Some(offset) => (InEbx::SeparatorAt(pos + offset), false),
            None => (InEbx::TailLength(size - pos), true),
        };
        // `0x438DA6`/`0x438DA8`: `mov eax, ebx` / `sub eax, esi` — позиция вычитается ВСЕГДА,
        // независимо от того, что именно лежит в `ebx`. В хвостовой ветке там уже длина, и
        // позиция вычитается второй раз: длина куска выходит `размер - 2 × позиция`.
        let piece_length = match in_ebx {
            InEbx::SeparatorAt(index) => index.checked_sub(pos),
            InEbx::TailLength(length) => length.checked_sub(pos),
        };
        let end = match piece_length {
            // `substr(позиция, длина)` берёт `min(длина, размер - позиция)`.
            Some(length) => pos.saturating_add(length).min(size),
            // Отрицательная длина у оригинала — беззнаковое огромное число, и `substr` зажимает
            // его по остатку строки: кусок выходит целым.
            //
            // ⚠️ Эта же ветка — единственное, что закрывает панику среза `bytes[pos..end]`.
            // «Очевидное» упрощение всей развилки до `in_ebx.min(size)` алгебраически верно
            // ТОЛЬКО пока `in_ebx >= pos`; при `in_ebx < pos` оно даёт `end < pos`, и срез
            // падает. Здесь этого не происходит потому, что `checked_sub` в таком случае
            // возвращает `None`.
            None => size,
        };
        let piece = &bytes[pos..end];
        // `0x438DC9` `test eax, eax` / `je` — пустой кусок пропускается.
        if !piece.is_empty() {
            out.push(String::from_utf8_lossy(piece).into_owned());
        }
        if last {
            break;
        }
        // `0x438E1B` `lea esi, [ebx + eax]`: позиция = `ebx` + размер(`"##"`), и снова
        // независимо от того, что в `ebx` лежит.
        pos = match in_ebx {
            InEbx::SeparatorAt(index) => index,
            InEbx::TailLength(length) => length,
        } + SEPARATOR.len();
        if pos >= size {
            break;
        }
    }
    out
}

/// A fully framed `.mllev` document.
#[derive(Debug)]
pub struct LevelDocument {
    /// Reusable mesh repositories from `root/general/shared/mesh/<n>`.  M2 retains these for
    /// future object instancing but deliberately does not render them as level geometry.
    pub shared_meshes: Vec<Mesh>,
    /// Static world geometry from `root/transient/floors/*/basis/mesh`, in archive floor order.
    pub static_meshes: Vec<Mesh>,
    /// Safe static object instances from `root/general/floors/*/object/*`.
    pub object_placements: Vec<ObjectPlacement>,
    /// Effect instances from `root/general/floors/*/effect/*`, in archive order.
    pub effect_placements: Vec<EffectPlacement>,
    /// One entry per `general/floors/*/effect/*` record this port could not read, holding its
    /// trailing byte count. Reported in the load summary for the same reason
    /// [`Self::deferred_object_placements`] is: an effect that silently vanishes is light the
    /// original draws and this port does not.
    pub deferred_effect_placements: Vec<usize>,
    /// Источники звука `root/general/floors/*/sound/*`, в порядке архива — вектор уровня `+0x8E0`.
    pub sound_placements: Vec<SoundPlacement>,
    /// По записи на каждый узел `sound`, который порт прочитать не смог, с числом хвостовых байт.
    /// Считаются, а не выбрасываются молча, по той же причине, что и
    /// [`Self::deferred_effect_placements`]: пропавший источник — это тишина там, где у оригинала
    /// звук.
    pub deferred_sound_placements: Vec<usize>,
    /// The trailing-record size of every `general/floors/*/object/*` entry too short to hold the
    /// static prefix, one entry per skipped placement. Empty on all 32 shipped maps.
    ///
    /// Kept because a skipped placement is geometry the original draws and this port does not, and
    /// that gap used to be invisible: the count is reported in the level load summary rather than
    /// discarded, so a modded or future map that trips it says so instead of quietly rendering
    /// less. See [`ObjectPlacement`] for what the old exact-size rule cost.
    pub deferred_object_placements: Vec<usize>,
    /// The level's primary render geometry from `root/general/basis/dat` — the only stream that
    /// carries a second (lightmap) UV set.  `None` when the map declares no such leaf.
    pub basis: Option<BasisGeometry>,
    /// The level's baked lightmap atlas from `root/general/lightmap/dat`, expanded to RGBA.
    /// `None` when the map declares no such leaf, in which case it renders base-texture only.
    pub lightmap: Option<LightmapAtlas>,
    pub sections: Vec<SectionRecord>,
    pub consumed: usize,
}

/// The reason a level document could not be read faithfully.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelErrorKind {
    UnsupportedVersion {
        major: u32,
        minor: u32,
    },
    BadName {
        expected: String,
        got: String,
    },
    BadPath {
        expected: String,
    },
    BadCount {
        expected: u32,
        got: u32,
    },
    BadKind {
        expected: u32,
        got: u32,
    },
    Truncated {
        needed: usize,
        remaining: usize,
    },
    StorageRestore(StorageError),
    StorageBlockMismatch {
        declared: usize,
        consumed: usize,
    },
    TrailingBytes {
        remaining: usize,
    },
    NestingTooDeep,
    ResourceLimit {
        resource: &'static str,
        limit: usize,
    },
    Allocation {
        resource: &'static str,
    },
    NonFiniteObjectTransform,
    ObjectMeshIndexOutOfBounds {
        index: u32,
        available: usize,
    },
    /// A `general/basis` face references a vertex past the end of the vertex table.  `sub_418890`
    /// throws `_STL::__stl_throw_out_of_range("vector")` on exactly this condition.
    BasisIndexOutOfBounds {
        index: u32,
        available: usize,
    },
    /// A `general/basis` face names a material outside the section's name table.
    BasisMaterialOutOfBounds {
        index: u32,
        available: usize,
    },
    NonFiniteBasisVertex,
    /// A `general/lightmap` atlas at a bit depth this reader does not support. Every shipped map
    /// is 24bpp RGB.
    UnsupportedLightmapDepth {
        bpp: u32,
    },
}

/// A contextual `.mllev` reader failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelError {
    pub level: String,
    pub section: String,
    pub offset: usize,
    pub kind: LevelErrorKind,
}

impl fmt::Display for LevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "level {:?}, section {:?}, offset 0x{:X}: ",
            self.level, self.section, self.offset
        )?;
        match &self.kind {
            LevelErrorKind::UnsupportedVersion { major, minor } => {
                write!(f, "unsupported archive version {major}.{minor}")
            }
            LevelErrorKind::BadName { expected, got } => {
                write!(f, "expected entry {expected:?}, got {got:?}")
            }
            LevelErrorKind::BadPath { expected } => write!(f, "missing required path {expected:?}"),
            LevelErrorKind::BadCount { expected, got } => {
                write!(f, "expected count {expected}, got {got}")
            }
            LevelErrorKind::BadKind { expected, got } => {
                write!(f, "expected kind {expected}, got {got}")
            }
            LevelErrorKind::Truncated { needed, remaining } => {
                write!(f, "truncated input: need {needed} bytes, have {remaining}")
            }
            LevelErrorKind::StorageRestore(error) => {
                write!(f, "Storage repository restore failed: {error}")
            }
            LevelErrorKind::StorageBlockMismatch { declared, consumed } => write!(
                f,
                "Storage repository consumed {consumed} of declared {declared} bytes"
            ),
            LevelErrorKind::TrailingBytes { remaining } => write!(f, "{remaining} trailing bytes"),
            LevelErrorKind::NestingTooDeep => write!(f, "archive nesting exceeds {MAX_DEPTH}"),
            LevelErrorKind::ResourceLimit { resource, limit } => {
                write!(f, "{resource} exceeds document limit {limit}")
            }
            LevelErrorKind::Allocation { resource } => {
                write!(f, "allocation failed for {resource}")
            }
            LevelErrorKind::NonFiniteObjectTransform => {
                write!(f, "static object placement matrix has a non-finite value")
            }
            LevelErrorKind::ObjectMeshIndexOutOfBounds { index, available } => write!(
                f,
                "static object shared mesh index {index} is outside {available} repositories"
            ),
            LevelErrorKind::BasisIndexOutOfBounds { index, available } => write!(
                f,
                "basis face vertex index {index} is outside {available} vertices"
            ),
            LevelErrorKind::BasisMaterialOutOfBounds { index, available } => write!(
                f,
                "basis face material index {index} is outside {available} names"
            ),
            LevelErrorKind::NonFiniteBasisVertex => {
                write!(f, "basis vertex has a non-finite value")
            }
            LevelErrorKind::UnsupportedLightmapDepth { bpp } => {
                write!(f, "lightmap atlas bit depth {bpp} is not supported")
            }
        }
    }
}

impl Error for LevelError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.kind {
            LevelErrorKind::StorageRestore(error) => Some(error),
            _ => None,
        }
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
    level: &'a str,
}

impl<'a> Cursor<'a> {
    fn new(level: &'a str, bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            pos: 0,
            level,
        }
    }
    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }
    fn error(&self, section: &str, offset: usize, kind: LevelErrorKind) -> LevelError {
        LevelError {
            level: self.level.to_string(),
            section: section.to_string(),
            offset,
            kind,
        }
    }
    fn take(&mut self, section: &str, len: usize) -> Result<&'a [u8], LevelError> {
        let start = self.pos;
        if self.remaining() < len {
            return Err(self.error(
                section,
                start,
                LevelErrorKind::Truncated {
                    needed: len,
                    remaining: self.remaining(),
                },
            ));
        }
        let end = start.checked_add(len).ok_or_else(|| {
            self.error(
                section,
                start,
                LevelErrorKind::Truncated {
                    needed: len,
                    remaining: self.remaining(),
                },
            )
        })?;
        self.pos = end;
        Ok(&self.bytes[start..end])
    }
    fn read_u32(&mut self, section: &str) -> Result<u32, LevelError> {
        let bytes = self.take(section, 4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
    fn read_cstr(&mut self, section: &str) -> Result<Vec<u8>, LevelError> {
        let start = self.pos;
        let remaining = self.remaining();
        let window = MAX_NAME_BYTES.checked_add(1).unwrap_or(MAX_NAME_BYTES);
        let scan_len = remaining.min(window);
        let Some(nul) = self.bytes[self.pos..self.pos + scan_len]
            .iter()
            .position(|byte| *byte == 0)
        else {
            let kind = if remaining > MAX_NAME_BYTES {
                LevelErrorKind::ResourceLimit {
                    resource: "entry name bytes",
                    limit: MAX_NAME_BYTES,
                }
            } else {
                LevelErrorKind::Truncated {
                    needed: 1,
                    remaining,
                }
            };
            return Err(self.error(section, start, kind));
        };
        let end = start.checked_add(nul).ok_or_else(|| {
            self.error(
                section,
                start,
                LevelErrorKind::Truncated {
                    needed: 1,
                    remaining,
                },
            )
        })?;
        self.pos = end.checked_add(1).ok_or_else(|| {
            self.error(
                section,
                start,
                LevelErrorKind::Truncated {
                    needed: 1,
                    remaining,
                },
            )
        })?;
        Ok(self.bytes[start..end].to_vec())
    }
}

struct MeshPayload<'a> {
    path: &'a str,
    payload_start: usize,
    bytes: &'a [u8],
}

fn is_floor_container(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/transient/floors/") else {
        return false;
    };
    !rest.is_empty() && !rest.contains('/')
}

fn is_floor_basis_container(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/transient/floors/") else {
        return false;
    };
    let Some((floor, suffix)) = rest.split_once('/') else {
        return false;
    };
    !floor.is_empty() && suffix == "basis"
}

fn is_static_object_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/general/floors/") else {
        return false;
    };
    let mut parts = rest.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(floor), Some("object"), Some(name), None) if !floor.is_empty() && !name.is_empty()
    )
}

/// Узел источника звука: `root/general/floors/<этаж>/sound/<имя>`. Брат [`is_effect_path`] —
/// `[ПСК 0x41FED0]` ищет в дереве узел `general` -> `floors`, затем у каждого этажа `sound`.
fn is_sound_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/general/floors/") else {
        return false;
    };
    let mut parts = rest.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(floor), Some("sound"), Some(name), None) if !floor.is_empty() && !name.is_empty()
    )
}

fn is_effect_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("root/general/floors/") else {
        return false;
    };
    let mut parts = rest.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(floor), Some("effect"), Some(name), None) if !floor.is_empty() && !name.is_empty()
    )
}

/// The engine's point-through-matrix transform, `sub_41A4B0` (`0x41A4B0`).
///
/// The matrix is row-vector 4x4: the 3x3 basis sits in rows 0..2, the translation in row 3
/// (`m[12..14]`), and the projective column is `m[3]`, `m[7]`, `m[11]`, `m[15]`. The original
/// takes the reciprocal of the resulting `w` once and multiplies by it, unguarded — reproduced
/// here rather than "cleaned up", because a `w` of zero is a broken record either way and the
/// port should not quietly place such an effect somewhere the original would not.
/// ([`vis_mesh::geometry::transform_point`] is the same transform in the mesh DLL, but it clamps
/// `w == 0` to one, so it is deliberately not reused here.)
///
/// Used for effect placements only; the mesh loader deliberately does NOT go through here. Recon
/// enumerated all six callers of `sub_41A4B0` (lights, effects, sounds, a bbox transform and two
/// render helpers) and the `object/Mesh_*` loader is not among them: meshes use their matrix as a
/// plain world transform, with no box centre.
fn transform_point(matrix: &Matrix3, point: [f32; 3]) -> [f32; 3] {
    let m = &matrix.0;
    let [x, y, z] = point;
    let inverse_w = 1.0 / (x * m[3] + y * m[7] + z * m[11] + m[15]);
    [
        (x * m[0] + y * m[4] + z * m[8] + m[12]) * inverse_w,
        (x * m[1] + y * m[5] + z * m[9] + m[13]) * inverse_w,
        (x * m[2] + y * m[6] + z * m[10] + m[14]) * inverse_w,
    ]
}

/// Decodes a `color` property spelled `vector3(r,g,b)` with components in 0..255, as
/// `sub_4385F0` reads it, into 0..1 floats.
///
/// Returns `None` for anything that does not parse, which the caller turns into the original's
/// own `255,255,255` default rather than into a failed level load.
fn parse_vector3_color(value: &str) -> Option<[f32; 3]> {
    let inner = value
        .trim()
        .strip_prefix("vector3(")
        .and_then(|rest| rest.strip_suffix(')'))?;
    let mut components = inner.split(',');
    let mut out = [0.0f32; 3];
    for slot in &mut out {
        let component: f32 = components.next()?.trim().parse().ok()?;
        if !component.is_finite() {
            return None;
        }
        *slot = component / 255.0;
    }
    if components.next().is_some() {
        return None;
    }
    Some(out)
}

fn object_error(
    level: &str,
    section: &str,
    payload_start: usize,
    pos: usize,
    kind: LevelErrorKind,
) -> LevelError {
    LevelError {
        level: level.into(),
        section: section.into(),
        offset: payload_start.saturating_add(pos),
        kind,
    }
}

fn read_object_bytes<'a>(
    payload: &'a [u8],
    pos: &mut usize,
    len: usize,
    level: &str,
    section: &str,
    payload_start: usize,
) -> Result<&'a [u8], LevelError> {
    let start = *pos;
    let remaining = payload.len().saturating_sub(start);
    let end = start
        .checked_add(len)
        .filter(|end| *end <= payload.len())
        .ok_or_else(|| {
            object_error(
                level,
                section,
                payload_start,
                start,
                LevelErrorKind::Truncated {
                    needed: len,
                    remaining,
                },
            )
        })?;
    *pos = end;
    Ok(&payload[start..end])
}

fn read_object_u32(
    payload: &[u8],
    pos: &mut usize,
    level: &str,
    section: &str,
    payload_start: usize,
) -> Result<u32, LevelError> {
    let bytes = read_object_bytes(payload, pos, 4, level, section, payload_start)?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// ⭐ KDR-90/KDR-97: инлайновая `KeyAnimation` записи объекта — ПОЛНЫЕ дорожки ключей.
/// Формат снят с шипнутых `.mllev` ([ДАН], прибавка 2026-09-05 в
/// `docs/audit/recon-door-animation.md`); СНАЧАЛА идёт дорожка перемещения, у каждой
/// дорожки свой счётчик:
///
/// ```text
/// u32 nTrans;   nTrans × { f32 t; f32 x, y, z; }      // TransKey, 16 байт
/// u32 nAngles;  nAngles × { f32 t; f32 w, x, y, z; }  // AngleKey,  20 байт
/// ```
///
/// (`sub_426800` ctor `DynObject`: вектор TransKey по 2172/2176, AngleKey по 2184/2188 —
/// те же векторы, которые читают `sub_426BD0`/`sub_427EE0`.) Значения `t` вне диапазона
/// конечных чисел — порча данных, ошибка.
fn parse_key_animation(
    payload: &[u8],
    pos: &mut usize,
    level: &str,
    section: &str,
    payload_start: usize,
) -> Result<super::keyanim::KeyTracks, LevelError> {
    use super::keyanim::{AngleKey, KeyTracks, TransKey};
    // Самый слабый корректный расклад — два нулевых счётчика (8 байт); меньший хвост
    // значит, что перед нами не KeyAnimation, и разбирать нечего.
    let mut tracks = KeyTracks::default();
    if payload.len().saturating_sub(*pos) < 8 {
        return Ok(tracks);
    }
    let read_key = |pos: &mut usize, len: usize| -> Result<Vec<f32>, LevelError> {
        let bytes = read_object_bytes(payload, pos, len, level, section, payload_start)?;
        let mut values = [0.0_f32; 5];
        for (slot, chunk) in values.iter_mut().zip(bytes.chunks_exact(4)) {
            *slot = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        }
        if !values[0].is_finite() {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset: payload_start,
                kind: LevelErrorKind::NonFiniteObjectTransform,
            });
        }
        Ok(values[..len / 4].to_vec())
    };
    let read_track = |pos: &mut usize, key_len: usize| -> Result<Vec<Vec<f32>>, LevelError> {
        let count = read_object_u32(payload, pos, level, section, payload_start)?;
        // Счётчик обязан помещаться в остаток записи: инлайновая дорожка не может
        // ссылаться дальше собственного хвоста.
        if count as usize > (payload.len().saturating_sub(*pos)) / key_len {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset: payload_start,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "object key animation track",
                    limit: (payload.len().saturating_sub(*pos)) / key_len,
                },
            });
        }
        let mut keys = Vec::with_capacity(count as usize);
        for _ in 0..count {
            keys.push(read_key(pos, key_len)?);
        }
        Ok(keys)
    };
    tracks.trans = read_track(pos, 16)?
        .into_iter()
        .map(|values| TransKey {
            t: values[0],
            pos: [values[1], values[2], values[3]],
        })
        .collect();
    tracks.angles = read_track(pos, 20)?
        .into_iter()
        .map(|values| AngleKey {
            t: values[0],
            rot: [values[1], values[2], values[3], values[4]],
        })
        .collect();
    Ok(tracks)
}

/// Advances past one NUL-terminated property string, returning its bytes without the terminator.
///
/// The object reader discards the return value (its properties carry no meaning it uses); the
/// effect reader keeps it, because for effects the properties ARE the record.
fn read_object_cstr<'a>(
    payload: &'a [u8],
    pos: &mut usize,
    level: &str,
    section: &str,
    payload_start: usize,
) -> Result<&'a [u8], LevelError> {
    let start = *pos;
    let remaining = payload.len().saturating_sub(start);
    let scan_len = remaining.min(MAX_NAME_BYTES.saturating_add(1));
    let Some(nul) = payload[start..start + scan_len]
        .iter()
        .position(|byte| *byte == 0)
    else {
        let kind = if remaining > MAX_NAME_BYTES {
            LevelErrorKind::ResourceLimit {
                resource: "object placement property bytes",
                limit: MAX_NAME_BYTES,
            }
        } else {
            LevelErrorKind::Truncated {
                needed: 1,
                remaining,
            }
        };
        return Err(object_error(level, section, payload_start, start, kind));
    };
    *pos = start + nul + 1;
    Ok(&payload[start..start + nul])
}

#[derive(Clone, Copy)]
enum MeshTarget {
    Shared { index: usize },
    StaticFloorBasis,
}

#[derive(Default)]
struct DocumentBudget {
    entries: usize,
    total_path_bytes: usize,
}

impl DocumentBudget {
    fn reserve_entry(
        &mut self,
        section: &str,
        offset: usize,
        level: &str,
        path_bytes: usize,
        child_count: u32,
    ) -> Result<(), LevelError> {
        let child_count = child_count as usize;
        let entries = self
            .entries
            .checked_add(1)
            .and_then(|value| value.checked_add(child_count))
            .ok_or_else(|| LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            })?;
        if entries > MAX_ENTRIES {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            });
        }
        let total = self
            .total_path_bytes
            .checked_add(path_bytes)
            .ok_or_else(|| LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "total display path bytes",
                    limit: MAX_TOTAL_PATH_BYTES,
                },
            })?;
        if total > MAX_TOTAL_PATH_BYTES {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "total display path bytes",
                    limit: MAX_TOTAL_PATH_BYTES,
                },
            });
        }
        self.entries += 1;
        self.total_path_bytes = total;
        Ok(())
    }
    fn reserve_children(
        &self,
        section: &str,
        offset: usize,
        level: &str,
        child_count: u32,
    ) -> Result<(), LevelError> {
        let projected = self
            .entries
            .checked_add(child_count as usize)
            .ok_or_else(|| LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            })?;
        if projected > MAX_ENTRIES {
            return Err(LevelError {
                level: level.into(),
                section: section.into(),
                offset,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "archive entries",
                    limit: MAX_ENTRIES,
                },
            });
        }
        Ok(())
    }
}

struct Parser<'a> {
    cursor: Cursor<'a>,
    version: (u32, u32),
    shared_meshes: Vec<Mesh>,
    static_meshes: Vec<Mesh>,
    object_placements: Vec<ObjectPlacement>,
    deferred_object_placements: Vec<usize>,
    effect_placements: Vec<EffectPlacement>,
    deferred_effect_placements: Vec<usize>,
    sound_placements: Vec<SoundPlacement>,
    deferred_sound_placements: Vec<usize>,
    basis: Option<BasisGeometry>,
    lightmap: Option<LightmapAtlas>,
    sections: Vec<SectionRecord>,
    registry: Registry,
    budget: DocumentBudget,
    saw_general: bool,
    saw_shared: bool,
    saw_mesh: bool,
    saw_transient: bool,
    saw_transient_floors: bool,
}

impl<'a> Parser<'a> {
    fn new(level: &'a str, bytes: &'a [u8]) -> Self {
        let mut registry = Registry::new();
        vis::register_all(&mut registry);
        Self {
            cursor: Cursor::new(level, bytes),
            version: (0, 0),
            shared_meshes: Vec::new(),
            static_meshes: Vec::new(),
            object_placements: Vec::new(),
            deferred_object_placements: Vec::new(),
            effect_placements: Vec::new(),
            deferred_effect_placements: Vec::new(),
            sound_placements: Vec::new(),
            deferred_sound_placements: Vec::new(),
            basis: None,
            lightmap: None,
            sections: Vec::new(),
            registry,
            budget: DocumentBudget::default(),
            saw_general: false,
            saw_shared: false,
            saw_mesh: false,
            saw_transient: false,
            saw_transient_floors: false,
        }
    }

    fn parse(mut self) -> Result<LevelDocument, LevelError> {
        let major = self.cursor.read_u32("root")?;
        let minor = self.cursor.read_u32("root")?;
        if !ARCHIVE_VERSIONS.contains(&(major, minor)) {
            return Err(self.cursor.error(
                "root",
                0,
                LevelErrorKind::UnsupportedVersion { major, minor },
            ));
        }
        self.version = (major, minor);
        // Форматное различие 1.0/1.1 (см. ARCHIVE_VERSIONS): `root/transient` — секция
        // формата 1.0, у 1.1 её нет вовсе, статическая геометрия целиком в `general/basis`.
        // Требование остаётся только у той версии, которой секция положена по формату;
        // появись она у 1.1 — читается как раньше, запрета встречного нет.
        let transient_expected = (major, minor) == (1, 0);
        let count_offset = self.cursor.pos;
        let root_count = self.cursor.read_u32("root")?;
        if root_count != 1 {
            return Err(self.cursor.error(
                "root",
                count_offset,
                LevelErrorKind::BadCount {
                    expected: 1,
                    got: root_count,
                },
            ));
        }
        self.ensure_possible_count("root", count_offset, root_count)?;
        self.read_entry("", Some(b"root"), None, 0)?;
        if !self.saw_general {
            return Err(self.cursor.error(
                "root",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/general".into(),
                },
            ));
        }
        if !self.saw_shared {
            return Err(self.cursor.error(
                "root/general",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/general/shared".into(),
                },
            ));
        }
        if !self.saw_mesh {
            return Err(self.cursor.error(
                "root/general/shared",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/general/shared/mesh".into(),
                },
            ));
        }
        if transient_expected && !self.saw_transient {
            return Err(self.cursor.error(
                "root",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/transient".into(),
                },
            ));
        }
        if transient_expected && (!self.saw_transient_floors || self.static_meshes.is_empty()) {
            return Err(self.cursor.error(
                "root/transient",
                self.cursor.pos,
                LevelErrorKind::BadPath {
                    expected: "root/transient/floors/*/basis/mesh".into(),
                },
            ));
        }
        if self.cursor.remaining() != 0 {
            return Err(self.cursor.error(
                "root",
                self.cursor.pos,
                LevelErrorKind::TrailingBytes {
                    remaining: self.cursor.remaining(),
                },
            ));
        }
        Ok(LevelDocument {
            shared_meshes: self.shared_meshes,
            static_meshes: self.static_meshes,
            object_placements: self.object_placements,
            deferred_object_placements: self.deferred_object_placements,
            effect_placements: self.effect_placements,
            deferred_effect_placements: self.deferred_effect_placements,
            sound_placements: self.sound_placements,
            deferred_sound_placements: self.deferred_sound_placements,
            basis: self.basis,
            lightmap: self.lightmap,
            sections: self.sections,
            consumed: self.cursor.pos,
        })
    }

    fn ensure_possible_count(
        &self,
        section: &str,
        offset: usize,
        count: u32,
    ) -> Result<(), LevelError> {
        let max_entries = self.cursor.remaining() / MIN_ENTRY_BYTES;
        if (count as usize) > max_entries {
            return Err(self.cursor.error(
                section,
                offset,
                LevelErrorKind::BadCount {
                    expected: max_entries as u32,
                    got: count,
                },
            ));
        }
        Ok(())
    }

    fn read_entry(
        &mut self,
        parent: &str,
        expected_name: Option<&[u8]>,
        mesh_target: Option<MeshTarget>,
        depth: usize,
    ) -> Result<(), LevelError> {
        if depth > MAX_DEPTH {
            return Err(self
                .cursor
                .error(parent, self.cursor.pos, LevelErrorKind::NestingTooDeep));
        }
        let start = self.cursor.pos;
        let name_bytes = self.cursor.read_cstr(parent)?;
        if let Some(expected) = expected_name {
            if name_bytes.as_slice() != expected {
                return Err(self.cursor.error(
                    parent,
                    start,
                    LevelErrorKind::BadName {
                        expected: String::from_utf8_lossy(expected).into_owned(),
                        got: String::from_utf8_lossy(&name_bytes).into_owned(),
                    },
                ));
            }
        }
        let name = String::from_utf8_lossy(&name_bytes).into_owned();
        let path_len = parent
            .len()
            .checked_add(usize::from(!parent.is_empty()))
            .and_then(|value| value.checked_add(name.len()))
            .ok_or_else(|| {
                self.cursor.error(
                    parent,
                    start,
                    LevelErrorKind::ResourceLimit {
                        resource: "display path bytes",
                        limit: MAX_TOTAL_PATH_BYTES,
                    },
                )
            })?;
        self.budget
            .reserve_entry(parent, start, self.cursor.level, path_len, 0)?;
        let mut path = String::new();
        path.try_reserve(path_len).map_err(|_| {
            self.cursor.error(
                parent,
                start,
                LevelErrorKind::Allocation {
                    resource: "display path",
                },
            )
        })?;
        if !parent.is_empty() {
            path.push_str(parent);
            path.push('/');
        }
        path.push_str(&name);
        let kind_offset = self.cursor.pos;
        let kind = self.cursor.read_u32(&path)?;
        let size_offset = self.cursor.pos;
        let payload_size = self.cursor.read_u32(&path)? as usize;
        let payload_start = self.cursor.pos;
        let payload = self.cursor.take(&path, payload_size)?;
        self.validate_container(&path, kind, payload_size, kind_offset, size_offset)?;
        let count_offset = self.cursor.pos;
        let child_count = self.cursor.read_u32(&path)?;
        self.budget
            .reserve_children(&path, count_offset, self.cursor.level, child_count)?;
        self.validate_canonical_count(&path, child_count, count_offset)?;
        if is_static_object_path(&path) && kind == 0 && child_count == 0 {
            let allocation_error = |cursor: &Cursor| {
                cursor.error(
                    &path,
                    payload_start,
                    LevelErrorKind::Allocation {
                        resource: "static object placements",
                    },
                )
            };
            match self.parse_static_object_placement(&path, payload_start, payload)? {
                Ok(placement) => {
                    self.object_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.object_placements.push(placement);
                }
                // Recorded rather than dropped in silence: see the field's doc comment for what
                // the shipped corpus loses this way.
                Err(remainder) => {
                    self.deferred_object_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.deferred_object_placements.push(remainder);
                }
            }
        }
        if is_sound_path(&path) && kind == 0 && child_count == 0 {
            let allocation_error = |cursor: &Cursor| {
                cursor.error(
                    &path,
                    payload_start,
                    LevelErrorKind::Allocation {
                        resource: "sound placements",
                    },
                )
            };
            match self.parse_sound_placement(&path, payload_start, payload)? {
                Ok(placement) => {
                    self.sound_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.sound_placements.push(placement);
                }
                Err(remainder) => {
                    self.deferred_sound_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.deferred_sound_placements.push(remainder);
                }
            }
        }
        if is_effect_path(&path) && kind == 0 && child_count == 0 {
            let allocation_error = |cursor: &Cursor| {
                cursor.error(
                    &path,
                    payload_start,
                    LevelErrorKind::Allocation {
                        resource: "effect placements",
                    },
                )
            };
            match self.parse_effect_placement(&path, payload_start, payload)? {
                Ok(placement) => {
                    self.effect_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.effect_placements.push(placement);
                }
                Err(remainder) => {
                    self.deferred_effect_placements
                        .try_reserve(1)
                        .map_err(|_| allocation_error(&self.cursor))?;
                    self.deferred_effect_placements.push(remainder);
                }
            }
        }
        if path == BASIS_PATH && kind == 0 && child_count == 0 && self.basis.is_none() {
            self.basis = Some(super::basis::parse(
                self.cursor.level,
                &path,
                payload_start,
                payload,
            )?);
        }
        if path == LIGHTMAP_PATH && kind == 0 && child_count == 0 && self.lightmap.is_none() {
            self.lightmap = Some(super::lightmap::parse(
                self.cursor.level,
                &path,
                payload_start,
                payload,
            )?);
        }
        if let Some(target) = mesh_target {
            if let MeshTarget::Shared { index } = target {
                let expected_name = index.to_string();
                if name != expected_name {
                    return Err(self.cursor.error(
                        &path,
                        kind_offset,
                        LevelErrorKind::BadName {
                            expected: expected_name,
                            got: name,
                        },
                    ));
                }
            }
            if matches!(target, MeshTarget::StaticFloorBasis) && name != "mesh" {
                return Err(self.cursor.error(
                    &path,
                    kind_offset,
                    LevelErrorKind::BadName {
                        expected: "mesh".into(),
                        got: name,
                    },
                ));
            }
            if kind != 0 {
                return Err(self.cursor.error(
                    &path,
                    kind_offset,
                    LevelErrorKind::BadKind {
                        expected: 0,
                        got: kind,
                    },
                ));
            }
            if child_count != 0 {
                return Err(self.cursor.error(
                    &path,
                    count_offset,
                    LevelErrorKind::BadCount {
                        expected: 0,
                        got: child_count,
                    },
                ));
            }
            self.restore_mesh_payload(
                MeshPayload {
                    path: &path,
                    payload_start,
                    bytes: payload,
                },
                target,
            )?;
        }
        self.ensure_possible_count(&path, count_offset, child_count)?;

        for index in 0..child_count as usize {
            let mesh_target = if path == "root/general/shared/mesh" {
                Some(MeshTarget::Shared { index })
            } else if is_floor_basis_container(&path) {
                Some(MeshTarget::StaticFloorBasis)
            } else {
                None
            };
            let expected_child = match (path.as_str(), index) {
                ("root", 0) => Some(b"general".as_slice()),
                ("root", 1) => Some(b"transient".as_slice()),
                ("root/general", 0) => Some(b"shared".as_slice()),
                ("root/general/shared", 0) => Some(b"mesh".as_slice()),
                ("root/transient", 0) => Some(b"floors".as_slice()),
                _ if is_floor_container(&path) && index == 0 => Some(b"basis".as_slice()),
                _ if is_floor_basis_container(&path) && index == 0 => Some(b"mesh".as_slice()),
                _ => None,
            };
            self.read_entry(&path, expected_child, mesh_target, depth + 1)?;
        }
        let end = self.cursor.pos;
        self.sections.try_reserve(1).map_err(|_| {
            self.cursor.error(
                &path,
                end,
                LevelErrorKind::Allocation {
                    resource: "section records",
                },
            )
        })?;
        self.sections.push(SectionRecord {
            path,
            name_bytes,
            version: self.version,
            count: child_count,
            range: start..end,
        });
        Ok(())
    }

    fn parse_static_object_placement(
        &self,
        path: &str,
        payload_start: usize,
        payload: &[u8],
    ) -> Result<Result<ObjectPlacement, usize>, LevelError> {
        let mut pos = 0usize;
        let property_count =
            read_object_u32(payload, &mut pos, self.cursor.level, path, payload_start)? as usize;
        if property_count > MAX_OBJECT_PROPERTIES {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "object placement properties",
                    limit: MAX_OBJECT_PROPERTIES,
                },
            });
        }
        let mut properties = Vec::with_capacity(property_count);
        for _ in 0..property_count {
            let key = read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            let key = decode_cp1251(key);
            let value =
                read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            properties.push((key, decode_cp1251(value)));
        }
        let remainder = payload.len().saturating_sub(pos);
        // Only a leaf whose trailing bytes are exactly one index+matrix record is a renderable
        // static placement. Anything else — a larger deferred object record, or too few bytes for
        // index+matrix — is consumed as an inert section rather than failing the whole level load.
        if remainder < STATIC_OBJECT_MIN_REMAINDER_BYTES {
            return Ok(Err(remainder));
        }
        let index = read_object_u32(payload, &mut pos, self.cursor.level, path, payload_start)?;
        let matrix_bytes = read_object_bytes(
            payload,
            &mut pos,
            Matrix3::BYTES,
            self.cursor.level,
            path,
            payload_start,
        )?;
        let world = Matrix3::from_le_bytes(matrix_bytes);
        if !world.0.iter().all(|value| value.is_finite()) {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start + pos - Matrix3::BYTES,
                kind: LevelErrorKind::NonFiniteObjectTransform,
            });
        }
        // ⭐ KDR-90: сразу за матрицей лежит инлайновая `KeyAnimation` детали ([ДАН],
        // прибавка в `docs/audit/recon-door-animation.md`) — две счётчик-дорожки ключей.
        // ⭐ KDR-97: хранятся ПОЛНЫЕ дорожки (`level::keyanim::KeyTracks`) — интерполяция
        // и матрица детали в кадре берут ключи отсюда. Что следует за дорожками, порт
        // не читает.
        let anim = parse_key_animation(payload, &mut pos, self.cursor.level, path, payload_start)?;
        let tail_bytes = payload.len() - pos;
        let _tail = read_object_bytes(
            payload,
            &mut pos,
            tail_bytes,
            self.cursor.level,
            path,
            payload_start,
        )?;
        debug_assert_eq!(pos, payload.len());
        // EXPERIMENT: does the wider record really carry the same prefix? A row-vector affine has
        // an exact (0,0,0,1) last column, so this is a cheap structural check on real data.
        let affine =
            world.0[3] == 0.0 && world.0[7] == 0.0 && world.0[11] == 0.0 && world.0[15] == 1.0;
        if !affine {
            eprintln!("PROBE non-affine placement remainder={remainder} {path}");
        }
        let shared_mesh_index = index as usize;
        if shared_mesh_index >= self.shared_meshes.len() {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start,
                kind: LevelErrorKind::ObjectMeshIndexOutOfBounds {
                    index,
                    available: self.shared_meshes.len(),
                },
            });
        }
        Ok(Ok(ObjectPlacement {
            path: path.into(),
            shared_mesh_index,
            world,
            anim,
            properties,
        }))
    }

    /// Reads a `general/floors/*/effect/*` leaf.
    ///
    /// `Ok(Err(remainder))` means the record was well-formed but unusable — no `Effect` property,
    /// or too few trailing bytes for the world matrix — and is counted rather than dropped.
    fn parse_effect_placement(
        &self,
        path: &str,
        payload_start: usize,
        payload: &[u8],
    ) -> Result<Result<EffectPlacement, usize>, LevelError> {
        let mut pos = 0usize;
        let property_count =
            read_object_u32(payload, &mut pos, self.cursor.level, path, payload_start)? as usize;
        if property_count > MAX_OBJECT_PROPERTIES {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "effect placement properties",
                    limit: MAX_OBJECT_PROPERTIES,
                },
            });
        }
        let mut system = None;
        let mut floor = None;
        let mut color = None;
        for _ in 0..property_count {
            let key = read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            let value =
                read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            // Keys and values are ASCII in every shipped record; a lossy decode keeps a modded
            // CP1251 value readable instead of failing the load over it.
            let value = String::from_utf8_lossy(value);
            match key {
                b"Effect" => system = Some(value.into_owned()),
                b"floor" => floor = value.parse::<u32>().ok(),
                b"color" => color = parse_vector3_color(&value),
                _ => {}
            }
        }
        let remainder = payload.len().saturating_sub(pos);
        let Some(system) = system else {
            return Ok(Err(remainder));
        };
        if remainder < Matrix3::BYTES {
            return Ok(Err(remainder));
        }
        let matrix_bytes = read_object_bytes(
            payload,
            &mut pos,
            Matrix3::BYTES,
            self.cursor.level,
            path,
            payload_start,
        )?;
        let world = Matrix3::from_le_bytes(matrix_bytes);
        if !world.0.iter().all(|value| value.is_finite()) {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start + pos - Matrix3::BYTES,
                kind: LevelErrorKind::NonFiniteObjectTransform,
            });
        }
        Ok(Ok(EffectPlacement {
            path: path.into(),
            system,
            floor,
            color,
            world,
        }))
    }

    /// Читает лист `general/floors/*/sound/*` — источник звука уровня.
    ///
    /// `Ok(Err(остаток))` означает «запись целая, но непригодная»: у неё нет свойства `Type` или
    /// не хватает хвоста на матрицу. Такая запись СЧИТАЕТСЯ, а не выбрасывается молча.
    ///
    /// ⚠️ **Отличие от оригинала, названное вслух.** `[ПСК 0x429D60]` при отсутствии ключа
    /// бросает исключение `var_not_found`, то есть у оригинала карта без `Type` вовсе не
    /// грузится. `[ВЫВ]` Порт вместо падения считает запись непрочитанной — так же, как он
    /// поступает с эффектом без свойства `Effect`: ронять загрузку карты из-за одного
    /// неозвученного ящика — цена, которой оригинал не платит только потому, что его данные
    /// делались вместе с ним. Это решение ПОРТА. `[ДАН]` на поставке ключ `Type` есть у всех 233
    /// записей, так что развилка живая только для модификаций, и её счётчик виден в диагностике
    /// загрузки уровня (`level::scene`, строка `sound source(s) unreadable`).
    fn parse_sound_placement(
        &self,
        path: &str,
        payload_start: usize,
        payload: &[u8],
    ) -> Result<Result<SoundPlacement, usize>, LevelError> {
        let mut pos = 0usize;
        let property_count =
            read_object_u32(payload, &mut pos, self.cursor.level, path, payload_start)? as usize;
        if property_count > MAX_OBJECT_PROPERTIES {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start,
                kind: LevelErrorKind::ResourceLimit {
                    resource: "sound placement properties",
                    limit: MAX_OBJECT_PROPERTIES,
                },
            });
        }
        // `[ПСК 0x4387F0]` спрашивает имя ЧЕТЫРЬМЯ написаниями подряд и берёт первое найденное:
        // `Sounds`, `Sound`, `sounds`, `sound`. Порядок держится этим массивом, а не порядком
        // свойств в записи. `[ДАН]` поставка пишет только `Sound` (217 записей) и `sound` (16).
        //
        // `[ВЫВ]` **Что делает оригинал с ПОВТОРОМ одного ключа — не установлено, и адреса под
        // это у меня нет.** Известно только, что обе его формы поиска идут через один помощник
        // вида `lower_bound` (`[ПСК 0x429D60]` -> `sub_41AB70`, `[ПСК 0x421E30]` -> `sub_41B020`,
        // дальше `_M_compare`), то есть до второго вхождения поиск не доходит по устройству
        // поиска. Отсюда вывод — «побеждает первое», — но он вывод, а не чтение.
        // `[ДАН]` в поставке ни одна из 233 записей не повторяет ключ, так что развилка
        // недостижима на шипнутых картах и сверить её не с чем.
        let mut spellings: [Option<String>; 4] = [None, None, None, None];
        let mut type_value = None;
        let mut frequency = None;
        let mut floor = None;
        for _ in 0..property_count {
            let key = read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            let value =
                read_object_cstr(payload, &mut pos, self.cursor.level, path, payload_start)?;
            // Ключи и значения у всех записей поставки ASCII; на модификации с CP1251 щадящий
            // разбор оставляет значение читаемым вместо падения загрузки — как у эффекта.
            let value = String::from_utf8_lossy(value);
            let slot = match key {
                b"Sounds" => Some(0),
                b"Sound" => Some(1),
                b"sounds" => Some(2),
                b"sound" => Some(3),
                _ => None,
            };
            if let Some(slot) = slot {
                // ⚠️ Точная формулировка: побеждает первое вхождение ЭТОГО написания, а между
                // написаниями порядок задаёт массив ниже, а не порядок свойств в записи.
                if spellings[slot].is_none() {
                    spellings[slot] = Some(value.into_owned());
                }
                continue;
            }
            match key {
                b"Type" if type_value.is_none() => type_value = Some(value.into_owned()),
                // `[ПСК 0x422090]` — `istringstream(значение) >> float`. При неразборчивой строке
                // оригинал оставляет в поле мусор со стека; порт берёт умолчание `1.0`, как при
                // отсутствующем ключе. `[ВЫВ]` Это решение ПОРТА, а не чтение оригинала:
                // воспроизводить мусор со стека нечем и незачем.
                b"Frequency" if frequency.is_none() => frequency = value.trim().parse::<f32>().ok(),
                b"floor" if floor.is_none() => floor = value.parse::<u32>().ok(),
                _ => {}
            }
        }
        let remainder = payload.len().saturating_sub(pos);
        let Some(type_value) = type_value else {
            return Ok(Err(remainder));
        };
        if remainder < Matrix3::BYTES {
            return Ok(Err(remainder));
        }
        let matrix_bytes = read_object_bytes(
            payload,
            &mut pos,
            Matrix3::BYTES,
            self.cursor.level,
            path,
            payload_start,
        )?;
        let world = Matrix3::from_le_bytes(matrix_bytes);
        if !world.0.iter().all(|value| value.is_finite()) {
            return Err(LevelError {
                level: self.cursor.level.into(),
                section: path.into(),
                offset: payload_start + pos - Matrix3::BYTES,
                kind: LevelErrorKind::NonFiniteObjectTransform,
            });
        }
        let source = spellings.into_iter().flatten().next().unwrap_or_default();
        // ⛔ **ОТРИЦАТЕЛЬНЫЙ период пропускается наверх намеренно — у оригинала его никто не
        // проверяет.** Снято дизассемблером по всем трём местам, где период живёт:
        // запись `[ДИЗ 0x438C4A]` `movss [edi+0x20], xmm0` — сразу после разбора, без `maxss`,
        // `andps` и `comiss`; разброс старта `[ДИЗ 0x420C97 … 0x420CB5]` — `mulss`/`mulss`/`addss`,
        // тоже без проверок; порог тика `[ДИЗ 0x421170 … 0x421180]` — `sqrtps`/`mulss`/`comiss`.
        // Ни одной проверки знака во всей цепочке нет.
        // `[ВЫВ]` Значит у оригинала запись с `Frequency -5` стреляет КАЖДЫЙ кадр: срок падает в
        // прошлое, порог получается неположительным, а `+= период` уводит срок ещё дальше назад.
        // Порт это повторяет. `[ДАН]` в поставке все 200 значений целые и положительные (от `1`
        // до `166`), так что случай достижим только на модификации.
        //
        // Отсекается ТОЛЬКО нечисло. Это решение порта, и вот его граница: `parse::<f32>()`
        // принимает написания `nan`/`inf`, которых поток `sub_422090` разобрать не может вовсе,
        // — то есть такое значение у оригинала недостижимо, и «повторить» тут нечего.
        // `[ВЫВ]` Оставлять `NaN` в поле опаснее, чем взять умолчание: он проходил бы сравнение
        // тика иначе, чем `comiss` у оригинала.
        let frequency = frequency.filter(|value| value.is_finite()).unwrap_or(1.0);
        Ok(Ok(SoundPlacement {
            path: path.into(),
            names: split_sound_names(&source),
            source,
            kind: sound_type_code(&type_value),
            frequency,
            floor,
            world,
        }))
    }

    fn validate_canonical_count(
        &self,
        path: &str,
        count: u32,
        count_offset: usize,
    ) -> Result<(), LevelError> {
        // Канон у обеих версий разный там, где формат различается (probe
        // `2026-09-22-mllev-10-vs-11.py`): корень 1.0 = [general, transient] (5/5 карт),
        // 1.1 = [general] (12/12). Дети `general` у карт ВЗ варьируют 4..7
        // (hide_fact/hover/plaza несут Global Conditions/grass_seeds/path), поэтому канон «6»
        // уместен только для КДР-формата 1.0.
        let expected = match path {
            "root" => Some(if self.version == (1, 0) { 2 } else { 1 }),
            "root/general" => (self.version == (1, 0)).then_some(6),
            "root/general/shared" => Some(1),
            _ if is_floor_container(path) || is_floor_basis_container(path) => Some(1),
            _ => None,
        };
        if let Some(expected) = expected {
            if count != expected {
                return Err(self.cursor.error(
                    path,
                    count_offset,
                    LevelErrorKind::BadCount {
                        expected,
                        got: count,
                    },
                ));
            }
        }
        Ok(())
    }

    fn validate_container(
        &mut self,
        path: &str,
        kind: u32,
        payload_size: usize,
        kind_offset: usize,
        size_offset: usize,
    ) -> Result<(), LevelError> {
        let canonical = matches!(
            path,
            "root"
                | "root/general"
                | "root/general/shared"
                | "root/general/shared/mesh"
                | "root/transient"
                | "root/transient/floors"
        );
        if canonical && kind != 1 {
            return Err(self.cursor.error(
                path,
                kind_offset,
                LevelErrorKind::BadKind {
                    expected: 1,
                    got: kind,
                },
            ));
        }
        if canonical && payload_size != 0 {
            return Err(self.cursor.error(
                path,
                size_offset,
                LevelErrorKind::BadCount {
                    expected: 0,
                    got: payload_size as u32,
                },
            ));
        }
        if is_floor_container(path) || is_floor_basis_container(path) {
            if kind != 1 {
                return Err(self.cursor.error(
                    path,
                    kind_offset,
                    LevelErrorKind::BadKind {
                        expected: 1,
                        got: kind,
                    },
                ));
            }
            if payload_size != 0 {
                return Err(self.cursor.error(
                    path,
                    size_offset,
                    LevelErrorKind::BadCount {
                        expected: 0,
                        got: payload_size as u32,
                    },
                ));
            }
        }
        match path {
            "root/general" => self.saw_general = true,
            "root/general/shared" => self.saw_shared = true,
            "root/general/shared/mesh" => self.saw_mesh = true,
            "root/transient" => self.saw_transient = true,
            "root/transient/floors" => self.saw_transient_floors = true,
            _ => {}
        }
        Ok(())
    }

    fn restore_mesh_payload(
        &mut self,
        mesh: MeshPayload<'_>,
        target: MeshTarget,
    ) -> Result<(), LevelError> {
        let mut stream = IbinStream::new(mesh.bytes);
        let repository =
            Repository::restore(&mut stream, MASCE_TAG, &self.registry).map_err(|error| {
                self.cursor.error(
                    mesh.path,
                    mesh.payload_start,
                    LevelErrorKind::StorageRestore(error),
                )
            })?;
        if stream.tell() != mesh.bytes.len() {
            return Err(self.cursor.error(
                mesh.path,
                mesh.payload_start,
                LevelErrorKind::StorageBlockMismatch {
                    declared: mesh.bytes.len(),
                    consumed: stream.tell(),
                },
            ));
        }
        let destination = match target {
            MeshTarget::Shared { .. } => &mut self.shared_meshes,
            MeshTarget::StaticFloorBasis => &mut self.static_meshes,
        };
        destination.try_reserve(1).map_err(|_| {
            self.cursor.error(
                mesh.path,
                mesh.payload_start,
                LevelErrorKind::Allocation {
                    resource: "mesh repositories",
                },
            )
        })?;
        destination.push(Mesh::from_repository(&repository));
        Ok(())
    }
}

impl LevelDocument {
    /// Parse one complete `.mllev` byte buffer, including inactive deferred archive sections.
    pub fn parse(level: &str, bytes: &[u8]) -> Result<Self, LevelError> {
        Parser::new(level, bytes).parse()
    }
}
