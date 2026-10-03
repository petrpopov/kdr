//! **Подпись над головой** — показывается, пока держат `Tab`. Не подсказка у курсора
//! ([`crate::level::cursor_draw`]): другой шрифт, место и свои три цвета по фракции (в курсорном
//! тракте их нет).
//!
//! ```text
//! sub_4034F0 ("game.render")
//!   -> IWorld()->слот5 = sub_408D00
//!        -> sub_401950(ParadiseWorld+604)      ; вектор сущностей + два байта флагов
//!             if (флаг Tab) e->слот21()        ; sub_443F20 -- ПОДПИСЬ
//!             if (флаг L)   e->слот22()        ; sub_443FA0 -- конус обзора
//! ```
//!
//! Флаги пишет `sub_547CC0(вид, вкл)`: `Tab` — вид `1` (байт `+12`), `L` — вид `0` (`+13`), по
//! УДЕРЖАНИЮ. `sub_443F20` не рисует: кладёт пару «точка мира + виджет» в очередь на
//! [`QUEUE_LIMIT`] (`sub_45B010`), `sub_45B0F0` опустошает — проецирует разом ([`project`]) и
//! ставит виджет по [`place`]. Конуса обзора (`L`, слот 22) здесь нет: отдельный оверлей
//! (трёхмерная дуга материалом `purewhite`).

use glam::{Mat4, Vec3};

/// Шрифт подписи: `sub_45AD90` строит `elText` и тут же зовёт `sub_48DB20(w, "tip")`, то есть кладёт в поле имени гарнитуры (`elText+372`) литерал `tip`. `[ДАН]` `Fonts/tip.mlf` в поставке есть.
pub const FONT: &str = "tip";

/// На сколько подпись поднята над местом тела — `sub_443F20`: `v5 = позиция.z + 1.0`. Метр, тот же, каким `sub_530660` поднимает точку наведения камеры.
pub const HEIGHT_METRES: f32 = 1.0;

/// Сколько подписей помещается в кадр: `sub_45B010` бросает `CasusImprovisus`, когда счётчик `dword_70C768` дошёл до `128`. Порт не бросает исключение, а перестаёт добавлять: падать на людной карте хуже, чем не дорисовать сто двадцать девятую подпись.
pub const QUEUE_LIMIT: usize = 128;

/// Цвет подписи СВОЕГО — `0x00FF00`. `[ПСК]` `sub_547EE0`: `if (sub_516670(e) == 4) цвет = 65280`.
pub const OWN: u32 = 0x0000_FF00;

/// Цвет подписи ВРАЖДЕБНОГО — `0xFF0000`. Ветка `sub_576130(e) == 1`.
pub const HOSTILE: u32 = 0x00FF_0000;

/// Цвет подписи всех остальных — `0xFFFF00`, жёлтый. Ветка `sub_576130(e) != 1`, то есть и нейтралы (`0`), и союзники (`2`).
pub const OTHER: u32 = 0x00FF_FF00;

/// **Таблица «фракция → цвет»**, три ветки `sub_547EE0` (`0x547EE0`):
///
/// ```c
/// if ( sub_516670(e) == 4 )  цвет = 65280;                              // своя сторона
/// else { sub_576080();
///        цвет = sub_576130(e) != 1 ? 16776960 : 16711680; }             // не враг / враг
/// e->слот20( sub_52B5B0(sub_5B23E0(e)), цвет );
/// ```
///
/// `sub_576130` — отношение к фракции `player`: `0` нейтрал, `1` враг, `2` союзник
/// ([`crate::logic::alignment::Relation::code`]). «Свой» стоит ПЕРВЫМ: боец игрока зелёный
/// независимо от таблицы отношений.
#[must_use]
pub fn colour(own_side: bool, hostile: bool) -> u32 {
    if own_side {
        OWN
    } else if hostile {
        HOSTILE
    } else {
        OTHER
    }
}

