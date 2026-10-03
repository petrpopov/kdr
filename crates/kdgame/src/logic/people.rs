//! `Logic/people.txt` и `Logic/tech.txt` — каталог всех (и всего подвижного), что может быть на
//! карте: статы, скин, набор анимаций и кости, на которые вешаются бой и камера.
//!
//! # Измеренные формы
//!
//! `people.txt` — **166** записей (36 столбцов), `tech.txt` — **59** (46 столбцов); измерено по
//! файлам, совпадает с `SHIPPED_SHAPES` в `tests/logic_tables.rs` (`("people", 36, 166)`, `("tech",
//! 46, 59)`). Бриф с 171/62 описывает более раннюю сборку данных; читатель и гейт следуют данным.
//! `people.txt` — кто: солдаты, гражданские, игрок и несколько безстатных заглушек-реквизитов
//! (`speaker` — громкоговоритель со здоровьем 1; см. ниже про кости). `tech.txt` — что движется без
//! скелета статов: турели, дроны, машины, автобусы, ворота.
//!
//! # У `tech.txt` нет столбца `animations`, потому что его `skin` И ЕСТЬ соединение
//!
//! Строка `people.txt` несёт две независимые ссылки — `animations` (файл `species/*.txt`) и `skin`
//! (имя `.SKIN`). Строка `tech.txt` — только `skin`, и **эта ячейка — вовсе не имя файла**, а ключ
//! в столбец `vehicle name`
//! `Scripts/species/vehicle.txt`, строка которого даёт И настоящее имя `.SKIN` (столбец `Skin`), И
//! семь ячеек действий.
//! **Какая ячейка ключ, доказывают ДАННЫЕ, а не дизассемблер.** `sub_444980`, загрузчик записи
//! `tech.txt`, открывает ровно один файл (`unk_70C3D0`, инициализирован
//! `"scripts/species/vehicle.txt"` в `sub_67A380`), ищет строку `sub_4B7560`, идёт по столбцам 2..8
//! через `sub_447200`
//! (семь действий — `Lazy`, `Stay`, `Hurt`, `Walk`, `Turn`, `Shoot`, `Shoot Recoil`) и строит путь
//! скина из столбца 1 под префиксом `animations/skins/vehicles/` (`unk_70C3C4`), никогда не
//! `characters/`. Но искомая строка — собственный параметр функции по значению, а на месте вызова
//! (`sub_446100`)
//! Hex-Rays печатает `sub_444980(this, v17, v18, v19)` со строкой, построенной в другой локали:
//! псевдокод **не может** отличить `sys_name` от ячейки `skin` (прежний текст «ищет собственное имя
//! записи» преувеличивал прочитанное). Решает корпус: по `skin` **59 из 59** строк `tech.txt`
//! попадают в строку `vehicle name`; по `sys_name` — только **15 из 59** (остальные 44 не нашли бы
//! ничего, а 15 попали бы на посторонние строки). Данные работают только при одном из двух чтений.
//!
//! ```text
//! tech.txt[skin] -> species/vehicle.txt["vehicle name"] -> ["Skin"]      -> .SKIN
//!                                                       -> Lazy/Stay/... -> .SKEL
//! ```
//!
//! **Все 59 строк** `tech.txt` попадают в ключ `vehicle name` байт в байт (свёртка регистра не
//! нужна), используя **41 различную** из 55 строк `vehicle.txt` (остальные 14 — `police_car`,
//! `dron`, `sport_fire`, … — наборы анимаций, которых ничто не спавнит), и **все 59** значений
//! `Skin` разрешаются в файл под `Animations/Skins/vehicles/`.
//! Соединение — [`PeopleTables::vehicles`]. Прежнее чтение (`tech.skin` как имя файла) давало 8
//! «пропавших» скинов и 3 молча НЕВЕРНЫХ модели (`mini_bus` → `mini_bus.SKIN`, 73 вершины, вместо
//! `minibus.SKIN` его строки, 226);
//! гейт, следящий за ПРОИЗВОДСТВЕННЫМ путём, а не пересчитывающий соединение, —
//! `tests/level_character.rs::a_placed_tech_body_draws_the_model_its_species_row_names`.
//!
//! # Зачем модуль: перекрёстные проверки
//!
//! Каждое поле, называющее другой ассет, проверяется корпусным гейтом (`tests/logic_people.rs`)
//! сквозь, а не только разбирается:
//! * `animations` (только people) — файл `Scripts/species/*.txt`, читает
//!   [`crate::model::species::Species::parse`];
//! * `skin`/`Suit1..4`/`Scuba` (people) и `skin` (tech) — файл `.SKIN`, читает
//!   [`crate::model::skn2::Skin::parse`];
//! * `shot_bone` (список через запятую — [`PersonInfo::shot_bones`]/[`TechInfo::shot_bones`]) и
//!   `view_bone` — кости, обязанные быть среди имён костей СОБСТВЕННОГО скина персонажа
//!   (`Skin::bone_names`) — вся причина, по которой три читателя живут вместе;
//! * `description` (оба) считалось ключом `str_res.txt`; **локализационный рекон это опроверг**:
//!   текст экрана описания берётся из `people.<sys_name>.description` в `Scripts/pol/locale2.txt`,
//!   а потребители в образе колонку таблицы вообще не открывают.
//!   Колонка `-` во всех 225 строках, так что измеренное не меняется; сверка с `str_res.txt` в
//!   `tests/logic_people.rs` остаётся проверкой «ячейка не заполнена», а не свидетельством её
//!   смысла.
//!
//! Все четыре проверки сравнивают имена **без учёта регистра**: оригинал стоит на
//! регистронезависимой ФС, и ассет-слой порта следует (`shell::assets::normalize_logical` нижним
//! регистром каждый ключ индекса и поиска), как `tests/model_species.rs` для имён клипов `.SKEL`.
//! Побайтовое сравнение сочло бы файлы вроде `MechanicBot_lazy_01.SKEL` битыми ссылками, хотя игра
//! играет их без проблем.
//!
//! # Гниль данных, которую надо знать до написания гейта
//!
//! * **`description` — `-` во всех 166 строках `people.txt`** (измерено, не только у `player`, как
//!   мог подсказать бриф) и пусто/`-` во всех 59 `tech.txt`: столбец привязан к `str_res.txt`,
//!   данные им не пользуются.
//!   Хранится как `Option<String>` (не нормализуется в `""`), чтобы сверяющий с `str_res.txt`
//!   видел «значение не заполнено», а не «заполнено пустым».
//! * **Базовые имена скинов совпадают** между поддеревьями `Characters/` и `items/weapons/` у трёх
//!   имён — `beyker`, `jack`, `stream` одновременно скин персонажа И скин постороннего оружейного
//!   реквизита с тем же `sys_name`. Все три — настоящие строки `people.txt`, ссылающиеся на себя
//!   (`beyker.skin == "beyker"`):
//!   резолвер по базовому имени берёт первый найденный файл, поэтому гейт разрешает неоднозначные
//!   имена предпочтением пути под `Characters/` (правило, которому собственный скин персонажа
//!   удовлетворяет всегда), а не произвольным порядком обхода.
//! * **Проверка «в собственном скине есть эта кость» падает ровно у 7 из 499 ссылок `people.txt`**
//!   (3 sys_name — `spacemarine`, `speaker`, `roby_soul` — 1 + 3 + 3) и у 22 из 106 ссылок
//!   `tech.txt` (частично потому что `skin` строки вообще не существует — ниже).
//!   **Каждый из 29 провалов — настоящее имя кости, найденное ГДЕ-ТО в корпусе `.SKIN`** (не
//!   опечатка): ссылка не призрак, лишь расхождение имён по модели: `space_marine.SKIN` называет
//!   кость торса `Bip01 Spine3`, а не `Bip01 Spine2`, как просит строка `spacemarine`,
//!   а `speaker.SKIN` — двухкостный реквизит-заглушка (громкоговоритель, `health = 1`, не
//!   стреляет), которому не дали костей `Bip01 Spine2`/`Bip01 Head` из `shot_bone`/`view_bone`.
//!   Воспроизведено, не «исправлено».
//! * **8 различных скинов `tech.txt` не существуют как `.SKIN` ни в каком регистре** —
//!   `city_car_1`..`city_car_4`, `city_bus_2`, `gate`, `spaceship`, `walking_death` (на них
//!   ссылаются 16 из 59 строк). Асимметрия точна: строки `city_bus_01` разрешаются в `bus2.SKIN`, а
//!   каждая `city_bus_02*` просит `city_bus_2`, которого не поставляли.
//!
//! # Составные ячейки урона `tech.txt`
//!
//! В отличие от `weapons.txt`/`ammunition.txt`/`grenades.txt` (`logic/items.rs`), делящих величину
//! и [`DamageType`] на два столбца, `tech.txt` кладёт оба в ОДНУ ячейку — `"80,strike"` — для
//! `basic_damage`, `additional_damage`, `death_damage`.
//! `basic_damage` и `additional_damage` при отсутствии вторичного урона пишут голый литерал `none`
//! (без запятой); `death_damage` — никогда (0 из 59). [`TechDamage::parse`] берёт обе формы.
//!
//! # `sight_radius`/`sight_angle` остаются `i32` — конверсия единиц на ВЫЗЫВАЮЩЕМ
//!
//! Оба столбца (`people.txt` 12/13 из 36, `tech.txt` 29/30 из 46) разбираются простым [`i32`]: во
//! всех 166 и 59 строках точные целые, расширение до `f32` ничего не даёт. **Но на рантайме ни то
//! ни другое нельзя использовать КАК хранимое целое**:
//! `sight_angle` — ПОЛНАЯ ширина конуса в ГРАДУСАХ (`sub_5193A0`, док `crate::logic::vision`) —
//! вызывающий обязан превратить её в `cos(sight_angle.to_radians() * 0.5)`, а не брать как полуугол
//! или готовый косинус; `sight_radius` — расстояние в мировых единицах,
//! равное числу гексов лишь потому, что шаг гекса в каждом `.grid` равен `1.0` (док `logic::hex`).
//! Конверсию делает единственное место крейта [`crate::logic::vision::Spectator::new`]; здесь не
//! делает никто, поэтому будущий вызывающий, читающий поле напрямую в обход `Spectator`, не должен
//! её пропускать.

