//! Сцена меню (`MenuScene`): открытие экрана, действия кнопок, ввод и кадр.

use super::*;

/// Один интерактивный экран меню. Весь граф меню внутри сцены; как `MenuMgr` оригинала, стека нет: активна одна форма, переключение — `MenuMgr::SetActiveForm(name)` (`sub_47B240`).
pub struct MenuScene {
    pub(super) assets: Rc<Assets>,
    /// `str_res.txt`, загружен один раз: оригинал разрешает КЛЮЧ `tip` виджета в текст при ЗАГРУЗКЕ (`sub_48C2B0` -> `sub_5230E0`), не при показе.
    pub(super) strings: StringTable,
    /// Имя активной формы ≙ активный ребёнок `MenuMgr`; она же база имени таблицы `Scripts/interface/<name>.txt` (данные фиксируют только эту идентичность, кто куда ведёт — код).
    pub(super) active: String,
    pub(super) background: Canvas,
    pub(super) static_images: Vec<(Canvas, i32, i32)>,
    pub(super) videos: Vec<VideoWidget>,
    pub(super) hotspots: Vec<Hotspot<MenuAction>>,
    /// Имена живых кнопок, параллельно [`Self::hotspots`]: `{ДАН}` имя виджета из `Scripts/interface/<форма>.txt`, по которому `sub_476B40` сравнивает строку; [`Hotspot`] его не несёт, а headless-прогонщику (`kdr-harness`) нужно для клика по имени. Пополняется только в [`Self::load_active`].
    pub(super) hotspot_names: Vec<String>,
    /// Звуки состояний кнопок, параллельно [`Self::hotspots`] ≙ три слота `WidgetSoundMgr` кнопки; пополняется и чистится только рядом с [`Self::hotspots`].
    pub(super) hotspot_sounds: Vec<WidgetSounds>,
    /// ≙ `WidgetSoundMgr::Player`: играть/стоп блоки `interface.seng` для кнопок формы; журнал имён — шов тестов.
    pub(super) widget_sounds: WidgetSoundPlayer,
    /// `OptionsScreen` — не форма: `sub_4757D0` строит её ДОЧЕРНИМ диалогом `OptionsMenu` (`operator new(0xA8)` -> `sub_47CCC0`,
    /// вложение `sub_45CDC0(this, child, 5)`), поэтому `OptionsMenu.txt` — лишь подложка и пять декоративных строк. Живёт рядом с активной формой и только пока активна `OptionsMenu`.
    pub(super) options: Option<OptionsScreenView>,
    /// Тот же диалог, пока `OptionsMenu` не активна: паркуется, а не уничтожается ([`Self::load_active`]; почему два поля, а не объект с флагом — `crate::level::scene::GameScene::parked_options`).
    pub(super) parked_options: Option<OptionsScreenView>,
    /// Тот же узор для `VideoMenu`: подложка с дочерним диалогом. Ctor `sub_4758F0` кладёт в `+22` `sub_4759D0(operator new(0x8C))` — `VideoMenuImp` — швом `sub_45CDC0(this, child, 5)` `{ДИЗ}`; своего кода у `VideoMenu` нет (43 слота, override — только деструктор). См. [`crate::shell::video_menu`].
    pub(super) video: Option<VideoMenuImpView>,
    /// Тот же диалог, пока `VideoMenu` не активна: `MenuMgr::SetActiveForm` (`sub_47B240`) ищет форму по имени и строит только отсутствующую, поэтому построенный ребёнок переживает каждый уход на `MainMenu` вместе с выбранной строкой.
    pub(super) parked_video: Option<VideoMenuImpView>,
    /// Прокрутка титров — состояние `CreditsMenu` и никакой другой формы: слот 37 переопределяет одна она (`sub_477230`, vtable `0x687A14`), у остальных там `Dialog`'s `sub_630B80` = `mov al,1 / ret` `{ДИЗ}`.
    ///
    /// В отличие от [`Self::options`] НЕ паркуется: показ формы (`sub_477050`, слот 17) заново кладёт в `a1[35]` текущее время, обнуляет `a1[36]` и ставит подложкой `tiles[0]`
    /// {ВЫВ по псевдокоду sub_477050: `v6[36] = 0`, `v6[35] = dword_70D960`, `slot76(v6, *v15)`}: титры идут с начала при каждом заходе.
    pub(super) credits: Option<CreditsRoll>,
    /// ≙ `sub_4799F0`: кнопка `exit` НЕ завершает процесс сама — читает строку `mm_quit` и зовёт `sub_47A9C0` (QuestionBox), и только согласие ставит
    /// флаг выхода `{ДИЗ 479A59 call 47A9C0; 479A8A test esi,esi; 479A8C je; 479A93 mov eax+0xC,1}`. Пока вопрос открыт, он модален над формой (как вопрос
    /// выхода игрового `OptionsDlg`, `GameScene::pump_ingame_menu`); нет `QuestionBox.txt` — кнопка ничего не делает.
    pub(super) question: Option<QuestionBox>,
    /// Картинки/гарнитуры вопроса — тот же атлас, что у интерфейсных листов уровня (меню — CPU-хост без GPU-квадов; [`QuestionBox::composite`] собирает кадр из них); заполняется один раз при открытии вопроса ([`Self::open_exit_question`], как `GameScene::ensure_picture`).
    pub(super) question_resources: crate::level::ui::UiResources,
    pub(super) mouse: (i32, i32),
    /// Зажата ли ЛКМ — флаг, который драйвер `skin_ui::window` держит как `Driver::down` и подаёт в `Hotspot::on_mouse` из `dispatch_move`. Без него (литерал `false` на каждом движении) ни одна кнопка меню не кликалась: `Hotspot::on_mouse` выводит состояние из `(inside, down)`, и пиксель дрожи между нажатием и отпусканием возвращал `Pressed` в `Hover`.
    pub(super) mouse_down: bool,
    /// Двойной клик ЛКМ ≙ `0x70DA78`, который `CMouse` считает САМА (`sub_4AD130`, `case 12`). Рядом с [`Self::mouse_down`], а не в диалоге: снимок мыши один на всех, флаг взводится раз за нажатие ([`crate::shell::double_click`]).
    pub(super) double_click: crate::shell::double_click::DoubleClick,
    pub(super) double_click_now: bool,
    /// Форма ДО текущей — «откуда уходим» для стопа темы титров (≙ `sub_477050(0)`); роль [`Self::credits`] не годится: без данных `CreditsRoll::open` даёт `None`, хотя форма была показана.
    pub(super) previous_active: String,
    /// Полноэкранный проигрыватель, поднятый `ok`-строкой видеотеки ПОВЕРХ ЭТОЙ ЖЕ сцены (≡ [`Self::film_playing`]): оригинал зовёт проигрыватель (`sub_46AF10` → вложенный цикл `sub_46BCE0`) из обработчика диалога и возвращается В НЕГО, ни один объект меню не заменяется. Меню замирает на время плёнки (как под вопросом выхода) и продолжается тем же экземпляром.
    pub(super) film: Option<FilmScene>,
    /// Экран списка сейвов — порт-эквивалент формы `LoadingMenu` (`47A1F0`, код 2). Таблицы `LoadingMenu.txt` нет (форма строится кодом), поэтому панель — диалог [`OptionsScreenView`] в режиме 2 ([`OptionsMode::LoadOnly`]: только `ok`/`cancel`, вкладки спрятаны, старт на панели сейвов; recon: `sub_475660` ≙ `sub_47CCC0`), поднятый НАД живой `GameMenu`: отказ/отмена возвращают в неё, а не в `MainMenu` (различение результата/возврата `47A4F0`).
    pub(super) saveload: Option<OptionsScreenView>,
    /// Каталог сейвов `<игра>/saves` для [`Self::refresh_saveload_rows`]; по умолчанию рядом с корнем ассетов, тест подменяет [`Self::set_saves_dir`].
    pub(super) saves_dir: PathBuf,
    /// Заметки о тихих отказах загрузки формы (нечитаемый `.txt`, не открывшийся клип виджета-ролика): дублируются `eprintln!`, а хранение даёт тестам прочесть, что не загрузилось.
    pub(super) screen_notes: Vec<String>,
    /// ≙ два амбиент-члена оболочки меню (`External+0x0C` noise.txt, `External+0x28` thunder.txt) и тикер — слот 2 `External` (`sub_47A7A0` → `sub_47B430` на обоих). Грузится в [`MenuScene::open`] рядом с темой `MAINMENU` (первые строки ctor'а `sub_477860`), тикает в [`MenuScene::tick`]; без данных — тишина.
    pub(super) ambient: MenuAmbient,
    desired_theme: Option<&'static str>,
    themes_on: bool,
    /// Строка-ссылка порта на GitHub внизу `MainMenu` ({ОТСТ добавка порта}, [`super::port_link`]).
    pub(super) port_link: super::port_link::PortLink,
    /// Строка версии оригинала «Ver. …» в левом нижнем углу ≙ виджет `version` `MenuMgr` (`sub_477CF0`, [`super::version_line`]); у ремастера и без номера — `None`.
    pub(super) version_line: Option<super::version_line::VersionLine>,
    /// С прошлой пересборки холста изменилось что-то видимое ([`Scene::render_if_changed`]). Начальное состояние — «грязно». Ставится любым событием (мышь, клавиша, текст, фокус...), кадром ролика-декорации и каждым тиком, пока на экране что-то анимируется по времени (титры, плёнка, вопрос выхода). Звук холст не меняет и флаг не трогает.
    pub(super) dirty: bool,
    /// Принудительная пересборка на каждом вызове [`Scene::render_if_changed`] (как до пропуска): режим сверки тестов и страховка.
    pub(super) always_rebuild: bool,
    /// Поколение формы: растёт на каждый [`Self::load_active`]; кэш статичного слоя ([`Self::base`]) помнит, для какого он.
    pub(super) generation: u64,
    /// Множители фонового и статичных рисунков формы (1, если HD нет): [`Self::canvas_scale`].
    pub(super) background_scale: u32,
    pub(super) static_scale: u32,
    /// Кэш нижнего слоя кадра (чёрный, фон формы, плитка титров, статичные картинки), уже собранный на холсте нужного множителя. Наведение на кнопку меняет только верхние слои, а нижний на HD-холсте (3200×2400) стоит несколько миллисекунд: его копируют, а не строят заново.
    pub(super) base: Option<BaseLayer>,
}

