//! Импорт настоящих сейвов оригинала (`.sav`, архив `MSAV` версии 22) — фикстуры
//! `tests/fixtures/msav/` сняты с ремастера 1.64 под wine: `save2.sav` (h_house, начало игры),
//! `save6.sav` (h_house, позже: пять посещённых карт), `levels.dat`.

use kdgame::data::Assets;
use kdgame::logic::saves::{self, msav, SaveError, SaveOrigin};
use std::path::PathBuf;

/// Простые куски не трогают каталог игры: годится и несуществующий.
fn no_game() -> Assets {
    Assets::new(PathBuf::from("/nonexistent-kdr-game"))
}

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
    let (data, report) = msav::import(&fixture("save6.sav"), &no_game()).expect("импорт");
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
    // Двери, которыми пользовались на этой карте: все имена дерева 1, не только открытые.
    let used = data.doors.expect("память дверей").used;
    for name in ["h_house:door05", "h_house:door4", "h_house:lift1"] {
        assert!(used.contains(name), "{name} в {used:?}");
    }
    // Справочник: вещи и силы приезжают узлами в порядке файла.
    let handbook = data.handbook.expect("справочник");
    assert!(!handbook.things.is_empty());
    assert!(handbook
        .things
        .iter()
        .any(|node| node.sys_name == "database"));
    // Убитые: герои и торговцы поимённо, рядовые счётчиками.
    let kills = data.kills.expect("убитые");
    assert!(kills.dead_heroes.contains("lor"));
    assert!(kills.dead_heroes.contains("stream"));
    assert!(kills.dead_traders.contains("toru"));
    assert!(report.imported.iter().any(|name| name == "logic_spawner"));
    // Образ levels.dat внутри сейва: блоки карт по четыре куска, имена карт сохранились не у всех.
    assert!(report.level_blocks.1 >= report.level_blocks.0);
}

#[test]
fn the_levels_dat_file_of_the_original_holds_one_small_msav_per_map() {
    let bytes = fixture("levels.dat");
    let image = msav::chunks::level_image_file(&bytes).expect("образ разбирается");
    assert_eq!(image.blocks.len(), 2, "две карты в памяти");
    for (_, block) in &image.blocks {
        let archive = msav::parse(block).expect("блок — маленький MSAV");
        assert_eq!(archive.chunks.len(), 4);
        assert!(archive.chunk("level_objects_data").is_some());
        assert!(archive.chunk("level_all_dead_list").is_some());
    }
    // Каталог записан с ошибкой оригинала (`sub_524390` пишет 16 байт значения, `sub_524090` читает 4):
    // карты названы не все. Название блока `china_town` читается чисто.
    assert!(
        image
            .named
            .iter()
            .any(|(name, offset)| name == "china_town" && *offset == 0x4c9),
        "{:?}",
        image.named
    );
}

