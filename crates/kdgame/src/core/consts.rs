//! Общие числа, которые раньше были продублированы в нескольких слоях. Каждое — одно определение
//! с пометкой источника; верхние слои ссылаются сюда, а не повторяют литерал.

/// «Бесконечность» оригинала: `float` `1e10` в одной ячейке `.rdata` `{ДИЗ VA 0x683360}`
/// (байты `0x501502F9`). Её читают зажим радиуса разброса (`sub_5273C0`, `sub_527310`), зажим урона
/// (`sub_584750`, `0x584950: movss xmm1, [0x683360]`) и начальное «ближайшее» луча кандидата
/// отклонения (`sub_51FFD0`, `0x520063: movss xmm0, [0x683360]`).
pub const FLOAT_CEILING: f32 = 1.0e10;

/// Ширина логического холста меню и экранов: `{ДИЗ sub_46BCE0}` фиксирует режим 800×600, других
/// разрешений у оригинала нет. В этом кадре мерены все пиксельные константы интерфейса.
pub const CANVAS_WIDTH: u32 = 800;

/// Высота логического холста: `{ДИЗ sub_46BCE0}`, см. [`CANVAS_WIDTH`].
pub const CANVAS_HEIGHT: u32 = 600;

/// Холст `(ширина, высота)` одним значением: [`CANVAS_WIDTH`] × [`CANVAS_HEIGHT`].
pub const CANVAS_SIZE: (u32, u32) = (CANVAS_WIDTH, CANVAS_HEIGHT);

/// Наибольшее значение 8-битного канала цвета: делитель перевода байта в долю `[0, 1]`.
pub const BYTE_CHANNEL_MAX: f32 = 255.0;

/// Канал цвета `0..=255` → доля `[0, 1]`: `f32::from(byte) / 255.0`, тот же порядок операций,
/// что у литерального деления, поэтому результат совпадает до бита.
#[must_use]
pub fn byte_to_unit(byte: u8) -> f32 {
    f32::from(byte) / BYTE_CHANNEL_MAX
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ceiling_is_the_rdata_bits() {
        assert_eq!(FLOAT_CEILING.to_bits(), 0x5015_02F9);
    }

    /// Замены литералов `2π` на `TAU` не меняют битов: `6.2831855f` (`0x40C90FDB`) и восемь байт
    /// `0x6849F8` (`6.2831854820251465`, тот же `float`, расширенный до `double`).
    #[test]
    fn tau_replacements_keep_the_bits() {
        assert_eq!(std::f32::consts::TAU.to_bits(), 0x40C9_0FDB);
        assert_eq!(
            (std::f32::consts::TAU as f64).to_bits(),
            0x4019_21FB_6000_0000
        );
    }

    #[test]
    fn byte_to_unit_matches_the_literal_division() {
        for b in 0..=255u8 {
            assert_eq!(byte_to_unit(b).to_bits(), (b as f32 / 255.0).to_bits());
        }
    }
}
