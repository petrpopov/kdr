//! `MenuMgr::ic_MouseCursor::draw` (`sub_47AB80`) — где на кадр ложится собственная картинка курсора мыши.
//!
//! У оригинала нет слота vtable «нарисовать курсор»: `test` менеджера (слот 2) пишет в снимок `CursorDeviceImp` кадра ВИД, ДЕСТРУКТОР снимка (`0x55F580`) превращает вид в индекс строки `Scripts/Interface/Cursors.txt` (её читал `0x478430`), а `sub_47AB80` блитит `.tga` строки. Этот модуль — последний из трёх шагов и ничего больше: он знает про прямоугольники, а не про состояние игры.
//!
//! Что делает оригинал, инструкция за инструкцией:
//!
//! ```text
//! w' = min(screenW - mouseX, elem.width)     ; clip against the right edge
//! h' = min(screenH - mouseY, elem.height)    ; ... and the bottom one
//! blit(max(mouseX, 0), max(mouseY, 0), texture, &rect, 17)
//! ```
//!
//! [ДИЗ] пара `min`/`max` считана с самой `sub_47AB80`. `17` — собственный аргумент режима блита, принадлежит слою D3D, а не этому модулю.
//!
//! Горячая точка НЕ вычитается: в `Cursors.txt` есть колонки `x`/`y`, `sub_478430` разбирает их в элемент по `+20`/`+24` — и `sub_47AB80` их никогда не читает (потребителя нет нигде в образе, вопрос не решён). Поэтому картинка ложится ВЕРХНИМ ЛЕВЫМ углом в позицию мыши — это показывает дизассемблер, и модуль воспроизводит именно это. Придумать здесь `- x` / `- y` значило бы выдумать оригинал.
//!
//! Четыре строки подсказки — [`hint_line_positions`]: `sub_47AB80` ставит рядом с картинкой четыре текстовых виджета, каждый в `(mouseX + dx_i, mouseY + dy_i)` из колонок `text_xy_1..4` ТЕКУЩЕЙ строки `Cursors.txt`. Содержимое приходит из `Params` менеджера; кто его наполняет — `crate::logic::cursor_manager::CursorManager::writes_target_name`.

use crate::level::ui::Rect;
use crate::logic::cursors::{CursorPicture, HINT_LINES};

/// Размещение `sub_47AB80`: какую картинку блитить и в какой прямоугольник назначения.
///
/// `cursor` — позиция мыши в пикселях устройства, `screen` — размер кадра в тех же единицах. Ответ — `(логический путь текстуры, [x0, y0, x1, y1])`; `None`, когда ничего не было бы видно: курсор целиком за экраном или строка с неположительными `width`/`height`.
///
/// Прямоугольник — ОБРЕЗАННЫЙ: оригинал отдаёт блиту `w'`/`h'` выше, так что курсор у правой кромки рисует более узкую картинку, а не отодвигается внутрь. [`crate::level::ui::UiBuilder::picture`] порта обрезает ещё раз по своему `clip`, это тот же прямоугольник — страховка, и оба согласны.
///
/// [ДИЗ] `min`/`max` из `sub_47AB80`.
///
/// Отрицательная координата — рабочий случай, а не теоретический. Курсор порта стал собственным ([`crate::logic::cursor`]) и ходит по `[-1, W] × [-1, H]` ([ДИЗ] `0x46AE56`: `sub_4AD600(-1, -1, width, height)`), то есть у левой и верхней кромки он РЕГУЛЯРНО стоит на `-1` — там же, где включается краевой скролл. Прежняя редакция на `mouse_x < 0` отказывалась рисовать вовсе, и картинка гасла ровно когда игрок тянет уровень краем экрана. Теперь берётся `max(mouseX, 0)` оригинала, а `w'` НЕ трогается, как в `sub_47AB80`: при `mouseX = -1` картинка кладётся в `0` и рисуется целиком.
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
    // `w' = min(screenW - mouseX, elem.width)`, `h' = min(screenH - mouseY, elem.height)` — считаются от НЕЗАЖАТОЙ позиции, как в оригинале.
    let width = (screen_w - mouse_x).min(picture.width);
    let height = (screen_h - mouse_y).min(picture.height);
    if width <= 0 || height <= 0 {
        return None;
    }
    // `max(mouseX, 0)` / `max(mouseY, 0)` — угол назначения блита.
    let (dst_x, dst_y) = (mouse_x.max(0), mouse_y.max(0));
    Some((
        picture.texture_path(),
        [dst_x, dst_y, dst_x + width, dst_y + height],
    ))
}

