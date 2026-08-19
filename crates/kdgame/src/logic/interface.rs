//! The declarative widget engine: `Scripts/interface/<Screen>.txt` → a screen and its widgets.
//!
//! This is the LOGICAL half — parsing, geometry, hit testing, anchors. Nothing here draws; the
//! renderer walks what this builds.
//!
//! # The original
//!
//! `WidgetFactory` (ctor `sub_48A6E0`, singleton `dword_70D8B4`) holds the prefix
//! `"scripts/interface/"` and the suffix `".txt"`; `WidgetFactory::Load` (`sub_48B4D0`) reads the
//! table, and:
//!
//! * **record 0 is the header**, naming the columns — the header width differs from file to file
//!   (21 distinct widths across the corpus), so every field is looked up by NAME;
//! * **record 1 is the screen itself**: its `region` becomes the `Dialog`'s own region, its `image`
//!   the backdrop, and its top-left corner becomes the factory's origin — *every later widget's
//!   region is shifted by minus that origin* (`sub_48AB90`'s trailing
//!   `sub_4773C0(region, 1,0,-originX, 0,1,-originY)`);
//! * **records 2..** are widgets: `sub_48C370` maps the `type` column onto nine classes and eight
//!   constructors. The ninth, `dialog`, is silently skipped (`default: continue`) and never occurs
//!   in shipped data.
//!
//! # Four things the shipped data proves and a first reading would not
//!
//! * **`region` is a LIST OF POINTS, not a rectangle.** Two points make a rectangle, N points make
//!   a polygon. 14 shipped regions are polygons of up to 20 vertices, and for three screens the
//!   SCREEN ITSELF is a polygon. Hit testing is a real even-odd ray crossing ([`Region::contains`]).
//! * **`static_states` is a COUNT of pictures, not a bit mask** — `sub_48BA10` does
//!   `n = atoi(static_states)` and then reads `static_image0 .. static_image<n-1>`.
//! * **`tip` is a string-resource KEY**, resolved through `sub_5230E0` at load time
//!   ([`Screen::resolve_tips`]). 28 of the 71 distinct shipped tips are literal Russian text and
//!   are NOT keys — see [`Screen::resolve_tips`] for what the original does with those.
//! * **Type `widget` is created DISABLED** (`vt[25](0)`, disassembled at `0x48C27B`): it is
//!   decoration and must not receive input.
//!
//! # The anchor (`link`) is stored here and applied elsewhere
//!
//! `sub_48AA20` turns the `link` column into a code `0..5`, and the value is NOT a constructor
//! argument — it stays on the caller's stack and is picked up by `Dialog::AddChild(Widget*, link)`
//! (slot 39, `sub_45CDC0`), which registers `{widget, code}` in the screen's map. Slot 40
//! (`sub_45CC10`) later applies it as a delta against the last screen size it saw. This module
//! records the registration ([`Screen::add_child`], [`Screen::anchors`]) and deliberately does NOT
//! move anything: applying it belongs with the draw pass, which is the only place that knows the
//! real video mode. See the report in `docs/audit/m8/recon-widget-engine.md` §B.
//!
//! # Why the table is read here and not by [`crate::logic::table::Table`]
//!
//! It is the same on-disk format, and the splitting is literally shared —
//! [`crate::logic::table::split_records`] does it. What is NOT shared is what happens next:
//! `Table::parse` rejects a record with more fields than the header names columns, by design,
//! because no record in `Scripts/Logic/` ever has one. **33 records in the interface corpus do**
//! (`MapEpisode2.txt`'s `background` row carries 27 fields under a 14-column header; the rest are
//! in `datavz`). The original addresses fields by column index and never looks at the extras, so
//! [`Table`] truncates instead of refusing.

use super::str_res::StringTable;
use super::table::split_records;
use crate::model::text::{HAlign, VAlign};
use std::fmt;

/// The interface's authored resolution, hard-coded in `Dialog::Dialog` (`sub_45C8F0` at
/// `0x45C9AD`: `mov [esi+0x4C], 0x280` / `mov [esi+0x50], 0x1E0`) AFTER the table is loaded — so
/// no file can change it. It is the seed of the "screen size when the anchors were last applied"
/// pair, not the sheet of any particular screen.
pub const BASE_WIDTH: i32 = 640;
/// See [`BASE_WIDTH`].
pub const BASE_HEIGHT: i32 = 480;

// ---------------------------------------------------------------------------------------------
// errors
// ---------------------------------------------------------------------------------------------

