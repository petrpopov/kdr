//! Перенос слов и раскладка абзаца — та половина текстового конвейера оригинала, которую [`super::font`] намеренно не взял.
//! `sub_4B9F50` рисует абзац, УЖЕ разложенный: строки по 28 байт со словами по 12. Раскладывает здесь этот модуль. Цепочка оригинала: `sub_48DC20` (тик `text`-виджета) → при сброшенном байте «раскладка устарела» `elText+384` `sub_48DA20` собирает аргументы → `sub_4C0C50` раскладывает абзац → `sub_4C0980` переносит одну строку → `sub_4C0BA0` отрезает одно слово.
//! Всё работает на БАЙТАХ CP1251, а не на `char`: так делает оригинал (таблица глифов — 256 записей по байту, `'\t'`/`'\n'`/`' '` сравниваются как байты, откат считает байты).
//! Три места, которые выглядят опечатками порта и ими не являются. (1) Накопитель стартует ОТРИЦАТЕЛЬНЫМ и сравнивается БЕЗЗНАКОВО: `sub_4C0980` ставит `acc = -space_width` и проверяет `acc > width` через `ja` (`0x4C0A61`); пока первое слово не добавлено, `acc` — огромное беззнаковое, поэтому единственное слово шире рамки всё же ложится на строку (запасной путь `words.is_empty()`), а не зацикливается.
//! (2) Откат уходит на байт дальше нужного, и вызывающий его возвращает: при переполнении оригинал делает `j += -1 - word.len()` (`0x4C0AC0..0x4C0ACB`), так что `j` может стать `-1`; ветка `words.is_empty()` прибавляет `word.len()` обратно, а собственный `i += 1` у [`layout_paragraph`] (обычно съедающий разделитель `' '`/`'\n'`) гасит оставшийся `-1`. Воспроизведено знаковой арифметикой намеренно: зажать `j` нулём значило бы сдвинуть каждую следующую строку.
//! (3) Центрирование сдвигает БЕЗЗНАКОВО: `shr eax, 1` на `0x4C0D40` и `0x4C0E59`, не `sar`. Строка шире рамки даёт огромный положительный `x`, а не отрицательный.
//! Здесь нет рисования: `sub_4B9F50`/`sub_4B9580` обходят эту структуру и блитят — это дело рендерера (проход рисования виджетов).

use super::font::Font;

/// Горизонтальное выравнивание — перечисление `0..3`, в которое зажимает `sub_48DA20` и по которому переключается `sub_4C0C50`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HAlign {
    #[default]
    Left = 0,
    Right = 1,
    HCenter = 2,
    /// Выключка: остаток ширины распределяется между словами как [`Line::extra`].
    Wide = 3,
}

/// Вертикальное выравнивание — перечисление `0..2` той же пары.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VAlign {
    #[default]
    Top = 0,
    Bottom = 1,
    VCenter = 2,
}

impl HAlign {
    /// Оригинал зажимает сохранённое значение виджета в диапазон, а не отвергает его (`sub_48DA20`).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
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
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn from_index(value: i32) -> VAlign {
        match value.clamp(0, 2) {
            1 => VAlign::Bottom,
            2 => VAlign::VCenter,
            _ => VAlign::Top,
        }
    }
}

/// Одна разложенная строка — 28-байтовая запись оригинала: `vector<string> words` в `+0`, `extra` в `+12`, `x` в `+16`, `width` в `+20`, байт конца строки в `+24`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    /// Слова в байтах CP1251. `sub_4B9F50` сам ставит один `' '` между соседними словами, поэтому разделители не хранятся.
    pub words: Vec<Vec<u8>>,
    /// Лишние пиксели после каждого слова, кроме последнего, — ненулевые только у [`HAlign::Wide`].
    pub extra: i32,
    /// Где строка начинается внутри рамки.
    pub x: i32,
    /// Собственная ширина строки, ограниченная шириной рамки.
    pub width: i32,
    /// Строка кончилась на `'\n'`, а не потому что вышло место.
    pub ends_with_newline: bool,
}

