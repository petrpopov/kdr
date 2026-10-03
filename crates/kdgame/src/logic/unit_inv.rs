//! `Scripts/pol/unit_inv.txt` — таблица констант движения/хода/точности/гранат, которую
//! `sub_531020` читает своей зашитой цепочкой `if (name == "...") ... else if (...)`, строка за
//! строкой. **Не** одна из 18 таблиц `Scripts/Logic/*.txt` ([`super::tables::LOGIC_TABLES`]):
//! другой каталог (`Scripts/pol/`), другая форма (три колонки, ВООБЩЕ БЕЗ заголовка:
//! `name<TAB>value<TAB>comment`) и свой загрузчик в оригинале — поэтому свой читатель, а не
//! [`super::table::Table`] с именованными колонками и заголовком.
//!
//! # Охват: 33 из 39 строк
//!
//! В файле 39 непустых строк (замер, корпусная проверка `tests/logic_movepoints.rs`) четырёх
//! несвязанных подсистем: движение (первые 11 ключей), точность стрельбы (`accuracy_*`, 15),
//! метание гранат (`grenade_*` и `explosion_damage_base`, 8) и несколько пределов характеристик
//! создания персонажа, которых порт не моделирует (`dexterity_max`, `strength+dexterity_max`,
//! `strength+wisdom_max`, `strength+accuracy_max`, `accuracy+drive_max`), плюс один флаг крови
//! (`all_visible_when_moves_unlimited`), не боевая математика: эти 6 остаются нераспознанными.
//! Второй флаг крови, `blood`, типизирован ради гейта декали смерти (`hit_blood_spot` у
//! `sub_546CC0`). [`UnitInv`] типизирует 33 из 39; остальные строки всё равно ЧИТАЮТСЯ (чтобы
//! кривая СТРОКА где угодно роняла загрузку громко), но не хранятся.
//!
//! # `accuracy_*`/`grenade_*`/`explosion_damage_base`: сырые, доказано полным дизассемблированием
//!
//! В отличие от `turn_angle_for_1mp` ниже, ни у одного из 21 ключа боевой математики поверх 11
//! ключей движения в загрузчике оригинала (`sub_531020`, `0x531020`–`0x53239F`) нет преобразования.
//! Это не выборочная проверка: `python3 tools/pe_disasm.py ~/.cache/kdr-recon/kdgame/bin/kdgame.exe
//! 0x531020 0x532400` дизассемблирует ВСЮ функцию, и поиск
//! `mulss|divss|addss|subss|cvtsi2ss|cvttss2si` даёт ровно ОДНО попадание — умножение
//! `turn_angle_for_1mp` на `0x5313bd`. Остальные float-записи (все 19 ключей `f32`) — голый `call
//! sub_41B580` (`stringstream >> float`, по декомпилированной сигнатуре) и сразу `fstp`/`movss` в
//! `dword_...` поля, без арифметики. `grenade_max_bounce` (единственный `i32` из 21) идёт через
//! `sub_4060B0` (`stringstream >> int`) и голый `mov`, как
//! `mps_for_pose_change`/`movepoints_for_use`.
//! Это же решает тип четырёх ключей, ВЫГЛЯДЯЩИХ целыми (`accuracy_fall_factor` = `1`,
//! `grenade_throw_factor1` = `7`, `grenade_throw_factor3`/`grenade_throw_factor4` = `10`,
//! `grenade_accuracy_factor` = `90`, `explosion_damage_base` = `70`): оригинал гонит их через
//! FLOAT-парсер и хранит `f32`, и порт тоже, а не по записи без десятичной точки.
//!
//! # Неизвестный ключ: диагностика, не молчание и не ошибка
//!
//! Загрузчик оригинала — цепочка `if (name == "dexterity_max") ... else if (...)`: строка,
//! подошедшая ни к одной ветке, нигде не пишется, без лога и следа. Этот читатель сохраняет «не
//! роняет загрузку» для строки, которая [`UnitInv`] (пока) не нужна — 5 пределов `*_max` и флаг
//! `all_visible_when_moves_unlimited` вне охвата (создание персонажа и косметика, не боевая
//! математика), — но не выбрасывает её молча: каждое нераспознанное имя попадает в
//! [`UnitInvLoad::unrecognized`] по общей конвенции крейта «диагностировать, а не терять»
//! ([`super::inventory::Instantiated::unresolved`], [`super::spawn_runtime::SpawnProblem`]), чтобы
//! тот, кто добавит 12-е поле, увидел в выводе тестов, какие ключи уже читались и игнорировались.
//! Нужная строка, ОТСУТСТВУЮЩАЯ в файле, — жёсткий отказ. Загрузчик оригинала до чтения задаёт
//! каждому полю зашитое умолчание (порт его не восстановил, и любое значение для, скажем,
//! `hex_cost_factor2` исказило бы поставляемый баланс), поэтому отсутствие ОБЯЗАТЕЛЬНОЙ строки —
//! [`UnitInvError::MissingKey`], а не выдуманный `0.0`/`None`.
//!
//! # `turn_angle_for_1mp` хранится в единице файла; деление пополам — дело `movepoints`
//!
//! Сырое значение (`90.0`) хранится как есть в [`UnitInv::turn_angle_for_1mp`]; превращение в порог
//! в РАДИАНАХ на очко хода ([`UnitInv::turn_threshold_radians`]) — дело этой структуры
//! (дизассемблированная константа `π/360` — свойство колонки ЭТОГО файла, а не формулы стоимости
//! поворота), а доказательство по дизассемблеру и тесты, закрепляющие деление, — в доке
//! [`super::movepoints::turn_cost`].

