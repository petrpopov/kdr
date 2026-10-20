//! Параметры порта: числа, которых нет ни в данных игры, ни в коде оригинала, — их можно подкрутить
//! без пересборки в файле [`FILE_NAME`] папки пользователя KDRPort (рядом с `port.cfg`).
//!
//! {ОТСТ решение владельца} Сюда идут ТОЛЬКО собственные числа порта: камера и ввод, тайминги
//! интерфейса, страховки хода ИИ, лимиты, консоль и оверлей. Константы оригинала (`{ДИЗ}`) и
//! коэффициенты механики сюда не выносятся: они либо в данных игры, либо в коде с пометкой источника.
//!
//! Устройство:
//! * таблица [`tunables!`] ниже — единственный источник: у каждого параметра doc-комментарий с
//!   источником, умолчание (= прежняя константа кода) и допустимый диапазон;
//! * [`tuning`] — дешёвое чтение по месту (можно в горячем цикле); пока файл не прочитан — [`Tuning::DEFAULT`];
//! * файл читает только настоящий запуск ([`enable_file`]) и перечитывает при загрузке уровня
//!   ([`reload_if_enabled`]) и по команде консоли `tuning reload`; тесты файл не читают никогда;
//! * файла нет — умолчания, файл молча не создаётся (шаблон пишет команда консоли `tuning dump`);
//! * формат TOML: `[раздел]` и `ключ = число`; перекрытие для одной игры — `[game.<игра>.<раздел>]`,
//!   игра — метка `options::game_kind::GameKind::id` (`kdr` ремастер, `vz` «Власть Закона», `pc18`
//!   доремастер; `remaster` — то же, что `kdr`). Перекрытие игры главнее общего раздела;
//! * неизвестный раздел/ключ/игра, не число, дробь у целого, значение вне диапазона — предупреждение
//!   в лог, параметр остаётся прежним (умолчание или значение общего раздела);
//! * отличия от умолчаний — одной строкой в лог при каждом чтении.
use std::cell::Cell;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{PoisonError, RwLock};

use options::game_kind::GameKind;

/// Имя файла параметров в папке пользователя KDRPort.
pub const FILE_NAME: &str = "kdrport_tuning.toml";

/// Куда `tuning dump` пишет шаблон умолчаний, если [`FILE_NAME`] уже есть (свой файл не затирается).
pub const DEFAULT_TEMPLATE_NAME: &str = "kdrport_tuning.default.toml";

/// Тип значения параметра: как число попадает в файл и обратно.
trait TuneValue: Copy {
    /// Целое (в файле без дробной части).
    const INTEGER: bool;
    /// Хранится в `f32`: в файл пишется кратчайшей записью `f32`.
    const SINGLE: bool = false;
    fn to_f64(self) -> f64;
    /// Значение уже проверено на диапазон и целость ([`Param::accept`]).
    fn from_f64(value: f64) -> Self;
}

impl TuneValue for f32 {
    const INTEGER: bool = false;
    const SINGLE: bool = true;
    fn to_f64(self) -> f64 {
        f64::from(self)
    }
    #[expect(clippy::cast_possible_truncation, reason = "диапазон проверен")]
    fn from_f64(value: f64) -> Self {
        value as f32
    }
}

impl TuneValue for f64 {
    const INTEGER: bool = false;
    fn to_f64(self) -> f64 {
        self
    }
    fn from_f64(value: f64) -> Self {
        value
    }
}

impl TuneValue for u32 {
    const INTEGER: bool = true;
    fn to_f64(self) -> f64 {
        f64::from(self)
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "целость и диапазон проверены"
    )]
    fn from_f64(value: f64) -> Self {
        value as u32
    }
}

impl TuneValue for usize {
    const INTEGER: bool = true;
    #[expect(
        clippy::cast_precision_loss,
        reason = "диапазоны параметров далеко ниже 2^52"
    )]
    fn to_f64(self) -> f64 {
        self as f64
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "целость и диапазон проверены"
    )]
    fn from_f64(value: f64) -> Self {
        value as usize
    }
}

