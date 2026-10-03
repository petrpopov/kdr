//! `CreditsMenu` — прокрутка титров и смена 24 плиток фона.
//!
//! Разбор — `docs/audit/recon-b5-video-credits-tip.md`, спека — раунд 12, задача A.
//! Выход из титров по четырём клавишам живёт не здесь, а в [`crate::shell::scenes::MenuScene`]:
//! это ветка того же `sub_477230`, закрытая 2026-08-14.
//!
//! # Что такое `CreditsMenu` у оригинала
//!
//! Форма без единой кнопки: шипнутый `CreditsMenu.txt` объявляет РОВНО один виджет — текстбокс
//! `content` (`380,0,620,599`, шрифт `msg_b`, цвет `16777215`, `hcenter|vcenter`) — и не несёт
//! даже подложки `[ДАН]`. Всё, что игрок видит, кладёт код: фон — очередная плитка из
//! `Scripts/Interface/CreditsTiles.txt`, текст — `Scripts/Credits.txt`, ползущий вверх.
//!
//! # Конструктор — [ДИЗ] `sub_475270` (`0x475270`)
//!
//! ```text
//! 0x4752AC  mov [ebx], 0x687A14                 ; vtable CreditsMenu
//! 0x4752FE  addss xmm0, [0x68210C]              ; старт = часы + 1.0f   (a1[35], +0x8C)
//! 0x475306  mov [ebx+0x90], 0                   ; индекс плитки = 0     (a1[36])
//! 0x47531C  push [0x6F28B0] -> sub_4AAE60/4B7230 ; 'Scripts/Interface/CreditsTiles.txt'
//! 0x475333  push [0x6F28B4] -> sub_4AAE60/4B7230 ; 'Scripts/Credits.txt'
//! ```
//!
//! Дальше он собирает текст и ЕДИНСТВЕННОЕ неочевидное число экрана — шаг смены плиток:
//!
//! ```text
//! 0x475543  call [eax+0xAC]        ; textbox slot 43 = sub_4607F0 = `lea eax,[ecx+0x48]`
//! 0x475549  mov ecx, [ebx+0x58]    ; конец вектора плиток
//! 0x47554C  sub ecx, [ebx+0x54]    ; минус начало
//! 0x47554F  mov eax, [eax+0x24]    ; H -- высота разложенного текста (см. ниже)
//! 0x475552  sar ecx, 2             ; /4 -> ЧИСЛО ПЛИТОК
//! 0x475555  inc ecx                ; +1
//! 0x475558  div ecx                ; БЕЗЗНАКОВОЕ деление
//! 0x475575  movss [ebx+0x88], xmm0 ; a1[34] = (float)(H / (плиток + 1))
//! ```
//!
//! ⇒ **шаг = `H / (число плиток + 1)`, целочисленно и без остатка** `[ДИЗ]`. Остаток (`edx`)
//! никуда не идёт: следующий за делением `call [eax+8]` — `thiscall` без аргументов над старой
//! картинкой фона (`0x475581..0x475583`), Hex-Rays приписал ему остаток от себя.
//!
//! `H` = `*(textbox + 108)`, и его пишет раскладчик текстбокса `sub_4BEDE0`:
//! `0x4BEF68 imul ecx, [eax+4]` / `0x4BEF6C mov [ebx+0x24], ecx` — **число строк × высоту строки
//! шрифта** `[ДИЗ]`. То же самое, что [`crate::model::text::Paragraph::total_height`] у
//! `sub_4C0C50`, и это не совпадение: `sub_4BEB20` (перенос строки текстбокса) и `sub_4C0980`
//! (перенос строки текстового виджета) — один алгоритм, вплоть до отрицательного аккумулятора
//! `-advance(' ')`, беззнакового сравнения с шириной и отката `j += -1 - len(word)`
//! `[ВЫВ: структурное совпадение псевдокода, отдельным дизассемблером не сверялось]`.
//!
//! # Тик — [ДИЗ] `sub_477230` (`0x477230`, слот 37, vtable `0x687A14`)
//!
//! ```text
//! 0x4772A9  movss xmm0, [0x70D960]      ; часы кадра
//! 0x4772AF  subss xmm0, [edi+0x8C]      ; минус момент старта
//! 0x4772B9  mulss xmm0, [0x687E40]      ; × 20.0f   (значение прочитано из образа)
//! 0x4772C1  cvttss2si esi, xmm0         ; УСЕЧЕНИЕ К НУЛЮ, не округление
//! 0x4772CA  call [edx+0xE0]             ; textbox slot 56 <- (-v5)
//! 0x4772E7  mulss xmm0, [edi+0x88]      ; (индекс+1) × шаг
//! 0x4772EF  comiss xmm1, xmm0 / jbe     ; строго больше -- иначе плитка не меняется
//! 0x477304  call [edx+0x4C]             ; slot 19 <- tiles[индекс+1]
//! ```
//!
//! Обрезку сдвига делает сам текстбокс — `sub_487CE0` (`0x487CE0..0x487D44`) `[ДИЗ]`:
//! `scroll = -max(0, min(v5, H - высота коробки))`. Поэтому текст ДОЕЗЖАЕТ до конца и встаёт, а
//! `v5` продолжает расти и продолжает менять плитки.
//!
//! Конец роли — `sub_4878D0` (слот 57): `scroll == -max(0, H - высота коробки)`
//! `[ВЫВ по псевдокоду sub_4878D0, дизассемблером не сверялось]`. Дойдя до него, тик один раз
//! переставляет выравнивание в `5` (`0x47730E push 5 / call [eax+0xBC]` = слот 47 `[ДИЗ]`), ставит
//! текстом запасную запись `Credits.txt` (шипнутая — один пробел) и поднимает байт `+132`, после
//! чего не делает больше ничего `[ВЫВ по псевдокоду sub_477230]`.

