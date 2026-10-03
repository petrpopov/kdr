//! Тесты сцены: загрузка уровня, заселение, снимки.

use super::*;

/// (сток ВЗ): basis больше `u16::MAX` вершин проектируется. Стоковая pd_5floor
/// несёт 74272 вершины (probe `2026-09-22-mllev-10-vs-11.py`), прежний u16-гвард
/// (`BasisTooManyVertices`) отвергал карту ЦЕЛИКОМ; теперь индексы кусков — u32,
/// и таблица из 70000 вершин с гранью, ссылающейся за 65535, читается как раньше.
#[test]
fn basis_projection_accepts_more_vertices_than_u16_addresses() {
    let vertex_count = 70_000usize;
    let vertex = BasisVertex {
        position: [1.0, 2.0, 3.0],
        normal: [0.0, 0.0, 1.0],
        color: 0,
        uv: [0.0, 0.0],
        lightmap_uv: [0.0, 0.0],
    };
    let basis = BasisGeometry {
        version: (0, 0),
        names: vec!["some_material".into()],
        // Грань ссылается на ПОСЛЕДНЮЮ вершину — индекс 69999 не адресуется u16,
        // так что тривиальный треугольник из первых трёх вершин гвард бы не поймал.
        faces: vec![BasisFace {
            indices: [0, 1, (vertex_count - 1) as u32],
            flags: 1,
            material: 0,
        }],
        vertices: vec![vertex; vertex_count],
        bounds_min: [0.0; 3],
        bounds_max: [1.0; 3],
        trailer_bytes: 0,
        sanitized_uvs: 0,
        sanitized_lightmap_uvs: 0,
    };

    let pieces = project_basis_geometry(&basis).expect("70k-вершинный basis проектируется");
    assert_eq!(pieces.len(), 1, "одна грань — один (материал, этаж)-кусок");
    let (piece, floor) = &pieces[0];
    assert!(matches!(floor, Floor::Numbered(1)));
    assert_eq!(piece.positions.len(), 3, "локальный ремап по группе");
    assert_eq!(piece.indices, vec![0, 1, 2], "индексы u32 после ремапа");
}

#[test]
fn missing_level_shader_uses_empty_material_set_and_reports_it() {
    let assets = Assets::new(std::env::temp_dir().join("kdr-missing-level-shader"));
    let mut diagnostics = BTreeSet::new();
    let shader = load_level_shader_or_fallback(&assets, "fixture", &mut diagnostics)
        .expect("a missing shader file is a resource fallback");

    assert!(shader.definitions.is_empty());
    assert_eq!(
        diagnostics,
        BTreeSet::from([
            "missing shader \"shaders/fixture.shader\"; using empty material set".to_owned()
        ])
    );
}

#[test]
fn empty_shader_assembles_missing_material_as_checkerboard_with_diagnostic() {
    let assets = Assets::new(std::env::temp_dir().join("kdr-empty-shader-assembly"));
    let piece = RenderPiece {
        name: "fixture-piece".to_owned(),
        positions: vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ],
        normals: Vec::new(),
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: Some("missing/material".to_owned()),
        world: Matrix3([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]),
    };
    let assembly = assemble_static_level(
        &assets,
        vec![(piece, Floor::Unassigned, None)],
        Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
        &ShaderFile::default(),
        None,
    )
    .expect("missing shader material is a render fallback");

    assert_eq!(assembly.prepared.draws.len(), 1);
    assert_eq!(
        assembly.prepared.textures.as_ref(),
        [DecodedTexture::checkerboard()]
    );
    assert_eq!(assembly.fallback_count, 1);
    assert_eq!(
        assembly.diagnostics,
        BTreeSet::from(["no usable base material \"missing/material\"".to_owned()])
    );
}

/// A 1x1 atlas standing in for the level's baked lightmap. Its single texel is deliberately
/// dark, which is what makes the divergence measurable rather than cosmetic.
fn dark_atlas() -> DecodedTexture {
    DecodedTexture {
        width: 1,
        height: 1,
        rgba: vec![21, 24, 40, 255],
        shipped_mips: Vec::new(),
    }
}

fn triangle_piece(material: &str, lightmap_uv: Vec<Point2>) -> RenderPiece {
    RenderPiece {
        name: material.to_owned(),
        positions: vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ],
        normals: Vec::new(),
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv,
        indices: vec![0, 1, 2],
        material_name: Some(material.to_owned()),
        world: identity(),
    }
}

