//! Reconnaissance: what section paths does the `.mllev` archive actually contain, corpus-wide?
//!
//! M2 only ever activated `general/basis`, `general/lightmap`, `general/shared/mesh/*` and the
//! `general/floors/*/{object,effect}/*` placements. M3 needs the zones the spawn tables address by
//! name, so the first question is which archive paths exist at all.
//!
//! Usage: `cargo run -q -p kdgame --example dump_sections [level]`  (no level = every shipped map)

use std::collections::BTreeMap;
use std::path::PathBuf;

use kdgame::level::document::LevelDocument;

/// Collapse `.../floors/3/object/Box12` into `.../floors/#/object/#` so distinct shapes, not
/// distinct instances, are what gets counted.
fn shape(path: &str) -> String {
    path.split('/')
        .map(|part| {
            let alnum_tail_is_digits = part
                .trim_start_matches(|c: char| c.is_ascii_alphabetic() || c == '_')
                .chars()
                .all(|c| c.is_ascii_digit());
            if !part.is_empty() && alnum_tail_is_digits && part.chars().any(|c| c.is_ascii_digit())
            {
                let head: String = part
                    .chars()
                    .take_while(|c| c.is_ascii_alphabetic() || *c == '_')
                    .collect();
                format!("{head}#")
            } else {
                part.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn main() {
    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let only = std::env::args().nth(1);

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
        levels.retain(|l| l == one);
    }

    let mut totals: BTreeMap<String, (usize, usize)> = BTreeMap::new(); // shape -> (records, maps)
    for level in &levels {
        let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).expect("read level");
        let doc = match LevelDocument::parse(level, &bytes) {
            Ok(doc) => doc,
            Err(error) => {
                println!("{level}: PARSE FAILED: {error}");
                continue;
            }
        };
        let mut here: BTreeMap<String, usize> = BTreeMap::new();
        for section in &doc.sections {
            *here.entry(shape(&section.path)).or_default() += 1;
        }
        if only.is_some() {
            println!("== {level}: {} sections ==", doc.sections.len());
            for (shape, count) in &here {
                println!("{count:6}  {shape}");
            }
            let mut names: Vec<&str> = doc
                .sections
                .iter()
                .map(|s| s.path.rsplit('/').next().unwrap_or(""))
                .collect();
            names.sort_unstable();
            names.dedup();
            println!("-- distinct leaf names: {} --", names.len());
        }
        for (shape, count) in here {
            let slot = totals.entry(shape).or_default();
            slot.0 += count;
            slot.1 += 1;
        }
    }

    println!("== corpus: {} maps ==", levels.len());
    for (shape, (records, maps_with)) in &totals {
        println!("{records:7} records  on {maps_with:2} maps  {shape}");
    }
}