use crate::logic::credits::{Credits, CreditsTiles};
use crate::logic::interface::{Body, Screen as InterfaceScreen};
use crate::model::font::Font;
use crate::model::text::{layout_paragraph, HAlign, Paragraph, VAlign};
use crate::shell::loading_screen::{draw_paragraph, load_font};
use crate::shell::Assets;
use skin_ui::raster::Canvas;
use std::collections::HashMap;

/// Скорость прокрутки — пикселей на единицу часов кадра.
///
/// `[ДИЗ]` `0x4772B9 mulss xmm0, dword ptr [0x687E40]`, и по адресу `0x687E40` в образе лежит
/// `00 00 A0 41` = `20.0f`. Числа `20.0` в псевдокоде верить было нельзя — Hex-Rays уже четырежды
/// врал этому проекту про float-константы, — поэтому оно прочитано из файла.
pub const SCROLL_SPEED: f32 = 20.0;

/// Имя единственного виджета `CreditsMenu.txt`, он же `sub_48A730(this, "content")` в конструкторе.
const CONTENT: &str = "content";

/// Состояние роли титров: где текст, какая плитка и когда всё кончится.
pub struct CreditsRoll {
    /// Пути плиток в порядке файла, повторы включительно (24 записи на 19 файлов).
    tiles: Vec<String>,
    /// Ленивый кэш растров по пути: оригинал держит все 24 объекта сразу, но у него они уже в
    /// видеопамяти, а здесь каждая плитка — полноэкранный `800×600` TGA.
    images: HashMap<String, Option<Canvas>>,
    /// ≙ `a1[36]`. Ноль ставит и конструктор (`0x475306`), и показ формы (`sub_477050`).
    tile: usize,
    /// Часы кадра минус `a1[35]`. Показ формы (`sub_477050`, слот 17) кладёт в `a1[35]` ТЕКУЩЕЕ
    /// время, так что на открытом экране роль всегда начинается с нуля.
    elapsed: f32,
    /// ≙ `v5` тика: `(int)(elapsed * 20.0)`, усечение к нулю.
    advance: i32,
    /// ≙ `a1[34]`.
    step: f32,
    /// ≙ `*(textbox + 108)`, оно же `+152`.
    total_height: i32,
    /// `(left, top)` коробки текстбокса и её размеры.
    box_left: i32,
    box_top: i32,
    box_width: i32,
    box_height: i32,
    font: Option<Font>,
    paragraph: Paragraph,
    color: u32,
    /// ≙ байт `a1+132`: роль доехала и текст подменён на запасную запись.
    finished: bool,
    /// Запасная запись `Credits.txt` (шипнутая — один пробел), которой тик подменяет роль в конце.
    spacer: String,
}

