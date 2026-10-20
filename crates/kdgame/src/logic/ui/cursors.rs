//! Как курсор ВЫГЛЯДИТ: таблица «вид → картинка» из `~CursorDeviceImp` и
//! `Scripts/Interface/Cursors.txt` (12 картинок).
//!
//! Слота «нарисовать курсор» нет: `test` менеджера (слот 2) пишет в снимок *вид* и до четырёх строк
//! подсказки, картинку выбирает ДЕСТРУКТОР снимка (`sub_55F580`) до обработки клика. Шаг
//! вид→картинка — чистая функция одного целого; оракула нет (ни
//! `oracle/gold/cursor_kind_image.tsv`, ни `tests/oracle_m8_cursor.rs`), таблица закреплена
//! юнит-тестом против дизассемблера (слабее).
//!
//! # Две нумерации
//!
//! * **вид** `0..=12` (`device+0x54`, тринадцать значений); **картинка** `0..=11` (строка
//!   `Cursors.txt`).
//!
//! Немонотонны: вид `4` (умолчание конструктора) — картинка `0`, вид `0` — картинка `5`; виды `1` и
//! `5` делят `10`; всё выше `12` — картинка `0` (`cmp eax, 0xC / ja` по `0x55F5CA`, не заворот).
//! Покадровой анимации нет (один `.tga` на строку, ни счётчика, ни таймера в 60-байтном элементе
//! `sub_478430`).
//!
//! Картинки ПОСТАВЛЯЮТСЯ: все одиннадцать `.tga` в оверлее `datavz`, `Pictures/interface/Cursors/`
//! (зеркало `Textures.sys/Cursors/`; разведка §11.1 искала только в `kdr_pictures`):
//! [`PICTURE_PREFIX`]. `crate::level::cursor_draw` ставит,
//! `crate::level::scene::GameScene::interface_overlay` рисует.

use crate::data::table::{Table, TableError};

/// `Scripts/Interface/Cursors.txt`: откуда конструктор `MenuMgr::ic_MouseCursor` (`sub_478430`) читает свои двенадцать строк. **Поставляется только в оверлее `datavz`** (измерено: у `kdr_pictures` копии нет).
pub const LOGICAL_PATH: &str = "Scripts/Interface/Cursors.txt";

/// Каталог, который `sub_478430` (`sub_404920(dir, off_6F2A54, image)`) приписывает к колонке `image`, прежде чем `sub_404100` добавит `".tga"`.
///
/// Измерено по данным, а не прочитано из `off_6F2A54`: все одиннадцать различных картинок, названных `Cursors.txt`, есть как `Data_unpacked/datavz/Pictures/interface/Cursors/<Image>.tga` (регистр смешанный на диске, нижний в таблице: сворачивает `crate::data::normalize_logical`), и ни один другой каталог дерева их не несёт.
/// Это измерение того, где файлы ЕСТЬ; сама строка в `.data` остаётся непрочитанной, и док не заявляет дизассемблер.
pub const PICTURE_PREFIX: &str = "pictures/interface/Cursors/";

/// Сколько строк `sub_478430` резервирует: `sub_63FCE6(this+2, 60, 12, …)`, вектор ровно из двенадцати 60-байтных элементов; в данных ровно двенадцать строк.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub const PICTURES: usize = 12;

/// Цвет обычной строки подсказки курсора: `0x00FF00`. `{ДИЗ}` В `seg_00560000` (все тринадцать `test`) встречаются РОВНО два цвета: `65280` и [`HINT_REFUSAL`]. Отображаемое имя цели пишется этим всегда и у всех семи менеджеров, которые его пишут (`docs/audit/recon-voice-on-weapon-and-highlight.md` §2.3–2.4).
/// Цвета «по фракции» тут НЕТ: он у подписи над головой, `crate::level::banners`.
pub const HINT_TEXT: u32 = 0x0000_FF00;

/// Цвет строки ПРИЧИНЫ ОТКАЗА: `0xFF0000`. Так пишутся локализованные `gf_no_ent`, `gf_out_of_rng`, `gf_no_wisdom_4_hack` и остальные.
pub const HINT_REFUSAL: u32 = 0x00FF_0000;