/// Recon (`recon/annotations/kdgame.jsonl` @ `0x4B3900`): the original has THREE stage-draw
/// drivers and they are not equivalent. Level geometry (`general/basis`) reaches
/// `sub_4B4020`, which draws every stage including type 3 (`$lightmap`). Meshes reach
/// `sub_4B3900`/`sub_4B40D0`, and both SKIP a type-3 stage outright and set the material's
/// `+1836` to `-1`, which also disables the folded base+lightmap pair in `sub_4B36B0`. So no
/// placed object ever receives the atlas, however its material is written.
///
/// This port cannot express that as a draw-path split, but it does not need to: the same
/// distinction is already in the data. `general/basis` is the only container that carries a
/// second UV set, so an empty `lightmap_uv` IS "the original would have drawn this through the
/// mesh driver". Before the fix, such a piece kept `lightmapped: true` and multiplied the whole
/// surface by the single texel its zeroed `lm_uv` addresses.
#[test]
fn a_placed_mesh_never_receives_the_folded_lightmap() {
    let assets = Assets::new(std::env::temp_dir().join("kdr-placed-mesh-lightmap"));
    let shader = ShaderFile::parse(
        "prop {\n {\n  map textures/prop.tga\n  blendFunc ONE ZERO\n }\n \
             {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    )
    .expect("fixture shader parses");
    let assembly = assemble_static_level(
        &assets,
        vec![(triangle_piece("prop", Vec::new()), Floor::Unassigned, None)],
        Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
        &shader,
        Some(dark_atlas()),
    )
    .expect("assembles");

    assert_eq!(assembly.prepared.draws.len(), 1);
    assert!(
        !assembly.prepared.draws[0].state.lightmapped,
        "a mesh with no second UV set must not be modulated by the atlas"
    );
}

/// The same rule for the general multipass path: the `$lightmap` stage is dropped, not kept as
/// a stage that samples the atlas at (0,0). `PosterPic_2Shad` (h_house's "NPD POLICE"
/// billboard) is exactly this shape and is the placement that made the divergence visible.
#[test]
fn a_placed_mesh_drops_the_lightmap_stage_of_a_multipass_material() {
    let assets = Assets::new(std::env::temp_dir().join("kdr-placed-mesh-multipass"));
    let shader = ShaderFile::parse(
        "billboard {\n {\n  map textures/poster.tga\n  blendFunc ONE ZERO\n }\n \
             {\n  map textures/scanline.tga\n  blendFunc DST_COLOR ONE\n }\n \
             {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    )
    .expect("fixture shader parses");
    let assembly = assemble_static_level(
        &assets,
        vec![(
            triangle_piece("billboard", Vec::new()),
            Floor::Unassigned,
            None,
        )],
        Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
        &shader,
        Some(dark_atlas()),
    )
    .expect("assembles");

    assert_eq!(assembly.prepared.draws.len(), 1);
    let sources: Vec<StageSource> = assembly.prepared.draws[0]
        .stages
        .iter()
        .map(|stage| stage.source)
        .collect();
    assert!(
        !sources.contains(&StageSource::Lightmap),
        "the mesh driver skips a type-3 stage entirely; got {sources:?}"
    );
    assert_eq!(sources.len(), 2, "the other two stages still draw");
}

/// The other half of the same rule, and the reason this is not simply "stop applying the
/// atlas": `general/basis` geometry DOES carry a second UV set and DOES take the lightmap,
/// through `sub_4B4020`. A regression here would flatten every wall and floor in the game.
#[test]
fn basis_geometry_with_a_second_uv_set_still_takes_the_lightmap() {
    let assets = Assets::new(std::env::temp_dir().join("kdr-basis-lightmap"));
    let shader = ShaderFile::parse(
        "wall {\n {\n  map textures/wall.tga\n  blendFunc ONE ZERO\n }\n \
             {\n  map $lightmap\n  blendFunc DST_COLOR SRC_COLOR\n }\n}\n",
    )
    .expect("fixture shader parses");
    let piece = triangle_piece(
        "wall",
        vec![
            Point2([0.25, 0.25]),
            Point2([0.75, 0.25]),
            Point2([0.25, 0.75]),
        ],
    );
    let assembly = assemble_static_level(
        &assets,
        vec![(piece, Floor::Numbered(1), None)],
        Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
        &shader,
        Some(dark_atlas()),
    )
    .expect("assembles");

    assert_eq!(assembly.prepared.draws.len(), 1);
    assert!(
        assembly.prepared.draws[0].state.lightmapped,
        "level geometry keeps the atlas"
    );
}

#[test]
fn a_single_stage_clampmap_material_gets_clamp_addressing_through_the_legacy_path() {
    // Review finding: every shipped skybox face is exactly this shape -- one stage, `clampmap`,
    // no `$lightmap` stage -- so `stage_list().folds_to_lightmap_pair()` is `false` (that
    // predicate only ever runs on a two-stage sequence) AND `stages.len() <= 1`, which routes
    // it through `PiecePlan::Legacy`/`prepare_draw`. Before the fix, `MaterialState` had no
    // `clamp` field at all and `prepare_draw` hard-coded `clamp: false`, so this always came
    // out `false` regardless of the `clampmap` directive -- REPEAT addressing for what should
    // be clamp-to-edge.
    let assets = Assets::new(std::env::temp_dir().join("kdr-clampmap-legacy-path"));
    let shader = ShaderFile::parse("env/wall {\n {\n  clampmap textures/sky.tga\n }\n}\n")
        .expect("fixture shader parses");
    let piece = RenderPiece {
        name: "env/wall".to_owned(),
        positions: vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ],
        normals: Vec::new(),
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: Some("env/wall".to_owned()),
        world: identity(),
    };
    let assembly = assemble_static_level(
        &assets,
        vec![(piece, Floor::Sky, None)],
        Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
        &shader,
        None,
    )
    .expect("single-stage clampmap material still assembles");

    assert_eq!(assembly.prepared.draws.len(), 1);
    // `folds_lightmap: true` confirms this draw took the legacy path (not the general
    // multipass path), which is exactly the routing this finding is about.
    assert!(assembly.prepared.draws[0].folds_lightmap);
    assert!(assembly.prepared.draws[0].stages[0].clamp);
}

#[test]
fn load_skybox_records_a_diagnostic_when_the_level_has_no_levels_txt_row() {
    // Review finding: `environment_shader_name`'s `None` (this function's own doc comment
    // lists it as one of four TOLERATED reasons there is no skybox) used to be propagated with
    // a bare `?`, recording nothing -- contradicting this function's own doc comment, which
    // promises every tolerated reason is recorded in `diagnostics`. Concretely this is
    // `suburbia_night`, the one shipped map with no `levels.txt` row at all.
    let base = std::env::temp_dir().join("kdr-skybox-no-levels-txt-row");
    let scripts_dir = base.join("Scripts");
    std::fs::create_dir_all(&scripts_dir).expect("create fixture scripts dir");
    std::fs::write(
        scripts_dir.join("levels.txt"),
        "level\tepisode\tLongshot\nh_house\t0\tshaders.sys/environment_new/down_city\n",
    )
    .expect("write fixture levels.txt");
    let assets = Assets::new(base);
    let mut diagnostics = BTreeSet::new();

    let sky = load_skybox(
        &assets,
        "suburbia_night",
        Obb3::aabb([0.0; 3], [1.0; 3]),
        &mut diagnostics,
    );

    assert!(sky.is_none());
    assert_eq!(diagnostics.len(), 1);
    let message = diagnostics.iter().next().unwrap();
    assert!(
        message.starts_with("no skybox:"),
        "expected a recorded diagnostic, got {diagnostics:?}"
    );
}

/// The particle rows of the shipped `3DEffects.txt`, verbatim apart from the CP1251
/// description column (replaced by an ASCII placeholder — this port never reads it).
const PARTICLE_TABLE: &str = "small_flame\tdescription\t1\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=0.5\tVelZ=2.0\tSizeBegin=0.05\tSizeRnd=0.05\tSizeRange=0.04\tLifeTime=1.8\tTurnsNum=-1\tReduceTime=3.0\n\
heavy_smoke_1\tdescription\t1\n\
\t\t\tHeavySmokeEffect\tsmoke\t\t0\tBirthRange=0.2\tVel=0.2,0.2, 1.3\tAccel=-0.3, -0.3, 0.1\tSizeBegin=0.1\tSizeRnd=0.2\tSizeRange=0.4\tLifeTime=5.0\tMaxPartNum=30\n\
firefly\tdescription\t1\n\
\t\t\tFlyEffect\tfire_fly\t\t0\tSize=0.01\tSizeRnd=0.005\tMaxPartNum=20\tMinRadius=0.2\tRadiusRange=0.4\tMinVel=3.0, 3.0, 1.0\n\
broken_flame\tdescription\t1\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=0.5\tVelZ=2.0\n";

/// Two of the five shipped particle materials, spelled as `Shaders.sys/effects.shader` spells
/// them: they differ in blend AND in alpha test, which is exactly what a single shared
/// material (the halo model) would lose.
const PARTICLE_SHADER: &str = "fire\n{\n{\nblendfunc src_alpha one\nclampmap textures.sys/fire.tga\nrgbGen vertex\n}\n}\n\
smoke\n{\n{\nblendfunc blend\nclampmap textures.sys/smoke.tga\nalphafunc gt0\nalphaGen vertex\n}\n}\n";

/// `box_origin` is the record matrix's translation, i.e. the corner of the editor's unit box.
/// The effect itself lands at `box_origin + (0.5, 0.5, 0.5)` — the box's centre, which is what
/// `sub_4385F0` computes (see `EffectPlacement::position`).
fn effect_placement(system: &str, box_origin: [f32; 3]) -> EffectPlacement {
    let mut world = identity();
    world.0[12] = box_origin[0];
    world.0[13] = box_origin[1];
    world.0[14] = box_origin[2];
    EffectPlacement {
        path: format!("root/general/floors/floor1/effect/{system}"),
        system: system.to_owned(),
        floor: Some(1),
        color: None,
        world,
    }
}

fn document_placing(placements: Vec<EffectPlacement>) -> LevelDocument {
    LevelDocument {
        shared_meshes: vec![],
        static_meshes: vec![],
        deferred_object_placements: vec![],
        effect_placements: placements,
        deferred_effect_placements: vec![],
        sound_placements: vec![],
        deferred_sound_placements: vec![],
        object_placements: vec![],
        basis: None,
        lightmap: None,
        sections: vec![],
        consumed: 0,
    }
}

/// A 1x1 opaque white uncompressed 32-bit TGA — the smallest thing `Assets::texture_rgba` will
/// decode, so a fixture can exercise material resolution without shipping a real sprite.
fn one_pixel_tga() -> Vec<u8> {
    let mut bytes = vec![0u8; 18];
    bytes[2] = 2;
    bytes[12] = 1;
    bytes[14] = 1;
    bytes[16] = 32;
    bytes[17] = 0x20;
    bytes.extend_from_slice(&[255, 255, 255, 255]);
    bytes
}

/// Lays out a game directory holding just the effect table, the effect shader and its two
/// sprite textures, in the overlay directories `Assets` indexes.
fn particle_fixture_assets(name: &str) -> Assets {
    let base = std::env::temp_dir().join(name);
    let scripts = base.join("Scripts/Effects");
    let shaders = base.join("Shaders.sys");
    let textures = base.join("textures.sys");
    std::fs::create_dir_all(&scripts).expect("create fixture scripts dir");
    std::fs::create_dir_all(&shaders).expect("create fixture shaders dir");
    std::fs::create_dir_all(&textures).expect("create fixture textures dir");
    std::fs::write(scripts.join("3DEffects.txt"), PARTICLE_TABLE).expect("write fixture table");
    std::fs::write(shaders.join("effects.shader"), PARTICLE_SHADER).expect("write fixture shader");
    for sprite in ["fire.tga", "smoke.tga"] {
        std::fs::write(textures.join(sprite), one_pixel_tga()).expect("write fixture sprite");
    }
    Assets::new(base)
}

/// The whole wiring in one pass: a placement resolves to a system, the system sits at the
/// placement's world position, and its material carries that material's OWN blend and alpha
/// test rather than one shared setting.
#[test]
fn placed_particle_systems_reach_the_loader_with_their_own_material() {
    let assets = particle_fixture_assets("kdr-particles-fixture");
    let document = document_placing(vec![
        effect_placement("small_flame", [1.0, 2.0, 3.0]),
        effect_placement("heavy_smoke_1", [-4.0, 5.0, 6.0]),
    ]);
    let mut diagnostics = BTreeSet::new();

    let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);

    let names: Vec<&str> = effects
        .particles
        .iter()
        .map(|placed| placed.system_name.as_str())
        .collect();
    assert_eq!(names, ["small_flame", "heavy_smoke_1"]);
    // Fire has no acceleration and its particles are all born at the effect's origin, so at the
    // level clock's own zero every sprite of it sits exactly on the placement -- which is the
    // CENTRE of the record's unit box, i.e. its translation plus (0.5, 0.5, 0.5).
    for sprite in effects.particles[0].system.sprites(0.0) {
        assert_eq!(sprite.position, [1.5, 2.5, 3.5]);
    }
    assert!(effects.particles[0].system.particle_count() > 0);

    let material = |placed: &PlacedParticles| &effects.particle_materials[placed.material];
    let fire = material(&effects.particles[0]);
    let smoke = material(&effects.particles[1]);
    assert_eq!(fire.name, "fire");
    assert_eq!(
        fire.blend,
        BlendMode::Blend {
            source: BlendFactor::SrcAlpha,
            destination: BlendFactor::One,
        }
    );
    assert_eq!(fire.alpha_test, None);
    assert_eq!(smoke.name, "smoke");
    assert_eq!(
        smoke.blend,
        BlendMode::Blend {
            source: BlendFactor::SrcAlpha,
            destination: BlendFactor::InvSrcAlpha,
        }
    );
    assert_eq!(smoke.alpha_test, Some(0.0), "`alphafunc gt0` on smoke only");
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
}

/// Two placements of the SAME system must not run in lockstep, and the same placement must
/// produce the same particles twice — the seed is the placement's index, deliberately, so a
/// capture is reproducible.
#[test]
fn two_placements_of_one_system_are_seeded_apart_but_each_is_reproducible() {
    let assets = particle_fixture_assets("kdr-particles-seed");
    let document = document_placing(vec![
        effect_placement("small_flame", [0.0, 0.0, 0.0]),
        effect_placement("small_flame", [0.0, 0.0, 0.0]),
    ]);
    let mut diagnostics = BTreeSet::new();

    let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);
    assert_eq!(effects.particles.len(), 2);
    // Same origin, same parameters, same clock: any difference is the seed alone.
    assert_ne!(
        effects.particles[0].system.sprites(0.5),
        effects.particles[1].system.sprites(0.5)
    );

    let again = load_effects(&assets, &document, 1.0, &mut BTreeSet::new());
    assert_eq!(effects.particles[0].system, again.particles[0].system);
    assert_eq!(effects.particles[1].system, again.particles[1].system);
}

