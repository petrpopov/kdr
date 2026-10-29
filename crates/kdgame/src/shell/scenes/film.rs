//! Сцена ролика (`FilmScene`) и клип (`FilmClip`): воспроизведение, звук, ошибка файла.

use super::*;

/// Карточка ошибки ролика — экран порта, у оригинала его нет; числа в пикселях холста 800×600,
/// подобраны на глаз: прямоугольник `80,100 – 720,500` по центру холста.
const ERROR_CARD_LEFT: i32 = 80;
/// Верх карточки.
const ERROR_CARD_TOP: i32 = 100;
/// Ширина карточки.
const ERROR_CARD_WIDTH: u32 = 640;
/// Высота карточки.
const ERROR_CARD_HEIGHT: u32 = 400;
/// Шаг табуляции при раскладке текста карточки.
const ERROR_CARD_TAB_SIZE: u32 = 4;
/// Цвет текста карточки `0x00RRGGBB`: красный.
const ERROR_CARD_COLOR: u32 = 0x00FF_6060;
/// Непрозрачный чёрный `0xAARRGGBB`: подложка до первого кадра ролика.
const OPAQUE_BLACK: u32 = 0xFF00_0000;

/// Один клип проигрывателя: картинка + (опционально) дорожка.
///
/// У оригинала дорожку `.bik` играет сам Bink своим DirectSound-буфером, мимо `ISound`; порт отдаёт `muffle` сам `.bik` (`Video/<stem>.bik`, Bink Audio разбирает крейт `bink`) (`Assets::film_audio`). `audio` — ЛОГИЧЕСКИЙ путь для `muffle::Sound::play_stream_once`; `None` — немой клип (у `binks-kdr/*.bik` дорожек 0, петли меню через проигрыватель и не идут).
pub struct FilmClip {
    pub video: Box<dyn FrameSource>,
    pub audio: Option<FilmAudio>,
    /// Карточка ошибки — файл ролика НЕ ОТКРЫЛСЯ. Оригинал бросает `CasusImprovisus` с локализованной строкой `mainmenu_no_film` (`sub_46BCE0`: отказ `BinkOpen` (sub_4BD190) → `sub_5230E0("mainmenu_no_film")` → throw — исключение движка; у порта падения нет по решению владельца). Порт показывает ЧЁРНЫЙ экран с той же строкой (`message`, уже локализованная вызывавшим: у `FilmScene` нет ни `str_res`, ни активов; шрифт передаётся тут же, `None` = карточка без текста, только eprintln вызывавшего) и держит её до Space/Esc — мышь по-прежнему не работает. Очередь идёт дальше обычным `advance`.
    pub error: Option<FilmError>,
}

/// Дорожка клипа: файл, который читает `muffle` (звук `.bik` оригинала), или готовый поток отсчётов (звук HD-ролика, который декодирует сам порт, [`crate::data::clip::ClipSource::hd_audio`]).
pub enum FilmAudio {
    /// Логический путь для `muffle::Sound::play_stream_once`.
    File(String),
    /// Поток для `muffle::Sound::play_pcm_once`.
    Stream(Box<dyn muffle::SampleStream>),
}

/// Материалы карточки ошибки [`FilmClip::error`]: локализованная строка + шрифт, которым её рисовать (тот же `.mlf`-механизм, что у экрана загрузки).
pub struct FilmError {
    pub message: String,
    pub font: Option<crate::model::font::Font>,
}

/// Источник-заглушка карточки ошибки: кадров НЕТ, конца НЕТ — очередь двигает только игрок.
pub(super) struct NoFrames;

impl FrameSource for NoFrames {
    fn next_rgba(&mut self, _: Duration) -> Option<(&[u8], u32, u32)> {
        None
    }
    fn finished(&self) -> bool {
        false
    }
}