/// Сколько строк подсказки несёт снимок курсора: `slot6(kind, s1, s2, s3, s4)`.
pub const HINT_LINES: usize = 4;

/// Размер текста по умолчанию, к которому `sub_478430` откатывается, когда `sscanf("%d,%d")` не разбирает колонку `text_size`: `200,30`, тогда как каждая строка данных несёт `300,30`.
pub const DEFAULT_TEXT_SIZE: (i32, i32) = (200, 30);

/// ВИД курсора, который `test` менеджера пишет в снимок кадра (`CursorDeviceImp+0x54`). Назван по строке `Cursors.txt`, в которую разрешается (`cursor_kind_to_image`), потому что у картинки своего имени нет. Число — собственное оригинала: по нему индексируется таблица переходов `0x55F7AC`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
pub enum CursorKind {
    /// `0` → картинка 5 `CT_CANUSE`. Пишут три половины менеджера использования (`sub_561280`, `sub_566C20`, `sub_567540`).
    CanUse = 0,
    /// `1` → картинка 10 `CT_PICKUP`. `sub_5633C0` (Menu) и `sub_5658F0` (Treatment).
    Pickup = 1,
    /// `2` → картинка 6 `CT_SELECT`. `sub_5643A0` (Select).
    Select = 2,
    /// `3` → картинка 7 `CT_UNLOAD`. `sub_562B30` (Landing).
    Unload = 3,
    /// `4` → картинка 0 `CT_NORMAL`. **Умолчание самого конструктора** (`0x55F5C3` пишет `0` в локал картинки до самого switch; поле вида стартует с `4`): это то, что видит игрок, когда ни один менеджер не принял.
    Normal = 4,
    /// `5` → тоже картинка 10 `CT_PICKUP`. Ничто в образе его не пишет.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    PickupAlt = 5,
    /// `6` → картинка 9 `CT_SPECIAL`. Писателя в образе не найдено.
    Special = 6,
    /// `7` → картинка 8 `CT_SHIPMENT`. `sub_564520` (Shipment).
    Shipment = 7,
    /// `8` → картинка 1 `CT_CANMOVE`. `sub_563700` (Move, принято) и `sub_563D70` (Rotate).
    CanMove = 8,
    /// `9` → картинка 2 `CT_CANNOTMOVE`. **Универсальный отказ**: пишется из 39 мест.
    CannotMove = 9,
    /// `10` → картинка 3 `CT_CANATTACK`. `sub_56F360`, `sub_5633C0`.
    CanAttack = 10,
    /// `11` → картинка 4 `CT_CANNOTATTACK`. `sub_561730` (собственный `test` Attack), `sub_571250`, `sub_571990`.
    CannotAttack = 11,
    /// `12` → картинка 11 `CT_SWAP`. Есть в обеих таблицах; писателя в образе нет.
    Swap = 12,
}

impl CursorKind {
    /// Каждый вид, для которого у таблицы переходов есть ветка, по порядку: область [`cursor_kind_to_image`].
    #[cfg(test)]
    pub const ALL: [CursorKind; 13] = [
        CursorKind::CanUse,
        CursorKind::Pickup,
        CursorKind::Select,
        CursorKind::Unload,
        CursorKind::Normal,
        CursorKind::PickupAlt,
        CursorKind::Special,
        CursorKind::Shipment,
        CursorKind::CanMove,
        CursorKind::CannotMove,
        CursorKind::CanAttack,
        CursorKind::CannotAttack,
        CursorKind::Swap,
    ];

    /// Сырое число, которое оригинал хранит в `CursorDeviceImp+0x54`.
    #[must_use]
    pub fn code(self) -> u32 {
        self as u32
    }

    /// Строка `Cursors.txt`, которую рисует этот вид: [`cursor_kind_to_image`] без случая вне диапазона, недостижимого для типизированного вида.
    #[must_use]
    pub fn image(self) -> usize {
        cursor_kind_to_image(self.code())
    }
}

