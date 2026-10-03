//! Headless real-data gate for `Scripts/Logic/`: every shipped table parses, with the exact
//! shape the shipped bytes have. The corpus is discovered at runtime and never copied here.
//!
//! The expected sizes were counted straight off the shipped files with an independent script, not
//! read back out of this port — so a reader regression that drops or invents records fails here
//! instead of quietly changing what the game contains.

use crate::common::game_dir;
use crate::common::shipped_corpus;
use kdgame::logic::table::Table;
use kdgame::logic::tables::{load_logic_table, LOGIC_TABLES};
use kdgame::shell::Assets;

/// `(table, columns, rows)` — rows exclude the header and the all-blank separator records
/// (`people.txt` has 4 of those, `tech.txt` 2).
const SHIPPED_SHAPES: [(&str, usize, usize); 18] = [
    ("alignment", 5, 14),
    ("ammunition", 24, 61),
    ("armors", 23, 13),
    ("equipment", 23, 50),
    ("forces", 4, 13),
    ("grenades", 26, 9),
    ("helper", 4, 11),
    ("item_sets", 4, 254),
    ("levelups", 1, 18),
    ("logic_sounds", 3, 31),
    ("news", 6, 64),
    ("panic", 5, 7),
    ("people", 36, 166),
    ("str_res", 3, 339),
    // Transposed: 166 property rows become columns, 15 traders become records.
    ("tech", 46, 59),
    ("traders", 166, 15),
    ("traits_desc", 2, 8),
    ("weapons", 34, 49),
];

