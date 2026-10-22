//! Формат сейва порта: модель, файлы слотов, проверка версии и отладочные швы «сохранить в
//! файл / загрузить кампанию из файла». Состав и жизненный цикл — оригинала (`sub_50EC10`,
//! `docs/saves-original-format.md`), байт-совместимости с `MSAV` нет.
//! * **Одна модель — несколько форматов.** [`SaveData`] — внутренняя модель, по кускам оригинала.
//!   Вокруг неё: JSON (единственный формат записи и чтения, [`save_to_file`]/[`load_from_file`]) и
//!   импорт `.sav` оригинала ([`msav`]).
//! * **Файлы** — `<игра>/saves/save0.json`…`save7.json`, `quicksave.json`: имена слотов — строки
//!   оригинала (`save0`…`save7` из `sub_47DEA0`, `os_quicksave` из F5/F9 `sub_465200`), каталог
//!   `saves` (`0x477610`) рядом с корнем игры.
//! * **Проверка** — `format = "kdr-save"` + `format_version`; чужая версия — [`SaveError::WrongVersion`],
//!   ≙ строка `Wrong save version` (`sub_427870`).
//! * **Порядок полей** [`SaveData`] = порядок кусков `sub_50EC10`; куски, которых в файле нет, —
//!   `None`. Интерфейс (панель SaveLoad, F5/F9, `-load`) — вне модуля.

#[cfg(test)]
mod autosave_tests;
#[cfg(test)]
mod hero_records_tests;
pub mod msav;
#[cfg(test)]
mod roster_tests;

use crate::data::Assets;
use crate::logic::carried::Carried;
use crate::logic::death::{DeathStrategy, WorldDrops};
use crate::logic::destroyed_memory::Memory as DestroyedMemory;
use crate::logic::door_memory::Memory as DoorMemory;
use crate::logic::hero_records::HeroRecord;
use crate::logic::kills::Kills;
use crate::logic::levels::SLOTS;
use crate::logic::movepoints::{Gait, Stance};
use crate::logic::placement::PopulationPlacement;
use crate::logic::pol::saves::{PolSaveError, SavePol};
use crate::logic::spawn::Section;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Имя формата в шапке JSON; несовпадение — [`SaveError::BadMagic`] (чужой файл).
pub const SAVE_FORMAT: &str = "kdr-save";

/// Версия формата порта. JSON: 9 — первая версия JSON. Новые куски добавляются полями `Option`:
/// JSON прежней версии читается, недостающий кусок — `None`. Версию поднимать только при
/// НЕСОВМЕСТИМОМ изменении (переименование, смена смысла поля).
pub const SAVE_FORMAT_VERSION: u32 = 9;

/// Ревизия куска «список допущенных героев» ([`SaveData::hero_roster_rev`]): `2` — список,
/// которому можно верить как есть (новая игра и загрузка заменяют его целиком). Первая ревизия —
/// кусок без отметки: его писали сборки, где список переживал новую игру и загрузку.
pub const HERO_ROSTER_REV: u32 = 2;

/// Самая старая версия JSON, которую читает эта сборка.
pub const SAVE_FORMAT_FIRST_JSON: u32 = 9;

/// Откуда взялась модель сейва — для подписи и диагностики, в поведение не входит.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SaveOrigin {
    /// Записан портом (JSON).
    Port,
    /// Импортирован из `.sav` оригинала (`MSAV`) этой версии.
    Msav {
        /// Версия `MSAV` (у 1.64 — 22).
        version: u32,
    },
    /// Переведён из прежнего формата порта (такие метки остались в уже записанных JSON).
    #[serde(other)]
    Converted,
}

/// Шапка сейва.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveHeader {
    /// Всегда [`SAVE_FORMAT`]; читается первым и гейтится.
    pub format: String,
    /// Версия формата: при записи [`SAVE_FORMAT_VERSION`]; вне `SAVE_FORMAT_FIRST_JSON..=SAVE_FORMAT_VERSION` — «Wrong save version».
    pub format_version: u32,
    /// Уровень записи — ключ секций дверей/счётчиков и подпись панели слотов.
    pub level: String,
    /// Эпизод кампании на момент записи.
    pub episode: i32,
    /// Фаза кампании на момент записи.
    pub phase: i32,
    /// Момент записи, unix-время.
    pub unix_time: u64,
    /// Имя слота: что игрок набрал в панели сохранения (`SaveLoad.txt` `edit`, `edit_length 18`), для F5 — `os_quicksave`. В оригинале это поле `description` самого файла сейва (`sub_47E750` читает его для подписи строки, `sub_47DEA0`).
    pub description: String,
    /// Откуда модель: порт, импорт `.sav`. В файле JSON порта — `port` или нет вовсе.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<SaveOrigin>,
    /// Метка перевода данных 1.8 (`data::convert_pc18::stamp_id`), с которой записан сейв: номера
    /// узлов реестра актов лежат на выводе переводчика. Решение координатора 2026-10-13: при
    /// несовпадении — предупреждение в журнал, сейв грузится ([`converter_mismatch`]). `None` —
    /// не 1.8 (или сейв старше поля).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converter: Option<String>,
}

/// Предел имени слота — `edit_length` виджета `edit` листа `SaveLoad.txt`: набор дальше восемнадцатого знака оригинал не принимает, а строка слота (330 px) рассчитана ровно на него.
pub const DESCRIPTION_MAX_CHARS: usize = 18;

/// Одна запись о том, что скрипт выставил отношения пары фракций; код —
/// [`crate::logic::alignment::Relation::code`] (нейтральные `0`, враг `1`, друг `2`), как пишет
/// оригинал.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveAlignment {
    /// Первая сторона.
    pub first: String,
    /// Вторая сторона.
    pub second: String,
    /// Код отношения [`crate::logic::alignment::Relation`].
    pub relation: i32,
}

/// Кусок `logic_spawner` (23) + `logic_enemy_detector` (11) — кампания.
/// Порядок полей = записи куска `sub_54AE70` (слот 1 спавнера): episode, phase, current level,
/// восемь выходов, затем запрещённые уровни; `pending_entry` ≙ `unk_70FD8C`, overrides ≙ состояние
/// менеджера фракций, `enemy_detector` ≙ его контейнеры (`sub_5744A0`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveCampaign {
    /// `dword_70FD6C`.
    pub episode: i32,
    /// `dword_70FD68`.
    pub phase: i32,
    /// Уровень, на котором кампания.
    pub current_level: String,
    /// `spawner+4…+99` — восемь ячеек `exit_N` строки `levels.txt` (`none` включительно).
    pub exits: [String; SLOTS],
    /// `dword_70FD80` — ЗАПРЕЩЁННЫЕ уровни, в порядке внесения.
    pub blocked: Vec<String>,
    /// `unk_70FD8C` — уровень, с которого пришли.
    pub pending_entry: Option<String>,
    /// `dword_70FD70` — сложность (`game.type`), `i32` между выходами и числом запретов (`sub_54AE70`). `None` — сейв порта старше поля: сложность остаётся от новой игры.
    #[serde(default)]
    pub difficulty: Option<i32>,
    /// Отношения, выставленные скриптом, в порядке выставления: при входе на уровень реплеятся
    /// поверх свежеразобранного `alignment.txt`.
    pub alignment_overrides: Vec<SaveAlignment>,
    /// Контейнеры `EnemyDetector` (`this+68`/`this+80`, писатель `sub_575330`): «убил члена фракции
    /// → вся фракция враг», поверх уровней — [`crate::logic::alignment::RuntimeEnemies`].
    pub enemy_detector: SaveEnemyDetector,
    /// Кусок `logic_first_phrase` `game.exe` 1.8 (`sub_55DBF0`) плюс множество «уже говорили»
    /// куска заданий: [`crate::logic::first_phrase::FirstPhraseMemory`]. Пустое не пишется; у
    /// сейвов без поля — пусто.
    #[serde(
        default,
        skip_serializing_if = "crate::logic::first_phrase::FirstPhraseMemory::is_empty"
    )]
    pub first_phrase: crate::logic::first_phrase::FirstPhraseMemory,
}