/// Switch `sub_55F580` (`0x55F5CA`..`0x55F640`): **вид** курсора → строка `Cursors.txt`. Снят с
/// таблицы переходов `0x55F7AC` и тринадцати веток `mov dword ptr [ebp - 0x64], imm`, закреплён
/// байтами `oracle/gold/cursor_kind_image.tsv`.
///
/// ```text
/// 0x55F5C3  mov dword ptr [ebp - 0x64], 0   ; the picture local starts at 0 ...
/// 0x55F5CA  cmp eax, 0xC
/// 0x55F5CD  ja  0x55F640                    ; ... and anything past 12 keeps it: CT_NORMAL
/// 0x55F5CF  jmp dword ptr [eax*4 + 0x55F7AC]
/// ```
///
/// Сырой `u32`, не [`CursorKind`]: ветку `ja` enum не выразит, а голден её проверяет.
#[must_use]
pub fn cursor_kind_to_image(kind: u32) -> usize {
    match kind {
        0 => 5,
        1 => 10,
        2 => 6,
        3 => 7,
        4 => 0,
        5 => 10,
        6 => 9,
        7 => 8,
        8 => 1,
        9 => 2,
        10 => 3,
        11 => 4,
        12 => 11,
        // `cmp eax, 0xC / ja`: вне диапазона — CT_NORMAL, не заворот и не паника.
        _ => 0,
    }
}

/// Одна строка `Cursors.txt` = один 60-байтный элемент вектора `MenuMgr::ic_MouseCursor`. Смещения собственного элемента оригинала (`sub_478430`, сверено с чтениями `sub_47AB80`): `+0` построенный путь текстуры, `+12` ширина, `+16` высота, `+20` x, `+24` y, `+28..+59` четыре смещения текста `(dx, dy)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorPicture {
    /// Колонка `name`, `CT_NORMAL`…: только подпись; по ней ничто не индексирует, индекс — ПОРЯДОК СТРОК (`sub_478430` заполняет вектор со строки 1 вниз).
    pub name: String,
    /// Колонка `image` без каталога и без `.tga` ([`Self::texture_path`]).
    pub image: String,
    /// `+20` / `+24`. Заполняется и НИКОГДА не читается ни одним кодом, который нашла разведка; почти наверняка горячая точка. Оставлено, потому что выброс колонки, которую оригинал разбирает, сделал бы читатель порта молча отличным от `sub_478430` (UNRESOLVED §11.5).
    pub x: i32,
    pub y: i32,
    /// `+12` / `+16`. `sub_47AB80` обрезает блит по экрану через `min(screen - mouse, width/height)`.
    pub width: i32,
    pub height: i32,
    /// `+28..+59`: где ставится каждая из четырёх строк подсказки относительно позиции мыши. `sscanf("%d,%d")`; строка, не разобравшаяся, получает `(0, 0)`, что и оставляет собственный путь оригинала без инициализации при неудаче.
    pub text_offsets: [(i32, i32); 4],
}

impl CursorPicture {
    /// `sub_404920(dir, off_6F2A54, image)` + `sub_404100(…, ".tga")`: логический путь, который оригинал строит для строки. Префикс каталога `off_6F2A54` из образа не прочитан; [`PICTURE_PREFIX`] — где файлы на деле лежат. Прежний `Pictures/{image}.tga` не разрешался ни во что.
    #[must_use]
    pub fn texture_path(&self) -> String {
        // Не инлайн `{PICTURE_PREFIX}`: реестр (`tools/portmap_gen.py`) ищет имя в КОДЕ, а внутри строки формата не видит и записал бы константу как никем не вызываемую.
        format!("{}{}.tga", PICTURE_PREFIX, self.image)
    }
}

/// Из какой строки `Cursors.txt` движок берёт общие на файл `font` и `text_size`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontRow {
    /// kdgame (`sub_478430`): читает обе колонки в цикле по строкам, побеждает ПОСЛЕДНЯЯ.
    Last,
    /// `game.exe` доремастера 1.8 (`MenuMgr::ic_MouseCursor`, ctor `sub_4D6120`): после цикла
    /// `{ДИЗ}` `sub_46DDA0(file, 1, 9)` и `sub_46DDA0(file, 1, 10)` — ячейки ПЕРВОЙ строки данных.
    /// `{ДАН}` в `Cursors.txt` 1.8 шрифт (`mila_s`) и размер (`200,30`) есть только у `CT_NORMAL`;
    /// правило kdgame дало бы пустой шрифт, и подсказка курсора (имя тела под ним) не рисовалась.
    First,
}

