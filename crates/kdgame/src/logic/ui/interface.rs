//! Декларативный движок виджетов: `Scripts/interface/<Screen>.txt` → экран и виджеты. ЛОГИЧЕСКАЯ
//! половина (разбор, геометрия, попадание, якоря); рисует рендерер.
//!
//! # Оригинал
//!
//! `WidgetFactory` (ctor `sub_48A6E0`, синглтон `dword_70D8B4`) держит префикс
//! `"scripts/interface/"` и суффикс `".txt"`; `WidgetFactory::Load` (`sub_48B4D0`):
//!
//! * **запись 0 — заголовок** (ширина от файла к файлу разная, 21 вариант): поля ищутся по ИМЕНИ;
//! * **запись 1 — экран**: `region` — регион `Dialog`, `image` фон, верхний левый угол — начало
//!   фабрики: *регион следующих виджетов сдвигается на минус это начало* (`sub_4773C0(region,
//!   1,0,-originX, 0,1,-originY)` в хвосте `sub_48AB90`);
//! * **записи 2..** — виджеты: `sub_48C370` отображает `type` на девять классов и восемь
//!   конструкторов; девятый, `dialog`, пропускается (`default: continue`), в данных нет.
//!
//! # Четыре вещи, которые доказывают данные
//!
//! * **`region` — СПИСОК ТОЧЕК**: две — прямоугольник, N — многоугольник; 14 регионов —
//!   многоугольники до 20 вершин, у трёх экранов сам ЭКРАН; попадание — чётно-нечётное пересечение
//!   лучом ([`Region::contains`]);
//! * **`static_states` — ЧИСЛО картинок, не маска**: `sub_48BA10`, `n = atoi(static_states)`,
//!   `static_image0 .. static_image<n-1>`;
//! * **`tip` — КЛЮЧ строкового ресурса** (`sub_5230E0` при загрузке, [`Screen::resolve_tips`]); 28
//!   из 71 подсказок — литеральный русский текст;
//! * **тип `widget` создаётся ОТКЛЮЧЁННЫМ** (`vt[25](0)`, `0x48C27B`): украшение, ввода нет.
//!
//! # Якорь (`link`): хранится здесь, применяется в другом месте
//!
//! `sub_48AA20` превращает `link` в код `0..5`; он не аргумент конструктора, а подхватывается
//! `Dialog::AddChild(Widget*, link)` (слот 39, `sub_45CDC0`) в карту экрана; слот 40 (`sub_45CC10`)
//! применяет дельтой к последнему размеру экрана. Модуль записывает регистрацию
//! ([`Screen::add_child`], [`Screen::anchors`]) и НЕ двигает: применяет проход отрисовки, знающий
//! видеорежим.
//!
//! # Почему не [`crate::data::table::Table`]
//!
//! Формат и разбиение общие ([`crate::data::table::split_records`]), но `Table::parse` отвергает
//! запись с большим числом полей, чем колонок в заголовке. **33 записи интерфейсного корпуса
//! такие** (`background` в `MapEpisode2.txt` — 27 полей под 14-колоночным заголовком; остальные в
//! `datavz`); оригинал адресует поля индексом колонки и лишних не смотрит, поэтому [`Table`]
//! усекает.

use crate::data::str_res::StringTable;
use crate::data::table::split_records;
use crate::model::text::{HAlign, VAlign};
use std::fmt;

/// Авторское разрешение интерфейса, зашитое в `Dialog::Dialog` (`sub_45C8F0` по `0x45C9AD`: `mov [esi+0x4C], 0x280` / `mov [esi+0x50], 0x1E0`) ПОСЛЕ загрузки таблицы, поэтому файл его изменить не может. Это затравка пары «размер экрана при последнем применении якорей», а не лист какого-то экрана.
pub const BASE_WIDTH: i32 = 640;
/// См. [`BASE_WIDTH`].
pub const BASE_HEIGHT: i32 = 480;

/// Почему файл не стал экраном.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterfaceError {
    /// В таблице нет колонок `type`/`region`: вспомогательная таблица (`Tips.txt`, `Flags.txt`, `InventorySlots.txt`, …) или устаревший лист `Lagoon`, не экран.
    NotAScreen { file: String },
    /// В файле один заголовок.
    NoScreenRecord { file: String },
    /// Ячейка `type`, которую `sub_48C370` не узнала бы.
    UnknownType {
        file: String,
        row: usize,
        value: String,
    },
    /// Два виджета экрана с одним именем: `Widget::AddChild` (`sub_4BAB00`) отказывает.
    DuplicateName { file: String, name: String },
    /// Один виджет зарегистрировал якорь дважды: `sub_45CDC0` бросает `CasusImprovisus`.
    DuplicateAnchor { file: String, name: String },
    /// Байты не разбились на записи вовсе: пересылка из [`crate::data::table::split_records`], общего читателя.
    Record { file: String, reason: String },
}

impl fmt::Display for InterfaceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InterfaceError::NotAScreen { file } => {
                write!(
                    formatter,
                    "{file}: no `type`/`region` columns, not a screen table"
                )
            }
            InterfaceError::NoScreenRecord { file } => {
                write!(formatter, "{file}: header only, no screen record")
            }
            InterfaceError::UnknownType { file, row, value } => write!(
                formatter,
                "{file} record {row}: type {value:?} is none of the nine `sub_48C370` knows"
            ),
            InterfaceError::DuplicateName { file, name } => {
                write!(formatter, "{file}: two widgets named {name:?}")
            }
            InterfaceError::DuplicateAnchor { file, name } => {
                write!(formatter, "{file}: widget {name:?} anchored twice")
            }
            // С префиксом файла, как у соседей выше: голая жалоба парсера не скажет вызывающему, читающему 76 интерфейсных таблиц, КАКАЯ из них.
            InterfaceError::Record { file, reason } => write!(formatter, "{file}: {reason}"),
        }
    }
}

impl std::error::Error for InterfaceError {}

/// ≙ `sub_4AB860` + `sub_4B7620` + `sub_4B73D0`: разделённая табами таблица с адресацией по имени колонки. Правила как у [`crate::data::table::Table`] (CP1251, записи кончаются CRLF, одиночный LF в поле в кавычках остаётся в значении, поле в кавычках только если кавычка первый знак),
/// с одним намеренным отличием (док модуля): запись ДЛИННЕЕ заголовка усекается, а не отвергается, потому что так устроены 33 записи данных.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    file: String,
    columns: Vec<String>,
    records: Vec<Vec<String>>,
}