/// `system.video.effectsquality` is the one knob every system's count scales by, so it has to
/// reach the constructor from the level loader rather than being defaulted here.
#[test]
fn the_effects_quality_setting_reaches_the_placed_systems() {
    let assets = particle_fixture_assets("kdr-particles-density");
    let document = document_placing(vec![effect_placement("small_flame", [0.0; 3])]);

    let full = load_effects(&assets, &document, 1.0, &mut BTreeSet::new());
    let half = load_effects(&assets, &document, 0.5, &mut BTreeSet::new());

    assert_eq!(full.particles[0].system.particle_count(), 60);
    assert_eq!(half.particles[0].system.particle_count(), 35);
}

/// A row of a modelled class whose parameters do not parse is broken DATA, and is reported as
/// such instead of being dropped silently or counted as "not implemented".
#[test]
fn a_particle_row_missing_parameters_is_reported_rather_than_dropped_silently() {
    let assets = particle_fixture_assets("kdr-particles-broken-row");
    let document = document_placing(vec![effect_placement("broken_flame", [0.0; 3])]);
    let mut diagnostics = BTreeSet::new();

    let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);

    assert!(effects.particles.is_empty());
    assert!(
        diagnostics
            .iter()
            .any(|message| message.contains("broken_flame") && message.contains("parameters")),
        "{diagnostics:?}"
    );
}

/// The gap report is what tells us how much of the corpus still does not reach the screen. A
/// system this loader now builds must leave it; `light(...)` — which feeds character blob
/// shadows, not sprites — must stay in it.
#[test]
fn implemented_systems_leave_the_not_drawn_report_and_lights_stay_in_it() {
    let assets = particle_fixture_assets("kdr-particles-report");
    let document = document_placing(vec![
        effect_placement("small_flame", [0.0; 3]),
        effect_placement("light(128,7)", [1.0; 3]),
        effect_placement("light(128,7)", [2.0; 3]),
        effect_placement("blood_splash", [3.0; 3]),
    ]);
    let mut diagnostics = BTreeSet::new();

    let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);

    assert_eq!(effects.particles.len(), 1);
    let report = diagnostics
        .iter()
        .find(|message| message.contains("not drawn"))
        .expect("the gap report is still emitted");
    assert!(
        report.starts_with("3 effect placement(s) in 2 system(s) not drawn:"),
        "{report}"
    );
    assert!(report.contains("\"light(128,7)\": 2"), "{report}");
    assert!(report.contains("\"blood_splash\": 1"), "{report}");
    assert!(
        !report.contains("small_flame"),
        "a system the port now draws must leave the report: {report}"
    );
}

/// Filtering by system NAME is only correct because a name resolves the same way everywhere;
/// this pins the rule the report depends on.
#[test]
fn undrawn_systems_drop_only_the_names_that_were_actually_built() {
    let table = EffectTable::parse(PARTICLE_TABLE);
    let document = document_placing(vec![effect_placement("firefly", [0.0; 3])]);
    let built = collect_particle_systems(&document, &table, 1.0, &mut BTreeSet::new());
    let particles = vec![PlacedParticles {
        system_name: built[0].0.clone(),
        system: built[0].2.clone(),
        material: 0,
    }];
    let unresolved = BTreeMap::from([
        ("firefly".to_owned(), 2),
        ("light(128,7)".to_owned(), 15),
        ("small_flame".to_owned(), 1),
    ]);

    let remaining = undrawn_effect_systems(unresolved, &particles);

    assert_eq!(
        remaining,
        BTreeMap::from([
            ("light(128,7)".to_owned(), 15),
            ("small_flame".to_owned(), 1)
        ]),
        "only the built system leaves the report"
    );
}

/// A level that places effects but ships no effect table must load anyway, saying so.
#[test]
fn a_missing_effect_table_is_reported_and_leaves_the_level_loadable() {
    let assets = Assets::new(std::env::temp_dir().join("kdr-particles-no-table"));
    let document = document_placing(vec![effect_placement("small_flame", [0.0; 3])]);
    let mut diagnostics = BTreeSet::new();

    let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);

    assert!(effects.particles.is_empty());
    assert!(effects.halos.is_empty());
    assert!(
        diagnostics
            .iter()
            .any(|message| message.starts_with("no effects:")),
        "{diagnostics:?}"
    );
}

/// `R8`, новая игра: реестр, оставленный ПРЕДЫДУЩЕЙ партией, стирается целиком —
/// `sub_50E530(0)` при пустом списке точек входа. Держатель после `drop` предыдущей сцены
/// отдаёт новой загрузке именно его.
///
/// Слоты, в которых села партия этой загрузки.
fn squad_slots(scene: &GameScene) -> Vec<Option<usize>> {
    scene
        .squad()
        .members
        .iter()
        .map(|member| member.body)
        .collect()
}

/// ⛔ **Мутация:** убрать стёрку новой игры из [`level_enter_sweep`] — прежняя партия
/// останется в реестре: счётчик вырастет, а отряд новой игры сядет ПОСЛЕ неё, в чужие слоты.
#[test]
fn a_new_game_starts_from_a_wiped_registry() {
    let Some(first) = real_h_house() else {
        return;
    };
    let occupied_before = first.entities().occupied();
    let slots_before = squad_slots(&first);
    drop(first);
    // Держатель теперь несёт реестр первой партии ([`super::entities::absorb`]).
    let Some(second) = real_level("h_house") else {
        return;
    };
    assert_eq!(
        second.entities().occupied(),
        occupied_before,
        "новая игра стартует с пустым реестром: население той же карты даёт ту же численность, \
             прежняя партия обязана быть стёрта"
    );
    assert_eq!(
        squad_slots(&second),
        slots_before,
        "отряд новой игры садится в те же слоты, что и первая партия: реестр был чист"
    );
}

/// Сетка из клеток, выложенных в один ряд с шагом 10 по `X`, по одному свойству на клетку:
/// `cells[i]` — пара «имя зоны расстановки, маска меток точки входа». Пустое имя — клетка вне
/// всяких зон, `0` — клетка вне всяких точек входа.
///
/// Существует ради трёх проверок приезда ниже: у всех трёх сетка отличалась только этой парой
/// на клетку, а выложены они были тремя копиями одного кода на ~130 строк. Никаких флагов у
/// помощника нет намеренно — как только понадобится четвёртый режим, честнее написать сетку
/// руками, чем наращивать здесь ветки.
fn straight_grid_of(level: &str, cells: &[(&str, u32)]) -> Grid {
    Grid {
        level: level.to_owned(),
        width: cells.len(),
        height: 1,
        hex_size: 1.0,
        hexes: (0..cells.len())
            .map(|index| Hex {
                center: [index as f32 * 10.0, 0.0, 0.0],
                costs: [100; 6],
                property: Some(index),
            })
            .collect(),
        properties: cells
            .iter()
            .map(|&(region_name, joint)| HexProperty {
                region_name: region_name.to_owned(),
                joint,
                ..HexProperty::default()
            })
            .collect(),
    }
}

/// Приезд отряда из ОДНОГО бойца на точку входа `point` — без камеры и без генератора прежней
/// карты, то есть ровно то, что нужно проверке, а не полноценный переход.
fn arriving_single_member(point: u8) -> Incoming {
    Incoming {
        squad: Squad {
            members: vec![crate::logic::squad::SquadMember {
                person: "player".to_owned(),
                label: "lbl".to_owned(),
                items: Vec::new(),
                gait: movepoints::Gait::Walk,
                stance: movepoints::Stance::SimpleStand,
                // Номер тела приехавшему раздаёт посадка той карты, на которую он едет
                // (`seat_bodies`), — здесь его знать неоткуда.
                body: None,
            }],
        },
        landing_point: Some(point),
        camera_pose: None,
        rng: None,
        maps: None,
        purse: None,
        handbook: None,
    }
}

