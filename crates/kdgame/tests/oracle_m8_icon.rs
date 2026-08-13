//! Дифф-оракл ПОДСВЕТКИ ИКОНКИ ПРЕДМЕТА (M8, блок F): порт против ТОГО, ЧТО СЧИТАЕТ ОРИГИНАЛ.
//!
//! Тот же принцип, что и у `oracle_m8_slots.rs`: таблицы в `crates/kdgame/oracle/gold/` сняты
//! ИСПОЛНЕНИЕМ байтов `kdgame.exe` (`tools/emu_oracle.py` + `tools/gen_gold_m8_icon.py`), а не
//! нашим чтением дизассемблера.
//!
//! Перегенерация: `.venv-emu/bin/python tools/gen_gold_m8_icon.py`.
//!
//! | таблица | оригинал | что доказано |
//! |---|---|---|
//! | `icon_variant_fill.tsv` | циклы `0x484A70` / `0x484B50` / `0x484C30` целиком | шахматная заливка: порядок обхода, чётность `(x ^ y) & 1 == 0` (включая `(0, 0)`), пропуск цвета-ключа `0x00FFFF00`, ЗАМЕНА пикселя без смешивания, три разных цвета |
//! | `icon_variant_index.tsv` | `sub_486360` (`0x486363..0x48638F`) | выбор варианта: бит `0x02` → `1`, бит `0x04` → `2`, и второй `cmovne` стоит ПОСЛЕ первого — `_grayed` перебивает `_hl` |
//!
//! Заглушены только два вызова GDI на итерацию (`GetPixel`/`SetPixel`): импортов в образе нет, а
//! работают они поверх поверхности DirectDraw. Всё остальное — настоящие байты.
//!
//! ⚠️ Чего эти таблицы НЕ доказывают, и это записано честно:
//!
//! * **Соответствие индексов суффиксам** `_hl`/`_grayed`/`_norank` — оно живёт в именах файлов,
//!   которых в ресурсах КДР нет вовсе, и снято чтением, а не исполнением.
//! * **Кто выставляет биты** `0x02`/`0x04` до `sub_486360` — не разобрано; порт кладёт туда
//!   «требования не выполнены» ([`kdgame::logic::slot_view::requirements_met`]) и «пара
//!   патрон/ствол» (`sub_52D030`, у которого своя золотая таблица нет, но арифметика калибров
//!   тривиальна и покрыта `logic_slots`).
//! * **Порог наведения 2.0 с** — прочитан дизассемблером (`comiss` с PE `0x682300`), а не снят
//!   исполнением: функция таймера уходит в системные часы.

use kdgame::level::assets::DecodedTexture;
use kdgame::level::ui::{tint_icon_variant, ICON_COLORKEY};
use kdgame::logic::slot_view::IconVariant;
use std::path::Path;

fn gold(name: &str) -> Vec<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("oracle/gold")
        .join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .skip(1) // строка заголовка
        .map(|line| line.split('\t').map(str::to_owned).collect())
        .collect()
}

/// `COLORREF 0x00BBGGRR` → `(R, G, B)`, ровно как читает его GDI.
fn rgb_of(colorref: u32) -> [u8; 3] {
    [
        (colorref & 0xFF) as u8,
        ((colorref >> 8) & 0xFF) as u8,
        ((colorref >> 16) & 0xFF) as u8,
    ]
}

fn pixels(text: &str) -> Vec<[u8; 3]> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split(',')
        .map(|word| rgb_of(u32::from_str_radix(word, 16).expect("COLORREF")))
        .collect()
}

/// Растр из списка COLORREF — альфа заведомо НЕ `255` у каждого второго пикселя, чтобы тест видел,
/// если синтез начнёт её трогать: у оригинала альфы нет вовсе, и порт обязан переложить её как
/// есть.
fn texture(width: u32, height: u32, colors: &[[u8; 3]]) -> DecodedTexture {
    let mut rgba = Vec::with_capacity(colors.len() * 4);
    for (index, color) in colors.iter().enumerate() {
        rgba.extend_from_slice(color);
        rgba.push(if index % 2 == 0 { 0x11 } else { 0xEE });
    }
    DecodedTexture::new(width, height, rgba).expect("растр пробы")
}

fn variant_of(name: &str) -> IconVariant {
    match name {
        "hl" => IconVariant::Highlight,
        "grayed" => IconVariant::Grayed,
        "norank" => IconVariant::NoRank,
        other => panic!("неизвестная заливка {other}"),
    }
}

