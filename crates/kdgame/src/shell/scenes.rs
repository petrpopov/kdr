//! Boot/menu scenes built on `skin_ui` + `video`.
use crate::core::boot::{next_menu, MenuAction, Transition};
use crate::core::config::{registry, registry_snapshot, SystemConfig};
use crate::core::menu::{Screen, Widget, WidgetKind};
use crate::level::scene::{DebugOptions, GameScene};
use crate::logic::saves;
use crate::logic::str_res::StringTable;
pub use crate::shell::assets::Assets;
use crate::shell::credits_roll::CreditsRoll;
use crate::shell::loading_screen::LoadingScene;
use crate::shell::options_screen::{OptionsMode, OptionsOutcome, OptionsScreenView};
use crate::shell::question_box::{Answer, QuestionBox};
use crate::shell::video_menu::{VideoMenuImpView, VideoOutcome};
use skin_ui::raster::Canvas;
use skin_ui::scene::{
    FrameSource, Scene, SceneCmd, SceneCtx, SceneNode, UiElementState, UiEvent, VideoWidget,
};
use skin_ui::widget::{Hotspot, HotspotImages, HotspotSounds, HotspotState, Rect};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use video::Openh264Source;
use winit::keyboard::KeyCode;

/// Имя блока `interface.seng` с темой ГЛАВНОГО МЕНЮ — `"MAINMENU"`
/// (`sounds/themes/nightcity.ogg`, `repeat`). Играется из [`MenuScene::open`]
/// ≙ `sub_47A8D0` (`[ДАН]` файл, `[ПСК 0x47A8D0]` вызов).
pub const MENU_THEME: &str = "MAINMENU";

/// Имя блока `interface.seng` с темой титров — `"CREDITS"` (`sounds/themes/title01.ogg`,
/// `repeat`). Играется на показе `CreditsMenu` ≙ `sub_477050(1)`.
pub const CREDITS_THEME: &str = "CREDITS";

/// Ключ вопроса выхода главного меню — `sub_4799F0` читает именно `mm_quit`
/// (а НЕ `mm_exitfromgame`, который несёт вопрос выхода игрового `OptionsDlg`,
/// [`crate::shell::options_screen::EXIT_QUESTION_KEY`]: два разных вопроса у двух разных
/// отправителей, и сводить их в один ключ — выдумка).
const MENU_EXIT_QUESTION_KEY: &str = "mm_quit";

/// Один клип проигрывателя: картинка + (опционально) дорожка.
///
/// У оригинала дорожку `.bik` играет сам Bink своим DirectSound-буфером, мимо
/// `ISound`; ремастер положил её рядом готовым `.ogg` (`Video/<stem>.ogg`), а конвейер
/// (`tools/transcode_videos.sh`) перегоняет её туда же. `audio` — ЛОГИЧЕСКИЙ путь для
/// `muffle::Sound::play_stream_once`; `None` — немой клип (у `binks-kdr/*.bik` дорожек 0,
/// петли меню через проигрыватель и не идут).
pub struct FilmClip {
    pub video: Box<dyn FrameSource>,
    pub audio: Option<String>,
    /// §A10 аудита (п. R4): карточка ошибки — файл ролика НЕ ОТКРЫЛСЯ. Оригинал бросает
    /// `CasusImprovisus` с локализованной строкой `mainmenu_no_film` (`sub_46BCE0`:
    /// `BinkOpen` (sub_4BD190) отказал → `sub_5230E0("mainmenu_no_film")` → throw —
    /// исключение движка, у порта падения нет по решению владельца). Порт показывает ЧЁРНЫЙ
    /// экран с той же строкой (`message`, уже локализованная вызывавшим — у `FilmScene` нет
    /// ни `str_res`, ни активов; шрифт передаётся тут же, `None` = карточка без текста,
    /// только eprintln вызывавшего) и держит её до Space/Esc — мышь по-прежнему не работает.
    /// Очередь идёт дальше обычным `advance`.
    pub error: Option<FilmError>,
}

/// Материалы карточки ошибки [`FilmClip::error`]: локализованная строка + шрифт, которым её
/// рисовать (тот же `.mlf`-механизм, что экран загрузки).
pub struct FilmError {
    pub message: String,
    pub font: Option<crate::model::font::Font>,
}

/// Источник-заглушка карточки ошибки: кадров НЕТ, конца НЕТ — очередь двигает только игрок.
struct NoFrames;
impl FrameSource for NoFrames {
    fn next_rgba(&mut self, _: Duration) -> Option<(&[u8], u32, u32)> {
        None
    }
    fn finished(&self) -> bool {
        false
    }
}

impl FilmClip {
    /// Обычный клип: видео + дорожка.
    pub fn playing(video: Box<dyn FrameSource>, audio: Option<String>) -> Self {
        FilmClip {
            video,
            audio,
            error: None,
        }
    }

