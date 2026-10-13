//! Определение игры на настоящих установках (переменные окружения `kdr_test_paths`). Нет
//! переменной или каталога — проверка пропускается: тест не зависит от того, какие игры стоят на
//! машине.
use options::game_kind::{detect, GameKind};

const INSTALLS: &[(&str, GameKind)] = &[
    (kdr_test_paths::GAME_DIR, GameKind::KdrRemaster),
    (kdr_test_paths::REMASTER205_DIR, GameKind::KdrRemaster),
    (kdr_test_paths::REMASTER21_DIR, GameKind::KdrRemaster21),
    (kdr_test_paths::STOCK_DIR, GameKind::PowerOfLaw),
    (kdr_test_paths::PC18_DIR, GameKind::PreRemaster18),
];

#[test]
fn every_install_on_the_developer_disk_is_recognised_by_its_paks() {
    let mut checked = 0;
    for (var, expected) in INSTALLS {
        let Some(root) = kdr_test_paths::dir(var) else {
            continue;
        };
        let dir = root.display();
        let detection = detect(&root);
        eprintln!("{dir}: {}", detection.describe());
        assert_eq!(detection.kind, *expected, "{dir}");
        assert_eq!(detection.by_key, Some(*expected), "{dir}: ключ паков");
        checked += 1;
    }
    eprintln!("проверено установок: {checked}");
}