impl Table {
    /// Прочитать целую интерфейсную таблицу. # Errors: только незакрытое поле в кавычках; остальное допускается, как допускает индексный читатель оригинала.
    pub fn parse(file: &str, bytes: &[u8]) -> Result<Table, InterfaceError> {
        let split = split_records(file, bytes).map_err(|error| InterfaceError::Record {
            file: file.to_owned(),
            reason: error.to_string(),
        })?;
        let mut records = split.into_iter();
        let columns = records.next().unwrap_or_default();
        let width = columns.len();
        let records = records
            .filter(|fields| fields.iter().any(|field| !field.trim().is_empty()))
            .map(|mut fields| {
                fields.truncate(width);
                fields.resize(width, String::new());
                fields
            })
            .collect();
        Ok(Table {
            file: file.to_owned(),
            columns,
            records,
        })
    }

    #[must_use]
    pub fn file(&self) -> &str {
        &self.file
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    /// ≙ `sub_4B7620`: индекс первой колонки с этим именем.
    #[must_use]
    pub fn column_index(&self, column: &str) -> Option<usize> {
        self.columns.iter().position(|name| name == column)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.records.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// ≙ `sub_4B73D0`: одна ячейка, обрезанная. Нет такой колонки в таблице — читается пустой, что и значит `if (column_index(...))` в каждом месте вызова оригинала.
    #[must_use]
    pub fn cell(&self, row: usize, column: &str) -> &str {
        self.column_index(column)
            .and_then(|at| self.records.get(row).and_then(|fields| fields.get(at)))
            .map_or("", |field| field.trim())
    }

    /// Описывает ли таблица экран вообще. У вспомогательных (`Tips.txt`, `Flags.txt`, `InventorySlots.txt`, `Cursors.txt`) и устаревших листов `Lagoon` в `datavz` свои схемы и нет пары `type`/`region`.
    #[must_use]
    pub fn is_screen(&self) -> bool {
        self.column_index("type").is_some() && self.column_index("region").is_some()
    }
}

/// `VRegion`: список точек и ограничивающий прямоугольник, который оригинал кэширует рядом (`+4` точки, `+8..+0x14` бокс, `+0x18` число).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Region {
    points: Vec<(i32, i32)>,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Region {
    /// ≙ `sub_4763E0` (`0x4763E0`): прямоугольник хранится как ЧЕТЫРЕ точки по часовой от верхнего левого, а бокс берётся из аргументов, не пересчитывается: перевёрнутый прямоугольник остаётся перевёрнутым, и [`Self::contains`] отвергает всё, как у оригинала.
    #[must_use]
    pub fn rect(left: i32, top: i32, right: i32, bottom: i32) -> Region {
        Region {
            points: vec![(left, top), (right, top), (right, bottom), (left, bottom)],
            left,
            top,
            right,
            bottom,
        }
    }

    /// ≙ `sub_48A8A0` (`0x48A8A0`) + `sub_476360`: произвольный многоугольник, бокс пересчитан по точкам. Пустой список даёт пустой регион, что оригинал считает отказом.
    #[must_use]
    pub fn polygon(points: Vec<(i32, i32)>) -> Region {
        let mut region = Region {
            points,
            ..Region::default()
        };
        region.recompute_bounds();
        region
    }

    /// ≙ `sub_476360` (`0x476360`): min/max по точкам.
    fn recompute_bounds(&mut self) {
        let Some(&(x, y)) = self.points.first() else {
            self.left = 0;
            self.top = 0;
            self.right = 0;
            self.bottom = 0;
            return;
        };
        self.left = x;
        self.right = x;
        self.top = y;
        self.bottom = y;
        for &(px, py) in &self.points[1..] {
            self.left = self.left.min(px);
            self.top = self.top.min(py);
            self.right = self.right.max(px);
            self.bottom = self.bottom.max(py);
        }
    }

    /// ≙ скан точек внутри `sub_48AB90` (`0x48AB90`): пары `x,y` через запятую. Ровно две точки — прямоугольник ([`Self::rect`]), иначе многоугольник.
    #[must_use]
    pub fn parse(text: &str) -> Option<Region> {
        let mut numbers = Vec::new();
        for part in text.split(',') {
            let Ok(value) = part.trim().parse::<i32>() else {
                break; // `sscanf("%d,%d")` stops at the first pair it cannot read
            };
            numbers.push(value);
        }
        let points: Vec<(i32, i32)> = numbers
            .chunks_exact(2)
            .map(|pair| (pair[0], pair[1]))
            .collect();
        match points.len() {
            0 => None,
            2 => Some(Region::rect(
                points[0].0,
                points[0].1,
                points[1].0,
                points[1].1,
            )),
            _ => Some(Region::polygon(points)),
        }
    }

    /// ≙ `sub_4773C0` как зовёт загрузчик: единичная матрица с переносом, сдвигает регион каждого ребёнка в систему координат экрана.
    pub fn translate(&mut self, dx: i32, dy: i32) {
        for point in &mut self.points {
            point.0 += dx;
            point.1 += dy;
        }
        self.recompute_bounds();
    }

    /// ≙ `sub_466190` (`0x466190`): чётно-нечётное пересечение лучом после включающего отбраковки по боксу. Две несущие детали, обе дизассемблированы:
    ///
    /// * проверка пересечения делит **`idiv`**: знаковое целое деление к нулю (`0x466225`: `cdq; idiv edi`), float или деление с округлением вниз сдвинули бы граничные пиксели;
    /// * отбраковка по боксу включающая со всех четырёх сторон (`jg` четырежды), а сам тест многоугольника делает прямоугольник полуоткрытым: левый и верхний края внутри, правый и нижний нет.
    #[must_use]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        if self.points.is_empty() {
            return false;
        }
        if self.left > x || x > self.right || self.top > y || y > self.bottom {
            return false;
        }
        let mut inside = false;
        let count = self.points.len();
        let mut previous = count - 1;
        for current in 0..count {
            let (cx, cy) = self.points[current];
            let (px, py) = self.points[previous];
            if (cy <= y && y < py) || (py <= y && y < cy) {
                let crossing = cx + (y - cy) * (px - cx) / (py - cy);
                if x < crossing {
                    inside = !inside;
                }
            }
            previous = current;
        }
        inside
    }