#[test]
fn a_bare_load_of_an_original_save_asks_for_the_game_directory() {
    match saves::from_bytes(&fixture("save2.sav")) {
        Err(SaveError::Format(reason)) => {
            assert!(reason.contains(".sav"), "причина названа: {reason}");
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
    let (data, report) = msav::import(&bytes, &no_game()).expect("импорт с лишним куском");
    assert_eq!(data.header.level, "h_house");
    assert_eq!(data.purse.map(|purse| purse.amount), Some(0x39b));
    assert!(
        report
            .skipped
            .iter()
            .any(|(name, len, _)| name == "logic_helper" && *len == extra.len()),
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

/// Каждый тяжёлый кусок каждого из пяти настоящих сейвов разбирается строго до последнего байта своей раскладкой; число тел, ячеек и узлов сходится с ожидаемым.
#[test]
fn every_heavy_chunk_of_every_real_save_decodes_to_the_last_byte() {
    use kdgame::logic::saves::msav::{display, entities, logic_frame, players, scripts};
    for name in [
        "save2.sav",
        "save3.sav",
        "save4.sav",
        "save5.sav",
        "save6.sav",
    ] {
        let bytes = fixture(name);
        let archive = msav::parse(&bytes).expect("контейнер");
        let chunk = |chunk: &str| {
            archive
                .chunk(chunk)
                .unwrap_or_else(|| panic!("{name}: нет {chunk}"))
        };
        let bodies = entities::decode(chunk("logic_entities"))
            .unwrap_or_else(|error| panic!("{name}: logic_entities: {error}"));
        let cells = display::decode_cells(chunk("CPOOL"))
            .unwrap_or_else(|error| panic!("{name}: CPOOL: {error}"));
        // Каждое тело с объектом показа ссылается на существующую ячейку.
        for body in &bodies {
            if let Some(graph) = &body.graph {
                assert!(
                    !matches!(
                        cells.get(graph.cell as usize),
                        None | Some(display::Cell::Hole)
                    ),
                    "{name}: тело {} без ячейки показа {}",
                    body.number,
                    graph.cell
                );
            }
        }
        display::decode_floor(chunk("items"))
            .unwrap_or_else(|error| panic!("{name}: items: {error}"));
        display::decode_depot(chunk("logic_depot"))
            .unwrap_or_else(|error| panic!("{name}: logic_depot: {error}"));
        display::decode_bureau(chunk("logic_bureau"), "logic_bureau")
            .unwrap_or_else(|error| panic!("{name}: logic_bureau: {error}"));
        players::decode(chunk("logic_players"))
            .unwrap_or_else(|error| panic!("{name}: logic_players: {error}"));
        logic_frame::decode_heroes(chunk("game_logic"))
            .unwrap_or_else(|error| panic!("{name}: game_logic: {error}"));
        let level = logic_frame::decode_level(chunk("Lvdta"))
            .unwrap_or_else(|error| panic!("{name}: Lvdta: {error}"));
        assert!(!level.objects.is_empty(), "{name}");
        let campaign = scripts::decode(chunk("logic_scr_scenes"))
            .unwrap_or_else(|error| panic!("{name}: logic_scr_scenes: {error}"));
        assert_eq!(campaign.nodes.len(), 3176, "{name}: узлов кампании");
        scripts::decode_stashes(&campaign)
            .unwrap_or_else(|error| panic!("{name}: хвост кампании: {error}"));
        // Блоки памяти карт внутри образа levels.dat разбираются теми же раскладками.
        let image = msav::chunks::level_image(chunk("logic_level_data")).expect("образ");
        for (_, block) in &image.blocks {
            let inner = msav::parse(block).expect("блок");
            display::decode_bureau(
                inner.chunk("level_bureau_data").expect("ящики блока"),
                "level_bureau_data",
            )
            .unwrap_or_else(|error| panic!("{name}: level_bureau_data: {error}"));
        }
    }
}

/// Все пять настоящих сейвов (`save2..save6`, h_house и другие карты) проходят простые куски без остатка: каждый разбор обязан дойти ровно до конца куска.
#[test]
fn every_real_original_save_decodes_its_simple_chunks_to_the_last_byte() {
    for name in [
        "save2.sav",
        "save3.sav",
        "save4.sav",
        "save5.sav",
        "save6.sav",
    ] {
        let bytes = fixture(name);
        let (data, report) =
            msav::import(&bytes, &no_game()).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(!data.header.level.is_empty(), "{name}: уровень назван");
        assert!(data.kills.is_some() && data.doors.is_some(), "{name}");
        assert!(report.imported.len() >= 10, "{name}: {:?}", report.imported);
    }
}

// --- Сейвы игры 2002 года (MSAV версии 4, 41 кусок) -------------------------------------------
// Личные файлы владельца, в репозиторий не кладутся: каталог из `KDR_EXTRA_SAVES_DIR`
// (по умолчанию `/tmp/kdr-saves-user/Saves`); нет файлов — тесты ничего не проверяют и пишут
// причину в stderr.

fn extra_saves() -> Vec<(String, Vec<u8>)> {
    let dir = std::env::var_os("KDR_EXTRA_SAVES_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp/kdr-saves-user/Saves"));
    let found: Vec<(String, Vec<u8>)> = (0..8)
        .filter_map(|index| {
            let name = format!("save{index}.sav");
            std::fs::read(dir.join(&name))
                .ok()
                .map(|bytes| (name, bytes))
        })
        .collect();
    if found.is_empty() {
        eprintln!(
            "сейвов игры 2002 года в {} нет: проверка пропущена",
            dir.display()
        );
    }
    found
}

#[test]
fn the_container_reads_saves_of_the_2002_game_with_forty_one_chunks() {
    for (name, bytes) in extra_saves() {
        let archive = msav::parse(&bytes).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(archive.version, 4, "{name}: версия игры 2002 года");
        assert_eq!(archive.chunks.len(), 41, "{name}");
        for new in ["logic_quests", "logic_helper", "logic_first_phrase"] {
            assert!(archive.chunk(new).is_some(), "{name}: нет {new}");
        }
        assert!(
            archive.chunk("uc_leveldescs").is_none(),
            "{name}: кусков uc_* у версии 4 нет"
        );
    }
}

#[test]
fn every_chunk_of_the_2002_saves_decodes_to_the_last_byte() {
    use kdgame::logic::saves::msav::{chunks, display, entities, logic_frame, players};
    for (name, bytes) in extra_saves() {
        let archive = msav::parse(&bytes).expect("контейнер");
        let version = archive.version;
        let chunk = |chunk: &str| {
            archive
                .chunk(chunk)
                .unwrap_or_else(|| panic!("{name}: нет {chunk}"))
        };
        let bodies = entities::decode_versioned(chunk("logic_entities"), version)
            .unwrap_or_else(|error| panic!("{name}: logic_entities: {error}"));
        assert!(!bodies.is_empty(), "{name}");
        let cells = display::decode_cells_versioned(chunk("CPOOL"), version)
            .unwrap_or_else(|error| panic!("{name}: CPOOL: {error}"));
        for body in &bodies {
            if let Some(graph) = &body.graph {
                assert!(
                    !matches!(
                        cells.get(graph.cell as usize),
                        None | Some(display::Cell::Hole)
                    ),
                    "{name}: тело {} без ячейки показа {}",
                    body.number,
                    graph.cell
                );
            }
        }
        display::decode_floor(chunk("items"))
            .unwrap_or_else(|error| panic!("{name}: items: {error}"));
        display::decode_depot(chunk("logic_depot"))
            .unwrap_or_else(|error| panic!("{name}: logic_depot: {error}"));
        display::decode_bureau(chunk("logic_bureau"), "logic_bureau")
            .unwrap_or_else(|error| panic!("{name}: logic_bureau: {error}"));
        let ring = players::decode_versioned(chunk("logic_players"), version)
            .unwrap_or_else(|error| panic!("{name}: logic_players: {error}"));
        assert_eq!(ring.slots.len(), 3, "{name}: у игры 2002 года три игрока");
        let (class, heroes) = logic_frame::decode_heroes_versioned(chunk("game_logic"), version)
            .unwrap_or_else(|error| panic!("{name}: game_logic: {error}"));
        assert_eq!(class, "UsualLogicFrame", "{name}");
        assert!(heroes.is_empty(), "{name}: записей героев до версии 16 нет");
        chunks::spectator_legacy(chunk("logic_player_spectator"))
            .unwrap_or_else(|error| panic!("{name}: logic_player_spectator: {error}"));
        for simple in ["logic_diary", "logic_news"] {
            assert!(!chunk(simple).is_empty(), "{name}: {simple}");
        }
    }
}

/// Обрезанный или битый файл даёт ошибку, а не панику: проверка на каждой границе куска.
#[test]
fn a_truncated_or_corrupted_save_is_an_error_not_a_panic() {
    let mut files = vec![("fixture".to_owned(), fixture("save2.sav"))];
    files.extend(extra_saves().into_iter().take(1));
    for (name, bytes) in files {
        for cut in [0, 4, 11, 35, 36, 1000, bytes.len() / 2, bytes.len() - 1] {
            let _ = msav::parse(&bytes[..cut]);
            let _ = msav::peek(&bytes[..cut]);
        }
        // Испорченное оглавление и число кусков.
        let mut broken = bytes.clone();
        broken[12..16].copy_from_slice(&0x7FFF_FFFF_u32.to_le_bytes());
        assert!(msav::parse(&broken).is_err(), "{name}: число кусков");
        let mut broken = bytes.clone();
        broken[16..20].copy_from_slice(&0xFFFF_FFF0_u32.to_le_bytes());
        assert!(msav::parse(&broken).is_err(), "{name}: смещение оглавления");
    }
}
