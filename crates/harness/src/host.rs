//! Headless-хост игры: та же загрузка, что у `shell::app::run`, но вместо winit-цикла — ручной цикл
//! над [`skin_ui::scene::SceneDriver`].
//!
//! * Цикл: [`Host::tick_frame`] и [`Host::send_event`] как у оконного драйвера; координаты
//!   переводит [`skin_ui::window::InputRouter`].
//! * Размер: виртуальная поверхность [`SURFACE`] — размер кадра игры и скриншотов; Canvas меню
//!   800×600 вписывается целым масштабом; игровой сцене размер поднимает
//!   [`GameScene::debug_set_frame_size`] (как в `GameScene::render`, без GPU).
//! * Сцены: после [`skin_ui::scene::SceneCmd::Switch`] тип наружу не виден — даункаст через
//!   `as_any`/`as_any_mut`.
//! * Рендер: кадр логики чисто CPU; GPU лениво и только на `screenshot` (offscreen → readback →
//!   PNG, как `examples/hud.rs`); Canvas-сцены отдают холст без GPU.
//! * Звук — `skin_ui::audio::SilentPlayer`; `InstanceGuard` пропускается `KDR_NO_INSTANCE_LOCK=1`,
//!   который хост ставит сам.
use crate::error::HarnessError;
use kdgame::core::boot::{BootPlan, GameRoute, Route};
use kdgame::core::cli::LaunchOptions;
use kdgame::core::config::SystemConfig;
use kdgame::data::Assets;
use kdgame::level::scene::{DebugOptions, GameScene, TraceEvent};
use kdgame::shell::loading_screen::LoadingScene;
use kdgame::shell::scenes::{FilmScene, MenuScene};
use skin_ui::audio::SilentPlayer;
use skin_ui::scene::{GpuFrame, SceneCmd, SceneCtx, SceneDriver, SceneNode, UiEvent};
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use skin_ui::window::{letterbox, InputRouter, InputTarget};
use std::any::Any;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::event::{ElementState, MouseButton, MouseScrollDelta};
use winit::keyboard::KeyCode;

/// Один тик логики. Оконный драйвер тикает реальным dt; прогонщику нужен фиксированный,
/// иначе прогон зависит от скорости машины.
pub const TICK: Duration = Duration::from_millis(16);