impl FilmClip {
    /// Обычный клип: видео + дорожка-файл.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn playing(video: Box<dyn FrameSource>, audio: Option<String>) -> Self {
        Self::with_audio(video, audio.map(FilmAudio::File))
    }

    /// Клип с готовой дорожкой ([`FilmAudio`]).
    pub fn with_audio(video: Box<dyn FrameSource>, audio: Option<FilmAudio>) -> Self {
        FilmClip {
            video,
            audio,
            error: None,
        }
    }

    /// Фильм `stem` (`episode1`), открытый как [`crate::data::clip::ClipSource`]: у HD-ролика звук из его же файла (нет дорожки — клип немой), у `.bik` — дорожка самого `.bik` ([`crate::data::Assets::film_audio`]).
    pub fn from_film(
        source: crate::data::clip::ClipSource,
        assets: &crate::data::Assets,
        stem: &str,
    ) -> Self {
        let audio = if source.is_hd() {
            source.hd_audio().map(FilmAudio::Stream)
        } else {
            Some(FilmAudio::File(assets.film_audio(stem)))
        };
        Self::with_audio(Box::new(source), audio)
    }

    /// Карточка ошибки на месте ролика, чей файл не открылся. `stem` добавляется к локализованной строке как диагностический хвост порта (какой именно файл искать).
    pub fn error_card(message: String, stem: &str, font: Option<crate::model::font::Font>) -> Self {
        FilmClip {
            video: Box::new(NoFrames),
            audio: None,
            error: Some(FilmError {
                message: format!("{message}\n{stem}"),
                font,
            }),
        }
    }
}

/// Проигрывает очередь видеоклипов на весь экран. Любая клавиша или нажатие мыши пропускает текущий фильм.
pub struct FilmScene {
    pub(super) current: VideoWidget,
    pub(super) queue: VecDeque<FilmClip>,
    /// Дорожка ТЕКУЩЕГО клипа; режется при переходе к следующему (финал или скип).
    pub(super) audio: Option<muffle::StreamHandle>,
    /// Карточка ошибки ТЕКУЩЕГО клипа (файл не открылся) — рисуется вместо кадров.
    pub(super) error: Option<FilmError>,
    pub(super) next: Option<FilmNext>,
    /// (режим оверлея): плёнка доиграла — очередь исчерпана при пустом `next`. Ставится ТОЛЬКО в [`Self::advance`], потому что «очередь пуста» само по себе ничего не значит: у одиночного клипа она пуста с самого начала.
    pub(super) done: bool,
    /// Сколько кадров реально легло в `current` — диагностический шов «фильм ПОКАЗАН, а не просто открыт»: приёмка сюжетных роликов мерит именно ход кадров.
    pub(super) frames: u64,
}

pub(super) enum FilmNext {
    Ready(SceneNode),
    Deferred(Box<dyn FnOnce() -> SceneNode>),
}

/// На время ЛЮБОГО плейлиста роликов оригинал глушит весь ISound. {ДИЗ} `sub_46BCE0`: на входе в цикл проигрывателя `ISound::vt[13](0, 1)`, на выходе — `vt[13](0, 0)`; слот 13 = `muffle.dll:0x10016F10` берёт из массива групп (`mgr+0x10`: корень + 6 категорий) объект по id и ставит его контроллеру (`Muffle2::BufferCtrlImpl`, vtable-слот 3 `0x10019380`) собственное усиление 0.0f (мьют) / 1.0f (снять); применение (`0x100190A0` → `0x10019110` → `0x1001A620`) обходит ВСЕХ подчинённых контроллеров и пересчитывает их усиление от родителя — мьют КОРНЯ (id 0) каскадом глушит все шесть категорий. Дорожка самого ролика мимо ISound (у оригинала её играл Bink своим DirectSound-буфером); в порту она в корневой группе 0 и мьюта не слышит. Порт выражает каскад корня через готовый контракт [`muffle::Sound::set_group_muted`] по шести категориям 1..6.
pub(super) fn set_playlist_sound_cut(on: bool) {
    crate::sound_with(|sound| {
        for group in 1..muffle::mixer::GROUP_SLOTS {
            sound.set_group_muted(group, on);
        }
    });
}

impl FilmScene {
    /// Режим «оверлей» — плёнка без следующего экрана. У очереди из загрузки (`from_clips`/`from_clips_deferred`) конец списка означает `Switch(next)`; здесь следующего экрана нет вовсе, потому что владелец оверлея ([`MenuScene`] для видеотеки, [`GameScene`] для сюжетных `movie()`) — ЭТО ЖЕ сцена, куда проигрыватель возвращается. Оригинал устроен так же: `sub_46BCE0` крутит свой вложенный цикл ВНУТРИ вызова, не трогая ни один объект экрана, и по выходе управление продолжается в том же диалоге/уровне. Владелец тикает сцену сам и читает [`Self::is_done`].
    pub fn overlay(mut clips: Vec<FilmClip>) -> Self {
        assert!(!clips.is_empty(), "FilmScene requires at least one film");
        // Вход в плейлист глушит ISound (см. `set_playlist_sound_cut`).
        set_playlist_sound_cut(true);
        let first = clips.remove(0);
        Self {
            current: VideoWidget::new_letterboxed(
                first.video,
                (
                    0,
                    0,
                    crate::shell::SCREEN_WIDTH,
                    crate::shell::SCREEN_HEIGHT,
                ),
            ),
            audio: start_film_audio(first.audio),
            error: first.error,
            queue: clips.into(),
            next: None,
            done: false,
            frames: 0,
        }
    }

