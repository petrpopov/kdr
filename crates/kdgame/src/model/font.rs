//! Растровые шрифты `.mlf` — формат, которым рисуется каждый экран интерфейса оригинала.
//!
//! Разведка: `0x4B9E40` (читатель), `0x4B9580` (перо), `0x4B9B00` (поправка ниже). Поставляется
//! десять файлов шрифтов, девять `.mlf`, модуль читает все девять.
//!
//! ```text
//! 0x00  u32       offset of the block, 24 on every shipped file
//! 0x04  char[15]  "MiST land Font\0"
//! 0x13  u16       version, 1
//! --- at `offset`, one 7184-byte block (the original reads it in a single call) ---
//! +0       u32                   block size, 7184 -- also the atlas's offset FROM THE BLOCK
//! +4       u32                   line height
//! +8       [256] { i32 x,y,w,h } glyph rectangle in the atlas
//! +4104    [256] { i32 a,b,c }   glyph metrics, see [`Glyph::advance`]
//! +7176    u32                   atlas width
//! +7180    u32                   atlas height
//! --- at `offset + block size` = 7208, to end of file ---
//!          u8[width * height]    the atlas, ONE BYTE PER PIXEL, no header, no palette
//! ```
//!
//! Длина хвоста не хранится (читается до конца); что она `width * height` — ЗАМЕР по всем девяти
//! файлам (корпусный тест). (1) Байт — и цвет, и альфа: `sub_4B9B00` разворачивает байт как `*dst++
//! = 16843009 * b` (`0x01010101`: во все четыре канала): глиф белый, модулированный интенсивностью,
//! красит тот, кто рисует. (2) Атлас НЕ вверх ногами, хотя цикл `sub_4B9B00` заполняет назначение с
//! последней строки: прямоугольники глифов адресуют строки файла напрямую (по ДАННЫМ: `A` из
//! `biggest.mlf`, `34,164,28,40`, рисуется заглавной, перевёрнутая — шум; первая версия разведки
//! `0x4B9E40` утверждала обратное, опровергнута в `0x4B9B00`).
//!
//! Перо `sub_4B9580` рисует глиф и сообщает начало следующего:
//!
//! ```text
//! blit source = the glyph's whole rectangle
//! blit at     = (pen_x + a, y)
//! next pen_x  = pen_x + a + b + c
//! ```
//!
//! Метрики — (левый отступ, ширина чернил, правый отступ), сумма — продвижение; у 2258 из 2304
//! глифов сумма равна ширине прямоугольника, 46 различающихся — авторский интервал (дизассемблер
//! складывает все три). Перенос строки — на высоту строки файла (`sub_4B9F50`: `y += *(this + 3)`).
//! Не делается: перенос слов и интервал между словами: `sub_4B9F50` рисует абзац УЖЕ разложенный
//! (строки по 28 байт, слова по 12) и вставляет `0x20`; раскладывает виджет `sub_48DB70` (не
//! прочитан); модуль раскладывает одну строку (хватает единственному потребителю).

use mll_core::text::encode_cp1251;

/// Глифов в таблице `.mlf` — движок индексирует её байтом CP1251, поэтому всегда 256.
pub const GLYPHS: usize = 256;

/// Столько байт `sub_4B9E40` читает на блок, одним вызовом.
pub const BLOCK_LEN: usize = 0x1C10;

/// Магия, следующая за ведущим смещением.
pub const MAGIC: &[u8] = b"MiST land Font\0";

/// Один глиф: где он лежит в атласе и на сколько двигается перо над ним.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Glyph {
    /// Прямоугольник в атласе из таблицы `+8`. В пикселях атласа, начало слева сверху.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Первое целое из `+4104` — глиф блитится в `pen + left`.
    pub left: i32,
    /// Второе.
    pub ink: i32,
    /// Третье.
    pub right: i32,
}

impl Glyph {
    /// На сколько двигается перо: `left + ink + right`, сумма, которую `sub_4B9580` возвращает через выходной параметр (`v36 + *(this + 12*ch + 4120) + *(this + 12*ch + 4116)`).
    #[must_use]
    pub fn advance(self) -> i32 {
        self.left + self.ink + self.right
    }
}

/// Один загруженный `.mlf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Font {
    /// `+4` блока, и столько `sub_4B9F50` добавляет к `y` на строку.
    pub line_height: u32,
    pub glyphs: Vec<Glyph>,
    pub atlas_width: u32,
    pub atlas_height: u32,
    /// `atlas_width * atlas_height` байт, по строкам СВЕРХУ — см. док модуля.
    pub atlas: Vec<u8>,
    /// Увеличенный атлас для холстов с множителем ([`Font::hd_atlas`]); пуст, пока его не попросили или не положили.
    pub hd: super::font_hd::HdAtlasSlot,
}

