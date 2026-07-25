use kdgame::level::shader::{BaseMaterial, ShaderFile};

fn parse(source: &str) -> ShaderFile {
    ShaderFile::parse(source).expect("shader fixture must parse")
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
