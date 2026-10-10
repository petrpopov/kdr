//! Чтение старых сейвов порта `.kdr` (bincode, подпись `KDRSAVE`, версия формата 8).
//!
//! bincode позиционный: файл читается только той же раскладкой полей, какой был записан. Поэтому
//! раскладка версии 8 заморожена здесь отдельными типами, а живая модель [`SaveData`] может
//! расти. Вложенные типы (тела, кампания, двери…) общие с живой моделью: менять их раскладку —
//! значит ломать чтение старых `.kdr`; это ловит тест загрузки настоящих сейвов владельца
//! (`saves_legacy_kdr` в сценовом слое). Запись `.kdr` больше не делается — только JSON.

use super::{
    SaveAlignment, SaveBody, SaveCamera, SaveCampaign, SaveData, SaveDepot, SaveEnemyDetector,
    SaveError, SaveGroundFire, SaveHandbook, SaveHeader, SaveLevels, SavePurse, SaveRng,
    SaveShield, SaveSquad, SaveThrownCamera, SAVE_FORMAT, SAVE_FORMAT_VERSION,
};
use crate::logic::carried::Carried;
use crate::logic::death::WorldDrops;
use crate::logic::door_memory::Memory as DoorMemory;
use crate::logic::kills::Kills;
use crate::logic::pol::saves::SavePol;
use serde::Deserialize;

/// Подпись старого формата.
pub const KDR_MAGIC: [u8; 7] = *b"KDRSAVE";

/// Единственная версия `.kdr`, которую читает эта сборка: все сейвы, записанные до перехода на
/// JSON, — восьмой волны (более ранние не читались и раньше).
pub const KDR_VERSION: u32 = 8;

/// Шапка `.kdr` версии 8 — раскладка один в один.
#[derive(Deserialize)]
struct HeaderV8 {
    magic: [u8; 7],
    format_version: u32,
    level: String,
    episode: i32,
    phase: i32,
    unix_time: u64,
    description: String,
}

/// Кампания `.kdr` версии 8 — раскладка без поля сложности (оно появилось позже, bincode позиционный).
#[derive(Deserialize)]
struct CampaignV8 {
    episode: i32,
    phase: i32,
    current_level: String,
    exits: [String; 8],
    blocked: Vec<String>,
    pending_entry: Option<String>,
    alignment_overrides: Vec<SaveAlignment>,
    enemy_detector: SaveEnemyDetector,
}

impl From<CampaignV8> for SaveCampaign {
    fn from(old: CampaignV8) -> Self {
        Self {
            episode: old.episode,
            phase: old.phase,
            current_level: old.current_level,
            exits: old.exits,
            blocked: old.blocked,
            pending_entry: old.pending_entry,
            // Старый `.kdr` сложности не нёс: остаётся значение, поставленное новой игрой.
            difficulty: None,
            alignment_overrides: old.alignment_overrides,
            enemy_detector: old.enemy_detector,
        }
    }
}

/// Тело `.kdr` версии 8 — раскладка один в один (порядок полей несущий).
#[derive(Deserialize)]
struct DataV8 {
    header: HeaderV8,
    campaign: Option<CampaignV8>,
    pol: Option<SavePol>,
    purse: Option<SavePurse>,
    handbook: Option<SaveHandbook>,
    levels_visited: Option<SaveLevels>,
    entities: Option<Vec<SaveBody>>,
    kills: Option<Kills>,
    doors: Option<DoorMemory>,
    camera: Option<SaveCamera>,
    depot: Option<SaveDepot>,
    turn_current: Option<usize>,
    squad: Option<SaveSquad>,
    rng: Option<SaveRng>,
    ground: Option<WorldDrops<Carried>>,
    hacked_vehicles: Option<Vec<usize>>,
    door_phases: Option<Vec<(String, u8)>>,
    shields: Option<Vec<SaveShield>>,
    thrown_cameras: Option<Vec<SaveThrownCamera>>,
    ground_fires: Option<Vec<SaveGroundFire>>,
}

/// Похож ли файл на старый `.kdr`: первые байты — подпись.
#[must_use]
pub fn looks_like_kdr(bytes: &[u8]) -> bool {
    bytes.starts_with(&KDR_MAGIC)
}

/// Прочитать `.kdr` версии 8 и перевести в живую модель. Куски, которых в восьмой версии не было
/// (трупы, разрушенное, записи героев, видимость), остаются `None`: загрузка обходится без них,
/// как обходилась раньше.
///
/// # Errors
/// [`SaveError::Format`] — байты не раскладываются; [`SaveError::BadMagic`] — не `KDRSAVE`;
/// [`SaveError::WrongVersion`] — другая версия `.kdr`.
pub fn decode(bytes: &[u8]) -> Result<SaveData, SaveError> {
    if !looks_like_kdr(bytes) {
        return Err(SaveError::BadMagic);
    }
    // Версия стоит сразу за подписью: проверяется до разбора, чтобы чужая раскладка дала внятный
    // отказ, а не обрыв посреди тел.
    let version = bytes
        .get(KDR_MAGIC.len()..KDR_MAGIC.len() + 4)
        .and_then(|raw| raw.try_into().ok())
        .map(u32::from_le_bytes);
    match version {
        Some(KDR_VERSION) => {}
        Some(found) => return Err(SaveError::WrongVersion { found }),
        None => return Err(SaveError::BadMagic),
    }
    let old: DataV8 =
        bincode::deserialize(bytes).map_err(|error| SaveError::Format(error.to_string()))?;
    debug_assert_eq!(old.header.magic, KDR_MAGIC);
    debug_assert_eq!(old.header.format_version, KDR_VERSION);
    Ok(SaveData {
        header: SaveHeader {
            format: SAVE_FORMAT.to_owned(),
            format_version: SAVE_FORMAT_VERSION,
            level: old.header.level,
            episode: old.header.episode,
            phase: old.header.phase,
            unix_time: old.header.unix_time,
            description: old.header.description,
            origin: Some(super::SaveOrigin::LegacyKdr {
                version: KDR_VERSION,
            }),
        },
        campaign: old.campaign.map(SaveCampaign::from),
        pol: old.pol,
        purse: old.purse,
        handbook: old.handbook,
        levels_visited: old.levels_visited,
        entities: old.entities,
        kills: old.kills,
        doors: old.doors,
        camera: old.camera,
        depot: old.depot,
        turn_current: old.turn_current,
        squad: old.squad,
        rng: old.rng,
        ground: old.ground,
        hacked_vehicles: old.hacked_vehicles,
        door_phases: old.door_phases,
        shields: old.shields,
        thrown_cameras: old.thrown_cameras,
        ground_fires: old.ground_fires,
        ..SaveData::empty_body()
    })
}
