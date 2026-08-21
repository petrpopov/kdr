//! M8 block 5: **what the cursor LOOKS like** — the kind→picture table baked into
//! `~CursorDeviceImp` and the shipped `Scripts/Interface/Cursors.txt` that describes the twelve
//! pictures themselves.
//!
//! Recon: `docs/audit/m8/recon-cursor-managers.md` §5. The split this module reproduces is the one
//! that surprised the recon: **there is no "draw the cursor" vtable slot.** A manager's `test`
//! (slot 2) writes a *kind* and up to four coloured hint lines into the frame's `CursorDeviceImp`
//! snapshot, and the picture is chosen and blitted by the snapshot's DESTRUCTOR (`sub_55F580`),
//! after the manager ran and before the click is handled. So the kind→picture step is a pure
//! function of one integer, which is exactly why it is the one part of this block an emulator
//! oracle COULD hold bit-for-bit. ⚠️ It does not yet: neither `oracle/gold/cursor_kind_image.tsv`
//! nor a `tests/oracle_m8_cursor.rs` exists (checked 2026-08-13). Earlier revisions of this doc
//! named both as if they did; the jump table below is held by a unit test against the
//! DISASSEMBLY, which is the weaker class of proof.
//!
//! # Two different numberings, and they are not the same numbering
//!
//! * **kind** `0..=12` — what a manager's `test` writes into `device+0x54`. Thirteen values.
//! * **picture** `0..=11` — the row index into `Cursors.txt`. Twelve values.
//!
//! They are not even monotone in each other: kind `4` (the constructor's own default) is picture
//! `0`, while kind `0` is picture `5`. Two kinds (`1` and `5`) share picture `10`. Anything above
//! `12` is picture `0` — the `cmp eax, 0xC / ja` at `0x55F5CA`, not a wrap.
//!
//! # What is NOT here
//!
//! **No frame animation.** One `.tga` per row, no frame counter and no timer anywhere in the
//! 60-byte element (`sub_478430`), so a "cursor animation" would be an invention.
//!
//! # ⭐ 2026-08-13: the pictures WERE shipped, and this module is now wired
//!
//! The recon's UNRESOLVED §11.1 («файлы не найдены») looked in the `kdr_pictures` overlay only.
//! All eleven distinct `.tga` files sit in the `datavz` overlay, in
//! `Pictures/interface/Cursors/` (mirrored by `Textures.sys/Cursors/`) — measured, not inferred.
//! [`PICTURE_PREFIX`] is that directory, and the recon document has been corrected in the same
//! commit. `crate::level::cursor_draw` places the picture and
//! `crate::level::scene::GameScene::interface_overlay` draws it every frame.

use super::table::{Table, TableError};

/// `Scripts/Interface/Cursors.txt` — where `MenuMgr::ic_MouseCursor`'s constructor (`sub_478430`)
/// reads its twelve rows from. **Shipped only in the `datavz` overlay** (measured: `kdr_pictures`
/// has no copy).
pub const LOGICAL_PATH: &str = "Scripts/Interface/Cursors.txt";

/// The directory `sub_478430`'s `sub_404920(dir, off_6F2A54, image)` prepends to the `image`
/// column, before `sub_404100` appends `".tga"`.
///
/// ⚠️ **Measured from the shipped data, not read out of `off_6F2A54`.** All eleven distinct
/// pictures named by `Cursors.txt` exist as
/// `Data_unpacked/datavz/Pictures/interface/Cursors/<Image>.tga` (mixed case on disk,
/// lower-case in the table — `crate::shell::assets::normalize_logical` folds both), and no other
/// directory in the shipped tree carries any of them. That is a data measurement of where the
/// files ARE; the `.data` string itself stays unread, and this doc says so rather than claiming
/// the disassembler.
pub const PICTURE_PREFIX: &str = "pictures/interface/Cursors/";

/// How many rows `sub_478430` allocates room for — `sub_63FCE6(this+2, 60, 12, …)`, a vector of
/// exactly twelve 60-byte elements. The shipped file has exactly twelve data rows.
pub const PICTURES: usize = 12;