/// Кэш нижнего слоя кадра меню и то, для чего он собран.
pub(super) struct BaseLayer {
    pub(super) key: BaseKey,
    pub(super) canvas: Canvas,
}

/// Что определяет содержимое нижнего слоя: форма, множитель холста, плитка титров (если они идут) и входят ли в слой статичные картинки.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct BaseKey {
    pub(super) generation: u64,
    pub(super) scale: u32,
    pub(super) tile: Option<usize>,
    pub(super) statics: bool,
}

/// Диагностика нечитаемой формы: `eprintln!` и заметка в `MenuScene::screen_notes`.
pub(super) fn note_screen_unavailable(
    notes: &mut Vec<String>,
    name: &str,
    path: &std::path::Path,
    reason: &str,
) {
    let note = format!("kdrport: экран {name}.txt ({}) {reason}", path.display());
    notes.push(note.clone());
    eprintln!("{note}");
}

/// Пустая проекция экрана `name` — замена нечитаемой формы в [`MenuScene::load_active`].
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
    /// `_system_config` принимается и ОТБРАСЫВАЕТСЯ: единственный источник настроек — [`crate::core::config::registry`]
    /// (≙ `dword_70D90C`), экран опций пишет туда посреди сессии, любой снимок до вызова устаревает. Сохранённый в поле аргумент — одна строка до запуска уровня на устаревших значениях; `Self::level_settings` — единственный источник. Параметр остался, потому что два вызывающих (выход с уровня и диагностический экран [`crate::level::scene::GameScene`]) несут снимок сессии.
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
            background: Canvas::new(
                crate::core::consts::CANVAS_WIDTH,
                crate::core::consts::CANVAS_HEIGHT,
            ),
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
            desired_theme: None,
            themes_on: crate::core::config::registry_flag("system.sound.themes"),
            port_link: Default::default(),
            version_line: None,
            dirty: true,
            // Страховка/диагностика: `KDR_MENU_REBUILD_ALWAYS=1` возвращает пересборку холста на каждом кадре.
            always_rebuild: std::env::var_os("KDR_MENU_REBUILD_ALWAYS").is_some(),
            generation: 0,
            background_scale: 1,
            static_scale: 1,
            base: None,
        };
        scene.version_line = super::version_line::VersionLine::load(&scene.assets);
        // ≙ два `sub_478110` из ctor'а оболочки (`sub_477860`): noise.txt, затем thunder.txt {ДИЗ 0x477893..0x4778b9}. Нечитаемый файл — пустой пул (тишина). Сид — время: CRT `rand()` оригинала глобален и засеян при старте {ВЫВ}, порт сводит РАСПРЕДЕЛЕНИЕ, не поток.
        scene.ambient = MenuAmbient::new(
            read_ambient_pool(&scene.assets, "Noise"),
            read_ambient_pool(&scene.assets, "Thunder"),
            ambient_seed(),
        );
        scene.load_active();
        // ≙ `sub_47A8D0` из конструктора оболочки (`sub_477860`): блок `"MAINMENU"` из `interface.seng` (`sounds/themes/nightcity.ogg`, `repeat`).
        // Оригинал строит оболочку ЗАНОВО при каждом возврате (`sub_47A690` → `operator new` + `sub_477860`), а `MenuScene::open("MainMenu")` зовётся на тех же краях — boot (`app.rs::route_scene`) и выход с уровня (`level/scene.rs`). Подформы тему не трогают: `MenuMgr+0x60` внутри жизни меню не обнуляется. Без звука — тихий пропуск (`Sound::with` = None).
        if scene.active == "MainMenu" {
            scene.set_menu_theme(Some(MENU_THEME));
        }
        scene
    }

    fn set_menu_theme(&mut self, theme: Option<&'static str>) {
        self.desired_theme = theme;
        self.sync_menu_theme(true);
    }

    fn sync_menu_theme(&mut self, force: bool) {
        let enabled = crate::core::config::registry_flag("system.sound.themes");
        if force || enabled != self.themes_on {
            self.themes_on = enabled;
            crate::sound_with(|sound| {
                if let Some(theme) = self.desired_theme.filter(|_| enabled) {
                    sound.play_theme(theme);
                } else {
                    sound.stop_theme();
                }
            });
        }
    }

    /// Включить/выключить принудительную пересборку холста на каждом кадре ([`Self::always_rebuild`]).
    pub fn set_always_rebuild(&mut self, always: bool) {
        self.always_rebuild = always;
        self.dirty = true;
    }

    pub(super) fn load_active(&mut self) {
        self.dirty = true;
        self.generation += 1;
        // `previous_active` ещё держит форму ДО переключения — «откуда уходим» для стопа темы титров (`play_theme`/`stop_theme` ниже).
        let leaving_credits = self.previous_active == "CreditsMenu";
        let name = self.active.clone();
        // Таблицы в CP1251: чтение как UTF-8 падает на любом экране с кириллицей. Отказ не молчит: `eprintln` и заметка в `screen_notes`; замена на пустую форму.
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
        // ...подсказки становятся текстом здесь же, где загрузчик их разрешает.
        screen.model.resolve_tips(&self.strings);

        let loaded = screen
            .background
            .as_deref()
            .and_then(|rel| crate::shell::load_picture_hd(&self.assets, rel));
        // Холст фона — 800×600 логических с множителем картинки; картинка крупнее обрезается им, как и раньше.
        self.background = Canvas::with_scale(
            crate::core::consts::CANVAS_WIDTH,
            crate::core::consts::CANVAS_HEIGHT,
            loaded.as_ref().map_or(1, |background| background.scale),
        );
        if let Some(background) = &loaded {
            self.background.blit_opaque(background, 0, 0);
        }
        self.background_scale = self.background.scale;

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
                        // Реальные `button_sound_*` виджета вместо умолчания — параллельный список звуков ([`WidgetSounds`]).
                        self.hotspot_sounds.push(WidgetSounds::from_columns(sounds));
                    } else if let Some(image) =
                        crate::shell::load_picture_hd(&self.assets, &images[0])
                    {
                        self.static_images
                            .push((image, widget.region.x0, widget.region.y0));
                    }
                }
                WidgetKind::Video { clip, looping } => {
                    let clip_path = self.assets.clip(clip);
                    if let Some(source) = ClipSource::open_clip(&self.assets, clip) {
                        let mut source = source.looping(*looping);
                        // Кадры сразу в плотности холста формы: фон формы уже загружен, его множитель известен.
                        skin_ui::scene::FrameSource::set_output_scale(
                            &mut source,
                            self.background_scale.max(1),
                        );
                        let mut video = VideoWidget::new(Box::new(source), rect_tuple(widget));
                        // Первый кадр — сразу, до первого рисования: окно рисует форму ДО ближайшего
                        // такта, и полноэкранный клип (`tr.bik` ВЗ, 0,0,800,600 поверх фона)
                        // на кадр-два открывал голый фон под собой — моргание при каждой смене формы.
                        video.tick(Duration::ZERO);
                        self.videos.push(video);
                    } else {
                        // Отсутствующий/нечитаемый клип виджета — тот же канал, что у `play_film`.
                        let note = format!(
                            "kdrport: нет клипа {} ({}) -- виджет {} экрана {} без видео",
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
                    if let Some(image) = crate::shell::load_picture_hd(&self.assets, image) {
                        self.static_images
                            .push((image, widget.region.x0, widget.region.y0));
                    }
                }
                _ => {}
            }
        }

        self.static_scale = self
            .static_images
            .iter()
            .map(|(image, _, _)| image.scale)
            .chain(
                self.hotspots
                    .iter()
                    .filter_map(|hotspot| hotspot.images.normal.as_ref().map(|image| image.scale)),
            )
            .max()
            .unwrap_or(1);

        // Диалог настроек — ребёнок `OptionsMenu` и только её. Режим 0 (`setMode(0)` из `sub_47CCC0`): вкладки плюс `ok`/`cancel`.
        // Строится ОДИН раз и паркуется при уходе: `MenuMgr::SetActiveForm` (`sub_47B240`) ничего не уничтожает — ищет форму по имени (`sub_48A730`, строит только при отсутствии) и зовёт слот 68 с `1`; форма и дочерний диалог `sub_4757D0` переживают каждый возврат на `MainMenu`, ползунок без `ok` остаётся там, где оставили.
        if name == "OptionsMenu" {
            if self.options.is_none() {
                self.options = match self.parked_options.take() {
                    Some(view) => Some(view),
                    None => {
                        // Снимок, а не замок: загрузка арта читает опцию HD из того же реестра (`mutex` нереентерабелен).
                        let config = registry_snapshot();
                        OptionsScreenView::open(&self.assets, OptionsMode::Options, &config)
                    }
                };
            }
        } else {
            self.parked_options = self.options.take().or(self.parked_options.take());
        }

        // Список роликов — ребёнок `VideoMenu` и только её, как настройки выше.
        // Маска `game.movies` читается ОДИН РАЗ при постройке: `sub_4759D0` зовёт `sub_40C790` первым в конструкторе, и построенный диалог живёт вместе с формой `{ДИЗ}`; только что просмотренный ролик в открытом списке не появится — поведение оригинала, не забытый сброс кэша.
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

        // Роль титров строится на форме, которая её переопределяет, и разбирается при уходе с неё; собирается ПОСЛЕ разбора таблицы — берёт коробку, шрифт, цвет и выравнивание виджета `content`.
        self.credits = (name == "CreditsMenu")
            .then(|| CreditsRoll::open(&self.assets, &screen.model))
            .flatten();

        // ≙ слот 17 `CreditsMenu` (`sub_477050`): показ (аргумент 1) создаёт сессию и играет блок `"CREDITS"` из `interface.seng` (title01.ogg), вытесняя MAINMENU (у muffle одна тема); скрытие (0) уничтожает сессию. MAINMENU не возобновляется (`MenuMgr+0x60` не обнуляется), меню молчит до перестройки оболочки `{ВЫВ по ДИЗ}`.
        if name == "CreditsMenu" {
            self.set_menu_theme(Some(CREDITS_THEME));
        } else if leaving_credits {
            self.set_menu_theme(None);
        }
        self.previous_active = name;
    }

    /// Подаёт событие диалогу настроек, если он открыт; `None` — диалог не потребляет событие. Клавиши среди таких: ВЕРНО, а не пробел — тик `OptionsScreen` это no-op `Dialog` `sub_630B80`
    /// (vtable `0x688344` slot 37) {ДИЗ}, ни одна клавиша не закрывает диалог настроек и в оригинале (см. ветку `UiEvent::Key` в [`MenuScene::on_event`]).
    /// [`OptionsOutcome::Close`] становится `act(Back)`: у `OptionsMenu` своей логики выхода нет, `sub_479E10` безусловно ведёт на `MainMenu`.
    pub(super) fn pump_options(&mut self, event: UiEvent) -> Option<SceneCmd> {
        let outcome = match event {
            // Обе ветки берут реестр и отпускают ДО разбора исхода: `act(Back)` -> `load_active` берёт тот же нереентерабельный замок.
            UiEvent::MouseMove { x, y } => {
                let down = self.mouse_down;
                self.mouse = (x, y);
                let config = registry().lock().unwrap_or_else(|e| e.into_inner());
                let outcome = self.options.as_mut()?.on_mouse_move(x, y, down, &config);
                drop(config);
                outcome
            }
            // Alt-Tab с зажатой кнопкой: отпускание уйдёт окну, взявшему фокус, диалогу надо сообщить, иначе он остаётся нарисованным нажатым.
            UiEvent::Focused(false) => {
                let (x, y) = self.mouse;
                let config = registry().lock().unwrap_or_else(|e| e.into_inner());
                let outcome = self.options.as_mut()?.on_focus_lost(x, y, &config);
                drop(config);
                outcome
            }
            // Кнопки мыши координат не несут: позиция курсора — последнее движение (как ниже в пути хотспотов).
            // Обе ветки отпускают охранник реестра ЯВНО, не концом области: `Mutex` нереентерабелен, а разбор исхода ниже может вызвать `act(Back)` -> `load_active`, берущий тот же замок; сегодня охранника уже нет по счастью раскладки — правка, перенёсшая `self.act(...)` в ветку, повесила бы программу. `level::scene::pump_ingame_menu` отпускает так же.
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
            // `exit` — кнопка режима 1, а диалог строится в режиме 0: `button_visible` выводит её из hit-test, ветка недостижима, но не `todo!()` (в меню нет уровня, который покинуть). `Load` сюда не доходит — исход `ok` режима 2, окна конца игры уровня; список сейвов главного меню живёт в [`Self::saveload`].
            OptionsOutcome::Idle | OptionsOutcome::ConfirmExit | OptionsOutcome::Load => {
                SceneCmd::Continue
            }
            OptionsOutcome::SaveLoadOpened | OptionsOutcome::SaveSlot(_) => SceneCmd::Continue,
            OptionsOutcome::LoadSlot(_) => SceneCmd::Continue,
        })
    }

    /// Заметки о тихих отказах загрузки формы; пусто, пока ничего не отказало.
    #[must_use]
    #[cfg(test)]
    pub fn screen_notes(&self) -> &[String] {
        &self.screen_notes
    }

    /// Настройки, с которыми грузится уровень: СВЕЖИЙ снимок [`crate::core::config::registry`] (≙ `dword_70D90C`) в момент просьбы об игре, не клон со времени постройки сцены: игрок идёт `MainMenu -> GameMenu` мимо экрана опций, старый снимок стартовал бы уровень на уже изменённых настройках. Отдельный метод, чтобы тест измерил, что получает уровень (`SceneNode` непрозрачен).
    pub(super) fn level_settings(&self) -> SystemConfig {
        registry_snapshot()
    }

    pub(super) fn act(&mut self, action: MenuAction) -> SceneCmd {
        // Действие кнопки меняет форму/диалоги; зовут и швы тестов мимо `on_event`.
        self.dirty = true;
        // ≙ `sub_4799F0`: `exit` сначала спрашивает — строка `mm_quit` уходит в `sub_47A9C0` (QuestionBox), и только ненулевой ответ доходит до флага завершения. Перехват ДО `next_menu`, а не `Transition::Quit`: сам переход срабатывает только по согласию (`Self::pump_exit_question`).
        if action == MenuAction::Exit {
            self.open_exit_question();
            return SceneCmd::Redraw;
        }
        // ≙ `47A1F0(new) → 5C28F0/5CAC80`: новая игра сбрасывает ЖИВЫЕ состояния кампании — счётчики, квесты, одноразовые триггеры, дневник, TaskDatabase, отношения скриптов. Оригинал обходит persistent-объекты слотом 6 и чистит таблицы; порт строит реестр заново из тех же исходников (`reset` + ленивая загрузка в первом `with`). Обычный переход карты сюда не попадает: кампания едет через `Incoming`; кошелёк и справочник сбрасывает сам переход — новая игра грузится БЕЗ `Incoming` (`50E530(0)`).
        if action == MenuAction::NewGame {
            crate::logic::pol::runtime::reset();
            // И список допущенных героев: та же `sub_5C2970` первым делом зовёт `sub_5CAC80` {ДИЗ 0x5C299F}, а она чистит таблицу `+0x8C` {ДИЗ 0x5CACA3 lea ecx,[edi+0x8c]; jmp 0x4B6350}. Затравки нет: единственный писатель таблицы — акт героя `sub_5D11E0`, новая игра начинается с пустой. Без этой стёрки герои прошлой партии оставались вербуемыми в новой.
            crate::logic::squad::roster::reset();
        }
        match next_menu(&self.active, action) {
            Transition::Goto(name) => {
                self.active = name.to_owned();
                self.load_active();
                SceneCmd::Redraw
            }
            Transition::Quit => SceneCmd::Quit,
            // Код 2 `GameMenu` — экран списка сейвов: форма поднимается НАД живой `GameMenu` ([`Self::saveload`]); строки слотов перечитываются при каждом открытии.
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
                // ≙ состояние «меню -> игра» (`sub_630350`): пара «создать `IThemeSession` … уничтожить» (`sub_557690`/`sub_59C900`) — остановить тему перед entry-роликом; level-тема заводится отдельно (`GameScene::start_level_music`). Без звука — тихий пропуск.
                crate::sound_with(|sound| sound.stop_theme());
                let system_config = self.level_settings();
                match GameScene::start_level(&self.assets) {
                    // Уровень грузит не эта ветка, а [`LoadingScene`]: мы внутри `on_event`, загрузка должна идти там, где есть поверхность для ручного Present'а (`skin_ui::scene::Presenter`), то есть на ближайшем тике переключённой сцены. ПЕРЕД ней может встать ролик `episode1` ([`Self::entry_film`]).
                    Ok(level) => {
                        let loading = LoadingScene::node(
                            self.assets.clone(),
                            &level,
                            DebugOptions::session(),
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

    /// Видна ли и живая ли ссылка порта: открыта голая форма `MainMenu` — без диалогов, вопроса и ролика поверх.
    pub(super) fn port_link_live(&self) -> bool {
        self.active == "MainMenu"
            && self.film.is_none()
            && self.question.is_none()
            && self.options.is_none()
            && self.video.is_none()
            && self.saveload.is_none()
    }

    /// Шов тестов: текст строки версии оригинала в левом нижнем углу (`None` — строки нет).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn version_line_text(&self) -> Option<&str> {
        self.version_line.as_ref().map(|line| line.text())
    }

    /// Шов тестов: прямоугольник строки порта `[l, t, r, b]`, пока она видна и щёлкается ([`Self::port_link_live`]).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn port_link_rect(&self, text: &skin_ui::text::TextRenderer) -> Option<[i32; 4]> {
        self.port_link_live().then(|| {
            let rect = super::port_link::rect(text, self.assets.game());
            [rect.l, rect.t, rect.r, rect.b]
        })
    }

    /// Шов headless-прогона: имя активной формы (`Self::active` ≙ активный ребёнок `MenuMgr`); `SceneNode` из [`SceneCmd::Switch`] тип не раскрывает.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn active_form(&self) -> &str {
        &self.active
    }

    /// Шов headless-прогона: живые кнопки активной формы — `(имя, прямоугольник листа 800×600)`, тот же [`Hotspot`]'овский, по которому срабатывает настоящий клик. Пары из параллельных списков `Self::hotspots`/`Self::hotspot_names`; лишние имена обрезаются молча (шов диагностический).
    /// Если поверх формы открыт диалог настроек, добавляются и ЕГО кнопки ([`OptionsScreenView::visible_buttons`]): диалог модален, пути из `OptionsMenu`, кроме `cancel`/`ok`, нет (Esc диалог в оригинале не закрывает).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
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
            out.extend(
                options.visible_buttons(crate::shell::SCREEN_WIDTH, crate::shell::SCREEN_HEIGHT),
            );
        }
        out
    }
}