/// Кусок `logic_enemy_detector` (`sub_50EC10`, кусок 235): оба контейнера
/// [`crate::logic::alignment::RuntimeEnemies`] — пары (имя, подкоманда) `this+68` и (подкоманда,
/// имя) `this+80`, каждая в порядке ключей.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveEnemyDetector {
    /// `this+68`: (имя, подкоманда).
    pub name_to_subteams: Vec<(String, String)>,
    /// `this+80`: (подкоманда, имя).
    pub subteam_to_names: Vec<(String, String)>,
}

/// Кусок `logic_money` (5) — кошелёк, ≙ `sub_52BAD0` (`dword_703F60`, `byte_703F5C`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavePurse {
    /// Сумма без пересчёта «выключено ≙ [`crate::logic::trade::Purse::DISABLED_AMOUNT`]»: в файл
    /// идёт сырое значение, переключатель рядом.
    pub amount: i32,
    /// Считаются ли деньги вообще.
    pub enabled: bool,
}

/// Куски `logic_force/thing/entity_handbook` (15–17) — справочник, три архива целиком.
/// ПОРЯДОК УЗЛОВ ВАЖЕН: `nodes[0]` — свежайшая запись (архив кладёт в голову), итераторы оригинала
/// идут от головы.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveHandbook {
    /// Силы ≙ `0x70F5C4`.
    pub forces: Vec<crate::logic::handbook::Node>,
    /// Вещи ≙ `0x70F5C8`.
    pub things: Vec<crate::logic::handbook::Node>,
    /// Сущности ≙ `0x70F5CC`.
    pub entities: Vec<crate::logic::handbook::Node>,
}

/// Кусок `logic_levels` (7) — реестр посещённых карт.
/// Владелец — сцена (`GameScene::visited_levels` + `navigation_dirty`); здесь тип и место в файле.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveLevels {
    /// Карта реестра: уровни в порядке первого посещения.
    pub visited: Vec<String>,
    /// Есть ли непоказанные изменения для листа navigation.
    pub navigation_dirty: bool,
}

/// Одно тело куска `logic_entities` — вся живая запись реестра со своим номером слота и словом вида.
/// Нагрузка — [`PopulationPlacement`] целиком (позиции/HP/статы/инвентарь/стойки/`gone`/судьба
/// трупа), плюс носители и прилавок ([`crate::level::scene::Body`]).
/// ⛔ Рендер и шина НЕ едут: `drawn`/`drawn_parked`/`stance_pools`/`playing`/`bus` пересобираются
/// построением уровня.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveBody {
    /// Номер слота — он же адрес тела; расстановка номера — задача реестра, а не файла.
    pub number: usize,
    /// Слово вида (`+8` записи оригинала): раздел/сторона/«на карте»; писатель один (`set_team`),
    /// биты — часть мира.
    pub word: u32,
    /// Логическое состояние тела целиком.
    pub placement: PopulationPlacement,
    /// `N2` — в ком это тело сидит.
    pub carrier: Option<usize>,
    /// `N2` — сколько бойцов ОТРЯДА ИГРОКА в этом носителе.
    pub player_aboard: u32,
    /// `N2` — счётчик экипажа `[стратегия+8]`.
    pub crew_count: u32,
    /// `N2` — водитель `[стратегия+4]`, как его пишет слот 2 стратегии `sub_582AF0` `{ДИЗ 0x582B1A..0x582B4D}`:
    /// номер сущности за рулём либо `0` («место пусто»; номера реестра начинаются с единицы).
    /// `None` — поля в файле нет: сейв сборки, которая водителя не писала
    /// ([`crate::logic::carrier::CrewStrategy::restore`]); загрузка тогда ищет водителя среди
    /// сидящих тем же обходом, что высадка водителя.
    #[serde(default)]
    pub crew_driver: Option<usize>,
    /// Прилавок торговца — экземпляры, а не имена со счётчиком.
    pub stock: Option<Vec<Carried>>,
    /// Стратегия гибели (`+0x2C` сущности).
    pub death_strategy: DeathStrategy,
}

/// Кусок `rng`. ОТСТУПЛЕНИЕ: оригинал генератор в сейв НЕ пишет, порт пишет оба состояния
/// ([`crate::logic::rng::Lehmer`]) — иначе «сравнить следующий ход через новый процесс»
/// невыполнимо.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveRng {
    /// `0x702B44` — целочисленный поток.
    pub integer_state: u32,
    /// `0x702B4C` — вещественный поток.
    pub real_state: u32,
}

/// Один боец отряда в сейве, ≙ часть куска `logic_players` (14): состав/позы/номера отряда —
/// [`crate::logic::squad::SquadMember`]; без них лоад терял бы завербованных («номер сущности
/// завербованного переживает сейв/лоад»).
/// `items` — ключи колонок расстановки (`hands`/`backpack`/…): в живом типе `&'static str`, в файле
/// `String`, при восстановлении сводится по [`crate::logic::spawn::SPAWN_COLUMNS`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSquadMember {
    /// `sys_name` в `people.txt`.
    pub person: String,
    /// Метка строки расстановки.
    pub label: String,
    /// Экипировка по колонкам расстановки — уезжает на следующую карту при высадке.
    pub items: Vec<(String, Vec<String>)>,
    /// `GraphHuman+44` — бег/шаг.
    pub gait: Gait,
    /// `GraphHuman+48` — присед/стойка.
    pub stance: Stance,
    /// Номер сущности тела этого бойца; `None` — тела нет (погиб).
    pub body: Option<usize>,
}

/// Кусок `logic_players` (14) у порта: отряд целиком; сторона кольца — [`SaveData::turn_current`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSquad {
    /// Бойцы в порядке списка.
    pub members: Vec<SaveSquadMember>,
}

/// Одна поза камеры, ≙ [`crate::level::camera::CameraPose`] с расплющенным `Vec3` (glam без
/// serde-фичи, поза — три числа).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SaveCameraPose {
    /// Глаз камеры в мире.
    pub position: [f32; 3],
    /// Азимут, радианы.
    pub yaw_radians: f32,
    /// Тангаж, радианы.
    pub pitch_radians: f32,
}

/// Кусок порта: поза камеры игрока и возвратная поза вида «из глаз»
/// (`GameScene::person_camera_return`).
/// Полёт/фокус — переходное состояние кадра, не едет.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SaveCamera {
    /// Текущая поза.
    pub pose: SaveCameraPose,
    /// Откуда вылететь, когда вид из глаз закроется; `None` — камера не верхом на кости.
    pub person_return: Option<SaveCameraPose>,
}

