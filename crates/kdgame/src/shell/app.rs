//! Подъём игры: охрана → конфиг → план запуска → вступительные ролики → главное меню.
use crate::core::boot::{BootPlan, GameRoute, Route};
use crate::core::cli::LaunchOptions;
use crate::core::config::{SystemConfig, WindowMode};
use crate::data::clip::ClipSource;
use crate::data::Assets;
use crate::level::scene::{DebugOptions, GameScene};
use crate::shell::instance::InstanceGuard;
use crate::shell::loading_screen::LoadingScene;
use crate::shell::scenes::{FilmClip, FilmScene, MenuScene};
use skin_ui::scene::SceneNode;
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use skin_ui::window::WindowPolicy;
use std::rc::Rc;

/// Размер окна порта берётся из настроек порта ([`SystemConfig::window`], ключи `port.window.*` общего файла `port.cfg`, {ОТСТ решение владельца}): оригинал размера окна не знал (`sub_46BCE0` закрепляет цель рендера 800×600, `system.video.width`/`height` не читал никто). Умолчание — «по экрану» (решение владельца 2026-10-13): полный экран рисует кадр в родном разрешении монитора, окно — 4/5 экрана в его пропорциях (`skin_ui::window::screen_fit_size`); монитор не найден — запасной `1600×1200` ([`crate::core::config::WINDOW_FALLBACK_SIZE`]).
/// Иконка окна и Dock: «синий кристалл» из ресурсов оригинального `kdgame.exe` (`assets/icons/README.md`), 64×64.
const WINDOW_ICON_PNG: &[u8] = include_bytes!("../../../../assets/icons/kdr-64.png");

fn window_policy(options: &LaunchOptions, config: &SystemConfig) -> WindowPolicy {
    let window = config.window();
    // Флаги `-fs`/`-windowed` перекрывают настройку: `-fs` в режиме «окно» даёт окно без рамки на весь рабочий стол.
    let fullscreen = options
        .fullscreen
        .unwrap_or(window.mode != WindowMode::Windowed);
    WindowPolicy {
        initial_size: window
            .size
            .unwrap_or(crate::core::config::WINDOW_FALLBACK_SIZE),
        fit_screen: window.size.is_none(),
        logical_canvas: crate::core::consts::CANVAS_SIZE,
        resizable: true,
        transparent: false,
        fullscreen,
        exclusive: fullscreen && window.mode == WindowMode::Exclusive,
        maximized: window.maximized,
        icon_png: Some(WINDOW_ICON_PNG),
    }
}

/// Размер и «развёрнуто» оконного окна при выходе ложатся в реестр, если игрок их менял рукой и настройка «запоминать размер» включена ({ОТСТ решение владельца}). Развёрнутое окно сохраняет только признак (его размер — весь рабочий стол); полноэкранное не трогает ничего. Размер, с которым окно открылось (`opened`), не пишется: иначе «по экрану» после первого же выхода превращалось бы в число.
fn remember_window_state(
    config: &mut SystemConfig,
    state: Option<skin_ui::window::WindowState>,
    opened: Option<skin_ui::window::WindowState>,
) {
    let window = config.window();
    let Some(state) = state else { return };
    if !window.remember_size || window.mode != WindowMode::Windowed {
        return;
    }
    config.set_int(
        crate::core::config::WINDOW_MAXIMIZED_KEY,
        i64::from(state.maximized),
    );
    if !state.maximized && opened.map(|o| o.logical_size) != Some(state.logical_size) {
        let (width, height) = state.logical_size;
        config.set_int(crate::core::config::WINDOW_WIDTH_KEY, i64::from(width));
        config.set_int(crate::core::config::WINDOW_HEIGHT_KEY, i64::from(height));
    }
}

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
        // `-level` тоже идёт через [`LoadingScene`]: `route_scene` зовётся ДО `run_scenes`, окна и поверхности ещё нет, Present некуда положить. Держатель сдвигает старт загрузки на первый тик открытого окна.
        Route::IntoGame(GameRoute::DirectLevel(level)) => LoadingScene::node(
            assets,
            level,
            DebugOptions::from_launch_options(options),
            system_config.clone(),
        ),
        // `-load` грузит слот на старте тем же занавесом и трактом, что список слотов меню. Отказ (нет слота, пустой файл, чужая версия) — диагностический экран, не падение.
        Route::IntoGame(GameRoute::DeferredLoad(save)) => deferred_load_node(
            assets,
            save,
            &DebugOptions::from_launch_options(options),
            system_config,
        ),
    }
}