/// Строка таблицы параметров: имя, справка, умолчание, диапазон и доступ к полю.
pub struct Param {
    /// Раздел файла (`[camera]`).
    pub section: &'static str,
    /// Ключ внутри раздела.
    pub key: &'static str,
    /// Строки doc-комментария (источник и смысл); уходят комментарием в шаблон.
    pub doc: &'static [&'static str],
    /// Целое число.
    pub integer: bool,
    /// Хранится в `f32`.
    single: bool,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    get: fn(&Tuning) -> f64,
    set: fn(&mut Tuning, f64),
}

impl Param {
    /// Значение параметра в `tuning`.
    #[must_use]
    pub fn value(&self, tuning: &Tuning) -> f64 {
        (self.get)(tuning)
    }

    /// Полное имя `раздел.ключ`.
    #[must_use]
    pub fn path(&self) -> String {
        format!("{}.{}", self.section, self.key)
    }

    /// Число из файла годится: конечно, в диапазоне, у целого без дроби. Иначе — текст предупреждения.
    fn accept(&self, value: f64) -> Result<f64, String> {
        if !value.is_finite() {
            return Err(format!("{}: не конечное число", self.path()));
        }
        if self.integer && value.fract() != 0.0 {
            return Err(format!("{}: нужно целое, а не {value}", self.path()));
        }
        if value < self.min || value > self.max {
            return Err(format!(
                "{}: {} вне диапазона {}..{}",
                self.path(),
                format_number(self, value),
                format_number(self, self.min),
                format_number(self, self.max)
            ));
        }
        Ok(value)
    }
}

/// Число для файла: целое без точки; дробное — кратчайшей записью, которая читается обратно в то же значение.
fn format_number(param: &Param, value: f64) -> String {
    if param.integer {
        format!("{value:.0}")
    } else if param.single {
        #[expect(clippy::cast_possible_truncation, reason = "значение f32-параметра")]
        let single = value as f32;
        format!("{single:?}")
    } else {
        format!("{value:?}")
    }
}