/// Запись пула щитов `logic_shield_pool` (`sub_52E0C0`): точка, ходы жизни, радиус и имя эффекта; оригинал пишет их в этом порядке после байта-маркера `1`.
/// Живой эффект и его звук на загрузке заводятся заново от имени и точки (`sub_546DA0`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveShield {
    /// Основание цилиндра (`+0..8`).
    pub position: [f32; 3],
    /// Сколько ходов игрока осталось (`+12`).
    pub turns_left: i32,
    /// Радиус цилиндра (`+16`).
    pub radius: f32,
    /// Имя системы эффекта (`+24`).
    pub effect: String,
}

/// Запись пула брошенных камер `logic_camera_pool` (`AIUtilsDetail::CameraSpectator`, `sub_52D410`): точка (`+12..20`), ходы (`+24`), радиус обзора (`+28`), имя эффекта (`+36`), сторона бросившего (`+48`).
/// Сторона у порта — имя команды тела-бросавшего: у оригинала это число `sub_516670`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveThrownCamera {
    /// Где камера лежит.
    pub position: [f32; 3],
    /// Сколько ходов игрока осталось.
    pub turns_left: i32,
    /// Радиус обзора (колонка `range`).
    pub range: f32,
    /// Имя системы эффекта (`effects_visuals`).
    pub effect: String,
    /// Команда бросавшего: камера не видит своих.
    pub team: String,
}

/// Запись горящей земли (`AIUtilsDetail::RiskSiteImp`, секция `logic_risk_area`, `sub_52DF70`): сколько ходов горит (`+8`), урон за пятый шаг (`+4`), три клетки клина и центроид эффекта `ground_flame`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveGroundFire {
    /// Центроид клина, где играет эффект.
    pub position: [f32; 3],
    /// Ходов до погасания.
    pub turns: u32,
    /// Урон огня.
    pub amount: f32,
    /// Клетки клина `[A, B, центр]`.
    pub cells: [usize; 3],
}

/// Кусок `logic_depot` (13): активное окно-хранилище (`StoreBoxGround2`).
/// Открытость окна — состояние кадра, при восстановлении `open → false`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveDepot {
    /// Имя контейнера — ключ полки.
    pub name: String,
    /// Остаток полки в порядке набора.
    pub items: Vec<Carried>,
    /// Ключ активной полки (`<карта>:<имя>`); пусто в старых сейвах.
    #[serde(default)]
    pub key: String,
    /// Полки всех вскрытых контейнеров по ключам менеджера `sub_5C5270` (`<карта>:<имя>`).
    #[serde(default)]
    pub shelves: std::collections::BTreeMap<String, Vec<Carried>>,
}

/// Кусок `logic_player_spectator`: наблюдатель команды игрока — кого отряд когда-либо видел (ключи
/// матрицы), кто нарисован для стороны 4 (байт `+0x17+слот` метки тела, `sub_5ACC60`/`sub_5ACED0`)
/// и значки врагов по порядку. Номера — номера тел куска `entities`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSpectator {
    /// «Уже видели» — ключи строки командного наблюдателя.
    pub ever_seen: Vec<usize>,
    /// Нарисованы для стороны игрока (туман снят).
    pub drawn: Vec<usize>,
    /// Значки врагов в порядке номеров на значках.
    pub enemy_icons: Vec<usize>,
}

/// Труп человека — объект показа куска `CPOOL` оригинала (`Person::vt[28]` = `sub_4463A0`): облик,
/// место, поворот, движение «смерть», предмет в руке. Записи реестра у трупа нет: на загрузке он
/// строится заново тем же путём рисования, что живое тело ([`crate::level::scene`]), из строки
/// людей по `person` и двух предметов, решающих картинку (`held` — в руке, `armor` — надетый
/// облик).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveCorpse {
    /// Номер тела при жизни — память, не ключ.
    pub was_number: usize,
    /// `sys_name` строки людей/торговцев.
    pub person: String,
    /// Раздел строки.
    pub section: Section,
    /// Сторона при жизни.
    pub team: String,
    /// Метка строки расстановки.
    pub label: String,
    /// Регион строки расстановки.
    pub zone: String,
    /// Номер строки расстановки.
    pub record: usize,
    /// Где лежит.
    pub position: [f32; 3],
    /// Хранимый курс, градусы.
    pub facing_degrees: f32,
    /// Умер присевшим: строка клипов смерти — присевшего блока.
    pub crouching: bool,
    /// Предмет в руке при смерти (модель в руке трупа).
    pub held: Option<Carried>,
    /// Надетая броня при смерти (облик трупа).
    pub armor: Option<Carried>,
    /// Выбранный вариант клипа смерти (`+0x160`).
    pub death_clip: Option<usize>,
    /// Ушла ли со смертью и запись реестра (`{ДИЗ 0x518C28}`).
    pub orphaned: bool,
}