use serde::{Deserialize, Serialize};

use super::items::DamageType;
use super::items::{ItemCommon, WeaponInfo};
use super::locale2::Locale2;
use super::table::{Row, Table, TableError, TableErrorKind};
use super::tables::{load_logic_table, LogicError};
use super::trade::TraderTable;
use crate::model::species::VehicleAnim;
use crate::shell::Assets;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Файл `Scripts/species/` с формой техники/роботов (строка на машину, столбцы — действия напрямую,
/// `crate::model::species`).
/// **Ровно один файл, потому что оригинал открывает ровно один**: `sub_444980` (`0x444980`,
/// загрузчик записи `tech.txt`) разрешает один глобал пути `unk_70C3D0`,
/// которому `sub_67A380` (`0x67A380`) даёт литерал `"scripts/species/vehicle.txt"`; второго `open`
/// в нём нет. Прежняя версия — список из двух, с `datavz/Scripts/species/small_rat.txt` (1 строка,
/// `vehicle name = small_rat`), описанный как «56 строк, ровно те ключи, на которые индексирует
/// столбец `skin`» — ошибочна обеими половинами:
/// 59 строк `tech.txt` называют только **41 различный** ключ из 55 в `vehicle.txt` (14 строк не
/// упомянуты никем), а **`small_rat` не упоминает никто** — лишний файл добавил строку, до которой
/// загрузчик не дойдёт, и заставил порт читать файл, которого оригинал не читает.
/// Следствие: [`PeopleTables::vehicles`] держит 55 записей, а не 56. Сам файл — не мёртвые данные:
/// корпусный гейт `crate::model::species` по-прежнему разбирает все 37 `species/*.txt`, включая
/// его; только СОЕДИНЕНИЕ `tech.txt` его не смотрит.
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
    /// `shot_bone` — список через запятую во всех строках: обычно 2 записи (`Bip01 Spine2,Bip01
    /// Head`, 164 из 166), но `rg` (дроид) — 3 (`Bone06,Bone07,Bone09`); разбит здесь. Это список
    /// ТОЛЬКО по запятой и намеренно НЕ токенайзер ячеек клипов
    /// (`crate::model::species` `CLIP_CELL_DELIMITERS`, режущий и по пробелу/точке/`;`/табу): имя
    /// кости почти везде содержит пробел, и резка по нему порвала бы `Bip01 Spine2` на две кости,
    /// которых нет ни в одном скине. Другой столбец, другой загрузчик, другое правило.
    pub shot_bones: Vec<String>,
    /// В данных не пусто (в отличие от `tech.txt`, см. [`TechInfo::view_bone`]).
    pub view_bone: String,
    pub rank: i32,
    pub cannot_dismiss: bool,
    pub can_swap: bool,
    pub can_use_scuba: bool,
}

