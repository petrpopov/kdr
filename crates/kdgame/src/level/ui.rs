//! The drawing half of the widget engine: a [`Screen`] becomes a flat list of clipped blits.
//!
//! Everything here is integer pixel arithmetic and knows nothing about wgpu — [`super::ui_pass`]
//! turns the list into quads, exactly as [`super::halo`]/[`super::halo_pass`] are split. The
//! original has no such split (it blits straight to a DirectDraw surface), so the seam is this
//! port's; the arithmetic on either side of it is the original's.
//!
//! # The original, in the order this module reproduces it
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
//! # ⭐ The colour key is CYAN, and it is disassembled
//!
//! Every shipped interface `.tga` is 24-bit with no alpha channel at all, and 300 of the 774 of
//! them are more than 15% one single colour. That colour is where the transparency lives, and
//! `SurfaceMgr::Load` (`sub_4BC680`) is what installs it — disassembled at `0x4BC7EA..0x4BC82F`:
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
//! Green | blue with red left out — **pure cyan**, whatever the bit depth: `0x0000FFFF` at 32 bpp,
//! `0x07FF` in 565. And the shipped art agrees independently: the dominant colour of those 300
//! files is the byte triple `FF FF 00`, which is TGA's B,G,R order for R=0, G=255, B=255.
//!
//! # What this module does NOT do
//!
//! Input. Hit testing already lives in [`Screen::hit_test`], and the focus/event machinery
//! (`sub_4BB100`, `sub_4BAD60`, `WidgetMouseFocus`) is a separate block of M8.

use super::assets::DecodedTexture;
use crate::logic::interface::{Body, Screen, Widget};
use crate::model::font::Font;
use crate::model::text::{layout_paragraph, Paragraph};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// `left, top, right, bottom` in absolute device pixels, half-open on the right and bottom — the
/// same convention [`crate::logic::interface::Region`] uses, and the same one `sub_4763E0` stores.
pub type Rect = [i32; 4];

/// How a quad's texels reach the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiBlend {
    /// A picture blit with the source colour key of the module header: a texel equal to cyan is
    /// not written at all, everything else is written opaque and modulated by the quad's colour.
    Picture = 0,
    /// A `.mlf` glyph. The atlas byte is coverage AND brightness at once (`sub_4B9B00` expands it
    /// with `*dst = 0x01010101 * b`), so the colour comes wholly from the quad and the texel only
    /// says how much of it lands.
    Glyph = 1,
}

/// One blit: a source rectangle of one texture onto a destination rectangle of the frame, 1:1.
///
/// Never scaled — the blit itself maps texel `src` onto the same pixel count of `dst`, and the
/// original blits `RECT` to `RECT` through DirectDraw with the shipped art authored to fit: of the
/// 41 `GameScreen.txt` widgets that carry a picture, every single one is exactly its region's size
/// but `metal`, whose region is a seven-vertex POLYGON and whose 360x467 picture is therefore five
/// pixels wider than the polygon's box. Clipped, not squeezed.
///
/// ⭐ HiDPI (2026-09-22, решение порта): `dst` lives in LOGICAL layout pixels — the whole module
/// lays out in `frame.width / ui_scale × frame.height / ui_scale`, `ui_scale` being the WHOLE
/// factor from `skin_ui::scene::GpuFrame::whole_ui_scale`. The multiply back to the physical
/// framebuffer happens in exactly one place, [`super::ui_pass::UiPass::set_frame`], and it is a
/// whole factor so no quad is ever resampled. At factor 1 the two spaces coincide and nothing in
/// this module knows the difference.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UiQuad {
    /// Index into [`UiFrame::textures`].
    pub texture: usize,
    /// Where on the frame, absolute pixels.
    pub dst: Rect,
    /// Where in the texture, texels.
    pub src: Rect,
    /// Straight RGBA multiplier. For [`UiBlend::Picture`] this is white for everything the shipped
    /// data draws; for [`UiBlend::Glyph`] it is the widget's `text_color`.
    pub color: [f32; 4],
    pub blend: UiBlend,
}

/// A texture the frame's quads index, with the key it is cached under (a logical asset path for a
/// picture, `font:<face>` for a glyph atlas).
#[derive(Debug, Clone)]
pub struct UiTexture {
    pub key: String,
    pub image: Arc<DecodedTexture>,
}

/// One frame of the interface overlay, in draw order.
#[derive(Debug, Clone, Default)]
pub struct UiFrame {
    pub textures: Vec<UiTexture>,
    pub quads: Vec<UiQuad>,
}

