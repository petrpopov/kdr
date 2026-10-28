//! HD-атлас растрового шрифта `.mlf`: тот же атлас в большем разрешении, чтобы глифы рисовались на холсте с множителем без блочности.
//!
//! Раскладка текста остаётся в ЛОГИЧЕСКИХ пикселях оригинала (метрики, переносы, позиции — [`super::font::Font`]), а сам глиф берётся из этого атласа и кладётся в прямоугольник в `scale` раз больше. Прямоугольник глифа в HD-атласе — прямоугольник оригинала, умноженный на `scale`.
//!
//! Два источника атласа:
//! * готовый файл `kdrport_hd/<игра>/fonts/<имя>.tga` ровно в `scale` раз больше атласа (в нём покрытие — альфа, если она не вся непрозрачна, иначе яркость зелёного канала): [`HdAtlas::from_picture`];
//! * иначе атлас строится увеличением оригинала ([`upscale`], фильтр по умолчанию — [`HdFilter::DEFAULT`]).
//!
//! # Почему не просто «ближайший» и не билинейный
//! Оригинальный глиф — 8-битное покрытие, нарисованное под один пиксель экрана: штрих в 1-2 пикселя. «Ближайший» даёт те же ступеньки, только крупнее; билинейный даёт мыльные штрихи. Бикубика Катмулла-Рома восстанавливает форму края, а следом кривая контраста сужает переход покрытия до ~1-2 HD-пикселей: край становится чётким, ореола нет (покрытие зажато в 0..255, отрицательные доли фильтра не рисуются).

/// Атлас в увеличенном разрешении: один байт покрытия на пиксель, строки сверху.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdAtlas {
    /// Во сколько раз атлас больше оригинала.
    pub scale: u32,
    pub width: u32,
    pub height: u32,
    pub coverage: Vec<u8>,
}

/// Ячейка шрифта, куда кладут HD-атлас: пустая, пока ничего не просили. Отдельный тип, чтобы `Font` оставался `Clone`/`Eq`, а литералы шрифтов в тестах — короткими (`Default::default()`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HdAtlasSlot(std::sync::OnceLock<HdAtlas>);

impl HdAtlasSlot {
    /// Кладёт готовый атлас (из файла); `false`, если ячейка уже занята.
    pub fn set(&self, atlas: HdAtlas) -> bool {
        self.0.set(atlas).is_ok()
    }

    /// Атлас, а если его не положили — построенный `build`.
    pub fn get_or_build(&self, build: impl FnOnce() -> HdAtlas) -> &HdAtlas {
        self.0.get_or_init(build)
    }
}

/// Ядро увеличения.
#[cfg_attr(
    not(feature = "internals"),
    expect(
        dead_code,
        reason = "остальные ядра — для сравнения фильтров в примере dump_font_hd"
    )
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kernel {
    Nearest,
    Bilinear,
    /// Бикубика Катмулла-Рома: проходит через исходные точки, края не размывает.
    CatmullRom,
    Lanczos3,
}

/// Фильтр увеличения: ядро и кривая контраста поверх него.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HdFilter {
    pub kernel: Kernel,
    /// Покрытие `c` в долях `0..1` превращается в `smoothstep((c - low) / (high - low))`; `None` — без кривой.
    pub curve: Option<(f32, f32)>,
}

impl HdFilter {
    /// Выбор по сравнению на `smallest`, `msg_s`, `biggest` (см. отчёт задачи).
    pub const DEFAULT: HdFilter = HdFilter {
        kernel: Kernel::CatmullRom,
        curve: Some((0.18, 0.82)),
    };
}

