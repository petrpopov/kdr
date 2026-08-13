//! Self-consistency round-trip: port of `config_roundtrip_test.cpp`. `save(load(defaults))` must
//! reload identically, and every declared key must round-trip its own type. The cheap first
//! oracle for the store, before the differential replay against captured goldens.
use options::Config;

#[test]
fn all_three_value_types_round_trip_through_save_and_load() {
    let mut a = Config::new();
    a.load_defaults();
    // mutate a few values across all three types
    a.set_int("system.video.width", 1280);
    a.set_float("system.input.sensitivity", 2.25);
    a.set_str("game.mod", "cyrillic_мод");

    let path = std::env::temp_dir().join("options_config_roundtrip_tmp.cfg");
    assert!(a.save(&path), "save failed");

    let mut b = Config::new();
    b.load_defaults();
    let load_ok = b.load(&path);
    let _ = std::fs::remove_file(&path);
    assert!(load_ok, "load failed");

    assert_eq!(b.get_int("system.video.width", -1), 1280);
    assert_eq!(b.get_int("system.video.height", -1), 768, "default lost");
    assert!(
        (b.get_float("system.input.sensitivity", 0.0) - 2.25).abs() < 1e-4,
        "float mismatch"
    );
    assert_eq!(b.get_str("game.mod", "?"), "cyrillic_мод", "str mismatch");
}