    /// `true`, когда регион задан большим, чем два угла прямоугольника.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_polygon(&self) -> bool {
        self.points.len() != 4
            || Region::rect(self.left, self.top, self.right, self.bottom) != *self
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn points(&self) -> &[(i32, i32)] {
        &self.points
    }

    /// `(left, top, right, bottom)`: бокс, который `sub_48BBD0` отдаёт виджету `text` как есть.
    #[must_use]
    pub fn bounds(&self) -> (i32, i32, i32, i32) {
        (self.left, self.top, self.right, self.bottom)
    }

    #[must_use]
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    #[must_use]
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// ≙ `sub_48C370` (`0x48C370`): девять имён классов, которые знает движок, в порядке сравнения. Коды важны: `Dialog::OnChildEvent` (`sub_45CE40`) ветвится по `2` и `3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetKind {
    /// Украшение. Создаётся ОТКЛЮЧЁННЫМ, ввода не берёт.
    Widget = 1,
    Button = 2,
    Static = 3,
    Text = 4,
    TextBox = 5,
    Edit = 6,
    Slider = 7,
    MultiEdit = 8,
    /// Узнаётся и затем ПРОПУСКАЕТСЯ загрузчиком (`default: continue`); в данных не встречается; оставлен, чтобы неизвестный тип отличался от этого.
    Dialog = 9,
}

impl WidgetKind {
    #[must_use]
    pub fn parse(value: &str) -> Option<WidgetKind> {
        Some(match value {
            "widget" => WidgetKind::Widget,
            "button" => WidgetKind::Button,
            "static" => WidgetKind::Static,
            "text" => WidgetKind::Text,
            "textbox" => WidgetKind::TextBox,
            "edit" => WidgetKind::Edit,
            "slider" => WidgetKind::Slider,
            "multiedit" => WidgetKind::MultiEdit,
            "dialog" => WidgetKind::Dialog,
            _ => return None,
        })
    }

    /// Имя, которое возвращает `Widget::ClassName` (слот 11).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn name(self) -> &'static str {
        match self {
            WidgetKind::Widget => "widget",
            WidgetKind::Button => "button",
            WidgetKind::Static => "static",
            WidgetKind::Text => "text",
            WidgetKind::TextBox => "textbox",
            WidgetKind::Edit => "edit",
            WidgetKind::Slider => "slider",
            WidgetKind::MultiEdit => "multiedit",
            WidgetKind::Dialog => "dialog",
        }
    }
}

/// ≙ `sub_48AA20` (`0x48AA20`): колонка `link` как код, который регистрирует `Dialog::AddChild`. `None` — код `0` и **никогда не регистрируется**: пустая колонка значит, что виджета нет в карте якорей вовсе (230 из 291 строк данных).
/// `LeftTop` регистрируется и затем ничего не делает: `switch` `sub_45CC10` начинается с кода 2 (`add eax, -2; cmp eax, 3; ja default`); пустая ветка оригинала, не ошибка чтения.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Link {
    #[default]
    None = 0,
    LeftTop = 1,
    LeftBottom = 2,
    RightTop = 3,
    RightBottom = 4,
    Center = 5,
}

impl Link {
    #[must_use]
    pub fn parse(value: &str) -> Link {
        match value {
            "left_top" => Link::LeftTop,
            "left_bottom" => Link::LeftBottom,
            "right_top" => Link::RightTop,
            "right_bottom" => Link::RightBottom,
            "center" => Link::Center,
            _ => Link::None,
        }
    }
}

/// ≙ семиэлементная таблица `0x689280`, которую сканирует `sub_48BBD0`: `text_align` — набор битовых флагов, не одно слово.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Align(pub u8);

impl Align {
    pub const TOP: u8 = 0x00;
    pub const BOTTOM: u8 = 0x01;
    pub const LEFT: u8 = 0x00;
    pub const RIGHT: u8 = 0x02;
    pub const HCENTER: u8 = 0x04;
    pub const VCENTER: u8 = 0x08;
    pub const WIDE: u8 = 0x10;

    /// Таблица в порядке оригинала: парсер берёт ПЕРВОЕ совпадение префикса, порядок — часть формата.
    const TABLE: [(&'static str, u8); 7] = [
        ("top", Align::TOP),
        ("bottom", Align::BOTTOM),
        ("left", Align::LEFT),
        ("right", Align::RIGHT),
        ("hcenter", Align::HCENTER),
        ("vcenter", Align::VCENTER),
        ("wide", Align::WIDE),
    ];

    /// Идти по ячейке, ИЛИ-ая каждый флаг, чьё имя — префикс остатка, пропуская совпадение и один разделитель. Данные пишут и `hcenter|vcenter`, и `top|left`: порядок внутри ячейки смысла не несёт.
    #[must_use]
    pub fn parse(value: &str) -> Align {
        let mut flags = 0u8;
        let mut rest = value.trim();
        while !rest.is_empty() {
            let Some((name, flag)) = Align::TABLE
                .iter()
                .find(|(name, _)| rest.starts_with(name))
                .copied()
            else {
                break;
            };
            flags |= flag;
            rest = &rest[name.len()..];
            if !rest.is_empty() {
                rest = &rest[1..]; // one separator, whatever it is
            }
        }
        Align(flags)
    }

    /// Половина `halign` того, во что `vt[188]` превращает маску: перечисление `0..3`, по которому ветвится [`crate::model::text::layout_paragraph`].
    #[must_use]
    pub fn horizontal(self) -> HAlign {
        if self.0 & Align::WIDE != 0 {
            HAlign::Wide
        } else if self.0 & Align::HCENTER != 0 {
            HAlign::HCenter
        } else if self.0 & Align::RIGHT != 0 {
            HAlign::Right
        } else {
            HAlign::Left
        }
    }

    /// Половина `valign`: `0..2`.
    #[must_use]
    pub fn vertical(self) -> VAlign {
        if self.0 & Align::VCENTER != 0 {
            VAlign::VCenter
        } else if self.0 & Align::BOTTOM != 0 {
            VAlign::Bottom
        } else {
            VAlign::Top
        }
    }
}

/// ≙ `atoi` по `0x48BCB4` внутри `sub_48BBD0`: `text_color` — ДЕСЯТИЧНОЕ целое, значение идёт прямо в diffuse вершины как `0x00RRGGBB` с нулевой альфой. Hex-Rays потерял результат этого `atoi` и показал `vt[160]` с одним аргументом; машинный код по `0x48BCC6` пушит цвет и передаёт два. Отсутствующая или нечитаемая ячейка — `0`, ответ самого `atoi`.
#[must_use]
pub fn parse_color(value: &str) -> u32 {
    let bytes = value.trim().as_bytes();
    let mut index = 0;
    let negative = match bytes.first() {
        Some(b'-') => {
            index = 1;
            true
        }
        Some(b'+') => {
            index = 1;
            false
        }
        _ => false,
    };
    let mut accumulated: i64 = 0;
    while let Some(byte) = bytes.get(index) {
        if !byte.is_ascii_digit() {
            break;
        }
        accumulated = (accumulated * 10 + i64::from(byte - b'0')) & 0xFFFF_FFFF;
        index += 1;
    }
    (if negative { -accumulated } else { accumulated }) as u32
}

/// Какой слот картинки/звука использует состояние кнопки. Порядок КОЛОНОК normal/selected/pushed, а порядок СЛОТОВ normal/pushed/selected: `sub_48AF60` зовёт `sub_4BD660(state, image)` с `selected → 2` и `pushed → 1`.
/// Это три значения, которые оригинал держит в `Button+0x40` и по которым выбирает картинку `Button+0x18`: `{ДИЗ}` `sub_4BD3E0` (`0x4BD3E0`) пишет `0`/`1`/`2` и рядом `+0x44`/`+0x48`/`+0x4C`, три картинки в том же порядке.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonState {
    #[default]
    Normal = 0,
    Pushed = 1,
    Selected = 2,
}

