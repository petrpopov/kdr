use kdgame::level::shader::{
    AlphaGen, BaseMaterial, BlendFactor, BlendMode, CullMode, MaterialState, RenderStage, RgbGen,
    SecondUnitOp, SecondUnitRules, ShaderFile, StageTexture, TcGen, TcModEntry,
    UnmodeledDirectives, WaveSpec,
};
use kdgame::level::wave::{WaveFunc, WaveParams};

fn parse(source: &str) -> ShaderFile {
    ShaderFile::parse(source).expect("shader fixture must parse")
}

/// Builds a one-stage material with the given stage body, for `MaterialState` extraction tests
/// that only care about a single `blendfunc`/`alphaFunc`/`depthFunc`/`depthWrite` spelling.
fn material_state_for_stage(stage_body: &str) -> MaterialState {
    let source = format!("mat\n{{\n {{\n  map textures/a.tga\n{stage_body}\n }}\n}}\n");
    parse(&source)
        .definition("mat")
        .expect("definition")
        .material_state()
}

#[test]
fn tokenizes_comments_crlf_quoted_values_and_mixed_case_keywords() {
    let file = parse(
        "// top-level comment\r\nMiXeD/Material\r\n{\r\n  SuRfAcEpArMs \"metal with spaces\" // ignored\r\n  {\r\n    ClAmPmAp \"textures/a b.tga\"\r\n    BlEnDfUnC ONE ZERO\r\n  }\r\n}\r\n",
    );

    let def = file
        .definition("mixed/material")
        .expect("case-insensitive name");
    assert_eq!(def.name, "MiXeD/Material");
    assert_eq!(def.directives[0].name, "SuRfAcEpArMs");
    assert_eq!(def.directives[0].arguments, ["metal with spaces"]);
    assert_eq!(
        def.base_material(),
        Some(BaseMaterial {
            texture: "textures/a b.tga".into(),
            uv_scale: [1.0, 1.0],
            no_mipmap: false,
            no_picmip: false,
        })
    );
}

#[test]
fn ignores_multiline_block_comments_containing_braces() {
    let file = parse(
        "material {\n  /* disabled { map textures/old.tga }\n     still disabled */\n  {\n    map textures/live.tga\n  }\n}\n",
    );
    assert_eq!(
        file.definition("material")
            .unwrap()
            .base_material()
            .unwrap()
            .texture,
        "textures/live.tga"
    );
}

#[test]
fn lets_an_inline_stage_brace_terminate_a_definition_directive() {
    let file = parse(
        "inline {\n cull back {\n  clampmap textures/inline.tga\n  blendFunc ONE ZERO\n }\n}\n",
    );
    let definition = file.definition("inline").unwrap();
    assert_eq!(definition.directives[0].name, "cull");
    assert_eq!(definition.directives[0].arguments, ["back"]);
    assert_eq!(
        definition.base_material().unwrap().texture,
        "textures/inline.tga"
    );
}

#[test]
fn recovers_a_missing_definition_close_before_the_next_material_header() {
    let file = parse(
        "q1\n{\n {\n  map textures/q1.tga\n }\n\n q3\n {\n  {\n   map textures/q3.tga\n  }\n }\n",
    );
    assert_eq!(
        file.definition("q1")
            .unwrap()
            .base_material()
            .unwrap()
            .texture,
        "textures/q1.tga"
    );
    assert_eq!(
        file.definition("q3")
            .unwrap()
            .base_material()
            .unwrap()
            .texture,
        "textures/q3.tga"
    );
    assert_eq!(file.diagnostics.len(), 1);
    assert_eq!(
        (file.diagnostics[0].line, file.diagnostics[0].column),
        (7, 2)
    );
    assert!(file.diagnostics[0].message.contains("implicit close"));
}

#[test]
fn skips_cp1251_bytes_inside_comments_before_decoding_tokens() {
    let source = b"// \xcf\xf0\xe8\xe2\xe5\xf2 { }\r\n/* \xec\xe8\xf0 */\r\nvalid {\r\n {\r\n  map textures/live.tga\r\n }\r\n}\r\n";
    let file = ShaderFile::parse_bytes(source).expect("comments must not require UTF-8");
    assert_eq!(
        file.definition("VALID")
            .unwrap()
            .base_material()
            .unwrap()
            .texture,
        "textures/live.tga"
    );
}

#[test]
fn parses_nested_material_and_stage_braces_with_unknown_directives() {
    let file = parse(
        "textures/example\n{\n  q3map_surfacelight 400\n  customDef \"def argument\"\n  {\n    map textures/example.tga\n    customStage first second\n  }\n}\n",
    );
    let def = file.definition("TEXTURES/EXAMPLE").expect("definition");
    assert_eq!(def.directives.len(), 2);
    assert_eq!(def.directives[1].name, "customDef");
    assert_eq!(def.directives[1].arguments, ["def argument"]);
    assert_eq!(def.stages.len(), 1);
    assert_eq!(def.stages[0].directives[1].name, "customStage");
    assert_eq!(def.stages[0].directives[1].arguments, ["first", "second"]);
}

#[test]
fn chooses_real_shaped_base_stages_and_rejects_reflection_first_stage() {
    let file = parse(
        "msbeton_3shad\n{\n  {\n    map $lightmap\n  }\n  {\n    map textures/surface/betonc.tga\n    blendFunc ONE ZERO\n    tcMod scale 0.5 2\n    tcMod scale 2 0.5\n  }\n}\n\nhhb1window_1shad\n{\n  {\n    map textures/windows/reflection.tga\n    tcGen reflection\n    blendFunc ONE ZERO\n  }\n  {\n    clampmap textures/windows/glassbp.tga\n    blendFunc SRC_ALPHA INV_SRC_ALPHA\n  }\n}\n",
    );
    let defs = file.first_definitions_by_normalized_name();
    assert_eq!(
        defs["msbeton_3shad"].base_material(),
        Some(BaseMaterial {
            texture: "textures/surface/betonc.tga".into(),
            uv_scale: [1.0, 1.0],
            no_mipmap: false,
            no_picmip: false,
        })
    );
    assert_eq!(
        defs["hhb1window_1shad"].base_material().unwrap().texture,
        "textures/windows/glassbp.tga"
    );
}

