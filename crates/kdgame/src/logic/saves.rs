//! KDR-147 P9 волна 1: формат сейва порта — шапка, тело, файлы слотов, гейт версии
//! и debug-швы «сохранить в файл / загрузить кампанию из файла».
//!
//! Проект: `docs/superpowers/specs/2026-09-20-saves-design.md` §3. Формат **портовый**:
//! состав и жизненный цикл состояния оригинала (`sub_50EC10`), не байт-совместимость.
//!
//! * **Кодирование** — bincode+serde: все сериализуемые типы плоские, derive закрывает
//!   весь инвентарь §2; компактный детерминированный бинарник без схемы.
//! * **Файлы** — `<игра>/saves/save0.kdr`…`save7.kdr`, `quicksave.kdr`: имена слотов
//!   наследуют строки оригинала (`save0`…`save7` из заполнителя списка `sub_47DEA0`,
//!   `os_quicksave` из тракта F5/F9 `sub_465200`), каталог `saves` (`0x477610`) живёт
//!   рядом с корнем игры; расширение `.kdr` отделяет порт от оригинала. ≙ отступление
//!   R-2 проекта: один файл на слот вместо пары `<слот>`+`levels.dat`.
//! * **Гейт** — magic `KDRSAVE` + `format_version`; несовпадение версии —
//!   [`SaveError::WrongVersion`], ≙ строка `Wrong save version` (`sub_427870`).
//! * **Порядок полей** [`SaveData`] = порядок кусков `sub_50EC10` (§1.1 проекта) —
//!   документирует соответствие; куски, которых у волны 1 ещё нет, идут `Option::None`
//!   и добираются волнами 2–3.
//!
//! UI (панель SaveLoad, F5/F9, `-load`) — волна 3; здесь только швы уровня логики.

use crate::level::scene::PopulationPlacement;
use crate::logic::carried::Carried;
use crate::logic::death::{DeathStrategy, WorldDrops};
use crate::logic::door_memory::Memory as DoorMemory;
use crate::logic::kills::Kills;
use crate::logic::levels::SLOTS;
use crate::logic::movepoints::{Gait, Stance};
use crate::logic::pol::saves::{PolSaveError, SavePol};
use crate::shell::Assets;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Сигнатура формата: `b"KDRSAVE"`. Несовпадение — [`SaveError::BadMagic`] (чужой файл).
pub const SAVE_MAGIC: [u8; 7] = *b"KDRSAVE";

/// Версия порт-формата. 1 — волна 1 (скелет + кампания); 2 — волна 2 (тела/мир/двери/RNG);
/// 3 — рантайм-контейнеры `EnemyDetector` в куске кампании (фракции-движок, `sub_575330`);
/// 4 — спека map-state-parity (2026-09-24): [`Kills`] без имени уровня в ключе счётчиков и
/// с полем поколения-константы, [`DoorMemory`] сжата до множества «уже употреблено»;
/// 5 — спека script-coverage W5c (2026-09-25): кусок `hacked_vehicles` — список
/// `GameScreen::HackVehicleMgr` (≙ сериализация `sub_56D630`);
/// 6 — §A2 аудита 2026-09-28: кусок `door_phases` — фазы дверей (≙ секция
/// `logic_objects_mgr` оригинала: имена + байт, восстановление `sub_524280` → `SetOpen`).
/// Любое изменение состава [`SaveData`] обязано поднять её: bincode не пропускает
/// неизвестные поля, старый файл читается ошибкой версии, а не мусором.
pub const SAVE_FORMAT_VERSION: u32 = 6;

/// Шапка сейва. Проект §3.3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveHeader {
    /// Всегда [`SAVE_MAGIC`]; читается первым и гейтится.
    pub magic: [u8; 7],
    /// Всегда [`SAVE_FORMAT_VERSION`]; несовпадение — «Wrong save version».
    pub format_version: u32,
    /// На каком уровне сохранялись — ключ секций дверей/счётчиков волны 2, и что
    /// показывает панель слотов волне 3.
    pub level: String,
    /// Эпизод кампании на момент записи.
    pub episode: i32,
    /// Фаза кампании на момент записи.
    pub phase: i32,
    /// Момент записи, unix-время.
    pub unix_time: u64,
}