/// Forces the exact scenario the shipped corpus never happens to exercise (measured directly,
/// `tests/logic_squad.rs`'s `a_landing_squad_never_shares_a_hex_with_the_destinations_own_...`
/// doc comment: zero organic collisions across all 87 real transitions): an arriving squad's
/// crossing hex is ALSO the one hex `h_house.txt`'s own ordinary `bartolomiu` entry (phase
/// `0.1.2.3`, zone `bartolomiu`, quantity 1, real shipped data -- not invented) claims. Uses
/// `h_house`'s REAL spawn table (`level_name = "h_house"`, so that row loads from disk exactly
/// as shipped) against a HAND-BUILT two-hex [`Grid`] whose hex 0 carries
/// `region_name = "bartolomiu"` (so the spawn pass claims it) AND `joint = 0x1` (so it is ALSO
/// crossing point 1's first hex), with hex 1 as the crossing patch's only other member. This
/// directly tests `load_population`'s own private wiring -- the squad landing and the spawn
/// pass sharing ONE `Occupancy`, the squad drawing from it first -- which no end-to-end test
/// using only real shipped grids can reach, since none of them happen to put an ordinary body
/// on a real crossing hex.
///
/// The zone used to be `loris1`, whose row has an EMPTY phase cell: that row is `spawnz`'s
/// alone and a level load never places it (`load_population`'s own doc), so at phase 0 hex 0
/// stayed free and there was nothing for the squad to collide with.
///
/// **U4 перевернул НАПРАВЛЕНИЕ вытеснения, не саму проверку.** Раньше здесь стояло
/// «`bartolomiu` берёт клетку 0, боец вытеснен на клетку 1». Оригинал делает наоборот
/// (`[ДИЗ]` `sub_54DD60`: событие пересадки отряда уходит на шину по `0x54E267`, расстановка
/// зовётся только по `0x54E294` — разбор в доке [`load_population`]), поэтому клетку 0 может
/// взять приехавший боец. У `bartolomiu` эта клетка — ЕДИНСТВЕННАЯ в его зоне на этой
/// выдуманной сетке, так что вытесняться ему некуда и он не встаёт вовсе.
///
/// **U5 сделал клетку бойца ЖРЕБИЕМ** (`[ДИЗ 0x51096F]`: обработчик пересадки зовёт тот же
/// слот 8, что и обычная расстановка), поэтому «боец всегда на клетке 0» больше не верно:
/// участок точки входа тут из двух клеток, и жребий даёт то одну, то другую. Проверка гоняет
/// набор зёрен и разбирает ОБА исхода:
///
/// | клетка бойца | что обязано быть с `bartolomiu` |
/// |---|---|
/// | 0 | зона занята целиком — тело не встаёт ВООБЩЕ, в списке ровно один боец |
/// | 1 | клетка 0 свободна — тело встаёт на неё, в списке двое |
///
/// И оба исхода обязаны РЕАЛЬНО встретиться: иначе проверка молча выродилась бы в одну ветку.
///
/// **Что эта проверка сторожит ЕДИНОЛИЧНО** — верхнюю строку таблицы: обычное тело, чья зона
/// целиком занята отрядом, не садится ВООБЩЕ, а не садится куда-нибудь ещё. Общий запрет «два
/// тела не на одной клетке» с 2026-08-22 сильнее сторожит соседка
/// [`the_arriving_squad_claims_its_hexes_before_the_load_pass_places_anybody`].
#[test]
fn an_ordinary_body_does_not_seat_at_all_when_the_squad_took_its_zones_only_hex() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let assets = Assets::new(base);

    // Клетка 0: и зона `bartolomiu`, и клетка участка точки входа 1. Клетка 1: только участок.
    let grid = straight_grid_of("h_house", &[("bartolomiu", 0x1), ("", 0x1)]);
    let incoming = arriving_single_member(1);

    let seeds: [u32; 8] = [
        level_population_seed("h_house"),
        1,
        2,
        3,
        0xC0FF_EE42,
        0x1234_5678,
        0xDEAD_BEEF,
        0x5CAB_C100,
    ];
    let mut squad_took_the_contested_hex = 0usize;
    let mut squad_took_the_spare_hex = 0usize;
    for seed in seeds {
        let mut diagnostics = BTreeSet::new();
        let mut rng = Lehmer::new(seed);
        let assembly = load_population(
            &assets,
            "h_house",
            &grid,
            0,
            Some(&incoming),
            None,
            &SystemConfig::default(),
            None,
            &mut rng,
            &mut diagnostics,
            // `R8`: тела отряда в этих сборках выдуманные (`body: None`) — живой реестр
            // им ничего не даёт, пустой достаточно.
            &registry::Registry::new(),
            &mut crate::logic::kills::Kills::new(),
            // U7: у тестовых сборок полосы нет — счёт 0, приёмник no-op.
            0,
            &mut ignore_load_progress,
        );

        assert_eq!(
            assembly.placements[0].team,
            crate::logic::squad::PLAYER_TEAM,
            "seed {seed:#x}: приехавшее тело обязано идти первым в списке"
        );
        let squad_hex = assembly.placements[0].hex;
        assert!(
            squad_hex == 0 || squad_hex == 1,
            "seed {seed:#x}: боец обязан сесть на клетку участка точки входа, а он на \
                 {squad_hex}"
        );
        let others: Vec<&PopulationPlacement> = assembly
            .placements
            .iter()
            .filter(|placement| placement.team != crate::logic::squad::PLAYER_TEAM)
            .collect();
        if squad_hex == 0 {
            squad_took_the_contested_hex += 1;
            assert!(
                others.is_empty(),
                "seed {seed:#x}: клетка 0 — единственная в зоне `bartolomiu` на этой сетке, и \
                     её взял приехавший боец, значит тело не встаёт вовсе; встало: {:?} \
                     ({diagnostics:?})",
                others.iter().map(|body| &body.sys_name).collect::<Vec<_>>()
            );
        } else {
            squad_took_the_spare_hex += 1;
            assert_eq!(
                others.len(),
                1,
                "seed {seed:#x}: боец сел на запасную клетку 1, клетка 0 свободна — \
                     `bartolomiu` обязан встать: {diagnostics:?}"
            );
            assert_eq!(
                others[0].hex, 0,
                "seed {seed:#x}: `bartolomiu` обязан встать на единственную клетку своей зоны"
            );
        }
        assert_eq!(
            assembly.characters.len(),
            assembly.placements.len(),
            "seed {seed:#x}: список тел и список размещений обязаны совпадать по длине"
        );
    }
    assert!(
        squad_took_the_contested_hex > 0,
        "ни на одном зерне боец не взял спорную клетку — ветка «тело не встаёт вовсе», ради \
             которой проверка и существует, ни разу не исполнилась"
    );
    assert!(
        squad_took_the_spare_hex > 0,
        "боец на всех зёрнах взял одну и ту же клетку — это не жребий"
    );
}

/// **U4: приехавший отряд садится ПЕРВЫМ, расстановка населения — вокруг него.**
///
/// `[ДИЗ]` `sub_54DD60`, проход расстановки уровня:
///
/// ```asm
/// 0x0054e267  push 1                       ; событие 1 — UsualLevelEnter, пересадка отряда
/// 0x0054e274  call 0x50f660                ; разослать по шине
/// 0x0054e294  call 0x549bc0                ; и ТОЛЬКО ТЕПЕРЬ расстановка населения
/// ```
///
/// Событие 1 уходит на шину РАНЬШЕ, чем зовётся `sub_549BC0`. Адреса выше — от `sub_54DD60`;
/// про сам обработчик события 1 говорит его собственный адрес:
///
/// `[ДИЗ 0x5107C0…0x510A1E]` обработчик события 1 (`UsualLevelEnter`, слот 1): ни одного
/// создания сущности — бойцов высаживают из техники, удаляют роботов и чужих, каждому
/// оставшемуся выбирают клетку и угол и ставят на сетку. Разбор —
/// `docs/audit/recon-level-load-tree.md`, строка `0x5107C0`.
///
/// `[ВЫВ]` ⇒ клетки точки входа достаются отряду до того, как население вообще начинает
/// выбирать себе места.
///
/// **Что здесь наблюдаемо.** Сетка собрана так, что зона расстановки и участок точки входа
/// ПЕРЕСЕКАЮТСЯ ровно в одной клетке:
///
/// | клетка | зона `bartolomiu` | точка входа 1 |
/// |---|---|---|
/// | 0 | да | **да — и это ВСЯ точка входа** |
/// | 1 | нет | нет (запасная сетки) |
/// | 2 | да | нет (запасная зоны) |
///
/// Отряд из одного бойца. При новом порядке он берёт клетку 0 ВСЕГДА, а `bartolomiu`
/// вытесняется на клетку 2. При старом порядке `bartolomiu` тянет жребий из {0, 2}
/// ([`crate::logic::spawn_runtime`]'s `draw_free_hex`) и на части зёрен занимает клетку 0
/// первым, после чего боец уходит на запасной путь [`crate::logic::squad::land`] и садится на
/// клетку 1. Поэтому проверка гоняет НЕСКОЛЬКО зёрен: на одном зерне разница между порядками
/// может не проявиться.
///
/// **Почему участок точки входа тут ровно из ОДНОЙ клетки.** С `U5` клетку бойцу выбирает
/// жребий (`[ДИЗ 0x51096F]`), и на участке из двух клеток «боец на клетке 0» перестало быть
/// наблюдаемым — он мог бы уйти на вторую клетку сам, без всякого вытеснения. На участке из
/// одной клетки жребий не бросается вовсе (`Lehmer::next_below(1)` возвращает `0`, не трогая
/// поток), и утверждение снова однозначно: **боец не на клетке 0 ⇒ её кто-то занял раньше
/// него**.
///
/// Строка `bartolomiu` (фаза `0.1.2.3`, зона `bartolomiu`, количество 1) — настоящая, из
/// шипнутого `Scripts/Spawn/h_house.txt`; выдумана здесь только сетка, ровно как у соседа
/// [`an_ordinary_body_does_not_seat_at_all_when_the_squad_took_its_zones_only_hex`],
/// потому что ни один шипнутый уровень не кладёт обычное тело на клетку точки входа.
///
/// **Почему проверка лежит здесь, а не в `crates/kdgame/tests/`.** Приезд собирается только
/// через [`Incoming`] и [`GameScene::load_arriving`], а обе вещи закрыты внутри модуля.
/// Открывать их наружу ради теста — правка чужой границы, поэтому все проверки приезда живут в
/// этом тестовом модуле; следующая, `a_traders_stock_still_belongs_to_the_trader_when_a_squad_
/// arrives`, здесь по той же причине.
#[test]
fn the_arriving_squad_claims_its_hexes_before_the_load_pass_places_anybody() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let assets = Assets::new(base);

    let grid = straight_grid_of(
        "h_house",
        &[
            // Клетка 0: и зона расстановки, и ВЕСЬ участок точки входа — единственная спорная
            // клетка сетки.
            ("bartolomiu", 0x1),
            // Клетка 1: ни зона, ни участок. Запасной путь `squad::land` привёл бы бойца
            // именно сюда, если бы клетку 0 у него отобрали (см. док).
            ("", 0),
            // Клетка 2: только зона — запасная для населения.
            ("bartolomiu", 0),
        ],
    );
    let incoming = arriving_single_member(1);

    // Восемь зёрен, а не одно: старый порядок расходится с новым только на тех, где жребий
    // зоны выпадает на клетку 0 первым.
    let seeds: [u32; 8] = [
        level_population_seed("h_house"),
        1,
        2,
        3,
        0xC0FF_EE42,
        0x1234_5678,
        0xDEAD_BEEF,
        0x5CAB_C100,
    ];
    for seed in seeds {
        let mut diagnostics = BTreeSet::new();
        let mut rng = Lehmer::new(seed);
        let assembly = load_population(
            &assets,
            "h_house",
            &grid,
            0,
            Some(&incoming),
            None,
            &SystemConfig::default(),
            None,
            &mut rng,
            &mut diagnostics,
            // `R8`: тела отряда в этих сборках выдуманные (`body: None`) — живой реестр
            // им ничего не даёт, пустой достаточно.
            &registry::Registry::new(),
            &mut crate::logic::kills::Kills::new(),
            // U7: у тестовых сборок полосы нет — счёт 0, приёмник no-op.
            0,
            &mut ignore_load_progress,
        );

        assert_eq!(
            assembly.placements.len(),
            2,
            "seed {seed:#x}: боец отряда и `bartolomiu` обязаны встать оба: {diagnostics:?}"
        );
        let squad_hexes: BTreeSet<usize> = assembly
            .placements
            .iter()
            .filter(|placement| placement.team == crate::logic::squad::PLAYER_TEAM)
            .map(|placement| placement.hex)
            .collect();
        assert_eq!(
            squad_hexes,
            BTreeSet::from([0]),
            "seed {seed:#x}: участок точки входа тут из ОДНОЙ клетки, жребий на нём не \
                 бросается, поэтому боец обязан взять клетку 0 при ЛЮБОМ зерне -- если он \
                 оказался на клетке 1, значит расстановка населения успела занять клетку 0 раньше \
                 него, то есть прошла первой"
        );
        for placement in &assembly.placements {
            if placement.team == crate::logic::squad::PLAYER_TEAM {
                continue;
            }
            assert!(
                !squad_hexes.contains(&placement.hex),
                "seed {seed:#x}: тело из таблицы расстановки ({}) село на клетку отряда {}",
                placement.sys_name,
                placement.hex
            );
        }
        // Порядок в итоговом списке: приехавшие тела существовали ДО прохода расстановки, и в
        // списке идут первыми.
        assert_eq!(
            assembly.placements[0].team,
            crate::logic::squad::PLAYER_TEAM,
            "seed {seed:#x}: приехавшее тело обязано идти первым в списке"
        );
    }
}