/// Почему `.mlf` не загрузился.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontError {
    pub file: String,
    pub reason: String,
}

impl std::fmt::Display for FontError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.file, self.reason)
    }
}

impl std::error::Error for FontError {}

/// Один размещённый глиф: откуда читать из атласа и куда класть на экран.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlacedGlyph {
    pub glyph: Glyph,
    /// Экранная позиция собственного прямоугольника глифа — `pen + left`, по `sub_4B9580`.
    pub screen_x: i32,
    pub screen_y: i32,
}

impl Font {
    /// ≙ `sub_4B9E40` (`0x4B9E40`): читает весь `.mlf`.
    ///
    /// # Errors
    /// Короткий файл, неверная магия, блок, не говорящий `7184`, или атлас, чей заявленный размер не совпадает с оставшимися в файле байтами.
    pub fn parse(file: &str, bytes: &[u8]) -> Result<Font, FontError> {
        let fail = |reason: String| FontError {
            file: file.to_owned(),
            reason,
        };
        let u32_at = |offset: usize| -> Option<u32> {
            bytes
                .get(offset..offset + 4)
                .map(|slice| u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
        };
        let i32_at = |offset: usize| -> Option<i32> { u32_at(offset).map(|value| value as i32) };

        let block =
            u32_at(0).ok_or_else(|| fail("shorter than its own header".to_owned()))? as usize;
        if bytes.get(4..4 + MAGIC.len()) != Some(MAGIC) {
            return Err(fail(
                "not a MiST land Font (the magic after the leading offset does not match)"
                    .to_owned(),
            ));
        }
        let block_len = u32_at(block)
            .ok_or_else(|| fail("no block where the header points".to_owned()))?
            as usize;
        if block_len != BLOCK_LEN {
            return Err(fail(format!(
                "block says {block_len} bytes, every shipped font says {BLOCK_LEN}"
            )));
        }
        if bytes.len() < block + block_len {
            return Err(fail("the block runs past the end of the file".to_owned()));
        }

        let line_height = u32_at(block + 4).expect("inside the checked block");
        let rects = block + 8;
        let metrics = rects + GLYPHS * 16;
        let mut glyphs = Vec::with_capacity(GLYPHS);
        for index in 0..GLYPHS {
            let rect = rects + index * 16;
            let metric = metrics + index * 12;
            glyphs.push(Glyph {
                x: i32_at(rect).expect("inside the block"),
                y: i32_at(rect + 4).expect("inside the block"),
                width: i32_at(rect + 8).expect("inside the block"),
                height: i32_at(rect + 12).expect("inside the block"),
                left: i32_at(metric).expect("inside the block"),
                ink: i32_at(metric + 4).expect("inside the block"),
                right: i32_at(metric + 8).expect("inside the block"),
            });
        }

        let atlas_width = u32_at(metrics + GLYPHS * 12).expect("inside the block");
        let atlas_height = u32_at(metrics + GLYPHS * 12 + 4).expect("inside the block");
        let atlas = &bytes[block + block_len..];
        let expected = atlas_width as usize * atlas_height as usize;
        if atlas.len() != expected {
            return Err(fail(format!(
                "atlas says {atlas_width}x{atlas_height} = {expected} bytes, the file has \
                 {} left after the block",
                atlas.len()
            )));
        }

        Ok(Font {
            line_height,
            glyphs,
            atlas_width,
            atlas_height,
            atlas: atlas.to_vec(),
            hd: Default::default(),
        })
    }

    /// HD-атлас с множителем `scale`: положенный готовым ([`Font::set_hd_atlas`]) или построенный увеличением оригинала ([`super::font_hd::HdFilter::DEFAULT`]) при первом запросе. Ячейка одна: первый запрос фиксирует множитель, поэтому рисовальщик обязан сверять `scale` атласа с множителем холста.
    #[must_use]
    pub fn hd_atlas(&self, scale: u32) -> &super::font_hd::HdAtlas {
        self.hd.get_or_build(|| {
            super::font_hd::upscale(self, scale, super::font_hd::HdFilter::DEFAULT)
        })
    }

    /// Кладёт готовый HD-атлас (из файла); `false`, если атлас уже построен или положен раньше.
    pub fn set_hd_atlas(&self, atlas: super::font_hd::HdAtlas) -> bool {
        self.hd.set(atlas)
    }

    /// Глиф, в который отображается символ. `None` для кодовой точки, которую CP1251 не вмещает: таблица движка — 256 записей, индексируемых БАЙТОМ, откатываться не на что.
    #[must_use]
    pub fn glyph(&self, c: char) -> Option<Glyph> {
        encode_cp1251(c).and_then(|byte| self.glyphs.get(byte as usize).copied())
    }

    /// Сколько занимает строка по ширине — полный ход пера, сумма продвижений `sub_4B9580`.
    #[must_use]
    pub fn measure(&self, text: &str) -> i32 {
        text.chars()
            .filter_map(|c| self.glyph(c))
            .map(Glyph::advance)
            .sum()
    }

    /// Раскладывает одну строку в `(x, y)`, отбрасывая символы, для которых у CP1251 нет байта, и глифы, которым нечего рисовать. Перо над отброшенным-как-пустым глифом продвигается ровно как у оригинала: `sub_4B9580` пишет выходной параметр в каждом вызове, был блит или нет.
    pub fn layout_line(&self, text: &str, x: i32, y: i32) -> Vec<PlacedGlyph> {
        let mut pen = x;
        let mut placed = Vec::new();
        for c in text.chars() {
            let Some(glyph) = self.glyph(c) else {
                continue;
            };
            if glyph.width > 0 && glyph.height > 0 {
                placed.push(PlacedGlyph {
                    glyph,
                    screen_x: pen + glyph.left,
                    screen_y: y,
                });
            }
            pen += glyph.advance();
        }
        placed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Минимальный корректный файл, собранный так, как читатель ожидает его найти.
    fn synthetic() -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&24u32.to_le_bytes());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&1u16.to_le_bytes());
        assert_eq!(bytes.len(), 21);
        bytes.resize(24, 0);
        bytes.extend_from_slice(&(BLOCK_LEN as u32).to_le_bytes());
        bytes.extend_from_slice(&7u32.to_le_bytes()); // line height
        for index in 0..GLYPHS {
            let x = (index as i32 % 16) * 4;
            let y = (index as i32 / 16) * 7;
            for value in [x, y, 3, 7] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        for _ in 0..GLYPHS {
            for value in [1i32, 2, 1] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&64u32.to_le_bytes());
        bytes.extend_from_slice(&112u32.to_le_bytes());
        assert_eq!(bytes.len(), 24 + BLOCK_LEN);
        bytes.resize(24 + BLOCK_LEN + 64 * 112, 0xAB);
        bytes
    }