/// `sub_4979C0` (`0x4979C0`) — точка мира в пиксель кадра с признаком «не показывать».
///
/// ```text
/// умножение на view*proj и деление на w   (sub_4B6890)
/// x = (x + 1) * ширина * 0.5
/// y = (1 - y) * высота * 0.5
/// if ( x < 0 || y < 0 || x >= ширина || y >= высота || z < 0 || z > 1 )  z = -1.0
/// ```
///
/// `z = -1.0` — «пропустить» (`sub_45B0F0` проверяет его; здесь `None`). Глубина сравнивается с
/// `[0, 1]`, а не `[-1, 1]` у [`glam::Mat4::perspective_rh`] камеры порта
/// ([`crate::level::camera::Camera::projection_matrix`]): обе матрицы (D3D и wgpu) кладут глубину в
/// `[0, 1]`.
#[must_use]
pub fn project(view_projection: &Mat4, point: Vec3, width: i32, height: i32) -> Option<(f32, f32)> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let clip = *view_projection * point.extend(1.0);
    if !(clip.w.is_finite() && clip.w > 0.0) {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    let x = (ndc.x + 1.0) * (width as f32 * 0.5);
    let y = (1.0 - ndc.y) * (height as f32 * 0.5);
    if !(x.is_finite() && y.is_finite() && ndc.z.is_finite()) {
        return None;
    }
    if x < 0.0 || y < 0.0 || x >= width as f32 || y >= height as f32 {
        return None;
    }
    if ndc.z < 0.0 || ndc.z > 1.0 {
        return None;
    }
    Some((x, y))
}

/// Куда встаёт виджет подписи — `sub_45B0F0`:
///
/// ```text
/// виджет->слот4( x - (*(виджет+12) >> 1), y )
/// ```
///
/// `виджет+12` — ШИРИНА: подпись центрируется по горизонтали и НЕ по вертикали (верхний край на
/// спроецированной точке: место тела плюс [`HEIGHT_METRES`]). Сдвиг арифметический вправо: у
/// нечётной ширины подпись уходит на полпикселя влево, как у оригинала.
#[must_use]
pub fn place(x: f32, y: f32, text_width: i32) -> (i32, i32) {
    (x as i32 - (text_width >> 1), y as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ≙ sub_547ee0.
    #[test]
    fn the_three_banner_colours_match_the_original() {
        assert_eq!(colour(true, false), 0x0000_FF00);
        // Ветка «свой» стоит первой — она побеждает даже там, где таблица отношений сказала бы «враг». Проверяется именно порядок, а не значение.
        assert_eq!(colour(true, true), 0x0000_FF00);
        assert_eq!(colour(false, true), 0x00FF_0000);
        assert_eq!(colour(false, false), 0x00FF_FF00);
        // Жёлтый — один на нейтралов и союзников: у оригинала это одна ветка `!= 1`.
        assert_eq!(colour(false, false), OTHER);
    }

    #[test]
    fn the_widget_is_centred_horizontally_and_not_vertically() {
        assert_eq!(place(100.0, 200.0, 40), (80, 200));
        // Нечётная ширина: `>> 1`, а не деление с округлением.
        assert_eq!(place(100.0, 200.0, 41), (80, 200));
        assert_eq!(place(0.0, 0.0, 0), (0, 0));
    }

    /// ≙ sub_4979c0. Проекция и её собственный отказ: центр кадра, углы и то, что за камерой.
    #[test]
    fn banner_projection_reproduces_the_original_including_its_rejections() {
        let view = Mat4::look_to_rh(Vec3::ZERO, Vec3::X, Vec3::Z);
        let proj = Mat4::perspective_rh(std::f32::consts::FRAC_PI_3, 4.0 / 3.0, 0.1, 100.0);
        let vp = proj * view;

        // Точка прямо по взгляду ложится в середину кадра.
        let (x, y) = project(&vp, Vec3::new(10.0, 0.0, 0.0), 800, 600).expect("виден");
        assert!((x - 400.0).abs() < 0.5, "{x}");
        assert!((y - 300.0).abs() < 0.5, "{y}");

        // Выше по миру — ВЫШЕ по кадру: `y = (1 - ndc.y) * h/2`.
        let (_, high) = project(&vp, Vec3::new(10.0, 0.0, 2.0), 800, 600).expect("виден");
        assert!(high < y, "{high} !< {y}");

        // За спиной — ничего: `w <= 0`.
        assert_eq!(project(&vp, Vec3::new(-10.0, 0.0, 0.0), 800, 600), None);
        // Далеко вбок — за кадром по X.
        assert_eq!(project(&vp, Vec3::new(1.0, 100.0, 0.0), 800, 600), None);
        // Ближе ближней плоскости — глубина вне `[0, 1]`.
        assert_eq!(project(&vp, Vec3::new(0.01, 0.0, 0.0), 800, 600), None);
        // Вырожденный кадр не проецируется вовсе.
        assert_eq!(project(&vp, Vec3::new(10.0, 0.0, 0.0), 0, 600), None);
    }
}
