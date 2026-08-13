//! Runtime-only gate for the shipped shader corpus; no proprietary data is kept
//! in the source tree.

mod shipped_corpus;

use kdgame::level::shader::{BlendMode, MaterialState, ShaderFile, StageTexture, TcGen};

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
            // Шейдер уровня называется по уровню: `Shaders/h_sandbox.shader` — файл ПЕСОЧНИЦЫ,
            // которую разработчик держит на диске для ручного теста, а `._*.shader` — метаданные
            // macOS. Числа этого файла (45 физических шейдеров, гистограммы на 3603 материала)
            // меряют ШИПНУТЫЙ корпус, поэтому в него ни то ни другое не входит.
            && shipped_corpus::is_shipped_path(&path)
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

// --- M2.5 Chunk 1 task 2: StageList extraction, corpus-pinned (design doc §1/§2) ---
//
// `SHADER-CORPUS-CENSUS.md` §1/§3 measured these numbers with a disposable, since-deleted
// example binary built directly on `ShaderDef`'s private stage-selection internals. This test
// re-measures the same corpus through the real, permanent `ShaderDef::stage_list` API the M2.5
// renderer actually calls, so a regression there fails a test instead of only changing a
// document nobody re-runs. The signature deliberately differs from the census's raw
// blendfunc-argument text: it groups by [`BlendMode`] (the same classification the M2.5 renderer
// itself sees -- case-insensitive, and shorthand-expanded, e.g. `blendfunc blend` joins the same
// bucket as a literal `src_alpha inv_src_alpha`). That is coarser than the census's case-sensitive
// raw text, so the two top-N tables are close but not identical -- see the numbers below, which
// were produced by actually running this test against the mounted corpus, not copied from the
// census document.
const EXPECTED_STAGE_COUNT_HISTOGRAM: &[(usize, usize)] =
    &[(0, 118), (1, 548), (2, 2063), (3, 826), (4, 48)];
const EXPECTED_LIGHTMAP_STAGE_INDEX_HISTOGRAM: &[(usize, usize)] =
    &[(0, 2), (1, 1982), (2, 759), (3, 33)];
/// Top stage-sequence patterns by frequency, by [`BlendMode`]-level signature (see
/// `stage_pattern_signature`), measured directly against the real corpus through
/// `ShaderDef::stage_list`. `blend(SrcAlpha,InvSrcAlpha)(map) -> ...(lightmap)` reads 79 here
/// against the census's raw-text "58": `blendfunc blend` shorthand stages (case-sensitive-distinct
/// in the census's raw text) classify to the same [`BlendMode`] as a literal `src_alpha
/// inv_src_alpha` and join this bucket.
const EXPECTED_TOP_PATTERNS: &[(&str, usize)] = &[
    ("opaque(map) -> blend(DstColor,SrcColor)(lightmap)", 1879),
    (
        "opaque(map) -> blend(SrcAlpha,InvSrcAlpha)(map,tcgen=reflection) -> blend(DstColor,SrcColor)(lightmap)",
        382,
    ),
    (
        "opaque(map) -> blend(DstColor,InvSrcColor)(map) -> blend(DstColor,SrcColor)(lightmap)",
        123,
    ),
    (
        "blend(SrcAlpha,InvSrcAlpha)(map) -> blend(DstColor,SrcColor)(lightmap)",
        79,
    ),
    (
        "opaque(map) -> blend(DstColor,One)(map,tcgen=reflection) -> blend(DstColor,SrcColor)(lightmap)",
        56,
    ),
    (
        "opaque(map) -> blend(DstColor,SrcColor)(map) -> blend(DstColor,SrcColor)(lightmap)",
        53,
    ),
];

/// One stage's signature: `<blend-bucket>(map|lightmap[,tcgen=reflection])`.
fn stage_signature(stage: &kdgame::level::shader::RenderStage) -> String {
    let has_map = matches!(stage.texture, StageTexture::Map(_));
    let kind = if has_map { "map" } else { "lightmap" };
    let tcgen = match stage.tcgen {
        TcGen::None => String::new(),
        TcGen::Reflection => ",tcgen=reflection".to_owned(),
    };
    format!("{}({kind}{tcgen})", blend_bucket(&stage.blend))
}

/// The ordered stage-sequence pattern for one multi-stage definition (design doc §1's "Distinct
/// stage-sequence patterns"), built from the real [`kdgame::level::shader::StageList`] the M2.5
/// renderer executes.
fn stage_pattern_signature(stages: &[kdgame::level::shader::RenderStage]) -> String {
    stages
        .iter()
        .map(stage_signature)
        .collect::<Vec<_>>()
        .join(" -> ")
}

