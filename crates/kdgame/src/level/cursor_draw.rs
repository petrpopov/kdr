//! ⭐ `MenuMgr::ic_MouseCursor::draw` (`sub_47AB80`) — **where the mouse cursor's own picture
//! lands on the frame.**
//!
//! Recon: `docs/audit/m8/recon-cursor-managers.md` §5. The original has no "draw the cursor"
//! vtable slot: a manager's `test` (slot 2) writes a *kind* into the frame's `CursorDeviceImp`
//! snapshot, the snapshot's DESTRUCTOR (`0x55F580`) turns that kind into a row index of
//! `Scripts/Interface/Cursors.txt` (`0x478430` read it), and `sub_47AB80` blits the row's `.tga`.
//! This module is the last of those three steps and nothing else — it knows about rectangles, not
//! about game state.
//!
//! # What the original does, instruction for instruction
//!
//! ```text
//! w' = min(screenW - mouseX, elem.width)     ; clip against the right edge
//! h' = min(screenH - mouseY, elem.height)    ; ... and the bottom one
//! blit(max(mouseX, 0), max(mouseY, 0), texture, &rect, 17)
//! ```
//!
//! [ДИЗ] the `min`/`max` pair is read off `sub_47AB80` itself. The `17` is the blit's own mode
//! argument and belongs to the D3D layer, not here.
//!
//! # ⛔ The hot spot is NOT subtracted
//!
//! `Cursors.txt` carries `x`/`y` columns, `sub_478430` parses them into the element at `+20`/`+24`
//! — and **`sub_47AB80` never reads them** (recon UNRESOLVED §11.5: no consumer found anywhere in
//! the image). So the picture goes down with its TOP-LEFT corner at the mouse position, which is
//! what the disassembly shows and what this module reproduces. Inventing a `- x` / `- y` here
//! would be inventing the original. Recorded in `oracle/KNOWN_DIVERGENCES.md`.
//!
//! # Четыре строки подсказки — [`hint_line_positions`]
//!
//! `sub_47AB80` ставит рядом с картинкой четыре текстовых виджета, каждый в
//! `(mouseX + dx_i, mouseY + dy_i)` из колонок `text_xy_1..4` ТЕКУЩЕЙ строки `Cursors.txt`.
//! Содержимое приходит из `Params` менеджера; кто его наполняет и чем — `crate::logic::
//! cursor_manager::CursorManager::writes_target_name` и
//! `docs/audit/recon-voice-on-weapon-and-highlight.md` §2.

use crate::level::ui::Rect;
use crate::logic::cursors::{CursorPicture, HINT_LINES};

/// ⭐ `sub_47AB80`'s placement: which picture to blit and into which destination rectangle.
///
/// `cursor` is the mouse position in device pixels, `screen` the frame's size in the same units.
/// The answer is `(logical texture path, [x0, y0, x1, y1])`; `None` when nothing would be visible
/// — a fully off-screen cursor, or a row whose `width`/`height` is not positive.
///
/// The rectangle is the CLIPPED one: the original hands the blit `w'`/`h'` above, so a cursor by
/// the right edge draws a narrower picture rather than being pushed back inside. The port's
/// [`crate::level::ui::UiBuilder::picture`] clips again against its own `clip` argument, which is
/// the same rectangle — belt and braces, and the two agree.
///
/// [ДИЗ] `min`/`max` from `sub_47AB80`.
///
/// ⭐ 2026-08-15: **отрицательная координата — рабочий случай, а не теоретический.** Курсор порта
/// стал собственным ([`crate::logic::cursor`]) и ходит по `[-1, W] × [-1, H]` ([ДИЗ] `0x46AE56`:
/// `sub_4AD600(-1, -1, width, height)`), то есть у левой и верхней кромки он РЕГУЛЯРНО стоит на
/// `-1` — там же, где включается краевой скролл. Прежняя редакция на `mouse_x < 0` отказывалась
/// рисовать вовсе, и картинка гасла ровно в тот момент, когда игрок тянет уровень краем экрана.
/// Теперь берётся `max(mouseX, 0)` оригинала, а `w'` при этом НЕ трогается — так же, как в
/// `sub_47AB80`: при `mouseX = -1` картинка кладётся в `0` и рисуется целиком.
#[must_use]
pub fn cursor_blit(
    picture: &CursorPicture,
    cursor: (i32, i32),
    screen: (i32, i32),
) -> Option<(String, Rect)> {
    let (mouse_x, mouse_y) = cursor;
    let (screen_w, screen_h) = screen;
    if picture.width <= 0 || picture.height <= 0 || screen_w <= 0 || screen_h <= 0 {
        return None;
    }
    // `w' = min(screenW - mouseX, elem.width)`, `h' = min(screenH - mouseY, elem.height)` --
    // считаются от НЕЗАЖАТОЙ позиции, как в оригинале.
    let width = (screen_w - mouse_x).min(picture.width);
    let height = (screen_h - mouse_y).min(picture.height);
    if width <= 0 || height <= 0 {
        return None;
    }
    // `max(mouseX, 0)` / `max(mouseY, 0)` -- the blit's destination corner.
    let (dst_x, dst_y) = (mouse_x.max(0), mouse_y.max(0));
    Some((
        picture.texture_path(),
        [dst_x, dst_y, dst_x + width, dst_y + height],
    ))
}

