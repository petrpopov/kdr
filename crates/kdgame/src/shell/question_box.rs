//! Окно подтверждения да/нет — `sub_47A9C0`, рисуется из `Scripts/interface/QuestionBox.txt`. Оригинал спрашивает его ровно там, где решение нельзя взять назад; порту нужно одно: ветка `exit` в `OptionsScreen::onWidget` (`sub_47EFE0`, recon `docs/audit/recon-ingame-menu.md` §5.2): строка `"mm_exitfromgame"` идёт через `sub_479AC0` (локализация) в `sub_47A9C0`, и только «да» ставит `OptionsScreen+160 = 1`, что и сносит уровень.
//!
//! # Там модально, здесь — автомат состояний
//!
//! [ВЫВ] `sub_47A9C0` блокируется во вложенном модальном цикле и возвращает ответ как `int`. На чём это держится: сам recon оставил вопрос открытым — `recon-ingame-menu.md` §7 UNRESOLVED-4 дословно: «`sub_47A9C0` (вопрос да/нет) разобран только по имени таблицы `QuestionBox.txt`; что он возвращает и как крутит собственный модальный цикл — **не проверял**». Правдоподобие даёт цепочка `sub_47A9C0` → `sub_4764D0` → `sub_4AEB40`, в списке вызываемых которой `sub_403810` (покадровое обновление) — вызываемый, прокручивающий кадры изнутри вызова. Это чтение графа вызовов по Hex-Rays, а проект дважды обжигался на псевдокоде; `sub_47A9C0` никто не шагал в дизассемблере и не видел работающим.
//!
//! Что бы ни делал `sub_47A9C0`, порту это не меняет: цикл событий `winit` блокировать нельзя, поэтому окно — состояние, которым владеет хозяин, подаёт ему события первым и спрашивает [`Answer`]. Больше ничего не выдумано: таблица, две кнопки, подложка и текстовый ресурс — шипнутые данные.
//!
//! # Чем это намеренно НЕ является
//!
//! Не общий «message box»: у `MessageBox/ask.tga` в шипнутом арте есть родня и у движка другие модальные формы, но в порте их никто не зовёт, а виджет без вызывающего — тот самый дефект, который проект ловит аудитом. Один вопрос, две кнопки.
//!
//! # Две кнопки, два способа нажать
//!
//! Окно отвечает и на `Y`/`N` (дизассемблер — [`QuestionBox::on_event`]): это причина, по которой `QuestionBox` вообще переопределяет слот клавиатуры, одна из двух форм оболочки с этим.

use crate::level::ui::{Rect, UiBlend, UiBuilder, UiResources};
use crate::logic::interface::Screen;
use crate::logic::str_res::StringTable;
use crate::shell::Assets;
use skin_ui::raster::Canvas;
use skin_ui::scene::{UiElementState, UiEvent};
use winit::keyboard::KeyCode;

/// Таблица, из которой `sub_47A9C0` строит диалог.
pub const TABLE: &str = "QuestionBox";

/// Что окну сказали, если что-то сказали. ≙ `QuestionBox+0x60`, `int`: [ДИЗ] `sub_477370` пишет `1` за «да» и `0` за «нет», а `0x4773A7 cmp dword ptr [esi+0x60], -1` — проверка сентинела «ещё не отвечено»: [`Answer::Pending`] И ЕСТЬ этот `-1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// Ждём — `-1` оригинала.
    Pending,
    /// `yes` — необратимое дело вызывающего может идти дальше.
    Yes,
    /// `no` — вернуть всё на место.
    No,
}