/// Где стоят четыре строки подсказки — `sub_47AB80`, тот же цикл, что и картинка.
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
/// Смещения берутся из строки той КАРТИНКИ, что сейчас на курсоре (`[eax+4]` — индекс картинки, `*60`), а не из одной общей строки: у `CT_CANATTACK` подсказки идут столбиком (`34,29`/`34,42`/`34,54`/`34,66`), у `CT_NORMAL` — вразброс.
///
/// Позиция мыши здесь НЕ зажимается в `max(…, 0)`, в отличие от картинки: `0x47ACF4` и `0x47AD04` складывают с `[esi+0x2fc]`/`[esi+0x2f8]` — с несжатой позицией. Обрезка строки за краем кадра остаётся делу обрезающего прямоугольника.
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
            // Колонки горячей точки здесь намеренно НЕНУЛЕВЫЕ: тест с нулями не отличил бы «не вычитается» от «вычитается ноль».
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

    /// `sub_47AB80` не читает `+20`/`+24` (вопрос не решён), поэтому `x = 13, y = 14` не должны менять ничего. Этот тест упадёт в тот день, когда кто-то «починит» курсор вычитанием горячей точки, которую оригинал не вычитает.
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

    /// Точка насыщения `-1` — рабочая позиция собственного курсора порта ([`crate::logic::cursor::CURSOR_MIN`]), и это ровно та точка, где включается краевой скролл. Картинка обязана остаться на экране: `max(mouseX, 0)` кладёт её в ноль, а `w'` оригинал при этом не урезает.
    #[test]
    fn the_cursor_still_draws_at_the_saturation_point_outside_the_frame() {
        let (_, rect) = cursor_blit(&picture(32, 32), (-1, 10), (800, 600)).expect("visible");
        assert_eq!(rect, [0, 10, 32, 42]);
        let (_, rect) = cursor_blit(&picture(32, 32), (-1, -1), (800, 600)).expect("visible");
        assert_eq!(rect, [0, 0, 32, 32]);
        // ...а на ДАЛЬНЕЙ точке насыщения `w' = min(W - W, 32) = 0`, и оригинал не рисует ничего: это его собственная арифметика, а не отказ порта.
        assert_eq!(cursor_blit(&picture(32, 32), (800, 300), (800, 600)), None);
    }

    /// Строки подсказки едут за мышью на смещениях СВОЕЙ строки таблицы, и позиция мыши для них не зажимается в ноль — в отличие от картинки.
    #[test]
    fn hint_lines_ride_the_mouse_on_their_own_rows_offsets() {
        let picture = picture(32, 32); // text_xy = (0,-10) (32,16) (0,42) (32,42)
        assert_eq!(
            hint_line_positions(&picture, (100, 200)),
            [(100, 190), (132, 216), (100, 242), (132, 242)]
        );
        // Отрицательная позиция проходит как есть: `0x47ACF4` складывает с НЕЗАЖАТОЙ мышью.
        assert_eq!(hint_line_positions(&picture, (-1, -1))[0], (-1, -11));
        // Другая картинка — другие смещения: у `CT_CANATTACK` подсказки идут столбиком.
        let mut attack = picture;
        attack.text_offsets = [(34, 29), (34, 42), (34, 54), (34, 66)];
        assert_eq!(
            hint_line_positions(&attack, (10, 20)),
            [(44, 49), (44, 62), (44, 74), (44, 86)]
        );
    }

    /// Вся проведённая цепочка от конца до конца на собственном тексте поставочной таблицы: вид → строка → путь → прямоугольник.
    #[test]
    fn cursor_chain_from_kind_to_rectangle() {
        const SHIPPED: &[u8] = b"name\tx\ty\twidth\theight\timage\ttext_xy_1\ttext_xy_2\ttext_xy_3\ttext_xy_4\tfont\ttext_size\r\n\
CT_NORMAL\t1\t1\t32\t32\tnormalcursor\t0,-10\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_CANMOVE\t1\t1\t48\t48\tcanmovecursor\t30,26\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n\
   CT_CANNOTMOVE\t1\t1\t48\t48\tcannotmovecursor\t30,26\t32,16\t0,42\t32,42\tmila_s\t300,30\r\n";
        let table = CursorTable::parse(SHIPPED).expect("parses");
        // Вид 9 (`CannotMove`, универсальный отказ) — строка 2 файла.
        let row = table.for_kind(CursorKind::CannotMove).expect("row 2");
        assert_eq!(row.name, "CT_CANNOTMOVE");
        let (path, rect) = cursor_blit(row, (40, 50), (640, 480)).expect("visible");
        assert_eq!(path, "pictures/interface/Cursors/cannotmovecursor.tga");
        assert_eq!(rect, [40, 50, 88, 98]);
    }
}