/// Узел старта из сейва — `-load <имя слота>`. Имя — слот оригинала (`save0`…`save7`/`os_quicksave`) или порт-имя быстрого (`quicksave`); файл — `<корень>/saves/<слот>.json`. Незнакомое имя — диагностика с именем и списком слотов ([`crate::logic::saves::unknown_slot_message`]); нечитаемый файл — отказ с его текстом. Оба — диагностический экран.
#[must_use]
pub fn deferred_load_node(
    assets: Rc<Assets>,
    save: &str,
    options: &DebugOptions,
    system_config: &SystemConfig,
) -> SceneNode {
    let saves_dir = assets.base.join("saves");
    deferred_load_node_from(assets, save, &saves_dir, options, system_config)
}

/// [`deferred_load_node`] с явным каталогом сейвов — шов тестов, чтобы не писать в настоящий профиль игры.
#[must_use]
pub fn deferred_load_node_from(
    assets: Rc<Assets>,
    save: &str,
    saves_dir: &std::path::Path,
    options: &DebugOptions,
    system_config: &SystemConfig,
) -> SceneNode {
    match crate::logic::saves::slot_by_name(save)
        .map(|slot| crate::logic::saves::slot_read_path(saves_dir, slot))
        .map(|path| crate::level::scene::load_save_file(&path, &assets))
    {
        Some(Ok(data)) => {
            LoadingScene::saved_node(assets, data, options.clone(), system_config.clone())
        }
        Some(Err(error)) => GameScene::diagnostic_node(
            assets,
            format!("save loading (-load {save}): {error}"),
            system_config.clone(),
        ),
        None => GameScene::diagnostic_node(
            assets,
            // Отказ называет введённое имя и перечисляет слоты.
            crate::logic::saves::unknown_slot_message(save),
            system_config.clone(),
        ),
    }
}

/// Поднимает `muffle` и грузит поставочные звуковые скрипты — `Muffle::ISound::initInstance`, который `kdgame.exe` зовёт один раз на старте (один из четырёх символов, импортируемых из `muffle.dll`, `imports.tsv`).
///
/// Любой отказ сообщается и глушится: машина без устройства вывода, CI и безголовый захват должны работать дальше. С неподнятым синглтоном [`crate::logic::sound::SoundBridge`] просто молчит.
///
/// Громкости из реестра применяются ЗДЕСЬ, при старте процесса, ≙ хвост `sub_402650`, который Shell-ctor `sub_4AE070` зовёт ДО меню. Иначе меню звучало бы с громкостью 1.0 вместо 0.5. Уровень и экран настроек переприменяют то же своими путями; повтор — безвредная перезапись.
fn start_audio(assets: &Assets, config: &SystemConfig) {
    // Открытие устройства (CoreAudio ~65 мс), движок и разбор `.seng` идут в фоне, пока главный поток строит меню и окно: первое обращение игры к звуку (`Sound::with`) дождётся готовности ([`muffle::Sound::init_in_background`]). Порядок и содержимое звуков те же, диагностика — теми же строками.
    let files = assets.file_source();
    let read_scripts = assets.sound_scripts_reader();
    let config = config.clone();
    muffle::Sound::init_in_background(move || {
        let backend: Box<dyn muffle::Backend> = if no_audio_device() {
            let format = muffle::pcm::AudioFormat {
                rate: 48_000,
                channels: 2,
            };
            Box::new(muffle::NullBackend::new(format))
        } else {
            match muffle::CpalBackend::default_output() {
                Ok(backend) => Box::new(backend),
                Err(error) => {
                    eprintln!("kdrport: no audio output ({error}); the game runs silent");
                    return;
                }
            }
        };
        crate::core::boot_clock::mark("  cpal default_output");
        bring_audio_up_with(backend, files, read_scripts(), &config);
    });
}

