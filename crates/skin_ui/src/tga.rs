//! Minimal true-colour TGA decoder (types 2 and 10, 16/24/32 bpp) → ARGB [`Canvas`].
use crate::raster::Canvas;
use std::fmt;

/// Верхний предел размера декодируемого TGA: самая большая картинка в поставке 4096×4096 (16 777
/// 216 пикселей); 24 Mi пикселей — запас 50%, буфер RGBA не больше 96 MiB.
pub const MAX_TGA_PIXELS: usize = 24 * 1024 * 1024;
pub const MAX_TGA_DECODED_BYTES: usize = MAX_TGA_PIXELS * 4;

#[derive(Debug, PartialEq, Eq)]
pub enum TgaError {
    TooShort,
    Unsupported(u8),
    BadBpp(u8),
    PacketOverrun,
    DimensionsOverflow,
    TooLarge {
        width: u32,
        height: u32,
        max_pixels: usize,
    },
    AllocationFailed {
        requested_bytes: usize,
    },
}

impl fmt::Display for TgaError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => formatter.write_str("truncated TGA"),
            Self::Unsupported(image_type) => write!(formatter, "unsupported TGA type {image_type}"),
            Self::BadBpp(bpp) => write!(formatter, "unsupported TGA pixel depth {bpp}"),
            Self::PacketOverrun => formatter.write_str("TGA RLE packet exceeds image pixels"),
            Self::DimensionsOverflow => {
                formatter.write_str("TGA dimensions overflow host address space")
            }
            Self::TooLarge {
                width,
                height,
                max_pixels,
            } => write!(
                formatter,
                "TGA dimensions {width}x{height} exceed the {max_pixels}-pixel limit"
            ),
            Self::AllocationFailed { requested_bytes } => {
                write!(
                    formatter,
                    "cannot allocate {requested_bytes} bytes for decoded TGA"
                )
            }
        }
    }
}

impl std::error::Error for TgaError {}

/// Размер картинки из заголовка TGA (ширина и высота в пикселях) без разбора пикселей; `None` — файл короче заголовка.
#[must_use]
pub fn header_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let header = bytes.get(..18)?;
    Some((
        u32::from(u16::from_le_bytes([header[12], header[13]])),
        u32::from(u16::from_le_bytes([header[14], header[15]])),
    ))
}