    /// ≙ sub_4b9e40.
    #[test]
    fn the_reader_walks_the_block_exactly_as_the_original_does() {
        let font = Font::parse("synthetic.mlf", &synthetic()).expect("parse");
        assert_eq!(font.line_height, 7);
        assert_eq!((font.atlas_width, font.atlas_height), (64, 112));
        assert_eq!(font.atlas.len(), 64 * 112);
        assert_eq!(font.glyphs.len(), GLYPHS);
        assert_eq!(
            font.glyphs[17],
            Glyph {
                x: 4,
                y: 7,
                width: 3,
                height: 7,
                left: 1,
                ink: 2,
                right: 1
            }
        );
    }

    #[test]
    fn the_pen_moves_by_the_sum_of_the_three_metrics_not_by_the_rectangle() {
        let font = Font::parse("synthetic.mlf", &synthetic()).expect("parse");
        // 1 + 2 + 1 = 4, при ширине прямоугольника 3. `sub_4B9580` складывает все три.
        assert_eq!(font.glyphs[65].advance(), 4);
        assert_eq!(font.measure("AAA"), 12);
        let placed = font.layout_line("AA", 100, 50);
        assert_eq!(placed.len(), 2);
        // Каждый глиф стоит в pen + left, а перо сдвигается на продвижение, а не на ширину.
        assert_eq!((placed[0].screen_x, placed[0].screen_y), (101, 50));
        assert_eq!((placed[1].screen_x, placed[1].screen_y), (105, 50));
    }

    #[test]
    fn a_cyrillic_character_indexes_the_table_by_its_cp1251_byte() {
        let font = Font::parse("synthetic.mlf", &synthetic()).expect("parse");
        // 'Д' — это 0xC4 в CP1251, и таблица адресуется этим байтом, а не U+0414.
        assert_eq!(font.glyph('Д'), Some(font.glyphs[0xC4]));
        // Кодовая точка, которую CP1251 не вмещает, глифа не имеет вовсе, и перо над ней не двигается.
        assert_eq!(font.glyph('中'), None);
        assert_eq!(font.measure("中"), 0);
    }

    #[test]
    fn a_file_that_is_not_a_font_is_refused_by_name() {
        let mut bytes = synthetic();
        bytes[6] = b'X';
        let error = Font::parse("broken.mlf", &bytes).expect_err("must refuse");
        assert_eq!(error.file, "broken.mlf");
        assert!(error.reason.contains("MiST land Font"), "{error}");

        let mut short = synthetic();
        short.truncate(24 + BLOCK_LEN + 10);
        let error = Font::parse("short.mlf", &short).expect_err("must refuse");
        assert!(error.reason.contains("atlas says"), "{error}");
    }
}