/// Одна запись о том, что скрипт выставил отношения пары фракций. Код —
/// [`crate::logic::alignment::Relation::code`] (нейтральные `0`, враг `1`, друг `2`),
/// как его пишет оригинал.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveAlignment {
    /// Первая сторона.
    pub first: String,
    /// Вторая сторона.
    pub second: String,
    /// Код отношения [`crate::logic::alignment::Relation`].
    pub relation: i32,
}

/// Кусок `logic_spawner` (23 в списке §1.1) + `logic_enemy_detector` (11) — кампания.
/// Порядок полей = порядку записи куска `sub_54AE70` (слот 1 спавнера): episode,
/// phase, current level, восемь выходов, затем список запрещённых уровней;
/// `pending_entry` ≙ `unk_70FD8C`, overrides ≙ состояние менеджера фракций,
/// `enemy_detector` ≙ его рантайм-контейнеры (`logic_enemy_detector`, `sub_5744A0`).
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
    /// Отношения, выставленные скриптом, в порядке выставления (реплеятся поверх
    /// свежеразобранного `alignment.txt` при входе на уровень).
    pub alignment_overrides: Vec<SaveAlignment>,
    /// Рантайм-контейнеры `EnemyDetector` (`this+68`/`this+80`, писатель `sub_575330`):
    /// «убил член фракции → вся фракция враг», поверх уровней —
    /// [`crate::logic::alignment::RuntimeEnemies`].
    pub enemy_detector: SaveEnemyDetector,
}

/// Кусок `logic_enemy_detector` (`sub_50EC10`, кусок 235): раскладки обоих рантайм-контейнеров
/// [`crate::logic::alignment::RuntimeEnemies`] — пары (имя, подкоманда) `this+68` и пары
/// (подкоманда, имя) `this+80`, каждая в порядке ключей.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveEnemyDetector {
    /// `this+68`: (имя, подкоманда).
    pub name_to_subteams: Vec<(String, String)>,
    /// `this+80`: (подкоманда, имя).
    pub subteam_to_names: Vec<(String, String)>,
}

/// Кусок `logic_money` (5) — кошелёк. ≙ `sub_52BAD0`: оба поля (`dword_703F60`,
/// `byte_703F5C`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavePurse {
    /// Сумма без пересчёта «выключено ≙ [`crate::logic::trade::Purse::DISABLED_AMOUNT`]» —
    /// в файл идёт «сырое» значение, переключатель рядом.
    pub amount: i32,
    /// Считаются ли деньги вообще.
    pub enabled: bool,
}

/// Куски `logic_force/thing/entity_handbook` (15–17) — справочник, три архива целиком,
/// ПОРЯДОК УЗЛОВ ВАЖЕН: `nodes[0]` каждого архива — свежайшая запись (архив кладёт в
/// голову), итераторы оригинала идут от головы.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveHandbook {
    /// Силы ≙ `0x70F5C4`.
    pub forces: Vec<crate::logic::handbook::Node>,
    /// Вещи ≙ `0x70F5C8`.
    pub things: Vec<crate::logic::handbook::Node>,
    /// Сущности ≙ `0x70F5CC`.
    pub entities: Vec<crate::logic::handbook::Node>,
}

/// Кусок `logic_levels` (7) — реестр посещённых карт. Владелец — сцена
/// (`GameScene::visited_levels` + `navigation_dirty`); волна 1 держит тип и место в файле,
/// подключение снимка сцены — волна 2 (⛔ `level/scene.rs` вне задачи волны 1).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveLevels {
    /// Карта реестра: уровни в порядке первого посещения.
    pub visited: Vec<String>,
    /// Есть ли непоказанные изменения для листа navigation.
    pub navigation_dirty: bool,
}