impl CreditsRoll {
    /// Собрать роль по разобранной таблице экрана.
    ///
    /// `None`, если у экрана нет текстбокса `content` — то есть если это не `CreditsMenu`.
    /// Отсутствующие данные (шрифт, файлы) роль не отменяют: оригинал в этом случае показал бы
    /// пустой экран, и порт показывает пустой экран, а не падает.
    #[must_use]
    pub fn open(assets: &Assets, screen: &InterfaceScreen) -> Option<CreditsRoll> {
        let widget = screen
            .widgets
            .iter()
            .find(|widget| widget.name == CONTENT)?;
        let Body::TextBox(textbox) = &widget.body else {
            return None;
        };
        let (left, top, _, _) = widget.region.bounds();
        // Ширина раскладки — коробка МИНУС полоса прокрутки (`sub_4883B0`: `v26 = v8 - v5`, где
        // `v5` — ширина виджета `textbox+140`). У `content` `textbox_scrollrequire` равен нулю,
        // полосы нет вовсе, и вычитать нечего.
        let scroll_width = textbox.scroll.as_ref().map_or(0, |scroll| scroll.width);
        let box_width = widget.region.width() - scroll_width;
        let box_height = widget.region.height();

        let font = load_font(assets, &textbox.style.font);
        let tiles = CreditsTiles::load(assets)
            .map(|tiles| tiles.paths().to_vec())
            .unwrap_or_default();
        let credits = Credits::load(assets).unwrap_or_default();

        let mut roll = CreditsRoll {
            tiles,
            images: HashMap::new(),
            tile: 0,
            elapsed: 0.0,
            advance: 0,
            step: 0.0,
            total_height: 0,
            box_left: left,
            box_top: top,
            box_width: box_width.max(0),
            box_height: box_height.max(0),
            font,
            paragraph: Paragraph::default(),
            color: textbox.style.color,
            finished: false,
            spacer: credits.spacer().to_owned(),
        };
        roll.lay_out(
            credits.text(),
            textbox.style.align.horizontal(),
            textbox.style.align.vertical(),
        );
        Some(roll)
    }

    /// Разложить роль и посчитать шаг — вторая половина конструктора.
    fn lay_out(&mut self, roll: &str, halign: HAlign, valign: VAlign) {
        let Some(font) = self.font.as_ref() else {
            return;
        };
        // Конструктор ПОДБИВАЕТ роль пустыми строками с обеих сторон: `0x258 / lineHeight + 1`
        // штук, где `0x258` = 600 — высота холста меню `[ДИЗ sub_475270, `v15 = 0x258 / v14 + 1`,
        // `v14` = высота строки шрифта из слота 44]. Без них титры начинались бы уже написанными
        // поперёк экрана. У шипнутого `msg_b` высота строки 18, значит подбивка — 34 строки.
        let padding = if font.line_height == 0 {
            0
        } else {
            600 / font.line_height as usize + 1
        };
        let mut text = String::with_capacity(roll.len() + 2 * padding);
        for _ in 0..padding {
            text.push('\n');
        }
        text.push_str(roll);
        for _ in 0..padding {
            text.push('\n');
        }
        let bytes: Vec<u8> = text
            .chars()
            .filter_map(mll_core::text::encode_cp1251)
            .collect();
        self.paragraph = layout_paragraph(
            font,
            &bytes,
            halign,
            valign,
            self.box_width as u32,
            self.box_height as u32,
            0,
        );
        self.total_height = self.paragraph.total_height;
        // Единственная формула, которую нельзя было угадать: `0x475549..0x475575`.
        // Делитель — число плиток ПЛЮС ОДИН, деление беззнаковое и целочисленное, и только потом
        // результат становится float.
        let divisor = self.tiles.len() as u32 + 1;
        self.step = (self.total_height.max(0) as u32 / divisor) as f32;
    }

