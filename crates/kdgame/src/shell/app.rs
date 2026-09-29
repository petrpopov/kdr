//! Boot orchestration: guard → config → boot plan → intro films → main menu.
use crate::core::boot::{BootPlan, GameRoute, Route};
use crate::core::cli::LaunchOptions;
use crate::core::config::SystemConfig;
use crate::level::scene::{DebugOptions, GameScene};
use crate::shell::instance::InstanceGuard;
use crate::shell::loading_screen::LoadingScene;
use crate::shell::scenes::{FilmClip, FilmScene, MenuScene};
use crate::shell::Assets;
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
    // The VFS mounts its pack set from `Data/`; an install without it has no game data at all
    // (`Data_unpacked` is a remaster dev extract, not a source the engine reads).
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

fn base_dir() -> PathBuf {
    resolve_base_dir(
        std::env::var_os("KDR_GAME_DIR"),
        std::env::current_dir().unwrap_or_default(),
        std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf)),
        known_macos_game_dir(),
    )
}

/// The window the port opens with, in physical pixels.
///
/// ⭐ **`1600×1200` is `2 ×` the 800×600 Canvas on purpose.** The menu is presented through
/// [`skin_ui::window::letterbox`], which snaps the Canvas scale to a whole number so that shipped
/// pixel art is never resampled unevenly; the previous `1280×720` default now yields `k = 1`, i.e. a
/// 800×600 sheet in a wide black frame. `1600×1200` fills the window exactly at `k = 2`.
///
/// ⚠️ **The size is NOT read from `system.cfg`.** `system.video.width`/`height` do exist in the
/// registry defaults (`1024`/`768`, `sub_4908A0`), but nothing in either the original or this port
/// consumes them: `sub_46BCE0` pins the render target at 800×600, which is why
/// [`crate::core::config::VideoConfig`] has no `width`/`height` field. The only config key on this
/// path is `system.video.windowed`, read one line below. Changing this constant is therefore the
/// whole of "change the default window size".
const INITIAL_WINDOW_SIZE: (u32, u32) = (1600, 1200);

fn window_policy(options: &LaunchOptions, config: &SystemConfig) -> WindowPolicy {
    let fullscreen = options.fullscreen.unwrap_or(!config.video().windowed);
    WindowPolicy {
        initial_size: INITIAL_WINDOW_SIZE,
        logical_canvas: (800, 600),
        resizable: true,
        transparent: false,
        fullscreen,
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
        // ⭐ `-level` тоже идёт через [`LoadingScene`], а не грузит здесь. `route_scene` зовётся ДО
        // `run_scenes`: окна ещё нет, поверхности нет, и любой Present отсюда некуда положить.
        // Сцена-держатель сдвигает старт загрузки на первый тик уже открытого окна.
        Route::IntoGame(GameRoute::DirectLevel(level)) => LoadingScene::node(
            assets,
            level,
            DebugOptions::from_launch_options(options),
            system_config.clone(),
        ),
        // ⭐ KDR-147 P9 волна 3: `-load` грузит слот на старте (DeferredLoad путь) — тот же
        // занавес, тот же тракт лоада, что у списка слотов меню. Отказ (нет слота с таким
        // именем, пустой файл, чужая версия) — диагностический экран, не падение.
        Route::IntoGame(GameRoute::DeferredLoad(save)) => deferred_load_node(
            assets,
            save,
            &DebugOptions::from_launch_options(options),
            system_config,
        ),
    }
}

/// ⭐ KDR-147 P9 волна 3: узел старта из сейва — `-load <имя слота>`. Имя — слот
/// оригинала (`save0`…`save7`/`os_quicksave`) или порт-имя быстрого (`quicksave`), файл —
/// `<корень>/saves/<слот>.kdr`. Незнакомое имя — внятная диагностика с именем и списком
/// слотов ([`crate::logic::saves::unknown_slot_message`]); нечитаемый файл — отказ с его
/// текстом. Оба отказа — диагностический экран, не падение.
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

