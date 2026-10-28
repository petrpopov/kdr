//! Минимальный декодер DDS → ARGB [`Canvas`]. `decode` читает только уровень mip 0 (контракт, на котором держатся все прежние вызывающие); [`decode_mip_chain`] читает встроенную цепочку файла, уровень 0 первым, чтобы тому, кому нужны шипнутые mip, а не сгенерированная цепочка, было откуда их взять.
//!
//! Покрывает ровно то, что использует шипнутый корпус КДР (замер по 201 `.dds` под `Data_unpacked/{kdr_textures,datavz}`): BC1/DXT1 (150), BC3/DXT5 (43), несжатый `A8R8G8B8` (7, флаги формата `0x41`, маски `00FF0000/0000FF00/000000FF/FF000000`) и BC2/DXT3 (1). Общий путь по маскам покрывает и любой другой корректный 16/24/32-bpp формат, чтобы ненаблюдаемый, но валидный файл грузился, а не отвергался.
//!
//! Cube map, объёмные текстуры и расширенный заголовок DX10 отвергаются типизированной ошибкой: их в корпусе нет, угадывать раскладку непроверяемо.
//!
//! Несжатый путь по маскам учитывает `DDS_HEADER.dwPitchOrLinearSize` при `DDSD_PITCH` (иначе или при шаге, слишком малом для строки, — естественный размер строки `width * bytes_per_pixel`), поэтому корректный файл с выровненным шагом строки декодируется верно, а не только плотная упаковка, которой случайно пользуется корпус. Маски каналов обязаны быть одной непрерывной серией бит; допустимая, но ненаблюдаемая прерывистая маска отвергается типизированной ошибкой, а не молча декодируется неверно.
use skin_ui::raster::Canvas;
use std::fmt;

/// Magic `DDS ` (4 байта) + фиксированный `DDS_HEADER` (124 байта, есть всегда, при любом формате пикселей).
const HEADER_LEN: usize = 4 + 124;

/// Значения `DDS_PIXELFORMAT.dwFourCC`, которые декодер понимает (или отвергает по имени).
const FOURCC_DXT1: u32 = fourcc(b"DXT1");
const FOURCC_DXT3: u32 = fourcc(b"DXT3");
const FOURCC_DXT5: u32 = fourcc(b"DXT5");
const FOURCC_DX10: u32 = fourcc(b"DX10");

/// Биты `DDS_HEADER.dwFlags`, которые читает декодер.
const DDSD_PITCH: u32 = 0x8;
/// Выставлен, когда `DDS_HEADER.dwMipMapCount` (смещение 28: сразу за `dwDepth`, перед 44-байтовым `dwReserved1`; см. комментарий смещений [`decode_mip_chain`]) осмыслен; без него «цепочки нет» — число уровней 1, что бы ни лежало в самом поле.
const DDSD_MIPMAPCOUNT: u32 = 0x2_0000;
/// Верхняя граница числа mip-уровней корректной пирамиды над образом любого `u32`-размера (каждый уровень вдвое сокращает хотя бы одно измерение до 1, и больше 32 делений не нужно) — защита от враждебного/ложного `dwMipMapCount`, пускающего неограниченный цикл по уровням (та же оборонительная поза, что у остальных проверок размера). Глубочайшая цепочка корпуса — 10 (`pd_met_constr_alpha.dds`, 512x512).
const MAX_MIP_LEVELS: u32 = 32;

/// Биты `DDS_PIXELFORMAT.dwFlags`, которые читает декодер.
const DDPF_ALPHAPIXELS: u32 = 0x1;
const DDPF_FOURCC: u32 = 0x4;
const DDPF_RGB: u32 = 0x40;

/// Биты `DDS_HEADER.dwCaps2`, указывающие многоповерхностные раскладки, которые декодер не поддерживает.
const DDSCAPS2_CUBEMAP: u32 = 0x200;
const DDSCAPS2_VOLUME: u32 = 0x200000;

/// Жёсткий верхний предел размера декодируемого DDS по тем же соображениям, что [`skin_ui::tga::MAX_TGA_PIXELS`]: ограничить буфер RGBA до любого выделения.
pub const MAX_DDS_PIXELS: usize = 24 * 1024 * 1024;
pub const MAX_DDS_DECODED_BYTES: usize = MAX_DDS_PIXELS * 4;

#[derive(Debug, PartialEq, Eq)]
pub enum DdsError {
    TooShort,
    BadMagic,
    BadHeaderSize {
        declared: u32,
    },
    BadPixelFormatSize {
        declared: u32,
    },
    Dx10HeaderUnsupported,
    CubeMapUnsupported,
    VolumeTextureUnsupported,
    UnsupportedPixelFormat {
        flags: u32,
        fourcc: u32,
    },
    ZeroDimension {
        width: u32,
        height: u32,
    },
    NonContiguousMask {
        mask: u32,
    },
    DimensionsOverflow,
    TooLarge {
        width: u32,
        height: u32,
        max_pixels: usize,
    },
    AllocationFailed {
        requested_bytes: usize,
    },
    TruncatedBlockData,
}

impl fmt::Display for DdsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => formatter.write_str("truncated DDS header"),
            Self::BadMagic => formatter.write_str("missing 'DDS ' magic"),
            Self::BadHeaderSize { declared } => {
                write!(formatter, "unexpected DDS_HEADER.dwSize {declared}")
            }
            Self::BadPixelFormatSize { declared } => {
                write!(formatter, "unexpected DDS_PIXELFORMAT.dwSize {declared}")
            }
            Self::Dx10HeaderUnsupported => {
                formatter.write_str("DX10 extended header is not supported")
            }
            Self::CubeMapUnsupported => formatter.write_str("cube map DDS is not supported"),
            Self::VolumeTextureUnsupported => {
                formatter.write_str("volume texture DDS is not supported")
            }
            Self::UnsupportedPixelFormat { flags, fourcc } => write!(
                formatter,
                "unsupported DDS pixel format (flags {flags:#x}, fourCC {fourcc:#010x})"
            ),
            Self::ZeroDimension { width, height } => {
                write!(
                    formatter,
                    "DDS dimensions {width}x{height} include a zero side"
                )
            }
            Self::NonContiguousMask { mask } => write!(
                formatter,
                "DDS channel mask {mask:#010x} is not a contiguous run of bits"
            ),
            Self::DimensionsOverflow => {
                formatter.write_str("DDS dimensions overflow host address space")
            }
            Self::TooLarge {
                width,
                height,
                max_pixels,
            } => write!(
                formatter,
                "DDS dimensions {width}x{height} exceed the {max_pixels}-pixel limit"
            ),
            Self::AllocationFailed { requested_bytes } => write!(
                formatter,
                "cannot allocate {requested_bytes} bytes for decoded DDS"
            ),
            Self::TruncatedBlockData => formatter.write_str("truncated DDS block/pixel data"),
        }
    }
}

impl std::error::Error for DdsError {}

const fn fourcc(tag: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*tag)
}

enum PixelLayout {
    Bc1,
    Bc2,
    Bc3,
    Masked {
        bytes_per_pixel: usize,
        masks: [u32; 4],
    },
}

