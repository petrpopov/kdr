//! Импорт настоящих сейвов оригинала (`.sav`, архив `MSAV` версии 22) — фикстуры
//! `tests/fixtures/msav/` сняты с ремастера 1.64 под wine: `save2.sav` (h_house, начало игры),
//! `save6.sav` (h_house, позже: пять посещённых карт), `levels.dat`.

use kdgame::logic::saves::{self, msav, SaveError, SaveOrigin};
use std::path::PathBuf;

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/msav")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn the_msav_container_has_the_documented_header_and_forty_named_chunks() {
    let bytes = fixture("save2.sav");
    assert_eq!(&bytes[..5], b"MSAV\0");
    let archive = msav::parse(&bytes).expect("контейнер разбирается");
    assert_eq!(archive.version, 22, "версия 1.64");
    assert_eq!(archive.chunks.len(), 40);
    // Тела кусков начинаются сразу за заголовком в 36 байт: первый — имя слота.
    assert_eq!(archive.chunks.iter().map(|c| c.offset).min(), Some(36));
    for name in [
        "description",
        "uc_leveldescs",
        "uc_objectdescs",
        "Lvdta",
        "LVLSPOTS",
        "CPOOL",
        "items",
        "game_logic",
        "logic_entities",
        "logic_level_data",
        "logic_bureau",
        "logic_news",
        "logic_money",
        "logic_diary",
        "logic_levels",
        "logic_camera_pool",
        "logic_shield_pool",
        "logic_objects_mgr",
        "logic_enemy_detector",
        "logic_player_spectator",
        "logic_depot",
        "logic_players",
        "logic_force_handbook",
        "logic_thing_handbook",
        "logic_entity_handbook",
        "level_heroes_dead_list",
        "level_traders_dead_list",
        "level_vehicles_dead_list",
        "level_all_dead_list",
        "logic_scr_scenes",
        "logic_spawner",
        "logic_menus",
        "logic_forms_game",
        "logic_forms_hidden_movement",
        "logic_forms_inventory",
        "logic_forms_journal",
        "logic_forms_panic",
        "logic_forms_shop",
        "logic_risk_area",
        "logic_music_changer",
    ] {
        assert!(archive.chunk(name).is_some(), "кусок {name} есть");
    }
}

#[test]
fn simple_chunks_of_an_original_save_become_the_port_model() {
    let (data, report) = msav::import_partial(&fixture("save6.sav")).expect("импорт");
    assert_eq!(data.header.origin, Some(SaveOrigin::Msav { version: 22 }));
    assert_eq!(data.header.level, "h_house");
    assert_eq!(data.header.description, "5");
    assert_eq!(data.purse.map(|purse| purse.amount), Some(0x39b));
    let levels = data.levels_visited.expect("посещённые карты");
    assert_eq!(
        levels.visited,
        ["china_town", "command", "freezone", "h_house", "sewer"]
    );
    assert!(levels.navigation_dirty);
    let campaign = data.campaign.expect("кампания");
    assert_eq!((campaign.episode, campaign.phase), (0, 2));
    assert_eq!(campaign.current_level, "h_house");
    // Восемь ячеек `exit_N` строки h_house в `levels.txt`.
    assert_eq!(
        campaign.exits,
        [
            "china_town",
            "freezone",
            "redhot",
            "none",
            "none",
            "none",
            "none",
            "none"
        ]
    );
    assert_eq!(campaign.pending_entry.as_deref(), Some("china_town"));
    assert!(campaign.blocked.is_empty());
    // `{ДИЗ 0x54AE70}`: i32 сложности стоит ПЕРЕД числом запретов; без его чтения число запретов брало бы сложность.
    // {ДАН} фикстуры сняты при `game.type 0`.
    assert_eq!(campaign.difficulty, Some(0));
    assert_eq!(
        data.door_phases,
        Some(vec![("door05".to_owned(), 1), ("door4".to_owned(), 1)]),
        "открытые наборы дверей"
    );
    // Тела, отряд и кампания скриптов ещё не переводятся — и об этом сказано.
    assert!(data.entities.is_none());
    assert!(report
        .skipped
        .iter()
        .any(|(name, _)| name == "logic_entities"));
    assert!(report
        .skipped
        .iter()
        .any(|(name, _)| name == "logic_scr_scenes"));
    // Образ levels.dat внутри сейва: блоки карт по четыре куска.
    assert!(!report.level_memory_blocks.is_empty());
    let mut expected = [
        "level_all_dead_list",
        "level_bureau_data",
        "level_objects_data",
        "level_vehicles_dead_list",
    ];
    expected.sort_unstable();
    for block in &report.level_memory_blocks {
        let mut names: Vec<&str> = block.iter().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(
            names, expected,
            "блок памяти карты — четыре куска levels.dat"
        );
    }
}

