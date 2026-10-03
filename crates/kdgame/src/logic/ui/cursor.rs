//! **Собственный курсор порта** ≙ `CMouse` (`kdgame.exe`): позиция живёт в ИГРЕ, а не в оконной
//! системе.
//!
//! Курсор оригинала — `CMouse+0x10`/`+0x14` (снимок `dword_70DA40`/`dword_70DA44`): опрос копит
//! ОТНОСИТЕЛЬНЫЕ счётчики DirectInput и зажимает в прямоугольник:
//!
//! ```text
//! 0x4AD1AA  movss  xmm3, [edi+0xC]     ; system.input.sensitivity, дефолт 1.7
//! 0x4AD1B7  mulss  xmm1, xmm3          ; счётчик * чувствительность
//! 0x4AD1F3  addss  xmm2, xmm1          ; x += это
//! 0x4AD202  comiss / cmovbe ...        ; x = min(max(x, [+0x54]), [+0x5C])
//! ```
//!
//! Границы ставит `sub_4AD600(minX, minY, maxX, maxY)` ([ДИЗ] `0x4AD614..0x4AD62B`, вызов
//! `0x46AE56`: `push -1; push -1; push width; push height`): курсор ходит по **`[-1, W] × [-1,
//! H]`**.
//!
//! # Зачем это порту
//!
//! Краевой скролл: `x < 2.0` (`0x682300`) слева и `x > width - 3` (`sub eax, 3` на `0x403094`)
//! справа; диапазон шире экрана на единицу с каждой стороны, поэтому обе полосы ровно `3.0` px, и
//! **обе точки насыщения (`-1` и `W`) ВНУТРИ полосы**: мышь за край «прилипает». ОС-указатель за
//! окном замирал внутри окна, полосы `[-1, 2)` не было.
//!
//! Старт — центр (дизассемблер): сразу за `sub_4AD600` `sub_46AE20` зовёт `sub_4AD640(width >> 1,
//! height >> 1)` (`0x46AE61..0x46AE79`; `sub_4AD640` кладёт их в `+0x10`/`+0x14`, `cvtdq2ps`
//! `0x4AD651..0x4AD670`).
//!
//! # Чего здесь НЕТ
//!
//! * заморозки при орбите: оригинал её делает (`0x402E4A` пишет `CMouse+0x64`, опрос `0x4AD1D8`
//!   пропускает обновление), порт однажды перенёс и сломал ходьбу (`d739170`); заморозка — поверх
//!   этого модуля, предупреждение у обработчика события в `crate::level::scene`;
//! * отрисовки ([`crate::level::cursor_draw`], `sub_47AB80`) и чувствительности (множитель
//!   `CMouse+0xC` применяет вызывающий: одно произведение идёт и в позицию, и в дельту камеры).
//!
//! Голдены: `oracle/gold/cursor_bounds.tsv`, `cursor_center.tsv`, `cursor_clamp_x.tsv`,
//! `cursor_clamp_y.tsv` (`tools/gen_gold_cursor.py`, `crates/kdgame/tests/oracle_cursor.rs`).

/// Нижняя граница обеих осей: `0x46AE56` (`push -1; push -1`).
///
/// ⛔ Не `0.0`. С нулём левая полоса краевого скролла сузилась бы с трёх пикселей до двух, а точка насыщения выехала бы из неё: вернулась бы ровно та жалоба, ради которой модуль заведён.
pub const CURSOR_MIN: f32 = -1.0;

/// Прямоугольник, по которому ходит курсор, для кадра `width × height`: `(min_x, min_y, max_x, max_y)` ≙ `sub_4AD600(-1, -1, width, height)`.
///
/// Верхняя граница — САМ размер, а не `размер - 1`: курсор оригинала вправе встать на `W` и на `H`.
#[must_use]
pub fn bounds(size: (f32, f32)) -> (f32, f32, f32, f32) {
    (CURSOR_MIN, CURSOR_MIN, size.0, size.1)
}

/// Одна ось зажима ≙ пара `comiss`/`cmovbe` из `0x4AD202..0x4AD25E`.
///
/// Через `partial_cmp`, а не `f32::clamp`, чтобы совпасть с `cmovbe` и на НЕУПОРЯДОЧЕННОМ сравнении: `comiss` с NaN ставит `CF=ZF=1`, то есть «ниже или равно» срабатывает и значение проходит дальше; граница берётся ТОЛЬКО на строгом «больше». `f32::clamp` там вернул бы границу, а на NaN ещё и паникует.
#[must_use]
pub fn clamp_axis(value: f32, low: f32, high: f32) -> f32 {
    use std::cmp::Ordering;
    let value = match low.partial_cmp(&value) {
        Some(Ordering::Greater) => low,
        _ => value,
    };
    match value.partial_cmp(&high) {
        Some(Ordering::Greater) => high,
        _ => value,
    }
}