/// Decode an uncompressed (type 2) or RLE (type 10) 16-, 24-, or 32-bpp TGA.
/// Both horizontal and vertical origin bits are applied to the returned top-left
/// canvas. Packet boundaries are deliberately independent of scanline boundaries.
pub fn decode(bytes: &[u8]) -> Result<Canvas, TgaError> {
    if bytes.len() < 18 {
        return Err(TgaError::TooShort);
    }
    let id_len = usize::from(bytes[0]);
    let image_type = bytes[2];
    if image_type != 2 && image_type != 10 {
        return Err(TgaError::Unsupported(image_type));
    }
    let width = u32::from(u16::from_le_bytes([bytes[12], bytes[13]]));
    let height = u32::from(u16::from_le_bytes([bytes[14], bytes[15]]));
    let bpp = bytes[16];
    let descriptor = bytes[17];
    if !matches!(bpp, 16 | 24 | 32) {
        return Err(TgaError::BadBpp(bpp));
    }
    let offset = 18usize.checked_add(id_len).ok_or(TgaError::TooShort)?;
    if offset > bytes.len() {
        return Err(TgaError::TooShort);
    }
    let pixel_count_u64 = u64::from(width)
        .checked_mul(u64::from(height))
        .ok_or(TgaError::DimensionsOverflow)?;
    let decoded_bytes_u64 = pixel_count_u64
        .checked_mul(4)
        .ok_or(TgaError::DimensionsOverflow)?;
    if pixel_count_u64 > MAX_TGA_PIXELS as u64 || decoded_bytes_u64 > MAX_TGA_DECODED_BYTES as u64 {
        return Err(TgaError::TooLarge {
            width,
            height,
            max_pixels: MAX_TGA_PIXELS,
        });
    }
    let pixel_count = usize::try_from(pixel_count_u64).map_err(|_| TgaError::DimensionsOverflow)?;
    let decoded_bytes =
        usize::try_from(decoded_bytes_u64).map_err(|_| TgaError::DimensionsOverflow)?;
    if decoded_bytes
        != pixel_count
            .checked_mul(4)
            .ok_or(TgaError::DimensionsOverflow)?
    {
        return Err(TgaError::DimensionsOverflow);
    }
    let payload = &bytes[offset..];
    let mut pixels = match (image_type, bpp) {
        (2, 16) => decode_raw::<2>(payload, pixel_count, decoded_bytes, raw16)?,
        (2, 24) => decode_raw::<3>(payload, pixel_count, decoded_bytes, bgr24)?,
        (2, _) => decode_raw::<4>(payload, pixel_count, decoded_bytes, bgra32)?,
        (10, 16) => decode_rle(payload, pixel_count, 2, decoded_bytes, raw16)?,
        (10, 24) => decode_rle(payload, pixel_count, 3, decoded_bytes, bgr24)?,
        (10, _) => decode_rle(payload, pixel_count, 4, decoded_bytes, bgra32)?,
        _ => unreachable!("validated TGA image type"),
    };

    if bpp == 16 {
        // Some shipped 16-bpp menu TGAs advertise one attribute bit but store zero in that bit for
        // every pixel. The original renderer treats those images as opaque RGB555, not invisible.
        let alpha_plane_used = descriptor & 0x0F != 0 && pixels.iter().any(|&p| p & 0x8000 != 0);
        for pixel in &mut pixels {
            *pixel = argb1555(*pixel as u16, alpha_plane_used);
        }
    }

    // Пиксели уже в порядке файла; ориентацию применяем перестановкой целых строк.
    let width_px = usize::try_from(width).map_err(|_| TgaError::DimensionsOverflow)?;
    let top_down = descriptor & 0x20 != 0;
    let right_to_left = descriptor & 0x10 != 0;
    if width_px > 0 {
        if right_to_left {
            for row in pixels.chunks_exact_mut(width_px) {
                row.reverse();
            }
        }
        if !top_down {
            flip_rows(&mut pixels, width_px);
        }
    }
    Ok(Canvas {
        w: width,
        h: height,
        px: pixels,
        scale: 1,
    })
}

/// Переворачивает порядок строк на месте (обмен целых строк, memcpy-скорость).
fn flip_rows(pixels: &mut [u32], width: usize) {
    let rows = pixels.len() / width;
    for top in 0..rows / 2 {
        let (head, tail) = pixels.split_at_mut((rows - 1 - top) * width);
        head[top * width..(top + 1) * width].swap_with_slice(&mut tail[..width]);
    }
}

/// Ключ прозрачности 2D-картинок движка — голубой `RGB(0, 255, 255)`, здесь `0xAARRGGBB` с нулевой
/// альфой. **{ДИЗ} ДОКАЗАНО ДИЗАССЕМБЛЕРОМ `0x4BCA70`** (и ещё пять таких врезок: `0x4AD840`,
/// `0x4B9730`, `0x4BC420`, `0x4BC680`, `0x4BDEB0`): оригинал не хранит константу, а СОБИРАЕТ из
/// формата поверхности экрана — ключ не зависит от глубины:
///
/// ```text
/// mov  dword ptr [ebp-0x24], 0x20   ; DDPIXELFORMAT.dwSize = 32
/// call 0x492930                     ; -> IDirectDrawSurface7 экрана
/// call dword ptr [ecx + 0x54]       ; GetPixelFormat(&fmt)
/// mov  eax, dword ptr [ebp-0xc]     ; fmt+0x18 = dwBBitMask
/// or   eax, dword ptr [ebp-0x10]    ; fmt+0x14 = dwGBitMask
/// mov  dword ptr [ebp-0x2c], eax    ; DDCOLORKEY.dwColorSpaceLowValue
/// mov  dword ptr [ebp-0x28], eax    ; DDCOLORKEY.dwColorSpaceHighValue
/// push 8                            ; DDCKEY_SRCBLT
/// call dword ptr [ecx + 0x74]       ; IDirectDrawSurface7::SetColorKey
/// ```
///
/// «Все биты зелёного ИЛИ все биты синего» — голубой: `0x0000FFFF` в `X8R8G8B8`, `0x07FF` в
/// `R5G6B5`, `0x03FF` в `X1R5G5B5`; низ и верх диапазона равны, ключ точечный. Подтверждение:
/// `sub_484A70`/`484B50`/`484C30` пропускают пиксель по `cmp eax, 0xFFFF00` (`COLORREF 0x00BBGGRR`,
/// тот же голубой) — `kdgame::level::ui::ICON_COLORKEY`. **{ДАН}** В шипнутом арте ключ живёт:
/// голубое есть в 1095 из 2054 файлов `Pictures/Interface/**`, 393 из 635 32-битных картинок держат
/// голубые пиксели с НЕнулевой альфой (без ключа — сплошная заливка); в `Textures/**` голубого
/// практически нет — ключ только для 2D-картинок, как в оригинале.
pub const SOURCE_COLOR_KEY: u32 = 0x0000_FFFF;

