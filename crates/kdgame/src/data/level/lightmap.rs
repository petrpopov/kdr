//! Читатель `root/general/lightmap/dat` — запечённого атласа лайтмапа уровня.
//!
//! `sub_41E040` (место вызова `0x41FA7A`, стадия прогресса `ld_loadlevellght`) грузит эту секцию в синглтон-текстуру с ключом по уровню, под гейтом `system.video.lightmaps` (умолчание `1`, `sub_4908A0`). Раскладка — 16-байтовый заголовок `u32 width, u32 height, u32 bpp, u32 size`, затем `size = width * height * bpp / 8` сырых байт. Файлов лайтмапов на диске нет: каждая поставочная карта встраивает один атлас RGB 1024×1024×24bpp.
//! Нагрузка — в родной раскладке изображения движка: строки СНИЗУ ВВЕРХ, каналы BGR. Обе — конвенции самого TGA, и обычный путь текстур обе учитывает (декодер TGA `skin_ui` переворачивает изображение снизу вверх в холст с началом слева сверху и переставляет BGR в RGB), поэтому БАЗОВЫЙ набор UV меряется как с началом слева сверху, и ни одна поставочная текстура не выглядит с перепутанными каналами. Эта же секция — безголовый сырой блоб: дескриптора нет, декодер не проходит, и ничто не поправило. Прочитанная как RGB сверху вниз, она кладёт освещение каждой поверхности не на ту часть атласа И делает каждый тёплый свет холодным.
//! Порядок строк установлен подсчётом по всему корпусу, а не на глаз по рендеру (`examples/dump_lightmap_atlas.rs`): два треугольника с общим мировым ребром в одной плоскости — две половины одной непрерывной поверхности, так что верный UV1 заставляет их сэмплировать соседние тексели атласа. Среднему скачку яркости через ребро для тождественного отображения и каждого переворота/транспонирования: **тождество проигрывает на 32 картах из 32**; переворот по V выигрывает однозначно на 27 и близкий второй на остальных 5, снижая относительный разрыв примерно втрое (`h_house` 0.113 -> 0.033, `china_town` 0.157 -> 0.047, `factory` 0.243 -> 0.083). Это не артефакт попадания в тёмную область атласа: переворот по V одновременно поднимает среднюю сэмплируемую яркость на каждой карте (`suburbia` 88.9 -> 112.2).
//! Порядок каналов установлен по ОРИГИНАЛУ под wine: замер цветового баланса его отрисованных бликов и сравнение с собственными самыми яркими текселями атласа. Блики оригинала ТЁПЛЫЕ: красное к синему 1.41 в верхнем перцентиле яркости `h_house` и 1.23 в ярком диапазоне `china_town`. Чтение первого канала нагрузки как красного делает те же тексели холодными — 0.62 и 0.82, а как синего даёт 1.60 и 1.21, что совпадает с оригиналом. Порт рисовал лужу света каждого уличного фонаря не тем оттенком. См. `crates/kdgame/recon/LEVEL-FORMAT.md` и `recon/raw/sub_41E040.c`.

use super::document::{LevelError, LevelErrorKind};

/// Единственная битность в поставочном корпусе и единственная, которую принимает читатель.
const SUPPORTED_BPP: u32 = 24;
/// 2048×2048 RGBA — 16 МиБ: самый крупный поставочный атлас — `hide_fact` «Власти Закона» (2048×2048×24bpp, 12 МиБ нагрузки), у КДР все 1024×1024. Бюджет — ровно этот атлас, чтобы враждебный заголовок не вызвал большое резервирование.
const MAX_RGBA_BYTES: usize = 2048 * 2048 * 4;

/// Декодированный запечённый атлас лайтмапа, уже развёрнутый в RGBA8 с непрозрачной альфой.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LightmapAtlas {
    pub width: u32,
    pub height: u32,
    /// `width * height * 4` байт; исходный RGB с альфой, принудительно 255.
    pub rgba: Vec<u8>,
    /// Поле `size` заголовка, когда оно расходится с `width * height * bpp / 8`.
    ///
    /// `gigamarket` несёт `0x17300000` там, где верно `0x00300000` — один испорченный старший байт, — при том что нагрузка ровно нужной длины. Оригинал размеряет буфер изображения по `width`/`height`/`bpp` (`sub_4B4EC0`), но затем читает в него `size` байт (`sub_41E040`), так что на этой карте стоковый движок читает 389 МБ в аллокацию 3 МБ. Порт выводит длину из размеров и записывает ложное поле здесь.
    pub declared_size_mismatch: Option<u32>,
}

fn error(level: &str, section: &str, offset: usize, kind: LevelErrorKind) -> LevelError {
    LevelError {
        level: level.to_string(),
        section: section.to_string(),
        offset,
        kind,
    }
}