impl Line {
    /// Слова строки, склеенные так, как рисует `sub_4B9F50`: один пробел между словами. Для тестов и журналов; рендерер обходит [`Self::words`], потому что [`Self::extra`] добавляется после каждого разделителя.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
    pub fn text(&self) -> String {
        let joined: Vec<u8> = self
            .words
            .iter()
            .flat_map(|word| word.iter().copied().chain(std::iter::once(b' ')))
            .collect();
        mll_core::text::decode_cp1251(joined.strip_suffix(b" ").unwrap_or(&joined))
    }
}

/// Разложенный абзац — `{ halign +4, valign +8, total_height +12, y_offset +16, vector<Line> +20, tab_size +32 }` оригинала.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paragraph {
    pub halign: HAlign,
    pub valign: VAlign,
    /// `lines.len() * font.line_height`, пишется даже при переполнении рамки.
    pub total_height: i32,
    /// На сколько вниз начинается первая строка; ноль, если абзац не помещается либо не выровнен по низу/центру.
    pub y_offset: i32,
    pub lines: Vec<Line>,
    /// Во сколько пробелов раскрывается `'\t'`. Поле абзаца оригинала (`+32`), читается токенизатором.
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

/// **Правило ТЕКСТБОКСА, которого нет у `text`-виджета: последняя строка не растягивается.**
///
/// `[ДИЗ]` `0x4BEF30`..`0x4BEF51` в `sub_4BEDE0` (раскладка+отрисовка `TextBox`):
///
/// ```text
/// 0x4BEF30  test cl, 0x10                       ; флаг `wide` (таблица 0x689280: wide = 16)
/// 0x4BEF33  je   0x4BEF53                       ; не `wide` -- нечего снимать
/// 0x4BEF3C  test eax, 0xFFFFFFE0                ; есть ли хоть одна строка (шаг записи 32)
/// 0x4BEF4B  mov  dword ptr [eax + ecx - 0x14], 0 ; последней строке extra := 0
/// ```
///
/// `0x20 - 0x14 = 0x0C` — [`Line::extra`] (`+12` в записи строки). В `sub_4C0C50` шага НЕТ
/// (выравнивание `wide` растягивает все строки, включая последнюю): отдельная функция для
/// текстбоксов, не внутри [`layout_paragraph`]. `[ДАН]` замер оригинала: в `DialogScreen` реплика
/// из четырёх слов при `align=wide|top` и рамке 289 px нарисована natural-шириной 245 px со
/// штатными пробелами `mila_s`, не растянута.
pub fn drop_last_line_justification(paragraph: &mut Paragraph) {
    if paragraph.halign != HAlign::Wide {
        return;
    }
    if let Some(last) = paragraph.lines.last_mut() {
        last.extra = 0;
    }
}

/// На сколько двигается перо за один байт CP1251 — первое выходное слово `sub_4B9D80`, сумма трёх метрик. У шрифта нет строки для байта быть не может (таблица всегда в 256 записей), но усечённый шрифт читается нулём, а не паникой.
#[must_use]
fn advance_of(font: &Font, byte: u8) -> i32 {
    font.glyphs
        .get(byte as usize)
        .map_or(0, |glyph| glyph.advance())
}

/// ≙ `sub_4B9DC0` (`0x4B9DC0`) над байтами: полный ход пера через слово.
#[must_use]
pub fn measure(font: &Font, bytes: &[u8]) -> i32 {
    bytes
        .iter()
        .map(|byte| advance_of(font, *byte))
        .fold(0i32, i32::wrapping_add)
}

/// ≙ `sub_4C0BA0` (`0x4C0BA0`): отрезает одно слово от начала `text`, возвращает число потреблённых байтов и дописывает байты слова в `word`.
///
/// * `'\t'` не сохраняется — раскрывается в `tab_size` пробелов, и скан продолжается.
/// * `'\n'` всегда кончает слово и НЕ потребляется.
/// * `' '` кончает слово, только когда уже встречен не-пробел (`0x4C0C0D`), так что ведущие пробелы попадают ВНУТРЬ слова. Так переживает серия из двух пробелов: `+1` вызывающего съедает первый, следующее слово начинается со второго.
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