/// Весь `Scripts/Interface/Cursors.txt`, как его держит `MenuMgr::ic_MouseCursor`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CursorTable {
    pictures: Vec<CursorPicture>,
    font: String,
    text_size: (i32, i32),
}

impl CursorTable {
    /// `sub_478430`: прочитать поставляемую таблицу. Колонки разрешаются ПО ИМЕНИ (`logic::table`), как `sub_5CC950` для любой другой таблицы, так что переставленный файл читается верно. # Errors: всё, что отвергает [`Table::parse`], или строка без одной из шести обязательных колонок.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn parse(bytes: &[u8]) -> Result<Self, TableError> {
        Self::parse_with(bytes, FontRow::Last)
    }

    /// [`Self::parse`] с правилом движка для `font`/`text_size` ([`FontRow`]).
    /// # Errors
    /// Как у [`Self::parse`].
    pub fn parse_with(bytes: &[u8], font_row: FontRow) -> Result<Self, TableError> {
        let table = Table::parse("Cursors.txt", bytes)?;
        let mut pictures = Vec::with_capacity(table.len());
        // `font` и `text_size` читаются в ОДНУ пару полей на файл внутри цикла по строкам: побеждает ПОСЛЕДНЯЯ строка на всю таблицу (`this+796` и `this+788/792`). Все строки данных несут одно и то же, но порт воспроизводит правило, а не совпадение.
        let mut font = String::new();
        let mut text_size = DEFAULT_TEXT_SIZE;
        for row in table.rows() {
            pictures.push(CursorPicture {
                name: row.required("name")?.trim().to_owned(),
                image: row.required("image")?.trim().to_owned(),
                x: row.i32("x")?,
                y: row.i32("y")?,
                width: row.i32("width")?,
                height: row.i32("height")?,
                text_offsets: [
                    parse_pair(row.get("text_xy_1")),
                    parse_pair(row.get("text_xy_2")),
                    parse_pair(row.get("text_xy_3")),
                    parse_pair(row.get("text_xy_4")),
                ],
            });
            if font_row == FontRow::Last || pictures.len() == 1 {
                font = row.get("font").unwrap_or_default().trim().to_owned();
                text_size = parse_size(row.get("text_size"));
            }
        }
        Ok(CursorTable {
            pictures,
            font,
            text_size,
        })
    }

    /// Строки в порядке файла, который И ЕСТЬ индекс картинки.
    #[must_use]
    pub fn pictures(&self) -> &[CursorPicture] {
        &self.pictures
    }

    /// Картинка по индексу строки, то есть по тому, что отвечает [`cursor_kind_to_image`].
    #[must_use]
    pub fn picture(&self, index: usize) -> Option<&CursorPicture> {
        self.pictures.get(index)
    }

    /// Вся цепочка одним вызовом: что видит игрок для данного вида курсора.
    #[must_use]
    pub fn for_kind(&self, kind: CursorKind) -> Option<&CursorPicture> {
        self.picture(kind.image())
    }

    /// `this+796`: ОДИН шрифт каждой строки подсказки каждого курсора (`mila_s` в данных).
    #[must_use]
    pub fn font(&self) -> &str {
        &self.font
    }

    /// `this+788`/`this+792`: размер четырёх текстовых виджетов подсказки, общий для всего файла.
    #[must_use]
    #[cfg(test)]
    pub fn text_size(&self) -> (i32, i32) {
        self.text_size
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pictures.is_empty()
    }
}

/// `sscanf(cell, "%d,%d")`: оригинал оставляет пару `0,0`, когда не совпало.
fn parse_pair(cell: Option<&str>) -> (i32, i32) {
    let Some((left, right)) = cell.and_then(|cell| cell.trim().split_once(',')) else {
        return (0, 0);
    };
    match (left.trim().parse(), right.trim().parse()) {
        (Ok(x), Ok(y)) => (x, y),
        _ => (0, 0),
    }
}