/// Тело сейва: шапка + куски. Порядок полей = порядок кусков `sub_50EC10`; незаполненные куски — `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveData {
    /// Шапка с гейтом.
    pub header: SaveHeader,
    /// `logic_spawner` (23) + `logic_enemy_detector` (11): кампания.
    pub campaign: Option<SaveCampaign>,
    /// `logic_news` (4) + `logic_diary` (6) + носитель «PoL::Persistent»: живое состояние
    /// скриптовой кампании.
    pub pol: Option<SavePol>,
    /// `logic_money` (5): кошелёк.
    pub purse: Option<SavePurse>,
    /// `logic_force/thing/entity_handbook` (15–17).
    pub handbook: Option<SaveHandbook>,
    /// `logic_levels` (7): реестр карт.
    pub levels_visited: Option<SaveLevels>,
    /// `logic_entities` (1): все живые записи реестра тел, по возрастанию номера.
    pub entities: Option<Vec<SaveBody>>,
    /// `logic_bureau` (3) + `level_*_dead_list` (18–21): счётчики убитых и поимённые вето.
    /// В файле живой [`Kills`] — он уже плоский.
    pub kills: Option<Kills>,
    /// `logic_objects_mgr` (10): память дверей/употреблённого всех карт (≙ `levels.dat`;
    /// ОТСТУПЛЕНИЕ — один файл).
    /// В файле живой [`DoorMemory`].
    pub doors: Option<DoorMemory>,
    /// Поза камеры игрока: кусок ПОРТА (оригинальный `logic_camera_pool` хранит брошенные камеры, см. [`SaveData::thrown_cameras`]).
    pub camera: Option<SaveCamera>,
    /// `logic_depot` (13): активное окно-хранилище.
    pub depot: Option<SaveDepot>,
    /// `logic_players` (14), кольцо: чья очередь ([`crate::logic::turn_ring::NO_TURN`]
    /// включительно); отряд того же куска — [`SaveData::squad`].
    pub turn_current: Option<usize>,
    /// `logic_players` (14), отряд: состав/позы/номера тел (нужны для вербовки).
    pub squad: Option<SaveSquad>,
    /// `rng`: оба состояния [`crate::logic::rng::Lehmer`] (ОТСТУПЛЕНИЕ, оригинал не пишет).
    pub rng: Option<SaveRng>,
    /// Разбросанное по полу (дроп с трупа/рук): у оригинала это сущности куска `logic_entities`, у
    /// порта [`WorldDrops`]; едет с дырками, чтобы индексы дропов не поехали.
    pub ground: Option<WorldDrops<Carried>>,
    /// ≙ сериализация `sub_56D630`: список взломанных роботов `GameScreen::HackVehicleMgr` — номера
    /// сущностей в порядке взлома.
    /// Это СОСТОЯНИЕ, не производная: оригинал при записи пишет eid каждого узла (+ терминатор),
    /// при чтении чистит список и восстанавливает поиском сущности по eid. У порта eid = номер
    /// слота реестра (`SaveBody::number`). `None` — файл версии ≤ 4.
    #[serde(default)]
    pub hacked_vehicles: Option<Vec<usize>>,
    /// ≙ секция `logic_objects_mgr` оригинала (серийная пара `sub_57A810`): имена DynObject-наборов + БАЙТ на имя — «фаза > 0.5» ({ПСК `sub_522C10`}); при чтении `sub_524280` находит сущность
    /// по имени и ставит фазу (`SetOpen sub_4367F0`). Порт кладёт ОТКРЫТЫЕ наборы сцены (байт 1):
    /// закрытые восстанавливает свежая сборка (все двери строятся запертыми). `None` — файл версии
    /// ≤ 5.
    #[serde(default)]
    pub door_phases: Option<Vec<(String, u8)>>,
    /// Остаток патронов машин, которые уже стреляли: (номер тела, остаток) — `VehicleContext+0x44`, его пишет `sub_518A20` в кусок сущности. ОТСТУПЛЕНИЕ порта: отдельным куском, а не словом `SaveBody` (запись тела сравнивается и читается старыми сейвами как есть). Тела без записи после загрузки несут начальный остаток (колонка `shots` строки `tech.txt`); `None` — файл без куска.
    #[serde(default)]
    pub machine_ammo: Option<Vec<(usize, i32)>>,
    /// YOLO «Безоружная техника высаживает водителя» (`port.yolo.disarmed_driver`): номера машин, из которых водитель уже вышел. У оригинала куска нет; `None` — файл без куска (никто не выходил).
    #[serde(default)]
    pub dismounted_machines: Option<Vec<usize>>,
    /// `logic_shield_pool`: стоящие силовые щиты, по порядку гнёзд пула. `None` — файл без куска.
    pub shields: Option<Vec<SaveShield>>,
    /// `logic_camera_pool`: брошенные камеры.
    pub thrown_cameras: Option<Vec<SaveThrownCamera>>,
    /// `logic_risk_area`: горящая земля.
    pub ground_fires: Option<Vec<SaveGroundFire>>,
    /// `logic_level_data` (образ `levels.dat`, кусок `level_objects_data`): разрушенное на всех
    /// картах — стёкла, ящики, двери, снесённые взрывом или `destruct`.
    pub destroyed: Option<DestroyedMemory>,
    /// Хвост `game_logic` (`sub_57B220`, версия `MSAV` ≥ 0x10): записи героев, ушедших с карты, —
    /// вещи, импланты, прокачка, опыт.
    pub hero_records: Option<Vec<(String, HeroRecord)>>,
    /// `logic_player_spectator`: память «кого видели», нарисованность и значки.
    pub spectator: Option<SaveSpectator>,
    /// `CPOOL`: трупы людей текущей карты (техника обломков не оставляет).
    pub corpses: Option<Vec<SaveCorpse>>,
    /// Аналог куска `logic_helper` доремастера (`sub_55DBF0`): состояние «Помощника» — общий байт «показывать помощника» и слова автоматов ([`crate::logic::helper::SaveHelper`]). Расхождение с 1.64 помечено в `docs/spec-b3a-helper.md`. `None` — файл без куска (старые сейвы читаются: помощники строятся заново).
    #[serde(default)]
    pub helper: Option<crate::logic::helper::SaveHelper>,
    /// YOLO «извлечение имплантов с последствиями»: у каких тел вынули имплант и штраф ещё не прошёл ([`SaveImplantPenalty`]). Оригинал таких полей не знает; кусок ПОРТА верхнего уровня, а не поля в `SaveBody`/`PopulationPlacement` (вложенные типы общие с остальной моделью). `None`/нет в файле — штрафов нет (старые сейвы читаются).
    #[serde(default)]
    pub implant_penalties: Option<Vec<SaveImplantPenalty>>,
    /// Список допущенных героев (`add_hero`/`force_add_hero`/`remove_hero`): `sys_id` и счётчик узла. {ДИЗ sub_5C2A50} секция `logic_scr_scenes` зовёт `sub_5CA090()` + `sub_5CAE80(поток, версия)`; читатель берёт слово-метку (≥ `0xFFFFFFFE`), число пар и пары «строка, i32». Без куска после загрузки никто не допущен и вербовка закрыта. `None` — файл без куска (старые сейвы: список пуст, как раньше).
    #[serde(default)]
    pub hero_roster: Option<Vec<(String, i32)>>,
    /// Ревизия [`SaveData::hero_roster`] — отметка порта, у оригинала её нет. [`HERO_ROSTER_REV`]:
    /// список писала сборка, где новая игра и загрузка заменяют его целиком, ему можно верить как
    /// есть. `None` — сейв более ранней сборки: список протекал из прошлой партии или прошлого сейва
    /// того же запуска (или его нет вовсе), и загрузка восстанавливает его из состояния скриптов
    /// ([`crate::logic::pol::hero_tally`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hero_roster_rev: Option<u32>,
    /// YOLO «статистика игры» ([`crate::logic::game_stats`]): убитые отрядом и закрытые задания за партию. Кусок ПОРТА, у оригинала его нет; `None`/нет в файле (старый сейв порта, импорт `.sav`) — счёт с нуля.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_stats: Option<crate::logic::game_stats::GameStats>,
    /// {РЕШ YOLO} Память машин, на которых ездил отряд ([`crate::logic::vehicle_memory`]): куда уехали, где брошены, что уничтожено. Кусок ПОРТА; `None`/нет в файле — сейв до памяти машин: память пуста, а машину, которой прежняя сборка навсегда ставила сторону отряда, загрузка возвращает ничьей ([`crate::level::scene::GameScene`], `repair_squad_cars_of_old_saves`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vehicles: Option<crate::logic::vehicle_memory::Memory>,
}

/// Незавершённые последствия извлечения импланта у одного тела ([`crate::logic::implant_fade`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveImplantPenalty {
    /// Номер тела (слот реестра, как `SaveBody::number`).
    pub number: usize,
    /// Тело ещё обездвижено до начала своего хода.
    pub shock: bool,
    /// Незавершённые штрафы по каналам.
    pub fades: Vec<crate::logic::implant_fade::ImplantFade>,
}

