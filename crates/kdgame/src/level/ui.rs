//! Рисующая половина движка виджетов: [`Screen`] → плоский список обрезанных blit'ов.
//!
//! Целочисленная арифметика пикселей без wgpu; [`super::ui_pass`] делает квады (как
//! [`super::halo`]/[`super::halo_pass`]). Оригинал блитит в поверхность DirectDraw; шов — порта,
//! арифметика по обе стороны — оригинала.
//!
//! # Оригинал в порядке воспроизведения
//!
//! | what | where |
//! |---|---|
//! | absolute position + clip rectangle | `Widget::RecalcAbsolute` slot 38, `sub_4BAE00` |
//! | z-order (head first, TAIL ON TOP) | the child list walk in every slot 13/14/15/38 |
//! | which picture a `static` shows | `Static::SetState`, `sub_4BC060` |
//! | a paragraph's lines | `sub_4B9F50` |
//! | one glyph, clipped | `sub_4B9580` |
//! | the colour key that makes a picture's background vanish | `sub_4BC680` @ `0x4BC80D`, below |
//!
//! # Ключ цвета — ГОЛУБОЙ (дизассемблер)
//!
//! Интерфейсные `.tga` — 24-бит без альфы, 300 из 774 более чем на 15 % одного цвета (там
//! прозрачность); ключ ставит `SurfaceMgr::Load` (`sub_4BC680`), `0x4BC7EA..0x4BC82F`:
//!
//! ```text
//! [ebp-0x30] = DDPIXELFORMAT{dwSize = 0x20}
//! call 0x492930 ; the primary surface
//! call [ecx+0x54]                   ; slot 21 = GetPixelFormat
//! mov eax, [ebp-0x18]               ; +24 = dwBBitMask
//! or  eax, [ebp-0x1c]               ; +20 = dwGBitMask
//! mov [ebp-0x40], eax ; mov [ebp-0x3c], eax   ; DDCOLORKEY{low = high}
//! push 8                            ; DDCKEY_SRCBLT
//! call [ecx+0x74]                   ; slot 29 = SetColorKey
//! ```
//!
//! Зелёный | синий без красного — чистый голубой при любой глубине (`0x0000FFFF` на 32 bpp,
//! `0x07FF` в 565); данные согласны: доминирующий цвет тех 300 файлов — `FF FF 00` (B,G,R у TGA для
//! R=0, G=255, B=255). Ввод — не здесь: hit-test [`Screen::hit_test`], фокус и события
//! (`sub_4BB100`, `sub_4BAD60`, `WidgetMouseFocus`) — отдельный блок.

use super::assets::DecodedTexture;
use crate::logic::interface::{Body, Screen, Widget};
use crate::logic::text_scroll::cp1251_bytes;
use crate::model::font::Font;
use crate::model::text::{layout_paragraph, Paragraph};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// `left, top, right, bottom` в абсолютных пикселях устройства, справа и снизу полуоткрыто — как [`crate::logic::interface::Region`] и `sub_4763E0`.
pub type Rect = [i32; 4];

/// Как тексели квада попадают в кадр.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiBlend {
    /// Blit картинки с ключом источника из шапки модуля: тексель цвета голубого не пишется, остальные пишутся непрозрачно и умножаются на цвет квада.
    Picture = 0,
    /// Глиф `.mlf`: байт атласа — и покрытие, и яркость (`sub_4B9B00` разворачивает `*dst = 0x01010101 * b`), цвет целиком от квада.
    Glyph = 1,
}

/// Один blit: прямоугольник текстуры в прямоугольник кадра, 1:1. Никогда не масштабируется: оригинал блитит `RECT` в `RECT` через DirectDraw, арт нарисован под размер (из 41 виджета `GameScreen.txt` с картинкой все точно по размеру региона, кроме `metal` — его регион семивершинный ПОЛИГОН, а картинка 360x467 на пять пикселей шире его коробки). Обрезается, не сжимается.
///
/// HiDPI (решение порта): `dst` в ЛОГИЧЕСКИХ пикселях — раскладка идёт в `frame.width / ui_scale × frame.height / ui_scale`. `ui_scale` — целый множитель (`skin_ui::scene::GpuFrame::whole_ui_scale`), а когда у уровня есть HD-картинки и выбрано «авто» — кратный 1/16 ([`crate::logic::ui_scale::effective_ui_scale_f32`]). Умножение до физического буфера в одном месте — [`super::ui_pass::UiPass::set_frame`]; при целом множителе ни один квад 1×-текстуры не пересэмплируется, HD-текстуры сглаживаются трилинейно.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiQuad {
    /// Индекс в [`UiFrame::textures`].
    pub texture: usize,
    /// Куда на кадре, абсолютные пиксели.
    pub dst: Rect,
    /// Откуда в текстуре, в ЛОГИЧЕСКИХ пикселях картинки (тексели оригинала). У HD-текстуры ([`DecodedTexture::scale`] больше 1) [`super::ui_pass`] переводит их в тексели умножением на `scale`; раскладка и обрезка ([`clip_blit`]) об этом не знают.
    pub src: Rect,
    /// RGBA-множитель. У [`UiBlend::Picture`] белый для всего шипнутого; у [`UiBlend::Glyph`] — `text_color` виджета.
    pub color: [f32; 4],
    pub blend: UiBlend,
}

/// Текстура, на которую ссылаются квады кадра, с ключом кэша (логический путь картинки, `font:<face>` для атласа глифов).
#[derive(Debug, Clone)]
pub struct UiTexture {
    pub key: String,
    pub image: Arc<DecodedTexture>,
}

/// Один кадр интерфейсного оверлея в порядке отрисовки.
#[derive(Debug, Clone, Default)]
pub struct UiFrame {
    pub textures: Vec<UiTexture>,
    pub quads: Vec<UiQuad>,
}

impl UiFrame {
    #[must_use]
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.quads.is_empty()
    }

    /// Сколько квадов каждого вида — `(картинки, глифы)`; шов диагностики и GPU-смоука.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn counts(&self) -> (usize, usize) {
        let glyphs = self
            .quads
            .iter()
            .filter(|quad| quad.blend == UiBlend::Glyph)
            .count();
        (self.quads.len() - glyphs, glyphs)
    }
}

/// Одна загруженная гарнитура с атласом как текстурой.
#[derive(Debug)]
pub struct UiFont {
    pub font: Font,
    pub atlas: Arc<DecodedTexture>,
}

/// Разворачивает атлас `.mlf` в RGBA для GPU. `sub_4B9B00` пишет каждый байт источника в 32-битную поверхность как `*dst++ = 16843009 * b` (`16843009` = `0x01010101`, байт во все четыре канала); здесь тот же множитель, один раз при загрузке, а не на каждый blit.
#[must_use]
pub fn font_atlas_texture(font: &Font) -> Option<DecodedTexture> {
    if font.atlas_width == 0 || font.atlas_height == 0 {
        return None;
    }
    let mut rgba = Vec::with_capacity(font.atlas.len() * 4);
    for &byte in &font.atlas {
        rgba.extend_from_slice(&[byte, byte, byte, byte]);
    }
    DecodedTexture::new(font.atlas_width, font.atlas_height, rgba).ok()
}

/// HD-атлас гарнитуры как текстура: байт покрытия во все четыре канала, как у обычного ([`font_atlas_texture`]); [`DecodedTexture::scale`] — множитель атласа. Раскладка глифов остаётся в логических пикселях.
#[must_use]
pub fn hd_font_atlas_texture(font: &Font, scale: u32) -> Option<DecodedTexture> {
    if font.atlas_width == 0 || font.atlas_height == 0 {
        return None;
    }
    let atlas = font.hd_atlas(scale);
    if atlas.scale <= 1 || atlas.coverage.is_empty() {
        return None;
    }
    let mut rgba = Vec::with_capacity(atlas.coverage.len() * 4);
    for &byte in &atlas.coverage {
        rgba.extend_from_slice(&[byte, byte, byte, byte]);
    }
    let mut texture = DecodedTexture::new(atlas.width, atlas.height, rgba).ok()?;
    texture.scale = atlas.scale;
    Some(texture)
}

/// Картинки и гарнитуры, которые называет экран, — чтобы вызывающий загрузил их до первого кадра (оригинал грузит в конструкторах виджетов, `DXImage::Load` через `sub_4BCAF0`).
#[derive(Debug, Clone, Default)]
pub struct ScreenAssets {
    /// Логические пути без дублей в стабильном порядке.
    pub pictures: BTreeSet<String>,
    /// Имена гарнитур для `text_font`/`textbox_font`/`edit_font`/`multiedit_font`.
    pub fonts: BTreeSet<String>,
}

/// Расширения, которые понимает декодер текстур порта; прочее из колонки картинки пропускается: виджет `journal` в `GameScreen.txt` перечисляет `binks-kdr/sign.bik` третьим состоянием, и `crate::data::Assets::texture_rgba` тихо подставил бы по fallback расширения чужой `sign.tga` рядом.
const PICTURE_EXTENSIONS: [&str; 2] = [".tga", ".dds"];

fn is_picture(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    PICTURE_EXTENSIONS
        .iter()
        .any(|extension| lower.ends_with(extension))
}