/// Столбец `size` `tech.txt`: ровно эти четыре написания во всех 59 строках.
///
/// # Он решает, на скольких КЛЕТКАХ стоит машина, и нумерация не порядковая
///
/// `sub_513780` — собственный парсер столбца оригинала, кодирует слова так: **`tiny` → 0, `huge` →
/// 1, `small` → 2, `large` → 3** (иначе `CasusImprovisus`; данные этого не гоняют). `sub_55B580`,
/// штампующий жильца в таблицу клеток, читает код как
/// `if (code != 0) { first ring; if (code != 2) { second ring } }` — так `huge` и `large`, чьи коды
/// обрамляют код `small`, получают ОБА кольца, а `small` — одно. Выстроить `tiny/small/large/huge`
/// против `0/1/2/3` в очевидном порядке дало бы трём из четырёх строк неверный след;
/// [`TechSize::occupied_rings`] идёт через коды именно поэтому. У тела `people.txt` столбца размера
/// нет и не нужно: ветка человека того же визитора (`sub_55D1E0`) поле размера не пишет вовсе,
/// сентинел сохраняется, и `sub_55B580` не зовётся — **человек всегда занимает ровно одну клетку**
/// (рекон `0x55D210`).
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

    /// Сколько колец клеток вокруг своего центра занимает машина этого размера — два вложенных
    /// теста `sub_55B580` по [`TechSize::code`]: **1 / 7 / 19** клеток для `tiny` / `small` /
    /// `huge`-и-`large` (вход для [`crate::logic::hex::footprint`]).
    /// [`TechSize::Unknown`] отвечает `0`: такого случая у движка нет (неразбираемое слово `size`
    /// обрывает строку целиком) — порт выбирает наименее навязчивый ответ для данных, которые
    /// оригинал отверг бы, это не восстановленное правило.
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
    /// Есть ли у машины оружие вообще.
    /// У машины нет инвентаря: её пушка И ЕСТЬ строка `tech.txt` (`basic_damage`,
    /// `additional_damage`, `range`, `accuracy`, `shots`, `mp_shot`). Вопрос
    /// [`super::carried::weapon_in_hands_with_ammo`] об оружии в руках — как порт делал до того —
    /// отвечал «безоружна» для каждой построенной машины и отправлял её в охоту за оружием, которой
    /// её класс узла не может даже выразить.
    /// Данные делают различие настоящим: у `patrol_drone` `basic_damage = none`, но
    /// `additional_damage = 41,shock` при дальности `5.5`; у `cyber_spider` `12,strike` при `26`; у
    /// `armored_vechicle` нули во всех колонках — безоружен, что согласуется с его строкой
    /// `fixedtech` (машина стоит, где поставили).
    /// Одни колонки урона назвали бы вооружённой и корпус без пушки, но с дальностью; одна `range`
    /// обезоружила бы дрон, чей урон целиком в ДОПОЛНИТЕЛЬНОЙ колонке. Нужны оба теста.
    #[must_use]
    pub fn is_armed(&self) -> bool {
        self.range > 0.0 && (self.basic_damage.amount > 0 || self.additional_damage.amount > 0)
    }

    /// Встроенная пушка машины как строка `weapons.txt`, которую ждёт конвейер выстрела.
    ///
    /// **Движок и вправду считает их взаимозаменяемыми в точке применения.** Боевые числа тела
    /// читаются через ДВА слота vtable: слот 5 (`vtable + 20`) — сторона человека, отдаёт предмет в
    /// руках, слот 7 (`vtable + 28`) — сторона машины, и где есть оба, ответ машины ПЕРЕЗАПИСЫВАЕТ
    /// человеческий.
    /// По `FixedHexComparator` (`sub_5B3880`), чей блок дальности оружия ровно такой:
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
    /// Машина и у оригинала — не «тело с оружием»: числа идут из её записи. У порта один конвейер
    /// выстрела ([`super::attack::resolve_shot`]), и верный способ его кормить — показать строку
    /// `tech.txt` в форме, которую он уже читает.
    /// Сопоставление поколонно, потому что `tech.txt` дублирует схему `weapons.txt` ровно для
    /// этого: `mp_shot` -> `mp_to_shot`, `range` -> `range`, `accuracy` ->
    /// `basic_accuracy_percent`, `quality` -> `basic_quality`, обе пары урона напрямую.
    /// ⚠️ НЕ сопоставлено и оставлено нулём, а не выдумано: `qty_in_auto_shot` (`shots` в
    /// `tech.txt` — размер магазина, а не длина очереди: везде `50` или `0`, очереди такой нет),
    /// `max_scatter`, `caliber` и столбцы моделей — машина стреляет одиночными.
    /// `fall_off` — столбец `tech.txt`, но спад точности у порта задаёт вызывающий
    /// (`accuracy::ShotInputs::falloff`, источник не установлен), поэтому и он тут не используется.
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
            // Один выстрел на спуск: почему `shots` — не очередь, см. предупреждение выше.
            qty_in_aim_shot: 1,
            // У `tech.txt` свой столбец `shot_sound` в том же написании, что у `weapons.txt`
            // (`technics/drone_shot`), так что место выстрела называет звук машины из данных, а не
            // молчит. `autoshot_sound` намеренно НЕТ: такого столбца нет, а машина стреляет
            // одиночными.
            // Остальные звуковые столбцы (`move_sound`, `lazy_sound`, `engine_sound`,
            // `damage_sound`, `explode_sound`) относятся к событиям, для которых у порта нет места,
            // и остаются на `TechInfo`, а не протаскиваются сюда.
            shot_sound: self.shot_sound.clone(),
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
    /// [`TechInfo::skin`].
    /// Хранятся здесь, а не разрешаются лениво рендерером: оригинал делает то же соединение в
    /// загрузчике записи `tech.txt` (`sub_444980`, открывает `scripts/species/vehicle.txt` сам),
    /// и без него `TechInfo` ничем не нарисовать. Ключи ТОЧНО как в данных (`Gorn5`, не `gorn5`):
    /// все 59 строк `tech.txt` попадают в ключ байт в байт, свёртка регистра для воспроизведения
    /// поиска `sub_4B7560` не нужна. `crate::model::species::VehicleAnim::name` держит тот же
    /// текст.
    pub vehicles: BTreeMap<String, VehicleAnim>,
    /// 15 столбцов `Scripts/Logic/traders.txt` — ТРЕТИЙ каталог, из которого строка
    /// `Scripts/Spawn/<level>.txt` может назвать тело ([`crate::logic::spawn::Section::Traders`]);
    /// лежит здесь по той же причине, что [`Self::vehicles`]: без него тело не посадить.
    /// Оригинал читает его из трейдер-спавнера (`TraderXlsSpawner`, `sub_54D270`, зовущего
    /// `TraderThingFactory` по столбцу), так что это не перестановка данных порта — здесь живёт
    /// собственное определение посаженного торговца.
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

    /// Заменить каждое показываемое имя ячейкой `Scripts/pol/locale2.txt`.
    /// Тот же вывод, что у [`super::items::ItemTables::localize`]: места показа оригинала читают
    /// `people.<sys_name>.name` / `tech.<sys_name>.name` из оверлея и столбец `name` таблицы не
    /// трогают;
    /// они расходятся в 210 из 316 ячеек `people`. **Отсутствующий ключ даёт пустое имя**, потому
    /// что запасного у оригинала нет: четыре строки данных попадают сюда — `people.speaker`,
    /// `people.tom_1` и две строки `tech.txt` — и оригинал их действительно показывает пустыми
    /// (собственный столбец `speaker` — `Оралка----------`, текст-заглушка, который никто не должен видеть).
    /// `description` намеренно НЕ трогается: у порта это `Option<String>` с сырой ячейкой таблицы
    /// (`-` во всех 166 + 59) и типизирована как ключ, а не показываемый текст;
    /// `people.<x>.description` оверлея — текст, который показал бы ЭКРАН описания, а экрана нет —
    /// [`Locale2::field`] отдаст его напрямую, когда появится, и читатель не меняет смысл поля.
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
    /// которой строка `tech.txt` реально рисуется; путь через [`TechInfo::skin`] молча выберет
    /// ДРУГОЙ файл для `mini_bus`, `armored_vechicle` и `armored_vechicle_2`. `None` значило бы
    /// строку `tech.txt`, называющую `vehicle name`, которого нет ни в одном species-файле; в
    /// данных таких нет (59/59 разрешаются, `tests/logic_people.rs`).
    #[must_use]
    pub fn vehicle_of(&self, tech: &TechInfo) -> Option<&VehicleAnim> {
        self.vehicles.get(&tech.skin)
    }

    /// Записи `people.txt` + `tech.txt`; [`Self::vehicles`] НЕ считается: это пара каталогов двух
    /// таблиц, `tests/logic_people.rs` фиксирует 166 + 59.
    #[must_use]
    pub fn len(&self) -> usize {
        self.people.len() + self.tech.len()
    }

    #[must_use]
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
        records.insert(key, reader(&row)?);
    }
    Ok(records)
}