/// Таблица параметров: из неё порождаются [`Tuning`], разделы, [`Tuning::DEFAULT`] и [`PARAMS`].
macro_rules! tunables {
    ($(
        $(#[doc = $sdoc:literal])*
        [$section:ident] $Section:ident {
            $(
                $(#[doc = $doc:literal])*
                $field:ident : $ty:ty = $default:literal, $min:literal ..= $max:literal;
            )*
        }
    )*) => {
        /// Все параметры порта, по разделам файла.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct Tuning {
            $( $(#[doc = $sdoc])* pub $section: $Section, )*
        }

        $(
            $(#[doc = $sdoc])*
            #[derive(Debug, Clone, Copy, PartialEq)]
            pub struct $Section {
                $( $(#[doc = $doc])* pub $field: $ty, )*
            }
        )*

        impl Tuning {
            /// Умолчания: прежние константы кода, бит в бит. Файл без строк даёт ровно это.
            pub const DEFAULT: Tuning = Tuning {
                $( $section: $Section { $( $field: $default, )* }, )*
            };
        }

        /// Разделы файла и их справка, в порядке таблицы.
        pub static SECTIONS: &[(&str, &[&str])] = &[
            $( (stringify!($section), &[$($sdoc),*]), )*
        ];

        /// Все параметры, в порядке таблицы.
        #[allow(clippy::cast_lossless, clippy::cast_precision_loss, reason = "литералы таблицы")]
        pub static PARAMS: &[Param] = &[
            $( $( Param {
                section: stringify!($section),
                key: stringify!($field),
                doc: &[$($doc),*],
                integer: <$ty as TuneValue>::INTEGER,
                single: <$ty as TuneValue>::SINGLE,
                default: $default as $ty as f64,
                min: $min as f64,
                max: $max as f64,
                get: |tuning| TuneValue::to_f64(tuning.$section.$field),
                set: |tuning, value| tuning.$section.$field = TuneValue::from_f64(value),
            }, )* )*
        ];
    };
}

tunables! {
    /// Камера уровня и обзор мышью.
    [camera] CameraTuning {
        /// Шаг зума орбиты на одну зарубку колеса, метры. Число порта: оригинал зумит
        /// `wheel * 0.2 * camera_speed * dt` (`sub_402CF0`), и шаг зависит от частоты кадров; колесо
        /// порта приходит без `dt`, поэтому шаг фиксированный (коридор орбиты `[7, 40]` ≈ 16 зарубок).
        wheel_zoom_step: f32 = 2.0, 0.1 ..= 20.0;
        /// Нижняя граница `game.camera_speed`. У оригинала зажима нет (диапазон держит ползунок
        /// настроек); порт страхует ручную правку `system.cfg` и `Shift`+колесо.
        camera_speed_min: f32 = 0.05, 0.001 ..= 1.0;
        /// Верхняя граница `game.camera_speed` (см. `camera_speed_min`).
        camera_speed_max: f32 = 20.0, 1.0 ..= 1000.0;
        /// Чувствительность обзора захваченной мышью: радиан поворота на единицу относительного сдвига.
        /// Число порта, источника в оригинале нет.
        mouse_look_radians_per_count: f32 = 0.003, 0.0001 ..= 0.1;
        /// Стартовая скорость свободной камеры `-freelook` (только порт), единиц в секунду.
        freelook_speed_initial: f32 = 12.0, 0.01 ..= 10000.0;
        /// Нижняя граница скорости свободной камеры (колесо меняет её степенями двойки).
        freelook_speed_min: f32 = 0.25, 0.001 ..= 100.0;
        /// Верхняя граница скорости свободной камеры.
        freelook_speed_max: f32 = 4096.0, 1.0 ..= 100000.0;
    }
    /// Тайминги интерфейса.
    [ui] UiTuning {
        /// Окно двойного щелчка, мс. Оригинал берёт `GetDoubleClickTime()` (Win32); порт —
        /// заводское значение Windows (`HKCU\Control Panel\Mouse\DoubleClickSpeed` = 500).
        double_click_ms: u32 = 500, 100 ..= 3000;
    }
    /// Страховки хода компьютера (у оригинала их нет): ход стороны без продвижения дольше
    /// этого кончается с жалобой в лог. Единица — кадр (сторона тикается раз в кадр).
    [ai] AiTuning {
        /// Сколько кадров подряд сторона компьютера может держать ход БЕЗ ПРОГРЕССА (≈ 9–15 с).
        max_frames_per_turn: u32 = 900, 60 ..= 1000000;
        /// То же, пока сторона ждёт активность, которую ВИДИТ играющей (≈ 54–90 с).
        max_frames_while_action_plays: u32 = 5400, 60 ..= 10000000;
    }
    /// Диагностика зависшего хода: строка `kdr STALL` в лог (ход не обрывается).
    [stall_log] StallLogTuning {
        /// Сколько секунд реального времени ход может не двигаться до первой строки `STALL`.
        after_seconds: f64 = 5.0, 0.5 ..= 600.0;
        /// Как часто повторять строку, пока ход не сдвинулся, секунды.
        repeat_seconds: f64 = 10.0, 0.5 ..= 3600.0;
    }
    /// Тактика порта.
    [tactical] TacticalTuning {
        /// YOLO «группа отряда»: сколько секунд ходок группы ждёт ИДУЩЕГО товарища на пути,
        /// прежде чем пойти насквозь (страховка от взаимного ожидания).
        group_wait_seconds: f32 = 1.5, 0.1 ..= 30.0;
        /// Сколько приказов идти на бойца помнит отмена хода.
        undo_depth: usize = 8, 1 ..= 100;
    }
    /// Лимиты порта (у оригинала их нет).
    [limits] LimitsTuning {
        /// Осколков стекла на один разбитый объект — защита от мегамешей; лишние отбрасываются.
        glass_shards_per_object: usize = 512, 1 ..= 100000;
        /// Обломков на один разрушенный объект, суммарно по слоям эффекта разрушения.
        debris_per_object: usize = 384, 1 ..= 100000;
    }
    /// Консоль уровня.
    [console] ConsoleTuning {
        /// Сколько строк вывода помнит консоль.
        max_lines: usize = 500, 10 ..= 100000;
        /// Сколько введённых строк помнит история.
        max_history: usize = 100, 1 ..= 10000;
        /// На сколько строк листают `PageUp`/`PageDown`.
        page_lines: usize = 8, 1 ..= 100;
        /// Доля высоты кадра под панель консоли.
        panel_fraction: f32 = 0.5, 0.1 ..= 1.0;
        /// Непрозрачность фона панели.
        panel_alpha: f32 = 0.9, 0.0 ..= 1.0;
    }
    /// Оверлей статистики (кадры в секунду).
    [overlay] OverlayTuning {
        /// Как часто обновлять число кадров, мс.
        fps_period_ms: u32 = 500, 50 ..= 10000;
    }
}

/// Пары «нижняя, верхняя граница»: нижняя выше верхней сломала бы `clamp`, такая пара сбрасывается.
const BOUND_PAIRS: &[(&str, &str)] = &[
    ("camera.camera_speed_min", "camera.camera_speed_max"),
    ("camera.freelook_speed_min", "camera.freelook_speed_max"),
];

fn find_param(section: &str, key: &str) -> Option<&'static Param> {
    PARAMS
        .iter()
        .find(|param| param.section == section && param.key == key)
}

/// Итог разбора файла: значения и предупреждения (каждое — одна строка лога).
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub tuning: Tuning,
    pub warnings: Vec<String>,
}

/// Метка игры в `[game.<игра>]`: `id` игры или `remaster` (= `kdr`).
fn game_from_label(label: &str) -> GameKind {
    if label == "remaster" {
        GameKind::KdrRemaster
    } else {
        GameKind::from_id(label)
    }
}

/// Разбирает текст файла для игры `game` (`None` — перекрытия игр не применяются).
#[must_use]
pub fn parse(text: &str, game: Option<GameKind>) -> Parsed {
    let mut tuning = Tuning::DEFAULT;
    let mut warnings = Vec::new();
    let table = match text.parse::<toml::Table>() {
        Ok(table) => table,
        Err(error) => {
            let reason = error.to_string().replace('\n', " ");
            warnings.push(format!(
                "файл не разобран, все параметры по умолчанию: {}",
                reason.trim()
            ));
            return Parsed { tuning, warnings };
        }
    };
    apply_sections(&table, "", &mut tuning, &mut warnings);
    if let Some(games) = table.get("game") {
        match games.as_table() {
            Some(games) => {
                for (label, body) in games {
                    let kind = game_from_label(label);
                    if kind == GameKind::Unknown {
                        warnings.push(format!(
                            "[game.{label}]: неизвестная игра (kdr, remaster, vz, pc18)"
                        ));
                        continue;
                    }
                    let Some(body) = body.as_table() else {
                        warnings.push(format!("game.{label}: нужен раздел"));
                        continue;
                    };
                    if game == Some(kind) {
                        apply_sections(body, &format!("game.{label}."), &mut tuning, &mut warnings);
                    } else {
                        // Чужая игра: значения не применяются, но опечатки видны сразу.
                        let mut scratch = Tuning::DEFAULT;
                        apply_sections(
                            body,
                            &format!("game.{label}."),
                            &mut scratch,
                            &mut warnings,
                        );
                    }
                }
            }
            None => warnings.push("game: нужен раздел [game.<игра>.<раздел>]".to_owned()),
        }
    }
    check_bound_pairs(&mut tuning, &mut warnings);
    Parsed { tuning, warnings }
}

fn apply_sections(
    table: &toml::Table,
    prefix: &str,
    tuning: &mut Tuning,
    warnings: &mut Vec<String>,
) {
    for (section, body) in table {
        if prefix.is_empty() && section == "game" {
            continue;
        }
        if !SECTIONS.iter().any(|(name, _)| name == section) {
            warnings.push(format!("[{prefix}{section}]: неизвестный раздел"));
            continue;
        }
        let Some(body) = body.as_table() else {
            warnings.push(format!("{prefix}{section}: нужен раздел, а не значение"));
            continue;
        };
        for (key, value) in body {
            let Some(param) = find_param(section, key) else {
                warnings.push(format!("{prefix}{section}.{key}: неизвестный ключ"));
                continue;
            };
            #[expect(
                clippy::cast_precision_loss,
                reason = "диапазоны параметров далеко ниже 2^52"
            )]
            let number = match value {
                toml::Value::Float(number) => *number,
                toml::Value::Integer(number) => *number as f64,
                _ => {
                    warnings.push(format!("{prefix}{section}.{key}: нужно число"));
                    continue;
                }
            };
            match param.accept(number) {
                Ok(number) => (param.set)(tuning, number),
                Err(warning) => warnings.push(format!("{prefix}{warning}; оставлено прежнее")),
            }
        }
    }
}

fn check_bound_pairs(tuning: &mut Tuning, warnings: &mut Vec<String>) {
    for (low, high) in BOUND_PAIRS {
        let find = |path: &str| PARAMS.iter().find(|param| param.path() == path);
        let (Some(low), Some(high)) = (find(low), find(high)) else {
            continue;
        };
        if low.value(tuning) > high.value(tuning) {
            warnings.push(format!(
                "{} больше {}: обе границы по умолчанию",
                low.path(),
                high.path()
            ));
            (low.set)(tuning, low.default);
            (high.set)(tuning, high.default);
        }
    }
}

/// Отличия от умолчаний: `раздел.ключ = значение (умолч. X)` через запятую; пусто — совпадает.
#[must_use]
pub fn differences(tuning: &Tuning) -> Vec<String> {
    PARAMS
        .iter()
        .filter(|param| param.value(tuning).to_bits() != param.value(&Tuning::DEFAULT).to_bits())
        .map(|param| {
            format!(
                "{} = {} (умолч. {})",
                param.path(),
                format_number(param, param.value(tuning)),
                format_number(param, param.default)
            )
        })
        .collect()
}

/// Шаблон файла: все параметры со значениями `tuning`, справкой, умолчанием и диапазоном.
#[must_use]
pub fn template(tuning: &Tuning) -> String {
    let mut out = String::new();
    out.push_str(
        "# kdrport_tuning.toml — параметры порта KDRPort, которых нет в данных игры.\n\
         # Удалённый ключ или пустой файл = умолчание. Значение вне диапазона игнорируется\n\
         # (предупреждение в лог). Перечитывается при загрузке уровня и командой консоли\n\
         # `tuning reload`.\n\
         #\n\
         # Перекрытие для одной игры — раздел [game.<игра>.<раздел>], где игра: kdr (ремастер),\n\
         # vz («Власть Закона»), pc18 (доремастер). Например:\n\
         # [game.vz.camera]\n\
         # wheel_zoom_step = 3.0\n",
    );
    for (section, doc) in SECTIONS {
        out.push('\n');
        for line in *doc {
            let _ = writeln!(out, "#{line}");
        }
        let _ = writeln!(out, "[{section}]");
        for param in PARAMS.iter().filter(|param| param.section == *section) {
            for line in param.doc {
                let _ = writeln!(out, "#{line}");
            }
            let _ = writeln!(
                out,
                "# умолчание {}, диапазон {}..{}",
                format_number(param, param.default),
                format_number(param, param.min),
                format_number(param, param.max)
            );
            let _ = writeln!(
                out,
                "{} = {}",
                param.key,
                format_number(param, param.value(tuning))
            );
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Текущие значения процесса.

/// Значения процесса; до чтения файла — умолчания. Переставляется только чтением файла.
static CURRENT: RwLock<&'static Tuning> = RwLock::new(&Tuning::DEFAULT);

/// Файл разрешён: ставит только настоящий запуск ([`enable_file`]).
static FILE_ENABLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Подмена для тестов одного потока ([`set_thread_tuning`]). В игре пуста.
    static THREAD_OVERRIDE: Cell<Option<&'static Tuning>> = const { Cell::new(None) };
}

/// Параметры порта прямо сейчас. Дёшево: читать по месту, в полях не кэшировать.
#[must_use]
pub fn tuning() -> &'static Tuning {
    if let Some(forced) = THREAD_OVERRIDE.with(Cell::get) {
        return forced;
    }
    *CURRENT.read().unwrap_or_else(PoisonError::into_inner)
}

/// Шов тестов: закрепить параметры для ТЕКУЩЕГО потока (`None` — снять, снова [`Tuning::DEFAULT`]).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn set_thread_tuning(forced: Option<Tuning>) {
    let forced = forced.map(|tuning| &*Box::leak(Box::new(tuning)));
    THREAD_OVERRIDE.with(|cell| cell.set(forced));
}

fn install(tuning: Tuning) {
    let mut current = CURRENT.write().unwrap_or_else(PoisonError::into_inner);
    if **current != tuning {
        // Перечитывание редкое (загрузка уровня, команда консоли): старый снимок остаётся жить,
        // ссылки, выданные `tuning()`, не повиснут.
        *current = Box::leak(Box::new(tuning));
    }
}

/// Путь файла в папке пользователя (`KDR_USER_DIR` подменяет папку).
#[must_use]
pub fn file_path() -> Option<PathBuf> {
    options::port_config::dir().map(|dir| dir.join(FILE_NAME))
}

/// Читает `path` для игры `game`: значения и строка лога. Нет файла — умолчания.
#[must_use]
pub fn read_file(path: &Path, game: Option<GameKind>) -> (Tuning, Vec<String>) {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return (
                Tuning::DEFAULT,
                vec![format!("{}: файла нет, всё по умолчанию", path.display())],
            );
        }
        Err(error) => {
            return (
                Tuning::DEFAULT,
                vec![format!(
                    "{}: не прочитан ({error}), всё по умолчанию",
                    path.display()
                )],
            );
        }
    };
    let parsed = parse(&text, game);
    let mut lines: Vec<String> = parsed
        .warnings
        .iter()
        .map(|warning| format!("{FILE_NAME}: предупреждение: {warning}"))
        .collect();
    let differences = differences(&parsed.tuning);
    lines.push(if differences.is_empty() {
        format!("{}: прочитан, отличий от умолчаний нет", path.display())
    } else {
        format!(
            "{}: отличия от умолчаний: {}",
            path.display(),
            differences.join(", ")
        )
    });
    (parsed.tuning, lines)
}