    pub fn from_clips(mut clips: Vec<FilmClip>, next: SceneNode) -> Self {
        assert!(!clips.is_empty(), "FilmScene requires at least one film");
        // Вход в плейлист глушит ISound (см. `set_playlist_sound_cut`).
        set_playlist_sound_cut(true);
        let first = clips.remove(0);
        Self {
            current: VideoWidget::new_letterboxed(
                first.video,
                (
                    0,
                    0,
                    crate::shell::SCREEN_WIDTH,
                    crate::shell::SCREEN_HEIGHT,
                ),
            ),
            audio: start_film_audio(first.audio),
            error: first.error,
            queue: clips.into(),
            next: Some(FilmNext::Ready(next)),
            done: false,
            frames: 0,
        }
    }

    /// Откладывает потенциально дорогую цель маршрута (например, подготовку уровня на CPU) до тех пор, пока все вступительные ролики не доиграли или не пропущены. Фабрика потребляется ровно один раз.
    pub fn from_clips_deferred<F>(mut clips: Vec<FilmClip>, next: F) -> Self
    where
        F: FnOnce() -> SceneNode + 'static,
    {
        assert!(!clips.is_empty(), "FilmScene requires at least one film");
        // Вход в плейлист глушит ISound (см. `set_playlist_sound_cut`).
        set_playlist_sound_cut(true);
        let first = clips.remove(0);
        Self {
            current: VideoWidget::new_letterboxed(
                first.video,
                (
                    0,
                    0,
                    crate::shell::SCREEN_WIDTH,
                    crate::shell::SCREEN_HEIGHT,
                ),
            ),
            audio: start_film_audio(first.audio),
            error: first.error,
            queue: clips.into(),
            next: Some(FilmNext::Deferred(Box::new(next))),
            done: false,
            frames: 0,
        }
    }

    /// Диагностический шов: играет ли дорожка текущего клипа.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn film_audio_playing(&self) -> bool {
        self.audio
            .as_ref()
            .map(muffle::StreamHandle::is_playing)
            .unwrap_or(false)
    }

    /// (только для [`Self::overlay`]): плёнка доиграла — очередь пуста, следующего экрана нет. Владелец оверлея читает это после [`Scene::tick`] и снимает оверлей, продолжая там, где его прервал `movie()`/`ok` видеотеки.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Сколько кадров легло в виджет. Приёмка сюжетных роликов мерит «фильм ПОКАЗАН (кадры пошли)» именно этим счётчиком, а не самим фактом конструктора.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn frames_shown(&self) -> u64 {
        self.frames
    }

    pub(super) fn advance(&mut self) -> SceneCmd {
        // Дорожка предыдущего клипа не переживает переход (≈ конец воспроизведения Bink); карточка ошибки — тоже (её несёт СВОЙ клип).
        self.audio = None;
        match self.queue.pop_front() {
            Some(clip) => {
                self.current = VideoWidget::new_letterboxed(
                    clip.video,
                    (
                        0,
                        0,
                        crate::shell::SCREEN_WIDTH,
                        crate::shell::SCREEN_HEIGHT,
                    ),
                );
                self.audio = start_film_audio(clip.audio);
                self.error = clip.error;
                SceneCmd::Redraw
            }
            None => {
                // Выход из плейлиста снимает мьют ДО построения маршрута: тема следующего экрана (MainMenu/уровень) заводится уже слышной.
                set_playlist_sound_cut(false);
                let Some(next) = self.next.take() else {
                    // Режим оверлея: следующего экрана нет, конец очереди — просто конец. Владелец увидит [`Self::is_done`] и продолжит сам (выход из вложенного цикла `sub_46BCE0`).
                    self.done = true;
                    return SceneCmd::Continue;
                };
                match next {
                    FilmNext::Ready(scene) => SceneCmd::Switch(scene),
                    FilmNext::Deferred(factory) => SceneCmd::Switch(factory()),
                }
            }
        }
    }
}

/// Завести дорожку клипа; файла или дорожки нет — клип немой (как петли меню оригинала).
pub(super) fn start_film_audio(audio: Option<FilmAudio>) -> Option<muffle::StreamHandle> {
    crate::sound_with(|sound| match audio? {
        FilmAudio::File(path) => sound.play_stream_once(&path),
        FilmAudio::Stream(stream) => sound.play_pcm_once("hd-film", stream),
    })
    .flatten()
}