impl MenuScene {
    /// Множитель холста кадра: [`crate::shell::HD_SCALE`], если у формы или открытого над ней диалога нашёлся HD-арт (фон, плитка титров, рамка диалога), иначе 1 — тогда кадр и вывод ровно прежние (800×600, целый множитель окна). Часть картинок без HD-файла на HD-холсте увеличивается «ближайшим».
    pub(super) fn canvas_scale(&mut self) -> u32 {
        let mut scale = self.background_scale.max(1);
        scale = scale.max(self.static_scale);
        if let Some(options) = &self.options {
            scale = scale.max(options.art_scale());
        }
        if let Some(video) = &self.video {
            scale = scale.max(video.art_scale());
        }
        if let Some(saveload) = &self.saveload {
            scale = scale.max(saveload.art_scale());
        }
        if self.credits.is_some() {
            if let Some(credits) = self.credits.as_mut() {
                scale = scale.max(credits.tile_scale(&self.assets));
            }
        }
        scale
    }

    /// Нижний слой кадра: из кэша, если форма, множитель и плитка те же, иначе собирается и кладётся в кэш. Возвращает копию — верхние слои рисуются на ней.
    fn base_frame(&mut self, scale: u32) -> Canvas {
        let key = BaseKey {
            generation: self.generation,
            scale,
            tile: self.credits.as_ref().map(CreditsRoll::current_tile),
            statics: self.credits.is_none(),
        };
        if let Some(base) = self.base.as_ref().filter(|base| base.key == key) {
            return base.canvas.clone();
        }
        // Фон — 2D-картинка с ключом (`OptionsScreen/frame.tga`: 1298 голубых пикселей по краю рамки), кладётся ПО АЛЬФЕ на очищенный кадр, не копированием (`blit_opaque` протащил бы голубой). Чёрный — то, что у оригинала в бэкбуфере под меню.
        let mut canvas = Canvas::with_scale(
            crate::core::consts::CANVAS_WIDTH,
            crate::core::consts::CANVAS_HEIGHT,
            scale,
        );
        canvas.fill(0xFF00_0000);
        canvas.blit_alpha(&self.background, 0, 0);
        // Плитка титров — подложка формы (`a1[6]`, слот 19), сразу за фоном таблицы; у `CreditsMenu.txt` фона нет, под ней чёрный.
        if let Some(credits) = self.credits.as_mut() {
            credits.draw_tile(&self.assets, &mut canvas);
        }
        if key.statics {
            for (image, x, y) in &self.static_images {
                canvas.blit_alpha(image, *x, *y);
            }
        }
        self.base = Some(BaseLayer {
            key,
            canvas: canvas.clone(),
        });
        canvas
    }
}