use mll_core::text::decode_cp1251;
use std::error::Error;
use std::fmt;
use std::path::PathBuf;

use crate::shell::Assets;

/// Логический путь читаемого файла: `Scripts/pol/`, НЕ `Scripts/Logic/` (модульный док).
pub const UNIT_INV_LOGICAL_PATH: &str = "Scripts/pol/unit_inv.txt";

/// Встроенное значение [`UnitInv::damage_fall_off_factor`]: поставляемый файл строки не несёт и не
/// переопределяет.
/// ДОКАЗАНО ДАННЫМИ из образа: VA `0x703F0C` = `00 00 20 41` = `10.0f`. (Сосед `0x703F3C`,
/// `grenade_distance_factor`, в образе `00 00 00 40` = `2.0f` и ПЕРЕОПРЕДЕЛЯЕТСЯ файлом (`3.3`) —
/// умолчание не повод перестать читать файл.)
pub const DAMAGE_FALL_OFF_FACTOR_DEFAULT: f32 = 10.0;

/// Встроенное значение [`UnitInv::movepoints_for_shipment`]: строки `movepoints_for_shipment` в
/// файле нет, а глобал `dword_703F4C` оригинала лежит в BSS — ноль, пока `sub_531020` не запишет,
/// чего на поставляемых данных не бывает. Ноль — значение, с которым оригинал РАБОТАЕТ, а не
/// заглушка порта.
pub const MOVEPOINTS_FOR_SHIPMENT_DEFAULT: i32 = 0;

/// Встроенное значение [`UnitInv::movepoints_for_landing`]: та же история BSS
/// ([`MOVEPOINTS_FOR_SHIPMENT_DEFAULT`]), глобал `dword_703F50`.
pub const MOVEPOINTS_FOR_LANDING_DEFAULT: i32 = 0;