/// Виртуальная поверхность «окна» в физических пикселях. Это размер кадра игры
/// (`frame_size` игровой сцены) и размер скриншотов.
pub const SURFACE: (u32, u32) = (1280, 720);
const LOGICAL_CANVAS: (u32, u32) = (800, 600);
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Какие сцены бывают снаружи — то, что видит сценарий командами `wait screen`/`expect screen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SceneId {
    /// Игровая сцена (уровень).
    Game,
    /// Меню с именем активной формы (`MainMenu`, `GameMenu`, …).
    Menu(String),
    /// Ролик.
    Film,
    /// Экран загрузки уровня.
    Loading,
    /// Диагностика (уровень не загрузился).
    Diagnostic,
    /// Неопознанная сцена — на сегодня таких не бывает; диагностика, а не паника.
    Unknown,
}

/// Отложенный GPU (только для скриншотов): устройство и очередь wgpu.
struct OffscreenGpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// Живёт В ХОСТЕ, а не в сцене: сцена не меняется вовсе, а «источник» изменения ОЗ читается по
/// соседним событиям того же тика игровой трассы (`shot_hit`, `death`, `walk_start`, …).
#[derive(Default)]
struct Watch {
    /// ОЗ при прошлом кадре по каждому имени (`None` — тела нет / пула ОЗ нет / ушло).
    hp: Vec<(String, Option<i32>)>,
    /// Предыдущее значение `script_holds_the_game` (None — ещё не читали).
    hold: Option<bool>,
}

impl Watch {
    fn armed(&self) -> bool {
        !self.hp.is_empty()
    }
}

/// Пишется после серии. При заполнении сохраняет начало и считает пропуски.
pub(crate) struct LogicCapture {
    pub level: String,
    pub boot: Duration,
    pub entered: Option<Duration>,
    pub controllable: Option<Duration>,
    pub samples: Vec<(u64, u128)>,
    pub map_ticks: u64,
    started: Instant,
}

impl LogicCapture {
    pub fn new(level: String) -> Self {
        Self {
            level,
            boot: Duration::ZERO,
            entered: None,
            controllable: None,
            samples: Vec::with_capacity(65_536),
            map_ticks: 0,
            started: Instant::now(),
        }
    }
}

/// Headless-хост: держит сцену, ввод и накопленную трассу.
pub struct Host {
    driver: SceneDriver,
    text: TextRenderer,
    sound: SilentPlayer,
    input: InputRouter,
    assets: Rc<Assets>,
    game_dir: PathBuf,
    /// Суммарный номер тика по всем сценам (растёт с запуска прогона).
    ticks: u64,
    /// Трасса игры, накопленная из шва [`GameScene::debug_drain_trace`].
    trace: Vec<TraceEvent>,
    /// Покадровый смотритель диагностики (`sandbox watch`); пуст — не вооружён.
    watch: Watch,
    gpu: Option<OffscreenGpu>,
    finished: bool,
    pub(crate) perf: Option<LogicCapture>,
}

impl Host {
    /// Загрузить игру без окна — весь boot `shell::app::run`, кроме окна и звука.
    ///
    #[must_use]
    pub fn boot(options: &LaunchOptions, game_dir: PathBuf) -> Self {
        // Хост-прогонщик живёт без lock-файла одного экземпляра: гонять сценарий рядом с
        // живой игрой — нормальный сценарий работы, а не конфликт.
        std::env::set_var("KDR_NO_INSTANCE_LOCK", "1");
        kdgame::core::config::set_game_root(&game_dir);
        let assets = Rc::new(Assets::new(game_dir.clone()));
        // Как `shell::app::run`: игра определяется по данным при построении VFS и становится игрой процесса.
        eprintln!("kdrport harness: {}", assets.game_detection().describe());
        kdgame::core::game_dir::set_game_kind(assets.game());
        // Как `shell::app::run`: `-nofilms` пропускает сюжетные ролики (`movie()` сцен, ролик новой
        // игры). Без этого `movie(e2_1)` 1.8 держал очередь актов сценариев с `-nofilms`.
        kdgame::logic::movies::set_skip_story_films(options.no_films);
        // Порядок как в `shell::app::run`: скрипты актов читаются ДО построения первой сцены
        // (условие, уже истинное при постройке графа, не сработает никогда). `-notriggers` ставит
        // ПУСТУЮ кампанию (`PolRuntime::from_sources(Vec::new())`): интро-цепочка h_house держит
        // очередь актов и кончается `level(china_town)`, иначе «живой бой без катсцен» недостижим.
        if options.no_triggers {
            kdgame::logic::pol::runtime::install(
                kdgame::logic::pol::runtime::PolRuntime::from_sources(Vec::new()),
            );
            eprintln!("kdrport harness: -notriggers -- кампания заменена пустой, триггеров нет");
        } else {
            kdgame::logic::pol::runtime::init(&assets);
        }
        let config = SystemConfig::load();
        kdgame::core::config::init_registry(config.clone());
        kdgame::core::config::install_gamma_sink(skin_ui::window::set_present_gamma);
        kdgame::core::config::set_engine_gamma(config.video().gamma);
        let plan = BootPlan::from(options, &kdgame::logic::movies::boot_films());
        // Просмотренность стартовых роликов ставится ДО их открытия — та же проводка,
        // что у `shell::app::boot_playlist` + `mark_watched`.
        kdgame::logic::movies::mark_watched(plan.films.iter().map(|film| format!("{film}.bik")));
        let initial = if plan.films.is_empty() {
            route_scene(assets.clone(), &plan.route, options, &config)
        } else {
            // Дорожка — звук самого `.bik` (или `.ogg` перекодировки) едет вместе с клипом.
            let sources: Vec<kdgame::shell::scenes::FilmClip> = plan
                .films
                .iter()
                .filter_map(|name| {
                    kdgame::data::clip::ClipSource::open_film(&assets, name).map(|source| {
                        // Харнесс — безголовый инструмент: неоткрывшиеся плёнки тихо
                        // пропускаются (карточка ошибки §A10 — поведение ЖИВОЙ игры, в
                        // прогонах она лишь тратит кадры).
                        kdgame::shell::scenes::FilmClip::from_film(source, &assets, name)
                    })
                })
                .collect();
            if sources.is_empty() {
                route_scene(assets.clone(), &plan.route, options, &config)
            } else {
                match &plan.route {
                    Route::IntoGame(GameRoute::DirectLevel(level)) => {
                        let assets = assets.clone();
                        let level = level.clone();
                        let debug_options = DebugOptions::from_launch_options(options);
                        let system_config = config;
                        SceneNode::Canvas(Box::new(FilmScene::from_clips_deferred(
                            sources,
                            move || {
                                LoadingScene::node(assets, &level, debug_options, system_config)
                            },
                        )))
                    }
                    _ => SceneNode::Canvas(Box::new(FilmScene::from_clips(
                        sources,
                        route_scene(assets.clone(), &plan.route, options, &config),
                    ))),
                }
            }
        };
        Self {
            driver: SceneDriver::new(initial),
            text: TextRenderer::from_bytes(BUNDLED_FONT),
            sound: SilentPlayer,
            input: InputRouter::new(SURFACE, LOGICAL_CANVAS),
            assets,
            game_dir,
            ticks: 0,
            trace: Vec::new(),
            watch: Watch::default(),
            gpu: None,
            finished: false,
            perf: None,
        }
    }

    /// Корень игры, с которым хост загрузился.
    #[must_use]
    pub fn game_dir(&self) -> &Path {
        &self.game_dir
    }

    /// Активы игры (одни на весь прогон — они кешируют картинки интерфейса).
    #[must_use]
    pub fn assets(&self) -> &Rc<Assets> {
        &self.assets
    }

    /// Сколько тиков прошло с запуска хоста (по всем сценам).
    #[must_use]
    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    /// Сцена запросила выход (`SceneCmd::Quit`).
    #[must_use]
    pub fn finished(&self) -> bool {
        self.finished
    }

    /// Накопленная трасса игры (события со всех прогнанных кадров).
    #[must_use]
    pub fn trace(&self) -> &[TraceEvent] {
        &self.trace
    }

    // Цикл и ввод

    /// Один тик логики (16 мс), затем дренирование трассы игры.
    pub fn tick_frame(&mut self) {
        if self.finished {
            return;
        }
        let started = self.perf.as_ref().and_then(|perf| {
            self.game()
                .filter(|game| game.debug_level_name() == perf.level)
                .map(|_| Instant::now())
        });
        let cmd = self.with_scene(|scene, ctx| match scene {
            SceneNode::Canvas(scene) => scene.tick(TICK, ctx),
            SceneNode::Gpu(scene) => scene.tick(TICK, ctx),
        });
        self.apply(cmd);
        self.ticks += 1;
        if self.perf.is_some() {
            self.record_perf_tick(started);
        }
        self.drain_game_trace();
        self.pump_watch();
    }

    fn record_perf_tick(&mut self, started: Option<Instant>) {
        let elapsed = started.map(|start| start.elapsed().as_nanos());
        let Some(mut perf) = self.perf.take() else {
            return;
        };
        if let Some(game) = self
            .game()
            .filter(|game| game.debug_level_name() == perf.level)
        {
            let since_start = perf.started.elapsed();
            perf.entered.get_or_insert(since_start);
            if let Some(elapsed) = elapsed {
                perf.map_ticks += 1;
                if perf.samples.len() < perf.samples.capacity() {
                    perf.samples.push((self.ticks, elapsed));
                }
                if perf.controllable.is_none() && game.debug_perf_controllable() {
                    perf.controllable = Some(since_start);
                }
            }
        }
        self.perf = Some(perf);
    }

    /// Прогнать `n` тиков.
    pub fn tick_n(&mut self, n: u32) {
        for _ in 0..n {
            if self.finished {
                return;
            }
            self.tick_frame();
        }
    }

    /// Доставить событие ввода в текущую сцену — тот же путь, что у оконного драйвера.
    pub fn send_event(&mut self, event: UiEvent) {
        let cmd = self.with_scene(|scene, ctx| match scene {
            SceneNode::Canvas(scene) => scene.on_event(event, ctx),
            SceneNode::Gpu(scene) => scene.on_event(event, ctx),
        });
        self.apply(cmd);
        self.drain_game_trace();
    }

    fn apply(&mut self, cmd: SceneCmd) {
        if matches!(cmd, SceneCmd::Quit) {
            self.finished = true;
            return;
        }
        let switched = matches!(&cmd, SceneCmd::Switch(_));
        self.driver.apply(cmd);
        if switched {
            // Смена сцены сбрасывает состояние курсора в трансляторе — то же делает
            // `SceneRuntime::apply` в живом окне.
            self.input.on_scene_switch();
            // Размер кадра игровой сцены: в живом окне его пишет `render`, здесь кадра
            // нет — ставим швом при смене сцены (загрузка уровня -> игра), чтобы клики и
            // HUD-раскладка имели чем анпроецировать до первого `screenshot`.
            if let Some(game) = self.game_mut() {
                game.debug_set_frame_size(SURFACE.0, SURFACE.1);
            }
        }
    }

    fn with_scene<R>(&mut self, body: impl FnOnce(&mut SceneNode, &mut SceneCtx<'_>) -> R) -> R {
        let Self {
            driver,
            text,
            sound,
            ..
        } = self;
        let mut ctx = SceneCtx {
            sound,
            text,
            present: None,
        };
        body(driver.scene_mut(), &mut ctx)
    }

    fn drain_game_trace(&mut self) {
        let events = match self.game_mut() {
            Some(game) => game.debug_drain_trace(),
            None => return,
        };
        self.trace.extend(events);
    }

    /// Пустой список имён снимает.
    pub fn arm_watch(&mut self, names: &[String]) {
        self.watch.hp = names.iter().cloned().map(|name| (name, None)).collect();
        self.watch.hold = None;
    }

    /// Один кадр смотрителя: сравнить ОЗ подсматриваемых тел и флаг «очередь актов держит
    /// игру» с прошлым кадром, положить в трассу синтетические события об ИЗМЕНЕНИЯХ.
    fn pump_watch(&mut self) {
        if !self.watch.armed() {
            return;
        }
        let Some(game) = self.game() else {
            return;
        };
        let snapshot = game.debug_snapshot();
        let hold = kdgame::logic::pol::runtime::with(&self.assets, |campaign| {
            campaign.script_holds_the_game()
        });
        let context = format!(
            "turn={:?}, screen={:?}, hold={hold}",
            snapshot.turn_side, snapshot.screen
        );
        if self.watch.hold != Some(hold) {
            let from = self.watch.hold;
            self.watch.hold = Some(hold);
            self.trace.push(TraceEvent {
                tick: snapshot.tick,
                seconds: snapshot.seconds,
                kind: "script_hold".to_owned(),
                actor: None,
                target: None,
                data: format!("holds {from:?} -> {hold}, turn={:?}", snapshot.turn_side),
            });
        }
        for (name, seen) in &mut self.watch.hp {
            // Первое ЖИВОЕ тело под именем (подстрока в sys_name — как у `hp`-условия);
            // исчезнувшее (is_gone) тело даёт None — уход со сцены тоже изменение.
            let found = snapshot
                .bodies
                .iter()
                .find(|body| !body.is_gone && body.sys_name.contains(name.as_str()))
                .map(|body| (body.number, body.hex, body.hp));
            let now = found.and_then(|(_, _, hp)| hp);
            if &now == seen {
                continue;
            }
            let detail = match found {
                Some((number, hex, hp)) => {
                    format!("body#{number} hex={hex} hp={hp:?}")
                }
                None => "тела нет (ушло/не размещено)".to_owned(),
            };
            self.trace.push(TraceEvent {
                tick: snapshot.tick,
                seconds: snapshot.seconds,
                kind: "hp_watch".to_owned(),
                actor: found.map(|(number, _, _)| number),
                target: None,
                data: format!("{name} hp {seen:?} -> {now:?} ({detail}; {context})"),
            });
            *seen = now;
        }
    }

    // Сцены

    /// Какая сцена сейчас активна.
    #[must_use]
    pub fn scene_id(&self) -> SceneId {
        match self.driver.scene() {
            SceneNode::Gpu(scene) => {
                // Единственный GPU-сцена workspace'а — GameScene; даункаст и есть вопрос.
                if scene.as_any().is::<GameScene>() {
                    SceneId::Game
                } else {
                    SceneId::Unknown
                }
            }
            SceneNode::Canvas(scene) => {
                let any: &dyn Any = scene.as_any();
                if any.is::<FilmScene>() {
                    SceneId::Film
                } else if any.is::<LoadingScene>() {
                    SceneId::Loading
                } else if let Some(menu) = any.downcast_ref::<MenuScene>() {
                    SceneId::Menu(menu.active_form().to_owned())
                } else {
                    // `DiagnosticScene` — приватный тип; Canvas-сцена, не опознанная выше,
                    // и есть диагностика провалившейся загрузки.
                    SceneId::Diagnostic
                }
            }
        }
    }

    /// Меню, если оно сейчас активно.
    #[must_use]
    pub fn menu(&self) -> Option<&MenuScene> {
        match self.driver.scene() {
            SceneNode::Canvas(scene) => scene.as_any().downcast_ref::<MenuScene>(),
            SceneNode::Gpu(_) => None,
        }
    }

    /// Меню на запись — швам, которые перекладывают внутренности формы
    /// (`MenuScene::buttons` читает и живые кнопки диалога настроек).
    #[must_use]
    pub fn menu_mut(&mut self) -> Option<&mut MenuScene> {
        match self.driver.scene_mut() {
            SceneNode::Canvas(scene) => scene.as_any_mut().downcast_mut::<MenuScene>(),
            SceneNode::Gpu(_) => None,
        }
    }

    /// Игровая сцена, если она сейчас активна.
    #[must_use]
    pub fn game(&self) -> Option<&GameScene> {
        match self.driver.scene() {
            SceneNode::Gpu(scene) => scene.as_any().downcast_ref::<GameScene>(),
            SceneNode::Canvas(_) => None,
        }
    }

    /// Игровая сцена на запись.
    #[must_use]
    pub fn game_mut(&mut self) -> Option<&mut GameScene> {
        match self.driver.scene_mut() {
            SceneNode::Gpu(scene) => scene.as_any_mut().downcast_mut::<GameScene>(),
            SceneNode::Canvas(_) => None,
        }
    }

    fn input_target(&self) -> InputTarget {
        match self.driver.scene() {
            SceneNode::Canvas(_) => InputTarget::Canvas,
            SceneNode::Gpu(scene) => InputTarget::Gpu(scene.cursor_mode()),
        }
    }

    // Ввод «как у игрока»

    /// Подвинуть мышь в физические координаты поверхности (тот же маршрут, что у
    /// `WindowEvent::CursorMoved`).
    pub fn move_mouse(&mut self, physical: (f64, f64)) {
        if let SceneNode::Canvas(scene) = self.driver.scene() {
            self.input.set_canvas_mode(scene.presentation());
        }
        let target = self.input_target();
        if let Some(event) = self.input.cursor(target, physical) {
            self.send_event(event);
        }
    }

    /// Полный клик левой кнопкой: навести курсор, нажать, отпустить. Canvas-сцены получают
    /// `MouseDown`/`MouseUp`, GPU — `MouseButton` — ровно как транслирует InputRouter.
    pub fn click_left(&mut self, physical: (f64, f64)) {
        self.move_mouse(physical);
        let target = self.input_target();
        if let Some(event) =
            self.input
                .mouse_button(target, MouseButton::Left, ElementState::Pressed)
        {
            self.send_event(event);
        }
        if let Some(event) =
            self.input
                .mouse_button(target, MouseButton::Left, ElementState::Released)
        {
            self.send_event(event);
        }
    }

    /// Нажать и отпустить клавишу.
    pub fn press_key(&mut self, code: KeyCode) {
        self.key(code, ElementState::Pressed);
        self.key(code, ElementState::Released);
    }

    /// Зажать или отпустить клавишу (для модификаторов вроде Alt).
    pub fn key(&mut self, code: KeyCode, state: ElementState) {
        let event = self.input.key(code, state, false);
        self.send_event(event);
    }

    /// Колесо на `units` делений.
    pub fn wheel(&mut self, units: f32) {
        let event = self.input.wheel(MouseScrollDelta::LineDelta(0.0, units));
        self.send_event(event);
    }

    /// Промотать ролик как игрок: Space продвигает `FilmScene` на один ролик (мышь у цикла
    /// оригинала не работает — только `byte_70DCC1`/`byte_70DC89`, Space/Esc). `false` — текущая
    /// сцена не ролик.
    pub fn skip_film(&mut self) -> bool {
        if self.scene_id() != SceneId::Film {
            return false;
        }
        // Каждое нажатие съедает ОДИН ролик очереди; очередь заставок стартует из трёх.
        for _ in 0..8 {
            if self.scene_id() != SceneId::Film {
                return true;
            }
            self.send_event(UiEvent::Key {
                code: KeyCode::Space,
                state: skin_ui::scene::UiElementState::Pressed,
                repeat: false,
            });
            self.tick_frame();
        }
        true
    }

    // Геометрия «экрана»

    /// Центр гекса карты в физических пикселях кадра — для `click world`.
    ///
    /// `None` — сейчас не игра, гекса нет в сетке или точка за экраном.
    #[must_use]
    pub fn world_hex_to_screen(&self, hex: u32) -> Option<(f64, f64)> {
        let game = self.game()?;
        let center = game.debug_grid()?.hexes.get(hex as usize)?.center;
        let camera = game.camera();
        let aspect = SURFACE.0 as f32 / SURFACE.1 as f32;
        let clip = camera.view_projection_matrix(aspect)
            * glam::Vec4::new(center[0], center[1], center[2], 1.0);
        if clip.w <= 0.0 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        let x = (ndc.x + 1.0) / 2.0 * SURFACE.0 as f32;
        let y = (1.0 - ndc.y) / 2.0 * SURFACE.1 as f32;
        Some((f64::from(x), f64::from(y)))
    }

    /// Позиция тела на экране — для `click body` (тот же анпроецирующий путь поймает его).
    #[must_use]
    pub fn body_to_screen(&self, number: usize) -> Option<(f64, f64)> {
        self.body_to_screen_at(number, 0.0)
    }

    /// [`Self::body_to_screen`] на высоте `dz` над ногами тела (наведение на корпус, а не на гекс под ним).
    #[must_use]
    pub fn body_to_screen_at(&self, number: usize, dz: f32) -> Option<(f64, f64)> {
        let mut position = self.game()?.try_body(number)?.position;
        position[2] += dz;
        let game = self.game()?;
        let camera = game.camera();
        let aspect = SURFACE.0 as f32 / SURFACE.1 as f32;
        let clip = camera.view_projection_matrix(aspect)
            * glam::Vec4::new(position[0], position[1], position[2], 1.0);
        if clip.w <= 0.0 {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        let x = (ndc.x + 1.0) / 2.0 * SURFACE.0 as f32;
        let y = (1.0 - ndc.y) / 2.0 * SURFACE.1 as f32;
        Some((f64::from(x), f64::from(y)))
    }

    /// Тело по имени (`sys_name`/отображаемое/`team`/номер), подстрокою.
    #[must_use]
    pub fn body_name_number(&self, name: &str) -> Option<usize> {
        let game = self.game()?;
        game.bodies()
            .find(|(number, placement)| {
                !placement.is_gone()
                    && (placement.sys_name.contains(name)
                        || placement.display_name.contains(name)
                        || placement.team == name
                        || number.to_string() == name)
            })
            .map(|(number, _)| number)
    }

    /// Логическая точка Canvas меню → физические пиксели поверхности (центр пикселя).
    #[must_use]
    pub fn logical_to_physical(&self, logical: (i32, i32)) -> (f64, f64) {
        let viewport = letterbox(SURFACE, LOGICAL_CANVAS);
        let scale = f64::from(viewport.width) / f64::from(LOGICAL_CANVAS.0);
        (
            f64::from(viewport.x) + (f64::from(logical.0) + 0.5) * scale,
            f64::from(viewport.y) + (f64::from(logical.1) + 0.5) * scale,
        )
    }

    // Скриншоты

    /// Offscreen-рендер текущего кадра в PNG. Единственный рендер прогона: игровой сцене
    /// нужен лениво поднятый wgpu (как в `examples/hud.rs`), Canvas-сцены отдают холст CPU.
    ///
    /// # Errors
    /// [`HarnessError`], если wgpu не поднялся или PNG не записался.
    pub fn screenshot(&mut self, path: &Path) -> Result<(), HarnessError> {
        match self.driver.scene() {
            SceneNode::Canvas(_) => {
                let canvas = self.render_canvas();
                let rgba: Vec<u8> = canvas
                    .px
                    .iter()
                    .flat_map(|argb| {
                        [
                            (argb >> 16) as u8,
                            (argb >> 8) as u8,
                            *argb as u8,
                            (argb >> 24) as u8,
                        ]
                    })
                    .collect();
                write_png_rgba(path, &rgba, canvas.w, canvas.h)
            }
            SceneNode::Gpu(_) => self.render_game_png(path),
        }
    }

    fn render_canvas(&mut self) -> skin_ui::raster::Canvas {
        self.with_scene(|scene, ctx| match scene {
            SceneNode::Canvas(scene) => scene.render(ctx),
            SceneNode::Gpu(_) => skin_ui::raster::Canvas::new(800, 600),
        })
    }

    fn ensure_gpu(&mut self) -> Result<(), HarnessError> {
        if self.gpu.is_some() {
            return Ok(());
        }
        let instance = wgpu::Instance::default();
        let instance_result = pollster::block_on(async {
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions::default())
                .await
                .map_err(|_| HarnessError::NoGpuAdapter)?;
            Ok::<_, HarnessError>(
                adapter
                    .request_device(&wgpu::DeviceDescriptor::default())
                    .await?,
            )
        });
        let (device, queue) = instance_result?;
        self.gpu = Some(OffscreenGpu { device, queue });
        Ok(())
    }

    fn render_game_png(&mut self, path: &Path) -> Result<(), HarnessError> {
        self.ensure_gpu()?;
        let (width, height) = SURFACE;
        // Кадр игры обязан знать размер ДО отрисовки — в окне его ставит `render`,
        // здесь ставим швом, тем же правилом «изменилось ⇒ пересчитать пик».
        if let Some(game) = self.game_mut() {
            game.debug_set_frame_size(width, height);
        }
        let Self {
            driver,
            text,
            sound,
            gpu,
            ..
        } = self;
        let OffscreenGpu { device, queue } = gpu.as_mut().expect("ensure_gpu выше");
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("harness-color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = color.create_view(&Default::default());
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut frame = GpuFrame {
                device,
                queue,
                encoder: &mut encoder,
                color: &view,
                format: FORMAT,
                width,
                height,
                scale_factor: 1.0,
            };
            let mut ctx = SceneCtx {
                sound,
                text,
                present: None,
            };
            match driver.scene_mut() {
                SceneNode::Gpu(scene) => scene.render(&mut ctx, &mut frame),
                SceneNode::Canvas(_) => {
                    return Err(HarnessError::ExpectedGameFrame);
                }
            }
        }
        let padded = (width * 4).div_ceil(256) * 256;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("harness-readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &color,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let mapped = slice.get_mapped_range().expect("буфер отображён");
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height {
            let start = (row * padded) as usize;
            rgba.extend_from_slice(&mapped[start..start + (width * 4) as usize]);
        }
        drop(mapped);
        buffer.unmap();
        write_png_rgba(path, &rgba, width, height)
    }
}

/// Построить первую сцену по плану загрузки — копия `shell::app::route_scene`.
fn route_scene(
    assets: Rc<Assets>,
    route: &Route,
    options: &LaunchOptions,
    system_config: &SystemConfig,
) -> SceneNode {
    match route {
        Route::MainMenu => SceneNode::Canvas(Box::new(MenuScene::open(
            assets,
            "MainMenu",
            system_config.clone(),
        ))),
        Route::IntoGame(GameRoute::DirectLevel(level)) => LoadingScene::node(
            assets,
            level,
            DebugOptions::from_launch_options(options),
            system_config.clone(),
        ),
        Route::IntoGame(GameRoute::DeferredLoad(save)) => GameScene::diagnostic_node(
            assets,
            GameRoute::DeferredLoad(save.clone()).diagnostic(),
            system_config.clone(),
        ),
    }
}

/// RGBA-байты → PNG.
///
/// # Errors
/// [`HarnessError`], если файл не создался или кодек отказал.
pub fn write_png_rgba(
    path: &Path,
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<(), HarnessError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| HarnessError::CreateDir {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    let file = std::fs::File::create(path).map_err(|source| HarnessError::CreateFile {
        path: path.to_path_buf(),
        source,
    })?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(HarnessError::PngHeader)?;
    writer.write_image_data(rgba).map_err(HarnessError::PngData)
}