/// Один вопрос да/нет, уже разложенный и готовый к рисованию.
pub struct QuestionBox {
    screen: Screen,
    /// Где левый верхний угол листа на холсте 800×600.
    offset: (i32, i32),
    /// Виджет, на котором мышь была нажата: нажатие, ушедшее с кнопки, не срабатывает (то же правило, что `skin_ui::widget::Hotspot` в меню).
    pressed: Option<String>,
    /// ≙ `QuestionBox+0x60` — ЕДИНСТВЕННОЕ поле, которое пишут оба входа, `-1` ([`Answer::Pending`]) пока не запишет один. [ДИЗ] путь мыши — слот 41 (`sub_476CC0`), пишущий `+0x60` по ИМЕНИ виджета (`yes`/`no`); путь клавиатуры — слот 37 (`sub_477370`), пишущий тот же `+0x60` по двум скан-кодам. Два входа, один ответ — порт держит единственного писателя ([`QuestionBox::record`]), а не вторую ветку логики.
    answer: Answer,
}

impl QuestionBox {
    /// Читает `QuestionBox.txt`, разрешает `key` через `str_res.txt` и центрирует лист. `None`, когда таблицы нет: вызывающий, не способный задать вопрос, не должен делать вид, что получил ответ, — места вызова считают `None` «не делать ничего».
    ///
    /// [ВЫВОД ПОРТА] центрирование, как в [`crate::shell::options_screen::OptionsScreenView::open`]: `(canvas - sheet) / 2` целочисленно. `sub_45CAF0` центрирует дочерний диалог в родителе, но округление нечётного остатка не читали.
    #[must_use]
    pub fn open(
        assets: &Assets,
        strings: &StringTable,
        key: &str,
        canvas: (i32, i32),
    ) -> Option<QuestionBox> {
        // `sub_479AC0` — шаг локализации: до виджета доходит РАЗРЕШЁННАЯ фраза. Ключ без строки разрешается в ПУСТУЮ строку (`sub_5230E0`, [`StringTable::get`]) — поведение оригинала: окно покажет кнопки над пустотой, а не напечатает игроку ключ.
        Self::ask(assets, strings, strings.get(key).to_owned(), canvas)
    }

    /// То же окно из фразы, которую вызывающий УЖЕ составил. Нужно, потому что не каждый вопрос оригинала — голый ключ: `gf_can_exit_level` («Вы действительно хотите выйти на уровень %s?») доходит до `sub_550A90` через `sprintf` (`sub_492000` на `0x56A0xx`, подаётся `LevelName` назначения), поэтому текст составляется до окна, а не ищется внутри. `strings` всё равно нужен — подсказки виджетов листа локализуются из него в любом случае ([`Screen::resolve_tips`]).
    #[must_use]
    pub fn ask(
        assets: &Assets,
        strings: &StringTable,
        text: String,
        canvas: (i32, i32),
    ) -> Option<QuestionBox> {
        let bytes = std::fs::read(assets.screen_file(TABLE)).ok()?;
        let mut screen = Screen::parse(&format!("{TABLE}.txt"), &bytes).ok()?;
        screen.resolve_tips(strings);
        crate::level::scene::set_widget_text(&mut screen, "text", text);
        let (left, top, right, bottom) = screen.sheet.bounds();
        let offset = (
            (canvas.0 - (right - left)) / 2,
            (canvas.1 - (bottom - top)) / 2,
        );
        Some(QuestionBox {
            screen,
            offset,
            pressed: None,
            answer: Answer::Pending,
        })
    }

    /// Все картинки и гарнитуры листа — для хозяина, предзагружающего интерфейсный арт.
    #[must_use]
    pub fn assets(&self) -> crate::level::ui::ScreenAssets {
        crate::level::ui::screen_assets(&self.screen)
    }

    /// Пере-центрирует под холст `(width, height)`; почему окно, а не родительский лист — [`crate::shell::options_screen::OptionsScreenView::layout`].
    pub fn layout(&mut self, width: i32, height: i32) {
        let (left, top, right, bottom) = self.screen.sheet.bounds();
        self.offset = ((width - (right - left)) / 2, (height - (bottom - top)) / 2);
    }