#[test]
fn ranks_blend_modes_and_preserves_first_stage_for_ties() {
    let file = parse(
        "ranked {\n  {\n    map textures/first.tga\n  }\n  {\n    map textures/alpha.tga\n    blendFunc SRC_ALPHA INV_SRC_ALPHA\n  }\n  {\n    map textures/opaque-first.tga\n    blendFunc ONE ZERO\n  }\n  {\n    map textures/opaque-later.tga\n    blendFunc ONE ZERO\n  }\n}\n",
    );
    assert_eq!(
        file.definition("ranked")
            .unwrap()
            .base_material()
            .unwrap()
            .texture,
        "textures/opaque-first.tga"
    );
}

#[test]
fn multiplies_all_static_tcmod_scale_directives_in_the_chosen_stage() {
    let file = parse(
        "scaled {\n {\n  map textures/scaled.tga\n  tcMod scale 0.5 2\n  tcMod scale 3 0.25\n }\n}\n",
    );
    assert_eq!(
        file.definition("scaled")
            .unwrap()
            .base_material()
            .unwrap()
            .uv_scale,
        [1.5, 0.5]
    );
}

#[test]
fn skips_lightmaps_and_returns_none_without_an_ordinary_stage() {
    let file = parse(
        "only_light {\n {\n  clampMap $lightmap\n }\n {\n  map textures/refl.tga\n  tcGen reflection\n }\n}\n",
    );
    assert_eq!(file.definition("only_light").unwrap().base_material(), None);
}

#[test]
fn retains_duplicate_normalized_definitions_without_overwriting_them() {
    let file =
        parse("Same {\n {\n  map textures/a.tga\n }\n}\nsame {\n {\n  map textures/b.tga\n }\n}\n");
    let defs: Vec<_> = file.definitions_named("SAME").collect();
    assert_eq!(defs.len(), 2);
    assert_eq!(defs[0].name, "Same");
    assert_eq!(defs[1].name, "same");
}

#[test]
fn reports_precise_locations_for_bad_braces_quotes_and_static_scale() {
    for (source, line, column, needle) in [
        ("broken { { map textures/a.tga }", 1, 32, "unclosed"),
        ("broken }", 1, 8, "unexpected"),
        ("broken { map \"unterminated", 1, 14, "unterminated quote"),
        (
            "broken {\n{\nmap textures/a.tga\ntcMod scale 1 nope\n}\n}",
            4,
            15,
            "finite",
        ),
    ] {
        let error = ShaderFile::parse(source).expect_err("must reject malformed shader");
        assert_eq!((error.line, error.column), (line, column), "{source}");
        assert!(error.message.contains(needle), "{}", error.message);
    }
}

#[test]
fn reports_actual_eof_after_raw_comments_and_trailing_whitespace() {
    for (source, line, column) in [
        (b"broken { // comment".as_slice(), 1, 20),
        (b"broken {\r\n// x".as_slice(), 2, 5),
        (b"broken {   \t".as_slice(), 1, 13),
        (b"broken { /* ok */".as_slice(), 1, 18),
    ] {
        let error = ShaderFile::parse_bytes(source).expect_err("missing close must fail");
        assert_eq!((error.line, error.column), (line, column));
        assert!(error.message.contains("unclosed"));
    }

    let error = ShaderFile::parse_bytes(b"broken { /* nope")
        .expect_err("unterminated block comment must fail at its opening delimiter");
    assert_eq!((error.line, error.column), (1, 10));
    assert!(error.message.contains("unterminated block comment"));
}

#[test]
fn reports_repeated_scale_overflow_at_the_later_scale_number() {
    let error = ShaderFile::parse(
        "scaled {\n{\nmap textures/scaled.tga\ntcMod scale 1e38 1\ntcMod scale 10 1\n}\n}",
    )
    .expect_err("scale product overflow must fail");
    assert_eq!((error.line, error.column), (5, 13));
    assert!(error.message.contains("scale product"));
}

#[test]
fn reports_y_axis_scale_overflow_at_the_later_y_number() {
    let error = ShaderFile::parse(
        "scaled {\n{\nmap textures/scaled.tga\ntcMod scale 1 1e38\ntcMod scale 1 10\n}\n}",
    )
    .expect_err("Y scale product overflow must fail");
    assert_eq!((error.line, error.column), (5, 15));
    assert!(error.message.contains("scale product"));
}

// --- MaterialState: every observed keyword/argument spelling from the census table ---

#[test]
fn absent_directives_produce_the_conservative_default_state() {
    let state = parse("mat {\n {\n  map textures/a.tga\n }\n}\n")
        .definition("mat")
        .unwrap()
        .material_state();
    assert_eq!(
        state,
        MaterialState {
            blend: BlendMode::Opaque,
            cull: CullMode::None,
            alpha_test: None,
            depth_write: true,
            depth_equal: false,
            lightmapped: true,
            trans: false,
            nonsolid: false,
            no_mipmap: false,
            no_picmip: false,
            clamp: false,
            unmodeled: UnmodeledDirectives::default(),
        }
    );
}

#[test]
fn a_definition_with_no_usable_base_stage_still_gets_a_well_defined_state() {
    // Lightmap-only: no stage `base_material`/`material_state` can select a blend/alpha/depth
    // state from, but material-level directives must still apply.
    let state = parse("mat {\n cull back\n surfaceParam trans\n {\n  map $lightmap\n }\n}\n")
        .definition("mat")
        .unwrap()
        .material_state();
    assert_eq!(
        state,
        MaterialState {
            blend: BlendMode::Opaque,
            cull: CullMode::Back,
            alpha_test: None,
            depth_write: true,
            depth_equal: false,
            lightmapped: true,
            trans: true,
            nonsolid: false,
            no_mipmap: false,
            no_picmip: false,
            clamp: false,
            unmodeled: UnmodeledDirectives::default(),
        }
    );
}

#[test]
fn material_state_marks_clamp_true_for_a_single_stage_clampmap_material() {
    // `MaterialState` не имел поля `clamp`, поэтому одностадийный `clampmap`-материал (все грани
    // скайбокса, `level/skybox.rs`) не доходил до исключения `clampmap` у
    // `StageList::folds_to_lightmap_pair` (только двухстадийное), шёл старым путём, а
    // `prepare_draw` в `gpu.rs` зашивал `clamp: false` — молча repeat-адресация; теперь обязано
    // прийти `true`.
    let state = material_state_for_stage("");
    // `material_state_for_stage` itself uses a plain `map`, so assert the baseline is `false`
    // before checking the `clampmap` case below -- otherwise a helper bug could hide a regression.
    assert!(!state.clamp);

    let clamped = parse("clamped {\n {\n  clampmap textures/a.tga\n }\n}\n")
        .definition("clamped")
        .unwrap()
        .material_state();
    assert!(clamped.clamp);
}