/// ≙ `sub_48AF60` (`0x48AF60`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Button {
    /// Индексируется [`ButtonState`], НЕ порядком колонок.
    pub images: [String; 3],
    /// Тот же индекс.
    pub sounds: [String; 3],
    /// Живое состояние кнопки ≙ `Button+0x40`, которое ведёт `{ДИЗ}` `sub_4BD3E0`: наведение → `Selected`, нажатие → `Pushed`, отпускание → снова `Selected` И действие; уход курсора (`sub_4BD5F0`, `0x4BD5F0`) → `Normal`.
    ///
    /// Порт рисовал ВСЕГДА `images[0]`, и на кнопке `back` окна реплики это значило «ничего»: в `DialogScreen.txt` (`{ДАН}`) у неё заполнена ТОЛЬКО колонка `button_image_pushed`, а надпись `Ok` нарисована в фоне `dialog.tga`; нажатие и было единственной картинкой, которой порт не показывал.
    pub state: ButtonState,
}

impl Button {
    #[must_use]
    pub fn image(&self, state: ButtonState) -> &str {
        &self.images[state as usize]
    }

    #[must_use]
    pub fn sound(&self, state: ButtonState) -> &str {
        &self.sounds[state as usize]
    }
}

/// ≙ `sub_48BA10` (`0x48BA10`): `static_states` картинок `static_image0..N-1`, выбрано состояние 0.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Static {
    /// Число из колонки как задано, чтобы строка, обещающая больше картинок, чем даёт, оставалась видна.
    pub states: u32,
    pub images: Vec<String>,
    pub sound: Option<String>,
    /// `sub_4BC060(0)`: конструктор выбирает состояние 0.
    pub state: usize,
}

/// ≙ `sub_48BBD0` (`0x48BBD0`) и форма, общая у других виджетов с текстом.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextStyle {
    /// `<name>` файла `.mlf`; в корпусе семь различных имён.
    pub font: String,
    /// `0x00RRGGBB`, [`parse_color`].
    pub color: u32,
    /// Литеральный текст, уже раскодированный из CP1251.
    pub text: String,
    pub align: Align,
}

/// Прокрутка `textbox`. `sub_48BE00` не дизассемблирован: поля взяты из ИМЁН КОЛОНОК в `.rdata` и данных, как помечено.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Scroll {
    pub up_image: String,
    pub down_image: String,
    pub width: i32,
    pub height: i32,
}

/// `textbox` (`sub_48BE00`, не дизассемблирован: поля из колонок).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextBox {
    pub style: TextStyle,
    /// `textbox_mode`: последние две строки таблицы `0x689280` — этот словарь, а не выравнивание: `normal = 0`, `console = 1`.
    pub console_mode: bool,
    pub scroll: Option<Scroll>,
    /// ≙ `TextBox+156` (`{ДИЗ}` `sub_487A90`): сдвиг текста по вертикали, пикселей, `<= 0`; меняют стрелки, колесо и клавиши ([`crate::logic::text_scroll`]). Новый текст начинается сверху.
    pub scroll_offset: i32,
    /// Сколько знаков уже НАБРАНО и где курсор: то, что `mode=console` держит в своей стратегии (`TextBox::ConsoleStrategy+0x8` и виджет `caret`), а не в тексте. `None` — обычный текстбокс: рисуется вся строка, курсора нет.
    pub reveal: Option<ConsoleReveal>,
}

/// Живое состояние `TextBox::ConsoleStrategy`: сколько знаков уже показано и виден ли сейчас курсор.
///
/// Строка при этом ЦЕЛАЯ. `{ДИЗ}` `sub_4BE3E0` (`0x4BE487`..`0x4BE4EC`) получает раскладку ВСЕГО текста и диапазон `[from, to)` по счётчику знаков: знак с номером меньше `from` не рисуется, но пером по нему проходят (`0x4BE4C5`: `add edi, left+ink+right`).
/// Положение каждой буквы в оригинале НЕ ЗАВИСИТ от того, сколько набрано; резать строку ДО раскладки значило, что при выравнивании `wide` буквы едут влево по мере набора.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ConsoleReveal {
    /// ≙ `ConsoleStrategy+0x8`: счётчик НАРИСОВАННЫХ знаков, включая пробелы между словами (`0x4BE58B`: `inc esi` стоит и в ветке пробела).
    pub revealed: usize,
    /// ≙ виден ли виджет `caret` сейчас (`Caret` слот 17, `0x4885F0`).
    pub caret: bool,
}

