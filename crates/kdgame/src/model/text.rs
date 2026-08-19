//! Word wrapping and paragraph layout — the half of the original's text pipeline that
//! [`super::font`] deliberately left out.
//!
//! `sub_4B9F50` draws a paragraph that is ALREADY laid out: lines of 28 bytes holding words of 12.
//! Whoever builds that layout is this module. The chain in the original is
//! `sub_48DC20` (the `text` widget's tick) → when the "layout is stale" byte `elText+384` is clear,
//! `sub_48DA20` collects the arguments → `sub_4C0C50` lays the paragraph out → `sub_4C0980` wraps
//! one line at a time → `sub_4C0BA0` cuts one word.
//!
//! Everything here works on CP1251 BYTES, not `char`s, because the original does: the glyph table
//! is 256 entries indexed by byte, `'\t'`/`'\n'`/`' '` are compared as bytes, and the rollback
//! arithmetic counts bytes.
//!
//! # Three things that look like typos in the port and are not
//!
//! * **The accumulator starts NEGATIVE and is compared UNSIGNED.** `sub_4C0980` sets
//!   `acc = -space_width` and then tests `acc > width` with `ja` (`0x4C0A61`). Until the first word
//!   is added, `acc` is a huge unsigned number — which is why a single word wider than the box
//!   still lands on the line (the `words.is_empty()` fallback) instead of looping forever.
//! * **The rollback goes one byte too far and the caller pays it back.** On overflow the original
//!   does `j += -1 - word.len()` (`0x4C0AC0..0x4C0ACB`), so `j` can even go to `-1`; the
//!   `words.is_empty()` branch then adds `word.len()` back, and [`layout_paragraph`]'s own `i += 1`
//!   (which normally eats the `' '` or `'\n'` delimiter) cancels the remaining `-1`. Reproduced
//!   with signed arithmetic on purpose — clamping `j` at zero would shift every following line.
//! * **Centring shifts UNSIGNED.** `shr eax, 1` at `0x4C0D40` and `0x4C0E59`, not `sar`. A line
//!   wider than its box gives a huge positive `x`, not a negative one.
//!
//! # What is NOT here
//!
//! Drawing. `sub_4B9F50`/`sub_4B9580` walk this structure and blit; that is the renderer's job and
//! lands with the widget draw pass.

use super::font::Font;

/// Horizontal alignment, the `0..3` enum `sub_48DA20` clamps to and `sub_4C0C50` switches on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HAlign {
    #[default]
    Left = 0,
    Right = 1,
    HCenter = 2,
    /// Justified: the leftover width is spread between the words as [`Line::extra`].
    Wide = 3,
}

/// Vertical alignment, the `0..2` enum of the same pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VAlign {
    #[default]
    Top = 0,
    Bottom = 1,
    VCenter = 2,
}

impl HAlign {
    /// The original clamps the widget's stored value into range rather than rejecting it
    /// (`sub_48DA20`).
    #[must_use]
    pub fn from_index(value: i32) -> HAlign {
        match value.clamp(0, 3) {
            1 => HAlign::Right,
            2 => HAlign::HCenter,
            3 => HAlign::Wide,
            _ => HAlign::Left,
        }
    }
}

impl VAlign {
    #[must_use]
    pub fn from_index(value: i32) -> VAlign {
        match value.clamp(0, 2) {
            1 => VAlign::Bottom,
            2 => VAlign::VCenter,
            _ => VAlign::Top,
        }
    }
}

/// One laid-out line — the original's 28-byte record: `vector<string> words` at `+0`, `extra` at
/// `+12`, `x` at `+16`, `width` at `+20`, the end-of-line byte at `+24`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    /// The words, in CP1251 bytes. `sub_4B9F50` puts one `' '` between consecutive words itself,
    /// so the separators are not stored.
    pub words: Vec<Vec<u8>>,
    /// Extra pixels inserted after every word but the last — only ever non-zero for
    /// [`HAlign::Wide`].
    pub extra: i32,
    /// Where the line starts inside the box.
    pub x: i32,
    /// The line's own width, capped at the box width.
    pub width: i32,
    /// The line ended at a `'\n'` rather than by running out of room.
    pub ends_with_newline: bool,
}

