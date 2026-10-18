//! Размещения из документа уровня: объекты, эффекты, звуки и разбор имён звуков.

use super::*;

/// Размещение `general/floors/*/object/*`: какой shared mesh и где. После C-строк свойств каждая запись начинается с `u32` индекса меша и построчной мировой матрицы 4x4; остальное — runtime-поведение, которого порт пока не моделирует. Прежнее правило требовало остаток РОВНО 112 байт и молча терял каждую запись с поведением: 464 из 3420 размещений (13.6 %), сосредоточенных на нескольких картах (`reactor` 58 %, `dock` 45 %, `stone_park` 33 %). Правило «не меньше 112 байт, читать префикс, хвост игнорировать» — не догадка: все 3420 размещений 32 шипнутых карт разбираются, каждый индекс меша в диапазоне (вне диапазона — жёсткая ошибка, то есть это настоящая проверка), и у ВСЕХ 3420 матриц последний столбец ровно `(0, 0, 0, 1)` — инвариант построчной аффинной матрицы, которому произвольные байты, прочитанные как 16 float, не удовлетворили бы.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectPlacement {
    /// Точный отображаемый путь в архиве, включая имя записи объекта.
    pub path: String,
    /// Прямой индекс в [`LevelDocument::shared_meshes`], а не имя записи объекта.
    pub shared_mesh_index: usize,
    /// Построчная мировая матрица из статического префикса.
    pub world: Matrix3,
    /// ПОЛНЫЕ дорожки ключей детали — перемещение и поворот (`level::keyanim::KeyTracks`). Лежат прямо в записи объекта ПОСЛЕ матрицы ({ДАН}): `u32 nTrans; nTrans × {f32 t; f32 x, y, z}`; `u32 nAngles; nAngles × {f32 t; f32 w, x, y, z}`. Выборка — методы `KeyTracks` (`sub_440100`/`sub_440010`/`sub_4282E0`), длительность — `KeyTracks::duration` (`sub_4369A0`); пустые дорожки дают `0.0`.
    pub anim: crate::data::level::keyanim::KeyTracks,
    /// Строки свойств записи в порядке архива. Они делают объект объектом, а не декорацией: `Name` — редакторская идентичность, на которую ссылается тактический `.grid` (`ManObjName:Door4` ↔ `Name=Door4`), `crushtype`/`hitpoints`/`box_size` описывают поведение. Хранятся как есть, с дублями и неизвестными ключами: смысл ключа решает потребитель, а не читатель.
    pub properties: Vec<(String, String)>,
}

impl ObjectPlacement {
    /// Первое значение свойства по ключу или `None`; ключи сравниваются точно, как их пишет архив.
    #[must_use]
    pub fn property(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// Редакторская идентичность, на которую `.grid` ссылается через `ManObjName`/`HeightObjName`.
    /// {ДИЗ sub_42B440} `DynObjectOldData::ReadVars`: `Name`, а без него — `name` (ни того, ни другого — исключение «No object name»). {ДАН} ящики ВЗ (`plaza` `Container_252`) несут только `name`: без второй ветки все они звались `""` и путались между собой.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.property("Name").or_else(|| self.property("name"))
    }

    /// Длительность клипа детали — `KeyTracks::duration` (`sub_4369A0`).
    #[must_use]
    pub fn anim_seconds(&self) -> f32 {
        self.anim.duration()
    }
}

/// Размещение `general/floors/*/effect/*`: какая система эффекта, где и каким цветом. Форма записи как у [`ObjectPlacement`] — C-строки свойств и 64-байтовая построчная мировая матрица, но смысл несут свойства, поэтому читатель их хранит. Оригинал читает те же два (`sub_4385F0`): `Effect` называет систему в `Scripts/Effects/3DEffects.txt`, необязательный `color` перекрывает оттенок спрайта. Корпус: 1033 записи на 32 картах, 883 с набором `Effect`/`floor`/`name`/`object` и 150 ещё с `color` (`recon/HALO-EFFECTS.md`).
#[derive(Debug, Clone, PartialEq)]
pub struct EffectPlacement {
    /// Точный отображаемый путь в архиве, включая имя записи эффекта.
    pub path: String,
    /// Свойство `Effect`: имя системы, разрешаемое по `3DEffects.txt`.
    pub system: String,
    /// Свойство `floor`, когда есть и число. Порт эффекты по этажам не режет (оригинал тоже), метка хранится для диагностики.
    pub floor: Option<u32>,
    /// Свойство `color` из `vector3(r,g,b)`, делённое на 255, или `None`. Не белый по случайности: оригинал по умолчанию берёт `255,255,255` (`sub_4385F0`, `1132396544`), поэтому подстановка `[1.0; 3]` верна, но различие сохранено — вызывающий отличит «белый задан» от «не задан».
    pub color: Option<[f32; 3]>,
    /// Построчная матрица ЕДИНИЧНОГО ЯЩИКА редактора уровня, а не самого эффекта; эффект в центре ящика ([`EffectPlacement::position`]).
    pub world: Matrix3,
}