    pub fn render_ui(&self, builder: &mut UiBuilder<'_>, clip: Rect) {
        builder.screen_at(&self.screen, self.offset.0, self.offset.1, clip);
    }

    /// ТОТ ЖЕ обход, что выдаёт [`Self::render_ui`], сплющенный на CPU-[`Canvas`]: у хозяина меню (`MenuScene`) нет GPU-конвейера квадов, и его вопрос собирается здесь: картинки source-over как есть, глифы — покрытием атласа, тонированным цветом квада (байт атласа — и покрытие, и яркость, `0x01010101 * b` `sub_4B9B00`). 1:1, без масштаба, с обрезкой по холсту — контракт [`UiQuad`].
    pub fn composite(&self, resources: &UiResources, canvas: &mut Canvas) {
        let clip = [0, 0, canvas.w as i32, canvas.h as i32];
        let mut builder = UiBuilder::new(resources);
        self.render_ui(&mut builder, clip);
        let frame = builder.finish();
        for quad in frame.quads {
            let Some(texture) = frame.textures.get(quad.texture) else {
                continue;
            };
            let (source_w, source_h) = (texture.image.width as i32, texture.image.height as i32);
            let rgba = texture.image.rgba.as_slice();
            let [left, top, right, bottom] = quad.dst;
            for y in top.max(0)..bottom.min(canvas.h as i32) {
                for x in left.max(0)..right.min(canvas.w as i32) {
                    let (sx, sy) = (quad.src[0] + (x - left), quad.src[1] + (y - top));
                    if sx < 0 || sy < 0 || sx >= source_w || sy >= source_h {
                        continue;
                    }
                    let offset = ((sy * source_w + sx) * 4) as usize;
                    let source = match quad.blend {
                        UiBlend::Picture => {
                            let (b, g, r, a) = (
                                rgba[offset] as u32,
                                rgba[offset + 1] as u32,
                                rgba[offset + 2] as u32,
                                rgba[offset + 3] as u32,
                            );
                            (a << 24) | (r << 16) | (g << 8) | b
                        }
                        UiBlend::Glyph => {
                            // Покрытие — из байта атласа, RGB — из цвета квада.
                            let coverage = rgba[offset] as f32 / 255.0;
                            let channel = |value: f32| ((value * coverage) * 255.0 + 0.5) as u32;
                            (channel(quad.color[3]) << 24)
                                | (channel(quad.color[0]) << 16)
                                | (channel(quad.color[1]) << 8)
                                | channel(quad.color[2])
                        }
                    };
                    let index = (y as u32 * canvas.w + x as u32) as usize;
                    canvas.px[index] = skin_ui::raster::over(source, canvas.px[index]);
                }
            }
        }
    }

    /// Виджет под курсором в координатах самого листа.
    fn hit(&self, x: i32, y: i32) -> Option<&str> {
        self.screen
            .hit_test(x - self.offset.0, y - self.offset.1)
            .map(|widget| widget.name.as_str())
    }

    /// Нажатие. Всегда поглощает событие: окно модально, клик мимо обеих кнопок съедается, а не доходит до нижележащего.
    pub fn on_mouse_down(&mut self, x: i32, y: i32) {
        self.pressed = self.hit(x, y).map(str::to_owned);
    }

    /// Окно потеряло фокус при зажатой кнопке: нажатие забывается. Фронт `Released` уйдёт окну, взявшему фокус, и сохранённое нажатие сопоставилось бы с отпусканием, сделанным в другом месте: Alt-Tab туда и обратно ответил бы «да» на вопрос, по которому никто не кликал дважды. Своей нажатой картинки у окна нет, больше отменять нечего.
    pub fn on_focus_lost(&mut self) {
        self.pressed = None;
    }

