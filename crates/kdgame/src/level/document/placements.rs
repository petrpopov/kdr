//! Размещения из документа уровня: объекты, эффекты, звуки и разбор имён звуков.

use super::*;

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
    /// ПОЛНЫЕ дорожки ключей детали — перемещение и поворот
    /// (`level::keyanim::KeyTracks`). Дорожки лежат прямо в записи объекта ПОСЛЕ матрицы
    /// ([ДАН], прибавка 2026-09-05 в `docs/audit/recon-door-animation.md`):
    /// `u32 nTrans; nTrans × {f32 t; f32 x, y, z}`; `u32 nAngles;
    /// nAngles × {f32 t; f32 w, x, y, z}`. Выборка ключей — методы `KeyTracks`
    /// (`sub_440100`/`sub_440010`/`sub_4282E0`), длительность — `KeyTracks::duration`
    /// (`sub_4369A0`); пустые дорожки дают `0.0`.
    pub anim: crate::level::keyanim::KeyTracks,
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

    /// Длительность клипа детали — `KeyTracks::duration` (`sub_4369A0`).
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
pub(super) fn sound_type_code(value: &str) -> u32 {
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
pub(super) fn split_sound_names(raw: &str) -> Vec<String> {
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
