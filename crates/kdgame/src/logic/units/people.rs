//! `Logic/people.txt` и `Logic/tech.txt` — каталог всего, что может быть на карте: статы, скин,
//! набор анимаций и кости, на которые вешаются бой и камера.
//!
//! # Измеренные формы
//!
//! `people.txt` — **166** записей (36 столбцов), `tech.txt` — **59** (46 столбцов); совпадает с
//! `SHIPPED_SHAPES` в `tests/logic_tables.rs`. `people.txt` — солдаты, гражданские, игрок и
//! несколько безстатных заглушек-реквизитов (`speaker` — громкоговоритель со здоровьем 1).
//! `tech.txt` — что движется без скелета статов: турели, дроны, машины, автобусы, ворота.
//!
//! # У `tech.txt` нет столбца `animations`: его `skin` И ЕСТЬ соединение
//!
//! Строка `people.txt` несёт `animations` (файл `species/*.txt`) и `skin` (имя `.SKIN`). Строка
//! `tech.txt` — только `skin`, и **эта ячейка — ключ в столбец `vehicle name`**
//! `Scripts/species/vehicle.txt`, строка которого даёт И имя `.SKIN` (столбец `Skin`), И семь ячеек
//! действий. **Какая ячейка ключ, доказывают ДАННЫЕ, а не дизассемблер.** `sub_444980`, загрузчик
//! записи `tech.txt`, открывает один файл (`unk_70C3D0` = `"scripts/species/vehicle.txt"` из
//! `sub_67A380`), ищет строку `sub_4B7560`, идёт по столбцам 2..8 через `sub_447200` (`Lazy`,
//! `Stay`, `Hurt`, `Walk`, `Turn`, `Shoot`, `Shoot Recoil`) и строит путь скина из столбца 1 под
//! `animations/skins/vehicles/` (`unk_70C3C4`), не `characters/`. Но искомая строка — параметр
//! функции по значению, а на месте вызова (`sub_446100`) Hex-Rays печатает `sub_444980(this, v17,
//! v18, v19)` со строкой из другой локали: псевдокод **не отличает** `sys_name` от ячейки `skin`.
//! Решает корпус: по `skin` **59 из 59** строк попадают в `vehicle name`; по `sys_name` — только
//! **15 из 59**.
//!
//! ```text
//! tech.txt[skin] -> species/vehicle.txt["vehicle name"] -> ["Skin"]      -> .SKIN
//!                                                       -> Lazy/Stay/... -> .SKEL
//! ```
//!
//! **Все 59** попадают в ключ байт в байт (свёртка регистра не нужна), используя **41 различную**
//! из 55 строк `vehicle.txt` (остальные 14 — `police_car`, `dron`, `sport_fire`, … — наборы
//! анимаций, которых ничто не спавнит), и **все 59** значений `Skin` разрешаются в файл под
//! `Animations/Skins/vehicles/`. Соединение — [`PeopleTables::vehicles`]. Чтение `tech.skin` как
//! имени файла давало 8 «пропавших» скинов и 3 молча НЕВЕРНЫЕ модели (`mini_bus` → `mini_bus.SKIN`,
//! 73 вершины, вместо `minibus.SKIN`, 226). Гейт на ПРОИЗВОДСТВЕННЫЙ путь —
//! `tests/level_character.rs::a_placed_tech_body_draws_the_model_its_species_row_names`.
//!
//! # Зачем модуль: перекрёстные проверки
//!
//! Каждое поле, называющее другой ассет, проверяется корпусным гейтом (`tests/logic_people.rs`):
//! * `animations` (только people) — файл `Scripts/species/*.txt`, читает
//!   [`crate::model::species::Species::parse`];
//! * `skin`/`Suit1..4`/`Scuba` (people) и `skin` (tech) — файл `.SKIN`
//!   ([`crate::model::skn2::Skin::parse`]);
//! * `shot_bone` (через запятую — [`PersonInfo::shot_bones`]/[`TechInfo::shot_bones`]) и
//!   `view_bone` — кости из имён костей СОБСТВЕННОГО скина (`Skin::bone_names`) — вся причина, по
//!   которой три читателя живут вместе;
//! * `description` (оба) считалось ключом `str_res.txt`; **локализационный рекон это опроверг**:
//!   текст берётся из `people.<sys_name>.description` в `Scripts/pol/locale2.txt`, колонку таблицы
//!   потребители не открывают. Колонка `-` во всех 225 строках; сверка с `str_res.txt` — проверка
//!   «ячейка не заполнена», а не свидетельство смысла.
//!
//! Проверки сравнивают имена **без учёта регистра**: оригинал стоит на регистронезависимой ФС, а
//! ассет-слой порта следует (`data::normalize_logical`, как `tests/model_species.rs` для
//! клипов `.SKEL`); побайтовое сравнение сочло бы `MechanicBot_lazy_01.SKEL` битой ссылкой.
//!
//! # Гниль данных, которую надо знать до гейта
//!
//! * **`description` — `-` во всех 166 строках `people.txt`** и пусто/`-` во всех 59 `tech.txt`.
//!   Хранится как `Option<String>` (не `""`), чтобы сверяющий с `str_res.txt` видел «не заполнено»,
//!   а не «заполнено пустым».
//! * **Базовые имена скинов совпадают** между `Characters/` и `items/weapons/` у `beyker`, `jack`,
//!   `stream`: скин персонажа И постороннего оружейного реквизита с тем же `sys_name` (все три —
//!   строки `people.txt`, ссылающиеся на себя). Резолвер по базовому имени берёт первый найденный
//!   файл, поэтому гейт предпочитает путь под `Characters/`, а не произвольный порядок обхода.
//! * **«В собственном скине есть эта кость» падает у 7 из 499 ссылок `people.txt`** (`spacemarine`,
//!   `speaker`, `roby_soul` — 1 + 3 + 3) и у 22 из 106 `tech.txt` (частично потому что `skin`
//!   строки не существует — ниже). **Каждый из 29 провалов — настоящее имя кости, найденное ГДЕ-ТО
//!   в корпусе `.SKIN`**: `space_marine.SKIN` называет кость торса `Bip01 Spine3`, а не `Bip01
//!   Spine2` (строка `spacemarine`), `speaker.SKIN` — двухкостный реквизит (`health = 1`, не
//!   стреляет) без `Bip01 Spine2`/`Bip01 Head`. Воспроизведено, не «исправлено».
//! * **8 различных скинов `tech.txt` не существуют как `.SKIN` ни в каком регистре** —
//!   `city_car_1`.. `city_car_4`, `city_bus_2`, `gate`, `spaceship`, `walking_death` (16 из 59
//!   строк). Строки `city_bus_01` разрешаются в `bus2.SKIN`, а каждая `city_bus_02*` просит
//!   `city_bus_2`, которого не поставляли.
//!
//! # Составные ячейки урона `tech.txt`
//!
//! В отличие от `weapons.txt`/`ammunition.txt`/`grenades.txt` (`logic/items.rs`), делящих величину
//! и [`DamageType`] на два столбца, `tech.txt` кладёт оба в ОДНУ ячейку — `"80,strike"` — для
//! `basic_damage`, `additional_damage`, `death_damage`. `basic_damage` и `additional_damage` при
//! отсутствии вторичного урона пишут голый `none` (без запятой); `death_damage` — никогда.
//! `TechDamage::parse` берёт обе формы.
//!
//! # `sight_radius`/`sight_angle` остаются `i32` — конверсия единиц на ВЫЗЫВАЮЩЕМ
//!
//! Оба столбца (`people.txt` 12/13 из 36, `tech.txt` 29/30 из 46) — точные целые во всех строках,
//! поэтому простой [`i32`]. **Но на рантайме ни то ни другое нельзя брать КАК хранимое целое**:
//! `sight_angle` — ПОЛНАЯ ширина конуса в ГРАДУСАХ (`sub_5193A0`, `crate::logic::vision`), нужен
//! `cos(sight_angle.to_radians() * 0.5)`; `sight_radius` — расстояние в мировых единицах, равное
//! числу гексов лишь потому, что шаг гекса в каждом `.grid` равен `1.0` (`logic::hex`). Конверсию
//! делает [`crate::logic::vision::Spectator::new`]; читающий поле в обход `Spectator` не должен её
//! пропускать.