impl SaveData {
    /// Пустая модель: шапка текущего формата без уровня и все куски `None`. Основа для переводчиков
    /// (`.sav`): заполняют то, что знают, остальное остаётся пустым.
    #[must_use]
    pub fn empty_body() -> Self {
        Self {
            header: SaveHeader {
                format: SAVE_FORMAT.to_owned(),
                format_version: SAVE_FORMAT_VERSION,
                level: String::new(),
                episode: 0,
                phase: 0,
                unix_time: 0,
                description: String::new(),
                origin: None,
                converter: None,
            },
            campaign: None,
            pol: None,
            purse: None,
            handbook: None,
            levels_visited: None,
            entities: None,
            kills: None,
            doors: None,
            camera: None,
            depot: None,
            turn_current: None,
            squad: None,
            rng: None,
            ground: None,
            hacked_vehicles: None,
            door_phases: None,
            machine_ammo: None,
            dismounted_machines: None,
            shields: None,
            thrown_cameras: None,
            ground_fires: None,
            destroyed: None,
            hero_records: None,
            spectator: None,
            corpses: None,
            helper: None,
            implant_penalties: None,
            hero_roster: None,
            hero_roster_rev: None,
            game_stats: None,
            vehicles: None,
        }
    }
}

/// Чем не удалось прочитать сейв.
/// [`SaveError::WrongVersion`] ≙ проверка оригинала `sub_427870` (строка `Wrong save version`).
#[derive(Debug)]
pub enum SaveError {
    /// Файла нет или не записался.
    Io(std::io::Error),
    /// Байты не раскладываются в [`SaveData`] (обрыв, чужой формат): текст ошибки разборщика (JSON, `MSAV`).
    Format(String),
    /// Не сейв порта: ни JSON с `format = "kdr-save"`, ни `MSAV`.
    BadMagic,
    /// Чужая версия формата: файл не порт этой сборки понимает.
    WrongVersion {
        /// Что в файле.
        found: u32,
    },
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Io(error) => write!(formatter, "save file: {error}"),
            SaveError::Format(error) => write!(formatter, "save file is not a KDR save: {error}"),
            SaveError::BadMagic => write!(formatter, "not a KDR save (unknown format)"),
            SaveError::WrongVersion { found } => write!(
                formatter,
                "wrong save version {found}, this build understands {SAVE_FORMAT_FIRST_JSON}..={SAVE_FORMAT_VERSION}"
            ),
        }
    }
}

impl std::error::Error for SaveError {}

/// Слоты сейва. Регулярные — **восемь** строк списка панели: `sub_47D1A0` строит 8 пар виджетов,
/// `sub_47DEA0` заполняет их файлами `save0`…`save7` (glob `save*.sav` в `Saves`; пустые
/// `save0`/`save1` — прочерками `------------------`, пустые `save2`+ — пустым текстом). Быстрый
/// слот `os_quicksave` в списке НЕ живёт (glob его не подбирает): у оригинала быстрого СЛОТА-ФАЙЛА
/// нет — F5/F9 ротируют регулярную пару `save0`↔`save1`
/// ([`quick_save_target`]/[`quick_load_source`], подпись `os_quicksave`);
/// `quicksave.json` — файл быстрого слота порта для `-load quicksave`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveSlot {
    /// `save0`.
    Zero,
    /// `save1`.
    One,
    /// `save2`.
    Two,
    /// `save3`.
    Three,
    /// `save4`.
    Four,
    /// `save5`.
    Five,
    /// `save6`.
    Six,
    /// `save7`.
    Seven,
    /// `os_quicksave` — быстрый слот F5/F9, мимо списка панели.
    Quick,
}

impl SaveSlot {
    /// Имя слота, как пишет оригинал (`sub_47DEA0`: `"save" + номер`): что покажет панель и что
    /// принимает `-load`.
    #[must_use]
    pub fn original_name(self) -> &'static str {
        match self {
            SaveSlot::Zero => "save0",
            SaveSlot::One => "save1",
            SaveSlot::Two => "save2",
            SaveSlot::Three => "save3",
            SaveSlot::Four => "save4",
            SaveSlot::Five => "save5",
            SaveSlot::Six => "save6",
            SaveSlot::Seven => "save7",
            SaveSlot::Quick => "os_quicksave",
        }
    }

    /// Имя файла порта: строка оригинала + `.json`, кроме быстрого — он `quicksave.json` (роль
    /// `os_quicksave` — в [`Self::original_name`]).
    #[must_use]
    pub fn file_name(self) -> String {
        format!("{}.json", self.file_stem())
    }

    /// Основа имени файла без расширения.
    fn file_stem(self) -> &'static str {
        match self {
            SaveSlot::Quick => "quicksave",
            regular => regular.original_name(),
        }
    }
}

/// Путь ЗАПИСИ слота: `<каталог сейвов>/<слот>.json`; сам каталог `<корень игры>/saves`
/// (`0x477610`) вызывающие берут как `assets.base.join("saves")` — здесь `saves` не добавляется
/// второй раз.
#[must_use]
pub fn slot_path(saves_dir: &Path, slot: SaveSlot) -> PathBuf {
    saves_dir.join(slot.file_name())
}

/// Путь ЧТЕНИЯ слота: JSON порта (`<слот>.json`); если его нет, а рядом лежит сейв оригинала
/// (`<слот>.sav`, имена оригинала `save0`…`save7`) — он. Нет ни того, ни другого — путь JSON
/// (чтение даст [`SaveError::Io`]).
#[must_use]
pub fn slot_read_path(saves_dir: &Path, slot: SaveSlot) -> PathBuf {
    let json = slot_path(saves_dir, slot);
    if !json.is_file() && slot != SaveSlot::Quick {
        let original = saves_dir.join(format!("{}.sav", slot.original_name()));
        if original.is_file() {
            return original;
        }
    }
    json
}

/// Занят ли слот (есть JSON).
#[must_use]
pub fn slot_occupied(saves_dir: &Path, slot: SaveSlot) -> bool {
    slot_read_path(saves_dir, slot).is_file()
}