impl Line {
    /// The line's words joined the way `sub_4B9F50` draws them — one space between words. For
    /// tests and logs; the renderer walks [`Self::words`] instead, because [`Self::extra`] is added
    /// after each separator.
    #[must_use]
    pub fn text(&self) -> String {
        let joined: Vec<u8> = self
            .words
            .iter()
            .flat_map(|word| word.iter().copied().chain(std::iter::once(b' ')))
            .collect();
        mll_core::text::decode_cp1251(joined.strip_suffix(b" ").unwrap_or(&joined))
    }
}

/// A laid-out paragraph — the original's `{ halign +4, valign +8, total_height +12, y_offset +16,
/// vector<Line> +20, tab_size +32 }`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paragraph {
    pub halign: HAlign,
    pub valign: VAlign,
    /// `lines.len() * font.line_height`, written even when it overflows the box.
    pub total_height: i32,
    /// How far down the first line starts; zero unless the paragraph fits and is bottom/centred.
    pub y_offset: i32,
    pub lines: Vec<Line>,
    /// How many spaces a `'\t'` expands to. A paragraph field in the original (`+32`), read by
    /// the tokenizer.
    pub tab_size: u32,
}

impl Default for Paragraph {
    fn default() -> Paragraph {
        Paragraph {
            halign: HAlign::Left,
            valign: VAlign::Top,
            total_height: 0,
            y_offset: 0,
            lines: Vec::new(),
            tab_size: 0,
        }
    }
}

/// ⭐ **Правило ТЕКСТБОКСА, которого нет у `text`-виджета: последняя строка не растягивается.**
///
/// `[ДИЗ]` `0x4BEF30`..`0x4BEF51` внутри `sub_4BEDE0` (раскладка+отрисовка `TextBox`), дословно:
///
/// ```text
/// 0x4BEF30  test cl, 0x10                       ; флаг `wide` (таблица 0x689280: wide = 16)
/// 0x4BEF33  je   0x4BEF53                       ; не `wide` -- нечего снимать
/// 0x4BEF3C  test eax, 0xFFFFFFE0                ; есть ли хоть одна строка (шаг записи 32)
/// 0x4BEF4B  mov  dword ptr [eax + ecx - 0x14], 0 ; последней строке extra := 0
/// ```
///
/// `0x20 - 0x14 = 0x0C` — это и есть [`Line::extra`] (`+12` в записи строки).
///
/// ⛔ **В `sub_4C0C50` такого шага НЕТ** — там выравнивание `wide` растягивает все строки, включая
/// последнюю. Поэтому правило живёт отдельной функцией и применяется ровно к текстбоксам, а не
/// внутри [`layout_paragraph`].
///
/// `[ДАН]` Подтверждено замером оригинала (`docs/bugs/img/2026-08-19-original-dialog-window.png`):
/// в `DialogScreen` реплика из четырёх слов при `align=wide|top` и ширине рамки 289 px нарисована
/// natural-шириной 245 px со штатными пробелами шрифта `mila_s`, а не растянута по рамке.
pub fn drop_last_line_justification(paragraph: &mut Paragraph) {
    if paragraph.halign != HAlign::Wide {
        return;
    }
    if let Some(last) = paragraph.lines.last_mut() {
        last.extra = 0;
    }
}

/// How far the pen moves over one CP1251 byte — `sub_4B9D80`'s first out-word, the sum of the
/// three metrics. A byte the font has no row for cannot happen (the table is always 256 long), but
/// a truncated font reads as zero rather than panicking.
#[must_use]
fn advance_of(font: &Font, byte: u8) -> i32 {
    font.glyphs
        .get(byte as usize)
        .map_or(0, |glyph| glyph.advance())
}

/// ≙ `sub_4B9DC0` (`0x4B9DC0`) over bytes: the pen's total travel across a word.
#[must_use]
pub fn measure(font: &Font, bytes: &[u8]) -> i32 {
    bytes
        .iter()
        .map(|byte| advance_of(font, *byte))
        .fold(0i32, i32::wrapping_add)
}