impl UiFrame {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.quads.is_empty()
    }

    /// How many quads of each kind — `(pictures, glyphs)`. Diagnostic, and what the GPU smoke test
    /// asserts against.
    #[must_use]
    pub fn counts(&self) -> (usize, usize) {
        let glyphs = self
            .quads
            .iter()
            .filter(|quad| quad.blend == UiBlend::Glyph)
            .count();
        (self.quads.len() - glyphs, glyphs)
    }
}

/// One loaded face plus its atlas as a texture.
#[derive(Debug)]
pub struct UiFont {
    pub font: Font,
    pub atlas: Arc<DecodedTexture>,
}

/// Expands a `.mlf` atlas into the RGBA the GPU wants.
///
/// Not an invention: `sub_4B9B00` writes each source byte into a 32-bit surface as
/// `*dst++ = 16843009 * b`, and `16843009` is `0x01010101` — the byte in all four channels. This
/// is that multiply, done once at load instead of once per blit.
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

/// The pictures and faces a screen names, so a caller can load them before the first frame — the
/// original loads them in the widget constructors (`DXImage::Load` through `sub_4BCAF0`), which is
/// likewise before anything is drawn.
#[derive(Debug, Clone, Default)]
pub struct ScreenAssets {
    /// Logical paths, deduplicated and in a stable order.
    pub pictures: BTreeSet<String>,
    /// Face names for `text_font`/`textbox_font`/`edit_font`/`multiedit_font`.
    pub fonts: BTreeSet<String>,
}

/// Extensions this port's texture decoder understands. Anything else a picture column names is
/// skipped rather than offered to the loader — `GameScreen.txt`'s `journal` widget genuinely lists
/// `binks-kdr/sign.bik` as one of its three states, and handing that to
/// [`crate::shell::Assets::texture_rgba`] would let the extension fallback quietly substitute the
/// unrelated `sign.tga` that lives beside it.
const PICTURE_EXTENSIONS: [&str; 2] = [".tga", ".dds"];

fn is_picture(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    PICTURE_EXTENSIONS
        .iter()
        .any(|extension| lower.ends_with(extension))
}

/// Everything [`draw_screen`] will ask [`UiResources`] for.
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

/// The decoded pictures and faces the overlay draws from, keyed the way the screen names them.
///
/// Deliberately a plain cache the CALLER fills: `model/` and `level/ui.rs` do no file I/O, so a
/// mod's own art keeps winning through the one overlay index the rest of the port reads
/// (`shell::Assets`).
#[derive(Debug, Default)]
pub struct UiResources {
    pictures: BTreeMap<String, Arc<DecodedTexture>>,
    fonts: BTreeMap<String, Arc<UiFont>>,
}

impl UiResources {
    #[must_use]
    pub fn new() -> UiResources {
        UiResources::default()
    }

    /// Кладёт картинку в кэш, НАЛОЖИВ ключ прозрачности ([`apply_picture_color_key`]).
    ///
    /// Это и есть «поверхность-картинка» оригинала: `SurfaceMgr::Load` (`sub_4BC680`, разбор в
    /// шапке модуля) вешает `DDCKEY_SRCBLT` ровно на то, что попадает в этот кэш, и ни на что
    /// другое. Мировые текстуры идут мимо — они приезжают из того же
    /// [`crate::level::assets::Assets::texture_rgba`], но в [`UiResources`] не ложатся, и ключа у
    /// них в оригинале тоже нет.
    ///
    /// Наложение идёт ЗДЕСЬ, а не в загрузчике, именно потому, что загрузчик один на 2D и 3D.
    pub fn insert_picture(&mut self, logical: &str, mut image: DecodedTexture) {
        apply_picture_color_key(&mut image);
        self.pictures.insert(logical.to_owned(), Arc::new(image));
    }