/// 33 из 39 строк `Scripts/pol/unit_inv.txt` (почему 33 и правила для неизвестных/отсутствующих
/// ключей — модульный док).
/// Имена полей совпадают с колонкой `name` дословно (`hex_cost_factor1`, а не переименование),
/// чтобы сверять структуру с файлом без перевода.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitInv {
    pub hex_cost_factor1: f32,
    pub hex_cost_factor2: f32,
    pub hex_cost_factor3: f32,
    pub hex_cost_run_factor: f32,
    pub hex_cost_crouch_factor: f32,
    /// Сырое значение в единице файла — ЕЩЁ НЕ порог в радианах на очко, который потребляет
    /// [`super::movepoints::turn_cost`] ([`Self::turn_threshold_radians`]).
    pub turn_angle_for_1mp: f32,
    pub mps_for_pose_change: i32,
    pub max_weight_factor: f32,
    pub mps_for_turn_strength_factor: f32,
    pub mps_for_turn_weight_factor: f32,
    pub movepoints_for_use: i32,

    /// Цена посадки в технику — глобал `dword_703F4C`, писатель — лоадер `sub_531020` по ключу
    /// `"movepoints_for_shipment"` (`[ДИЗ 0x532128: mov dword_703F4C, eax]`; соседи
    /// `movepoints_for_use`/`_landing`/`_swap`).
    /// **Единственный ключ пары, которого в шипнутом файле НЕТ** (замер: в 39 строках КДР нет ни
    /// его, ни `_landing`/`_swap`) — поэтому фолбэк, а не [`UnitInvError::MissingKey`]: глобал
    /// лежит в BSS и до записи равен нулю, то есть **посадка на шипнутых данных бесплатна**, и
    /// UI-гейт `gf_no_mps` на неё не срабатывает ([`MOVEPOINTS_FOR_SHIPMENT_DEFAULT`]).
    pub movepoints_for_shipment: i32,
    /// Цена высадки из техники — глобал `dword_703F50`, тот же лоадер (`sub_5AD740` кладёт его в
    /// `UpdateMPDrv` активности выхода `0x34`).
    /// В файле ключа нет — ноль по той же BSS-причине ([`MOVEPOINTS_FOR_LANDING_DEFAULT`]).
    pub movepoints_for_landing: i32,

    // Константы точности стрельбы. Формулу всей группы пишет колонка комментария файла
    // (`Scripts/pol/unit_inv.txt`, строка 16): `accuracy = ACF * (AUF * unit_accuracy - AAF *
    // fall_off * (dist*ADF)^ADP) * (AWV - weapon_accuracy/AWF)`. Все поля сырые (парсер
    // `sub_41B580`, голый `movss`, без арифметики) — см. полный поиск `mulss|divss|addss|subss` в
    // модульном доке.
    pub accuracy_common_factor: f32,
    pub accuracy_unit_factor: f32,
    pub accuracy_ammo_factor: f32,
    pub accuracy_distance_factor: f32,
    pub accuracy_distance_power: f32,
    pub accuracy_weapon_value: f32,
    pub accuracy_weapon_factor: f32,
    /// `accuracy = accuracy + accuracy * accuracy_sit_factor` (комментарий файла): бонус точности сидя.
    pub accuracy_sit_factor: f32,
    /// `accuracy = accuracy / snapshot_accuracy_factor` (комментарий файла): делитель, не
    /// множитель; поле хранится сырым, делит вызывающий формулу.
    pub snapshot_accuracy_factor: f32,
    /// `accuracy = accuracy / autoshot_accuracy_factor` (комментарий файла), как
    /// [`Self::snapshot_accuracy_factor`].
    pub autoshot_accuracy_factor: f32,
    /// `accuracy = accuracy - accuracy_fall_factor * dist` (комментарий файла).
    /// В файле значение `1` без точки, но загрузчик оригинала гонит его через FLOAT-парсер и хранит
    /// `f32` (модульный док).
    pub accuracy_fall_factor: f32,
    pub accuracy_min_scatter: f32,
    pub accuracy_max_scatter: f32,
    /// `damage = basic_damage - dist * damage_falloff / damage_fall_off_factor` — делитель
    /// `sub_527130` (`0x00527142 divss xmm1, dword ptr [0x703F0C]`), читается
    /// `logic::ai_node::HexComparator::assault_prefers`.
    /// **Единственный ключ структуры, которого шипнутый файл не несёт**, и потому единственный с
    /// восстановленным умолчанием вместо [`UnitInvError::MissingKey`]. Имя — литерал `sub_531020`
    /// для `dword_703F0C`; в 39 строках `damage_fall_off_factor` нет, встроенное значение образа
    /// остаётся и ВОССТАНОВЛЕНО (условие модульного дока для умолчания вместо ошибки): байты по VA
    /// `0x703F0C` `00 00 20 41` = `10.0f` ([`DAMAGE_FALL_OFF_FACTOR_DEFAULT`]), из образа, а не из
    /// Hex-Rays.
    pub damage_fall_off_factor: f32,

    // Константы метания гранат: `grenade_throw_factor1..4` питают формулу комментария файла (строка
    // 28): `r = (GTF1 - GTF2*(dexterity-GTF3))*dist/GTF4`. Как у точности, все поля сырые (включая
    // четыре, выглядящих целыми) — тот же полный поиск, модульный док.
    /// Целое И в файле (`1`), И в хранилище оригинала — ЕДИНСТВЕННЫЙ ключ группы, читаемый
    /// `sub_4060B0` (`stringstream >> int`, голый `mov`), а не float-парсером, как остальные (кроме
    /// целых полей движения выше).
    pub grenade_max_bounce: i32,
    /// В файле `7` без точки, но загрузчик оригинала парсит как `f32` (модульный док).
    pub grenade_throw_factor1: f32,
    pub grenade_throw_factor2: f32,
    /// В файле `10` без точки, но загрузчик оригинала парсит как `f32` (модульный док).
    pub grenade_throw_factor3: f32,
    /// В файле `10` без точки, но загрузчик оригинала парсит как `f32` (модульный док).
    pub grenade_throw_factor4: f32,
    /// `accuracy = grenade_accuracy_factor / dist` (комментарий файла).
    /// В файле `90` без точки, но загрузчик парсит как `f32` (модульный док).
    pub grenade_accuracy_factor: f32,
    /// `max_throw_distance = strength / grenade_distance_factor` (комментарий файла).
    pub grenade_distance_factor: f32,

    /// Базовый урон взрыва.
    /// В файле `70` без точки, но загрузчик парсит как `f32` (модульный док). (`sub_531020` читает
    /// ещё соседний ключ `explosion_damage_factor` на `0x70FC44`, строки для которого файл не
    /// несёт: он вне структуры, а [`UnitInvLoad::unrecognized`] перечисляет только имена, реально
    /// ВИДЕННЫЕ в файле.)
    pub explosion_damage_base: f32,
    /// Кровь (`sub_546CC0`): гейт декали смерти `hit_blood_spot` — с ненулевым флагом обе
    /// человеческие стратегии гибели кладут под телом большое пятно крови
    /// (`crate::level::scene::GameScene::lay_corpse`). Файл несёт `1` (строка 38 из 39); тип как у
    /// остальных ключей группы (`sub_41B580`, прецедент `accuracy_fall_factor`).
    pub blood: f32,
}

impl UnitInv {
    /// `turn_angle_for_1mp * (π/360)` — константа, которую дизассемблер реально находит
    /// (`0x3C0EFA35`, встречается в бинаре ровно раз; `π/180` — ноль раз).
    /// Она ДЕЛИТ угол файла пополам: на `90.0` ответ `π/4` (45°), а не `π/2` (90°). Формулу и
    /// тесты, закрепляющие деление против путаницы с `π/180`, — в доке
    /// [`super::movepoints::turn_cost`].
    #[must_use]
    pub fn turn_threshold_radians(&self) -> f32 {
        self.turn_angle_for_1mp * (std::f32::consts::PI / 360.0)
    }
}

