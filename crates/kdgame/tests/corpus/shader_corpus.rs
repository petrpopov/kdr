//! Runtime-only gate for the shipped shader corpus; no proprietary data is kept
//! in the source tree.

use crate::common::game_dir;
use crate::common::measured::{fingerprint, Measured};
use crate::common::shipped_corpus;
use kdgame::level::shader::{
    BlendMode, MaterialState, SecondUnitRules, ShaderFile, StageTexture, TcGen, TcModEntry,
};

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Каталоги шейдеров в логическом пространстве VFS (регистр не важен). `Assets::list_directory`
/// читает один уровень, поэтому подкаталоги `shaders.sys` названы явно.
const SHADER_DIRECTORIES: [&str; 4] = [
    "shaders",
    "shaders.sys",
    "shaders.sys/environment",
    "shaders.sys/environment_new",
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

/// Шейдеры так, как их разрешает игра: логическое имя -> ЭФФЕКТИВНЫЙ файл по приоритету VFS
/// (диск > мод > polmis > Data), а не обход каталогов. `Data_unpacked` и `.kdrport_cache` —
/// не источники (кэш лишь материализует записи паков), поэтому на диск тест смотрит только через
/// `Assets`. Логическое имя уникально, значит эффективных файлов столько же, сколько физических.
fn shipped_shader_files(base: &Path) -> ShaderCorpus {
    let assets = kdgame::data::Assets::with_mod(base.to_path_buf(), "");
    let mut corpus = ShaderCorpus {
        physical: BTreeMap::new(),
        effective: BTreeMap::new(),
    };
    for directory in SHADER_DIRECTORIES {
        for logical in assets.list_directory(directory) {
            // Шейдер уровня называется по уровню: `shaders/h_sandbox.shader` — файл ПЕСОЧНИЦЫ
            // (диск, не пак); числа файла (45 шейдеров, гистограммы на 3603 материала) меряют
            // ШИПНУТЫЙ корпус, её в него не включать.
            if !logical.ends_with(".shader")
                || !shipped_corpus::is_shipped_path(Path::new(&logical))
            {
                continue;
            }
            let path = assets.asset(&logical);
            assert!(path.is_file(), "{logical}: VFS did not resolve to a file");
            corpus.physical.insert(
                path.clone(),
                ShaderPath {
                    canonical_label: format!("vfs:{logical}"),
                    path: path.clone(),
                },
            );
            corpus.effective.insert(logical, path);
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

    // ShaderFile retains every duplicate and its public lookup chooses the first source-order
    // definition.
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

/// Extracts [`MaterialState`] for every definition in all 45 physically distinct shipped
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

    // Перепись — замер своей версии данных (`oracle/reference/shaders/<отпечаток>`), а не числа
    // одной поставки: 2.1 поменял `blendFunc` у первого слоя `redhot` (280 -> 279 смешиваемых).
    // Регресс, который схлопнет корзины (всё `Opaque`, потеря `nolightmap`), роняет сверку со
    // снимком. Отпечаток — имена и байты эффективных `.shader`.
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    for (logical, path) in &corpus.effective {
        chunks.push(logical.clone().into_bytes());
        chunks.push(fs::read(path).expect("shader bytes"));
    }
    let measured = Measured::new("shaders", &fingerprint(chunks.iter().map(Vec::as_slice)));
    measured.check("blend_histogram", &blend_histogram);
    measured.check("cull_histogram", &cull_histogram);
    measured.check("alpha_test_histogram", &alpha_test_histogram);
    measured.check(
        "material_state_summary",
        [
            definitions,
            depth_write_on,
            depth_write_off,
            depth_equal,
            nolightmap,
            trans,
            nonsolid,
            modulate_opaque_fallback,
        ],
    );
    assert!(
        blend_histogram.len() > 1 && nolightmap > 0,
        "corpus collapsed to one blend bucket or lost nolightmap"
    );
    // Немоделируемых `blendfunc`/`cull`/`alphaFunc` в поставке нет ни в одной версии; единственный
    // немоделируемый `depthfunc always` (`Shaders.sys/tip.shader`) — замер.
    assert_eq!(unmodeled_blend, 0);
    assert_eq!(unmodeled_cull, 0);
    assert_eq!(unmodeled_alpha_test, 0);
    measured.check("unmodeled_depth_compare", unmodeled_depth_compare);
}

// StageList: числа корпуса, закреплённые. Их когда-то снял одноразовый удалённый бинарник на
// приватных деталях `ShaderDef`; тест переснимает корпус через постоянный `ShaderDef::stage_list`,
// чтобы регресс ронял тест, а не менял документ, который никто не гоняет. Сигнатура группирует по
// [`BlendMode`] (классификация рендерера: регистронезависимо, сокращения раскрыты — `blendfunc
// blend` в одной корзине с `src_alpha inv_src_alpha`): грубее чужой сырой переписи, топ-N близки,
// но не равны; числа — прогон этого теста на корпусе.
const EXPECTED_STAGE_COUNT_HISTOGRAM: &[(usize, usize)] =
    &[(0, 118), (1, 548), (2, 2063), (3, 826), (4, 48)];
const EXPECTED_LIGHTMAP_STAGE_INDEX_HISTOGRAM: &[(usize, usize)] =
    &[(0, 2), (1, 1982), (2, 759), (3, 33)];
/// Top stage-sequence patterns by frequency, by [`BlendMode`]-level signature (see
/// `stage_pattern_signature`), measured directly against the real corpus through
/// `ShaderDef::stage_list`.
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
/// stage-sequence patterns"), built from the real [`kdgame::level::shader::StageList`] the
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

// Сколько определений идёт свёрнутым быстрым путём, сколько — общим N-проходным
// (`ShaderDef::stage_list().folds_to_lightmap_pair`). Раньше стадия `tcGen reflection`
// отбрасывалась до проверки (слой не рисовался), и 382 определения reflection-then-lightmap (и
// меньшие родственники) схлопывались в свёрнутую форму, молча пропуская отражение; теперь слой
// рисуется (`gpu.rs` `ShaderKind::Reflection`), `folds_to_lightmap_pair` смотрит сырой список —
// материал с отражением перестаёт быть двухстадийным и уходит в общий путь.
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
    // Снято на корпусе, не с ручного подсчёта плана: `folded` упал с 2353 до 1879 — почти ровно
    // паттерн №1 переписи (1878/1879 по классификации `BlendMode`, `EXPECTED_TOP_PATTERNS`): каждый
    // паттерн с отражением (№2/№5/№13/№14 и меньшие) теперь имеет 3+ стадий и выпал из свёртки.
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

// Перекрёстная проверка: `surfaceparam nolightmap` никогда не несёт стадию `$lightmap` — несущее
// допущение разделения рендера на «свёрнутый быстрый путь» и «`nolightmap` без `$lightmap`»; при
// нарушении слой лайтмапа молча пропал бы, тест обязан падать громко.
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

/// Цепочки `tcMod` и слои с картой на второй стадии устройства по всему эффективному корпусу —
/// замер своей версии данных (`oracle/reference/shaders_uv/<отпечаток>`). 2.1 переписал масштабы
/// грязи (`gryaza*`) примерно в 88 раз, так что числа у версий разные; инварианты общие.
#[test]
fn tcmod_chains_and_second_unit_map_layers_census() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!(
            "skip: canonical KDR shader corpus unavailable (game={})",
            base.display()
        );
        return;
    }
    let corpus = shipped_shader_files(&base);
    let rules = SecondUnitRules {
        lightmap_bound: true,
        skip_reflection: false,
        base_tcgen_blocks: false,
    };
    // [стадий с tcMod, со scale, scale не последним при rotate/scroll, двух и больше scale]
    let mut chain_census = [0usize; 4];
    // Слой с картой, сложенный на вторую стадию: по паре `blendFunc`, и сколько из них со `scale`.
    let mut second_unit_layers: BTreeMap<String, usize> = BTreeMap::new();
    let mut second_unit_scaled = 0usize;
    let mut chunks: Vec<Vec<u8>> = Vec::new();
    for (logical, path) in &corpus.effective {
        let bytes = fs::read(path).expect("shader bytes");
        chunks.push(logical.clone().into_bytes());
        chunks.push(bytes.clone());
        let Ok(shader) = ShaderFile::parse_bytes(&bytes) else {
            continue;
        };
        for definition in &shader.definitions {
            let list = definition.stage_list();
            for stage in &list.stages {
                if stage.tcmod.is_empty() {
                    continue;
                }
                chain_census[0] += 1;
                let scales = stage
                    .tcmod
                    .iter()
                    .filter(|entry| matches!(entry, TcModEntry::Scale { .. }))
                    .count();
                if scales > 0 {
                    chain_census[1] += 1;
                }
                if stage.tcmod.iter().any(TcModEntry::is_dynamic)
                    && !matches!(stage.tcmod.last(), Some(TcModEntry::Scale { .. }))
                    && scales > 0
                {
                    chain_census[2] += 1;
                }
                if scales > 1 {
                    chain_census[3] += 1;
                }
            }
            let folded = list.second_unit_stages(rules);
            assert_eq!(folded.len(), list.stages.len());
            for (index, (stage, on_second)) in list.stages.iter().zip(&folded).enumerate() {
                if !*on_second {
                    continue;
                }
                // Инвариант правил: на вторую стадию идёт только стадия 1..=4 без `tcGen`.
                assert!(
                    (1..=4).contains(&index),
                    "{}: index {index}",
                    definition.name
                );
                assert_eq!(stage.tcgen, TcGen::None, "{}", definition.name);
                assert!(!folded_after(&folded[..index]), "{}", definition.name);
                if matches!(stage.texture, StageTexture::Map(_)) {
                    let BlendMode::Blend {
                        source,
                        destination,
                    } = stage.blend
                    else {
                        panic!("{}: folded opaque stage", definition.name);
                    };
                    *second_unit_layers
                        .entry(format!("{source:?} {destination:?}"))
                        .or_default() += 1;
                    if stage
                        .tcmod
                        .iter()
                        .any(|entry| matches!(entry, TcModEntry::Scale { .. }))
                    {
                        second_unit_scaled += 1;
                    }
                }
            }
        }
    }
    println!("tcmod_chain_census {chain_census:?}");
    println!("second_unit_map_layers {second_unit_layers:?} scaled={second_unit_scaled}");
    // Слои с картой на второй стадии есть в каждой поставке (грязь, отсветы ламп).
    assert!(second_unit_layers.values().sum::<usize>() > 0);
    let measured = Measured::new("shaders_uv", &fingerprint(chunks.iter().map(Vec::as_slice)));
    measured.check("tcmod_chain_census", chain_census);
    measured.check("second_unit_map_layers", &second_unit_layers);
    measured.check("second_unit_map_layers_scaled", second_unit_scaled);
}

/// Проход сложен из двух стадий: сразу за сложенной стадией сложенной быть не может.
fn folded_after(previous: &[bool]) -> bool {
    previous.last().copied().unwrap_or(false)
}