/// Всё, что `draw_screen` запросит у [`UiResources`].
#[must_use]
pub fn screen_assets(screen: &Screen) -> ScreenAssets {
    let mut assets = ScreenAssets::default();
    let picture = |path: &str, assets: &mut ScreenAssets| {
        if !path.is_empty() && is_picture(path) {
            assets.pictures.insert(path.to_owned());
        }
    };
    if let Some(image) = screen.image.as_deref() {
        picture(image, &mut assets);
    }
    for widget in &screen.widgets {
        if let Some(image) = widget.image.as_deref() {
            picture(image, &mut assets);
        }
        match &widget.body {
            Body::Container => {}
            Body::Button(button) => {
                for image in &button.images {
                    picture(image, &mut assets);
                }
            }
            Body::Static(art) => {
                for image in &art.images {
                    picture(image, &mut assets);
                }
            }
            Body::Text(style) => {
                if !style.font.is_empty() {
                    assets.fonts.insert(style.font.clone());
                }
            }
            Body::TextBox(box_) => {
                if !box_.style.font.is_empty() {
                    assets.fonts.insert(box_.style.font.clone());
                }
                if let Some(scroll) = &box_.scroll {
                    picture(&scroll.up_image, &mut assets);
                    picture(&scroll.down_image, &mut assets);
                }
            }
            Body::Edit(edit) | Body::MultiEdit(edit) => {
                if !edit.style.font.is_empty() {
                    assets.fonts.insert(edit.style.font.clone());
                }
                picture(&edit.caret_image, &mut assets);
            }
            Body::Slider(_) => {}
        }
    }
    assets
}

/// Сколько картинок и байт видеопамяти занимает интерфейс уровня ([`UiResources::footprint`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UiFootprint {
    pub plain_pictures: usize,
    pub plain_picture_bytes: usize,
    pub hd_pictures: usize,
    pub hd_picture_bytes: usize,
    pub fonts: usize,
    pub hd_fonts: usize,
    pub font_bytes: usize,
    /// Тяжёлых HD-картинок, ждущих первого показа ([`UiResources::defer_picture`]).
    pub deferred: usize,
}

/// Декодированные картинки и гарнитуры оверлея по именам экрана. Простой кэш, который наполняет ВЫЗЫВАЮЩИЙ: `model/` и `level/ui.rs` файлового ввода-вывода не делают, чтобы арт мода побеждал через единый индекс оверлеев (`data::Assets`).
#[derive(Debug, Default)]
pub struct UiResources {
    pictures: BTreeMap<String, Arc<DecodedTexture>>,
    /// HD-версии картинок (множитель [`crate::shell::HD_SCALE`], настоящая альфа) для CPU-сборки на холсте с множителем ([`crate::shell::ui_composite`]); GPU-путь уровня их не читает.
    hd_pictures: BTreeMap<String, Arc<skin_ui::raster::Canvas>>,
    fonts: BTreeMap<String, Arc<UiFont>>,
    /// Сколько раз клали картинку с [`DecodedTexture::scale`] больше 1 (для [`UiResources::has_hd_pictures`]; замена той же картинки считается дважды — ответу «есть ли HD» это не мешает).
    hd_inserted: usize,
    /// Тяжёлые HD-картинки ([`crate::data::hd::is_heavy`]) экранов, которые не грузятся при заходе на уровень: путь -> загрузится, когда построитель кадра о ней спросит ([`UiResources::take_deferred`]).
    deferred: BTreeSet<String>,
    /// Загруженные «по требованию» картинки в порядке загрузки и их вес: когда сумма выше [`LAZY_BUDGET`], старейшие выгружаются обратно в `deferred`.
    lazy_loaded: std::collections::VecDeque<(String, usize)>,
    lazy_bytes: usize,
}

/// Сколько байт (RGBA8 с mip-цепочкой) могут держать на ЦП картинки, загруженные по требованию. Больше — старейшие выгружаются и при новом спросе читаются с диска заново (видеопамять при этом не освобождается: она общая на запуск, [`super::ui_pass::UiPass`]).
pub const LAZY_BUDGET: usize = 160 * 1024 * 1024;

impl UiResources {
    #[must_use]
    pub fn new() -> UiResources {
        UiResources::default()
    }

    /// Кладёт картинку в кэш, НАЛОЖИВ ключ прозрачности ([`apply_picture_color_key`]): `SurfaceMgr::Load` (`sub_4BC680`, шапка модуля) вешает `DDCKEY_SRCBLT` ровно на то, что попадает в этот кэш. Мировые текстуры идут из того же `crate::level::assets::Assets::texture_rgba`, но сюда не ложатся — ключа у них нет. Наложение здесь, а не в загрузчике, потому что загрузчик один на 2D и 3D.
    pub fn insert_picture(&mut self, logical: &str, mut image: DecodedTexture) {
        apply_picture_color_key(&mut image);
        self.insert_keyed_picture(logical, image);
    }

    /// Кладёт картинку, к которой ключ прозрачности уже применён ([`apply_picture_color_key`]) — так её готовят параллельно при загрузке уровня ([`load_pictures_parallel`]).
    pub fn insert_keyed_picture(&mut self, logical: &str, image: DecodedTexture) {
        self.insert_shared_picture(logical, Arc::new(image));
    }

    /// [`Self::insert_keyed_picture`] для общего буфера: та же `Arc`, что лежит в кеше запуска, без копии (у HD-картинки это десятки килобайт на штуку).
    pub fn insert_shared_picture(&mut self, logical: &str, image: Arc<DecodedTexture>) {
        self.hd_inserted += usize::from(image.scale > 1);
        self.pictures.insert(logical.to_owned(), image);
    }

    /// Отложить тяжёлую картинку: её нет в [`Self::picture`], пока кадр о ней не спросит.
    pub fn defer_picture(&mut self, logical: &str) {
        if !self.pictures.contains_key(logical) {
            self.deferred.insert(logical.to_owned());
        }
    }

    /// Снять отметку «отложена» (картинка не загрузилась, и ждать её дальше нечего).
    pub fn forget_deferred(&mut self, logical: &str) {
        self.deferred.remove(logical);
    }

    /// Сколько картинок ждут загрузки по требованию.
    #[must_use]
    pub fn deferred_count(&self) -> usize {
        self.deferred.len()
    }

    /// Из `wanted` (пути, которых кадру не хватило, [`UiBuilder::missing`]) — те, что отложены: их пора грузить.
    #[must_use]
    pub fn deferred_among(&self, wanted: &[String]) -> Vec<String> {
        wanted
            .iter()
            .filter(|name| self.deferred.contains(name.as_str()))
            .cloned()
            .collect()
    }

    /// Кладёт картинку, загруженную по требованию: снимает отметку «отложена», учитывает вес и выгружает старейшие сверх [`LAZY_BUDGET`] (сама новая остаётся всегда).
    pub fn insert_lazy_picture(&mut self, logical: &str, image: Arc<DecodedTexture>) {
        let weight = image.rgba.len()
            + image
                .generated_mips()
                .iter()
                .map(|mip| mip.rgba.len())
                .sum::<usize>();
        self.deferred.remove(logical);
        self.insert_shared_picture(logical, image);
        self.lazy_loaded.retain(|(name, _)| name != logical);
        self.lazy_loaded.push_back((logical.to_owned(), weight));
        self.lazy_bytes = self.lazy_loaded.iter().map(|(_, bytes)| bytes).sum();
        while self.lazy_bytes > LAZY_BUDGET && self.lazy_loaded.len() > 1 {
            let Some((name, bytes)) = self.lazy_loaded.pop_front() else {
                break;
            };
            self.pictures.remove(&name);
            self.deferred.insert(name);
            self.lazy_bytes -= bytes;
        }
    }

    /// Размер картинки в ЛОГИЧЕСКИХ пикселях раскладки (у HD-текстуры — размер оригинала); `None`, если не загружена.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn picture_size(&self, logical: &str) -> Option<(u32, u32)> {
        self.pictures
            .get(logical)
            .map(|image| (image.logical_width(), image.logical_height()))
    }

    /// Загружена ли хоть одна картинка в HD ([`DecodedTexture::scale`] больше 1): по этому уровень решает, можно ли ставить дробный множитель интерфейса.
    #[must_use]
    pub fn has_hd_pictures(&self) -> bool {
        self.hd_inserted > 0
    }

    /// Загруженные картинки по убыванию занимаемых байт (с mip-цепочкой HD): имя, байты. Для замеров.
    #[must_use]
    pub fn picture_weights(&self) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = self
            .pictures
            .iter()
            .map(|(name, image)| {
                let mips: usize = if image.scale > 1 {
                    image
                        .generated_mips()
                        .iter()
                        .map(|mip| mip.rgba.len())
                        .sum()
                } else {
                    0
                };
                (name.clone(), image.rgba.len() + mips)
            })
            .collect();
        out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out
    }

    /// Сколько памяти занимают загруженные картинки и атласы шрифтов (видеопамять после заливки: RGBA8 вместе с mip-цепочкой HD-текстур) — для замеров загрузки уровня.
    #[must_use]
    pub fn footprint(&self) -> UiFootprint {
        let mut out = UiFootprint::default();
        let weigh = |image: &DecodedTexture| {
            image.rgba.len()
                + if image.scale > 1 {
                    image
                        .generated_mips()
                        .iter()
                        .map(|mip| mip.rgba.len())
                        .sum::<usize>()
                } else {
                    0
                }
        };
        out.deferred = self.deferred.len();
        for image in self.pictures.values() {
            if image.scale > 1 {
                out.hd_pictures += 1;
                out.hd_picture_bytes += weigh(image);
            } else {
                out.plain_pictures += 1;
                out.plain_picture_bytes += weigh(image);
            }
        }
        for font in self.fonts.values() {
            out.fonts += 1;
            out.font_bytes += weigh(&font.atlas);
            out.hd_fonts += usize::from(font.atlas.scale > 1);
        }
        out
    }

    /// Записывает гарнитуру; с пустым атласом отбрасывается (рисовать нечем, глиф искал бы нулевую текстуру). Атлас обычный (1×).
    pub fn insert_font(&mut self, name: &str, font: Font) {
        self.insert_font_hd(name, font, false);
    }

    /// [`Self::insert_font`] с выбором плотности атласа: `hd` — атлас глифов в HD (готовый файл `kdrport_hd/.../fonts` или увеличение оригинала, [`Font::hd_atlas`]); раскладка от этого не меняется, она в логических пикселях. Вызывающий сам решает, когда HD уместен: опция включена и у игры есть HD-слой ([`crate::data::Assets::has_hd_layer`]) — без слоя шрифты остаются прежними.
    pub fn insert_font_hd(&mut self, name: &str, font: Font, hd: bool) {
        let hd_atlas = hd
            .then(|| hd_font_atlas_texture(&font, crate::data::hd::HD_SCALE))
            .flatten();
        let Some(atlas) = hd_atlas.or_else(|| font_atlas_texture(&font)) else {
            return;
        };
        self.fonts.insert(
            name.to_owned(),
            Arc::new(UiFont {
                font,
                atlas: Arc::new(atlas),
            }),
        );
    }

    /// Кладёт HD-версию картинки `logical`.
    pub fn insert_hd_picture(&mut self, logical: &str, image: skin_ui::raster::Canvas) {
        self.hd_pictures.insert(logical.to_owned(), Arc::new(image));
    }

    #[must_use]
    pub fn hd_picture(&self, logical: &str) -> Option<&Arc<skin_ui::raster::Canvas>> {
        self.hd_pictures.get(logical)
    }

    #[must_use]
    pub fn picture(&self, logical: &str) -> Option<&Arc<DecodedTexture>> {
        self.pictures.get(logical)
    }

    #[must_use]
    pub fn font(&self, name: &str) -> Option<&Arc<UiFont>> {
        self.fonts.get(name)
    }

    #[must_use]
    pub fn picture_count(&self) -> usize {
        self.pictures.len()
    }

    #[must_use]
    pub fn font_count(&self) -> usize {
        self.fonts.len()
    }
}