/// [`deferred_load_node`] с явным каталогом сейвов — шов тестов, чтобы не писать в
/// настоящий профиль игры.
#[must_use]
pub fn deferred_load_node_from(
    assets: Rc<Assets>,
    save: &str,
    saves_dir: &std::path::Path,
    options: &DebugOptions,
    system_config: &SystemConfig,
) -> SceneNode {
    match crate::logic::saves::slot_by_name(save)
        .map(|slot| crate::logic::saves::slot_path(saves_dir, slot))
        .map(|path| crate::logic::saves::load_from_file(&path))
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
            // Хвосты KDR-147: раньше здесь была диагностика роута («deferred to M8») —
            // текст не про слоты; теперь отказ называет введённое имя и перечисляет слоты.
            crate::logic::saves::unknown_slot_message(save),
            system_config.clone(),
        ),
    }
}

/// Brings up `muffle` and loads the shipped `.seng` sound scripts — the port's
/// `Muffle::ISound::initInstance`, which `kdgame.exe` calls once at startup (one of the four
/// symbols it imports from `muffle.dll` at all, `imports.tsv`).
///
/// Every failure is reported and swallowed. A machine with no output device, a CI runner and a
/// headless capture all have to keep running: with the singleton uninitialised,
/// [`crate::logic::sound::SoundBridge`] silently plays nothing, which is exactly the state the
/// port was in before this call existed.
///
/// ⭐ Аудит §A8 (2026-09-28): громкости из реестра применяются ЗДЕСЬ, при старте процесса —
/// ≙ хвост `sub_402650`, который Shell-ctor `sub_4AE070` зовёт ДО меню. Прежде порт применял
/// их только при входе на уровень (`apply_registry_volumes` из `start_level_music`) — меню до
/// того звучало с громкостью 1.0 вместо 0.5. Уровень и экран настроек переприменяют то же
/// самое своими путями; повтор — безвредная перезапись тех же слотов.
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

/// Собственно подъём аудио — отдельно от [`start_audio`] ровно затем, чтобы тест мог поднять
/// тот же путь на `CaptureBackend` (без устройства вывода) и увидеть применение громкостей.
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
    // ⭐ Аудит §A8: ДО меню — сразу за загрузкой скриптов, тем же хвостом, что `sub_402650`.
    crate::logic::sound::apply_registry_volumes(config);
    eprintln!(
        "kdr: audio up, {} sound script(s), {blocks} block(s)",
        scripts.len()
    );
}

/// Плейлист стартовых заставок в том виде, в каком его получает проигрыватель оригинала: имена
/// ФАЙЛОВ, а не логические имена плана.
///
/// ⛔ Склейка `.bik` — единственное место, где эти два словаря встречаются, и она хрупкая: план
/// несёт логические имена (`Assets::film` клеит к ним `.h264`), а таблица `0x70BD08` хранит
/// шипнутые имена `.bik`, и сравнение в `sub_40C880` побайтовое. Разойдись они на один символ —
/// ни один бит не взвёлся бы, и никто бы этого не заметил. Отдельная функция ровно затем, чтобы
/// тест ниже мерил именно её.
fn boot_playlist(plan: &BootPlan) -> Vec<String> {
    plan.films
        .iter()
        .map(|film| format!("{film}.bik"))
        .collect()
}