/// **U4: товар торговца остаётся у ТОГО ЖЕ торговца, когда карту грузят с приездом отряда.**
///
/// Самое хрупкое место правки порядка. Накопитель [`PopulationAssembly::trader_stock`] — это
/// отображение «НОМЕР тела в итоговом списке → товар», а приехавший отряд встаёт в начало
/// списка (`[ДИЗ]` `sub_54DD60`: `0x54E267` против `0x54E294`, разбор в доке
/// [`load_population`]) и сдвигает номера всего населения. Без пересчёта ключей товар уехал бы
/// соседу по номеру — и ни одна существующая проверка этого бы не увидела: `logic_trade_screen`
/// грузит карту БЕЗ приезда, а
/// [`the_arriving_squad_claims_its_hexes_before_the_load_pass_places_anybody`] собирает приезд,
/// но торговцев на его сетке нет вовсе.
///
/// `[ДАН]` строки настоящие, из шипнутого `Scripts/Spawn/china_town.txt`: `homeless`
/// (секция `people`, фаза `0.1.2.3`, зона `homeless`, количество 1) и `doshi` (секция
/// `traders`, фаза `0.1.2.3`, зона `doshi`, количество 1). Выдумана только сетка — ровно как у
/// двух соседних проверок приезда, потому что на настоящей `china_town.grid` клетки зон и
/// клетки точки входа не пересекаются и список тел не сжать до трёх.
///
/// **Почему проверка лежит здесь, а не в `crates/kdgame/tests/`** — по той же причине, что и
/// обе соседние: приезд собирается через закрытые внутри модуля [`Incoming`] и
/// [`GameScene::load_arriving`], а открывать их наружу ради теста — правка чужой границы.
///
/// Ожидаемый список: `[боец отряда, homeless, doshi]`. Порядок населения — тот, что дал `U3`
/// (техника → люди → торговцы), так что торговец в списке ПОСЛЕДНИЙ, и его номер сдвигается
/// приездом ровно на длину отряда. Мутация, которую проверка ловит: снять пересчёт ключей и
/// оставить номера прохода расстановки — тогда ключ укажет на `homeless`.
#[test]
fn a_traders_stock_still_belongs_to_the_trader_when_a_squad_arrives() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let assets = Assets::new(base);

    let grid = straight_grid_of(
        "china_town",
        &[
            // Клетка 0: только участок точки входа 1 — сюда садится приехавший боец.
            ("", 0x1),
            // Клетка 1: зона обычного человека.
            ("homeless", 0),
            // Клетка 2: зона торговца.
            ("doshi", 0),
        ],
    );
    let incoming = arriving_single_member(1);
    let mut diagnostics = BTreeSet::new();
    let mut rng = Lehmer::new(level_population_seed("china_town"));
    let assembly = load_population(
        &assets,
        "china_town",
        &grid,
        0,
        Some(&incoming),
        None,
        &SystemConfig::default(),
        None,
        &mut rng,
        &mut diagnostics,
        &registry::Registry::new(),
        &mut crate::logic::kills::Kills::new(),
        // U7: у тестовой сборки полосы нет — счёт 0, приёмник no-op.
        0,
        &mut ignore_load_progress,
    );

    let roster: Vec<(&str, Section)> = assembly
        .placements
        .iter()
        .map(|placement| (placement.sys_name.as_str(), placement.section))
        .collect();
    assert_eq!(
        roster,
        vec![
            ("player", Section::People),
            ("homeless", Section::People),
            ("doshi", Section::Traders),
        ],
        "приехавший боец первым, за ним население в порядке `U3`: {diagnostics:?}"
    );

    // Проверка не должна быть пустой: у `doshi` обязан быть настоящий товар из `traders.txt`,
    // иначе утверждение ниже прошло бы на пустом накопителе.
    assert_eq!(
        assembly.trader_stock.len(),
        1,
        "на сетке ровно один торговец, значит и запись о товаре ровно одна: {:?}",
        assembly.trader_stock.keys().collect::<Vec<_>>()
    );
    let (&index, stock) = assembly
        .trader_stock
        .iter()
        .next()
        .expect("запись о товаре только что посчитана");
    assert!(
        !stock.is_empty(),
        "у `doshi` в `traders.txt` есть колонка с товаром — пустой товар сделал бы проверку \
             пустой"
    );
    // `.get`, а не индексация: при плохом номере индексация упала бы по выходу за границу и
    // съела подробное сообщение ниже.
    let owner = assembly.placements.get(index).unwrap_or_else(|| {
        panic!(
            "ключ товара {index} вообще вне списка из {} тел -- приезд отряда сдвинул номера, \
                 а ключи накопителя остались от прохода расстановки",
            assembly.placements.len()
        )
    });
    assert_eq!(
        (owner.sys_name.as_str(), owner.section),
        ("doshi", Section::Traders),
        "товар обязан принадлежать самому торговцу, а не соседу по номеру: ключ {index} \
             указывает на {:?}. Такое расхождение значит, что приезд отряда сдвинул номера тел, а \
             ключи накопителя остались от прохода расстановки",
        owner.sys_name
    );
}

/// A `tech.txt` body never draws a prop -- but that is this port's decision, not something the
/// data shape prevents: `PlacedCharacter` carries all seven equipment slots whatever section it
/// came from. No shipped table arms a vehicle (measured: 0 of 194 tech bodies), so the only way
/// to check the branch is to build such a body by hand, exactly as a mod could.
///
/// Mutation this catches: dropping the `ignored_vehicle_item_slots` diagnostic (back to
/// silently ignoring the items), or having it report nothing.
#[test]
fn an_armed_tech_body_still_draws_no_prop_but_says_so() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let assets = Assets::new(base);
    let people = PeopleTables::load(&assets).expect("people.txt + tech.txt");
    let shader_bytes = assets
        .environment_shader_bytes(UNITS_SHADER_PATH)
        .expect("units.shader");
    let units_shader = ShaderFile::parse_bytes(&shader_bytes).expect("units.shader parses");
    // A real shipped tech identity (`h_house` places two of these), handed the loadout a
    // modded spawn row could give it.
    let placed = PlacedCharacter {
        person: "armored_vechicle".to_owned(),
        section: Section::Vehicles,
        hex: 0,
        position: [1.0, 2.0, 3.0],
        facing_degrees: -270.0,
        team: "army".to_owned(),
        label: "lbl".to_owned(),
        zone: String::new(),
        record: 7,
        items: vec![
            ("hands", vec!["pistol_9mm".to_owned()]),
            ("body", Vec::new()),
        ],
    };
    let mut kinds = Vec::new();
    let mut kind_cache = BTreeMap::new();
    let mut clip_caches = ClipCaches {
        pools: BTreeMap::new(),
        clips: BTreeMap::new(),
        species: BTreeMap::new(),
    };
    let mut rng = Lehmer::new(1);
    let mut characters = Vec::new();
    let mut walk_speed = None;
    let mut diagnostics = BTreeSet::new();
    let drawn = resolve_vehicle_body(
        &assets,
        &units_shader,
        &people,
        &placed,
        &mut kinds,
        &mut kind_cache,
        &mut clip_caches,
        &mut rng,
        &mut characters,
        &mut walk_speed,
        crate::model::pose::DEFAULT_ANISPEED,
        &mut diagnostics,
    );
    assert!(drawn, "the body itself must still render: {diagnostics:?}");
    assert_eq!(characters.len(), 1);
    assert_eq!(
        characters[0].held_kind, None,
        "a tech body has no prop path at all, armed or not"
    );
    // A vehicle's `Walk` cell is resolved and measured now. Before this it was
    // deliberately left empty, and every drone of a live run reported "no measurable
    // root-motion speed" and never moved.
    assert!(
        !characters[0].walk_clip_pool.is_empty(),
        "the vehicle's own Walk cell must resolve: {diagnostics:?}"
    );
    let speed = walk_speed.expect("a measurable walking speed");
    assert!(speed > 0.0, "root motion measured {speed}");
    assert!(
        diagnostics
            .iter()
            .any(|line| line.contains("armored_vechicle")
                && line.contains("\"hands\"")
                && line.contains("not drawn")),
        "the ignored `hands` item must be diagnosed, not silently dropped: {diagnostics:?}"
    );
    assert_eq!(
        ignored_vehicle_item_slots(&placed),
        ["hands"],
        "only the slots that actually carry something are reported"
    );
}

