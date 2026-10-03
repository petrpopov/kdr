//! Даунсэмплер mip-уровней RGBA8, повторяющий собственный генератор оригинала. Чистый Rust без внешней зависимости: ради бокс-фильтра такого размера новая зависимость запрещена правилами кодовой базы.
//! Факты с ДИЗАССЕМБЛЕРА (не Hex-Rays): `sub_4F59E0` (`0x4F59E0`) — цикл 32-битного даунсэмплинга; суммирует ровно четыре выборки на выходной тексель и делит `shr acc, 2` (`0x004f5be4`, `0x004f5bec`, `0x004f5bf4`, `0x004f5c06`) — голый сдвиг БЕЗ добавки `+2`, то есть усечение к нулю, а не округление; все каналы, включая альфу, идут по одному коду, особой ветки альфы нет.
//! Окно ВСЕГДА ровно 2×2: внутренний счётчик `[ebp+var_44]` равен `2`, каждая итерация читает `[edi]` (строка 0) и `[esi] = src + pitch` (строка 1). При НЕЧЁТНОМ размере источника последний столбец/строка идут тем же кодом с обнулённым шагом (`mov [ebp+var_14], 0` на `0x004f5c58` для шага пикселя, `mov ebx, esi` на `0x004f5ca4` для строки), так что краевой тексель усредняется САМ С СОБОЙ, а окно не расширяется.
//! `sub_4F5870` (`0x4F5870`) задаёт размер приёмника `(w + 1) >> 1` / `(h + 1) >> 1` (`test al, 1` / `inc` / `sar 1`): деление пополам округляет ВВЕРХ.
//! `sub_4BF530` (`0x4BF530`) пишет `dwMipMapCount = ceil(log2(min(w, h)))`: грузит `edi = min(w, h)` и делает `inc edx`, пока `(1 << edx) < edi`. Счётчик включает базовый уровень, так что у 256×256 восемь уровней (256, 128, …, 2) и 1×1 НЕ создаётся никогда. При `min(w, h) <= 1` счётчик остаётся `0`, ни `DDSD_MIPMAPCOUNT`, ни `DDSCAPS_MIPMAP` не ставятся — mip-уровней нет вовсе.
//! Для справки, порт не использует: 8-битный путь `sub_4F5970` берёт каждый второй пиксель каждой второй строки БЕЗ усреднения (ближайший), потому что усреднять индексы палитры бессмысленно. Порт декодирует всё в RGBA8, поэтому применим только 32-битный путь — палитровой ветки тут искать не надо.
//! Гамма-пространство, не линейное: все текстуры уровня идут по не-sRGB байтовому пути (оригинал — D3D7 с фиксированным конвейером, смешивающий 8-битные байты кадра и текстур напрямую, линейной стадии там нет). Генератор оригинала усредняет сырые байты целыми сложениями и сдвигом, поэтому и этот: без линеаризации, без перестановки каналов, альфа — как цветовые каналы.

