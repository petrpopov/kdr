//! W5a/W5b (спека `docs/superpowers/specs/2026-09-24-script-coverage-spec.md`): читатели файлов
//! данных `Scripts/grenade.txt` (≙ `sub_40D840`) и `Scripts/camera.txt` (≙ `sub_4B12D0`),
//! прогнанные через НАСТОЯЩИЙ оверлейный путь [`kdgame::shell::Assets`] — фикстуры во временных
//! корнях (та же схема, что `level/skybox.rs`'s `ShaderFixture`), корпус-гейты на шипнутые файлы
//! из `KDR_GAME_DIR` (пропуск, если каталога нет — как `tests/camera.rs`'s `corpus_maps`).

use kdgame::logic::grenade;
use kdgame::shell::Assets;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

/// Временный корень оверлея с ОДНИМ файлом `Data_unpacked/kdr_scripts/<rel>` (или вовсе без
/// файлов, если `files` пуст). Удаляется при падении тоже (Drop).
struct FixtureRoot {
    base: PathBuf,
}

impl FixtureRoot {
    fn new(files: &[(&str, &str)]) -> Self {
        let base = std::env::temp_dir().join(format!(
            "kdr-script-data-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
        ));
        for (rel, contents) in files {
            let path = base.join("Data_unpacked/kdr_scripts").join(rel);
            std::fs::create_dir_all(path.parent().expect("fixture parent"))
                .expect("fixture parent dirs");
            std::fs::write(path, contents).expect("fixture file");
        }
        Self { base }
    }
}

impl Drop for FixtureRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn corpus_game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Volumes/T7/Games/ParadiseCrackedRemaster"))
}

// ---------------------------------------------------------------------------------------------
// 5a: Scripts/grenade.txt ≙ sub_40D840
// ---------------------------------------------------------------------------------------------

/// Гейт `sub_40D840` (`if (v29 != 0 && *(v29 + 28) != 0)`): файла нет — дефолты КОДА, поток даже
/// не строится. Ключевое слово — `minimal-velocity` = 2.1 (дефолт), НЕ 2.0 (файл).
#[test]
fn a_missing_grenade_file_answers_the_code_defaults() {
    let fixture = FixtureRoot::new(&[]);
    let assets = Assets::new(fixture.base.clone());
    let loaded = grenade::load_physics(&assets);
    assert_eq!(loaded, grenade::DEFAULTS);
    assert_eq!(loaded.minimal_velocity, 2.1);
}

/// Пустой файл проходит «открыт», но гейт размера его отбрасывает — тоже дефолты.
#[test]
fn an_empty_grenade_file_answers_the_code_defaults() {
    let fixture = FixtureRoot::new(&[("Scripts/grenade.txt", "")]);
    let assets = Assets::new(fixture.base.clone());
    assert_eq!(grenade::load_physics(&assets), grenade::DEFAULTS);
}

/// Фикстура с нестандартными значениями перекрывает дефолты ЧЕРЕЗ ОВЕРЛЕЙ (тот же разбор, что у
/// настоящих данных) — и оставляет непрочитанный остаток дефолтным.
#[test]
fn a_fixture_grenade_file_overrides_the_defaults_through_the_overlay() {
    let fixture = FixtureRoot::new(&[(
        "Scripts/grenade.txt",
        "segment-length 0.5\ndamping-factor 0.9\n",
    )]);
    let assets = Assets::new(fixture.base.clone());
    let loaded = grenade::load_physics(&assets);
    assert_eq!(loaded.segment_length, 0.5);
    assert_eq!(loaded.damping_factor, 0.9);
    assert_eq!(loaded.minimal_velocity, 2.1);
    assert_eq!(loaded.flytime_factor, 0.125);
    assert_eq!(loaded.reflect_distance, 0.01);
}

/// Корпус-гейт спеки 5a: шипнутый файл даёт 0.25 / 0.6 / **2.0** / 0.125 / 0.01 — файл
/// перекрывает кодовый дефолт 2.1.
#[test]
fn the_shipped_grenade_txt_carries_0_25_0_6_2_0_0_125_0_01() {
    let path = corpus_game_dir().join("Data_unpacked/kdr_scripts/Scripts/grenade.txt");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("skip: KDR game corpus unavailable at {}", path.display());
        return;
    };
    let loaded = grenade::parse_physics(&String::from_utf8_lossy(&bytes));
    assert_eq!(loaded.segment_length.to_bits(), 0x3E80_0000, "0.25");
    assert_eq!(loaded.damping_factor.to_bits(), 0x3F19_999A, "0.6");
    assert_eq!(
        loaded.minimal_velocity.to_bits(),
        0x4000_0000,
        "2.0 — файл перекрывает кодовый дефолт 2.1 (0x40066666)"
    );
    assert_eq!(loaded.flytime_factor.to_bits(), 0x3E00_0000, "0.125");
    assert_eq!(loaded.reflect_distance.to_bits(), 0x3C23_D70A, "0.01");
}