/// Why a file did not become a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InterfaceError {
    /// The table has no `type`/`region` columns — an auxiliary table (`Tips.txt`, `Flags.txt`,
    /// `InventorySlots.txt`, …) or a legacy `Lagoon` sheet, not a screen.
    NotAScreen { file: String },
    /// The file holds nothing but a header.
    NoScreenRecord { file: String },
    /// A `type` cell `sub_48C370` would not recognise.
    UnknownType {
        file: String,
        row: usize,
        value: String,
    },
    /// Two widgets on one screen share a name — `Widget::AddChild` (`sub_4BAB00`) refuses this.
    DuplicateName { file: String, name: String },
    /// The same widget registered an anchor twice — `sub_45CDC0` throws `CasusImprovisus`.
    DuplicateAnchor { file: String, name: String },
    /// The bytes did not split into records at all — forwarded from
    /// [`crate::logic::table::split_records`], which is the shared reader.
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
            // Prefixed with the file like every sibling above: a bare parser complaint gives a
            // caller reading 76 interface tables no way to tell WHICH one it came from.
            InterfaceError::Record { file, reason } => write!(formatter, "{file}: {reason}"),
        }
    }
}

impl std::error::Error for InterfaceError {}

// ---------------------------------------------------------------------------------------------
// the table
// ---------------------------------------------------------------------------------------------

/// ≙ `sub_4AB860` + `sub_4B7620` + `sub_4B73D0`: a tab-separated table addressed by column name.
///
/// Same rules as [`crate::logic::table::Table`] — CP1251, records end at CRLF (a bare LF inside a
/// quoted field stays in the value), a field is quoted only when the quote is its first character —
/// with one deliberate difference, documented in the module header: a record LONGER than the
/// header is truncated rather than rejected, because 33 shipped interface records are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    file: String,
    columns: Vec<String>,
    records: Vec<Vec<String>>,
}

impl Table {
    /// Read a whole interface table.
    ///
    /// # Errors
    /// Only an unterminated quoted field; everything else is tolerated the way the original's
    /// index-addressed reader tolerates it.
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
    pub fn columns(&self) -> &[String] {
        &self.columns
    }

    /// ≙ `sub_4B7620`: index of the first column with this name.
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

    /// ≙ `sub_4B73D0`: one cell, trimmed. A column this table does not have reads as empty, which
    /// is what the original's `if (column_index(...))` guard amounts to at every call site.
    #[must_use]
    pub fn cell(&self, row: usize, column: &str) -> &str {
        self.column_index(column)
            .and_then(|at| self.records.get(row).and_then(|fields| fields.get(at)))
            .map_or("", |field| field.trim())
    }

    /// Does this table describe a screen at all? Auxiliary tables (`Tips.txt`, `Flags.txt`,
    /// `InventorySlots.txt`, `Cursors.txt`) and the legacy `Lagoon` sheets in `datavz` have their
    /// own schemas and no `type`/`region` pair.
    #[must_use]
    pub fn is_screen(&self) -> bool {
        self.column_index("type").is_some() && self.column_index("region").is_some()
    }
}

// ---------------------------------------------------------------------------------------------
// geometry
// ---------------------------------------------------------------------------------------------