#[test]
fn blendfunc_argument_spellings_classify_as_the_census_documents() {
    // (stage body, expected blend). Every two-token spelling in the plan's `blendfunc` argument
    // frequency table, plus the two shorthands, in mixed case to also cover case-insensitivity.
    let cases = [
        ("blendFunc ONE ZERO", BlendMode::Opaque),
        (
            "blendFunc DST_COLOR SRC_COLOR",
            BlendMode::ModulateOpaqueFallback {
                source: BlendFactor::DstColor,
                destination: BlendFactor::SrcColor,
            },
        ),
        (
            "blendFunc SRC_ALPHA INV_SRC_ALPHA",
            BlendMode::Blend {
                source: BlendFactor::SrcAlpha,
                destination: BlendFactor::InvSrcAlpha,
            },
        ),
        (
            "blendFunc ONE ONE",
            BlendMode::Blend {
                source: BlendFactor::One,
                destination: BlendFactor::One,
            },
        ),
        (
            "blendFunc DST_COLOR INV_SRC_COLOR",
            BlendMode::ModulateOpaqueFallback {
                source: BlendFactor::DstColor,
                // {ДИЗ} движок путает имена: `INV_SRC_COLOR` = `D3DBLEND_INVDESTCOLOR`.
                destination: BlendFactor::InvDstColor,
            },
        ),
        (
            "blendFunc DST_COLOR ONE",
            BlendMode::ModulateOpaqueFallback {
                source: BlendFactor::DstColor,
                destination: BlendFactor::One,
            },
        ),
        (
            "blendFunc DST_COLOR ZERO",
            BlendMode::ModulateOpaqueFallback {
                source: BlendFactor::DstColor,
                destination: BlendFactor::Zero,
            },
        ),
        (
            "blendFunc INV_SRC_ALPHA SRC_ALPHA",
            BlendMode::Blend {
                source: BlendFactor::InvSrcAlpha,
                destination: BlendFactor::SrcAlpha,
            },
        ),
        (
            "blendFunc SRC_ALPHA ONE",
            BlendMode::Blend {
                source: BlendFactor::SrcAlpha,
                destination: BlendFactor::One,
            },
        ),
        (
            "blendFunc DST_COLOR SRC_ALPHA",
            BlendMode::ModulateOpaqueFallback {
                source: BlendFactor::DstColor,
                destination: BlendFactor::SrcAlpha,
            },
        ),
        (
            "blendFunc blend",
            BlendMode::Blend {
                source: BlendFactor::SrcAlpha,
                destination: BlendFactor::InvSrcAlpha,
            },
        ),
        (
            "blendFunc add",
            BlendMode::Blend {
                source: BlendFactor::One,
                destination: BlendFactor::One,
            },
        ),
    ];
    for (stage_body, expected) in cases {
        let state = material_state_for_stage(stage_body);
        assert_eq!(state.blend, expected, "{stage_body}");
    }
}

#[test]
fn inv_src_color_and_inv_dst_color_are_swapped_like_the_engine() {
    // {ДИЗ} `ShdLexer`: `INV_SRC_COLOR` → токен 68, `INV_DST_COLOR` → 69; `sub_4F94F0`: 68 → 8,
    // 69 → 7; `sub_4B2E00`: 7 → `D3DBLEND_INVSRCCOLOR`, 8 → `D3DBLEND_INVDESTCOLOR`. То же в 1.8 и
    // 2.1. Слово `INV_SRC_COLOR` даёт устройству `1 − dst`, `INV_DST_COLOR` — `1 − src`.
    let cases = [
        (
            "blendFunc ONE INV_SRC_COLOR",
            BlendFactor::One,
            BlendFactor::InvDstColor,
        ),
        (
            "blendFunc ONE INV_DST_COLOR",
            BlendFactor::One,
            BlendFactor::InvSrcColor,
        ),
        (
            "blendFunc INV_SRC_COLOR ONE",
            BlendFactor::InvDstColor,
            BlendFactor::One,
        ),
        (
            "blendFunc inv_dst_color one",
            BlendFactor::InvSrcColor,
            BlendFactor::One,
        ),
    ];
    for (stage_body, source, destination) in cases {
        let state = material_state_for_stage(stage_body);
        assert_eq!(
            state.blend,
            BlendMode::Blend {
                source,
                destination
            },
            "{stage_body}"
        );
    }
}

#[test]
fn unrecognized_or_unimplemented_blendfunc_shorthands_fall_back_to_opaque() {
    // `filter`/`modulate2x` are grammar-level shorthands with zero occurrences in the shipped
    // corpus (recon `SHADER-RENDER-STATE.md` §1); a made-up expansion would be exactly the kind of
    // fabrication this milestone avoids, so both fall back to the conservative default.
    for stage_body in [
        "blendFunc filter",
        "blendFunc modulate2x",
        "blendFunc bogus bogus",
        "blendFunc one",
        "blendFunc one two three",
    ] {
        let state = material_state_for_stage(stage_body);
        assert_eq!(state.blend, BlendMode::Opaque, "{stage_body}");
        assert!(state.unmodeled.blend, "{stage_body}");
    }
}

#[test]
fn a_genuine_one_zero_or_absent_blendfunc_is_not_flagged_as_unmodeled() {
    let absent = material_state_for_stage("");
    assert_eq!(absent.blend, BlendMode::Opaque);
    assert!(!absent.unmodeled.blend);

    let explicit = material_state_for_stage("blendFunc ONE ZERO");
    assert_eq!(explicit.blend, BlendMode::Opaque);
    assert!(!explicit.unmodeled.blend);
}

#[test]
fn modulate_family_fallback_still_defaults_depth_write_on() {
    // The design renders the modulate-family exception opaque, so its depth-write default
    // follows the opaque rule, not the blended one.
    let state = material_state_for_stage("blendFunc DST_COLOR SRC_COLOR");
    assert!(state.depth_write);
}

