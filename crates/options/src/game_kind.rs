//! Какая игра лежит в каталоге — только по данным, без исполняемых файлов.
//!
//! Игр три: «Код Доступа: Рай» ремастер, «Код Доступа: Рай» до ремастера, «Власть Закона». Версии
//! внутри игры (сколько бы их ни было) отдельной игрой не считаются. Исполняемые файлы не нужны —
//! распаковщик установщика кладёт только данные. Признаки по силе:
//! 1. **ключ шифра паков** `Data/*.pak` ([`mll_fs::PakReader::open_lazy_known`] подбирает ключ из
//!    [`mll_fs::pak_keys::KNOWN_KEYS`], у каждой версии свой пароль). В одном каталоге бывают паки
//!    чужой версии (ремастер кладёт `datavz.pak` Власти Закона), поэтому решает БОЛЬШИНСТВО паков;
//! 2. если паков нет (распакованная установка) — содержимое каталогов
//!    ([`detect_by_content`]);
//! 3. оба признака есть и расходятся — побеждает ключ, расхождение уходит в
//!    [`Detection::conflict`] (вызывающий пишет его в журнал).
//!
//! {ВЫВ ПОРТА}: в оригиналах такого определения нет — у каждой игры свой exe.
use std::fmt;
use std::path::{Path, PathBuf};

/// Игра на движке порта.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameKind {
    /// «Код Доступа: Рай» ремастер, любая версия (`.mllev` + `.act`).
    KdrRemaster,
    /// «Власть Закона: Полицейские истории» 1.64 (`.mllev` + `.act`, дополнение `PoLmis/`).
    PowerOfLaw,
    /// «Код Доступа: Рай» до ремастера (`.bsp` + таблицы заданий).
    PreRemaster18,
    /// Данные не узнаны.
    Unknown,
}

impl GameKind {
    /// Все узнаваемые игры (без [`Self::Unknown`]).
    pub const KNOWN: [Self; 3] = [Self::KdrRemaster, Self::PowerOfLaw, Self::PreRemaster18];

    /// Название для журнала и окон.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::KdrRemaster => "«Код Доступа: Рай» ремастер",
            Self::PowerOfLaw => "«Власть Закона: Полицейские истории»",
            Self::PreRemaster18 => "«Код Доступа: Рай» до ремастера",
            Self::Unknown => "неизвестная игра",
        }
    }

    /// Короткая подпись для списка установок (окно настроек, окно выбора папки).
    #[must_use]
    pub const fn short_title(self) -> &'static str {
        match self {
            Self::KdrRemaster => "КДР ремастер",
            Self::PowerOfLaw => "Власть Закона",
            Self::PreRemaster18 => "КДР доремастер",
            Self::Unknown => "неизвестная игра",
        }
    }

    /// Метка для файла списка установок (`installs.txt`): не меняется со сменой подписей.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::KdrRemaster => "kdr",
            Self::PowerOfLaw => "vz",
            Self::PreRemaster18 => "pc18",
            Self::Unknown => "unknown",
        }
    }

    /// Обратно к [`Self::id`]; незнакомая метка — [`Self::Unknown`]. Старая метка `kdr21` из прежних
    /// `installs.txt` читается как ремастер.
    #[must_use]
    pub fn from_id(id: &str) -> Self {
        if id == "kdr21" {
            return Self::KdrRemaster;
        }
        Self::KNOWN
            .into_iter()
            .find(|kind| kind.id() == id)
            .unwrap_or(Self::Unknown)
    }

    /// Подкаталоги `kdrport_update/`, которые подключаются этой игре, по ВОЗРАСТАНИЮ приоритета
    /// (поздний побеждает): `common` и каталог игры. Неизвестной игре — только `common`.
    #[must_use]
    pub const fn update_subdirs(self) -> &'static [&'static str] {
        match self {
            Self::KdrRemaster => &["common", "kdr"],
            Self::PowerOfLaw => &["common", "vz"],
            Self::PreRemaster18 => &["common", "pc18"],
            Self::Unknown => &["common"],
        }
    }

    /// Игра по метке ключа шифра из [`mll_fs::pak_keys::KNOWN_KEYS`]: метка начинается с имени
    /// игры («доремастер», «Власть Закона», «ремастер»), версия после него значения не имеет. Метка
    /// другого вида даёт `None` — это ловит тест.
    #[must_use]
    pub fn from_key_label(label: &str) -> Option<Self> {
        if label.starts_with("доремастер") {
            Some(Self::PreRemaster18)
        } else if label.starts_with("Власть Закона") {
            Some(Self::PowerOfLaw)
        } else if label.starts_with("ремастер") {
            Some(Self::KdrRemaster)
        } else {
            None
        }
    }
}

impl fmt::Display for GameKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.title())
    }
}