/// ⭐ Где стоят четыре строки подсказки — `sub_47AB80`, тот же цикл, что и картинка.
///
/// `[ДИЗ]` `0x47ACF0` / `0x47AD00`:
///
/// ```text
/// mov eax, [eax + esi + 0x28]   ; dy_i -- элемент строки + 32 + 8i
/// add eax, [esi + 0x2fc]        ; + mouseY
/// mov eax, [eax + esi + 0x24]   ; dx_i -- элемент строки + 28 + 8i
/// add eax, [esi + 0x2f8]        ; + mouseX
/// call 0x47b340                 ; виджет->setPos(x, y)
/// ```
///
/// ⛔ Смещения берутся из строки той КАРТИНКИ, что сейчас на курсоре (`[eax+4]` — индекс
/// картинки, `*60`), а не из одной общей строки: у `CT_CANATTACK` подсказки идут столбиком
/// (`34,29`/`34,42`/`34,54`/`34,66`), у `CT_NORMAL` — вразброс.
///
/// ⚠️ Позиция мыши здесь НЕ зажимается в `max(…, 0)`, в отличие от картинки: `0x47ACF4` и
/// `0x47AD04` складывают с `[esi+0x2fc]`/`[esi+0x2f8]` — с несжатой позицией. Обрезка строки за
/// краем кадра остаётся делу обрезающего прямоугольника.
#[must_use]
pub fn hint_line_positions(
    picture: &CursorPicture,
    cursor: (i32, i32),
) -> [(i32, i32); HINT_LINES] {
    let (mouse_x, mouse_y) = cursor;
    let mut out = [(0, 0); HINT_LINES];
    for (index, slot) in out.iter_mut().enumerate() {
        let (dx, dy) = picture.text_offsets[index];
        *slot = (mouse_x + dx, mouse_y + dy);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::cursors::{CursorKind, CursorTable};

    fn picture(width: i32, height: i32) -> CursorPicture {
        CursorPicture {
            name: "CT_NORMAL".to_owned(),
            image: "normalcursor".to_owned(),
            // The hot-spot columns are deliberately NON-ZERO here: a test that left them at 0
            // could not tell "not subtracted" from "subtracted zero".
            x: 13,
            y: 14,
            width,
            height,
            text_offsets: [(0, -10), (32, 16), (0, 42), (32, 42)],
        }
    }

    #[test]
    fn cursor_lands_with_its_top_left_corner_on_the_mouse() {
        let (path, rect) = cursor_blit(&picture(32, 32), (100, 200), (800, 600)).expect("visible");
        assert_eq!(path, "pictures/interface/Cursors/normalcursor.tga");
        assert_eq!(rect, [100, 200, 132, 232]);
    }

    /// ⛔ UNRESOLVED §11.5: `sub_47AB80` does not read `+20`/`+24`, so `x = 13, y = 14` must make
    /// no difference at all. This is the test that would fail the day somebody "fixes" the cursor
    /// by subtracting a hot spot the original never subtracts.
    #[test]
    fn cursor_hot_spot_columns_are_not_subtracted() {
        let mut hot = picture(32, 32);
        hot.x = 0;
        hot.y = 0;
        let cold = cursor_blit(&picture(32, 32), (100, 200), (800, 600)).expect("visible");
        let warm = cursor_blit(&hot, (100, 200), (800, 600)).expect("visible");
        assert_eq!(cold, warm);
    }

    #[test]
    fn cursor_is_clipped_against_the_right_and_bottom_edges() {
        // `w' = min(800 - 790, 32) = 10`, `h' = min(600 - 585, 32) = 15`.
        let (_, rect) = cursor_blit(&picture(32, 32), (790, 585), (800, 600)).expect("visible");
        assert_eq!(rect, [790, 585, 800, 600]);
    }

    #[test]
    fn cursor_exactly_on_the_far_corner_draws_nothing() {
        assert_eq!(cursor_blit(&picture(32, 32), (800, 600), (800, 600)), None);
        assert_eq!(cursor_blit(&picture(32, 32), (799, 600), (800, 600)), None);
    }

    #[test]
    fn cursor_with_a_degenerate_row_or_screen_draws_nothing() {
        assert_eq!(cursor_blit(&picture(0, 32), (10, 10), (800, 600)), None);
        assert_eq!(cursor_blit(&picture(32, 0), (10, 10), (800, 600)), None);
        assert_eq!(cursor_blit(&picture(32, 32), (10, 10), (0, 600)), None);
    }

    /// ⭐ Точка насыщения `-1` — рабочая позиция собственного курсора порта
    /// ([`crate::logic::cursor::CURSOR_MIN`]), и это ровно та точка, в которой включается краевой
    /// скролл. Картинка обязана остаться на экране: `max(mouseX, 0)` кладёт её в ноль, а `w'`
    /// оригинал при этом не урезает.
    #[test]
    fn the_cursor_still_draws_at_the_saturation_point_outside_the_frame() {
        let (_, rect) = cursor_blit(&picture(32, 32), (-1, 10), (800, 600)).expect("visible");
        assert_eq!(rect, [0, 10, 32, 42]);
        let (_, rect) = cursor_blit(&picture(32, 32), (-1, -1), (800, 600)).expect("visible");
        assert_eq!(rect, [0, 0, 32, 32]);
        // ...а на ДАЛЬНЕЙ точке насыщения `w' = min(W - W, 32) = 0`, и оригинал не рисует ничего:
        // это его собственная арифметика, а не отказ порта.
        assert_eq!(cursor_blit(&picture(32, 32), (800, 300), (800, 600)), None);
    }

    /// ⭐ Строки подсказки едут за мышью на смещениях СВОЕЙ строки таблицы, и позиция мыши для них
    /// не зажимается в ноль — в отличие от картинки.
    #[test]
    fn hint_lines_ride_the_mouse_on_their_own_rows_offsets() {
        let picture = picture(32, 32); // text_xy = (0,-10) (32,16) (0,42) (32,42)
        assert_eq!(
            hint_line_positions(&picture, (100, 200)),
            [(100, 190), (132, 216), (100, 242), (132, 242)]
        );
        // Отрицательная позиция проходит как есть: `0x47ACF4` складывает с НЕЗАЖАТОЙ мышью.
        assert_eq!(hint_line_positions(&picture, (-1, -1))[0], (-1, -11));
        // Другая картинка -- другие смещения: у `CT_CANATTACK` подсказки идут столбиком.
        let mut attack = picture;
        attack.text_offsets = [(34, 29), (34, 42), (34, 54), (34, 66)];
        assert_eq!(
            hint_line_positions(&attack, (10, 20)),
            [(44, 49), (44, 62), (44, 74), (44, 86)]
        );
    }

    /// The whole chain this block wired, end to end, over the shipped table's own text: kind →
    /// row → path → rectangle.
    #[test]
    fn cursor_chain_from_kind_to_rectangle() {
        const SHIPPED: &[u8] = b"name\tx\ty\twidth\theight\timage\ttext_xy_1\ttext_xy_2\ttext_xy_3\ttext_xy_4\tfont\ttext_size\r\n\
CT_NORMAL\t1\t1\t32\t32\tnormalcursor\t0,-10\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_CANMOVE\t1\t1\t48\t48\tcanmovecursor\t30,26\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_CANNOTMOVE\t1\t1\t48\t48\tcannotmovecursor\t30,26\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n";
        let table = CursorTable::parse(SHIPPED).expect("parses");
        // Kind 9 (`CannotMove`, the universal refusal) is row 2 of the file.
        let row = table.for_kind(CursorKind::CannotMove).expect("row 2");
        assert_eq!(row.name, "CT_CANNOTMOVE");
        let (path, rect) = cursor_blit(row, (40, 50), (640, 480)).expect("visible");
        assert_eq!(path, "pictures/interface/Cursors/cannotmovecursor.tga");
        assert_eq!(rect, [40, 50, 88, 98]);
    }
}