/// Одно тело куска `logic_entities` — вся живая запись реестра, ВМЕСТЕ со своим номером
/// слота и словом вида. Проект §2.3: нагрузка записи — [`PopulationPlacement`] целиком
/// (позиции/HP/статы/инвентарь/стойки/`gone`/труп-судьба), плюс носители и прилавок с тела
/// ([`crate::level::scene::Body`]).
///
/// ⛔ Рендер и шина НЕ едут: `drawn`/`drawn_parked`/`stance_pools`/`playing`/`bus`
/// пересобираются построением уровня (§2.3 «НЕ сохранять»).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveBody {
    /// Номер слота — он же адрес тела; расстановка номера — задача реестра, а не файла.
    pub number: usize,
    /// Слово вида (`+8` записи оригинала): раздел/сторона/«на карте». У живой записи его
    /// писатель один (`set_team`), состояние битов — часть мира.
    pub word: u32,
    /// Логическое состояние тела целиком.
    pub placement: PopulationPlacement,
    /// ⭐ `N2` — в ком это тело сидит.
    pub carrier: Option<usize>,
    /// ⭐ `N2` — сколько бойцов ОТРЯДА ИГРОКА в этом носителе.
    pub player_aboard: u32,
    /// ⭐ `N2` — счётчик экипажа `[стратегия+8]`. Сама стратегия ленивая, как в живой игре;
    /// восстанавливается со счётчиком и пустым водительским местом.
    pub crew_count: u32,
    /// Прилавок торговца (⭐ D22) — экземпляры, а не имена со счётчиком.
    pub stock: Option<Vec<Carried>>,
    /// ⭐ `R4c` — стратегия гибели (`+0x2C` сущности).
    pub death_strategy: DeathStrategy,
}

/// Кусок `rng` — отступление R-1 проекта (§3.6): оригинал генератор в сейв НЕ пишет, порт
/// пишет оба состояния ([`crate::logic::rng::Lehmer`]), иначе приёмка P1 «сравнить следующий
/// ход через новый процесс» невыполнима в принципе.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveRng {
    /// `0x702B44` — целочисленный поток.
    pub integer_state: u32,
    /// `0x702B4C` — вещественный поток.
    pub real_state: u32,
}

/// Один боец отряда в сейве. ≙ часть куска `logic_players` (14): у порта состав/позы/номера
/// отряда — [`crate::logic::squad::SquadMember`], и без них лоад потерял бы завербованных
/// (приёмка 3 проекта §6: «номер сущности завербованного переживает сейв/лоад»).
///
/// `items` — ключи колонок расстановки (`hands`/`backpack`/…); в живом типе это
/// `&'static str`, в файле — String, при восстановлении сводимый обратно по
/// [`crate::logic::spawn::SPAWN_COLUMNS`].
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

/// Кусок `logic_players` (14) у порта: отряд целиком. Сторона кольца — рядом,
/// [`SaveData::turn_current`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSquad {
    /// Бойцы в порядке списка.
    pub members: Vec<SaveSquadMember>,
}

/// Одна поза камеры. ≙ [`crate::level::camera::CameraPose`] с расплющенным `Vec3`
/// (glam без serde-фичи — и не нужно: поза и есть три числа).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SaveCameraPose {
    /// Глаз камеры в мире.
    pub position: [f32; 3],
    /// Азимут, радианы.
    pub yaw_radians: f32,
    /// Тангаж, радианы.
    pub pitch_radians: f32,
}

/// Кусок `logic_camera_pool` (8): поза камеры и возвратная поза вида «из глаз»
/// (`GameScene::person_camera_return`). Полёт/фокус — переходное состояние кадра, не едет.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SaveCamera {
    /// Текущая поза.
    pub pose: SaveCameraPose,
    /// Откуда вылететь, когда вид из глаз закроется; `None` — камера не верхом на кости.
    pub person_return: Option<SaveCameraPose>,
}

/// Кусок `logic_depot` (13): активное окно-хранилище (`StoreBoxGround2`, KDR-86).
/// Открытость окна — состояние кадра, восстановлению не подлежит (проект §2.4: `open → false`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveDepot {
    /// Имя контейнера — ключ полки.
    pub name: String,
    /// Остаток полки в порядке набора.
    pub items: Vec<Carried>,
}