impl EffectPlacement {
    /// Мировая позиция эффекта — ЦЕНТР ящика размещения, а не перенос матрицы. `sub_4385F0` (`0x4385F0`) строку переноса не читает: точку `(0.5, 0.5, 0.5)` прогоняет через матрицу записи `sub_41A4B0` и кладёт результат позицией эффекта, затем так же `(0,0,1)`, `(0,1,0)`, `(1,0,0)` — три базисные оси. Запись `BoxNN` — единичный куб редактора, и эффект горит в его середине (0.5 — оттуда, а не от тактической сетки).
    ///
    /// Чтение переноса ставило огонь `h_house` рядом с бочкой (`23.515, 13.336, 0.560` при bbox бочки с `23.62, 13.47, 0.15`) и светлячков под фонарём, а не вокруг лампы; с центром ящика оба там, где у оригинала. Считается полное преобразование, а не константа `+0.5`, хотя все 1033 записи на 32 картах несут точное тождество 3x3 с `m15 == 1` (на шипнутых данных одно и то же, включая Z): мод может масштабировать или вращать ящик, и оригинал породит эффект в его настоящем центре.
    #[must_use]
    pub fn position(&self) -> [f32; 3] {
        transform_point(&self.world, [0.5, 0.5, 0.5])
    }

    /// Цвет оттенка с умолчанием оригинала `255,255,255`.
    #[must_use]
    pub fn color_or_default(&self) -> [f32; 3] {
        self.color.unwrap_or([1.0, 1.0, 1.0])
    }
}

/// Источник звука `general/floors/*/sound/*` — чем карта шумит сама по себе (гул улицы, капли, сирена вдалеке).
///
/// `{ДИЗ 0x420CA5}` `add ebx, 0x48` — запись занимает 72 байта, шаг обхода вектора уровня; `{ДИЗ 0x421123}` `mov edi, [ebx+0x8e0]` / `{ДИЗ 0x421129}` `cmp edi, [ebx+0x8e4]` — вектор в поле уровня `+0x8E0`.
///
/// Форма записи в архиве — брат [`EffectPlacement`]: свойства строками, затем ровно 64 байта матрицы. `{ПСК 0x41FED0}`: `mll::utils::operator>>` вынимает свойства узла, следом `basic_istream::read(поток, буфер, 64)`. `{ДАН}` у всех 233 записей поставки хвост после свойств ровно 64 байта. Разбор одной записи — `sub_4387F0` (`0x4387F0`), полный разбор.
#[derive(Debug, Clone, PartialEq)]
pub struct SoundPlacement {
    /// Полный путь записи в архиве, включая имя узла.
    pub path: String,
    /// Сырое значение свойства имени до резки по `##` — `+0x0C`.
    pub source: String,
    /// Имена файлов после резки `sub_438CF0` (`0x438CF0`) — `+0x00`. Пусто, когда запись не несёт ни одного из четырёх написаний ключа: у оригинала строка `+0x0C` и вектор пусты, `sub_438560` возвращает саму пустую строку.
    pub names: Vec<String>,
    /// Код типа — `+0x1C`; это БИТОВАЯ МАСКА ([`Self::FLAG_FLAT`]).
    pub kind: u32,
    /// Период `Frequency` — `+0x20`; `{ДИЗ 0x438C3F}` `movss xmm0, [0x68210c]`, байты `00 00 80 3F`: умолчание `1.0`.
    pub frequency: f32,
    /// Свойство `floor`, когда есть и число. Оригинал источники звука по этажам не режет; метка для диагностики, как у [`EffectPlacement::floor`].
    pub floor: Option<u32>,
    /// Матрица записи. Положение источника — НЕ перенос, а центр ящика ([`SoundPlacement::position`]).
    pub world: Matrix3,
}

