//! Реестр настроек движка с точечными ключами и наложение `system.cfg`.
//!
//! # Источник умолчаний — реестр, НЕ файл
//!
//! `sub_4908A0` (`0x4908A0`) при загрузке регистрирует **56 ключей с умолчаниями** тремя типизированными
//! регистраторами — `sub_48FC80(key, int)`, `sub_48FFC0(key, float)`, `sub_48F920(key, str)` — а
//! `system.cfg` накладывается сверху. Читатели спрашивают по ключу (`sub_48F550`), и ключ, которого нет
//! в файле, даёт ЗАРЕГИСТРИРОВАННОЕ умолчание. Без `system.cfg` (так игра и поставляется) все ключи —
//! умолчания; «ключа нет» нельзя читать как «значение ноль»: для `game.hidden_movement.*` угаданный `0`
//! против настоящего `1` и не давал камере следовать ни за кем ([`crate::logic::hidden_movement`]).
//!
//! # Файл не в каталоге игры
//!
//! `sub_48F270` берёт `SHGetSpecialFolderLocation(CSIDL_APPDATA)` + `"KDRemaster"` + `"system.cfg"` —
//! `%APPDATA%\KDRemaster\system.cfg`, профиль пользователя. `Options.exe` строит тот же путь.
//! [`config_dir`] — кроссплатформенный перевод этого CSIDL; трогать файл должны только
//! [`SystemConfig::load`]/[`SystemConfig::save`]. `system.cfg` в каталоге установки — рукотворный.
//!
//! # Формат файла и три особенности
//!
//! `sub_48F120` пишет по паре `key "value"` в строке: `%s "%d"\n` / `%s "%f"\n` (шесть знаков) /
//! `%s "%s"\n`, открыв `"wt"` (`\n` → `\r\n`), ВСЕ зарегистрированные ключи одним потоком в
//! лексикографическом порядке (обход `std::map<string,...>`) — [`SystemConfig::serialize`].
//!
//! Читают два самодельных токенайзера, `sub_48EFE0` (ключ) и `sub_48F080` (значение), в цикле
//! `sub_48F810`; [`SystemConfig::parse`] повторяет все три особенности буквально, не «обезвреживая»:
//!
//! - токен ключа, дошедший до конца буфера без завершающего пробельного байта, не восстанавливается —
//!   разбор кончается (`sub_48EFE0`, `0x48F03D`);
//! - поиск ОТКРЫВАЮЩЕЙ `"` не смотрит на последний байт буфера (`sub_48F080`, `0x48F0A3: cmp ecx, len-1`);
//! - скан значения разрушителен и не останавливается на конце строки: при неудаче курсор остаётся у
//!   конца буфера, строка теряется БЕЗ отката (`sub_48F810` @ `0x48F889..0x48F8DD`), при успехе
//!   берётся ПЕРВАЯ пара `"..."` впереди, даже чужая. Файл без кавычек не даёт ничего; строка без
//!   кавычек крадёт значение следующей.
//!
//! Правленый вручную `system.cfg`, задевший эти особенности, должен вести себя как у оригинала.
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

/// Зарегистрированное умолчание (`sub_4908A0`) с типом, который дал регистратор оригинала: `sub_48FC80` (int),
/// `sub_48FFC0` (float), `sub_48F920` (string).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    Int(i64),
    Float(f32),
    Str(&'static str),
}

/// Список регистраций `sub_4908A0` В ЕГО ПОРЯДКЕ (чтобы сверять с дизассемблером построчно).
/// Значения сняты с потока инструкций (`tools/pe_disasm.py`, `0x4908A0..0x490BA9`), не с Hex-Rays:
/// целые — операнды `push`, float — `mov dword ptr [esp], <bits>` (`0x3fd9999a` = `1.7f`,
/// `0x3f4ccccd` = `0.8f`, `0x3fc00000` = `1.5f`, `0x3e19999a` = `0.15f`, `0x3dcccccd` = `0.1f`,
/// `0x40400000` = `3.0f`). Строковые ключи (`sub_4908A0`): пустая строка из `unk_6820FC` (`game.mod`) и `"Player"` (`game.player`).
///
/// # Ключи, которых никто не читает — НЕ «подключать»
///
/// Полный список xref строки каждого ключа из `strings.tsv` IDA (включая недекомпилированные
/// функции) дал семь ключей без читателя в `kdgame.exe`:
///
/// | key | state |
/// |---|---|
/// | `system.sound.type` | registered (`0`), never read, never written |
/// | `system.sound.update_freq` | registered (`1.0`), dead |
/// | `system.sound.themes` | registered (`1`), **READ**: загрузчик тем `sub_558480` зовёт
///   `sub_522910(7)`, слот 7 таблицы `off_7035F8` — строка `system.sound.themes` (`[ДАН]` дамп таблицы);
///   0 гасит музыку. Строковый xref не видел: ключ берётся ПО ИНДЕКСУ |
/// | `game.cursor_refreshtime` | registered (`0.15`), dead |
/// | `game.show_fos` | registered (`0`), dead |
/// | `game.show_banner` | registered (`0`), dead |
/// | `game.helper` | WRITTEN by `sub_47A1F0` (`1` on first hint shown), never read |
///
/// `game.movies` — не настройка: битовая маска просмотренных роликов (`sub_40C790` проверяет бит `i`,
/// `sub_40C880` делает read-modify-write `sub_48FC80("game.movies", (1 << i) | old)`), прогресс в
/// файле конфига; «применять» её как опцию неверно. `system.sound.*` не вешать на `muffle` порта:
/// оригинал их не читает (кроме `themes`); доказательство отсутствия — для `kdgame.exe`, не для `Options.exe` и DLL.
pub const DEFAULTS: &[(&str, Setting)] = &[
    ("system.video.driver", Setting::Int(0)),
    ("system.video.device", Setting::Int(0)),
    ("system.video.width", Setting::Int(1024)),
    ("system.video.height", Setting::Int(768)),
    ("system.video.bpp", Setting::Int(32)),
    ("system.video.freq", Setting::Int(0)),
    ("system.video.windowed", Setting::Int(0)),
    ("system.video.intel", Setting::Int(0)),
    ("system.video.reflection", Setting::Int(1)),
    ("system.input.sensitivity", Setting::Float(1.7)),
    ("system.sound.type", Setting::Int(0)),
    ("system.sound.update_freq", Setting::Float(1.0)),
    ("system.sound.themes", Setting::Int(1)),
    ("game.sound.voicesvol", Setting::Int(50)),
    ("game.sound.ambientvol", Setting::Int(50)),
    ("game.sound.effectsvol", Setting::Int(50)),
    ("game.sound.musicvol", Setting::Int(50)),
    ("system.video.gamma", Setting::Float(0.8)),
    ("system.video.triple", Setting::Int(0)),
    ("system.video.effectsquality", Setting::Float(1.0)),
    ("system.video.tl_optimization", Setting::Int(1)),
    ("system.video.lightmaps", Setting::Int(1)),
    ("game.anispeed", Setting::Float(1.5)),
    ("game.animaquality", Setting::Float(1.0)),
    ("game.cursor_refreshtime", Setting::Float(0.15)),
    ("game.marks_on_walls", Setting::Int(1)),
    ("game.dynamic_lights", Setting::Int(1)),
    ("game.environment", Setting::Int(1)),
    ("game.camera_speed", Setting::Float(1.5)),
    ("system.video.texquality", Setting::Int(0)),
    ("system.video.mipmap", Setting::Int(-1)),
    ("system.video.usecompressing", Setting::Int(1)),
    ("system.net.refreshtime", Setting::Float(3.0)),
    ("game.player", Setting::Str("Player")),
    ("system.video.shadowrate", Setting::Float(0.1)),
    ("system.video.shadowquality", Setting::Int(6)),
    ("game.mark_wave_front", Setting::Int(1)),
    ("game.mark_exit_zone", Setting::Int(1)),
    ("game.mark_path", Setting::Int(1)),
    ("game.mark_lands", Setting::Int(1)),
    ("game.show_fos", Setting::Int(0)),
    ("game.show_banner", Setting::Int(0)),
    ("game.movies", Setting::Int(0)),
    ("game.mod", Setting::Str("")),
    ("game.helper", Setting::Int(1)),
    ("game.type", Setting::Int(2)),
    ("game.hidden_movement.enemy_related.move", Setting::Int(1)),
    ("game.hidden_movement.enemy_related.shoot", Setting::Int(1)),
    ("game.hidden_movement.friend_related.move", Setting::Int(1)),
    ("game.hidden_movement.friend_related.shoot", Setting::Int(1)),
    ("game.hidden_movement.neutral_related.move", Setting::Int(1)),
    (
        "game.hidden_movement.neutral_related.shoot",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_vehicles.move",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_vehicles.shoot",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_humans_traders.move",
        Setting::Int(1),
    ),
    (
        "game.hidden_movement.civilian_humans_traders.shoot",
        Setting::Int(1),
    ),
];