    /// §A10: карточка ошибки на месте ролика, чей файл не открылся. `stem` добавляется к
    /// локализованной строке как диагностический хвост порта (какой именно файл искать).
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

/// Plays a queue of video clips full-screen. Any key or mouse press skips the current film.
pub struct FilmScene {
    current: VideoWidget,
    queue: VecDeque<FilmClip>,
    /// Дорожка ТЕКУЩЕГО клипа; режется при переходе к следующему (финал или скип).
    audio: Option<muffle::StreamHandle>,
    /// §A10: карточка ошибки ТЕКУЩЕГО клипа (файл не открылся) — рисуется вместо кадров.
    error: Option<FilmError>,
    next: Option<FilmNext>,
    /// (режим оверлея): плёнка доиграла — очередь исчерпана при пустом
    /// `next`. Ставится ТОЛЬКО в [`Self::advance`], потому что «очередь пуста» само по себе
    /// ничего не значит: у одиночного клипа она пуста с самого начала.
    done: bool,
    /// Сколько кадров реально легло в `current` — диагностический шов «фильм
    /// ПОКАЗАН, а не просто открыт»: приёмка сюжетных роликов мерит именно ход кадров.
    frames: u64,
}

enum FilmNext {
    Ready(SceneNode),
    Deferred(Box<dyn FnOnce() -> SceneNode>),
}

/// п.16 (вторая половина; docs/archive/audit/2026-09-28-port-vs-original-audit.md §A3):
/// на время ЛЮБОГО плейлиста роликов оригинал глушит весь ISound. [ДИЗ] `sub_46BCE0`: на
/// входе в цикл проигрывателя `ISound::vt[13](0, 1)`, на выходе — `vt[13](0, 0)`; слот 13 =
/// `muffle.dll:0x10016F10` берёт из массива групп (`mgr+0x10`: корень + 6 категорий) объект
/// по id и ставит его контроллеру (`Muffle2::BufferCtrlImpl`, vtable-слот 3 `0x10019380`)
/// собственное усиление 0.0f (мьют) / 1.0f (снять); применение (`0x100190A0` → `0x10019110`
/// → `0x1001A620`) обходит ВСЕХ подчинённых контроллеров и пересчитывает их усиление от
/// родителя — мьют КОРНЯ (id 0) каскадом глушит все шесть категорий. Дорожка самого ролика
/// мимо ISound (у оригинала её играл Bink своим DirectSound-буфером) — в порту она в
/// корневой группе 0 и мьюта не слышит. Порт выражает каскад корня через готовый контракт
/// [`muffle::Sound::set_group_muted`] по шести категориям 1..6.
fn set_playlist_sound_cut(on: bool) {
    muffle::Sound::with(|sound| {
        for group in 1..muffle::mixer::GROUP_SLOTS {
            sound.set_group_muted(group, on);
        }
    });
}

impl FilmScene {
    /// Режим «оверлей» — плёнка без следующего экрана. У очереди forcing
    /// из загрузки (`from_clips`/`from_clips_deferred`) конец списка означает `Switch(next)`;
    /// здесь следующего экрана нет вовсе, потому что владелец оверлея ([`MenuScene`] для
    /// видеотеки, [`GameScene`] для сюжетных `movie()`) — ЭТО ЖЕ сцена, куда проигрыватель
    /// возвращается. Оригинал устроен так же: `sub_46BCE0` крутит свой вложенный цикл
    /// ВНУТРИ вызова, не трогая ни один объект экрана, и по выходе управление продолжается
    /// в том же диалоге/уровне. Владелец тикает сцену сам и читает [`Self::is_done`].
    pub fn overlay(mut clips: Vec<FilmClip>) -> Self {
        assert!(!clips.is_empty(), "FilmScene requires at least one film");
        // п.16: вход в плейлист глушит ISound (см. `set_playlist_sound_cut`).
        set_playlist_sound_cut(true);
        let first = clips.remove(0);
        Self {
            current: VideoWidget::new_letterboxed(first.video, (0, 0, 800, 600)),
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
        // п.16: вход в плейлист глушит ISound (см. `set_playlist_sound_cut`).
        set_playlist_sound_cut(true);
        let first = clips.remove(0);
        Self {
            current: VideoWidget::new_letterboxed(first.video, (0, 0, 800, 600)),
            audio: start_film_audio(first.audio),
            error: first.error,
            queue: clips.into(),
            next: Some(FilmNext::Ready(next)),
            done: false,
            frames: 0,
        }
    }

    /// Defers a potentially expensive route target (such as CPU level preparation) until every
    /// intro film has completed or been skipped. The factory is consumed exactly once.
    pub fn from_clips_deferred<F>(mut clips: Vec<FilmClip>, next: F) -> Self
    where
        F: FnOnce() -> SceneNode + 'static,
    {
        assert!(!clips.is_empty(), "FilmScene requires at least one film");
        // п.16: вход в плейлист глушит ISound (см. `set_playlist_sound_cut`).
        set_playlist_sound_cut(true);
        let first = clips.remove(0);
        Self {
            current: VideoWidget::new_letterboxed(first.video, (0, 0, 800, 600)),
            audio: start_film_audio(first.audio),
            error: first.error,
            queue: clips.into(),
            next: Some(FilmNext::Deferred(Box::new(next))),
            done: false,
            frames: 0,
        }
    }

    /// Диагностический шов (класс KDR-93): играет ли дорожка текущего клипа.
    #[must_use]
    pub fn film_audio_playing(&self) -> bool {
        self.audio
            .as_ref()
            .map(muffle::StreamHandle::is_playing)
            .unwrap_or(false)
    }

    /// (только для [`Self::overlay`]): плёнка доиграла — очередь пуста,
    /// следующего экрана нет. Владелец оверлея читает это после [`Scene::tick`] и снимает
    /// оверлей, продолжая там, где его прервал `movie()`/`ok` видеотеки.
    #[must_use]
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// Сколько кадров легло в виджет. Приёмка сюжетных роликов мерит «фильм
    /// ПОКАЗАН (кадры пошли)» именно этим счётчиком, а не самим фактом конструктора.
    #[must_use]
    pub fn frames_shown(&self) -> u64 {
        self.frames
    }

    fn advance(&mut self) -> SceneCmd {
        // Дорожка предыдущего клипа не переживает переход (≈ конец воспроизведения Bink);
        // карточка ошибки — тоже (её несёт СВОЙ клип).
        self.audio = None;
        match self.queue.pop_front() {
            Some(clip) => {
                self.current = VideoWidget::new_letterboxed(clip.video, (0, 0, 800, 600));
                self.audio = start_film_audio(clip.audio);
                self.error = clip.error;
                SceneCmd::Redraw
            }
            None => {
                // п.16: выход из плейлиста снимает мьют ДО построения маршрута — тема
                // следующего экрана ( MainMenu/уровень) заводится уже слышной.
                set_playlist_sound_cut(false);
                let Some(next) = self.next.take() else {
                    // Режим оверлея: следующего экрана нет, конец очереди — просто конец.
                    // Владелец увидит [`Self::is_done`] и продолжит сам (выход из вложенного
                    // цикла `sub_46BCE0`).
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

/// Завести дорожку клипа; файла нет — клип немой (`.ogg` нет и у немых петлей оригинала).
fn start_film_audio(audio: Option<String>) -> Option<muffle::StreamHandle> {
    muffle::Sound::with(|sound| sound.play_stream_once(&audio?)).flatten()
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
        // Пропуск проверяет только Space и Esc (46C2CC/46C2D5), не произвольную
        // клавишу; autorepeat и отпускания мимо. Space завершает текущий клип, Esc
        // заканчивает всю очередь.
        // §A10 аудита (п. R2, 28.09): МЫШЬ НЕ РАБОТАЕТ — вложенный цикл `sub_46BCE0`
        // читает РОВНО два флага клавиатурного массива «удерживается»: `byte_70DCC1`
        // (`0x70DC88 + 0x39` = Space) и `byte_70DC89` (`0x70DC88 + 0x01` = Esc); ни одного
        // чтения мышиного снимка `0x70DA4x/5x/6x/7x` в теле цикла нет [ДИЗ по корпусу].
        // Прежнее «MouseDown → следующий клип» было изобретением порта и снято.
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
                // 46C2D5: Esc вычисляет последний индекс очереди — весь список
                // заканчивается сразу, следующим кадром уходит следующий экран.
                self.queue.clear();
                self.advance()
            }
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
        let mut canvas = Canvas::new(800, 600);
        // Чёрная подложка ДО первого декодированного кадра. До этой строки холст
        // был прозрачным, и владелец оверлея (меню/уровень) светил сквозь плёнку своим
        // кадром, пока кодек не выдал первый кадр.
        canvas.fill(0xFF00_0000);
        self.current.composite(&mut canvas);
        // §A10: карточка ошибки — ПОВЕРХ подложки (кадров у клипа нет). Текст — той же
        // парой «`.mlf`-шрифт + layout_paragraph», что экран загрузки; CP1251, как все
        // шрифты движка. Шрифта нет (не загрузился) — карточка молчит: eprintln уже сказал
        // вызывавший, молчание лучше паники.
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
                    640,
                    400,
                    4,
                );
                crate::shell::loading_screen::draw_paragraph(
                    &mut canvas,
                    font,
                    &paragraph,
                    80,
                    100,
                    400,
                    0,
                    0x00FF_6060,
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

/// One interactive menu screen. The whole menu graph lives inside the scene, so the outer winit
/// driver remains unaware of it. Like `MenuMgr` in the original, this holds no stack: exactly one
/// form is active and switching is `MenuMgr::SetActiveForm(name)` (`sub_47B240`).
pub struct MenuScene {
    assets: Rc<Assets>,
    /// `str_res.txt`, loaded once: the original resolves a widget's `tip` KEY into text at LOAD
    /// time (`sub_48C2B0` -> `sub_5230E0`), not when the tip is shown, so the menu does too.
    strings: StringTable,
    /// Name of the currently active form, ≙ `MenuMgr`'s active child. Doubles as the base name of
    /// its `Scripts/interface/<name>.txt` table -- that identity is the only thing the DATA fixes
    /// about the graph; which button leads where is code.
    active: String,
    background: Canvas,
    static_images: Vec<(Canvas, i32, i32)>,
    videos: Vec<VideoWidget>,
    hotspots: Vec<Hotspot<MenuAction>>,
    /// Имена живых кнопок, по одному на каждый [`Self::hotspots`] (параллельный список).
    /// `[ДАН]` имя виджета из `Scripts/interface/<форма>.txt` — то, чем `sub_476B40` сравнивает
    /// строку; сам [`Hotspot`] его не несёт, а headless-прогонщику (`kdr-harness`) нужно:
    /// клик «по кнопке с таким-то именем» вычисляется из этой пары. Пополняется ТОЛЬКО там же,
    /// где [`Self::hotspots`] — в [`Self::load_active`].
    hotspot_names: Vec<String>,
    /// W2: звуки состояний кнопок, по одному на каждый [`Self::hotspots`] (параллельный
    /// список, как [`Self::hotspot_names`]) ≙ три слота `WidgetSoundMgr` у кнопки. Пополняется
    /// и чистится ТОЛЬКО рядом с [`Self::hotspots`].
    hotspot_sounds: Vec<WidgetSounds>,
    /// W2 ≙ `WidgetSoundMgr::Player`: играть/стоп блоки `interface.seng` для кнопок этой
    /// формы. Журнал имён — диагностический шов тестов.
    widget_sounds: WidgetSoundPlayer,
    /// `OptionsScreen` is not a form: `sub_4757D0` builds it as a CHILD dialog of `OptionsMenu`
    /// (`operator new(0xA8)` -> `sub_47CCC0`, nested with `sub_45CDC0(this, child, 5)`), which is
    /// why `OptionsMenu.txt` holds nothing but a backdrop and five decorative rows. So it lives
    /// here, alongside the active form rather than instead of it, and exists only while
    /// `OptionsMenu` is the active form.
    options: Option<OptionsScreenView>,
    /// The SAME dialog as [`Self::options`] while `OptionsMenu` is not the active form. See
    /// [`Self::load_active`] for why it is parked rather than dropped, and
    /// [`crate::level::scene::GameScene::parked_options`] for why this is two fields and not an
    /// object plus a flag.
    parked_options: Option<OptionsScreenView>,
    /// Тот же узор, что и у [`Self::options`], и это НЕ совпадение: `VideoMenu` тоже не форма
    /// со списком, а подложка с дочерним диалогом. Ctor `sub_4758F0` кладёт в `+22`
    /// `sub_4759D0(operator new(0x8C))` — `VideoMenuImp` — и вкладывает его тем же швом
    /// `sub_45CDC0(this, child, 5)` `[ДИЗ]`. Своего кода у класса `VideoMenu` нет вовсе: 43 слота,
    /// единственный override — деструктор. Подробности — [`crate::shell::video_menu`].
    video: Option<VideoMenuImpView>,
    /// Тот же диалог, пока `VideoMenu` не активная форма — паркуется по той же причине, что и
    /// [`Self::parked_options`]: `MenuMgr::SetActiveForm` (`sub_47B240`) ищет форму по имени и
    /// строит только отсутствующую, так что построенный однажды ребёнок переживает каждый уход на
    /// `MainMenu` вместе со своей строкой выбора.
    parked_video: Option<VideoMenuImpView>,
    /// Прокрутка титров — состояние `CreditsMenu` и НИКАКОЙ другой формы: слот 37 переопределяет
    /// одна она (`sub_477230`, vtable `0x687A14`), у всех остальных там `Dialog`'s `sub_630B80`
    /// = `mov al,1 / ret` `[ДИЗ]`. Поэтому поле, а не общий тик: на `MainMenu` прокручивать нечего
    /// не потому, что «сдвиг равен нулю», а потому, что объекта нет.
    ///
    /// ⛔ В отличие от [`Self::options`], роль НЕ паркуется, и это не экономия: показ формы
    /// (`sub_477050`, слот 17 — то, что `MenuMgr::SetActiveForm` зовёт с `1`) заново кладёт в
    /// `a1[35]` текущее время, обнуляет `a1[36]` и ставит подложкой `tiles[0]`
    /// `[ВЫВ по псевдокоду sub_477050: `v6[36] = 0`, `v6[35] = dword_70D960`,
    /// `slot76(v6, *v15)`]`. ⇒ титры начинаются с начала при каждом заходе.
    credits: Option<CreditsRoll>,
    /// ≙ `sub_4799F0`: кнопка `exit` главного меню НЕ завершает процесс сама — она
    /// читает строку `mm_quit` и зовёт `sub_47A9C0` (QuestionBox), и только согласие ставит
    /// флаг выхода `[ДИЗ 479A59 call 47A9C0; 479A8A test esi,esi; 479A8C je; 479A93 mov eax+0xC,1]`.
    /// Прямой `SceneCmd::Quit` по клику был порт-упрощением. Пока вопрос открыт, он модален над
    /// всей формой — тот же строй, что у вопроса выхода игрового `OptionsDlg`
    /// (`GameScene::pump_ingame_menu`). Спросить нечем (нет `QuestionBox.txt`) — кнопка не
    /// делает ничего, как и у того выхода.
    question: Option<QuestionBox>,
    /// Картинки/гарнитуры вопроса — тот же атлас, которым уровень рисует свои интерфейсные
    /// листы: меню — CPU-хост без GPU-квадов, и [`QuestionBox::composite`] собирает кадр из
    /// этих ресурсов. Заполняется один раз при открытии вопроса
    /// ([`Self::open_exit_question`]), тем же догрузом, что `GameScene::ensure_picture`.
    question_resources: crate::level::ui::UiResources,
    mouse: (i32, i32),
    /// ⛔ Is the left button HELD right now — the flag `skin_ui::window`'s own driver keeps as
    /// `Driver::down` and feeds to `Hotspot::on_mouse` from `dispatch_move`.
    ///
    /// This scene had no such flag and passed a literal `false` on every move, which made every
    /// menu button in the shipped game unclickable: `Hotspot::on_mouse` derives the whole state
    /// from `(inside, down)`, so one pixel of hand tremor between press and release turned
    /// `Pressed` back into `Hover` and `on_release` fired nothing. `exit` included.
    mouse_down: bool,
    /// Двойной клик ЛКМ ≙ `0x70DA78`, который `CMouse` считает САМА (`sub_4AD130`, `case 12`).
    ///
    /// Живёт здесь, рядом с [`Self::mouse_down`], а не внутри диалога, ровно по устройству
    /// оригинала: снимок мыши один на всех потребителей, и флаг двойного клика в нём взводится
    /// один раз за нажатие. Правила и адреса — [`crate::shell::double_click`].
    double_click: crate::shell::double_click::DoubleClick,
    double_click_now: bool,
    /// Имя формы ДО текущей — «откуда уходим» для стопа темы титров
    /// (≙ `sub_477050(0)`, скрытие `CreditsMenu`). Роль [`Self::credits`] для этого
    /// не годится: на дереве без данных `CreditsRoll::open` даёт `None` и роль пуста,
    /// хотя форма титров была показана.
    previous_active: String,
    /// Полноэкранный проигрыватель, поднятый `ok`-строки видеотеки, ПОВЕРХ ЭТОЙ
    /// ЖЕ сцены (≡ [`Self::film_playing`]). Оригинал зовёт проигрыватель (`sub_46AF10` →
    /// вложенный цикл `sub_46BCE0`) из обработчика существующего диалога и возвращается
    /// В НЕГО: ни один объект меню не заменяется. Порт раньше строил на возврат НОВЫЙ
    /// `MenuScene("VideoMenu")` — терялись выбранная строка и паркованные диалоги и
    /// повторно исполнялся жизненный цикл музыки оболочки. Здесь же меню просто замерает
    /// на время плёнки, как оно замерает под вопросом выхода, — и продолжается тем же
    /// экземпляром.
    film: Option<FilmScene>,
    /// Экран списка сейвов — порт-эквивалент формы
    /// `LoadingMenu` (`47A1F0`, код 2). Таблицы `LoadingMenu.txt` в дереве нет (форма
    /// строится кодом), поэтому панель — тот же диалог [`OptionsScreenView`] в режиме 2
    /// ([`OptionsMode::LoadOnly`]: только `ok`/`cancel`, вкладки спрятаны, старт на панели
    /// сейвов) — тот же конструктор, что предполагает recon (`sub_475660` ≙ `sub_47CCC0`),
    /// поднятый НАД живой формой `GameMenu`: отказ/отмена возвращают в неё, а не в
    /// `MainMenu` (⟙ различение результата/возврата `47A4F0`).
    saveload: Option<OptionsScreenView>,
    /// Каталог сейвов `<игра>/saves` — откуда [`Self::refresh_saveload_rows`] читает строки
    /// списка. По умолчанию — рядом с корнем ассетов; тест подменяет швом
    /// [`Self::set_saves_dir`].
    saves_dir: PathBuf,
    /// (сток ВЗ): заметки о тихих отказах загрузки формы — нечитаемый `.txt` экрана,
    /// не открывшийся клип виджета-ролика. Каждая дублируется `eprintln!` (та же конвенция,
    /// что у `play_film`/`entry_film`), а хранение даёт тестам и живой диагностике ПРОЧЕСТЬ,
    /// что именно не загрузилось, вместо «чёрного экрана без объяснений».
    screen_notes: Vec<String>,
    /// W5g ≙ два амбиент-члена оболочки меню (`External+0x0C` noise.txt, `External+0x28`
    /// thunder.txt) и их тикер — слот 2 `External` (`sub_47A7A0` → `sub_47B430` на обоих).
    /// Грузится в [`MenuScene::open`] рядом с темой `MAINMENU` (у оригинала — те же первые
    /// строки ctor'а `sub_477860`), тикает в [`MenuScene::tick`]. Без данных — тишина.
    ambient: MenuAmbient,
}

/// (сток ВЗ): диагностика нечитаемой формы — и `eprintln!` (конвенция `play_film`),
/// и заметка в `MenuScene::screen_notes`, чтобы отказ можно было прочесть из теста/лога.
fn note_screen_unavailable(
    notes: &mut Vec<String>,
    name: &str,
    path: &std::path::Path,
    reason: &str,
) {
    let note = format!("kdr: экран {name}.txt ({}) {reason}", path.display());
    notes.push(note.clone());
    eprintln!("{note}");
}

/// Пустая проекция экрана `name` — то, чем [`MenuScene::load_active`] заменяет нечитаемую
/// форму. Поведение прежнее (волна 1 добавила только диагностику, не меняя рисунок).
fn empty_screen(name: &str) -> Screen {
    Screen::project(
        crate::logic::interface::Screen {
            name: name.to_owned(),
            sheet: Default::default(),
            image: None,
            widgets: Vec::new(),
            anchors: Vec::new(),
            applied_size: (
                crate::logic::interface::BASE_WIDTH,
                crate::logic::interface::BASE_HEIGHT,
            ),
        },
        None,
    )
}

impl MenuScene {
    /// ⛔ `_system_config` is accepted and **dropped**, and that is the point.
    ///
    /// Since B2b the one authority on settings is [`crate::core::config::registry`]
    /// (≙ `dword_70D90C`): the options screen writes there mid-session, so ANY snapshot taken
    /// before this call is stale by construction. This scene used to keep the argument in a field
    /// that nothing read — one line of "use the settings we were built with" away from starting a
    /// level on the values the player had just changed. Not keeping it is what makes that mistake
    /// impossible to write rather than merely wrong; [`Self::level_settings`] is the only settings
    /// source this scene has.
    ///
    /// The parameter itself stays because the two call sites that return here from a level
    /// ([`crate::level::scene::GameScene`]'s exit confirmation and its diagnostic screen) still
    /// carry their session's snapshot, and changing their signatures is a wider edit than this
    /// buys.
    pub fn open(assets: Rc<Assets>, screen: &str, _system_config: SystemConfig) -> Self {
        let strings = std::fs::read(assets.asset("scripts/logic/str_res.txt"))
            .ok()
            .and_then(|bytes| StringTable::parse("str_res.txt", &bytes).ok())
            .unwrap_or_default();
        // Каталог сейвов — до переезда `assets` в сцену.
        let saves_dir = assets.base.join("saves");
        let mut scene = Self {
            assets,
            strings,
            active: screen.to_owned(),
            background: Canvas::new(800, 600),
            static_images: Vec::new(),
            videos: Vec::new(),
            hotspots: Vec::new(),
            hotspot_names: Vec::new(),
            hotspot_sounds: Vec::new(),
            widget_sounds: WidgetSoundPlayer::default(),
            options: None,
            parked_options: None,
            video: None,
            parked_video: None,
            credits: None,
            question: None,
            question_resources: crate::level::ui::UiResources::new(),
            mouse: (0, 0),
            mouse_down: false,
            double_click: Default::default(),
            double_click_now: false,
            previous_active: String::new(),
            film: None,
            saves_dir,
            saveload: None,
            screen_notes: Vec::new(),
            ambient: MenuAmbient::silent(),
        };
        // W5g ≙ два `sub_478110` из ctor'а оболочки (`sub_477860`): noise.txt, затем
        // thunder.txt [ДИЗ 0x477893..0x4778b9]. Нечитаемый файл — пустой пул (тишина), как
        // у оригинала с нулём строк. Сид — время: CRT `rand()` оригинала глобален и где-то
        // засеян при старте [ВЫВ], порт сводит только РАСПРЕДЕЛЕНИЕ, не поток.
        scene.ambient = MenuAmbient::new(
            read_ambient_pool(&scene.assets, "Noise"),
            read_ambient_pool(&scene.assets, "Thunder"),
            ambient_seed(),
        );
        scene.load_active();
        // ≙ `sub_47A8D0` из конструктора оболочки меню (`sub_477860`):
        // сыграть блок `"MAINMENU"` из `interface.seng` (`sounds/themes/nightcity.ogg`,
        // `repeat`). Оригинал строит оболочку ЗАНОВО при каждом возврате в меню
        // (`sub_47A690` → `operator new` + `sub_477860`), а `MenuScene::open("MainMenu")`
        // зовётся ровно на тех же краях — boot (`app.rs::route_scene`) и выход с уровня
        // (`level/scene.rs`). Подформы тему не трогают: `MenuMgr+0x60` внутри жизни меню
        // никем не обнуляется. Без звуковой системы — тихий пропуск (`Sound::with` = None).
        if scene.active == "MainMenu" {
            muffle::Sound::with(|sound| {
                sound.play_theme(MENU_THEME);
            });
        }
        scene
    }

    /// W2, диагностический шов: последние блоки `interface.seng`, запущенные кнопками этой
    /// формы, в порядке запуска — тот же договор, что у `GameScene::debug_ui_log` (W1): на
    /// машине без звука журнал — единственное наблюдаемое.
    #[must_use]
    pub fn debug_widget_sounds_log(&self) -> &[String] {
        self.widget_sounds.played_log()
    }

    fn load_active(&mut self) {
        // `previous_active` ещё держит форму ДО переключения — «откуда уходим»
        // для стопа темы титров (см. нижнюю пару `play_theme`/`stop_theme`).
        let leaving_credits = self.previous_active == "CreditsMenu";
        let name = self.active.clone();
        // The tables are CP1251; reading them as UTF-8 fails outright on every screen carrying
        // Cyrillic, which used to leave the whole screen silently empty. Волна 1 (сток ВЗ):
        // отказ больше не молчит — и eprintln, и заметка в `screen_notes`; сама замена на
        // пустую форму — прежнее поведение.
        let screen_path = self.assets.screen_file(&name);
        let mut screen = match std::fs::read(&screen_path) {
            Ok(bytes) => match Screen::parse_bytes(&format!("{name}.txt"), &bytes) {
                Ok(screen) => screen,
                Err(error) => {
                    note_screen_unavailable(
                        &mut self.screen_notes,
                        &name,
                        &screen_path,
                        &format!("не парсится: {error}"),
                    );
                    empty_screen(&name)
                }
            },
            Err(error) => {
                note_screen_unavailable(
                    &mut self.screen_notes,
                    &name,
                    &screen_path,
                    &format!("не читается: {error}"),
                );
                empty_screen(&name)
            }
        };
        // ...and the tips become text right here, exactly where the loader resolves them.
        screen.model.resolve_tips(&self.strings);

        self.background = Canvas::new(800, 600);
        if let Some(background) = screen
            .background
            .as_deref()
            .and_then(|rel| load_tga(&self.assets.asset(rel)))
        {
            self.background.blit_opaque(&background, 0, 0);
        }

        self.static_images.clear();
        self.videos.clear();
        self.hotspots.clear();
        self.hotspot_names.clear();
        self.hotspot_sounds.clear();
        for widget in &screen.widgets {
            match &widget.kind {
                WidgetKind::Button { images, sounds } => {
                    if let Some(action) = action_for(&name, &widget.name) {
                        self.hotspots
                            .push(make_hotspot(&self.assets, widget, images, action));
                        self.hotspot_names.push(widget.name.clone());
                        // W2: реальные `button_sound_*` виджета вместо умолчания —
                        // параллельный список звуков состояний (см. [`WidgetSounds`]).
                        self.hotspot_sounds.push(WidgetSounds::from_columns(sounds));
                    } else if let Some(image) = load_tga(&self.assets.asset(&images[0])) {
                        self.static_images
                            .push((image, widget.region.x0, widget.region.y0));
                    }
                }
                WidgetKind::Video { clip, looping } => {
                    let clip_path = self.assets.clip(clip);
                    if let Some(source) = Openh264Source::open(&clip_path) {
                        self.videos.push(VideoWidget::new(
                            Box::new(source.looping(*looping)),
                            rect_tuple(widget),
                        ));
                    } else {
                        // (сток ВЗ): отсутствующий/не перекодированный клип виджета
                        // раньше молча пропускался; теперь тот же канал, что у `play_film`.
                        let note = format!(
                            "kdr: нет клипа {} ({}) -- виджет {} экрана {} без видео",
                            clip,
                            clip_path.display(),
                            widget.name,
                            name
                        );
                        self.screen_notes.push(note.clone());
                        eprintln!("{note}");
                    }
                }
                WidgetKind::Image { image } | WidgetKind::Link { image, .. } => {
                    if let Some(image) = load_tga(&self.assets.asset(image)) {
                        self.static_images
                            .push((image, widget.region.x0, widget.region.y0));
                    }
                }
                _ => {}
            }
        }

        // The settings dialog is a child of `OptionsMenu` and of nothing else -- see the field
        // doc. Mode 0 (`sub_47CCC0`'s own `setMode(0)`): tabs plus `ok`/`cancel`.
        //
        // ⛔ Built ONCE and parked when the player leaves, never rebuilt. `MenuMgr::SetActiveForm`
        // (`sub_47B240`) does not destroy anything: it looks the form up by name
        // (`sub_48A730` = find, and only build if absent) and calls its slot 68 with `1`. So the
        // `OptionsMenu` form -- and with it the child dialog `sub_4757D0` built inside it -- outlives
        // every trip back to `MainMenu`, and a slider the player dragged without pressing `ok` is
        // still where they left it when they come back. Rebuilding here discarded that.
        if name == "OptionsMenu" {
            if self.options.is_none() {
                self.options = match self.parked_options.take() {
                    Some(view) => Some(view),
                    None => {
                        let config = registry().lock().unwrap_or_else(|e| e.into_inner());
                        OptionsScreenView::open(&self.assets, OptionsMode::Options, &config)
                    }
                };
            }
        } else {
            self.parked_options = self.options.take().or(self.parked_options.take());
        }

        // Список роликов — ребёнок `VideoMenu` и ничьей больше, ровно как настройки выше.
        //
        // ⛔ Маска `game.movies` читается ОДИН РАЗ, на постройке: `sub_4759D0` зовёт `sub_40C790`
        // первым делом в конструкторе, и построенный диалог живёт вместе с формой `[ДИЗ]`. Значит
        // просмотренный только что ролик в уже открытом списке не появится — это поведение
        // оригинала, а не кэш, который забыли сбросить.
        if name == "VideoMenu" {
            if self.video.is_none() {
                self.video = match self.parked_video.take() {
                    Some(view) => Some(view),
                    None => {
                        let mask = registry()
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .int(crate::logic::movies::MOVIES_KEY);
                        VideoMenuImpView::open(&self.assets, &self.strings, mask)
                    }
                };
            }
        } else {
            self.parked_video = self.video.take().or(self.parked_video.take());
        }

        // Роль титров строится ровно на той форме, которая её переопределяет, и разбирается при
        // уходе с неё. Собирается ПОСЛЕ разбора таблицы, потому что берёт из неё коробку, шрифт,
        // цвет и выравнивание единственного виджета `content`.
        self.credits = (name == "CreditsMenu")
            .then(|| CreditsRoll::open(&self.assets, &screen.model))
            .flatten();

        // ≙ слот 17 `CreditsMenu` (`sub_477050`): показ формы (аргумент 1)
        // создаёт сессию и играет блок `"CREDITS"` из `interface.seng` (title01.ogg),
        // вытесняя MAINMENU (у muffle одна активная тема); скрытие (аргумент 0) сессию
        // уничтожает. MAINMENU при этом НЕ возобновляется — поле `MenuMgr+0x60` внутри
        // жизни меню никем не обнуляется, поэтому после титров меню молчит до следующей
        // перестройки оболочки `[ВЫВ по ДИЗ]`.
        if name == "CreditsMenu" {
            muffle::Sound::with(|sound| {
                sound.play_theme(CREDITS_THEME);
            });
        } else if leaving_credits {
            muffle::Sound::with(|sound| sound.stop_theme());
        }
        self.previous_active = name;
    }

    /// Feed one input event to the settings dialog, if it is open.
    ///
    /// `None` means "the dialog does not consume this event". Keys are among those, and that is
    /// FAITHFUL rather than a gap: `OptionsScreen`'s own tick is `Dialog`'s no-op `sub_630B80`
    /// (vtable `0x688344` slot 37) [ДИЗ], so no key closes the settings dialog in the original
    /// either -- see the `UiEvent::Key` arm of [`MenuScene::on_event`] for the whole measurement.
    /// A [`OptionsOutcome::Close`] becomes `act(Back)`: `OptionsMenu`
    /// has no exit logic of its own, `sub_479E10` unconditionally routes it back to `MainMenu`.
    fn pump_options(&mut self, event: UiEvent) -> Option<SceneCmd> {
        let outcome = match event {
            // ⛔ Both of these now take the registry too, and drop it before the outcome is matched,
            // for exactly the reason the two arms below spell out: `act(Back)` -> `load_active`
            // takes this same non-reentrant lock.
            UiEvent::MouseMove { x, y } => {
                let down = self.mouse_down;
                self.mouse = (x, y);
                let config = registry().lock().unwrap_or_else(|e| e.into_inner());
                let outcome = self.options.as_mut()?.on_mouse_move(x, y, down, &config);
                drop(config);
                outcome
            }
            // Alt-Tab with the button held: the release goes to the window that took the focus, so
            // the dialog has to be told the press is over or it stays drawn pressed for good.
            UiEvent::Focused(false) => {
                let (x, y) = self.mouse;
                let config = registry().lock().unwrap_or_else(|e| e.into_inner());
                let outcome = self.options.as_mut()?.on_focus_lost(x, y, &config);
                drop(config);
                outcome
            }
            // The mouse buttons carry no coordinates; the last move is the cursor position, exactly
            // as the hotspot path below already assumes.
            //
            // ⛔ Both arms drop the registry guard EXPLICITLY, rather than letting the arm's scope
            // end do it. `Mutex` is not reentrant, and the `match` on the outcome below can run
            // `act(Back)` -> `load_active`, which takes this very same lock. Today the guard is
            // already gone by then, but only by luck of layout: an edit that moved a `self.act(...)`
            // into one of these arms would deadlock at runtime instead of failing to compile.
            // `level::scene::pump_ingame_menu` drops its own guard the same way.
            UiEvent::MouseDown => {
                let (x, y) = self.mouse;
                let mut config = registry().lock().unwrap_or_else(|e| e.into_inner());
                let outcome = self.options.as_mut()?.on_mouse_down(x, y, &mut config);
                drop(config);
                outcome
            }
            UiEvent::MouseUp => {
                let (x, y) = self.mouse;
                let mut config = registry().lock().unwrap_or_else(|e| e.into_inner());
                let outcome = self.options.as_mut()?.on_mouse_up(x, y, &mut config);
                drop(config);
                outcome
            }
            _ => return None,
        };
        Some(match outcome {
            OptionsOutcome::Close => self.act(MenuAction::Back),
            OptionsOutcome::Redraw => SceneCmd::Redraw,
            // `exit` is a mode-1 button, and this dialog is built in mode 0 — `button_visible`
            // keeps it out of the hit test, so this arm is unreachable from the menu. It is not a
            // `todo!()`: the menu has no level to leave, so "do nothing" is the honest answer.
            // И `Load` сюда не доходит — это исход `ok` режима 2, окно конца игры
            // уровня; меню строит диалог в режиме 0. и новые исходы панели сейвов —
            // их хостом меню НЕ является (список сейвов главного меню живёт в [`Self::saveload`]).
            OptionsOutcome::Idle | OptionsOutcome::ConfirmExit | OptionsOutcome::Load => {
                SceneCmd::Continue
            }
            OptionsOutcome::SaveLoadOpened | OptionsOutcome::SaveSlot(_) => SceneCmd::Continue,
            OptionsOutcome::LoadSlot(_) => SceneCmd::Continue,
        })
    }

    /// Один вход окна, пока открыт экран списка сейвов
    /// ([`Self::saveload`], порт-эквивалент формы `LoadingMenu`). Модален над активной
    /// формой — её живые кнопки ввод не получают; `Esc` — возврат в `GameMenu`.
    fn pump_saveload(&mut self, event: UiEvent) -> Option<SceneCmd> {
        // `Esc` ≙ `47A4F0`-возврат: экран закрыт, активной осталась `GameMenu`.
        if let UiEvent::Key {
            code: KeyCode::Escape,
            state: UiElementState::Pressed,
            repeat: false,
        } = event
        {
            self.saveload = None;
            return Some(SceneCmd::Redraw);
        }
        let outcome = match event {
            UiEvent::MouseMove { x, y } => {
                self.mouse = (x, y);
                let down = self.mouse_down;
                let config = registry().lock().unwrap_or_else(|error| error.into_inner());
                let outcome = self.saveload.as_mut()?.on_mouse_move(x, y, down, &config);
                drop(config);
                outcome
            }
            UiEvent::Focused(false) => {
                let (x, y) = self.mouse;
                let config = registry().lock().unwrap_or_else(|error| error.into_inner());
                let outcome = self.saveload.as_mut()?.on_focus_lost(x, y, &config);
                drop(config);
                outcome
            }
            UiEvent::MouseDown => {
                let (x, y) = self.mouse;
                let mut config = registry().lock().unwrap_or_else(|error| error.into_inner());
                let outcome = self.saveload.as_mut()?.on_mouse_down(x, y, &mut config);
                drop(config);
                outcome
            }
            UiEvent::MouseUp => {
                let (x, y) = self.mouse;
                let mut config = registry().lock().unwrap_or_else(|error| error.into_inner());
                let outcome = self.saveload.as_mut()?.on_mouse_up(x, y, &mut config);
                drop(config);
                outcome
            }
            _ => return None,
        };
        Some(match outcome {
            // `cancel`/`Esc` — возврат в `GameMenu`: форма не менялась, экран просто снят.
            OptionsOutcome::Close => {
                self.saveload = None;
                SceneCmd::Redraw
            }
            // Панель открыта заново — строки перечитываются: файлы могли измениться.
            OptionsOutcome::SaveLoadOpened => {
                self.refresh_saveload_rows();
                SceneCmd::Redraw
            }
            // Стратегия записи главному меню недоступна (панель у него открыта в загрузке).
            OptionsOutcome::SaveSlot(_) => SceneCmd::Continue,
            // `ok` ≙ `47A4F0`-результат: читаем файл; отказ остаётся сообщением на экране,
            // успех уводит в загрузку уровня.
            OptionsOutcome::LoadSlot(slot) => self.load_from_slot(slot),
            OptionsOutcome::Redraw => SceneCmd::Redraw,
            OptionsOutcome::Idle | OptionsOutcome::ConfirmExit | OptionsOutcome::Load => {
                SceneCmd::Continue
            }
        })
    }

    /// Перечитать строки слотов в открытый экран. Отдельная функция — её зовут и при
    /// открытии ([`Self::act`]), и при возврате на панель после чужих операций.
    fn refresh_saveload_rows(&mut self) {
        if let Some(view) = self.saveload.as_mut() {
            let rows = saves::slot_rows(&self.saves_dir, &self.assets);
            view.refresh_save_slots(rows.to_vec());
        }
    }

    /// Загрузить выбранный слот: файл читается ЗДЕСЬ, чтобы отказ (`Wrong save version`-класс,
    /// мусор, пустой слот) остался СООБЩЕНИЕМ на экране загрузки — процесс жив, менеджер
    /// «различает результат/возврат» (`47A4F0`). Успех — смена сцены на [`LoadingScene`].
    fn load_from_slot(&mut self, slot: saves::SaveSlot) -> SceneCmd {
        let path = saves::slot_path(&self.saves_dir, slot);
        match saves::load_from_file(&path) {
            Ok(data) => {
                self.saveload = None;
                SceneCmd::Switch(LoadingScene::saved_node(
                    self.assets.clone(),
                    data,
                    DebugOptions::default(),
                    registry_snapshot(),
                ))
            }
            Err(error) => {
                if let Some(view) = self.saveload.as_mut() {
                    view.set_saveload_error(error.to_string());
                }
                SceneCmd::Redraw
            }
        }
    }

    /// Feed one input event to the film-list dialog, if it is open.
    ///
    /// `None` means "the dialog does not consume this event".
    ///
    /// В отличие от [`Self::pump_options`], клавиши сюда ВХОДЯТ, и это не вольность: слот 34
    /// (`onKey`) у `VideoMenuImp` СВОЙ (`sub_476E90`), тогда как `Dialog` держит там `sub_45CF30`
    /// `[ДИЗ vtables `0x687D24` слот 34 против `Dialog`'s `0x684F54`]`. Пять клавиш и их адреса
    /// разобраны в доке [`crate::shell::video_menu::VideoMenuImpView::on_key`].
    ///
    /// ⚠️ Это НЕ противоречит соседнему замечанию про `VideoMenu` в [`Self::on_event`]: там речь о
    /// слоте 37 (покадровый тик) самой ФОРМЫ, который у неё унаследованный и пустой.
    ///
    /// Ключ реестра диалог не трогает вовсе — ни на `ok`, ни на `cancel`, — поэтому, в отличие от
    /// настроек, замок`registry()` здесь не берётся ни разу.
    fn pump_video(&mut self, event: UiEvent) -> Option<SceneCmd> {
        let outcome = match event {
            UiEvent::MouseMove { x, y } => {
                let down = self.mouse_down;
                self.mouse = (x, y);
                self.video.as_mut()?.on_mouse_move(x, y, down)
            }
            UiEvent::MouseDown => {
                let (x, y) = self.mouse;
                let doubled = self.double_click_now;
                self.video.as_mut()?.on_mouse_down(x, y, doubled)
            }
            UiEvent::MouseUp => {
                let (x, y) = self.mouse;
                self.video.as_mut()?.on_mouse_up(x, y)
            }
            UiEvent::Focused(false) => {
                let (x, y) = self.mouse;
                self.video.as_mut()?.on_focus_lost(x, y)
            }
            // `repeat: false` — оригинал опрашивает массив ФРОНТА («нажата с прошлого опроса»,
            // `docs/audit/recon-keyboard-bindings.md` §1), так что одно физическое нажатие — одно
            // действие, сколько бы клавишу ни держали.
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat: false,
            } => self.video.as_mut()?.on_key(code),
            _ => return None,
        };
        Some(match outcome {
            // ≙ `VideoMenu::VMIObserver::slot1` (`sub_476E30`) = `form->slot7()->slot12(form)`,
            // который `sub_479E10` безусловно уводит на `MainMenu` — тот же край, что у титров.
            VideoOutcome::Close => self.act(MenuAction::Back),
            VideoOutcome::Redraw => SceneCmd::Redraw,
            VideoOutcome::Idle => SceneCmd::Continue,
            VideoOutcome::Play(file) => self.play_film(&file),
        })
    }

    /// ≙ `sub_46AF10(имя)`: поставить ролик в очередь проигрывателя и вернуться СЮДА ЖЕ.
    ///
    /// ⚠️ **Отступление порта, названное явно.** Оригинал играет шипнутый `.bik` через Bink; порт
    /// умеет только офлайн-перекодированные `.h264` рядом с ним (`Assets::film`). Для записей без
    /// перекодировки `ok` не делает ничего — вместо чёрного экрана на месте ролика. Это **дефект
    /// конвейера данных**, а не решение о поведении: появится `episode1.h264` — заиграет и он, без
    /// правки кода.
    ///
    /// Бит `game.movies` взводится ЗДЕСЬ, до всякой попытки открыть файл — ≙ верхний цикл
    /// `sub_46BCE0`, куда `sub_46AF10` входит первым делом
    /// ([`crate::logic::movies::mark_watched`]). Со стороны меню он и так уже стоял (иначе строки
    /// в списке не было бы), но пометка сидит в проигрывателе, а не в вызывающем, и порт держит
    /// её там же — тогда четвёртому месту проигрывания не придётся вспоминать про маску.
    ///
    /// **≙ `47B240` не заменяет объекты.** Оригинальный проигрыватель — вложенный цикл
    /// внутри вызова из ЖИВУЩЕГО диалога: по выходе управление продолжается в том же
    /// `VideoMenuImp` с той же строкой выбора. Порт раньше строил на возврат НОВЫЙ
    /// `MenuScene::open(.., "VideoMenu", ..)`: выбранная строка и паркованные дочерние диалоги
    /// терялись, а жизненный цикл музыки оболочки исполнялся заново. Теперь плёнка поднимается
    /// оверлеем ([`FilmScene::overlay`]) НАД этой сценой: [`Self::tick`] тикает только её,
    /// [`Self::on_event`] отдаёт ей весь ввод (политика TD-V01), [`Self::render`] кладёт её кадр
    /// поверх всего, а `load_active` не вызывается вовсе — ни строка, ни тема меню не трогаются.
    fn play_film(&mut self, file: &str) -> SceneCmd {
        crate::logic::movies::mark_watched([file]);
        let stem = file
            .strip_suffix(".bik")
            .or_else(|| file.strip_suffix(".BIK"))
            .unwrap_or(file);
        let Some(source) = Openh264Source::open(&self.assets.film(stem)) else {
            // §A10 (п. R4): оригинал бросает исключение `mainmenu_no_film`
            // (`sub_46BCE0` → `sub_5230E0` → CasusImprovisus); порт показывает карточку с той
            // же локализованной строкой и ждёт Space/Esc — не падение (решение владельца).
            eprintln!("kdr: нет перекодированного ролика для {file}");
            self.film = Some(FilmScene::overlay(vec![FilmClip::error_card(
                self.strings.get("mainmenu_no_film").to_owned(),
                stem,
                crate::shell::loading_screen::load_font(
                    &self.assets,
                    crate::shell::loading_screen::TITLE_FONT,
                ),
            )]));
            return SceneCmd::Redraw;
        };
        self.film = Some(FilmScene::overlay(vec![FilmClip::playing(
            Box::new(source),
            Some(self.assets.film_audio(stem)),
        )]));
        SceneCmd::Redraw
    }

    /// Шов headless-прогона: играет ли сейчас полноэкранный ролик видеотеки.
    /// Приёмка мерит им, что `ok` поднял оверлей, а не переключил сцену.
    #[must_use]
    pub fn film_playing(&self) -> bool {
        self.film.is_some()
    }

    /// (сток ВЗ): заметки о тихих отказах загрузки формы — нечитаемый `.txt` экрана,
    /// не открывшийся клип виджета-ролика. Пусто, пока ничего не отказало.
    #[must_use]
    pub fn screen_notes(&self) -> &[String] {
        &self.screen_notes
    }

    /// Шов headless-прогона: выбранная строка списка роликов — то, что обязан
    /// пережить проигрывание и возврат.
    #[must_use]
    pub fn film_list_selection(&self) -> Option<usize> {
        self.video.as_ref().map(VideoMenuImpView::selected)
    }

    /// The settings a starting level is loaded with: a **fresh** snapshot of
    /// [`crate::core::config::registry`] (≙ `dword_70D90C`), taken at the moment the player asks
    /// for a game.
    ///
    /// Never a clone kept from when this scene was built. The player reaches `new` through
    /// `MainMenu -> GameMenu`, and the options screen sits one step away on the same menu: a
    /// snapshot older than that click starts the level on settings the player has already changed.
    /// A named method rather than an inline call so the test below can measure exactly what the
    /// level is handed — a `SceneNode` is opaque even to its creator.
    fn level_settings(&self) -> SystemConfig {
        registry_snapshot()
    }

    /// ≙ `sub_477A90`, `0x477B4C..0x477BB8`: ролик `episode1.bik` перед входом в НОВУЮ игру.
    ///
    /// Ctor состояния `Internal` (переход «меню → игра») читает почтовый ящик
    /// `MenuMgr::ic_LoadLevelModifier`, и если запрошенный уровень совпал со стартовым
    /// (`stricmp` с глобалом, который `sub_478300` наполнил из `scripts/startlevel.txt`) — крутит
    /// `episode1.bik` через `sub_4028F0()` + `sub_46AF10("episode1.bik")`, и лишь ПОТОМ строит
    /// `GameScreen`/`LoadingScreen`. Отсюда и порядок здесь: ролик, затем [`LoadingScene`].
    /// Условие целиком разобрано в [`crate::logic::movies::plays_on_entering`].
    ///
    /// ⇒ переход между картами кампании (`GameScene::go_through_exit`) сюда не заходит вовсе, и
    /// ролика там нет — это устройство оригинала, а не упрощение порта.
    ///
    /// `sub_4028F0` — ленивый геттер синглтона `Interface` (`operator new(8)` -> `sub_46A720`,
    /// vtable `Interface::`vftable`` `0x6862DC`; поле объекта — пара `{0, 1.0f}`)
    /// `[ВЫВ по псевдокоду 0x4028F0/0x46A720]`. Наблюдаемого поведения у него нет — это «поднять
    /// видеоподсистему, если она ещё не поднята», — и переносить в порт из него нечего.
    ///
    /// ⚠️ **Дефект данных, а не кода:** `ls <KDR_GAME_DIR>/Video/`
    /// `[ДАН]` показывает `episode1.bik` (63.7 МБ) и НЕ показывает `episode1.h264` — офлайн
    /// перекодированы только три стартовые заставки. Пока файла нет, эта функция честно уходит на
    /// загрузку без ролика; появится `Video/episode1.h264` — ролик заиграет без правки кода.
    /// Подставлять на его место другой ролик нельзя.
    fn entry_film(&self, requested_level: &str, target: SceneNode) -> SceneNode {
        let Ok(start_level) = self.assets.start_level() else {
            return target;
        };
        if !crate::logic::movies::plays_on_entering(requested_level, &start_level) {
            return target;
        }
        // ≙ `sub_46AF10(имя)` -> `sub_46BCE0`: сперва пометка, потом открытие файла. Порядок
        // важен -- см. [`crate::logic::movies::mark_watched`], следствие 2.
        crate::logic::movies::mark_watched([crate::logic::movies::NEW_GAME_FILM]);
        let stem = crate::logic::movies::NEW_GAME_FILM
            .strip_suffix(".bik")
            .unwrap_or(crate::logic::movies::NEW_GAME_FILM);
        match Openh264Source::open(&self.assets.film(stem)) {
            Some(source) => SceneNode::Canvas(Box::new(FilmScene::from_clips(
                vec![FilmClip::playing(
                    Box::new(source),
                    Some(self.assets.film_audio(stem)),
                )],
                target,
            ))),
            None => {
                // ⛔ Документированный ДЕФЕКТ ДАННЫХ (см. док функции): `episode1.h264` в
                // поставке НЕТ, и показывать «Вставьте диск Б» на КАЖДОЙ новой игре до
                // появления перекодировки хуже молчаливого пропуска — оригинал этот файл
                // ИМЕЛ, его `mainmenu_no_film`-исключение стреляло по-настоящему
                // отсутствующему диску. Карточка ошибки §A10 живёт там, где отсутствие
                // ненормально: бут-заставки и видеотека.
                eprintln!(
                    "kdr: нет перекодированного ролика Video/{stem}.h264 -- новая игра начинается без него"
                );
                target
            }
        }
    }

    fn act(&mut self, action: MenuAction) -> SceneCmd {
        // ≙ `sub_4799F0`: `exit` сначала спрашивает — строка `mm_quit` уходит в
        // `sub_47A9C0` (QuestionBox), и только ненулевой ответ доходит до флага завершения.
        // Это перехват ДО `next_menu`, а не ветка `Transition::Quit`: сам переход больше не
        // срабатывает по клику, только по согласию (`Self::pump_exit_question`).
        if action == MenuAction::Exit {
            self.open_exit_question();
            return SceneCmd::Redraw;
        }
        // ≙ `47A1F0(new) → 5C28F0/5CAC80`: новая игра сбрасывает ЖИВЫЕ
        // состояния разобранной кампании — счётчики, квесты, одноразовые триггеры,
        // дневник, TaskDatabase, отношения скриптов. Оригинал обходит persistent-объекты
        // слотом 6 и чистит таблицы; порт наблюдаето-эквивалентно строит реестр заново
        // из тех же исходников (`reset` + ленивая загрузка в первом же `with`).
        // Обычный переход карты сюда НЕ попадает: кампания едет через `Incoming`
        // (D16/D17). Кошелёк и справочник сбрасываются самим переходом — новая игра
        // грузится БЕЗ `Incoming` (`50E530(0)`).
        if action == MenuAction::NewGame {
            crate::logic::pol::runtime::reset();
        }
        match next_menu(&self.active, action) {
            Transition::Goto(name) => {
                self.active = name.to_owned();
                self.load_active();
                SceneCmd::Redraw
            }
            Transition::Quit => SceneCmd::Quit,
            // Код 2 `GameMenu` — экран списка сейвов. Форма
            // поднимается НАД живой `GameMenu` (см. поле [`Self::saveload`]); строки слотов
            // перечитываются при каждом открытии — файлы могли измениться.
            Transition::LoadMenu => {
                let config = registry_snapshot();
                match OptionsScreenView::open(&self.assets, OptionsMode::LoadOnly, &config) {
                    Some(mut view) => {
                        let rows = saves::slot_rows(&self.saves_dir, &self.assets);
                        view.refresh_save_slots(rows.to_vec());
                        self.saveload = Some(view);
                        SceneCmd::Redraw
                    }
                    None => SceneCmd::Continue,
                }
            }
            Transition::IntoGame => {
                // ≙ состояние «меню -> игра» (`sub_630350`): пара «создать
                // `IThemeSession` … уничтожить» (`sub_557690`/`sub_59C900`) — остановить
                // текущую тему перед entry-роликом; level-тема заводится своей цепочкой
                // (`GameScene::start_level_music`). Без звуковой системы — тихий пропуск.
                muffle::Sound::with(|sound| sound.stop_theme());
                let system_config = self.level_settings();
                match GameScene::start_level(&self.assets) {
                    // Уровень грузит НЕ эта ветка, а [`LoadingScene`], в которую она переключает.
                    // Мы сидим внутри `on_event`, а загрузка обязана идти там, где есть поверхность
                    // для ручного Present'а (`skin_ui::scene::Presenter`) -- то есть на ближайшем
                    // тике уже переключённой сцены. Раньше здесь стоял прямой `GameScene::load_node`,
                    // и игрок смотрел на замерший кадр меню всю загрузку.
                    // ...а ПЕРЕД ней может встать ролик `episode1` — см. [`Self::entry_film`].
                    Ok(level) => {
                        let loading = LoadingScene::node(
                            self.assets.clone(),
                            &level,
                            DebugOptions::default(),
                            system_config,
                        );
                        SceneCmd::Switch(self.entry_film(&level, loading))
                    }
                    Err(error) => SceneCmd::Switch(GameScene::diagnostic_node(
                        self.assets.clone(),
                        error.to_string(),
                        system_config,
                    )),
                }
            }
            Transition::None => SceneCmd::Continue,
        }
    }
    /// Открыть вопрос выхода `mm_quit` и догрузить его картинки/гарнитуры в
    /// [`Self::question_resources`] — тем же догрузом, что `GameScene::ensure_picture`/
    /// `ensure_font` для своего вопроса. Нет `QuestionBox.txt` — вопроса нет, и кнопка
    /// «выход» не делает ничего: игрок, у которого нельзя спросить, не может быть вышел
    /// за спиной у собственного ответа (та же конвенция, что у `GameScene`-выхода и
    /// `gf_can_exit_level`).
    fn open_exit_question(&mut self) {
        self.question = QuestionBox::open(
            &self.assets,
            &self.strings,
            MENU_EXIT_QUESTION_KEY,
            (800, 600),
        );
        let Some(question) = self.question.as_ref() else {
            return;
        };
        let assets = question.assets();
        for picture in assets.pictures {
            if self.question_resources.picture(&picture).is_none() {
                if let Ok(image) = self.assets.texture_rgba(&picture) {
                    self.question_resources.insert_picture(&picture, image);
                }
            }
        }
        for face in assets.fonts {
            if self.question_resources.font(&face).is_none() {
                let path = self
                    .assets
                    .asset(&crate::model::font_mgr::FontMgr::path(&face));
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Ok(font) = crate::model::font::Font::parse(&face, &bytes) {
                        self.question_resources.insert_font(&face, font);
                    }
                }
            }
        }
    }

    /// Один вход окна, пока вопрос выхода открыт. `Some(cmd)` = событие съедено: вопрос
    /// модален, под ним нет живых кнопок — тот же строй, что `GameScene::pump_ingame_menu`
    /// для вопроса OptionsDlg. События окна (размер/фокус/закрытие) принадлежат окну и
    /// проходят насквозь; фокус-потеря уже сбросила нажатие кнопки вопроса в
    /// `Self::on_event`-защёлке выше.
    fn pump_exit_question(&mut self, event: UiEvent) -> Option<SceneCmd> {
        let answer = match event {
            UiEvent::MouseMove { x, y } => {
                self.mouse = (x, y);
                return Some(SceneCmd::Redraw);
            }
            UiEvent::MouseDown => {
                if let Some(question) = self.question.as_mut() {
                    question.on_mouse_down(self.mouse.0, self.mouse.1);
                }
                return Some(SceneCmd::Redraw);
            }
            UiEvent::MouseUp => self
                .question
                .as_mut()
                .map(|question| question.on_mouse_up(self.mouse.0, self.mouse.1))
                .unwrap_or(Answer::Pending),
            UiEvent::Key { .. } => self
                .question
                .as_mut()
                .map(|question| question.on_event(&event))
                .unwrap_or(Answer::Pending),
            UiEvent::Resized { .. }
            | UiEvent::ScaleFactorChanged { .. }
            | UiEvent::Focused(_)
            | UiEvent::Close
            | UiEvent::CursorPosition { .. } => return None,
            _ => return Some(SceneCmd::Redraw),
        };
        Some(match answer {
            // «да» ≙ `479A93 mov [eax+0xC],1` — только теперь флаг завершения ставится.
            Answer::Yes => {
                self.question = None;
                SceneCmd::Quit
            }
            Answer::No => {
                self.question = None;
                SceneCmd::Redraw
            }
            Answer::Pending => SceneCmd::Redraw,
        })
    }

    /// Шов headless-прогона: открыт ли вопрос выхода — клик по `exit` обязан поднять
    /// его ДО какого-либо `Quit`, и харнессу нужен способ это увидеть без окна.
    #[must_use]
    pub fn exit_question_pending(&self) -> bool {
        self.question.is_some()
    }

    /// Шов headless-прогона: какая форма активна сейчас — то самое имя, что несёт
    /// [`Self::active`] (≙ `MenuMgr`'s active child). «Ожидать меню N» снаружи иначе
    /// не ответить: [`SceneNode`] из [`SceneCmd::Switch`] тип не раскрывает.
    #[must_use]
    pub fn active_form(&self) -> &str {
        &self.active
    }

    /// Шов headless-прогона: живые кнопки активной формы — `(имя, прямоугольник листа
    /// 800×600)`. Прямоугольник — тот же [`Hotspot`]'овский, по которому настоящий клик
    /// срабатывает; клик «по имени» снаружи вычисляется из центра этой коробки.
    ///
    /// Пары собираются из параллельных списков [`Self::hotspots`]/[`Self::hotspot_names`],
    /// поэтому длина всегда совпадает; лишние имена (если бы списки разъехались) обрезаются
    /// молча — шов диагностический, не игровой.
    ///
    /// Сток-волна: если поверх формы открыт диалог настроек, к списку добавляются и ЕГО
    /// живые кнопки ([`OptionsScreenView::visible_buttons`]): диалог модален — ввод формы
    /// не получает, а пути из `OptionsMenu`, кроме его `cancel`/`ok`, нет (Esc диалог в
    /// оригинале не закрывает). Без дополнения headless-клик `cancel` не видел цели.
    #[must_use]
    pub fn buttons(&mut self) -> Vec<(String, [i32; 4])> {
        let mut out = self
            .hotspots
            .iter()
            .zip(&self.hotspot_names)
            .map(|(hotspot, name)| {
                let rect = &hotspot.rect;
                (name.clone(), [rect.l, rect.t, rect.r, rect.b])
            })
            .collect::<Vec<_>>();
        if let Some(options) = self.options.as_mut() {
            out.extend(options.visible_buttons(800, 600));
        }
        out
    }

    /// Шов headless-прогона: подменить каталог сейвов, из которого
    /// экран списка читает строки. Тестам — чтобы не писать в настоящий профиль игры.
    #[doc(hidden)]
    pub fn set_saves_dir(&mut self, dir: PathBuf) {
        self.saves_dir = dir;
    }

    /// Шов headless-прогона: поднят ли экран списка сейвов.
    #[doc(hidden)]
    #[must_use]
    pub fn saveload_open(&self) -> bool {
        self.saveload.is_some()
    }

    /// Шов headless-прогона: прямоугольник строки слота на открытом экране списка
    /// (холст 800×600) — то, куда рисуется `selection` и куда кликает игрок.
    #[doc(hidden)]
    pub fn save_slot_rect(&mut self, index: usize) -> Option<[i32; 4]> {
        self.saveload.as_mut()?.slot_row_rect(index, 800, 600)
    }

    /// Шов headless-прогона: прямоугольник видимой кнопки экрана списка (`ok`/`cancel`).
    #[doc(hidden)]
    pub fn saveload_button_rect(&mut self, name: &str) -> Option<[i32; 4]> {
        self.saveload.as_mut()?.visible_button_rect(name, 800, 600)
    }

    /// Шов headless-прогона: отказ последней операции на экране списка — то «сообщение»,
    /// которое обязан оставить битый файл или чужая версия.
    #[doc(hidden)]
    #[must_use]
    pub fn saveload_error(&self) -> Option<&str> {
        self.saveload
            .as_ref()
            .and_then(OptionsScreenView::saveload_error)
    }
}

impl Scene for MenuScene {
    fn tick(&mut self, dt: Duration, ctx: &mut SceneCtx) -> SceneCmd {
        // Пока идёт ролик, меню ЗАМЕРЛО — как под вложенным циклом `sub_46BCE0`:
        // ни титры, ни видео-декорации формы не тикают, тикает только плёнка. Кончилась —
        // оверлей снимается, и ЭТА ЖЕ сцена продолжается (никакой пересборки формы).
        if let Some(film) = self.film.as_mut() {
            film.tick(dt, ctx);
            if film.is_done() {
                self.film = None;
            }
            return SceneCmd::Redraw;
        }
        for video in &mut self.videos {
            video.tick(dt);
        }
        // W5g ≙ слот 2 `External` (`sub_47A7A0`): амбиент noise/thunder тикает тем же
        // кадром, что и форма (под плёнкой меню замерло — как под вложенным циклом
        // `sub_46BCE0`, кадровый насос оболочки не крутится).
        self.ambient.tick(dt, &mut self.widget_sounds);
        // Проводка слота 37: единственная форма, у которой он свой, получает свой покадровый шаг.
        if let Some(credits) = self.credits.as_mut() {
            credits.tick(dt);
        }
        SceneCmd::Redraw
    }

    fn on_event(&mut self, event: UiEvent, ctx: &mut SceneCtx) -> SceneCmd {
        // Ввод во время ролика читает ТОЛЬКО проигрыватель — та же политика
        // TD-V01 (Space/Esc/мышь), что у загрузочных роликов. Даже защёлки кнопок мыши
        // ниже не запускаются: вложенный цикл оригинала управление меню не выпускает.
        if let Some(film) = self.film.as_mut() {
            return film.on_event(event, ctx);
        }
        // The button edge is latched BEFORE the dialog or the hotspots see the event — one place
        // to get right, exactly as `GameScene::on_event` latches `held_mouse_buttons` ahead of its
        // own overlay guard. Every consumer below reads the flag; nobody re-derives it.
        match event {
            // Двойной клик считается ЗДЕСЬ и ровно один раз за нажатие -- как `CMouse` считает
            // его один раз на весь снимок `0x70DA40`, кто бы этот снимок потом ни читал.
            UiEvent::MouseDown => {
                self.mouse_down = true;
                let (x, y) = self.mouse;
                self.double_click_now = self.double_click.press(x, y, std::time::Instant::now());
            }
            UiEvent::MouseUp => self.mouse_down = false,
            // ⛔ Alt-Tab away with the button physically held. The matching `MouseUp` is delivered
            // to whatever window took the focus, so without this the flag stays true forever and
            // every button the cursor crosses afterwards draws pressed.
            UiEvent::Focused(false) => {
                self.mouse_down = false;
                let (x, y) = self.mouse;
                for hotspot in &mut self.hotspots {
                    hotspot.on_mouse(x, y, false);
                }
                // Нажатие, пережжённое Alt-Tab'ом, не должно ответить вопрос выхода
                // чужим отпусканием — тот же сброс, что у кнопок выше.
                if let Some(question) = self.question.as_mut() {
                    question.on_focus_lost();
                }
            }
            _ => {}
        }
        // Вопрос выхода модален над ВСЕЙ формой — события достаются ему
        // первому, раньше и настроек, и роликов: `sub_47A9C0` крутит свой цикл поверх
        // активной формы, и живых кнопок под ним нет. `UiEvent` больше не
        // `Copy` (новый вариант `Text(String)`), а насос может и съесть событие, и
        // пропустить его дальше форме — клон здесь дешевле перевода всех насосов на
        // ссылки (аллокацию носит только `Text`).
        if self.question.is_some() {
            if let Some(cmd) = self.pump_exit_question(event.clone()) {
                return cmd;
            }
        }
        // While the settings dialog is up it takes the mouse FIRST: it is the child form, drawn
        // over the backdrop, and the backdrop under it has no live buttons at all.
        if self.options.is_some() {
            if let Some(cmd) = self.pump_options(event.clone()) {
                return cmd;
            }
        }
        // Ровно та же очерёдность для списка роликов: дочерний диалог нарисован поверх подложки,
        // и живых кнопок под ним у формы нет — выход из него только через `cancel`/`Esc`.
        if self.video.is_some() {
            if let Some(cmd) = self.pump_video(event.clone()) {
                return cmd;
            }
        }
        // Экран списка сейвов — поверх формы, её кнопки ввода не видят.
        if self.saveload.is_some() {
            if let Some(cmd) = self.pump_saveload(event.clone()) {
                return cmd;
            }
        }
        match event {
            UiEvent::MouseMove { x, y } => {
                self.mouse = (x, y);
                // ⛔ `self.mouse_down`, never a literal `false`: see the field's own doc. A move
                // that lies about the button un-presses whatever the player is holding, and the
                // release then fires nothing at all.
                for (index, hotspot) in self.hotspots.iter_mut().enumerate() {
                    let previous = hotspot.state;
                    let effects = hotspot.on_mouse(x, y, self.mouse_down);
                    // W2 ≙ веткам A/B `sub_4BD3E0` и уходу `sub_4BD5F0`: звук перехода.
                    // `get`, не `zip`: параллельный список короче — кнопка без колонок молчит,
                    // но НАСОС от этого не умирает.
                    let silent = WidgetSounds::default();
                    let sounds = self.hotspot_sounds.get(index).unwrap_or(&silent);
                    for name in widget_mouse_sounds(
                        sounds,
                        previous,
                        hotspot.rect.contains(x, y),
                        self.mouse_down,
                    ) {
                        self.widget_sounds.play(name);
                    }
                    if effects.play_over {
                        if let Some(path) = &hotspot.sounds.mouse_over {
                            ctx.sound.play_hover(path);
                        }
                    }
                }
                SceneCmd::Redraw
            }
            UiEvent::MouseDown => {
                let (x, y) = self.mouse;
                for (index, hotspot) in self.hotspots.iter_mut().enumerate() {
                    let previous = hotspot.state;
                    hotspot.on_mouse(x, y, true);
                    let silent = WidgetSounds::default();
                    let sounds = self.hotspot_sounds.get(index).unwrap_or(&silent);
                    for name in
                        widget_mouse_sounds(sounds, previous, hotspot.rect.contains(x, y), true)
                    {
                        self.widget_sounds.play(name);
                    }
                }
                SceneCmd::Redraw
            }
            UiEvent::MouseUp => {
                let mut fired = None;
                for (index, hotspot) in self.hotspots.iter_mut().enumerate() {
                    let effects = hotspot.on_release(self.mouse.0, self.mouse.1);
                    if effects.play_click {
                        // W2 ≙ ветка C `sub_4BD3E0`: клик играет слот normal.
                        let silent = WidgetSounds::default();
                        let sounds = self.hotspot_sounds.get(index).unwrap_or(&silent);
                        if let Some(name) = widget_release_sound(sounds, true) {
                            self.widget_sounds.play(name);
                        }
                        if let Some(path) = &hotspot.sounds.mouse_click {
                            ctx.sound.play_oneshot(path);
                        }
                    }
                    if effects.fire {
                        fired = Some(hotspot.action);
                    }
                }
                fired.map_or(SceneCmd::Redraw, |action| self.act(action))
            }
            // The shell menu's keyboard, RECONSTRUCTED (recon 2026-08-14, evidence below) --
            // it used to be "any key means back on any sub-form", a port invention that let
            // `Cmd`/`Shift`/`Alt`/`Ctrl` slam the settings screen shut (owner's live run).
            //
            // Slot 37 is the forms' per-frame tick, and on `MainMenu`, `GameMenu`, `VideoMenu`,
            // `OptionsMenu`, `LoadingMenu` AND the `OptionsScreen` dialog it is `Dialog`'s
            // inherited `sub_630B80` = `mov al,1 / ret`, a pure no-op [ДИЗ, `vtables.tsv` rows
            // `0x687804`/`0x6878B4`/`0x687964`/`0x687AC4`/`0x687B74`/`0x688344` slot 37, body
            // disassembled at `0x630B80`]. ⇒ on every one of those forms the keyboard does
            // NOTHING AT ALL, `Escape` included.
            //
            // `CreditsMenu` is the single form that overrides slot 37 (`sub_477230`, vtable
            // `0x687A14`) and the only menu form that reads the keyboard [ДИЗ,
            // `0x477242..0x47727D`]: it compares five globals -- mouse (`0x70DA58`), NUMPAD
            // ENTER (`0x70DC24`), RETURN (`0x70DBA4`), ESCAPE (`0x70DB89`) and SPACE
            // (`0x70DBC1`) -- and ANY of them jumps to `0x477352`, which is
            // `this->slot7()->slot12(this)`, i.e. the "this form finished" edge that
            // `sub_479E10` unconditionally routes back to `MainMenu`
            // That is exactly why the shipped
            // `CreditsMenu.txt` declares no buttons -- see the test below.
            //
            // ⛔ No "some key was pressed" scan exists anywhere in the engine: every reader of
            // the 256-byte state array indexes a NAMED DIK code [ДИЗ, exhaustive grep of
            // `byte_70DB88` over the corpus -- the only indexed accesses are `sub_56A420`'s
            // `alternate-sit-key` pairs and `sub_471CC0`'s read-and-eat helper].
            //
            // `repeat: false` because the original polls an EDGE array ("pressed since the last
            // poll", `docs/audit/recon-keyboard-bindings.md` §1), so one physical press is one
            // action however long the key is held.
            UiEvent::Key {
                code,
                state: UiElementState::Pressed,
                repeat: false,
            } if self.active == "CreditsMenu"
                && matches!(
                    code,
                    KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space
                ) =>
            {
                self.act(MenuAction::Back)
            }
            _ => SceneCmd::Continue,
        }
    }

    fn render(&mut self, ctx: &mut SceneCtx) -> Canvas {
        let mut canvas = Canvas::new(800, 600);
        // Фон — такая же 2D-картинка с ключом, как всё остальное (`OptionsScreen/frame.tga` держит
        // 1298 голубых пикселей по краю рамки), поэтому он кладётся ПО АЛЬФЕ на очищенный кадр, а
        // не копированием. `blit_opaque` протащил бы голубой прямо в кадр: он не смотрит альфу.
        // Чёрный — то, что у оригинала лежит в бэкбуфере под экраном меню.
        canvas.fill(0xFF00_0000);
        canvas.blit_alpha(&self.background, 0, 0);
        // Плитка титров — подложка формы (`a1[6]`, слот 19), то есть ложится сразу за фоном
        // таблицы; у `CreditsMenu.txt` своего фона нет вовсе, так что под ней только чёрный.
        if let Some(credits) = self.credits.as_mut() {
            credits.render(&self.assets, &mut canvas);
        }
        for (image, x, y) in &self.static_images {
            canvas.blit_alpha(image, *x, *y);
        }
        for video in &self.videos {
            video.composite(&mut canvas);
        }
        for hotspot in &self.hotspots {
            if let Some(image) = hotspot.image() {
                canvas.blit_alpha(image, hotspot.rect.l, hotspot.rect.t);
            }
        }
        // The child dialog goes on last, over its parent's backdrop.
        if let Some(options) = &self.options {
            options.render(&mut canvas);
        }
        if let Some(video) = &self.video {
            video.render(&mut canvas);
        }
        // Экран списка сейвов — над формой, под вопросом выхода.
        if let Some(saveload) = &self.saveload {
            saveload.render(&mut canvas);
        }
        // Вопрос выхода — последним, поверх всего: он модальный ребёнок
        // (`sub_47A9C0`), и под ним ничего не нажимается и не рисуется поверх.
        if let Some(question) = &self.question {
            question.composite(&self.question_resources, &mut canvas);
        }
        // Кадр ролика — поверх ВСЕГО, непрозрачным листом на весь холст: Bink
        // оригинала рисуется своим кодом поверх всего экрана. (Ролик непрозрачен целиком —
        // [`FilmScene::render`] заливает чёрным до первого декодированного кадра.)
        if let Some(film) = self.film.as_mut() {
            let frame = film.render(ctx);
            canvas.blit_opaque(&frame, 0, 0);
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

/// A form's button-name -> action mapper, ≙ the original's per-form slot 41: `sub_476B40` for
/// `MainMenu` (whose `strcmp` literals fix the spelling of every name below -- the compared string
/// is `"cinematic"`, singular, so no plural alias belongs here), `sub_4769C0` for `GameMenu`.
///
/// A `None` here makes the widget a static picture, so every button the original keeps LIVE must
/// map -- including `multiplayer`/`training`, which lead nowhere yet still highlight and, in the
/// original, click. Since W2 they also SOUND: the per-widget `button_sound_*` columns ride the
/// parallel [`MenuScene::hotspot_sounds`] list (the `HotspotSounds::default()` inside
/// [`make_hotspot`] belongs to skin_ui's wav-path contract, which the menu shell does not use).
/// See [`next_menu`] and `docs/audit/recon-menu-graph.md`.
fn action_for(screen: &str, name: &str) -> Option<MenuAction> {
    match screen {
        "MainMenu" => Some(match name {
            "game" => MenuAction::Game,
            "options" => MenuAction::Options,
            "cinematic" => MenuAction::Cinematic,
            "credits" => MenuAction::Credits,
            "exit" => MenuAction::Exit,
            _ => return None,
        }),
        "GameMenu" => Some(match name {
            "new" => MenuAction::NewGame,
            "load" => MenuAction::Load,
            "multiplayer" => MenuAction::Multiplayer,
            "training" => MenuAction::Training,
            "back" => MenuAction::Back,
            _ => return None,
        }),
        // `OptionsMenu` has NO live buttons at all. Its five `widget` rows are decoration --
        // and the art they carry is another menu's (`video`/`audio`/`gameplay`/`system`/`back`
        // under the names `game`/`options`/`cinematics`/`credits`/`exit`), which is how obvious it
        // is that nobody meant them to be clicked. The way out is `ok`/`cancel` on the child
        // `OptionsScreen` dialog. Mapping them to `None` demotes each to a static picture, exactly
        // as `sub_48C1E0` creates them (disabled).
        "OptionsMenu" => None,
        _ => matches!(name, "exit" | "back").then_some(MenuAction::Back),
    }
}

fn rect_tuple(widget: &Widget) -> (i32, i32, i32, i32) {
    (
        widget.region.x0,
        widget.region.y0,
        widget.region.x1,
        widget.region.y1,
    )
}

/// Картинки меню — 2D-картинки движка, значит грузятся С КЛЮЧОМ ПРОЗРАЧНОСТИ.
///
/// [`skin_ui::tga::SOURCE_COLOR_KEY`] держит доказательство: оригинал вешает на каждую такую
/// поверхность `DDCKEY_SRCBLT` с голубым, собранным из масок формата экрана (`0x4BCA70`). Без
/// этого кнопка «ВИДЕО» приезжает сплошным голубым прямоугольником — у неё 1698 из 2650 пикселей
/// ключевые.
fn load_tga(path: &std::path::Path) -> Option<Canvas> {
    skin_ui::tga::decode_picture(&std::fs::read(path).ok()?).ok()
}

// -- Звуки кнопок меню ≙ WidgetSoundMgr --------------------------------------------------------
//
// Разведка R2a (спека script-coverage W2, копия /tmp/kdr_w2.exe, idalib):
//
// * Конструктор кнопки `sub_48AF60` кладёт три звука в слоты через `sub_4BD680`:
//   слот 0 = `button_sound_normal`, слот 2 = `button_sound_selected`, слот 1 =
//   `button_sound_pushed` [ДИЗ 0x48AF60]; тот же порядок, что у картинок `sub_4BD660`.
//   `static` (`sub_48BA10`) несёт один `static_sound_click` тем же менеджером.
// * Менеджер — синглтон `dword_70D8D8` с ОДНИМ общим `Player` [ДИЗ 0x48C830];
//   `Player` vt[1] = `sub_48CE90` (играть блок .seng по имени через Muffle
//   `createEmitter`, слот +12), vt[2] = `sub_48D110` (стоп без фейда).
// * Маппинг событий → слотов, мышиный обработчик кнопки [ДИЗ 0x4BD3E0, все три ветки
//   прочитаны целиком]:
//   * ветка A: указатель над кнопкой, состояние было `Normal` → звук слота
//     **selected**, БЕЗ проверки кнопки мыши (вход с зажатой кнопкой звучит и
//     selected, и pushed — обе ветки подряд);
//   * ветка B: кнопка мыши зажата и состояние ещё не `Pushed` → звук слота **pushed**;
//   * ветка C: событие клика при состоянии `Pushed` → звук слота **normal**, переход в
//     `Selected` и ЗАПУСК действия (через слот 7 → слот 12 ребёнка).
// * Уход курсора `sub_4BD5F0` [ДИЗ]: был `Pushed` → звук слота **normal**, затем
//   `Normal`; был `Selected` → молча в `Normal`.
// * `Disabled` молчит всегда: `sub_4BD3E0` выходит по `this[93] != 0` до всех веток.
// * Пустая колонка → слот хранит NULL и не звучит (проверка нуля в самом плеере).

/// Три звуковых слота кнопки ≙ `Button+0x50/+0x54/+0x58`. Индексация по [`ButtonState`]
/// (normal=0/pushed=1/selected=2), НЕ по порядку колонок листа.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WidgetSounds {
    pub normal: String,
    pub pushed: String,
    pub selected: String,
}

impl WidgetSounds {
    /// Из колонок проекции (`WidgetKind::Button::sounds`, порядок normal/selected/pushed).
    pub(crate) fn from_columns(columns: &[String; 3]) -> Self {
        Self {
            normal: columns[0].clone(),
            selected: columns[1].clone(),
            pushed: columns[2].clone(),
        }
    }
}

/// Какие звуки играет одно событие мыши над кнопкой ≙ веткам A/B `sub_4BD3E0` и уходу
/// `sub_4BD5F0` (см. таблицу выше). Возвращает имена блоков .seng в порядке веток:
/// вход с зажатой кнопкой звучит как `selected`, затем `pushed`.
pub(crate) fn widget_mouse_sounds(
    sounds: &WidgetSounds,
    previous: HotspotState,
    inside: bool,
    down: bool,
) -> Vec<&str> {
    let mut names = Vec::new();
    if previous == HotspotState::Disabled {
        return names;
    }
    if !inside {
        // Уход курсора [ДИЗ 0x4BD5F0]: из `Pushed` — normal, из `Selected` — молча.
        if previous == HotspotState::Pressed && !sounds.normal.is_empty() {
            names.push(sounds.normal.as_str());
        }
        return names;
    }
    // Ветка A [ДИЗ 0x4BD3E0]: без проверки кнопки мыши.
    if previous == HotspotState::Normal && !sounds.selected.is_empty() {
        names.push(sounds.selected.as_str());
    }
    // Ветка B: только на входе в `Pushed`.
    if down && previous != HotspotState::Pressed && !sounds.pushed.is_empty() {
        names.push(sounds.pushed.as_str());
    }
    names
}

/// Звук клика ≙ ветке C `sub_4BD3E0`: клик после нажатия играет слот **normal** —
/// «нормальное» состояние и есть звучок отпускания. Отпускание мимо кнопки молчит:
/// событие клика доставляется только той кнопке, которую жали.
pub(crate) fn widget_release_sound(sounds: &WidgetSounds, clicked: bool) -> Option<&str> {
    (clicked && !sounds.normal.is_empty()).then_some(sounds.normal.as_str())
}

/// Длина диагностического хвоста [`WidgetSoundPlayer::played_log`] — тот же лимит, что у
/// `SoundBridge::ui_log` W1.
const WIDGET_SOUND_LOG_LIMIT: usize = 32;

/// ≙ `WidgetSoundMgr::Player` (общий игрок синглтона `dword_70D8D8` [ДИЗ 0x48C830]):
/// играть блок `.seng` по имени — vt[1] `sub_48CE90` (Muffle `createEmitter`, слот +12).
/// (vt[2] `sub_48D110` — стоп без фейда — вызова в порте не имеет: у оригинала общий
/// игрок не останавливается при смене форм, и стопа на этих краях тоже нет.) Голоса 2D —
/// блоки interface.seng несут `no3D`, позиция не задаётся. Эмиттер паркуется до конца
/// голоса (у оригинала ссылку бросают сразу после `play()`, у muffle эмиттер владеет
/// голосом — приём `SoundBridge::play_ui_oneshot` W1). Отсутствующий wav — лог-мисс
/// внутри muffle (`file not found`) и `None`: не падение, `console.wav` в поставке нет.
/// Журнал имён ведётся и без звуковой системы — безголовые тесты меряют его, а не звук.
#[derive(Default)]
pub(crate) struct WidgetSoundPlayer {
    parked: Vec<muffle::Emitter>,
    played: Vec<String>,
}

impl WidgetSoundPlayer {
    /// vt[1] `sub_48CE90`: играть блок по имени. Пустое имя — пустая колонка, молчим.
    pub(crate) fn play(&mut self, name: &str) {
        if name.is_empty() {
            return;
        }
        self.play_parked(|sound| {
            sound.create_emitter(name).map(|mut emitter| {
                emitter.play();
                emitter
            })
        });
        self.log_played(name);
    }

    /// W5g ≙ `WidgetSoundMgr::Sample` (ctor `sub_48C5C0`, вызов `sub_48CAC0(файл, "COMMON",
    /// 1.0f)` из читателя амбиента `sub_478110` [ДИЗ 0x478222..0x478245]): сэмпл амбиента —
    /// это ПАРА (файл, блок `COMMON` из `interface.seng`). Блок несёт свойства голоса
    /// (`no3D`), файл — сам звук; в порте эта пара — [`muffle::Sound::create_emitter_variant`]
    /// с блоком `COMMON` и файлом-вариантом. Эмиттер паркуется до конца голоса, как у W1/W2.
    pub(crate) fn play_ambient(&mut self, file: &str) {
        if file.is_empty() {
            return;
        }
        self.play_parked(|sound| {
            sound
                .create_emitter_variant(AMBIENT_BLOCK, file)
                .map(|mut emitter| {
                    emitter.play();
                    emitter
                })
        });
        self.log_played(file);
    }

    /// Общий хвост `play`/`play_ambient`: завести голос, если звук поднят, и припарковать
    /// эмиттер до конца голоса.
    fn play_parked(&mut self, spawn: impl FnOnce(&mut muffle::Sound) -> Option<muffle::Emitter>) {
        self.parked.retain(muffle::Emitter::is_playing);
        if let Some(emitter) = muffle::Sound::with(spawn).flatten() {
            self.parked.push(emitter);
        }
    }

    fn log_played(&mut self, name: &str) {
        if self.played.len() == WIDGET_SOUND_LOG_LIMIT {
            self.played.remove(0);
        }
        self.played.push(name.to_owned());
    }

    /// Последние сыгранные имена блоков в порядке запуска — диагностический шов.
    pub(crate) fn played_log(&self) -> &[String] {
        &self.played
    }
}

// -- Амбиент главного меню ≙ External+0x0C/+0x28 (noise.txt / thunder.txt) ----------------------
//
// Разведка R5g (спека script-coverage W5g, копия /tmp/kdr_w5c.exe, idalib; все адреса — [ДИЗ],
// инструкции перечитаны сырым дизассемблером):
//
// * Конструктор оболочки меню `External` (`sub_477860`) сразу после установки vtable строит
//   ДВА амбиент-члена: `ecx = this+0x0C` с `scripts/interface/noise.txt`, затем `ecx =
//   this+0x28` с `scripts/interface/thunder.txt` [ДИЗ 0x477893..0x4778b9]. Класс владельца —
//   `CutInRelay` (`sub_477610`: `new(0x44)` → External на `+0x0C`).
// * Читатель `sub_478110` [ДИЗ, вся функция]: `this+0` — имя файла; `this+4..0xC` —
//   `vector<Sample*>` (пул); `this+0x10 = 10.0f` (`0x41200000`); `this+0x14 = 0`;
//   `this+0x18 = 40`. Строки `i = 1..row_count`: строка без колонок пропускается, ПУСТАЯ
//   `cell(i,0)` обрывает чтение (`jz loc_47827E`), иначе сэмпл `sub_48CAC0(mgr, cell(i,0),
//   "COMMON", 1.0f)` — и push_back в пул. После цикла: `columns(row 0) > 1` → `this+0x18 =
//   atoi(cell(0,1))` [ДИЗ 0x478284..0x4782b4] — период читается из ЗАГОЛОВОЧНОЙ строки
//   (`Sample Description<TAB>30`).
// * Тикер — слот 2 `External` (`sub_47A7A0`): каждый кадр зовёт `sub_47B430` на ОБОИХ
//   членах [ДИЗ 0x47a7c8..0x47a7d3], а `sub_47B430` [ДИЗ, вся функция]:
//   ```text
//   пул пуст                    -> ничего
//   next_fire == 0.0            -> next_fire = now           ; первый кадр
//   now - next_fire <= delay    -> ничего                    ; comiss + jbe
//   иначе:  WidgetSoundMgr::Player->play(pool[rand() % n])   ; равномерный выбор
//           next_fire = now
//           delay = (float)(rand() % period + 10)            ; idiv + add 0Ah
//   ```
//   Часы `now` — глобальные `dword_70D960` (те же, что у титров); плеер — ТОТ ЖЕ синглтон
//   `dword_70D8D8`/`sub_45B7D0`, что играет кнопки меню (W2).
// * [ДАН] Шипнутые файлы: `Noise.txt` — 13 сэмплов, период 30; `Thunder.txt` — 3, период 15.
//   Интервал следующего удара: шум `[10, 39]` с, гром `[10, 24]` с, дефолт (без числа в
//   заголовке) — `[10, 49]` с.
//
// ⚠️ [ВЫВ] Две несводимости, честно: (1) `rand()` — CRT MSVCR110, глобальный и где-то
// засеянный; бит-в-бит его не воспроизвести, порт держит СВОЙ сидируемый генератор
// (равномерный `value % n`, как `div`/`idiv` оригинала). (2) часы порта — накопленный `dt`
// тика сцены, а не глобальные `dword_70D960`: у `MenuScene` других часов нет.

/// Блок `interface.seng`, поверх которого амбиент играет свои файлы, — литерал `"COMMON"`
/// из `sub_48CAC0`/`sub_48C5C0` [ДИЗ 0x47822d]. В шипнутом `interface.seng` это
/// `effect COMMON { no3D; file "bad.wav"; }` — файл блока перекрывается вариантом.
pub(crate) const AMBIENT_BLOCK: &str = "COMMON";

/// Период по умолчанию — литерал `mov dword ptr [ebx+18h], 28h` [ДИЗ 0x478173].
pub(crate) const AMBIENT_PERIOD_DEFAULT: u32 = 40;

/// Первый интервал — литерал `mov dword ptr [ebx+10h], 41200000h` (= 10.0f) [ДИЗ 0x478165].
pub(crate) const AMBIENT_DELAY_FIRST: f32 = 10.0;

/// Прибавка к остатку `rand() % period` — `add edx, 0Ah` [ДИЗ 0x47b4bf].
pub(crate) const AMBIENT_DELAY_FLOOR: u32 = 10;

/// Один амбиентный пул ≙ объект `sub_478110` (поля `+4..+0xC` пул, `+0x10` интервал,
/// `+0x14` следующий удар, `+0x18` период).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AmbientPool {
    /// Пути сэмплов (`cell(i,0)` строк 1..N) — то, что уходит в
    /// [`WidgetSoundPlayer::play_ambient`] и в журнал имён.
    pub samples: Vec<String>,
    /// `atoi(cell(0,1))` заголовка, дефолт [`AMBIENT_PERIOD_DEFAULT`].
    pub period: u32,
    /// Текущий интервал до следующего удара, секунды (пишется и читается только тикером).
    pub delay_secs: f32,
    /// Время следующего удара по часам сцены; `None` ≙ «ещё не тикали» (оригинал: `0.0`).
    pub next_fire: Option<f32>,
}

impl Default for AmbientPool {
    fn default() -> Self {
        Self {
            samples: Vec::new(),
            period: AMBIENT_PERIOD_DEFAULT,
            delay_secs: AMBIENT_DELAY_FIRST,
            next_fire: None,
        }
    }
}

impl AmbientPool {
    /// ≙ `sub_478110` минус построение сэмплов (порт строит их в момент игры): CP1251,
    /// записи кончаются CRLF, поля — TAB. Три правила читателя [ДИЗ, вся функция]:
    /// строка 0 — заголовок (`columns > 1` → период = `atoi(cell(0,1))`); строка БЕЗ
    /// колонок — пропуск (`jz 0x478259`); строка с ПУСТОЙ `cell(i,0)` — обрыв чтения
    /// (`jz 0x47827E`). Через [`crate::logic::table::Table`] писать нельзя: тот ВЫБРАСЫВАЕТ
    /// строки-разделители, а здесь пустая строка — управление потоком чтения.
    pub(crate) fn parse(bytes: &[u8]) -> Self {
        let mut pool = Self::default();
        let text = mll_core::text::decode_cp1251(bytes);
        for (index, line) in text.split("\r\n").enumerate() {
            let fields: Vec<&str> = line.split('\t').collect();
            if index == 0 {
                if fields.len() > 1 {
                    pool.period = ambient_atoi(fields[1]);
                }
                continue;
            }
            if fields.len() == 1 && fields[0].is_empty() {
                continue;
            }
            if fields[0].is_empty() {
                break;
            }
            pool.samples.push(fields[0].to_owned());
        }
        pool
    }
}

/// `atoi` той же формы, что у слотов раскладки ([`crate::logic::slots`]): нечисловая или
/// пустая ячейка — ноль, паники нет ни на каком файле.
fn ambient_atoi(cell: &str) -> u32 {
    let digits: String = cell
        .trim()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().unwrap_or(0)
}

/// Сидируемый генератор ≙ CRT `rand()` [ВЫВ]: равномерность та же (`value % n`), поток —
/// свой (xorshift32), чтобы тесты и реплеи были детерминированы.
#[derive(Clone, Debug)]
pub(crate) struct AmbientRng {
    state: u32,
}

impl AmbientRng {
    pub(crate) fn new(seed: u32) -> Self {
        // Нулевое состояние xorshift не ходит — подмешиваем нечётную константу.
        Self {
            state: seed.wrapping_mul(2_669_970_391).wrapping_add(1) | 1,
        }
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// `rand() % n` тикера (`div esi` / `idiv [esi+18h]`). `n == 0` у оригинала — деление
    /// на ноль (период 0 в файле); порт отрезает его до 1, как уже делает раскладка иконок.
    pub(crate) fn below(&mut self, n: u32) -> u32 {
        self.next_u32() % n.max(1)
    }
}

/// Один шаг амбиента ≙ `sub_47B430` [ДИЗ, вся функция]: решил ли тик ударить, и если да —
/// какой сэмпл играть. Часы (`now`, секунды) подаёт владелец — у оригинала это глобальные
/// `dword_70D960`, у сцены — накопленный `dt`.
pub(crate) fn ambient_tick(
    pool: &mut AmbientPool,
    now: f32,
    rng: &mut AmbientRng,
) -> Option<String> {
    if pool.samples.is_empty() {
        return None;
    }
    let next = match pool.next_fire {
        None => {
            pool.next_fire = Some(now);
            return None;
        }
        Some(next) => next,
    };
    if now - next <= pool.delay_secs {
        return None;
    }
    let pick = pool
        .samples
        .get(rng.below(pool.samples.len() as u32) as usize)
        .cloned();
    pool.next_fire = Some(now);
    let spread = rng.below(pool.period) + AMBIENT_DELAY_FLOOR;
    pool.delay_secs = spread as f32;
    pick
}

/// Оба пула + часы + генератор ≙ пара членов `External+0x0C/+0x28` и его слот 2.
#[derive(Debug)]
pub(crate) struct MenuAmbient {
    noise: AmbientPool,
    thunder: AmbientPool,
    clock_secs: f32,
    rng: AmbientRng,
}

impl MenuAmbient {
    /// Сид — время запуска: оригинал сеет CRT `rand` где-то при старте процесса [ВЫВ].
    pub(crate) fn new(noise: AmbientPool, thunder: AmbientPool, seed: u32) -> Self {
        Self {
            noise,
            thunder,
            clock_secs: 0.0,
            rng: AmbientRng::new(seed),
        }
    }

    /// Пустой амбиент — для тестов и деградации без данных.
    pub(crate) fn silent() -> Self {
        Self::new(AmbientPool::default(), AmbientPool::default(), 0)
    }

    /// Слот 2 `External` (`sub_47A7A0`): прогнать часы и тикнуть оба пула. Порядок —
    /// оригинала: сначала noise, потом thunder [ДИЗ 0x47a7c8..0x47a7d3].
    pub(crate) fn tick(&mut self, dt: Duration, player: &mut WidgetSoundPlayer) {
        self.clock_secs += dt.as_secs_f32();
        let now = self.clock_secs;
        if let Some(sample) = ambient_tick(&mut self.noise, now, &mut self.rng) {
            player.play_ambient(&sample);
        }
        if let Some(sample) = ambient_tick(&mut self.thunder, now, &mut self.rng) {
            player.play_ambient(&sample);
        }
    }
}

/// Прочитать один амбиентный пул из `Scripts/interface/<имя>.txt` — тот же путь, по которому
/// лежат и листы экранов (у оригинала — литералы `scripts/interface/noise.txt` и
/// `scripts/interface/thunder.txt` [ДИЗ 0x477893/0x4778ad]).
fn read_ambient_pool(assets: &Assets, name: &str) -> AmbientPool {
    let path = assets.screen_file(name);
    match std::fs::read(&path) {
        Ok(bytes) => AmbientPool::parse(&bytes),
        Err(error) => {
            eprintln!(
                "kdr menu: ambient {name}.txt ({}) не читается: {error}",
                path.display()
            );
            AmbientPool::default()
        }
    }
}

/// Сид амбиентного генератора — наносекунды старта сцены.
fn ambient_seed() -> u32 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.subsec_nanos())
        .unwrap_or(0)
}

fn make_hotspot(
    assets: &Assets,
    widget: &Widget,
    images: &[String; 3],
    action: MenuAction,
) -> Hotspot<MenuAction> {
    let load = |rel: &str| {
        if rel.is_empty() {
            None
        } else {
            load_tga(&assets.asset(rel))
        }
    };
    Hotspot::new(
        Rect::new(
            widget.region.x0,
            widget.region.y0,
            widget.region.x1,
            widget.region.y1,
        ),
        HotspotImages {
            normal: load(&images[0]),
            selected: load(&images[1]),
            pressed: load(&images[2]),
            disabled: None,
        },
        HotspotSounds::default(),
        action,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use skin_ui::raster::Canvas;
    use skin_ui::scene::{FrameSource, Scene, SceneCmd, SceneCtx};
    use skin_ui::text::{TextRenderer, BUNDLED_FONT};
    use std::time::Duration;

    struct OneFrame;
    impl FrameSource for OneFrame {
        fn next_rgba(&mut self, _dt: Duration) -> Option<(&[u8], u32, u32)> {
            Some((&[0, 0, 0, 255], 1, 1))
        }

        fn finished(&self) -> bool {
            true
        }
    }

    struct EmptyScene;
    impl Scene for EmptyScene {
        fn render(&mut self, _ctx: &mut SceneCtx) -> Canvas {
            Canvas::new(800, 600)
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
    }

    #[test]
    fn assets_resolve_screens_films_and_transcoded_clips() {
        let base = std::path::PathBuf::from("/game");
        let assets = Assets::new(base.clone());

        assert_eq!(
            assets.screen_file("MainMenu"),
            base.join("scripts/interface/MainMenu.txt")
        );
        assert_eq!(assets.film("pub_logo"), base.join("Video/pub_logo.h264"));
        assert_eq!(
            assets.clip("binks-kdr/rain.bik"),
            base.join("binks-kdr/rain.h264")
        );
    }

    #[test]
    fn assets_resolve_pack_root_and_windows_case_insensitively() {
        let root = std::env::temp_dir().join(format!(
            "kdr-assets-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("asset-test")
        ));
        // The original resolves a working-directory file first: put the differently-cased
        // art at the working-directory spelling the engine's own path strings use.
        let actual_dir = root.join("Pictures/Interface");
        std::fs::create_dir_all(&actual_dir).unwrap();
        let actual = actual_dir.join("Button.tga");
        std::fs::write(&actual, b"test").unwrap();

        let assets = Assets::new(root.clone());
        let resolved = assets.asset("pictures/interface/button.tga");
        assert_eq!(
            std::fs::read(&resolved).unwrap(),
            b"test",
            "original VFS paths are Windows-case-insensitive and rooted at the working directory"
        );

        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn real_main_menu_button_resolves_across_pack_overlays() {
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            return;
        }
        let assets = Assets::new(base);
        assert!(
            assets
                .asset("pictures/interface/MainMenu/game.tga")
                .is_file(),
            "button art lives in kdr_pictures/datavz, not kdr_scripts"
        );
    }

    #[test]
    fn menu_scene_exit_asks_first_and_a_leaf_form_returns_to_main_menu() {
        let _audio = crate::test_support::audio_singleton();
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());

        // (4799F0→47A9C0): выхода по клику больше нет. Дерева данных нет —
        // вопрос построить нечем, и кнопка не делает ничего: Quit достижим только
        // согласием с настоящим вопросом (см. tests/parity_menu_exit.rs).
        assert!(matches!(menu.act(MenuAction::Exit), SceneCmd::Redraw));
        assert!(!menu.exit_question_pending());
        assert!(matches!(menu.act(MenuAction::Options), SceneCmd::Redraw));
        assert_eq!(menu.active, "OptionsMenu");
        assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
        assert_eq!(menu.active, "MainMenu");
    }

    #[test]
    fn main_menu_game_button_opens_game_menu_instead_of_starting_a_level() {
        let _audio = crate::test_support::audio_singleton();
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        assert!(matches!(menu.act(MenuAction::Game), SceneCmd::Redraw));
        assert_eq!(menu.active, "GameMenu");
    }

    #[test]
    fn new_game_load_error_switches_to_canvas_diagnostic() {
        let _audio = crate::test_support::audio_singleton();
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        // `new` lives on GameMenu, not MainMenu.
        let mut menu = MenuScene::open(assets, "GameMenu", SystemConfig::default());
        assert!(matches!(
            menu.act(MenuAction::NewGame),
            SceneCmd::Switch(SceneNode::Canvas(_))
        ));
    }

    /// (сток ВЗ): нечитаемый экран больше не молчит. «Чёрный экран без объяснений»
    /// (экран `.txt` не читается/не парсится) обязан оставлять заметку, называющую экран
    /// и файл, — иначе на чужом дереве данных отказ неотличим от пустого меню.
    #[test]
    fn an_unreadable_screen_leaves_a_diagnostic_note() {
        let _audio = crate::test_support::audio_singleton();
        let assets = std::rc::Rc::new(Assets::new("/nonexistent-kdr-volna1".into()));
        let menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        assert!(
            !menu.screen_notes().is_empty(),
            "форма поверх пустого корня обязана оставить диагностическую заметку"
        );
        let note = &menu.screen_notes()[0];
        assert!(
            note.contains("MainMenu.txt"),
            "заметка называет файл: {note}"
        );
        assert!(
            note.contains("не читается") || note.contains("не парсится"),
            "заметка называет причину: {note}"
        );
    }

    /// виджет-ролик с нечитаемым `.h264` тоже оставляет заметку с путём клипа —
    /// тот же канал, что у `play_film` при отсутствии перекодированного ролика.
    #[test]
    fn a_missing_video_widget_clip_leaves_a_diagnostic_note() {
        let _audio = crate::test_support::audio_singleton();
        let root = std::env::temp_dir().join(format!(
            "kdr-note-screen-{}-{}",
            std::process::id(),
            std::thread::current()
                .name()
                .unwrap_or("note-test")
                .to_owned()
        ));
        let screens = root.join("Scripts/interface");
        std::fs::create_dir_all(&screens).unwrap();
        std::fs::write(
            screens.join("NoteScreen.txt"),
            "name\ttype\tregion\timage\r\n\
             \t\t0,0,800,600\t\r\n\
             rain\twidget\t172,120,626,553\tbinks-kdr/rain.bik\r\n",
        )
        .unwrap();

        let assets = std::rc::Rc::new(Assets::new(root.clone()));
        let menu = MenuScene::open(assets, "NoteScreen", SystemConfig::default());
        let note = menu
            .screen_notes()
            .iter()
            .find(|note| note.contains("binks-kdr/rain.h264"))
            .expect("нет заметки о нечитаемом клипе виджета");
        assert!(note.contains("rain"), "заметка называет виджет: {note}");

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_two_button_tables_are_not_mixed() {
        assert_eq!(action_for("MainMenu", "new"), None);
        assert_eq!(action_for("GameMenu", "game"), None);
        assert_eq!(action_for("MainMenu", "game"), Some(MenuAction::Game));
        assert_eq!(action_for("GameMenu", "new"), Some(MenuAction::NewGame));
    }

    /// The two dead codes of `sub_47A1F0` still have to be BUTTONS: mapping them to `None` would
    /// demote them to static pictures and lose the highlight and the click sound.
    #[test]
    fn inert_game_menu_buttons_stay_buttons() {
        assert_eq!(
            action_for("GameMenu", "multiplayer"),
            Some(MenuAction::Multiplayer)
        );
        assert_eq!(
            action_for("GameMenu", "training"),
            Some(MenuAction::Training)
        );
        assert_eq!(action_for("GameMenu", "load"), Some(MenuAction::Load));
        assert_eq!(action_for("GameMenu", "back"), Some(MenuAction::Back));
    }

    /// Nothing on `OptionsMenu` is a button -- while the generic fallback still makes one out of
    /// `exit`/`back` on every other sub-form. Both sides of the same rule.
    #[test]
    fn no_widget_of_the_options_menu_is_a_button_any_more() {
        let _audio = crate::test_support::audio_singleton();
        for name in ["exit", "back", "game", "options", "cinematics", "credits"] {
            assert_eq!(action_for("OptionsMenu", name), None, "{name}");
        }
        assert_eq!(action_for("VideoMenu", "exit"), Some(MenuAction::Back));
        assert_eq!(action_for("CreditsMenu", "back"), Some(MenuAction::Back));
    }

    fn key_press() -> UiEvent {
        press(KeyCode::Escape)
    }

    fn press(code: KeyCode) -> UiEvent {
        UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: false,
        }
    }

    fn auto_repeat(code: KeyCode) -> UiEvent {
        UiEvent::Key {
            code,
            state: UiElementState::Pressed,
            repeat: true,
        }
    }

    // -- The click that a jittering hand used to kill -----------------------------------------
    //
    // ⛔ P0, found by playing rather than by testing: in the shipped build NO menu button did
    // anything, `exit` included. They lit up on hover and drew pressed, and the click was lost.
    // `MenuScene::on_event` passed a hard-coded `false` for "is the button down" on every
    // `MouseMove`, and `Hotspot::on_mouse` recomputes its whole state from `(inside, down)` — so the
    // pixel of tremor every real hand produces between press and release put the button back into
    // `Hover`, and `on_release` fires only out of `Pressed`.
    //
    // 1876 green tests missed it because every one of them clicks the way no human can: `MouseDown`
    // immediately followed by `MouseUp`, with no move in between. The tests below always move.

    struct TestCtx {
        sound: skin_ui::audio::SilentPlayer,
        text: TextRenderer,
    }
    impl TestCtx {
        fn new() -> Self {
            Self {
                sound: skin_ui::audio::SilentPlayer,
                text: TextRenderer::from_bytes(BUNDLED_FONT),
            }
        }
        fn ctx(&self) -> SceneCtx<'_> {
            SceneCtx {
                sound: &self.sound,
                text: &self.text,
                present: None,
            }
        }
    }

    /// A menu carrying exactly one button, `options`, at `100,100 .. 200,140`. Synthetic on
    /// purpose: the defect is in the event plumbing, so these tests must run whether or not the
    /// game tree is mounted. The action is `Options` (not `exit`) since a synthetic tree
    /// cannot build the exit QUESTION, so an `exit` button fires nothing observable here — while
    /// `Options` switches the active form, which is the same fire/no-fire edge these tests chase.
    fn menu_with_one_options_button() -> MenuScene {
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        assert!(menu.hotspots.is_empty(), "no data, no buttons of its own");
        menu.hotspots.push(Hotspot::new(
            Rect::new(100, 100, 200, 140),
            HotspotImages::default(),
            HotspotSounds::default(),
            MenuAction::Options,
        ));
        menu
    }

    /// The whole P0 in one test: press, tremble by ONE pixel, release — and the action still
    /// fires (the form switches).
    #[test]
    fn a_click_fires_after_the_hand_trembles_one_pixel_between_press_and_release() {
        let mut menu = menu_with_one_options_button();
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
        assert_eq!(menu.hotspots[0].state, skin_ui::widget::HotspotState::Hover);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        assert!(menu.mouse_down, "the press has to be latched somewhere");
        assert_eq!(
            menu.hotspots[0].state,
            skin_ui::widget::HotspotState::Pressed
        );

        // The tremor. This is the event that used to un-press the button.
        menu.on_event(UiEvent::MouseMove { x: 151, y: 120 }, &mut ctx);
        assert_eq!(
            menu.hotspots[0].state,
            skin_ui::widget::HotspotState::Pressed,
            "a move with the button HELD must not release it"
        );

        menu.on_event(UiEvent::MouseUp, &mut ctx);
        assert_eq!(menu.active, "OptionsMenu", "the action fired");
        assert!(!menu.mouse_down);
    }

    /// The other side of the same rule, and the reason the fix cannot simply ignore moves: a press
    /// that slides OFF the button and is released there fires NOTHING. That is the original
    /// button's behaviour and the port must keep it.
    #[test]
    fn a_press_that_leaves_the_button_and_is_released_outside_fires_nothing() {
        let mut menu = menu_with_one_options_button();
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x: 600, y: 500 }, &mut ctx);
        assert_eq!(
            menu.hotspots[0].state,
            skin_ui::widget::HotspotState::Normal,
            "off the rectangle the button is not pressed and not even lit"
        );
        menu.on_event(UiEvent::MouseUp, &mut ctx);
        assert_eq!(
            menu.active, "MainMenu",
            "a release outside the button must not act"
        );

        // ...and coming BACK before the release re-arms it, exactly as `SkinnedWindow` does.
        menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x: 600, y: 500 }, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
        menu.on_event(UiEvent::MouseUp, &mut ctx);
        assert_eq!(menu.active, "OptionsMenu", "re-armed, the release fires");
    }

    /// Alt-Tab in mid-click: the `MouseUp` never arrives, so the flag and the pressed picture have
    /// to be dropped here or the button stays stuck down for the rest of the session.
    #[test]
    fn losing_the_focus_with_the_button_held_leaves_nothing_pressed() {
        let mut menu = menu_with_one_options_button();
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        assert_eq!(
            menu.hotspots[0].state,
            skin_ui::widget::HotspotState::Pressed
        );

        menu.on_event(UiEvent::Focused(false), &mut ctx);
        assert!(
            !menu.mouse_down,
            "the held flag must not survive an Alt-Tab"
        );
        assert_ne!(
            menu.hotspots[0].state,
            skin_ui::widget::HotspotState::Pressed,
            "the button must leave its pressed picture"
        );
        assert_eq!(menu.hotspots[0].state, skin_ui::widget::HotspotState::Hover);

        // The release that comes back with the focus belongs to no press any more.
        menu.on_event(UiEvent::MouseUp, &mut ctx);
        assert_eq!(
            menu.active, "MainMenu",
            "a press cancelled by Alt-Tab must not act"
        );
    }

    // -- Кнопка «Новая» доводит игрока до экрана загрузки ---------------------------------------

    // -- W2: звуки кнопок ≙ WidgetSoundMgr -------------------------------------------------------

    /// Маппинг переходов → слотов, снятый R2a [ДИЗ 0x4BD3E0/0x4BD5F0], на чистой функции.
    #[test]
    fn widget_sound_mapping_follows_the_original_branches() {
        use HotspotState::{Disabled, Hover, Normal, Pressed};
        let sounds = WidgetSounds {
            normal: "b_normal".into(),
            pushed: "b_pushed".into(),
            selected: "b_selected".into(),
        };
        // Ветка A: вход курсора из Normal — selected, кнопка мыши не при чём.
        assert_eq!(
            widget_mouse_sounds(&sounds, Normal, true, false),
            vec!["b_selected"]
        );
        // Вход с ЗАЖАТОЙ кнопкой — обе ветки подряд: selected, затем pushed.
        assert_eq!(
            widget_mouse_sounds(&sounds, Normal, true, true),
            vec!["b_selected", "b_pushed"]
        );
        // Ветка B: нажатие из Hover — pushed.
        assert_eq!(
            widget_mouse_sounds(&sounds, Hover, true, true),
            vec!["b_pushed"]
        );
        // Дрожь между press и release (Pressed → Pressed) — молчит.
        assert_eq!(
            widget_mouse_sounds(&sounds, Pressed, true, true),
            Vec::<&str>::new()
        );
        // Задержался на кнопке без нажатия — молчит.
        assert_eq!(
            widget_mouse_sounds(&sounds, Hover, true, false),
            Vec::<&str>::new()
        );
        // Уход из Selected — молча; уход из Pushed — normal [ДИЗ 0x4BD5F0].
        assert_eq!(
            widget_mouse_sounds(&sounds, Hover, false, false),
            Vec::<&str>::new()
        );
        assert_eq!(
            widget_mouse_sounds(&sounds, Pressed, false, true),
            vec!["b_normal"]
        );
        // Disabled молчит до всех веток (`this[93] != 0`).
        assert_eq!(
            widget_mouse_sounds(&sounds, Disabled, true, true),
            Vec::<&str>::new()
        );
        // Ветка C: клик — normal; отпускание мимо — молчит.
        assert_eq!(widget_release_sound(&sounds, true), Some("b_normal"));
        assert_eq!(widget_release_sound(&sounds, false), None);
        // Пустая колонка — слот NULL у оригинала, тишина у порта.
        let silent = WidgetSounds {
            pushed: "b_pushed".into(),
            ..WidgetSounds::default()
        };
        assert_eq!(
            widget_mouse_sounds(&silent, Normal, true, false),
            Vec::<&str>::new()
        );
        assert_eq!(widget_release_sound(&silent, true), None);
    }

    /// Кнопка с колонками OptionsScreen (только pushed): наведение молчит, нажатие звучит.
    #[test]
    fn a_pushed_only_button_sounds_on_press_and_stays_silent_on_hover() {
        let sounds = WidgetSounds {
            pushed: "options_button_ok".into(),
            ..WidgetSounds::default()
        };
        use HotspotState::{Hover, Normal, Pressed};
        assert_eq!(
            widget_mouse_sounds(&sounds, Normal, true, false),
            Vec::<&str>::new()
        );
        assert_eq!(
            widget_mouse_sounds(&sounds, Hover, true, true),
            vec!["options_button_ok"]
        );
        assert_eq!(widget_release_sound(&sounds, true), None);
        let _ = Pressed;
    }

    /// Меню с одной озвученной кнопкой: полный клик играет selected → pushed → normal ровно в
    /// порядке оригинала, и журнал виден БЕЗ звуковой системы (шов, как `ui_log` W1).
    #[test]
    fn a_full_click_plays_selected_pushed_normal_in_order() {
        let mut menu = menu_with_one_options_button();
        menu.hotspot_sounds.push(WidgetSounds {
            normal: "mainmenu_button_normal".into(),
            pushed: "mainmenu_button_pushed".into(),
            selected: "mainmenu_button_selected".into(),
        });
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        // Дрожь руки между нажатием и отпусканием — обязательна (урок раунда 3).
        menu.on_event(UiEvent::MouseMove { x: 151, y: 120 }, &mut ctx);
        menu.on_event(UiEvent::MouseUp, &mut ctx);

        assert_eq!(
            menu.widget_sounds.played_log(),
            [
                "mainmenu_button_selected",
                "mainmenu_button_pushed",
                "mainmenu_button_normal"
            ],
            "hover → selected, press → pushed, release → normal [ДИЗ 0x4BD3E0 A/B/C]"
        );
    }

    /// Кнопка без звуковых колонок (`HotspotSounds::default()` прежнего долга M1) молчит: пустые
    /// слоты — это данные, а не умолчание кода.
    #[test]
    fn a_default_hotspot_stays_silent() {
        let mut menu = menu_with_one_options_button();
        menu.hotspot_sounds.push(WidgetSounds::default());
        let held = TestCtx::new();
        let mut ctx = held.ctx();
        menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x: 151, y: 120 }, &mut ctx);
        menu.on_event(UiEvent::MouseUp, &mut ctx);
        assert!(menu.widget_sounds.played_log().is_empty());
    }