/// ≙ `sub_4C0BA0` (`0x4C0BA0`): cut one word off the front of `text`, returning how many bytes were
/// consumed and appending the word's bytes to `word`.
///
/// * `'\t'` is not stored — it expands into `tab_size` spaces and the scan continues.
/// * `'\n'` always ends the word, and is NOT consumed.
/// * `' '` ends the word only once a non-space has been seen (`0x4C0C0D`), so leading spaces land
///   INSIDE the word. That is how a run of two spaces survives: the caller's `+1` eats the first,
///   the next word starts with the second.
pub fn next_word(text: &[u8], tab_size: u32, word: &mut Vec<u8>) -> usize {
    let mut seen_non_space = false;
    let mut index = 0usize;
    while index < text.len() {
        let byte = text[index];
        if byte == b'\t' {
            for _ in 0..tab_size {
                word.push(b' ');
            }
            index += 1;
            continue;
        }
        if seen_non_space && byte == b' ' {
            return index;
        }
        if byte == b'\n' {
            return index;
        }
        word.push(byte);
        seen_non_space |= byte != b' ';
        index += 1;
    }
    index
}

/// ≙ `sub_4C0980` (`0x4C0980`): greedily fill ONE line from the front of `text`, returning the line
/// and how many bytes of `text` it used.
///
/// The caller advances by `used + 1`, the `+1` eating the `' '` or `'\n'` that stopped the line.
#[must_use]
pub fn wrap_line(font: &Font, text: &[u8], width: u32, tab_size: u32) -> (Line, usize) {
    let length = text.len() as i64;
    let space_width = advance_of(font, b' ');
    // `mov [ebp-0x10], eax` after `neg eax` -- deliberately unsigned from here on.
    let mut accumulated = (0i32.wrapping_sub(space_width)) as u32;
    let mut line = Line::default();
    let mut cursor: i64 = 0;
    let mut word: Vec<u8> = Vec::new();

    if length > 0 {
        loop {
            word.clear();
            let from = cursor as usize;
            cursor += next_word(&text[from..], tab_size, &mut word) as i64;
            if !word.is_empty() {
                let word_width = measure(font, &word);
                let step = space_width.wrapping_add(word_width) as u32;
                accumulated = accumulated.wrapping_add(step);
                if accumulated > width {
                    // The rollback that goes one byte too far -- see the module docs.
                    cursor += -1 - word.len() as i64;
                    accumulated = accumulated.wrapping_sub(step);
                    break;
                }
                line.words.push(word.clone());
            }
            // Past the end this reads the C string's NUL, which is not '\n'.
            if text.get(cursor as usize).copied() == Some(b'\n') {
                line.ends_with_newline = true;
                break;
            }
            cursor += 1;
            if cursor >= length {
                break;
            }
        }
    }

    if line.words.is_empty() {
        // One word wider than the whole box: it goes on the line anyway, overflowing.
        cursor += word.len() as i64;
        line.words.push(word);
    }
    if accumulated < width && line.words.len() > 1 {
        line.extra = ((width - accumulated) / (line.words.len() as u32 - 1)) as i32;
    }
    line.width = accumulated.min(width) as i32;
    (line, cursor.min(length).max(0) as usize)
}