/// Что возвращает [`load`]: 33 типизированных поля плюс каждое имя строки, которое читатель видел,
/// но не типизирует — диагностика, не молчаливая потеря и не ошибка (модульный док).
#[derive(Debug, Clone, PartialEq)]
pub struct UnitInvLoad {
    pub inv: UnitInv,
    /// Имена строк вне полей [`UnitInv`], в порядке файла.
    /// На поставляемом файле непусто (6 строк: 5 пределов `*_max` и
    /// `all_visible_when_moves_unlimited`, точный список — корпусная проверка
    /// `tests/logic_movepoints.rs`); ПУСТОЙ список значил бы, что файл сжался до охвата модуля, а
    /// не что что-то сломалось.
    pub unrecognized: Vec<String>,
}

/// Почему [`load`] не смог выдать [`UnitInvLoad`].
#[derive(Debug, Clone, PartialEq)]
pub enum UnitInvError {
    Read {
        path: PathBuf,
        error: String,
    },
    /// Непустая строка не делится минимум на `name<TAB>value`.
    MalformedLine {
        line: usize,
        text: String,
    },
    /// Один из 32 обязательных ключей [`UnitInv`] вовсе не встретился в файле — жёсткая ошибка, а
    /// не выдуманное умолчание (модульный док).
    MissingKey {
        key: &'static str,
    },
    NotANumber {
        key: &'static str,
        value: String,
    },
}

impl fmt::Display for UnitInvError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnitInvError::Read { path, error } => {
                write!(formatter, "cannot read {}: {error}", path.display())
            }
            UnitInvError::MalformedLine { line, text } => {
                write!(
                    formatter,
                    "unit_inv.txt line {line}: malformed row {text:?}"
                )
            }
            UnitInvError::MissingKey { key } => {
                write!(formatter, "unit_inv.txt: missing required key {key:?}")
            }
            UnitInvError::NotANumber { key, value } => {
                write!(
                    formatter,
                    "unit_inv.txt: key {key:?} is not a number: {value:?}"
                )
            }
        }
    }
}

impl Error for UnitInvError {}

/// Прочитать и разобрать [`UNIT_INV_LOGICAL_PATH`] через оверлеи ресурсов — как
/// [`super::tables::load_logic_table`] для `Scripts/Logic/`: то же разрешение оверлеев, своя форма
/// файла.
pub fn load(assets: &Assets) -> Result<UnitInvLoad, UnitInvError> {
    let path = assets.asset(UNIT_INV_LOGICAL_PATH);
    let bytes = std::fs::read(&path).map_err(|error| UnitInvError::Read {
        path: path.clone(),
        error: error.to_string(),
    })?;
    build(&parse_rows(&bytes)?)
}