/// Тот же `sscanf`, но значение неудачи колонки `text_size` — `200,30`, а не `0,0` (`sub_478430` инициализирует пару до вызова и перезаписывает только при успехе).
fn parse_size(cell: Option<&str>) -> (i32, i32) {
    match parse_pair(cell) {
        (0, 0) => DEFAULT_TEXT_SIZE,
        pair => pair,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Поставляемый файл дословно (CRLF, ведущие пробелы строк продолжения и всё): двенадцать строк `Data_unpacked/datavz/Scripts/Interface/Cursors.txt`.
    const SHIPPED: &[u8] = b"name\tx\ty\twidth\theight\timage\ttext_xy_1\ttext_xy_2\ttext_xy_3\ttext_xy_4\tfont\ttext_size\r\n\
CT_NORMAL\t1\t1\t32\t32\tnormalcursor\t0,-10\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_CANMOVE\t1\t1\t48\t48\tcanmovecursor\t30,26\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_CANNOTMOVE\t1\t1\t48\t48\tcannotmovecursor\t30,26\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_CANATTACK\t13\t14\t128\t128\tcanattackcursor\t34,29\t34,42\t34,54\t34,66\tmila_s\t300,30\r\n\
   CT_CANNOTATTACK\t13\t14\t64\t64\tcannotattackcursor\t34,29\t34,42\t34,54\t34,66\tmila_s\t300,30\r\n\
   CT_CANUSE\t2\t2\t32\t32\tcanusecursor\t0,-10\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_SELECT\t4\t5\t64\t64\tselectcursor\t28,31\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_UNLOAD\t1\t1\t32\t32\tunloadcursor\t0,-10\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_SHIPMENT\t1\t1\t32\t32\tshipmentcursor\t0,-10\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_SPECIAL\t2\t2\t64\t64\tpickupcursor\t34,28\t34,41\t34,53\t34,51\tmila_s\t300,30\r\n\
   CT_PICKUP\t2\t2\t64\t64\tpickupcursor\t34,28\t34,41\t34,53\t34,51\tmila_s\t300,30\r\n\
   CT_SWAP\t12\t12\t64\t64\tswapcursor\t34,31\t32,16\t34,45\t32,42\tmila_s\t300,31\r\n";

    fn shipped() -> CursorTable {
        CursorTable::parse(SHIPPED).expect("the shipped table parses")
    }

    #[test]
    fn the_shipped_file_has_exactly_twelve_rows_in_picture_order() {
        let table = shipped();
        assert_eq!(table.pictures().len(), PICTURES);
        let names: Vec<&str> = table
            .pictures()
            .iter()
            .map(|picture| picture.name.as_str())
            .collect();
        assert_eq!(
            names,
            vec![
                "CT_NORMAL",
                "CT_CANMOVE",
                "CT_CANNOTMOVE",
                "CT_CANATTACK",
                "CT_CANNOTATTACK",
                "CT_CANUSE",
                "CT_SELECT",
                "CT_UNLOAD",
                "CT_SHIPMENT",
                "CT_SPECIAL",
                "CT_PICKUP",
                "CT_SWAP",
            ]
        );
    }

    #[test]
    fn a_row_is_read_by_column_name_not_by_position() {
        let table = shipped();
        let attack = table.picture(3).expect("row 3");
        assert_eq!(attack.name, "CT_CANATTACK");
        assert_eq!((attack.x, attack.y), (13, 14));
        assert_eq!((attack.width, attack.height), (128, 128));
        assert_eq!(attack.image, "canattackcursor");
        assert_eq!(
            attack.text_offsets,
            [(34, 29), (34, 42), (34, 54), (34, 66)]
        );
        assert_eq!(
            attack.texture_path(),
            "pictures/interface/Cursors/canattackcursor.tga"
        );
    }

    #[test]
    fn negative_text_offsets_survive_the_pair_parser() {
        // Первая подсказка `CT_NORMAL` стоит НАД курсором: `0,-10`.
        assert_eq!(
            shipped().picture(0).expect("row 0").text_offsets[0],
            (0, -10)
        );
    }

    #[test]
    fn the_font_and_text_size_come_from_the_last_row_of_the_file() {
        let table = shipped();
        assert_eq!(table.font(), "mila_s");
        // `CT_SWAP`, ПОСЛЕДНЯЯ строка, единственная строка данных с другим `text_size` (`300,31`): поэтому правило «побеждает последняя» вообще видно.
        assert_eq!(table.text_size(), (300, 31));
    }

    /// `Cursors.txt` 1.8 дословно по колонкам шрифта: шрифт и размер есть только у первой строки.
    const PC18_HEAD: &[u8] =
        b"name\tx\ty\twidth\theight\timage\ttext_xy_1\ttext_xy_2\ttext_xy_3\tfont\ttext_size\r\n\
CT_NORMAL\t0\t0\t32\t32\tnormalcursor\t0,-10\t32,16\t0,42\tmila_s\t200,30\r\n\
  CT_CANMOVE\t0\t0\t48\t48\tcanmovecursor\t30,23\t32,16\t0,42\t\t\r\n\
  CT_PICKUP\t16\t16\t64\t64\tpickupcursor\t34,27\t34,39\t34,51\t\t\r\n";

    #[test]
    fn game_exe_takes_the_font_from_the_first_row_kdgame_from_the_last() {
        let first = CursorTable::parse_with(PC18_HEAD, FontRow::First).expect("parses");
        assert_eq!(first.font(), "mila_s");
        assert_eq!(first.text_size(), (200, 30));
        // Правило kdgame на тех же данных теряет шрифт — подсказка не рисовалась бы.
        let last = CursorTable::parse_with(PC18_HEAD, FontRow::Last).expect("parses");
        assert_eq!(last.font(), "");
        // На поставке ремастера (все строки с шрифтом) правило 1.8 даёт тот же шрифт.
        let shipped_first = CursorTable::parse_with(SHIPPED, FontRow::First).expect("parses");
        assert_eq!(shipped_first.font(), "mila_s");
        assert_eq!(shipped_first.text_size(), (300, 30));
    }

    #[test]
    fn a_broken_text_size_falls_back_to_two_hundred_by_thirty() {
        assert_eq!(parse_size(Some("garbage")), DEFAULT_TEXT_SIZE);
        assert_eq!(parse_size(None), DEFAULT_TEXT_SIZE);
        assert_eq!(parse_size(Some("300,30")), (300, 30));
        // ...а сломанное смещение текста — 0,0, не умолчание размера.
        assert_eq!(parse_pair(Some("garbage")), (0, 0));
        assert_eq!(parse_pair(Some("7")), (0, 0));
    }

    /// Таблица переходов `0x55F7AC` ветка в ветку, как ПРОЧИТАНА, а не как исполнена (эмуляторного оракула для неё нет).
    #[test]
    fn every_kind_maps_to_the_picture_the_jump_table_names() {
        let expected = [5usize, 10, 6, 7, 0, 10, 9, 8, 1, 2, 3, 4, 11];
        for (kind, want) in expected.into_iter().enumerate() {
            assert_eq!(cursor_kind_to_image(kind as u32), want, "kind {kind}");
        }
        for kind in CursorKind::ALL {
            assert_eq!(cursor_kind_to_image(kind.code()), kind.image());
            assert!(kind.image() < PICTURES);
        }
    }

    #[test]
    fn anything_past_twelve_is_the_normal_cursor_rather_than_a_wrap() {
        for kind in [13u32, 14, 255, 1_000, u32::MAX] {
            assert_eq!(cursor_kind_to_image(kind), 0, "`ja 0x55F640` at 0x55F5CD");
        }
    }

    #[test]
    fn the_default_kind_and_the_default_picture_are_not_the_same_number() {
        // Конструктор оставляет `kind = 4`, а switch превращает это в картинку 0: ловушка, ради которой модуль.
        assert_eq!(CursorKind::Normal.code(), 4);
        assert_eq!(CursorKind::Normal.image(), 0);
        assert_eq!(
            shipped().for_kind(CursorKind::Normal).unwrap().name,
            "CT_NORMAL"
        );
        assert_eq!(
            shipped().for_kind(CursorKind::CanUse).unwrap().name,
            "CT_CANUSE"
        );
        assert_eq!(
            shipped().for_kind(CursorKind::Swap).unwrap().name,
            "CT_SWAP"
        );
        // Два вида, одна картинка.
        assert_eq!(CursorKind::Pickup.image(), CursorKind::PickupAlt.image());
    }
}