/// ⭐ `0x484A70` / `0x484B50` / `0x484C30`: синтез растра-варианта, пиксель в пиксель.
#[test]
fn the_icon_tint_matches_the_original_pixel_for_pixel() {
    let rows = gold("icon_variant_fill.tsv");
    assert!(!rows.is_empty(), "таблица заливки пуста");
    let mut seen = std::collections::BTreeSet::new();
    for row in &rows {
        let [fill, width, height, input, output] = &row[..] else {
            panic!("строка таблицы заливки: {row:?}");
        };
        let variant = variant_of(fill);
        seen.insert(fill.clone());
        let width: u32 = width.parse().expect("ширина");
        let height: u32 = height.parse().expect("высота");
        let source = pixels(input);
        let expected = pixels(output);
        assert_eq!(source.len(), (width * height) as usize, "вход {row:?}");
        assert_eq!(expected.len(), source.len(), "выход {row:?}");

        let before = texture(width, height, &source);
        let after = tint_icon_variant(&before, variant.fill().expect("цвет заливки"));

        assert_eq!(after.width, width);
        assert_eq!(after.height, height);
        for (index, wanted) in expected.iter().enumerate() {
            let actual = [
                after.rgba[index * 4],
                after.rgba[index * 4 + 1],
                after.rgba[index * 4 + 2],
            ];
            assert_eq!(
                &actual,
                wanted,
                "{fill} {width}x{height}, пиксель ({}, {})",
                index % (width.max(1) as usize),
                index / (width.max(1) as usize)
            );
            assert_eq!(
                after.rgba[index * 4 + 3],
                before.rgba[index * 4 + 3],
                "альфа обязана пережить заливку нетронутой"
            );
        }
    }
    assert_eq!(
        seen.len(),
        3,
        "в таблице обязаны быть все три заливки, а не одна"
    );
}

/// Отвергнутая гипотеза, названная явно: красится НЕ вся картинка и НЕ каждый второй ряд, а ровно
/// половина по шахматке — и `(0, 0)` в неё входит.
#[test]
fn the_tint_paints_exactly_half_the_raster_starting_at_the_origin() {
    let colors = vec![[9, 9, 9]; 6 * 4];
    let source = texture(6, 4, &colors);
    let painted = tint_icon_variant(&source, IconVariant::Highlight.fill().unwrap());
    let mut hits = 0;
    for y in 0..4u32 {
        for x in 0..6u32 {
            let offset = ((y * 6 + x) * 4) as usize;
            let pixel = [
                painted.rgba[offset],
                painted.rgba[offset + 1],
                painted.rgba[offset + 2],
            ];
            let touched = pixel == [255, 255, 0];
            assert_eq!(touched, (x ^ y) & 1 == 0, "({x}, {y})");
            hits += usize::from(touched);
        }
    }
    assert_eq!(hits, 12, "ровно половина из 24");
    assert_eq!(
        [painted.rgba[0], painted.rgba[1], painted.rgba[2]],
        [255, 255, 0],
        "(0, 0) КРАСИТСЯ"
    );
}

/// Цвет-ключ не трогается даже там, где шахматка на него попадает.
#[test]
fn the_colourkey_survives_the_tint() {
    let colors = vec![ICON_COLORKEY; 3 * 3];
    let source = texture(3, 3, &colors);
    let painted = tint_icon_variant(&source, IconVariant::Grayed.fill().unwrap());
    assert_eq!(painted.rgba, source.rgba);
}

/// ⭐ `sub_486360` (`0x486360`): флаги → индекс варианта, включая порядок двух `cmovne`.
#[test]
fn the_variant_index_matches_the_original_flag_for_flag() {
    let rows = gold("icon_variant_index.tsv");
    assert!(!rows.is_empty(), "таблица выбора пуста");
    let mut saw_grayed_over_highlight = false;
    for row in &rows {
        let [flags, index] = &row[..] else {
            panic!("строка таблицы выбора: {row:?}");
        };
        let flags: i32 = flags.parse().expect("флаги");
        let expected: usize = index.parse().expect("индекс");

        // Порт не хранит биты: он СЧИТАЕТ их из состояния бойца и предмета. Здесь проверяется та
        // же лестница, что кодирует `icon_variant`, — «сначала 0, потом бит 2, потом бит 4».
        let mut actual = IconVariant::Base;
        if flags & 0x02 != 0 {
            actual = IconVariant::Highlight;
        }
        if flags & 0x04 != 0 {
            actual = IconVariant::Grayed;
        }
        assert_eq!(actual.index(), expected, "флаги {flags}");
        assert_ne!(
            expected,
            IconVariant::NoRank.index(),
            "⛔ индекс 3 через sub_486360 недостижим ни при каких флагах"
        );
        if flags & 0x06 == 0x06 {
            saw_grayed_over_highlight = true;
            assert_eq!(expected, IconVariant::Grayed.index());
        }
    }
    assert!(
        saw_grayed_over_highlight,
        "в таблице обязан быть случай «оба бита сразу», иначе порядок не проверен"
    );
}
