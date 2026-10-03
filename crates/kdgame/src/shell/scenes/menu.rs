//! Сцена меню (`MenuScene`): открытие экрана, действия кнопок, ввод и кадр.

use super::*;

/// One interactive menu screen. The whole menu graph lives inside the scene, so the outer winit
/// driver remains unaware of it. Like `MenuMgr` in the original, this holds no stack: exactly one
/// form is active and switching is `MenuMgr::SetActiveForm(name)` (`sub_47B240`).
pub struct MenuScene {
    pub(super) assets: Rc<Assets>,
    /// `str_res.txt`, loaded once: the original resolves a widget's `tip` KEY into text at LOAD
    /// time (`sub_48C2B0` -> `sub_5230E0`), not when the tip is shown, so the menu does too.
    pub(super) strings: StringTable,
    /// Name of the currently active form, ≙ `MenuMgr`'s active child. Doubles as the base name of
    /// its `Scripts/interface/<name>.txt` table -- that identity is the only thing the DATA fixes
    /// about the graph; which button leads where is code.
    pub(super) active: String,
    pub(super) background: Canvas,
    pub(super) static_images: Vec<(Canvas, i32, i32)>,
    pub(super) videos: Vec<VideoWidget>,
    pub(super) hotspots: Vec<Hotspot<MenuAction>>,
    /// Имена живых кнопок, по одному на каждый [`Self::hotspots`] (параллельный список).
    /// `[ДАН]` имя виджета из `Scripts/interface/<форма>.txt` — то, чем `sub_476B40` сравнивает
    /// строку; сам [`Hotspot`] его не несёт, а headless-прогонщику (`kdr-harness`) нужно:
    /// клик «по кнопке с таким-то именем» вычисляется из этой пары. Пополняется ТОЛЬКО там же,
    /// где [`Self::hotspots`] — в [`Self::load_active`].
    pub(super) hotspot_names: Vec<String>,
    /// W2: звуки состояний кнопок, по одному на каждый [`Self::hotspots`] (параллельный
    /// список, как [`Self::hotspot_names`]) ≙ три слота `WidgetSoundMgr` у кнопки. Пополняется
    /// и чистится ТОЛЬКО рядом с [`Self::hotspots`].
    pub(super) hotspot_sounds: Vec<WidgetSounds>,
    /// W2 ≙ `WidgetSoundMgr::Player`: играть/стоп блоки `interface.seng` для кнопок этой
    /// формы. Журнал имён — диагностический шов тестов.
    pub(super) widget_sounds: WidgetSoundPlayer,
    /// `OptionsScreen` is not a form: `sub_4757D0` builds it as a CHILD dialog of `OptionsMenu`
    /// (`operator new(0xA8)` -> `sub_47CCC0`, nested with `sub_45CDC0(this, child, 5)`), which is
    /// why `OptionsMenu.txt` holds nothing but a backdrop and five decorative rows. So it lives
    /// here, alongside the active form rather than instead of it, and exists only while
    /// `OptionsMenu` is the active form.
    pub(super) options: Option<OptionsScreenView>,
    /// The SAME dialog as [`Self::options`] while `OptionsMenu` is not the active form. See
    /// [`Self::load_active`] for why it is parked rather than dropped, and
    /// [`crate::level::scene::GameScene::parked_options`] for why this is two fields and not an
    /// object plus a flag.
    pub(super) parked_options: Option<OptionsScreenView>,
    /// Тот же узор, что и у [`Self::options`], и это НЕ совпадение: `VideoMenu` тоже не форма
    /// со списком, а подложка с дочерним диалогом. Ctor `sub_4758F0` кладёт в `+22`
    /// `sub_4759D0(operator new(0x8C))` — `VideoMenuImp` — и вкладывает его тем же швом
    /// `sub_45CDC0(this, child, 5)` `[ДИЗ]`. Своего кода у класса `VideoMenu` нет вовсе: 43 слота,
    /// единственный override — деструктор. Подробности — [`crate::shell::video_menu`].
    pub(super) video: Option<VideoMenuImpView>,
    /// Тот же диалог, пока `VideoMenu` не активная форма — паркуется по той же причине, что и
    /// [`Self::parked_options`]: `MenuMgr::SetActiveForm` (`sub_47B240`) ищет форму по имени и
    /// строит только отсутствующую, так что построенный однажды ребёнок переживает каждый уход на
    /// `MainMenu` вместе со своей строкой выбора.
    pub(super) parked_video: Option<VideoMenuImpView>,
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
    pub(super) credits: Option<CreditsRoll>,
    /// ≙ `sub_4799F0`: кнопка `exit` главного меню НЕ завершает процесс сама — она
    /// читает строку `mm_quit` и зовёт `sub_47A9C0` (QuestionBox), и только согласие ставит
    /// флаг выхода `[ДИЗ 479A59 call 47A9C0; 479A8A test esi,esi; 479A8C je; 479A93 mov eax+0xC,1]`.
    /// Прямой `SceneCmd::Quit` по клику был порт-упрощением. Пока вопрос открыт, он модален над
    /// всей формой — тот же строй, что у вопроса выхода игрового `OptionsDlg`
    /// (`GameScene::pump_ingame_menu`). Спросить нечем (нет `QuestionBox.txt`) — кнопка не
    /// делает ничего, как и у того выхода.
    pub(super) question: Option<QuestionBox>,
    /// Картинки/гарнитуры вопроса — тот же атлас, которым уровень рисует свои интерфейсные
    /// листы: меню — CPU-хост без GPU-квадов, и [`QuestionBox::composite`] собирает кадр из
    /// этих ресурсов. Заполняется один раз при открытии вопроса
    /// ([`Self::open_exit_question`]), тем же догрузом, что `GameScene::ensure_picture`.
    pub(super) question_resources: crate::level::ui::UiResources,
    pub(super) mouse: (i32, i32),
    /// ⛔ Is the left button HELD right now — the flag `skin_ui::window`'s own driver keeps as
    /// `Driver::down` and feeds to `Hotspot::on_mouse` from `dispatch_move`.
    ///
    /// This scene had no such flag and passed a literal `false` on every move, which made every
    /// menu button in the shipped game unclickable: `Hotspot::on_mouse` derives the whole state
    /// from `(inside, down)`, so one pixel of hand tremor between press and release turned
    /// `Pressed` back into `Hover` and `on_release` fired nothing. `exit` included.
    pub(super) mouse_down: bool,
    /// Двойной клик ЛКМ ≙ `0x70DA78`, который `CMouse` считает САМА (`sub_4AD130`, `case 12`).
    ///
    /// Живёт здесь, рядом с [`Self::mouse_down`], а не внутри диалога, ровно по устройству
    /// оригинала: снимок мыши один на всех потребителей, и флаг двойного клика в нём взводится
    /// один раз за нажатие. Правила и адреса — [`crate::shell::double_click`].
    pub(super) double_click: crate::shell::double_click::DoubleClick,
    pub(super) double_click_now: bool,
    /// Имя формы ДО текущей — «откуда уходим» для стопа темы титров
    /// (≙ `sub_477050(0)`, скрытие `CreditsMenu`). Роль [`Self::credits`] для этого
    /// не годится: на дереве без данных `CreditsRoll::open` даёт `None` и роль пуста,
    /// хотя форма титров была показана.
    pub(super) previous_active: String,
    /// Полноэкранный проигрыватель, поднятый `ok`-строки видеотеки, ПОВЕРХ ЭТОЙ
    /// ЖЕ сцены (≡ [`Self::film_playing`]). Оригинал зовёт проигрыватель (`sub_46AF10` →
    /// вложенный цикл `sub_46BCE0`) из обработчика существующего диалога и возвращается
    /// В НЕГО: ни один объект меню не заменяется. Порт раньше строил на возврат НОВЫЙ
    /// `MenuScene("VideoMenu")` — терялись выбранная строка и паркованные диалоги и
    /// повторно исполнялся жизненный цикл музыки оболочки. Здесь же меню просто замерает
    /// на время плёнки, как оно замерает под вопросом выхода, — и продолжается тем же
    /// экземпляром.
    pub(super) film: Option<FilmScene>,
    /// Экран списка сейвов — порт-эквивалент формы
    /// `LoadingMenu` (`47A1F0`, код 2). Таблицы `LoadingMenu.txt` в дереве нет (форма
    /// строится кодом), поэтому панель — тот же диалог [`OptionsScreenView`] в режиме 2
    /// ([`OptionsMode::LoadOnly`]: только `ok`/`cancel`, вкладки спрятаны, старт на панели
    /// сейвов) — тот же конструктор, что предполагает recon (`sub_475660` ≙ `sub_47CCC0`),
    /// поднятый НАД живой формой `GameMenu`: отказ/отмена возвращают в неё, а не в
    /// `MainMenu` (⟙ различение результата/возврата `47A4F0`).
    pub(super) saveload: Option<OptionsScreenView>,
    /// Каталог сейвов `<игра>/saves` — откуда [`Self::refresh_saveload_rows`] читает строки
    /// списка. По умолчанию — рядом с корнем ассетов; тест подменяет швом
    /// [`Self::set_saves_dir`].
    pub(super) saves_dir: PathBuf,
    /// (сток ВЗ): заметки о тихих отказах загрузки формы — нечитаемый `.txt` экрана,
    /// не открывшийся клип виджета-ролика. Каждая дублируется `eprintln!` (та же конвенция,
    /// что у `play_film`/`entry_film`), а хранение даёт тестам и живой диагностике ПРОЧЕСТЬ,
    /// что именно не загрузилось, вместо «чёрного экрана без объяснений».
    pub(super) screen_notes: Vec<String>,
    /// W5g ≙ два амбиент-члена оболочки меню (`External+0x0C` noise.txt, `External+0x28`
    /// thunder.txt) и их тикер — слот 2 `External` (`sub_47A7A0` → `sub_47B430` на обоих).
    /// Грузится в [`MenuScene::open`] рядом с темой `MAINMENU` (у оригинала — те же первые
    /// строки ctor'а `sub_477860`), тикает в [`MenuScene::tick`]. Без данных — тишина.
    pub(super) ambient: MenuAmbient,
}