/// `edit` / `multiedit` (`sub_48B0E0` / `sub_48B340`, не дизассемблированы: поля из колонок).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Edit {
    pub style: TextStyle,
    /// `edit_length`; у `multiedit` нет.
    pub max_length: i32,
    /// `edit_caret` / `multiedit_caret`: картинка, не знак.
    pub caret_image: String,
    pub insert_mode: bool,
}

/// `slider` (`sub_48B910`, не дизассемблирован: единственная колонка `slide_step`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Slider {
    pub step: Option<f32>,
}

/// Нагрузка по классам, которую заполнил один из восьми конструкторов.
#[derive(Debug, Clone, PartialEq)]
pub enum Body {
    Container,
    Button(Button),
    Static(Static),
    Text(TextStyle),
    TextBox(TextBox),
    Edit(Edit),
    Slider(Slider),
    MultiEdit(Edit),
}

/// Один виджет: 64-байтный объект `sub_48C1E0` без рантайм-указателей (фокус, менеджер звука, обрезка), которые значат что-то лишь на экране.
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    pub name: String,
    pub kind: WidgetKind,
    /// Уже сдвинут в систему координат экрана (минус [`Screen::origin`]).
    pub region: Region,
    /// Записан, не применён (док модуля).
    pub link: Link,
    /// Колонка `tip`: КЛЮЧ строкового ресурса, пока не пройдёт [`Screen::resolve_tips`].
    pub tip: Option<String>,
    /// Колонка `image`.
    pub image: Option<String>,
    pub visible: bool,
    /// Строки `widget` рождаются отключёнными (`0x48C27B`), остальные включены.
    pub enabled: bool,
    pub body: Body,
    /// Детей фабрика не создаёт: загрузчик добавляет каждую строку прямо в экран. Код вкладывает виджеты (`Edit::Caret`, `NavigationSheet::Flag`), так что дерево есть.
    pub children: Vec<Widget>,
}

impl Widget {
    /// ≙ слот 4 `sub_4BA780`: прямой ребёнок по имени.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn child(&self, name: &str) -> Option<&Widget> {
        self.children.iter().find(|child| child.name == name)
    }

    /// ≙ слот 8 `sub_4BAA50`: самый верхний виджет под точкой: дети обходятся с ХВОСТА (хвост рисуется последним и лежит сверху) с рекурсией; точка в координатах родителя.
    #[must_use]
    pub fn hit_test(&self, x: i32, y: i32) -> Option<&Widget> {
        if !self.region.contains(x, y) {
            return None;
        }
        let (left, top, _, _) = self.region.bounds();
        for child in self.children.iter().rev() {
            if child.visible && child.region.contains(x - left, y - top) {
                return Some(child.hit_test(x - left, y - top).unwrap_or(child));
            }
        }
        Some(self)
    }
}

/// ≙ `Dialog`, как его оставляет загрузчик: лист из записи 1, виджеты из записей 2.. и регистрации якорей.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    /// Основа имени файла: `MainMenu`, `GameScreen`, …
    pub name: String,
    /// `region` записи 1 в ЕЁ СОБСТВЕННЫХ координатах; у каждого экрана свой: `0,0,640,480` у HUD, `0,0,800,600` у меню и инвентаря, `0,0,108,56` у монитора персонажа, `55,78,417,366` у страниц настроек, у трёх листов журнала МНОГОУГОЛЬНИК. Единого «разрешения интерфейса» нет.
    pub sheet: Region,
    /// `image` записи 1: фон.
    pub image: Option<String>,
    pub widgets: Vec<Widget>,
    /// `{имя виджета, код}` в порядке регистрации: `std::map` по `Dialog+0x40`; только коды, кроме [`Link::None`].
    pub anchors: Vec<(String, Link)>,
    /// Размер экрана, к которому якоря применялись в последний раз; затравка [`BASE_WIDTH`]/[`BASE_HEIGHT`] конструктором `Dialog`. Модуль его не меняет: применяющий живёт в проходе отрисовки.
    pub applied_size: (i32, i32),
}

impl Screen {
    /// ≙ `WidgetFactory::Load` (`sub_48B4D0`). # Errors: [`InterfaceError::NotAScreen`] для вспомогательных таблиц того же каталога, [`InterfaceError::UnknownType`] для неизвестного движку `type` и две ошибки уникальности `Widget::AddChild`/`Dialog::AddChild`.
    pub fn parse(file: &str, bytes: &[u8]) -> Result<Screen, InterfaceError> {
        let table = Table::parse(file, bytes)?;
        Screen::from_table(&table)
    }

    /// То же над уже прочитанной таблицей. # Errors: см. [`Self::parse`].
    pub fn from_table(table: &Table) -> Result<Screen, InterfaceError> {
        let file = table.file().to_owned();
        if !table.is_screen() {
            return Err(InterfaceError::NotAScreen { file });
        }
        if table.is_empty() {
            return Err(InterfaceError::NoScreenRecord { file });
        }
        let name = file
            .rsplit('/')
            .next()
            .unwrap_or(&file)
            .strip_suffix(".txt")
            .unwrap_or(&file)
            .to_owned();

        // Запись 1 — экран; её верхний левый угол — начало, от которого измеряется каждый ребёнок.
        let sheet = Region::parse(table.cell(0, "region")).unwrap_or_default();
        let (origin_x, origin_y, _, _) = sheet.bounds();
        let mut screen = Screen {
            name,
            sheet,
            image: non_empty(table.cell(0, "image")),
            widgets: Vec::new(),
            anchors: Vec::new(),
            applied_size: (BASE_WIDTH, BASE_HEIGHT),
        };

        for row in 1..table.len() {
            let raw = table.cell(row, "type");
            let Some(kind) = WidgetKind::parse(raw) else {
                return Err(InterfaceError::UnknownType {
                    file,
                    row,
                    value: raw.to_owned(),
                });
            };
            if kind == WidgetKind::Dialog {
                continue; // `default: continue` -- the row is dropped without a word
            }
            let mut region = Region::parse(table.cell(row, "region")).unwrap_or_default();
            region.translate(-origin_x, -origin_y);
            let link = Link::parse(table.cell(row, "link"));
            let widget = Widget {
                name: table.cell(row, "name").to_owned(),
                kind,
                region,
                link,
                tip: non_empty(table.cell(row, "tip")),
                image: non_empty(table.cell(row, "image")),
                visible: true,
                enabled: kind != WidgetKind::Widget,
                body: body_of(table, row, kind),
                children: Vec::new(),
            };
            screen.add_child(widget, link)?;
        }
        Ok(screen)
    }