fn read_person(row: &Row<'_>) -> Result<PersonInfo, TableError> {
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
        danger_points: row.i32("danger_points")?,
        shot_bones: split_bones(row.required("shot_bone")?),
        view_bone: row.required("view_bone")?.trim().to_owned(),
        rank: row.i32("rank")?,
        cannot_dismiss: parse_flag(row.required("cannot_dismiss")?),
        can_swap: parse_flag(row.required("can_swap")?),
        can_use_scuba: parse_flag(row.required("can_use_scuba")?),
    })
}

fn read_tech(row: &Row<'_>) -> Result<TechInfo, TableError> {
    Ok(TechInfo {
        sys_name: row.required("sys_name")?.trim().to_owned(),
        name: row.required("name")?.trim().to_owned(),
        size: TechSize::parse(row.required("size")?),
        kind: TechKind::parse(row.required("type")?),
        movepoints: row.i32("movepoints")?,
        basic_damage: TechDamage::parse(row, "basic_damage")?,
        additional_damage: TechDamage::parse(row, "additional_damage")?,
        death_damage: TechDamage::parse(row, "death_damage")?,
        death_radius: row.f32("death_radius")?,
        death_effect: text(row, "death_effect")?,
        range: row.f32("range")?,
        radius: row.f32("radius")?,
        accuracy: row.i32("accuracy")?,
        shots: row.i32("shots")?,
        quality: row.i32("quality")?,
        mp_shot: row.i32("mp_shot")?,
        shells_effect: text(row, "shells_effect")?,
        fall_off: row.i32("fall_off")?,
        weapon_icon: text(row, "weapon_icon")?,
        ammo_info: text(row, "ammo_info")?,
        skin: row.required("skin")?.trim().to_owned(),
        flash_effect: text(row, "flash_effect")?,
        trace_effect: text(row, "trace_effect")?,
        hit_effect: text(row, "hit_effect")?,
        shell: text(row, "shell")?,
        capacity: row.i32("capacity")?,
        dexterity: row.i32("dexterity")?,
        reaction: row.i32("reaction")?,
        sight_radius: row.i32("sight_radius")?,
        sight_angle: row.i32("sight_angle")?,
        drive: row.i32("drive")?,
        intelligence: row.i32("intelligence")?,
        armor: DamageType::parse(row.required("armor")?),
        health: row.i32("health")?,
        experience_for_kill: row.i32("expirience_for_kill")?,
        experience_for_hack: row.i32("expirience_for_hack")?,
        shot_sound: text(row, "shot_sound")?,
        move_sound: text(row, "move_sound")?,
        lazy_sound: text(row, "lazy_sound")?,
        damage_sound: text(row, "damage_sound")?,
        explode_sound: text(row, "explode_sound")?,
        engine_sound: text(row, "engine_sound")?,
        description: optional_text(row, "description")?,
        danger_points: row.i32("danger_points")?,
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

/// Код столбца `suit` из `armors.txt` — `[ДИЗ sub_535750]`: цепочка точных сравнений `norm`→1,
/// `suit1`→2, `suit2`→3, `suit3`→4, `suit4`→5, `scuba`→6; прочее у оригинала бросает
/// `CasusImprovisus`, порт даёт [`SuitCode::Norm`] с диагностикой вызывающего
/// (падать на гнилой строке данных хуже, чем рисовать базовый скин). Поле записи брони —
/// `ArmorInfo+0x64` (`[ДИЗ sub_53E580 @0x53EC52]`).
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
    /// Таблица suit-кодов — [ДИЗ sub_535750] байт в байт.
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

    /// Выбор скина: [ДАН people.txt hacker_*] x [ДАН armors.txt suit]: nohomoto -> suit1 ->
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
            quality: 30,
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
        assert_eq!(weapon.basic_quality, 30);
        // `weapons.txt` хранит дальность целым, поэтому `5.5` усекается — в ту же сторону, что
        // собственное `(int)` движка.
        assert_eq!(weapon.range, 5);
        // Один выстрел на спуск: `shots` в `tech.txt` — размер магазина, а не длина очереди.
        assert_eq!(weapon.qty_in_aim_shot, 1);
        assert_eq!(weapon.qty_in_auto_shot, 0);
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
}
