//! Runtime-only gate for the shipped shader corpus; no proprietary data is kept
//! in the source tree.

use kdgame::level::shader::{BlendMode, MaterialState, ShaderFile};

/// Pinned per-bucket expectations for
/// [`extracts_material_state_for_every_definition_in_all_45_shipped_shader_files`], re-measured
/// against the port's own parser (not a documented table copied on trust — see
/// `docs/superpowers/plans/2026-07-28-kdgame-m2.2-draw-state.md`'s "Measured keyword universe"
/// section for the crude-text-scan table this supersedes). A future change that collapses these
/// buckets (e.g. every blend becoming `Opaque`, or `nolightmap` losing its 421 materials) must fail
/// this test loudly instead of only changing printed output.
const EXPECTED_BLEND_HISTOGRAM: &[(&str, usize)] = &[
    ("blend(InvDstColor,One)", 3),
    ("blend(InvSrcAlpha,SrcAlpha)", 7),
    ("blend(One,One)", 180),
    ("blend(SrcAlpha,InvSrcAlpha)", 280),
    ("blend(SrcAlpha,One)", 20),
    ("modulate_opaque_fallback(DstColor,One)", 1),
    ("modulate_opaque_fallback(DstColor,SrcAlpha)", 1),
    ("opaque", 3111),
];
const EXPECTED_CULL_HISTOGRAM: &[(&str, usize)] = &[("Back", 1349), ("None", 2254)];
const EXPECTED_ALPHA_TEST_HISTOGRAM: &[(&str, usize)] =
    &[("ge128", 33), ("gt0", 114), ("none", 3456)];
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