/// ≙ `sub_465200`/`sub_4649F0` {ПСК}: отметка времени слота для ротации квиксейва.
/// Живой файл — mtime; ОТСУТСТВУЮЩИЙ или нечитаемый — ноль (самый старый): так ведёт себя
/// `sub_4649F0` на провале stat.
fn quick_slot_stamp(saves_dir: &Path, slot: SaveSlot) -> u64 {
    std::fs::metadata(slot_read_path(saves_dir, slot))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|moment| moment.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Цель ЗАПИСИ квиксейва — более СТАРЫЙ из `save0`/`save1` по mtime (`sub_465200`: `mtime(save0) <=
/// mtime(save1) ? save0 : save1`; обе пусты — `save0`).
/// Отдельного быстрого файла у оригинала НЕТ: F5 пишет в регулярную пару, подпись — `os_quicksave`.
#[must_use]
pub fn quick_save_target(saves_dir: &Path) -> SaveSlot {
    if quick_slot_stamp(saves_dir, SaveSlot::Zero) <= quick_slot_stamp(saves_dir, SaveSlot::One) {
        SaveSlot::Zero
    } else {
        SaveSlot::One
    }
}

/// Источник ЧТЕНИЯ квиклоада (F9) — более СВЕЖИЙ из пары (`sub_465200` в направлении «load»
/// выбирает `save0` только при СТРОГО новом mtime; равные — `save1`). После F5 свежим становится
/// только что записанный слот.
#[must_use]
pub fn quick_load_source(saves_dir: &Path) -> SaveSlot {
    if quick_slot_stamp(saves_dir, SaveSlot::Zero) > quick_slot_stamp(saves_dir, SaveSlot::One) {
        SaveSlot::Zero
    } else {
        SaveSlot::One
    }
}

/// YOLO «автосейв перед концом хода» ({ОТСТ решение владельца}) пишет в `save0`: верхняя быстрая строка панели, F5 по-прежнему ротирует пару и может её перезаписать.
pub const AUTOSAVE_TURN_SLOT: SaveSlot = SaveSlot::Zero;
/// YOLO «автосейв при смене карты» ({ОТСТ решение владельца}) пишет в `save1` — вторую быструю строку.
pub const AUTOSAVE_LEVEL_SLOT: SaveSlot = SaveSlot::One;

/// Подпись автосейва по шаблону: `YYYY` — год, `YY` — две цифры года, `MM` — месяц, `DD` — день, `HH` — час, `mm` — минуты, `ss` — секунды, остальное как есть. Результат обрезается до [`DESCRIPTION_MAX_CHARS`] — больше строка панели не вмещает; пустой шаблон даёт пустую подпись.
#[must_use]
pub fn autosave_description(template: &str, now: time::OffsetDateTime) -> String {
    const TOKENS: [&str; 7] = ["YYYY", "YY", "MM", "DD", "HH", "mm", "ss"];
    let mut out = String::new();
    let mut rest = template;
    while let Some(first) = rest.chars().next() {
        let Some(token) = TOKENS.iter().find(|token| rest.starts_with(**token)) else {
            out.push(first);
            rest = &rest[first.len_utf8()..];
            continue;
        };
        let value = match *token {
            "YYYY" => format!("{:04}", now.year()),
            "YY" => format!("{:02}", now.year().rem_euclid(100)),
            "MM" => format!("{:02}", u8::from(now.month())),
            "DD" => format!("{:02}", now.day()),
            "HH" => format!("{:02}", now.hour()),
            "mm" => format!("{:02}", now.minute()),
            _ => format!("{:02}", now.second()),
        };
        out.push_str(&value);
        rest = &rest[token.len()..];
    }
    out.trim().chars().take(DESCRIPTION_MAX_CHARS).collect()
}

/// Записать сейв: JSON с отступами (читается любым редактором; порядок полей — порядок кусков
/// [`SaveData`]). Несовместимое изменение состава — поднимай [`SAVE_FORMAT_VERSION`].
///
/// # Errors
/// [`SaveError::Format`] — не сериализовалось, [`SaveError::Io`] — не записалось.
pub fn save_to_file(path: impl AsRef<Path>, data: &SaveData) -> Result<(), SaveError> {
    let bytes = to_json(data)?;
    let path = path.as_ref();
    // Каталога `saves` у свежей установки нет — создаём при первой записи.
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).map_err(SaveError::Io)?;
    }
    // Сначала во временный файл рядом, затем переименование: оборванная запись не портит слот.
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    std::fs::write(&temporary, bytes).map_err(SaveError::Io)?;
    std::fs::rename(&temporary, path).map_err(SaveError::Io)
}

/// Модель в байты JSON (то, что пишет [`save_to_file`]).
///
/// # Errors
/// [`SaveError::Format`] — не сериализовалось.
pub fn to_json(data: &SaveData) -> Result<Vec<u8>, SaveError> {
    serde_json::to_vec_pretty(data).map_err(|error| SaveError::Format(error.to_string()))
}

/// Разобрать байты сейва любого понимаемого формата: JSON порта, `.sav` оригинала.
///
/// # Errors
/// Как у [`load_from_file`].
pub fn from_bytes(bytes: &[u8]) -> Result<SaveData, SaveError> {
    if msav::looks_like_msav(bytes) {
        return Err(SaveError::Format(
            "это сейв оригинала (.sav): его переводят с каталогом игры, см. from_bytes_with"
                .to_owned(),
        ));
    }
    from_json_bytes(bytes)
}

/// То же, что [`from_bytes`], но `.sav` оригинала переводится в модель порта (нужен каталог игры).
///
/// # Errors
/// Как у [`load_from_file`], плюс отказы перевода `.sav` ([`msav::import`]).
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn from_bytes_with(bytes: &[u8], assets: &Assets) -> Result<SaveData, SaveError> {
    if msav::looks_like_msav(bytes) {
        return msav::import(bytes, assets).map(|(data, _)| data);
    }
    from_json_bytes(bytes)
}

/// Прочитать сейв с проверкой, `.sav` оригинала переводится (нужен каталог игры).
///
/// # Errors
/// Как у [`load_from_file`], плюс отказы перевода `.sav`.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "не подключён"))]
pub fn load_from_file_with(path: impl AsRef<Path>, assets: &Assets) -> Result<SaveData, SaveError> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(SaveError::Io)?;
    let mut data = from_bytes_with(&bytes, assets)?;
    if data.header.unix_time == 0 {
        data.header.unix_time = std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|moment| moment.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |elapsed| elapsed.as_secs());
    }
    Ok(data)
}

fn from_json_bytes(bytes: &[u8]) -> Result<SaveData, SaveError> {
    let first = bytes.iter().find(|byte| !byte.is_ascii_whitespace());
    if first != Some(&b'{') {
        return Err(SaveError::BadMagic);
    }
    let data: SaveData =
        serde_json::from_slice(bytes).map_err(|error| SaveError::Format(error.to_string()))?;
    if data.header.format != SAVE_FORMAT {
        return Err(SaveError::BadMagic);
    }
    if !(SAVE_FORMAT_FIRST_JSON..=SAVE_FORMAT_VERSION).contains(&data.header.format_version) {
        return Err(SaveError::WrongVersion {
            found: data.header.format_version,
        });
    }
    Ok(data)
}

/// Прочитать сейв с проверкой. Формат узнаётся по содержимому, не по расширению: JSON порта,
/// `.sav` оригинала (`MSAV`).
///
/// # Errors
/// [`SaveError::Io`] — файла нет; [`SaveError::Format`] — байты не раскладываются;
/// [`SaveError::BadMagic`] — чужой файл; [`SaveError::WrongVersion`] — другая версия (≙ `Wrong
/// save version`): сцена обязана выжить, загрузки не будет.
pub fn load_from_file(path: impl AsRef<Path>) -> Result<SaveData, SaveError> {
    let bytes = std::fs::read(path).map_err(SaveError::Io)?;
    from_bytes(&bytes)
}

/// Почему [`capture`] не снял ничего: кампании в этом потоке нет.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureError {
    /// [`crate::logic::campaign::peek`] и [`crate::logic::pol::runtime::peek`] оба ответили `None`
    /// — сохранять нечего.
    NoCampaign,
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self::NoCampaign = self;
        write!(formatter, "no live campaign to save")
    }
}

impl std::error::Error for CaptureError {}