/// Умолчание `key` или `None`, если `sub_4908A0` его не регистрировал.
#[must_use]
pub fn registered_default(key: &str) -> Option<Setting> {
    DEFAULTS
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value)
}

#[derive(Clone, Debug, Default)]
pub struct SystemConfig {
    kv: HashMap<String, String>,
}

/// Подмножество настроек, нужное загрузке (с умолчаниями).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VideoConfig {
    pub driver: i64,
    pub device: i64,
    pub bpp: i64,
    pub freq: i64,
    pub windowed: bool,
    pub triple: bool,
    /// `system.video.lightmaps`: грузить ли запечённый атлас лайтмапов (умолчание 1 по `sub_4908A0`; `sub_4B2E00` убирает
    /// стадию `map $lightmap` при 0).
    pub lightmaps: bool,
    /// `system.video.gamma`: показатель аппаратной гамма-кривой экрана, которую оригинал грузит
    /// `IDirectDrawGammaControl::SetGammaRamp` (`LIGHTING-AND-GAMMA.md` Q2, `sub_4ACDA0` @ `0x4acda0`,
    /// умолчание `sub_48FFC0("system.video.gamma", 1061997773 /* = 0.8f */)`). Уже зажато в
    /// `[GAMMA_MIN, GAMMA_MAX]`, как `sub_4ACDA0` зажимает `a3` перед записью в `dword_6F3640`.
    pub gamma: f32,
    /// `system.video.effectsquality`: общий множитель числа частиц: `MaxPartNum * effects_quality + base`
    /// (`0x409EC0`); умолчание `1.0` (`sub_4908A0`), слайдер зажимает `[0,1]` шагом `0.025`.
    ///
    /// ОТСТУПЛЕНИЕ: оригинал значение при старте не применяет (экран опций лишь возвращает его в ВИДЖЕТ,
    /// `sub_47FFE0` → `sub_4BD980`), поле держит `1.0` до первого движения слайдера; порт берёт значение из
    /// файла — надмножество: при `1.0` и без `system.cfg` поведение то же.
    pub effects_quality: f32,
    /// `system.video.shadowrate`: минимум секунд между перестроениями силуэта тени персонажа
    /// (`level/shadow_pass.rs`); умолчание `0.1`. `sub_43D260` умножает период на 1.0/10.0/1000.0 по флагу
    /// рендер-состояния владельца — не моделируется (`oracle/KNOWN_DIVERGENCES.md`).
    pub shadow_rate: f32,
}

/// Зажим `sub_4ACDA0` до использования: `dword_6F3640 = a3 < 0.5 ? 0.5 : (a3 > 6.0 ? 6.0 : a3)`.
pub const GAMMA_MIN: f32 = 0.5;
pub const GAMMA_MAX: f32 = 6.0;

/// Зажим слайдера опций на `system.video.effectsquality` (`sub_4BD980`); сам сеттер не зажимает.
pub const EFFECTS_QUALITY_MIN: f32 = 0.0;
pub const EFFECTS_QUALITY_MAX: f32 = 1.0;

impl Default for VideoConfig {
    fn default() -> Self {
        // Каждое поле — умолчание `sub_4908A0` (`DEFAULTS`), КРОМЕ `windowed`: оригинал регистрирует `0`
        // (полный экран), порт грузится в окне, чтобы запуск разработчика не захватил рабочий стол.
        // Разрешение из конфига не читается ни там, ни там (`sub_46BCE0` фиксирует 800×600).
        Self {
            driver: 0,
            device: 0,
            bpp: 32,
            freq: 0,
            windowed: true,
            triple: false,
            lightmaps: true,
            gamma: 0.8,
            effects_quality: 1.0,
            shadow_rate: 0.1,
        }
    }
}

/// Зажим слайдера на `system.video.shadowrate`: период `<= 0` сделал бы перестроение
/// ([`crate::level::shadow_pass::ShadowPass::update`]) каждым кадром; ручная правка не даст отрицательного ожидания.
pub const SHADOW_RATE_MIN: f32 = 0.0;

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n')
}

/// `sub_48EFE0` (`0x48EFE0`): токен ключа — пропустить пробелы, взять байты до следующего пробельного.
///
/// Особенность повторена: если токен упирается в конец буфера без завершающего пробела
/// (`0x48F03D: cmp eax,[edi+0x1C]; jne`), результат `None` — последний ключ файла без перевода строки
/// теряется ([`loses_the_last_key_when_the_file_has_no_trailing_newline`][test]).
///
/// [test]: tests::loses_the_last_key_when_the_file_has_no_trailing_newline
fn read_key(buf: &[u8], pos: &mut usize) -> Option<String> {
    let len = buf.len();
    while *pos < len && is_ws(buf[*pos]) {
        *pos += 1;
    }
    let start = *pos;
    while *pos < len && !is_ws(buf[*pos]) {
        *pos += 1;
    }
    if *pos >= len {
        return None;
    }
    Some(String::from_utf8_lossy(&buf[start..*pos]).into_owned())
}