    /// Один кадр тика ≙ `sub_477230` после проверки клавиш.
    ///
    /// ⛔ Порядок оригинала соблюдён и он не косметический: сначала байт «уже кончилось»
    /// (`a1+132`), потом слот 57 «докрутились?» по сдвигу ПРОШЛОГО кадра, и лишь потом новый
    /// сдвиг и плитки. Проверка после пересчёта заканчивала бы роль на кадр раньше.
    pub fn tick(&mut self, dt: std::time::Duration) {
        if self.finished {
            return;
        }
        if self.at_end() {
            self.finished = true;
            return;
        }
        self.elapsed += dt.as_secs_f32();
        // `cvttss2si` — усечение К НУЛЮ; `as i32` в Rust делает ровно это.
        self.advance = (self.elapsed * SCROLL_SPEED) as i32;
        let next = self.tile + 1;
        // ⚠️ Сторож `next < len` — НАШ. Оригинал индексирует вектор без проверки
        // (`push [eax + ecx*4]`), и до выхода за край его доводит только `at_end`, который
        // срабатывает раньше. Сторож меняет поведение лишь там, где оригинал прочитал бы мусор.
        if (self.advance as f32) > next as f32 * self.step && next < self.tiles.len() {
            self.tile = next;
        }
    }

    /// ≙ `sub_487CE0`: сдвиг текстбокса, уже обрезанный по концу роли. Ноль или отрицательный.
    #[must_use]
    pub fn scroll(&self) -> i32 {
        -self.advance.min(self.limit()).max(0)
    }

    /// Максимальный сдвиг: `H - высота коробки`, ниже нуля не опускается.
    fn limit(&self) -> i32 {
        self.total_height - self.box_height
    }

    /// ≙ `sub_4878D0` (слот 57): сдвиг упёрся в свой предел.
    ///
    /// ⛔ Не «прошло столько-то секунд»: предел считается из высоты текста, и при пустом или
    /// коротком тексте он равен нулю, то есть роль кончается сразу — как у оригинала.
    #[must_use]
    pub fn at_end(&self) -> bool {
        self.scroll() == -self.limit().max(0)
    }

    /// `v5` — то, что оригинал подаёт и в сдвиг, и в порог смены плиток.
    #[must_use]
    pub fn advance(&self) -> i32 {
        self.advance
    }

    /// ≙ `a1[36]`.
    #[must_use]
    pub fn tile_index(&self) -> usize {
        self.tile
    }

    /// ≙ `a1[34]`.
    #[must_use]
    pub fn step(&self) -> f32 {
        self.step
    }

    /// ≙ `*(textbox + 108)`.
    #[must_use]
    pub fn total_height(&self) -> i32 {
        self.total_height
    }

    /// Пути плиток в порядке файла.
    #[must_use]
    pub fn tiles(&self) -> &[String] {
        &self.tiles
    }

    /// Логический путь текущей плитки.
    #[must_use]
    pub fn tile_path(&self) -> Option<&str> {
        self.tiles.get(self.tile).map(String::as_str)
    }

    /// Положить кадр: сначала плитка фона, затем прокрученный текст.
    ///
    /// ⛔ Плитка грузится ТЕМ ЖЕ путём, что и остальной интерфейс — [`skin_ui::tga::decode_picture`],
    /// то есть С КЛЮЧОМ ПРОЗРАЧНОСТИ. Своего загрузчика у экрана нет и быть не должно
    /// поймал ровно этот дефект у соседнего экрана.
    pub fn render(&mut self, assets: &Assets, canvas: &mut Canvas) {
        if let Some(path) = self.tiles.get(self.tile).cloned() {
            let image = self.images.entry(path.clone()).or_insert_with(|| {
                std::fs::read(assets.asset(&path))
                    .ok()
                    .and_then(|bytes| skin_ui::tga::decode_picture(&bytes).ok())
            });
            if let Some(image) = image.as_ref() {
                canvas.blit_alpha(image, 0, 0);
            }
        }
        let (Some(font), false) = (self.font.as_ref(), self.finished) else {
            return;
        };
        draw_paragraph(
            canvas,
            font,
            &self.paragraph,
            self.box_left,
            self.box_top,
            self.box_height,
            self.scroll(),
            self.color,
        );
    }