/// Тело сейва: шапка + куски. Проект §3.4 — порядок полей = порядок кусков `sub_50EC10`;
/// куски, которых волна 1 ещё не заполняла, идут `None` и добираются волнами 2–3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveData {
    /// Шапка с гейтом.
    pub header: SaveHeader,
    /// `logic_spawner` (23) + `logic_enemy_detector` (11): кампания.
    pub campaign: Option<SaveCampaign>,
    /// `logic_news` (4) + `logic_diary` (6) + носитель «PoL::Persistent» (§1.3):
    /// живое состояние скриптовой кампании.
    pub pol: Option<SavePol>,
    /// `logic_money` (5): кошелёк.
    pub purse: Option<SavePurse>,
    /// `logic_force/thing/entity_handbook` (15–17).
    pub handbook: Option<SaveHandbook>,
    /// `logic_levels` (7): реестр карт.
    pub levels_visited: Option<SaveLevels>,
    /// `logic_entities` (1): все живые записи реестра тел, по возрастанию номера.
    pub entities: Option<Vec<SaveBody>>,
    /// `logic_bureau` (3) + `level_*_dead_list` (18–21): счётчики убитых и поимённые вета.
    /// Тип в файле — живой [`Kills`]: он уже плоский и ровно этим куском и является.
    pub kills: Option<Kills>,
    /// `logic_objects_mgr` (10): память дверей/употреблённых всех карт (≙ `levels.dat`,
    /// отступление R-2). Тип в файле — живой [`DoorMemory`].
    pub doors: Option<DoorMemory>,
    /// `logic_camera_pool` (8): камера.
    pub camera: Option<SaveCamera>,
    /// `logic_depot` (13): активное окно-хранилище.
    pub depot: Option<SaveDepot>,
    /// `logic_players` (14), кольцо: чья очередь ([`crate::logic::turn_ring::NO_TURN`]
    /// включительно). Отряд того же куска — [`SaveData::squad`].
    pub turn_current: Option<usize>,
    /// `logic_players` (14), отряд: состав/позы/номера тел (приёмка 3 §6 — вербовка).
    pub squad: Option<SaveSquad>,
    /// `rng` — отступление R-1: оба состояния [`crate::logic::rng::Lehmer`].
    pub rng: Option<SaveRng>,
    /// Разбросанное по полу (дроп с трупа/с рук) — в оригинале это сущности куска
    /// `logic_entities`, у порта — [`WorldDrops`]; едет с дырками, чтобы индексы дропов
    /// не поехали. KDR-117 (полка трупа) читает ровно это.
    pub ground: Option<WorldDrops<Carried>>,
    /// ⭐ W5c ≙ сериализация `sub_56D630`: список взломанных роботов
    /// `GameScreen::HackVehicleMgr` — номера сущностей в порядке добавления (порядок
    /// взлома). Это СОСТОЯНИЕ, не производная: в оригинале при записи обходится список и
    /// пишется eid каждого узла (+ терминатор), при чтении список чистится и
    /// восстанавливается поиском сущности по eid через ту же функцию добавления. У порта
    /// eid = номер слота реестра (`SaveBody::number` той же нумерации). `None` — файл
    /// версии ≤ 4 (список начинался пустым, лоад честно даст пустой).
    #[serde(default)]
    pub hacked_vehicles: Option<Vec<usize>>,
    /// ⭐⭐ §A2(в) аудита 2026-09-28 ≙ секция `logic_objects_mgr` оригинала (серийная
    /// пара `sub_57A810`): имена DynObject-наборов + БАЙТ на имя — «фаза > 0.5» при
    /// записи ([ПСК `sub_522C10`]); при чтении `sub_524280` находит сущность по имени и
    /// ставит фазу (`SetOpen sub_4367F0`). Порт кладёт сюда ОТКРЫТЫЕ наборы текущей
    /// сцены (байт 1): закрытые восстанавливает сама свежая сборка (все двери строятся
    /// запертыми), а пустой расширенный реестр порта писать целиком незачем. `None` —
    /// файл версии ≤ 5 (открытостей не бывало).
    #[serde(default)]
    pub door_phases: Option<Vec<(String, u8)>>,
}