/// `sub_446FC0`/`sub_447200` stop consuming a clip cell after NINE clips have loaded
/// (`while (… && v4 < 9)`, `v4` counting only non-null resource handles) --
/// [`MAX_CLIPS_PER_CELL`]. No shipped cell is that wide (the widest is 8), so the only way to
/// exercise the bound is to hand the resolver a cell that is: twelve references to one REAL
/// shipped clip, which the per-clip cache makes twelve distinct pool entries, not one.
#[test]
fn a_clip_cell_stops_at_nine_loaded_clips() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let assets = Assets::new(base);
    let references: Vec<String> = std::iter::repeat_n("f_st_stay_01".to_owned(), 12).collect();
    let mut caches = ClipCaches {
        pools: BTreeMap::new(),
        clips: BTreeMap::new(),
        species: BTreeMap::new(),
    };
    let mut diagnostics = BTreeSet::new();
    let pool = resolve_clip_pool(
        &assets,
        "test\0cap".to_owned(),
        &references,
        clip_logical_path,
        &mut caches,
        &mut diagnostics,
    );
    assert!(
        diagnostics.is_empty(),
        "f_st_stay_01 is a real shipped clip: {diagnostics:?}"
    );
    assert_eq!(
        pool.len(),
        MAX_CLIPS_PER_CELL,
        "a 12-clip cell must yield the original's nine, not all twelve"
    );
}

/// Вето, которое переносом позы гасить НЕЛЬЗЯ: `sub_514A70` («может ли это тело бежать»)
/// молча заменяет бег шагом персонально бойцу, которому бежать не дают — и на десериализации
/// тоже. Единственный законный способ погасить бег; если правка «поза переезжает» его обходит,
/// вето превращается в ничто.
///
/// Тела в скафандре отряд в шипнутых данных не носит, поэтому случай строится руками — ровно
/// как это делает соседний тест про занятый гекс: настоящая `h_house.txt`, ручная сетка из
/// двух гексов, и отрядный боец, которому в слот `body` положен шипнутый скафандровый набор
/// `armor_5` (`armor (mars_dril_m2)`, `suit = scuba` — `movepoints::SCUBA_SUIT`'s own doc).
#[test]
fn the_run_veto_still_walks_a_carried_body_that_may_not_run() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let assets = Assets::new(base);
    let grid = Grid {
        level: "h_house".to_owned(),
        width: 2,
        height: 1,
        hex_size: 1.0,
        hexes: vec![
            Hex {
                center: [0.0, 0.0, 0.0],
                costs: [100; 6],
                property: Some(0),
            },
            Hex {
                center: [10.0, 0.0, 0.0],
                costs: [100; 6],
                property: Some(0),
            },
        ],
        properties: vec![HexProperty {
            joint: 0x1,
            ..HexProperty::default()
        }],
    };
    let member = |items: Vec<(&'static str, Vec<String>)>| crate::logic::squad::SquadMember {
        person: "player".to_owned(),
        label: "lbl".to_owned(),
        items,
        // Приезжает БЕГУЩИМ — то самое, что вето обязано погасить.
        gait: movepoints::Gait::Run,
        stance: movepoints::Stance::SimpleStand,
        body: None,
    };
    let arrive = |items: Vec<(&'static str, Vec<String>)>| {
        let incoming = Incoming {
            squad: Squad {
                members: vec![member(items)],
            },
            landing_point: Some(1),
            camera_pose: None,
            rng: None,
            maps: None,
            purse: None,
            handbook: None,
        };
        let mut diagnostics = BTreeSet::new();
        let mut rng = Lehmer::new(level_population_seed("h_house"));
        let assembly = load_population(
            &assets,
            "h_house",
            &grid,
            0,
            Some(&incoming),
            None,
            &SystemConfig::default(),
            None,
            &mut rng,
            &mut diagnostics,
            // `R8`: тела отряда в этих сборках выдуманные (`body: None`) — живой реестр
            // им ничего не даёт, пустой достаточно.
            &registry::Registry::new(),
            &mut crate::logic::kills::Kills::new(),
            // U7: у тестовых сборок полосы нет — счёт 0, приёмник no-op.
            0,
            &mut ignore_load_progress,
        );
        let landed = assembly
            .placements
            .iter()
            .position(|placement| {
                placement.team == squad::PLAYER_TEAM && placement.section == Section::People
            })
            .expect("the carried squad member must be placed");
        let placement = &assembly.placements[landed];
        (placement.wears_scuba, placement.can_run, placement.gait)
    };

    // Обе стороны границы. Без скафандра бег доезжает...
    assert_eq!(
        arrive(Vec::new()),
        (false, true, movepoints::Gait::Run),
        "боец без скафандра обязан приехать бегущим -- иначе тест ниже проходил бы даром"
    );
    // ...а в скафандре `sub_514A70` его молча заменяет шагом.
    assert_eq!(
        arrive(vec![("body", vec!["armor_5".to_owned()])]),
        (true, false, movepoints::Gait::Walk),
        "`sub_514A70` обязано пережить переезд позы: скафандру бег запрещён, и отказ здесь -- \
             ЗАМЕНА бега шагом, а не отказ записать поле"
    );
}

/// `-give <sys_name>` swaps every ALREADY-armed body's held item for the one named, and
/// touches nothing else -- `h_house` is a real corpus fact worth pinning down first
/// (`examples/dump_hold.rs -- h_house`): **6** of the 15 `People` bodies a phase-0 load seats
/// hold something (`player`'s `amc4_normal` plus the five controllers' `(~ …)` picks), and 9
/// hold nothing at all. `-give mag31` must collapse the 6 down to exactly ONE held prop kind
/// while leaving the same 9 empty-handed -- proving both halves of the flag's contract (armed
/// bodies swap, unarmed bodies don't) against real data, not a hand-built fixture. `mag31`
/// itself is real too: `weapons.txt`'s own `sys_name`, the item `mag31_normal`'s script
/// instantiates (`hold`'s own module doc).
///
/// **Was 17 armed of 26 People before 2026-08-18**, when the loader still ran a second spawn
/// pass at `phase == -1` and seated `h_house`'s empty-phase rows too. The 11 that went away are
/// exactly the armed script-only bodies: `loris` (1), `specops_1/2/3` (1 each) and the two
/// `specops` rows (`ceil(4*0.8) = 4` and `ceil(3*0.8) = 3`). None of them belongs on the map
/// before `first_scene_act` runs -- see `load_population`'s own doc.
#[test]
fn give_collapses_every_armed_bodys_prop_kind_and_leaves_unarmed_bodies_untouched() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let held_kinds = |assets: Rc<Assets>, give: Option<&str>| -> Vec<Option<usize>> {
        let scene = GameScene::load_debug(
            assets,
            "h_house",
            &DebugOptions {
                give: give.map(str::to_owned),
                ..DebugOptions::default()
            },
            &SystemConfig::default(),
        )
        .expect("h_house must load");
        scene
            .prepared()
            .characters
            .iter()
            .map(|character| character.held_kind)
            .collect()
    };

    // NOTE: `before`/`after` cover EVERY drawn body (`prepared().characters`), People and
    // `Section::Vehicles` tech alike (`h_house` places 2 patrol drones at phase 0) -- vehicles
    // never resolve a `held_kind` at all (`resolve_vehicle_body`'s own `held_kind: None` push),
    // so they land in "unarmed" below alongside the 9 empty-handed People bodies
    // `dump_hold.rs` reports; the 6-armed figure is People-only either way, since only
    // `Section::People` ever reaches [`hold::held_item`].
    let before = held_kinds(Rc::new(Assets::new(base.clone())), None);
    let armed_before = before.iter().filter(|kind| kind.is_some()).count();
    let unarmed_before = before.iter().filter(|kind| kind.is_none()).count();
    let distinct_before: std::collections::BTreeSet<usize> =
        before.iter().filter_map(|kind| *kind).collect();
    assert_eq!(armed_before, 6, "h_house's own armed-body count moved");
    assert!(
        distinct_before.len() > 1,
        "h_house must arm its population with more than one distinct prop kind, or `-give` \
             collapsing it to one proves nothing: {distinct_before:?}"
    );

    let after = held_kinds(Rc::new(Assets::new(base)), Some("mag31"));
    assert_eq!(
        after.len(),
        before.len(),
        "-give must not add or remove bodies"
    );
    let armed_after = after.iter().filter(|kind| kind.is_some()).count();
    let unarmed_after = after.iter().filter(|kind| kind.is_none()).count();
    assert_eq!(armed_after, armed_before, "-give must not unarm anybody");
    assert_eq!(
        unarmed_after, unarmed_before,
        "-give must not arm a previously empty-handed body"
    );
    for (index, (was, is)) in before.iter().zip(after.iter()).enumerate() {
        assert_eq!(
            was.is_some(),
            is.is_some(),
            "body {index}: -give changed whether this body is armed at all"
        );
    }
    let distinct_after: std::collections::BTreeSet<usize> =
        after.iter().filter_map(|kind| *kind).collect();
    assert_eq!(
        distinct_after.len(),
        1,
        "-give mag31 must leave every armed body holding the SAME one prop kind: {distinct_after:?}"
    );
}

