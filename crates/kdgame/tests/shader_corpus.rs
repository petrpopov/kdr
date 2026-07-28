//! Runtime-only gate for the shipped shader corpus; no proprietary data is kept
//! in the source tree.

use kdgame::level::shader::ShaderFile;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_GAME_DIR: &str = "/Volumes/T7/Games/ParadiseCrackedRemaster";
const OVERLAY_ROOTS: [&str; 8] = [
    "Data_unpacked/kdr_scripts",
    "Data_unpacked/kdr_maps",
    "Data_unpacked/kdr_textures",
    "Data_unpacked/kdr_pictures",
    "Data_unpacked/kdr_sounds_new",
    "Data_unpacked/kdr_sounds",
    "Data_unpacked/datavz",
    "",
];

#[derive(Debug)]
struct ShaderPath {
    canonical_label: String,
    path: PathBuf,
}

struct ShaderCorpus {
    physical: BTreeMap<PathBuf, ShaderPath>,
    effective: BTreeMap<String, PathBuf>,
}

fn game_dir() -> PathBuf {
    std::env::var_os("KDR_GAME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR))
}

fn normalize_logical(path: &Path) -> Option<String> {
    path.to_str().map(|path| {
        path.replace('\\', "/")
            .trim_start_matches('/')
            .trim_start_matches("./")
            .split('/')
            .filter(|part| !part.is_empty() && *part != ".")
            .collect::<Vec<_>>()
            .join("/")
            .to_ascii_lowercase()
    })
}

fn collect_shader_files(
    root: &Path,
    directory: &Path,
    root_rank: usize,
    corpus: &mut ShaderCorpus,
) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut entries = entries.filter_map(Result::ok).collect::<Vec<_>>();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            collect_shader_files(root, &path, root_rank, corpus);
        } else if file_type.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("shader"))
        {
            let relative = path.strip_prefix(root).expect("descendant of overlay root");
            let logical = normalize_logical(relative).expect("UTF-8 logical shader path");
            let physical = fs::canonicalize(&path)
                .unwrap_or_else(|error| panic!("cannot canonicalize {}: {error}", path.display()));
            // The final game-root overlay contains the unpacked roots beneath it.
            // Canonical-path indexing records every physical source only once while
            // retaining the higher-priority logical mapping below.
            corpus
                .physical
                .entry(physical.clone())
                .or_insert(ShaderPath {
                    canonical_label: format!("overlay-{root_rank}:{logical}"),
                    path: physical.clone(),
                });
            // The documented VFS rule is first overlay root wins.  `entry` is
            // deliberately not replaced, so a lower root cannot silently win.
            corpus.effective.entry(logical).or_insert(physical);
        }
    }
}

fn shipped_shader_files(base: &Path) -> ShaderCorpus {
    let mut corpus = ShaderCorpus {
        physical: BTreeMap::new(),
        effective: BTreeMap::new(),
    };
    for (root_rank, root) in OVERLAY_ROOTS.into_iter().enumerate() {
        let root = base.join(root);
        if root.is_dir() {
            collect_shader_files(&root, &root, root_rank, &mut corpus);
        }
    }
    corpus
}

#[test]
fn every_effective_shipped_shader_parses_with_explicit_first_definition_policy() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!(
            "skip: canonical KDR shader corpus unavailable (game={})",
            base.display()
        );
        return;
    }
    let corpus = shipped_shader_files(&base);
    assert!(
        !corpus.physical.is_empty(),
        "canonical KDR shader corpus has no effective .shader files"
    );
    assert_eq!(
        corpus.physical.len(),
        45,
        "canonical KDR corpus must contain 45 physically distinct .shader files"
    );

    let mut fatal = BTreeSet::new();
    let mut diagnostics = BTreeSet::new();
    let mut parsed = BTreeMap::new();
    for source in corpus.physical.values() {
        let bytes = fs::read(&source.path)
            .unwrap_or_else(|error| panic!("{}: {error}", source.canonical_label));
        match ShaderFile::parse_bytes(&bytes) {
            Err(error) => {
                let origin = format!(
                    "{}:{}:{}:{}",
                    source.canonical_label, error.line, error.column, error.message
                );
                assert!(
                    fatal.insert(origin.clone()),
                    "duplicate fatal shader diagnostic: {origin}"
                );
            }
            Ok(shader) => {
                for diagnostic in &shader.diagnostics {
                    let origin = format!(
                        "{}:{}:{}:{}",
                        source.canonical_label,
                        diagnostic.line,
                        diagnostic.column,
                        diagnostic.message
                    );
                    assert!(
                        diagnostics.insert(origin.clone()),
                        "duplicate shader recovery diagnostic: {origin}"
                    );
                }
                println!(
                    "shader_source={} bytes={} definitions={} diagnostics={}",
                    source.canonical_label,
                    bytes.len(),
                    shader.definitions.len(),
                    shader.diagnostics.len()
                );
                parsed.insert(source.path.clone(), shader);
            }
        }
    }

    let mut definitions = 0usize;
    let mut base_stages = 0usize;
    let mut unsupported = 0usize;
    let mut selected: BTreeMap<String, String> = BTreeMap::new();
    let mut collisions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut effective_physical = BTreeSet::new();
    for (logical, path) in &corpus.effective {
        if !effective_physical.insert(path.clone()) {
            continue;
        }
        let Some(shader) = parsed.get(path) else {
            continue;
        };
        for (definition_index, definition) in shader.definitions.iter().enumerate() {
            definitions += 1;
            let normalized = definition.name.to_ascii_lowercase();
            match definition.base_material() {
                Some(material) => {
                    assert!(
                        material.uv_scale.iter().all(|value| value.is_finite()),
                        "{} definition {:?}: non-finite selected UV scale",
                        logical,
                        definition.name
                    );
                    base_stages += 1;
                }
                None => unsupported += 1,
            }
            let origin = format!("{logical}#{definition_index}:{}", definition.name);
            if let Some(first_origin) = selected.get(&normalized) {
                collisions
                    .entry(normalized.clone())
                    .or_insert_with(|| vec![first_origin.clone()])
                    .push(origin);
            } else {
                selected.insert(normalized, origin);
            }
        }
    }

    // ShaderFile retains every duplicate and its public lookup chooses the first
    // source-order definition.  Collisions are therefore a reported corpus fact,
    // not a HashMap overwrite hidden by the gate.
    for (normalized, origins) in &collisions {
        println!(
            "shader_collision name={normalized:?} origins={origins:?} policy=first-source-wins"
        );
    }
    for origin in &diagnostics {
        println!("shader_diagnostic {origin}");
    }
    for origin in &fatal {
        println!("shader_fatal {origin}");
    }
    println!(
        "shader_corpus physical_files={} effective_logical_files={} effective_physical_files={} definitions={definitions} base_stages={base_stages} lightmap_only_or_unsupported={unsupported} diagnostics={} fatal={}",
        corpus.physical.len(),
        corpus.effective.len(),
        effective_physical.len(),
        diagnostics.len(),
        fatal.len(),
    );
    assert!(
        fatal.is_empty(),
        "fatal shader structural parse errors:\n{}",
        fatal.iter().cloned().collect::<Vec<_>>().join("\n")
    );
}