/// Способ вывода меню по ключам порта [`MENU_NATIVE_KEY`](crate::core::config::MENU_NATIVE_KEY) и [`MENU_BLUR_KEY`](crate::core::config::MENU_BLUR_KEY).
#[must_use]
pub(crate) fn menu_presentation(
    config: &crate::core::config::SystemConfig,
) -> skin_ui::scene::CanvasPresentation {
    use crate::core::config::{MENU_BLUR_KEY, MENU_NATIVE_KEY};
    use skin_ui::scene::CanvasPresentation as P;
    let brightness = crate::core::config::blur_brightness(config);
    match (config.flag(MENU_NATIVE_KEY), config.flag(MENU_BLUR_KEY)) {
        (false, false) => P::Letterbox,
        (false, true) => P::BlurredBackdrop(brightness),
        (true, false) => P::Native,
        (true, true) => P::NativeBlurred(brightness),
    }
}

impl Scene for MenuScene {
    /// Решение владельца ({ОТСТ}): поля вокруг холста меню заполняет размытая копия самого меню, а не чёрный ([`crate::core::config::MENU_BLUR_KEY`], `0` — чёрные поля). Второй выбор владельца: показывать меню в родном размере 100% по центру, как экран загрузки ([`crate::core::config::MENU_NATIVE_KEY`], `0` — целым множителем на всё окно, как было). {ДИЗ} оригинал окна не знал: `sub_46BCE0` закрепляет 800×600 и меню всегда 1:1.
    fn presentation(&self) -> skin_ui::scene::CanvasPresentation {
        // Поверх меню идёт ролик видеотеки — его способ вывода (1:1, [`FilmScene`]), а не меню.
        if let Some(film) = &self.film {
            return film.presentation();
        }
        crate::core::config::with_registry(menu_presentation)
    }