/// `KDR_NO_AUDIO=1` — не открывать устройство вывода звука вовсе (звуковой движок работает вхолостую). Для прогонов разработчика и агентов рядом с живым пользователем: открытое устройство мешает звуку других приложений. Добавка порта.
fn no_audio_device() -> bool {
    std::env::var_os("KDR_NO_AUDIO").is_some_and(|value| !value.is_empty() && value != "0")
}

/// Собственно подъём аудио — отдельно от [`start_audio`], чтобы тест мог поднять тот же путь на `CaptureBackend` (без устройства вывода) и увидеть применение громкостей.
#[cfg(test)]
fn bring_audio_up(backend: Box<dyn muffle::Backend>, assets: &Assets, config: &SystemConfig) {
    bring_audio_up_with(
        backend,
        assets.file_source(),
        assets.sound_scripts(),
        config,
    );
}

/// [`bring_audio_up`] по готовым частям (файловый источник и тексты скриптов) — их можно снять в одном потоке, а поднять в другом.
fn bring_audio_up_with(
    backend: Box<dyn muffle::Backend>,
    files: std::sync::Arc<dyn muffle::FileSource>,
    scripts: Vec<(String, String)>,
    config: &SystemConfig,
) {
    if let Err(error) = muffle::Sound::init(backend, files) {
        eprintln!("kdrport: audio engine refused to start ({error}); the game runs silent");
        return;
    }
    crate::core::boot_clock::mark("  Sound::init");
    let mut blocks = 0usize;
    for (logical, text) in &scripts {
        match muffle::Sound::with(|sound| sound.load_script(text)) {
            Some(Ok(count)) => blocks += count,
            Some(Err(error)) => eprintln!("kdrport: sound script {logical}: {error:?}"),
            None => return,
        }
    }
    crate::core::boot_clock::mark("  load_script done");
    // ДО меню, сразу за загрузкой скриптов, тем же хвостом, что `sub_402650`.
    crate::logic::sound::apply_registry_volumes(config);
    eprintln!(
        "kdrport: audio up, {} sound script(s), {blocks} block(s)",
        scripts.len()
    );
}

/// Плейлист стартовых заставок в том виде, в каком его получает проигрыватель оригинала: имена ФАЙЛОВ, а не логические имена плана.
///
/// Здесь встречаются два словаря, и склейка хрупкая: план несёт логические имена (`Assets::film` клеит к ним `.bik`), а таблица `0x70BD08` хранит поставочные имена `.bik`, и сравнение в `sub_40C880` побайтовое. Разойдись они на символ — бит не взведётся, и никто не заметит. Отдельная функция, чтобы тест мерил именно её.
fn boot_playlist(plan: &BootPlan) -> Vec<String> {
    plan.films
        .iter()
        .map(|film| format!("{film}.bik"))
        .collect()
}

/// Бут-ролики играют ДО маршрута — ЛЮБОГО, не только `-level`. У оригинала `sub_46BCE0` крутится синхронно в конструкторе Shell, а сцена маршрута строится лениво из главного цикла ПОСЛЕ роликов (MenuMgr/`External` и единственный стартующий тему `sub_47A8D0` — для MainMenu, `GameScreen`/`LoadingScene` — для игры). Энергичный `route_scene` заводил бы `MenuScene::open("MainMenu")` и его тему ещё ДО плёнок.
///
/// Все маршруты идут через [`FilmScene::from_clips_deferred`]: сцена (и её музыка и загрузка — для `-level`/`-load` держатель [`LoadingScene`] сдвигает старт на первый тик открытого окна) рождается, когда очередь плёнок иссякла.
pub(crate) fn boot_film_scene(
    clips: Vec<FilmClip>,
    assets: Rc<Assets>,
    plan: &BootPlan,
    options: &LaunchOptions,
    config: &SystemConfig,
) -> SceneNode {
    let route = plan.route.clone();
    let options = options.clone();
    let config = config.clone();
    SceneNode::Canvas(Box::new(FilmScene::from_clips_deferred(clips, move || {
        route_scene(assets, &route, &options, &config)
    })))
}

