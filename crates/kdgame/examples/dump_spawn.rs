//! Кто стоит на уровне, и существует ли всё, что им нужно?
//!
//! Слой данных невидим: пока ничто не рисует персонажа, единственный способ на него посмотреть — напечатать. Дамп обходит `Scripts/Spawn/<level>.txt` уровня и для каждой записи спавна разрешает всю цепочку так, как это сделала бы игра: имя → `people.txt`/`tech.txt`, скин → поставочный `.SKIN`, таблица анимаций → `species/*.txt` и каждый упомянутый клип → `.SKEL`.
//!
//! Использование: `cargo run -q -p kdgame --example dump_spawn [level]`: без аргументов — одна сводная строка на поставочный уровень, затем итоги корпуса; с `level` — каждая запись спавна этого уровня с разрешённой цепочкой.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use kdgame::data::Assets;
use kdgame::logic::ai_table::AiTable;
use kdgame::logic::people::PeopleTables;
use kdgame::logic::spawn::{load_spawn_table, ItemCell, Section};
use kdgame::model::species::Species;

/// Каждый файл под `root` с расширением `extension` без учёта регистра: поставочное дерево смешивает `.SKEL` с `.skel` и `.SKIN` с `.skin`, а оригинал разрешает оба на регистронезависимой файловой системе.
fn collect(root: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, extension, out);
        } else if path
            .extension()
            .is_some_and(|found| found.eq_ignore_ascii_case(extension))
        {
            out.push(path);
        }
    }
}

/// Имена файлов без расширения в нижнем регистре — так надо сравнивать каждое имя в поставочных таблицах.
fn stems(root: &Path, extension: &str) -> BTreeSet<String> {
    let mut files = Vec::new();
    collect(root, extension, &mut files);
    files
        .iter()
        .filter_map(|path| path.file_stem().and_then(|stem| stem.to_str()))
        .map(str::to_lowercase)
        .collect()
}

fn cell(name: &str, cell: &ItemCell) -> Option<String> {
    match cell {
        ItemCell::Empty => None,
        ItemCell::Fixed(item) => Some(format!("{name}={item}")),
        // `None` — литеральное ключевое слово `none`: слот в розыгрыше, ничего не выдающий.
        ItemCell::Choice(options) => {
            let options: Vec<&str> = options
                .iter()
                .map(|option| option.as_deref().unwrap_or("(nothing)"))
                .collect();
            Some(format!("{name}=one of {}", options.join("/")))
        }
        ItemCell::All(options) => Some(format!("{name}=all of {}", options.join("+"))),
    }
}