#[test]
fn stage_list_extraction_matches_the_pinned_corpus_stage_sequence_histogram() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!(
            "skip: canonical KDR shader corpus unavailable (game={})",
            base.display()
        );
        return;
    }
    let corpus = shipped_shader_files(&base);
    assert_eq!(corpus.physical.len(), 45);

    let mut stage_count_histogram: BTreeMap<usize, usize> = BTreeMap::new();
    let mut lightmap_stage_index_histogram: BTreeMap<usize, usize> = BTreeMap::new();
    let mut lightmap_stage_occurrences = 0usize;
    let mut lightmap_bearing_definitions = 0usize;
    let mut multi_stage_definitions = 0usize;
    let mut pattern_histogram: BTreeMap<String, usize> = BTreeMap::new();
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
            let stages = definition.stage_list().stages;
            *stage_count_histogram.entry(stages.len()).or_default() += 1;
            let mut has_lightmap_stage = false;
            for (index, stage) in stages.iter().enumerate() {
                if matches!(stage.texture, StageTexture::Lightmap) {
                    has_lightmap_stage = true;
                    lightmap_stage_occurrences += 1;
                    *lightmap_stage_index_histogram.entry(index).or_default() += 1;
                }
            }
            if has_lightmap_stage {
                lightmap_bearing_definitions += 1;
            }
            if stages.len() >= 2 {
                multi_stage_definitions += 1;
                *pattern_histogram
                    .entry(stage_pattern_signature(&stages))
                    .or_default() += 1;
            }
        }
    }
    assert!(
        fatal.is_empty(),
        "fatal shader structural parse errors:\n{}",
        fatal.iter().cloned().collect::<Vec<_>>().join("\n")
    );

    println!(
        "stage_list_summary definitions={definitions} multi_stage={multi_stage_definitions} \
         lightmap_bearing_definitions={lightmap_bearing_definitions} \
         lightmap_stage_occurrences={lightmap_stage_occurrences} distinct_patterns={}",
        pattern_histogram.len()
    );
    for (count, definitions) in &stage_count_histogram {
        println!("stage_count_histogram stages={count} definitions={definitions}");
    }
    for (index, occurrences) in &lightmap_stage_index_histogram {
        println!("lightmap_stage_index index={index} occurrences={occurrences}");
    }
    let mut ranked: Vec<(&String, &usize)> = pattern_histogram.iter().collect();
    ranked.sort_by(|left, right| right.1.cmp(left.1).then(left.0.cmp(right.0)));
    for (pattern, count) in ranked.iter().take(20) {
        println!("stage_pattern freq={count} {pattern}");
    }

    let expected_stage_counts: BTreeMap<usize, usize> =
        EXPECTED_STAGE_COUNT_HISTOGRAM.iter().copied().collect();
    assert_eq!(
        stage_count_histogram, expected_stage_counts,
        "stage-count-per-definition histogram diverged from the pinned corpus measurement"
    );
    let expected_lightmap_index: BTreeMap<usize, usize> = EXPECTED_LIGHTMAP_STAGE_INDEX_HISTOGRAM
        .iter()
        .copied()
        .collect();
    assert_eq!(
        lightmap_stage_index_histogram, expected_lightmap_index,
        "lightmap-stage-index histogram diverged from the pinned corpus measurement"
    );
    assert_eq!(definitions, 3603);
    assert_eq!(lightmap_bearing_definitions, 2769);
    assert_eq!(lightmap_stage_occurrences, 2776);
    assert_eq!(multi_stage_definitions, 2937);
    for (pattern, expected_count) in EXPECTED_TOP_PATTERNS {
        assert_eq!(
            pattern_histogram.get(*pattern).copied().unwrap_or(0),
            *expected_count,
            "stage pattern {pattern:?} diverged from the pinned corpus measurement"
        );
    }
}