/// Чем не удалось прочитать сейв. [`SaveError::WrongVersion`] ≙ гейт оригинала
/// `sub_427870` (строка `Wrong save version`).
#[derive(Debug)]
pub enum SaveError {
    /// Файла нет или не записался.
    Io(std::io::Error),
    /// Байты не декодируются в [`SaveData`] (обрыв, чужой формат) — bincode.
    Format(Box<bincode::ErrorKind>),
    /// Magic не `KDRSAVE` — файл вообще не сейв порта.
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
            SaveError::BadMagic => write!(formatter, "not a KDR save (bad magic)"),
            SaveError::WrongVersion { found } => write!(
                formatter,
                "wrong save version {found}, this build understands {SAVE_FORMAT_VERSION}"
            ),
        }
    }
}

impl std::error::Error for SaveError {}

/// Слоты сейва. Регулярные — **восемь** строк списка панели: `sub_47D1A0` строит 8 пар
/// виджетов, `sub_47DEA0` заполняет их файлами `save0`…`save7` (glob `save*.sav` в
/// `Saves`; пустые строки `save0`/`save1` показывает прочерками `------------------`,
/// пустые `save2`+ — пустым текстом). Быстрый слот `os_quicksave` в списке НЕ живёт:
/// glob его не подбирает. ⭐⭐ §A2(б) аудита 2026-09-28: у оригинала быстрого СЛОТА-ФАЙЛА
/// нет вовсе — F5/F9 ротируют регулярную пару `save0`↔`save1`
/// ([`quick_save_target`]/[`quick_load_source`], подпись записи `os_quicksave`);
/// `quicksave.kdr` остаётся читаемым legacy-слотом порта для `-load quicksave`.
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
    /// Имя слота, как его пишет оригинал (`sub_47DEA0`: `"save" + номер`), — что
    /// покажет панель и что принимает `-load`.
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

    /// Имя файла порта: строка оригинала + `.kdr`, кроме быстрого — проект §3.2 зовёт его
    /// `quicksave.kdr` (читаемое имя, оригинальная роль `os_quicksave` сохранена в
    /// [`Self::original_name`]).
    #[must_use]
    pub fn file_name(self) -> &'static str {
        match self {
            SaveSlot::Zero => "save0.kdr",
            SaveSlot::One => "save1.kdr",
            SaveSlot::Two => "save2.kdr",
            SaveSlot::Three => "save3.kdr",
            SaveSlot::Four => "save4.kdr",
            SaveSlot::Five => "save5.kdr",
            SaveSlot::Six => "save6.kdr",
            SaveSlot::Seven => "save7.kdr",
            SaveSlot::Quick => "quicksave.kdr",
        }
    }
}

/// Путь слота: `<корень игры>/saves/<файл>` — каталог `saves` (`0x477610`) живёт рядом с
/// `Data/`, корень умеет находить `shell::app::base_dir`.
#[must_use]
pub fn slot_path(base_dir: &Path, slot: SaveSlot) -> PathBuf {
    base_dir.join("saves").join(slot.file_name())
}