/// Один дополнительный сгенерированный mip-уровень: `width`/`height` уже вдвое меньше (округление ВВЕРХ, как делает `sub_4F5870` @ `0x4F5870`) исходного, а `rgba` плотно упакован, строки сверху вниз, тот же макет, что у [`super::assets::DecodedTexture::rgba`].
pub(crate) struct GeneratedMip {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Строит цепочку mip-уровней, которую создал бы оригинал для этого базового уровня, повторным даунсэмплом 2×2. Возвращает только уровни ПОСЛЕ базового — та же форма «дополнительные уровни сверх нулевого», что у [`super::assets::DecodedTexture::shipped_mips`] и [`super::dds::decode_mip_chain`], чтобы загрузка текстуры в `gpu.rs` не различала сгенерированную и поставочную цепочки.
///
/// Длина цепочки — оригинальная, и она кончается на 2, а не на 1×1. `sub_4BF530` @ `0x4BF530` пишет `dwMipMapCount = ceil(log2(min(w, h)))` (`edi = min(w, h)`, `inc edx` пока `(1 << edx) < edi`). `dwMipMapCount` в DirectDraw включает базовый уровень, а функция возвращает всё КРОМЕ базового — то есть `ceil(log2(min(w, h))) - 1` уровней. Деление округляет вверх, поэтому это ровно «делить, пока меньшая сторона не дойдёт до 2» — цикл ниже. Примеры, совпадающие с поверхностями оригинала:
///
/// | base      | `dwMipMapCount` (with base) | returned here | smallest level |
/// |-----------|-----------------------------|---------------|----------------|
/// | 512x512   | 9                           | 8             | 2x2            |
/// | 256x256   | 8                           | 7             | 2x2            |
/// | 64x64     | 6                           | 5             | 2x2            |
/// | 256x64    | 6                           | 5             | 8x2            |
///
/// База с `min(w, h) <= 1` не получает mip-уровней вовсе (счётчик оригинала остаётся `0`, `DDSD_MIPMAPCOUNT` и `DDSCAPS_MIPMAP` не ставятся); то же условие цикла покрывает случай без особой ветки.
///
/// `width`/`height` должны сходиться с `rgba.len() == width * height * 4`.
pub(crate) fn generate_mip_chain(width: u32, height: u32, rgba: &[u8]) -> Vec<GeneratedMip> {
    let mut levels = Vec::new();
    let mut current_width = width;
    let mut current_height = height;
    let mut current_rgba: Vec<u8> = rgba.to_vec();
    while current_width.min(current_height) > 2 {
        let (next_width, next_height, next_rgba) =
            downsample_rgba8(current_width, current_height, &current_rgba);
        current_width = next_width;
        current_height = next_height;
        current_rgba = next_rgba;
        levels.push(GeneratedMip {
            width: current_width,
            height: current_height,
            rgba: current_rgba.clone(),
        });
    }
    levels
}

/// Один шаг даунсэмплинга, в точности `sub_4F59E0` @ `0x4F59E0` (32-битный путь).
///
/// - Размер приёмника — `(w + 1) >> 1` на `(h + 1) >> 1`: деление ОКРУГЛЯЕТ ВВЕРХ (`sub_4F5870` @ `0x4F5870`: `test al, 1` / `inc` / `sar 1`).
/// - Каждый выходной тексель усредняет ровно ЧЕТЫРЕ выборки: `row0[x]`, `row1[x]`, `row0[x+1]`, `row1[x+1]`; окно не расширяется. При нечётной ширине/высоте хвостовой столбец/строка идут тем же кодом с обнулённым шагом (`0x004f5c58` обнуляет шаг пикселя, `0x004f5ca4` возвращает вторую строку на первую), так что краевой тексель усредняется САМ С СОБОЙ.
/// - Деление — `shr acc, 2` (`0x004f5be4` и соседи): целое УСЕЧЕНИЕ без добавки `+2`. Все четыре канала, включая альфу, идут по одному коду.
pub(crate) fn downsample_rgba8(width: u32, height: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    debug_assert_eq!(rgba.len(), (width as usize) * (height as usize) * 4);
    let next_width = width.div_ceil(2).max(1);
    let next_height = height.div_ceil(2).max(1);
    let mut next = vec![0u8; (next_width as usize) * (next_height as usize) * 4];
    for out_y in 0..next_height {
        let (y0, y1) = source_pair(out_y, height);
        for out_x in 0..next_width {
            let (x0, x1) = source_pair(out_x, width);
            let out_index = (((out_y * next_width) + out_x) * 4) as usize;
            for channel in 0..4u32 {
                let sum = u32::from(texel(rgba, width, x0, y0, channel))
                    + u32::from(texel(rgba, width, x1, y0, channel))
                    + u32::from(texel(rgba, width, x0, y1, channel))
                    + u32::from(texel(rgba, width, x1, y1, channel));
                next[out_index + channel as usize] = (sum >> 2) as u8;
            }
        }
    }
    (next_width, next_height, next)
}

/// Два индекса источника, которые выходной индекс `out` читает по одной оси: `2*out` и `2*out + 1`, кроме хвостового индекса нечётного `source_size`, где второй зажимается обратно на первый — обнулённый шаг оригинала (`0x004f5c58` / `0x004f5ca4`): краевой тексель усредняется с собой, окно не расширяется. Всегда `out < ceil(source_size / 2)`, поэтому `2*out` в диапазоне.
fn source_pair(out: u32, source_size: u32) -> (u32, u32) {
    let first = out * 2;
    (first, (first + 1).min(source_size.saturating_sub(1)))
}

fn texel(rgba: &[u8], width: u32, x: u32, y: u32, channel: u32) -> u8 {
    rgba[(((y * width) + x) * 4 + channel) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn averages_a_flat_2x2_block_into_one_texel() {
        let rgba = vec![
            10, 20, 30, 40, // (0,0)
            30, 40, 50, 60, // (1,0)
            50, 60, 70, 80, // (0,1)
            70, 80, 90, 100, // (1,1)
        ];
        let (width, height, out) = downsample_rgba8(2, 2, &rgba);
        assert_eq!((width, height), (1, 1));
        // Среднее каждого канала: (10+30+50+70)/4 = 40, (20+40+60+80)/4 = 50 и т.д.
        assert_eq!(out, vec![40, 50, 60, 70]);
    }

    /// `sub_4F59E0` делит четырёхвыборочный аккумулятор голым `shr acc, 2` (`0x004f5be4`, `0x004f5bec`, `0x004f5bf4`, `0x004f5c06`) — без предварительного `+2`, результат усекается.
    #[test]
    fn truncates_rather_than_rounding() {
        // Сумма = 1 + 1 + 1 + 0 = 3; `3 >> 2` — 0. Округляющий к ближайшему генератор сказал бы 1.
        let rgba = vec![1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0];
        let (_, _, out) = downsample_rgba8(2, 2, &rgba);
        assert_eq!(out[0], 0);
        // ...и смещение односторонне: 3 из 4 выборок по 255 дают 191, а не 192.
        let rgba = vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0];
        let (_, _, out) = downsample_rgba8(2, 2, &rgba);
        assert_eq!(out[0], 191);
    }

    /// Нечётный размер НЕ расширяет окно (внутренний счётчик `sub_4F59E0` — жёсткое `2`): хвостовой столбец идёт с обнулённым шагом пикселя (`0x004f5c58`) и усредняется сам с собой, а приёмник на тексель ШИРЕ, чем дало бы деление с отбрасыванием (`test al, 1` / `inc` / `sar 1` у `sub_4F5870`).
    #[test]
    fn an_odd_dimension_duplicates_its_edge_texel_instead_of_widening_the_window() {
        let rgba = vec![
            0, 0, 0, 255, // x=0
            100, 100, 100, 255, // x=1
            200, 200, 200, 255, // x=2 (the trailing column: averaged with itself)
        ];
        let (width, height, out) = downsample_rgba8(3, 1, &rgba);
        // Деление с округлением ВВЕРХ: 3 -> 2, а не 3 -> 1.
        assert_eq!((width, height), (2, 1));
        // Тексель 0 читает столбцы {0, 1} по два раза (строка тоже дублируется, высота нечётна): (0 + 0 + 100 + 100) >> 2 = 50. Фильтр «покрыть весь прямоугольник» сказал бы 100.
        assert_eq!(out[0], 50);
        // Тексель 1 читает столбец 2 четыре раза — край продублирован, а не смешан ни с чем.
        assert_eq!(out[4], 200);
        assert_eq!(out[3], 255); // alpha goes through the same code, all texels opaque
    }

    /// 5×1: приёмник шириной 3 (`(5 + 1) >> 1`), первые два текселя — обычные блоки 2×2, а третий — продублированный край, а не пропорциональное разбиение, свернувшее бы остаточный столбец в более широкое окно.
    #[test]
    fn a_five_wide_source_produces_three_texels_the_last_of_them_the_duplicated_edge() {
        let rgba: Vec<u8> = (0..5).flat_map(|x: u8| [x * 10, 0, 0, 255]).collect();
        let (width, height, out) = downsample_rgba8(5, 1, &rgba);
        assert_eq!((width, height), (3, 1));
        assert_eq!(out[0], 5); // columns {0, 1}: (0 + 0 + 10 + 10) >> 2 = 5
        assert_eq!(out[4], 25); // columns {2, 3}: (20 + 20 + 30 + 30) >> 2 = 25
        assert_eq!(out[8], 40); // column 4 alone, averaged with itself
    }

    /// `sub_4BF530` @ `0x4BF530` пишет `dwMipMapCount = ceil(log2(min(w, h)))` ВКЛЮЧАЯ базовый уровень, поэтому цепочка кончается на 2, а не на 1×1, и функция (без базового) возвращает на один меньше. Четыре случая — те, что разобраны вручную в доке [`generate_mip_chain`].
    #[test]
    fn the_chain_is_the_originals_length_and_stops_at_two_never_reaching_one_by_one() {
        for (width, height, expected_extra, smallest) in [
            (512u32, 512u32, 8usize, (2u32, 2u32)),
            (256, 256, 7, (2, 2)),
            (64, 64, 5, (2, 2)),
            (256, 64, 5, (8, 2)),
        ] {
            let rgba = vec![128u8; (width as usize) * (height as usize) * 4];
            let levels = generate_mip_chain(width, height, &rgba);
            assert_eq!(
                levels.len(),
                expected_extra,
                "{width}x{height}: total levels including the base must be \
                 ceil(log2(min(w, h))) = {}",
                expected_extra + 1
            );
            let last = levels
                .last()
                .expect("every case here has at least one level");
            assert_eq!((last.width, last.height), smallest);
            assert!(
                !levels
                    .iter()
                    .any(|level| level.width == 1 || level.height == 1),
                "{width}x{height}: the original never creates a level with a side of 1"
            );
            // Одноцветный источник должен остаться тем же цветом на каждом сгенерированном уровне — фильтр не вносит дрейфа на ровном входе (и усечение тоже: ровные 128 дают 512, а `512 >> 2` — ровно 128).
            for level in &levels {
                assert!(level.rgba.iter().all(|&byte| byte == 128));
            }
        }
    }

    #[test]
    fn a_four_by_four_base_generates_only_the_two_by_two_level() {
        let rgba = vec![128u8; 4 * 4 * 4];
        let levels = generate_mip_chain(4, 4, &rgba);
        assert_eq!(levels.len(), 1); // 4x4 -> 2x2, and that is where the original stops
        assert_eq!((levels[0].width, levels[0].height), (2, 2));
    }

    /// Счётчик `sub_4BF530` остаётся `0` при `min(w, h) <= 1`, и тогда ни `DDSD_MIPMAPCOUNT`, ни `DDSCAPS_MIPMAP` не ставятся: mip-уровней нет вовсе, как бы длинна ни была другая сторона.
    #[test]
    fn a_base_with_a_side_of_one_generates_no_levels_however_wide_it_is() {
        assert!(generate_mip_chain(1, 1, &[1, 2, 3, 4]).is_empty());
        let rgba = vec![9u8; 256 * 4];
        assert!(generate_mip_chain(256, 1, &rgba).is_empty());
        assert!(generate_mip_chain(1, 256, &rgba).is_empty());
        // 2 — пол цепочки, а не уровень, который ещё порождает дочерний.
        let rgba = vec![9u8; 256 * 2 * 4];
        assert!(generate_mip_chain(256, 2, &rgba).is_empty());
    }

    #[test]
    fn a_non_power_of_two_chain_halves_by_rounding_up_and_stops_at_two() {
        // 3×5 даёт нечётные размеры на ОБЕИХ осях: 3 -> 2 и 5 -> 3, и `min` сразу доходит до 2.
        let rgba = vec![7u8; 3 * 5 * 4];
        let levels = generate_mip_chain(3, 5, &rgba);
        assert_eq!(levels.len(), 1);
        assert_eq!((levels[0].width, levels[0].height), (2, 3));
        // 9×9: 9 -> 5 -> 3 -> 2, то есть ceil(log2(9)) = 4 уровня с базовым.
        let rgba = vec![7u8; 9 * 9 * 4];
        let levels = generate_mip_chain(9, 9, &rgba);
        let sizes: Vec<(u32, u32)> = levels.iter().map(|l| (l.width, l.height)).collect();
        assert_eq!(sizes, vec![(5, 5), (3, 3), (2, 2)]);
    }

    /// Мелкая шахматка в 1 тексель при даунсэмплинге обязана дать ровный средний серый, а не уйти к краю — учебная проверка бокс-фильтра, которую обязан пройти любой генератор, и именно на такой картине ошибся бы неверное окно 2×2 (например, дважды берущее один угол).
    #[test]
    fn a_fine_checkerboard_downsamples_to_flat_mid_grey() {
        let size = 8u32;
        let mut rgba = vec![0u8; (size * size * 4) as usize];
        for y in 0..size {
            for x in 0..size {
                let white = (x + y).is_multiple_of(2);
                let value = if white { 255 } else { 0 };
                let index = (((y * size) + x) * 4) as usize;
                rgba[index..index + 4].copy_from_slice(&[value, value, value, 255]);
            }
        }
        let (width, height, out) = downsample_rgba8(size, size, &rgba);
        assert_eq!((width, height), (4, 4));
        // Каждый блок 2×2 исходника держит ровно два чёрных (0) и два белых (255) текселя: сумма 510, и оригинал делит `shr acc, 2` (усечение), поэтому здесь ровно 127 — на единицу ниже округления к ближайшему 128, а не просто «близко к» среднему серому. Альфа ровно 255, так что `1020 >> 2` оставляет её 255: усечение кусается лишь там, где четыре выборки не делятся нацело.
        for pixel in out.chunks_exact(4) {
            assert_eq!(pixel, [127, 127, 127, 255]);
        }
    }

    /// Резкое деление пополам на чёрное и белое должно дать ТОТ ЖЕ резкий раздел, а не размыться в ровную серую полосу — так вышло бы, если бы окно покрытия бокс-фильтра молча охватывало больше одного вычисляемого выходного текселя (например, сдвиг `source_range` на единицу через всю строку вместо своей доли).
    #[test]
    fn a_half_black_half_white_split_stays_a_split_not_a_blur() {
        let (width, height) = (8u32, 4u32);
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let value = if x < width / 2 { 0 } else { 255 };
                let index = (((y * width) + x) * 4) as usize;
                rgba[index..index + 4].copy_from_slice(&[value, value, value, 255]);
            }
        }
        let (out_width, out_height, out) = downsample_rgba8(width, height, &rgba);
        assert_eq!((out_width, out_height), (4, 2));
        for row in 0..out_height {
            for col in 0..out_width {
                let index = (((row * out_width) + col) * 4) as usize;
                let expected = if col < out_width / 2 { 0 } else { 255 };
                assert_eq!(
                    &out[index..index + 4],
                    [expected, expected, expected, 255],
                    "col {col} row {row} must stay on its own side of the split"
                );
            }
        }
    }
}