fn weight(kernel: Kernel, t: f32) -> f32 {
    let x = t.abs();
    match kernel {
        Kernel::Nearest => {
            if x < 0.5 {
                1.0
            } else {
                0.0
            }
        }
        Kernel::Bilinear => (1.0 - x).max(0.0),
        Kernel::CatmullRom => {
            if x < 1.0 {
                1.5 * x * x * x - 2.5 * x * x + 1.0
            } else if x < 2.0 {
                -0.5 * x * x * x + 2.5 * x * x - 4.0 * x + 2.0
            } else {
                0.0
            }
        }
        Kernel::Lanczos3 => {
            if x < 1e-6 {
                1.0
            } else if x < 3.0 {
                let px = std::f32::consts::PI * x;
                3.0 * px.sin() * (px / 3.0).sin() / (px * px)
            } else {
                0.0
            }
        }
    }
}

/// Полуширина ядра в исходных пикселях.
fn radius(kernel: Kernel) -> i32 {
    match kernel {
        Kernel::Nearest | Kernel::Bilinear => 1,
        Kernel::CatmullRom => 2,
        Kernel::Lanczos3 => 3,
    }
}

/// Таблица весов для одного измерения: для каждого выходного пикселя — первый исходный индекс и веса (сумма 1).
fn taps(kernel: Kernel, src_len: usize, scale: u32) -> Vec<(i32, Vec<f32>)> {
    let r = radius(kernel);
    (0..src_len as u32 * scale)
        .map(|o| {
            let u = (o as f32 + 0.5) / scale as f32 - 0.5;
            let base = u.floor() as i32;
            let first = base - r + 1;
            let mut weights: Vec<f32> = (first..=base + r)
                .map(|i| weight(kernel, u - i as f32))
                .collect();
            let sum: f32 = weights.iter().sum();
            if sum.abs() > 1e-6 {
                weights.iter_mut().for_each(|w| *w /= sum);
            }
            (first, weights)
        })
        .collect()
}

/// Увеличивает прямоугольник `w`×`h` покрытия в `scale` раз; за краями прямоугольника значения повторяются (соседний глиф атласа в расчёт не попадает).
#[must_use]
pub fn upscale_rect(src: &[u8], w: usize, h: usize, scale: u32, filter: HdFilter) -> Vec<u8> {
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let (ow, oh) = (w * scale as usize, h * scale as usize);
    let cols = taps(filter.kernel, w, scale);
    let rows = taps(filter.kernel, h, scale);
    let clamp = |i: i32, n: usize| i.clamp(0, n as i32 - 1) as usize;
    // Первый проход — по горизонтали.
    let mut mid = vec![0f32; ow * h];
    for y in 0..h {
        for (x, (first, weights)) in cols.iter().enumerate() {
            let mut acc = 0.0;
            for (k, &wt) in weights.iter().enumerate() {
                acc += wt * f32::from(src[y * w + clamp(first + k as i32, w)]);
            }
            mid[y * ow + x] = acc;
        }
    }
    let mut out = vec![0u8; ow * oh];
    for (y, (first, weights)) in rows.iter().enumerate() {
        for x in 0..ow {
            let mut acc = 0.0;
            for (k, &wt) in weights.iter().enumerate() {
                acc += wt * mid[clamp(first + k as i32, h) * ow + x];
            }
            let mut c = (acc / 255.0).clamp(0.0, 1.0);
            if let Some((low, high)) = filter.curve {
                let t = ((c - low) / (high - low)).clamp(0.0, 1.0);
                c = t * t * (3.0 - 2.0 * t);
            }
            out[y * ow + x] = (c * 255.0 + 0.5) as u8;
        }
    }
    out
}