/// ≙ `sub_4C0C50` (`0x4C0C50`): lay `text` out inside a `width * height` box.
///
/// `width`/`height` are unsigned because the original compares them unsigned (`ja` at `0x4C0A61`
/// and `0x4C0E44`), and `line.x`/`y_offset` are shifted with `shr`, not `sar`.
#[must_use]
pub fn layout_paragraph(
    font: &Font,
    text: &[u8],
    halign: HAlign,
    valign: VAlign,
    width: u32,
    height: u32,
    tab_size: u32,
) -> Paragraph {
    let mut paragraph = Paragraph {
        halign,
        valign,
        tab_size,
        ..Paragraph::default()
    };
    let length = text.len();
    let mut cursor = 0usize;
    while cursor < length {
        let (mut line, used) = wrap_line(font, &text[cursor..], width, tab_size);
        cursor += used;
        if !line.words.is_empty() {
            match halign {
                HAlign::Right => line.x = width as i32 - line.width,
                HAlign::HCenter => line.x = ((width.wrapping_sub(line.width as u32)) >> 1) as i32,
                HAlign::Left | HAlign::Wide => {}
            }
        }
        if halign != HAlign::Wide {
            line.extra = 0;
        }
        paragraph.lines.push(line);
        cursor += 1;
    }

    paragraph.y_offset = 0;
    paragraph.total_height = paragraph.lines.len() as i32 * font.line_height as i32;
    if (paragraph.total_height as u32) <= height {
        let slack = height.wrapping_sub(paragraph.total_height as u32);
        paragraph.y_offset = match valign {
            VAlign::Bottom => slack as i32,
            VAlign::VCenter => (slack >> 1) as i32,
            VAlign::Top => 0,
        };
    }
    paragraph
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::font::{Glyph, GLYPHS};

    /// A font whose metrics are a deterministic function of the byte, so a test can predict the
    /// pen without shipping a `.mlf`. The same rule is generated on the emulator side by
    /// `tools/gen_gold_m8_text.py`; `tests/oracle_m8_text.rs` is what proves the two agree.
    pub(crate) fn synthetic_font() -> Font {
        Font {
            line_height: 13,
            glyphs: (0..GLYPHS)
                .map(|index| {
                    let code = index as i32;
                    Glyph {
                        x: 0,
                        y: 0,
                        width: 0,
                        height: 0,
                        left: code % 3,
                        ink: 2 + code % 7,
                        right: code % 2,
                    }
                })
                .collect(),
            atlas_width: 0,
            atlas_height: 0,
            atlas: Vec::new(),
        }
    }

    fn bytes(text: &str) -> Vec<u8> {
        text.bytes().collect()
    }

    #[test]
    fn the_tokenizer_stops_at_a_space_only_after_a_non_space() {
        let mut word = Vec::new();
        assert_eq!(next_word(&bytes("  ab cd"), 0, &mut word), 4);
        assert_eq!(word, bytes("  ab"));

        // '\n' stops the word and is left for the caller to see.
        word.clear();
        assert_eq!(next_word(&bytes("ab\ncd"), 0, &mut word), 2);
        assert_eq!(word, bytes("ab"));

        // A tab is replaced by `tab_size` spaces and does not end the word.
        word.clear();
        assert_eq!(next_word(&bytes("a\tb"), 3, &mut word), 3);
        assert_eq!(word, bytes("a   b"));
    }

    #[test]
    fn a_word_wider_than_the_box_still_lands_on_the_line() {
        let font = synthetic_font();
        let text = bytes("abc");
        let (line, used) = wrap_line(&font, &text, 1, 0);
        assert_eq!(line.words, vec![bytes("abc")]);
        // The rollback took `cursor` to -1 and the fallback added the word length back.
        assert_eq!(used, 2);
        // ...and the caller's own +1 makes the total exactly the word.
        assert_eq!(used + 1, text.len());
        assert_eq!(line.width, 1);
        assert_eq!(line.extra, 0);
    }

    #[test]
    fn justification_spreads_the_slack_between_the_gaps() {
        let font = synthetic_font();
        let text = bytes("a b c");
        // Wide enough for all three words, so the whole string is one line.
        let (line, used) = wrap_line(&font, &text, 1000, 0);
        assert_eq!(line.words.len(), 3);
        assert_eq!(used, text.len());
        let advance = |s: &str| measure(&font, &bytes(s));
        let accumulated = advance("a") + advance("b") + advance("c") + 2 * advance(" ");
        assert_eq!(line.width, accumulated);
        assert_eq!(line.extra, (1000 - accumulated) / 2);
    }

    /// ⭐ Правило текстбокса (`[ДИЗ]` `0x4BEF30`): растягивается всё, кроме ПОСЛЕДНЕЙ строки.
    /// Одна строка — она же последняя, значит растягивать нечего вовсе; именно так оригинал
    /// показывает реплику в `DialogScreen`.
    #[test]
    fn a_text_box_never_justifies_its_last_line() {
        let font = synthetic_font();
        let one_line = bytes("a b c");
        let mut paragraph =
            layout_paragraph(&font, &one_line, HAlign::Wide, VAlign::Top, 1000, 100, 0);
        assert!(paragraph.lines[0].extra > 0, "раскладка растянула строку");
        drop_last_line_justification(&mut paragraph);
        assert_eq!(
            paragraph.lines[0].extra, 0,
            "единственная строка — последняя, растяжки быть не должно"
        );

        // Две строки: первой растяжка остаётся, последней — снимается.
        let two = bytes("aa bb\ncc dd");
        let mut paragraph = layout_paragraph(&font, &two, HAlign::Wide, VAlign::Top, 1000, 100, 0);
        assert_eq!(paragraph.lines.len(), 2);
        let first = paragraph.lines[0].extra;
        assert!(first > 0);
        drop_last_line_justification(&mut paragraph);
        assert_eq!(paragraph.lines[0].extra, first);
        assert_eq!(paragraph.lines[1].extra, 0);

        // Не `wide` — функция не касается ничего.
        let mut left = layout_paragraph(&font, &one_line, HAlign::Left, VAlign::Top, 1000, 100, 0);
        left.lines[0].extra = 7;
        drop_last_line_justification(&mut left);
        assert_eq!(left.lines[0].extra, 7);
    }

    #[test]
    fn the_end_of_line_flag_is_the_newline_and_not_the_wrap() {
        let font = synthetic_font();
        let text = bytes("aa\nbb");
        let (first, used) = wrap_line(&font, &text, 1000, 0);
        assert!(first.ends_with_newline);
        assert_eq!(first.words, vec![bytes("aa")]);
        let (second, _) = wrap_line(&font, &text[used + 1..], 1000, 0);
        assert!(!second.ends_with_newline);
        assert_eq!(second.words, vec![bytes("bb")]);
    }

    #[test]
    fn alignment_places_the_line_and_the_paragraph() {
        let font = synthetic_font();
        let text = bytes("aa");
        let width = 1000;
        let one = |halign, valign| layout_paragraph(&font, &text, halign, valign, width, 100, 0);

        let left = one(HAlign::Left, VAlign::Top);
        assert_eq!(left.lines.len(), 1);
        assert_eq!(left.lines[0].x, 0);
        assert_eq!(left.total_height, 13);
        assert_eq!(left.y_offset, 0);

        let line_width = left.lines[0].width;
        assert_eq!(
            one(HAlign::Right, VAlign::Top).lines[0].x,
            1000 - line_width
        );
        assert_eq!(
            one(HAlign::HCenter, VAlign::Top).lines[0].x,
            (1000 - line_width) / 2
        );
        // Wide keeps x at zero and, with a single word, no extra to give.
        assert_eq!(one(HAlign::Wide, VAlign::Top).lines[0].x, 0);

        assert_eq!(one(HAlign::Left, VAlign::Bottom).y_offset, 100 - 13);
        assert_eq!(one(HAlign::Left, VAlign::VCenter).y_offset, (100 - 13) / 2);
        // Too tall to fit: the offset stays zero whatever the alignment says.
        let tall = layout_paragraph(
            &font,
            &bytes("a\nb\nc"),
            HAlign::Left,
            VAlign::VCenter,
            1000,
            10,
            0,
        );
        assert_eq!(tall.lines.len(), 3);
        assert_eq!(tall.total_height, 39);
        assert_eq!(tall.y_offset, 0);
    }

    #[test]
    fn a_paragraph_wraps_where_the_box_ends_and_keeps_every_byte() {
        let font = synthetic_font();
        let text = bytes("one two three four");
        let paragraph = layout_paragraph(&font, &text, HAlign::Left, VAlign::Top, 60, 500, 0);
        assert!(
            paragraph.lines.len() > 1,
            "60 pixels must not hold one line"
        );
        let rejoined: Vec<String> = paragraph.lines.iter().map(Line::text).collect();
        assert_eq!(rejoined.join(" "), "one two three four");
    }

    #[test]
    fn the_line_text_helper_puts_one_space_between_words() {
        let font = synthetic_font();
        let (line, _) = wrap_line(&font, &bytes("a b"), 1000, 0);
        assert_eq!(line.text(), "a b");
    }
}
