//! Подъём игры: охрана → конфиг → план запуска → вступительные ролики → главное меню.
use crate::core::boot::{BootPlan, GameRoute, Route};
use crate::core::cli::LaunchOptions;
use crate::core::config::{SystemConfig, WindowMode};
use crate::data::Assets;
use crate::level::scene::{DebugOptions, GameScene};
use crate::shell::instance::InstanceGuard;
use crate::shell::loading_screen::LoadingScene;
use crate::shell::scenes::{FilmClip, FilmScene, MenuScene};
use skin_ui::scene::SceneNode;
use skin_ui::text::{TextRenderer, BUNDLED_FONT};
use skin_ui::window::WindowPolicy;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use video::Openh264Source;

fn resolve_base_dir(
    configured: Option<OsString>,
    current: PathBuf,
    executable_parent: Option<PathBuf>,
    mounted_game: PathBuf,
) -> PathBuf {
    if let Some(configured) = configured {
        return configured.into();
    }

    if is_game_root(&current) {
        return current;
    }
    if let Some(executable_parent) = executable_parent.filter(|path| is_game_root(path)) {
        return executable_parent;
    }
    if is_game_root(&mounted_game) {
        return mounted_game;
    }

    current
}

fn is_game_root(path: &Path) -> bool {
    // VFS монтирует паки из `Data/`; без неё игровых данных нет вовсе (`Data_unpacked` — dev-выгрузка ремастера, движок её не читает).
    path.join("kdgame.exe").is_file() && path.join("Data").is_dir()
}

fn known_macos_game_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster")
    }
    #[cfg(not(target_os = "macos"))]
    {
        PathBuf::new()
    }
}

pub(crate) fn base_dir() -> PathBuf {
    resolve_base_dir(
        std::env::var_os("KDR_GAME_DIR"),
        std::env::current_dir().unwrap_or_default(),
        std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf)),
        known_macos_game_dir(),
    )
}

/// Размер окна порта берётся из `system.cfg` порта ([`SystemConfig::window`], ключи `port.window.*`, {ОТСТ решение владельца}): оригинал размера окна не знал (`sub_46BCE0` закрепляет цель рендера 800×600, `system.video.width`/`height` не читал никто). Умолчание `1600×1200` — ровно `2 ×` холст 800×600: меню выводится через [`skin_ui::window::letterbox`], который округляет масштаб до целого, и при `1280×720` вышло бы `k = 1` с чёрными полями.
/// Иконка окна и Dock: «синий кристалл» из ресурсов оригинального `kdgame.exe` (`assets/icons/README.md`), 64×64.
const WINDOW_ICON_PNG: &[u8] = include_bytes!("../../../../assets/icons/kdr-64.png");

fn window_policy(options: &LaunchOptions, config: &SystemConfig) -> WindowPolicy {
    let window = config.window();
    // Флаги `-fs`/`-windowed` перекрывают настройку: `-fs` в режиме «окно» даёт окно без рамки на весь рабочий стол.
    let fullscreen = options
        .fullscreen
        .unwrap_or(window.mode != WindowMode::Windowed);
    WindowPolicy {
        initial_size: (window.width, window.height),
        logical_canvas: (800, 600),
        resizable: true,
        transparent: false,
        fullscreen,
        exclusive: fullscreen && window.mode == WindowMode::Exclusive,
        maximized: window.maximized,
        icon_png: Some(WINDOW_ICON_PNG),
    }
}