/// ≙ покомпонентное пересечение прямоугольников `sub_4763E0`, которым `Widget::RecalcAbsolute` (`sub_4BAE00`) сужает обрезку: `max` левых/верхних, `min` правых/нижних.
#[must_use]
pub fn intersect(a: Rect, b: Rect) -> Rect {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

/// Полуоткрыто: прямоугольник, чей right не правее left, не покрывает ничего.
#[must_use]
pub fn is_empty_rect(rect: Rect) -> bool {
    rect[2] <= rect[0] || rect[3] <= rect[1]
}

/// ≙ пара `dst`/`src` из `sub_4B9580`: приёмник зажимается в обрезку, источник сдвигается ровно на столько же, blit остаётся 1:1.
#[must_use]
pub fn clip_blit(dst: Rect, src: Rect, clip: Rect) -> Option<(Rect, Rect)> {
    let out = intersect(dst, clip);
    if is_empty_rect(out) {
        return None;
    }
    let moved = [
        src[0] + (out[0] - dst[0]),
        src[1] + (out[1] - dst[1]),
        src[2] + (out[2] - dst[2]),
        src[3] + (out[3] - dst[3]),
    ];
    Some((out, moved))
}

/// `0x00RRGGBB` как нужно шейдеру.
///
/// ОТСТУПЛЕНИЕ: оригинал кладёт цвет в DIFFUSE четырёх вершин с альфой НОЛЬ (`sub_48D3B0`/`sub_48D700`, умолчание `-1` = `0xFFFFFFFF`); порт берёт полностью непрозрачным — нулевая альфа сделала бы невидимой каждую строку игры, значит blend оригинала её не читает.
#[must_use]
pub fn text_color(rgb: u32) -> [f32; 4] {
    use crate::core::consts::byte_to_unit;
    [
        byte_to_unit((rgb >> 16) as u8),
        byte_to_unit((rgb >> 8) as u8),
        byte_to_unit(rgb as u8),
        1.0,
    ]
}

/// Белый — чем модулируется blit картинки без тонировки.
pub const PLAIN: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// Ключ прозрачности иконки предмета — `cmp eax, 0xffff00` (`0x484AFE`, `0x484BDE`, `0x484CC7`): `COLORREF 0x00BBGGRR` = голубой `RGB(0, 255, 255)`. Формат шипнутых данных: у всех 319 файлов `Pictures/Interface/Inventory/**/*.tga` самый частый цвет — этот.
pub const ICON_COLORKEY: [u8; 3] = [0, 255, 255];

/// Тот же ключ как `0xAARRGGBB` растрового слоя — единственное определение на порт; `the_two_spellings_of_the_colour_key_agree` держит обе записи вместе.
#[cfg_attr(
    not(feature = "internals"),
    expect(unused_imports, reason = "публичный путь для тестов")
)]
pub use skin_ui::tga::SOURCE_COLOR_KEY;

/// Накладывает ключ прозрачности на 2D-картинку интерфейса; вызывается из [`UiResources::insert_picture`], то есть на КАЖДУЮ картинку игрока (HUD, инвентарь, портреты, курсоры, экран скрытого хода, синтезированные иконки). Правила и доказательства — [`skin_ui::tga::apply_source_color_key`]; здесь та же арифметика по RGBA-байтам ([`DecodedTexture`] в RGBA).
///
/// ОТСТУПЛЕНИЕ: однотонная полностью прозрачная картинка не трогается. Ни один шипнутый файл такой не даёт (у всех 75 интерфейсных картинок с нулевой альфой минимум два цвета), зато её строит порт — заглушка `1×1` вместо непрогрузившейся (`scene.rs`, `DecodedTexture::new(1, 1, vec![0; 4])`); правило «нулевой альфа-слой считай отсутствующим» сделало бы её чёрной точкой.
pub fn apply_picture_color_key(image: &mut DecodedTexture) {
    // У HD-картинки прозрачность — настоящая альфа (голубой ключ остался в оригинале), а голубой в самом рисунке — обычный цвет.
    if image.scale > 1 {
        return;
    }
    key_rgba(&mut image.rgba);
    image.reset_generated_mips();
    for mip in &mut image.shipped_mips {
        key_rgba(&mut mip.rgba);
    }
}

fn key_rgba(rgba: &mut [u8]) {
    let mut texels = rgba.chunks_exact(4);
    let Some(first) = texels.next() else {
        return;
    };
    let uniform = texels.clone().all(|texel| texel == first);
    let keyed_first = first[..3] == ICON_COLORKEY;
    let alpha_plane_used = first[3] != 0 || texels.any(|texel| texel[3] != 0);
    if !alpha_plane_used && uniform && !keyed_first {
        return;
    }
    for texel in rgba.chunks_exact_mut(4) {
        if texel[..3] == ICON_COLORKEY {
            texel[3] = 0;
        } else if !alpha_plane_used {
            texel[3] = 0xFF;
        }
    }
}

/// ≙ `0x484A70` / `0x484B50` / `0x484C30` — синтез растра иконки предмета: шахматная заливка `fill`
/// по КОПИИ базовой картинки; три функции различаются ТОЛЬКО `fill` (`push 0xff` красный, `push
/// 0xffff` жёлтый, `push 0xffffff` белый):
///
/// ```text
/// for y in 0..dwHeight { for x in 0..dwWidth {          // [ebp-0x78], [ebp-0x74]
///     if (x ^ y) & 1 != 0 { continue }                  // 0x484B05: xor eax,edi; test al,1
///     if GetPixel(hdc, x, y) == 0x00FFFF00 { continue } // 0x484AFE
///     SetPixel(hdc, x, y, fill)                         // ЗАМЕНА, без смешивания
/// } }
/// ```
///
/// Красится половина растра, включая `(0, 0)`. У третьей порядок проверок обратный (чётность,
/// ключ): результат тот же. ДОКАЗАНО ИСПОЛНЕНИЕМ БАЙТОВ:
/// `crates/kdgame/oracle/gold/icon_variant_fill.tsv`, `tools/gen_gold_m8_icon.py` (три цикла в
/// эмуляторе, два вызова GDI заглушены). Альфа не трогается (у оригинала 24-бит, прозрачность —
/// [`ICON_COLORKEY`]): порт в RGBA, ключевой пиксель по трём каналам, альфа как есть.
#[must_use]
pub fn tint_icon_variant(source: &DecodedTexture, fill: [u8; 3]) -> DecodedTexture {
    let mut rgba = source.rgba.clone();
    // HD: шахматка в ЛОГИЧЕСКИХ пикселях оригинала, то есть блоками `scale`×`scale` тексселей, чтобы рисунок после уменьшения в `scale` раз совпал с вариантом оригинала. «Ключевой» тексель HD — прозрачный по альфе (голубого в нём нет); у 1× — по голубому цвету, как у оригинала.
    let k = source.scale.max(1);
    let hd = source.scale > 1;
    for y in 0..source.height {
        for x in 0..source.width {
            if ((x / k) ^ (y / k)) & 1 != 0 {
                continue;
            }
            let offset = ((y as usize) * (source.width as usize) + (x as usize)) * 4;
            let Some(pixel) = rgba.get_mut(offset..offset + 4) else {
                continue;
            };
            let transparent = if hd {
                pixel[3] == 0
            } else {
                pixel[..3] == ICON_COLORKEY
            };
            if transparent {
                continue;
            }
            pixel[..3].copy_from_slice(&fill);
        }
    }
    DecodedTexture {
        width: source.width,
        height: source.height,
        rgba,
        scale: source.scale,
        // Мип-цепочка источника не переносится: она описывает ДРУГИЕ пиксели, пересчёт шахматкой — выдуманная фильтрация. Загрузка текстуры строит цепочку сама (`gpu.rs`).
        shipped_mips: Vec::new(),
        generated_cache: Default::default(),
    }
}