/// Итог определения со всеми признаками — для журнала.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    /// Решение: ключ паков, иначе содержимое, иначе [`GameKind::Unknown`].
    pub kind: GameKind,
    /// Игра по ключу шифра паков `Data/` (`None` — паков нет или ни один не открылся).
    pub by_key: Option<GameKind>,
    /// Игра по содержимому каталогов (`None` — признаков нет).
    pub by_content: Option<GameKind>,
    /// Данные собраны под пересобранный движок ремастера: слой на второй текстурной стадии берёт
    /// первый набор UV, а не второй. Признак — ключ шифра большинства паков (у пересобранного
    /// движка свой пароль); без паков — `false`, правила движка 1.64.
    pub second_stage_first_uv: bool,
}

impl Detection {
    /// Признаки расходятся: текст для журнала (побеждает ключ).
    #[must_use]
    pub fn conflict(&self) -> Option<String> {
        match (self.by_key, self.by_content) {
            (Some(key), Some(content)) if key != content => Some(format!(
                "ключ паков говорит {key}, содержимое каталогов — {content}; принят ключ паков"
            )),
            _ => None,
        }
    }

    /// Строка для журнала запуска.
    #[must_use]
    pub fn describe(&self) -> String {
        let source = match (self.by_key, self.by_content) {
            (Some(_), _) => "по ключу паков",
            (None, Some(_)) => "по содержимому каталогов",
            (None, None) => "признаков нет",
        };
        let mut text = format!("игра: {} ({source})", self.kind);
        if self.second_stage_first_uv {
            text.push_str(
                "; данные пересобранного движка: вторая текстурная стадия по первому набору UV",
            );
        }
        if let Some(conflict) = self.conflict() {
            text.push_str("; ");
            text.push_str(&conflict);
        }
        text
    }
}

/// Определяет игру в каталоге `root` (см. модуль).
#[must_use]
pub fn detect(root: &Path) -> Detection {
    let keys = pak_key_votes(root);
    let by_key = keys.as_ref().map(|votes| votes.game);
    let by_content = detect_by_content(root);
    Detection {
        kind: by_key.or(by_content).unwrap_or(GameKind::Unknown),
        by_key,
        by_content,
        second_stage_first_uv: keys.is_some_and(|votes| votes.rebuilt_engine),
    }
}

/// [`detect`], только решение.
#[must_use]
pub fn detect_game(root: &Path) -> GameKind {
    detect(root).kind
}

/// Каталог паков игры: `Data` (у доремастера `data`), без учёта регистра.
#[must_use]
pub fn data_dir(root: &Path) -> Option<PathBuf> {
    ["Data", "data"]
        .iter()
        .map(|name| root.join(name))
        .find(|dir| dir.is_dir())
        .or_else(|| join_ci(root, "data").filter(|dir| dir.is_dir()))
}

/// Метка ключа шифра паков пересобранного движка ремастера ([`Detection::second_stage_first_uv`]).
const REBUILT_ENGINE_MARK: &str = "движок пересобран";

/// Итог голосования паков `Data/`.
struct KeyVotes {
    game: GameKind,
    /// Среди паков этой игры больше открытых ключом пересобранного движка.
    rebuilt_engine: bool,
}

/// Игра по ключу шифра паков `Data/`: метка каждого пака, побеждает большинство; при равенстве —
/// первая в порядке [`GameKind::KNOWN`]. Паки без зашифрованных записей и неоткрываемые не
/// голосуют.
#[must_use]
pub fn detect_by_pak_keys(root: &Path) -> Option<GameKind> {
    pak_key_votes(root).map(|votes| votes.game)
}

fn pak_key_votes(root: &Path) -> Option<KeyVotes> {
    let dir = data_dir(root)?;
    let mut votes = [0usize; GameKind::KNOWN.len()];
    let mut rebuilt = [0usize; GameKind::KNOWN.len()];
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && !path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("._"))
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("pak"))
        })
        .collect();
    entries.sort();
    for pak in entries {
        let Some(path) = pak.to_str() else {
            continue;
        };
        let Ok(mut reader) = mll_fs::PakReader::open_lazy(path, "") else {
            continue;
        };
        let Ok(Some(label)) = reader.detect_keys(mll_fs::pak_keys::KNOWN_KEYS) else {
            continue;
        };
        if let Some(kind) = GameKind::from_key_label(label) {
            if let Some(slot) = GameKind::KNOWN.iter().position(|k| *k == kind) {
                votes[slot] += 1;
                if label.contains(REBUILT_ENGINE_MARK) {
                    rebuilt[slot] += 1;
                }
            }
        }
    }
    let best = *votes.iter().max()?;
    if best == 0 {
        return None;
    }
    let slot = votes.iter().position(|count| *count == best)?;
    Some(KeyVotes {
        game: GameKind::KNOWN[slot],
        rebuilt_engine: rebuilt[slot] * 2 > votes[slot],
    })
}