/// Голубой ли это пиксель по трём каналам (альфа не смотрится — у оригинала её нет вовсе).
#[must_use]
#[inline]
pub fn is_source_color_key(argb: u32) -> bool {
    argb & 0x00FF_FFFF == SOURCE_COLOR_KEY
}

/// Декодировать TGA **как 2D-картинку интерфейса**: то же, что [`decode`], плюс ключ прозрачности.
///
/// Мировые текстуры сюда не ходят — им ключ не ставится ни в оригинале, ни здесь.
pub fn decode_picture(bytes: &[u8]) -> Result<Canvas, TgaError> {
    let mut canvas = decode(bytes)?;
    apply_source_color_key(&mut canvas);
    Ok(canvas)
}

/// Наложить [`SOURCE_COLOR_KEY`] на разобранный растр. Оригинал **альфа-канал файла не читает**:
/// картинка живёт на поверхности DirectDraw без альфы, прозрачность одна — ключ. 1. Голубой пиксель
/// → альфа `0`; RGB ОСТАЁТСЯ голубым: по нему синтез вариантов иконки (`sub_484A70`,
/// `kdgame::level::ui::tint_icon_variant`) опознаёт ключевые пиксели. 2. Если во всём растре альфа
/// нулевая — канала нет, всё непрозрачно (как [`decode`] для 16-битных TGA); **{ДАН}** так у 75 из
/// 635 32-битных картинок интерфейса (20 флажков `JournalScreen/Levels/Flags`,
/// `DialogScreen/description.tga`, `Portraits/*_talk.tga`). Частичная альфа сохраняется (пять
/// файлов: два `caret.tga`, `InventoryScreen/guns_p.tga`, `JournalScreen/News/news_01_ug.tga`).
pub fn apply_source_color_key(canvas: &mut Canvas) {
    let alpha_plane_used = canvas.px.iter().any(|pixel| pixel >> 24 != 0);
    for pixel in &mut canvas.px {
        *pixel = if is_source_color_key(*pixel) {
            *pixel & 0x00FF_FFFF
        } else if alpha_plane_used {
            *pixel
        } else {
            *pixel | 0xFF00_0000
        };
    }
}