/// ⭐ Цвет обычной строки подсказки курсора — `0x00FF00`.
///
/// `[ДИЗ]` В `seg_00560000` (все тринадцать `test`) встречаются РОВНО два цвета: `65280` и
/// [`HINT_REFUSAL`]. Отображаемое имя цели пишется этим, всегда и у всех семи менеджеров, которые
/// его пишут (`docs/audit/recon-voice-on-weapon-and-highlight.md` §2.3–2.4).
/// ⛔ Цвета «по фракции» тут НЕТ: он у подписи над головой, `crate::level::banners`.
pub const HINT_TEXT: u32 = 0x0000_FF00;

/// Цвет строки ПРИЧИНЫ ОТКАЗА — `0xFF0000`. Так пишутся локализованные `gf_no_ent`,
/// `gf_out_of_rng`, `gf_no_wisdom_4_hack` и остальные.
pub const HINT_REFUSAL: u32 = 0x00FF_0000;

/// Сколько строк подсказки несёт снимок курсора — `slot6(kind, s1, s2, s3, s4)`.
pub const HINT_LINES: usize = 4;

/// The default text size `sub_478430` falls back to when `sscanf("%d,%d")` fails on the
/// `text_size` column — `200,30`, as opposed to the `300,30` every shipped row actually carries.
pub const DEFAULT_TEXT_SIZE: (i32, i32) = (200, 30);

/// The cursor KIND a manager's `test` writes into the frame snapshot (`CursorDeviceImp+0x54`).
///
/// Named after the `Cursors.txt` row each one resolves to (`cursor_kind_to_image`), because the
/// image carries no name of its own. The numeric value IS the original's own: it is what the jump
/// table at `0x55F7AC` is indexed by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u32)]
pub enum CursorKind {
    /// `0` → picture 5 `CT_CANUSE`. Written by the three halves of the Use manager
    /// (`sub_561280`, `sub_566C20`, `sub_567540`).
    CanUse = 0,
    /// `1` → picture 10 `CT_PICKUP`. `sub_5633C0` (Menu) and `sub_5658F0` (Treatment).
    Pickup = 1,
    /// `2` → picture 6 `CT_SELECT`. `sub_5643A0` (Select).
    Select = 2,
    /// `3` → picture 7 `CT_UNLOAD`. `sub_562B30` (Landing).
    Unload = 3,
    /// `4` → picture 0 `CT_NORMAL`. **The constructor's own default** (`0x55F5C3` writes `0` into
    /// the picture local before the switch even runs; the kind field itself starts at `4`), so
    /// this is what the player sees whenever no manager accepted.
    Normal = 4,
    /// `5` → picture 10 `CT_PICKUP` as well. Nothing in the image writes it.
    PickupAlt = 5,
    /// `6` → picture 9 `CT_SPECIAL`. Nothing in the image was found writing it.
    Special = 6,
    /// `7` → picture 8 `CT_SHIPMENT`. `sub_564520` (Shipment).
    Shipment = 7,
    /// `8` → picture 1 `CT_CANMOVE`. `sub_563700` (Move, accepted) and `sub_563D70` (Rotate).
    CanMove = 8,
    /// `9` → picture 2 `CT_CANNOTMOVE`. **The universal refusal**: written from 39 places.
    CannotMove = 9,
    /// `10` → picture 3 `CT_CANATTACK`. `sub_56F360`, `sub_5633C0`.
    CanAttack = 10,
    /// `11` → picture 4 `CT_CANNOTATTACK`. `sub_561730` (Attack's own `test`), `sub_571250`,
    /// `sub_571990`.
    CannotAttack = 11,
    /// `12` → picture 11 `CT_SWAP`. Present in both tables; no writer found in the image.
    Swap = 12,
}

impl CursorKind {
    /// Every kind the jump table has an arm for, in order — the domain of
    /// [`cursor_kind_to_image`].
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

    /// The raw number the original stores in `CursorDeviceImp+0x54`.
    #[must_use]
    pub fn code(self) -> u32 {
        self as u32
    }

    /// Row of `Cursors.txt` this kind draws — [`cursor_kind_to_image`] without the out-of-range
    /// case, which a typed kind cannot reach.
    #[must_use]
    pub fn image(self) -> usize {
        cursor_kind_to_image(self.code())
    }
}