    /// ≙ `Dialog::AddChild` слот 39 (`sub_45CDC0`), обёртка `Widget::AddChild` (`sub_4BAB00`). Якорь — параметр, не колонка: конструкторы экранов регистрируют его и из кода (`sub_45CDC0(this, ctrl, 5)` в `sub_475660`); нулевой код не регистрируется вовсе.
    /// # Errors: повторное имя виджета (проверяет `sub_4BAB00`) или повторная регистрация якоря (`sub_45CDC0` бросает `CasusImprovisus`).
    pub fn add_child(&mut self, widget: Widget, link: Link) -> Result<(), InterfaceError> {
        if self.widgets.iter().any(|other| other.name == widget.name) {
            return Err(InterfaceError::DuplicateName {
                file: self.name.clone(),
                name: widget.name,
            });
        }
        if link != Link::None {
            if self.anchors.iter().any(|(name, _)| *name == widget.name) {
                return Err(InterfaceError::DuplicateAnchor {
                    file: self.name.clone(),
                    name: widget.name,
                });
            }
            self.anchors.push((widget.name.clone(), link));
        }
        self.widgets.push(widget);
        Ok(())
    }

    /// Верхний левый угол экрана: `[12]/[16]` фабрики, вычтенные из каждого региона ребёнка при загрузке и возвращаемые `Widget::RecalcAbsolute` (слот 38) при отрисовке.
    #[must_use]
    pub fn origin(&self) -> (i32, i32) {
        let (left, top, _, _) = self.sheet.bounds();
        (left, top)
    }

    /// ≙ слот 4 `sub_4BA780` на экране.
    #[must_use]
    pub fn widget(&self, name: &str) -> Option<&Widget> {
        self.widgets.iter().find(|widget| widget.name == name)
    }

    #[must_use]
    pub fn widget_mut(&mut self, name: &str) -> Option<&mut Widget> {
        self.widgets.iter_mut().find(|widget| widget.name == name)
    }

    /// ≙ слот 8 `sub_4BAA50` на экране: самый верхний виджет под АБСОЛЮТНОЙ точкой экрана; дети проверяются в обратном порядке, а начало экрана вычитается сперва, потому что их регионы сдвинуты им при загрузке.
    #[must_use]
    pub fn hit_test(&self, x: i32, y: i32) -> Option<&Widget> {
        if !self.sheet.contains(x, y) {
            return None;
        }
        let (origin_x, origin_y) = self.origin();
        let (local_x, local_y) = (x - origin_x, y - origin_y);
        self.widgets
            .iter()
            .rev()
            .find(|widget| widget.visible && widget.region.contains(local_x, local_y))
            .map(|widget| widget.hit_test(local_x, local_y).unwrap_or(widget))
    }

    /// ≙ `sub_48C2B0` (`0x48C2B0`): заменить каждый КЛЮЧ `tip` строкой из `str_res.txt`. `sub_5230E0` отвечает на неизвестный ключ `byte_6820FC`, нулевым байтом, **пустой строкой**; это не выбор порта, и оно несущее: 28 из 71 различных подсказок данных
    /// литеральный русский текст, не ключи (все в `MapEpisode1..4.txt`), так что оригинал на них не показывает ничего. Воспроизведено; кто хочет видеть ключ, читает [`Widget::tip`] до вызова.
    pub fn resolve_tips(&mut self, strings: &StringTable) {
        for widget in &mut self.widgets {
            if let Some(key) = widget.tip.take() {
                widget.tip = Some(strings.get(&key).to_owned());
            }
        }
    }
}

fn non_empty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