#[test]
fn a_real_blend_defaults_depth_write_off_but_an_explicit_depthwrite_forces_it_on() {
    let blended = material_state_for_stage("blendFunc SRC_ALPHA INV_SRC_ALPHA");
    assert!(!blended.depth_write);

    let forced = material_state_for_stage("blendFunc SRC_ALPHA INV_SRC_ALPHA\ndepthWrite");
    assert!(forced.depth_write);
}

#[test]
fn alphafunc_gt0_and_ge128_decode_to_the_documented_thresholds() {
    let gt0 = material_state_for_stage("alphaFunc gt0");
    assert_eq!(gt0.alpha_test, Some(0.0));

    let ge128 = material_state_for_stage("AlphaFunc GE128");
    assert_eq!(ge128.alpha_test, Some(127.5 / 255.0));
}

#[test]
fn alphafunc_lt128_and_unknown_spellings_are_not_modeled() {
    // `lt128` exists in the shipped grammar's token table but at zero occurrences in the corpus,
    // and its "keep if less than" sense does not fit the single greater-than threshold model.
    for stage_body in ["alphaFunc lt128", "alphaFunc bogus"] {
        let state = material_state_for_stage(stage_body);
        assert_eq!(state.alpha_test, None, "{stage_body}");
        assert!(state.unmodeled.alpha_test, "{stage_body}");
    }

    let absent = material_state_for_stage("");
    assert_eq!(absent.alpha_test, None);
    assert!(!absent.unmodeled.alpha_test);
}

#[test]
fn depthfunc_equal_sets_depth_equal_and_other_depthfunc_values_do_not() {
    let equal = material_state_for_stage("depthFunc equal");
    assert!(equal.depth_equal);
    assert!(!equal.unmodeled.depth_compare);

    // `always` (the shipped `TipLayer` case, review finding) is a present-but-unclassified
    // directive: `depth_equal` stays conservatively `false`, but `unmodeled.depth_compare` must be
    // set so it is distinguishable from a genuinely absent `depthfunc`.
    let always = material_state_for_stage("depthFunc always");
    assert!(!always.depth_equal);
    assert!(always.unmodeled.depth_compare);

    let absent = material_state_for_stage("");
    assert!(!absent.depth_equal);
    assert!(!absent.unmodeled.depth_compare);
}

#[test]
fn material_level_cull_and_surfaceparam_spellings_decode_as_observed() {
    let back = parse("mat {\n cull back\n {\n  map textures/a.tga\n }\n}\n")
        .definition("mat")
        .unwrap()
        .material_state();
    assert_eq!(back.cull, CullMode::Back);
    assert!(!back.unmodeled.cull);

    let none = parse("mat {\n cull none\n {\n  map textures/a.tga\n }\n}\n")
        .definition("mat")
        .unwrap()
        .material_state();
    assert_eq!(none.cull, CullMode::None);
    assert!(!none.unmodeled.cull);

    let absent = parse("mat {\n {\n  map textures/a.tga\n }\n}\n")
        .definition("mat")
        .unwrap()
        .material_state();
    assert_eq!(absent.cull, CullMode::None);
    assert!(!absent.unmodeled.cull);

    // Present but unrecognized (review finding): still resolves to the device default
    // `CullMode::None`, but `unmodeled.cull` distinguishes it from the two cases above.
    let unrecognized = parse("mat {\n cull bogus\n {\n  map textures/a.tga\n }\n}\n")
        .definition("mat")
        .unwrap()
        .material_state();
    assert_eq!(unrecognized.cull, CullMode::None);
    assert!(unrecognized.unmodeled.cull);

    let flags = parse(
        "mat {\n surfaceParam nolightmap\n surfaceParam trans\n surfaceParam nonsolid\n {\n  map textures/a.tga\n }\n}\n",
    )
    .definition("mat")
    .unwrap()
    .material_state();
    assert!(!flags.lightmapped);
    assert!(flags.trans);
    assert!(flags.nonsolid);
}

#[test]
fn material_state_survives_the_malformed_brace_recovery_path() {
    // Та же форма шипнутых данных с недостающей закрывающей скобкой
    // (`recovers_a_missing_definition_close_before_the_next_material_header`), но для
    // `material_state`: восстановленные определения обязаны давать здравое состояние, не только
    // восстанавливаемый `base_material`.
    let file = parse(
        "q1\n{\n cull back\n {\n  map textures/q1.tga\n  blendFunc SRC_ALPHA INV_SRC_ALPHA\n }\n\n q3\n {\n  {\n   map textures/q3.tga\n  }\n }\n",
    );
    let q1 = file.definition("q1").unwrap().material_state();
    assert_eq!(q1.cull, CullMode::Back);
    assert_eq!(
        q1.blend,
        BlendMode::Blend {
            source: BlendFactor::SrcAlpha,
            destination: BlendFactor::InvSrcAlpha,
        }
    );
    let q3 = file.definition("q3").unwrap().material_state();
    assert_eq!(q3.blend, BlendMode::Opaque);
    assert_eq!(file.diagnostics.len(), 1);
}

#[test]
fn material_state_is_extracted_from_the_same_stage_base_material_selects() {
    // Mirrors `ranks_blend_modes_and_preserves_first_stage_for_ties`: the opaque, first-in-file
    // stage wins the ranking, so `material_state` must reflect ITS blend, not a later stage's.
    let file = parse(
        "ranked {\n  {\n    map textures/first.tga\n  }\n  {\n    map textures/alpha.tga\n    blendFunc SRC_ALPHA INV_SRC_ALPHA\n  }\n  {\n    map textures/opaque-first.tga\n    blendFunc ONE ZERO\n  }\n  {\n    map textures/opaque-later.tga\n    blendFunc ONE ZERO\n    alphaFunc ge128\n  }\n}\n",
    );
    let definition = file.definition("ranked").unwrap();
    assert_eq!(
        definition.base_material(),
        Some(BaseMaterial {
            texture: "textures/opaque-first.tga".into(),
            uv_scale: [1.0, 1.0],
            no_mipmap: false,
            no_picmip: false,
        })
    );
    let state = definition.material_state();
    assert_eq!(state.blend, BlendMode::Opaque);
    // The later `opaque-later` stage's alphaFunc must NOT leak into the selected stage's state.
    assert_eq!(state.alpha_test, None);
}