    fn tick(&mut self, dt: Duration, ctx: &mut SceneCtx) -> SceneCmd {
        // Пока идёт ролик, меню ЗАМЕРЛО — как под вложенным циклом `sub_46BCE0`: ни титры, ни декорации формы не тикают. Кончился — оверлей снимается, та же сцена продолжается.
        if let Some(film) = self.film.as_mut() {
            film.tick(dt, ctx);
            if film.is_done() {
                self.film = None;
            }
            self.dirty = true;
            return SceneCmd::Redraw;
        }
        self.sync_menu_theme(false);
        // Новый кадр декорации-ролика меняет холст; тик без нового кадра (клип ~15 к/с при ~100 тиках/с) — нет.
        for video in &mut self.videos {
            if video.tick(dt) {
                self.dirty = true;
            }
        }
        // Титры и вопрос выхода анимируются/зависят от времени: для них холст «всегда грязный».
        if self.credits.is_some() || self.question.is_some() {
            self.dirty = true;
        }
        // ≙ слот 2 `External` (`sub_47A7A0`): амбиент noise/thunder тикает тем же кадром, что форма (под плёнкой меню замерло — как под вложенным циклом `sub_46BCE0`).
        self.ambient.tick(dt, &mut self.widget_sounds);
        // Проводка слота 37: единственная форма с собственным слотом получает покадровый шаг.
        if let Some(credits) = self.credits.as_mut() {
            credits.tick(dt);
        }
        SceneCmd::Redraw
    }