impl Scene for FilmScene {
    fn tick(&mut self, dt: Duration, _ctx: &mut SceneCtx) -> SceneCmd {
        if self.current.tick(dt) {
            self.frames += 1;
        }
        if self.current.finished() {
            self.advance()
        } else {
            SceneCmd::Redraw
        }
    }

    fn on_event(&mut self, event: UiEvent, _ctx: &mut SceneCtx) -> SceneCmd {
        // Пропуск проверяет только Space и Esc (46C2CC/46C2D5), не произвольную клавишу; autorepeat и отпускания мимо. Space завершает текущий клип, Esc заканчивает всю очередь. МЫШЬ НЕ РАБОТАЕТ: вложенный цикл `sub_46BCE0` читает РОВНО два флага клавиатурного массива «удерживается» — `byte_70DCC1` (`0x70DC88 + 0x39` = Space) и `byte_70DC89` (`0x70DC88 + 0x01` = Esc); ни одного чтения мышиного снимка `0x70DA4x/5x/6x/7x` в теле цикла нет {ДИЗ по корпусу}. Прежнее «MouseDown → следующий клип» было изобретением порта.
        match event {
            UiEvent::Key {
                code: KeyCode::Space,
                state: UiElementState::Pressed,
                repeat: false,
            } => self.advance(),
            UiEvent::Key {
                code: KeyCode::Escape,
                state: UiElementState::Pressed,
                repeat: false,
            } => {
                // 46C2D5: Esc вычисляет последний индекс очереди — весь список заканчивается сразу, следующим кадром уходит следующий экран.
                self.queue.clear();
                self.advance()
            }
            _ => SceneCmd::Continue,
        }
    }

    /// HD-фильм ([`VideoWidget::film_canvas`]) выводит сам холст ([`skin_ui::window::canvas_viewport_scaled`]: множитель больше 1 вписывается во всё окно). Обычный ролик — холст 1:1 в пикселях окна по центру, без увеличения (решение владельца, {ОТСТ}: родные ролики 640×320…800×600 не растягиваются, пока их не перерисовали в большем размере). {ДИЗ `sub_4BD1C0`} оригинал кладёт кадр 1:1 в поверхность 800×600 ([`VideoWidget::new_letterboxed`]); окна больше у него не было. Окно меньше холста — вписывается вниз.
    fn presentation(&self) -> skin_ui::scene::CanvasPresentation {
        skin_ui::scene::CanvasPresentation::Native
    }

    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        // HD-фильм: готовый холст 4:3 с кадром в собственном разрешении; в окно он вписывается нецелым множителем.
        if let Some(canvas) = self.current.film_canvas() {
            return canvas.clone();
        }
        let mut canvas = Canvas::new(
            crate::core::consts::CANVAS_WIDTH,
            crate::core::consts::CANVAS_HEIGHT,
        );
        // Чёрная подложка ДО первого декодированного кадра: иначе холст был прозрачным, и владелец оверлея (меню/уровень) светил сквозь плёнку своим кадром, пока кодек не выдал первый кадр.
        canvas.fill(OPAQUE_BLACK);
        self.current.composite(&mut canvas);
        // Карточка ошибки — ПОВЕРХ подложки (кадров у клипа нет). Текст — той же парой «`.mlf`-шрифт + layout_paragraph», что у экрана загрузки; CP1251, как все шрифты движка. Шрифта нет (не загрузился) — карточка молчит: eprintln уже сказал вызывавший, молчание лучше паники.
        if let Some(error) = &self.error {
            if let Some(font) = &error.font {
                let bytes: Vec<u8> = error
                    .message
                    .chars()
                    .filter_map(mll_core::text::encode_cp1251)
                    .collect();
                let paragraph = crate::model::text::layout_paragraph(
                    font,
                    &bytes,
                    crate::model::text::HAlign::HCenter,
                    crate::model::text::VAlign::VCenter,
                    ERROR_CARD_WIDTH,
                    ERROR_CARD_HEIGHT,
                    ERROR_CARD_TAB_SIZE,
                );
                crate::shell::loading_screen::draw_paragraph(
                    &mut canvas,
                    font,
                    &paragraph,
                    ERROR_CARD_LEFT,
                    ERROR_CARD_TOP,
                    ERROR_CARD_HEIGHT as i32,
                    0,
                    ERROR_CARD_COLOR,
                );
            }
        }
        canvas
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}