/// An unresolvable `-give` name must not panic the load, and must not touch anybody's
/// weapon either -- diagnosed (`load_population`'s own diagnostics set, printed to the same
/// stderr stream selection/turn diagnostics already use) and then treated exactly like no
/// `-give` at all. Compares the FULL `held_kind` sequence against a plain load rather than just
/// a count, so a bug that reshuffled which body holds what (rather than changing how many) would
/// still fail this.
#[test]
fn give_with_an_unknown_name_changes_nothing_and_does_not_panic() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    // Обе загрузки должны получить ОДНУ раскладку. Живая игра сеет генератор
    // часами (`crate::logic::rng`), значит без закрепления второй заход расставил бы тела
    // иначе, и сравнение «до и после» сравнивало бы две разные карты.
    let held_kinds = |assets: Rc<Assets>, give: Option<&str>| -> Vec<Option<usize>> {
        pin_level_rng("h_house");
        let scene = GameScene::load_debug(
            assets,
            "h_house",
            &DebugOptions {
                give: give.map(str::to_owned),
                ..DebugOptions::default()
            },
            &SystemConfig::default(),
        )
        .expect("h_house must load even with an unresolvable -give name");
        scene
            .prepared()
            .characters
            .iter()
            .map(|character| character.held_kind)
            .collect()
    };

    let before = held_kinds(Rc::new(Assets::new(base.clone())), None);
    let after = held_kinds(
        Rc::new(Assets::new(base)),
        Some("this_sys_name_does_not_exist_in_any_item_table"),
    );
    assert_eq!(
        before, after,
        "an unresolvable -give name must leave every body's own weapon exactly as it was"
    );
}

/// The seven spawn columns really do become live inventories on a shipped level.
///
/// Asserted on REAL data rather than a fixture, because the thing that was broken was the
/// wiring, not the resolver: `equip` was already tested and already correct, and its output was
/// being thrown away at load. A fixture would have passed the whole time.
#[test]
fn a_loaded_level_gives_its_bodies_live_inventories_with_weapons() {
    let Some(scene) = real_h_house() else {
        return;
    };
    let armed = scene
        .bodies()
        .filter(|(_, placement)| {
            carried::weapon_in_hands(&placement.inventory, &scene.item_tables).is_some()
        })
        .count();
    assert!(
        armed > 0,
        "no body on h_house holds a weapon -- the spawn columns are being dropped again"
    );
    // And the tables the lookup goes through outlived the load, which is the whole point of
    // `logic::carried`.
    assert!(
        !scene.item_tables.weapons.is_empty(),
        "the scene must own the item tables, not borrow them from a dropped loader"
    );
}

/// Баг владельца #4: возврат на карту с отрядом
/// (`load_arriving`, не новая игра) помнит «уже вскрывали», но НЕ «открыта».
/// **[ВЕЩ]** уровни-вещдока: восстановление фаз (`sub_524280` → `SetOpen`) исполняется
/// только при попадании чтения скользящей секции `levels.dat` — на нормальных
/// перезаходах его НЕТ, и клик-открытая дверь запирается каждый заход (дверь к Сам-Ли,
/// run.log 2026-09-22). «Навсегда открытой» дверь делают только триггеры `_doors.act`.
/// Что помнит дерево 1 (`sub_57A760`, клик-путь `sub_56FE80`) — мемо «already used»,
/// и только его порт восстанавливает при входе (`mark_used`).
///
/// Скриптовые `open()` память не наполняют: катсценные двери переигрываются
/// триггерами заново.
#[test]
fn a_map_reentered_with_a_squad_remembers_click_opened_doors_only() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    crate::logic::door_memory::reset_for_tests();
    let assets = Rc::new(Assets::new(base));

    // Заход №1 -- новая игра (`load` без входящего отряда): память пуста. Открываем
    // `door05` КЛИКОМ (употребление -- дерево 1 `levels.dat`) и `door4` СКРИПТОМ.
    let mut first =
        GameScene::load(Rc::clone(&assets), "h_house").expect("h_house must load stand-alone");
    first.set_possess_any(true);
    let door05 = "door05";
    let cells05 = first.doors.cells().cells(door05).to_vec();
    assert!(!cells05.is_empty(), "h_house names `{door05}` on its grid");
    let actor = select_a_body_with_wisdom(&mut first);
    assert!(actor > 0, "нужен боец, способный открыть незапертую дверь");
    let actor_number = first.selected.expect("помощник выделил бойца");
    assert!(first.debug_teleport_body(actor_number, a_hex_beside(&first, &cells05)));
    let hex05 = first
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells05[0].0, cells05[0].1))
        .expect("the door hex exists");
    first.debug_set_cursor_hex(Some(hex05));
    assert!(first.debug_use_at_cursor(), "клик открывает door05");
    assert_eq!(first.doors.get(door05).map(|door| door.open), Some(true));

    let door4 = "door4";
    assert!(
        !first.doors.cells().cells(door4).is_empty(),
        "h_house names `{door4}` on its grid"
    );
    first.door(door4, true);
    assert_eq!(first.doors.get(door4).map(|door| door.open), Some(true));

    let squad = first.squad().clone();
    assert!(!squad.is_empty(), "h_house даёт отряд для возврата");
    drop(first);

    // Заход №2 -- возврат С ОТРЯДОМ: не новая игра, мемо читается.
    let again = GameScene::load_arriving(
        assets,
        "h_house",
        Incoming {
            squad,
            landing_point: None,
            camera_pose: None,
            rng: None,
            maps: None,
            purse: None,
            handbook: None,
        },
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("h_house must load with an incoming squad");

    // Баг #4: открытость НЕ восстанавливается -- обычная дверь запирается каждый
    // заход (вещдок: восстановление `sub_524280` не исполняется на нормальных
    // перезаходах). Дверь стоит ЗАКРЫТОЙ и запечатанной, окна движения нет.
    assert_eq!(
        again.doors.get(door05).map(|door| door.open),
        Some(false),
        "клик-открытая дверь при возврате ЗАПЕРТА: дерево 1 хранит только «уже \
             употреблено», открытость между заходами не переносится [ВЕЩ]"
    );
    let (open, moving) = again.debug_door_state(door05).expect("door05 is a door");
    assert!(
        !open && !moving,
        "никакого SetOpen при входе -- дверь стоит в загрузочном состоянии"
    );
    let cells = again.doors.cells().cells(door05).to_vec();
    assert!(
        !cells.is_empty(),
        "the re-entered scene registered the same doors"
    );
    let blocked = cells
        .iter()
        .filter(|&&(x, y)| {
            again
                .sealed_grid
                .as_ref()
                .expect("h_house has a grid")
                .hex(x, y)
                .is_some_and(|hex| hex.costs.iter().any(|&c| c >= hex::MOVE_BLOCK_THRESHOLD))
        })
        .count();
    assert_eq!(
        blocked,
        cells.len(),
        "гексы двери запечатаны заново (seal_all): проходимость НЕ восстановлена"
    );

    // А вот мемо «уже вскрывали» -- пережило: повторный клик пускает без ключа.
    assert!(
        again.doors.was_used(door05),
        "употребление помнится -- гейт «already used» пускает повторный клик без ключа"
    );
    assert_eq!(
        again.doors.get(door4).map(|door| door.open),
        Some(false),
        "скрипто-открытая дверь при возврате ЗАПЕРТА: дерево 1 наполняет только клик \
             (sub_57A960 ← sub_56FE80), скриптовые open() переигрываются триггерами заново \
             (KDR-132, аудит 2026-09-10 §9)"
    );
}