/// `sub_48F080` (`0x48F080`): токен значения — открывающая `"`, байты как есть, закрывающая `"`.
///
/// Две особенности повторены:
/// - поиск ОТКРЫВАЮЩЕЙ кавычки не смотрит на последний байт: граница `len - 1`, не `len`
///   (`0x48F0A3: mov eax,[edi+0x1C]; dec eax; cmp ecx,eax; je`)
///   ([`never_finds_an_opening_quote_sitting_in_the_buffers_last_byte`][t1]);
/// - курсор движется разрушительно и при неудаче: `*pos` остаётся у границы, где скан сдался
///   ([`a_failed_value_read_still_advances_the_cursor`][t2], следствие для [`SystemConfig::parse`] —
///   [`an_entirely_unquoted_file_parses_to_nothing`][t3]).
///
/// [t1]: tests::never_finds_an_opening_quote_sitting_in_the_buffers_last_byte
/// [t2]: tests::a_failed_value_read_still_advances_the_cursor
/// [t3]: tests::an_entirely_unquoted_file_parses_to_nothing
fn read_value(buf: &[u8], pos: &mut usize) -> Option<String> {
    let len = buf.len();
    // Поиск открывающей кавычки не смотрит на buf[len - 1].
    let bound = len.saturating_sub(1);
    while *pos < bound && buf[*pos] != b'"' {
        *pos += 1;
    }
    if *pos >= bound {
        *pos = bound;
        return None;
    }
    *pos += 1; // skip the opening quote
    let start = *pos;
    while *pos < len && buf[*pos] != b'"' {
        *pos += 1;
    }
    if *pos >= len {
        return None;
    }
    let value = String::from_utf8_lossy(&buf[start..*pos]).into_owned();
    *pos += 1; // skip the closing quote
    Some(value)
}

/// Переопределение [`config_dir`] из окружения: для тестов и ручной проверки (в поставке не используется).
pub const CONFIG_DIR_OVERRIDE_VAR: &str = "KDR_CONFIG_DIR";

/// Каталог `system.cfg` (то, куда `sub_48F270` приводит путь), по платформам без новых зависимостей:
/// - Windows: `%APPDATA%\KDRemaster`;
/// - macOS: `~/Library/Application Support/KDRemaster`;
/// - прочие Unix: `$XDG_CONFIG_HOME/KDRemaster`, иначе `~/.config/KDRemaster`.
///
/// [`CONFIG_DIR_OVERRIDE_VAR`] (`KDR_CONFIG_DIR`) обходит всё это.
#[must_use]
pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(CONFIG_DIR_OVERRIDE_VAR) {
        return PathBuf::from(dir);
    }
    platform_config_dir()
}

#[cfg(target_os = "windows")]
fn platform_config_dir() -> PathBuf {
    let appdata = std::env::var_os("APPDATA").unwrap_or_else(|| OsString::from("."));
    PathBuf::from(appdata).join("KDRemaster")
}

#[cfg(target_os = "macos")]
fn platform_config_dir() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_else(|| OsString::from("."));
    PathBuf::from(home)
        .join("Library")
        .join("Application Support")
        .join("KDRemaster")
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn platform_config_dir() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(xdg).join("KDRemaster");
    }
    let home = std::env::var_os("HOME").unwrap_or_else(|| OsString::from("."));
    PathBuf::from(home).join(".config").join("KDRemaster")
}

/// [`config_dir`]`().join("system.cfg")` — путь, который читает [`SystemConfig::load`] и пишет [`SystemConfig::save`].
#[must_use]
pub fn file_path() -> PathBuf {
    config_dir().join("system.cfg")
}


/// ≙ `dword_70D90C`, ЕДИНЫЙ реестр настроек процесса: читает `sub_48F550`, пишут `sub_48FC80`/`sub_48FFC0`,
/// засевает `sub_4908A0` (56 умолчаний), целиком сбрасывает в файл `sub_48F120`.
static REGISTRY: OnceLock<Mutex<SystemConfig>> = OnceLock::new();

/// Реестр настроек процесса; файл `system.cfg` грузится при первом обращении.
///
/// Экземпляр должен быть ОДИН: иначе `shell::app::run` отдавал сценам клоны и при выходе записывал
/// свой устаревший клон, затирая только что записанное экраном опций. Мутировать настройки — только
/// через него; `SystemConfig`, переданный по ссылке подсистеме, остаётся значением (тестируется без глобала).
#[must_use]
pub fn registry() -> &'static Mutex<SystemConfig> {
    REGISTRY.get_or_init(|| Mutex::new(SystemConfig::load()))
}

/// Явно засевает [`registry`] ≙ `sub_4908A0` + наложение файла до любого чтения; вызывается один раз из
/// [`crate::shell::app::run`] и фиксирует реестр в тестах.
pub fn init_registry(config: SystemConfig) {
    match REGISTRY.get() {
        Some(lock) => *lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = config,
        None => {
            // Проигравшая гонка означала бы два одновременных запуска оболочки; в однопоточной оболочке не бывает.
            let _ = REGISTRY.set(Mutex::new(config));
        }
    }
}

/// Снимок [`registry`] для тех, кому нужно значение (загрузчик уровня держит один на карту); отравление игнорируется.
#[must_use]
pub fn registry_snapshot() -> SystemConfig {
    registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}


/// ≙ `dword_6F3640`: гамма, на которой СЕЙЧАС работает ДВИЖОК; это НЕ `system.video.gamma` реестра.
///
/// `sub_4ACDA0` (`0x4acda0`) зажимает аргумент в `[GAMMA_MIN, GAMMA_MAX]`, сохраняет здесь, строит
/// 256-значную кривую и грузит `IDirectDrawGammaControl::SetGammaRamp`. Три вызывающих:
///
/// * сеттер слайдера `sub_480740` — только движок, БЕЗ записи в реестр (`logic::options`): гамма на
///   экране меняется сразу, реестр держит старое;
/// * применитель `OptionsUpdater` `sub_409FC0` — `sub_48FFC0("system.video.gamma", v)` И
///   `sub_4ACDA0(v)`: `ok`/`cancel` двигают оба;
/// * загрузка (`sub_4AE070`) засевает из реестра без масштаба.
///
/// Порт, решавший гамму экрана по реестру, ничего не показал бы при перетаскивании и оставил бы новую
/// картинку после `cancel`; отсюда отдельная ячейка. Начало `1.0`: `.data` `0x6F3640` (байты
/// `00 00 80 3f`) — тождественная кривая. Хранится битами в атомике: читается раз в кадр, пишется
/// только экраном опций.
static ENGINE_GAMMA: AtomicU32 = AtomicU32::new(0x3f80_0000);

/// Гамма движка ([`ENGINE_GAMMA`]); уже зажата, годна как знаменатель показателя.
#[must_use]
pub fn engine_gamma() -> f32 {
    f32::from_bits(ENGINE_GAMMA.load(Ordering::Relaxed))
}