/// ⭐⭐ §A2(б) аудита 2026-09-28 ≙ `sub_465200`/`sub_4649F0` [ПСК]: отметка времени
/// слота для ротации квиксейва. Живой файл — mtime; ОТСУТСТВУЮЩИЙ или нечитаемый по
/// времени — ноль (самый старый): ровно так ведёт себя `sub_4649F0` на провале stat.
fn quick_slot_stamp(base_dir: &Path, slot: SaveSlot) -> u64 {
    std::fs::metadata(slot_path(base_dir, slot))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|moment| moment.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// ⭐⭐ §A2(б): цель ЗАПИСИ квиксейва — более СТАРЫЙ из `save0`/`save1` по mtime
/// (`sub_465200`: `mtime(save0) <= mtime(save1) ? save0 : save1`; обеих пустых —
/// `save0`). Отдельного быстрого слота-файла у оригинала НЕТ: F5 пишет в регулярную
/// пару, подпись строки — `os_quicksave`.
#[must_use]
pub fn quick_save_target(base_dir: &Path) -> SaveSlot {
    if quick_slot_stamp(base_dir, SaveSlot::Zero) <= quick_slot_stamp(base_dir, SaveSlot::One) {
        SaveSlot::Zero
    } else {
        SaveSlot::One
    }
}

/// ⭐⭐ §A2(б): источник ЧТЕНИЯ квиклоада (F9) — более СВЕЖИЙ из пары (у `sub_465200`
/// направление «load» выбирает `save0` только при СТРОГО новом mtime; равные — `save1`).
/// После записи F5 свежим становится только что записанный слот.
#[must_use]
pub fn quick_load_source(base_dir: &Path) -> SaveSlot {
    if quick_slot_stamp(base_dir, SaveSlot::Zero) > quick_slot_stamp(base_dir, SaveSlot::One) {
        SaveSlot::Zero
    } else {
        SaveSlot::One
    }
}

/// Записать сейв: bincode в файл. Детерминированный бинарник без схемы; состав меняется —
/// поднимай [`SAVE_FORMAT_VERSION`].
///
/// # Errors
/// [`SaveError::Format`] — не сериализовалось (не бывает на живых типах), [`SaveError::Io`]
/// — не записалось.
pub fn save_to_file(path: impl AsRef<Path>, data: &SaveData) -> Result<(), SaveError> {
    let bytes = bincode::serialize(data).map_err(SaveError::Format)?;
    std::fs::write(path, bytes).map_err(SaveError::Io)
}

/// Прочитать сейв с гейтом: сначала структура, затем magic, затем версия.
///
/// # Errors
/// [`SaveError::Io`]/[`SaveError::Format`] — файла нет или это не структура порта;
/// [`SaveError::BadMagic`] — чужой файл; [`SaveError::WrongVersion`] — сейв другой версии
/// (≙ `Wrong save version`): сцена обязана выжить, загрузки не будет.
pub fn load_from_file(path: impl AsRef<Path>) -> Result<SaveData, SaveError> {
    let bytes = std::fs::read(path).map_err(SaveError::Io)?;
    let data: SaveData = bincode::deserialize(&bytes).map_err(SaveError::Format)?;
    if data.header.magic != SAVE_MAGIC {
        return Err(SaveError::BadMagic);
    }
    if data.header.format_version != SAVE_FORMAT_VERSION {
        return Err(SaveError::WrongVersion {
            found: data.header.format_version,
        });
    }
    Ok(data)
}

/// Почему [`capture`] не снял ничего: кампании в этом потоке нет.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureError {
    /// [`crate::logic::campaign::peek`] и [`crate::logic::pol::runtime::peek`] оба ответили
    /// `None` — сохранять нечего (в игре кампания всегда поднята к сейву).
    NoCampaign,
}

impl std::fmt::Display for CaptureError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self::NoCampaign = self;
        write!(formatter, "no live campaign to save")
    }
}

impl std::error::Error for CaptureError {}

/// ⭐ Debug-шов волны 1: снять ЖИВУЮ кампанию (синглтоны `logic::campaign` +
/// `logic::pol::runtime`) в [`SaveData`]. Куски со сцены (тела, кошелёк, справочник, реестр
/// карт, двери, камера, прилавок, кольцо, генератор, пол) снимает
/// [`crate::level::scene::GameScene::snapshot`] — их владельцы там; волна 1 кладёт `None`.
///
/// # Errors
/// [`CaptureError::NoCampaign`] — в этом потоке кампания не поднята.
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
            magic: SAVE_MAGIC,
            format_version: SAVE_FORMAT_VERSION,
            level,
            episode,
            phase,
            unix_time: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_secs())
                .unwrap_or_default(),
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
        // ⭐ W5c: кусок сце́нский (снимает `GameScene::snapshot`), сюда не попадает.
        hacked_vehicles: None,
        // ⭐ §A2(в): фазы дверей — тоже сце́нский кусок.
        door_phases: None,
    })
}

/// Восстановить ВСЁ сце́нско-независимое из [`SaveData`] в живые синглтоны: кампанию
/// (`campaign`), живое PoL (`pol` через [`crate::logic::pol::runtime::restore`] —
/// пересборка реестра обычным путём + тихая перезапись, решение (а) проекта §5),
/// счётчики убитых (`kills`) и память дверей (`doors`). Вызывается ДО построения сцены:
/// свежая расстановка обязана пройти вето от уже восстановленных списков убитых и получить
/// восстановленную память дверей (§2.3 «порядок применения»).
///
/// Куски самой сцены (тела/кошелёк/камера/…) перезаписывает
/// [`crate::level::scene::GameScene::apply_loaded`] ПОСЛЕ построения.
///
/// # Errors
/// [`PolSaveError`] — поиндексные куски не сошлись со свежесобранным реестром.
pub fn apply(data: &SaveData, assets: &Assets) -> Result<(), PolSaveError> {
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
    Ok(())
}