/// Отладочный шов: снять ЖИВУЮ кампанию (синглтоны `logic::campaign` + `logic::pol::runtime`) в
/// [`SaveData`]. Куски со сцены (тела, кошелёк, справочник, реестр карт, двери, камера, прилавок,
/// кольцо, генератор, пол) снимает [`crate::level::scene::GameScene::snapshot`].
///
/// # Errors
/// [`CaptureError::NoCampaign`] — в этом потоке кампания не поднята.
#[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
pub fn capture() -> Result<SaveData, CaptureError> {
    let campaign = crate::logic::campaign::peek(crate::logic::campaign::Campaign::saved);
    let pol = crate::logic::pol::runtime::peek(crate::logic::pol::runtime::PolRuntime::snapshot);
    let (Some(campaign), Some(pol)) = (campaign, pol) else {
        return Err(CaptureError::NoCampaign);
    };
    let (level, episode, phase) = (
        campaign.current_level.clone(),
        campaign.episode,
        campaign.phase,
    );
    Ok(SaveData {
        header: SaveHeader {
            format: SAVE_FORMAT.to_owned(),
            format_version: SAVE_FORMAT_VERSION,
            level,
            episode,
            phase,
            unix_time: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_secs())
                .unwrap_or_default(),
            // Имя слота ставит записывающий (панель сохранения, F5): снимок мира его не знает.
            description: String::new(),
            origin: Some(SaveOrigin::Port),
            // Отладочный шов без каталога игры: метки перевода 1.8 он не знает.
            converter: None,
        },
        campaign: Some(campaign),
        pol: Some(pol),
        purse: None,
        handbook: None,
        levels_visited: None,
        entities: None,
        kills: None,
        doors: None,
        camera: None,
        depot: None,
        turn_current: None,
        squad: None,
        rng: None,
        ground: None,
        // Кусок сцены (снимает `GameScene::snapshot`), сюда не попадает.
        hacked_vehicles: None,
        // Фазы дверей — тоже кусок сцены.
        door_phases: None,
        machine_ammo: None,
        dismounted_machines: None,
        shields: None,
        thrown_cameras: None,
        ground_fires: None,
        destroyed: Some(crate::logic::destroyed_memory::with(|memory| {
            memory.clone()
        })),
        hero_records: Some(crate::logic::hero_records::all()),
        // Наблюдатель и трупы — куски сцены.
        spectator: None,
        corpses: None,
        helper: crate::logic::helper::saved(),
        // Кусок сцены (снимает `GameScene::snapshot`).
        implant_penalties: None,
        hero_roster: Some(crate::logic::squad::roster::peek(|roster| roster.saved())),
        hero_roster_rev: Some(HERO_ROSTER_REV),
        game_stats: Some(crate::logic::game_stats::snapshot()),
        vehicles: Some(crate::logic::vehicle_memory::snapshot()),
    })
}

/// Восстановить всё, что не зависит от сцены, из [`SaveData`] в живые синглтоны: кампанию, живое
/// PoL ([`crate::logic::pol::runtime::restore`]: пересборка реестра обычным путём + тихая
/// перезапись), счётчики убитых и память дверей. Вызывается ДО построения сцены: свежая расстановка
/// обязана пройти вето уже восстановленных списков убитых и получить восстановленную память дверей.
/// Куски сцены перезаписывает [`crate::level::scene::GameScene::apply_loaded`] ПОСЛЕ построения.
///
/// # Errors
/// [`PolSaveError`] — поиндексные куски не сошлись со свежесобранным реестром.
/// Предупреждение, если сейв 1.8 записан с другим переводом данных, чем подключён сейчас: номера
/// узлов реестра актов могли сдвинуться. `None` — совпадает или сравнивать нечего.
#[must_use]
pub fn converter_mismatch(data: &SaveData, assets: &Assets) -> Option<String> {
    let current = assets.converted().map(|converted| converted.stamp.as_str());
    match (data.header.converter.as_deref(), current) {
        (Some(saved), Some(now)) if saved != now => Some(format!(
            "сейв записан с переводом данных 1.8 {saved}, сейчас {now}: задания и сцены могут \
             восстановиться не на свои места"
        )),
        (None, Some(now)) => Some(format!(
            "сейв без метки перевода данных 1.8, сейчас {now}: задания и сцены могут \
             восстановиться не на свои места"
        )),
        _ => None,
    }
}

pub fn apply(data: &SaveData, assets: &Assets) -> Result<(), PolSaveError> {
    if let Some(warning) = converter_mismatch(data, assets) {
        eprintln!("kdrport saves: {warning}");
    }
    if let Some(campaign) = &data.campaign {
        crate::logic::campaign::with(|live| live.apply_saved(campaign));
    }
    if let Some(pol) = &data.pol {
        crate::logic::pol::runtime::restore(assets, pol)?;
    }
    if let Some(kills) = &data.kills {
        crate::logic::kills::with(|live| *live = kills.clone());
    }
    if let Some(doors) = &data.doors {
        crate::logic::door_memory::with(|live| *live = doors.clone());
    }
    // Разрушенное и записи героев — тоже до построения: вход на карту применяет разрушенное
    // (`restore_destroyed_objects`), а посадка героя читает его запись.
    if let Some(destroyed) = &data.destroyed {
        crate::logic::destroyed_memory::with(|live| *live = destroyed.clone());
    }
    // Записи героев ЗАМЕНЯЮТСЯ всегда: {ДИЗ} чтение хвоста `game_logic` `sub_57B220` начинается с
    // очистки хранилища (`0x57B54F call 0x57C070`). Сейв без куска (ранняя сборка порта) записей не
    // несёт, а вывести их не из чего — вещи и прокачка ушедшего героя нигде больше не лежат: загрузка
    // оставляет хранилище пустым, а не записи прошлой партии.
    match &data.hero_records {
        Some(records) => crate::logic::hero_records::replace_all(records),
        None => {
            crate::logic::hero_records::reset();
            eprintln!(
                "kdrport saves: в сейве нет записей героев (ранняя сборка) -- ушедшие с карты герои вернутся без своих вещей и прокачки"
            );
        }
    }
    // Список допущенных ЗАМЕНЯЕТСЯ всегда, есть кусок или нет: {ДИЗ} чтение `sub_5C2A50` начинается со
    // стёрки `sub_5C2970` → `sub_5CAC80` (таблица `+0x8C`), потом пары `sub_5CAE80`.
    let roster = saved_or_rebuilt_roster(data);
    crate::logic::squad::roster::with(|live| live.restore(&roster));
    // Счёт партии ставится всегда: сейв без куска (старый сейв порта, импорт `.sav` оригинала) — нули, а не счёт той партии, что шла до загрузки.
    crate::logic::game_stats::replace(data.game_stats.as_ref());
    // Память машин — тоже целиком: без куска пуста, а не память той партии, что шла до загрузки.
    crate::logic::vehicle_memory::apply(data.vehicles.as_ref());
    Ok(())
}

/// Список допущенных героев, который ляжет в живой синглтон при загрузке `data`.
///
/// Сейв ревизии [`HERO_ROSTER_REV`] (и импорт `.sav` оригинала) — как записан. Сейв без отметки
/// писали сборки, где список переживал новую игру и загрузку другого сейва: в нём бывает и чужое
/// (герой прошлой партии), и недостающее (сейв ещё без куска загружался поверх пустого списка, и
/// закрытая до того вербовка Джерома пропадала навсегда). Для такого сейва `{ВЫВ решение порта}`
/// список строится заново из ЕГО ЖЕ состояния скриптов — суммой исполненных глаголов героя
/// ([`crate::logic::pol::registry::Registry::executed_hero_tally`]; почему так можно и где это приближение —
/// в доке [`crate::logic::pol::hero_tally`]), а записанный список не берётся вовсе. Без куска
/// скриптов строить не из чего — список пуст.
fn saved_or_rebuilt_roster(data: &SaveData) -> Vec<(String, i32)> {
    if let (Some(roster), Some(rev)) = (&data.hero_roster, data.hero_roster_rev) {
        if rev >= HERO_ROSTER_REV {
            return roster.clone();
        }
    }
    if data.pol.is_none() {
        return Vec::new();
    }
    let rebuilt: Vec<(String, i32)> = crate::logic::pol::runtime::peek(|runtime| {
        runtime
            .registry()
            .executed_hero_tally()
            .into_iter()
            .collect()
    })
    .unwrap_or_default();
    eprintln!(
        "kdrport saves: список допущенных героев восстановлен по скриптам сейва (записан {:?}, стал {rebuilt:?})",
        data.hero_roster
    );
    rebuilt
}