/// ≙ `sub_4C0980` (`0x4C0980`): жадно заполняет ОДНУ строку с начала `text`, возвращает строку и сколько байтов `text` она использовала.
///
/// Вызывающий двигается на `used + 1`: `+1` съедает `' '` или `'\n'`, остановивший строку.
#[must_use]
pub fn wrap_line(font: &Font, text: &[u8], width: u32, tab_size: u32) -> (Line, usize) {
    let length = text.len() as i64;
    let space_width = advance_of(font, b' ');
    // `mov [ebp-0x10], eax` после `neg eax` — с этого места намеренно беззнаковое.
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
                    // Откат, уходящий на байт дальше нужного, — см. док модуля.
                    cursor += -1 - word.len() as i64;
                    accumulated = accumulated.wrapping_sub(step);
                    break;
                }
                line.words.push(word.clone());
            }
            // За концом это читает NUL сишной строки, который не '\n'.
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
        // Одно слово шире всей рамки: всё равно ложится на строку, переполняя её.
        cursor += word.len() as i64;
        line.words.push(word);
    }
    if accumulated < width && line.words.len() > 1 {
        line.extra = ((width - accumulated) / (line.words.len() as u32 - 1)) as i32;
    }
    line.width = accumulated.min(width) as i32;
    (line, cursor.min(length).max(0) as usize)
}

/// ≙ `sub_4C0C50` (`0x4C0C50`): раскладывает `text` в рамку `width * height`.
///
/// `width`/`height` беззнаковые, потому что оригинал сравнивает их беззнаково (`ja` на `0x4C0A61` и `0x4C0E44`), а `line.x`/`y_offset` сдвигаются `shr`, а не `sar`.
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

    /// Шрифт, метрики которого — детерминированная функция байта, чтобы тест мог предсказать перо без поставки `.mlf`. То же правило генерируется на стороне эмулятора `tools/gen_gold_m8_text.py`; что они согласны, доказывает `tests/oracle_m8_text.rs`.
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

        // '\n' останавливает слово и остаётся вызывающему.
        word.clear();
        assert_eq!(next_word(&bytes("ab\ncd"), 0, &mut word), 2);
        assert_eq!(word, bytes("ab"));

        // Табуляция заменяется `tab_size` пробелами и слово не кончает.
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
        // Откат довёл `cursor` до -1, запасной путь вернул длину слова обратно.
        assert_eq!(used, 2);
        // ...а собственный +1 вызывающего даёт в сумме ровно слово.
        assert_eq!(used + 1, text.len());
        assert_eq!(line.width, 1);
        assert_eq!(line.extra, 0);
    }

    #[test]
    fn justification_spreads_the_slack_between_the_gaps() {
        let font = synthetic_font();
        let text = bytes("a b c");
        // Достаточно широко для всех трёх слов — вся строка одной строкой.
        let (line, used) = wrap_line(&font, &text, 1000, 0);
        assert_eq!(line.words.len(), 3);
        assert_eq!(used, text.len());
        let advance = |s: &str| measure(&font, &bytes(s));
        let accumulated = advance("a") + advance("b") + advance("c") + 2 * advance(" ");
        assert_eq!(line.width, accumulated);
        assert_eq!(line.extra, (1000 - accumulated) / 2);
    }

    /// Правило текстбокса (`[ДИЗ]` `0x4BEF30`): растягивается всё, кроме ПОСЛЕДНЕЙ строки. Одна строка — она же последняя, растягивать нечего; именно так оригинал показывает реплику в `DialogScreen`.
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

        // Не `wide` — функция ничего не касается.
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
        // Wide держит x нулевым и при единственном слове нечего раздавать.
        assert_eq!(one(HAlign::Wide, VAlign::Top).lines[0].x, 0);

        assert_eq!(one(HAlign::Left, VAlign::Bottom).y_offset, 100 - 13);
        assert_eq!(one(HAlign::Left, VAlign::VCenter).y_offset, (100 - 13) / 2);
        // Слишком высоко для рамки: смещение остаётся нулём при любом выравнивании.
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