/// Перечитывает файл папки пользователя и ставит значения процесса; строки — в лог и консоли.
pub fn reload() -> Vec<String> {
    let game = crate::core::game_dir::game_kind();
    let Some(path) = file_path() else {
        install(Tuning::DEFAULT);
        return vec![format!(
            "{FILE_NAME}: папка пользователя не найдена, всё по умолчанию"
        )];
    };
    let (tuning, lines) = read_file(&path, game);
    install(tuning);
    for line in &lines {
        eprintln!("kdrport: {line}");
    }
    lines
}

/// Разрешает файл и читает его. Зовёт только настоящий запуск (`shell::app::run`), после того как игра запуска известна.
pub fn enable_file() {
    FILE_ENABLED.store(true, Ordering::SeqCst);
    let _ = reload();
}

/// Перечитывание при загрузке уровня: только если файл разрешён ([`enable_file`]); тесты и стенды идут на умолчаниях.
pub fn reload_if_enabled() {
    if FILE_ENABLED.load(Ordering::SeqCst) {
        let _ = reload();
    }
}

/// Пишет шаблон в папку `dir`: в [`FILE_NAME`] с текущими значениями, если его нет; иначе умолчания
/// в [`DEFAULT_TEMPLATE_NAME`] (свой файл не затирается). Возвращает путь записанного файла.
///
/// # Errors
/// Ошибка создания папки или записи файла.
pub fn dump_into(dir: &Path, current: &Tuning) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let own = dir.join(FILE_NAME);
    let (path, text) = if own.exists() {
        (dir.join(DEFAULT_TEMPLATE_NAME), template(&Tuning::DEFAULT))
    } else {
        (own, template(current))
    };
    std::fs::write(&path, text)?;
    Ok(path)
}

#[cfg(test)]
#[path = "tuning_tests.rs"]
mod tests;