    /// Records a face. A face whose atlas is empty is dropped: it can draw nothing, and keeping it
    /// would make every glyph look up a zero-sized texture.
    pub fn insert_font(&mut self, name: &str, font: Font) {
        let Some(atlas) = font_atlas_texture(&font) else {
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

/// ≙ `sub_4763E0`'s component-wise rectangle intersection, which is how `Widget::RecalcAbsolute`
/// (`sub_4BAE00`) narrows a clip: `max` of the lefts/tops, `min` of the rights/bottoms.
#[must_use]
pub fn intersect(a: Rect, b: Rect) -> Rect {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

/// Half-open: a rectangle whose right is not past its left covers nothing.
#[must_use]
pub fn is_empty_rect(rect: Rect) -> bool {
    rect[2] <= rect[0] || rect[3] <= rect[1]
}

/// ≙ the `dst`/`src` pair `sub_4B9580` builds: the destination is clamped into the clip rectangle
/// and the source is moved by exactly the same amounts, so the blit stays 1:1.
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

/// `0x00RRGGBB` as the shader wants it.
///
/// ⚠️ The original stores this colour in the four vertices' DIFFUSE with an **alpha of zero**
/// (`sub_48D3B0`/`sub_48D700`, and the default is `-1` = `0xFFFFFFFF`). Taken here as fully opaque
/// instead: a zero alpha would make every string in the game invisible, so the original's blend
/// state plainly does not read it. Recorded in `crates/kdgame/oracle/KNOWN_DIVERGENCES.md`.
#[must_use]
pub fn text_color(rgb: u32) -> [f32; 4] {
    [
        ((rgb >> 16) & 0xFF) as f32 / 255.0,
        ((rgb >> 8) & 0xFF) as f32 / 255.0,
        (rgb & 0xFF) as f32 / 255.0,
        1.0,
    ]
}

/// White — what a picture blit is modulated by when nothing tints it.
pub const PLAIN: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

/// ⭐ Блок F: цвет-ключ прозрачности иконки предмета — `cmp eax, 0xffff00` (`0x484AFE`,
/// `0x484BDE`, `0x484CC7`), то есть `COLORREF 0x00BBGGRR` = голубой `RGB(0, 255, 255)`.
///
/// **Не выдумка порта, а формат шипнутых данных**: у всех 319 файлов
/// `Pictures/Interface/Inventory/**/*.tga` самый частый цвет — ровно этот.
pub const ICON_COLORKEY: [u8; 3] = [0, 255, 255];

/// Тот же ключ, но в виде `0xAARRGGBB` растрового слоя — единственное определение на весь порт.
/// Тест `the_two_spellings_of_the_colour_key_agree` держит обе записи вместе.
pub use skin_ui::tga::SOURCE_COLOR_KEY;

/// ⭐ Наложить ключ прозрачности на 2D-картинку интерфейса. Вызывается из
/// [`UiResources::insert_picture`], то есть на КАЖДУЮ картинку, которую видит игрок: HUD,
/// инвентарь, портреты, курсоры, экран скрытого хода, синтезированные варианты иконок.
///
/// Правила и доказательства — [`skin_ui::tga::apply_source_color_key`]; здесь та же арифметика по
/// RGBA-байтам, потому что [`DecodedTexture`] живёт в RGBA, а не в `0xAARRGGBB`.
///
/// ⚠️ Одно исключение, которого нет у оригинала: **однотонная полностью прозрачная картинка не
/// трогается**. Такую не рисует ни один шипнутый файл (у всех 75 картинок интерфейса с нулевой
/// альфой минимум два разных цвета), зато её строит сам порт — заглушка `1×1` на месте
/// непрогрузившейся картинки (`scene.rs`, `DecodedTexture::new(1, 1, vec![0; 4])`). Правило
/// «нулевой альфа-слой считай отсутствующим» сделало бы её чёрной точкой.
pub fn apply_picture_color_key(image: &mut DecodedTexture) {
    key_rgba(&mut image.rgba);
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

/// ⭐ Блок F ≙ `0x484A70` / `0x484B50` / `0x484C30` — синтез одного дополнительного растра иконки
/// предмета: шахматная заливка `fill` по КОПИИ базовой картинки.
///
/// Три функции оригинала отличаются РОВНО значением `fill` (`push 0xff` красный, `push 0xffff`
/// жёлтый, `push 0xffffff` белый); всё остальное у них одно и то же, инструкция в инструкцию:
///
/// ```text
/// for y in 0..dwHeight { for x in 0..dwWidth {          // [ebp-0x78], [ebp-0x74]
///     if (x ^ y) & 1 != 0 { continue }                  // 0x484B05: xor eax,edi; test al,1
///     if GetPixel(hdc, x, y) == 0x00FFFF00 { continue } // 0x484AFE
///     SetPixel(hdc, x, y, fill)                         // ЗАМЕНА, без смешивания
/// } }
/// ```
///
/// Красится **ровно половина растра, включая `(0, 0)`** — предикат истинен при чётной сумме
/// координат. Порядок двух проверок у третьей функции обратный (сначала чётность, потом ключ), но
/// результат от этого не меняется, и золотая таблица это показывает.
///
/// ДОКАЗАНО ИСПОЛНЕНИЕМ БАЙТОВ: `crates/kdgame/oracle/gold/icon_variant_fill.tsv`,
/// `tools/gen_gold_m8_icon.py` — три цикла прогнаны в эмуляторе целиком, заглушены только два
/// вызова GDI на итерацию (импортов в образе нет).
///
/// ⚠️ **Альфа не трогается.** У оригинала её нет вовсе: он работает по 24-битной поверхности
/// DirectDraw, а прозрачность у него и есть [`ICON_COLORKEY`]. Этот порт держит иконку в RGBA,
/// поэтому ключевой пиксель пропускается по своим трём каналам, а альфа перекладывается как есть —
/// прозрачные места остаются прозрачными.
#[must_use]
pub fn tint_icon_variant(source: &DecodedTexture, fill: [u8; 3]) -> DecodedTexture {
    let mut rgba = source.rgba.clone();
    for y in 0..source.height {
        for x in 0..source.width {
            if (x ^ y) & 1 != 0 {
                continue;
            }
            let offset = ((y as usize) * (source.width as usize) + (x as usize)) * 4;
            let Some(pixel) = rgba.get_mut(offset..offset + 3) else {
                continue;
            };
            if pixel == ICON_COLORKEY {
                continue;
            }
            pixel.copy_from_slice(&fill);
        }
    }
    DecodedTexture {
        width: source.width,
        height: source.height,
        rgba,
        // Мип-цепочка исходника сюда не переносится: она описывает ДРУГИЕ пиксели, а пересчитать
        // её шахматкой значит выдумать фильтрацию, которой у оригинала нет. Загрузка текстуры
        // построит цепочку сама (`gpu.rs`), как и для любого TGA.
        shipped_mips: Vec::new(),
    }
}

/// Builds one [`UiFrame`], interning textures as the walk needs them.
pub struct UiBuilder<'a> {
    resources: &'a UiResources,
    frame: UiFrame,
    slots: BTreeMap<String, usize>,
    /// Pictures and faces a widget asked for and the cache did not have, so a caller can report
    /// them once instead of drawing nothing and saying nothing.
    missing: BTreeSet<String>,
}

impl<'a> UiBuilder<'a> {
    #[must_use]
    pub fn new(resources: &'a UiResources) -> UiBuilder<'a> {
        UiBuilder {
            resources,
            frame: UiFrame::default(),
            slots: BTreeMap::new(),
            missing: BTreeSet::new(),
        }
    }

    #[must_use]
    pub fn finish(self) -> UiFrame {
        self.frame
    }

    /// What the walk asked for and did not find, in a stable order.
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

    /// ⭐ D3 ≙ a `DDBLT_COLORFILL` blit — a rectangle of one flat colour, with no picture behind
    /// it.
    ///
    /// The original has exactly this primitive and reaches it through DirectDraw rather than
    /// through a widget: `sub_474BF0` (`0x474BF0`), the fill of `ScriptSceneScreen::Curtain`, is
    /// disassembled at `0x474C28..0x474C64` as
    ///
    /// ```text
    /// memset(&fx, 0, 0x64); fx.dwSize = 0x64; fx.dwFillColor = 0   ; [ebp-0x94] = fx + 80
    /// surface->vt[5](0, 0, 0, 0x400 /* DDBLT_COLORFILL */, &fx)
    /// ```
    ///
    /// So the seam is this port's (a quad list instead of a surface), and the pixels are the
    /// original's. Implemented with a 1x1 opaque-white texel that the quad's colour modulates,
    /// which is the only quad shape [`super::ui_pass`] knows; it is the one place in this module
    /// where a source rectangle is STRETCHED rather than blitted 1:1, and it is safe precisely
    /// because the source is uniform.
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

    /// The 1x1 white texel every [`Self::fill`] of one frame shares. Keyed under a name no asset
    /// path can collide with, since a logical path always carries an extension.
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

    /// One picture at `(x, y)`, its own size, clipped. Silently draws nothing for a picture the
    /// cache does not hold, which is exactly what an unloaded `WidgetImage` does in the original
    /// (`sub_460320` answers `0` for a null surface).
    pub fn picture(&mut self, logical: &str, x: i32, y: i32, clip: Rect) {
        let Some(image) = self.resources.picture(logical) else {
            if !logical.is_empty() {
                self.missing.insert(logical.to_owned());
            }
            return;
        };
        let image = Arc::clone(image);
        let (width, height) = (image.width as i32, image.height as i32);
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

    /// ≙ the placement `sub_466B30` computes for `weapon_icon`: the picture keeps its own size and
    /// is CENTRED in the box, rather than being drawn from its top-left corner.
    ///
    /// The original does it by shrinking the widget's region to the picture
    /// (`v24 = x + (right - w - x) / 2`, then `sub_4BA8C0(l, t, r, b)`); here the region stays as
    /// authored — it is what the anchor pass moves — and the offset is applied at draw time. Same
    /// pixels, and the widget survives a resize.
    ///
    /// The division is C's, truncating toward zero, which for a picture WIDER than its box biases
    /// the overflow to the right by one pixel exactly as the original's does.
    pub fn picture_centered(&mut self, logical: &str, region: Rect, clip: Rect) {
        let Some(image) = self.resources.picture(logical) else {
            if !logical.is_empty() {
                self.missing.insert(logical.to_owned());
            }
            return;
        };
        let (width, height) = (image.width as i32, image.height as i32);
        let x = region[0] + (region[2] - region[0] - width) / 2;
        let y = region[1] + (region[3] - region[1] - height) / 2;
        self.picture(logical, x, y, clip);
    }

    /// Where [`Self::picture_centered`] would actually put the picture — the picture's OWN box
    /// inside `region`, `None` when the picture is not loaded. KDR-120's count label hangs off the
    /// ICON's own bottom band (`SEItemView`'s `text` child is `(0, H-20, W, H)` in the ICON's
    /// coordinates, `sub_4834C0`), not off the grid cell's.
    #[must_use]
    pub fn centered_rect(&self, logical: &str, region: Rect) -> Option<Rect> {
        let image = self.resources.picture(logical)?;
        let (width, height) = (image.width as i32, image.height as i32);
        Some([
            region[0] + (region[2] - region[0] - width) / 2,
            region[1] + (region[3] - region[1] - height) / 2,
            region[0] + (region[2] - region[0] - width) / 2 + width,
            region[1] + (region[3] - region[1] - height) / 2 + height,
        ])
    }

    /// ≙ `sub_4B9F50` (`0x4B9F50`): draw an already-laid-out paragraph inside the box whose
    /// top-left is `(box_x, box_y)` and whose size is `(box_w, box_h)`.
    ///
    /// The vertical walk is the original's, including both of its guards: a line whose top has
    /// reached the box's bottom ENDS the paragraph (`if y >= clipH break`), while a line still
    /// above the box's top is skipped but still advances `y`.
    ///
    /// The argument list is `sub_4B9F50`'s own — font, surface, paragraph, `y0`, `clipW`, `clipH`
    /// — plus the box corner and the colour this port carries per quad instead of in device state.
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

    /// ⭐ **L8 (переделка)** ≙ `sub_4BE3E0` (`0x4BE3E0`): та же прогулка по раскладке, но с
    /// ПОТОЛКОМ по счётчику знаков — `to` в оригинале.
    ///
    /// `limit = None` ≙ обычной отрисовке ([`Self::paragraph`], `sub_4B9F50`): рисуется всё.
    /// `limit = Some(n)` — знаки с номерами `>= n` не рисуются, и прогулка обрывается ровно там,
    /// `[ДИЗ]` `0x4BE4F0`: `cmp esi, [ebp+0x20]; jge` — то есть Y остаётся на строке, где набор
    /// остановился, и туда же встаёт курсор.
    ///
    /// Возвращает положение пера в момент остановки — `[ДИЗ]` `0x4BE5F2`..`0x4BE5FF` кладёт ровно
    /// эту пару в выходные аргументы, а стратегия отдаёт её виджету `caret` (`vt[96]`).
    /// Счётчик знаков включает пробелы между словами (`0x4BE58B`).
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
        let key = font_key(face);
        let texture = self.slot(&key, &font.atlas);
        let line_height = font.font.line_height as i32;
        let mut y = paragraph.y_offset;
        // ≙ `esi` в `sub_4BE3E0`: сколько знаков уже пройдено, считая пробелы между словами.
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
                    // `sub_4B9F50` draws the separating space itself; it is not stored in the
                    // line's words.
                    pen = if visible_row {
                        self.glyph(&font, texture, b' ', box_x, box_y, pen, y, color, clip)
                    } else {
                        pen + crate::model::text::measure(&font.font, b" ")
                    };
                    drawn += 1;
                }
                // Justification (`wide`) spreads the slack after every word.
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

    /// ⭐ KDR-120 ≙ код-виджет `text` у `SEItemView` (ctor `sub_4834C0`): строка, уложенная и
    /// нарисованная в заданном боксе с явными выравниваниями — тот же путь
    /// `sub_4C0C50` → `sub_4B9F50`, которым оригинал рисует текст ЛЮБОГО виджета, только источник
    /// строки — код, а не таблица `interface`. Выравнивания берутся раздельными
    /// [`HAlign`]/[`VAlign`], потому что именно в эту пару `vt[188]` раскладывает единый флаг
    /// виджета (`crate::logic::interface::Align::horizontal`/`vertical`).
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

    /// ≙ `sub_4B9580` (`0x4B9580`): blit one glyph and answer where the next one starts.
    ///
    /// The pen moves by the SUM of the three metrics whether or not anything was drawn — the
    /// original writes its out-parameter on every call, blit or no blit.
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

    /// One line of text at an absolute position, laid out by [`Font::layout_line`] rather than by
    /// the paragraph machinery — for callers that have no widget, only a string and a corner.
    pub fn line(&mut self, face: &str, text: &str, x: i32, y: i32, color: [f32; 4], clip: Rect) {
        let Some(font) = self.resources.font(face) else {
            if !face.is_empty() {
                self.missing.insert(format!("fonts/{face}.mlf"));
            }
            return;
        };
        let font = Arc::clone(font);
        let key = font_key(face);
        let texture = self.slot(&key, &font.atlas);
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

    /// ⭐ One whole `Dialog`: its backdrop, then every visible widget in file order.
    ///
    /// Order is the original's and it matters: children are a doubly linked list walked from the
    /// HEAD in every draw slot, so the LAST row of the table lies on top (slot 5, `sub_4BA6F0`,
    /// "raise" is a move to the tail). Hit testing walks the same list backwards, which
    /// [`Screen::hit_test`] already does.
    ///
    /// `clip` is the rectangle the screen itself is confined to — the window, in practice. Each
    /// widget's own clip is `own region ∩ that`, which is what `sub_4BAE00` computes for a widget
    /// whose clipper flag is clear.
    pub fn screen(&mut self, screen: &Screen, clip: Rect) {
        self.screen_at(screen, 0, 0, clip);
    }

    /// [`Self::screen`] with the whole sheet shifted by `(offset_x, offset_y)` device pixels.
    ///
    /// This is how a NESTED `Dialog` reaches the frame — `GameScreen::MessageWindow`,
    /// `PersonIconMgr::Monitor` and `VehicleMonitor` are all full screens of their own
    /// (`MessageWindow.txt`, `PersonMonitor.txt`, `VehicleMonitor.txt`) that the HUD owns and
    /// places. `Widget::RecalcAbsolute` (slot 38, `sub_4BAE00`) does exactly this in the original:
    /// a child's absolute position is its own region plus its parent's accumulated offset.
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
            // `sub_48C1E0`: a `widget` row is the only kind whose `image` column is read.
            Body::Container => {
                if let Some(image) = widget.image.clone() {
                    self.picture(&image, x, y, clip);
                }
            }
            // `sub_48AF60` installs three pictures indexed by STATE, and the constructor leaves
            // the button in `Normal`.
            //
            // ⭐ **Живой прогон 2026-08-19, находка 2 («кнопка ОК без анимации нажатия»):** тут
            // стояло `images[0]` литералом с припиской «какое состояние показывает живая кнопка —
            // дело блока ввода». Состояние теперь ведёт сама кнопка
            // ([`crate::logic::interface::Button::state`] ≙ `Button+0x40`, `[ДИЗ]` `sub_4BD3E0`),
            // и картинка выбирается по нему — иначе нажатие не видно НИКОГДА, а у кнопки `back`
            // окна реплики нажатие — единственная картинка, которая у неё вообще есть.
            Body::Button(button) => {
                let image = button.image(button.state).to_owned();
                self.picture(&image, x, y, clip);
            }
            // `sub_48BA10` + `sub_4BC060`: `static_states` pictures, the current one showing.
            // A state whose column is EMPTY draws nothing, and that is the shipped default: 20 of
            // the 35 `GameScreen.txt` statics leave `static_image0` blank, so the HUD's buttons
            // are invisible until the game selects a soldier and calls `SetState`.
            Body::Static(art) => {
                if let Some(image) = art.images.get(art.state).cloned() {
                    self.picture(&image, x, y, clip);
                }
            }
            Body::Text(style) => {
                self.styled_text(&style.font, &style.text, style, region, clip);
            }
            // ⭐ **L8 (переделка):** у текстбокса СВОЯ раскладка (`sub_4BEDE0`), а не та, что у
            // `text`-виджета (`sub_4C0C50`), и отличий у неё два: последняя строка не растягивается
            // ([`crate::model::text::drop_last_line_justification`]) и `mode=console` рисует не всю
            // строку, а первые `revealed` знаков, ставя за ними курсор.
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
            // `sub_48B910` was not disassembled and no shipped `GameScreen` widget is one.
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
        // `sub_48BBD0` hands the region's BOX to the text widget verbatim, and `sub_48DA20` lays
        // the paragraph out inside it. The tab size is the paragraph's own field (`+32`); nothing
        // in the shipped interface tables sets it, so it stays zero.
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

    /// ⭐ **L8 (переделка)** ≙ `sub_4BEDE0` (раскладка+отрисовка `TextBox`) плюс, для
    /// `mode=console`, кадровый шаг стратегии `sub_4885F0`.
    ///
    /// Два отличия от [`Self::styled_text`], и оба сняты с оригинала:
    ///
    /// 1. `[ДИЗ]` `0x4BEF30`: при `align=wide` последней строке снимается растяжка
    ///    ([`crate::model::text::drop_last_line_justification`]);
    /// 2. `[ДИЗ]` `0x4BE3E0`: набор — это ПОТОЛОК по счётчику знаков над раскладкой ВСЕГО текста,
    ///    поэтому строка кладётся в раскладку целиком, а рисуются первые `revealed` знаков. Курсор
    ///    (`"_"`, `[ДИЗ]` `0x68903C`) встаёт туда, где остановилось перо — отдельным виджетом
    ///    `caret`, а не знаком в строке.
    fn text_box(&mut self, box_: &crate::logic::interface::TextBox, region: Rect, clip: Rect) {
        let style = &box_.style;
        let face = style.font.as_str();
        if style.text.is_empty() || face.is_empty() {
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
        let bytes = cp1251_bytes(&style.text);
        let mut paragraph = layout_paragraph(
            &font.font,
            &bytes,
            style.align.horizontal(),
            style.align.vertical(),
            width as u32,
            height as u32,
            0,
        );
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
        // Курсор рисуется только у консольного текстбокса и только когда он виден.
        if let (Some(reveal), Some((pen_x, pen_y))) = (box_.reveal, pen) {
            if reveal.caret {
                for byte in cp1251_bytes(crate::logic::say::CARET_TEXT) {
                    self.glyph_at(face, byte, region[0], region[1], pen_x, pen_y, color, clip);
                }
            }
        }
    }

    /// One glyph by face name — [`Self::glyph`] for callers that hold a face rather than a
    /// [`UiFont`]. Returns nothing: the caret is one glyph and nothing follows it.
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
        let texture = self.slot(&font_key(face), &font.atlas);
        self.glyph(&font, texture, byte, box_x, box_y, pen, y, color, clip);
    }
}

/// How a face is keyed among the frame's textures — distinct from any logical picture path.
#[must_use]
pub fn font_key(face: &str) -> String {
    format!("font:{face}")
}

/// Back to the bytes the engine's own text pipeline works in.
///
/// Every string in this port arrives already CP1251-DECODED (`Table::parse` does it at load), but
/// [`crate::model::text`] and [`Font`] are byte machines — the glyph table is 256 entries indexed
/// by CP1251 byte and the wrap arithmetic counts bytes. A character CP1251 cannot hold is dropped,
/// which is exactly what `Font::glyph` does with one anyway: the pen does not move over it.
#[must_use]
fn cp1251_bytes(text: &str) -> Vec<u8> {
    text.chars()
        .filter_map(mll_core::text::encode_cp1251)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::interface::Screen;
    use crate::model::font::{Glyph, GLYPHS};

    /// A face whose every glyph is a solid 4x6 block at the atlas origin, advancing by 4.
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
        // `scene.rs` кладёт `DecodedTexture::new(1, 1, vec![0; 4])` на месте непрогрузившейся
        // картинки. Правило «нулевой альфа-слой считай отсутствующим» сделало бы её чёрной точкой.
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
        // `insert_picture` зовётся и на синтезированные варианты иконок, построенные из уже
        // ключёванной базы, — второй проход обязан быть тождественным.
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
        // Backdrop + frame picture + two glyphs. `lamp` is on state 0, whose column is EMPTY, so
        // it draws nothing at all -- the shipped HUD default.
        let (pictures, glyphs) = frame.counts();
        assert_eq!((pictures, glyphs), (2, 2));
        assert_eq!(frame.quads[0].dst, [0, 0, 640, 480]);
        assert_eq!(frame.quads[1].dst, [0, 0, 40, 20]);
        assert_eq!(frame.quads[2].dst, [200, 200, 204, 206]);
        assert_eq!(frame.quads[3].dst, [204, 200, 208, 206]);
        assert_eq!(frame.quads[2].color, [0.0, 1.0, 0.0, 1.0], "65280 is green");
        assert_eq!(frame.quads[2].blend, UiBlend::Glyph);
        // Two pictures and one atlas.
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
        // A 40x20 picture at (0,0), clipped to a box that cuts ten pixels off the left.
        let clipped = clip_blit([0, 0, 40, 20], [0, 0, 40, 20], [10, 5, 30, 20]);
        assert_eq!(clipped, Some(([10, 5, 30, 20], [10, 5, 30, 20])));
        // Fully outside: nothing at all.
        assert_eq!(
            clip_blit([0, 0, 10, 10], [0, 0, 10, 10], [50, 50, 60, 60]),
            None
        );
        // A rectangle that only touches the clip's edge is empty, since both are half-open.
        assert_eq!(
            clip_blit([0, 0, 10, 10], [0, 0, 10, 10], [10, 0, 20, 10]),
            None
        );
    }

    #[test]
    fn a_picture_wider_than_its_region_is_clipped_and_never_squeezed() {
        // `GameScreen/metal` in miniature: the polygon's box is narrower than the art.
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
        // The box is 50 wide, the picture 60: clipped to 50, and the source clipped with it.
        assert_eq!(frame.quads[0].dst, [0, 0, 50, 20]);
        assert_eq!(frame.quads[0].src, [0, 0, 50, 20]);
    }

    #[test]
    fn a_paragraph_stops_at_the_bottom_of_its_box() {
        let resources = resources();
        let mut builder = UiBuilder::new(&resources);
        let font = block_font();
        // Three lines of one glyph in a box only two lines tall.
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

    /// ⭐ **L8 (переделка 2026-08-19), находка владельца 3:** «буквы летят справа налево, а слева
    /// остаётся пробел».
    ///
    /// Замер один и он же приговор: X КАЖДОЙ буквы обязан совпадать с тем, где эта буква стоит в
    /// набранной до конца строке. Порт до правки резал строку ДО раскладки, и при `align=wide`
    /// растяжка между словами пересчитывалась на каждый знак — слова ползли влево.
    /// `[ДИЗ]` `sub_4BE3E0`: набор — диапазон по раскладке ВСЕГО текста.
    #[test]
    fn a_console_text_box_types_left_to_right_without_moving_a_single_letter() {
        use crate::logic::interface::{Body, ConsoleReveal};

        // `wide|top` и `console` — ровно как у `content` в `DialogScreen.txt`; рамка заметно шире
        // строки, иначе растягивать было бы нечего.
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

        // Восемь знаков: `ab cd ef` -- шесть букв и два пробела; пробелы шрифт `block_font` рисует
        // тоже (у него все 256 глифов -- квадратики), так что в кадр попадают все восемь.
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
        // Первая буква стоит у ЛЕВОГО края рамки с самого первого знака -- «слева пробел» не
        // остаётся.
        assert_eq!(glyph_xs(Some(1)), vec![0]);
        // Обычный (не консольный) текстбокс рисует всё и ведёт себя так же -- последней строке
        // растяжка снята (`[ДИЗ]` 0x4BEF30), поэтому позиции те же.
        assert_eq!(glyph_xs(None), full);
    }

    /// Курсор `"_"` встаёт ровно за последним набранным знаком, а не в конце строки, и гаснет,
    /// когда стратегия говорит «не виден».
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
        // Глиф шрифта теста шириной 4: два знака набрано -> курсор на X = 8.
        assert_eq!(draw(2, true), vec![0, 4, 8]);
        assert_eq!(draw(2, false), vec![0, 4], "погасший курсор не рисуется");
        // Набрано всё -> курсор за последней буквой, на той же строке.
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
        // The interface's most frequent colour is genuinely pink-magenta, see the module doc of
        // `crate::logic::interface`.
        let pink = text_color(16_666_600);
        assert!(pink[0] > 0.9 && pink[1] < 0.4 && pink[2] > 0.8, "{pink:?}");
    }
}