/// A `VRegion`: the point list plus the bounding box the original caches beside it (`+4` points,
/// `+8..+0x14` box, `+0x18` count).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Region {
    points: Vec<(i32, i32)>,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Region {
    /// ≙ `sub_4763E0` (`0x4763E0`): a rectangle is stored as FOUR points, clockwise from the
    /// top-left, and the box is taken from the arguments rather than recomputed — so an inverted
    /// rectangle stays inverted and [`Self::contains`] rejects everything, exactly as the original
    /// does.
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

    /// ≙ `sub_48A8A0` (`0x48A8A0`) + `sub_476360`: an arbitrary polygon, box recomputed from the
    /// points. An empty list gives an empty region, which the original reports as failure.
    #[must_use]
    pub fn polygon(points: Vec<(i32, i32)>) -> Region {
        let mut region = Region {
            points,
            ..Region::default()
        };
        region.recompute_bounds();
        region
    }

    /// ≙ `sub_476360` (`0x476360`): min/max over the points.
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

    /// ≙ the point scan inside `sub_48AB90` (`0x48AB90`): `x,y` pairs separated by commas. Exactly
    /// two points mean a rectangle ([`Self::rect`]); anything else is a polygon.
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

    /// ≙ `sub_4773C0` as the loader calls it — the identity matrix with a translation, used to move
    /// every child region into the screen's coordinate system.
    pub fn translate(&mut self, dx: i32, dy: i32) {
        for point in &mut self.points {
            point.0 += dx;
            point.1 += dy;
        }
        self.recompute_bounds();
    }

    /// ≙ `sub_466190` (`0x466190`): even-odd ray crossing, preceded by an inclusive box reject.
    ///
    /// Two details are load-bearing and both are disassembled, not inferred:
    ///
    /// * the crossing test divides with **`idiv`** — signed integer division truncating toward
    ///   zero (`0x466225`: `cdq; idiv edi`), so a float or a flooring division moves the boundary
    ///   pixels;
    /// * the box reject is inclusive on all four sides (`jg` four times), while the polygon test
    ///   itself makes a rectangle half-open — the left and top edges are inside, the right and
    ///   bottom are not.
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

    /// `true` when the region was authored as more than the two corners of a rectangle.
    #[must_use]
    pub fn is_polygon(&self) -> bool {
        self.points.len() != 4
            || Region::rect(self.left, self.top, self.right, self.bottom) != *self
    }

    #[must_use]
    pub fn points(&self) -> &[(i32, i32)] {
        &self.points
    }

    /// `(left, top, right, bottom)` — the box `sub_48BBD0` hands to a `text` widget verbatim.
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

// ---------------------------------------------------------------------------------------------
// enums off the columns
// ---------------------------------------------------------------------------------------------

/// ≙ `sub_48C370` (`0x48C370`): the nine class names the engine knows, in the order it compares
/// them. The codes matter — `Dialog::OnChildEvent` (`sub_45CE40`) routes on `2` and `3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetKind {
    /// Decoration. Created DISABLED, so it takes no input.
    Widget = 1,
    Button = 2,
    Static = 3,
    Text = 4,
    TextBox = 5,
    Edit = 6,
    Slider = 7,
    MultiEdit = 8,
    /// Recognised and then SKIPPED by the loader (`default: continue`). Never occurs in shipped
    /// data; kept so an unknown type stays distinguishable from this one.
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

    /// The name `Widget::ClassName` (slot 11) returns.
    #[must_use]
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

/// ≙ `sub_48AA20` (`0x48AA20`): the `link` column as the code `Dialog::AddChild` registers.
///
/// `None` is code `0` and is **never registered** — an empty column means the widget is not in the
/// anchor map at all, which is 230 of the 291 shipped rows. `LeftTop` IS registered and then does
/// nothing: `sub_45CC10`'s switch starts at code 2 (`add eax, -2; cmp eax, 3; ja default`). That
/// empty branch is the original's, not a misreading.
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

/// ≙ the seven-entry table at `0x689280` that `sub_48BBD0` scans: `text_align` is a set of bit
/// flags, not one word.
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

    /// The table in its original order — the parser takes the FIRST prefix match, so order is part
    /// of the format.
    const TABLE: [(&'static str, u8); 7] = [
        ("top", Align::TOP),
        ("bottom", Align::BOTTOM),
        ("left", Align::LEFT),
        ("right", Align::RIGHT),
        ("hcenter", Align::HCENTER),
        ("vcenter", Align::VCENTER),
        ("wide", Align::WIDE),
    ];

    /// Walk the cell, OR-ing every flag whose name prefixes what is left, skipping the match plus
    /// one separator. The shipped corpus writes both `hcenter|vcenter` and `top|left`, so order
    /// inside the cell carries no meaning.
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

    /// The `halign` half of what `vt[188]` turns the mask into — the `0..3` enum
    /// [`crate::model::text::layout_paragraph`] switches on.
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

    /// The `valign` half: `0..2`.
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

/// ≙ the `atoi` at `0x48BCB4` inside `sub_48BBD0`: `text_color` is a DECIMAL integer, and the
/// value goes straight into the vertex diffuse as `0x00RRGGBB` with a zero alpha.
///
/// Hex-Rays dropped the result of this `atoi` and showed `vt[160]` taking one argument; the machine
/// code at `0x48BCC6` pushes the colour and passes two. An absent or unreadable cell is `0`, which
/// is `atoi`'s own answer and therefore the original's.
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

// ---------------------------------------------------------------------------------------------
// widgets
// ---------------------------------------------------------------------------------------------

/// Which picture/sound slot a button state uses. The COLUMN order is normal/selected/pushed but
/// the SLOT order is normal/pushed/selected — `sub_48AF60` calls `sub_4BD660(state, image)` with
/// `selected → 2` and `pushed → 1`.
///
/// ⭐ Это ровно те три значения, которые оригинал держит в `Button+0x40` и по которым выбирает
/// картинку `Button+0x18`: `[ДИЗ]` `sub_4BD3E0` (`0x4BD3E0`) пишет `0`/`1`/`2` и рядом кладёт
/// `+0x44`/`+0x48`/`+0x4C` — три картинки в том же порядке.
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
    /// Indexed by [`ButtonState`], NOT by column order.
    pub images: [String; 3],
    /// Same indexing.
    pub sounds: [String; 3],
    /// ⭐ **Живое состояние кнопки** ≙ `Button+0x40`, которое ведёт `[ДИЗ]` `sub_4BD3E0`:
    /// наведение → `Selected`, нажатие → `Pushed`, отпускание → снова `Selected` И действие;
    /// уход курсора (`sub_4BD5F0`, `0x4BD5F0`) → `Normal`.
    ///
    /// ⛔ Порт рисовал ВСЕГДА `images[0]`, и на кнопке `back` окна реплики это означало «ничего»:
    /// в `DialogScreen.txt` (`[ДАН]`) у неё заполнена ТОЛЬКО колонка `button_image_pushed`, а
    /// надпись `Ok` нарисована в фоне `dialog.tga`. Нажатие и было той единственной картинкой,
    /// которой порт не показывал — находка владельца 2026-08-19 «кнопка ОК без анимации нажатия».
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

/// ≙ `sub_48BA10` (`0x48BA10`): `static_states` pictures named `static_image0..N-1`, state 0
/// selected.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Static {
    /// The count from the column — kept as authored, so a row promising more pictures than it
    /// supplies stays visible as such.
    pub states: u32,
    pub images: Vec<String>,
    pub sound: Option<String>,
    /// `sub_4BC060(0)`: the constructor selects state 0.
    pub state: usize,
}

/// ≙ `sub_48BBD0` (`0x48BBD0`), and the shape the other text-bearing widgets share.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextStyle {
    /// `<name>` of a `.mlf`; seven distinct names across the corpus.
    pub font: String,
    /// `0x00RRGGBB`, see [`parse_color`].
    pub color: u32,
    /// The literal text, already CP1251-decoded.
    pub text: String,
    pub align: Align,
}