/// Декодирует mip-уровень 0 в ARGB [`Canvas`] с началом в левом верхнем углу. Поверхности DDS всегда хранятся сверху вниз — бита начала, как у TGA, нет. Собственные шипнутые mip-уровни выше нулевого — [`decode_mip_chain`].
#[cfg(test)]
pub fn decode(bytes: &[u8]) -> Result<Canvas, DdsError> {
    // `decode_levels` всегда возвращает минимум один уровень (`mip_count.max(1)`), пустого результата быть не может — `expect` документирует инвариант, а не дублирует путь ошибки `ZeroDimension`.
    Ok(decode_levels(bytes, 1)?.remove(0))
}

/// Декодирует собственную встроенную mip-цепочку файла, уровень 0 первым, как шипнута — не пересэмплируется и никак не изменяется портом. Файл без `DDSD_MIPMAPCOUNT` (или с объявленным 0/1) даёт один элемент, тот же, что уровень 0 у `decode`.
pub fn decode_mip_chain(bytes: &[u8]) -> Result<Vec<Canvas>, DdsError> {
    decode_levels(bytes, MAX_MIP_LEVELS)
}

/// Разобранный заголовок DDS: то, что нужно декодеру уровней.
struct ParsedHeader {
    header_flags: u32,
    width: u32,
    height: u32,
    pitch_or_linear_size: u32,
    layout: PixelLayout,
}

/// Разбирает и проверяет заголовок: сигнатура, размеры, пиксельный формат.
fn parse_header(bytes: &[u8]) -> Result<ParsedHeader, DdsError> {
    if bytes.len() < HEADER_LEN {
        return Err(DdsError::TooShort);
    }
    if &bytes[0..4] != b"DDS " {
        return Err(DdsError::BadMagic);
    }
    let header_size = read_u32(bytes, 4);
    if header_size != 124 {
        return Err(DdsError::BadHeaderSize {
            declared: header_size,
        });
    }
    let header_flags = read_u32(bytes, 8);
    let height = read_u32(bytes, 12);
    let width = read_u32(bytes, 16);
    let pitch_or_linear_size = read_u32(bytes, 20);
    // Нулевая сторона обращает `width * height` (единственную величину, по которой гейтит `TooLarge`) в 0 независимо от другой стороны, и `height` из одних единиц при `width == 0` прошёл бы проверку размера и пустил бы неограниченный цикл по строкам/пикселям в `decode_masked`/`decode_bc`; обе нулевые стороны отвергаются заранее.
    if width == 0 || height == 0 {
        return Err(DdsError::ZeroDimension { width, height });
    }

    // DDS_PIXELFORMAT идёт сразу за блоком `dwReserved1[11]` DDS_HEADER: 4 (magic) + 8 (dwSize/dwFlags) + 4*2 (height/width) + 4*3 (pitch/depth/mipmaps) + 44 (reserved) = 76.
    let pf_size = read_u32(bytes, 76);
    if pf_size != 32 {
        return Err(DdsError::BadPixelFormatSize { declared: pf_size });
    }
    let pf_flags = read_u32(bytes, 80);
    let pf_fourcc = read_u32(bytes, 84);
    let pf_rgb_bit_count = read_u32(bytes, 88);
    let pf_r_mask = read_u32(bytes, 92);
    let pf_g_mask = read_u32(bytes, 96);
    let pf_b_mask = read_u32(bytes, 100);
    let pf_a_mask = read_u32(bytes, 104);
    let caps2 = read_u32(bytes, 112);

    if pf_flags & DDPF_FOURCC != 0 && pf_fourcc == FOURCC_DX10 {
        return Err(DdsError::Dx10HeaderUnsupported);
    }
    if caps2 & DDSCAPS2_CUBEMAP != 0 {
        return Err(DdsError::CubeMapUnsupported);
    }
    if caps2 & DDSCAPS2_VOLUME != 0 {
        return Err(DdsError::VolumeTextureUnsupported);
    }

    let layout = if pf_flags & DDPF_FOURCC != 0 {
        match pf_fourcc {
            FOURCC_DXT1 => PixelLayout::Bc1,
            FOURCC_DXT3 => PixelLayout::Bc2,
            FOURCC_DXT5 => PixelLayout::Bc3,
            other => {
                return Err(DdsError::UnsupportedPixelFormat {
                    flags: pf_flags,
                    fourcc: other,
                })
            }
        }
    } else if pf_flags & DDPF_RGB != 0 {
        let bytes_per_pixel = (pf_rgb_bit_count / 8) as usize;
        if !pf_rgb_bit_count.is_multiple_of(8) || !(2..=4).contains(&bytes_per_pixel) {
            return Err(DdsError::UnsupportedPixelFormat {
                flags: pf_flags,
                fourcc: 0,
            });
        }
        let a_mask = if pf_flags & DDPF_ALPHAPIXELS != 0 {
            pf_a_mask
        } else {
            0
        };
        let masks = [pf_r_mask, pf_g_mask, pf_b_mask, a_mask];
        for mask in masks {
            if mask != 0 && !mask_is_contiguous(mask) {
                return Err(DdsError::NonContiguousMask { mask });
            }
        }
        PixelLayout::Masked {
            bytes_per_pixel,
            masks,
        }
    } else {
        return Err(DdsError::UnsupportedPixelFormat {
            flags: pf_flags,
            fourcc: pf_fourcc,
        });
    };

    Ok(ParsedHeader {
        header_flags,
        width,
        height,
        pitch_or_linear_size,
        layout,
    })
}

/// Декодирует один mip-уровень с начала `level_data`; возвращает холст и число занятых байтов.
fn decode_level(
    level_data: &[u8],
    level: u32,
    header: &ParsedHeader,
) -> Result<(Canvas, usize), DdsError> {
    let ParsedHeader {
        header_flags,
        width,
        height,
        pitch_or_linear_size,
        ..
    } = *header;
    let level_width = (width >> level).max(1);
    let level_height = (height >> level).max(1);
    let pixel_count_u64 = u64::from(level_width)
        .checked_mul(u64::from(level_height))
        .ok_or(DdsError::DimensionsOverflow)?;
    let decoded_bytes_u64 = pixel_count_u64
        .checked_mul(4)
        .ok_or(DdsError::DimensionsOverflow)?;
    if pixel_count_u64 > MAX_DDS_PIXELS as u64 || decoded_bytes_u64 > MAX_DDS_DECODED_BYTES as u64 {
        return Err(DdsError::TooLarge {
            width: level_width,
            height: level_height,
            max_pixels: MAX_DDS_PIXELS,
        });
    }
    let pixel_count = usize::try_from(pixel_count_u64).map_err(|_| DdsError::DimensionsOverflow)?;

    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(pixel_count)
        .map_err(|_| DdsError::AllocationFailed {
            requested_bytes: pixel_count * 4,
        })?;
    pixels.resize(pixel_count, 0u32);

    let consumed = match header.layout {
        PixelLayout::Bc1 => decode_bc(
            level_data,
            level_width,
            level_height,
            8,
            decode_bc1_block,
            &mut pixels,
        )?,
        PixelLayout::Bc2 => decode_bc(
            level_data,
            level_width,
            level_height,
            16,
            decode_bc2_block,
            &mut pixels,
        )?,
        PixelLayout::Bc3 => decode_bc(
            level_data,
            level_width,
            level_height,
            16,
            decode_bc3_block,
            &mut pixels,
        )?,
        PixelLayout::Masked {
            bytes_per_pixel,
            masks,
        } => {
            // `dwPitchOrLinearSize` описывает шаг строки уровня 0; каждый следующий уровень всегда берёт СВОЙ естественный (плотный) размер строки (`decode_masked`).
            let declared_pitch =
                (level == 0 && header_flags & DDSD_PITCH != 0).then_some(pitch_or_linear_size);
            decode_masked(
                level_data,
                level_width,
                level_height,
                bytes_per_pixel,
                masks,
                declared_pitch,
                &mut pixels,
            )?
        }
    };
    Ok((
        Canvas {
            w: level_width,
            h: level_height,
            px: pixels,
            scale: 1,
        },
        consumed,
    ))
}