/// Сырое 16-битное значение (A1R5G5B5) — переводится в ARGB после проверки плоскости альфы.
fn raw16(bytes: &[u8]) -> u32 {
    u32::from(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn bgr24(bytes: &[u8]) -> u32 {
    0xFF00_0000 | u32::from(bytes[2]) << 16 | u32::from(bytes[1]) << 8 | u32::from(bytes[0])
}

fn bgra32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn decode_raw<const N: usize>(
    data: &[u8],
    pixel_count: usize,
    decoded_bytes: usize,
    convert: impl Fn(&[u8]) -> u32,
) -> Result<Vec<u32>, TgaError> {
    let needed = pixel_count
        .checked_mul(N)
        .ok_or(TgaError::DimensionsOverflow)?;
    if data.len() < needed {
        return Err(TgaError::TooShort);
    }
    let mut result = Vec::new();
    reserve_exact(&mut result, pixel_count, decoded_bytes)?;
    result.extend(data[..needed].chunks_exact(N).map(&convert));
    Ok(result)
}

fn decode_rle(
    data: &[u8],
    pixel_count: usize,
    bytes_per_pixel: usize,
    decoded_bytes: usize,
    convert: impl Fn(&[u8]) -> u32,
) -> Result<Vec<u32>, TgaError> {
    validate_rle(data, pixel_count, bytes_per_pixel)?;

    let mut result = Vec::new();
    reserve_exact(&mut result, pixel_count, decoded_bytes)?;
    let mut offset = 0usize;
    while result.len() < pixel_count {
        let header = data[offset];
        offset += 1;
        let count = usize::from(header & 0x7F) + 1;
        if header & 0x80 != 0 {
            let packet = convert(&data[offset..offset + bytes_per_pixel]);
            offset += bytes_per_pixel;
            result.extend(std::iter::repeat_n(packet, count));
        } else {
            let end = offset + count * bytes_per_pixel;
            result.extend(
                data[offset..end]
                    .chunks_exact(bytes_per_pixel)
                    .map(&convert),
            );
            offset = end;
        }
    }
    Ok(result)
}

fn validate_rle(data: &[u8], pixel_count: usize, bytes_per_pixel: usize) -> Result<(), TgaError> {
    let mut decoded = 0usize;
    let mut offset = 0usize;
    while decoded < pixel_count {
        let Some(&header) = data.get(offset) else {
            return Err(TgaError::TooShort);
        };
        offset += 1;
        let count = usize::from(header & 0x7F) + 1;
        if count > pixel_count - decoded {
            return Err(TgaError::PacketOverrun);
        }
        let encoded_pixels = if header & 0x80 != 0 { 1 } else { count };
        let encoded_bytes = encoded_pixels
            .checked_mul(bytes_per_pixel)
            .ok_or(TgaError::DimensionsOverflow)?;
        let end = offset
            .checked_add(encoded_bytes)
            .ok_or(TgaError::TooShort)?;
        if data.get(offset..end).is_none() {
            return Err(TgaError::TooShort);
        }
        offset = end;
        decoded += count;
    }
    Ok(())
}

fn reserve_exact<T>(
    buffer: &mut Vec<T>,
    elements: usize,
    requested_bytes: usize,
) -> Result<(), TgaError> {
    buffer
        .try_reserve_exact(elements)
        .map_err(|_| TgaError::AllocationFailed { requested_bytes })
}

fn argb1555(pixel: u16, alpha_plane_used: bool) -> u32 {
    let expand5 = |value: u16| -> u32 {
        let value = u32::from(value);
        (value << 3) | (value >> 2)
    };
    let alpha = if !alpha_plane_used || pixel & 0x8000 != 0 {
        0xFF
    } else {
        0
    };
    (alpha << 24)
        | (expand5((pixel >> 10) & 0x1F) << 16)
        | (expand5((pixel >> 5) & 0x1F) << 8)
        | expand5(pixel & 0x1F)
}

#[cfg(test)]
#[path = "tga_reference.rs"]
mod reference;

#[cfg(test)]
mod tests {
    use super::*;

    fn same(new: &Result<Canvas, TgaError>, old: &Result<Canvas, TgaError>, what: &str) {
        match (new, old) {
            (Ok(a), Ok(b)) => assert!(a.w == b.w && a.h == b.h && a.px == b.px, "{what}"),
            (Err(a), Err(b)) => assert_eq!(a.to_string(), b.to_string(), "{what}"),
            _ => panic!("{what}: исходы разные"),
        }
    }

    /// Новый декодер побайтно совпадает с прежним на случайных файлах всех видов.
    #[test]
    fn matches_reference_decoder_on_random_files() {
        let mut seed = 0x1234_5678_u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as u8
        };
        for case in 0..600u32 {
            let image_type = if case % 2 == 0 { 2 } else { 10 };
            let bpp = [16u8, 24, 32, 8][(case / 2 % 4) as usize];
            let desc = (case / 8 % 16) as u8 | if bpp == 16 { 1 } else { 0 };
            let (w, h) = (u16::from(next() % 9), u16::from(next() % 7));
            let mut tga = tga_header(w, h, bpp, desc << 4 & 0x30 | desc & 0x0F, image_type);
            tga[0] = next() % 3;
            tga.extend((0..tga[0]).map(|_| next()));
            let bytes = usize::from(bpp / 8).max(1);
            let total = usize::from(w) * usize::from(h);
            if image_type == 2 {
                for _ in 0..total * bytes + usize::from(case % 7 == 0) {
                    tga.push(next());
                }
            } else {
                let mut left = total;
                while left > 0 {
                    let count = usize::from(next()) % left.min(128) + 1;
                    if next() & 1 == 0 {
                        tga.push(0x80 | (count as u8 - 1));
                        tga.extend((0..bytes).map(|_| next()));
                    } else {
                        tga.push(count as u8 - 1);
                        tga.extend((0..count * bytes).map(|_| next()));
                    }
                    left -= count;
                }
            }
            if case % 11 == 0 {
                let cut = usize::from(next()) % (tga.len() + 1);
                tga.truncate(cut);
            }
            same(
                &decode(&tga),
                &reference::decode(&tga),
                &format!("случай {case}"),
            );
        }
    }

    /// Все TGA из данных игры (если заданы) декодируются так же, как прежним декодером.
    #[test]
    fn matches_reference_decoder_on_shipped_files() {
        let Some(game) = kdr_test_paths::game_dir() else {
            return;
        };
        let mut stack = vec![game];
        let mut checked = 0;
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("tga"))
                {
                    let bytes = std::fs::read(&path).unwrap();
                    same(
                        &decode(&bytes),
                        &reference::decode(&bytes),
                        &path.display().to_string(),
                    );
                    checked += 1;
                }
            }
        }
        eprintln!("сверено TGA: {checked}");
    }
    /// Build a 1×1 uncompressed 32bpp TGA (BGRA), bottom-up.
    fn tga_1x1_bgra(b: u8, g: u8, r: u8, a: u8) -> Vec<u8> {
        let mut v = vec![0u8; 18];
        v[2] = 2;
        v[12] = 1;
        v[14] = 1;
        v[16] = 32;
        v.extend_from_slice(&[b, g, r, a]);
        v
    }

    fn tga_1x1_a1r5g5b5(pixel: u16) -> Vec<u8> {
        let mut v = vec![0u8; 18];
        v[2] = 2;
        v[12] = 1;
        v[14] = 1;
        v[16] = 16;
        v[17] = 1; // one attribute/alpha bit
        v.extend_from_slice(&pixel.to_le_bytes());
        v
    }

    #[test]
    fn decodes_16bpp_a1r5g5b5_pixel() {
        let c = decode(&tga_1x1_a1r5g5b5(0xFC00)).unwrap();
        assert_eq!(c.get(0, 0), 0xFFFF0000);
    }

    #[test]
    fn treats_all_zero_alpha_plane_as_opaque_for_shipped_16bpp_art() {
        let c = decode(&tga_1x1_a1r5g5b5(0x7C00)).unwrap();
        assert_eq!(c.get(0, 0), 0xFFFF0000);
    }

    #[test]
    fn decodes_32bpp_pixel() {
        let png = tga_1x1_bgra(0x11, 0x22, 0x33, 0x80);
        let c = decode(&png).unwrap();
        assert_eq!(c.get(0, 0), 0x80_33_22_11);
    }

    fn tga_header(width: u16, height: u16, bpp: u8, desc: u8, image_type: u8) -> Vec<u8> {
        let mut v = vec![0u8; 18];
        v[2] = image_type;
        v[12..14].copy_from_slice(&width.to_le_bytes());
        v[14..16].copy_from_slice(&height.to_le_bytes());
        v[16] = bpp;
        v[17] = desc;
        v
    }

    #[test]
    fn decodes_rle_raw_packets() {
        let mut tga = tga_header(3, 1, 24, 0x20, 10);
        tga.extend_from_slice(&[2, 0, 0, 255, 0, 255, 0, 255, 0, 0]);
        let canvas = decode(&tga).unwrap();
        assert_eq!(canvas.px, [0xFFFF0000, 0xFF00FF00, 0xFF0000FF]);
    }

    #[test]
    fn decodes_rle_repeat_packets() {
        let mut tga = tga_header(3, 1, 24, 0x20, 10);
        tga.extend_from_slice(&[0x82, 0x33, 0x22, 0x11]);
        let canvas = decode(&tga).unwrap();
        assert_eq!(canvas.px, [0xFF112233; 3]);
    }

    #[test]
    fn rle_packets_may_cross_scanlines_and_respect_both_origin_bits() {
        let mut tga = tga_header(2, 2, 32, 0x30, 10);
        // First three source pixels are a raw packet; it crosses a logical row.
        tga.extend_from_slice(&[
            2, 3, 2, 1, 255, 6, 5, 4, 128, 9, 8, 7, 64, // RGB(A): 1,2,3; 4,5,6; 7,8,9
            0x80, 12, 11, 10, 32, // final repeated pixel
        ]);
        let canvas = decode(&tga).unwrap();
        assert_eq!(canvas.px, [0x80040506, 0xFF010203, 0x200A0B0C, 0x40070809]);
    }

    #[test]
    fn decodes_rle_16_bit_pixels() {
        let mut tga = tga_header(1, 1, 16, 1, 10);
        tga.extend_from_slice(&[0x80, 0x00, 0xFC]);
        assert_eq!(decode(&tga).unwrap().get(0, 0), 0xFFFF0000);
    }

    #[test]
    fn type_two_uses_the_same_right_to_left_origin_rule() {
        let mut tga = tga_header(2, 1, 24, 0x30, 2);
        // Source begins at top-right, so the second source pixel is displayed left.
        tga.extend_from_slice(&[0, 0, 255, 0, 255, 0]);
        assert_eq!(decode(&tga).unwrap().px, [0xFF00FF00, 0xFFFF0000]);
    }

    #[test]
    fn rejects_truncated_or_overrunning_rle_packets() {
        let mut truncated = tga_header(2, 1, 24, 0, 10);
        truncated.extend_from_slice(&[0x81, 1, 2]);
        assert!(decode(&truncated).is_err());

        let mut overrun = tga_header(1, 1, 24, 0, 10);
        overrun.extend_from_slice(&[0x81, 1, 2, 3]);
        assert!(decode(&overrun).is_err());
    }

    #[test]
    fn rejects_unsupported_types_and_depths() {
        let unsupported_type = tga_header(1, 1, 24, 0, 1);
        assert!(matches!(
            decode(&unsupported_type),
            Err(TgaError::Unsupported(1))
        ));

        let unsupported_depth = tga_header(1, 1, 8, 0, 10);
        assert!(matches!(
            decode(&unsupported_depth),
            Err(TgaError::BadBpp(8))
        ));
    }

    #[test]
    fn rejects_oversized_type_two_and_type_ten_before_allocation() {
        for image_type in [2, 10] {
            let oversized = tga_header(u16::MAX, u16::MAX, 32, 0, image_type);
            assert!(matches!(decode(&oversized), Err(TgaError::TooLarge { .. })));
        }
    }

    #[test]
    fn accepts_the_pixel_limit_then_reports_truncated_payload() {
        let width = 24_576;
        let height = 1_024;
        assert_eq!(usize::from(width) * usize::from(height), MAX_TGA_PIXELS);

        for image_type in [2, 10] {
            let boundary = tga_header(width, height, 32, 0, image_type);
            assert!(matches!(decode(&boundary), Err(TgaError::TooShort)));
        }
    }

    #[test]
    fn the_colour_key_is_cyan_in_every_file_format() {
        // ≙ `or eax, dwGBitMask` над `dwBBitMask` (0x4BCABA): ключ — полные зелёный и синий без
        // красного. Голубой пиксель файла любой разрядности обязан узнаваться как ключ.
        let key = |pixel: [u8; 4], bpp: u8| {
            is_source_color_key(reference::decode_pixel(pixel, bpp, false))
        };
        assert!(key([0xFF, 0x03, 0, 0], 16), "x1r5g5b5 0x03FF");
        assert!(key([0xFF, 0xFF, 0x00, 0], 24));
        // Альфа файла на ключ не влияет.
        assert!(key([0xFF, 0xFF, 0x00, 0x00], 32));
        assert!(key([0xFF, 0xFF, 0x00, 0xFF], 32));
        // Почти голубой — уже не ключ.
        assert!(!key([0xFF, 0xFF, 0x01, 0xFF], 32));
        assert!(!key([0xFE, 0xFF, 0x00, 0xFF], 32));
        assert!(!key([0xFF, 0x07, 0, 0], 16));
    }

    #[test]
    fn the_key_clears_alpha_but_keeps_the_cyan_rgb() {
        // RGB обязан остаться голубым: по нему `tint_icon_variant` узнаёт ключевые пиксели.
        let mut canvas = Canvas::new(2, 1);
        canvas.px = vec![0xFF00_FFFF, 0xFF12_3456];
        apply_source_color_key(&mut canvas);
        assert_eq!(canvas.px, [0x0000_FFFF, 0xFF12_3456]);
    }

    #[test]
    fn an_entirely_zero_alpha_plane_is_treated_as_absent() {
        // 75 из 635 32-битных картинок интерфейса именно такие; честная альфа рисует их пустотой.
        let mut canvas = Canvas::new(2, 1);
        canvas.px = vec![0x0011_2233, 0x0000_FFFF];
        apply_source_color_key(&mut canvas);
        assert_eq!(canvas.px, [0xFF11_2233, 0x0000_FFFF]);
    }

    #[test]
    fn a_real_alpha_plane_survives_the_key() {
        // `caret.tga` и ещё четыре файла несут настоящую частичную альфу — её не трогаем.
        let mut canvas = Canvas::new(3, 1);
        canvas.px = vec![0x8011_2233, 0x0044_5566, 0xFF00_FFFF];
        apply_source_color_key(&mut canvas);
        assert_eq!(canvas.px, [0x8011_2233, 0x0044_5566, 0x0000_FFFF]);
    }

    #[test]
    fn decode_picture_keys_a_24bpp_button_that_decode_leaves_opaque() {
        let mut tga = tga_header(2, 1, 24, 0x20, 2);
        tga.extend_from_slice(&[0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00]); // BGR: cyan, black
        assert_eq!(decode(&tga).unwrap().px, [0xFF00_FFFF, 0xFF00_0000]);
        assert_eq!(decode_picture(&tga).unwrap().px, [0x0000_FFFF, 0xFF00_0000]);
    }

    #[test]
    fn shipped_interface_art_loses_its_cyan_and_keeps_its_pixels() {
        // Env-gated on the real game dir; skips cleanly in CI.
        let Some(game) = kdr_test_paths::game_dir() else {
            return;
        };
        let base = game.join("Data_unpacked");
        let video = base.join("datavz/Pictures/interface/MainMenu/video.tga");
        if !video.is_file() {
            return;
        }
        let bytes = std::fs::read(&video).unwrap();
        let plain = decode(&bytes).unwrap();
        let keyed = decode_picture(&bytes).unwrap();
        assert_eq!((keyed.w, keyed.h), (106, 25));
        let cyan = plain.px.iter().filter(|p| is_source_color_key(**p)).count();
        assert_eq!(cyan, 1698, "64% кнопки «ВИДЕО» — ключ, а не цвет");
        let transparent = keyed.px.iter().filter(|p| *p >> 24 == 0).count();
        assert_eq!(transparent, cyan);
        assert!(keyed
            .px
            .iter()
            .all(|p| p >> 24 == 0xFF || is_source_color_key(*p)));
    }

    #[test]
    fn a_shipped_all_zero_alpha_picture_comes_out_visible() {
        let Some(game) = kdr_test_paths::game_dir() else {
            return;
        };
        let base = game.join("Data_unpacked");
        let flag =
            base.join("kdr_pictures/Pictures/Interface/JournalScreen/Levels/Flags/red_n.tga");
        if !flag.is_file() {
            return;
        }
        let bytes = std::fs::read(&flag).unwrap();
        assert!(
            decode(&bytes).unwrap().px.iter().all(|p| p >> 24 == 0),
            "у файла альфа нулевая во всех 576 пикселях"
        );
        let keyed = decode_picture(&bytes).unwrap();
        let visible = keyed.px.iter().filter(|p| *p >> 24 != 0).count();
        assert_eq!(visible, 576 - 128, "видимы все, кроме 128 ключевых");
    }

    #[test]
    fn decodes_real_shipped_tga() {
        // Env-gated on the real game dir; skips cleanly in CI.
        let Some(game) = kdr_test_paths::game_dir() else {
            return;
        };
        let base = game.join("Launcher/images");
        let p = base.join("options.tga");
        if !p.exists() {
            return;
        }
        let c = decode(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!((c.w, c.h), (144, 29)); // matches hotspot rect {44,334,188,363}
    }
}