/// `textbox`'s scroll furniture. `sub_48BE00` was not disassembled — these fields come from the
/// COLUMN NAMES in `.rdata` and the shipped data, and are marked as such.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Scroll {
    pub up_image: String,
    pub down_image: String,
    pub width: i32,
    pub height: i32,
}

/// `textbox` (`sub_48BE00`, not disassembled — fields from the columns).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextBox {
    pub style: TextStyle,
    /// `textbox_mode`: the last two rows of the `0x689280` table are this dictionary, not
    /// alignment — `normal = 0`, `console = 1`.
    pub console_mode: bool,
    pub scroll: Option<Scroll>,
    /// ⭐ **L8 (переделка):** сколько знаков уже НАБРАНО и где курсор — то, что `mode=console`
    /// держит в своей стратегии (`TextBox::ConsoleStrategy+0x8` и виджет `caret`), а не в тексте.
    ///
    /// `None` — обычный текстбокс: рисуется вся строка, курсора нет.
    pub reveal: Option<ConsoleReveal>,
}

/// ⭐ **L8 (переделка)** ≙ живое состояние `TextBox::ConsoleStrategy`: сколько знаков уже
/// показано и виден ли сейчас курсор.
///
/// ⛔ **Строка при этом ЦЕЛАЯ.** `[ДИЗ]` `sub_4BE3E0` (`0x4BE487`..`0x4BE4EC`) получает раскладку
/// ВСЕГО текста и диапазон `[from, to)` по счётчику знаков: знак с номером меньше `from` не
/// рисуется, но пером по нему проходят (`0x4BE4C5`: `add edi, left+ink+right`). ⇒ Положение каждой
/// буквы в оригинале НЕ ЗАВИСИТ от того, сколько уже набрано.
///
/// Порт до этой правки резал строку ДО раскладки, и при выравнивании `wide` буквы ехали влево по
/// мере набора — находка владельца от 2026-08-19 («буквы летят справа налево, слева остаётся
/// пробел»).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ConsoleReveal {
    /// ≙ `ConsoleStrategy+0x8`: счётчик НАРИСОВАННЫХ знаков, включая пробелы между словами
    /// (`0x4BE58B`: `inc esi` стоит и в ветке пробела).
    pub revealed: usize,
    /// ≙ виден ли виджет `caret` прямо сейчас (`Caret` слот 17, `0x4885F0`).
    pub caret: bool,
}