/// Декодирует нагрузку `root/general/lightmap/dat`, разворачивая RGB в RGBA.
///
/// # Errors
/// Структурированная [`LevelError`] — паники никогда — на нагрузку короче, чем требуют размеры, неподдерживаемую битность, нулевые размеры или атлас сверх бюджета аллокации. Поле `size`, расходящееся с размерами, записывается, а не отвергается.
pub fn parse(
    level: &str,
    section: &str,
    payload_start: usize,
    payload: &[u8],
) -> Result<LightmapAtlas, LevelError> {
    const HEADER_BYTES: usize = 16;
    if payload.len() < HEADER_BYTES {
        return Err(error(
            level,
            section,
            payload_start,
            LevelErrorKind::Truncated {
                needed: HEADER_BYTES,
                remaining: payload.len(),
            },
        ));
    }
    let word = |index: usize| {
        let at = index * 4;
        u32::from_le_bytes([
            payload[at],
            payload[at + 1],
            payload[at + 2],
            payload[at + 3],
        ])
    };
    let (width, height, bpp, declared) = (word(0), word(1), word(2), word(3));

    if bpp != SUPPORTED_BPP {
        return Err(error(
            level,
            section,
            payload_start + 8,
            LevelErrorKind::UnsupportedLightmapDepth { bpp },
        ));
    }
    if width == 0 || height == 0 {
        return Err(error(
            level,
            section,
            payload_start,
            LevelErrorKind::BadCount {
                expected: 1,
                got: 0,
            },
        ));
    }

    // Размер приёмника задаётся до доверия `declared`, чтобы враждебный заголовок дал ошибку, а не многогигабайтное резервирование.
    let pixels = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| usize::try_from(pixels).ok())
        .ok_or_else(|| {
            error(
                level,
                section,
                payload_start,
                LevelErrorKind::ResourceLimit {
                    resource: "lightmap pixels",
                    limit: MAX_RGBA_BYTES / 4,
                },
            )
        })?;
    let rgba_bytes = pixels
        .checked_mul(4)
        .filter(|n| *n <= MAX_RGBA_BYTES)
        .ok_or_else(|| {
            error(
                level,
                section,
                payload_start,
                LevelErrorKind::ResourceLimit {
                    resource: "lightmap RGBA bytes",
                    limit: MAX_RGBA_BYTES,
                },
            )
        })?;

    // Число байт берётся из размеров, а не из `declared`: почему доверять полю опасно — `LightmapAtlas::declared_size_mismatch`.
    let expected = pixels * (SUPPORTED_BPP as usize / 8);
    let declared_size_mismatch = (declared as usize != expected).then_some(declared);
    let body = payload
        .get(HEADER_BYTES..HEADER_BYTES + expected)
        .ok_or_else(|| {
            error(
                level,
                section,
                payload_start + HEADER_BYTES,
                LevelErrorKind::Truncated {
                    needed: expected,
                    remaining: payload.len() - HEADER_BYTES,
                },
            )
        })?;

    let mut rgba: Vec<u8> = Vec::new();
    rgba.try_reserve_exact(rgba_bytes).map_err(|_| {
        error(
            level,
            section,
            payload_start,
            LevelErrorKind::Allocation {
                resource: "lightmap atlas",
            },
        )
    })?;
    // Строки хранятся СНИЗУ ВВЕРХ, каналы BGR — родная раскладка изображения движка, то есть TGA; оба замера и почему базовому набору UV и обычным текстурам поправки не нужны — в доке модуля.
    let row_bytes = width as usize * 3;
    for row in (0..height as usize).rev() {
        for texel in body[row * row_bytes..(row + 1) * row_bytes].chunks_exact(3) {
            rgba.extend_from_slice(&[texel[2], texel[1], texel[0], 255]);
        }
    }

    Ok(LightmapAtlas {
        width,
        height,
        rgba,
        declared_size_mismatch,
    })
}

#[cfg(test)]
mod budget_tests {
    use super::*;

    fn atlas(width: u32, height: u32) -> Vec<u8> {
        let body = (width * height * 3) as usize;
        let mut bytes = Vec::with_capacity(16 + body);
        for word in [width, height, 24, body as u32] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes.resize(16 + body, 0);
        bytes
    }

    #[test]
    fn a_2048_atlas_like_hide_fact_loads_and_a_larger_one_is_refused() {
        let ok = parse(
            "hide_fact",
            "root/general/lightmap/dat",
            0,
            &atlas(2048, 2048),
        )
        .expect("атлас hide_fact «Власти Закона» в бюджете");
        assert_eq!((ok.width, ok.height), (2048, 2048));
        assert!(parse("x", "root/general/lightmap/dat", 0, &atlas(4096, 2048)).is_err());
    }
}