/// ⭐ п.16 аудита (docs/archive/audit/2026-09-28-port-vs-original-audit.md §A3): бут-ролики
/// играют ДО маршрута — ЛЮБОГО, не только `-level`. У оригинала `sub_46BCE0` крутится
/// синхронно в конструкторе Shell, а сцена маршрута строится лениво из главного цикла ПОСЛЕ
/// роликов: MenuMgr/`External` (и с ними единственный стартующий тему `sub_47A8D0`) — для
/// MainMenu, `GameScreen`/`LoadingScreen` — для игры [корпус, цепочка callers]. Энергичный
/// `route_scene` здесь заводил `MenuScene::open("MainMenu")` и его тему ещё ДО плёнок.
///
/// Все маршруты идут через [`FilmScene::from_clips_deferred`]: сцена (и её музыка, и её
/// загрузка — для `-level`/`-load` держатель [`LoadingScene`] сдвигает старт на первый тик
/// уже открытого окна, см. `route_scene`) рождается только когда очередь плёнок иссякла.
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
    // ⚠️ Отладочный шов ПОРТА (`-rngseed N`): выставляем переменную окружения, которую читает
    // `Lehmer::at_wall_clock`, ДО первой загрузки уровня. Флаг выигрывает у уже выставленной
    // переменной. У движка повторить запуск нечем — он сеет генератор часами.
    // ⭐ И симметрично: без флага игра просит ЧАСЫ. Умолчание библиотеки — закреплённое зерно
    // (`rng::DEFAULT_PINNED_SEED`), чтобы проверки и примеры не зависели от секунды запуска; часы
    // читает только эта строка. Убрать её — и раскладка станет вечно одинаковой, как было до
    // 2026-08-21.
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

    let assets = Rc::new(Assets::new(base_dir()));
    // ⭐ Волна 4: дисковая половина `saves\levels.dat` включается один раз на запуск, тем же
    // каталогом `saves`, что и слоты сейвов. Тесты её НЕ включают — живые карты они грузят
    // прямо из корпуса игры и файлы рядом с ним трогать не имеют права.
    crate::logic::levels_dat::enable(assets.base.join("saves"));
    // ⭐ A5 ≙ the script load of the `Shell` constructor (`sub_5C8420`, reached from `sub_4AE070`):
    // `Scripts/acts/` is read ONCE per run, here, and never again -- not per level and not on "new
    // game".
    //
    // ⛔ **The position of this line is the task.** A `PoL::Condition` notifies its trigger only on
    // a CHANGE, and the graph's build pass settles every node quietly, so a condition that is
    // already true when the graph is built has no edge left to give and its trigger fires NEVER.
    // `strigger start_game = context(h_house,0) & hero(player) : …` is exactly that shape: move this
    // below `route_scene` and the campaign's opening scene dies silently, with every test still
    // green. See `crate::logic::pol::runtime`'s own doc.
    crate::logic::pol::runtime::init(&assets);
    // ⭐ `system.cfg` is read ONCE and lands in the process-wide registry (≙ `dword_70D90C`); the
    // local `config` below is only a convenience snapshot for the boot decisions taken right here.
    // Everything that MUTATES a setting -- the options screen -- goes through the registry, and so
    // does the shutdown write, or `ok`'s file would be overwritten by a stale clone on the way out.
    //
    // ⭐ Аудит §A8: читается ДО `start_audio` — подъём аудио применяет громкости реестра тем же
    // хвостом, что Shell-ctor оригинала (`sub_402650` ← `sub_4AE070`), ДО меню.
    let config = SystemConfig::load();
    crate::core::config::init_registry(config.clone());
    start_audio(&assets, &config);
    // ⭐ ≙ `sub_4AE070`'s own gamma call: the `Shell` ctor reads `system.video.gamma` and hands it to
    // `sub_4ACDA0` **with no scaling** (unlike the two options-screen call sites, which multiply the
    // slider's `0..1` by `3.0` first), i.e. the stored value is already in engine units. From here
    // on the engine cell — not the registry — is what the picture follows; see
    // `core::config::ENGINE_GAMMA` for why the two must not be the same value.
    crate::core::config::set_engine_gamma(config.video().gamma);
    let policy = window_policy(&options, &config);
    let plan = BootPlan::from(&options);
    // ⭐ ≙ верхний цикл `sub_46BCE0`: проигрыватель помечает КАЖДОЕ имя своего плейлиста
    // просмотренным ДО того, как откроет хоть один файл, и стартовые заставки идут туда же, что и
    // всё остальное (`sub_46B020` -> `sub_46BCE0`). Без этого маска `game.movies` не растёт никогда
    // и меню «Ролики» остаётся пустым навсегда -- ровно то, что владелец увидел живьём.
    //
    // ⛔ Именно `plan.films`, а не `FILM_SEQUENCE`: `-nointro`/`-nofilms` не зовут проигрыватель
    // вовсе, значит и помечать нечего.
    crate::logic::movies::mark_watched(boot_playlist(&plan));
    let initial = if plan.films.is_empty() {
        route_scene(assets.clone(), &plan.route, &options, &config)
    } else {
        // ⭐ §A10 аудита (п. R4): файл ролика НЕ открылся — ВИДИМАЯ ошибка, не молчаливый
        // пропуск. Оригинал бросает исключение `mainmenu_no_film` (`sub_46BCE0`:
        // `BinkOpen`/sub_4BD190 отказал → `sub_5230E0` → CasusImprovisus); порт ставит на
        // место клипа КАРТОЧКУ с той же локализованной строкой (`str_res.txt`), держит её до
        // Space/Esc и идёт по маршруту дальше — падения нет (решение владельца по аудиту).
        // Шрифт/строка грузятся лениво — только когда файл действительно отказал.
        let no_film_card = |name: &str| {
            eprintln!("kdr: бут-ролик {name} не открылся (Video/{name}.h264)");
            let strings = std::fs::read(assets.asset("scripts/logic/str_res.txt"))
                .ok()
                .and_then(|bytes| {
                    crate::logic::str_res::StringTable::parse("str_res.txt", &bytes).ok()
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
                    // ⭐ KDR-127: дорожка `Video/<stem>.ogg` — или немой клип, если её нет.
                    Some(assets.film_audio(name)),
                ),
                None => no_film_card(name),
            })
            .collect();
        boot_film_scene(clips, assets, &plan, &options, &config)
    };

    let text = TextRenderer::from_bytes(BUNDLED_FONT);
    // `Shell::~Shell` (`sub_4AE740`) rewrites `system.cfg` unconditionally on the way out. This
    // closure reproduces that and is `run_scenes`'s `on_shutdown`: it runs from
    // `ApplicationHandler::exiting` rather than after `run_scenes` returns, because on macOS a
    // `Cmd+Q` terminates the process through AppKit before control ever comes back here (measured
    // live -- `exiting()` fires, `run_scenes` does not return). Every session rewrites the file
    // this way, even one that never touched a settings screen -- see `SystemConfig::save`'s doc.
    //
    // ⭐ It saves the REGISTRY, not this function's own snapshot: the options screen writes settings
    // mid-session, and a snapshot taken at boot would silently undo every one of them here.
    let on_shutdown = move || {
        let registry = crate::core::config::registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Err(error) = registry.save() {
            eprintln!("kdr: could not write system.cfg on exit ({error})");
        }
    };
    match skin_ui::audio::CpalSoundPlayer::new() {
        Some(sound) => skin_ui::window::run_scenes(initial, text, sound, policy, on_shutdown),
        None => skin_ui::window::run_scenes(
            initial,
            text,
            skin_ui::audio::SilentPlayer,
            policy,
            on_shutdown,
        ),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ⭐ Аудит §A8 (2026-09-28): подъём аудио применяет громкости реестра ПРИ СТАРТЕ
    /// ПРОЦЕССА — ≙ хвост `sub_402650` из Shell-ctor `sub_4AE070`, ДО меню. Тот же путь,
    /// что у живого `start_audio`, но на `CaptureBackend` (без устройства вывода):
    /// `musicvol 0` обязан доехать до группы 1 ещё до того, как построено хоть одно меню.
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

    /// ⭐ Три стартовые заставки обязаны попасть РОВНО в биты 0, 1 и 2 таблицы `0x70BD08`.
    ///
    /// Мерится точным значением маски на чистом снимке настроек, минуя процессный реестр: любая
    /// расстыковка словарей (`intro` против `intro.bik`, регистр, лишний пробел) даёт здесь `0`.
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

    /// Обратная сторона: `-nointro`/`-nofilms` не зовут проигрыватель, значит и маска не растёт.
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
        // `Data_unpacked` is NOT a source anymore: without `Data/` there are no packs to
        // mount and the VFS would come up empty, so such a directory must not be accepted.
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
    fn window_policy_uses_cli_override_or_system_video_windowed_flag() {
        let windowed = SystemConfig::parse("system.video.windowed \"1\"\r\n");
        let fullscreen = SystemConfig::parse("system.video.windowed \"0\"\r\n");
        let expected = |fullscreen| WindowPolicy {
            initial_size: (1600, 1200),
            logical_canvas: (800, 600),
            resizable: true,
            transparent: false,
            fullscreen,
        };

        assert_eq!(
            window_policy(&LaunchOptions::default(), &windowed),
            expected(false)
        );
        assert_eq!(
            window_policy(&LaunchOptions::default(), &fullscreen),
            expected(true)
        );
        let fs = LaunchOptions::from_args(["-fs".to_owned()]);
        let windowed_flag = LaunchOptions::from_args(["-windowed".to_owned()]);
        assert_eq!(window_policy(&fs, &windowed), expected(true));
        assert_eq!(window_policy(&windowed_flag, &fullscreen), expected(false));
    }

    /// The default window must be a WHOLE multiple of the Canvas, or the menu opens letterboxed
    /// into black bars for no reason: `letterbox` snaps the scale to an integer, so 1280×720 (the
    /// previous default) would present the 800×600 sheet at ×1 with 240 px bars on each side.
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
