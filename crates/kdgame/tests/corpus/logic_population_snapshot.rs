//! Слепок расстановки по всем картам игры: кто, в какой клетке, каким углом, в каком порядке,
//! и где после прохода стоит генератор.
//!
//! ⛔ **Это НАШ выход, а не выход оригинала.** Слепок не доказывает правоту порта ни в одной
//! строке — он ловит только то, что правка сдвинула расстановку там, где её не собирались
//! трогать. Доказательства живут в `crates/kdgame/oracle/gold/` и снимаются исполнением
//! байтов `kdgame.exe` (`crates/kdgame/oracle/EMULATOR-ORACLE.md`).
//!
//! Слепок свой у каждой версии данных: файл `oracle/reference/population/<отпечаток>.tsv`, где
//! отпечаток — хеш входов расстановки (таблицы спавна и сетки всех карт, `people.txt`, `tech.txt`,
//! `item_sets.txt`). Новая версия игры (2.05 переставил `gorn_5` и подкрепления `prison`) получает
//! свой слепок, а не ломает слепок прежней. Для незнакомых данных тест сообщает отпечаток и
//! пропускается.
//!
//! Записать слепок для текущих данных: `KDR_BLESS_SNAPSHOT=1 cargo test -p kdgame --features corpus
//! --test corpus logic_population_snapshot`.

use crate::common::game_dir;
use crate::common::shipped_corpus;
use kdgame::data::Assets;
use kdgame::level::assets::LevelAssets;
use kdgame::logic::grid::Grid;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::rng::Lehmer;
use kdgame::logic::spawn::{load_spawn_table, Section};
use kdgame::logic::spawn_runtime::{populate_into, Occupancy};
use std::path::Path;

/// То же зерно, что у `tests/logic_population.rs`: число само по себе ничего не значит,
/// важно, что слепок и его перепроверка берут ОДНО.
const SNAPSHOT_SEED: u32 = 0xC0FF_EE42;
const SNAPSHOT_PHASE: i32 = 0;
const SNAPSHOT_DIR: &str = "oracle/reference/population";

/// FNV-1a 64 над входами расстановки: по каждой карте имя, таблица спавна и сетка, затем таблицы
/// людей, техники и наборов предметов. Байты читаются тем же путём, что у игры (VFS паков).
fn data_fingerprint(base: &Path) -> String {
    let assets = Assets::new(base.to_path_buf());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        // Граница куска: «ab»+«c» и «a»+«bc» дают разный отпечаток.
        hash ^= bytes.len() as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for level in shipped_levels(base) {
        feed(level.as_bytes());
        feed(
            &assets
                .asset_bytes(&format!("scripts/spawn/{level}.txt"))
                .unwrap_or_default(),
        );
        feed(&assets.grid_bytes(&level).unwrap_or_default());
    }
    for table in ["people", "tech", "item_sets"] {
        feed(
            &assets
                .asset_bytes(&format!("scripts/logic/{table}.txt"))
                .unwrap_or_default(),
        );
    }
    format!("{hash:016x}")
}
fn shipped_levels(base: &Path) -> Vec<String> {
    let unpacked = base.join("Data_unpacked");
    let mut levels: Vec<String> = Vec::new();
    for overlay in ["kdr_scripts", "datavz"] {
        for stem in
            shipped_corpus::shipped_stems(&unpacked.join(overlay).join("Scripts/Spawn"), "txt")
        {
            if stem != "ai" {
                levels.push(stem);
            }
        }
    }
    levels.sort();
    levels.dedup();
    levels
}

fn section_name(section: Section) -> &'static str {
    match section {
        Section::People => "people",
        Section::Vehicles => "vehicles",
        Section::Traders => "traders",
    }
}

/// Одна строка слепка на одно поставленное тело плюс строка `=rng` на карту: два жребия,
/// взятые ПОСЛЕ прохода. Они фиксируют, сколько поток потратил, без публичного счётчика.
fn snapshot_text(base: &Path) -> String {
    let assets = Assets::new(base.to_path_buf());
    let mut out = String::from(
        "# СЛЕПОК ПОРТА, не оригинала. Перезапись: KDR_BLESS_SNAPSHOT=1\nlevel\torder\tsection\tperson\thex\tfacing\tteam\tlabel\n",
    );
    for level in shipped_levels(base) {
        let Ok(grid_bytes) = assets.grid_bytes(&level) else {
            eprintln!("{level}: пропущена — не прочитался файл сетки (.grid)");
            continue;
        };
        let Ok(grid) = Grid::parse(&level, &grid_bytes) else {
            eprintln!("{level}: пропущена — сетка не разобралась (Grid::parse)");
            continue;
        };
        let Ok(people) = PeopleTables::load(&assets) else {
            eprintln!("{level}: пропущена — не прочиталась таблица людей (PeopleTables)");
            continue;
        };
        let Ok(table) = load_spawn_table(&assets, &level) else {
            eprintln!("{level}: пропущена — не прочиталась таблица расстановки (Scripts/Spawn)");
            continue;
        };
        let mut rng = Lehmer::new(SNAPSHOT_SEED);
        let mut occupied = Occupancy::new(grid.hexes.len());
        let population = populate_into(
            &table,
            &grid,
            &people,
            SNAPSHOT_PHASE,
            &mut rng,
            &mut occupied,
        );
        for (order, body) in population.placed.iter().enumerate() {
            out.push_str(&format!(
                "{level}\t{order}\t{}\t{}\t{}\t{:.3}\t{}\t{}\n",
                section_name(body.section),
                body.person,
                body.hex,
                body.facing_degrees,
                body.team,
                body.label
            ));
        }
        let integer_probe = rng.next_below(u32::MAX);
        let real_probe = rng.next_f32();
        out.push_str(&format!(
            "{level}\t=rng\t-\t-\t{integer_probe}\t{real_probe:.9}\t-\t-\n"
        ));
    }
    out
}

#[test]
fn every_shipped_level_seats_exactly_the_bodies_the_snapshot_records() {
    let base = game_dir();
    let fingerprint = data_fingerprint(&base);
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(SNAPSHOT_DIR)
        .join(format!("{fingerprint}.tsv"));
    let actual = snapshot_text(&base);
    if std::env::var_os("KDR_BLESS_SNAPSHOT").is_some() {
        std::fs::create_dir_all(path.parent().expect("у слепка есть каталог"))
            .expect("создать каталог слепка");
        std::fs::write(&path, &actual).expect("записать слепок");
        eprintln!("слепок перезаписан: {}", path.display());
        return;
    }
    let Ok(expected) = std::fs::read_to_string(&path) else {
        eprintln!(
            "skip: нет слепка для данных {} (отпечаток {fingerprint}); записать: \
             KDR_BLESS_SNAPSHOT=1",
            base.display()
        );
        return;
    };
    if expected != actual {
        let expected_lines: Vec<&str> = expected.lines().collect();
        let actual_lines: Vec<&str> = actual.lines().collect();
        for (number, (want, got)) in expected_lines.iter().zip(&actual_lines).enumerate() {
            assert_eq!(want, got, "строка {number} слепка разошлась");
        }
        panic!(
            "слепок разошёлся длиной: было {} строк, стало {}",
            expected_lines.len(),
            actual_lines.len()
        );
    }
}