/// Баг владельца #4 вживую: **клик-открытая ОБЫЧНАЯ дверь перезахода не переживает.**
/// `china_town door_02` (дверь к Сам-Ли, `use uo_maindoor`, без ключа, порог 0) —
/// наблюдение владельца 2026-09-22: «ушёл на другую карту, вернулся — дверь ОТКРЫТА»,
/// а в оригинале она закрыта и открывается кликом снова
///
/// Отряд приезжает с `h_house` (`load_arriving`): память не новая игра, мемо читается —
/// и всё равно дверь обязана стоять запертой с запечатанными гексами, `was_used` = true.
#[test]
fn a_click_opened_plain_door_relocks_on_reentry() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    crate::logic::door_memory::reset_for_tests();
    let assets = Rc::new(Assets::new(base));
    let source =
        GameScene::load(Rc::clone(&assets), "h_house").expect("h_house must load stand-alone");
    let squad = source.squad().clone();
    assert!(!squad.is_empty(), "h_house даёт отряд для перехода");
    drop(source);

    // Заход №1: клик-открыть door_02 (обычная дверь -- порог 0, без ключа).
    let mut china = GameScene::load_arriving(
        Rc::clone(&assets),
        "china_town",
        Incoming {
            squad,
            landing_point: None,
            camera_pose: None,
            rng: None,
            maps: None,
            purse: None,
            handbook: None,
        },
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("china_town must load with an incoming squad");
    let door = "door_02";
    let cells = china.doors.cells().cells(door).to_vec();
    assert_eq!(
        cells,
        vec![(44, 78)],
        "china_town names `{door}` on one cell"
    );
    let actor = select_a_body_with_wisdom(&mut china);
    assert!(actor > 0, "нужен боец, способный открыть незапертую дверь");
    let actor_number = china.selected.expect("помощник выделил бойца");
    assert!(china.debug_teleport_body(actor_number, a_hex_beside(&china, &cells)));
    let door_hex = china
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    china.debug_set_cursor_hex(Some(door_hex));
    assert!(china.debug_use_at_cursor(), "клик открывает door_02");
    assert_eq!(china.doors.get(door).map(|state| state.open), Some(true));
    let squad = china.squad().clone();
    drop(china);

    // Заход №2: дверь ЗАПЕРТА, гексы запечатаны, мемо «уже вскрывали» на месте.
    let again = GameScene::load_arriving(
        assets,
        "china_town",
        Incoming {
            squad,
            landing_point: None,
            camera_pose: None,
            rng: None,
            maps: None,
            purse: None,
            handbook: None,
        },
        &SystemConfig::default(),
        &mut ignore_load_progress,
    )
    .expect("china_town must load with an incoming squad");
    assert_eq!(
        again.doors.get(door).map(|state| state.open),
        Some(false),
        "дверь к Сам-Ли заперта каждым заходом -- наблюдение владельца #4 [ВЕЩ]"
    );
    let sealed_solid = again
        .sealed_grid
        .as_ref()
        .expect("china_town has a grid")
        .hex(cells[0].0, cells[0].1)
        .expect("the door hex exists")
        .costs
        .iter()
        .filter(|&&cost| cost >= hex::MOVE_BLOCK_THRESHOLD)
        .count();
    assert_eq!(
        sealed_solid,
        crate::logic::grid::EDGES,
        "все шесть рёбер двери запечатаны -- путь через проём закрыт"
    );
    assert!(
        again.doors.was_used(door),
        "мемо «уже вскрывали» пережило перезаход (дерево 1, sub_57A760)"
    );
}

/// Тест КОЛОНКИ: death-ячейка резолвится из КОЛОНКИ ОРУЖИЯ, а не из запасной
/// `Freehands`. Якорь — данные, где колонки смерти РАЗЛИЧНЫ: `prostitute.txt` в
/// `Simple Stand` несёт `Freehands`-ячейку `death_01..08` и `Rifle`-ячейку
/// `women_death_01..06`; мутация «death-ветка всегда ходит в `Freehands`» на `army.txt`
/// невидима (там обе колонки — один и тот же `new_death_01..08`, измерено), а здесь рвёт
/// равенство пулов с независимо отрезолвленными ссылками `Rifle`-колонки.
#[test]
fn the_death_cell_resolves_from_the_weapon_column_not_freehands() {
    let base = game_dir();
    if !base.is_dir() {
        eprintln!("skip: KDR game dir unavailable ({})", base.display());
        return;
    }
    let assets = Rc::new(Assets::new(base));
    let path = "scripts/species/prostitute.txt";
    let bytes = assets.asset_bytes(path).expect("prostitute.txt ships");
    let species = Species::parse(path, &bytes).expect("species parses");
    // Предусловие — различимость колонок, иначе тест ничего не сторожит.
    let rifle_refs = species.clips(Stance::SimpleStand, WeaponClass::Rifle, Action::Death);
    let freehands_refs = species.clips(Stance::SimpleStand, WeaponClass::Freehands, Action::Death);
    assert!(!rifle_refs.is_empty() && !freehands_refs.is_empty());
    assert_ne!(
        rifle_refs, freehands_refs,
        "prostitute.txt's Freehands and Rifle Death cells must differ or this proves nothing"
    );
    let load = |references: &[String]| -> Vec<Arc<Clip>> {
        references
            .iter()
            .map(|reference| {
                let logical = clip_logical_path(reference);
                let clip_bytes = assets
                    .asset_bytes(&logical)
                    .unwrap_or_else(|error| panic!("{logical}: {error}"));
                Arc::new(Clip::from_skel(
                    Skel::parse(&logical, &clip_bytes).expect("clip parses"),
                ))
            })
            .collect()
    };
    let mut caches = ClipCaches {
        pools: BTreeMap::new(),
        clips: BTreeMap::new(),
        species: BTreeMap::new(),
    };
    let mut diagnostics = BTreeSet::new();
    let rifle_row = resolve_stance_pools(
        &assets,
        path,
        &species,
        WeaponClass::Rifle,
        Stance::SimpleStand,
        None,
        &mut caches,
        &mut diagnostics,
    );
    // Сверка по ЗНАЧЕНИЮ с независимо загруженными клипами: подмена колонки внутри
    // death-ветки (или подмена на `civilian`-файл) даёт другой набор клипов.
    let expected: Vec<Arc<Clip>> = load(rifle_refs);
    assert_eq!(rifle_row.death.len(), expected.len(), "{rifle_refs:?}");
    assert!(
        rifle_row
            .death
            .iter()
            .zip(&expected)
            .all(|(resolved, expected)| resolved.as_ref() == expected.as_ref()),
        "death-ячейка Rifle-колонки обязана резолвиться в {rifle_refs:?}, а не в колонку \
             Freehands ({freehands_refs:?})"
    );
}

/// Свип к предыдущей проверке: сколько ботов `china_town` трогается с места на КАЖДОМ из
/// нескольких зёрен.
///
/// Заведён задачей `U3`, когда порядок секций расстановки пришлось менять на порядок
/// оригинала. Прошлая попытка той же правки была откачена по одному прогону
/// «0 из 5», и разобрать это одним прогоном нельзя: счёт ходящих ботов — жребий, который
/// перещёлкивает ЛЮБОЕ возмущение потока. Мерить надо распределение, а не одно значение.
/// Замеры задачи `U3` на семействе `зерно уровня + 0..5`, снятые ЭТИМ свипом:
/// `1, 0, 1, 1, 0, 0` до перестановки секций, `0, 2, 1, 2, 1, 2` после.
///
/// С подходной клеткой из волны и НАСТОЯЩЕЙ кампанией распределение
/// `5, 5, 5, 5, 5, 5` — ходят все пятеро на каждом зерне. Жребий исчез вместе с дефектом
/// `bot_approach_cell`: больше некому терять ход в атаке.
///
/// ⚠️ Есть и более ранний замер того же жребия — «сжечь N чисел вместо посадки тел» даёт
/// `1, 0, 0, 1, 1, 2, 0, 1` для N = 1..8, — но он ЧУЖОЙ (сессия 2026-08-19,
/// `docs/bugs/2026-08-19-bot-walks-into-the-occupied-cell.md`, раздел «Почему это всплыло
/// только сейчас»), снят на другом дереве и задачей `U3` не переснимался. Опираться на него
/// нельзя — довод про лотерею держится на шести зёрнах выше, воспроизведённых в обе стороны.
///
/// ```text
/// cargo test -p kdgame --lib -- sweep_china_town_bot_walks --ignored --nocapture
/// ```
#[test]
#[ignore = "прибор: печатает распределение, ничего не утверждает"]
fn sweep_china_town_bot_walks() {
    let mut moved_total = 0;
    let mut runs = 0;
    for seed in (0..6).map(|step| level_population_seed(CIVIL_LEVEL).wrapping_add(step)) {
        let Some((moved, bots)) = china_town_civilian_turn(seed) else {
            return;
        };
        eprintln!("seed {seed:#x}: {moved} из {} ботов сдвинулись", bots.len());
        moved_total += moved;
        runs += 1;
    }
    eprintln!("итого {moved_total} сдвигов за {runs} прогонов");
}

// ───────── тесты формулы выстрела (влиты после KDR-82) ─────────

/// Три числа формулы выстрела читаются из ЗАПИСЕЙ оружия и патрона, а не стоят
/// константами. `k16` несёт `max_scatter 14` и `basic_accuracy 72%`, `standart_army_shell` —
/// `falloff_level 7`, `fiery_army_shell` — доп-тип `flame` (код 6, он же коэффициент фаллоффа
/// урона). Красное ДО было `(cone 1.0, falloff 1.0, 0.0)` — порт-константы.
#[test]
fn the_shot_formula_reads_the_weapon_and_cartridge_rows() {
    let Some(scene) = real_h_house() else { return };
    let weapon = scene
        .item_tables
        .weapons
        .get("k16")
        .expect("shipped k16 row");
    let army = scene
        .item_tables
        .ammunition
        .get("standart_army_shell")
        .expect("shipped army cartridge");
    let fiery = scene
        .item_tables
        .ammunition
        .get("fiery_army_shell")
        .expect("shipped flame cartridge");

    let plain = shot_formula(weapon, Some(army));
    assert_eq!(
        plain.cone_angle_degrees, 14.0,
        "k16 max_scatter, NOT the port's 1.0"
    );
    assert_eq!(
        plain.accuracy_falloff, 7.0,
        "army shell falloff_level, NOT the port's 1.0"
    );
    assert_eq!(
        attack::damage_falloff(Some(army)),
        0.0,
        "army shell adds `none` damage: no falloff"
    );

    assert_eq!(
        attack::damage_falloff(Some(fiery)),
        6.0,
        "the flame TYPE code doubles as the damage falloff coefficient"
    );
}