/// Регулярные слоты в порядке списка панели: `save0`…`save7` — восемь строк (`sub_47D1A0` строит,
/// `sub_47DEA0` заполняет).
/// Быстрого слота в списке НЕТ ([`SaveSlot`]): F5/F9 пишут/читают его напрямую.
pub const SAVE_SLOTS: [SaveSlot; 8] = [
    SaveSlot::Zero,
    SaveSlot::One,
    SaveSlot::Two,
    SaveSlot::Three,
    SaveSlot::Four,
    SaveSlot::Five,
    SaveSlot::Six,
    SaveSlot::Seven,
];

/// Слот по имени для `-load <имя>`: имена оригинала (`save0`…`save7`, `os_quicksave`) и читаемое
/// имя быстрого слота (`quicksave`); остальное — не слот.
#[must_use]
pub fn slot_by_name(name: &str) -> Option<SaveSlot> {
    let quick = matches!(name, "os_quicksave" | "quicksave");
    let regular = name
        .strip_prefix("save")
        .and_then(|index| index.parse::<usize>().ok())
        .map(|index| match index {
            0 => Some(SaveSlot::Zero),
            1 => Some(SaveSlot::One),
            2 => Some(SaveSlot::Two),
            3 => Some(SaveSlot::Three),
            4 => Some(SaveSlot::Four),
            5 => Some(SaveSlot::Five),
            6 => Some(SaveSlot::Six),
            7 => Some(SaveSlot::Seven),
            _ => None,
        })
        .unwrap_or(None);
    if quick {
        return Some(SaveSlot::Quick);
    }
    regular
}

/// Внятный отказ для `-load <имя>` с незнакомым именем (диагностический экран вместо паники):
/// называет введённое и перечисляет принятое.
/// [`crate::core::boot::GameRoute::diagnostic`] не годится — её текст про устаревший этап.
#[must_use]
pub fn unknown_slot_message(name: &str) -> String {
    let regular: Vec<&str> = SAVE_SLOTS.iter().map(|slot| slot.original_name()).collect();
    format!(
        "unknown save slot \"{name}\": known slots are {}, os_quicksave (or quicksave)",
        regular.join(", ")
    )
}

/// Одна строка списка слотов панели сейвов: занятость, читаемость и ГОТОВАЯ подпись.
/// Собирается здесь, а не в виде: подписи нужны каталог сейвов и `levels.txt` — хозяева хоста, не
/// диалога.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotRow {
    /// Какой это слот.
    pub slot: SaveSlot,
    /// Файл слота существует.
    pub occupied: bool,
    /// Файл прочитался (magic + версия + структура).
    /// Нечитаемый занятый слот — класс «Wrong save version»: панель показывает отказ вместо
    /// подписи.
    pub readable: bool,
    /// Имя слота в левой колонке строки ([`SaveHeader::description`]; у сейва без имени — название уровня, обрезанное до [`DESCRIPTION_MAX_CHARS`]) / пустой слот — пустая строка /
    /// `save3 — wrong save version 999, …`.
    pub caption: String,
    /// Время записи в правой колонке: `15:02 05/10/26` — формат `sub_47DEA0` (`%0.2d:%0.2d %0.2d/%0.2d/%0.2d`: часы:минуты день/месяц/год).
    pub stamp: String,
    /// Время изменения файла слота (`None` — файла нет). {ДИЗ} `sub_47EAC0` выбирает самый свежий сейв по `time_write` файла — его имя панель красит цветом «свежего».
    pub modified: Option<std::time::SystemTime>,
}

/// Строки всех слотов каталога `saves`, которыми панель заполняется при открытии и после каждой записи.
/// Восемь регулярных строк (`sub_47D1A0`); имя карты — `LevelName` из `levels.txt`+`locale2` через
/// существующий читатель, с тем же запасным `# имя #`, что у экрана загрузки.
#[must_use]
pub fn slot_rows(saves_dir: &Path, assets: &Assets) -> Vec<SlotRow> {
    let levels = crate::logic::levels::LevelTable::load(assets).ok();
    SAVE_SLOTS
        .map(|slot| {
            let path = slot_read_path(saves_dir, slot);
            if !path.is_file() {
                return SlotRow {
                    slot,
                    occupied: false,
                    readable: false,
                    // В оригинале строка пустого слота пуста.
                    caption: String::new(),
                    stamp: String::new(),
                    modified: None,
                };
            }
            let modified = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .ok();
            let peeked = std::fs::read(&path)
                .map_err(SaveError::Io)
                .and_then(|bytes| {
                    if msav::looks_like_msav(&bytes) {
                        // Строка слота читает только имя и уровень: полный перевод ей не нужен.
                        msav::peek(&bytes).map(|(description, level)| {
                            let mut data = SaveData::empty_body();
                            data.header.description = description;
                            data.header.level = level;
                            data
                        })
                    } else {
                        from_json_bytes(&bytes)
                    }
                });
            match peeked {
                Ok(data) => {
                    let named = data.header.description.trim();
                    let caption = if named.is_empty() {
                        // Сейв без имени (отладочный шов): название уровня, влезающее в строку.
                        levels
                            .as_ref()
                            .and_then(|table| table.get(&data.header.level))
                            .map(|entry| entry.display_name.clone())
                            .filter(|name| !name.is_empty())
                            .unwrap_or_else(|| data.header.level.clone())
                            .chars()
                            .take(DESCRIPTION_MAX_CHARS)
                            .collect()
                    } else {
                        named.to_owned()
                    };
                    SlotRow {
                        slot,
                        occupied: true,
                        readable: true,
                        caption,
                        stamp: format_stamp(data.header.unix_time),
                        modified,
                    }
                }
                Err(error) => SlotRow {
                    slot,
                    occupied: true,
                    readable: false,
                    caption: format!("{} — {error}", slot.original_name()),
                    stamp: String::new(),
                    modified,
                },
            }
        })
        .to_vec()
}

/// Время записи в правой колонке строки слота: `HH:MM DD/MM/YY` ({ПСК sub_47DEA0}: `"%0.2d:%0.2d %0.2d/%0.2d/%0.2d"` по `localtime` файла: час, минута, день, месяц, год по модулю 100). Календарь «civil_from_days».
/// В шапке сейва часовых поясов нет: оригинал берёт локальное время файла, порт пишет UTC и не притворяется, что снял пояс.
#[must_use]
pub fn format_stamp(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!(
        "{:02}:{:02} {day:02}/{month:02}/{:02}",
        rest / 3_600,
        (rest % 3_600) / 60,
        year % 100
    )
}