    /// Текст, которым оригинал подменяет роль на её конце — шипнутая вторая запись `Credits.txt`.
    #[must_use]
    pub fn spacer(&self) -> &str {
        &self.spacer
    }

    /// Роль доиграна и текст снят с экрана.
    #[must_use]
    pub fn finished(&self) -> bool {
        self.finished
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn shipped_game_dir() -> Option<std::path::PathBuf> {
        let base = crate::test_support::paths::game_dir();
        base.exists().then_some(base)
    }

    /// Приёмка спеки, пункт 1: список плиток разбирается из ШИПНУТОГО файла и содержит ровно 24
    /// записи, где первые пять сдвоены, а четырнадцать последних попарно различны.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_shipped_tile_list_is_twenty_four_entries_with_the_first_five_doubled() {
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = Assets::new(base);
        let tiles = CreditsTiles::load(&assets).expect("шипнутый CreditsTiles.txt");
        let paths = tiles.paths();
        assert_eq!(paths.len(), 24, "24 записи, а не 19 уникальных файлов");
        for pair in 0..5 {
            assert_eq!(
                paths[2 * pair],
                paths[2 * pair + 1],
                "записи {} и {} обязаны совпадать",
                2 * pair,
                2 * pair + 1
            );
        }
        assert_eq!(paths[0], "pictures/interface/credits/newtile_01.tga");
        assert_eq!(paths[9], "pictures/interface/credits/newtile_05.tga");
        assert_eq!(paths[10], "pictures/interface/credits/tile_01.tga");
        assert_eq!(paths[23], "pictures/interface/credits/tile_14.tga");
        // ...а хвост попарно различен: сдвоенность -- свойство первой десятки, а не файла целиком.
        let tail: std::collections::BTreeSet<&String> = paths[10..].iter().collect();
        assert_eq!(tail.len(), 14);
        // И ровно 19 уникальных путей на 24 записи.
        let unique: std::collections::BTreeSet<&String> = paths.iter().collect();
        assert_eq!(unique.len(), 19);
    }

    fn shipped_roll() -> Option<CreditsRoll> {
        let assets = Assets::new(shipped_game_dir()?);
        let bytes = std::fs::read(assets.screen_file("CreditsMenu")).expect("CreditsMenu.txt");
        let screen =
            crate::logic::interface::Screen::parse("CreditsMenu.txt", &bytes).expect("parse");
        CreditsRoll::open(&assets, &screen)
    }