/// Строит HD-атлас шрифта увеличением оригинала: каждый глиф — своим прямоугольником (его края не смешиваются с соседями по атласу), всё вне глифов — ноль.
#[must_use]
pub fn upscale(font: &super::font::Font, scale: u32, filter: HdFilter) -> HdAtlas {
    let scale = scale.max(1);
    let (aw, ah) = (font.atlas_width as usize, font.atlas_height as usize);
    let (width, height) = (aw as u32 * scale, ah as u32 * scale);
    let mut coverage = vec![0u8; width as usize * height as usize];
    for glyph in &font.glyphs {
        if glyph.width <= 0 || glyph.height <= 0 || glyph.x < 0 || glyph.y < 0 {
            continue;
        }
        let (gx, gy, gw, gh) = (
            glyph.x as usize,
            glyph.y as usize,
            glyph.width as usize,
            glyph.height as usize,
        );
        if gx + gw > aw || gy + gh > ah {
            continue;
        }
        let mut rect = Vec::with_capacity(gw * gh);
        for row in 0..gh {
            rect.extend_from_slice(&font.atlas[(gy + row) * aw + gx..(gy + row) * aw + gx + gw]);
        }
        let big = upscale_rect(&rect, gw, gh, scale, filter);
        let ow = gw * scale as usize;
        for row in 0..gh * scale as usize {
            let at = (gy * scale as usize + row) * width as usize + gx * scale as usize;
            coverage[at..at + ow].copy_from_slice(&big[row * ow..(row + 1) * ow]);
        }
    }
    HdAtlas {
        scale,
        width,
        height,
        coverage,
    }
}

impl HdAtlas {
    /// Атлас из готовой картинки (`kdrport_hd/.../fonts/<имя>.tga`): покрытие — альфа, если она не вся непрозрачна, иначе зелёный канал. `None`, если размер не `scale` раз больше атласа шрифта.
    #[must_use]
    pub fn from_picture(
        picture: &skin_ui::raster::Canvas,
        font: &super::font::Font,
        scale: u32,
    ) -> Option<HdAtlas> {
        if picture.w != font.atlas_width * scale || picture.h != font.atlas_height * scale {
            return None;
        }
        let has_alpha = picture.px.iter().any(|&p| p >> 24 != 0xFF);
        let coverage = picture
            .px
            .iter()
            .map(|&p| {
                if has_alpha {
                    (p >> 24) as u8
                } else {
                    (p >> 8) as u8
                }
            })
            .collect();
        Some(HdAtlas {
            scale,
            width: picture.w,
            height: picture.h,
            coverage,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_rectangle_stays_flat_under_every_kernel() {
        for kernel in [
            Kernel::Nearest,
            Kernel::Bilinear,
            Kernel::CatmullRom,
            Kernel::Lanczos3,
        ] {
            let filter = HdFilter {
                kernel,
                curve: None,
            };
            let out = upscale_rect(&[200; 9], 3, 3, 4, filter);
            assert_eq!(out.len(), 12 * 12);
            assert!(out.iter().all(|&v| v == 200), "{kernel:?}");
        }
    }

    #[test]
    fn the_curve_sharpens_an_edge_without_overshoot() {
        // Вертикальный край 0 | 255: с кривой переход уже, чем без неё.
        let src = [0, 0, 255, 255, 0, 0, 255, 255];
        let soft = upscale_rect(
            &src,
            4,
            2,
            4,
            HdFilter {
                kernel: Kernel::CatmullRom,
                curve: None,
            },
        );
        let sharp = upscale_rect(&src, 4, 2, 4, HdFilter::DEFAULT);
        let transition = |row: &[u8]| row.iter().filter(|&&v| v > 8 && v < 247).count();
        assert!(transition(&sharp[..16]) < transition(&soft[..16]));
        assert_eq!(sharp[0], 0);
        assert_eq!(sharp[15], 255);
    }

    #[test]
    fn a_glyph_does_not_bleed_into_its_atlas_neighbour() {
        let mut font = super::super::font::Font {
            line_height: 1,
            glyphs: vec![Default::default(); 256],
            atlas_width: 4,
            atlas_height: 1,
            atlas: vec![255, 255, 0, 0],
            hd: Default::default(),
        };
        font.glyphs[b'A' as usize] = super::super::font::Glyph {
            x: 0,
            y: 0,
            width: 2,
            height: 1,
            ..Default::default()
        };
        let atlas = upscale(&font, 4, HdFilter::DEFAULT);
        assert_eq!((atlas.width, atlas.height), (16, 4));
        assert!(atlas.coverage[..8].iter().all(|&v| v == 255));
        assert!(atlas.coverage[8..16].iter().all(|&v| v == 0), "чужое поле");
    }
}