/// `edit` / `multiedit` (`sub_48B0E0` / `sub_48B340`, not disassembled — fields from the columns).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Edit {
    pub style: TextStyle,
    /// `edit_length`; absent for `multiedit`.
    pub max_length: i32,
    /// `edit_caret` / `multiedit_caret` — a picture, not a character.
    pub caret_image: String,
    pub insert_mode: bool,
}

/// `slider` (`sub_48B910`, not disassembled — the one column it has is `slide_step`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Slider {
    pub step: Option<f32>,
}

/// The per-class payload one of the eight constructors filled in.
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

/// One widget. The 64-byte object of `sub_48C1E0`, minus the runtime pointers (focus, sound
/// manager, clipper) that only mean something once something is on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Widget {
    pub name: String,
    pub kind: WidgetKind,
    /// Already shifted into the screen's coordinate system (minus [`Screen::origin`]).
    pub region: Region,
    /// Recorded, not applied — see the module header.
    pub link: Link,
    /// The `tip` column: a string-resource KEY until [`Screen::resolve_tips`] runs.
    pub tip: Option<String>,
    /// The `image` column.
    pub image: Option<String>,
    pub visible: bool,
    /// `widget` rows are born disabled (`0x48C27B`); everything else is enabled.
    pub enabled: bool,
    pub body: Body,
    /// Children the factory never creates — the loader adds every row to the screen directly. Code
    /// does nest widgets (`Edit::Caret`, `NavigationSheet::Flag`), so the tree exists.
    pub children: Vec<Widget>,
}

impl Widget {
    /// ≙ slot 4 `sub_4BA780`: a direct child by name.
    #[must_use]
    pub fn child(&self, name: &str) -> Option<&Widget> {
        self.children.iter().find(|child| child.name == name)
    }

    /// ≙ slot 8 `sub_4BAA50`: the top-most widget under the point, walking children from the TAIL
    /// (the tail draws last and therefore lies on top) and recursing. The point is in the parent's
    /// coordinates.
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

// ---------------------------------------------------------------------------------------------
// the screen
// ---------------------------------------------------------------------------------------------

/// ≙ `Dialog` as the loader leaves it: the sheet from record 1, the widgets from records 2.., and
/// the anchor registrations.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    /// The file's stem — `MainMenu`, `GameScreen`, …
    pub name: String,
    /// Record 1's `region`, in ITS OWN coordinates. Every screen has a different one: `0,0,640,480`
    /// for the HUD, `0,0,800,600` for the menus and the inventory, `0,0,108,56` for the person
    /// monitor, `55,78,417,366` for the options pages, and for three journal sheets a POLYGON.
    /// There is no single "interface resolution" — do not assume one.
    pub sheet: Region,
    /// Record 1's `image`: the backdrop.
    pub image: Option<String>,
    pub widgets: Vec<Widget>,
    /// `{widget name, code}` in registration order — the `std::map` at `Dialog+0x40`. Codes other
    /// than [`Link::None`] only.
    pub anchors: Vec<(String, Link)>,
    /// The screen size the anchors were last applied against; seeded with
    /// [`BASE_WIDTH`]/[`BASE_HEIGHT`] by the `Dialog` constructor. Nothing in this module changes
    /// it — the applier lives with the draw pass.
    pub applied_size: (i32, i32),
}

impl Screen {
    /// ≙ `WidgetFactory::Load` (`sub_48B4D0`).
    ///
    /// # Errors
    /// [`InterfaceError::NotAScreen`] for the auxiliary tables that share the directory,
    /// [`InterfaceError::UnknownType`] for a `type` the engine does not know, and the two
    /// uniqueness errors `Widget::AddChild`/`Dialog::AddChild` raise.
    pub fn parse(file: &str, bytes: &[u8]) -> Result<Screen, InterfaceError> {
        let table = Table::parse(file, bytes)?;
        Screen::from_table(&table)
    }

    /// The same over an already-read table.
    ///
    /// # Errors
    /// See [`Self::parse`].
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