    /// Уход с нажатой кнопки играет normal [ДИЗ 0x4BD5F0], и возврат с ещё зажатой кнопкой —
    /// снова selected и pushed (ветка A не проверяет кнопку мыши).
    #[test]
    fn leaving_pressed_plays_normal_and_dragging_back_in_replays_both() {
        let mut menu = menu_with_one_options_button();
        menu.hotspot_sounds.push(WidgetSounds {
            normal: "n".into(),
            pushed: "p".into(),
            selected: "s".into(),
        });
        let held = TestCtx::new();
        let mut ctx = held.ctx();
        menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx); // s
        menu.on_event(UiEvent::MouseDown, &mut ctx); // p
        menu.on_event(UiEvent::MouseMove { x: 600, y: 500 }, &mut ctx); // уход из Pushed → n
        assert_eq!(menu.widget_sounds.played_log(), ["s", "p", "n"]);
        menu.on_event(UiEvent::MouseMove { x: 150, y: 120 }, &mut ctx); // вход с кнопкой → s, p
        assert_eq!(menu.widget_sounds.played_log(), ["s", "p", "n", "s", "p"]);
        // Отпускание после возврата срабатывает (re-arm) и играет normal.
        menu.on_event(UiEvent::MouseUp, &mut ctx);
        assert_eq!(
            menu.widget_sounds.played_log(),
            ["s", "p", "n", "s", "p", "n"]
        );
    }

    /// Плеер без звуковой системы (безголовый прогон): play не падает, имя попадает в журнал,
    /// пустое имя игнорируется. Отсутствующий wav внутри muffle — лог-мисс и `None`, паники
    /// нет по построению.
    #[test]
    fn widget_sound_player_survives_headless_play() {
        let mut player = WidgetSoundPlayer::default();
        player.play("mainmenu_button_normal");
        player.play("");
        assert_eq!(player.played_log(), ["mainmenu_button_normal"]);
    }

    /// Приёмник ручного Present'а: считает кадры и берёт с каждого дешёвый отпечаток.
    ///
    /// Отпечаток, а не сам холст: 800×600×4 байта на кадр × десять кадров — 19 МБ ради ответа
    /// «а кадры вообще разные?». Сумма пикселей на этот вопрос отвечает, а весит восемь байт.
    struct Recorder {
        frames: Vec<FramePrint>,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    struct FramePrint {
        size: (u32, u32),
        corner: u32,
        fingerprint: u64,
    }

    impl skin_ui::scene::Presenter for Recorder {
        fn present(&mut self, canvas: &Canvas) {
            self.frames.push(FramePrint {
                size: (canvas.w, canvas.h),
                corner: canvas.get(0, 0),
                fingerprint: canvas.px.iter().fold(0u64, |acc, pixel| {
                    acc.wrapping_mul(31).wrapping_add(*pixel as u64)
                }),
            });
        }
    }

    fn shipped_game_dir() -> Option<std::path::PathBuf> {
        let base = crate::test_support::paths::game_dir();
        base.exists().then_some(base)
    }

    /// **ПУТЬ ЦЕЛИКОМ, тот самый, каким идёт игрок**: навёл на «Новая» → нажал → рука дрогнула →
    /// отпустил → получил сцену загрузки → её тик прокрутил НАСТОЯЩУЮ загрузку уровня, показав
    /// заглушку, восемь фаз и «Старт уровня», и уступил место готовой GPU-сцене.
    ///
    /// ⛔ Не «позвали `with_progress` напрямую». Ровно этот тест раунд 10 и не написал: после
    /// слияния задач A+B+C всё было зелено, а игра грузила уровень молча, потому что покрыта была
    /// формула и не покрыт ПУТЬ ДО НЕЁ.
    ///
    /// ⚠️ И дрожь между `MouseDown` и `MouseUp` обязательна — урок клик без движения
    /// проверяет то, чего человек сделать не может.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn clicking_new_hands_the_load_to_a_screen_that_presents_every_phase() {
        let _audio = crate::test_support::audio_singleton();
        // ⛔ Замок не для чтения, а для ЗАПИСИ: `new` проходит через `mark_watched("episode1.bik")`
        // и взводит бит 3 процессного реестра. Без замка этот бит приезжал соседям, которые
        // сверяют `game.movies` точным значением, — поймано на живом прогоне.
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let mut menu = MenuScene::open(assets, "GameMenu", SystemConfig::default());
        let new = menu
            .hotspots
            .iter()
            .find(|hotspot| hotspot.action == MenuAction::NewGame)
            .expect("GameMenu.txt объявляет кнопку `new`")
            .rect;
        let held = TestCtx::new();
        let mut ctx = held.ctx();
        let (x, y) = ((new.l + new.r) / 2, (new.t + new.b) / 2);

        menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
        let SceneCmd::Switch(SceneNode::Canvas(mut loading)) =
            menu.on_event(UiEvent::MouseUp, &mut ctx)
        else {
            panic!("«Новая» обязана переключить на холст-сцену загрузки, а не грузить на месте");
        };
        // ⚠️ Между «Новой» и загрузкой стоит ролик `episode1` — если он перекодирован
        // (`MenuScene::entry_film` ≙ `sub_477A90`). §A10: пропускает ТОЛЬКО Space (цикл
        // `sub_46BCE0` мышь не читает) — `FilmScene::advance` отдаёт `Switch` на отложенную
        // цель. На дереве без `Video/episode1.h264` первым уже стоит держатель загрузки, и
        // этот шаг — `Continue`, то есть ничего.
        if let SceneCmd::Switch(SceneNode::Canvas(next)) = loading.on_event(
            UiEvent::Key {
                code: winit::keyboard::KeyCode::Space,
                state: UiElementState::Pressed,
                repeat: false,
            },
            &mut ctx,
        ) {
            loading = next;
        }

        // ...и до первого тика она показывает заглушку, а не пустоту.
        let stand_by = loading.render(&mut ctx);
        assert_eq!((stand_by.w, stand_by.h), (800, 600));
        assert_eq!(stand_by.get(0, 0), 0xFF00_0000);

        // Первый тик держателя -- прогревочный: он только просит перерисовку, чтобы заглушка ушла
        // на экран штатным путём до того, как загрузка заблокирует цикл (`LoadingPhase::Warmup`).
        let mut recorder = Recorder { frames: Vec::new() };
        let tick = |scene: &mut Box<dyn Scene>, recorder: &mut Recorder| {
            let mut live = SceneCtx {
                sound: &held.sound,
                text: &held.text,
                present: Some(recorder),
            };
            scene.tick(Duration::from_millis(16), &mut live)
        };
        assert!(
            matches!(tick(&mut loading, &mut recorder), SceneCmd::Redraw),
            "прогревочный тик ничего не грузит и ничего не презентует сам"
        );
        assert!(recorder.frames.is_empty());
        let cmd = tick(&mut loading, &mut recorder);
        assert!(
            matches!(cmd, SceneCmd::Switch(SceneNode::Gpu(_))),
            "тик сцены загрузки обязан отдать готовый уровень"
        );

        // Заглушка + эмиссии ОБЕИХ половин + «Старт уровня».
        //
        // Первая половина — девять эмиссий: восемь фаз объявляются перед своими шагами
        // (`enter_load_stage`), девятая — `progress(Cache, 1.0)` в самом конце загрузчика,
        // «первая половина дошла до конца, полоса на 0.5». Лайтмапы в
        // `SystemConfig::default()` включены (`sub_4908A0` даёт `system.video.lightmaps 1`),
        // поэтому фаза освещения тоже эмитится; с `system.video.lightmaps 0` было бы на один
        // кадр меньше, и это оригинал (спека §1.3).
        //
        // Вторая половина — U7: Begin, PlayersReady, PrepareSpawn, по одному
        // тику на каждое поставленное тело (их число — из таблицы расстановки `h_house`, не
        // пиннится), InitEntities, Done. Итого нижняя граница: 1 + 9 + 6 + 1.
        assert_eq!(
            recorder.frames[0].corner, 0xFF00_0000,
            "первым идёт чёрный кадр заглушки"
        );
        let stand_by_print = recorder.frames[0];
        assert!(
            recorder.frames[1..]
                .iter()
                .all(|frame| *frame != stand_by_print),
            "каждый кадр загрузки обязан отличаться от заглушки"
        );
        let distinct: std::collections::BTreeSet<u64> = recorder.frames[1..]
            .iter()
            .map(|frame| frame.fingerprint)
            .collect();
        // РОВНО ОДНА эмиссия имеет право не менять кадр — шов половин `Begin`
        // (`show(0.0, "")`: полоса остаётся на 0.5 — конце диапазона кэша, текст не
        // трогается; у оригинала `sub_550260` при пустой строке текст не трогает тоже).
        // Остальные обязаны менять кадр полосой, строкой статуса или обеими.
        assert_eq!(
            distinct.len() + 1,
            recorder.frames.len() - 1,
            "кроме шва Begin, каждая эмиссия обязана менять кадр"
        );
        assert_eq!(
            recorder.frames.len(),
            distinct.len() + 2,
            "никаких повторных презентаций между эмиссиями быть не должно"
        );
    }

    /// W2, ПУТЬ ЦЕЛИКОМ на ШИПНУТОМ листе: клик «Новая» в `GameMenu` играет ровно три блока
    /// `interface.seng` — selected, pushed, normal — в порядке веток A/B/C `sub_4BD3E0`.
    /// Колонки читает всё тот же загрузчик листов; звуки едут параллельным списком
    /// [`MenuScene::hotspot_sounds`].
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn clicking_new_on_the_shipped_sheet_plays_all_three_blocks() {
        let _audio = crate::test_support::audio_singleton();
        // ⛔ Замок не для чтения, а для ЗАПИСИ: `MouseUp` по «Новой» проходит через
        // `mark_watched("episode1.bik")` и взводит бит 3 процессного реестра — без замка он
        // приезжает соседям, сверяющим `game.movies` точным значением (грабли теста выше).
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let mut menu = MenuScene::open(assets, "GameMenu", SystemConfig::default());
        assert_eq!(
            menu.hotspot_sounds.len(),
            menu.hotspots.len(),
            "параллельный список звуков строится в ногу с хотспотами"
        );
        let new = menu
            .hotspots
            .iter()
            .find(|hotspot| hotspot.action == MenuAction::NewGame)
            .expect("GameMenu.txt объявляет кнопку `new`")
            .rect;
        let held = TestCtx::new();
        let mut ctx = held.ctx();
        let (x, y) = ((new.l + new.r) / 2, (new.t + new.b) / 2);

        menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
        let _ = menu.on_event(UiEvent::MouseUp, &mut ctx);

        assert_eq!(
            menu.widget_sounds.played_log(),
            [
                "mainmenu_button_selected",
                "mainmenu_button_pushed",
                "mainmenu_button_normal"
            ]
        );
    }

    /// Прогрев, загрузка, тишина — ровно в этом порядке и ровно по одному разу.
    ///
    /// Третий тик обязан молчать: `Switch` мог быть применён драйвером не мгновенно, и повторный
    /// заход был бы не «лишним кадром», а вторым разбором карты.
    #[test]
    fn the_loading_scene_warms_up_once_and_loads_exactly_once() {
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut loading = crate::shell::loading_screen::LoadingScene::new(
            assets,
            "h_house",
            DebugOptions::default(),
            SystemConfig::default(),
        );
        let held = TestCtx::new();
        let mut ctx = held.ctx();
        assert!(matches!(
            loading.tick(Duration::from_millis(16), &mut ctx),
            SceneCmd::Redraw
        ));
        assert!(matches!(
            loading.tick(Duration::from_millis(16), &mut ctx),
            SceneCmd::Switch(_)
        ));
        assert!(matches!(
            loading.tick(Duration::from_millis(16), &mut ctx),
            SceneCmd::Continue
        ));
    }

    /// The same gesture on the SHIPPED `MainMenu`, at the real `exit` rectangle — the exact click
    /// the owner made by hand and watched do nothing. этот клик теперь поднимает
    /// вопрос `mm_quit` (4799F0→47A9C0), и завершает процесс только согласие — Y.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_shipped_exit_button_quits_after_a_pixel_of_tremor_and_a_yes() {
        let _audio = crate::test_support::audio_singleton();
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            eprintln!("skip: the game data tree is not mounted");
            return;
        }
        let assets = std::rc::Rc::new(Assets::new(base));
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        let exit = menu
            .hotspots
            .iter()
            .find(|hotspot| hotspot.action == MenuAction::Exit)
            .expect("MainMenu.txt declares an `exit` button")
            .rect;
        // The table's own numbers, so a moved button is caught here rather than silently missed.
        assert_eq!(exit, Rect::new(643, 541, 761, 573));
        let (x, y) = ((exit.l + exit.r) / 2, (exit.t + exit.b) / 2);

        let held = TestCtx::new();
        let mut ctx = held.ctx();
        menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
        assert!(matches!(
            menu.on_event(UiEvent::MouseUp, &mut ctx),
            SceneCmd::Redraw
        ));
        assert!(
            menu.exit_question_pending(),
            "клик exit поднял вопрос mm_quit, а не завершил процесс"
        );
        assert!(matches!(
            menu.on_event(
                UiEvent::Key {
                    code: KeyCode::KeyY,
                    state: UiElementState::Pressed,
                    repeat: false
                },
                &mut ctx
            ),
            SceneCmd::Quit
        ));
    }

    /// The settings dialog reached through the menu — the child form has the same plumbing, and the
    /// same tremor used to kill its `ok`/`cancel` and every tab.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_options_dialog_on_the_menu_switches_tabs_after_a_tremor() {
        let _audio = crate::test_support::audio_singleton();
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            eprintln!("skip: the game data tree is not mounted");
            return;
        }
        let assets = std::rc::Rc::new(Assets::new(base));
        let mut menu = MenuScene::open(assets, "OptionsMenu", SystemConfig::default());
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        // `audio` is `156,24,233,49` in `OptionsScreen.txt`, plus the dialog's own (164, 90).
        let audio = menu
            .options
            .as_ref()
            .expect("OptionsMenu carries the dialog")
            .button_rect("audio")
            .expect("the shipped table declares an `audio` tab");
        assert_eq!(audio, Rect::new(320, 114, 397, 139));
        let (x, y) = ((audio.l + audio.r) / 2, (audio.t + audio.b) / 2);
        menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
        menu.on_event(UiEvent::MouseUp, &mut ctx);
        assert_eq!(
            menu.options.as_ref().expect("the dialog is up").panel(),
            crate::shell::options_screen::Panel::Audio,
            "the tab must open through the scene, tremor and all"
        );
    }

    /// The root form must swallow keys -- and so must every form but `CreditsMenu`: their tick is
    /// `Dialog`'s no-op `sub_630B80` [ДИЗ].
    #[test]
    fn a_key_on_the_root_form_changes_nothing() {
        let _audio = crate::test_support::audio_singleton();
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };

        assert!(matches!(
            menu.on_event(key_press(), &mut ctx),
            SceneCmd::Continue
        ));
        assert_eq!(menu.active, "MainMenu");
    }

    /// The other side of the same guard, and the one form that really does read the keyboard:
    /// `sub_477230` (`CreditsMenu` vtable `0x687A14` slot 37) takes ESCAPE, RETURN, NUMPAD ENTER
    /// and SPACE alike [ДИЗ `0x477242..0x47727D`]. Its shipped table declares NO buttons, which is
    /// exactly why the original gave it four keys.
    #[test]
    fn the_four_credits_keys_return_to_the_main_menu() {
        let _audio = crate::test_support::audio_singleton();
        for code in [
            KeyCode::Escape,
            KeyCode::Enter,
            KeyCode::NumpadEnter,
            KeyCode::Space,
        ] {
            let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
            let mut menu = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
            let sound = skin_ui::audio::SilentPlayer;
            let text = TextRenderer::from_bytes(BUNDLED_FONT);
            let mut ctx = SceneCtx {
                sound: &sound,
                text: &text,
                present: None,
            };

            assert!(
                matches!(menu.on_event(press(code), &mut ctx), SceneCmd::Redraw),
                "{code:?} must end the credits"
            );
            assert_eq!(menu.active, "MainMenu", "{code:?}");
            // ...and once home, the very same key must stop working again.
            assert!(matches!(
                menu.on_event(press(code), &mut ctx),
                SceneCmd::Continue
            ));
            assert_eq!(menu.active, "MainMenu");
        }
    }

    /// ⛔ The 2026-08-14 live-run defect: ANY key closed ANY sub-form, so tapping `Cmd` or `Shift`
    /// threw the player out of the settings. Nothing in the engine ever scans for "some key" --
    /// every reader of `byte_70DB88` indexes a named DIK code [ДИЗ] -- and `OptionsMenu`'s tick is
    /// `Dialog`'s `sub_630B80` = `mov al,1 / ret`, so not even ESCAPE does anything here.
    #[test]
    fn no_key_at_all_closes_the_settings_form() {
        let _audio = crate::test_support::audio_singleton();
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "OptionsMenu", SystemConfig::default());
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };

        for code in [
            KeyCode::SuperLeft,
            KeyCode::SuperRight,
            KeyCode::ShiftLeft,
            KeyCode::ShiftRight,
            KeyCode::ControlLeft,
            KeyCode::AltLeft,
            KeyCode::Tab,
            KeyCode::F1,
            KeyCode::KeyM,
            // The four that DO work on the credits -- and must not work here.
            KeyCode::Escape,
            KeyCode::Enter,
            KeyCode::NumpadEnter,
            KeyCode::Space,
        ] {
            assert!(
                matches!(menu.on_event(press(code), &mut ctx), SceneCmd::Continue),
                "{code:?} must do nothing on OptionsMenu"
            );
            assert_eq!(menu.active, "OptionsMenu", "{code:?}");
        }
    }

    /// The same measurement against the REAL data, where the child dialog actually exists: the
    /// settings dialog must survive every modifier. `OptionsScreen`'s own tick is the same no-op
    /// `sub_630B80` (vtable `0x688344` slot 37) [ДИЗ], so no key reaches it either -- there is no
    /// "ESC closes the dialog first, then the form" cascade to reproduce.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn modifiers_leave_the_open_settings_dialog_alone() {
        let _audio = crate::test_support::audio_singleton();
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            eprintln!("skip: the game data tree is not mounted");
            return;
        }
        let assets = std::rc::Rc::new(Assets::new(base));
        let mut menu = MenuScene::open(assets, "OptionsMenu", SystemConfig::default());
        assert!(
            menu.options.is_some(),
            "the dialog must be up to begin with"
        );
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };

        for code in [
            KeyCode::SuperLeft,
            KeyCode::ShiftLeft,
            KeyCode::ControlLeft,
            KeyCode::AltLeft,
            KeyCode::Escape,
        ] {
            assert!(
                matches!(menu.on_event(press(code), &mut ctx), SceneCmd::Continue),
                "{code:?}"
            );
            assert!(
                menu.options.is_some(),
                "{code:?} closed the settings dialog"
            );
            assert_eq!(menu.active, "OptionsMenu", "{code:?}");
        }
    }

    /// The original polls an EDGE array ("pressed since the last poll"), so holding a key down is
    /// one action, not one per frame. A repeat delivered by the OS must therefore be dropped.
    #[test]
    fn auto_repeat_never_fires_a_second_time() {
        let _audio = crate::test_support::audio_singleton();
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let mut menu = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };

        assert!(matches!(
            menu.on_event(auto_repeat(KeyCode::Escape), &mut ctx),
            SceneCmd::Continue
        ));
        assert_eq!(
            menu.active, "CreditsMenu",
            "an auto-repeat is not a fresh press"
        );
        // The genuine press that follows still works, so the guard filters rather than latches.
        assert!(matches!(
            menu.on_event(press(KeyCode::Escape), &mut ctx),
            SceneCmd::Redraw
        ));
        assert_eq!(menu.active, "MainMenu");
    }

    /// The measurement behind the test above: the credits screen really has no way out by mouse.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_shipped_credits_screen_has_no_buttons_at_all() {
        let _audio = crate::test_support::audio_singleton();
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            return;
        }
        let assets = std::rc::Rc::new(Assets::new(base));
        let credits = MenuScene::open(assets.clone(), "CreditsMenu", SystemConfig::default());
        assert_eq!(
            credits.hotspots.len(),
            0,
            "no way out of the credits by mouse"
        );
        // The neighbour does have one, so a zero above is a property of CreditsMenu and not of the
        // loader silently failing on every sub-form.
        let video = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
        assert_eq!(video.hotspots.len(), 1);
    }

    /// ⛔ Реестр настроек ПРОЦЕССНЫЙ (у оригинала `dword_70D90C` — тоже один на процесс), а
    /// `cargo test` гоняет тесты параллельно в ОДНОМ процессе. Каждый тест, который его засевает,
    /// обязан держать этот замок.
    ///
    /// Поймано на живом дереве, а не выведено: `the_film_lists_own_keys_…` увидел пустой список
    /// при маске `255`, потому что сосед успел переставить реестр на умолчания между засевом и
    /// постройкой сцены.
    static REGISTRY_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn lock_registry() -> std::sync::MutexGuard<'static, ()> {
        REGISTRY_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Прогнать маску `game.movies` через процессный реестр — единственный источник, из которого
    /// [`MenuScene::load_active`] её читает.
    ///
    /// ⛔ Порядок как у соседнего теста настроек: сперва ТРОНУТЬ реестр, потом засеять. Иначе
    /// `init_registry` уходит в ветку `OnceLock::set` и молча роняет значение, если гонку выиграл
    /// первый `registry()` соседа.
    fn with_movie_mask(mask: i64) -> SystemConfig {
        let _ = registry();
        let config = SystemConfig::parse(&format!("game.movies \"{mask}\"\r\n"));
        crate::core::config::init_registry(config.clone());
        config
    }

    /// Приёмка задачи B, пункт 1: дочерний диалог — свойство ОДНОЙ формы.
    ///
    /// `VideoMenu` его несёт (`sub_4758F0` строит `VideoMenuImp` в конструкторе), остальные формы
    /// меню — нет, и уход с формы диалог не уничтожает, а паркует: `MenuMgr::SetActiveForm`
    /// (`sub_47B240`) форму по имени НАХОДИТ, а строит только отсутствующую.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn only_the_video_menu_carries_the_film_list_dialog() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        with_movie_mask(0);
        let assets = std::rc::Rc::new(Assets::new(base));

        for name in ["MainMenu", "GameMenu", "OptionsMenu", "CreditsMenu"] {
            let menu = MenuScene::open(assets.clone(), name, SystemConfig::default());
            assert!(menu.video.is_none(), "{name} не несёт списка роликов");
        }

        let mut menu = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
        assert!(menu.video.is_some(), "VideoMenu несёт");
        assert!(menu.parked_video.is_none());
        // Уход на `MainMenu` паркует ребёнка, а не выбрасывает его.
        assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
        assert_eq!(menu.active, "MainMenu");
        assert!(menu.video.is_none(), "на MainMenu диалога нет");
        assert!(menu.parked_video.is_some(), "...но он не уничтожен");
        crate::core::config::init_registry(SystemConfig::default());
    }

    /// Приёмка задачи B, пункт 2, ТОЧНЫЕ индексы: маска реестра решает, какие строки подписаны.
    /// При `game.movies == 0` список пуст (чистая установка — так у оригинала), при `0b101` в нём
    /// ровно две записи, и это записи **0 и 2** таблицы `0x70BD08`.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_registry_mask_decides_which_films_the_dialog_lists() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));

        with_movie_mask(0);
        let empty = MenuScene::open(assets.clone(), "VideoMenu", SystemConfig::default());
        assert_eq!(
            empty.video.as_ref().map(VideoMenuImpView::len),
            Some(0),
            "на чистой установке список пуст по устройству оригинала"
        );

        with_movie_mask(0b101);
        let two = MenuScene::open(assets.clone(), "VideoMenu", SystemConfig::default());
        let dialog = two.video.as_ref().expect("диалог построен");
        assert_eq!(dialog.entries(), &[0, 2]);
        assert_eq!(
            dialog.labels(),
            &["Paradise Team Лого".to_owned(), "Интро".to_owned()]
        );

        with_movie_mask(255);
        let all = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
        assert_eq!(all.video.as_ref().map(VideoMenuImpView::len), Some(8));
        crate::core::config::init_registry(SystemConfig::default());
    }

    /// Приёмка задачи B, пункт 3 — СОБЫТИЯМИ, а не вызовом обработчика.
    ///
    /// `cancel` (`265,378,357,416` плюс собственный сдвиг листа `164,90`) закрывает диалог и уводит
    /// на `MainMenu` ≙ `sub_476E30`: `form->slot7()->slot12(form)`, который `sub_479E10` безусловно
    /// сводит туда же. `ok` при пустом списке не делает НИЧЕГО и никуда не уходит.
    ///
    /// ⛔ Между нажатием и отпусканием ходит мышь — без этого тест слеп: `Hotspot::on_mouse`
    /// пересчитывает состояние из `(inside, down)`, и 1876 зелёных тестов однажды не заметили, что
    /// не работает ни одна кнопка меню.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn cancel_closes_the_film_list_and_ok_on_an_empty_one_does_nothing() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let held = TestCtx::new();
        let mut ctx = held.ctx();
        // Лист 471×420 центрируется в 800×600 -> (164, 90).
        let (ok_x, ok_y) = (164 + (118 + 209) / 2, 90 + (378 + 416) / 2);
        let (cancel_x, cancel_y) = (164 + (265 + 357) / 2, 90 + (378 + 416) / 2);

        with_movie_mask(0);
        let mut menu = MenuScene::open(assets.clone(), "VideoMenu", SystemConfig::default());
        menu.on_event(
            UiEvent::MouseMove {
                x: ok_x,
                y: ok_y - 1,
            },
            &mut ctx,
        );
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(
            UiEvent::MouseMove {
                x: ok_x,
                y: ok_y + 1,
            },
            &mut ctx,
        );
        let fired = menu.on_event(UiEvent::MouseUp, &mut ctx);
        assert!(
            matches!(fired, SceneCmd::Continue),
            "ОК при пустом списке не делает ничего: `selected < count` не выполнено"
        );
        assert_eq!(menu.active, "VideoMenu", "и никуда не уводит");
        assert!(menu.video.is_some());

        // ...а `cancel` уводит, и диалог уезжает в парковку вместе с формой.
        menu.on_event(
            UiEvent::MouseMove {
                x: cancel_x,
                y: cancel_y - 1,
            },
            &mut ctx,
        );
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(
            UiEvent::MouseMove {
                x: cancel_x,
                y: cancel_y + 1,
            },
            &mut ctx,
        );
        assert!(matches!(
            menu.on_event(UiEvent::MouseUp, &mut ctx),
            SceneCmd::Redraw
        ));
        assert_eq!(menu.active, "MainMenu");
        assert!(menu.video.is_none());
        assert!(menu.parked_video.is_some());
        crate::core::config::init_registry(SystemConfig::default());
    }

    /// Приёмка обеих задач раунда 13 разом, СОБЫТИЯМИ: клик по «Новая» на `GameMenu` взводит в
    /// `game.movies` бит ролика `episode1` — и ТОЛЬКО его, — а список меню «Ролики» после этого
    /// вырастает ровно на одну строку, «Эпизод 1».
    ///
    /// ⛔ Не вызов `mark_watched` руками и не `act(NewGame)`: путь до пометки идёт через
    /// `MenuScene::entry_film` (≙ `sub_477A90`), и именно ПУТЬ раунд 10 уже однажды оставил мёртвым
    /// при зелёной формуле. Дрожь между нажатием и отпусканием обязательна — урок раунда 3.
    ///
    /// ⚠️ `Video/episode1.h264` в поставке нет, поэтому сцена ролика не строится и `Switch` уводит
    /// сразу на загрузку. Бит при этом взводится всё равно, и это ОРИГИНАЛ: цикл `sub_46BCE0`
    /// стоит до открытия файлов (`0x46BDB5`), а не после.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn starting_a_new_game_raises_the_episode1_bit_and_grows_the_film_list_by_that_one_row() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        // Чистая установка: маска нулевая, список роликов пуст.
        with_movie_mask(0);
        let empty = MenuScene::open(assets.clone(), "VideoMenu", SystemConfig::default());
        assert_eq!(empty.video.as_ref().map(VideoMenuImpView::len), Some(0));

        let mut menu = MenuScene::open(assets.clone(), "GameMenu", SystemConfig::default());
        let new = menu
            .hotspots
            .iter()
            .find(|hotspot| hotspot.action == MenuAction::NewGame)
            .expect("GameMenu.txt объявляет кнопку `new`")
            .rect;
        // Числа таблицы, чтобы уехавшая кнопка ловилась здесь, а не молча промахивалась.
        assert_eq!(new, Rect::new(644, 229, 762, 261));
        let (x, y) = ((new.l + new.r) / 2, (new.t + new.b) / 2);
        menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(UiEvent::MouseMove { x: x + 1, y }, &mut ctx);
        assert!(matches!(
            menu.on_event(UiEvent::MouseUp, &mut ctx),
            SceneCmd::Switch(_)
        ));

        // Точное значение, а не «бит стоит»: `episode1` — запись 3 таблицы `0x70BD08`.
        assert_eq!(
            registry()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .int(crate::logic::movies::MOVIES_KEY),
            0b1000,
            "взведён бит 3 и только он"
        );

        // ...и список вырос ровно на эту запись.
        let grown = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
        let dialog = grown.video.as_ref().expect("диалог построен");
        assert_eq!(dialog.entries(), &[3]);
        assert_eq!(dialog.labels(), &["Эпизод 1".to_owned()]);
        crate::core::config::init_registry(SystemConfig::default());
    }

    /// Вторая сторона того же механизма: `ok` в самом меню роликов тоже проходит через пометку
    /// (≙ `sub_46AF10` -> верхний цикл `sub_46BCE0`), а не только «новая игра».
    ///
    /// Маска ставится в `0b1` — виден один `pub_logo`; жмём `ok` СОБЫТИЯМИ и проверяем, что маска
    /// осталась ровно `0b1`: read-modify-write повторного ролика ничего не добавляет и ничего не
    /// теряет. Мутант с `=` вместо `|=` дал бы то же значение — поэтому вторая половина теста
    /// ставит вдобавок бит 2 и требует, чтобы после `ok` по `pub_logo` он УЦЕЛЕЛ.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn ok_on_the_film_list_marks_through_the_same_read_modify_write() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let held = TestCtx::new();
        let mut ctx = held.ctx();
        let (ok_x, ok_y) = (164 + (118 + 209) / 2, 90 + (378 + 416) / 2);

        with_movie_mask(0b101);
        let mut menu = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
        assert_eq!(
            menu.video
                .as_ref()
                .and_then(VideoMenuImpView::selected_movie),
            Some(&crate::logic::movies::MOVIES[0]),
            "выбрана первая строка -- pub_logo"
        );
        menu.on_event(
            UiEvent::MouseMove {
                x: ok_x,
                y: ok_y - 1,
            },
            &mut ctx,
        );
        menu.on_event(UiEvent::MouseDown, &mut ctx);
        menu.on_event(
            UiEvent::MouseMove {
                x: ok_x,
                y: ok_y + 1,
            },
            &mut ctx,
        );
        menu.on_event(UiEvent::MouseUp, &mut ctx);
        assert_eq!(
            registry()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .int(crate::logic::movies::MOVIES_KEY),
            0b101,
            "бит 0 уже стоял, бит 2 обязан уцелеть -- это `|=`, а не `=`"
        );
        crate::core::config::init_registry(SystemConfig::default());
    }

    /// **Приёмка задачи: двойной клик по строке играет ролик, минуя `ОК`.**
    ///
    /// Гоняется СОБЫТИЯМИ сцены, как игрок: движение, нажатие, ДРОЖЬ в один пиксель, отпускание,
    /// второе нажатие. Дрожь тут не украшение — она и есть проверка допуска `<= 2.0` из
    /// `sub_4AD130`: тест без движения между нажатием и отпусканием проверял бы жест, недоступный
    /// человеку, и однажды уже пропустил, что в игре не нажимается ни одна кнопка.
    ///
    /// Целится в строку 1 (`intro`) при выборе, стоящем на строке 0, — значит проверяется и то,
    /// ЧТО именно заиграло: мутант, играющий «выбранное до клика», отдал бы `pub_logo`.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_double_click_on_a_row_plays_that_film_without_touching_ok() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        // Биты 0 и 2 -- `pub_logo` и `intro`; строка 1 списка это запись 2 таблицы.
        with_movie_mask(0b101);
        let mut menu = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
        let row = menu
            .video
            .as_ref()
            .expect("VideoMenu несёт диалог")
            .row_rect(1)
            .expect("вторая строка списка");
        let (x, y) = ((row.l + row.r) / 2, (row.t + row.b) / 2);
        assert_eq!(menu.video.as_ref().map(VideoMenuImpView::selected), Some(0));

        // Первый клик: выбор переезжает на строку 1, ролик НЕ играет.
        menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
        assert!(matches!(
            menu.on_event(UiEvent::MouseDown, &mut ctx),
            SceneCmd::Redraw
        ));
        assert_eq!(menu.video.as_ref().map(VideoMenuImpView::selected), Some(1));
        // ⛔ Дрожь руки между нажатием и отпусканием -- ровно один пиксель, внутри допуска.
        menu.on_event(UiEvent::MouseMove { x, y: y + 1 }, &mut ctx);
        menu.on_event(UiEvent::MouseUp, &mut ctx);
        assert_eq!(menu.active, "VideoMenu", "одиночный клик никуда не уводит");

        // Второй клик -- он же двойной. проигрыватель поднимается ОВЕРЛЕЕМ ЭТОЙ ЖЕ
        // сцены (`47B240` не заменяет объекты), поэтому сцена перерисовывается, а не
        // переключается на построенное заново меню.
        let played = menu.on_event(UiEvent::MouseDown, &mut ctx);
        assert!(
            matches!(played, SceneCmd::Redraw),
            "двойной клик обязан поднять плёнку оверлеем текущей сцены, а не переключить сцену"
        );
        assert!(
            menu.film_playing(),
            "двойной клик обязан УВЕСТИ на проигрыватель, а не оставить список"
        );
        assert_eq!(
            menu.film_list_selection(),
            Some(1),
            "и играет именно выбранная строка: выбор при подъёме плёнки не трогается"
        );
        // И заиграл ИМЕННО `intro`: бит 2 таблицы `0x70BD08`, взведённый верхним циклом
        // `sub_46BCE0`. Бит 0 (`pub_logo`) стоял и обязан уцелеть.
        assert_eq!(
            registry()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .int(crate::logic::movies::MOVIES_KEY),
            0b101,
            "маска уже содержала оба бита -- сыграл intro, а не episode1"
        );
        crate::core::config::init_registry(SystemConfig::default());
    }

    /// ⛔ Два МЕДЛЕННЫХ клика подряд роликом не становятся: детектор двойного клика — не «второй
    /// клик по той же строке». Окно проверяется на самом детекторе (там его можно двигать), а
    /// здесь — что сцена вообще спрашивает детектор, а не играет по любому повторному нажатию.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn two_clicks_outside_the_double_click_window_do_not_play_anything() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        with_movie_mask(0b1);
        let mut menu = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
        // Окно сводится к нулю -- любой второй клик оказывается «поздним».
        menu.double_click.interval = std::time::Duration::ZERO;
        let row = menu
            .video
            .as_ref()
            .expect("VideoMenu несёт диалог")
            .row_rect(0)
            .expect("первая строка списка");
        let (x, y) = ((row.l + row.r) / 2, (row.t + row.b) / 2);
        menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
        for _ in 0..4 {
            menu.on_event(UiEvent::MouseDown, &mut ctx);
            menu.on_event(UiEvent::MouseMove { x, y: y + 1 }, &mut ctx);
            menu.on_event(UiEvent::MouseUp, &mut ctx);
            menu.on_event(UiEvent::MouseMove { x, y }, &mut ctx);
        }
        assert_eq!(
            menu.active, "VideoMenu",
            "четыре медленных клика -- и ни одного ролика"
        );
        crate::core::config::init_registry(SystemConfig::default());
    }

    /// Клавиатура диалога — СОБЫТИЯМИ сцены, и она НЕ та же, что у титров: ↓ переставляет
    /// выбор, Esc закрывает.
    ///
    /// ⛔ На `VideoMenu` без открытого диалога Escape не делает ничего (слот 37 формы —
    /// унаследованный `sub_630B80`), и обратное однажды было портовой выдумкой. Здесь клавишу
    /// ловит РЕБЁНОК, у которого слот 34 свой (`sub_476E90`).
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_film_lists_own_keys_move_the_selection_and_close_it() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        with_movie_mask(255);
        let mut menu = MenuScene::open(assets, "VideoMenu", SystemConfig::default());
        assert_eq!(menu.video.as_ref().map(VideoMenuImpView::selected), Some(0));
        assert!(matches!(
            menu.on_event(press(KeyCode::ArrowDown), &mut ctx),
            SceneCmd::Redraw
        ));
        assert_eq!(menu.video.as_ref().map(VideoMenuImpView::selected), Some(1));
        assert_eq!(
            menu.video
                .as_ref()
                .and_then(VideoMenuImpView::selected_movie),
            Some(&crate::logic::movies::MOVIES[1])
        );
        assert!(matches!(
            menu.on_event(press(KeyCode::Escape), &mut ctx),
            SceneCmd::Redraw
        ));
        assert_eq!(menu.active, "MainMenu");
        crate::core::config::init_registry(SystemConfig::default());
    }

    /// **Титры ползут, и ползут ровно на `(int)(прошло · 20.0)` пикселя.**
    ///
    /// Гоняется СОБЫТИЯМИ сцены — `Scene::tick`, тот самый вызов, который делает драйвер, — а не
    /// вызовом [`CreditsRoll::tick`] напрямую: раунд 10 уже закрывал формулу зелёным тестом при
    /// мёртвом пути до неё.
    ///
    /// Обе стороны усечения `cvttss2si` (`0x4772C1`): `0.049 · 20 = 0.98` — ноль, `0.051 · 20 =
    /// 1.02` — единица. Округляющий мутант дал бы `1` и `1`.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_credits_scroll_by_exactly_twenty_pixels_per_second_of_scene_ticks() {
        let _audio = crate::test_support::audio_singleton();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let held = TestCtx::new();

        for (seconds, expected) in [
            (0.049_f32, 0),
            (0.051_f32, 1),
            (1.0_f32, 20),
            (5.0_f32, 100),
        ] {
            let mut menu = MenuScene::open(assets.clone(), "CreditsMenu", SystemConfig::default());
            assert_eq!(
                menu.credits.as_ref().map(CreditsRoll::advance),
                Some(0),
                "открытый экран стоит на нуле"
            );
            let mut ctx = held.ctx();
            assert!(matches!(
                menu.tick(Duration::from_secs_f32(seconds), &mut ctx),
                SceneCmd::Redraw
            ));
            let credits = menu.credits.as_ref().expect("роль построена");
            assert_eq!(credits.advance(), expected, "прошло {seconds} с");
            // Сдвиг текстбокса — тот же счёт со знаком минус (`slot56(-v5)`), пока не упёрся.
            assert_eq!(credits.scroll(), -expected);
        }
    }

    /// Несколько тиков подряд копятся, а не заменяют друг друга: 0.25 + 0.25 + 0.5 = 1.0 с = 20.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn successive_scene_ticks_accumulate_into_one_offset() {
        let _audio = crate::test_support::audio_singleton();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let mut menu = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
        let held = TestCtx::new();
        let mut ctx = held.ctx();
        for seconds in [0.25_f32, 0.25, 0.5] {
            menu.tick(Duration::from_secs_f32(seconds), &mut ctx);
        }
        assert_eq!(
            menu.credits.as_ref().map(CreditsRoll::advance),
            Some(20),
            "0.25 + 0.25 + 0.5 секунды -- это ровно двадцать пикселей"
        );
    }

    /// ⛔ Прокрутка — свойство ОДНОЙ формы, а не всех: слот 37 переопределяет только `CreditsMenu`.
    /// Обе стороны — на `MainMenu` роли нет вовсе, и уход с титров её уносит.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn no_form_but_the_credits_has_a_roll_at_all() {
        let _audio = crate::test_support::audio_singleton();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        for name in ["MainMenu", "GameMenu", "OptionsMenu", "VideoMenu"] {
            let mut menu = MenuScene::open(assets.clone(), name, SystemConfig::default());
            assert!(menu.credits.is_none(), "{name} не крутит титры");
            menu.tick(Duration::from_secs_f32(5.0), &mut ctx);
            assert!(menu.credits.is_none(), "{name} после тика");
        }

        let mut credits = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
        assert!(credits.credits.is_some());
        credits.tick(Duration::from_secs_f32(5.0), &mut ctx);
        assert_eq!(
            credits.credits.as_ref().map(CreditsRoll::advance),
            Some(100)
        );
        // ...а Escape уводит на `MainMenu` и роль исчезает вместе с формой.
        assert!(matches!(
            credits.on_event(press(KeyCode::Escape), &mut ctx),
            SceneCmd::Redraw
        ));
        assert_eq!(credits.active, "MainMenu");
        assert!(credits.credits.is_none());
    }

    /// Кадр титров — это плитка плюс текст, а не чёрный прямоугольник.
    ///
    /// ⛔ И ни одного пикселя ключа прозрачности: плитки грузятся тем же
    /// [`skin_ui::tga::decode_picture`], что и остальной интерфейс.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_credits_frame_carries_a_tile_and_moving_text() {
        let _audio = crate::test_support::audio_singleton();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        let assets = std::rc::Rc::new(Assets::new(base));
        let mut menu = MenuScene::open(assets, "CreditsMenu", SystemConfig::default());
        assert_eq!(
            menu.credits.as_ref().and_then(CreditsRoll::tile_path),
            Some("pictures/interface/credits/newtile_01.tga")
        );
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        let fingerprint = |canvas: &Canvas| {
            canvas.px.iter().fold(0u64, |acc, pixel| {
                acc.wrapping_mul(31).wrapping_add(u64::from(*pixel))
            })
        };
        let first = menu.render(&mut ctx);
        assert_eq!((first.w, first.h), (800, 600));
        assert_ne!(
            first
                .px
                .iter()
                .filter(|pixel| **pixel != 0xFF00_0000)
                .count(),
            0,
            "плитка обязана лечь на кадр"
        );
        assert_eq!(
            first
                .px
                .iter()
                .filter(|pixel| skin_ui::tga::is_source_color_key(**pixel))
                .count(),
            0,
            "ключ прозрачности утёк в кадр"
        );

        // Первый кадр -- ОДНА плитка: конструктор подбивает роль 34 пустыми строками
        // (`0x258 / 18 + 1`), то есть 612 пикселями, а коробка высотой 599. Пока сдвиг меньше 13,
        // ни одной буквы на экране нет, и это оригинал, а не пустой экран.
        //
        // Две секунды -- сорок пикселей, и текст выезжает снизу.
        menu.tick(Duration::from_secs_f32(2.0), &mut ctx);
        let moved = menu.render(&mut ctx);
        assert_ne!(
            fingerprint(&first),
            fingerprint(&moved),
            "текст обязан выехать в коробку"
        );
        // ...и продолжает ехать.
        menu.tick(Duration::from_secs_f32(1.0), &mut ctx);
        let further = menu.render(&mut ctx);
        assert_ne!(fingerprint(&moved), fingerprint(&further));
    }

    /// `OptionsMenu` is a backdrop carrying a child dialog, not a menu of buttons: zero hotspots
    /// and a built `OptionsScreen`. Both sides -- `MainMenu` has the buttons and no dialog.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_options_menu_is_pure_decoration_and_carries_the_settings_dialog() {
        let _audio = crate::test_support::audio_singleton();
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            eprintln!("skip: the game data tree is not mounted");
            return;
        }
        let assets = std::rc::Rc::new(Assets::new(base));

        let options = MenuScene::open(assets.clone(), "OptionsMenu", SystemConfig::default());
        assert_eq!(
            options.hotspots.len(),
            0,
            "the five `widget` rows are decoration -- `ok`/`cancel` of the child dialog are the way out"
        );
        assert!(
            options.options.is_some(),
            "the child `OptionsScreen` dialog must be built with the form"
        );
        // The five rows are still DRAWN where their art exists -- and it mostly does not: they name
        // `MainMenu/video|audio|gameplay|system|back.tga`, of which only `video.tga` and `back.tga`
        // are shipped at all. That the other three are missing is itself the evidence that these
        // rows are leftovers rather than a working menu.
        assert_eq!(options.static_images.len(), 2);
        assert_eq!(options.videos.len(), 5, "the bink decorations still play");

        let main = MenuScene::open(assets, "MainMenu", SystemConfig::default());
        assert!(
            main.options.is_none(),
            "no other form owns an OptionsScreen"
        );
        assert_eq!(main.hotspots.len(), 5);
    }

    /// ⛔ **A level starts on the settings the player has JUST applied.**
    ///
    /// The whole reason [`crate::core::config::registry`] exists: the options screen is one click
    /// away from `new`, `ok` (`sub_4811A0`) writes the registry, and the level loader is handed
    /// what the registry says at that moment — never a snapshot from when the menu was built. The
    /// scene is deliberately constructed with a stale `SystemConfig` that says the OPPOSITE, so an
    /// implementation that kept and read it would be caught here.
    ///
    /// Driven the way a player drives it: a real click on a real checkbox of the shipped `Video`
    /// page, then a real click on `ok`.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_started_level_is_handed_the_settings_the_options_screen_just_wrote() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            eprintln!("skip: the game data tree is not mounted");
            return;
        }
        // `ok` writes a real `system.cfg`; send it to a scratch directory, not the developer's.
        let _scratch = crate::core::config::testing::ScratchConfigDir::new("menu-into-game");
        // ⛔ Touch the registry BEFORE seeding it. `init_registry`'s `OnceLock::set` path drops its
        // value outright when a sibling test's first `registry()` call wins the race, and then this
        // test runs against whatever `system.cfg` that first touch happened to load. Forcing the
        // initialization first makes `init_registry` take its overwrite-under-the-lock branch.
        let _ = registry();
        crate::core::config::init_registry(SystemConfig::default());

        // The stale clone says `marks_on_walls = 1`, which is also `sub_4908A0`'s own default --
        // the player is about to turn it OFF.
        let stale = SystemConfig::parse("game.marks_on_walls \"1\"\r\n");
        let mut menu = MenuScene::open(std::rc::Rc::new(Assets::new(base)), "OptionsMenu", stale);
        assert_eq!(
            menu.level_settings().int("game.marks_on_walls"),
            1,
            "the session starts at the registered default"
        );

        // `marks` is record 0 of `SETTINGS`, on the `Video` page the dialog opens on.
        let rect = menu
            .options
            .as_ref()
            .expect("OptionsMenu carries the dialog")
            .control_rect(0)
            .expect("the `marks` checkbox");
        let (x, y) = ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2);
        menu.pump_options(UiEvent::MouseMove { x, y });
        menu.pump_options(UiEvent::MouseDown);
        menu.pump_options(UiEvent::MouseUp);
        assert_eq!(
            menu.level_settings().int("game.marks_on_walls"),
            1,
            "a staged widget has not been applied yet -- only `ok` applies"
        );

        // `ok` is `118,378,209,416` in `OptionsScreen.txt`, plus the dialog's own (164, 90).
        let (ok_x, ok_y) = (164 + 163, 90 + 397);
        menu.pump_options(UiEvent::MouseMove { x: ok_x, y: ok_y });
        menu.pump_options(UiEvent::MouseDown);
        let closed = menu.pump_options(UiEvent::MouseUp);
        assert!(
            matches!(closed, Some(SceneCmd::Redraw)),
            "`ok` applies and leaves the OptionsMenu"
        );
        assert_eq!(menu.active, "MainMenu");

        // And THIS is what the starting level is handed.
        assert_eq!(
            menu.level_settings().get_str("game.marks_on_walls"),
            Some("0"),
            "the level must see what the player just applied, not the clone this scene was built with"
        );
        assert_eq!(menu.level_settings().int("game.marks_on_walls"), 0);

        // ...and the transition that consumes it still runs end to end.
        assert!(matches!(menu.act(MenuAction::Game), SceneCmd::Redraw));
        assert_eq!(menu.active, "GameMenu");
        assert!(
            matches!(menu.act(MenuAction::NewGame), SceneCmd::Switch(_)),
            "`new` starts a level (or its diagnostic), it does not sit still"
        );
        // The registry is process-wide; leave it on the registered defaults rather than on this
        // test's edit.
        crate::core::config::init_registry(SystemConfig::default());
    }

    /// B2/1b: the settings dialog is ONE object that survives leaving `OptionsMenu`.
    ///
    /// `MenuMgr::SetActiveForm` (`sub_47B240`) never destroys a form — it looks it up by name
    /// (`sub_48A730`: find, build only if absent) and activates it. `back` out of the settings is
    /// `sub_479E10` routing to `MainMenu`, not a teardown. So a value staged but not applied, the
    /// tab the player was on, and the raised `dirtyNew` flag all have to be there on the way back —
    /// and the next `ok` must apply that older edit, which is exactly what a rebuilt dialog lost.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn leaving_the_settings_dialog_and_coming_back_keeps_what_was_staged() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            eprintln!("skip: the game data tree is not mounted");
            return;
        }
        let _scratch = crate::core::config::testing::ScratchConfigDir::new("menu-dialog-parked");
        let _ = registry();
        crate::core::config::init_registry(SystemConfig::default());

        let mut menu = MenuScene::open(
            std::rc::Rc::new(Assets::new(base)),
            "OptionsMenu",
            SystemConfig::default(),
        );

        // Flip `marks` (record 0) without pressing `ok`, and note the tab is `Video`.
        let rect = menu
            .options
            .as_ref()
            .expect("OptionsMenu carries the dialog")
            .control_rect(0)
            .expect("the `marks` checkbox");
        let (x, y) = ((rect.l + rect.r) / 2, (rect.t + rect.b) / 2);
        menu.pump_options(UiEvent::MouseMove { x, y });
        menu.pump_options(UiEvent::MouseDown);
        menu.pump_options(UiEvent::MouseUp);
        let staged = menu.options.as_ref().expect("still open").staged_value(0);
        assert_eq!(staged, 0.0, "the checkbox was ticked off but not applied");
        assert_eq!(
            menu.level_settings().int("game.marks_on_walls"),
            1,
            "nothing has reached the registry -- only `ok` applies"
        );

        // Leave the way `back` does, and come back.
        assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
        assert_eq!(menu.active, "MainMenu");
        assert!(menu.options.is_none(), "the dialog is down...");
        assert!(menu.parked_options.is_some(), "...but not destroyed");
        assert!(matches!(menu.act(MenuAction::Options), SceneCmd::Redraw));
        assert_eq!(menu.active, "OptionsMenu");

        assert_eq!(
            menu.options.as_ref().expect("open again").staged_value(0),
            staged,
            "⛔ the staged edit must survive the round trip -- a rebuilt dialog would read 1 again"
        );

        // ...and the next `ok` applies that older edit, which is the whole observable point.
        let (ok_x, ok_y) = (164 + 163, 90 + 397);
        menu.pump_options(UiEvent::MouseMove { x: ok_x, y: ok_y });
        menu.pump_options(UiEvent::MouseDown);
        menu.pump_options(UiEvent::MouseUp);
        assert_eq!(
            menu.level_settings().get_str("game.marks_on_walls"),
            Some("0"),
            "⛔ the edit made before `back` is what `ok` writes now"
        );

        crate::core::config::init_registry(SystemConfig::default());
    }

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn real_game_menu_builds_five_buttons_including_the_inert_pair() {
        let _audio = crate::test_support::audio_singleton();
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            return;
        }
        let menu = MenuScene::open(
            std::rc::Rc::new(Assets::new(base)),
            "GameMenu",
            SystemConfig::default(),
        );
        assert_eq!(menu.hotspots.len(), 5);
        assert!(menu
            .hotspots
            .iter()
            .any(|hotspot| hotspot.action == MenuAction::Multiplayer));
        assert!(menu
            .hotspots
            .iter()
            .any(|hotspot| hotspot.action == MenuAction::Training));
    }

    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn real_main_menu_builds_five_buttons_and_five_video_decorations() {
        let _audio = crate::test_support::audio_singleton();
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            return;
        }
        let menu = MenuScene::open(
            std::rc::Rc::new(Assets::new(base)),
            "MainMenu",
            SystemConfig::default(),
        );
        assert_eq!(menu.hotspots.len(), 5);
        assert_eq!(menu.videos.len(), 5);
        assert!(menu.hotspots.iter().all(|hotspot| {
            hotspot.images.normal.is_some()
                && hotspot.images.selected.is_some()
                && hotspot.images.pressed.is_some()
        }));
    }

    /// Дефект живого прогона 2026-08-14: кнопка «ВИДЕО» приезжала сплошным голубым, и голубые
    /// полосы шли по краю рамки настроек и вокруг `ОК`/`ОТМЕНА`.
    ///
    /// Голубой — ключ прозрачности ([`skin_ui::tga::SOURCE_COLOR_KEY`]), а не цвет. Проверяем по
    /// шипнутым файлам и на СОБРАННОМ кадре: у исходных растров ключевые пиксели есть, у кадра —
    /// ни одного.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_real_menu_and_options_screens_render_without_one_cyan_pixel() {
        let _audio = crate::test_support::audio_singleton();
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            return;
        }
        let assets = Assets::new(base);
        // Сначала — что чинить есть что: сырой растр кнопки на 64% состоит из ключа.
        let raw = std::fs::read(assets.asset("pictures/interface/MainMenu/video.tga")).unwrap();
        let unkeyed = skin_ui::tga::decode(&raw).unwrap();
        assert_eq!(
            unkeyed
                .px
                .iter()
                .filter(|pixel| skin_ui::tga::is_source_color_key(**pixel))
                .count(),
            1698
        );

        let mut menu = MenuScene::open(
            std::rc::Rc::new(assets),
            "MainMenu",
            SystemConfig::default(),
        );
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        for step in 0..2 {
            if step == 1 {
                assert!(matches!(menu.act(MenuAction::Options), SceneCmd::Redraw));
            }
            let frame = menu.render(&mut ctx);
            let cyan = frame
                .px
                .iter()
                .filter(|pixel| skin_ui::tga::is_source_color_key(**pixel))
                .count();
            assert_eq!(cyan, 0, "step {step}: ключ прозрачности утёк в кадр");
            // И ключевые места стали ЧЁРНЫМИ, а не дырами: единственные непрозрачные пиксели
            // кадра — чистый ноль из ещё не декодированной подложки видео-виджета, которую
            // `VideoWidget::composite` кладёт копированием (это его давняя повадка, не наша).
            assert!(frame
                .px
                .iter()
                .all(|pixel| pixel >> 24 == 0xFF || *pixel == 0));
        }
    }

    /// Диалог роликов действительно ПОПАДАЕТ в кадр, а не просто существует в поле.
    ///
    /// Три независимые проверки: ключ прозрачности в кадр не течёт (картинки диалога грузятся
    /// `decode_picture`, как весь остальной интерфейс); кадр с диалогом отличается от кадра без
    /// него; и подсветка реально ездит — после ↓ меняются пиксели ровно в полосе строки 1
    /// (`87+32 = 119` плюс сдвиг листа `90`), а полоса строки 0 возвращается к подложке.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn the_film_list_reaches_the_frame_and_its_highlight_moves() {
        let _audio = crate::test_support::audio_singleton();
        let _registry = lock_registry();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: дерево игры не смонтировано");
            return;
        };
        with_movie_mask(255);
        let mut menu = MenuScene::open(
            std::rc::Rc::new(Assets::new(base)),
            "VideoMenu",
            SystemConfig::default(),
        );
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        let with_dialog = menu.render(&mut ctx);
        assert_eq!(
            with_dialog
                .px
                .iter()
                .filter(|pixel| skin_ui::tga::is_source_color_key(**pixel))
                .count(),
            0,
            "ключ прозрачности утёк в кадр"
        );

        // Полоса строки `i` в экранных координатах: `y = 90 + 87 + 32i`, `x` внутри `66..396`+164.
        let stripe = |canvas: &Canvas, row: i32| -> u64 {
            let y = (90 + 87 + 32 * row + 13) as u32;
            (164 + 66..164 + 396).fold(0u64, |acc, x| {
                acc.wrapping_mul(31)
                    .wrapping_add(u64::from(canvas.get(x as u32, y)))
            })
        };
        let (row0_before, row1_before) = (stripe(&with_dialog, 0), stripe(&with_dialog, 1));
        let row2_before = stripe(&with_dialog, 2);

        // Тот же кадр без ребёнка — подложка формы одна.
        let parked = menu.video.take();
        let without = menu.render(&mut ctx);
        assert_ne!(
            stripe(&without, 0),
            row0_before,
            "без диалога полоса первой строки другая"
        );
        menu.video = parked;

        assert!(matches!(
            menu.on_event(press(KeyCode::ArrowDown), &mut ctx),
            SceneCmd::Redraw
        ));
        let moved = menu.render(&mut ctx);
        assert_ne!(stripe(&moved, 0), row0_before, "подсветка ушла со строки 0");
        assert_ne!(stripe(&moved, 1), row1_before, "...и встала на строку 1");
        // ...и ровно на эти две строки: сдвиг подсветки — не перерисовка всего списка.
        assert_eq!(
            stripe(&moved, 2),
            row2_before,
            "третья строка не должна меняться от хода подсветки"
        );
        crate::core::config::init_registry(SystemConfig::default());
    }

    #[test]
    fn film_scene_switches_when_queue_drains() {
        let _audio = crate::test_support::audio_singleton();
        let mut film = FilmScene::from_clips(
            vec![FilmClip::playing(Box::new(OneFrame), None)],
            SceneNode::Canvas(Box::new(EmptyScene)),
        );
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };

        assert!(matches!(
            film.tick(Duration::from_millis(100), &mut ctx),
            SceneCmd::Switch(_)
        ));
    }

    #[test]
    fn deferred_film_target_is_created_once_only_after_the_final_film() {
        let _audio = crate::test_support::audio_singleton();
        let calls = std::rc::Rc::new(std::cell::Cell::new(0));
        let factory_calls = calls.clone();
        let mut film = FilmScene::from_clips_deferred(
            vec![
                FilmClip::playing(Box::new(OneFrame), None),
                FilmClip::playing(Box::new(OneFrame), None),
            ],
            move || {
                factory_calls.set(factory_calls.get() + 1);
                SceneNode::Canvas(Box::new(EmptyScene))
            },
        );
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };

        assert_eq!(
            calls.get(),
            0,
            "construction must not load the route target"
        );
        assert!(matches!(
            film.tick(Duration::from_millis(100), &mut ctx),
            SceneCmd::Redraw
        ));
        assert_eq!(
            calls.get(),
            0,
            "intermediate films must not load the route target"
        );
        assert!(matches!(
            film.tick(Duration::from_millis(100), &mut ctx),
            SceneCmd::Switch(SceneNode::Canvas(_))
        ));
        assert_eq!(calls.get(), 1, "final film creates the target exactly once");
    }

    /// п.16 аудита (docs/archive/audit/2026-09-28-port-vs-original-audit.md §A3): бут-ролики
    /// играют ДО меню. У оригинала `sub_46BCE0` крутится синхронно в конструкторе Shell, а
    /// `MenuMgr`/`External` (единственный стартующий тему MAINMENU ≙ `sub_477860` →
    /// `sub_47A8D0`) создаются лениво из главного цикла — ПОСЛЕ роликов. Маршрут бута обязан
    /// строиться отложенно: пока плёнка идёт, ни `MenuScene`, ни его темы не существует.
    #[test]
    fn boot_films_defer_the_main_menu_and_its_theme_until_the_playlist_ends() {
        let _lock = crate::test_support::audio_singleton();
        let (dir, _capture) = menu_theme_rig();
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));
        let plan = crate::core::boot::BootPlan {
            films: vec!["a", "b"],
            route: crate::core::boot::Route::MainMenu,
        };
        let node = crate::shell::app::boot_film_scene(
            vec![
                FilmClip::playing(Box::new(OneFrame), None),
                FilmClip::playing(Box::new(OneFrame), None),
            ],
            assets,
            &plan,
            &crate::core::cli::LaunchOptions::default(),
            &SystemConfig::default(),
        );
        let SceneNode::Canvas(mut film) = node else {
            panic!("бут-ролики живут на Canvas-сцене FilmScene");
        };
        let held = TestCtx::new();
        let mut ctx = held.ctx();

        // Первый тик: первый клип доиграл, очередь перешла на второй — меню ещё НЕТ.
        assert!(matches!(
            film.tick(Duration::from_millis(50), &mut ctx),
            SceneCmd::Redraw
        ));
        assert_eq!(
            playing_theme(),
            None,
            "пока идут бут-ролики, тема MAINMENU не заводится: меню построено быть не обязано"
        );

        // Второй тик: очередь иссякла — маршрут строится ТОЛЬКО ТЕПЕРЬ, и его тема заводится.
        let switched = film.tick(Duration::from_millis(50), &mut ctx);
        let SceneCmd::Switch(next) = switched else {
            panic!("очередь плёнок иссякла — Switch на маршрут (MenuScene)");
        };
        assert_eq!(
            playing_theme(),
            Some("MAINMENU".to_owned()),
            "меню строится ПОСЛЕ роликов: тема MAINMENU заводится на входе в меню, не раньше"
        );
        let menu_is_main = match next {
            SceneNode::Canvas(scene) => scene.as_any().downcast_ref::<MenuScene>().is_some(),
            SceneNode::Gpu(_) => false,
        };
        assert!(
            menu_is_main,
            "маршрутом бута после роликов обязан быть MenuScene"
        );
        muffle::Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// п.16 (вторая половина): на время ЛЮБОГО плейлиста оригинал глушит весь ISound
    /// [ДИЗ `sub_46BCE0`: вход `vt[13](0,1)`, выход `vt[13](0,0)`]. Тема при этом НЕ
    /// останавливается — глохнет: по выходу из плейлиста слышна снова без перезапуска.
    #[test]
    fn a_film_playlist_mutes_isound_for_its_duration_and_restores_it_after() {
        let _lock = crate::test_support::audio_singleton();
        let (dir, capture) = menu_theme_rig();
        muffle::Sound::with(|sound| sound.play_theme("MAINMENU"));
        assert!(
            capture_audible(&capture),
            "предусловие: тема меню слышна в смеси"
        );

        let mut film = FilmScene::overlay(vec![FilmClip::playing(Box::new(OneFrame), None)]);
        assert_eq!(
            playing_theme(),
            Some("MAINMENU".to_owned()),
            "плейлист тему не останавливает — она глохнет, а живёт"
        );
        assert!(
            capture_silent(&capture),
            "пока плейлист идёт, ISound заглушен (sub_46BCE0 vt[13](0,1))"
        );

        // Очередь иссякла — мьют снят, тема слышна снова.
        let held = TestCtx::new();
        let mut ctx = held.ctx();
        film.tick(Duration::from_millis(50), &mut ctx);
        assert!(film.is_done(), "клип доиграл — оверлей готов к снятию");
        assert!(
            capture_audible(&capture),
            "выход из плейлиста снимает мьют (vt[13](0,0)): тема снова слышна"
        );
        muffle::Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Рендерить захват, пока в смеси не появится звук (команды применяются в render).
    /// Пауза между блоками — стриминг-поток темы наполняет буфер асинхронно
    /// (`sync_channel(4)`), без паус рендер обгоняет наполнение и даёт ложную тишину.
    fn capture_audible(capture: &muffle::CaptureHandle) -> bool {
        for _ in 0..600 {
            std::thread::sleep(Duration::from_millis(4));
            if capture
                .render_block(2048)
                .iter()
                .any(|sample| sample.abs() > 0.05)
            {
                return true;
            }
        }
        false
    }

    /// Рендерить захват после мьюта: сперва прогнать очередь команд (мьют применяется в
    /// render, не мгновенно), затем окно проверки. Живость потока доказана ЗАРАНЕЕ —
    /// `capture_audible` прямо перед этим; молчать смесь может только от мьюта.
    fn capture_silent(capture: &muffle::CaptureHandle) -> bool {
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(4));
            capture.render_block(2048);
        }
        (0..24).all(|_| {
            std::thread::sleep(Duration::from_millis(4));
            !capture
                .render_block(2048)
                .iter()
                .any(|sample| sample.abs() > 1e-4)
        })
    }

    // музыка главного меню и титров ----------------------------------------------
    //
    // Оригинал: конструктор оболочки меню (`sub_477860`) зовёт `sub_47A8D0` — создать
    // `IThemeSession` и сыграть блок `"MAINMENU"` из `interface.seng` (nightcity.ogg,
    // `repeat`). Подформы (`GameMenu`/`OptionsMenu`/`VideoMenu`) тему не трогают. Показ
    // титров (`sub_477050(1)`) играет `"CREDITS"` (title01.ogg), уход с титров
    // (`sub_477050(0)`) сессию уничтожает — MAINMENU после титров НЕ возобновляется
    // (поле `MenuMgr+0x60` внутри жизни меню никем не обнуляется). Вход в игру
    // (`sub_630350`) останавливает тему парой create/destroy сессии. Разведка —
    // `recon/annotations/kdgame-kdr126.jsonl`.

    /// Аудио-риг для меню-тестов: temp dir + оба меню-блока. Синглтон процессный —
    /// под общим замком [`crate::test_support::audio_singleton`].
    fn menu_theme_rig() -> (std::path::PathBuf, muffle::CaptureHandle) {
        let dir = std::env::temp_dir().join(format!(
            "kdgame-menu-theme-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(dir.join("sounds")).unwrap();
        std::fs::write(
            dir.join("sounds").join("tone.wav"),
            muffle::testutil::wav_i16(44100, 2, &vec![9000i16; 44100 * 2]),
        )
        .unwrap();
        let format = muffle::pcm::AudioFormat {
            rate: 44100,
            channels: 2,
        };
        let (backend, capture) = muffle::CaptureBackend::new(format);
        muffle::Sound::init(
            Box::new(backend),
            std::sync::Arc::new(muffle::DirSource::new(&dir)),
        )
        .expect("audio engine starts");
        muffle::Sound::with(|s| {
            s.load_script(
                "theme MAINMENU { repeat; file \"sounds/tone.wav\"; } \
                 theme CREDITS { repeat; file \"sounds/tone.wav\"; }",
            )
            .unwrap()
        });
        (dir, capture)
    }

    fn playing_theme() -> Option<String> {
        muffle::Sound::with(|s| s.debug_theme_name()).flatten()
    }

    /// Весь маршрут меню СОБЫТИЯМИ: открытие главного меню заводит MAINMENU, подформы
    /// её не трогают, титры подменяют её на CREDITS, возврат из титров оставляет тишину
    /// (оригинал MAINMENU после титров не возобновляет), вход в игру тему останавливает.
    #[test]
    fn the_main_menu_plays_its_theme_credits_swap_it_and_the_game_stops_it() {
        let _lock = crate::test_support::audio_singleton();
        let (dir, _capture) = menu_theme_rig();
        let assets = std::rc::Rc::new(Assets::new("/nonexistent".into()));

        // Само слово бага: «нет музыки в главном меню — должна быть».
        let mut menu = MenuScene::open(assets.clone(), "MainMenu", SystemConfig::default());
        assert_eq!(
            playing_theme(),
            Some("MAINMENU".to_owned()),
            "открытие главного меню обязано завести тему MAINMENU"
        );

        // Подформы тему не трогают.
        assert!(matches!(menu.act(MenuAction::Game), SceneCmd::Redraw));
        assert_eq!(menu.active, "GameMenu");
        assert_eq!(playing_theme(), Some("MAINMENU".to_owned()));
        assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
        assert_eq!(menu.active, "MainMenu");

        // Титры подменяют тему (у muffle одна активная тема).
        assert!(matches!(menu.act(MenuAction::Credits), SceneCmd::Redraw));
        assert_eq!(menu.active, "CreditsMenu");
        assert_eq!(
            playing_theme(),
            Some("CREDITS".to_owned()),
            "показ титров играет CREDITS (sub_477050(1))"
        );

        // Возврат из титров: сессия титров уничтожена, MAINMENU не возобновляется —
        // меню молчит до следующей перестройки оболочки (оригинал, [ВЫВ по ДИЗ]).
        assert!(matches!(menu.act(MenuAction::Back), SceneCmd::Redraw));
        assert_eq!(menu.active, "MainMenu");
        assert_eq!(
            playing_theme(),
            None,
            "после титров тишина: MAINMENU не возобновляется (sub_477050(0))"
        );

        // Вход в игру останавливает тему (≈ sub_630350: пара create/destroy сессии) —
        // даже если перед этим меню было перестроено и MAINMENU играл.
        let mut fresh = MenuScene::open(assets.clone(), "MainMenu", SystemConfig::default());
        assert_eq!(playing_theme(), Some("MAINMENU".to_owned()));
        assert!(matches!(fresh.act(MenuAction::Game), SceneCmd::Redraw));
        assert!(matches!(
            fresh.act(MenuAction::NewGame),
            SceneCmd::Switch(_)
        ));
        assert_eq!(
            playing_theme(),
            None,
            "переход меню -> игра останавливает меню-тему"
        );

        muffle::Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // звук роликов ---------------------------------------------------------------
    //
    // У оригинала дорожку `.bik` играет сам Bink своим DirectSound-буфером, МИМО ISound —
    // поэтому в порту дорожка `<stem>.ogg` идёт корневой группой 0 и стопится вместе с
    // роликом (финал или скип). `[ДАН]`: у всех 8 Video/*.bik дорожка 1 и рядом лежит
    // .ogg; у binks-kdr/*.bik дорожек 0 — петли меню идут через WidgetKind::Video, немые.

    fn film_audio_rig() -> (std::path::PathBuf, muffle::CaptureHandle) {
        let dir = std::env::temp_dir().join(format!(
            "kdgame-film-audio-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("film.wav"),
            muffle::testutil::wav_i16(44100, 2, &vec![9000i16; 44100 * 4]),
        )
        .unwrap();
        let format = muffle::pcm::AudioFormat {
            rate: 44100,
            channels: 2,
        };
        let (backend, capture) = muffle::CaptureBackend::new(format);
        muffle::Sound::init(
            Box::new(backend),
            std::sync::Arc::new(muffle::DirSource::new(&dir)),
        )
        .expect("audio engine starts");
        (dir, capture)
    }

    /// Ролик с дорожкой: звук жив, пока ролик не кончился; скип режет его.
    #[test]
    fn a_film_clip_plays_its_soundtrack_and_skipping_cuts_it() {
        let _lock = crate::test_support::audio_singleton();
        let (dir, capture) = film_audio_rig();
        let mut film = FilmScene::from_clips(
            vec![FilmClip::playing(
                Box::new(OneFrame),
                Some("film.wav".to_owned()),
            )],
            SceneNode::Canvas(Box::new(EmptyScene)),
        );
        assert!(
            film.film_audio_playing(),
            "дорожка ролика обязана играть сразу после открытия"
        );

        // Скип: Space (46C2CC) режет и картинку, и звук. §A10: мышь ролик больше не
        // пропускает — цикл оригинала читает только Space/Esc.
        let held = TestCtx::new();
        let mut ctx = held.ctx();
        assert!(matches!(
            film.on_event(
                UiEvent::Key {
                    code: winit::keyboard::KeyCode::Space,
                    state: UiElementState::Pressed,
                    repeat: false,
                },
                &mut ctx
            ),
            SceneCmd::Switch(_)
        ));
        for _ in 0..32 {
            if !film.film_audio_playing() {
                break;
            }
            capture.render_block(2048);
        }
        assert!(!film.film_audio_playing(), "скип обязан остановить дорожку");
        muffle::Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Клип без дорожки — немой (петли меню / нет .ogg), и это не паника.
    #[test]
    fn a_clip_without_audio_is_silent_by_design() {
        let _lock = crate::test_support::audio_singleton();
        let (dir, _capture) = film_audio_rig();
        let mut film = FilmScene::from_clips(
            vec![FilmClip::playing(Box::new(OneFrame), None)],
            SceneNode::Canvas(Box::new(EmptyScene)),
        );
        assert!(!film.film_audio_playing());
        let held = TestCtx::new();
        let ctx = held.ctx();
        let cmd = {
            let mut ctx = ctx;
            // §A10: пропускает только Space — мышь у цикла оригинала не работает.
            film.on_event(
                UiEvent::Key {
                    code: winit::keyboard::KeyCode::Space,
                    state: UiElementState::Pressed,
                    repeat: false,
                },
                &mut ctx,
            )
        };
        assert!(matches!(cmd, SceneCmd::Switch(_)));
        muffle::Sound::shutdown();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Логический путь дорожки: рядом с `<stem>.h264` лежит `<stem>.ogg` в `Video/`.
    #[test]
    fn film_audio_is_the_ogg_beside_the_transcode() {
        let assets = Assets::new("/game".into());
        assert_eq!(assets.film_audio("intro"), "video/intro.ogg");
        assert_eq!(assets.film_audio("episode1"), "video/episode1.ogg");
    }

    // -- §A10 (п. R4): карточка ошибки на месте несуществующего ролика -------------------------

    /// Карточка ошибки ДЕРЖИТ очередь: кадров нет (`frames_shown` стоит), тик не двигает
    /// очередь (не Switch), мышь не работает (§A10 п. R2), Space идёт дальше, Esc кончает всё.
    /// Оригинал на месте этой карточки бросает `CasusImprovisus` c `mainmenu_no_film`.
    #[test]
    fn a_missing_film_becomes_an_error_card_that_holds_the_queue() {
        let _audio = crate::test_support::audio_singleton();
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        // Очередь: карточка + один настоящий клип; шрифт не нужен — мерим механику, не пиксели.
        let mut film = FilmScene::from_clips(
            vec![
                FilmClip::error_card(
                    "Вставьте диск Б и перезапустите игру.".to_owned(),
                    "nope",
                    None,
                ),
                FilmClip::playing(Box::new(OneFrame), None),
            ],
            SceneNode::Canvas(Box::new(EmptyScene)),
        );

        // Кадров нет, тик не заканчивает карточку сама.
        for _ in 0..8 {
            assert!(matches!(
                film.tick(Duration::from_millis(50), &mut ctx),
                SceneCmd::Redraw
            ));
        }
        assert_eq!(film.frames_shown(), 0, "у карточки нет кадров");

        // Мышь карточку не снимает — §A10 п. R2.
        assert!(matches!(
            film.on_event(UiEvent::MouseDown, &mut ctx),
            SceneCmd::Continue
        ));

        // Space — к следующему клипу (уже не карточка: кадры пошли).
        assert!(matches!(
            film.on_event(
                UiEvent::Key {
                    code: winit::keyboard::KeyCode::Space,
                    state: UiElementState::Pressed,
                    repeat: false,
                },
                &mut ctx
            ),
            SceneCmd::Redraw
        ));
        film.tick(Duration::from_millis(50), &mut ctx);
        assert!(
            film.frames_shown() > 0,
            "после карточки очередь дошла до настоящего клипа"
        );
    }

    /// Карточка ВИДИМА: с шрифтом из поставки на чёрном холсте появляются негёркие пиксели —
    /// тот же `.mlf`-тракт, что экран загрузки. Корпус-gated (шрифт `mila_s` из игры).
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn a_missing_film_error_card_paints_its_message() {
        let _audio = crate::test_support::audio_singleton();
        let Some(base) = shipped_game_dir() else {
            eprintln!("skip: KDR corpus not mounted");
            return;
        };
        let assets = Assets::new(base);
        let font = crate::shell::loading_screen::load_font(
            &assets,
            crate::shell::loading_screen::TITLE_FONT,
        )
        .expect("mila_s из поставки обязан грузиться");
        let sound = skin_ui::audio::SilentPlayer;
        let text = TextRenderer::from_bytes(BUNDLED_FONT);
        let mut ctx = SceneCtx {
            sound: &sound,
            text: &text,
            present: None,
        };
        let mut film = FilmScene::from_clips(
            vec![FilmClip::error_card(
                "Вставьте диск Б и перезапустите игру.".to_owned(),
                "nope",
                Some(font),
            )],
            SceneNode::Canvas(Box::new(EmptyScene)),
        );
        let canvas = film.render(&mut ctx);
        let painted = canvas.px.iter().filter(|&&px| px != 0xFF00_0000).count();
        assert!(
            painted > 100,
            "карточка обязана рисовать текст: {painted} негёрких пикселей мало"
        );
    }

    // -- W5g: амбиент главного меню (noise.txt / thunder.txt) -----------------------------------

    /// CP1251-фикстура того же граммата, что шипнутые файлы: заголовок, сэмплы с висячим
    /// TAB, обрыв на пустом имени.
    fn ambient_table(header: &str, rows: &[&str]) -> Vec<u8> {
        let mut text = format!("{header}\r\n");
        for row in rows {
            text.push_str(row);
            text.push_str("\r\n");
        }
        crate::logic::table::encode_cp1251(&text)
    }

    #[test]
    fn ambient_pool_parses_rows_until_an_empty_name() {
        let bytes = ambient_table(
            "Sample Description\t25",
            &[
                "sounds/interface/noise/car.wav\t",
                "sounds/interface/noise/police.wav\t",
                "",                  // строка без колонок — ПРОПУСК [ДИЗ 0x4781cb -> 0x478259]
                "\t",                // пустое имя — обрыв чтения [ДИЗ 0x4781e6 -> 0x47827E]
                "after/break.wav\t", // ...и эта строка уже не читается
            ],
        );
        let pool = AmbientPool::parse(&bytes);
        assert_eq!(
            pool.samples,
            [
                "sounds/interface/noise/car.wav",
                "sounds/interface/noise/police.wav"
            ]
        );
        assert_eq!(pool.period, 25, "atoi(cell(0,1)) заголовка");
        assert_eq!(pool.delay_secs, AMBIENT_DELAY_FIRST);
        assert_eq!(pool.next_fire, None);
    }

    #[test]
    fn ambient_pool_defaults_without_a_header_number() {
        // Второго столбца в заголовке нет — период остаётся литералом 40 [ДИЗ 0x478173].
        let bytes = ambient_table("Sample Description", &["a.wav\t"]);
        assert_eq!(AmbientPool::parse(&bytes).period, AMBIENT_PERIOD_DEFAULT);
        // Нечисловое поле — atoi даёт ноль, как у слотов раскладки.
        let bytes = ambient_table("Sample Description\tсразу", &["a.wav\t"]);
        assert_eq!(AmbientPool::parse(&bytes).period, 0);
        // Совсем пустой файл — только дефолты.
        let pool = AmbientPool::parse(&[]);
        assert!(pool.samples.is_empty());
        assert_eq!(pool.period, AMBIENT_PERIOD_DEFAULT);
    }

    #[test]
    fn ambient_first_tick_only_latches_the_clock() {
        let bytes = ambient_table("Sample Description\t30", &["n.wav\t"]);
        let mut pool = AmbientPool::parse(&bytes);
        let mut rng = AmbientRng::new(7);
        // Первый кадр: next_fire == 0.0 -> запомнить now и молчать [ДИЗ 0x47b465].
        assert_eq!(ambient_tick(&mut pool, 100.0, &mut rng), None);
        assert_eq!(pool.next_fire, Some(100.0));
        // Интервал ещё не вышел — тишина (comiss + jbe).
        assert_eq!(ambient_tick(&mut pool, 105.0, &mut rng), None);
    }

    #[test]
    fn ambient_fires_after_the_delay_and_redraws_it() {
        let bytes = ambient_table("Sample Description\t7", &["a.wav\t", "b.wav\t", "c.wav\t"]);
        let mut pool = AmbientPool::parse(&bytes);
        pool.delay_secs = 5.0;
        let mut rng = AmbientRng::new(11);
        assert_eq!(ambient_tick(&mut pool, 0.0, &mut rng), None);
        // 0.0 - 0.0 <= 5.0: на первом же кадре после защёлки — рано.
        assert_eq!(ambient_tick(&mut pool, 5.0, &mut rng), None);
        let fired = ambient_tick(&mut pool, 5.001, &mut rng).expect("интервал вышел");
        assert!(fired == "a.wav" || fired == "b.wav" || fired == "c.wav");
        assert_eq!(pool.next_fire, Some(5.001), "удар переставил часы");
        // Новый интервал -- rand() % 7 + 10, то есть [10, 17) [ДИЗ 0x47b4b8..0x47b4c9].
        assert!((10.0..17.0).contains(&pool.delay_secs));
        // И сразу снова тихо: новый интервал не меньше десяти секунд.
        assert_eq!(ambient_tick(&mut pool, 20.0, &mut rng), None);
    }

    #[test]
    fn ambient_determinism_same_seed_same_strikes() {
        let bytes = ambient_table("Sample Description\t30", &["a.wav\t", "b.wav\t"]);
        let run = |seed: u32| {
            let mut pool = AmbientPool::parse(&bytes);
            pool.delay_secs = 1.0;
            let mut rng = AmbientRng::new(seed);
            let mut strikes = Vec::new();
            ambient_tick(&mut pool, 0.0, &mut rng);
            let mut now = 0.0;
            for _ in 0..8 {
                now += 60.0;
                if let Some(sample) = ambient_tick(&mut pool, now, &mut rng) {
                    strikes.push((sample, pool.delay_secs));
                }
            }
            strikes
        };
        assert_eq!(run(42), run(42), "один сид -- одна последовательность");
        // Период 30: каждый интервал лежит в [10, 40).
        for (_, delay) in run(42) {
            assert!((10.0..40.0).contains(&delay));
        }
    }

    #[test]
    fn ambient_empty_pool_never_fires() {
        let mut pool = AmbientPool::default();
        let mut rng = AmbientRng::new(1);
        assert_eq!(ambient_tick(&mut pool, 0.0, &mut rng), None);
        assert_eq!(ambient_tick(&mut pool, 1000.0, &mut rng), None);
        assert_eq!(pool.next_fire, None, "пустой пул и часы не защёлкивает");
    }

    #[test]
    fn menu_ambient_plays_noise_then_thunder_into_the_log() {
        let noise = AmbientPool::parse(&ambient_table("Sample Description\t30", &["n.wav\t"]));
        let thunder = AmbientPool::parse(&ambient_table("Sample Description\t15", &["t.wav\t"]));
        let mut ambient = MenuAmbient::new(noise, thunder, 3);
        let mut player = WidgetSoundPlayer::default();
        // Первый тик защёлкивает часы, второй (интервал 10 с) ударяет оба пула.
        ambient.tick(Duration::from_secs(1), &mut player);
        assert!(player.played_log().is_empty());
        ambient.tick(Duration::from_secs(11), &mut player);
        // Порядок оригинала: noise, затем thunder [ДИЗ 0x47a7c8..0x47a7d3]; журнал ведётся
        // и без звуковой системы (безголовый тест меряет его, не звук).
        assert_eq!(player.played_log(), ["n.wav", "t.wav"]);
    }

    /// Корпус-гейт: шипнутые Noise.txt/Thunder.txt — 13 шумов периодом 30 и 3 грома периодом
    /// 15, все имена — файлы `sounds/interface/...`. БезGameData — пропуск.
    #[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
    #[test]
    fn shipped_noise_and_thunder_pools() {
        let base = crate::test_support::paths::game_dir();
        if !base.exists() {
            return;
        }
        let assets = Assets::new(base);
        let noise = read_ambient_pool(&assets, "Noise");
        assert_eq!(noise.samples.len(), 13, "13 шумовых сэмплов");
        assert_eq!(noise.period, 30);
        assert!(noise
            .samples
            .iter()
            .all(|s| s.starts_with("sounds/interface/")));
        assert!(noise
            .samples
            .contains(&"sounds/interface/noise/car.wav".to_owned()));
        let thunder = read_ambient_pool(&assets, "Thunder");
        assert_eq!(thunder.samples.len(), 3, "3 грома");
        assert_eq!(thunder.period, 15);
        assert!(thunder
            .samples
            .iter()
            .all(|s| s.starts_with("sounds/interface/thunder/")));
    }
}