/// (сток ВЗ): диагностика нечитаемой формы — и `eprintln!` (конвенция `play_film`),
/// и заметка в `MenuScene::screen_notes`, чтобы отказ можно было прочесть из теста/лога.
pub(super) fn note_screen_unavailable(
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
pub(super) fn empty_screen(name: &str) -> Screen {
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

    pub(super) fn load_active(&mut self) {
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
    pub(super) fn pump_options(&mut self, event: UiEvent) -> Option<SceneCmd> {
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

    /// (сток ВЗ): заметки о тихих отказах загрузки формы — нечитаемый `.txt` экрана,
    /// не открывшийся клип виджета-ролика. Пусто, пока ничего не отказало.
    #[must_use]
    pub fn screen_notes(&self) -> &[String] {
        &self.screen_notes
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
    pub(super) fn level_settings(&self) -> SystemConfig {
        registry_snapshot()
    }

    pub(super) fn act(&mut self, action: MenuAction) -> SceneCmd {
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
pub(super) fn action_for(screen: &str, name: &str) -> Option<MenuAction> {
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

pub(super) fn rect_tuple(widget: &Widget) -> (i32, i32, i32, i32) {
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
pub(super) fn load_tga(path: &std::path::Path) -> Option<Canvas> {
    skin_ui::tga::decode_picture(&std::fs::read(path).ok()?).ok()
}

pub(super) fn make_hotspot(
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