#[test]
fn the_levels_dat_file_of_the_original_holds_one_small_msav_per_map() {
    let image = fixture("levels.dat");
    let blocks = msav::level_memory_blocks(&image);
    assert_eq!(blocks.len(), 2, "две карты в памяти");
    for block in blocks {
        assert_eq!(block.len(), 4);
        assert!(block.contains(&"level_objects_data".to_owned()));
        assert!(block.contains(&"level_all_dead_list".to_owned()));
    }
}

#[test]
fn loading_an_original_save_is_refused_with_a_reason_until_bodies_are_imported() {
    match saves::from_bytes(&fixture("save2.sav")) {
        Err(SaveError::Format(reason)) => {
            assert!(reason.contains("частично"), "причина названа: {reason}");
        }
        other => panic!("ожидался внятный отказ, получено {other:?}"),
    }
}

/// Сейв оригинала с лишним куском `logic_helper` (его пишет «Помощник» доремастера): контейнер и импорт его терпят, неизвестный кусок просто перечисляется среди пропущенных. Старый сейв без куска и так читается (фикстуры выше).
#[test]
fn an_msav_with_an_extra_logic_helper_chunk_still_imports() {
    let original = fixture("save6.sav");
    let archive = msav::parse(&original).expect("контейнер");
    let toc_start = u32::from_le_bytes(original[16..20].try_into().unwrap()) as usize;
    let extra: &[u8] = &[1, 2, 3, 4, 5];
    // Новый кусок ложится на место оглавления; оглавление переписывается следом с одной записью больше.
    let mut bytes = original[..toc_start].to_vec();
    let extra_offset = bytes.len() as u32;
    bytes.extend_from_slice(&(extra.len() as u32).to_le_bytes());
    bytes.extend_from_slice(extra);
    let new_toc = bytes.len() as u32;
    bytes.extend_from_slice(&original[toc_start..]);
    bytes.extend_from_slice(b"logic_helper\0");
    bytes.extend_from_slice(&extra_offset.to_le_bytes());
    bytes[12..16].copy_from_slice(&((archive.chunks.len() + 1) as u32).to_le_bytes());
    bytes[16..20].copy_from_slice(&new_toc.to_le_bytes());

    let patched = msav::parse(&bytes).expect("контейнер с лишним куском разбирается");
    assert_eq!(patched.chunks.len(), archive.chunks.len() + 1);
    assert_eq!(patched.chunk("logic_helper"), Some(extra));
    let (data, report) = msav::import_partial(&bytes).expect("импорт с лишним куском");
    assert_eq!(data.header.level, "h_house");
    assert_eq!(data.purse.map(|purse| purse.amount), Some(0x39b));
    assert!(
        report
            .skipped
            .iter()
            .any(|(name, len)| name == "logic_helper" && *len == extra.len()),
        "{:?}",
        report.skipped
    );
    assert!(data.helper.is_none(), "куска доремастера порт не читает");
}

/// Сейв порта: поле `helper` едет, а сейв, записанный до «Помощника» (в JSON нет ключа), читается — подсказки строятся заново.
#[test]
fn a_port_save_carries_the_helper_field_and_an_old_one_without_it_loads() {
    use kdgame::logic::helper::{SaveHelper, SaveHelperEntry};
    let mut data = saves::SaveData::empty_body();
    data.helper = Some(SaveHelper {
        global: false,
        helpers: vec![SaveHelperEntry {
            idx: 3,
            row: 3,
            flags: 2,
            s: 4,
            pending: false,
        }],
    });
    let json = saves::to_json(&data).expect("запись");
    let back = saves::from_bytes(&json).expect("чтение");
    assert_eq!(back.helper, data.helper);

    let mut value: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert!(value.as_object_mut().unwrap().remove("helper").is_some());
    let old = serde_json::to_vec(&value).unwrap();
    let loaded = saves::from_bytes(&old).expect("сейв без куска читается");
    assert!(loaded.helper.is_none());
}