/// Общая реализация: разбирает заголовок один раз, затем декодирует каждый запрошенный mip-уровень в собственной склеенной раскладке файла (уровень 0 первым, данные каждого следующего сразу за предыдущим — стандартная раскладка DDS, подтверждена точно рассчитанной 10-уровневой цепочкой `pd_met_constr_alpha.dds` в корпусе). `requested_levels` — `1` у `decode` или [`MAX_MIP_LEVELS`] у [`decode_mip_chain`]; возвращается `min(requested_levels, собственный dwMipMapCount заголовка, MAX_MIP_LEVELS)`, всегда не меньше 1.
fn decode_levels(bytes: &[u8], requested_levels: u32) -> Result<Vec<Canvas>, DdsError> {
    let header = parse_header(bytes)?;
    let header_flags = header.header_flags;
    // `DDSD_MIPMAPCOUNT` не выставлен (или объявленный счёт 0) — «цепочки нет»: один уровень, что бы ни лежало в поле, по конвенции спецификации DDS. Зажимается `MAX_MIP_LEVELS` (защита от враждебного заголовка) и `requested_levels` (`decode` нужен 1, `decode_mip_chain` — все).
    let header_mip_count = if header_flags & DDSD_MIPMAPCOUNT != 0 {
        read_u32(bytes, 28)
    } else {
        1
    };
    let levels = header_mip_count
        .clamp(1, MAX_MIP_LEVELS)
        .min(requested_levels);

    let data = &bytes[HEADER_LEN..];
    let mut canvases = Vec::new();
    let mut offset = 0usize;
    for level in 0..levels {
        let level_data = data.get(offset..).ok_or(DdsError::TruncatedBlockData)?;
        let (canvas, consumed) = decode_level(level_data, level, &header)?;
        canvases.push(canvas);
        offset = offset
            .checked_add(consumed)
            .ok_or(DdsError::DimensionsOverflow)?;
    }
    Ok(canvases)
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    (u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

/// Читает до первых 8 байт `data` как little-endian целое, дополняя короткий срез нулями. Вызывающие передают блоки фиксированного размера, поэтому короткого чтения на практике нет; дополнение нулями делает функцию тотальной, а не паникующей.
fn read_uint_le(data: &[u8]) -> u64 {
    let mut value = 0u64;
    for (index, &byte) in data.iter().enumerate().take(8) {
        value |= u64::from(byte) << (8 * index);
    }
    value
}

// Блочно-сжатые форматы (BC1/BC2/BC3): блоки 4x4 тексела в построчном порядке блоков, обрезаются по границе образа справа/снизу (корпус всегда выровнен по блокам, но корректному файлу не обязан).

/// Декодирует данные одного mip-уровня блочного сжатия и возвращает число потреблённых из `data` байт — вызывающий сдвигается на него к следующему уровню склеенного потока (единственное использование `decode_mip_chain` сверх уровня 0).
fn decode_bc(
    data: &[u8],
    width: u32,
    height: u32,
    block_bytes: usize,
    decode_block: fn(&[u8]) -> [u32; 16],
    pixels: &mut [u32],
) -> Result<usize, DdsError> {
    let blocks_wide = (width as usize).div_ceil(4);
    let blocks_high = (height as usize).div_ceil(4);
    let block_count = blocks_wide
        .checked_mul(blocks_high)
        .ok_or(DdsError::DimensionsOverflow)?;
    let needed = block_count
        .checked_mul(block_bytes)
        .ok_or(DdsError::DimensionsOverflow)?;
    if data.len() < needed {
        return Err(DdsError::TruncatedBlockData);
    }
    let width = width as usize;
    let height = height as usize;
    for block_y in 0..blocks_high {
        for block_x in 0..blocks_wide {
            let offset = (block_y * blocks_wide + block_x) * block_bytes;
            let decoded = decode_block(&data[offset..offset + block_bytes]);
            for texel_y in 0..4 {
                let y = block_y * 4 + texel_y;
                if y >= height {
                    continue;
                }
                for texel_x in 0..4 {
                    let x = block_x * 4 + texel_x;
                    if x >= width {
                        continue;
                    }
                    pixels[y * width + x] = decoded[texel_y * 4 + texel_x];
                }
            }
        }
    }
    Ok(needed)
}

/// Расширяет 5-битный канал до 8 бит как RGB555 в [`skin_ui::tga`].
fn expand5(value: u16) -> u8 {
    (((value << 3) | (value >> 2)) & 0xFF) as u8
}

/// Расширяет 6-битный канал до 8 бит.
fn expand6(value: u16) -> u8 {
    (((value << 2) | (value >> 4)) & 0xFF) as u8
}

fn rgb565_to_rgb888(word: u16) -> (u8, u8, u8) {
    let r5 = (word >> 11) & 0x1F;
    let g6 = (word >> 5) & 0x3F;
    let b5 = word & 0x1F;
    (expand5(r5), expand6(g6), expand5(b5))
}

/// `(2/3)*a + (1/3)*b` (`weight_b == 1`) или `(1/3)*a + (2/3)*b` (`weight_b == 2`), с усечением. Юнит-тесты ниже берут входы, чья точная дробь без остатка, поэтому скрытого допущения режима округления нет — усечение и округление к ближайшему на них совпадают.
fn lerp_third(a: u8, b: u8, weight_b: u32) -> u8 {
    let a = u32::from(a);
    let b = u32::from(b);
    (((3 - weight_b) * a + weight_b * b) / 3) as u8
}

/// `(a + b) / 2` с усечением (режим округления — см. [`lerp_third`]).
fn lerp_half(a: u8, b: u8) -> u8 {
    ((u32::from(a) + u32::from(b)) / 2) as u8
}

/// Раскладывает 4-байтовый блок индексов BC1 по 2 бита на тексел в построчный порядок текселов.
fn bc_indices_2bit(bits: u32) -> [usize; 16] {
    let mut out = [0usize; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = ((bits >> (2 * index)) & 0x3) as usize;
    }
    out
}

/// BC1/DXT1: 8-байтовый блок = два цвета RGB565 + 16 2-битных индексов палитры. По стандартному правилу BC1: при `color0 > color1` (как сырые `u16`) палитра — 4 полностью непрозрачных цвета (`c0`, `c1`, `2/3 c0 + 1/3 c1`, `1/3 c0 + 2/3 c1`), иначе — 3 непрозрачных (`c0`, `c1`, среднее) и полностью прозрачная четвёртая запись.
fn decode_bc1_block(block: &[u8]) -> [u32; 16] {
    let c0 = read_uint_le(&block[0..2]) as u16;
    let c1 = read_uint_le(&block[2..4]) as u16;
    let indices = bc_indices_2bit(read_uint_le(&block[4..8]) as u32);
    let (r0, g0, b0) = rgb565_to_rgb888(c0);
    let (r1, g1, b1) = rgb565_to_rgb888(c1);
    let palette: [(u8, u8, u8, u8); 4] = if c0 > c1 {
        [
            (r0, g0, b0, 255),
            (r1, g1, b1, 255),
            (
                lerp_third(r0, r1, 1),
                lerp_third(g0, g1, 1),
                lerp_third(b0, b1, 1),
                255,
            ),
            (
                lerp_third(r0, r1, 2),
                lerp_third(g0, g1, 2),
                lerp_third(b0, b1, 2),
                255,
            ),
        ]
    } else {
        [
            (r0, g0, b0, 255),
            (r1, g1, b1, 255),
            (lerp_half(r0, r1), lerp_half(g0, g1), lerp_half(b0, b1), 255),
            (0, 0, 0, 0),
        ]
    };
    let mut out = [0u32; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        let (r, g, b, a) = palette[indices[index]];
        *slot = argb(a, r, g, b);
    }
    out
}

/// Цветовая половина блока BC2/BC3 (байты 8..16): та же раскладка, что у блока BC1, но ВСЕГДА с интерполяцией 4 цветов независимо от порядка `color0`/`color1` (альфа BC2/BC3 целиком в первых 8 байтах блока, декодируется отдельно).
fn decode_bc23_color_block(block: &[u8]) -> [(u8, u8, u8); 16] {
    let c0 = read_uint_le(&block[0..2]) as u16;
    let c1 = read_uint_le(&block[2..4]) as u16;
    let indices = bc_indices_2bit(read_uint_le(&block[4..8]) as u32);
    let (r0, g0, b0) = rgb565_to_rgb888(c0);
    let (r1, g1, b1) = rgb565_to_rgb888(c1);
    let palette = [
        (r0, g0, b0),
        (r1, g1, b1),
        (
            lerp_third(r0, r1, 1),
            lerp_third(g0, g1, 1),
            lerp_third(b0, b1, 1),
        ),
        (
            lerp_third(r0, r1, 2),
            lerp_third(g0, g1, 2),
            lerp_third(b0, b1, 2),
        ),
    ];
    let mut out = [(0u8, 0u8, 0u8); 16];
    for (index, slot) in out.iter_mut().enumerate() {
        *slot = palette[indices[index]];
    }
    out
}

/// BC2/DXT3: 16-байтовый блок = 8 байт явной 4-битной альфы на тексел, затем 8-байтовый цветовой блок ([`decode_bc23_color_block`]).
fn decode_bc2_block(block: &[u8]) -> [u32; 16] {
    let alpha_bits = read_uint_le(&block[0..8]);
    let color = decode_bc23_color_block(&block[8..16]);
    let mut out = [0u32; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        let nibble = ((alpha_bits >> (4 * index)) & 0xF) as u8;
        let alpha = (nibble << 4) | nibble;
        let (r, g, b) = color[index];
        *slot = argb(alpha, r, g, b);
    }
    out
}

/// От `(6/7)*a0 + (1/7)*a1` до `(1/7)*a0 + (6/7)*a1` с усечением — см. [`lerp_third`].
fn lerp_sevenths(a0: u32, a1: u32, weight_a1: u32) -> u8 {
    (((7 - weight_a1) * a0 + weight_a1 * a1) / 7) as u8
}

/// От `(4/5)*a0 + (1/5)*a1` до `(1/5)*a0 + (4/5)*a1` с усечением — см. [`lerp_third`].
fn lerp_fifths(a0: u32, a1: u32, weight_a1: u32) -> u8 {
    (((5 - weight_a1) * a0 + weight_a1 * a1) / 5) as u8
}

/// 8-записевая альфа-палитра BC3: при `a0 > a1` все 8 записей интерполируются между ними седьмыми, иначе интерполируются лишь 6 пятыми, а последние две — фиксированные 0/255.
fn bc3_alpha_palette(a0: u8, a1: u8) -> [u8; 8] {
    let (a0u, a1u) = (u32::from(a0), u32::from(a1));
    if a0 > a1 {
        [
            a0,
            a1,
            lerp_sevenths(a0u, a1u, 1),
            lerp_sevenths(a0u, a1u, 2),
            lerp_sevenths(a0u, a1u, 3),
            lerp_sevenths(a0u, a1u, 4),
            lerp_sevenths(a0u, a1u, 5),
            lerp_sevenths(a0u, a1u, 6),
        ]
    } else {
        [
            a0,
            a1,
            lerp_fifths(a0u, a1u, 1),
            lerp_fifths(a0u, a1u, 2),
            lerp_fifths(a0u, a1u, 3),
            lerp_fifths(a0u, a1u, 4),
            0,
            255,
        ]
    }
}

/// BC3/DXT5: 16-байтовый блок = 2 альфа-конца + 16 3-битных индексов альфы на тексел (6 байт), затем 8-байтовый цветовой блок ([`decode_bc23_color_block`]).
fn decode_bc3_block(block: &[u8]) -> [u32; 16] {
    let a0 = block[0];
    let a1 = block[1];
    let alpha_palette = bc3_alpha_palette(a0, a1);
    let alpha_indices = read_uint_le(&block[2..8]);
    let color = decode_bc23_color_block(&block[8..16]);
    let mut out = [0u32; 16];
    for (index, slot) in out.iter_mut().enumerate() {
        let code = ((alpha_indices >> (3 * index)) & 0x7) as usize;
        let (r, g, b) = color[index];
        *slot = argb(alpha_palette[code], r, g, b);
    }
    out
}

/// Декодирует данные одного mip-уровня несжатого формата и возвращает число потреблённых байт (см. [`decode_bc`]). `declared_pitch` осмыслен только для уровня 0: `dwPitchOrLinearSize` описывает шаг строки ПЕРВОГО уровня, а не покадровое значение, остальные уровни всегда берут свой естественный плотный размер строки; [`decode_mip_chain`] передаёт `Some` только для уровня 0.
fn decode_masked(
    data: &[u8],
    width: u32,
    height: u32,
    bytes_per_pixel: usize,
    masks: [u32; 4],
    declared_pitch: Option<u32>,
    pixels: &mut [u32],
) -> Result<usize, DdsError> {
    let width = width as usize;
    let height = height as usize;
    let natural_row_bytes = width
        .checked_mul(bytes_per_pixel)
        .ok_or(DdsError::DimensionsOverflow)?;
    // Учитываем `dwPitchOrLinearSize`, когда `DDSD_PITCH` говорит, что оно осмысленно (например 24 bpp, строка выровнена до 4 байт). Объявленный шаг уже одной плотной строки не вмещает строку (и срез на пиксель ниже вышел бы за строку), поэтому это считается битым полем заголовка и игнорируется в пользу естественного размера — как будто `DDSD_PITCH` не выставлен.
    let row_bytes = match declared_pitch {
        Some(pitch) if pitch as usize >= natural_row_bytes => pitch as usize,
        _ => natural_row_bytes,
    };
    let needed = row_bytes
        .checked_mul(height)
        .ok_or(DdsError::DimensionsOverflow)?;
    if data.len() < needed {
        return Err(DdsError::TruncatedBlockData);
    }
    let [r_mask, g_mask, b_mask, a_mask] = masks;
    for y in 0..height {
        let row = &data[y * row_bytes..y * row_bytes + row_bytes];
        for x in 0..width {
            let raw_bytes = &row[x * bytes_per_pixel..x * bytes_per_pixel + bytes_per_pixel];
            let raw = read_uint_le(raw_bytes) as u32;
            let r = extract_channel(raw, r_mask, 0);
            let g = extract_channel(raw, g_mask, 0);
            let b = extract_channel(raw, b_mask, 0);
            let a = extract_channel(raw, a_mask, 255);
            pixels[y * width + x] = argb(a, r, g, b);
        }
    }
    Ok(needed)
}

/// Извлекает и масштабирует канал произвольной ширины из `raw` по `mask`. Нулевая маска (канала нет, например нет альфа-плоскости) даёт `default`. Ширины выше 8 бит сохраняют только 8 старших; корпус не превышает 8 бит на канал.
///
/// Предусловие: ненулевая `mask` — одна непрерывная серия бит (`shift` берётся из `trailing_zeros()`, ширина поля из `count_ones()`, согласующихся с настоящей раскладкой маски только при непрерывных битах). `decode` обеспечивает это, отвергая прерывистую маску ошибкой [`DdsError::NonContiguousMask`] до вызова, поэтому здесь повторной проверки нет.
fn extract_channel(raw: u32, mask: u32, default: u8) -> u8 {
    if mask == 0 {
        return default;
    }
    let shift = mask.trailing_zeros();
    let bits = mask.count_ones();
    let value = (raw & mask) >> shift;
    if bits >= 8 {
        (value >> (bits - 8)) as u8
    } else {
        let max = (1u32 << bits) - 1;
        ((value * 255) / max) as u8
    }
}

/// Истина, когда биты ненулевой `mask` образуют одну непрерывную серию (допустимая битовая маска), например `0x0000FF00`. Отвергает допустимую, но прерывистую `0x0000FF0F`, которую `trailing_zeros`/`count_ones`-сдвиг и ширина [`extract_channel`] молча истолковали бы неверно. Вызывающие не передают `mask == 0` (сдвиг 32-битного значения на его 32 хвостовых нуля переполняется); `mask == 0` («нет канала») каждый вызывающий обрабатывает отдельно.
fn mask_is_contiguous(mask: u32) -> bool {
    debug_assert_ne!(mask, 0);
    let shifted = mask >> mask.trailing_zeros();
    shifted & shifted.wrapping_add(1) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Собирает минимальный 128-байтовый заголовок DDS (без расширения DX10) вокруг формата пикселей и размеров, готовый к дописыванию данных блоков/пикселей.
    fn header(
        width: u32,
        height: u32,
        pf_flags: u32,
        fourcc_tag: u32,
        rgb_bit_count: u32,
        masks: [u32; 4],
    ) -> Vec<u8> {
        let mut h = vec![0u8; HEADER_LEN];
        h[0..4].copy_from_slice(b"DDS ");
        h[4..8].copy_from_slice(&124u32.to_le_bytes());
        h[12..16].copy_from_slice(&height.to_le_bytes());
        h[16..20].copy_from_slice(&width.to_le_bytes());
        h[76..80].copy_from_slice(&32u32.to_le_bytes());
        h[80..84].copy_from_slice(&pf_flags.to_le_bytes());
        h[84..88].copy_from_slice(&fourcc_tag.to_le_bytes());
        h[88..92].copy_from_slice(&rgb_bit_count.to_le_bytes());
        h[92..96].copy_from_slice(&masks[0].to_le_bytes());
        h[96..100].copy_from_slice(&masks[1].to_le_bytes());
        h[100..104].copy_from_slice(&masks[2].to_le_bytes());
        h[104..108].copy_from_slice(&masks[3].to_le_bytes());
        h
    }

    fn dxt1_header(width: u32, height: u32) -> Vec<u8> {
        header(width, height, DDPF_FOURCC, FOURCC_DXT1, 0, [0; 4])
    }

    fn word565(r5: u16, g6: u16, b5: u16) -> u16 {
        (r5 << 11) | (g6 << 5) | b5
    }

    #[test]
    fn rejects_short_buffers_before_touching_the_header() {
        assert!(matches!(decode(&[0u8; 4]), Err(DdsError::TooShort)));
    }

    #[test]
    fn rejects_missing_magic() {
        let mut bytes = dxt1_header(4, 4);
        bytes[0] = b'X';
        assert!(matches!(decode(&bytes), Err(DdsError::BadMagic)));
    }

    #[test]
    fn rejects_dx10_extended_header() {
        let bytes = header(4, 4, DDPF_FOURCC, FOURCC_DX10, 0, [0; 4]);
        assert!(matches!(
            decode(&bytes),
            Err(DdsError::Dx10HeaderUnsupported)
        ));
    }

    #[test]
    fn rejects_cube_maps_and_volume_textures() {
        let mut cube = dxt1_header(4, 4);
        cube[112..116].copy_from_slice(&DDSCAPS2_CUBEMAP.to_le_bytes());
        cube.extend_from_slice(&[0u8; 8]);
        assert!(matches!(decode(&cube), Err(DdsError::CubeMapUnsupported)));

        let mut volume = dxt1_header(4, 4);
        volume[112..116].copy_from_slice(&DDSCAPS2_VOLUME.to_le_bytes());
        volume.extend_from_slice(&[0u8; 8]);
        assert!(matches!(
            decode(&volume),
            Err(DdsError::VolumeTextureUnsupported)
        ));
    }

    #[test]
    fn rejects_unknown_fourcc_and_unknown_pixel_format() {
        let unknown_fourcc = header(4, 4, DDPF_FOURCC, fourcc(b"ATI2"), 0, [0; 4]);
        assert!(matches!(
            decode(&unknown_fourcc),
            Err(DdsError::UnsupportedPixelFormat { .. })
        ));

        // Ни DDPF_FOURCC, ни DDPF_RGB: декодеру нечего истолковать.
        let unknown_format = header(4, 4, 0, 0, 0, [0; 4]);
        assert!(matches!(
            decode(&unknown_format),
            Err(DdsError::UnsupportedPixelFormat { .. })
        ));
    }

    #[test]
    fn rejects_oversized_dimensions_before_allocating() {
        let bytes = dxt1_header(u16::MAX as u32 * 64, u16::MAX as u32 * 64);
        assert!(matches!(decode(&bytes), Err(DdsError::TooLarge { .. })));
    }

    /// Регрессия DoS нулевого измерения: `width = 0, height = u32::MAX` обращает произведение `width * height`, по которому гейтит `TooLarge`, в 0, оно проходило эту проверку и гоняло цикл `height` (4294967295) раз в `decode_masked`, замер 1.087 с на 128-байтовом входе. `decode` обязан отвергнуть это сразу и быстро.
    #[test]
    fn rejects_zero_width_promptly() {
        let masks = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000];
        let bytes = header(0, u32::MAX, DDPF_RGB | DDPF_ALPHAPIXELS, 0, 32, masks);
        let started = std::time::Instant::now();
        assert!(matches!(
            decode(&bytes),
            Err(DdsError::ZeroDimension {
                width: 0,
                height: u32::MAX
            })
        ));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "zero-width DDS must be rejected promptly, not after an unbounded loop"
        );
    }

    #[test]
    fn rejects_zero_height_promptly() {
        let bytes = dxt1_header(u32::MAX, 0);
        let started = std::time::Instant::now();
        assert!(matches!(
            decode(&bytes),
            Err(DdsError::ZeroDimension {
                width: u32::MAX,
                height: 0
            })
        ));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "zero-height DDS must be rejected promptly, not after an unbounded loop"
        );
    }

    /// Регрессия: `dwPitchOrLinearSize` молча игнорировался, и корректный файл с выровненным шагом строки (24 bpp при нечётной ширине, выравнивание на 4 байта) декодировал вторую строку с неверного смещения. Образ 3x2 24 bpp: естественная строка 9 байт, объявленный шаг 12.
    #[test]
    fn honors_declared_row_pitch_for_padded_rows() {
        let masks = [0xFF_0000, 0x00FF00, 0x0000FF, 0];
        let mut bytes = header(3, 2, DDPF_RGB, 0, 24, masks);
        bytes[8..12].copy_from_slice(&DDSD_PITCH.to_le_bytes());
        bytes[20..24].copy_from_slice(&12u32.to_le_bytes());
        // Строка 0: 3 BGR-пикселя (9 байт) + 3 байта набивки до объявленного шага 12.
        bytes.extend_from_slice(&[
            0x01, 0x02, 0x03, // pixel (0,0): B,G,R
            0x04, 0x05, 0x06, // pixel (1,0)
            0x07, 0x08, 0x09, // pixel (2,0)
            0xAA, 0xAA, 0xAA, // padding — must be skipped, not read as pixel data
        ]);
        // Строка 1: ещё 3 BGR-пикселя, начиная со смещения 12 (объявленный шаг), а не 9 (естественная строка), плюс та же хвостовая набивка (размер поверхности — `pitch * height`, включая после последней строки).
        bytes.extend_from_slice(&[
            0x10, 0x20, 0x30, // pixel (0,1)
            0x40, 0x50, 0x60, // pixel (1,1)
            0x70, 0x80, 0x90, // pixel (2,1)
            0xAA, 0xAA, 0xAA, // padding
        ]);
        let canvas = decode(&bytes).expect("valid padded-pitch uncompressed DDS");
        assert_eq!((canvas.w, canvas.h), (3, 2));
        assert_eq!(canvas.get(0, 0), argb(255, 0x03, 0x02, 0x01));
        assert_eq!(canvas.get(1, 0), argb(255, 0x06, 0x05, 0x04));
        assert_eq!(canvas.get(2, 0), argb(255, 0x09, 0x08, 0x07));
        assert_eq!(canvas.get(0, 1), argb(255, 0x30, 0x20, 0x10));
        assert_eq!(canvas.get(1, 1), argb(255, 0x60, 0x50, 0x40));
        assert_eq!(canvas.get(2, 1), argb(255, 0x90, 0x80, 0x70));
    }

    /// Объявленный шаг уже естественной строки не вмещает строку (и срез на пиксель в `decode_masked` вышел бы за строку), поэтому он считается битым полем заголовка и игнорируется в пользу естественного `width * bytes_per_pixel`, а не берётся как есть.
    #[test]
    fn ignores_a_declared_pitch_narrower_than_one_row() {
        let masks = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000];
        let mut bytes = header(1, 1, DDPF_RGB | DDPF_ALPHAPIXELS, 0, 32, masks);
        bytes[8..12].copy_from_slice(&DDSD_PITCH.to_le_bytes());
        bytes[20..24].copy_from_slice(&1u32.to_le_bytes()); // one byte: narrower than 4bpp * 1px
        bytes.extend_from_slice(&[0x33, 0x22, 0x11, 0x80]);
        let canvas = decode(&bytes).expect("undersized declared pitch must not be honored");
        assert_eq!(canvas.get(0, 0), argb(0x80, 0x11, 0x22, 0x33));
    }

    #[test]
    fn rejects_non_contiguous_channel_mask() {
        // 0x0000FF0F: биты 0-3 и 8-15 при невыставленных 4-7 между ними — допустимый u32, но не непрерывное битовое поле.
        let masks = [0x0000_FF0F, 0, 0, 0];
        let bytes = header(1, 1, DDPF_RGB, 0, 16, masks);
        assert!(matches!(
            decode(&bytes),
            Err(DdsError::NonContiguousMask { mask: 0x0000_FF0F })
        ));
    }

    #[test]
    fn rejects_truncated_block_payload() {
        let mut bytes = dxt1_header(4, 4);
        bytes.extend_from_slice(&[0u8; 4]); // BC1 needs 8 bytes for one 4x4 block.
        assert!(matches!(decode(&bytes), Err(DdsError::TruncatedBlockData)));
    }

    #[test]
    fn decodes_bc1_four_color_opaque_block() {
        // color0 = белый (слово 565 `0xFFFF`), color1 = чёрный (`0x0000`): color0 > color1, ветка 4 непрозрачных цветов. 2/3 белого + 1/3 чёрного = 170 ровно (255*2/3); 1/3 белого + 2/3 чёрного = 85 ровно (255/3) — без остатка, усечение и округление к ближайшему не расходятся.
        let white = word565(0x1F, 0x3F, 0x1F);
        let black = word565(0, 0, 0);
        let mut block = Vec::new();
        block.extend_from_slice(&white.to_le_bytes());
        block.extend_from_slice(&black.to_le_bytes());
        // Индексы 0,1,2,3 для текселов 0..4, затем повтор, чтобы появились все четыре записи палитры.
        block.extend_from_slice(
            &0b_11_10_01_00_11_10_01_00_11_10_01_00_11_10_01_00u32.to_le_bytes(),
        );
        let mut bytes = dxt1_header(4, 4);
        bytes.extend_from_slice(&block);
        let canvas = decode(&bytes).expect("valid BC1 block");
        assert_eq!((canvas.w, canvas.h), (4, 4));
        assert_eq!(canvas.get(0, 0), 0xFF_FF_FF_FF); // index 0 -> color0 (white, opaque)
        assert_eq!(canvas.get(1, 0), 0xFF_00_00_00); // index 1 -> color1 (black, opaque)
        assert_eq!(canvas.get(2, 0), 0xFF_AA_AA_AA); // index 2 -> 170,170,170
        assert_eq!(canvas.get(3, 0), 0xFF_55_55_55); // index 3 -> 85,85,85
    }

    #[test]
    fn decodes_bc1_three_color_transparent_block() {
        // color0 (0x0000, чёрный) <= color1 (средний серый, слово 565 с чётным 8-битным расширением каждого канала, так что /2 точно): ветка 3 цвета + прозрачный.
        let black = word565(0, 0, 0);
        let gray = word565(16, 32, 16); // expands to (132, 130, 132), all even.
        assert_eq!(rgb565_to_rgb888(gray), (132, 130, 132));
        let mut block = Vec::new();
        block.extend_from_slice(&black.to_le_bytes());
        block.extend_from_slice(&gray.to_le_bytes());
        block.extend_from_slice(
            &0b_11_10_01_00_11_10_01_00_11_10_01_00_11_10_01_00u32.to_le_bytes(),
        );
        let mut bytes = dxt1_header(4, 4);
        bytes.extend_from_slice(&block);
        let canvas = decode(&bytes).expect("valid BC1 block");
        assert_eq!(canvas.get(0, 0), 0xFF_00_00_00); // index 0 -> color0 (black, opaque)
        assert_eq!(canvas.get(1, 0), argb(255, 132, 130, 132)); // index 1 -> color1
        assert_eq!(canvas.get(2, 0), argb(255, 66, 65, 66)); // index 2 -> average
        assert_eq!(canvas.get(3, 0), 0); // index 3 -> transparent black
    }

    #[test]
    fn decodes_bc1_over_two_by_two_blocks_and_clips_a_partial_block() {
        // Образу 5x5 нужно 2x2 = 4 блока (ceil(5/4) = 2 на ось); лишний столбец/строка краевых блоков должны обрезаться, а не читаться за границей или писаться за холстом.
        let white = word565(0x1F, 0x3F, 0x1F);
        let black = word565(0, 0, 0);
        let mut solid_white_block = Vec::new();
        solid_white_block.extend_from_slice(&white.to_le_bytes());
        solid_white_block.extend_from_slice(&black.to_le_bytes());
        solid_white_block.extend_from_slice(&0u32.to_le_bytes()); // every texel -> index 0 (white)
        let mut bytes = dxt1_header(5, 5);
        for _ in 0..4 {
            bytes.extend_from_slice(&solid_white_block);
        }
        let canvas = decode(&bytes).expect("valid BC1 image spanning 4 blocks");
        assert_eq!((canvas.w, canvas.h), (5, 5));
        assert!(canvas.px.iter().all(|&pixel| pixel == 0xFF_FF_FF_FF));
    }

    #[test]
    fn decodes_bc2_explicit_alpha_nibbles() {
        // Явная 4-битная альфа на тексел: nibble 0xA → (0xA<<4)|0xA = 0xAA; nibble 0x3 → 0x33. Цветовой блок: палитра белый/чёрный в непрозрачном режиме (значения проверяет тест BC1), тексел 0 берёт index0 (белый), тексел 1 — index1 (чёрный).
        let alpha_bits: u64 = 0xA | (0x3 << 4); // texel0 nibble=0xA, texel1 nibble=0x3
        let white = word565(0x1F, 0x3F, 0x1F);
        let black = word565(0, 0, 0);
        let mut block = Vec::new();
        block.extend_from_slice(&alpha_bits.to_le_bytes());
        block.extend_from_slice(&white.to_le_bytes());
        block.extend_from_slice(&black.to_le_bytes());
        // 2 бита на тексел, LSB-first: тексел0 bits[1:0]=00 (index0/белый), тексел1 bits[3:2]=01 (index1/чёрный), остальные по умолчанию index0.
        block.extend_from_slice(&(1u32 << 2).to_le_bytes());
        let mut bytes = header(4, 4, DDPF_FOURCC, FOURCC_DXT3, 0, [0; 4]);
        bytes.extend_from_slice(&block);
        let canvas = decode(&bytes).expect("valid BC2 block");
        assert_eq!(canvas.get(0, 0), argb(0xAA, 255, 255, 255));
        assert_eq!(canvas.get(1, 0), argb(0x33, 0, 0, 0));
    }

    #[test]
    fn decodes_bc3_eight_alpha_interpolated_mode() {
        // a0=224 > a1=0: режим 8 интерполированных значений. 224/7 = 32 ровно, поэтому каждый шаг ложится на целое при любом округлении: 192,160,128,96,64,32.
        let a0 = 224u8;
        let a1 = 0u8;
        assert_eq!(
            bc3_alpha_palette(a0, a1),
            [224, 0, 192, 160, 128, 96, 64, 32]
        );
    }

    #[test]
    fn decodes_bc3_six_alpha_interpolated_mode() {
        // a0=0 <= a1=200: режим 6 интерполированных значений. По спецификации alpha2=(4*a0+1*a1)/5, alpha3=(3*a0+2*a1)/5, alpha4=(2*a0+3*a1)/5, alpha5=(1*a0+4*a1)/5 — палитра идёт от почти-a0 (индекс 2) к почти-a1 (индекс 5). При a0=0, a1=200 и 200/5 = 40 ровно: 40,80,120,160; индексы 6/7 фиксированы 0/255.
        assert_eq!(
            bc3_alpha_palette(0, 200),
            [0, 200, 40, 80, 120, 160, 0, 255]
        );
    }

    #[test]
    fn decodes_bc3_full_block_combining_alpha_and_color() {
        let a0 = 224u8;
        let a1 = 0u8;
        let alpha_indices: u64 = 1 << 3; // texel0 -> code0 (224), texel1 -> code1 (0)
        let white = word565(0x1F, 0x3F, 0x1F);
        let black = word565(0, 0, 0);
        let mut block = Vec::new();
        block.push(a0);
        block.push(a1);
        block.extend_from_slice(&alpha_indices.to_le_bytes()[0..6]);
        block.extend_from_slice(&white.to_le_bytes());
        block.extend_from_slice(&black.to_le_bytes());
        // Та же LSB-first 2-битная конвенция, что в тесте BC2 выше.
        block.extend_from_slice(&(1u32 << 2).to_le_bytes());
        let mut bytes = header(4, 4, DDPF_FOURCC, FOURCC_DXT5, 0, [0; 4]);
        bytes.extend_from_slice(&block);
        let canvas = decode(&bytes).expect("valid BC3 block");
        assert_eq!(canvas.get(0, 0), argb(224, 255, 255, 255));
        assert_eq!(canvas.get(1, 0), argb(0, 0, 0, 0));
    }

    #[test]
    fn decodes_a8r8g8b8_uncompressed() {
        // Точно шипнутый вариант: маски R=00FF0000, G=0000FF00, B=000000FF, A=FF000000, little-endian байты в памяти B,G,R,A.
        let masks = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000];
        let mut bytes = header(1, 1, DDPF_RGB | DDPF_ALPHAPIXELS, 0, 32, masks);
        bytes.extend_from_slice(&[0x33, 0x22, 0x11, 0x80]); // B,G,R,A
        let canvas = decode(&bytes).expect("valid uncompressed DDS");
        assert_eq!(canvas.get(0, 0), argb(0x80, 0x11, 0x22, 0x33));
    }

    #[test]
    fn decodes_r5g6b5_uncompressed_16bpp_without_alpha_mask() {
        let masks = [0xF800, 0x07E0, 0x001F, 0];
        let mut bytes = header(1, 1, DDPF_RGB, 0, 16, masks);
        let pixel = word565(0x1F, 0, 0); // pure red
        bytes.extend_from_slice(&pixel.to_le_bytes());
        let canvas = decode(&bytes).expect("valid uncompressed 16bpp DDS");
        assert_eq!(canvas.get(0, 0), argb(255, 255, 0, 0));
    }

    #[test]
    fn rejects_truncated_uncompressed_payload() {
        let masks = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000];
        let mut bytes = header(2, 1, DDPF_RGB | DDPF_ALPHAPIXELS, 0, 32, masks);
        bytes.extend_from_slice(&[0, 0, 0, 0]); // only one of two pixels present
        assert!(matches!(decode(&bytes), Err(DdsError::TruncatedBlockData)));
    }

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn decodes_real_shipped_dds_files() {
        // Зависит от настоящей папки игры; чисто пропускается в CI/песочницах без смонтированного тома. Точечно проверяет по одному шипнутому файлу каждого из четырёх наблюдаемых вариантов.
        let samples: &[(&str, u32, u32)] = &[
            ("textures/art/graffity_1.dds", 256, 128),
            ("textures/floor/bigfloor_11.dds", 512, 512),
            (
                "textures/power_of_law/tile/pd_met_constr_alpha.dds",
                512,
                512,
            ),
            ("textures/publishes/drone_observer_omni.dds", 64, 128),
        ];
        let assets = crate::data::Assets::new(crate::test_support::paths::game_dir());
        for (relative, width, height) in samples {
            let Some(bytes) = assets.read_bytes(relative) else {
                continue;
            };
            let canvas = decode(&bytes).unwrap_or_else(|error| {
                panic!("{relative}: {error}");
            });
            assert_eq!((canvas.w, canvas.h), (*width, *height), "{relative}");
        }
    }

    /// Сплошной блок BC1 одного плоского цвета (режим 4 непрозрачных цветов, каждый индекс тексела 0).
    fn solid_bc1_block(word: u16) -> Vec<u8> {
        let mut block = Vec::new();
        block.extend_from_slice(&word.to_le_bytes()); // color0
        block.extend_from_slice(&0u16.to_le_bytes()); // color1 = black; color0 > color1 (opaque)
        block.extend_from_slice(&0u32.to_le_bytes()); // every texel -> index 0 (color0)
        block
    }

    #[test]
    fn decode_mip_chain_reads_every_shipped_level_in_the_files_own_concatenated_layout() {
        // База BC1 8x8 (2x2 = 4 блока, сплошной белый) + один mip-уровень 4x4 (1 блок, сплошной красный), `DDSD_MIPMAPCOUNT` выставлен, `dwMipMapCount = 2`.
        let mut bytes = dxt1_header(8, 8);
        bytes[8..12].copy_from_slice(&DDSD_MIPMAPCOUNT.to_le_bytes());
        bytes[28..32].copy_from_slice(&2u32.to_le_bytes());
        let white = word565(0x1F, 0x3F, 0x1F);
        let red = word565(0x1F, 0, 0);
        for _ in 0..4 {
            bytes.extend_from_slice(&solid_bc1_block(white));
        }
        bytes.extend_from_slice(&solid_bc1_block(red));

        let levels = decode_mip_chain(&bytes).expect("valid 2-level BC1 chain");
        assert_eq!(levels.len(), 2);
        assert_eq!((levels[0].w, levels[0].h), (8, 8));
        assert!(levels[0].px.iter().all(|&pixel| pixel == 0xFF_FF_FF_FF));
        assert_eq!((levels[1].w, levels[1].h), (4, 4));
        assert!(levels[1]
            .px
            .iter()
            .all(|&pixel| pixel == argb(255, 255, 0, 0)));

        // `decode` (только уровень 0) обязан совпасть с уровнем 0 у `decode_mip_chain` — контракт, на котором держатся прежние вызывающие. У `Canvas` нет `PartialEq`, поля сравниваются напрямую.
        let level0_only = decode(&bytes).expect("decode still reads level 0 alone");
        assert_eq!((level0_only.w, level0_only.h), (levels[0].w, levels[0].h));
        assert_eq!(level0_only.px, levels[0].px);
    }

    #[test]
    fn a_file_with_no_mipmapcount_flag_decodes_a_single_level() {
        let bytes = dxt1_header(4, 4); // `header()` never sets DDSD_MIPMAPCOUNT
        let mut bytes = bytes;
        bytes.extend_from_slice(&solid_bc1_block(word565(0x1F, 0x3F, 0x1F)));
        let levels = decode_mip_chain(&bytes).expect("valid single-level BC1 file");
        assert_eq!(levels.len(), 1);
        assert_eq!((levels[0].w, levels[0].h), (4, 4));
    }

    #[test]
    fn a_bogus_huge_mipmapcount_is_capped_not_trusted() {
        // Враждебный/битый `dwMipMapCount` не должен пускать неограниченный цикл по уровням: зажим `MAX_MIP_LEVELS`, затем число уровней настоящей пирамиды до 1 по обеим сторонам (у базы 4x4 ровно 3: 4x4, 2x2, 1x1).
        let mut bytes = dxt1_header(4, 4);
        bytes[8..12].copy_from_slice(&DDSD_MIPMAPCOUNT.to_le_bytes());
        bytes[28..32].copy_from_slice(&u32::MAX.to_le_bytes());
        let started = std::time::Instant::now();
        // Данных на один настоящий блок (уровня 0): декодирование уровня 1 (2x2 пирамиды) обязано упасть на усечённых данных, а не повиснуть.
        bytes.extend_from_slice(&solid_bc1_block(word565(0x1F, 0x3F, 0x1F)));
        assert!(matches!(
            decode_mip_chain(&bytes),
            Err(DdsError::TruncatedBlockData)
        ));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "a bogus dwMipMapCount must be rejected promptly, not after an unbounded loop"
        );
    }

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn decode_mip_chain_reads_every_level_of_the_real_10_level_shipped_file() {
        // Зависит от настоящей папки игры; чисто пропускается в CI/песочницах без смонтированного тома. `pd_met_constr_alpha.dds` — пример «один шипнутый файл с 10 уровнями» из плана (BC3/DXT3, база 512x512).
        let Some(bytes) = crate::data::Assets::new(crate::test_support::paths::game_dir())
            .read_bytes("textures/power_of_law/tile/pd_met_constr_alpha.dds")
        else {
            return;
        };
        let levels = decode_mip_chain(&bytes).expect("valid shipped 10-level DDS");
        assert_eq!(levels.len(), 10);
        let mut expected = (512u32, 512u32);
        for level in &levels {
            assert_eq!((level.w, level.h), expected);
            expected = ((expected.0 / 2).max(1), (expected.1 / 2).max(1));
        }
        assert_eq!(expected, (1, 1), "the last level must reach 1x1");
    }
}