/// {ВЫВ решение порта} Половинная картинка кнопки стойки при группе (YOLO «группа отряда», у оригинала такого состояния нет): пиксель `(x, y)` (от верхнего левого угла) берётся из `on`, если его центр выше-левее линии под 45° через центр картинки — `2·(x + y + 1) < w + h`, — иначе из `off` (пиксель на самой линии — из `off`); `off` нет или он меньше — прозрачный. Размер — у `on`. Слово владельца: «по углом 45 градусов сверху активная снизу неактивная».
#[must_use]
pub fn diagonal_half(on: &DecodedTexture, off: Option<&DecodedTexture>) -> DecodedTexture {
    let (width, height) = (on.width as usize, on.height as usize);
    // `off` другой плотности (одна из двух кнопок без HD) ложится только вместе с `on`: тексели разной плотности не смешиваются, `off` тогда прозрачный.
    let off = off.filter(|off| off.scale == on.scale);
    let mut rgba = vec![0u8; width * height * 4];
    // Линия — та же формула в текселях картинки: у HD она идёт теми же 45° и даёт гладкую диагональ вместо ступенек оригинала.
    for y in 0..height {
        for x in 0..width {
            let offset = (y * width + x) * 4;
            let source = if 2 * (x + y + 1) < width + height {
                on.rgba.get(offset..offset + 4)
            } else {
                off.filter(|off| x < off.width as usize && y < off.height as usize)
                    .and_then(|off| {
                        let at = (y * off.width as usize + x) * 4;
                        off.rgba.get(at..at + 4)
                    })
            };
            if let Some(texel) = source {
                rgba[offset..offset + 4].copy_from_slice(texel);
            }
        }
    }
    DecodedTexture {
        width: on.width,
        height: on.height,
        rgba,
        scale: on.scale,
        // Мип-цепочка источника описывает другие пиксели; загрузка текстуры строит цепочку сама.
        shipped_mips: Vec::new(),
        generated_cache: Default::default(),
    }
}

/// Строит один [`UiFrame`], вводя текстуры по мере обхода.
pub struct UiBuilder<'a> {
    resources: &'a UiResources,
    frame: UiFrame,
    slots: BTreeMap<String, usize>,
    /// Слот атласа гарнитуры по её имени: на попадании ни строки `font:<face>`, ни аллокации (строка кадра зовёт это на каждый абзац и глиф).
    font_slots: BTreeMap<String, usize>,
    /// Картинки и гарнитуры, которых виджет просил, а в кэше не было — чтобы вызывающий сообщил один раз, а не рисовал молча ничего.
    missing: BTreeSet<String>,
}