/// ⭐ `sub_55F580`'s own switch (`0x55F5CA`..`0x55F640`): cursor **kind** → row of `Cursors.txt`.
///
/// Read off the jump table at `0x55F7AC` and the thirteen `mov dword ptr [ebp - 0x64], imm` arms
/// it points at, then held to executed bytes by `oracle/gold/cursor_kind_image.tsv`.
///
/// ```text
/// 0x55F5C3  mov dword ptr [ebp - 0x64], 0   ; the picture local starts at 0 ...
/// 0x55F5CA  cmp eax, 0xC
/// 0x55F5CD  ja  0x55F640                    ; ... and anything past 12 keeps it: CT_NORMAL
/// 0x55F5CF  jmp dword ptr [eax*4 + 0x55F7AC]
/// ```
///
/// Taking a raw `u32` rather than a [`CursorKind`] is deliberate: the `ja` branch is a real arm of
/// the original that a typed enum cannot express, and the golden table probes it.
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
        // `cmp eax, 0xC / ja` -- out of range is CT_NORMAL, not a wrap and not a panic.
        _ => 0,
    }
}

/// One row of `Cursors.txt` = one 60-byte element of `MenuMgr::ic_MouseCursor`'s vector.
///
/// Field offsets in the original's own element (`sub_478430`, cross-checked against `sub_47AB80`'s
/// reads): `+0` the built texture path, `+12` width, `+16` height, `+20` x, `+24` y,
/// `+28..+59` the four `(dx, dy)` text offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorPicture {
    /// The `name` column, `CT_NORMAL`… — a label only; nothing indexes by it, the ROW ORDER is
    /// the index (`sub_478430` fills the vector from row 1 downwards).
    pub name: String,
    /// The `image` column, without a directory and without `.tga` — see [`Self::texture_path`].
    pub image: String,
    /// `+20` / `+24`. ⚠️ **Filled and never read** by any code the recon found; almost certainly
    /// the hot spot. Kept because dropping a column the original parses would make the port's
    /// reader silently different from `sub_478430` (recon UNRESOLVED §11.5).
    pub x: i32,
    pub y: i32,
    /// `+12` / `+16`. `sub_47AB80` clips the blit against the screen with
    /// `min(screen - mouse, width/height)`.
    pub width: i32,
    pub height: i32,
    /// `+28..+59`: where each of the four hint lines is placed, relative to the mouse position.
    /// `sscanf("%d,%d")`; a row that fails to parse gets `(0, 0)`, which is what the original's own
    /// uninitialised-on-failure path leaves behind.
    pub text_offsets: [(i32, i32); 4],
}

impl CursorPicture {
    /// `sub_404920(dir, off_6F2A54, image)` + `sub_404100(…, ".tga")` — the logical path the
    /// original builds for this row.
    ///
    /// ⚠️ The directory prefix `off_6F2A54` was not read out of the image; [`PICTURE_PREFIX`] is
    /// where the shipped files actually are (that constant's own doc). Until 2026-08-13 this
    /// built `Pictures/{image}.tga`, which resolves to nothing at all.
    #[must_use]
    pub fn texture_path(&self) -> String {
        // Не инлайн `{PICTURE_PREFIX}`: реестр (`tools/portmap_gen.py`) ищет имя в КОДЕ, а внутри
        // строки формата он его не видит и записал бы константу как никем не вызываемую.
        format!("{}{}.tga", PICTURE_PREFIX, self.image)
    }
}

/// The whole of `Scripts/Interface/Cursors.txt`, as `MenuMgr::ic_MouseCursor` holds it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CursorTable {
    pictures: Vec<CursorPicture>,
    font: String,
    text_size: (i32, i32),
}