use serde::{Deserialize, Serialize};

use crate::data::locale2::Locale2;
use crate::data::table::{Row, Table, TableError, TableErrorKind};
use crate::data::tables::{load_logic_table, LogicError};
use crate::data::Assets;
use crate::logic::items::DamageType;
use crate::logic::items::{ItemCommon, WeaponInfo};
use crate::logic::trade::TraderTable;
use crate::model::species::VehicleAnim;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Файл `Scripts/species/` с формой техники/роботов (строка на машину, столбцы — действия напрямую,
/// `crate::model::species`). **Ровно один файл, потому что оригинал открывает ровно один**:
/// `sub_444980` (`0x444980`) разрешает один глобал пути `unk_70C3D0`, которому `sub_67A380`
/// (`0x67A380`) даёт литерал `"scripts/species/vehicle.txt"`; второго `open` нет. Список из двух (с
/// `datavz/Scripts/species/small_rat.txt`) был ошибочен обеими половинами: 59 строк `tech.txt`
/// называют только **41 различный** ключ из 55 (14 не упомянуты никем), а **`small_rat` не
/// упоминает никто** — лишний файл добавил строку, до которой загрузчик не дойдёт. Следствие:
/// [`PeopleTables::vehicles`] держит 55 записей. Сам файл — не мёртвые данные: корпусный гейт
/// `crate::model::species` разбирает все 37 `species/*.txt`; только СОЕДИНЕНИЕ `tech.txt` его не
/// смотрит.
pub const VEHICLE_SPECIES_FILES: [&str; 1] = ["Scripts/species/vehicle.txt"];

/// Столбец `type` `people.txt`: ровно эти четыре написания во всех 166 строках.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PersonRole {
    Hero,
    Antihero,
    Civilian,
    Enemy,
    /// Написание вне данных — хранится, а не ошибка, чтобы модовая строка читалась (как
    /// [`DamageType::Unknown`]).
    Unknown,
}

impl PersonRole {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "hero" => PersonRole::Hero,
            "antihero" => PersonRole::Antihero,
            "civilian" => PersonRole::Civilian,
            "enemy" => PersonRole::Enemy,
            _ => PersonRole::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PersonInfo {
    pub sys_name: String,
    /// Отображаемое имя. ⚠️ После [`PeopleTables::load`] это `people.<sys_name>.name` из
    /// `Scripts/pol/locale2.txt`, а не собственный столбец таблицы — [`PeopleTables::localize`].
    pub name: String,
    pub role: PersonRole,
    pub health: i32,
    pub strength: i32,
    pub dexterity: i32,
    pub reaction: i32,
    pub accuracy: i32,
    pub morale: i32,
    pub wisdom: i32,
    pub mechanics: i32,
    pub sight_radius: i32,
    pub sight_angle: i32,
    pub experience: i32,
    pub flame_res: i32,
    pub electric_res: i32,
    pub shock_res: i32,
    pub base_levelup: i32,
    pub levelup_rise: i32,
    pub fibre: f32,
    /// Имя фракции (`army`, `player`, `syndicate`, …) — 10 различных значений; простой текст,
    /// отношения фракций модуль не интерпретирует.
    pub force: String,
    /// Ключ `str_res.txt`. `-` во всех 166 строках (измерено) — док модуля.
    /// `Option<String>`, а не `""`: сверяющий с `str_res.txt` отличает «не заполнено» от «заполнено
    /// пустым».
    pub description: Option<String>,
    /// Ссылка `Scripts/species/*.txt` (например `scripts/species/armyuser.txt`), читает
    /// [`crate::model::species::Species::parse`].
    /// В данных не пуста.
    pub animations: String,
    pub skin: String,
    /// `Suit1`..`Suit4` по порядку.
    pub suits: [String; 4],
    /// `-`/пусто у 2 из 166 строк (`tony`, `oilrill` — герои без скафандра).
    pub scuba: Option<String>,
    pub danger_points: i32,
    /// `shot_bone` — список через запятую: обычно 2 записи (`Bip01 Spine2,Bip01 Head`, 164 из 166),
    /// но `rg` (дроид) — 3 (`Bone06,Bone07,Bone09`). Список ТОЛЬКО по запятой и намеренно НЕ
    /// токенайзер ячеек клипов (`crate::model::species` `CLIP_CELL_DELIMITERS`, режет и по
    /// пробелу/точке/`;`/табу): имя кости содержит пробел, резка порвала бы `Bip01 Spine2` на две
    /// кости, которых нет ни в одном скине.
    pub shot_bones: Vec<String>,
    /// В данных не пусто (в отличие от `tech.txt`, см. [`TechInfo::view_bone`]).
    pub view_bone: String,
    pub rank: i32,
    pub cannot_dismiss: bool,
    pub can_swap: bool,
    pub can_use_scuba: bool,
    /// Доля полного урона, которую `AssaultHexComparator` требует сохранить в клетке (`person+0x1A0`).
    /// Необязательная колонка `ai_min_damage` в процентах, `× f32(0.01)` — [`read_ai_columns`].
    /// Ни в одной поставке колонки нет: у всех `0.5`.
    pub ai_min_damage: f32,
    /// Минимальный шанс попадания в процентах для годной позиции (`person+0x1A4`), колонка
    /// `ai_min_accuracy` — [`read_ai_columns`]. В поставках колонки нет: у всех `70`.
    pub ai_min_accuracy: i32,
}

/// Умолчание `person+0x1A0` до масштаба: `{ДИЗ 0x5195CF mov dword ptr [ebx+0x1a0], 0x42480000}` = `50.0f`.
pub const AI_MIN_DAMAGE_PERCENT_DEFAULT: f32 = 50.0;

/// Умолчание `person+0x1A4`: `{ДИЗ 0x5195D9 mov dword ptr [ebx+0x1a4], 0x46}` = `70`. Сравнение в
/// `sub_5B6130` целочисленное: `sub_527930(...) < ai[+420] → позиция негодна`.
pub const AI_MIN_ACCURACY_DEFAULT: i32 = 70;

/// Колонки `ai_min_damage`/`ai_min_accuracy` строки `people.txt` → (`ai_min_damage` как доля,
/// `ai_min_accuracy`).
///
/// `sub_51B8D0` ищет оба столбца по имени (`dword_703144` — `ai_min_damage`, `dword_70314C` —
/// `ai_min_accuracy`), `sub_5193A0` читает строку:
///
/// ```text
/// 0x519B56  mov ecx, [0x703144]   ; столбец ai_min_damage
/// 0x519B5E  je  0x519BAB          ; нет столбца — поле остаётся 50.0
/// ...       >> float (0x681844) в [ebx+0x1A0]
/// 0x519BA5  mov ecx, [0x703144]   ; снова столбец ai_min_DAMAGE
/// 0x519BAB  cmp [0x70314C], 0     ; есть ли столбец ai_min_accuracy
/// 0x519BB4  mov ecx, [ecx]        ; ...но таблица и
/// 0x519BB6  mov eax, [0x703148]   ; номер столбца — от ai_min_damage
/// ...       >> int (0x68195C) в [ebx+0x1A4]
/// 0x51A5BF  movss xmm0, [edi+0x1A0]
/// 0x51A5C7  mulss xmm0, [0x6822EC]  ; × f32(0.01), безусловно
/// ```
///
/// То есть `ai_min_accuracy` оригинал берёт из ЯЧЕЙКИ `ai_min_damage` (ошибка копирования в движке;
/// переносится как есть). Неудачное чтение потока оставляет поле прежним. Столбец `ai_min_accuracy`
/// без `ai_min_damage` у оригинала разыменовал бы ноль (`ecx = 0` на `0x519BB4`) — у порта
/// остаётся умолчание {ВЫВ отступление: падение не переносим}.
#[must_use]
pub fn read_ai_columns(row: &Row<'_>) -> (f32, i32) {
    let mut damage_percent = AI_MIN_DAMAGE_PERCENT_DEFAULT;
    let mut accuracy = AI_MIN_ACCURACY_DEFAULT;
    let has_damage_column = row.get("ai_min_damage").is_some();
    if has_damage_column {
        if let Some(value) = row.stream_f32_if_read("ai_min_damage") {
            damage_percent = value;
        }
        if row.get("ai_min_accuracy").is_some() {
            if let Some(value) = row.stream_i32_if_read("ai_min_damage") {
                accuracy = value;
            }
        }
    }
    // `{ДИЗ 0x6822EC}` = `0a d7 23 3c` = `f32(0.01)`.
    (damage_percent * 0.01_f32, accuracy)
}

/// Столбец `size` `tech.txt`: ровно эти четыре написания во всех 59 строках.
///
/// # Он решает, на скольких КЛЕТКАХ стоит машина, и нумерация не порядковая
///
/// `sub_513780` — парсер столбца: **`tiny` → 0, `huge` → 1, `small` → 2, `large` → 3** (иначе
/// `CasusImprovisus`; данные не гоняют). `sub_55B580`, штампующий жильца в таблицу клеток, читает
/// код как `if (code != 0) { first ring; if (code != 2) { second ring } }`: `huge` и `large`, чьи
/// коды обрамляют `small`, получают ОБА кольца, `small` — одно. Порядок `tiny/small/large/huge`
/// против `0/1/2/3` дал бы трём из четырёх неверный след, поэтому [`TechSize::occupied_rings`] идёт
/// через коды. У тела `people.txt` столбца размера нет: ветка человека визитора (`sub_55D1E0`) поле
/// не пишет, `sub_55B580` не зовётся — **человек занимает ровно одну клетку** (рекон `0x55D210`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TechSize {
    Tiny,
    Small,
    Large,
    Huge,
    /// Написание вне данных.
    #[default]
    Unknown,
}