    /// Отпускание. Отвечает, только если нажатие и отпускание пришлись на одну кнопку.
    pub fn on_mouse_up(&mut self, x: i32, y: i32) -> Answer {
        let pressed = self.pressed.take();
        // Копия до того, как [`Self::record`] заимствует `self` изменяемо; ОРИГИНАЛ сравнивает ещё и имя виджета (`sub_476CC0`), имя здесь и хранится.
        let hit = self.hit(x, y).map(str::to_owned);
        match (pressed.as_deref(), hit.as_deref()) {
            (Some("yes"), Some("yes")) => self.record(Answer::Yes),
            (Some("no"), Some("no")) => self.record(Answer::No),
            _ => Answer::Pending,
        }
    }

    /// ОДНО клавиатурное событие — ВТОРОЙ путь к одному ответу. [ДИЗ] vtable `QuestionBox` = `0x687C24`, слот 37 → `sub_477370`. `QuestionBox` — лишь вторая форма оболочки, переопределяющая этот слот (`CreditsMenu` — другая; `MainMenu`/`GameMenu`/`OptionsScreen` держат заглушку `sub_630B80` `mov al,1 / ret`), и переопределяет ровно ради двух клавиш:
    ///
    /// ```text
    /// 0x477387  cmp byte ptr [0x70DA9D], 0     ; DIK_Y = 0x70DA9D - 0x70DA88 = 0x15
    /// 0x47738E  je  0x477397
    /// 0x477390  mov dword ptr [esi+0x60], 1    ; ответ = ДА
    /// 0x477397  cmp byte ptr [0x70DAB9], 0     ; DIK_N = 0x70DAB9 - 0x70DA88 = 0x31
    /// 0x47739E  je  0x4773A7
    /// 0x4773A0  mov dword ptr [esi+0x60], 0    ; ответ = НЕТ
    /// 0x4773A7  cmp dword ptr [esi+0x60], -1   ; ещё не отвечено?
    /// 0x4773AD  mov byte ptr [esi+0x5C], 1     ; ...нет: «закрыться»
    /// 0x4773B1  xor al, al                     ; 0 = модальный цикл окончен
    /// 0x4773B5  mov al, 1                      ; ...да: крутиться дальше
    /// ```
    ///
    /// База массива доказана, а не угадана: [ДИЗ] `sub_4A8D90` @ `0x4A8DC2` делает `memset(0x70DA88, 0, 0x300)` — три соседних 256-байтовых массива, индексируемых DIK (`0x70DA88`, `0x70DB88`, `0x70DC88`).
    ///
    /// Ровно два `cmp byte ptr` на всё тело — ровно две клавиши: ни `Enter`, ни `Esc`, ни `Space`. Удобство, которого у оригинала нет, — выдумка, а ответ здесь необратим в обе стороны.
    ///
    /// Скан-коды, не символы: `0x15`/`0x31` — позиции DirectInput, раскладка не важна: на ЙЦУКЕН физическая `Y` печатает «Н» и всё равно значит ДА. `KeyCode` `winit` — тоже физическая позиция, поэтому [`KeyCode::KeyY`]/[`KeyCode::KeyN`] — буквальный перевод, и никакого отображения символов рядом быть не должно.
    ///
    /// Чего это НЕ доказывает: [ВЫВ] фронт НАЖАТИЯ. `0x70DA88` и `0x70DB88` оба по 256 байт и оба очищены тем же `memset`; чем они различаются, НЕ установлено (нажатие против отпускания — гипотеза recon, не более), поэтому «по нажатию или по отпусканию» дизассемблер не решает. Порт отвечает на `Pressed` с `repeat: false`, как любая клавиша меню порта. Зацепка тому, кто решит: дизассемблировать `0x4F18E0` (буфер `GetDeviceData`, бит `0x80`) и посмотреть, какая ветка пишет какой массив. И только пока окно поднято: тот же байт `0x70DA9D` читает `sub_402CF0` как «переключиться на личную камеру»; в оригинале конфликта нет, потому что вопрос модален и ест ввод, — `Y` нельзя вешать глобально.
    pub fn on_event(&mut self, event: &UiEvent) -> Answer {
        let UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        } = event
        else {
            return Answer::Pending;
        };
        match code {
            KeyCode::KeyY => self.record(Answer::Yes),
            KeyCode::KeyN => self.record(Answer::No),
            _ => Answer::Pending,
        }
    }

    /// Единственный писатель `+0x60`: ≙ `mov dword ptr [esi+0x60], 1|0`, достигается и из слота мыши, и из слота клавиатуры.
    fn record(&mut self, answer: Answer) -> Answer {
        self.answer = answer;
        answer
    }

    /// Что окну сказано: [`Answer::Pending`] ≙ `-1` оригинала — форме закрываться рано (`0x4773A7`).
    #[must_use]
    pub fn answer(&self) -> Answer {
        self.answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn shipped() -> Option<QuestionBox> {
        let base = crate::test_support::paths::game_dir();
        if !base.is_dir() {
            eprintln!("skip: {} is not mounted", base.display());
            return None;
        }
        let assets = Assets::new(base.clone());
        let strings = std::fs::read(assets.asset("scripts/logic/str_res.txt"))
            .ok()
            .and_then(|bytes| StringTable::parse("str_res.txt", &bytes).ok())
            .expect("the shipped str_res.txt must parse");
        Some(
            QuestionBox::open(&assets, &strings, "mm_exitfromgame", (800, 600))
                .expect("the shipped QuestionBox.txt must build a box"),
        )
    }

    /// Геометрия и содержимое точными числами: лист `0,0,313,127`, центрированное окно стоит в `((800-313)/2, (600-127)/2)`, виджет `text` несёт РАЗРЕШЁННУЮ фразу, а не ключ.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_shipped_table_builds_a_centred_box_carrying_the_localized_question() {
        let Some(box_) = shipped() else {
            return;
        };
        assert_eq!(box_.offset, (243, 236));
        let (left, top, right, bottom) = box_.screen.sheet.bounds();
        assert_eq!((left, top, right, bottom), (0, 0, 313, 127));

        let crate::logic::interface::Body::Text(style) = &box_
            .screen
            .widget("text")
            .expect("QuestionBox.txt has a `text` widget")
            .body
        else {
            panic!("`text` must be a text widget");
        };
        assert_eq!(style.text, "Завершить игру и выйти в главное меню?");
        assert_ne!(style.text, "mm_exitfromgame", "the key must be resolved");
        assert_eq!(style.font, "mila_s");
        assert_eq!(style.color, 65280);
        // Подложка и обе кнопки берутся из той же таблицы.
        assert_eq!(
            box_.screen.image.as_deref(),
            Some("pictures/interface/MessageBox/ask.tga")
        );
        let assets = box_.assets();
        assert!(assets.fonts.contains("mila_s"));
        assert!(assets
            .pictures
            .contains("pictures/interface/MessageBox/yes_n.tga"));
    }

    /// Оба ответа и оба способа НЕ ответить.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_click_answers_only_when_press_and_release_share_a_button() {
        let Some(mut box_) = shipped() else {
            return;
        };
        // `yes` — `40,99,95,123` в координатах листа → `283,335 .. 338,359` на экране.
        let (yes_x, yes_y) = (243 + 67, 236 + 111);
        // `no` — `150,99,205,123` → `393,335 .. 448,359`.
        let (no_x, no_y) = (243 + 177, 236 + 111);
        assert_eq!(box_.hit(yes_x, yes_y), Some("yes"));
        assert_eq!(box_.hit(no_x, no_y), Some("no"));

        box_.on_mouse_down(yes_x, yes_y);
        assert_eq!(box_.on_mouse_up(yes_x, yes_y), Answer::Yes);

        box_.on_mouse_down(no_x, no_y);
        assert_eq!(box_.on_mouse_up(no_x, no_y), Answer::No);

        // Нажато на одной кнопке, отпущено на другой: ответа нет, нажатие потрачено.
        box_.on_mouse_down(yes_x, yes_y);
        assert_eq!(box_.on_mouse_up(no_x, no_y), Answer::Pending);
        assert_eq!(box_.on_mouse_up(yes_x, yes_y), Answer::Pending);

        // Клик по подложке съедается и ничего не отвечает.
        box_.on_mouse_down(243 + 10, 236 + 10);
        assert_eq!(box_.on_mouse_up(243 + 10, 236 + 10), Answer::Pending);
        // ...и клик чисто за пределами листа тоже.
        assert_eq!(box_.hit(0, 0), None);
    }

    /// P0 со стороны этого виджета: рука, дрожащая между нажатием и отпусканием, всё равно отвечает. Родственный путь меню терял каждый клик ровно из-за этой дрожи (`Hotspot::on_mouse` получал «кнопка отпущена» на каждом движении, что снимало нажатие). У этого окна такого дефекта быть не может — оно держит нажатие по ИМЕНИ виджета и движений не видит вовсе, — но «не может» — утверждение, поэтому измеряется. Половина того же жеста у хозяина — тест `GameScene`.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_trembling_hand_still_answers_no() {
        let Some(mut box_) = shipped() else {
            return;
        };
        let (no_x, no_y) = (243 + 177, 236 + 111);
        box_.on_mouse_down(no_x, no_y);
        // На пиксель в сторону, всё ещё внутри `no` (`150,99,205,123` → `393,335 .. 448,359`).
        assert_eq!(box_.hit(no_x + 1, no_y), Some("no"));
        assert_eq!(box_.on_mouse_up(no_x + 1, no_y), Answer::No);

        // ...и обратная сторона: отпускание, ушедшее на ДРУГУЮ кнопку, ничего не отвечает.
        let (yes_x, yes_y) = (243 + 67, 236 + 111);
        box_.on_mouse_down(no_x, no_y);
        let answer = box_.on_mouse_up(yes_x, yes_y);
        assert_ne!(answer, Answer::No);
        assert_ne!(answer, Answer::Yes);
        assert_eq!(answer, Answer::Pending);
    }

    /// Alt-Tab посреди клика: нажатие забыто, отпускание, пришедшее с фокусом, ничего не отвечает.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn losing_the_focus_forgets_the_press() {
        let Some(mut box_) = shipped() else {
            return;
        };
        let (yes_x, yes_y) = (243 + 67, 236 + 111);
        box_.on_mouse_down(yes_x, yes_y);
        assert_eq!(box_.pressed.as_deref(), Some("yes"));
        box_.on_focus_lost();
        assert_eq!(box_.pressed, None);
        let answer = box_.on_mouse_up(yes_x, yes_y);
        assert_ne!(answer, Answer::Yes, "a cancelled press must not answer");
        assert_eq!(answer, Answer::Pending);
    }

    fn key(code: KeyCode) -> UiEvent {
        UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        }
    }

    /// [ДИЗ] `sub_477370`: `Y` (DIK `0x15`) пишет `+0x60 = 1`, `N` (DIK `0x31`) пишет `+0x60 = 0`, и только после этого форма может закрыться.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn y_answers_yes_and_n_answers_no() {
        let Some(mut box_) = shipped() else {
            return;
        };
        assert_eq!(box_.answer(), Answer::Pending, "the `-1` sentinel");
        assert_eq!(box_.on_event(&key(KeyCode::KeyY)), Answer::Yes);
        assert_eq!(box_.answer(), Answer::Yes, "`+0x60` really was written");

        let Some(mut box_) = shipped() else {
            return;
        };
        assert_eq!(box_.on_event(&key(KeyCode::KeyN)), Answer::No);
        assert_eq!(box_.answer(), Answer::No);
    }

    /// Защита от выдуманного удобства: тело `sub_477370` содержит РОВНО два `cmp byte ptr` по массиву клавиатуры, значит ровно две клавиши отвечают этому окну. `Enter`/`Esc`/`Space` — три, за которыми портёр тянется рефлексом, и ни одной из них нет, как и модификаторов, фронта `Released` и автоповтора.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn no_other_key_and_no_other_edge_answers_the_question() {
        let Some(mut box_) = shipped() else {
            return;
        };
        for code in [
            KeyCode::Enter,
            KeyCode::NumpadEnter,
            KeyCode::Escape,
            KeyCode::Space,
            // Ловушка раскладки как НЕ-ответ: на ЙЦУКЕН физическая `L` печатает «Д»; порт, отображавший СИМВОЛЫ, а не скан-коды, сделал бы это «да», а физическую `Y` («Н» на этой раскладке) — «нет», то есть ровно наоборот `0x477390`. Оригинал читает позиции DIK, и порт тоже.
            KeyCode::KeyL,
            KeyCode::Digit1,
        ] {
            assert_eq!(
                box_.on_event(&key(code)),
                Answer::Pending,
                "{code:?} must not answer -- the original never reads it"
            );
            assert_eq!(box_.answer(), Answer::Pending);
        }

        // Фронт ОТПУСКАНИЯ правильной клавиши — тоже не ответ ([ВЫВ], [`QuestionBox::on_event`]): какой из `0x70DA88`/`0x70DB88` какой фронт, не доказано, поэтому порт отвечает на одном фронте, а не на обоих.
        assert_eq!(
            box_.on_event(&UiEvent::Key {
                code: KeyCode::KeyY,
                state: UiElementState::Released,
                repeat: false,
            }),
            Answer::Pending
        );
        // ...и клавиша, которую ОС автоповторяет, — тоже нет.
        assert_eq!(
            box_.on_event(&UiEvent::Key {
                code: KeyCode::KeyY,
                state: UiElementState::Pressed,
                repeat: true,
            }),
            Answer::Pending
        );
        // И всё, что вовсе не клавиша.
        assert_eq!(box_.on_event(&UiEvent::Focused(false)), Answer::Pending);
        assert_eq!(box_.answer(), Answer::Pending, "still `-1`");
    }

    /// Один ответ, два входа (`sub_476CC0` и `sub_477370` пишут один `+0x60`): ответ с клавиатуры обязан оставить окно в том же состоянии, что клик, а недоделанный клик не должен менять сказанное клавиатурой.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_keyboard_and_the_mouse_reach_the_same_answer() {
        let (Some(mut clicked), Some(mut typed)) = (shipped(), shipped()) else {
            return;
        };
        let (no_x, no_y) = (243 + 177, 236 + 111);
        clicked.on_mouse_down(no_x, no_y);
        assert_eq!(clicked.on_mouse_up(no_x, no_y), Answer::No);
        assert_eq!(typed.on_event(&key(KeyCode::KeyN)), Answer::No);
        assert_eq!(clicked.answer(), typed.answer());

        // Нажатие, удерживаемое на `yes`, не мешает `N` ответить и не переживает его как «да»: слот клавиатуры пишет поле целиком.
        let Some(mut box_) = shipped() else {
            return;
        };
        let (yes_x, yes_y) = (243 + 67, 236 + 111);
        box_.on_mouse_down(yes_x, yes_y);
        assert_eq!(box_.on_event(&key(KeyCode::KeyN)), Answer::No);
        assert_eq!(box_.answer(), Answer::No);
    }

    /// Нет таблицы — нет окна: вызывающему не отдают окно, на которое нельзя ответить.
    #[test]
    fn a_missing_table_yields_no_box() {
        let assets = Assets::new(PathBuf::from("/nonexistent-kdr-root"));
        assert!(QuestionBox::open(
            &assets,
            &StringTable::default(),
            "mm_exitfromgame",
            (800, 600)
        )
        .is_none());
    }
}