impl SoundPlacement {
    /// Бит 1 — «плоский» (без положения в мире). `{ДИЗ 0x420AAD}` `mov al, [ebx+0x1c]` + `{ДИЗ 0x420AB2}` `and al, 1`; байт выбирает пресет (`{ДИЗ 0x420B0E}` `cmove esi, edi`) и в тике (`{ДИЗ 0x42118F}` `test byte [edi+0x1c], 1`).
    pub const FLAG_FLAT: u32 = 1;
    /// Бит 2 — «случайный»: играет покадровый тик. `{ДИЗ 0x421140}` `test byte [edi+0x1c], 2`.
    pub const FLAG_RANDOM: u32 = 2;
    /// Бит 4 — «зацикленный»: заводится один раз при активации уровня. `{ДИЗ 0x420AA3}` `test byte [ebx+0x1c], 4` / `je 0x420c74`.
    pub const FLAG_CYCLED: u32 = 4;

    /// `Type = random` — `{ДИЗ 0x438B73}` `mov dword [edi+0x1c], 2`.
    pub const RANDOM_3D: u32 = Self::FLAG_RANDOM;
    /// `Type = random2d` — `{ДИЗ 0x438B98}` `mov dword [edi+0x1c], 3`.
    pub const RANDOM_2D: u32 = Self::FLAG_RANDOM | Self::FLAG_FLAT;
    /// `Type = cycled2d` — `{ДИЗ 0x438BE8}`, ветка «равно» даёт `5`.
    pub const CYCLED_2D: u32 = Self::FLAG_CYCLED | Self::FLAG_FLAT;
    /// Зацикленный 3D — код, которого разбор не выдаёт НИКОГДА. Третья проверка типа повторно сравнивает `random2d` тем же литералом, что вторая (`sound_type_code`): мертвы плоский пресет у зацикленного (выбирается всегда) и ветка, задающая зацикленному голосу положение в мире (`crate::level::sounds` `start_cycled`). Константа заведена, чтобы проверке было на что сослаться: если порт начнёт выдавать `4`, он разойдётся с оригиналом.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub const CYCLED_3D: u32 = Self::FLAG_CYCLED;
    /// Незнакомая строка типа. `{ДИЗ 0x438BDE}` `neg/sbb/and 0xfffffffc/add 5` — при несовпадении `cycled2d` выходит ровно `1`; ни бита «случайный», ни «зацикленный»: запись читается, но не звучит.
    pub const SILENT: u32 = Self::FLAG_FLAT;

    /// Положение источника: ЦЕНТР ящика записи, а не перенос матрицы. `{ДИЗ 0x438C71}` кладёт три раза `0x3f000000` (= `0.5`) и зовёт `0x41A4B0` с матрицей записи; результат — `+0x28…+0x30` (`{ДИЗ 0x438C99}`). То же, что `sub_4385F0` для эффекта, и та же причина считать преобразование целиком, а не прибавлять `0.5`: наклонённый или растянутый ящик мода оригинал озвучит из настоящего центра.
    #[must_use]
    pub fn position(&self) -> [f32; 3] {
        transform_point(&self.world, [0.5, 0.5, 0.5])
    }

    /// Плоский ли — бит 1 кода типа.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_flat(&self) -> bool {
        self.kind & Self::FLAG_FLAT != 0
    }

    /// Случайный ли — бит 2 ([`Self::FLAG_RANDOM`]); играет покадровый тик уровня.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_random(&self) -> bool {
        self.kind & Self::FLAG_RANDOM != 0
    }

    /// Зацикленный ли — бит 4; заводит активация уровня `sub_420A50`.
    #[must_use]
    pub fn is_cycled(&self) -> bool {
        self.kind & Self::FLAG_CYCLED != 0
    }
}