/// Игра по содержимому каталогов — для распакованной установки без паков. Пути ищутся без
/// учёта регистра. {ДАН}:
/// * 1.8 — карты `models/*.bsp` и задания `scripts/quests/quests_1.txt` (у ремастера карты
///   `.mllev`, таблиц заданий нет);
/// * ВЗ — карта `Maps/pd_5floor.mllev` и каталог дополнения `PoLmis`;
/// * КДР ремастер — `Maps/h_house.mllev`.
#[must_use]
pub fn detect_by_content(root: &Path) -> Option<GameKind> {
    let has = |path: &str| join_ci(root, path).is_some_and(|p| p.is_file());
    let has_dir = |path: &str| join_ci(root, path).is_some_and(|p| p.is_dir());
    let has_bsp = join_ci(root, "models").is_some_and(|dir| {
        std::fs::read_dir(dir).is_ok_and(|mut entries| {
            entries.any(|entry| {
                entry.is_ok_and(|e| {
                    Path::new(&e.file_name())
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("bsp"))
                })
            })
        })
    });
    if has_bsp && has("scripts/quests/quests_1.txt") {
        return Some(GameKind::PreRemaster18);
    }
    if has("maps/pd_5floor.mllev") && has_dir("polmis") {
        return Some(GameKind::PowerOfLaw);
    }
    if has("maps/h_house.mllev") {
        return Some(GameKind::KdrRemaster);
    }
    None
}

/// `root/<rel>` с подбором регистра каждой части (точное совпадение предпочтительнее);
/// `None` — такого пути нет.
fn join_ci(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut path = root.to_path_buf();
    for part in rel.split('/').filter(|p| !p.is_empty()) {
        let exact = path.join(part);
        if exact.exists() {
            path = exact;
            continue;
        }
        let mut names: Vec<_> = std::fs::read_dir(&path)
            .ok()?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name())
            .filter(|name| name.to_string_lossy().eq_ignore_ascii_case(part))
            .collect();
        names.sort();
        path = path.join(names.first()?);
    }
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kdrport-gamekind-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(root: &Path, rel: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"").unwrap();
    }

    #[test]
    fn an_old_kdr21_install_label_reads_as_the_remaster() {
        assert_eq!(GameKind::from_id("kdr21"), GameKind::KdrRemaster);
    }

    #[test]
    fn every_known_pak_key_names_a_game() {
        for (label, _) in mll_fs::pak_keys::KNOWN_KEYS {
            assert!(
                GameKind::from_key_label(label).is_some(),
                "метка ключа без игры: {label}"
            );
        }
    }

    #[test]
    fn unpacked_installs_are_told_apart_by_content() {
        let pc18 = scratch("pc18");
        touch(&pc18, "models/h_house.bsp");
        assert_eq!(detect_by_content(&pc18), None, "одних карт .bsp мало");
        touch(&pc18, "scripts/quests/quests_1.txt");
        assert_eq!(detect_by_content(&pc18), Some(GameKind::PreRemaster18));

        let vz = scratch("vz");
        touch(&vz, "Maps/pd_5floor.mllev");
        assert_eq!(detect_by_content(&vz), None, "без PoLmis не ВЗ");
        std::fs::create_dir_all(vz.join("PoLmis")).unwrap();
        assert_eq!(detect_by_content(&vz), Some(GameKind::PowerOfLaw));

        let kdr = scratch("kdr");
        touch(&kdr, "Maps/h_house.mllev");
        touch(&kdr, "fonts/mila_s.mlf");
        assert_eq!(detect_by_content(&kdr), Some(GameKind::KdrRemaster));
        touch(&kdr, "Fonts/mila_s_n.mlf");
        assert_eq!(
            detect_by_content(&kdr),
            Some(GameKind::KdrRemaster),
            "версия ремастера — не отдельная игра"
        );

        let empty = scratch("empty");
        assert_eq!(detect(&empty).kind, GameKind::Unknown);
    }

    #[test]
    fn the_conflict_names_both_and_the_key_wins() {
        let detection = Detection {
            kind: GameKind::PowerOfLaw,
            by_key: Some(GameKind::PowerOfLaw),
            by_content: Some(GameKind::KdrRemaster),
            second_stage_first_uv: false,
        };
        let text = detection.conflict().expect("расхождение");
        assert!(text.contains("Власть Закона") && text.contains("ремастер"));
        assert!(detection.describe().contains("по ключу паков"));
    }

    #[test]
    fn update_subdirs_start_with_common_and_end_with_the_game() {
        assert_eq!(GameKind::KdrRemaster.update_subdirs(), ["common", "kdr"]);
        assert_eq!(GameKind::PowerOfLaw.update_subdirs(), ["common", "vz"]);
        assert_eq!(GameKind::PreRemaster18.update_subdirs(), ["common", "pc18"]);
        assert_eq!(GameKind::Unknown.update_subdirs(), ["common"]);
    }
}