/// Обе оси разом.
#[must_use]
pub fn clamp(position: (f32, f32), size: (f32, f32)) -> (f32, f32) {
    let (min_x, min_y, max_x, max_y) = bounds(size);
    (
        clamp_axis(position.0, min_x, max_x),
        clamp_axis(position.1, min_y, max_y),
    )
}

/// Один шаг курсора: `позиция += уже домноженная на чувствительность дельта`, затем зажим.
///
/// `scaled` — `xmm1` оригинала, то есть `счётчик устройства * CMouse+0xC` (`0x4AD1B7`). Умножение делает вызывающий: то же произведение уходит и в кадровую дельту камеры (`CMouse+0x18`, `0x4AD1BF`), и сюда.
///
/// Оригинал обрабатывает оси РАЗДЕЛЬНО (по событию `DIMOFS_X`, `0x4AD1A1`, и `DIMOFS_Y`, `0x4AD267`), но каждая ветка всё равно зажимает ОБЕ оси, а вторую не двигает (`mulss xmm3, 0` на `0x4AD1C7`/`0x4AD278`). Поэтому «сложить обе дельты и зажать обе оси» — не упрощение, а то же самое: оси независимы.
#[must_use]
pub fn advance(position: (f32, f32), scaled: (f32, f32), size: (f32, f32)) -> (f32, f32) {
    clamp((position.0 + scaled.0, position.1 + scaled.1), size)
}

/// Стартовая позиция ≙ `sub_4AD640(width >> 1, height >> 1)` (`0x46AE6C`/`0x46AE74`: `sar eax, 1`, то есть ЦЕЛОЧИСЛЕННАЯ половина, и только потом `cvtdq2ps`).
#[must_use]
pub fn center(size: (u32, u32)) -> (f32, f32) {
    ((size.0 >> 1) as f32, (size.1 >> 1) as f32)
}

/// Стоит ли курсор на границе зажима: то, что `sub_48DE70` (`0x48DE96..0x48DEE8`) проверяет ТОЧНЫМ равенством с `-1.0` (`0x682C7C`), с шириной и с высотой, прежде чем вернуть системный указатель на край окна.
///
/// Порт эту проверку для `SetCursorPos` не использует (`crate::level::scene::GameScene::cursor_mode`: на всех платформах `winit` есть настоящий замок указателя, которого у Win32 не было), но держит её как единственное честное определение «курсор упёрся»: на нём стоит тест насыщения.
#[must_use]
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn at_edge(position: (f32, f32), size: (f32, f32)) -> bool {
    let (min_x, min_y, max_x, max_y) = bounds(size);
    position.0 == min_x || position.1 == min_y || position.0 == max_x || position.1 == max_y
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (800.0, 600.0);

    /// Диапазон `[-1, W]`, а НЕ `[0, W-1]`. Самая дорогая строка модуля: полоса краевого скролла (`x < 2.0`) держится ровно на ней.
    #[test]
    fn the_cursor_walks_one_pixel_outside_the_frame_on_every_side() {
        assert_eq!(bounds(SIZE), (-1.0, -1.0, 800.0, 600.0));
        assert_eq!(clamp((-1000.0, -1000.0), SIZE), (-1.0, -1.0));
        assert_eq!(clamp((1000.0, 1000.0), SIZE), (800.0, 600.0));
        assert_eq!(clamp((0.0, 0.0), SIZE), (0.0, 0.0));
    }

    /// Насыщение: сколько ни веди дальше, позиция стоит на `-1`, а `-1 < 2.0`, то есть краевой скролл срабатывает кадр за кадром.
    #[test]
    fn pushing_past_the_edge_saturates_instead_of_leaving_the_margin() {
        let mut position = (400.0, 300.0);
        for _ in 0..100 {
            position = advance(position, (-17.0, 0.0), SIZE);
        }
        assert_eq!(position.0, -1.0);
        assert!(at_edge(position, SIZE));
        assert!(
            position.0 < crate::logic::camera_input::edge_scroll_near_margin(SIZE.0),
            "точка насыщения обязана лежать ВНУТРИ полосы краевого скролла"
        );
        // ...и с другой стороны тоже.
        for _ in 0..200 {
            position = advance(position, (17.0, 0.0), SIZE);
        }
        assert_eq!(position.0, 800.0);
        assert!(position.0 > SIZE.0 - crate::logic::camera_input::edge_scroll_far_margin(SIZE.0));
    }

    /// Ось, по которой не двигали, всё равно ЗАЖИМАЕТСЯ, как в обеих ветках оригинала.
    #[test]
    fn the_idle_axis_is_still_clamped() {
        assert_eq!(advance((10.0, 5000.0), (1.0, 0.0), SIZE), (11.0, 600.0));
    }

    /// Стартовая позиция — целочисленная половина кадра.
    #[test]
    fn the_cursor_starts_in_the_middle_of_the_frame() {
        assert_eq!(center((800, 600)), (400.0, 300.0));
        assert_eq!(center((641, 481)), (320.0, 240.0));
    }
}