/// Размер и «развёрнуто» оконного окна при выходе ложатся в реестр, если игрок их менял рукой и настройка «запоминать размер» включена ({ОТСТ решение владельца}). Развёрнутое окно сохраняет только признак (его размер — весь рабочий стол); полноэкранное не трогает ничего.
fn remember_window_state(config: &mut SystemConfig, state: Option<skin_ui::window::WindowState>) {
    let window = config.window();
    let Some(state) = state else { return };
    if !window.remember_size || window.mode != WindowMode::Windowed {
        return;
    }
    config.set_int(
        crate::core::config::WINDOW_MAXIMIZED_KEY,
        i64::from(state.maximized),
    );
    if !state.maximized {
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
    let backend = match muffle::CpalBackend::default_output() {
        Ok(backend) => backend,
        Err(error) => {
            eprintln!("kdr: no audio output ({error}); the game runs silent");
            return;
        }
    };
    bring_audio_up(Box::new(backend), assets, config);
}

/// Собственно подъём аудио — отдельно от [`start_audio`], чтобы тест мог поднять тот же путь на `CaptureBackend` (без устройства вывода) и увидеть применение громкостей.
fn bring_audio_up(backend: Box<dyn muffle::Backend>, assets: &Assets, config: &SystemConfig) {
    if let Err(error) = muffle::Sound::init(backend, assets.file_source()) {
        eprintln!("kdr: audio engine refused to start ({error}); the game runs silent");
        return;
    }
    let mut blocks = 0usize;
    let scripts = assets.sound_scripts();
    for (logical, text) in &scripts {
        match muffle::Sound::with(|sound| sound.load_script(text)) {
            Some(Ok(count)) => blocks += count,
            Some(Err(error)) => eprintln!("kdr: sound script {logical}: {error:?}"),
            None => return,
        }
    }
    // ДО меню, сразу за загрузкой скриптов, тем же хвостом, что `sub_402650`.
    crate::logic::sound::apply_registry_volumes(config);
    eprintln!(
        "kdr: audio up, {} sound script(s), {blocks} block(s)",
        scripts.len()
    );
}

/// Плейлист стартовых заставок в том виде, в каком его получает проигрыватель оригинала: имена ФАЙЛОВ, а не логические имена плана.
///
/// Здесь встречаются два словаря, и склейка хрупкая: план несёт логические имена (`Assets::film` клеит к ним `.h264`), а таблица `0x70BD08` хранит поставочные имена `.bik`, и сравнение в `sub_40C880` побайтовое. Разойдись они на символ — бит не взведётся, и никто не заметит. Отдельная функция, чтобы тест мерил именно её.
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
    let options = LaunchOptions::from_env();
    // Отладочный шов порта (`-rngseed N`): задаёт переменную окружения, которую читает `Lehmer::at_wall_clock`, ДО первой загрузки уровня; флаг сильнее уже выставленной переменной. У движка повторить запуск нечем — он сеет генератор часами. Без флага игра просит ЧАСЫ: умолчание библиотеки — закреплённое зерно (`rng::DEFAULT_PINNED_SEED`), чтобы проверки не зависели от секунды запуска, и часы читает только эта строка. Убери её — раскладка станет вечно одинаковой.
    match options.rng_seed {
        Some(seed) => {
            crate::logic::rng::pin_seed(Some(seed));
            eprintln!("kdr: -rngseed {seed} -- расстановка повторится при следующем таком запуске");
        }
        None => crate::logic::rng::pin_seed(None),
    }
    let _instance = match InstanceGuard::acquire() {
        Some(guard) => guard,
        None => {
            eprintln!("kdr: another instance is already running");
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
                "kdr: -debugport {port} -- отладочный порт слушает 127.0.0.1:{port} \
                 (python3 tools/kdr_debug.py --port {port})"
            ),
            Err(error) => eprintln!("kdr: -debugport {port}: порт не поднят: {error}"),
        }
    }

    // `system.cfg` порта лежит в каталоге игры (`core::config`, решение порта {ОТСТ}): корень известен ДО первого чтения настроек, а `Assets::new` читает `game.mod`.
    let base = base_dir();
    crate::core::config::set_game_root(&base);
    // Настоящий запуск — единственный, кому можно писать `system.cfg` на диск (тесты и стенд — нет).
    crate::core::config::enable_writes();
    let assets = Rc::new(Assets::new(base));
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
    start_audio(&assets, &config);
    // ≙ собственный вызов гаммы `sub_4AE070`: Shell-ctor читает `system.video.gamma` и отдаёт в `sub_4ACDA0` БЕЗ масштабирования (в отличие от двух мест экрана настроек, умножающих ползунок `0..1` на `3.0`), то есть сохранённое значение уже в единицах движка. Дальше картинку ведёт ячейка движка, а не реестр; почему это не одно значение — `core::config::ENGINE_GAMMA`.
    crate::core::config::install_gamma_sink(skin_ui::window::set_present_gamma);
    crate::core::config::set_engine_gamma(config.video().gamma);
    // Раз в кадр: внешние правки `system.cfg` и применение гаммы/громкостей, сменившихся в реестре (меню и уровень).
    skin_ui::window::install_frame_hook(crate::shell::live_settings::on_frame);
    let policy = window_policy(&options, &config);
    let plan = BootPlan::from(&options);
    // ≙ верхний цикл `sub_46BCE0`: проигрыватель помечает КАЖДОЕ имя плейлиста просмотренным ДО открытия хоть одного файла, и стартовые заставки идут туда же (`sub_46B020` -> `sub_46BCE0`). Без этого маска `game.movies` не растёт и меню «Ролики» остаётся пустым.
    //
    // Именно `plan.films`, а не `FILM_SEQUENCE`: `-nointro`/`-nofilms` проигрыватель не зовут, помечать нечего.
    crate::logic::movies::mark_watched(boot_playlist(&plan));
    let initial = if plan.films.is_empty() {
        route_scene(assets.clone(), &plan.route, &options, &config)
    } else {
        // Файл ролика не открылся — ВИДИМАЯ ошибка, не молчаливый пропуск. Оригинал бросает исключение `mainmenu_no_film` (`sub_46BCE0`: отказ `BinkOpen`/`sub_4BD190` → `sub_5230E0` → CasusImprovisus); порт ставит на место клипа КАРТОЧКУ с той же строкой (`str_res.txt`), держит до Space/Esc и идёт по маршруту дальше (решение владельца). Шрифт и строка грузятся лениво — только при отказе.
        let no_film_card = |name: &str| {
            eprintln!("kdr: бут-ролик {name} не открылся (Video/{name}.h264)");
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
            .map(|name| match Openh264Source::open(&assets.film(name)) {
                Some(source) => FilmClip::playing(
                    Box::new(source),
                    // Дорожка `Video/<stem>.ogg` — или немой клип, если её нет.
                    Some(assets.film_audio(name)),
                ),
                None => no_film_card(name),
            })
            .collect();
        boot_film_scene(clips, assets, &plan, &options, &config)
    };

    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    // `Shell::~Shell` (`sub_4AE740`) безусловно переписывает `system.cfg` при выходе; замыкание это повторяет и служит `on_shutdown` у `run_scenes`. Оно зовётся из `ApplicationHandler::exiting`, а не после возврата `run_scenes`: на macOS `Cmd+Q` завершает процесс через AppKit, не возвращая управление (замерено: `exiting()` срабатывает, `run_scenes` не возвращается). Файл переписывается каждым сеансом, даже без экрана настроек (см. `SystemConfig::save`).
    //
    // Сохраняется РЕЕСТР, а не локальный снимок: экран настроек пишет посреди сеанса, и снимок при загрузке молча отменил бы все правки.
    let on_shutdown = move || {
        let mut registry = crate::core::config::registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        remember_window_state(&mut registry, skin_ui::window::last_window_state());
        // Со слиянием: правки `system.cfg` извне за время сеанса не затираются, пишутся ключи, которые менял сам игрок.
        if let Err(error) = crate::core::config_sync::save_registry(&mut registry) {
            eprintln!("kdr: could not write system.cfg on exit ({error})");
        }
    };
    let result = match skin_ui::audio::CpalSoundPlayer::new() {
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
            eprintln!("kdr: window failed: {error}");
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
        let plan = BootPlan::from(&LaunchOptions::default());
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
        let plan = BootPlan::from(&LaunchOptions::from_args(["-nointro".to_owned()]));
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

    #[test]
    fn explicit_game_dir_wins_over_current_directory() {
        let root = test_dir("explicit");
        assert_eq!(
            resolve_base_dir(
                Some(root.clone().into_os_string()),
                test_dir("cwd"),
                Some(test_dir("executable")),
                test_dir("mounted"),
            ),
            root
        );
    }

    #[test]
    fn discovers_current_game_root_before_other_candidates() {
        let current = game_root("current");
        let executable = game_root("executable");
        let mounted = game_root("mounted");

        assert_eq!(
            resolve_base_dir(None, current.clone(), Some(executable), mounted),
            current
        );
    }

    #[test]
    fn discovers_executable_parent_when_current_directory_is_not_game_root() {
        let current = test_dir("cwd");
        let executable = game_root("executable");
        let mounted = game_root("mounted");

        assert_eq!(
            resolve_base_dir(None, current, Some(executable.clone()), mounted),
            executable
        );
    }

    #[test]
    fn discovers_mounted_game_root_after_current_and_executable() {
        let current = test_dir("cwd");
        let executable = test_dir("executable");
        let mounted = game_root("mounted");

        assert_eq!(
            resolve_base_dir(None, current, Some(executable), mounted.clone()),
            mounted
        );
    }

    #[test]
    fn falls_back_to_current_directory_when_no_candidate_is_game_root() {
        let current = test_dir("cwd");
        assert_eq!(
            resolve_base_dir(
                None,
                current.clone(),
                Some(test_dir("executable")),
                test_dir("mounted"),
            ),
            current
        );
    }

    #[test]
    fn a_root_without_the_pak_dir_is_not_a_game_root() {
        // `Data_unpacked` источником не считается: без `Data/` паков нет, VFS поднялся бы пустым, такой каталог принимать нельзя.
        let root = test_dir("unpacked");
        std::fs::write(root.join("kdgame.exe"), []).unwrap();
        std::fs::create_dir(root.join("Data_unpacked")).unwrap();

        assert!(!is_game_root(&root));
    }

    fn game_root(label: &str) -> PathBuf {
        let root = test_dir(label);
        std::fs::write(root.join("kdgame.exe"), []).unwrap();
        std::fs::create_dir(root.join("Data")).unwrap();
        root
    }

    fn test_dir(label: &str) -> PathBuf {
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
        let expected = |fullscreen| WindowPolicy {
            initial_size: (1600, 1200),
            logical_canvas: (800, 600),
            resizable: true,
            transparent: false,
            fullscreen,
            exclusive: false,
            maximized: false,
            icon_png: Some(WINDOW_ICON_PNG),
        };

        assert_eq!(
            window_policy(&LaunchOptions::default(), &windowed),
            expected(false)
        );
        assert_eq!(
            window_policy(&LaunchOptions::default(), &borderless),
            expected(true)
        );
        let fs = LaunchOptions::from_args(["-fs".to_owned()]);
        let windowed_flag = LaunchOptions::from_args(["-windowed".to_owned()]);
        assert_eq!(window_policy(&fs, &windowed), expected(true));
        assert_eq!(window_policy(&windowed_flag, &borderless), expected(false));
    }

    /// Размер, режим и «развёрнуто» идут из ключей `port.window.*`; эксклюзивный режим читает размер как физический режим монитора.
    #[test]
    fn the_window_policy_carries_the_configured_size_mode_and_maximized_flag() {
        let config = SystemConfig::parse(
            "port.window.width \"2560\"\r\nport.window.height \"1440\"\r\nport.window.maximized \"1\"\r\n",
        );
        let policy = window_policy(&LaunchOptions::default(), &config);
        assert_eq!(policy.initial_size, (2560, 1440));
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
        let mut config = SystemConfig::default();
        remember_window_state(&mut config, state((1920, 1000), false));
        assert_eq!(
            (config.window().width, config.window().height),
            (1920, 1000)
        );
        remember_window_state(&mut config, state((2560, 1415), true));
        assert!(config.window().maximized);
        assert_eq!(
            config.window().width,
            1920,
            "развёрнутое окно размер не меняет"
        );
        let mut off = SystemConfig::parse("port.window.remember_size \"0\"\r\n");
        remember_window_state(&mut off, state((1000, 700), false));
        assert_eq!(off.window().width, 1600);
        let mut fullscreen = SystemConfig::parse("port.window.mode \"1\"\r\n");
        remember_window_state(&mut fullscreen, state((1000, 700), false));
        assert_eq!(fullscreen.window().width, 1600);
        remember_window_state(&mut config, None);
    }

    /// Окно по умолчанию — ЦЕЛОЕ кратное холсту, иначе меню открывается с чёрными полосами: `letterbox` округляет масштаб до целого, и при 1280×720 лист 800×600 вышел бы в ×1 с полосами по 240 px.
    #[test]
    fn the_default_window_presents_the_menu_canvas_at_a_whole_scale_with_no_black_bars() {
        let policy = window_policy(&LaunchOptions::default(), &SystemConfig::default());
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