/// Восемь конструкторов в той мере, в какой их несут колонки.
fn body_of(table: &Table, row: usize, kind: WidgetKind) -> Body {
    let style = |prefix: &str| TextStyle {
        font: table.cell(row, &format!("{prefix}_font")).to_owned(),
        color: parse_color(table.cell(row, &format!("{prefix}_color"))),
        text: table.cell(row, &format!("{prefix}_text")).to_owned(),
        align: Align::parse(table.cell(row, &format!("{prefix}_align"))),
    };
    match kind {
        WidgetKind::Widget | WidgetKind::Dialog => Body::Container,
        WidgetKind::Button => {
            // Порядок колонок normal/selected/pushed, слотов normal/pushed/selected.
            let column = |suffix: &str| table.cell(row, suffix).to_owned();
            Body::Button(Button {
                images: [
                    column("button_image_normal"),
                    column("button_image_pushed"),
                    column("button_image_selected"),
                ],
                sounds: [
                    column("button_sound_normal"),
                    column("button_sound_pushed"),
                    column("button_sound_selected"),
                ],
                // `sub_48AF60` оставляет свежую кнопку в `Normal`.
                state: ButtonState::Normal,
            })
        }
        WidgetKind::Static => {
            let states = table.cell(row, "static_states").parse::<u32>().unwrap_or(0);
            Body::Static(Static {
                states,
                images: (0..states)
                    .map(|index| table.cell(row, &format!("static_image{index}")).to_owned())
                    .collect(),
                sound: non_empty(table.cell(row, "static_sound_click")),
                state: 0,
            })
        }
        WidgetKind::Text => Body::Text(style("text")),
        WidgetKind::TextBox => {
            let scroll = (table.cell(row, "textbox_scrollrequire") == "1").then(|| Scroll {
                up_image: table.cell(row, "textbox_scrollupimage").to_owned(),
                down_image: table.cell(row, "textbox_scrolldownimage").to_owned(),
                width: table.cell(row, "textbox_scrollwidth").parse().unwrap_or(0),
                height: table.cell(row, "textbox_scrollheight").parse().unwrap_or(0),
            });
            Body::TextBox(TextBox {
                style: style("textbox"),
                console_mode: table.cell(row, "textbox_mode") == "console",
                scroll,
                scroll_offset: 0,
                // Живое состояние набора приходит от того, кто показывает текст, а не из таблицы.
                reveal: None,
            })
        }
        WidgetKind::Edit => Body::Edit(Edit {
            style: style("edit"),
            max_length: table.cell(row, "edit_length").parse().unwrap_or(0),
            caret_image: table.cell(row, "edit_caret").to_owned(),
            insert_mode: table.cell(row, "edit_insertmode") == "1",
        }),
        WidgetKind::MultiEdit => Body::MultiEdit(Edit {
            style: style("multiedit"),
            max_length: 0,
            caret_image: table.cell(row, "multiedit_caret").to_owned(),
            insert_mode: false,
        }),
        WidgetKind::Slider => Body::Slider(Slider {
            step: table.cell(row, "slide_step").parse().ok(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: &str = "name\ttype\tregion\tlink\timage\ttip\t\
button_image_normal\tbutton_image_selected\tbutton_image_pushed\t\
static_states\tstatic_image0\tstatic_image1\ttext_font\ttext_color\ttext_text\ttext_align\r\n\
\t\t55,78,417,366\t\tback.tga\t\t\t\t\t\t\t\t\t\t\t\r\n\
ok\tbutton\t60,90,100,110\tleft_bottom\t\tgs_tip_end_turn\tn.tga\ts.tga\tp.tga\t\t\t\t\t\t\t\r\n\
frame\twidget\t55,78,417,366\t\tf.tga\t\t\t\t\t\t\t\t\t\t\t\r\n\
lamp\tstatic\t70,80,90,100\t\t\t\t\t\t\t2\ta.tga\tb.tga\t\t\t\t\r\n\
label\ttext\t60,90,200,120\t\t\t\t\t\t\t\t\t\tmsg_s\t16666600\tHi\thcenter|vcenter\r\n";

    fn sheet() -> Screen {
        Screen::parse("Options.txt", SHEET.as_bytes()).expect("parse")
    }

    #[test]
    fn record_one_is_the_screen_and_every_child_is_shifted_by_its_corner() {
        let screen = sheet();
        assert_eq!(screen.name, "Options");
        assert_eq!(screen.sheet.bounds(), (55, 78, 417, 366));
        assert_eq!(screen.origin(), (55, 78));
        assert_eq!(screen.image.as_deref(), Some("back.tga"));
        assert_eq!(screen.widgets.len(), 4);
        // 60,90 авторские минус начало 55,78 = 5,12 в пространстве экрана.
        assert_eq!(
            screen.widget("ok").expect("ok").region.bounds(),
            (5, 12, 45, 32)
        );
    }

    #[test]
    fn the_anchor_is_recorded_and_nothing_moves() {
        let screen = sheet();
        assert_eq!(screen.anchors, vec![("ok".to_owned(), Link::LeftBottom)]);
        assert_eq!(screen.applied_size, (BASE_WIDTH, BASE_HEIGHT));
        // Три строки без `link` в карте якорей вовсе нет.
        assert_eq!(screen.widget("frame").expect("frame").link, Link::None);
    }

    #[test]
    fn a_widget_row_is_born_disabled_and_everything_else_is_not() {
        let screen = sheet();
        assert!(!screen.widget("frame").expect("frame").enabled);
        assert!(screen.widget("ok").expect("ok").enabled);
        assert!(screen.widget("lamp").expect("lamp").enabled);
    }

    #[test]
    fn button_art_is_stored_by_slot_and_not_by_column() {
        let screen = sheet();
        let Body::Button(button) = &screen.widget("ok").expect("ok").body else {
            panic!("expected a button");
        };
        assert_eq!(button.image(ButtonState::Normal), "n.tga");
        assert_eq!(button.image(ButtonState::Selected), "s.tga");
        assert_eq!(button.image(ButtonState::Pushed), "p.tga");
        // ...и сам массив в порядке слотов: pushed ПЕРЕД selected.
        assert_eq!(button.images, ["n.tga", "p.tga", "s.tga"]);
    }

    #[test]
    fn static_states_is_a_count_of_pictures() {
        let screen = sheet();
        let Body::Static(art) = &screen.widget("lamp").expect("lamp").body else {
            panic!("expected a static");
        };
        assert_eq!(art.states, 2);
        assert_eq!(art.images, ["a.tga", "b.tga"]);
        assert_eq!(art.state, 0);
    }

    #[test]
    fn text_carries_a_decimal_colour_and_a_flag_mask() {
        let screen = sheet();
        let Body::Text(style) = &screen.widget("label").expect("label").body else {
            panic!("expected a text");
        };
        assert_eq!(style.font, "msg_s");
        assert_eq!(style.color, 0x00FE_4FE8);
        assert_eq!(style.align, Align(Align::HCENTER | Align::VCENTER));
        assert_eq!(style.align.horizontal(), HAlign::HCenter);
        assert_eq!(style.align.vertical(), VAlign::VCenter);
    }

    #[test]
    fn alignment_order_inside_the_cell_carries_no_meaning() {
        assert_eq!(Align::parse("top|left"), Align::parse("left|top"));
        assert_eq!(Align::parse("wide|top").horizontal(), HAlign::Wide);
        assert_eq!(Align::parse("right|bottom").vertical(), VAlign::Bottom);
        // Пустая ячейка — top|left, оба нуль.
        assert_eq!(Align::parse(""), Align(0));
        assert_eq!(Align::parse("").horizontal(), HAlign::Left);
    }

    #[test]
    fn a_two_point_region_is_a_four_point_rectangle_and_the_edges_are_half_open() {
        let region = Region::parse("0,0,10,10").expect("region");
        assert_eq!(region.points().len(), 4);
        assert!(!region.is_polygon());
        assert!(region.contains(0, 0), "the top-left corner is inside");
        assert!(region.contains(9, 9));
        assert!(!region.contains(10, 5), "the right edge is outside");
        assert!(!region.contains(5, 10), "the bottom edge is outside");
        assert!(!region.contains(-1, 5));
    }

    #[test]
    fn a_polygon_region_is_not_its_bounding_box() {
        // GameScreen/metal, поставляемая семивершинная рамка HUD.
        let region =
            Region::parse("0,13,48,317,92,317,153,351,355,351,355,480,0,480").expect("region");
        assert!(region.is_polygon());
        assert_eq!(region.points().len(), 7);
        assert_eq!(region.bounds(), (0, 13, 355, 480));
        // Внутри бокса, вне формы: верхний правый угол ограничивающего бокса.
        assert!(!region.contains(354, 14));
        // ...а точка в широкой нижней плите внутри.
        assert!(region.contains(200, 400));
    }

    #[test]
    fn an_inverted_rectangle_keeps_its_inverted_box_and_matches_nothing() {
        // `sub_4763E0` берёт бокс из аргументов, а не пересчитывает.
        let region = Region::rect(10, 10, 0, 0);
        assert_eq!(region.bounds(), (10, 10, 0, 0));
        assert!(!region.contains(5, 5));
    }

    #[test]
    fn hit_testing_returns_the_top_most_widget() {
        let screen = sheet();
        // `label` авторски последним и перекрывает `ok`; хвост рисуется сверху и побеждает.
        assert_eq!(
            screen.hit_test(70, 100).map(|widget| widget.name.as_str()),
            Some("label")
        );
        // `frame` покрывает весь лист и единственный под этой точкой.
        assert_eq!(
            screen.hit_test(400, 360).map(|widget| widget.name.as_str()),
            Some("frame")
        );
        // Вне листа вовсе: экран не отвечает.
        assert_eq!(screen.hit_test(10, 10), None);
        // Правый/нижний край листа вне его, как у любого региона.
        assert_eq!(screen.hit_test(417, 200), None);
    }

    #[test]
    fn an_unknown_type_is_an_error_and_dialog_is_a_silent_skip() {
        let table = "name\ttype\tregion\r\n\t\t0,0,10,10\r\nx\tfrobnicator\t1,1,2,2\r\n";
        let error = Screen::parse("Bad.txt", table.as_bytes()).expect_err("must refuse");
        assert!(
            matches!(error, InterfaceError::UnknownType { ref value, .. } if value == "frobnicator"),
            "{error}"
        );

        let table =
            "name\ttype\tregion\r\n\t\t0,0,10,10\r\nx\tdialog\t1,1,2,2\r\ny\ttext\t1,1,2,2\r\n";
        let screen = Screen::parse("Ok.txt", table.as_bytes()).expect("parse");
        assert_eq!(screen.widgets.len(), 1);
        assert_eq!(screen.widgets[0].name, "y");
    }

    #[test]
    fn an_auxiliary_table_is_refused_by_name() {
        let error = Screen::parse("Tips.txt", "a tip line\r\nanother\r\n".as_bytes())
            .expect_err("must refuse");
        assert!(
            matches!(error, InterfaceError::NotAScreen { .. }),
            "{error}"
        );
    }

    #[test]
    fn a_record_longer_than_its_header_is_truncated_not_rejected() {
        // MapEpisode2.txt поставляет такую: 27 полей под заголовком из 14 колонок.
        let table = "name\ttype\tregion\r\n\t\t0,0,10,10\r\nx\ttext\t1,1,2,2\tstray\tstray\r\n";
        let screen = Screen::parse("Wide.txt", table.as_bytes()).expect("parse");
        assert_eq!(screen.widgets.len(), 1);
        assert_eq!(screen.widgets[0].region.bounds(), (1, 1, 2, 2));
    }

    #[test]
    fn a_repeated_name_is_refused_the_way_add_child_refuses_it() {
        let table =
            "name\ttype\tregion\r\n\t\t0,0,10,10\r\nx\ttext\t1,1,2,2\r\nx\ttext\t3,3,4,4\r\n";
        let error = Screen::parse("Dup.txt", table.as_bytes()).expect_err("must refuse");
        assert!(
            matches!(error, InterfaceError::DuplicateName { .. }),
            "{error}"
        );
    }

    #[test]
    fn an_unknown_tip_key_resolves_to_nothing_at_all() {
        let strings = StringTable::parse(
            "str_res.txt",
            b"sys_name\tcontents\r\ngs_tip_end_turn\tEnd the turn\r\n",
        )
        .expect("str_res");
        let mut screen = sheet();
        assert_eq!(
            screen.widget("ok").expect("ok").tip.as_deref(),
            Some("gs_tip_end_turn")
        );
        screen.resolve_tips(&strings);
        assert_eq!(
            screen.widget("ok").expect("ok").tip.as_deref(),
            Some("End the turn")
        );

        // Литерал, не ключ (MapEpisode1..4 несут 28 таких), показывается как ничто.
        let table = "name\ttype\tregion\ttip\r\n\t\t0,0,10,10\t\r\nlift\tstatic\t1,1,2,2\tЛифт\r\n";
        let mut screen = Screen::parse("Map.txt", table.as_bytes()).expect("parse");
        screen.resolve_tips(&strings);
        assert_eq!(
            screen.widget("lift").expect("lift").tip.as_deref(),
            Some("")
        );
    }

    #[test]
    fn the_link_column_covers_all_five_codes_and_nothing_else() {
        assert_eq!(Link::parse("left_top"), Link::LeftTop);
        assert_eq!(Link::parse("left_bottom"), Link::LeftBottom);
        assert_eq!(Link::parse("right_top"), Link::RightTop);
        assert_eq!(Link::parse("right_bottom"), Link::RightBottom);
        assert_eq!(Link::parse("center"), Link::Center);
        assert_eq!(Link::parse(""), Link::None);
        assert_eq!(Link::parse("middle"), Link::None);
    }

    #[test]
    fn colours_are_decimal_and_land_as_rrggbb() {
        assert_eq!(parse_color("16666600"), 0x00FE_4FE8);
        assert_eq!(parse_color("65280"), 0x0000_FF00);
        assert_eq!(parse_color("16777215"), 0x00FF_FFFF);
        // Семантика `atoi`: пустая или нечитаемая ячейка — ноль, не цвет по умолчанию.
        assert_eq!(parse_color(""), 0);
        assert_eq!(parse_color("12abc"), 12);
    }

    #[test]
    fn every_one_of_the_nine_type_names_maps_to_its_own_code() {
        for (name, kind) in [
            ("widget", WidgetKind::Widget),
            ("button", WidgetKind::Button),
            ("static", WidgetKind::Static),
            ("text", WidgetKind::Text),
            ("textbox", WidgetKind::TextBox),
            ("edit", WidgetKind::Edit),
            ("slider", WidgetKind::Slider),
            ("multiedit", WidgetKind::MultiEdit),
            ("dialog", WidgetKind::Dialog),
        ] {
            assert_eq!(WidgetKind::parse(name), Some(kind));
            assert_eq!(kind.name(), name);
        }
        assert_eq!(WidgetKind::parse("Button"), None);
    }
}