        // Record 1 is the screen. Its top-left is the origin every child is measured from.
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

    /// ≙ `Dialog::AddChild` slot 39 (`sub_45CDC0`), which wraps `Widget::AddChild` (`sub_4BAB00`).
    ///
    /// The anchor is a parameter, not a column: screen constructors register one from code too
    /// (`sub_45CDC0(this, ctrl, 5)` in `sub_475660`). A zero code is not registered at all.
    ///
    /// # Errors
    /// A repeated widget name (`sub_4BAB00` checks) or a repeated anchor registration
    /// (`sub_45CDC0` throws `CasusImprovisus`).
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

    /// The screen's top-left corner: the factory's `[12]/[16]`, subtracted from every child region
    /// at load and added back by `Widget::RecalcAbsolute` (slot 38) at draw time.
    #[must_use]
    pub fn origin(&self) -> (i32, i32) {
        let (left, top, _, _) = self.sheet.bounds();
        (left, top)
    }

    /// ≙ slot 4 `sub_4BA780` on the screen.
    #[must_use]
    pub fn widget(&self, name: &str) -> Option<&Widget> {
        self.widgets.iter().find(|widget| widget.name == name)
    }

    #[must_use]
    pub fn widget_mut(&mut self, name: &str) -> Option<&mut Widget> {
        self.widgets.iter_mut().find(|widget| widget.name == name)
    }

    /// ≙ slot 8 `sub_4BAA50` on the screen: the top-most widget under an ABSOLUTE screen point.
    /// Children are tested in reverse order, and the screen's own origin is subtracted first
    /// because their regions were shifted by it at load.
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

    /// ≙ `sub_48C2B0` (`0x48C2B0`): replace every `tip` KEY with its `str_res.txt` line.
    ///
    /// `sub_5230E0` answers an unknown key with `byte_6820FC`, a zero byte — **the empty string**.
    /// That is not a fallback this port chose, and it is load-bearing here: 28 of the 71 distinct
    /// shipped tips are literal Russian text rather than keys (all of them in `MapEpisode1..4.txt`),
    /// so the original shows nothing for those. Reproduced; a caller that would rather see the key
    /// should read [`Widget::tip`] before calling this.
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

/// The eight constructors, as far as the columns carry them.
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
            // Column order is normal/selected/pushed; slot order is normal/pushed/selected.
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
        // 60,90 authored -- 55,78 origin = 5,12 in screen space.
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
        // The three rows with no `link` are not in the map at all.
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
        // ...and the array itself is in slot order, pushed BEFORE selected.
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
        // An empty cell is top|left, both of which are zero.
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
        // GameScreen/metal, the shipped seven-vertex HUD frame.
        let region =
            Region::parse("0,13,48,317,92,317,153,351,355,351,355,480,0,480").expect("region");
        assert!(region.is_polygon());
        assert_eq!(region.points().len(), 7);
        assert_eq!(region.bounds(), (0, 13, 355, 480));
        // Inside the box, outside the shape: the top-right corner of the bounding box.
        assert!(!region.contains(354, 14));
        // ...and a point in the wide bottom slab is inside.
        assert!(region.contains(200, 400));
    }

    #[test]
    fn an_inverted_rectangle_keeps_its_inverted_box_and_matches_nothing() {
        // `sub_4763E0` takes the box from its arguments rather than recomputing it.
        let region = Region::rect(10, 10, 0, 0);
        assert_eq!(region.bounds(), (10, 10, 0, 0));
        assert!(!region.contains(5, 5));
    }

    #[test]
    fn hit_testing_returns_the_top_most_widget() {
        let screen = sheet();
        // `label` is authored last and overlaps `ok`; the tail draws on top and wins.
        assert_eq!(
            screen.hit_test(70, 100).map(|widget| widget.name.as_str()),
            Some("label")
        );
        // `frame` covers the whole sheet and is the only thing under this point.
        assert_eq!(
            screen.hit_test(400, 360).map(|widget| widget.name.as_str()),
            Some("frame")
        );
        // Outside the sheet entirely: the screen does not answer at all.
        assert_eq!(screen.hit_test(10, 10), None);
        // The right/bottom edge of the sheet is outside it, like every other region.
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
        // MapEpisode2.txt ships one: 27 fields under a 14-column header.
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

        // A literal that is not a key -- MapEpisode1..4 ship 28 of these -- shows as nothing.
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
        // `atoi` semantics: an empty or unreadable cell is zero, not a default colour.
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