    fn on_event(&mut self, event: UiEvent, ctx: &mut SceneCtx) -> SceneCmd {
        // Любое событие могло изменить видимое (подсветка, нажатие, текст, диалог, смена формы): пересобрать холст в ближайшем кадре. Грубо, зато без потерь: события редки по сравнению с тиками.
        self.dirty = true;
        // Ввод во время ролика читает ТОЛЬКО проигрыватель (Space/Esc/мышь, как у загрузочных роликов); защёлки кнопок мыши ниже не запускаются — вложенный цикл оригинала управление меню не выпускает.
        if let Some(film) = self.film.as_mut() {
            return film.on_event(event, ctx);
        }
        // Фронт кнопки защёлкивается ДО того, как событие увидят диалог и хотспоты (как `GameScene::on_event` с `held_mouse_buttons`); все потребители читают флаг.
        match event {
            // Двойной клик считается ЗДЕСЬ и один раз за нажатие — как `CMouse` один раз на весь снимок `0x70DA40`.
            UiEvent::MouseDown => {
                self.mouse_down = true;
                let (x, y) = self.mouse;
                self.double_click_now = self.double_click.press(x, y, std::time::Instant::now());
            }
            UiEvent::MouseUp => self.mouse_down = false,
            // Alt-Tab с физически зажатой кнопкой: `MouseUp` уйдёт другому окну, без сброса флаг навсегда true и каждая кнопка под курсором рисуется нажатой.
            UiEvent::Focused(false) => {
                self.mouse_down = false;
                let (x, y) = self.mouse;
                for hotspot in &mut self.hotspots {
                    hotspot.on_mouse(x, y, false);
                }
                // Нажатие, пережжённое Alt-Tab, не должно ответить вопрос выхода чужим отпусканием — тот же сброс, что у кнопок.
                if let Some(question) = self.question.as_mut() {
                    question.on_focus_lost();
                }
            }
            _ => {}
        }
        // Вопрос выхода модален над ВСЕЙ формой — событие ему первому, раньше настроек и роликов: `sub_47A9C0` крутит цикл поверх формы, живых кнопок под ним нет. `UiEvent` не `Copy` (вариант `Text(String)`), насос может съесть событие или пропустить форме; клон дешевле перевода всех насосов на ссылки.
        if self.question.is_some() {
            if let Some(cmd) = self.pump_exit_question(event.clone()) {
                return cmd;
            }
        }
        // Диалог настроек берёт мышь ПЕРВЫМ: он дочерняя форма поверх подложки, а у подложки живых кнопок нет.
        if self.options.is_some() {
            if let Some(cmd) = self.pump_options(event.clone()) {
                return cmd;
            }
        }
        // Так же для списка роликов: выход из диалога только через `cancel`/`Esc`.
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
        // Ссылка порта внизу главного меню: только на голой форме `MainMenu` (диалоги и ролик выше её закрывают). Нажатие на ней форме не достаётся.
        if self.port_link_live() {
            let rect = super::port_link::rect(ctx.text, self.assets.game());
            match &event {
                UiEvent::MouseMove { x, y } => {
                    self.port_link.on_move(rect, (*x, *y));
                }
                UiEvent::MouseDown if self.port_link.on_down(rect, self.mouse) => {
                    return SceneCmd::Redraw;
                }
                UiEvent::MouseUp if self.port_link.on_up(rect, self.mouse) => {
                    super::port_link::PortLink::open();
                    return SceneCmd::Redraw;
                }
                _ => {}
            }
        }
        match event {
            UiEvent::MouseMove { x, y } => {
                self.mouse = (x, y);
                // `self.mouse_down`, не литерал `false` (см. поле): движение, лгущее о кнопке, отжимает то, что игрок держит, и отпускание ничего не вызовет.
                for (index, hotspot) in self.hotspots.iter_mut().enumerate() {
                    let previous = hotspot.state;
                    let effects = hotspot.on_mouse(x, y, self.mouse_down);
                    // ≙ веткам A/B `sub_4BD3E0` и уходу `sub_4BD5F0`: звук перехода. `get`, не `zip`: параллельный список короче — кнопка без колонок молчит, насос жив.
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
                        // ≙ ветка C `sub_4BD3E0`: клик играет слот normal.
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
            // Клавиатура меню оболочки (recon). Слот 37 — покадровый тик форм; у `MainMenu`,
            // `GameMenu`, `VideoMenu`, `OptionsMenu`, `LoadingMenu` и `OptionsScreen` это
            // `Dialog`'s `sub_630B80` = `mov al,1 / ret` {ДИЗ, `vtables.tsv` строки
            // `0x687804`/`0x6878B4`/ `0x687964`/`0x687AC4`/`0x687B74`/`0x688344` slot 37, тело
            // `0x630B80`}: клавиатура не делает НИЧЕГО, включая `Escape`. `CreditsMenu` —
            // единственная, переопределяющая слот 37 (`sub_477230`, vtable `0x687A14`) {ДИЗ,
            // `0x477242..0x47727D`}: сравнивает мышь (`0x70DA58`), NUMPAD ENTER (`0x70DC24`),
            // RETURN (`0x70DBA4`), ESCAPE (`0x70DB89`), SPACE (`0x70DBC1`), и ЛЮБОЙ ведёт в
            // `0x477352` = `this->slot7()->slot12(this)` («форма закончила»; `sub_479E10`
            // возвращает на `MainMenu`: потому в `CreditsMenu.txt` нет кнопок). Скана «нажата
            // какая-то клавиша» нет: читатель 256-байтового массива берёт ИМЕНОВАННЫЙ DIK {ДИЗ,
            // перебор `byte_70DB88`: индексируют только `alternate-sit-key` у `sub_56A420` и
            // `sub_471CC0`}. `repeat: false`: массив РЁБЕР («нажата с прошлого опроса»,
            // `docs/audit/recon-keyboard-bindings.md` §1).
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

    fn render_if_changed(&mut self, ctx: &mut SceneCtx) -> Option<Canvas> {
        if !self.dirty && !self.always_rebuild {
            return None;
        }
        Some(self.render(ctx))
    }

    fn render(&mut self, ctx: &mut SceneCtx) -> Canvas {
        // Холст пересобирается целиком: чистое — до следующего изменения.
        self.dirty = false;
        // Кадр ролика — поверх ВСЕГО, непрозрачным листом на весь холст (Bink оригинала рисуется поверх экрана; [`FilmScene::render`] заливает чёрным до первого кадра). Ролик показывается в родном размере 1:1, поэтому холст под ним обычный (множитель 1) и под непрозрачным кадром ничего не рисуется.
        if let Some(film) = self.film.as_mut() {
            let frame = film.render(ctx);
            // HD-фильм уже холст 4:3 с кадром и полями; окно вписывает его по множителю.
            if frame.scale > 1 {
                return frame;
            }
            let mut canvas = Canvas::new(
                crate::core::consts::CANVAS_WIDTH,
                crate::core::consts::CANVAS_HEIGHT,
            );
            canvas.fill(0xFF00_0000);
            canvas.blit_opaque(&frame, 0, 0);
            return canvas;
        }
        let scale = self.canvas_scale();
        let mut canvas = self.base_frame(scale);
        // Плитка титров лежит в нижнем слое; прокрученный текст — поверх неё и под статичными картинками формы (у шипнутой `CreditsMenu.txt` их нет).
        if let Some(credits) = self.credits.as_ref() {
            credits.draw_text(&mut canvas);
        }
        if self.credits.is_some() {
            for (image, x, y) in &self.static_images {
                canvas.blit_alpha(image, *x, *y);
            }
        }
        for video in &mut self.videos {
            // Плотность холста могла смениться (HD-картинки подгрузились): источник приводит следующие кадры к ней.
            video.set_output_scale(scale);
            video.composite(&mut canvas);
        }
        for hotspot in &self.hotspots {
            if let Some(image) = hotspot.image() {
                canvas.blit_alpha(image, hotspot.rect.l, hotspot.rect.t);
            }
        }
        if self.port_link_live() {
            self.port_link
                .draw(&mut canvas, ctx.text, self.assets.game());
        }
        // Дочерний диалог — последним, поверх подложки родителя.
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
        // Строка версии — после всех форм и их диалогов (`sub_47AB50`: формы, затем виджет `version`), на любой форме меню.
        if let Some(line) = &self.version_line {
            line.draw(&mut canvas);
        }
        // Вопрос выхода — последним, модальный ребёнок (`sub_47A9C0`).
        if let Some(question) = &self.question {
            question.composite(&self.question_resources, &mut canvas);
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

/// Сопоставление имя кнопки -> действие формы ≙ слот 41 оригинала: `sub_476B40` для `MainMenu` (литералы `strcmp` задают написание каждого имени: сравнивается `"cinematic"` в единственном числе, множественного псевдонима нет), `sub_4769C0` для `GameMenu`.
///
/// `None` делает виджет статической картинкой, поэтому каждая живая кнопка оригинала должна отображаться — включая `multiplayer`/`training` (ведут в никуда, но подсвечиваются и кликаются) и звучать: колонки `button_sound_*` идут в параллельный [`MenuScene::hotspot_sounds`] (`HotspotSounds::default()` в [`make_hotspot`] — контракт wav-путей skin_ui, оболочкой меню не используется). См. [`next_menu`].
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
        // У `OptionsMenu` НЕТ живых кнопок: пять строк `widget` — декор, их картинки чужие (`video`/`audio`/`gameplay`/`system`/`back` под именами `game`/`options`/`cinematics`/`credits`/`exit`). Выход — `ok`/`cancel` дочернего `OptionsScreen`. `None` делает их статическими, как `sub_48C1E0` (отключены).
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
            crate::shell::load_picture_hd(assets, rel)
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