// --- M2.5: how many definitions take the folded fast path vs. the general N-pass path
// (`ShaderDef::stage_list().folds_to_lightmap_pair`, design doc §3) ---
//
// Chunk 1 measured this after dropping any `tcGen reflection` stage first, since it did not draw
// that layer -- which let the 382-definition reflection-then-lightmap pattern (and its smaller
// siblings) collapse to the folded shape and silently skip the reflection draw. Chunk 2 renders
// that layer for real (`gpu.rs`'s `ShaderKind::Reflection`), so `folds_to_lightmap_pair` now
// operates on the raw, unfiltered stage list -- a material carrying a reflection stage anywhere no
// longer has exactly two stages, so it falls out of the fold and into the general path below.
#[test]
fn folded_fast_path_covers_the_dominant_pattern_and_excludes_reflection_bearing_materials() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!(
            "skip: canonical KDR shader corpus unavailable (game={})",
            base.display()
        );
        return;
    }
    let corpus = shipped_shader_files(&base);
    assert_eq!(corpus.physical.len(), 45);

    let mut definitions = 0usize;
    let mut folded = 0usize;
    let mut general_multipass = 0usize; // stage_list().stages.len() >= 2 and unfolded
    let mut single_or_none = 0usize; // stage_list().stages.len() <= 1: the untouched M2/M2.2 legacy path

    for source in corpus.physical.values() {
        let bytes = fs::read(&source.path)
            .unwrap_or_else(|error| panic!("{}: {error}", source.canonical_label));
        let shader = ShaderFile::parse_bytes(&bytes)
            .unwrap_or_else(|error| panic!("{}: {error}", source.canonical_label));
        for definition in &shader.definitions {
            definitions += 1;
            let stage_list = definition.stage_list();
            if stage_list.folds_to_lightmap_pair() {
                folded += 1;
            } else if stage_list.stages.len() >= 2 {
                general_multipass += 1;
            } else {
                single_or_none += 1;
            }
        }
    }
    println!(
        "folded_vs_general definitions={definitions} folded={folded} \
         general_multipass={general_multipass} single_or_none={single_or_none}"
    );
    assert_eq!(definitions, 3603);
    // Measured directly against the mounted corpus (not derived from the plan's hand count):
    // `folded` drops from Chunk 1's 2353 to 1879 -- almost exactly census pattern #1 alone
    // (1878/1879 by this test's `BlendMode`-level classification, see `EXPECTED_TOP_PATTERNS`
    // above) -- because every reflection-bearing pattern that used to collapse into the fold
    // (patterns #2/#5/#13/#14 and their smaller siblings) now has 3+ real stages and falls out of
    // it. `general_multipass` grows by the same 474 definitions (558 -> 1058, including the
    // 382-definition base+reflection+lightmap pattern, which now draws its reflection layer for
    // real) plus pattern #17's 10 base+reflection-with-no-lightmap materials, which used to
    // degenerate to a single remaining stage (`single_or_none`) once their reflection stage was
    // dropped and now keep both of their real stages. `single_or_none` shrinks correspondingly
    // (692 -> 666, losing exactly those materials whose ONLY non-reflection stage previously made
    // them look single-stage).
    //
    // M2.6 extends `folds_to_lightmap_pair` to also exclude a pair where either stage carries
    // dynamic state (`rgbGen`/`alphaGen` wave/vertex, dynamic `tcMod`, `zbias`) -- the folded
    // fast path has nowhere to put a per-frame evaluation. Measured: 11 definitions that used to
    // fold now have dynamic state on one of their two stages (e.g. a `rgbGen wave`/`tcMod
    // rotate`-carrying base or lightmap stage), so `folded` drops again, 1879 -> 1868, and
    // `general_multipass` grows by the same 11, 1058 -> 1069; `single_or_none` is unaffected (a
    // single-stage animated material is a SEPARATE `scene.rs` routing decision, not something this
    // corpus-wide `stage_list().stages.len()` classification observes).
    assert_eq!(folded, 1868);
    assert_eq!(general_multipass, 1069);
    assert_eq!(single_or_none, 666);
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

// --- M2.5 Chunk 1 design doc §3 cross-check: `surfaceparam nolightmap` must never carry a
// `$lightmap` stage. This is the load-bearing assumption behind splitting the renderer into "the
// folded fast path (M2.1) draws every lightmapped material" and "a `nolightmap` material never
// needs a lightmap stage at all" -- if the corpus ever contradicted it, the split in `gpu.rs`/
// `scene.rs` would silently drop a real lightmap layer for a `nolightmap`-tagged material. Per the
// task instructions: if this ever finds a violation, it must fail loudly, not proceed quietly.
#[test]
fn no_nolightmap_material_carries_a_lightmap_stage() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!(
            "skip: canonical KDR shader corpus unavailable (game={})",
            base.display()
        );
        return;
    }
    let corpus = shipped_shader_files(&base);
    assert_eq!(corpus.physical.len(), 45);

    let mut checked = 0usize;
    let mut nolightmap_definitions = 0usize;
    let mut violations = Vec::new();
    for source in corpus.physical.values() {
        let bytes = fs::read(&source.path)
            .unwrap_or_else(|error| panic!("{}: {error}", source.canonical_label));
        let shader = ShaderFile::parse_bytes(&bytes)
            .unwrap_or_else(|error| panic!("{}: {error}", source.canonical_label));
        for definition in &shader.definitions {
            checked += 1;
            if definition.material_state().lightmapped {
                continue;
            }
            nolightmap_definitions += 1;
            let carries_lightmap = definition
                .stage_list()
                .stages
                .iter()
                .any(|stage| matches!(stage.texture, StageTexture::Lightmap));
            if carries_lightmap {
                violations.push(format!("{}::{}", source.canonical_label, definition.name));
            }
        }
    }
    println!(
        "nolightmap_cross_check checked={checked} nolightmap_definitions={nolightmap_definitions} \
         violations={}",
        violations.len()
    );
    assert!(
        violations.is_empty(),
        "STOP: {} `surfaceparam nolightmap` definition(s) also carry a `$lightmap` stage -- the \
         folded/general split's load-bearing assumption is false for this corpus: {:?}",
        violations.len(),
        violations
    );
}