fn main() {
    let base = kdr_test_paths::require_game_dir();
    let unpacked = base.join("Data_unpacked");
    let only = std::env::args().nth(1);

    let assets = Assets::new(base.clone());
    let people = PeopleTables::load(&assets).expect("people.txt + tech.txt");
    let ai = AiTable::parse(
        &std::fs::read(assets.asset("Scripts/Spawn/ai.txt")).expect("ai.txt readable"),
    )
    .expect("ai.txt");
    let skins = stems(&unpacked, "skin");
    let clips = stems(&unpacked, "skel");

    let mut levels: Vec<String> = Vec::new();
    for overlay in ["kdr_scripts", "datavz"] {
        let Ok(entries) = std::fs::read_dir(unpacked.join(overlay).join("Scripts/Spawn")) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if stem != "ai" && path.extension().is_some_and(|e| e == "txt") {
                levels.push(stem.to_owned());
            }
        }
    }
    levels.sort();
    levels.dedup();
    if let Some(one) = &only {
        levels.retain(|level| level == one);
    }

    let (mut records, mut heads) = (0usize, 0usize);
    let mut sections: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unresolved: Vec<String> = Vec::new();
    for level in &levels {
        let table = match load_spawn_table(&assets, level) {
            Ok(table) => table,
            Err(error) => {
                println!("{level}: cannot read spawn table: {error}");
                continue;
            }
        };
        let (mut here_records, mut here_heads) = (0usize, 0usize);
        for entry in &table.entries {
            records += 1;
            here_records += 1;
            heads += entry.quantity as usize;
            here_heads += entry.quantity as usize;
            let section = match entry.section {
                Section::People => "people",
                Section::Vehicles => "vehicles",
                Section::Traders => "traders",
            };
            *sections.entry(section).or_default() += 1;

            // Цепочка разрешается ровно так, как её проверяют гейты: имя, затем скин, затем таблица анимаций, затем клипы этой таблицы.
            let mut chain: Vec<String> = Vec::new();
            let person = people.people.get(&entry.people);
            match (entry.section, person, people.tech.get(&entry.people)) {
                (Section::People, Some(person), _) => {
                    chain.push(format!("skin {}", person.skin));
                    if !skins.contains(&person.skin.to_lowercase()) {
                        unresolved.push(format!("{level}: {} skin {}", entry.people, person.skin));
                    }
                    let species_path = unpacked
                        .join("kdr_scripts")
                        .join(person.animations.replace('\\', "/"));
                    match std::fs::read(&species_path) {
                        Ok(bytes) => {
                            let name = species_path
                                .file_stem()
                                .and_then(|stem| stem.to_str())
                                .unwrap_or_default();
                            match Species::parse(name, &bytes) {
                                Ok(species) => {
                                    let total = species.clip_references().count();
                                    let missing = species
                                        .clip_references()
                                        .filter(|clip| {
                                            let base = clip
                                                .rsplit('/')
                                                .next()
                                                .unwrap_or(clip)
                                                .to_lowercase();
                                            !clips.contains(&base)
                                        })
                                        .count();
                                    chain.push(format!("{name}: {total} clips, {missing} missing"));
                                }
                                Err(error) => chain.push(format!("{name}: unreadable ({error})")),
                            }
                        }
                        // Таблицы формы vehicle.txt и звуковая сетка живут здесь же; у них другая форма, и дамп не пытается читать их как матрицу.
                        Err(_) => chain.push(format!("{} (not read here)", person.animations)),
                    }
                }
                (Section::Vehicles, _, Some(tech)) => {
                    chain.push(format!("skin {}", tech.skin));
                    if !skins.contains(&tech.skin.to_lowercase()) {
                        chain.push("SKIN NOT SHIPPED".to_owned());
                        unresolved.push(format!("{level}: {} skin {}", entry.people, tech.skin));
                    }
                }
                (Section::Traders, _, _) => chain.push("trader".to_owned()),
                _ => unresolved.push(format!("{level}: {section} {} unknown", entry.people)),
            }
            if ai.get(&entry.label).is_none() {
                unresolved.push(format!("{level}: ai label {}", entry.label));
            }

            if only.is_some() {
                let items: Vec<String> = [
                    cell("hands", &entry.hands),
                    cell("body", &entry.body),
                    cell("head", &entry.head),
                    cell("backpack", &entry.backpack),
                    cell("implants", &entry.implants),
                    cell("knee_l", &entry.knee_left),
                    cell("knee_r", &entry.knee_right),
                ]
                .into_iter()
                .flatten()
                .collect();
                let phase = if entry.phase.is_empty() {
                    "any".to_owned()
                } else {
                    entry
                        .phase
                        .iter()
                        .map(u32::to_string)
                        .collect::<Vec<_>>()
                        .join(".")
                };
                println!(
                    "{section:8} x{:<2} {:22} zone {:20} phase {phase:6} ai {:14} team {}",
                    entry.quantity, entry.people, entry.zone, entry.label, entry.team
                );
                if !chain.is_empty() {
                    println!("         {}", chain.join(" | "));
                }
                if !items.is_empty() {
                    println!("         {}", items.join("  "));
                }
            }
        }
        if only.is_none() {
            println!("{level:24} {here_records:4} records {here_heads:4} bodies");
        }
    }

    println!(
        "== {} levels, {records} records, {heads} bodies ==",
        levels.len()
    );
    for (section, count) in &sections {
        println!("{count:6}  {section}");
    }
    if unresolved.is_empty() {
        println!("every name, skin and ai label resolves");
    } else {
        println!("{} unresolved references:", unresolved.len());
        for line in &unresolved {
            println!("   {line}");
        }
    }
}
