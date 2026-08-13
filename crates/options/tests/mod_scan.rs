//! Mod-directory decoder: port of `mod_scan_test.cpp`. Scans the fixture tree at
//! `Options/faithful/tests/data/Mods/DemoMod/info.txt` (a real CP1251-encoded file -- opening it
//! in an editor that assumes UTF-8 shows mojibake, which is expected) and checks the decoded
//! fields plus the leading "no mod" entry.
use options::scan_mods;
use std::path::Path;

#[test]
fn scans_a_cp1251_info_txt_into_utf8_fields() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Options/faithful/tests/data");
    if !data_dir.join("Mods").is_dir() {
        eprintln!("no Mods fixture at {} -- skipped", data_dir.display());
        return;
    }

    let mods = scan_mods(data_dir.to_str().expect("fixture path is UTF-8"));

    assert!(!mods.is_empty(), "scan returned nothing");
    assert!(mods[0].dir.is_empty(), "missing leading 'no mod' entry");

    let demo = mods
        .iter()
        .find(|m| m.dir == "DemoMod")
        .expect("DemoMod not found");
    assert_eq!(demo.name, "Демо Мод");
    assert_eq!(demo.author, "Автор");
    assert_eq!(demo.desc, "Описание мода");
}