/// Код типа по свойству `Type`, `{ДИЗ 0x438B57 … 0x438BE8}` дословно:
///
/// ```text
/// 0x438b57  push 0x68373c   ; "random"      -> 0x438b73  mov [edi+0x1c], 2
/// 0x438b7c  push 0x683744   ; "random2d"    -> 0x438b98  mov [edi+0x1c], 3
/// 0x438ba1  push 0x683744   ; "random2d" ЕЩЁ РАЗ -> 0x438bbd  mov [edi+0x1c], 5   (недостижимо)
/// 0x438bc6  push 0x683750   ; "cycled2d"    -> равно 5, иначе 1
/// ```
///
/// Третья проверка веткой кода не записана: она не сработает (тот же литерал), а живая `else if` с
/// недостижимым телом лгала бы о порядке; след — [`SoundPlacement::CYCLED_3D`] и проверка, что код
/// не выдаётся. Сравнение `stricmp`; для ASCII — [`str::eq_ignore_ascii_case`].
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

/// Резка имени по `##` — `sub_438CF0` (`0x438CF0`), по дизассемблеру, не псевдокоду.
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
/// У последнего куска длина считается неверно — поведение оригинала: когда `##` не находится, `ebx`
/// — ДЛИНА остатка, а `eax = ebx - позиция` вычитает позицию второй раз: длина = `размер - 2 ×
/// позиция`. При `2 × позиция > размер` она отрицательна, беззнаковый `substr` зажимает по остатку
/// (кусок целый); иначе последнее имя ОБРЕЗАЕТСЯ. `{ДАН}` на поставке не проявляется: все девять
/// записей с `##` (`dock`, `final`, `gigamarket`, `police_dept`, `reactor`, `service`, `spaceport`,
/// `spaceport_temp`, `spacetrade`) дают тот же список, что обычная резка. Формула буквальна (мод
/// может попасть в обрезающий случай). Стережёт
/// `the_double_hash_cut_truncates_the_last_name_exactly_as_the_original_does`
/// (`tests/level_document.rs`): `"a##bcdefghij"` -> `["a", "bcdefg"]`, наивная
/// `raw.split("##").filter(непусто)` даёт `["a", "bcdefghij"]`. Тот же разбор §7.
pub(super) fn split_sound_names(raw: &str) -> Vec<String> {
    /// Что оригинал держит в `ebx` между `0x438D8E` и `0x438DA8`. Тип заведён ровно ради того, чтобы разные величины назывались по-разному: ошибка оригинала в том, что одно машинное слово хранит то ИНДЕКС разделителя, то ДЛИНУ остатка, а следующая инструкция вычитает позицию, не разбирая, что там; пока обе величины назывались одним именем, «упрощение» выглядело безобидным.
    enum InEbx {
        /// `0x438D8E` `mov ebx, eax` после `find` — АБСОЛЮТНЫЙ индекс разделителя.
        SeparatorAt(usize),
        /// `0x438D9E`/`0x438DA0` `mov ebx, eax` + `sub ebx, esi` — ДЛИНА остатка, `размер - позиция`.
        TailLength(usize),
    }

    const SEPARATOR: &[u8] = b"##";
    // По байтам, а не по символам: у оригинала `std::string`, `find`/`substr` считают байты. Значение приходит из архива через `from_utf8_lossy`, резать `&str` по произвольному смещению нельзя — граница символа не гарантирована.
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
        // `0x438DA6`/`0x438DA8`: `mov eax, ebx` / `sub eax, esi` — позиция вычитается ВСЕГДА, что бы ни лежало в `ebx`; в хвостовой ветке там уже длина, и позиция вычитается второй раз: длина куска `размер - 2 × позиция`.
        let piece_length = match in_ebx {
            InEbx::SeparatorAt(index) => index.checked_sub(pos),
            InEbx::TailLength(length) => length.checked_sub(pos),
        };
        let end = match piece_length {
            // `substr(позиция, длина)` берёт `min(длина, размер - позиция)`.
            Some(length) => pos.saturating_add(length).min(size),
            // Отрицательная длина у оригинала — беззнаковое огромное число, `substr` зажимает его по остатку: кусок выходит целым. Эта же ветка закрывает панику среза `bytes[pos..end]`: «очевидное» `in_ebx.min(size)` верно алгебраически ТОЛЬКО при `in_ebx >= pos`, иначе `end < pos` и срез падает; здесь `checked_sub` в таком случае даёт `None`.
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
        // `0x438E1B` `lea esi, [ebx + eax]`: позиция = `ebx` + размер(`"##"`), и снова что бы ни лежало в `ebx`.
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
