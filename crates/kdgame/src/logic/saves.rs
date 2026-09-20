//! KDR-147 P9 волна 1: формат сейва порта — шапка, тело, файлы слотов, гейт версии
//! и debug-швы «сохранить в файл / загрузить кампанию из файла».
//!
//! Проект: `docs/superpowers/specs/2026-09-20-saves-design.md` §3. Формат **портовый**:
//! состав и жизненный цикл состояния оригинала (`sub_50EC10`), не байт-совместимость.
//!
//! * **Кодирование** — bincode+serde: все сериализуемые типы плоские, derive закрывает
//!   весь инвентарь §2; компактный детерминированный бинарник без схемы.
//! * **Файлы** — `<игра>/saves/save0.kdr`, `save1.kdr`, `quicksave.kdr`: имена слотов
//!   наследуют строки оригинала (`save0`/`save1`/`os_quicksave` из таблицы `sub_465200`),
//!   каталог `saves` (`0x477610`) живёт рядом с корнем игры; расширение `.kdr` отделяет
//!   порт от оригинала. ≙ отступление R-2 проекта: один файл на слот вместо пары
//!   `<слот>`+`levels.dat`.
//! * **Гейт** — magic `KDRSAVE` + `format_version`; несовпадение версии —
//!   [`SaveError::WrongVersion`], ≙ строка `Wrong save version` (`sub_427870`).
//! * **Порядок полей** [`SaveData`] = порядок кусков `sub_50EC10` (§1.1 проекта) —
//!   документирует соответствие; куски, которых у волны 1 ещё нет, идут `Option::None`
//!   и добираются волнами 2–3.
//!
//! UI (панель SaveLoad, F5/F9, `-load`) — волна 3; здесь только швы уровня логики.

use crate::logic::levels::SLOTS;
use crate::logic::pol::saves::{PolSaveError, SavePol};
use crate::shell::Assets;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Сигнатура формата: `b"KDRSAVE"`. Несовпадение — [`SaveError::BadMagic`] (чужой файл).
pub const SAVE_MAGIC: [u8; 7] = *b"KDRSAVE";

/// Версия порт-формата. Волна 1 — первая. Любое изменение состава [`SaveData`] обязано
/// поднять её: bincode не пропускает неизвестные поля, старый файл читается ошибкой
/// версии, а не мусором.
pub const SAVE_FORMAT_VERSION: u32 = 1;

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
/// `pending_entry` ≙ `unk_70FD8C`, overrides ≙ состояние менеджера фракций.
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

/// Тело сейва: шапка + куски. Проект §3.4 — порядок полей = порядок кусков `sub_50EC10`;
/// куски, которые волна 1 ещё не заполняет, идут `None` и добираются волнами 2–3.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveData {
    /// Шапка с гейтом.
    pub header: SaveHeader,
    /// `logic_spawner` (23) + `logic_enemy_detector` (11): кампания.
    pub campaign: Option<SaveCampaign>,
    /// `logic_news` (4) + `logic_diary` (6) + носитель «PoL::Persistent» (§1.3):
    /// живое состояние скриптовой кампании.
    pub pol: Option<SavePol>,
    /// `logic_money` (5): кошелёк. Волна 1: тип готов, снимок со сцены — волна 2.
    pub purse: Option<SavePurse>,
    /// `logic_force/thing/entity_handbook` (15–17). Волна 1: тип готов, снимок — волна 2.
    pub handbook: Option<SaveHandbook>,
    /// `logic_levels` (7): реестр карт. Волна 1: тип готов, снимок — волна 2.
    pub levels_visited: Option<SaveLevels>,
    // Дальше по списку §1.1 — волнами 2–3: entities (1), door_memory (10), kills (3, 18–21),
    // camera (8), depot (13), turn_ring (14), rng (R-1).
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

/// Слоты сейва — строки оригинала из таблицы `sub_465200`: `save0`, `save1`,
/// `os_quicksave` (2 слота + быстрый; F5/F9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveSlot {
    /// `save0`.
    Zero,
    /// `save1`.
    One,
    /// `os_quicksave` — быстрый слот F5/F9.
    Quick,
}

impl SaveSlot {
    /// Имя слота, как его пишет таблица оригинала — что покажет панель волне 3.
    #[must_use]
    pub fn original_name(self) -> &'static str {
        match self {
            SaveSlot::Zero => "save0",
            SaveSlot::One => "save1",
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
/// `logic::pol::runtime`) в [`SaveData`]. Куски со сцены (кошелёк, справочник, реестр карт)
/// волна 1 не заполняет — их владельцы в `GameScene`, а `level/scene.rs` в задаче волны 1
/// закрыт; типы в файле уже стоят (`Option::None`) и добираются волной 2.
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
    })
}

/// ⭐ Debug-шов волны 1: загрузить кампанию из [`SaveData`] в живые синглтоны. Кусок
/// `campaign` перезаписывает [`crate::logic::campaign`], кусок `pol` идёт через
/// [`crate::logic::pol::runtime::restore`] — пересборка реестра обычным путём + тихая
/// перезапись живых полей (решение (а) проекта §5). Кусков сцены (`None` волны 1) здесь
/// не бывает — их применит волна 2/3 при сборке уровня.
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
    Ok(())
}