// --- StageList extraction ---

#[test]
fn stage_list_extracts_the_dominant_base_plus_lightmap_sequence_in_source_order() {
    // Census pattern #1 (freq=1878 of 2937 multi-stage definitions, SHADER-CORPUS-CENSUS.md §3).
    let file = parse(
        "fon {\n {\n  map textures/brick/plyta2.tga\n  blendFunc ONE ZERO\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    let stages = file.definition("fon").unwrap().stage_list().stages;
    assert_eq!(
        stages,
        vec![
            RenderStage {
                texture: StageTexture::Map("textures/brick/plyta2.tga".into()),
                blend: BlendMode::Opaque,
                uv_scale: [1.0, 1.0],
                alpha_test: None,
                depth_write: true,
                depth_equal: false,
                clamp: false,
                tcgen: TcGen::None,
                no_mipmap: false,
                no_picmip: false,
                rgb_gen: RgbGen::None,
                alpha_gen: AlphaGen::None,
                tcmod: Vec::new(),
                zbias: None,
            },
            RenderStage {
                texture: StageTexture::Lightmap,
                blend: BlendMode::Blend {
                    source: BlendFactor::DstColor,
                    destination: BlendFactor::SrcColor,
                },
                uv_scale: [1.0, 1.0],
                alpha_test: None,
                // Design doc §5: no explicit `depthwrite`, and this stage's own blend is not
                // opaque, so this stage's OWN resolution is off — independent of the "stage>0
                // forced off" rule the renderer applies on top (this type does not know its index).
                depth_write: false,
                depth_equal: false,
                clamp: false,
                tcgen: TcGen::None,
                no_mipmap: false,
                no_picmip: false,
                rgb_gen: RgbGen::None,
                alpha_gen: AlphaGen::None,
                tcmod: Vec::new(),
                zbias: None,
            },
        ]
    );
}

#[test]
fn stage_list_marks_clampmap_stages_and_reflection_tcgen_independently() {
    // Census §4: `clampmap` and `tcgen reflection` never co-occur in one stage in the shipped
    // corpus, but the two fields are independent -- assert that directly rather than assuming it.
    let file = parse(
        "mixed {\n {\n  clampmap textures/glass.tga\n  blendFunc ONE ZERO\n }\n {\n  map textures/refl.tga\n  blendFunc SRC_ALPHA INV_SRC_ALPHA\n  tcGen reflection\n }\n}\n",
    );
    let stages = file.definition("mixed").unwrap().stage_list().stages;
    assert_eq!(stages.len(), 2);
    assert!(stages[0].clamp);
    assert_eq!(stages[0].tcgen, TcGen::None);
    assert!(!stages[1].clamp);
    assert_eq!(stages[1].tcgen, TcGen::Reflection);
}

#[test]
fn stage_list_skips_a_stage_with_no_texture_directive_but_keeps_the_others() {
    let file =
        parse("sparse {\n {\n  blendFunc ONE ZERO\n }\n {\n  map textures/only.tga\n }\n}\n");
    let stages = file.definition("sparse").unwrap().stage_list().stages;
    assert_eq!(stages.len(), 1);
    assert_eq!(
        stages[0].texture,
        StageTexture::Map("textures/only.tga".into())
    );
}

#[test]
fn stage_list_applies_tcmod_scale_only_to_the_stage_that_carries_it() {
    let file = parse(
        "scaled {\n {\n  map textures/a.tga\n  tcMod scale 2 3\n }\n {\n  map $lightmap\n }\n}\n",
    );
    let stages = file.definition("scaled").unwrap().stage_list().stages;
    assert_eq!(stages[0].uv_scale, [2.0, 3.0]);
    assert_eq!(stages[1].uv_scale, [1.0, 1.0]);
}

#[test]
fn stage_list_is_empty_for_a_definition_with_no_renderable_stage() {
    let file = parse("empty {\n {\n  blendFunc ONE ZERO\n }\n}\n");
    assert!(file
        .definition("empty")
        .unwrap()
        .stage_list()
        .stages
        .is_empty());
}

// --- the folded-fast-path predicate ---

#[test]
fn folds_to_lightmap_pair_is_true_for_the_dominant_two_stage_pattern() {
    // Census pattern #1 (freq=1878/2937), the exact shape `lightmap.wgsl` already draws.
    let file = parse(
        "fon {\n {\n  map textures/brick/plyta2.tga\n  blendFunc ONE ZERO\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    assert!(file
        .definition("fon")
        .unwrap()
        .stage_list()
        .folds_to_lightmap_pair());
}

#[test]
fn folds_to_lightmap_pair_is_false_for_a_reflection_stage_in_between() {
    // Паттерн №2 переписи (freq=382/2937): base → reflection → lightmap. Без стадии reflection
    // строка сворачивалась в свёрнутую пару и отражение молча не рисовалось; теперь reflection
    // рисуется по-настоящему, сворачиваться НЕ должно — свёртка снова пропустила бы её.
    let file = parse(
        "refl {\n {\n  map textures/a.tga\n  blendFunc ONE ZERO\n }\n {\n  map textures/refl.tga\n  blendFunc SRC_ALPHA INV_SRC_ALPHA\n  tcGen reflection\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    let stages = file.definition("refl").unwrap().stage_list();
    assert_eq!(stages.stages.len(), 3);
    assert!(!stages.folds_to_lightmap_pair());
}

#[test]
fn folds_to_lightmap_pair_is_false_for_a_three_stage_modulate_before_the_lightmap() {
    // Census pattern #3 (freq=123/2937): base -> modulate -> lightmap, no reflection stage to
    // drop. Three real stages must draw, so this is NOT the fold.
    let file = parse(
        "mod3 {\n {\n  map textures/a.tga\n  blendFunc ONE ZERO\n }\n {\n  map textures/b.tga\n  blendFunc DST_COLOR INV_SRC_COLOR\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    assert!(!file
        .definition("mod3")
        .unwrap()
        .stage_list()
        .folds_to_lightmap_pair());
}

#[test]
fn folds_to_lightmap_pair_is_false_when_the_base_stage_uses_clampmap() {
    // The folded pipeline has no per-stage sampler selection (design doc §4); a `clampmap` base
    // stage must fall through to the general multipass path instead.
    let file = parse(
        "clamped {\n {\n  clampmap textures/a.tga\n  blendFunc ONE ZERO\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    assert!(!file
        .definition("clamped")
        .unwrap()
        .stage_list()
        .folds_to_lightmap_pair());
}

#[test]
fn folds_to_lightmap_pair_is_false_when_the_base_stage_carries_tcgen_reflection() {
    // `folds_to_lightmap_pair` проверял `texture`/`blend`/`clamp`/`has_dynamic_state()`, но не
    // `tcgen`: оправдание пропуска в доке — факт шипнутого корпуса (настоящий
    // reflection-then-lightmap всегда имеет ТРЕТЬЮ стадию между), не то, что предикат обеспечивал.
    // Шипнутых вхождений этой двухстадийной формы нет, но структурно ничто не мешало: свёртка молча
    // роняла бы слой отражения.
    let file = parse(
        "hypothetical {\n {\n  map textures/a.tga\n  blendFunc ONE ZERO\n  tcGen reflection\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    let stages = file.definition("hypothetical").unwrap().stage_list();
    assert_eq!(stages.stages.len(), 2);
    assert_eq!(stages.stages[0].tcgen, TcGen::Reflection);
    assert!(!stages.folds_to_lightmap_pair());
}

#[test]
fn folds_to_lightmap_pair_is_false_for_a_single_stage_or_empty_material() {
    let single = parse("one {\n {\n  map textures/a.tga\n }\n}\n");
    assert!(!single
        .definition("one")
        .unwrap()
        .stage_list()
        .folds_to_lightmap_pair());
    let none = parse("zero {\n {\n  blendFunc ONE ZERO\n }\n}\n");
    assert!(!none
        .definition("zero")
        .unwrap()
        .stage_list()
        .folds_to_lightmap_pair());
}

// --- `nomipmap`/`nopicmip` are bare per-stage directives (40/39 occurrences,
// `SHADER-CORPUS-CENSUS.md` §"per-stage directives").

#[test]
fn nomipmap_and_nopicmip_are_recognized_on_the_selected_base_stage() {
    let with_both = parse("tip {\n {\n  map textures/tip.tga\n  nomipmap\n  nopicmip\n }\n}\n");
    let material = with_both
        .definition("tip")
        .unwrap()
        .base_material()
        .unwrap();
    assert!(material.no_mipmap);
    assert!(material.no_picmip);

    let neither = parse("plain {\n {\n  map textures/plain.tga\n }\n}\n");
    let material = neither
        .definition("plain")
        .unwrap()
        .base_material()
        .unwrap();
    assert!(!material.no_mipmap);
    assert!(!material.no_picmip);

    // Case-insensitive, like every other directive keyword in this grammar.
    let mixed_case = parse("units {\n {\n  map textures/units.tga\n  NoMipMap\n }\n}\n");
    assert!(
        mixed_case
            .definition("units")
            .unwrap()
            .base_material()
            .unwrap()
            .no_mipmap
    );
}

#[test]
fn nomipmap_and_nopicmip_are_recognized_per_stage_in_the_multipass_stage_list() {
    let file = parse(
        "layered {\n {\n  map textures/base.tga\n  nomipmap\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n  nopicmip\n }\n}\n",
    );
    let stages = file.definition("layered").unwrap().stage_list().stages;
    assert_eq!(stages.len(), 2);
    assert!(stages[0].no_mipmap);
    assert!(!stages[0].no_picmip);
    assert!(!stages[1].no_mipmap);
    assert!(stages[1].no_picmip);
}

// rgbGen/alphaGen wave+vertex, dynamic tcMod, zbias (recon `ANIMATION-AND-COLOR.md`) ---

#[test]
fn rgbgen_wave_parses_the_five_arguments_in_the_shipped_order() {
    // `wave <func> <base> <amp> <phase> <freq>` -- shipped order confirmed by
    // `SHADER-CORPUS-CENSUS.md` §8 and recon Q1's `sub_4B4340(func, &{base,amp,phase,freq}, time)`.
    let file = parse(
        "glow {\n {\n  map textures/glow.tga\n  rgbGen wave triangle 0.1 0.5 0.2 0.3\n }\n}\n",
    );
    let stages = file.definition("glow").unwrap().stage_list().stages;
    assert_eq!(
        stages[0].rgb_gen,
        RgbGen::Wave(WaveSpec {
            func: WaveFunc::Triangle,
            params: WaveParams {
                base: 0.1,
                amp: 0.5,
                phase: 0.2,
                freq: 0.3,
            },
        })
    );
}

#[test]
fn rgbgen_and_alphagen_vertex_are_recognized_independently() {
    let file =
        parse("vc {\n {\n  map textures/vc.tga\n  rgbGen vertex\n  alphaGen vertex\n }\n}\n");
    let stages = file.definition("vc").unwrap().stage_list().stages;
    assert_eq!(stages[0].rgb_gen, RgbGen::Vertex);
    assert_eq!(stages[0].alpha_gen, AlphaGen::Vertex);
}

#[test]
fn alphagen_wave_is_parsed_even_though_the_shipped_corpus_never_uses_it() {
    // SHADER-CORPUS-CENSUS.md §8: every shipped `alphaGen` is `vertex`; `wave` has zero
    // occurrences but the grammar/mechanism is identical to `rgbGen wave` (recon Q1/Q2), so it
    // must still parse if it ever appears in modded data.
    let file =
        parse("fade {\n {\n  map textures/fade.tga\n  alphaGen wave square 0 1 0 1\n }\n}\n");
    let stages = file.definition("fade").unwrap().stage_list().stages;
    assert_eq!(
        stages[0].alpha_gen,
        AlphaGen::Wave(WaveSpec {
            func: WaveFunc::Square,
            params: WaveParams {
                base: 0.0,
                amp: 1.0,
                phase: 0.0,
                freq: 1.0,
            },
        })
    );
}

#[test]
fn unrecognized_rgbgen_argument_falls_back_to_none_like_an_absent_directive() {
    // `identity`/`entity`/`lightingDiffuse` have grammar tokens but zero shipped occurrences
    // (SHADER-CORPUS-CENSUS.md §8) -- not modeled, falls back the same way an absent directive or
    // a malformed `wave` (wrong argument count) would.
    let file = parse("plain {\n {\n  map textures/plain.tga\n  rgbGen identity\n }\n}\n");
    let stages = file.definition("plain").unwrap().stage_list().stages;
    assert_eq!(stages[0].rgb_gen, RgbGen::None);

    let malformed = parse("bad {\n {\n  map textures/bad.tga\n  rgbGen wave triangle 0 1\n }\n}\n");
    let stages = malformed.definition("bad").unwrap().stage_list().stages;
    assert_eq!(stages[0].rgb_gen, RgbGen::None);
}

#[test]
fn dynamic_tcmod_rotate_and_scroll_are_extracted_in_source_order() {
    let file = parse(
        "sign {\n {\n  map textures/sign.tga\n  tcMod rotate 50\n  tcMod scroll 0 -0.5\n }\n}\n",
    );
    let stages = file.definition("sign").unwrap().stage_list().stages;
    assert_eq!(
        stages[0].tcmod,
        vec![
            TcModEntry::Rotate {
                degrees_per_second: 50.0
            },
            TcModEntry::Scroll {
                speed_uv: [0.0, -0.5]
            },
        ]
    );
}

#[test]
fn dynamic_tcmod_preserves_source_order_even_when_scroll_precedes_rotate() {
    // Real shipped data does this (e.g. `club_out.shader`'s `COClub_CrystalShad`): the port must
    // not assume a fixed rotate-then-scroll priority.
    let file = parse(
        "crystal {\n {\n  map textures/crystal.tga\n  tcMod scroll 0.01 0.005\n  tcMod rotate 0.1\n }\n}\n",
    );
    let stages = file.definition("crystal").unwrap().stage_list().stages;
    assert_eq!(
        stages[0].tcmod,
        vec![
            TcModEntry::Scroll {
                speed_uv: [0.01, 0.005]
            },
            TcModEntry::Rotate {
                degrees_per_second: 0.1
            },
        ]
    );
}

#[test]
fn tcmod_scale_is_a_chain_entry_in_source_order() {
    // {ДИЗ sub_4FA280}: `T_SCALE` writes a type-2 entry into the SAME per-stage array as `rotate`
    // and `scroll`, appended in file order; `sub_4B3C80` composes them all into one matrix.
    let file = parse(
        "scaled {\n {\n  map textures/scaled.tga\n  tcMod scroll 0.1 0\n  tcMod scale 2.0 3.0\n  tcMod rotate 5\n }\n}\n",
    );
    let stages = file.definition("scaled").unwrap().stage_list().stages;
    // The product stays as a summary only.
    assert_eq!(stages[0].uv_scale, [2.0, 3.0]);
    assert_eq!(
        stages[0].tcmod,
        vec![
            TcModEntry::Scroll {
                speed_uv: [0.1, 0.0]
            },
            TcModEntry::Scale {
                scale_uv: [2.0, 3.0]
            },
            TcModEntry::Rotate {
                degrees_per_second: 5.0
            },
        ]
    );
    assert!(stages[0].has_dynamic_state());
}

#[test]
fn a_scale_only_chain_is_not_dynamic_state() {
    // A static scale must not push a material off the folded base+lightmap fast path.
    let file = parse(
        "floor {\n {\n  map textures/floor.tga\n  tcMod scale 4 4\n  blendFunc ONE ZERO\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    let list = file.definition("floor").unwrap().stage_list();
    assert!(!list.stages[0].has_dynamic_state());
    assert!(list.folds_to_lightmap_pair());
}

fn basis_rules() -> SecondUnitRules {
    SecondUnitRules {
        lightmap_bound: true,
        skip_reflection: false,
        base_tcgen_blocks: false,
    }
}

#[test]
fn a_modulate2x_map_layer_after_an_opaque_base_goes_to_the_second_unit() {
    // `hall.shader` `HM_Floor_1Shad` shape: base, dirt `DST_COLOR SRC_COLOR`, lightmap. The dirt
    // folds onto stage 1 (MODULATE2X); the lightmap then starts its own pass.
    let file = parse(
        "hm {\n {\n  map textures/floor.tga\n  blendFunc ONE ZERO\n }\n {\n  map textures/surface/gryazaaa.tga\n  tcMod scale 0.5 0.5\n  blendFunc DST_COLOR SRC_COLOR\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    let list = file.definition("hm").unwrap().stage_list();
    assert_eq!(
        list.second_unit_stages(basis_rules()),
        vec![false, true, false]
    );
}

#[test]
fn the_met_constr_running_strip_folds_onto_the_mask_pass_as_blend_texture_alpha() {
    // «Власть Закона» `pd_5floor.shader` `met_constr`: решётка (альфа, проверка), лайтмап, маска
    // (альфа, проверка), бегущая полоса `SRC_ALPHA INV_SRC_ALPHA`. Лайтмап за смешиваемой
    // решёткой не складывается (у неё `DESTBLEND = INVSRCALPHA`, а у лайтмапа `SRCBLEND` не
    // `SRCALPHA`); полоса складывается на вторую стадию прохода маски с BLENDTEXTUREALPHA.
    let file = parse(
        "met_constr\n{\n {\n  map textures/power_of_law/tile/pd_met_constr_alpha.dds\n  blendFunc SRC_ALPHA INV_SRC_ALPHA\n  AlphaFunc GE128\n  depthWrite\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n {\n  map textures/power_of_law/f_x/pd_met_constr_mask.tga\n  blendFunc SRC_ALPHA INV_SRC_ALPHA\n  AlphaFunc GE128\n  nomipmap\n }\n {\n  map textures/power_of_law/f_x/run_eff01.tga\n  tcMod scroll 0 0.25\n  blendFunc SRC_ALPHA INV_SRC_ALPHA\n }\n}\n",
    );
    let list = file.definition("met_constr").unwrap().stage_list();
    assert_eq!(
        list.second_unit_stages(basis_rules()),
        vec![false, false, false, true]
    );
    assert_eq!(
        SecondUnitOp::for_stage(&list.stages[3]),
        Some(SecondUnitOp::BlendTextureAlpha)
    );
    // Таблица `sub_4B4980` целиком: пары вне неё не складываются.
    let op = |blend: &str| {
        let file = parse(&format!(
            "m {{\n {{\n  map a.tga\n  blendFunc {blend}\n }}\n}}\n"
        ));
        SecondUnitOp::for_stage(&file.definition("m").unwrap().stage_list().stages[0])
    };
    assert_eq!(op("ONE ONE"), Some(SecondUnitOp::Add));
    assert_eq!(op("DST_COLOR SRC_COLOR"), Some(SecondUnitOp::Modulate2x));
    assert_eq!(op("DST_COLOR ZERO"), Some(SecondUnitOp::Modulate));
    assert_eq!(op("ZERO SRC_COLOR"), Some(SecondUnitOp::Modulate));
    assert_eq!(op("DST_COLOR INV_SRC_COLOR"), None);
}

#[test]
fn an_inv_src_color_dirt_layer_does_not_fold() {
    // `dock.shader` `LocCeilingShad_1`: `DST_COLOR INV_SRC_COLOR` is no fold pair; the dirt draws
    // alone (first UV set), and the lightmap after a blended stage cannot fold either.
    let file = parse(
        "dock {\n {\n  map textures/floor.tga\n  blendFunc ONE ZERO\n }\n {\n  map textures/surface/gryazaaa.tga\n  blendFunc DST_COLOR INV_SRC_COLOR\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    let list = file.definition("dock").unwrap().stage_list();
    assert_eq!(
        list.second_unit_stages(basis_rules()),
        vec![false, false, false]
    );
}

#[test]
fn the_base_lightmap_pair_folds_and_the_next_pair_starts_fresh() {
    // base + lightmap fold; the third stage begins a new pass on stage 0, the fourth (ADD) folds
    // onto it.
    let file = parse(
        "pair {\n {\n  map textures/a.tga\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n {\n  map textures/b.tga\n  blendFunc ONE ONE\n }\n {\n  map textures/c.tga\n  blendFunc ONE ONE\n }\n}\n",
    );
    let list = file.definition("pair").unwrap().stage_list();
    assert_eq!(
        list.second_unit_stages(basis_rules()),
        vec![false, true, false, true]
    );
}

#[test]
fn a_mesh_never_folds_onto_its_lightmap_stage_and_skips_it() {
    // Mesh drivers (`sub_4B3900`) leave the atlas unbound: the lightmap stage blocks the fold and
    // is then skipped, so the map after it starts its own pass.
    let file = parse(
        "prop {\n {\n  map textures/a.tga\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n {\n  map textures/b.tga\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    let list = file.definition("prop").unwrap().stage_list();
    let rules = SecondUnitRules {
        lightmap_bound: false,
        ..basis_rules()
    };
    assert_eq!(list.second_unit_stages(rules), vec![false, false, false]);
}

#[test]
fn wave_rgbgen_and_stage_index_above_four_block_the_fold() {
    let file = parse(
        "w {\n {\n  map textures/a.tga\n }\n {\n  map textures/b.tga\n  blendFunc ONE ONE\n  rgbGen wave sin 0 1 0 1\n }\n}\n",
    );
    let list = file.definition("w").unwrap().stage_list();
    assert_eq!(list.second_unit_stages(basis_rules()), vec![false, false]);

    let mut text = String::from("deep {\n");
    for index in 0..6 {
        text.push_str(&format!(
            " {{\n  map textures/s{index}.tga\n  blendFunc ONE ONE\n }}\n"
        ));
    }
    text.push_str("}\n");
    let deep = parse(&text);
    let list = deep.definition("deep").unwrap().stage_list();
    // Pass 0+1 folds (ONE ONE after a ONE ONE base is allowed), 2+3 folds, 4+5 not: index 5 > 4.
    assert_eq!(
        list.second_unit_stages(basis_rules()),
        vec![false, true, false, true, false, false]
    );
}

#[test]
fn preremaster_blocks_the_fold_under_a_tcgen_base() {
    let file = parse(
        "r {\n {\n  map textures/env.tga\n  tcGen reflection\n }\n {\n  map textures/b.tga\n  blendFunc ONE ONE\n }\n}\n",
    );
    let list = file.definition("r").unwrap().stage_list();
    assert_eq!(list.second_unit_stages(basis_rules()), vec![false, true]);
    let rules = SecondUnitRules {
        base_tcgen_blocks: true,
        ..basis_rules()
    };
    assert_eq!(list.second_unit_stages(rules), vec![false, false]);
}

#[test]
fn zbias_literal_is_copied_verbatim() {
    // Every shipped occurrence is exactly `-1` (SHADER-CORPUS-CENSUS.md; recon Q4: no compiler
    // remap at all).
    let file = parse("spot {\n {\n  map textures/spot.tga\n  zbias -1\n }\n}\n");
    let stages = file.definition("spot").unwrap().stage_list().stages;
    assert_eq!(stages[0].zbias, Some(-1));

    let none = parse("plain {\n {\n  map textures/plain.tga\n }\n}\n");
    let stages = none.definition("plain").unwrap().stage_list().stages;
    assert_eq!(stages[0].zbias, None);
}

#[test]
fn has_dynamic_state_is_true_for_any_of_the_four_m26_directives_and_false_otherwise() {
    let file = parse(
        "plain {\n {\n  map textures/plain.tga\n }\n}\n\
         waved {\n {\n  map textures/waved.tga\n  rgbGen wave triangle 0 1 0 1\n }\n}\n\
         moved {\n {\n  map textures/moved.tga\n  tcMod scroll 1 0\n }\n}\n\
         biased {\n {\n  map textures/biased.tga\n  zbias -1\n }\n}\n",
    );
    assert!(!file.definition("plain").unwrap().stage_list().stages[0].has_dynamic_state());
    assert!(file.definition("waved").unwrap().stage_list().stages[0].has_dynamic_state());
    assert!(file.definition("moved").unwrap().stage_list().stages[0].has_dynamic_state());
    assert!(file.definition("biased").unwrap().stage_list().stages[0].has_dynamic_state());
}

#[test]
fn folds_to_lightmap_pair_is_false_when_a_stage_carries_dynamic_state() {
    // A base+lightmap pair where the base stage animates must fall through to the general
    // multipass path -- the folded fast path's single `PreparedStage` has nowhere to put the
    // per-frame evaluation (see `StageList::folds_to_lightmap_pair`'s doc comment).
    let file = parse(
        "animated_fold {\n {\n  map textures/a.tga\n  rgbGen wave triangle 0 1 0 1\n }\n {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    );
    assert!(!file
        .definition("animated_fold")
        .unwrap()
        .stage_list()
        .folds_to_lightmap_pair());
}