/// M2.2 A3: extracts [`MaterialState`] for every definition in all 45 physically distinct shipped
/// `.shader` files (not the VFS-deduplicated "effective" set the base-texture gate above uses —
/// this is a census over the corpus itself, not over what one particular level actually loads),
/// asserts no parse failures, and prints a histogram of the resulting states.
#[test]
fn extracts_material_state_for_every_definition_in_all_45_shipped_shader_files() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!(
            "skip: canonical KDR shader corpus unavailable (game={})",
            base.display()
        );
        return;
    }
    let corpus = shipped_shader_files(&base);
    assert_eq!(
        corpus.physical.len(),
        45,
        "canonical KDR corpus must contain 45 physically distinct .shader files"
    );

    let mut blend_histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut cull_histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut alpha_test_histogram: BTreeMap<String, usize> = BTreeMap::new();
    let mut depth_write_on = 0usize;
    let mut depth_write_off = 0usize;
    let mut depth_equal = 0usize;
    let mut nolightmap = 0usize;
    let mut trans = 0usize;
    let mut nonsolid = 0usize;
    let mut modulate_opaque_fallback = 0usize;
    let mut unmodeled_blend = 0usize;
    let mut unmodeled_cull = 0usize;
    let mut unmodeled_alpha_test = 0usize;
    let mut unmodeled_depth_compare = 0usize;
    let mut definitions = 0usize;
    let mut fatal = BTreeSet::new();

    for source in corpus.physical.values() {
        let bytes = fs::read(&source.path)
            .unwrap_or_else(|error| panic!("{}: {error}", source.canonical_label));
        let shader = match ShaderFile::parse_bytes(&bytes) {
            Ok(shader) => shader,
            Err(error) => {
                fatal.insert(format!(
                    "{}:{}:{}:{}",
                    source.canonical_label, error.line, error.column, error.message
                ));
                continue;
            }
        };
        for definition in &shader.definitions {
            definitions += 1;
            let state: MaterialState = definition.material_state();
            *blend_histogram
                .entry(blend_bucket(&state.blend))
                .or_default() += 1;
            if matches!(state.blend, BlendMode::ModulateOpaqueFallback { .. }) {
                modulate_opaque_fallback += 1;
            }
            *cull_histogram
                .entry(format!("{:?}", state.cull))
                .or_default() += 1;
            *alpha_test_histogram
                .entry(alpha_test_bucket(state.alpha_test))
                .or_default() += 1;
            if state.depth_write {
                depth_write_on += 1;
            } else {
                depth_write_off += 1;
            }
            if state.depth_equal {
                depth_equal += 1;
            }
            if !state.lightmapped {
                nolightmap += 1;
            }
            if state.trans {
                trans += 1;
            }
            if state.nonsolid {
                nonsolid += 1;
            }
            // Fix (review, MEDIUM): a directive this milestone could not classify must be
            // distinguishable from a genuine default, both here and in `MaterialState` itself.
            if state.unmodeled.blend {
                unmodeled_blend += 1;
            }
            if state.unmodeled.cull {
                unmodeled_cull += 1;
            }
            if state.unmodeled.alpha_test {
                unmodeled_alpha_test += 1;
            }
            if state.unmodeled.depth_compare {
                unmodeled_depth_compare += 1;
            }
        }
    }

    assert!(
        fatal.is_empty(),
        "fatal shader structural parse errors:\n{}",
        fatal.iter().cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(definitions > 0, "no shader definitions found in the corpus");

    for (bucket, count) in &blend_histogram {
        println!("material_state_blend {bucket}={count}");
    }
    for (bucket, count) in &cull_histogram {
        println!("material_state_cull {bucket}={count}");
    }
    for (bucket, count) in &alpha_test_histogram {
        println!("material_state_alpha_test {bucket}={count}");
    }
    println!(
        "material_state_summary definitions={definitions} depth_write_on={depth_write_on} depth_write_off={depth_write_off} depth_equal={depth_equal} nolightmap={nolightmap} trans={trans} nonsolid={nonsolid} modulate_opaque_fallback={modulate_opaque_fallback}"
    );
    println!(
        "material_state_unmodeled blend={unmodeled_blend} cull={unmodeled_cull} alpha_test={unmodeled_alpha_test} depth_compare={unmodeled_depth_compare}"
    );

    // Pinned census (fix for review MEDIUM/LOW finding): a regression that collapses every blend
    // to `Opaque`, or silently loses the `nolightmap`/`trans`/`nonsolid` surfaceparam counts, must
    // fail this assertion, not just change what gets printed.
    let expected_blend: BTreeMap<String, usize> = EXPECTED_BLEND_HISTOGRAM
        .iter()
        .map(|(bucket, count)| ((*bucket).to_owned(), *count))
        .collect();
    assert_eq!(
        blend_histogram, expected_blend,
        "material_state blend histogram diverged from the pinned corpus measurement"
    );
    let expected_cull: BTreeMap<String, usize> = EXPECTED_CULL_HISTOGRAM
        .iter()
        .map(|(bucket, count)| ((*bucket).to_owned(), *count))
        .collect();
    assert_eq!(
        cull_histogram, expected_cull,
        "material_state cull histogram diverged from the pinned corpus measurement"
    );
    let expected_alpha_test: BTreeMap<String, usize> = EXPECTED_ALPHA_TEST_HISTOGRAM
        .iter()
        .map(|(bucket, count)| ((*bucket).to_owned(), *count))
        .collect();
    assert_eq!(
        alpha_test_histogram, expected_alpha_test,
        "material_state alpha_test histogram diverged from the pinned corpus measurement"
    );
    assert_eq!(definitions, 3603, "shipped corpus definition count changed");
    assert_eq!(depth_write_on, 3216);
    assert_eq!(depth_write_off, 387);
    assert_eq!(depth_equal, 0);
    assert_eq!(nolightmap, 421);
    assert_eq!(trans, 88);
    assert_eq!(nonsolid, 31);
    assert_eq!(modulate_opaque_fallback, 2);
    // Zero shipped occurrences of an unmodeled `blendfunc`/`cull`/`alphaFunc` argument today; only
    // the `TipLayer` selected stage's `depthfunc always` (`Shaders.sys/tip.shader`) is unmodeled.
    // If any of the first three go nonzero, a newly-added or newly-noticed shipped directive needs
    // a real decision, not a silent opaque/none/no-test fallback.
    assert_eq!(unmodeled_blend, 0);
    assert_eq!(unmodeled_cull, 0);
    assert_eq!(unmodeled_alpha_test, 0);
    assert_eq!(unmodeled_depth_compare, 1);
}

fn blend_bucket(blend: &BlendMode) -> String {
    match blend {
        BlendMode::Opaque => "opaque".to_owned(),
        BlendMode::ModulateOpaqueFallback {
            source,
            destination,
        } => format!("modulate_opaque_fallback({source:?},{destination:?})"),
        BlendMode::Blend {
            source,
            destination,
        } => format!("blend({source:?},{destination:?})"),
    }
}

fn alpha_test_bucket(alpha_test: Option<f32>) -> String {
    match alpha_test {
        None => "none".to_owned(),
        Some(0.0) => "gt0".to_owned(),
        Some(value) if (value - 127.5 / 255.0).abs() < 1e-6 => "ge128".to_owned(),
        Some(value) => format!("other({value})"),
    }
}