fn assets() -> Option<Assets> {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return None;
    }
    Some(Assets::new(base))
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_shipped_logic_table_parses_with_its_shipped_shape() {
    let Some(assets) = assets() else { return };
    let mut shapes: Vec<(&str, usize, usize)> = Vec::new();
    for name in LOGIC_TABLES {
        let table = load_logic_table(&assets, name)
            .unwrap_or_else(|error| panic!("{name}.txt must parse: {error}"));
        shapes.push((name, table.columns().len(), table.len()));
    }
    let mut expected = SHIPPED_SHAPES;
    expected.sort_unstable();
    shapes.sort_unstable();
    assert_eq!(shapes, expected.to_vec());
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_record_of_every_table_is_padded_to_the_column_count() {
    // The reader pads short records; nothing may read as "missing column" further up.
    let Some(assets) = assets() else { return };
    for name in LOGIC_TABLES {
        let table = load_logic_table(&assets, name).expect("parse");
        let columns = table.columns().len();
        for row in table.rows() {
            assert!(
                row.field(columns - 1).is_some(),
                "{name}.txt record {} is short of {columns} fields",
                row.number()
            );
        }
    }
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_key_column_of_every_keyed_table_is_non_empty_and_unique() {
    // `sys_name` is the identifier the rest of the data references. Tables that do not have one
    // (`levelups` is a bare list of numbers) are simply skipped rather than special-cased away.
    //
    // Two shipped tables repeat a key, and both are authored data rather than a reader fault, so
    // they are asserted exactly instead of being waved through:
    //
    // * `helper.txt` lists `new_hero` twice — two different tip texts.
    // * `str_res.txt` lists `aui_unsuitable_pack` twice with two DIFFERENT translations
    //   ("неподходящее место" and "Надели скафандр").
    //
    // Which one wins is an open question for M8: it depends on whether the original inserts into
    // its string map with `insert` (first wins) or `operator[]` (last wins). Nothing above needs
    // the answer yet — but a consumer that silently picks one must not do so by accident.
    let Some(assets) = assets() else { return };
    let mut duplicates: Vec<(&str, String)> = Vec::new();
    for name in LOGIC_TABLES {
        let table = load_logic_table(&assets, name).expect("parse");
        if table.column_index("sys_name").is_none() {
            continue;
        }
        let mut seen: Vec<&str> = Vec::new();
        for row in table.rows() {
            let key = row.get("sys_name").expect("sys_name column");
            assert!(
                !key.trim().is_empty(),
                "{name}.txt record {} has an empty sys_name",
                row.number()
            );
            if seen.contains(&key) {
                duplicates.push((name, key.to_owned()));
            }
            seen.push(key);
        }
    }
    assert_eq!(
        duplicates,
        [
            ("helper", "new_hero".to_owned()),
            ("str_res", "aui_unsuitable_pack".to_owned()),
        ]
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn cp1251_names_decode_as_cyrillic_not_mojibake() {
    let Some(assets) = assets() else { return };
    let weapons = load_logic_table(&assets, "weapons").expect("parse");
    let du = weapons
        .rows()
        .find(|row| row.get("sys_name") == Some("du"))
        .expect("weapons.txt must list `du`");
    assert_eq!(du.get("name"), Some("Дамский угодник"));
    // The one quoted-name shape the escape rule has to survive: `"А.Г. ""Клевер"""`.
    assert!(
        weapons
            .rows()
            .any(|row| row.get("name").is_some_and(|name| name.contains('"'))),
        "weapons.txt should still carry a name with an embedded quote"
    );
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn traders_is_read_transposed_with_traders_as_records() {
    let Some(assets) = assets() else { return };
    let traders = load_logic_table(&assets, "traders").expect("parse");
    let doshi = traders
        .rows()
        .find(|row| row.get("sys_name") == Some("doshi"))
        .expect("traders.txt must list `doshi`");
    assert_eq!(doshi.get("name"), Some("Доши"));
    assert_eq!(doshi.get("animations"), Some("scripts/species/army.txt"));
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn multi_line_helper_text_survives_as_one_field() {
    let Some(assets) = assets() else { return };
    let helper = load_logic_table(&assets, "helper").expect("parse");
    let multi_line = helper
        .rows()
        .filter(|row| row.get("message").is_some_and(|text| text.contains('\n')))
        .count();
    assert_eq!(
        multi_line, 10,
        "helper.txt ships 10 tips whose text spans several lines"
    );
}

#[test]
fn a_table_with_a_record_longer_than_its_header_is_rejected() {
    // Guards the strict rule against being loosened into a silent truncation.
    let error = Table::parse("synthetic.txt", b"a\tb\r\n1\t2\t3\r\n").unwrap_err();
    assert_eq!(error.record, Some(1));
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_level_table_and_start_level_read_from_the_shipped_scripts() {
    use kdgame::logic::levels::{load_start_level, LevelTable};

    let Some(assets) = assets() else { return };
    let mut table = LevelTable::load(&assets).expect("levels.txt must parse");
    // Песочница разработчика (`h_sandbox`) добавляет в живой `Scripts/levels.txt` 59-ю строку и в
    // `Maps/` 33-й `.mllev`; там же временами заводятся AppleDouble-двойники macOS. Оба числа
    // ниже меряют ШИПНУТУЮ поставку, поэтому и таблица, и каталог проходят через
    // `shipped_corpus` — не наоборот (числа 58/32 не трогаем).
    shipped_corpus::retain_shipped_levels(&mut table);
    // 58 rows for 32 shipped maps: the surplus are Power of Law: Missions levels with no `.mllev`.
    assert_eq!(table.levels.len(), 58);

    let maps = game_dir().join("Data_unpacked/kdr_maps/Maps");
    let available: Vec<String> = shipped_corpus::shipped_stems(&maps, "mllev");
    assert_eq!(available.len(), 32);

    // 31 of the 32 shipped maps have a row; `suburbia_night` has none, which is why it never
    // loads in-game and why no `.grid` ships for it.
    let playable = table.playable(&available);
    assert_eq!(playable.len(), 31);
    assert!(table.get("suburbia_night").is_none());

    // Start level: `h_house`, the map the port already renders.
    assert_eq!(
        load_start_level(&assets).expect("startlevel.txt"),
        "h_house"
    );

    let h_house = table.get("h_house").expect("h_house row");
    assert_eq!(
        h_house.exits[..3]
            .iter()
            .map(|exit| exit.as_deref().unwrap_or("none"))
            .collect::<Vec<_>>(),
        ["china_town", "freezone", "redhot"]
    );
    assert_eq!(h_house.display_name, "Жилая зона");
}

#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn every_exit_names_a_level_the_table_knows() {
    // A destination the table cannot resolve would be a transition into nothing.
    use kdgame::logic::levels::LevelTable;

    let Some(assets) = assets() else { return };
    let table = LevelTable::load(&assets).expect("parse");
    let mut unknown: Vec<(&str, &str)> = Vec::new();
    for (level, destinations) in table.exit_graph() {
        for destination in destinations {
            if table.get(destination).is_none() {
                unknown.push((level, destination));
            }
        }
    }
    assert!(unknown.is_empty(), "exits into unknown levels: {unknown:?}");
}

/// W1 (спека `docs/superpowers/specs/2026-09-24-script-coverage-spec.md`): cue-плеер
/// UI-звуков ≙ `SndPlayerImp` `sub_558100` → `sub_558BF0(N)`. Нумерация cue — СТРОКИ ДАННЫХ
/// `logic_sounds.txt` 0-based, заголовки секций (`Drag & Drop`, `TradeMenu`, `In Game Sounds`)
/// НЕ считаются. Доказано парами фабрики `sub_5B0980` (head `(0,1)` … backpack `(16,17)`,
/// `docs/archive/audit/m8/recon-slots-engine.md` §2.6) и четырьмя прямыми cue: 22 =
/// `sell_to_trader` (`sub_588B00`), 25 = `levelup` (`sub_514190`, `[0x5141EA]`), 26 =
/// `logic_denied` (`sub_5888C0`), 27 = `journal_was_updated` (`sub_569F30`). Все 28 имён и
/// wav-путей приколоты здесь построчно — сдвиг строки в файле сломал бы звуки перетаскивания
/// незаметно для компилятора.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn logic_sounds_cue_numbering_skips_section_rows_and_pins_every_name() {
    use kdgame::logic::logic_sounds::LogicSounds;

    let Some(assets) = assets() else { return };
    let table = load_logic_table(&assets, "logic_sounds").expect("logic_sounds.txt must parse");
    let sounds = LogicSounds::parse(&table);

    // (cue, sys_name, вариант) — вся шипнутая таблица, 0-based без секций.
    let expected: [(i32, &str, &str); 28] = [
        (0, "drag_from_head", "sounds/interface/pickup.wav"),
        (1, "drop_to_head", "sounds/interface/head.wav"),
        (2, "drag_from_body", "sounds/interface/pickup.wav"),
        (3, "drop_to_body", "sounds/interface/body.wav"),
        (4, "drag_from_hands", "sounds/interface/pickup.wav"),
        (5, "drop_to_hands", "sounds/interface/hand.wav"),
        (6, "drag_from_knees", "sounds/interface/pickup.wav"),
        (7, "drop_to_knees", "sounds/interface/hand.wav"),
        (8, "drag_from_box", "sounds/interface/pickup.wav"),
        (9, "drop_to_box", "sounds/interface/pickup.wav"),
        (10, "drag_from_ground", "sounds/interface/pickup.wav"),
        (11, "drop_to_ground", "sounds/interface/ground.wav"),
        (12, "drag_from_market", "sounds/interface/pickup.wav"),
        (13, "drop_to_market", "sounds/interface/market.wav"),
        (14, "drag_from_implants", "sounds/interface/pickup.wav"),
        (15, "drop_to_implants", "sounds/interface/pickup.wav"),
        (16, "drag_from_backpack", "sounds/interface/pickup.wav"),
        (17, "drop_to_backpack", "sounds/interface/backpack.wav"),
        (18, "unsuitable_parameter", "sounds/interface/not.wav"),
        (
            19,
            "incompatible_suit_and_weapon",
            "sounds/interface/buy_failed.wav",
        ),
        (
            20,
            "buy_from_trader_succeed",
            // Опечатка «sucseed» — в файле И в самом wav; чинить её нельзя, файл не найдётся.
            "sounds/interface/buy_sucseed.wav",
        ),
        (21, "buy_from_trader_failed", "sounds/interface/not.wav"),
        (22, "sell_to_trader", "sounds/interface/sell.wav"),
        (23, "no_any_quest", "sounds/interface/no_quest.wav"),
        (24, "new_quest", "sounds/interface/j_update.wav"),
        (25, "levelup", "sounds/interface/levelup.wav"),
        (26, "logic_denied", "sounds/interface/j_update.wav"),
        (27, "journal_was_updated", "sounds/interface/j_update.wav"),
    ];
    assert_eq!(
        sounds.len(),
        expected.len(),
        "28 строк данных, 31 с секциями"
    );
    for (cue, name, variant) in expected {
        let entry = sounds
            .cue(cue)
            .unwrap_or_else(|| panic!("cue {cue} потерялся"));
        assert_eq!(entry.sys_name, name, "cue {cue}");
        assert_eq!(entry.variant, variant, "cue {cue}");
        // Обратное направление — порт адресуется по sys_name, а не по номеру.
        assert_eq!(sounds.variant(name), Some(variant), "имя {name}");
    }

    // Каждый вариант — реальный wav шипнутой поставки (каталог `Sounds/interface/`).
    for (_, _, variant) in expected {
        let on_disk = game_dir()
            .join("Data_unpacked/kdr_sounds")
            .join(variant.replace("sounds/", "Sounds/"));
        assert!(on_disk.is_file(), "{} missing", on_disk.display());
    }
}
