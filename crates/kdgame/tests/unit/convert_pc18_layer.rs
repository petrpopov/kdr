//! Слой перевода 1.8 в VFS (`data::vfs` + `data::convert_pc18`) на синтетических установках:
//! перевод выше файлов игры, ниже `kdrport_update/pc18`; у других игр переводчик не запускается.
use kdgame::data::convert_pc18::CONVERTED_DIR_NAME;
use kdgame::data::Assets;
use std::fs;
use std::path::{Path, PathBuf};

const QUESTS: &str = "Quest Name\tSystem Name\tAutostart\tAutoFinish\tQuest Holder\tDescription\tPhase\tQuest Tasks\tDependencies\tStart Bonus\tComplete Bonus\tFailed Bonus\tPassed Bonus\tPassed OK Bonus\tStart message\tComplete message\tInprogress message\tPassed message\tFailed message\tPassed OK message\tJournal message\r\n\
Talk\tfirst_q\t\t\tbartolomiu\t-\t0\ttalk(samlee)\t\t\texperience(100)\t\t\t\tHello\tDone\t\t-\t\t-\tEntry\r\n";

fn fresh(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("kdr-pc18-layer-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn put(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Распакованная 1.8 (без паков): `models/*.bsp` + `scripts/quests/quests_1.txt`.
fn fake_pc18(name: &str) -> PathBuf {
    let root = fresh(name);
    put(&root, "models/h_house.bsp", b"MSAV");
    put(&root, "scripts/quests/quests_1.txt", QUESTS.as_bytes());
    put(
        &root,
        "scripts/levels.txt",
        b"level\tepisode\r\nh_house\t0\r\n",
    );
    // Свой `locale.txt` в россыпи игры — слабее перевода.
    put(
        &root,
        "Scripts/pol/locale.txt",
        b"sys_id\ttext\r\nloose\tx\r\n",
    );
    root
}

fn text(assets: &Assets, logical: &str) -> String {
    String::from_utf8_lossy(&assets.read_bytes(logical).unwrap_or_default()).into_owned()
}

#[test]
fn the_converted_layer_beats_the_game_files_and_yields_to_the_update() {
    let root = fake_pc18("order");
    let assets = Assets::with_mod(root.clone(), "");
    let converted = assets.converted().expect("1.8 переводится");
    assert_eq!(converted.dir, root.join(CONVERTED_DIR_NAME));
    let act = text(&assets, "scripts/acts/pc18_quests_1.act");
    assert!(act.contains("quest first_q ="), "{act}");
    let locale = text(&assets, "scripts/pol/locale.txt");
    assert!(
        locale.contains("first_q_start\tHello"),
        "перевод бьёт россыпь игры: {locale}"
    );

    // Ручная правка pc18 перекрывает перевод.
    put(
        &root,
        "kdrport_update/pc18/Scripts/pol/locale.txt",
        b"sys_id\ttext\r\nmanual\ty\r\n",
    );
    let patched = Assets::with_mod(root.clone(), "");
    let locale = text(&patched, "scripts/pol/locale.txt");
    assert!(locale.contains("manual"), "{locale}");
    assert!(patched
        .read_bytes("scripts/acts/pc18_quests_1.act")
        .is_some());
    // Каталог перевода не виден как данные игры под своим именем.
    assert!(!patched
        .list_directory("kdrport_converted/scripts/pol")
        .iter()
        .any(|p| p.ends_with("locale.txt")));
    let _ = fs::remove_dir_all(&root);
}

/// Исправленная таблица 1.8 в `kdrport_update/pc18/` переводится вместо исходной.
#[test]
fn an_update_patch_of_an_input_table_is_what_gets_converted() {
    let root = fake_pc18("patch");
    put(
        &root,
        "kdrport_update/pc18/scripts/quests/quests_1.txt",
        QUESTS.replace("first_q", "patched_q").as_bytes(),
    );
    let assets = Assets::with_mod(root.clone(), "");
    let act = text(&assets, "scripts/acts/pc18_quests_1.act");
    assert!(act.contains("quest patched_q ="), "{act}");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn other_games_do_not_run_the_converter() {
    let root = fresh("kdr");
    put(&root, "Maps/h_house.mllev", b"x");
    put(&root, "scripts/quests/quests_1.txt", QUESTS.as_bytes());
    let assets = Assets::with_mod(root.clone(), "");
    assert!(assets.converted().is_none());
    assert!(!root.join(CONVERTED_DIR_NAME).exists());
    let _ = fs::remove_dir_all(&root);
}

/// Сейв 1.8 с другой меткой перевода — предупреждение (сейв всё равно грузится); с той же — тихо.
#[test]
fn a_save_from_another_conversion_is_warned_about() {
    use kdgame::logic::saves::{converter_mismatch, SaveData};
    let root = fake_pc18("save");
    let assets = Assets::with_mod(root.clone(), "");
    let stamp = assets.converted().expect("перевод").stamp.clone();
    let mut save = SaveData::empty_body();
    save.header.converter = Some(stamp);
    assert_eq!(converter_mismatch(&save, &assets), None);
    save.header.converter = Some("0:0000000000000000".to_owned());
    assert!(converter_mismatch(&save, &assets).is_some());
    save.header.converter = None;
    assert!(converter_mismatch(&save, &assets).is_some());
    let _ = fs::remove_dir_all(&root);

    // Не 1.8 — сравнивать нечего.
    let kdr = fresh("save-kdr");
    put(&kdr, "Maps/h_house.mllev", b"x");
    let other = Assets::with_mod(kdr.clone(), "");
    assert_eq!(converter_mismatch(&SaveData::empty_body(), &other), None);
    let _ = fs::remove_dir_all(&kdr);
}