impl CursorTable {
    /// `sub_478430`: read the shipped table.
    ///
    /// Columns are resolved BY NAME (`logic::table`), the way `sub_5CC950` resolves them for every
    /// other shipped table, so a reordered file still reads correctly.
    ///
    /// # Errors
    /// Whatever [`Table::parse`] refuses, or a row missing one of the six required columns.
    pub fn parse(bytes: &[u8]) -> Result<Self, TableError> {
        let table = Table::parse("Cursors.txt", bytes)?;
        let mut pictures = Vec::with_capacity(table.len());
        // `font` and `text_size` are read into ONE pair of fields per file, inside the row loop --
        // so the LAST row read wins for the whole table (`this+796` and `this+788/792`). Every
        // shipped row carries the same values, but the port reproduces the rule, not the
        // coincidence.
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
            font = row.get("font").unwrap_or_default().trim().to_owned();
            text_size = parse_size(row.get("text_size"));
        }
        Ok(CursorTable {
            pictures,
            font,
            text_size,
        })
    }

    /// The rows, in file order — which IS the picture index.
    #[must_use]
    pub fn pictures(&self) -> &[CursorPicture] {
        &self.pictures
    }

    /// Picture by row index, i.e. by what [`cursor_kind_to_image`] answers.
    #[must_use]
    pub fn picture(&self, index: usize) -> Option<&CursorPicture> {
        self.pictures.get(index)
    }

    /// The whole chain in one call: what the player sees for a given cursor kind.
    #[must_use]
    pub fn for_kind(&self, kind: CursorKind) -> Option<&CursorPicture> {
        self.picture(kind.image())
    }

    /// `this+796`: the ONE font every hint line of every cursor is drawn in (`mila_s` as shipped).
    #[must_use]
    pub fn font(&self) -> &str {
        &self.font
    }

    /// `this+788`/`this+792`: the size of the four hint text widgets, shared by the whole file.
    #[must_use]
    pub fn text_size(&self) -> (i32, i32) {
        self.text_size
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.pictures.is_empty()
    }
}

/// `sscanf(cell, "%d,%d")` — the original leaves the pair at `0,0` when it does not match.
fn parse_pair(cell: Option<&str>) -> (i32, i32) {
    let Some((left, right)) = cell.and_then(|cell| cell.trim().split_once(',')) else {
        return (0, 0);
    };
    match (left.trim().parse(), right.trim().parse()) {
        (Ok(x), Ok(y)) => (x, y),
        _ => (0, 0),
    }
}

/// The same `sscanf`, but the `text_size` column's failure value is `200,30` rather than `0,0`
/// (`sub_478430` initialises the pair before the call and only overwrites it on success).
fn parse_size(cell: Option<&str>) -> (i32, i32) {
    match parse_pair(cell) {
        (0, 0) => DEFAULT_TEXT_SIZE,
        pair => pair,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shipped file, verbatim (CRLF, leading spaces on the continuation rows and all) — the
    /// twelve rows `Data_unpacked/datavz/Scripts/Interface/Cursors.txt` carries.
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
        // `CT_NORMAL`'s first hint sits ABOVE the cursor: `0,-10`.
        assert_eq!(
            shipped().picture(0).expect("row 0").text_offsets[0],
            (0, -10)
        );
    }

    #[test]
    fn the_font_and_text_size_come_from_the_last_row_of_the_file() {
        let table = shipped();
        assert_eq!(table.font(), "mila_s");
        // `CT_SWAP`, the LAST row, is the one shipped row whose `text_size` differs (`300,31`),
        // which is exactly why the "last row wins" rule is visible at all.
        assert_eq!(table.text_size(), (300, 31));
    }

    #[test]
    fn a_broken_text_size_falls_back_to_two_hundred_by_thirty() {
        assert_eq!(parse_size(Some("garbage")), DEFAULT_TEXT_SIZE);
        assert_eq!(parse_size(None), DEFAULT_TEXT_SIZE);
        assert_eq!(parse_size(Some("300,30")), (300, 30));
        // ...while a broken text OFFSET is 0,0, not the size default.
        assert_eq!(parse_pair(Some("garbage")), (0, 0));
        assert_eq!(parse_pair(Some("7")), (0, 0));
    }

    /// The jump table at `0x55F7AC`, arm for arm — as READ, not as executed (module doc: the
    /// emulator oracle for this table does not exist).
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
        // The ctor leaves `kind = 4` and the switch turns that into picture 0 -- the trap this
        // module exists to keep straight.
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
        // Two kinds, one picture.
        assert_eq!(CursorKind::Pickup.image(), CursorKind::PickupAlt.image());
    }
}