pub fn run() -> i32 {
    crate::core::boot_clock::start();
    skin_ui::boot::set_mark_sink(crate::core::boot_clock::mark);
    let options = LaunchOptions::from_env();
    // Отладочный шов порта (`-rngseed N`): задаёт переменную окружения, которую читает `Lehmer::at_wall_clock`, ДО первой загрузки уровня; флаг сильнее уже выставленной переменной. У движка повторить запуск нечем — он сеет генератор часами. Без флага игра просит ЧАСЫ: умолчание библиотеки — закреплённое зерно (`rng::DEFAULT_PINNED_SEED`), чтобы проверки не зависели от секунды запуска, и часы читает только эта строка. Убери её — раскладка станет вечно одинаковой.
    match options.rng_seed {
        Some(seed) => {
            crate::logic::rng::pin_seed(Some(seed));
            eprintln!(
                "kdrport: -rngseed {seed} -- расстановка повторится при следующем таком запуске"
            );
        }
        None => crate::logic::rng::pin_seed(None),
    }
    let _instance = match InstanceGuard::acquire() {
        Some(guard) => guard,
        None => {
            eprintln!("kdrport: another instance is already running");
            return 1;
        }
    };

    // Поведенческие флаги окна запуска (`-freelook`, `-sandbox`, …) действуют и в новой игре из меню, и после загрузки, и при переходе по карте.
    DebugOptions::set_session(&options);

    // `-nofilms`: заодно сюжетные ролики (вход в новую игру, `movie()` сценария), не только стартовые заставки.
    crate::logic::movies::set_skip_story_films(options.no_films);

    // `-console` (окно запуска, «Консоль на тильде на этот запуск»): консоль открывается без ключа в `system.cfg`; читы остаются за режимом разработчика.
    if options.console {
        crate::core::dev_mode::mark_console_session();
    }

    // Отладочный флаг запуска делает сеанс сеансом разработчика (отладочные клавиши уровня без ключа `port.debug.enabled`).
    if options.is_debug_session() {
        crate::core::dev_mode::mark_session();
    }

    // Отладочный порт (`-debugport N`): после гарда экземпляра — второй запуск не должен отнимать порт у первого.
    if let Some(port) = options.debug_port {
        match crate::core::debug_port::start(port) {
            Ok(()) => eprintln!(
                "kdrport: -debugport {port} -- отладочный порт слушает 127.0.0.1:{port} \
                 (python3 tools/kdr_debug.py --port {port})"
            ),
            Err(error) => eprintln!("kdrport: -debugport {port}: порт не поднят: {error}"),
        }
    }

    // `system.cfg` порта лежит в каталоге игры (`core::config`, решение порта {ОТСТ}): корень известен ДО первого чтения настроек, а `Assets::new` читает `game.mod`.
    let base = crate::core::game_dir::base_dir();
    crate::core::config::set_game_root(&base);
    // Отладочный порт из настроек (YOLO `port.yolo.debug_port`): только без флага `-debugport`, и в отличие от флага сеанс разработчика не включает.
    if options.debug_port.is_none() {
        if let Some(port) = crate::core::debug_port::port_from_config() {
            match crate::core::debug_port::start(port) {
                Ok(()) => eprintln!(
                    "kdrport: port.yolo.debug_port {port} -- отладочный порт слушает 127.0.0.1:{port} \
                     (python3 tools/kdr_debug.py --port {port})"
                ),
                Err(error) => eprintln!("kdrport: port.yolo.debug_port {port}: порт не поднят: {error}"),
            }
        }
    }
    // Настоящий запуск — единственный, кому можно писать `system.cfg` на диск (тесты и стенд — нет).
    crate::core::config::enable_writes();
    let assets = Rc::new(Assets::new(base));
    crate::core::boot_clock::mark("assets (vfs) ready");
    // Таблицы, шрифты, экраны и их картинки (и файлы `-level`) читаются заранее в фоне, пока идут разбор кампании, подъём звука и окно ([`Assets::prefetch_startup`]).
    assets.prefetch_startup(options.level.as_deref());
    // Игра определяется по данным один раз (при построении VFS) и становится игрой запуска.
    eprintln!("kdrport: {}", assets.game_detection().describe());
    crate::core::game_dir::set_game_kind(assets.game());
    // Параметры порта `kdrport_tuning.toml` (папка пользователя): читает только настоящий запуск и только после того, как игра известна (перекрытия `[game.<игра>]`).
    crate::core::tuning::enable_file();
    // Дисковая половина `saves\levels.dat` включается один раз на запуск, тем же каталогом `saves`, что и слоты. Тесты её НЕ включают: живые карты они грузят из корпуса игры и трогать файлы рядом с ним не вправе.
    crate::logic::levels_dat::enable(assets.base.join("saves"));
    // ≙ загрузка скриптов в конструкторе `Shell` (`sub_5C8420`, из `sub_4AE070`): `Scripts/acts/` читается ОДИН раз за запуск, здесь — не на уровень и не на «новую игру».
    //
    // Позиция этой строки важна. `PoL::Condition` уведомляет триггер только при ИЗМЕНЕНИИ, а проход сборки графа успокаивает все узлы молча: условие, уже истинное при сборке графа, ребра больше не даст, и триггер НЕ сработает никогда. `strigger start_game = context(h_house,0) & hero(player) : …` — ровно такой случай: перенеси строку ниже `route_scene`, и вступительная сцена кампании тихо умрёт при зелёных тестах (см. `crate::logic::pol::runtime`).
    if options.no_triggers {
        crate::logic::pol::runtime::init_empty(&assets);
    } else {
        crate::logic::pol::runtime::init(&assets);
    }
    // `system.cfg` читается ОДИН раз в процессный реестр (≙ `dword_70D90C`); локальный `config` ниже — лишь снимок для решений загрузки. Всё, что МЕНЯЕТ настройки (экран опций), идёт через реестр, как и запись при выходе, иначе `ok` затёрлась бы устаревшим клоном.
    //
    // Читается ДО `start_audio`: подъём аудио применяет громкости реестра тем же хвостом, что Shell-ctor оригинала (`sub_402650` ← `sub_4AE070`), ДО меню.
    let config = SystemConfig::load();
    crate::core::config::init_registry(config.clone());
    // «Помощник» показывает окна только в запущенной игре (не в тестах и стендах).
    crate::logic::helper::shell_started();
    crate::core::boot_clock::mark("pol scripts + config ready");
    start_audio(&assets, &config);
    crate::core::boot_clock::mark("audio up");
    // ≙ собственный вызов гаммы `sub_4AE070`: Shell-ctor читает `system.video.gamma` и отдаёт в `sub_4ACDA0` БЕЗ масштабирования (в отличие от двух мест экрана настроек, умножающих ползунок `0..1` на `3.0`), то есть сохранённое значение уже в единицах движка. Дальше картинку ведёт ячейка движка, а не реестр; почему это не одно значение — `core::config::ENGINE_GAMMA`.
    crate::core::config::install_gamma_sink(skin_ui::window::set_present_gamma);
    crate::core::config::set_engine_gamma(config.video().gamma);
    // Раз в кадр: внешние правки `system.cfg` и применение гаммы/громкостей, сменившихся в реестре (меню и уровень).
    skin_ui::window::install_frame_hook(crate::shell::live_settings::on_frame);
    let policy = window_policy(&options, &config);
    let plan = BootPlan::from(&options, &crate::logic::movies::boot_films());
    // ≙ верхний цикл `sub_46BCE0`: проигрыватель помечает КАЖДОЕ имя плейлиста просмотренным ДО открытия хоть одного файла, и стартовые заставки идут туда же (`sub_46B020` -> `sub_46BCE0`). Без этого маска `game.movies` не растёт и меню «Ролики» остаётся пустым.
    //
    // Именно `plan.films`, а не `FILM_SEQUENCE`: `-nointro`/`-nofilms` проигрыватель не зовут, помечать нечего.
    crate::logic::movies::mark_watched(boot_playlist(&plan));
    let initial = if plan.films.is_empty() {
        route_scene(assets.clone(), &plan.route, &options, &config)
    } else {
        // Файл ролика не открылся — ВИДИМАЯ ошибка, не молчаливый пропуск. Оригинал бросает исключение `mainmenu_no_film` (`sub_46BCE0`: отказ `BinkOpen`/`sub_4BD190` → `sub_5230E0` → CasusImprovisus); порт ставит на место клипа КАРТОЧКУ с той же строкой (`str_res.txt`), держит до Space/Esc и идёт по маршруту дальше (решение владельца). Шрифт и строка грузятся лениво — только при отказе.
        let no_film_card = |name: &str| {
            eprintln!(
                "kdrport: бут-ролик {name} не открылся ({})",
                assets.film(name).display()
            );
            let strings = std::fs::read(assets.asset("scripts/logic/str_res.txt"))
                .ok()
                .and_then(|bytes| {
                    crate::data::str_res::StringTable::parse("str_res.txt", &bytes).ok()
                })
                .unwrap_or_default();
            FilmClip::error_card(
                strings.get("mainmenu_no_film").to_owned(),
                name,
                crate::shell::loading_screen::load_font(
                    &assets,
                    crate::shell::loading_screen::TITLE_FONT,
                ),
            )
        };
        let clips: Vec<FilmClip> = plan
            .films
            .iter()
            .map(|name| match ClipSource::open(&assets.film(name)) {
                Some(source) => FilmClip::playing(
                    Box::new(source),
                    // Дорожка — звук самого `.bik` (или `.ogg` перекодировки, если `.bik` нет).
                    Some(assets.film_audio(name)),
                ),
                None => no_film_card(name),
            })
            .collect();
        boot_film_scene(clips, assets, &plan, &options, &config)
    };

    crate::core::boot_clock::mark("initial scene built");
    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    // `Shell::~Shell` (`sub_4AE740`) безусловно переписывает `system.cfg` при выходе; замыкание это повторяет и служит `on_shutdown` у `run_scenes`. Оно зовётся из `ApplicationHandler::exiting`, а не после возврата `run_scenes`: на macOS `Cmd+Q` завершает процесс через AppKit, не возвращая управление (замерено: `exiting()` срабатывает, `run_scenes` не возвращается). Файл переписывается каждым сеансом, даже без экрана настроек (см. `SystemConfig::save`).
    //
    // Сохраняется РЕЕСТР, а не локальный снимок: экран настроек пишет посреди сеанса, и снимок при загрузке молча отменил бы все правки.
    let on_shutdown = move || {
        let mut registry = crate::core::config::registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        remember_window_state(
            &mut registry,
            skin_ui::window::last_window_state(),
            skin_ui::window::opened_window_state(),
        );
        // Со слиянием: правки `system.cfg` извне за время сеанса не затираются, пишутся ключи, которые менял сам игрок.
        if let Err(error) = crate::core::config_sync::save_registry(&mut registry) {
            eprintln!("kdrport: could not write system.cfg on exit ({error})");
        }
    };
    let player = if no_audio_device() {
        None
    } else {
        skin_ui::audio::CpalSoundPlayer::new()
    };
    crate::core::boot_clock::mark("CpalSoundPlayer::new");
    let result = match player {
        Some(sound) => skin_ui::window::run_scenes(initial, text, sound, policy, on_shutdown),
        None => skin_ui::window::run_scenes(
            initial,
            text,
            skin_ui::audio::SilentPlayer,
            policy,
            on_shutdown,
        ),
    };
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("kdrport: window failed: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Подъём аудио применяет громкости реестра ПРИ СТАРТЕ ПРОЦЕССА — ≙ хвост `sub_402650` из Shell-ctor `sub_4AE070`, ДО меню. Тот же путь, что у `start_audio`, но на `CaptureBackend`: `musicvol 0` обязан доехать до группы 1 ещё до построения меню.
    #[test]
    fn boot_audio_applies_the_registry_volumes_before_any_menu() {
        let _lock = crate::test_support::audio_singleton();
        let root = test_dir("boot-volumes");
        let assets = Assets::new(root.clone());
        let mut config = SystemConfig::default();
        config.set_int("game.sound.musicvol", 0);
        let format = muffle::pcm::AudioFormat {
            rate: 44100,
            channels: 2,
        };
        let (backend, _capture) = muffle::CaptureBackend::new(format);
        bring_audio_up(Box::new(backend), &assets, &config);
        let applied = muffle::Sound::with(|sound| sound.group_volume(1)).unwrap_or(f32::NAN);
        muffle::Sound::shutdown();
        assert_eq!(
            applied, 0.0,
            "musicvol 0 обязан примениться при старте аудио, до меню"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Три стартовые заставки обязаны попасть РОВНО в биты 0, 1 и 2 таблицы `0x70BD08`.
    ///
    /// Мерится точным значением маски на чистом снимке, минуя процессный реестр: расстыковка словарей (`intro` против `intro.bik`, регистр, пробел) даёт `0`.
    #[test]
    fn the_three_boot_films_land_on_bits_zero_one_and_two() {
        let plan = BootPlan::from(
            &LaunchOptions::default(),
            &crate::logic::movies::boot_films(),
        );
        assert_eq!(
            boot_playlist(&plan),
            vec!["pub_logo.bik", "mist_logo.bik", "intro.bik"]
        );

        let mut config = SystemConfig::default();
        crate::logic::movies::mark_watched_in(&mut config, boot_playlist(&plan));
        assert_eq!(config.int(crate::logic::movies::MOVIES_KEY), 0b111);
    }

    /// Обратная сторона: `-nointro`/`-nofilms` проигрыватель не зовут, и маска не растёт.
    #[test]
    fn a_launch_without_films_marks_nothing() {
        let plan = BootPlan::from(
            &LaunchOptions::from_args(["-nointro".to_owned()]),
            &crate::logic::movies::boot_films(),
        );
        assert!(boot_playlist(&plan).is_empty());

        let mut config = SystemConfig::default();
        config.set_int(crate::logic::movies::MOVIES_KEY, 0b10);
        crate::logic::movies::mark_watched_in(&mut config, boot_playlist(&plan));
        assert_eq!(
            config.int(crate::logic::movies::MOVIES_KEY),
            0b10,
            "уже набранное не теряется и ничего не добавляется"
        );
    }

    fn test_dir(label: &str) -> std::path::PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};

        static NEXT_TEST_DIR: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "kdgame-app-test-{label}-{}-{}",
            std::process::id(),
            NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn window_policy_uses_cli_override_or_the_window_mode() {
        let windowed = SystemConfig::parse("port.window.mode \"0\"\r\n");
        let borderless = SystemConfig::parse("port.window.mode \"1\"\r\n");
        let fullscreen = |options: &LaunchOptions, config: &SystemConfig| {
            window_policy(options, config).fullscreen
        };

        assert!(!fullscreen(&LaunchOptions::default(), &windowed));
        assert!(fullscreen(&LaunchOptions::default(), &borderless));
        // Флаг командной строки главнее режима из файла, в обе стороны.
        let fs = LaunchOptions::from_args(["-fs".to_owned()]);
        let windowed_flag = LaunchOptions::from_args(["-windowed".to_owned()]);
        assert!(fullscreen(&fs, &windowed));
        assert!(!fullscreen(&windowed_flag, &borderless));
    }

    /// Размер, режим и «развёрнуто» идут из ключей `port.window.*`; эксклюзивный режим читает размер как физический режим монитора.
    #[test]
    fn the_window_policy_carries_the_configured_size_mode_and_maximized_flag() {
        let config = SystemConfig::parse(
            "port.window.width \"2560\"\r\nport.window.height \"1440\"\r\nport.window.maximized \"1\"\r\n",
        );
        let policy = window_policy(&LaunchOptions::default(), &config);
        assert_eq!(policy.initial_size, (2560, 1440));
        assert!(!policy.fit_screen, "явный размер не подменяется экраном");
        assert!(policy.maximized && !policy.fullscreen && !policy.exclusive);
        let exclusive = SystemConfig::parse(
            "port.window.mode \"2\"\r\nport.window.width \"1920\"\r\nport.window.height \"1080\"\r\n",
        );
        let policy = window_policy(&LaunchOptions::default(), &exclusive);
        assert!(policy.fullscreen && policy.exclusive);
        assert_eq!(policy.initial_size, (1920, 1080));
        // Мусор в файле не даёт окна меньше холста меню.
        let tiny = SystemConfig::parse("port.window.width \"10\"\r\nport.window.height \"-5\"\r\n");
        assert_eq!(
            window_policy(&LaunchOptions::default(), &tiny).initial_size,
            (800, 600)
        );
    }

    /// Старый файл порта с `system.video.windowed` не теряет выбор: он переезжает в режим окна.
    #[test]
    fn a_legacy_windowed_key_migrates_into_the_window_mode() {
        let old_fullscreen = SystemConfig::parse("system.video.windowed \"0\"\r\n");
        assert!(window_policy(&LaunchOptions::default(), &old_fullscreen).fullscreen);
        let old_windowed = SystemConfig::parse("system.video.windowed \"1\"\r\n");
        assert!(!window_policy(&LaunchOptions::default(), &old_windowed).fullscreen);
        // Явный новый ключ главнее старого.
        let both = SystemConfig::parse("system.video.windowed \"0\"\r\nport.window.mode \"0\"\r\n");
        assert!(!window_policy(&LaunchOptions::default(), &both).fullscreen);
        // Запись при выходе старый ключ не пишет, а режим пишет.
        let written = String::from_utf8(old_fullscreen.serialize()).unwrap();
        assert!(written.contains("port.window.mode \"1\""), "{written}");
        assert!(!written.contains("system.video.windowed"), "{written}");
    }

    /// Запоминание размера при выходе: окно запоминает размер, развёрнутое — только признак, полный экран и выключенная настройка — ничего.
    #[test]
    fn exit_remembers_the_window_size_only_in_windowed_mode_with_the_setting_on() {
        use skin_ui::window::WindowState;
        let state = |size, maximized| {
            Some(WindowState {
                logical_size: size,
                maximized,
            })
        };
        let opened = state((2048, 1152), false);
        let mut config = SystemConfig::default();
        // Окно «по экрану» никто не трогал: размер не пишется, остаётся «по экрану».
        remember_window_state(&mut config, opened, opened);
        assert_eq!(config.window().size, None);
        remember_window_state(&mut config, state((1920, 1000), false), opened);
        assert_eq!(config.window().size, Some((1920, 1000)));
        remember_window_state(&mut config, state((2560, 1415), true), opened);
        assert!(config.window().maximized);
        assert_eq!(
            config.window().size,
            Some((1920, 1000)),
            "развёрнутое окно размер не меняет"
        );
        let mut off = SystemConfig::parse("port.window.remember_size \"0\"\r\n");
        remember_window_state(&mut off, state((1000, 700), false), opened);
        assert_eq!(off.window().size, None);
        let mut fullscreen = SystemConfig::parse("port.window.mode \"1\"\r\n");
        remember_window_state(&mut fullscreen, state((1000, 700), false), opened);
        assert_eq!(fullscreen.window().size, None);
        remember_window_state(&mut config, None, opened);
    }

    /// Умолчание — «по экрану» (размер берёт окно у монитора); запасной размер на случай, когда монитор не найден, — ЦЕЛОЕ кратное холсту, иначе меню открывается с чёрными полосами: `letterbox` округляет масштаб до целого, и при 1280×720 лист 800×600 вышел бы в ×1 с полосами по 240 px.
    #[test]
    fn the_default_is_by_screen_with_a_whole_scale_fallback() {
        let policy = window_policy(&LaunchOptions::default(), &SystemConfig::default());
        assert!(policy.fit_screen);
        let written = String::from_utf8(SystemConfig::default().serialize()).unwrap();
        assert!(written.contains("port.window.width \"0\""), "{written}");
        let (cw, ch) = policy.logical_canvas;
        assert_eq!(policy.initial_size.0 % cw, 0);
        assert_eq!(policy.initial_size.1 % ch, 0);
        assert_eq!(policy.initial_size.0 / cw, policy.initial_size.1 / ch);
        assert_eq!(
            skin_ui::window::letterbox(policy.initial_size, policy.logical_canvas),
            skin_ui::window::Viewport::with_logical(0, 0, 1600, 1200, (800, 600)),
            "the whole window is the viewport at ×2"
        );
    }
}