impl TechSize {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "tiny" => TechSize::Tiny,
            "small" => TechSize::Small,
            "large" => TechSize::Large,
            "huge" => TechSize::Huge,
            _ => TechSize::Unknown,
        }
    }

    /// Собственный код `sub_513780` для этого слова — число, которое сущность отдаёт визитору
    /// занятости клеток, а не порядок размеров.
    /// `None` для [`TechSize::Unknown`], которого движок породить не может (бросает исключение
    /// вместо кода).
    #[must_use]
    pub fn code(self) -> Option<i32> {
        match self {
            TechSize::Tiny => Some(0),
            TechSize::Huge => Some(1),
            TechSize::Small => Some(2),
            TechSize::Large => Some(3),
            TechSize::Unknown => None,
        }
    }

    /// Сколько колец клеток вокруг центра занимает машина — два вложенных теста `sub_55B580` по
    /// [`TechSize::code`]: **1 / 7 / 19** клеток для `tiny` / `small` / `huge`-и-`large` (вход для
    /// [`crate::logic::hex::footprint`]). [`TechSize::Unknown`] даёт `0`: у движка такого случая
    /// нет (неразбираемое `size` обрывает строку); наименее навязчивый ответ порта, не
    /// восстановленное правило.
    #[must_use]
    pub fn occupied_rings(self) -> usize {
        match self.code() {
            Some(0) | None => 0,
            Some(2) => 1,
            Some(_) => 2,
        }
    }
}

/// Столбец `type` `tech.txt`: ровно эти два написания во всех 59 строках.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TechKind {
    Robot,
    Tech,
    /// Написание вне данных.
    #[default]
    Unknown,
}

impl TechKind {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value.trim() {
            "robot" => TechKind::Robot,
            "tech" => TechKind::Tech,
            _ => TechKind::Unknown,
        }
    }
}

/// Одна составная ячейка `"amount,type"` урона `tech.txt` (почему отличается от двухстолбцовой
/// конвенции `logic/items.rs` — док модуля).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TechDamage {
    pub amount: i32,
    pub damage_type: DamageType,
}

