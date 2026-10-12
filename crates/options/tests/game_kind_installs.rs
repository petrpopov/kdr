//! Определение игры на настоящих установках (диск T7 машины разработчика). Нет каталога —
//! проверка пропускается: тест не зависит от того, какие игры стоят на машине.
use options::game_kind::{detect, GameKind};
use std::path::Path;

const INSTALLS: &[(&str, GameKind)] = &[
    (
        "/Volumes/T7/Games/ParadiseCrackedRemaster",
        GameKind::KdrRemaster,
    ),
    (
        "/Volumes/T7/Games/ParadiseCrackedRemaster_2.05",
        GameKind::KdrRemaster,
    ),
    (
        "/Volumes/T7/Games/ParadiseCrackedRemaster_2.1",
        GameKind::KdrRemaster21,
    ),
    ("/Volumes/T7/Games/PowerOfLawMissions", GameKind::PowerOfLaw),
    (
        "/Volumes/T7/Games/ParadiseCracked_1.8.0",
        GameKind::PreRemaster18,
    ),
];

#[test]
fn every_install_on_the_developer_disk_is_recognised_by_its_paks() {
    let mut checked = 0;
    for (dir, expected) in INSTALLS {
        let root = Path::new(dir);
        if !root.is_dir() {
            eprintln!("нет {dir} — пропуск");
            continue;
        }
        let detection = detect(root);
        eprintln!("{dir}: {}", detection.describe());
        assert_eq!(detection.kind, *expected, "{dir}");
        assert_eq!(detection.by_key, Some(*expected), "{dir}: ключ паков");
        checked += 1;
    }
    eprintln!("проверено установок: {checked}");
}