/// Регулярные слоты в порядке списка панели: `save0`…`save7` — восемь строк, как их
/// строит `sub_47D1A0` и заполняет `sub_47DEA0`. Быстрого слота в списке НЕТ (см.
/// [`SaveSlot`]) — панель в него не кликает, F5/F9 пишут/читают его напрямую.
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

/// Слот по имени — для `-load <имя>` на старте. Принимает имена слотов оригинала
/// (`save0`…`save7`, `os_quicksave`) и читаемое порт-имя быстрого слота (`quicksave`);
/// всё остальное — не слот.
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

/// Внятный отказ для `-load <имя>` с незнакомым именем слота (диагностический экран
/// вместо паники): называет введённое и перечисляет, что принято. Диагностика
/// [`crate::core::boot::GameRoute::diagnostic`] здесь не годится — её текст про
/// устаревший milestone, а не про слоты.
#[must_use]
pub fn unknown_slot_message(name: &str) -> String {
    let regular: Vec<&str> = SAVE_SLOTS.iter().map(|slot| slot.original_name()).collect();
    format!(
        "unknown save slot \"{name}\": known slots are {}, os_quicksave (or quicksave)",
        regular.join(", ")
    )
}

/// Одна строка списка слотов на панели сейвов (волна 3): занятость, читаемость и
/// ГОТОВАЯ подпись для рисования. Собирается здесь, а не ввиде, потому что для
/// подписи нужны каталог сейвов и таблица `levels.txt` — хозяева хоста, не диалога.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotRow {
    /// Какой это слот.
    pub slot: SaveSlot,
    /// Файл слота существует.
    pub occupied: bool,
    /// Файл прочитался (magic + версия + структура). Нечитаемый занятый слот —
    /// «Wrong save version»-класс, панель показывает его отказ вместо подписи.
    pub readable: bool,
    /// Подпись строки: `save0 — Жилая зона — 2026-09-20 14:33` / `… — (пусто)` /
    /// `… — wrong save version 999, …`.
    pub caption: String,
}

/// Строки всех слотов каталога `saves` — то, чем панель заполняется при открытии и
/// после каждой записи. Восемь регулярных строк, как у оригинала (`sub_47D1A0`); имя
/// карты — `LevelName` из `levels.txt`+`locale2` через уже существующий читатель, с
/// тем же фолбэком `# имя #`, что у экрана загрузки.
#[must_use]
pub fn slot_rows(base_dir: &Path, assets: &Assets) -> Vec<SlotRow> {
    let levels = crate::logic::levels::LevelTable::load(assets).ok();
    SAVE_SLOTS
        .map(|slot| {
            let path = slot_path(base_dir, slot);
            if !path.is_file() {
                return SlotRow {
                    slot,
                    occupied: false,
                    readable: false,
                    caption: format!("{} — (пусто)", slot.original_name()),
                };
            }
            match load_from_file(&path) {
                Ok(data) => {
                    let name = levels
                        .as_ref()
                        .and_then(|table| table.get(&data.header.level))
                        .map(|entry| entry.display_name.clone())
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| data.header.level.clone());
                    SlotRow {
                        slot,
                        occupied: true,
                        readable: true,
                        caption: format!(
                            "{} — {} — {}",
                            slot.original_name(),
                            name,
                            format_unix(data.header.unix_time)
                        ),
                    }
                }
                Err(error) => SlotRow {
                    slot,
                    occupied: true,
                    readable: false,
                    caption: format!("{} — {error}", slot.original_name()),
                },
            }
        })
        .to_vec()
}

/// Дата записи в подписи строки: `YYYY-MM-DD HH:MM` по UTC. Календарь Х. Х. Патерсона
/// («civil_from_days»), часовых поясов в шапке сейва нет — оригинал показывает время
/// своей локалью, порт пишет UTC и не притворяется, что снял формат оригинала.
#[must_use]
fn format_unix(secs: u64) -> String {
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
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rest / 3_600,
        (rest % 3_600) / 60
    )
}