/// ≙ `sub_4ACDA0`: зажать и передать движку. Зажим оригинала (`0x4acdb5`/`0x4acdce` пишут `0x3f000000`/
/// `0x40c00000` — `0.5f`/`6.0f`) применяется ДО записи. Аппаратной кривой у порта нет: она
/// считается аналитически в `level/present_blit.wgsl`, который читает значение раз в кадр.
pub fn set_engine_gamma(value: f32) {
    // Ветки оригинала `a3 >= 0.5`, затем `a3 <= 6.0`: `NaN` попал бы в нижнюю и дал `0.5`, а `clamp`
    // пропускает `NaN`. Недостижимо (источник — слайдер или разобранный float).
    let clamped = value.clamp(GAMMA_MIN, GAMMA_MAX);
    ENGINE_GAMMA.store(clamped.to_bits(), Ordering::Relaxed);
    // Это и есть вызов `SetGammaRamp`: кривая оригинала живёт в ДИСПЛЕЕ и покрывает меню, диалог настроек и
    // ролики так же, как 3D-кадр. Порт рисует их разными презентерами, значение должно дойти до обоих:
    // уровень читает его через `GameScene::refresh_live_settings`, сцены-холсты — через blit `skin_ui`.
    skin_ui::window::set_present_gamma(clamped);
}

impl SystemConfig {
    /// Цикл разбора `sub_48F810` с [`read_key`]/[`read_value`] как у оригинала: неудача чтения ключа
    /// кончает ВЕСЬ разбор; неудача чтения значения теряет вставку строки без отката курсора, поэтому
    /// одна битая строка глотает остальное (три особенности — в `//!` модуля).
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let buf = text.as_bytes();
        let mut pos = 0usize;
        let mut kv = HashMap::new();
        while let Some(key) = read_key(buf, &mut pos) {
            if let Some(value) = read_value(buf, &mut pos) {
                kv.insert(key, value);
            }
            // Неудачное значение не перечитывается как ключ: `sub_48F810` возвращается к началу цикла, `pos`
            // уже съеден скан-ом `read_value`.
        }
        Self { kv }
    }

    /// Загружает из [`file_path`]; нет файла или не читается — пустой конфиг (все ключи — умолчания).
    #[must_use]
    pub fn load() -> Self {
        match std::fs::read_to_string(file_path()) {
            Ok(s) => Self::parse(&s),
            Err(_) => Self::default(),
        }
    }

    /// `sub_48F120` (`0x48F120`): писатель движка байт в байт. `fopen(path, "wt")`, затем ВСЕ
    /// зарегистрированные ключи (`DEFAULTS`, лексикографически — как обходит `std::map<string,...>`), по
    /// строке `key "value"\r\n` (`"wt"` превращает `\n` в `\r\n`; возвращается именно он). Значение — из
    /// `self`, если файл нёс ключ, иначе зарегистрированное умолчание ([`Self::int`]/[`Self::float`]/[`Self::text`]).
    #[must_use]
    pub fn serialize(&self) -> Vec<u8> {
        let mut keys: Vec<&str> = DEFAULTS.iter().map(|(key, _)| *key).collect();
        keys.sort_unstable();
        let mut out = Vec::new();
        for key in keys {
            let default = registered_default(key).expect("key came from DEFAULTS");
            let line = match default {
                Setting::Int(_) => format!("{key} \"{}\"", self.int(key)),
                Setting::Float(_) => format!("{key} \"{:.6}\"", self.float(key)),
                Setting::Str(_) => format!("{key} \"{}\"", self.text(key)),
            };
            out.extend_from_slice(line.as_bytes());
            out.extend_from_slice(b"\r\n");
        }
        out
    }

    /// Пишет байты [`Self::serialize`] в [`file_path`], создавая каталог. `Shell::~Shell` (`sub_4AE740`)
    /// пишет файл безусловно при выходе; порт повторяет: [`crate::shell::app::run`] зовёт это после цикла
    /// событий.
    pub fn save(&self) -> std::io::Result<()> {
        let dir = config_dir();
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("system.cfg"), self.serialize())
    }

    /// `sub_48FC80` (`0x48FC80`): int-регистратор/писатель. Через него идут все чекбоксы экрана опций и
    /// целые настройки (`push <value>; push <key ptr>; call 0x48fc80`) и им же `sub_4908A0` регистрирует
    /// int-умолчание. Оригинал хранит значение типизированным в узле `Options::XVar` `dword_70D90C`;
    /// порт — строкой ([`Self::parse`]), int пишется десятичным (как `%s "%d"\n`).
    ///
    /// Оригинал ещё поднимает глобальный байт «конфиг грязный» `byte_70D8F8`; у порта аналога нет:
    /// [`Self::save`] безусловен (`docs/audit/recon-options-screen-apply.md` §7: флаг ставится в первые
    /// миллисекунды 56 регистрациями `sub_4908A0` и не сбрасывается).
    pub fn set_int(&mut self, key: &str, value: i64) {
        self.kv.insert(key.to_owned(), value.to_string());
    }

    /// `sub_48FFC0` (`0x48FFC0`): float-регистратор/писатель, брат [`Self::set_int`] (`gamma`,
    /// `sensitivity`, `anispeed`, `camera_speed`, `effectsquality`).
    ///
    /// Хранится кратчайшая round-trip запись (`format!("{value}")`), НЕ `{:.6}` из `serialize`: шесть
    /// знаков — формат ФАЙЛА (`%s "%f"\n`, `sub_48F120`), а оригинал держит в узле настоящий `float`.
    /// Иначе `set_float` → [`Self::get_float`] терял бы точность, а откат экрана опций сравнивает float реестра побитно.
    pub fn set_float(&mut self, key: &str, value: f32) {
        self.kv.insert(key.to_owned(), format!("{value}"));
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.kv.get(key).map(String::as_str)
    }
    pub fn get_int(&self, key: &str) -> Option<i64> {
        self.get_str(key).and_then(|s| s.parse().ok())
    }
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get_int(key).map(|n| n != 0)
    }
    pub fn get_float(&self, key: &str) -> Option<f32> {
        self.get_str(key).and_then(|s| s.parse().ok())
    }

    /// `sub_48F550`, чтение int: значение файла, иначе зарегистрированное `sub_4908A0`; `0` для ключа,
    /// которого не видел ни один регистратор (у оригинала ответа тоже нет).
    #[must_use]
    pub fn int(&self, key: &str) -> i64 {
        self.get_int(key).unwrap_or(match registered_default(key) {
            Some(Setting::Int(n)) => n,
            Some(Setting::Float(f)) => f as i64,
            _ => 0,
        })
    }

    #[must_use]
    pub fn flag(&self, key: &str) -> bool {
        self.int(key) != 0
    }

    #[must_use]
    pub fn float(&self, key: &str) -> f32 {
        self.get_float(key)
            .unwrap_or(match registered_default(key) {
                Some(Setting::Float(f)) => f,
                Some(Setting::Int(n)) => n as f32,
                _ => 0.0,
            })
    }

    #[must_use]
    pub fn text(&self, key: &str) -> &str {
        match self.get_str(key) {
            Some(value) => value,
            None => match registered_default(key) {
                Some(Setting::Str(value)) => value,
                _ => "",
            },
        }
    }

    pub fn video(&self) -> VideoConfig {
        let d = VideoConfig::default();
        VideoConfig {
            driver: self.get_int("system.video.driver").unwrap_or(d.driver),
            device: self.get_int("system.video.device").unwrap_or(d.device),
            bpp: self.get_int("system.video.bpp").unwrap_or(d.bpp),
            freq: self.get_int("system.video.freq").unwrap_or(d.freq),
            windowed: self.get_bool("system.video.windowed").unwrap_or(d.windowed),
            triple: self.get_bool("system.video.triple").unwrap_or(d.triple),
            lightmaps: self
                .get_bool("system.video.lightmaps")
                .unwrap_or(d.lightmaps),
            gamma: self
                .get_float("system.video.gamma")
                .unwrap_or(d.gamma)
                .clamp(GAMMA_MIN, GAMMA_MAX),
            effects_quality: self
                .get_float("system.video.effectsquality")
                .unwrap_or(d.effects_quality)
                .clamp(EFFECTS_QUALITY_MIN, EFFECTS_QUALITY_MAX),
            shadow_rate: self
                .get_float("system.video.shadowrate")
                .unwrap_or(d.shadow_rate)
                .max(SHADOW_RATE_MIN),
        }
    }
}