impl<'a> UiBuilder<'a> {
    #[must_use]
    pub fn new(resources: &'a UiResources) -> UiBuilder<'a> {
        UiBuilder {
            resources,
            frame: UiFrame::default(),
            slots: BTreeMap::new(),
            font_slots: BTreeMap::new(),
            missing: BTreeSet::new(),
        }
    }

    #[must_use]
    pub fn finish(self) -> UiFrame {
        self.frame
    }

    /// Что обход просил и не нашёл, в стабильном порядке.
    #[must_use]
    pub fn missing(&self) -> Vec<String> {
        self.missing.iter().cloned().collect()
    }

    fn slot(&mut self, key: &str, image: &Arc<DecodedTexture>) -> usize {
        if let Some(index) = self.slots.get(key) {
            return *index;
        }
        let index = self.frame.textures.len();
        self.frame.textures.push(UiTexture {
            key: key.to_owned(),
            image: Arc::clone(image),
        });
        self.slots.insert(key.to_owned(), index);
        index
    }

    /// Слот атласа гарнитуры `face` ([`font_key`]), с кэшем по имени: повторный вызов за кадр не аллоцирует.
    fn font_slot(&mut self, face: &str, atlas: &Arc<DecodedTexture>) -> usize {
        if let Some(index) = self.font_slots.get(face) {
            return *index;
        }
        let index = self.slot(&font_key(face), atlas);
        self.font_slots.insert(face.to_owned(), index);
        index
    }

    /// ≙ blit `DDBLT_COLORFILL`: прямоугольник плоского цвета. Оригинал — через DirectDraw:
    /// `sub_474BF0` (`0x474BF0`), заливка `ScriptSceneScreen::Curtain`, `0x474C28..0x474C64`:
    ///
    /// ```text
    /// memset(&fx, 0, 0x64); fx.dwSize = 0x64; fx.dwFillColor = 0   ; [ebp-0x94] = fx + 80
    /// surface->vt[5](0, 0, 0, 0x400 /* DDBLT_COLORFILL */, &fx)
    /// ```
    ///
    /// Шов — порта (список квадов), пиксели — оригинала: 1x1 непрозрачный белый тексель,
    /// модулируемый цветом квада (единственная форма квада [`super::ui_pass`]); источник
    /// РАСТЯГИВАЕТСЯ, безопасно для однотонного.
    pub fn fill(&mut self, color: [f32; 4], dst: Rect, clip: Rect) {
        let out = intersect(dst, clip);
        if is_empty_rect(out) {
            return;
        }
        let texture = self.solid_slot();
        self.frame.quads.push(UiQuad {
            texture,
            dst: out,
            src: [0, 0, 1, 1],
            color,
            blend: UiBlend::Picture,
        });
    }

    /// 1x1 белый тексель, общий для всех [`Self::fill`] кадра; ключ — имя, с которым не столкнётся путь ассета (у логического пути всегда есть расширение).
    fn solid_slot(&mut self) -> usize {
        const SOLID: &str = "#solid";
        if let Some(index) = self.slots.get(SOLID) {
            return *index;
        }
        let image = Arc::new(
            DecodedTexture::new(1, 1, vec![0xFF; 4]).expect("a 1x1 RGBA texel is always valid"),
        );
        self.slot(SOLID, &image)
    }

    /// Одна картинка в `(x, y)` своего размера, обрезанная. Незагруженная молча ничего не рисует — как незагруженный `WidgetImage` оригинала (`sub_460320` отвечает `0` для нулевой поверхности).
    pub fn picture(&mut self, logical: &str, x: i32, y: i32, clip: Rect) {
        let Some(image) = self.resources.picture(logical) else {
            if !logical.is_empty() {
                self.missing.insert(logical.to_owned());
            }
            return;
        };
        let image = Arc::clone(image);
        let (width, height) = (image.logical_width() as i32, image.logical_height() as i32);
        let dst = [x, y, x + width, y + height];
        let src = [0, 0, width, height];
        let Some((dst, src)) = clip_blit(dst, src, clip) else {
            return;
        };
        let texture = self.slot(logical, &image);
        self.frame.quads.push(UiQuad {
            texture,
            dst,
            src,
            color: PLAIN,
            blend: UiBlend::Picture,
        });
    }

    /// ≙ размещение `sub_466B30` для `weapon_icon`: картинка сохраняет свой размер и ЦЕНТРИРУЕТСЯ в коробке, а не от левого верхнего угла. Оригинал сужает регион виджета до картинки (`v24 = x + (right - w - x) / 2`, `sub_4BA8C0(l, t, r, b)`); здесь регион остаётся авторским (его двигает проход якорей), смещение — при рисовании: те же пиксели, виджет переживает ресайз. Деление — как в C (к нулю): картинку ШИРЕ коробки переполнение смещает вправо на пиксель, как у оригинала.
    pub fn picture_centered(&mut self, logical: &str, region: Rect, clip: Rect) {
        let Some(image) = self.resources.picture(logical) else {
            if !logical.is_empty() {
                self.missing.insert(logical.to_owned());
            }
            return;
        };
        let (width, height) = (image.logical_width() as i32, image.logical_height() as i32);
        let x = region[0] + (region[2] - region[0] - width) / 2;
        let y = region[1] + (region[3] - region[1] - height) / 2;
        self.picture(logical, x, y, clip);
    }

    /// Где [`Self::picture_centered`] реально поставит картинку — её СОБСТВЕННАЯ коробка в `region`, `None`, если не загружена. Метка счёта висит на нижней полосе иконки (`text` у `SEItemView` — `(0, H-20, W, H)` в координатах ИКОНКИ, `sub_4834C0`), а не ячейки сетки.
    #[must_use]
    pub fn centered_rect(&self, logical: &str, region: Rect) -> Option<Rect> {
        let image = self.resources.picture(logical)?;
        let (width, height) = (image.logical_width() as i32, image.logical_height() as i32);
        Some([
            region[0] + (region[2] - region[0] - width) / 2,
            region[1] + (region[3] - region[1] - height) / 2,
            region[0] + (region[2] - region[0] - width) / 2 + width,
            region[1] + (region[3] - region[1] - height) / 2 + height,
        ])
    }

    /// ≙ `sub_4B9F50` (`0x4B9F50`): рисует уже уложенный абзац в коробке с левым верхним `(box_x, box_y)` и размером `(box_w, box_h)`. Вертикальный обход — оригинала с обоими стражами: строка, чей верх достиг низа коробки, ЗАКАНЧИВАЕТ абзац (`if y >= clipH break`), строка выше верха пропускается, но двигает `y`. Список аргументов — `sub_4B9F50` (шрифт, поверхность, абзац, `y0`, `clipW`, `clipH`) плюс угол коробки и цвет, который порт несёт на квад, а не в состоянии устройства.
    #[allow(clippy::too_many_arguments)]
    pub fn paragraph(
        &mut self,
        face: &str,
        paragraph: &Paragraph,
        box_x: i32,
        box_y: i32,
        box_h: i32,
        color: [f32; 4],
        clip: Rect,
    ) {
        self.paragraph_upto(face, paragraph, box_x, box_y, box_h, color, clip, None);
    }

    /// ≙ `sub_4BE3E0` (`0x4BE3E0`): тот же обход раскладки с ПОТОЛКОМ по счётчику знаков (`to` в оригинале). `limit = None` ≙ обычной отрисовке ([`Self::paragraph`], `sub_4B9F50`); `limit = Some(n)` — знаки `>= n` не рисуются, обход обрывается там же `{ДИЗ}` `0x4BE4F0`: `cmp esi, [ebp+0x20]; jge` (Y остаётся на строке остановки, туда же встаёт курсор).
    /// Возвращает положение пера в момент остановки — `{ДИЗ}` `0x4BE5F2`..`0x4BE5FF` кладёт эту пару в выходные аргументы, стратегия отдаёт её виджету `caret` (`vt[96]`). Счётчик знаков включает пробелы между словами (`0x4BE58B`).
    #[allow(clippy::too_many_arguments)]
    pub fn paragraph_upto(
        &mut self,
        face: &str,
        paragraph: &Paragraph,
        box_x: i32,
        box_y: i32,
        box_h: i32,
        color: [f32; 4],
        clip: Rect,
        limit: Option<usize>,
    ) -> Option<(i32, i32)> {
        let Some(font) = self.resources.font(face) else {
            if !face.is_empty() {
                self.missing.insert(format!("fonts/{face}.mlf"));
            }
            return None;
        };
        let font = Arc::clone(font);
        let texture = self.font_slot(face, &font.atlas);
        let line_height = font.font.line_height as i32;
        let mut y = paragraph.y_offset;
        // ≙ `esi` в `sub_4BE3E0`: сколько знаков пройдено, считая пробелы между словами.
        let mut drawn = 0usize;
        let mut pen_at_stop = (0, y);
        for line in &paragraph.lines {
            if y >= box_h {
                break;
            }
            let mut pen = line.x;
            let visible_row = y + line_height > 0;
            let last = line.words.len().saturating_sub(1);
            let mut stopped = false;
            for (index, word) in line.words.iter().enumerate() {
                for &byte in word {
                    if limit.is_some_and(|limit| drawn >= limit) {
                        stopped = true;
                        break;
                    }
                    pen = if visible_row {
                        self.glyph(&font, texture, byte, box_x, box_y, pen, y, color, clip)
                    } else {
                        pen + crate::model::text::measure(&font.font, &[byte])
                    };
                    drawn += 1;
                }
                if stopped {
                    break;
                }
                if index != last {
                    if limit.is_some_and(|limit| drawn >= limit) {
                        stopped = true;
                        break;
                    }
                    // `sub_4B9F50` сам рисует разделяющий пробел; в словах строки он не хранится.
                    pen = if visible_row {
                        self.glyph(&font, texture, b' ', box_x, box_y, pen, y, color, clip)
                    } else {
                        pen + crate::model::text::measure(&font.font, b" ")
                    };
                    drawn += 1;
                }
                // Выключка (`wide`) раздаёт остаток после каждого слова.
                pen += line.extra;
            }
            pen_at_stop = (pen, y);
            if stopped {
                return Some(pen_at_stop);
            }
            y += line_height;
        }
        Some(pen_at_stop)
    }

    /// ≙ код-виджет `text` у `SEItemView` (ctor `sub_4834C0`): строка, уложенная и нарисованная в заданном боксе с явными выравниваниями — тот же путь `sub_4C0C50` → `sub_4B9F50`, что у текста любого виджета, но источник строки — код, а не таблица `interface`. [`HAlign`](crate::model::text::HAlign)/[`VAlign`](crate::model::text::VAlign) раздельны, потому что в эту пару `vt[188]` раскладывает единый флаг виджета (`crate::logic::interface::Align::horizontal`/`vertical`).
    #[allow(clippy::too_many_arguments)]
    pub fn text_in_box(
        &mut self,
        face: &str,
        text: &str,
        box_rect: Rect,
        halign: crate::model::text::HAlign,
        valign: crate::model::text::VAlign,
        color: [f32; 4],
        clip: Rect,
    ) {
        let [left, top, right, bottom] = box_rect;
        let (width, height) = (right - left, bottom - top);
        if width <= 0 || height <= 0 || text.is_empty() {
            return;
        }
        let Some(font) = self.resources.font(face) else {
            if !face.is_empty() {
                self.missing.insert(format!("fonts/{face}.mlf"));
            }
            return;
        };
        let bytes = cp1251_bytes(text);
        let paragraph = layout_paragraph(
            &font.font,
            &bytes,
            halign,
            valign,
            width as u32,
            height as u32,
            0,
        );
        self.paragraph(face, &paragraph, left, top, height, color, clip);
    }

    /// ≙ `sub_4B9580` (`0x4B9580`): blit одного глифа и ответ, где начинается следующий. Перо двигается на СУММУ трёх метрик, рисовалось что-то или нет — оригинал пишет выходной аргумент на каждом вызове.
    #[allow(clippy::too_many_arguments)]
    fn glyph(
        &mut self,
        font: &UiFont,
        texture: usize,
        byte: u8,
        box_x: i32,
        box_y: i32,
        pen: i32,
        y: i32,
        color: [f32; 4],
        clip: Rect,
    ) -> i32 {
        let Some(glyph) = font.font.glyphs.get(byte as usize).copied() else {
            return pen;
        };
        if glyph.width > 0 && glyph.height > 0 {
            let x = box_x + pen + glyph.left;
            let top = box_y + y;
            let dst = [x, top, x + glyph.width, top + glyph.height];
            let src = [
                glyph.x,
                glyph.y,
                glyph.x + glyph.width,
                glyph.y + glyph.height,
            ];
            if let Some((dst, src)) = clip_blit(dst, src, clip) {
                self.frame.quads.push(UiQuad {
                    texture,
                    dst,
                    src,
                    color,
                    blend: UiBlend::Glyph,
                });
            }
        }
        pen + glyph.advance()
    }

    /// Одна строка текста в абсолютной позиции, уложенная [`Font::layout_line`] без механики абзаца — для вызывающих без виджета.
    pub fn line(&mut self, face: &str, text: &str, x: i32, y: i32, color: [f32; 4], clip: Rect) {
        let Some(font) = self.resources.font(face) else {
            if !face.is_empty() {
                self.missing.insert(format!("fonts/{face}.mlf"));
            }
            return;
        };
        let font = Arc::clone(font);
        let texture = self.font_slot(face, &font.atlas);
        for placed in font.font.layout_line(text, x, y) {
            let glyph = placed.glyph;
            let dst = [
                placed.screen_x,
                placed.screen_y,
                placed.screen_x + glyph.width,
                placed.screen_y + glyph.height,
            ];
            let src = [
                glyph.x,
                glyph.y,
                glyph.x + glyph.width,
                glyph.y + glyph.height,
            ];
            let Some((dst, src)) = clip_blit(dst, src, clip) else {
                continue;
            };
            self.frame.quads.push(UiQuad {
                texture,
                dst,
                src,
                color,
                blend: UiBlend::Glyph,
            });
        }
    }

    /// Целый `Dialog`: подложка, затем каждый видимый виджет в порядке файла. Порядок оригинала и он важен: дети — двусвязный список, обходимый с ГОЛОВЫ в каждом слоте рисования, поэтому ПОСЛЕДНЯЯ строка таблицы лежит сверху (слот 5, `sub_4BA6F0`, «raise» = перенос в хвост); hit-test идёт тем же списком назад ([`Screen::hit_test`]). `clip` — прямоугольник, которым ограничен сам экран (окно); обрезка виджета = его регион ∩ `clip` (`sub_4BAE00` при сброшенном флаге clipper).
    pub fn screen(&mut self, screen: &Screen, clip: Rect) {
        self.screen_at(screen, 0, 0, clip);
    }

    /// [`Self::screen`] со сдвигом листа на `(offset_x, offset_y)` пикселей — так до кадра доходит ВЛОЖЕННЫЙ `Dialog`: `GameScreen::MessageWindow`, `PersonIconMgr::Monitor` и `VehicleMonitor` — полноэкранные таблицы (`MessageWindow.txt`, `PersonMonitor.txt`, `VehicleMonitor.txt`), которые HUD владеет и размещает. `Widget::RecalcAbsolute` (слот 38, `sub_4BAE00`): абсолютная позиция ребёнка = его регион + накопленный сдвиг родителя.
    pub fn screen_at(&mut self, screen: &Screen, offset_x: i32, offset_y: i32, clip: Rect) {
        let (origin_x, origin_y) = screen.origin();
        let (origin_x, origin_y) = (origin_x + offset_x, origin_y + offset_y);
        let (left, top, right, bottom) = screen.sheet.bounds();
        let (left, top, right, bottom) = (
            left + offset_x,
            top + offset_y,
            right + offset_x,
            bottom + offset_y,
        );
        let screen_clip = intersect(clip, [left, top, right, bottom]);
        if is_empty_rect(screen_clip) {
            return;
        }
        if let Some(image) = screen.image.clone() {
            self.picture(&image, left, top, screen_clip);
        }
        for widget in &screen.widgets {
            if !widget.visible {
                continue;
            }
            let (wl, wt, wr, wb) = widget.region.bounds();
            let region = [wl + origin_x, wt + origin_y, wr + origin_x, wb + origin_y];
            let widget_clip = intersect(screen_clip, region);
            if is_empty_rect(widget_clip) {
                continue;
            }
            self.widget(widget, region, widget_clip);
        }
    }

    fn widget(&mut self, widget: &Widget, region: Rect, clip: Rect) {
        let (x, y) = (region[0], region[1]);
        match &widget.body {
            // `sub_48C1E0`: колонка `image` читается только у строки `widget`.
            Body::Container => {
                if let Some(image) = widget.image.clone() {
                    self.picture(&image, x, y, clip);
                }
            }
            // `sub_48AF60` ставит три картинки по СОСТОЯНИЮ, конструктор оставляет кнопку в `Normal`. Картинка выбирается состоянием самой кнопки ([`crate::logic::interface::Button::state`] ≙ `Button+0x40`, `{ДИЗ}` `sub_4BD3E0`): иначе нажатие не видно НИКОГДА, а у `back` окна реплики оно — единственная её картинка.
            Body::Button(button) => {
                let image = button.image(button.state).to_owned();
                self.picture(&image, x, y, clip);
            }
            // `sub_48BA10` + `sub_4BC060`: картинки `static_states`, текущая показана. Состояние с ПУСТОЙ колонкой ничего не рисует — шипнутое умолчание: 20 из 35 статиков `GameScreen.txt` оставляют `static_image0` пустой, кнопки HUD невидимы, пока игра не выберет бойца и не вызовет `SetState`.
            Body::Static(art) => {
                if let Some(image) = art.images.get(art.state).cloned() {
                    self.picture(&image, x, y, clip);
                }
            }
            Body::Text(style) => {
                self.styled_text(&style.font, &style.text, style, region, clip);
            }
            // У текстбокса СВОЯ раскладка (`sub_4BEDE0`), не `text`-виджета (`sub_4C0C50`), отличий два: последняя строка не растягивается ([`crate::model::text::drop_last_line_justification`]) и `mode=console` рисует первые `revealed` знаков, ставя за ними курсор.
            Body::TextBox(box_) => {
                self.text_box(box_, region, clip);
            }
            Body::Edit(edit) | Body::MultiEdit(edit) => {
                self.styled_text(
                    &edit.style.font,
                    &edit.style.text,
                    &edit.style,
                    region,
                    clip,
                );
            }
            // `sub_48B910` не дизассемблирован, ни одного такого виджета в шипнутом `GameScreen` нет.
            Body::Slider(_) => {}
        }
    }

    fn styled_text(
        &mut self,
        face: &str,
        text: &str,
        style: &crate::logic::interface::TextStyle,
        region: Rect,
        clip: Rect,
    ) {
        if text.is_empty() || face.is_empty() {
            return;
        }
        let Some(font) = self.resources.font(face) else {
            self.missing.insert(format!("fonts/{face}.mlf"));
            return;
        };
        let (width, height) = (region[2] - region[0], region[3] - region[1]);
        if width <= 0 || height <= 0 {
            return;
        }
        // `sub_48BBD0` отдаёт БОКС региона текстовому виджету как есть, `sub_48DA20` раскладывает абзац в нём. Размер табуляции — поле абзаца (`+32`), в шипнутых таблицах не задаётся, остаётся нулём.
        let bytes = cp1251_bytes(text);
        let paragraph = layout_paragraph(
            &font.font,
            &bytes,
            style.align.horizontal(),
            style.align.vertical(),
            width as u32,
            height as u32,
            0,
        );
        self.paragraph(
            face,
            &paragraph,
            region[0],
            region[1],
            height,
            text_color(style.color),
            clip,
        );
    }

    /// ≙ `sub_4BEDE0` (раскладка+отрисовка `TextBox`) плюс для `mode=console` кадровый шаг стратегии `sub_4885F0`. Отличия от [`Self::styled_text`]:
    ///
    /// 1. `{ДИЗ}` `0x4BEF30`: при `align=wide` последней строке снимается растяжка ([`crate::model::text::drop_last_line_justification`]);
    /// 2. `{ДИЗ}` `0x4BE3E0`: набор — ПОТОЛОК по счётчику знаков над раскладкой ВСЕГО текста: строка кладётся целиком, рисуются первые `revealed` знаков. Курсор (`"_"`, `{ДИЗ}` `0x68903C`) — отдельный виджет `caret` там, где остановилось перо.
    fn text_box(&mut self, box_: &crate::logic::interface::TextBox, region: Rect, clip: Rect) {
        use crate::logic::text_scroll::{arrow_rect, layout_width, Arrow};
        let style = &box_.style;
        let face = style.font.as_str();
        let (width, height) = (region[2] - region[0], region[3] - region[1]);
        // {ДИЗ} `sub_488040`/`sub_4883B0`: стрелки `up`/`down` — картинки в правых углах рамки, текст укладывается в ширину без них; рисуются всегда, пока в таблице `textbox_scrollrequire` не ноль.
        if let Some(scroll) = box_.scroll.as_ref().filter(|_| width > 0 && height > 0) {
            for (arrow, image) in [
                (Arrow::Up, &scroll.up_image),
                (Arrow::Down, &scroll.down_image),
            ] {
                if image.is_empty() {
                    continue;
                }
                let rect = arrow_rect(arrow, width, height, scroll);
                self.picture(image, region[0] + rect[0], region[1] + rect[1], clip);
            }
        }
        if style.text.is_empty() || face.is_empty() {
            return;
        }
        let Some(font) = self.resources.font(face) else {
            self.missing.insert(format!("fonts/{face}.mlf"));
            return;
        };
        if width <= 0 || height <= 0 {
            return;
        }
        let layout = layout_width(width, box_.scroll.as_ref());
        if layout <= 0 {
            return;
        }
        let bytes = cp1251_bytes(&style.text);
        let mut paragraph = layout_paragraph(
            &font.font,
            &bytes,
            style.align.horizontal(),
            style.align.vertical(),
            layout as u32,
            height as u32,
            0,
        );
        // {ДИЗ} `sub_4BEDE0` получает сдвиг `TextBox+156`: первая строка стартует выше рамки, строки вне клипа не рисуются.
        paragraph.y_offset += box_.scroll_offset;
        crate::model::text::drop_last_line_justification(&mut paragraph);
        let color = text_color(style.color);
        let pen = self.paragraph_upto(
            face,
            &paragraph,
            region[0],
            region[1],
            height,
            color,
            clip,
            box_.reveal.map(|reveal| reveal.revealed),
        );
        // Курсор — только у консольного текстбокса и только когда виден.
        if let (Some(reveal), Some((pen_x, pen_y))) = (box_.reveal, pen) {
            if reveal.caret {
                for byte in cp1251_bytes(crate::logic::say::CARET_TEXT) {
                    self.glyph_at(face, byte, region[0], region[1], pen_x, pen_y, color, clip);
                }
            }
        }
    }

    /// Один глиф по имени гарнитуры ([`Self::glyph`] для держащих гарнитуру, а не [`UiFont`]); ничего не возвращает: курсор — один глиф.
    #[allow(clippy::too_many_arguments)]
    fn glyph_at(
        &mut self,
        face: &str,
        byte: u8,
        box_x: i32,
        box_y: i32,
        pen: i32,
        y: i32,
        color: [f32; 4],
        clip: Rect,
    ) {
        let Some(font) = self.resources.font(face) else {
            return;
        };
        let font = Arc::clone(font);
        let texture = self.font_slot(face, &font.atlas);
        self.glyph(&font, texture, byte, box_x, box_y, pen, y, color, clip);
    }
}

/// Ключ гарнитуры среди текстур кадра — отличный от любого логического пути картинки.
#[must_use]
pub fn font_key(face: &str) -> String {
    format!("font:{face}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::interface::Screen;
    use crate::model::font::{Glyph, GLYPHS};

    /// Гарнитура, где каждый глиф — сплошной блок 4x6 в начале атласа с шагом 4.
    fn block_font() -> Font {
        Font {
            line_height: 6,
            glyphs: (0..GLYPHS)
                .map(|_| Glyph {
                    x: 0,
                    y: 0,
                    width: 4,
                    height: 6,
                    left: 0,
                    ink: 4,
                    right: 0,
                })
                .collect(),
            atlas_width: 4,
            atlas_height: 6,
            atlas: vec![0xFF; 24],
            hd: Default::default(),
        }
    }

    fn picture(width: u32, height: u32) -> DecodedTexture {
        DecodedTexture::new(width, height, vec![0x80; (width * height * 4) as usize])
            .expect("texture")
    }

    const SHEET: &str = "name\ttype\tregion\tlink\timage\tstatic_states\tstatic_image0\t\
static_image1\ttext_font\ttext_color\ttext_text\ttext_align\r\n\
\t\t0,0,640,480\t\tback.tga\t\t\t\t\t\t\t\r\n\
frame\twidget\t0,0,40,20\t\tframe.tga\t\t\t\t\t\t\t\r\n\
lamp\tstatic\t100,100,120,110\t\t\t2\t\tlamp1.tga\t\t\t\t\r\n\
label\ttext\t200,200,260,212\t\t\t\t\t\tmsg_s\t65280\tab\tleft|top\r\n";

    fn sheet() -> Screen {
        Screen::parse("Test.txt", SHEET.as_bytes()).expect("parse")
    }

    fn resources() -> UiResources {
        let mut resources = UiResources::new();
        resources.insert_picture("back.tga", picture(640, 480));
        resources.insert_picture("frame.tga", picture(40, 20));
        resources.insert_picture("lamp1.tga", picture(20, 10));
        resources.insert_font("msg_s", block_font());
        resources
    }

    fn from_texels(texels: &[[u8; 4]]) -> DecodedTexture {
        DecodedTexture::new(
            u32::try_from(texels.len()).expect("width"),
            1,
            texels.concat(),
        )
        .expect("texture")
    }

    /// Половинная картинка ({ВЫВ решение порта}, «группа отряда»): пиксель `(x, y)` берётся из картинки «включено», если его центр выше-левее диагонали под 45° через центр картинки (`2·(x + y + 1) < w + h`), иначе из «выключено»; нет картинки «выключено» — прозрачный.
    #[test]
    fn the_half_picture_takes_the_upper_left_triangle_from_on_and_the_rest_from_off() {
        let solid = |width: u32, height: u32, texel: [u8; 4]| {
            DecodedTexture::new(width, height, texel.repeat((width * height) as usize))
                .expect("texture")
        };
        let red = [200, 0, 0, 255];
        let blue = [0, 0, 200, 255];
        let half = diagonal_half(&solid(4, 4, red), Some(&solid(4, 4, blue)));
        assert_eq!((half.width, half.height), (4, 4));
        let at = |x: usize, y: usize| -> [u8; 4] {
            let offset = (y * 4 + x) * 4;
            half.rgba[offset..offset + 4].try_into().expect("texel")
        };
        for y in 0..4 {
            for x in 0..4 {
                let expected = if x + y < 3 { red } else { blue };
                assert_eq!(at(x, y), expected, "пиксель ({x}, {y})");
            }
        }
        // Неквадратная: линия идёт через центр, под 45°.
        let wide = diagonal_half(&solid(6, 2, red), Some(&solid(6, 2, blue)));
        let row: Vec<bool> = (0..6).map(|x| wide.rgba[x * 4] == 200).collect();
        assert_eq!(
            row,
            [true, true, true, false, false, false],
            "верхняя строка"
        );
        let row: Vec<bool> = (0..6).map(|x| wide.rgba[(6 + x) * 4] == 200).collect();
        assert_eq!(
            row,
            [true, true, false, false, false, false],
            "нижняя строка"
        );
        // Без картинки «выключено» нижний правый треугольник прозрачен.
        let lone = diagonal_half(&solid(2, 2, red), None);
        assert_eq!(&lone.rgba[0..4], &red);
        assert_eq!(&lone.rgba[12..16], &[0, 0, 0, 0]);
    }

    #[test]
    fn the_two_spellings_of_the_colour_key_agree() {
        assert_eq!(
            SOURCE_COLOR_KEY,
            (u32::from(ICON_COLORKEY[0]) << 16)
                | (u32::from(ICON_COLORKEY[1]) << 8)
                | u32::from(ICON_COLORKEY[2])
        );
    }

    #[test]
    fn a_cached_picture_loses_its_cyan_and_keeps_the_cyan_rgb() {
        // RGB обязан остаться голубым: `tint_icon_variant` узнаёт ключевые пиксели именно по нему.
        let mut resources = UiResources::new();
        resources.insert_picture(
            "button.tga",
            from_texels(&[[0, 255, 255, 255], [10, 20, 30, 255]]),
        );
        let cached = resources.picture("button.tga").expect("cached");
        assert_eq!(cached.rgba, [0, 255, 255, 0, 10, 20, 30, 255]);
    }

    #[test]
    fn a_picture_whose_alpha_plane_is_all_zero_comes_out_visible() {
        // 75 из 635 32-битных картинок интерфейса такие (флажки журнала, портреты `*_talk`).
        let mut resources = UiResources::new();
        resources.insert_picture(
            "flag.tga",
            from_texels(&[[0, 255, 255, 0], [10, 20, 30, 0]]),
        );
        let cached = resources.picture("flag.tga").expect("cached");
        assert_eq!(cached.rgba, [0, 255, 255, 0, 10, 20, 30, 255]);
    }

    #[test]
    fn the_ports_own_blank_stand_in_stays_invisible() {
        // Заглушка `scene.rs` `DecodedTexture::new(1, 1, vec![0; 4])` на месте непрогрузившейся картинки не должна стать чёрной точкой.
        let mut resources = UiResources::new();
        resources.insert_picture("missing.tga", from_texels(&[[0, 0, 0, 0]]));
        assert_eq!(
            resources.picture("missing.tga").expect("cached").rgba,
            [0; 4]
        );
    }

    #[test]
    fn a_real_alpha_plane_survives_the_key() {
        let mut resources = UiResources::new();
        resources.insert_picture(
            "caret.tga",
            from_texels(&[[1, 2, 3, 0x80], [4, 5, 6, 0], [0, 255, 255, 255]]),
        );
        let cached = resources.picture("caret.tga").expect("cached");
        assert_eq!(cached.rgba, [1, 2, 3, 0x80, 4, 5, 6, 0, 0, 255, 255, 0]);
    }

    #[test]
    fn keying_an_already_keyed_picture_changes_nothing() {
        // `insert_picture` зовётся и на синтезированные иконки из уже ключёванной базы — второй проход тождественен.
        let once = {
            let mut resources = UiResources::new();
            resources.insert_picture("a.tga", from_texels(&[[0, 255, 255, 255], [7, 8, 9, 255]]));
            resources.picture("a.tga").expect("cached").rgba.clone()
        };
        let mut resources = UiResources::new();
        resources.insert_picture(
            "a.tga",
            DecodedTexture::new(2, 1, once.clone()).expect("texture"),
        );
        assert_eq!(resources.picture("a.tga").expect("cached").rgba, once);
    }

    #[test]
    fn a_screen_walk_lists_exactly_what_the_data_says_it_draws() {
        let resources = resources();
        let mut builder = UiBuilder::new(&resources);
        builder.screen(&sheet(), [0, 0, 640, 480]);
        let frame = builder.finish();
        // Подложка + рамка + два глифа; `lamp` в состоянии 0 с ПУСТОЙ колонкой ничего не рисует — шипнутое умолчание HUD.
        let (pictures, glyphs) = frame.counts();
        assert_eq!((pictures, glyphs), (2, 2));
        assert_eq!(frame.quads[0].dst, [0, 0, 640, 480]);
        assert_eq!(frame.quads[1].dst, [0, 0, 40, 20]);
        assert_eq!(frame.quads[2].dst, [200, 200, 204, 206]);
        assert_eq!(frame.quads[3].dst, [204, 200, 208, 206]);
        assert_eq!(frame.quads[2].color, [0.0, 1.0, 0.0, 1.0], "65280 is green");
        assert_eq!(frame.quads[2].blend, UiBlend::Glyph);
        // Две картинки и один атлас.
        assert_eq!(frame.textures.len(), 3);
        assert_eq!(frame.textures[2].key, "font:msg_s");
    }

    #[test]
    fn a_static_draws_the_picture_of_its_current_state() {
        let resources = resources();
        let mut screen = sheet();
        crate::logic::screens::set_static_state(screen.widget_mut("lamp").expect("lamp"), 1);
        let mut builder = UiBuilder::new(&resources);
        builder.screen(&screen, [0, 0, 640, 480]);
        let frame = builder.finish();
        let lamp = frame
            .quads
            .iter()
            .find(|quad| frame.textures[quad.texture].key == "lamp1.tga")
            .expect("state 1 draws");
        assert_eq!(lamp.dst, [100, 100, 120, 110]);
        assert_eq!(lamp.src, [0, 0, 20, 10]);
    }

    #[test]
    fn a_blit_is_clipped_and_the_source_moves_with_it() {
        // Картинка 40x20 в (0,0), обрезка срезает десять пикселей слева.
        let clipped = clip_blit([0, 0, 40, 20], [0, 0, 40, 20], [10, 5, 30, 20]);
        assert_eq!(clipped, Some(([10, 5, 30, 20], [10, 5, 30, 20])));
        // Целиком снаружи: ничего.
        assert_eq!(
            clip_blit([0, 0, 10, 10], [0, 0, 10, 10], [50, 50, 60, 60]),
            None
        );
        // Прямоугольник, лишь касающийся края обрезки, пуст (оба полуоткрыты).
        assert_eq!(
            clip_blit([0, 0, 10, 10], [0, 0, 10, 10], [10, 0, 20, 10]),
            None
        );
    }

    #[test]
    fn a_picture_wider_than_its_region_is_clipped_and_never_squeezed() {
        // `GameScreen/metal` в миниатюре: коробка полигона уже арта.
        let mut resources = UiResources::new();
        resources.insert_picture("wide.tga", picture(60, 20));
        let table = "name\ttype\tregion\timage\r\n\t\t0,0,640,480\t\r\n\
metal\twidget\t0,0,10,0,50,20,0,20\twide.tga\r\n";
        let screen = Screen::parse("Wide.txt", table.as_bytes()).expect("parse");
        assert!(screen.widget("metal").expect("metal").region.is_polygon());
        let mut builder = UiBuilder::new(&resources);
        builder.screen(&screen, [0, 0, 640, 480]);
        let frame = builder.finish();
        assert_eq!(frame.quads.len(), 1);
        // Коробка 50, картинка 60: обрезка до 50 и источник вместе с ней.
        assert_eq!(frame.quads[0].dst, [0, 0, 50, 20]);
        assert_eq!(frame.quads[0].src, [0, 0, 50, 20]);
    }

    #[test]
    fn a_paragraph_stops_at_the_bottom_of_its_box() {
        let resources = resources();
        let mut builder = UiBuilder::new(&resources);
        let font = block_font();
        // Три строки одного глифа в коробке высотой в две.
        let paragraph = layout_paragraph(
            &font,
            b"a\nb\nc",
            crate::model::text::HAlign::Left,
            crate::model::text::VAlign::Top,
            100,
            12,
            0,
        );
        assert_eq!(paragraph.lines.len(), 3);
        builder.paragraph("msg_s", &paragraph, 0, 0, 12, PLAIN, [0, 0, 640, 480]);
        let frame = builder.finish();
        assert_eq!(frame.counts(), (0, 2), "the third line is past the box");
    }

    /// X КАЖДОЙ буквы обязан совпадать с положением этой буквы в набранной до конца строке: прежний порт резал строку ДО раскладки, и при `align=wide` растяжка пересчитывалась на каждый знак — слова ползли влево. `{ДИЗ}` `sub_4BE3E0`: набор — диапазон по раскладке ВСЕГО текста.
    #[test]
    fn a_console_text_box_types_left_to_right_without_moving_a_single_letter() {
        use crate::logic::interface::{Body, ConsoleReveal};

        // `wide|top` и `console`, как у `content` в `DialogScreen.txt`; рамка шире строки, иначе растягивать нечего.
        let table = "name\ttype\tregion\ttextbox_font\ttextbox_color\ttextbox_text\t\
textbox_align\ttextbox_mode\r\n\t\t0,0,640,480\t\t\t\t\t\r\n\
content\ttextbox\t0,0,400,60\tmsg_s\t65280\tab cd ef\twide|top\tconsole\r\n";
        let resources = resources();
        let glyph_xs = |revealed: Option<usize>| -> Vec<i32> {
            let mut screen = Screen::parse("D.txt", table.as_bytes()).expect("parse");
            if let Some(Body::TextBox(box_)) =
                screen.widget_mut("content").map(|widget| &mut widget.body)
            {
                box_.reveal = revealed.map(|revealed| ConsoleReveal {
                    revealed,
                    caret: false,
                });
            }
            let mut builder = UiBuilder::new(&resources);
            builder.screen(&screen, [0, 0, 640, 480]);
            builder
                .finish()
                .quads
                .iter()
                .filter(|quad| quad.blend == UiBlend::Glyph)
                .map(|quad| quad.dst[0])
                .collect()
        };

        // `ab cd ef` — шесть букв и два пробела; `block_font` рисует и пробелы (все 256 глифов — квадратики), в кадр попадают все восемь.
        let full = glyph_xs(Some(8));
        assert_eq!(full.len(), 8, "строка набрана целиком");
        for shown in 0..=8 {
            let partial = glyph_xs(Some(shown));
            assert_eq!(partial.len(), shown, "нарисовано ровно {shown} знаков");
            assert_eq!(
                partial,
                full[..shown],
                "при {shown} знаках буквы стоят не там, где встанут в готовой строке"
            );
        }
        // Первая буква у ЛЕВОГО края рамки с первого знака.
        assert_eq!(glyph_xs(Some(1)), vec![0]);
        // Обычный текстбокс рисует всё; последней строке растяжка снята (`{ДИЗ}` 0x4BEF30), позиции те же.
        assert_eq!(glyph_xs(None), full);
    }

    /// Текстбокс с полосой прокрутки: стрелки лежат в правых углах рамки, текст укладывается без их ширины и уезжает вверх на сдвиг (`{ДИЗ}` `sub_488040`, `sub_4883B0`).
    #[test]
    fn a_scrolling_text_box_draws_its_arrows_and_shifts_its_text() {
        use crate::logic::interface::Body;

        // Рамка 40x12, полоса 8x6: текст `a\nb\nc` — три строки по 6, видны две.
        let table = "name\ttype\tregion\ttextbox_font\ttextbox_color\ttextbox_text\t\
textbox_align\ttextbox_scrollrequire\ttextbox_scrollupimage\ttextbox_scrolldownimage\t\
textbox_scrollwidth\ttextbox_scrollheight\r\n\t\t0,0,640,480\t\t\t\t\t\t\t\t\t\r\n\
content\ttextbox\t100,100,140,112\tmsg_s\t65280\ta\\nb\\nc\tleft|top\t1\tlamp1.tga\tlamp1.tga\t8\t6\r\n";
        let mut resources = resources();
        resources.insert_picture("lamp1.tga", picture(8, 6));
        let draw = |offset: i32| {
            let mut screen = Screen::parse("D.txt", table.as_bytes()).expect("parse");
            if let Some(Body::TextBox(box_)) =
                screen.widget_mut("content").map(|widget| &mut widget.body)
            {
                box_.style.text = "a\nb\nc".to_owned();
                box_.scroll_offset = offset;
            }
            let mut builder = UiBuilder::new(&resources);
            builder.screen(&screen, [0, 0, 640, 480]);
            builder.finish()
        };
        let top = draw(0);
        let arrows: Vec<_> = top
            .quads
            .iter()
            .filter(|quad| quad.blend != UiBlend::Glyph)
            .map(|quad| quad.dst)
            .filter(|dst| dst[2] - dst[0] == 8)
            .collect();
        assert!(
            arrows.contains(&[132, 100, 140, 106]),
            "`up` в правом верхнем углу рамки: {arrows:?}"
        );
        assert!(
            arrows.contains(&[132, 106, 140, 112]),
            "`down` в правом нижнем углу рамки: {arrows:?}"
        );
        let first_row = |frame: &UiFrame| {
            frame
                .quads
                .iter()
                .filter(|quad| quad.blend == UiBlend::Glyph)
                .map(|quad| quad.dst[1])
                .collect::<Vec<_>>()
        };
        assert_eq!(first_row(&top), vec![100, 106], "две строки в рамке");
        // Сдвиг на три пикселя: первая строка выглядывает сверху (клипуется рамкой), вторая и третья ниже, в рамку влезают все три.
        assert_eq!(draw(0).counts().1, 2);
        assert_eq!(draw(-3).counts().1, 3, "сдвиг двигает текст вверх");
    }

    /// Курсор `"_"` встаёт за последним набранным знаком, а не в конце строки, и гаснет, когда стратегия говорит «не виден».
    #[test]
    fn the_caret_stands_where_the_pen_stopped() {
        use crate::logic::interface::{Body, ConsoleReveal};

        let table = "name\ttype\tregion\ttextbox_font\ttextbox_color\ttextbox_text\t\
textbox_align\ttextbox_mode\r\n\t\t0,0,640,480\t\t\t\t\t\r\n\
content\ttextbox\t0,0,400,60\tmsg_s\t65280\tabcd\twide|top\tconsole\r\n";
        let resources = resources();
        let draw = |revealed: usize, caret: bool| -> Vec<i32> {
            let mut screen = Screen::parse("D.txt", table.as_bytes()).expect("parse");
            if let Some(Body::TextBox(box_)) =
                screen.widget_mut("content").map(|widget| &mut widget.body)
            {
                box_.reveal = Some(ConsoleReveal { revealed, caret });
            }
            let mut builder = UiBuilder::new(&resources);
            builder.screen(&screen, [0, 0, 640, 480]);
            builder
                .finish()
                .quads
                .iter()
                .filter(|quad| quad.blend == UiBlend::Glyph)
                .map(|quad| quad.dst[0])
                .collect()
        };
        // Глиф теста шириной 4: набрано два знака — курсор на X = 8.
        assert_eq!(draw(2, true), vec![0, 4, 8]);
        assert_eq!(draw(2, false), vec![0, 4], "погасший курсор не рисуется");
        // Набрано всё — курсор за последней буквой на той же строке.
        assert_eq!(draw(4, true), vec![0, 4, 8, 12, 16]);
    }

    #[test]
    fn the_asset_census_skips_a_video_named_in_a_picture_column() {
        let table = "name\ttype\tregion\tstatic_states\tstatic_image0\tstatic_image1\r\n\
\t\t0,0,640,480\t\t\t\r\n\
journal\tstatic\t0,0,10,10\t2\tsign.tga\tbinks-kdr/sign.bik\r\n";
        let screen = Screen::parse("J.txt", table.as_bytes()).expect("parse");
        let assets = screen_assets(&screen);
        assert_eq!(
            assets.pictures.iter().collect::<Vec<_>>(),
            ["sign.tga"],
            "a .bik state is not a texture and must never reach the extension fallback"
        );
    }

    #[test]
    fn the_census_finds_every_picture_and_face_a_screen_names() {
        let assets = screen_assets(&sheet());
        assert_eq!(
            assets
                .pictures
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["back.tga", "frame.tga", "lamp1.tga"]
        );
        assert_eq!(
            assets.fonts.iter().map(String::as_str).collect::<Vec<_>>(),
            ["msg_s"]
        );
    }

    #[test]
    fn a_missing_picture_draws_nothing_and_is_reported_once() {
        let resources = UiResources::new();
        let mut builder = UiBuilder::new(&resources);
        builder.screen(&sheet(), [0, 0, 640, 480]);
        let missing = builder.missing();
        assert_eq!(
            missing,
            ["back.tga", "fonts/msg_s.mlf", "frame.tga"],
            "every unavailable asset is named exactly once"
        );
        assert!(builder.finish().is_empty());
    }

    #[test]
    fn an_atlas_byte_becomes_all_four_channels() {
        let mut font = block_font();
        font.atlas_width = 2;
        font.atlas_height = 1;
        font.atlas = vec![0x00, 0x7F];
        let texture = font_atlas_texture(&font).expect("atlas");
        assert_eq!(texture.rgba, [0, 0, 0, 0, 0x7F, 0x7F, 0x7F, 0x7F]);
    }

    #[test]
    fn colours_arrive_as_the_data_writes_them() {
        assert_eq!(text_color(0x00FF_0000), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(text_color(65280), [0.0, 1.0, 0.0, 1.0]);
        // Самый частый цвет интерфейса — розово-пурпурный (модуль `crate::logic::interface`).
        let pink = text_color(16_666_600);
        assert!(pink[0] > 0.9 && pink[1] < 0.4 && pink[2] > 0.8, "{pink:?}");
    }
}
