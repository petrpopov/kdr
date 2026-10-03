//! Эталонный round-trip оракл (порт `config_reference_test.cpp`): грузит
//! `tests/data/reference_system.cfg` (настоящий дефолтный `system.cfg`, снятый с оригинального
//! `Options.exe`, побайтово равный `golden/Options/defaults/case0/`), пересохраняет, перегружает —
//! поключевое семантическое сравнение, не побайтовое (порядок обхода карты и форматирование float
//! могут отличаться и сами по себе не дефект). Страж заглушки как у C++: если файл данных сброшен в
//! `TODO`-болванку, тест пропускается, а не сверяется с выдуманными данными.
use options::Config;
use std::path::Path;

#[test]
fn reference_config_round_trips_through_save_and_reload() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Options/faithful/tests/data/reference_system.cfg");
    let raw = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("reference unavailable ({}: {e}) -- skipped", path.display());
            return;
        }
    };
    if raw.is_empty() || raw.contains("TODO") {
        eprintln!("reference is the placeholder TODO file -- skipped");
        return;
    }

    let mut c = Config::new();
    c.load_defaults();
    assert!(c.load(&path), "could not load reference {}", path.display());

    let out_path = std::env::temp_dir().join("options_reference_resaved.cfg");
    assert!(c.save(&out_path), "save failed");

    let mut back = Config::new();
    back.load_defaults();
    let reload_ok = back.load(&out_path);
    let _ = std::fs::remove_file(&out_path);
    assert!(reload_ok, "reload failed");

    // Every int key present in the reference must match after our re-save (extend as coverage
    // grows, same note as the C++ original).
    for key in [
        "system.video.width",
        "system.video.height",
        "system.video.bpp",
        "system.video.freq",
        "game.type",
    ] {
        if c.has_int(key) {
            assert_eq!(
                back.get_int(key, i32::MIN),
                c.get_int(key, i32::MIN),
                "int key diverged: {key}"
            );
        }
    }
}