/// Тестовая обвязка для [`config_dir`] на временном каталоге. Вне `mod tests` намеренно: кнопка `ok`
/// `shell::options_screen` кончается [`SystemConfig::save`] (`sub_4811A0` -> `sub_48F120`), и тест,
/// доказывающий запись, обязан переопределять ту же переменную окружения; [`CONFIG_DIR_OVERRIDE_VAR`]
/// глобальна на процесс, поэтому мьютекс ОДИН на все такие тесты.
#[cfg(test)]
pub(crate) mod testing {
    use std::path::PathBuf;

    /// `std::env::set_var`/`remove_var` глобальны на процесс, а `cargo test` гоняет тесты параллельно:
    /// без блокировки `remove_var` одного теста вклинивается между `set_var` другого и
    /// [`super::SystemConfig::load`], и тот читает НАСТОЯЩИЙ `system.cfg` пользователя, а не временный
    /// каталог (плавающая ошибка).
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// [`ENV_LOCK`] без учёта отравления: упавший посторонний тест не должен ронять остальные.
    pub(crate) fn lock_env() -> std::sync::MutexGuard<'static, ()> {
        ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn unique_scratch_dir(label: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "kdgame-config-test-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Временный каталог `system.cfg` на время одного теста. Любой тест, достигающий `ok` экрана опций,
    /// пишет реальный файл (`sub_4811A0` кончается `sub_48F120(1)`; [`super::SystemConfig::save`] —
    /// настоящий `std::fs::write` в [`super::config_dir`]); без охранника запись попала бы в профиль
    /// разработчика, а `ok` соседнего теста — во временный каталог читающего, потому что
    /// [`super::CONFIG_DIR_OVERRIDE_VAR`] глобальна. Охранник и перенаправляет писатель, и держит [`lock_env`].
    pub(crate) struct ScratchConfigDir {
        dir: PathBuf,
        _env: std::sync::MutexGuard<'static, ()>,
    }

    impl ScratchConfigDir {
        pub(crate) fn new(label: &str) -> Self {
            let env = lock_env();
            let dir = unique_scratch_dir(label);
            std::env::set_var(super::CONFIG_DIR_OVERRIDE_VAR, &dir);
            Self { dir, _env: env }
        }

        pub(crate) fn file(&self) -> PathBuf {
            self.dir.join("system.cfg")
        }
    }

    impl Drop for ScratchConfigDir {
        fn drop(&mut self) {
            std::env::remove_var(super::CONFIG_DIR_OVERRIDE_VAR);
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{lock_env, unique_scratch_dir};
    use super::*;
    const SAMPLE: &str = "\
system.video.driver \"0\"\r
system.video.device \"0\"\r
system.video.bpp \"32\"\r
system.video.freq \"60\"\r
system.video.windowed \"1\"\r
system.video.triple \"0\"\r
system.sound.volume \"100\"\r
";
    #[test]
    fn parses_dotted_keys() {
        let c = SystemConfig::parse(SAMPLE);
        assert_eq!(c.get_int("system.video.bpp"), Some(32));
        assert_eq!(c.get_int("system.video.freq"), Some(60));
        assert_eq!(c.get_bool("system.video.windowed"), Some(true));
        assert_eq!(c.get_bool("system.video.triple"), Some(false));
    }
    #[test]
    fn lightmaps_default_on_and_are_config_gated() {
        // `sub_4908A0` ставит `system.video.lightmaps` в 1.
        assert!(SystemConfig::parse(SAMPLE).video().lightmaps);
        assert!(
            !SystemConfig::parse("system.video.lightmaps \"0\"\r\n")
                .video()
                .lightmaps
        );
        assert!(
            SystemConfig::parse("system.video.lightmaps \"1\"\r\n")
                .video()
                .lightmaps
        );
    }

    /// Множитель числа частиц. Умолчание `1.0` — то, на чём оригинал работает на практике (экран опций не
    /// возвращает значение в поле): `small_flame` даёт `50*1 + 10 = 60` частиц.
    #[test]
    fn effects_quality_defaults_to_one_and_is_clamped_to_the_slider_range() {
        assert_eq!(SystemConfig::parse("").video().effects_quality, 1.0);
        assert_eq!(
            SystemConfig::parse("system.video.effectsquality \"0.5\"\r\n")
                .video()
                .effects_quality,
            0.5
        );
        assert_eq!(
            SystemConfig::parse("system.video.effectsquality \"9\"\r\n")
                .video()
                .effects_quality,
            EFFECTS_QUALITY_MAX
        );
        assert_eq!(
            SystemConfig::parse("system.video.effectsquality \"-3\"\r\n")
                .video()
                .effects_quality,
            EFFECTS_QUALITY_MIN
        );
    }

    #[test]
    fn typed_video_view() {
        let v = SystemConfig::parse(SAMPLE).video();
        assert_eq!(v.bpp, 32);
        assert_eq!(v.freq, 60);
        assert!(v.windowed);
        assert!(!v.triple);
    }
    #[test]
    fn missing_keys_use_defaults() {
        let v = SystemConfig::parse("").video();
        assert_eq!(v.bpp, 32); // default
        assert!(v.windowed); // default windowed
        assert_eq!(v.gamma, 0.8); // sub_48FFC0("system.video.gamma", 1061997773 /* 0.8f */)
    }
    #[test]
    fn gamma_default_and_clamp() {
        // `sub_4ACDA0` @ `0x4acda0`: `dword_6F3640 = a3 < 0.5 ? 0.5 : (a3 > 6.0 ? 6.0 : a3)`.
        assert_eq!(SystemConfig::parse(SAMPLE).video().gamma, 0.8);
        assert_eq!(
            SystemConfig::parse("system.video.gamma \"0.1\"\r\n")
                .video()
                .gamma,
            0.5
        );
        assert_eq!(
            SystemConfig::parse("system.video.gamma \"12.0\"\r\n")
                .video()
                .gamma,
            6.0
        );
        assert_eq!(
            SystemConfig::parse("system.video.gamma \"2.0\"\r\n")
                .video()
                .gamma,
            2.0
        );
    }
    /// Период перестроения тени. `0.1` — умолчание (без `system.cfg`); отрицательное значение
    /// зажимается в `0.0`, иначе проверка «пора ли» в `ShadowPass::update` теряет смысл.
    #[test]
    fn shadow_rate_defaults_to_a_tenth_of_a_second_and_floors_negative_overrides() {
        assert_eq!(SystemConfig::parse("").video().shadow_rate, 0.1);
        assert_eq!(
            SystemConfig::parse("system.video.shadowrate \"0.5\"\r\n")
                .video()
                .shadow_rate,
            0.5
        );
        assert_eq!(
            SystemConfig::parse("system.video.shadowrate \"-3\"\r\n")
                .video()
                .shadow_rate,
            SHADOW_RATE_MIN
        );
    }

    /// `sub_4908A0` регистрирует 56 ключей без повторов — счёт по потоку инструкций: 46 скалярных и
    /// десять `game.hidden_movement.*` (`0x490B2A..0x490BA0`).
    #[test]
    fn the_config_registry_holds_every_registered_key_exactly_once() {
        assert_eq!(DEFAULTS.len(), 56);
        let mut seen: Vec<&str> = DEFAULTS.iter().map(|(key, _)| *key).collect();
        seen.sort_unstable();
        let before = seen.len();
        seen.dedup();
        assert_eq!(before, seen.len(), "a key is registered twice");
    }

    /// ⛔ The regression this whole registry exists for. All ten hidden-movement checkboxes default
    /// to **ON**, so an install with no `system.cfg` -- which is how the game ships -- watches the
    /// AI move. The port used to hard-code `0` here on the reasoning "the shipped file carries no
    /// such key", and that is why the camera never followed anything.
    ///
    /// Proven by disassembler, not pseudocode: `0x490B2A`, `0x490B36`, `0x490B42`, `0x490B4E`,
    /// `0x490B5D`, `0x490B69`, `0x490B75`, `0x490B81`, `0x490B8D`, `0x490B99` are ten `push 1`
    /// instructions, each followed by `call 0x48fc80` with the matching key pointer.
    #[test]
    fn every_hidden_movement_checkbox_defaults_to_on() {
        let empty = SystemConfig::parse("");
        let keys: Vec<&str> = DEFAULTS
            .iter()
            .map(|(key, _)| *key)
            .filter(|key| key.starts_with("game.hidden_movement."))
            .collect();
        assert_eq!(keys.len(), 10, "ten checkboxes are registered");
        for key in keys {
            assert!(empty.flag(key), "{key} must default to 1, not 0");
        }
    }

    /// A file value wins over the registered default; a key the file omits falls through to it.
    #[test]
    fn the_file_is_an_overlay_on_the_registry_not_a_replacement() {
        let cfg = SystemConfig::parse("game.type \"0\"\r\n");
        assert_eq!(cfg.int("game.type"), 0, "the file's value wins");
        assert_eq!(
            cfg.float("game.anispeed"),
            1.5,
            "an omitted key keeps sub_4908A0's default"
        );
        assert_eq!(cfg.text("game.player"), "Player");
        assert_eq!(cfg.int("system.video.mipmap"), -1);
        assert_eq!(cfg.int("system.video.shadowquality"), 6);
    }

    /// The float defaults, read as `mov dword ptr [esp], <bits>` operands rather than from
    /// Hex-Rays. Pinned as values so a mistranscribed bit pattern cannot pass silently.
    #[test]
    fn the_float_defaults_are_the_literal_instruction_operands() {
        let cfg = SystemConfig::parse("");
        assert_eq!(cfg.float("system.input.sensitivity"), 1.7); // 0x3fd9999a
        assert_eq!(cfg.float("system.sound.update_freq"), 1.0); // 0x3f800000
        assert_eq!(cfg.float("system.video.gamma"), 0.8); // 0x3f4ccccd
        assert_eq!(cfg.float("game.anispeed"), 1.5); // 0x3fc00000
        assert_eq!(cfg.float("game.cursor_refreshtime"), 0.15); // 0x3e19999a
        assert_eq!(cfg.float("game.camera_speed"), 1.5); // 0x3fc00000
        assert_eq!(cfg.float("system.net.refreshtime"), 3.0); // 0x40400000
        assert_eq!(cfg.float("system.video.shadowrate"), 0.1); // 0x3dcccccd
    }

    /// `VideoConfig` is the typed view of the registry, so its fields must not drift away from it.
    /// `windowed` is exempt and documented as the port's single deliberate divergence.
    #[test]
    fn the_typed_video_view_agrees_with_the_registry() {
        let d = VideoConfig::default();
        assert_eq!(
            registered_default("system.video.bpp"),
            Some(Setting::Int(d.bpp))
        );
        assert_eq!(
            registered_default("system.video.freq"),
            Some(Setting::Int(d.freq))
        );
        assert_eq!(
            registered_default("system.video.gamma"),
            Some(Setting::Float(d.gamma))
        );
        assert_eq!(
            registered_default("system.video.shadowrate"),
            Some(Setting::Float(d.shadow_rate))
        );
        assert_eq!(
            registered_default("system.video.windowed"),
            Some(Setting::Int(0)),
            "the original boots full screen; this port's `true` is the documented divergence"
        );
    }

    /// Blank runs between entries are just whitespace to `sub_48EFE0`'s leading-whitespace skip --
    /// nothing special. ⛔ Unlike the C++ `Options` reconstruction, the real tokenizer has no
    /// comment syntax at all: a `;`/`#` prefixed line is not a comment, it is an unquoted key/value
    /// pair, and it trips the same destructive-scan quirk as any other unquoted line -- see
    /// [`an_entirely_unquoted_file_parses_to_nothing`] below.
    #[test]
    fn blank_lines_between_entries_are_just_skipped_whitespace() {
        let c = SystemConfig::parse("\r\n\r\nsystem.video.bpp \"16\"\r\n\r\n");
        assert_eq!(c.get_int("system.video.bpp"), Some(16));
    }

    // -- The three named quirks (module doc), each pinned in isolation -----------------------

    /// `sub_48EFE0` @ `0x48F03D`: a key token that runs into the end of the buffer without ever
    /// hitting a trailing whitespace byte is not recovered at all. ⚠️ This is a KEY-token quirk, not
    /// a value one: a well-formed `key "value"` entry with no trailing `\r\n` after its closing
    /// quote parses just fine (the value tokenizer's closing-quote scan has no such boundary) -- what
    /// is lost is a file whose very last line is truncated to a bare key, with nothing after it to
    /// terminate the token at all (a truncated write, or a hand-edit missing its value entirely).
    #[test]
    fn loses_the_last_key_when_the_file_has_no_trailing_newline() {
        let cfg = SystemConfig::parse("game.type \"0\"\r\ngame.player \"Neo\"");
        assert_eq!(
            cfg.int("game.type"),
            0,
            "a well-formed entry survives even with no trailing separator after it"
        );
        assert_eq!(
            cfg.text("game.player"),
            "Neo",
            "the KEY had a trailing space before its quote, so sub_48EFE0 terminated it fine, and \
             the value's closing quote is found even sitting in the buffer's very last byte -- only \
             the OPENING-quote scan has the len-1 boundary quirk"
        );

        // Now truncate the file so its last line is the bare key with nothing after it at all.
        let truncated = SystemConfig::parse("game.type \"0\"\r\ngame.player");
        assert_eq!(
            truncated.int("game.type"),
            0,
            "the earlier, complete entry must still have parsed"
        );
        assert_eq!(
            truncated.text("game.player"),
            "Player",
            "sub_48EFE0 never returns a token that ran off the end of the buffer without a \
             terminator, so this key is lost outright and falls through to its registered default"
        );
    }

    /// `sub_48F080` @ `0x48F0A3`: граница поиска открывающей кавычки `len - 1`, последний байт буфера не проверяется.
    #[test]
    fn never_finds_an_opening_quote_sitting_in_the_buffers_last_byte() {
        let mut pos = 0usize;
        // Единственная `"` в буфере — последний байт.
        let buf = b"xx\"";
        assert_eq!(
            read_value(buf, &mut pos),
            None,
            "the boundary check bails at len-1 without ever looking at buf[len-1]"
        );
        assert_eq!(pos, buf.len() - 1, "the cursor is left at the boundary");
    }

    /// Та же особенность на байт раньше: не последняя кавычка находится нормально.
    #[test]
    fn finds_an_opening_quote_one_byte_before_the_last() {
        let mut pos = 0usize;
        let buf = b"x\"a\"";
        assert_eq!(read_value(buf, &mut pos), Some("a".to_owned()));
    }

    /// Скан `sub_48F080` разрушителен: неудачное чтение всё равно двигает `*pos`.
    #[test]
    fn a_failed_value_read_still_advances_the_cursor() {
        let mut pos = 0usize;
        let buf = b"no quotes here at all";
        assert_eq!(read_value(buf, &mut pos), None);
        assert_eq!(
            pos,
            buf.len() - 1,
            "the scan consumed the whole buffer up to the len-1 boundary even though it failed"
        );
    }

    /// Следствие разрушительного курсора: файл вообще без кавычек разбирается в ничто (так рукотворный
    /// 47-байтовый файл `system.video.gamma 1.0` / `system.video.windowed 1` стал пустым конфигом: скан
    /// первого значения упирается в конец буфера, следующий `read_key` тоже падает).
    #[test]
    fn an_entirely_unquoted_file_parses_to_nothing() {
        let cfg = SystemConfig::parse("system.video.gamma 1.0\nsystem.video.windowed 1\n");
        assert!(cfg.get_float("system.video.gamma").is_none());
        assert!(cfg.get_bool("system.video.windowed").is_none());
        assert_eq!(
            cfg.float("system.video.gamma"),
            0.8,
            "falls through to the registered default, same as no file at all"
        );
    }

    /// Строка без кавычек ВОРУЕТ пару кавычек из следующей: `"0"` от `game.type` несколькими строками ниже
    /// уходит ключу `system.video.gamma`, а до `game.type` дело не доходит.
    #[test]
    fn an_unquoted_line_can_steal_a_later_keys_quoted_value() {
        let cfg = SystemConfig::parse(
            "system.video.gamma 1.0\nsystem.video.windowed 1\ngame.type \"0\"\r\n",
        );
        assert!(
            cfg.get_int("game.type").is_none(),
            "game.type's own quoted pair was consumed by system.video.gamma's scan first"
        );
        assert_eq!(
            cfg.get_str("system.video.gamma"),
            Some("0"),
            "the scan reached across two newlines and grabbed game.type's \"0\" instead"
        );
    }

    // Два писателя реестра (`sub_48FC80` / `sub_48FFC0`).

    /// `set_float` без потерь: реестр держит настоящий `float` (узел `Options::XVar`; хранит `sub_48FFC0`), `sub_48F3F0`
    /// вернёт его побитно. `0.19999999` не представимо шестью знаками: запись `{:.6}` вернула бы `0.2`.
    #[test]
    fn set_float_round_trips_exactly_through_get_float() {
        let mut cfg = SystemConfig::default();
        let awkward = 0.19999999_f32;
        cfg.set_float("system.input.sensitivity", awkward);
        assert_eq!(cfg.get_float("system.input.sensitivity"), Some(awkward));
        assert_eq!(cfg.float("system.input.sensitivity"), awkward);
        assert_ne!(
            cfg.get_str("system.input.sensitivity"),
            Some("0.200000"),
            "six-digit rendering is the file format, not the registry"
        );

        // То же для точно представимого значения и для длинного хвоста.
        cfg.set_float("system.video.gamma", 0.26666668);
        assert_eq!(cfg.get_float("system.video.gamma"), Some(0.26666668));
        cfg.set_float("game.anispeed", 5.0);
        assert_eq!(cfg.get_str("game.anispeed"), Some("5"));
        assert_eq!(cfg.float("game.anispeed"), 5.0);
    }

    /// `sub_48FC80`: int ложится в реестр десятичным, читается любым аксессором и с этого момента ПЕРЕКРЫВАЕТ умолчание.
    #[test]
    fn set_int_overrides_the_registered_default() {
        let mut cfg = SystemConfig::default();
        assert_eq!(cfg.int("game.marks_on_walls"), 1, "registered default");
        cfg.set_int("game.marks_on_walls", 0);
        assert_eq!(cfg.get_str("game.marks_on_walls"), Some("0"));
        assert_eq!(cfg.int("game.marks_on_walls"), 0);
        assert!(!cfg.flag("game.marks_on_walls"));
        cfg.set_int("system.video.mipmap", -1);
        assert_eq!(cfg.get_int("system.video.mipmap"), Some(-1));
    }


    /// [`CONFIG_DIR_OVERRIDE_VAR`] важнее любого умолчания платформы.
    #[test]
    fn config_dir_override_wins_over_the_platform_default() {
        let _env = lock_env();
        let scratch = unique_scratch_dir("override");
        std::env::set_var(CONFIG_DIR_OVERRIDE_VAR, &scratch);
        assert_eq!(config_dir(), scratch);
        assert_eq!(file_path(), scratch.join("system.cfg"));
        std::env::remove_var(CONFIG_DIR_OVERRIDE_VAR);
        let _ = std::fs::remove_dir_all(&scratch);
    }


    /// Писатель пишет ВСЕ ключи, читатель обязан вернуть каждое не-умолчальное значение (по одному ключу
    /// каждого типа `Setting`, чтобы откат к умолчанию не прошёл незаметно).
    #[test]
    fn round_trip_through_serialize_and_parse_preserves_every_registered_key() {
        let original = SystemConfig::parse(
            "game.type \"0\"\r\nsystem.video.gamma \"2.250000\"\r\ngame.player \"Neo\"\r\n",
        );
        let text = String::from_utf8(original.serialize()).expect("writer output is valid utf8");
        assert!(
            text.ends_with("\r\n"),
            "every line, including the last, ends CRLF"
        );
        let round_tripped = SystemConfig::parse(&text);
        for (key, setting) in DEFAULTS {
            match setting {
                Setting::Int(_) => assert_eq!(
                    original.int(key),
                    round_tripped.int(key),
                    "{key} did not round-trip"
                ),
                Setting::Float(_) => assert!(
                    (original.float(key) - round_tripped.float(key)).abs() < 1e-6,
                    "{key} did not round-trip: {} vs {}",
                    original.float(key),
                    round_tripped.float(key)
                ),
                Setting::Str(_) => assert_eq!(
                    original.text(key),
                    round_tripped.text(key),
                    "{key} did not round-trip"
                ),
            }
        }
        assert_eq!(round_tripped.int("game.type"), 0);
        assert_eq!(round_tripped.text("game.player"), "Neo");
        assert!((round_tripped.float("system.video.gamma") - 2.25).abs() < 1e-6);
    }

    /// Лексикографический порядок писателя и шесть знаков `%f`.
    #[test]
    fn serialize_orders_keys_lexicographically_and_formats_floats_to_six_digits() {
        let cfg = SystemConfig::default();
        let text = String::from_utf8(cfg.serialize()).unwrap();
        let lines: Vec<&str> = text.split("\r\n").filter(|l| !l.is_empty()).collect();
        assert_eq!(
            lines.len(),
            DEFAULTS.len(),
            "every registered key is written, once each"
        );
        let mut sorted = lines.clone();
        sorted.sort_unstable();
        assert_eq!(
            lines, sorted,
            "the stream is lexicographically ordered by key"
        );
        assert!(
            lines.contains(&"game.anispeed \"1.500000\""),
            "floats format to exactly six digits after the point"
        );
    }

    /// [`SystemConfig::save`] пишет в [`config_dir`], [`SystemConfig::load`] читает оттуда же (через [`CONFIG_DIR_OVERRIDE_VAR`] на временный каталог).
    #[test]
    fn save_then_load_round_trips_through_the_resolved_config_dir() {
        let _env = lock_env();
        let scratch = unique_scratch_dir("save-load");
        std::env::set_var(CONFIG_DIR_OVERRIDE_VAR, &scratch);

        let config = SystemConfig::parse("game.type \"1\"\r\ngame.player \"Tester\"\r\n");
        config
            .save()
            .expect("save must succeed against a scratch dir");
        assert!(scratch.join("system.cfg").is_file());

        let loaded = SystemConfig::load();
        assert_eq!(loaded.int("game.type"), 1);
        assert_eq!(loaded.text("game.player"), "Tester");
        // Писатель пишет все зарегистрированные ключи, не только те, что нёс конфиг сессии.
        assert_eq!(
            loaded.int("system.video.bpp"),
            32,
            "an untouched key keeps its default"
        );

        std::env::remove_var(CONFIG_DIR_OVERRIDE_VAR);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    /// Нет каталога настроек — не отказ: [`SystemConfig::load`] даёт `Self::default()`, как свежая установка.
    #[test]
    fn load_with_no_file_present_yields_registry_defaults() {
        let _env = lock_env();
        let scratch = unique_scratch_dir("no-file-yet");
        std::env::set_var(CONFIG_DIR_OVERRIDE_VAR, &scratch);
        let loaded = SystemConfig::load();
        assert_eq!(
            loaded.int("game.type"),
            2,
            "DEFAULT_GAME_TYPE, sub_4908A0's registered value"
        );
        assert_eq!(loaded.float("system.video.gamma"), 0.8);
        std::env::remove_var(CONFIG_DIR_OVERRIDE_VAR);
        let _ = std::fs::remove_dir_all(&scratch);
    }

    /// Реестр — ОДИН объект на процесс, запись через него видна следующему читателю. [`init_registry`]
    /// изолирует тест от профиля разработчика; блокировка [`lock_env`] общая с тестами путей (иначе
    /// `registry()` между `set_var`/`remove_var` загрузил бы файл из не того каталога).
    #[test]
    fn the_settings_registry_is_one_object_that_survives_across_readers() {
        let _env = lock_env();
        init_registry(SystemConfig::parse("game.type \"7\"\r\n"));
        assert_eq!(registry_snapshot().int("game.type"), 7);

        // Писатель берёт блокировку, меняет, отпускает...
        registry()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_int("game.marks_on_walls", 0);
        // ...и СЛЕДУЮЩИЙ читатель видит запись, а не устаревший клон.
        assert_eq!(
            registry_snapshot().get_str("game.marks_on_walls"),
            Some("0")
        );
        assert_eq!(
            registry_snapshot().int("system.video.bpp"),
            32,
            "an untouched key still falls through to sub_4908A0's default"
        );

        // Второй `init_registry` ЗАМЕНЯЕТ содержимое (`OnceLock::set` срабатывает только первый раз).
        init_registry(SystemConfig::parse("game.type \"1\"\r\n"));
        assert_eq!(registry_snapshot().int("game.type"), 1);
        assert_eq!(
            registry_snapshot().get_str("game.marks_on_walls"),
            None,
            "the previous contents were replaced, not merged"
        );
    }

    /// Настоящий `system.cfg`, снятый с оригинала (`Options/faithful/tests/data/reference_system.cfg`),
    /// разбирается чисто — эталон формата, не самодельная фикстура.
    #[test]
    fn parses_a_reference_system_cfg_captured_off_the_original() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../Options/faithful/tests/data/reference_system.cfg");
        let Ok(text) = std::fs::read_to_string(&path) else {
            eprintln!("skip: {} not present", path.display());
            return;
        };
        let cfg = SystemConfig::parse(&text);
        assert_eq!(cfg.int("system.video.width"), 1024);
        assert_eq!(cfg.int("system.video.height"), 768);
        assert_eq!(cfg.int("game.type"), 2);
        assert_eq!(cfg.text("game.mod"), "");
        assert!((cfg.float("game.anispeed") - 3.0).abs() < 1e-6);
        assert!((cfg.float("system.video.gamma") - 1.0).abs() < 1e-6);
    }
}
