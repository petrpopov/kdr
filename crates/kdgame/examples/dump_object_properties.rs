//! Разведка: какие свойства несут размещения объектов `.mllev` по всему корпусу?
//!
//! Раньше их читали мимо; теперь они нужны, потому что это ПОВЕДЕНИЕ уровня: `Name` — идентичность, по которой адресуется тактический `.grid`, а остальное описывает двери, контейнеры и разрушаемое.
//!
//! Использование: `cargo run -q -p kdgame --example dump_object_properties [level] [key]`: без аргументов — гистограмма ключей по всем поставочным картам; `level` — гистограмма ключей плюс примеры значений по ключам для этой карты; `level key` — каждое размещение на карте, несущее `key`, с его значением.

use std::collections::BTreeMap;
use std::path::PathBuf;

use kdgame::data::level::document::LevelDocument;

fn main() {
    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let mut arguments = std::env::args().skip(1);
    let only = arguments.next();
    let key_filter = arguments.next();

    let mut levels: Vec<String> = std::fs::read_dir(&maps)
        .expect("read maps dir")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension()?.eq_ignore_ascii_case("mllev"))
                .then(|| path.file_stem()?.to_str().map(str::to_owned))
                .flatten()
        })
        .collect();
    levels.sort();
    if let Some(one) = &only {
        levels.retain(|level| level == one);
    }

    // ключ -> (размещений с ним, карт с ним, до 6 различных примеров значений)
    let mut keys: BTreeMap<String, (usize, usize, Vec<String>)> = BTreeMap::new();
    let mut placements = 0usize;
    let mut named = 0usize;
    for level in &levels {
        let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).expect("read level");
        let document = LevelDocument::parse(level, &bytes).expect("parse level");
        let mut here: BTreeMap<String, usize> = BTreeMap::new();
        for placement in &document.object_placements {
            placements += 1;
            if placement.name().is_some() {
                named += 1;
            }
            if let (Some(key), Some(_)) = (&key_filter, &only) {
                if let Some(value) = placement.property(key) {
                    println!("{level} {} = {value}", placement.path);
                }
            }
            for (name, value) in &placement.properties {
                *here.entry(name.clone()).or_default() += 1;
                let slot = keys.entry(name.clone()).or_default();
                slot.0 += 1;
                if slot.2.len() < 6 && !slot.2.iter().any(|sample| sample == value) {
                    slot.2.push(value.clone());
                }
            }
        }
        for key in here.keys() {
            keys.entry(key.clone()).or_default().1 += 1;
        }
    }

    println!(
        "== {} maps, {placements} object placements ({named} with a Name) ==",
        levels.len()
    );
    for (key, (count, maps_with, samples)) in &keys {
        println!("{count:6} on {maps_with:2} maps  {key:24} e.g. {samples:?}");
    }
}