impl TechDamage {
    /// Берёт обе формы корпуса: голый литерал `none` (без запятой, `amount = 0`, `damage_type =
    /// None`; у `basic_damage`/`additional_damage`, у `death_damage` никогда) или
    /// `"<amount>,<type>"`.
    fn parse(row: &Row<'_>, column: &'static str) -> Result<Self, TableError> {
        let raw = row.required(column)?.trim();
        if raw.eq_ignore_ascii_case("none") {
            return Ok(TechDamage {
                amount: 0,
                damage_type: DamageType::None,
            });
        }
        let Some((amount_text, type_text)) = raw.split_once(',') else {
            return Err(malformed(row, column, raw));
        };
        let amount = amount_text
            .trim()
            .parse()
            .map_err(|_| malformed(row, column, raw))?;
        Ok(TechDamage {
            amount,
            damage_type: DamageType::parse(type_text),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TechInfo {
    pub sys_name: String,
    /// Отображаемое имя. ⚠️ После [`PeopleTables::load`] это `tech.<sys_name>.name` из
    /// `Scripts/pol/locale2.txt`, а не столбец таблицы — [`PeopleTables::localize`].
    pub name: String,
    pub size: TechSize,
    pub kind: TechKind,
    pub movepoints: i32,
    pub basic_damage: TechDamage,
    pub additional_damage: TechDamage,
    pub death_damage: TechDamage,
    pub death_radius: f32,
    pub death_effect: String,
    pub range: f32,
    pub radius: f32,
    pub accuracy: i32,
    pub shots: i32,
    pub quality: i32,
    pub mp_shot: i32,
    pub shells_effect: String,
    pub fall_off: i32,
    pub weapon_icon: String,
    /// Подпись патронов рядом с оружием машины.
    /// ⚠️ После [`PeopleTables::load`] это `tech.<sys_name>.ammo_info` из `Scripts/pol/locale2.txt`
    /// (55 ключей), а не столбец таблицы — [`PeopleTables::localize`].
    pub ammo_info: String,
    pub skin: String,
    pub flash_effect: String,
    pub trace_effect: String,
    pub hit_effect: String,
    /// Текст смещения `"x;y;z"` без разбора — как
    /// [`crate::model::species::VehicleAnim::barrel_one`], вне области модуля.
    pub shell: String,
    pub capacity: i32,
    pub dexterity: i32,
    pub reaction: i32,
    pub sight_radius: i32,
    pub sight_angle: i32,
    pub drive: i32,
    pub intelligence: i32,
    /// К какому виду урона лучше всего стойка (`strike`/`energy`/`none`) — тот же [`DamageType`],
    /// что у `weapons.txt`, не особое написание `tech.txt`.
    pub armor: DamageType,
    pub health: i32,
    pub experience_for_kill: i32,
    pub experience_for_hack: i32,
    pub shot_sound: String,
    pub move_sound: String,
    pub lazy_sound: String,
    pub damage_sound: String,
    pub explode_sound: String,
    pub engine_sound: String,
    /// Ключ `str_res.txt`. Пусто или `-` во всех 59 строках (измерено) — док модуля.
    pub description: Option<String>,
    pub danger_points: i32,
    /// Список через запятую, как [`PersonInfo::shot_bones`].
    /// Пусто у 3 из 59 строк (три `gate_*` — ворота не из чего целиться).
    pub shot_bones: Vec<String>,
    /// Пусто у 24 из 59 строк (в основном ведомые, а не наводимые через кость, машины).
    pub view_bone: Option<String>,
}

impl TechInfo {
    /// Есть ли у машины оружие вообще. Инвентаря у машины нет: её пушка И ЕСТЬ строка `tech.txt`
    /// (`basic_damage`, `additional_damage`, `range`, `accuracy`, `shots`, `mp_shot`). Вопрос
    /// [`crate::logic::carried::weapon_in_hands_with_ammo`] отвечал «безоружна» для каждой машины и
    /// отправлял её в охоту за оружием, которой её класс узла не выразит. Данные делают различие
    /// настоящим: у `patrol_drone` `basic_damage = none`, но `additional_damage = 41,shock` при
    /// дальности `5.5`; у `cyber_spider` `12,strike` при `26`; у `armored_vechicle` нули —
    /// безоружен (согласуется с `fixedtech`). Одни колонки урона назвали бы вооружённой машину без
    /// пушки, но с дальностью; одна `range` обезоружила бы дрон с уроном в ДОПОЛНИТЕЛЬНОЙ колонке.
    /// Нужны оба теста.
    #[must_use]
    pub fn is_armed(&self) -> bool {
        self.range > 0.0 && (self.basic_damage.amount > 0 || self.additional_damage.amount > 0)
    }

    /// Встроенная пушка машины как строка `weapons.txt`, которую ждёт конвейер выстрела.
    ///
    /// **Движок считает их взаимозаменяемыми в точке применения.** Боевые числа тела читаются через
    /// ДВА слота vtable: слот 5 (`vtable + 20`) — сторона человека (предмет в руках), слот 7
    /// (`vtable + 28`) — сторона машины, и где есть оба, ответ машины ПЕРЕЗАПИСЫВАЕТ человеческий.
    /// `FixedHexComparator` (`sub_5B3880`), блок дальности оружия:
    ///
    /// ```text
    /// v7 = (*(vtable + 20))(entity);            // the person's side
    /// if (v7) { item = sub_516A10(v7, 5);       // slot 5 = hands
    ///           if (sub_4FB390(item) == 1) v4 = sum of two sub_537FB0;   // an ordinary weapon
    ///           if (sub_4FB390(item) == 4) v4 = (int)sub_527CC0(...); }  // type 4
    /// v20 = (*(vtable + 28))(entity);           // the VEHICLE side
    /// if (v20) v4 = sub_516690(sub_5B23E0(v20));   // unconditional overwrite
    /// ```
    ///
    /// Машина у оригинала — не «тело с оружием»: числа из её записи. У порта один конвейер выстрела
    /// ([`crate::logic::attack::resolve_shot`]), кормить его — показать строку `tech.txt` в форме, которую
    /// он читает. Сопоставление поколонно (`tech.txt` дублирует схему `weapons.txt`): `mp_shot` ->
    /// `mp_to_shot`, `range` -> `range`, `accuracy` -> `basic_accuracy_percent`, `quality` ->
    /// `basic_quality`, обе пары урона напрямую. Число пуль на спуск — тоже `quality` (оба режима,
    /// `qty_in_aim_shot`/`qty_in_auto_shot`: {ДИЗ sub_5BABF0}, см. тело). ⚠️ НЕ сопоставлено и оставлено
    /// нулём: `shots` в `tech.txt` (остаток патронов тела — счёт сцены `GameScene::machine_ammo_of`, а не колонка оружия),
    /// `max_scatter`, `caliber`, столбцы моделей. `fall_off` — столбец
    /// `tech.txt`, но спад точности задаёт вызывающий (`accuracy::ShotInputs::falloff`, источник не
    /// установлен).
    #[must_use]
    pub fn as_weapon(&self) -> WeaponInfo {
        WeaponInfo {
            common: ItemCommon {
                sys_name: self.sys_name.clone(),
                name: self.name.clone(),
                ..ItemCommon::default()
            },
            mp_to_shot: self.mp_shot,
            basic_damage: self.basic_damage.amount,
            basic_damage_type: self.basic_damage.damage_type,
            additional_damage: self.additional_damage.amount,
            additional_damage_type: self.additional_damage.damage_type,
            // `weapons.txt` хранит дальность целым, `tech.txt` — десятичной (`5.5` у дрона),
            // поэтому усекаем — в ту же сторону, что собственное приведение `(int)sub_527CC0(...)`
            // в ветви выше.
            range: self.range as i32,
            basic_accuracy_percent: self.accuracy,
            basic_quality: self.quality,
            // {ДИЗ sub_5BABF0} Инициализатор выстрела МАШИНЫ (слот 1 `ShootManagerDetails::Initializer`, `0x697E18`) кладёт в `this+60` — то же поле «пуль на спуск», что у человека даёт `sub_537FF0` — `min(sub_516680(tech) , sub_516C60(тело))`. `sub_516680` = слово `+0x4C` записи `tech.txt`: загрузчик `sub_51A610` пишет туда колонку `quality` (`0x51AB91: lea eax,[ebx+4Ch]` сразу после чтения `dword_7031AC` = `quality`; `accuracy` идёт в `+0x50`, `shots` в `+0x68`). Значит спуск машины несёт `quality` пуль (`gorn_5` — 8, `cyber_spider` — 4, `guardian`/`rocket_tank_army` — 3), а не одну; потолок `sub_516C60` — остаток патронов тела (`GameScene::machine_ammo_of`), его накладывает вызывающий через `loaded` ([`crate::logic::combat::shot::rounds_per_pull`]).
            qty_in_aim_shot: self.quality.max(1),
            qty_in_auto_shot: self.quality.max(1),
            // У `tech.txt` свой `shot_sound` в том же написании, что у `weapons.txt`
            // (`technics/drone_shot`), так что место выстрела называет звук машины из данных.
            // `autoshot_sound` НЕТ: машина стреляет одиночными. Остальные звуковые столбцы
            // (`move_sound`, `lazy_sound`, `engine_sound`, `damage_sound`, `explode_sound`) — для
            // событий, которых у порта нет, остаются на `TechInfo`.
            shot_sound: self.shot_sound.clone(),
            // {ДИЗ sub_5BA440} Вспышка дула машины — колонка `flash_effect` (`+284`, `sub_516490`), та же роль, что `flash_effect_name` у `weapons.txt`.
            flash_effect_name: self.flash_effect.clone(),
            ..WeaponInfo::default()
        }
    }
}

/// Обе таблицы, прочитанные и типизированные вместе, плюс наборы анимаций техники, на которые
/// индексирует `tech.txt`.
#[derive(Debug, Clone, Default)]
pub struct PeopleTables {
    pub people: BTreeMap<String, PersonInfo>,
    pub tech: BTreeMap<String, TechInfo>,
    /// 55 строк `Scripts/species/vehicle.txt` по столбцу `vehicle name` — ключу, который держит
    /// [`TechInfo::skin`]. Хранятся здесь, а не разрешаются лениво рендерером: оригинал делает то
    /// же соединение в загрузчике записи `tech.txt` (`sub_444980`), и без него `TechInfo` нечем
    /// нарисовать. Ключи ТОЧНО как в данных (`Gorn5`, не `gorn5`): все 59 строк попадают в ключ
    /// байт в байт, свёртка регистра для поиска `sub_4B7560` не нужна.
    /// `crate::model::species::VehicleAnim::name` держит тот же текст.
    pub vehicles: BTreeMap<String, VehicleAnim>,
    /// 15 столбцов `Scripts/Logic/traders.txt` — ТРЕТИЙ каталог, из которого строка
    /// `Scripts/Spawn/<level>.txt` может назвать тело ([`crate::logic::spawn::Section::Traders`]);
    /// лежит здесь, как [`Self::vehicles`]: без него тело не посадить. Оригинал читает его из
    /// трейдер-спавнера (`TraderXlsSpawner`, `sub_54D270`, зовущего `TraderThingFactory` по
    /// столбцу) — это собственное определение посаженного торговца, а не перестановка данных порта.
    pub traders: TraderTable,
}

impl PeopleTables {
    /// Читает и типизирует каждую строку `people.txt`, `tech.txt`, `traders.txt` и двух
    /// `Scripts/species/` файлов техники ([`VEHICLE_SPECIES_FILES`]).
    pub fn load(assets: &Assets) -> Result<Self, LogicError> {
        let mut tables = PeopleTables {
            people: read(&load_logic_table(assets, "people")?, read_person)?,
            tech: read(&load_logic_table(assets, "tech")?, read_tech)?,
            vehicles: read_vehicles(assets)?,
            traders: TraderTable::load(assets)?,
        };
        tables.localize(&Locale2::load_or_empty(assets));
        Ok(tables)
    }

    /// Заменить каждое показываемое имя ячейкой `Scripts/pol/locale2.txt`. Как у
    /// [`crate::logic::items::ItemTables::localize`]: места показа читают `people.<sys_name>.name` /
    /// `tech.<sys_name>.name` из оверлея и столбец `name` не трогают (расходятся в 210 из 316 ячеек
    /// `people`). **Отсутствующий ключ даёт пустое имя** (запасного у оригинала нет): четыре строки
    /// (`people.speaker`, `people.tom_1` и две `tech.txt`) оригинал показывает пустыми (собственный
    /// столбец `speaker` — `Оралка----------`, заглушка). `description` НЕ трогается: это
    /// `Option<String>` с сырой ячейкой (`-` во всех 166 + 59), ключ, а не показываемый текст;
    /// `people.<x>.description` оверлея — текст ЭКРАНА описания, которого нет; [`Locale2::field`]
    /// отдаст его, когда экран появится.
    pub fn localize(&mut self, locale2: &Locale2) {
        for (sys_name, person) in &mut self.people {
            person.name = locale2.field_owned("people", sys_name, "name");
        }
        for (sys_name, tech) in &mut self.tech {
            tech.name = locale2.field_owned("tech", sys_name, "name");
            tech.ammo_info = locale2.field_owned("tech", sys_name, "ammo_info");
        }
    }

    /// Строка `species/vehicle.txt`, дающая настоящее имя `.SKIN` и семь ячеек действий для `tech`
    /// — соединение `sub_444980` по [`TechInfo::skin`] (`vehicle name`, а не имя файла; док
    /// модуля). Вместе с [`crate::model::skin_mesh::vehicle_skin_logical_path`] даёт модель,
    /// которой строка реально рисуется; путь через [`TechInfo::skin`] молча выберет ДРУГОЙ файл для
    /// `mini_bus`, `armored_vechicle` и `armored_vechicle_2`. `None` — строка называет `vehicle
    /// name` без species-файла; в данных таких нет (59/59, `tests/logic_people.rs`).
    #[must_use]
    pub fn vehicle_of(&self, tech: &TechInfo) -> Option<&VehicleAnim> {
        self.vehicles.get(&tech.skin)
    }

    /// Записи `people.txt` + `tech.txt`; [`Self::vehicles`] НЕ считается: это пара каталогов двух
    /// таблиц, `tests/logic_people.rs` фиксирует 166 + 59.
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn len(&self) -> usize {
        self.people.len() + self.tech.len()
    }

    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Читает [`VEHICLE_SPECIES_FILES`] в одну карту `vehicle name` → строка (55 строк, 55 различных
/// имён — измерено; дубль оставил бы позднюю строку, как `BTreeMap::insert`). Цикл по списку, чтобы
/// возвращение файла было правкой в одну строку, если мод поставит второй (почему у игры ровно один
/// — док константы).
fn read_vehicles(assets: &Assets) -> Result<BTreeMap<String, VehicleAnim>, LogicError> {
    let mut rows: BTreeMap<String, VehicleAnim> = BTreeMap::new();
    for logical in VEHICLE_SPECIES_FILES {
        let path: PathBuf = assets.asset(logical);
        let bytes = std::fs::read(&path).map_err(|error| LogicError::Read { path, error })?;
        let table = Table::parse(logical, &bytes)?;
        for row in VehicleAnim::from_table(&table) {
            rows.insert(row.name.clone(), row);
        }
    }
    Ok(rows)
}

fn read<T>(
    table: &Table,
    reader: fn(&Row<'_>) -> Result<T, TableError>,
) -> Result<BTreeMap<String, T>, LogicError> {
    let mut records = BTreeMap::new();
    for row in table.rows() {
        let key = row.required("sys_name")?.trim().to_owned();
        // Строка без имени — мусор данных (доремастер 1.8.0, `people.txt`: строка из пустых ячеек и
        // одного числа после записи `crusader`). Найти её по имени нельзя, читать незачем. {ВЫВ ПОРТА}
        if key.is_empty() {
            continue;
        }
        records.insert(key, reader(&row)?);
    }
    Ok(records)
}

fn read_person(row: &Row<'_>) -> Result<PersonInfo, TableError> {
    let (ai_min_damage, ai_min_accuracy) = read_ai_columns(row);
    Ok(PersonInfo {
        sys_name: row.required("sys_name")?.trim().to_owned(),
        name: row.required("name")?.trim().to_owned(),
        role: PersonRole::parse(row.required("type")?),
        health: row.i32("health")?,
        strength: row.i32("strength")?,
        dexterity: row.i32("dexterity")?,
        reaction: row.i32("reaction")?,
        accuracy: row.i32("accuracy")?,
        morale: row.i32("morale")?,
        wisdom: row.i32("wisdom")?,
        mechanics: row.i32("mechanics")?,
        sight_radius: row.i32("sight_radius")?,
        sight_angle: row.i32("sight_angle")?,
        experience: row.i32("experience")?,
        flame_res: row.i32("flame_res")?,
        electric_res: row.i32("electric_res")?,
        shock_res: row.i32("shock_res")?,
        base_levelup: row.i32("base_levelup")?,
        levelup_rise: row.i32("levelup_rise")?,
        fibre: row.f32("fibre")?,
        force: row.required("force")?.trim().to_owned(),
        description: optional_text(row, "description")?,
        animations: row.required("animations")?.trim().to_owned(),
        skin: row.required("skin")?.trim().to_owned(),
        suits: [
            row.required("Suit1")?.trim().to_owned(),
            row.required("Suit2")?.trim().to_owned(),
            row.required("Suit3")?.trim().to_owned(),
            row.required("Suit4")?.trim().to_owned(),
        ],
        scuba: optional_text(row, "Scuba")?,
        // Пустая ячейка у доремастера (`people.txt` 1.8.0, запись 36) — `0`, как поток `tech.txt`
        // ([`Row::stream_i32`]); у ремастера ячейка заполнена везде. {ВЫВ ПОРТА}
        danger_points: row.stream_i32("danger_points")?,
        shot_bones: split_bones(row.required("shot_bone")?),
        view_bone: row.required("view_bone")?.trim().to_owned(),
        rank: row.i32("rank")?,
        cannot_dismiss: parse_flag(row.required("cannot_dismiss")?),
        can_swap: parse_flag(row.required("can_swap")?),
        can_use_scuba: parse_flag(row.required("can_use_scuba")?),
        ai_min_damage,
        ai_min_accuracy,
    })
}

/// Числа `tech.txt` — с семантикой `istream >>` ([`Row::stream_f32`]): оригинал (`sub_51A610`)
/// читает каждую числовую ячейку потоком, пустая не роняет запись. У «Власти Закона» две заготовки
/// `police_car_fly`/`police_cruiser` с пустыми числами; строгий разбор отвергал из-за них весь
/// `tech.txt`, а с ним заселение каждой карты.
fn read_tech(row: &Row<'_>) -> Result<TechInfo, TableError> {
    Ok(TechInfo {
        sys_name: row.required("sys_name")?.trim().to_owned(),
        name: row.required("name")?.trim().to_owned(),
        size: TechSize::parse(row.required("size")?),
        kind: TechKind::parse(row.required("type")?),
        movepoints: row.stream_i32("movepoints")?,
        basic_damage: TechDamage::parse(row, "basic_damage")?,
        additional_damage: TechDamage::parse(row, "additional_damage")?,
        death_damage: TechDamage::parse(row, "death_damage")?,
        death_radius: row.stream_f32("death_radius")?,
        death_effect: text(row, "death_effect")?,
        range: row.stream_f32("range")?,
        radius: row.stream_f32("radius")?,
        accuracy: row.stream_i32("accuracy")?,
        shots: row.stream_i32("shots")?,
        quality: row.stream_i32("quality")?,
        mp_shot: row.stream_i32("mp_shot")?,
        shells_effect: text(row, "shells_effect")?,
        fall_off: row.stream_i32("fall_off")?,
        weapon_icon: text(row, "weapon_icon")?,
        ammo_info: text(row, "ammo_info")?,
        skin: row.required("skin")?.trim().to_owned(),
        flash_effect: text(row, "flash_effect")?,
        trace_effect: text(row, "trace_effect")?,
        hit_effect: text(row, "hit_effect")?,
        shell: text(row, "shell")?,
        capacity: row.stream_i32("capacity")?,
        dexterity: row.stream_i32("dexterity")?,
        reaction: row.stream_i32("reaction")?,
        sight_radius: row.stream_i32("sight_radius")?,
        sight_angle: row.stream_i32("sight_angle")?,
        drive: row.stream_i32("drive")?,
        intelligence: row.stream_i32("intelligence")?,
        armor: DamageType::parse(row.required("armor")?),
        health: row.stream_i32("health")?,
        experience_for_kill: row.stream_i32("expirience_for_kill")?,
        experience_for_hack: row.stream_i32("expirience_for_hack")?,
        shot_sound: text(row, "shot_sound")?,
        move_sound: text(row, "move_sound")?,
        lazy_sound: text(row, "lazy_sound")?,
        damage_sound: text(row, "damage_sound")?,
        explode_sound: text(row, "explode_sound")?,
        engine_sound: text(row, "engine_sound")?,
        description: optional_text(row, "description")?,
        danger_points: row.stream_i32("danger_points")?,
        shot_bones: split_bones(row.required("shot_bone")?),
        view_bone: optional_text(row, "view_bone")?,
    })
}

/// `-`/пусто читается как `None`, остальное хранится обрезанным.
/// В отличие от [`text`] (`-` нормализует в `""`): для столбцов, где вызывающему нужно отличать «не
/// заполнено» от «заполнено пустым» (`description`, `Scuba`, `view_bone` у `tech.txt`).
fn optional_text(row: &Row<'_>, column: &str) -> Result<Option<String>, TableError> {
    let value = row.required(column)?.trim();
    Ok((!value.is_empty() && value != "-").then(|| value.to_owned()))
}

/// Текстовый столбец с конвенцией `items.rs` для `-` как «нет» (тире читается пустым) — для
/// столбцов, где модуль не различает «отсутствует» и «пусто».
fn text(row: &Row<'_>, column: &str) -> Result<String, TableError> {
    let value = row.required(column)?.trim();
    Ok(if value == "-" {
        String::new()
    } else {
        value.to_owned()
    })
}

/// `yes` / пусто — единственные два написания в данных для `cannot_dismiss`, `can_swap` и
/// `can_use_scuba` (по всем 166 строкам `people.txt`).
fn parse_flag(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("yes")
}

/// `shot_bone` — литеральный список через запятую (`"Bip01 Spine2,Bip01 Head"`, изредка 3 записи —
/// скелет дроида `rg` в доке модуля); сентинела `-` в данных нет (в отличие от клеточек клипов
/// `species.rs`), но на всякий случай он отфильтрован.
fn split_bones(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|bone| !bone.is_empty() && *bone != "-")
        .map(str::to_owned)
        .collect()
}

/// Строит ошибку формы `NotANumber` для неверной ячейки [`TechDamage`].
/// `table` пуст, как у `percent` в `logic/items.rs`: [`Row`] имя своей [`Table`] не отдаёт, а у
/// каждого вызывающего уже есть имя столбца и сырое значение.
fn malformed(row: &Row<'_>, column: &str, value: &str) -> TableError {
    TableError {
        table: String::new(),
        record: Some(row.number()),
        kind: TableErrorKind::NotANumber {
            column: column.to_owned(),
            value: value.to_owned(),
        },
    }
}

/// Код столбца `suit` из `armors.txt` — `{ДИЗ sub_535750}`: цепочка точных сравнений `norm`→1,
/// `suit1`→2, `suit2`→3, `suit3`→4, `suit4`→5, `scuba`→6; прочее у оригинала бросает
/// `CasusImprovisus`, порт даёт [`SuitCode::Norm`] с диагностикой вызывающего
/// (падать на гнилой строке данных хуже, чем рисовать базовый скин). Поле записи брони —
/// `ArmorInfo+0x64` (`{ДИЗ sub_53E580 @0x53EC52}`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuitCode {
    /// `norm` — базовый скин.
    Norm,
    /// `suit1`..`suit4` — одноимённые столбцы `people.txt`.
    Suit1,
    Suit2,
    Suit3,
    Suit4,
    /// `scuba` — столбец `Scuba`.
    Scuba,
}

/// Порядок перечисления = код оригинала минус один: индекс модели тела `sub_5479D0(code) ->
/// sub_449430(code-1)`.
impl SuitCode {
    #[must_use]
    pub fn parse(cell: &str) -> SuitCode {
        match cell.trim() {
            "suit1" => SuitCode::Suit1,
            "suit2" => SuitCode::Suit2,
            "suit3" => SuitCode::Suit3,
            "suit4" => SuitCode::Suit4,
            "scuba" => SuitCode::Scuba,
            // `norm` и всё неизвестное: у оригинала неизвестное — `CasusImprovisus`.
            _ => SuitCode::Norm,
        }
    }

    /// Номер строки `HumanInfo` этого кода: `skin`, `Suit1..4`, `Scuba` = `0..=5` (порядок `sub_5193A0`; `sub_5479D0` отдаёт `sub_449430` код минус один).
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            SuitCode::Norm => 0,
            SuitCode::Suit1 => 1,
            SuitCode::Suit2 => 2,
            SuitCode::Suit3 => 3,
            SuitCode::Suit4 => 4,
            SuitCode::Scuba => 5,
        }
    }

    /// Скин тела `person` для этой брони: `sub_5193A0` держит шесть строк подряд (+136 skin, +148
    /// Suit1, +160 Suit2, +172 Suit3, +184 Suit4, +196 Scuba), выбор — `sub_548020` (бит 2): нет
    /// брони/`norm` -> `skin`, иначе одноимённая строка.
    #[must_use]
    pub fn body_skin<'a>(
        &self,
        skin: &'a str,
        suits: &'a [String; 4],
        scuba: Option<&'a str>,
    ) -> &'a str {
        match self {
            SuitCode::Norm => skin,
            SuitCode::Suit1 => &suits[0],
            SuitCode::Suit2 => &suits[1],
            SuitCode::Suit3 => &suits[2],
            SuitCode::Suit4 => &suits[3],
            // Пустая/отсутствующая `Scuba` (tony, oilrill): у оригинала пустая строка имени модели;
            // порт возвращает базовый скин, чтобы не строить путь из пустоты.
            SuitCode::Scuba => match scuba {
                Some(s) if !s.is_empty() => s,
                _ => skin,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    /// Спуск машины несёт `quality` пуль в обоих режимах ({ДИЗ sub_5BABF0}: `this+60` = `tech+0x4C`), как у `gorn_5` (8) и `cyber_spider` (4); у одиночной машины — одну.
    #[test]
    fn a_machine_pull_carries_quality_bullets() {
        use crate::logic::combat::accuracy::FireMode;
        let boss = TechInfo {
            sys_name: "gorn_5".to_owned(),
            quality: 8,
            ..TechInfo::default()
        };
        let single = TechInfo {
            quality: 1,
            ..TechInfo::default()
        };
        let unset = TechInfo::default();
        for mode in [FireMode::Aimed, FireMode::Snapshot, FireMode::Autoshot] {
            assert_eq!(
                crate::logic::combat::shot::rounds_per_pull(&boss.as_weapon(), mode, None),
                8
            );
            assert_eq!(
                crate::logic::combat::shot::rounds_per_pull(&single.as_weapon(), mode, None),
                1
            );
            assert_eq!(
                crate::logic::combat::shot::rounds_per_pull(&unset.as_weapon(), mode, None),
                1,
                "нулевая колонка не отнимает у машины выстрел"
            );
        }
    }

    /// Таблица suit-кодов — {ДИЗ sub_535750} байт в байт.
    #[test]
    fn the_suit_column_parses_into_the_originals_six_codes() {
        assert_eq!(SuitCode::parse("norm"), SuitCode::Norm);
        assert_eq!(SuitCode::parse("suit1"), SuitCode::Suit1);
        assert_eq!(SuitCode::parse("suit2"), SuitCode::Suit2);
        assert_eq!(SuitCode::parse("suit3"), SuitCode::Suit3);
        assert_eq!(SuitCode::parse("suit4"), SuitCode::Suit4);
        assert_eq!(SuitCode::parse("scuba"), SuitCode::Scuba);
        assert_eq!(
            SuitCode::parse(" scuba "),
            SuitCode::Scuba,
            "ячейки читаются trim'ом"
        );
    }

    /// Выбор скина: {ДАН people.txt hacker_*} x {ДАН armors.txt suit}: nohomoto -> suit1 ->
    /// hacker_commando; mars_dril_m2 -> scuba -> hacker_space; без брони и в шлеме (все energy =
    /// norm) — hacker_base.
    #[test]
    fn the_body_skin_follows_the_worn_armors_suit_code() {
        let suits = [
            "hacker_commando".to_owned(),
            "hacker_police".to_owned(),
            "hacker_sapper".to_owned(),
            "hacker_storm".to_owned(),
        ];
        let skin = "hacker_base";
        let scuba = Some("hacker_space".to_owned());

        assert_eq!(
            SuitCode::parse("norm").body_skin(skin, &suits, scuba.as_deref()),
            skin
        );
        assert_eq!(
            SuitCode::parse("suit1").body_skin(skin, &suits, scuba.as_deref()),
            "hacker_commando"
        );
        assert_eq!(
            SuitCode::parse("suit4").body_skin(skin, &suits, scuba.as_deref()),
            "hacker_storm"
        );
        assert_eq!(
            SuitCode::parse("scuba").body_skin(skin, &suits, scuba.as_deref()),
            "hacker_space"
        );
        // tony/oilrill: столбца Scuba нет — скафандр остаётся в базовом скине.
        assert_eq!(
            SuitCode::parse("scuba").body_skin(skin, &suits, None),
            skin,
            "пустая Scuba не превращается в пустое имя модели"
        );
    }

    use super::*;

    /// Строка `tech.txt` машины становится оружием, которое читает конвейер выстрела, поколонно.
    /// Прикреплено к реальным числам `patrol_drone` — неудобный случай: вся пушка в ДОПОЛНИТЕЛЬНОЙ
    /// паре урона, дальность дробная.
    #[test]
    fn a_tech_row_becomes_the_weapon_the_shot_pipeline_reads() {
        use crate::logic::items::DamageType;

        let drone = TechInfo {
            sys_name: "patrol_drone".to_owned(),
            name: "П.дрон".to_owned(),
            basic_damage: TechDamage {
                amount: 0,
                damage_type: DamageType::None,
            },
            additional_damage: TechDamage {
                amount: 41,
                damage_type: DamageType::Shock,
            },
            range: 5.5,
            accuracy: 80,
            quality: 3,
            mp_shot: 15,
            // Собственная ячейка `patrol_drone` из данных.
            shot_sound: "tech/patrol_drone_s".to_owned(),
            move_sound: "tech/patrol_drone_m".to_owned(),
            ..TechInfo::default()
        };

        let weapon = drone.as_weapon();
        assert_eq!(weapon.mp_to_shot, 15);
        assert_eq!(weapon.basic_damage, 0);
        assert_eq!(weapon.basic_damage_type, DamageType::None);
        assert_eq!(weapon.additional_damage, 41);
        assert_eq!(weapon.additional_damage_type, DamageType::Shock);
        assert_eq!(weapon.basic_accuracy_percent, 80);
        assert_eq!(weapon.basic_quality, 3);
        // `weapons.txt` хранит дальность целым, поэтому `5.5` усекается — в ту же сторону, что
        // собственное `(int)` движка.
        assert_eq!(weapon.range, 5);
        // Пуль на спуск — `quality` (`sub_5BABF0`, `this+60`), а не `shots` (остаток патронов тела).
        assert_eq!(weapon.qty_in_aim_shot, 3);
        assert_eq!(weapon.qty_in_auto_shot, 3);
        // The identity travels, so a log line about the shot names the vehicle.
        assert_eq!(weapon.common.sys_name, "patrol_drone");
        // ...and so does the one sound column `tech.txt` shares with `weapons.txt`, which is what
        // makes a drone's shot audible. `autoshot_sound` has NO tech column and must stay empty
        // rather than being filled from `shot_sound`.
        assert_eq!(weapon.shot_sound, "tech/patrol_drone_s");
        assert_eq!(weapon.autoshot_sound, "");
        assert_eq!(
            crate::logic::sound::variant_path(&weapon.shot_sound),
            "sounds/tech/patrol_drone_s.wav"
        );
        // `move_sound` is a different column and a different event; it must not leak in here.
        assert_ne!(weapon.shot_sound, drone.move_sound);
    }

    fn row_of(header: &str, record: &str) -> Table {
        Table::parse("t.txt", format!("{header}\r\n{record}\r\n").as_bytes()).expect("parse")
    }

    #[test]
    fn person_role_covers_the_shipped_spellings() {
        for (text, expected) in [
            ("hero", PersonRole::Hero),
            ("antihero", PersonRole::Antihero),
            ("civilian", PersonRole::Civilian),
            ("enemy", PersonRole::Enemy),
        ] {
            assert_eq!(PersonRole::parse(text), expected);
        }
        assert_eq!(PersonRole::parse("robot"), PersonRole::Unknown);
    }

    #[test]
    fn reads_a_person_row_including_the_multi_bone_shot_list() {
        // `rg`'s worked shape from the real table: a 3-bone shot_bone list, self-referential skin
        // and suits, and an empty Scuba (rare but shipped: tony/oilrill do the same).
        let table = row_of(
            "sys_name\tname\ttype\thealth\tstrength\tdexterity\treaction\taccuracy\tmorale\t\
wisdom\tmechanics\tsight_radius\tsight_angle\texperience\tflame_res\telectric_res\tshock_res\t\
base_levelup\tlevelup_rise\tfibre\tforce\tdescription\tanimations\tskin\tSuit1\tSuit2\tSuit3\t\
Suit4\tScuba\tdanger_points\tshot_bone\tview_bone\trank\tcannot_dismiss\tcan_swap\tcan_use_scuba",
            "rg\tRG 1413\tantihero\t30\t30\t30\t0\t10\t70\t110\t0\t8\t120\t-900\t0\t0\t0\t1\t1\t\
0.7\tgoverment\t-\tscripts/species/rg.txt\trg\trg\trg\trg\trg\t\t0\tBone06,Bone07,Bone09\t\
Bone09\t0\t\tyes\tyes",
        );
        let person = read_person(&table.row(0).expect("row")).expect("person");
        assert_eq!(person.sys_name, "rg");
        assert_eq!(person.role, PersonRole::Antihero);
        assert_eq!(person.experience, -900);
        assert_eq!(person.fibre, 0.7);
        assert_eq!(person.description, None, "the table writes '-'");
        assert_eq!(
            person.shot_bones,
            ["Bone06", "Bone07", "Bone09"],
            "a 3-bone shot list must not be truncated to 2"
        );
        assert_eq!(person.view_bone, "Bone09");
        assert_eq!(person.scuba, None, "blank Scuba cell");
        assert!(!person.cannot_dismiss);
        assert!(person.can_swap);
        assert!(person.can_use_scuba);
        assert_eq!(person.suits, ["rg", "rg", "rg", "rg"]);
    }

    /// `sub_513780`'s own codes. The order is `tiny`, `huge`, `small`, `large` — the point of
    /// pinning it is that it is NOT the order the words suggest, and reading it as one would give
    /// `huge` and `small` each other's footprints.
    #[test]
    fn the_tech_size_codes_are_the_engines_own_out_of_order_numbering() {
        assert_eq!(TechSize::Tiny.code(), Some(0));
        assert_eq!(TechSize::Huge.code(), Some(1));
        assert_eq!(TechSize::Small.code(), Some(2));
        assert_eq!(TechSize::Large.code(), Some(3));
        assert_eq!(TechSize::Unknown.code(), None);
        assert_ne!(
            TechSize::Small.code(),
            Some(1),
            "the rejected ordinal reading: small is NOT code 1, huge is"
        );
    }

    /// `sub_55B580`'s two nested tests, applied to those codes — one cell, seven, or nineteen.
    #[test]
    fn a_size_becomes_one_seven_or_nineteen_cells() {
        assert_eq!(TechSize::Tiny.occupied_rings(), 0);
        assert_eq!(TechSize::Small.occupied_rings(), 1);
        assert_eq!(TechSize::Large.occupied_rings(), 2);
        assert_eq!(
            TechSize::Huge.occupied_rings(),
            2,
            "code 1 fails both `!= 0` and `!= 2`, so huge takes both rings like large"
        );
        assert_eq!(TechSize::Unknown.occupied_rings(), 0);
        for (size, cells) in [
            (TechSize::Tiny, 1),
            (TechSize::Small, 7),
            (TechSize::Large, 19),
            (TechSize::Huge, 19),
        ] {
            assert_eq!(
                crate::logic::hex::footprint(9, 12, size.occupied_rings()).len(),
                cells,
                "{size:?}"
            );
        }
    }

    #[test]
    fn reads_a_tech_row_including_the_combined_damage_cells() {
        // guard_drone's worked shape: `none` additional damage (no comma), a comma-typed basic
        // and death damage, and a float death_radius/range/radius.
        let table = row_of(
            "sys_name\tname\tsize\ttype\tmovepoints\tbasic_damage\tadditional_damage\t\
death_damage\tdeath_radius\tdeath_effect\trange\tradius\taccuracy\tshots\tquality\tmp_shot\t\
shells_effect\tfall_off\tweapon_icon\tammo_info\tskin\tflash_effect\ttrace_effect\thit_effect\t\
shell\tcapacity\tdexterity\treaction\tsight_radius\tsight_angle\tdrive\tintelligence\tarmor\t\
health\texpirience_for_kill\texpirience_for_hack\tshot_sound\tmove_sound\tlazy_sound\t\
damage_sound\texplode_sound\tengine_sound\tdescription\tdanger_points\tshot_bone\tview_bone",
            "guard_drone\tOh.dron\ttiny\trobot\t50\t8,strike\tnone\t12,strike\t3.3\t\
hit_small_explosion\t12\t0.1\t70\t12\t3\t20\tshell_0_4\t0\tweapons/bot_b_gun\t-\tbot_mark_b\t\
flash_small_flame\ttrace_line_orange\thit_small_smoke\t0.1;0.1;0.1\t0\t60\t60\t22\t270\t0\t75\t\
strike\t80\t120\t200\ttech/mark_b_s\ttech/mark_b_m\t\ttech/guard_drone_d\t\ttech/guard_bot_e\t\
-\t20\tBot_b_body\tBot_b_body",
        );
        let tech = read_tech(&table.row(0).expect("row")).expect("tech");
        assert_eq!(tech.sys_name, "guard_drone");
        assert_eq!(tech.size, TechSize::Tiny);
        assert_eq!(tech.kind, TechKind::Robot);
        assert_eq!(
            tech.basic_damage,
            TechDamage {
                amount: 8,
                damage_type: DamageType::Strike
            }
        );
        assert_eq!(
            tech.additional_damage,
            TechDamage {
                amount: 0,
                damage_type: DamageType::None
            },
            "the bare literal 'none' must parse, not fail as a missing comma"
        );
        assert_eq!(
            tech.death_damage,
            TechDamage {
                amount: 12,
                damage_type: DamageType::Strike
            }
        );
        assert_eq!(tech.death_radius, 3.3);
        assert_eq!(tech.range, 12.0);
        assert_eq!(tech.radius, 0.1);
        assert_eq!(tech.armor, DamageType::Strike);
        assert_eq!(tech.ammo_info, "", "a dash reads as empty, not literal '-'");
        assert_eq!(tech.shot_bones, ["Bot_b_body"]);
        assert_eq!(tech.view_bone, Some("Bot_b_body".to_owned()));
    }

    #[test]
    fn tech_txt_blank_numeric_cells_read_as_zero() {
        // police_car_fly из tech.txt «Власти Закона»: заготовка, числа после death_damage пусты.
        let header = "sys_name\tname\tsize\ttype\tmovepoints\tbasic_damage\tadditional_damage\t\
death_damage\tdeath_radius\tdeath_effect\trange\tradius\taccuracy\tshots\tquality\tmp_shot\t\
shells_effect\tfall_off\tweapon_icon\tammo_info\tskin\tflash_effect\ttrace_effect\thit_effect\t\
shell\tcapacity\tdexterity\treaction\tsight_radius\tsight_angle\tdrive\tintelligence\tarmor\t\
health\texpirience_for_kill\texpirience_for_hack\tshot_sound\tmove_sound\tlazy_sound\t\
damage_sound\texplode_sound\tengine_sound\tdescription\tdanger_points\tshot_bone\tview_bone";
        let blank =
            "police_car_fly\tFly\thuge\tcar\t0\tnone\tnone\t12,strike\t\t\t\t\t\t\t\t\t\t0\t\
\t\t\t\t\t\t\t0\t0\t0\t0\t0\t0\t0\t\t\t\t\t\t\t\t\t\t\t\t0\t\t";
        let table = row_of(header, blank);
        let tech = read_tech(&table.row(0).expect("row")).expect("пустые числа не ошибка");
        assert_eq!(tech.death_radius, 0.0);
        assert_eq!(tech.range, 0.0);
        assert_eq!(tech.health, 0);
        assert!(!tech.is_armed());
    }

    #[test]
    fn tech_txt_blank_shot_and_view_bones_read_as_absent() {
        // gate_1's worked shape: both bone columns blank (a gate has nothing to aim from).
        let table = row_of(
            "sys_name\tbasic_damage\tadditional_damage\tdeath_damage\tarmor\tshot_bone\t\
view_bone",
            "gate_1\tnone\tnone\t5,strike\tnone\t\t",
        );
        let row = table.row(0).expect("row");
        assert!(split_bones(row.get("shot_bone").unwrap_or_default()).is_empty());
        assert_eq!(optional_text(&row, "view_bone").unwrap(), None);
    }

    #[test]
    fn a_malformed_damage_cell_without_a_comma_is_an_error() {
        let table = row_of("sys_name\tbasic_damage", "x\tstrike");
        let error = TechDamage::parse(&table.row(0).expect("row"), "basic_damage").unwrap_err();
        assert_eq!(
            error.kind,
            TableErrorKind::NotANumber {
                column: "basic_damage".to_owned(),
                value: "strike".to_owned()
            }
        );
    }

    #[test]
    fn split_bones_drops_blank_and_dash_pieces_and_trims_whitespace() {
        assert_eq!(
            split_bones(" Bip01 Spine2 , Bip01 Head "),
            ["Bip01 Spine2", "Bip01 Head"]
        );
        assert!(split_bones("").is_empty());
        assert!(split_bones("-").is_empty());
    }

    #[test]
    fn parse_flag_only_recognizes_yes() {
        assert!(parse_flag("yes"));
        assert!(parse_flag(" yes "));
        assert!(!parse_flag(""));
        assert!(!parse_flag("no"));
    }

    /// Колонки `ai_*` по одной строке `sys_name<TAB>…`: результат [`read_ai_columns`].
    fn ai_columns(header: &str, row: &str) -> (f32, i32) {
        let text = format!("{header}\r\n{row}\r\n");
        let table = Table::parse("people.txt", text.as_bytes()).expect("таблица");
        let row = table.rows().next().expect("строка");
        read_ai_columns(&row)
    }

    /// Без колонок (так во всех поставках) — умолчания `sub_5193A0`: `50 × 0.01` и `70`.
    #[test]
    fn without_ai_columns_the_thresholds_are_the_engine_defaults() {
        assert_eq!(ai_columns("sys_name", "cop"), (0.5, 70));
    }

    /// ⛔ Краснеет, если колонка снова не читается: `ai_min_damage 30` → доля `0.3`.
    #[test]
    fn the_ai_min_damage_column_is_read_as_percent() {
        let (damage, accuracy) = ai_columns("sys_name\tai_min_damage", "cop\t30");
        assert_eq!(damage, 30.0 * 0.01_f32);
        assert_eq!(accuracy, 70);
        // Нечисловая ячейка — поток не прочитал, поле осталось.
        assert_eq!(ai_columns("sys_name\tai_min_damage", "cop\t-").0, 0.5);
    }

    /// `{ДИЗ 0x519BAB..0x519BC1}`: при колонке `ai_min_accuracy` оригинал читает целое из ЯЧЕЙКИ
    /// `ai_min_damage` — `ai_min_accuracy` получает `40`, а не `90`.
    #[test]
    fn ai_min_accuracy_is_read_from_the_ai_min_damage_cell_like_the_engine() {
        let both = ai_columns("sys_name\tai_min_damage\tai_min_accuracy", "cop\t40\t90");
        assert_eq!(both, (40.0 * 0.01_f32, 40));
        // `>> int` по ячейке `12.5` берёт `12`.
        let fractional = ai_columns("sys_name\tai_min_damage\tai_min_accuracy", "cop\t12.5\t90");
        assert_eq!(fractional, (12.5 * 0.01_f32, 12));
        // Только `ai_min_accuracy`: оригинал упал бы, порт оставляет умолчания.
        assert_eq!(
            ai_columns("sys_name\tai_min_accuracy", "cop\t90"),
            (0.5, 70)
        );
    }
}
