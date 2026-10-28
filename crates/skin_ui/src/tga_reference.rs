//! ЭТАЛОН для теста: прежний декодер (пиксель за пикселем, три прохода). Только `cfg(test)`.
//! Minimal true-colour TGA decoder (types 2 and 10, 16/24/32 bpp) → ARGB [`Canvas`].
#![allow(dead_code)]
use crate::raster::Canvas;

/// Верхний предел размера декодируемого TGA: самая большая картинка в поставке 4096×4096 (16 777
/// 216 пикселей); 24 Mi пикселей — запас 50%, буфер RGBA не больше 96 MiB.
use super::{TgaError, MAX_TGA_DECODED_BYTES, MAX_TGA_PIXELS};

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
    let bytes_per_pixel = match bpp {
        16 => 2,
        24 => 3,
        32 => 4,
        other => return Err(TgaError::BadBpp(other)),
    };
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
    let pixels = match image_type {
        2 => decode_raw(
            &bytes[offset..],
            pixel_count,
            bytes_per_pixel,
            decoded_bytes,
        )?,
        10 => decode_rle(
            &bytes[offset..],
            pixel_count,
            bytes_per_pixel,
            decoded_bytes,
        )?,
        _ => unreachable!("validated TGA image type"),
    };

    // Some shipped 16-bpp menu TGAs advertise one attribute bit but store zero in that bit for
    // every pixel. The original renderer treats those images as opaque RGB555, not invisible.
    let alpha_plane_used = bpp == 16
        && descriptor & 0x0F != 0
        && pixels
            .iter()
            .any(|pixel| u16::from_le_bytes([pixel[0], pixel[1]]) & 0x8000 != 0);

    let top_down = descriptor & 0x20 != 0;
    let right_to_left = descriptor & 0x10 != 0;
    let mut canvas = new_canvas(width, height, pixel_count, decoded_bytes)?;
    for row in 0..height {
        let source_row = if top_down { row } else { height - 1 - row };
        for column in 0..width {
            let source_column = if right_to_left {
                width - 1 - column
            } else {
                column
            };
            let source_index = usize::try_from(
                u64::from(source_row) * u64::from(width) + u64::from(source_column),
            )
            .map_err(|_| TgaError::DimensionsOverflow)?;
            canvas.px[usize::try_from(u64::from(row) * u64::from(width) + u64::from(column))
                .map_err(|_| TgaError::DimensionsOverflow)?] =
                decode_pixel(pixels[source_index], bpp, alpha_plane_used);
        }
    }
    Ok(canvas)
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

fn decode_raw(
    data: &[u8],
    pixel_count: usize,
    bytes_per_pixel: usize,
    decoded_bytes: usize,
) -> Result<Vec<[u8; 4]>, TgaError> {
    let needed = pixel_count
        .checked_mul(bytes_per_pixel)
        .ok_or(TgaError::DimensionsOverflow)?;
    if data.len() < needed {
        return Err(TgaError::TooShort);
    }
    let mut result = Vec::new();
    reserve_exact(&mut result, pixel_count, decoded_bytes)?;
    result.extend(
        data[..needed]
            .chunks_exact(bytes_per_pixel)
            .map(pixel_bytes),
    );
    Ok(result)
}

fn decode_rle(
    data: &[u8],
    pixel_count: usize,
    bytes_per_pixel: usize,
    decoded_bytes: usize,
) -> Result<Vec<[u8; 4]>, TgaError> {
    validate_rle(data, pixel_count, bytes_per_pixel)?;

    let mut result = Vec::new();
    reserve_exact(&mut result, pixel_count, decoded_bytes)?;
    let mut offset = 0usize;
    while result.len() < pixel_count {
        let header = data[offset];
        offset += 1;
        let count = usize::from(header & 0x7F) + 1;
        if header & 0x80 != 0 {
            let packet = read_pixel(data, &mut offset, bytes_per_pixel)?;
            result.extend(std::iter::repeat_n(packet, count));
        } else {
            for _ in 0..count {
                result.push(read_pixel(data, &mut offset, bytes_per_pixel)?);
            }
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

fn new_canvas(
    width: u32,
    height: u32,
    pixel_count: usize,
    decoded_bytes: usize,
) -> Result<Canvas, TgaError> {
    let mut pixels = Vec::new();
    reserve_exact(&mut pixels, pixel_count, decoded_bytes)?;
    pixels.resize(pixel_count, 0);
    Ok(Canvas {
        w: width,
        h: height,
        px: pixels,
        scale: 1,
    })
}

fn read_pixel(
    data: &[u8],
    offset: &mut usize,
    bytes_per_pixel: usize,
) -> Result<[u8; 4], TgaError> {
    let end = offset
        .checked_add(bytes_per_pixel)
        .ok_or(TgaError::TooShort)?;
    let slice = data.get(*offset..end).ok_or(TgaError::TooShort)?;
    *offset = end;
    Ok(pixel_bytes(slice))
}

fn pixel_bytes(bytes: &[u8]) -> [u8; 4] {
    let mut pixel = [0; 4];
    pixel[..bytes.len()].copy_from_slice(bytes);
    pixel
}

pub(super) fn decode_pixel(pixel: [u8; 4], bpp: u8, alpha_plane_used: bool) -> u32 {
    if bpp == 16 {
        let pixel = u16::from_le_bytes([pixel[0], pixel[1]]);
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
    } else {
        let alpha = if bpp == 32 { u32::from(pixel[3]) } else { 0xFF };
        (alpha << 24)
            | (u32::from(pixel[2]) << 16)
            | (u32::from(pixel[1]) << 8)
            | u32::from(pixel[0])
    }
}