/// Делит декодированный файл на пары `(name, value)` в порядке файла, пропуская пустые строки (в
/// том числе хвостовую).
/// Колонка комментария читается (строка без значения всё равно ловится), но не хранится.
fn parse_rows(bytes: &[u8]) -> Result<Vec<(String, String)>, UnitInvError> {
    let text = decode_cp1251(bytes);
    let mut rows = Vec::new();
    // Файл целиком в CRLF (замер), но одиночный LF терпится — как `logic::table` для файла,
    // сохранённого в unix-стиле вручную.
    for (offset, raw_line) in text.split('\n').enumerate() {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.trim().is_empty() {
            continue;
        }
        let mut fields = line.splitn(3, '\t');
        // `splitn` над непустой строкой всегда даёт хотя бы один элемент.
        let name = fields.next().expect("non-empty line yields a first field");
        let Some(value) = fields.next() else {
            return Err(UnitInvError::MalformedLine {
                line: offset + 1,
                text: line.to_owned(),
            });
        };
        rows.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    Ok(rows)
}

/// Типизирует вывод [`parse_rows`] в [`UnitInvLoad`]; вынесено из [`load`], чтобы тест проверял
/// сопоставление полей и ошибки без диска.
fn build(rows: &[(String, String)]) -> Result<UnitInvLoad, UnitInvError> {
    let mut hex_cost_factor1 = None;
    let mut hex_cost_factor2 = None;
    let mut hex_cost_factor3 = None;
    let mut hex_cost_run_factor = None;
    let mut hex_cost_crouch_factor = None;
    let mut turn_angle_for_1mp = None;
    let mut mps_for_pose_change = None;
    let mut max_weight_factor = None;
    let mut mps_for_turn_strength_factor = None;
    let mut mps_for_turn_weight_factor = None;
    let mut movepoints_for_use = None;
    let mut movepoints_for_shipment = None;
    let mut movepoints_for_landing = None;
    let mut accuracy_common_factor = None;
    let mut accuracy_unit_factor = None;
    let mut accuracy_ammo_factor = None;
    let mut accuracy_distance_factor = None;
    let mut accuracy_distance_power = None;
    let mut accuracy_weapon_value = None;
    let mut accuracy_weapon_factor = None;
    let mut accuracy_sit_factor = None;
    let mut snapshot_accuracy_factor = None;
    let mut autoshot_accuracy_factor = None;
    let mut accuracy_fall_factor = None;
    let mut accuracy_min_scatter = None;
    let mut accuracy_max_scatter = None;
    let mut grenade_max_bounce = None;
    let mut grenade_throw_factor1 = None;
    let mut grenade_throw_factor2 = None;
    let mut grenade_throw_factor3 = None;
    let mut grenade_throw_factor4 = None;
    let mut grenade_accuracy_factor = None;
    let mut grenade_distance_factor = None;
    let mut explosion_damage_base = None;
    let mut damage_fall_off_factor = None;
    let mut blood = None;
    let mut unrecognized = Vec::new();

    for (name, value) in rows {
        // `number`/`integer` берут `&'static str` ключа для сообщения об ошибке, поэтому каждая
        // ветка называет свой литерал, а не заимствованное `name` (оно живёт лишь пока живы `rows`)
        // — заодно это исчерпывающий список «один литерал на известный ключ», который `match` и так
        // требует.
        match name.as_str() {
            "hex_cost_factor1" => hex_cost_factor1 = Some(number("hex_cost_factor1", value)?),
            "hex_cost_factor2" => hex_cost_factor2 = Some(number("hex_cost_factor2", value)?),
            "hex_cost_factor3" => hex_cost_factor3 = Some(number("hex_cost_factor3", value)?),
            "hex_cost_run_factor" => {
                hex_cost_run_factor = Some(number("hex_cost_run_factor", value)?);
            }
            "hex_cost_crouch_factor" => {
                hex_cost_crouch_factor = Some(number("hex_cost_crouch_factor", value)?);
            }
            "turn_angle_for_1mp" => turn_angle_for_1mp = Some(number("turn_angle_for_1mp", value)?),
            "mps_for_pose_change" => {
                mps_for_pose_change = Some(integer("mps_for_pose_change", value)?);
            }
            "max_weight_factor" => max_weight_factor = Some(number("max_weight_factor", value)?),
            "mps_for_turn_strength_factor" => {
                mps_for_turn_strength_factor = Some(number("mps_for_turn_strength_factor", value)?);
            }
            "mps_for_turn_weight_factor" => {
                mps_for_turn_weight_factor = Some(number("mps_for_turn_weight_factor", value)?);
            }
            "movepoints_for_use" => {
                movepoints_for_use = Some(integer("movepoints_for_use", value)?)
            }
            "movepoints_for_shipment" => {
                movepoints_for_shipment = Some(integer("movepoints_for_shipment", value)?);
            }
            "movepoints_for_landing" => {
                movepoints_for_landing = Some(integer("movepoints_for_landing", value)?);
            }
            "accuracy_common_factor" => {
                accuracy_common_factor = Some(number("accuracy_common_factor", value)?);
            }
            "accuracy_unit_factor" => {
                accuracy_unit_factor = Some(number("accuracy_unit_factor", value)?);
            }
            "accuracy_ammo_factor" => {
                accuracy_ammo_factor = Some(number("accuracy_ammo_factor", value)?);
            }
            "accuracy_distance_factor" => {
                accuracy_distance_factor = Some(number("accuracy_distance_factor", value)?);
            }
            "accuracy_distance_power" => {
                accuracy_distance_power = Some(number("accuracy_distance_power", value)?);
            }
            "accuracy_weapon_value" => {
                accuracy_weapon_value = Some(number("accuracy_weapon_value", value)?);
            }
            "accuracy_weapon_factor" => {
                accuracy_weapon_factor = Some(number("accuracy_weapon_factor", value)?);
            }
            "accuracy_sit_factor" => {
                accuracy_sit_factor = Some(number("accuracy_sit_factor", value)?);
            }
            "snapshot_accuracy_factor" => {
                snapshot_accuracy_factor = Some(number("snapshot_accuracy_factor", value)?);
            }
            "autoshot_accuracy_factor" => {
                autoshot_accuracy_factor = Some(number("autoshot_accuracy_factor", value)?);
            }
            "accuracy_fall_factor" => {
                accuracy_fall_factor = Some(number("accuracy_fall_factor", value)?);
            }
            "accuracy_min_scatter" => {
                accuracy_min_scatter = Some(number("accuracy_min_scatter", value)?);
            }
            "accuracy_max_scatter" => {
                accuracy_max_scatter = Some(number("accuracy_max_scatter", value)?);
            }
            "grenade_max_bounce" => {
                grenade_max_bounce = Some(integer("grenade_max_bounce", value)?);
            }
            "grenade_throw_factor1" => {
                grenade_throw_factor1 = Some(number("grenade_throw_factor1", value)?);
            }
            "grenade_throw_factor2" => {
                grenade_throw_factor2 = Some(number("grenade_throw_factor2", value)?);
            }
            "grenade_throw_factor3" => {
                grenade_throw_factor3 = Some(number("grenade_throw_factor3", value)?);
            }
            "grenade_throw_factor4" => {
                grenade_throw_factor4 = Some(number("grenade_throw_factor4", value)?);
            }
            "grenade_accuracy_factor" => {
                grenade_accuracy_factor = Some(number("grenade_accuracy_factor", value)?);
            }
            "grenade_distance_factor" => {
                grenade_distance_factor = Some(number("grenade_distance_factor", value)?);
            }
            "explosion_damage_base" => {
                explosion_damage_base = Some(number("explosion_damage_base", value)?);
            }
            // Распознан, чтобы оверлей данных МОГ его переопределить; в шипнутом файле его нет,
            // поэтому это единственный ключ с восстановленным умолчанием образа, а не `MissingKey`.
            "damage_fall_off_factor" => {
                damage_fall_off_factor = Some(number("damage_fall_off_factor", value)?);
            }
            // Кровь: гейт декали смерти (`sub_546CC0`); шипнутая строка `blood 1`.
            "blood" => blood = Some(number("blood", value)?),
            _ => unrecognized.push(name.clone()),
        }
    }

    let inv = UnitInv {
        hex_cost_factor1: require(hex_cost_factor1, "hex_cost_factor1")?,
        hex_cost_factor2: require(hex_cost_factor2, "hex_cost_factor2")?,
        hex_cost_factor3: require(hex_cost_factor3, "hex_cost_factor3")?,
        hex_cost_run_factor: require(hex_cost_run_factor, "hex_cost_run_factor")?,
        hex_cost_crouch_factor: require(hex_cost_crouch_factor, "hex_cost_crouch_factor")?,
        turn_angle_for_1mp: require(turn_angle_for_1mp, "turn_angle_for_1mp")?,
        mps_for_pose_change: require(mps_for_pose_change, "mps_for_pose_change")?,
        max_weight_factor: require(max_weight_factor, "max_weight_factor")?,
        mps_for_turn_strength_factor: require(
            mps_for_turn_strength_factor,
            "mps_for_turn_strength_factor",
        )?,
        mps_for_turn_weight_factor: require(
            mps_for_turn_weight_factor,
            "mps_for_turn_weight_factor",
        )?,
        movepoints_for_use: require(movepoints_for_use, "movepoints_for_use")?,
        // Распознаны, чтобы оверлей данных МОГ их переопределить; в шипнутом файле их нет, поэтому
        // откат на нули BSS оригинала (доки полей), а не `MissingKey`.
        movepoints_for_shipment: movepoints_for_shipment.unwrap_or(MOVEPOINTS_FOR_SHIPMENT_DEFAULT),
        movepoints_for_landing: movepoints_for_landing.unwrap_or(MOVEPOINTS_FOR_LANDING_DEFAULT),
        accuracy_common_factor: require(accuracy_common_factor, "accuracy_common_factor")?,
        accuracy_unit_factor: require(accuracy_unit_factor, "accuracy_unit_factor")?,
        accuracy_ammo_factor: require(accuracy_ammo_factor, "accuracy_ammo_factor")?,
        accuracy_distance_factor: require(accuracy_distance_factor, "accuracy_distance_factor")?,
        accuracy_distance_power: require(accuracy_distance_power, "accuracy_distance_power")?,
        accuracy_weapon_value: require(accuracy_weapon_value, "accuracy_weapon_value")?,
        accuracy_weapon_factor: require(accuracy_weapon_factor, "accuracy_weapon_factor")?,
        accuracy_sit_factor: require(accuracy_sit_factor, "accuracy_sit_factor")?,
        snapshot_accuracy_factor: require(snapshot_accuracy_factor, "snapshot_accuracy_factor")?,
        autoshot_accuracy_factor: require(autoshot_accuracy_factor, "autoshot_accuracy_factor")?,
        accuracy_fall_factor: require(accuracy_fall_factor, "accuracy_fall_factor")?,
        accuracy_min_scatter: require(accuracy_min_scatter, "accuracy_min_scatter")?,
        accuracy_max_scatter: require(accuracy_max_scatter, "accuracy_max_scatter")?,
        grenade_max_bounce: require(grenade_max_bounce, "grenade_max_bounce")?,
        grenade_throw_factor1: require(grenade_throw_factor1, "grenade_throw_factor1")?,
        grenade_throw_factor2: require(grenade_throw_factor2, "grenade_throw_factor2")?,
        grenade_throw_factor3: require(grenade_throw_factor3, "grenade_throw_factor3")?,
        grenade_throw_factor4: require(grenade_throw_factor4, "grenade_throw_factor4")?,
        grenade_accuracy_factor: require(grenade_accuracy_factor, "grenade_accuracy_factor")?,
        grenade_distance_factor: require(grenade_distance_factor, "grenade_distance_factor")?,
        explosion_damage_base: require(explosion_damage_base, "explosion_damage_base")?,
        damage_fall_off_factor: damage_fall_off_factor.unwrap_or(DAMAGE_FALL_OFF_FACTOR_DEFAULT),
        blood: require(blood, "blood")?,
    };
    Ok(UnitInvLoad { inv, unrecognized })
}

fn require<T>(value: Option<T>, key: &'static str) -> Result<T, UnitInvError> {
    value.ok_or(UnitInvError::MissingKey { key })
}

fn number(key: &'static str, value: &str) -> Result<f32, UnitInvError> {
    value.parse().map_err(|_| UnitInvError::NotANumber {
        key,
        value: value.to_owned(),
    })
}

fn integer(key: &'static str, value: &str) -> Result<i32, UnitInvError> {
    value.parse().map_err(|_| UnitInvError::NotANumber {
        key,
        value: value.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 39 непустых строк поставляемого файла в порядке и со значениями файла (замер по
    /// `Scripts/pol/unit_inv.txt`) плюс хвостовая пустая строка — синтетическая фикстура (тесту не
    /// нужен диск) с теми же байтами `name\tvalue`; заодно запись полной формы 39 строк.
    const FIXTURE: &str = "\
dexterity_max\t100\tcomment\r\n\
strength+dexterity_max\t190\tcomment\r\n\
strength+wisdom_max\t220\tcomment\r\n\
strength+accuracy_max\t190\tcomment\r\n\
accuracy+drive_max\t250\tcomment\r\n\
turn_angle_for_1mp\t90.0\tcomment\r\n\
mps_for_pose_change\t7\tcomment\r\n\
hex_cost_factor1\t10.0\r\n\
hex_cost_factor2\t1.2\tcomment\r\n\
hex_cost_factor3\t100.0\r\n\
hex_cost_run_factor\t1.31\tcomment\r\n\
hex_cost_crouch_factor\t2.0\tcomment\r\n\
max_weight_factor\t2.5\tcomment\r\n\
mps_for_turn_strength_factor\t1.5\tcomment\r\n\
mps_for_turn_weight_factor\t1.1\r\n\
accuracy_distance_factor\t1.0\tcomment\r\n\
accuracy_common_factor\t1.0\r\n\
accuracy_unit_factor\t1.2\r\n\
accuracy_ammo_factor\t1.0\r\n\
accuracy_distance_power\t1.1\r\n\
accuracy_weapon_value\t1.01\r\n\
accuracy_weapon_factor\t100.0\r\n\
accuracy_sit_factor\t0.25\tcomment\r\n\
snapshot_accuracy_factor\t2.0\tcomment\r\n\
autoshot_accuracy_factor\t2.5\tcomment\r\n\
accuracy_fall_factor\t1\tcomment\r\n\
grenade_max_bounce\t1\tcomment\r\n\
grenade_throw_factor1\t7\tcomment\r\n\
grenade_throw_factor2\t0.07\r\n\
grenade_throw_factor3\t10\r\n\
grenade_throw_factor4\t10\r\n\
grenade_accuracy_factor\t90\tcomment\r\n\
grenade_distance_factor\t3.3\tcomment\r\n\
accuracy_min_scatter\t0.3\r\n\
accuracy_max_scatter\t0.6\r\n\
movepoints_for_use\t3\r\n\
explosion_damage_base\t70\r\n\
blood\t1\r\n\
all_visible_when_moves_unlimited\t1\r\n\
\r\n";

    fn fixture_load() -> UnitInvLoad {
        build(&parse_rows(FIXTURE.as_bytes()).expect("parse")).expect("build")
    }

    #[test]
    fn all_eleven_movement_keys_read_the_documented_values() {
        let load = fixture_load();
        assert_eq!(load.inv.hex_cost_factor1, 10.0);
        assert_eq!(load.inv.hex_cost_factor2, 1.2);
        assert_eq!(load.inv.hex_cost_factor3, 100.0);
        assert_eq!(load.inv.hex_cost_run_factor, 1.31);
        assert_eq!(load.inv.hex_cost_crouch_factor, 2.0);
        assert_eq!(load.inv.turn_angle_for_1mp, 90.0);
        assert_eq!(load.inv.mps_for_pose_change, 7);
        assert_eq!(load.inv.max_weight_factor, 2.5);
        assert_eq!(load.inv.mps_for_turn_strength_factor, 1.5);
        assert_eq!(load.inv.mps_for_turn_weight_factor, 1.1);
        assert_eq!(load.inv.movepoints_for_use, 3);
    }

    /// 21 ключ точности/гранат/взрыва, доказанные сырыми (без преобразования) полным
    /// дизассемблированием (модульный док).
    /// `grenade_max_bounce` — единственный `i32`; остальные `f32`, включая четыре без десятичной
    /// точки в файле.
    #[test]
    fn all_twenty_one_combat_math_keys_read_the_documented_values() {
        let load = fixture_load();
        assert_eq!(load.inv.accuracy_common_factor, 1.0);
        assert_eq!(load.inv.accuracy_unit_factor, 1.2);
        assert_eq!(load.inv.accuracy_ammo_factor, 1.0);
        assert_eq!(load.inv.accuracy_distance_factor, 1.0);
        assert_eq!(load.inv.accuracy_distance_power, 1.1);
        assert_eq!(load.inv.accuracy_weapon_value, 1.01);
        assert_eq!(load.inv.accuracy_weapon_factor, 100.0);
        assert_eq!(load.inv.accuracy_sit_factor, 0.25);
        assert_eq!(load.inv.snapshot_accuracy_factor, 2.0);
        assert_eq!(load.inv.autoshot_accuracy_factor, 2.5);
        assert_eq!(load.inv.accuracy_fall_factor, 1.0);
        assert_eq!(load.inv.accuracy_min_scatter, 0.3);
        assert_eq!(load.inv.accuracy_max_scatter, 0.6);
        assert_eq!(load.inv.grenade_max_bounce, 1);
        assert_eq!(load.inv.grenade_throw_factor1, 7.0);
        assert_eq!(load.inv.grenade_throw_factor2, 0.07);
        assert_eq!(load.inv.grenade_throw_factor3, 10.0);
        assert_eq!(load.inv.grenade_throw_factor4, 10.0);
        assert_eq!(load.inv.grenade_accuracy_factor, 90.0);
        assert_eq!(load.inv.grenade_distance_factor, 3.3);
        assert_eq!(load.inv.explosion_damage_base, 70.0);
    }

    /// Единственный ключ с восстановленным умолчанием образа: его нет в 39 строках, и загрузка
    /// реального файла обязана дать `10.0`, а не упасть.
    #[test]
    fn damage_fall_off_factor_defaults_to_the_images_own_ten() {
        let load = fixture_load();
        assert_eq!(load.inv.damage_fall_off_factor, 10.0);
        assert_eq!(
            load.inv.damage_fall_off_factor,
            DAMAGE_FALL_OFF_FACTOR_DEFAULT
        );
        // ...а оверлей данных, несущий строку, побеждает умолчание.
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("damage_fall_off_factor".to_owned(), "4.5".to_owned()));
        assert_eq!(build(&rows).expect("build").inv.damage_fall_off_factor, 4.5);
    }

    #[test]
    fn turn_threshold_radians_halves_ninety_degrees_to_pi_over_four() {
        let load = fixture_load();
        let threshold = load.inv.turn_threshold_radians();
        assert!(
            (threshold - std::f32::consts::FRAC_PI_4).abs() < 1e-6,
            "90.0 * (pi/360) must be pi/4 (45 degrees), got {threshold}"
        );
        // Путаница, которую тест ловит: `π/180` дал бы `π/2` (90°).
        assert!(
            (threshold - std::f32::consts::FRAC_PI_2).abs() > 1e-3,
            "threshold must NOT equal pi/180's result (pi/2)"
        );
    }

    // цены посадки/высадки (`dword_703F4C`/`dword_703F50`)

    /// ⛔ КРАСНЕЕТ на реализации, где отсутствие ключа — `MissingKey`: оба глобала оригинала в BSS,
    /// лоадер на шипнутых данных их не пишет — игра работает с нулями, посадка/высадка бесплатны.
    #[test]
    fn the_shipment_and_landing_prices_default_to_zero_when_the_rows_are_absent() {
        // Фикстура — точная копия шипнутого файла: обоих ключей в нём нет.
        let load = fixture_load();
        assert_eq!(
            load.inv.movepoints_for_shipment,
            MOVEPOINTS_FOR_SHIPMENT_DEFAULT
        );
        assert_eq!(
            load.inv.movepoints_for_landing,
            MOVEPOINTS_FOR_LANDING_DEFAULT
        );
        assert_eq!(load.inv.movepoints_for_shipment, 0);
        assert_eq!(load.inv.movepoints_for_landing, 0);
    }

    /// ⛔ КРАСНЕЕТ на реализации, где ключ не читается вовсе (диагностика «ключа нет в данных КДР»
    /// должна разрешаться ОВЕРЛЕЕМ данных, а не игнором в коде): строка файла обязана доехать до
    /// поля.
    #[test]
    fn the_shipment_and_landing_rows_are_read_when_an_overlay_ships_them() {
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("movepoints_for_shipment".to_owned(), "5".to_owned()));
        rows.push(("movepoints_for_landing".to_owned(), "4".to_owned()));
        let load = build(&rows).expect("build");
        assert_eq!(load.inv.movepoints_for_shipment, 5);
        assert_eq!(load.inv.movepoints_for_landing, 4);
    }

    #[test]
    fn a_row_outside_the_known_thirty_two_is_diagnosed_not_dropped_silently() {
        let load = fixture_load();
        assert_eq!(
            load.unrecognized,
            [
                "dexterity_max",
                "strength+dexterity_max",
                "strength+wisdom_max",
                "strength+accuracy_max",
                "accuracy+drive_max",
                "all_visible_when_moves_unlimited",
            ]
        );
    }

    /// Кровь: ключ `blood` ТИПИЗОВАН (гейт декали смерти `sub_546CC0`), шипнутое `1` доезжает до
    /// поля; оверлей может его перекрыть.
    #[test]
    fn the_blood_flag_reads_the_shipped_one_and_takes_an_overlay() {
        let load = fixture_load();
        assert_eq!(load.inv.blood, 1.0);
        let mut rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        rows.push(("blood".to_owned(), "0".to_owned()));
        assert_eq!(build(&rows).expect("build").inv.blood, 0.0);
    }

    #[test]
    fn a_missing_required_key_is_a_hard_error() {
        let rows = parse_rows(b"hex_cost_factor1\t10.0\r\n").expect("parse");
        let error = build(&rows).unwrap_err();
        assert_eq!(
            error,
            UnitInvError::MissingKey {
                key: "hex_cost_factor2"
            }
        );
    }

    #[test]
    fn a_line_with_no_value_column_is_malformed() {
        let error = parse_rows(b"hex_cost_factor1\r\n").unwrap_err();
        assert_eq!(
            error,
            UnitInvError::MalformedLine {
                line: 1,
                text: "hex_cost_factor1".to_owned()
            }
        );
    }

    #[test]
    fn a_non_numeric_value_is_reported_by_key_and_value() {
        let rows = vec![("hex_cost_factor1".to_owned(), "not_a_number".to_owned())];
        let error = build(&rows).unwrap_err();
        assert_eq!(
            error,
            UnitInvError::NotANumber {
                key: "hex_cost_factor1",
                value: "not_a_number".to_owned()
            }
        );
    }

    #[test]
    fn blank_lines_including_a_trailing_one_are_not_rows() {
        let rows = parse_rows(FIXTURE.as_bytes()).expect("parse");
        // 39 строк данных в фикстуре (полное число строк поставляемого файла); хвостовая пустая
        // строка ничего не вносит.
        assert_eq!(rows.len(), 39);
    }
}