    /// Шаг смены плиток — то самое `a1[34]`, ради которого спека держала стоп-кран.
    ///
    /// Числа взяты не из формулы, а из данных: у `msg_b` высота строки **18** (заголовок блока
    /// `.mlf`), шипнутая роль с подбивкой раскладывается в **362** строки, плиток **24**. Отсюда
    /// `H = 362 × 18 = 6516` и `шаг = 6516 / 25 = 260` — целочисленно, остаток `16` выбрасывается.
    /// Мутант, поменявший делитель на `len()` вместо `len() + 1`, дал бы `271`, а округляющий —
    /// `261`; оба здесь падают.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_tile_step_is_the_text_height_over_one_more_than_the_tile_count() {
        let Some(roll) = shipped_roll() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        assert_eq!(roll.tiles().len(), 24);
        assert_eq!(roll.total_height(), 362 * 18, "H = строк × высоту строки");
        assert_eq!(roll.total_height(), 6516);
        assert_eq!(roll.step(), 260.0);
        // Ровно те же 6516/25 в лоб, чтобы деление читалось как целочисленное:
        assert_eq!(roll.step(), (6516u32 / (24 + 1)) as f32);
        assert_ne!(
            roll.step(),
            6516.0 / 25.0,
            "деление ЦЕЛОЕ, а не вещественное"
        );
    }

    /// Обе стороны строгого `comiss xmm1, xmm0 / jbe` (`0x4772EF`): на самом пороге плитка ещё
    /// прежняя, на пиксель дальше — уже следующая.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_first_tile_changes_one_pixel_past_the_step_and_not_on_it() {
        let Some(mut on_the_step) = shipped_roll() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        // 13.0 с × 20 = 260.0 ровно, и 13.0 и 260.0 представимы в f32 точно.
        on_the_step.tick(Duration::from_secs_f32(13.0));
        assert_eq!(on_the_step.advance(), 260);
        assert_eq!(
            on_the_step.tile_index(),
            0,
            "260 > 1 × 260 ложно -- плитка не меняется"
        );

        let mut past_the_step = shipped_roll().expect("дерево игры на месте");
        past_the_step.tick(Duration::from_secs_f32(13.0));
        // +1/16 секунды: 13.0625 × 20 = 261.25, усечение даёт 261.
        past_the_step.tick(Duration::from_secs_f32(0.0625));
        assert_eq!(past_the_step.advance(), 261);
        assert_eq!(past_the_step.tile_index(), 1);
        assert_eq!(
            past_the_step.tile_path(),
            Some("pictures/interface/credits/newtile_01.tga"),
            "запись 1 -- ПОВТОР записи 0, и роль обязана его отработать"
        );
    }

    /// Сдвиг доезжает до `H - высота коробки` и встаёт; на этом же кадре роль объявляет конец и
    /// снимает текст. Обе стороны: за кадр до предела текст ещё едет.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_roll_stops_at_the_bottom_of_the_text_and_then_ends() {
        let Some(mut roll) = shipped_roll() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let limit = 6516 - 599;
        assert_eq!(limit, 5917);

        // 295.0 с × 20 = 5900 -- почти доехали.
        roll.tick(Duration::from_secs_f32(295.0));
        assert_eq!(roll.advance(), 5900);
        assert_eq!(roll.scroll(), -5900, "сдвиг ещё не упёрся");
        assert!(!roll.at_end());
        assert!(!roll.finished());

        // ...ещё 8 с: 303 × 20 = 6060 > 5917, значит сдвиг обрезан пределом.
        roll.tick(Duration::from_secs_f32(8.0));
        assert_eq!(roll.advance(), 6060);
        assert_eq!(roll.scroll(), -limit, "дальше конца текст не едет");
        assert!(roll.at_end());
        // Конец объявляется СЛЕДУЮЩИМ кадром -- слот 57 смотрит на сдвиг прошлого.
        assert!(!roll.finished());
        roll.tick(Duration::from_secs_f32(0.0625));
        assert!(roll.finished());
        assert_eq!(
            roll.spacer(),
            " ",
            "текст подменяется запасной записью файла"
        );
        // Доехав, роль замирает: часы дальше не идут.
        let frozen = roll.advance();
        roll.tick(Duration::from_secs_f32(100.0));
        assert_eq!(roll.advance(), frozen);
    }

    /// Индекс плитки не выходит за край на шипнутых данных: предел сдвига кончается раньше, чем
    /// пороги. 5917 / 260 = 22, значит последняя показанная плитка — 22-я из 24.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_shipped_roll_never_reaches_the_last_two_tiles() {
        let Some(mut roll) = shipped_roll() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let mut seen = 0usize;
        for _ in 0..40_000 {
            roll.tick(Duration::from_millis(16));
            seen = seen.max(roll.tile_index());
            if roll.finished() {
                break;
            }
        }
        assert!(roll.finished(), "роль обязана кончиться");
        assert_eq!(seen, 22, "5917 / 260 = 22");
        assert_eq!(roll.tiles().len(), 24);
    }
}
