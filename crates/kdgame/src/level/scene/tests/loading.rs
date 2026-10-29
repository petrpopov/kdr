//! Тесты сцены: загрузка уровня, заселение, снимки.

use super::*;
use crate::level::assets::LevelAssets;
use crate::logic::placement::PopulationPlacement;

/// (сток ВЗ) basis больше `u16::MAX` вершин проектируется: стоковая pd_5floor несёт 74272 вершины, прежний u16-гвард (`BasisTooManyVertices`) отвергал карту ЦЕЛИКОМ; индексы кусков теперь u32, и таблица из 70000 вершин с гранью, ссылающейся за 65535, читается как раньше.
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
        // Грань ссылается на ПОСЛЕДНЮЮ вершину — индекс 69999 не адресуется u16, тривиальный треугольник из первых трёх гвард бы не поймал.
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
        lightmap_uv_to_file: Vec::new(),
    };

    let pieces = project_basis_geometry(&basis).expect("70k-вершинный basis проектируется");
    assert_eq!(pieces.len(), 1, "одна грань — один (материал, этаж)-кусок");
    let (piece, floor, _) = &pieces[0];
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

/// {ДИЗ sub_41EF70/sub_4F92F0} Объект карты берёт материал из общего `units.shader` (полицейские машины `hover` ВЗ), а при повторе имени побеждает первое загруженное: `effects.shader`, затем `units.shader`, затем шейдер карты.
#[test]
fn material_registry_resolves_shared_materials_and_keeps_the_first_definition() {
    let base = std::env::temp_dir().join("kdr-material-registry-fixture");
    let system = base.join("Shaders.sys");
    let level = base.join("Shaders");
    std::fs::create_dir_all(&system).expect("create fixture Shaders.sys");
    std::fs::create_dir_all(&level).expect("create fixture Shaders");
    std::fs::write(system.join("effects.shader"), "shared { { map fx.tga } }\n")
        .expect("write effects.shader");
    std::fs::write(
        system.join("units.shader"),
        "car_shad { { map car.tga } }\nshared { { map unit.tga } }\n",
    )
    .expect("write units.shader");
    std::fs::write(
        level.join("fixture.shader"),
        "car_shad { { map level_car.tga } }\nwall { { map wall.tga } }\n",
    )
    .expect("write level shader");
    let assets = Assets::new(base);
    let mut diagnostics = BTreeSet::new();
    let registry =
        load_material_registry(&assets, "fixture", &mut diagnostics).expect("registry loads");

    let texture = |name: &str| {
        registry
            .definition(name)
            .and_then(ShaderDef::base_material)
            .map(|material| material.texture)
    };
    assert_eq!(texture("car_shad").as_deref(), Some("car.tga"));
    assert_eq!(texture("shared").as_deref(), Some("fx.tga"));
    assert_eq!(texture("wall").as_deref(), Some("wall.tga"));
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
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
        vec![(piece, Floor::Unassigned, None, SECOND_UV_AS_IS)],
        Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
        &ShaderFile::default(),
        None,
    )
    .expect("missing shader material is a render fallback");

    assert_eq!(assembly.prepared.draws.len(), 1);
    assert_eq!(
        assembly.prepared.textures.as_ref(),
        [Arc::new(DecodedTexture::checkerboard())]
    );
    assert_eq!(assembly.fallback_count, 1);
    assert_eq!(
        assembly.diagnostics,
        BTreeSet::from(["no usable base material \"missing/material\"".to_owned()])
    );
}

/// Атлас 1x1 вместо запечённого лайтмапа уровня; единственный тексель тёмный — расхождение измеримо, а не косметично.
fn dark_atlas() -> DecodedTexture {
    DecodedTexture {
        width: 1,
        height: 1,
        scale: 1,
        rgba: vec![21, 24, 40, 255],
        shipped_mips: Vec::new(),
        generated_cache: Default::default(),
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

/// Recon (`recon/annotations/kdgame.jsonl` @ `0x4B3900`): у оригинала ТРИ драйвера отрисовки стадий, и они не эквивалентны. Геометрия уровня (`general/basis`) идёт в `sub_4B4020`, рисующий каждую стадию включая тип 3 (`$lightmap`).
/// Меши идут в `sub_4B3900`/`sub_4B40D0`: оба ПРОПУСКАЮТ стадию типа 3 и ставят `+1836` материала в `-1`, что отключает и свёрнутую пару base+lightmap в `sub_4B36B0` — ни один размещённый объект атласа не получает, как бы ни был записан материал.
/// Порт разделение путей не выражает, но не нуждается: различие уже в данных — `general/basis` единственный контейнер со вторым набором UV, пустой `lightmap_uv` = «оригинал рисовал бы это драйвером мешей». Раньше такой кусок оставался `lightmapped: true` и умножал поверхность на единственный тексель, куда указывает нулевой `lm_uv`.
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
        vec![(
            triangle_piece("prop", Vec::new()),
            Floor::Unassigned,
            None,
            SECOND_UV_AS_IS,
        )],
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

/// То же правило для общего мультипасса: стадия `$lightmap` отбрасывается, а не остаётся стадией, сэмплирующей атлас в (0,0). `PosterPic_2Shad` (плакат «NPD POLICE» h_house) — как раз эта форма и сделал расхождение видимым.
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
            SECOND_UV_AS_IS,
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

/// `system.video.reflection = 0`: проход `tcGen reflection` не попадает в материал ({ДИЗ sub_4B2E00/sub_4B4CA0}: флаг `byte_70E799`); при включённом остаётся.
#[test]
fn the_reflection_setting_drops_the_tcgen_reflection_stage() {
    let assets = Assets::new(std::env::temp_dir().join("kdr-reflection-setting"));
    let shader = ShaderFile::parse(
        "chrome {\n {\n  map textures/base.tga\n  blendFunc ONE ZERO\n }\n \
             {\n  map textures/ref.tga\n  tcGen reflection\n  blendFunc SRC_ALPHA INV_SRC_ALPHA\n }\n}\n",
    )
    .expect("fixture shader parses");
    let bounds = Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]);
    let stages_with = |reflection| {
        let assembly = assemble_static_level_with(
            &assets,
            vec![(
                triangle_piece("chrome", Vec::new()),
                Floor::Unassigned,
                None,
                SECOND_UV_AS_IS,
            )],
            bounds,
            &shader,
            None,
            reflection,
        )
        .expect("assembles");
        assert_eq!(assembly.prepared.draws.len(), 1);
        assembly.prepared.draws[0]
            .stages
            .iter()
            .map(|stage| stage.reflection)
            .collect::<Vec<_>>()
    };
    assert_eq!(stages_with(true), vec![false, true], "отражение включено");
    assert!(
        stages_with(false).iter().all(|reflection| !reflection),
        "отражение выключено: прохода tcGen reflection нет"
    );
}

/// Обратная половина правила — почему это не просто «перестать применять атлас»: геометрия `general/basis` ИМЕЕТ второй набор UV и берёт лайтмап через `sub_4B4020`; регресс здесь сплющил бы каждую стену и пол в игре.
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
        vec![(piece, Floor::Numbered(1), None, SECOND_UV_AS_IS)],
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
    // Каждая поставочная грань неба — одна стадия `clampmap` без `$lightmap`.
    // Раньше у `MaterialState` вообще не было поля `clamp`, `prepare_draw` зашивал `clamp: false`, и результат был `false` независимо от `clampmap` — REPEAT вместо clamp-to-edge.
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
        vec![(piece, Floor::Sky, None, SECOND_UV_AS_IS)],
        Obb3::aabb([0.5, 0.5, 0.0], [0.5, 0.5, 0.0]),
        &shader,
        None,
    )
    .expect("single-stage clampmap material still assembles");

    assert_eq!(assembly.prepared.draws.len(), 1);
    assert!(
        assembly.prepared.draws[0].stages[0].clamp,
        "`clampmap` даёт текстуре clamp-to-edge, а не повтор"
    );
}

#[test]
fn load_skybox_records_a_diagnostic_when_the_level_has_no_levels_txt_row() {
    // `None` от `environment_shader_name` (одна из четырёх ТЕРПИМЫХ причин отсутствия неба) пробрасывался голым `?` без записи, противореча доку функции («каждая терпимая причина записана в `diagnostics`»). Это `suburbia_night` — единственная поставочная карта без строки `levels.txt`.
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
    assert_eq!(
        diagnostics.len(),
        1,
        "expected one recorded diagnostic, got {diagnostics:?}"
    );
}

/// Строки частиц поставочной `3DEffects.txt` дословно, кроме колонки описания (cp1251, заменена ASCII-заглушкой — порт её не читает).
const PARTICLE_TABLE: &str = "small_flame\tdescription\t1\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=0.5\tVelZ=2.0\tSizeBegin=0.05\tSizeRnd=0.05\tSizeRange=0.04\tLifeTime=1.8\tTurnsNum=-1\tReduceTime=3.0\n\
heavy_smoke_1\tdescription\t1\n\
\t\t\tHeavySmokeEffect\tsmoke\t\t0\tBirthRange=0.2\tVel=0.2,0.2, 1.3\tAccel=-0.3, -0.3, 0.1\tSizeBegin=0.1\tSizeRnd=0.2\tSizeRange=0.4\tLifeTime=5.0\tMaxPartNum=30\n\
firefly\tdescription\t1\n\
\t\t\tFlyEffect\tfire_fly\t\t0\tSize=0.01\tSizeRnd=0.005\tMaxPartNum=20\tMinRadius=0.2\tRadiusRange=0.4\tMinVel=3.0, 3.0, 1.0\n\
broken_flame\tdescription\t1\n\
\t\t\tFireEffect\tfire\t\t0\tVelXY=0.5\tVelZ=2.0\n";

/// Два из пяти поставочных материалов частиц, как их пишет `Shaders.sys/effects.shader`: различаются бленд И альфа-тестом — единый материал (модель ореола) потерял бы это.
const PARTICLE_SHADER: &str = "fire\n{\n{\nblendfunc src_alpha one\nclampmap textures.sys/fire.tga\nrgbGen vertex\n}\n}\n\
smoke\n{\n{\nblendfunc blend\nclampmap textures.sys/smoke.tga\nalphafunc gt0\nalphaGen vertex\n}\n}\n";

/// `box_origin` — трансляция матрицы записи, угол единичного бокса редактора; эффект ложится в `box_origin + (0.5, 0.5, 0.5)` — центр бокса, что считает `sub_4385F0` (`EffectPlacement::position`).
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
        routes: Vec::new(),
        consumed: 0,
    }
}

/// Непрозрачный белый 1x1 несжатый 32-битный TGA — мельчайшее, что декодирует `Assets::texture_rgba`: стенд проверяет разрешение материала без настоящего спрайта.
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

/// Каталог игры с одной таблицей эффектов, эффектным шейдером и двумя спрайтами в оверлеях, которые индексирует `Assets`.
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

/// Вся проводка за один проход: размещение разрешается в систему, система стоит в мировой позиции размещения, материал несёт СВОЙ бленд и альфа-тест, а не один общий.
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
    // У огня нет ускорения, все частицы рождаются в начале эффекта, на нуле часов уровня каждый спрайт на размещении — ЦЕНТРЕ единичного бокса записи (трансляция + (0.5, 0.5, 0.5)).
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

/// Два размещения ОДНОЙ системы не идут в ногу, а одно размещение даёт те же частицы дважды: зерно — индекс размещения намеренно (съёмка воспроизводима).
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
    // Тот же исток, параметры и часы: любая разница — одно зерно.
    assert_ne!(
        effects.particles[0].system.sprites(0.5),
        effects.particles[1].system.sprites(0.5)
    );

    let again = load_effects(&assets, &document, 1.0, &mut BTreeSet::new());
    assert_eq!(effects.particles[0].system, again.particles[0].system);
    assert_eq!(effects.particles[1].system, again.particles[1].system);
}

/// `system.video.effectsquality` — единственная ручка масштаба счёта всех систем, должна доходить до конструктора из загрузчика уровня, а не задаваться здесь по умолчанию.
#[test]
fn the_effects_quality_setting_reaches_the_placed_systems() {
    let assets = particle_fixture_assets("kdr-particles-density");
    let document = document_placing(vec![effect_placement("small_flame", [0.0; 3])]);

    let full = load_effects(&assets, &document, 1.0, &mut BTreeSet::new());
    let half = load_effects(&assets, &document, 0.5, &mut BTreeSet::new());

    assert_eq!(full.particles[0].system.particle_count(), 60);
    assert_eq!(half.particles[0].system.particle_count(), 35);
}

/// Строка моделируемого класса с неразбираемыми параметрами — сломанные ДАННЫЕ: сообщается, а не отбрасывается молча и не считается «не реализовано».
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

/// Отчёт о пробелах говорит, сколько корпуса ещё не доходит до экрана: построенная загрузчиком система обязана из него уйти, а `light(...)` (кормит блоб-тени персонажей, не спрайты) — остаться.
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
        .find(|message| message.contains("blood_splash"))
        .expect("the gap report is still emitted");
    assert!(report.contains("light(128,7)"), "{report}");
    assert!(
        !report.contains("small_flame"),
        "a system the port now draws must leave the report: {report}"
    );
}

/// Фильтрация по ИМЕНИ системы верна лишь потому, что имя разрешается одинаково везде; закрепляет правило, от которого зависит отчёт.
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

/// Уровень, ставящий эффекты без таблицы эффектов, всё равно грузится и говорит об этом.
#[test]
fn a_missing_effect_table_is_reported_and_leaves_the_level_loadable() {
    let assets = Assets::new(std::env::temp_dir().join("kdr-particles-no-table"));
    let document = document_placing(vec![effect_placement("small_flame", [0.0; 3])]);
    let mut diagnostics = BTreeSet::new();

    let effects = load_effects(&assets, &document, 1.0, &mut diagnostics);

    assert!(effects.particles.is_empty());
    assert!(effects.halos.is_empty());
    assert!(
        !diagnostics.is_empty(),
        "отсутствие таблицы названо: {diagnostics:?}"
    );
}

/// Новая игра: реестр, оставленный ПРЕДЫДУЩЕЙ партией, стирается целиком — `sub_50E530(0)` при пустом списке точек входа; держатель после `drop` предыдущей сцены отдаёт новой загрузке именно его. Слоты, в которых села партия этой загрузки.
fn squad_slots(scene: &GameScene) -> Vec<Option<usize>> {
    scene
        .squad()
        .members
        .iter()
        .map(|member| member.body)
        .collect()
}

/// ⛔ Мутация: убрать стёрку новой игры из [`level_enter_sweep`] — прежняя партия останется в реестре, счётчик вырастет, отряд новой игры сядет ПОСЛЕ неё, в чужие слоты.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_new_game_starts_from_a_wiped_registry() {
    let first = real_h_house();
    let occupied_before = first.entities().occupied();
    let slots_before = squad_slots(&first);
    drop(first);
    // Держатель несёт реестр первой партии ([`super::entities::absorb`]).
    let second = real_level("h_house");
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

/// Сетка из клеток в один ряд с шагом 10 по `X`, по одному свойству на клетку: `cells[i]` — пара «имя зоны расстановки, маска меток точки входа»; пустое имя — вне зон, `0` — вне точек входа. Нужна трём проверкам приезда ниже (раньше — три копии кода на ~130 строк). Флагов нет намеренно: для четвёртого режима честнее писать сетку руками.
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

/// Приезд отряда из ОДНОГО бойца на точку входа `point` — без камеры и генератора прежней карты, ровно то, что нужно проверке, а не полный переход.
fn arriving_single_member(point: u8) -> Incoming {
    Incoming {
        combat_flag: None,
        squad: Squad {
            members: vec![crate::logic::squad::SquadMember {
                person: "player".to_owned(),
                label: "lbl".to_owned(),
                items: Vec::new(),
                gait: movepoints::Gait::Walk,
                stance: movepoints::Stance::SimpleStand,
                // Номер приехавшему раздаёт посадка той карты (`seat_bodies`) — здесь его знать неоткуда.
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

/// Принудительный сценарий, которого корпус не даёт (ноль органических столкновений на 87
/// переходах, `tests/logic_squad.rs`): клетка перехода приехавшего отряда — ЕДИНСТВЕННАЯ клетка
/// обычного `bartolomiu` из `h_house.txt` (фаза `0.1.2.3`, зона `bartolomiu`, quantity 1). РЕАЛЬНАЯ
/// спавн-таблица против ВЫДУМАННОЙ сетки из двух гексов (гекс 0: `region_name = "bartolomiu"`,
/// `joint = 0x1`; гекс 1 — другой член участка): посадка отряда и проход расстановки делят ОДНУ
/// `Occupancy`, отряд берёт первым. Зона `loris1` с ПУСТОЙ фазой не годится — такая строка
/// принадлежит `spawnz`. Направление вытеснения как у оригинала (`{ДИЗ}` `sub_54DD60`: пересадка по
/// `0x54E267`, расстановка по `0x54E294`): клетку 0 может взять приехавший, `bartolomiu` некуда —
/// не встаёт; клетка бойца — ЖРЕБИЙ (`{ДИЗ 0x51096F}`: тот же слот 8). Гоняется набор зёрен, оба
/// исхода обязаны встретиться (клетка 0 — зона занята, один боец; клетка 1 — двое). Единолично
/// сторожит: тело, чья зона целиком занята отрядом, не садится вообще (общий запрет «два тела на
/// клетке» — [`the_arriving_squad_claims_its_hexes_before_the_load_pass_places_anybody`]).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_ordinary_body_does_not_seat_at_all_when_the_squad_took_its_zones_only_hex() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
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
        let assembly = load_population(PopulationRequest {
            assets: &assets,
            level_name: "h_house",
            grid: &grid,
            phase: 0,
            incoming: Some(&incoming),
            give: None,
            system_config: &SystemConfig::default(),
            scripted: None,
            rng: &mut rng,
            diagnostics: &mut diagnostics,
            // Тела отряда в этих сборках выдуманные (`body: None`) — живой реестр им ничего не даёт, пустого достаточно.
            registry: &registry::Registry::new(),
            kills: &mut crate::logic::kills::Kills::new(),
            // У тестовых сборок полосы нет — счёт 0, приёмник no-op.
            living_at_spawn_start: 0,
            progress: &mut ignore_load_progress,
            restore: None,
        });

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

/// `U4`: приехавший отряд садится ПЕРВЫМ, население — вокруг. `{ДИЗ}` `sub_54DD60`:
/// ```asm
/// 0x0054e267  push 1                       ; событие 1 — UsualLevelEnter, пересадка отряда
/// 0x0054e274  call 0x50f660                ; разослать по шине
/// 0x0054e294  call 0x549bc0                ; и ТОЛЬКО ТЕПЕРЬ расстановка населения
/// ```
/// Событие 1 уходит на шину РАНЬШЕ `sub_549BC0`; адреса — от `sub_54DD60`, обработчик события 1 —
/// `{ДИЗ 0x5107C0…0x510A1E}` (`UsualLevelEnter`, слот 1, `0x5107C0`): сущностей не создаёт
/// (высаживает, удаляет роботов и чужих, выбирает клетку и угол). `{ВЫВ}` ⇒ клетки входа достаются
/// отряду до населения. Зона расстановки и участок точки входа ПЕРЕСЕКАЮТСЯ в одной клетке: 0 —
/// зона `bartolomiu` + точка 1, 1 — нет/нет, 2 — зона да, точка нет. Отряд из одного: при новом
/// порядке берёт клетку 0, `bartolomiu` вытесняется на 2; при старом `bartolomiu` тянет жребий {0,
/// 2} (`draw_free_hex`) и на части зёрен занимает 0 первым — поэтому НЕСКОЛЬКО зёрен. Участок входа
/// из ОДНОЙ клетки: иначе жребий (`{ДИЗ 0x51096F}`) прячет «боец на 0»; на одной жребий не
/// бросается (`Lehmer::next_below(1)` = `0`), вывод однозначен. Строка `bartolomiu` — настоящая из
/// `Scripts/Spawn/h_house.txt`, выдумана сетка
/// ([`an_ordinary_body_does_not_seat_at_all_when_the_squad_took_its_zones_only_hex`]). Проверка
/// здесь, не в `crates/kdgame/tests/`: приезд — через закрытые [`Incoming`],
/// [`GameScene::open`] (так же
/// `a_traders_stock_still_belongs_to_the_trader_when_a_squad_arrives`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_arriving_squad_claims_its_hexes_before_the_load_pass_places_anybody() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    let assets = Assets::new(base);

    let grid = straight_grid_of(
        "h_house",
        &[
            // Клетка 0: и зона расстановки, и ВЕСЬ участок точки входа — единственная спорная клетка сетки.
            ("bartolomiu", 0x1),
            // Клетка 1: ни зона, ни участок; запасной путь `squad::land` привёл бы бойца сюда, если бы клетку 0 у него отобрали.
            ("", 0),
            // Клетка 2: только зона — запасная для населения.
            ("bartolomiu", 0),
        ],
    );
    let incoming = arriving_single_member(1);

    // Восемь зёрен, а не одно: старый порядок расходится с новым только там, где жребий зоны выпадает на клетку 0 первым.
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
        let assembly = load_population(PopulationRequest {
            assets: &assets,
            level_name: "h_house",
            grid: &grid,
            phase: 0,
            incoming: Some(&incoming),
            give: None,
            system_config: &SystemConfig::default(),
            scripted: None,
            rng: &mut rng,
            diagnostics: &mut diagnostics,
            // Тела отряда в этих сборках выдуманные (`body: None`) — живой реестр им ничего не даёт.
            registry: &registry::Registry::new(),
            kills: &mut crate::logic::kills::Kills::new(),
            // У тестовых сборок полосы нет — счёт 0, приёмник no-op.
            living_at_spawn_start: 0,
            progress: &mut ignore_load_progress,
            restore: None,
        });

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
        // Порядок в итоговом списке: приехавшие тела существовали ДО прохода расстановки и идут первыми.
        assert_eq!(
            assembly.placements[0].team,
            crate::logic::squad::PLAYER_TEAM,
            "seed {seed:#x}: приехавшее тело обязано идти первым в списке"
        );
    }
}

/// `U4`: товар торговца остаётся у ТОГО ЖЕ торговца, когда карту грузят с приездом отряда. Накопитель [`PopulationAssembly::trader_stock`] — «НОМЕР тела в итоговом списке → товар», приехавший отряд встаёт в начало списка (`{ДИЗ}` `sub_54DD60`: `0x54E267` против `0x54E294`, [`load_population`]) и сдвигает номера населения.
/// Без пересчёта ключей товар уехал бы соседу по номеру, и ни одна другая проверка этого не видит: `logic_trade_screen` грузит БЕЗ приезда, [`the_arriving_squad_claims_its_hexes_before_the_load_pass_places_anybody`] — приезд без торговцев.
/// `{ДАН}` строки настоящие из `Scripts/Spawn/china_town.txt`: `homeless` (секция `people`, фаза `0.1.2.3`, зона `homeless`, 1) и `doshi` (`traders`, фаза `0.1.2.3`, зона `doshi`, 1); сетка выдумана — на настоящей `china_town.grid` клетки зон и точки входа не пересекаются.
/// Проверка здесь по той же причине, что соседние. Ожидаемый список `[боец отряда, homeless, doshi]`: порядок населения `U3` (техника → люди → торговцы), торговец ПОСЛЕДНИЙ, его номер сдвигается на длину отряда. Мутация: снять пересчёт ключей — ключ указал бы на `homeless`.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_traders_stock_still_belongs_to_the_trader_when_a_squad_arrives() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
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
    let assembly = load_population(PopulationRequest {
        assets: &assets,
        level_name: "china_town",
        grid: &grid,
        phase: 0,
        incoming: Some(&incoming),
        give: None,
        system_config: &SystemConfig::default(),
        scripted: None,
        rng: &mut rng,
        diagnostics: &mut diagnostics,
        registry: &registry::Registry::new(),
        kills: &mut crate::logic::kills::Kills::new(),
        // У тестовой сборки полосы нет — счёт 0, приёмник no-op.
        living_at_spawn_start: 0,
        progress: &mut ignore_load_progress,
        restore: None,
    });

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

    // Проверка не пуста: у `doshi` обязан быть настоящий товар из `traders.txt`, иначе утверждение ниже прошло бы на пустом накопителе.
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
    // `.get`, а не индексация: при плохом номере индексация упала бы по границе и съела подробное сообщение ниже.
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

/// Тело `tech.txt` проп не рисует — решение порта, а не следствие данных: `PlacedCharacter` несёт все семь слотов независимо от секции. Поставочная таблица не вооружает машину (замер: 0 из 194 тел tech), ветку проверить можно, лишь собрав такое тело руками, как мог бы мод.
/// Ловит мутацию: убрать диагностику `ignored_vehicle_item_slots` (молча игнорировать) или заставить её молчать.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn an_armed_tech_body_still_draws_no_prop_but_says_so() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    let assets = Assets::new(base);
    let people = PeopleTables::load(&assets).expect("people.txt + tech.txt");
    let shader_bytes = assets
        .environment_shader_bytes(UNITS_SHADER_PATH)
        .expect("units.shader");
    let units_shader = ShaderFile::parse_bytes(&shader_bytes).expect("units.shader parses");
    // Настоящая поставочная личность tech (`h_house` ставит две), с набором, который могла бы дать модифицированная строка спавна.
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
        0,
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
    // Ячейка `Walk` машины разрешается и замеряется: раньше пустая, и каждый дрон живого прогона докладывал «no measurable root-motion speed» и не двигался.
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

/// `sub_446FC0`/`sub_447200` перестают брать клипы ячейки после ДЕВЯТИ загруженных (`while (… && v4 < 9)`, `v4` считает только ненулевые хэндлы) — [`MAX_CLIPS_PER_CELL`]. Поставочной ячейки такой ширины нет (максимум 8): граница проверяется ячейкой из двенадцати ссылок на один настоящий клип (кэш клипа даёт двенадцать записей пула, а не одну).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_clip_cell_stops_at_nine_loaded_clips() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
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

/// Вето, которое перенос позы гасить НЕЛЬЗЯ: `sub_514A70` («может ли тело бежать») молча заменяет бег шагом бойцу, которому бежать не дают, и на десериализации тоже — единственный законный способ погасить бег; если «поза переезжает» его обходит, вето ничто.
/// Тел в скафандре поставочный отряд не носит, случай строится руками, как у соседнего теста про занятый гекс: настоящая `h_house.txt`, ручная сетка из двух гексов, отрядному бойцу в слот `body` положен поставочный скафандровый набор `armor_5` (`armor (mars_dril_m2)`, `suit = scuba`, `movepoints::SCUBA_SUIT`).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_run_veto_still_walks_a_carried_body_that_may_not_run() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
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
        // Приезжает БЕГУЩИМ — то, что вето обязано погасить.
        gait: movepoints::Gait::Run,
        stance: movepoints::Stance::SimpleStand,
        body: None,
    };
    let arrive = |items: Vec<(&'static str, Vec<String>)>| {
        let incoming = Incoming {
            combat_flag: None,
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
        let assembly = load_population(PopulationRequest {
            assets: &assets,
            level_name: "h_house",
            grid: &grid,
            phase: 0,
            incoming: Some(&incoming),
            give: None,
            system_config: &SystemConfig::default(),
            scripted: None,
            rng: &mut rng,
            diagnostics: &mut diagnostics,
            // Тела отряда в этих сборках выдуманные (`body: None`) — живой реестр им ничего не даёт.
            registry: &registry::Registry::new(),
            kills: &mut crate::logic::kills::Kills::new(),
            // У тестовых сборок полосы нет — счёт 0, приёмник no-op.
            living_at_spawn_start: 0,
            progress: &mut ignore_load_progress,
            restore: None,
        });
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

    // Обе стороны границы: без скафандра бег доезжает...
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

/// `-give <sys_name>` меняет предмет в руках каждого УЖЕ вооружённого тела и ничего больше. Факт корпуса (`examples/dump_hold.rs -- h_house`): **6** из 15 тел `People` фазы 0 что-то держат (`amc4_normal` у `player` плюс пять `(~ …)` у controller), 9 — ничего.
/// `-give mag31` схлопывает 6 до ровно ОДНОГО вида пропа и оставляет те же 9 безоружными — обе половины контракта на настоящих данных. `mag31` настоящий: `sys_name` из `weapons.txt`, предмет скрипта `mag31_normal` (`hold`).
/// Раньше было 17 вооружённых из 26 People — пока загрузчик гонял второй проход на `phase == -1`; 11 ушедших — вооружённые только-скриптовые тела: `loris` (1), `specops_1/2/3` (по 1) и две строки `specops` (`ceil(4*0.8) = 4` и `ceil(3*0.8) = 3`); им не место на карте до `first_scene_act` ([`load_population`]).
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn give_collapses_every_armed_bodys_prop_kind_and_leaves_unarmed_bodies_untouched() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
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

    // `before`/`after` покрывают КАЖДОЕ рисуемое тело (`prepared().characters`), People и `Section::Vehicles` (`h_house` ставит 2 патрульных дрона на фазе 0): техника `held_kind` не разрешает вовсе (`resolve_vehicle_body`, `held_kind: None`) и попадает в «безоружных» рядом с 9 пустыми People;
    // «6 вооружённых» — только People, предмет читает лишь [`hold::held_item`] для `Section::People`.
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

/// Семь колонок спавна действительно становятся живыми инвентарями на поставочном уровне. Проверка на РЕАЛЬНЫХ данных, не стенде: сломана была проводка, а не резолвер — `equip` уже тестировался и был верен, его результат выбрасывался при загрузке; стенд прошёл бы зелёным.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_loaded_level_gives_its_bodies_live_inventories_with_weapons() {
    let scene = real_h_house();
    let armed = scene
        .bodies()
        .filter(|(_, placement)| {
            carried::weapon_in_hands(&placement.inventory, &scene.level.item_tables).is_some()
        })
        .count();
    assert!(
        armed > 0,
        "no body on h_house holds a weapon -- the spawn columns are being dropped again"
    );
    // Таблицы, через которые идёт поиск, пережили загрузку — смысл `logic::carried`.
    assert!(
        !scene.level.item_tables.weapons.is_empty(),
        "the scene must own the item tables, not borrow them from a dropped loader"
    );
}

/// Баг владельца #4: возврат на карту с отрядом (`open`, не новая игра) помнит «уже вскрывали», но НЕ «открыта». **{ВЕЩ}** вещдок: восстановление фаз (`sub_524280` → `SetOpen`) исполняется только при попадании чтения скользящей секции `levels.dat` — на нормальных перезаходах его НЕТ,
/// и клик-открытая дверь запирается каждый заход (дверь к Сам-Ли). «Навсегда открытой» дверь делают только триггеры `_doors.act`. Дерево 1 (`sub_57A760`, клик-путь `sub_56FE80`) помнит мемо «already used» — только его порт восстанавливает при входе (`mark_used`). Скриптовые `open()` память не наполняют: катсценные двери переигрываются триггерами.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_map_reentered_with_a_squad_remembers_click_opened_doors_only() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    crate::logic::door_memory::reset_for_tests();
    let assets = Rc::new(Assets::new(base));

    // Заход №1 — новая игра (`load` без входящего отряда): память пуста. `door05` открывается КЛИКОМ (употребление — дерево 1 `levels.dat`), `door4` — СКРИПТОМ.
    let mut first =
        GameScene::load(Rc::clone(&assets), "h_house").expect("h_house must load stand-alone");
    first.set_possess_any(true);
    let door05 = "door05";
    let cells05 = first.objects.doors.cells().cells(door05).to_vec();
    assert!(!cells05.is_empty(), "h_house names `{door05}` on its grid");
    let actor = select_a_body_with_wisdom(&mut first);
    assert!(actor > 0, "нужен боец, способный открыть незапертую дверь");
    let actor_number = first.world.selected.expect("помощник выделил бойца");
    assert!(first.debug_teleport_body(actor_number, a_hex_beside(&first, &cells05)));
    let hex05 = first
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells05[0].0, cells05[0].1))
        .expect("the door hex exists");
    first.debug_set_cursor_hex(Some(hex05));
    assert!(first.debug_use_at_cursor(), "клик открывает door05");
    assert_eq!(
        first.objects.doors.get(door05).map(|door| door.open),
        Some(true)
    );

    let door4 = "door4";
    assert!(
        !first.objects.doors.cells().cells(door4).is_empty(),
        "h_house names `{door4}` on its grid"
    );
    first.door(door4, true);
    assert_eq!(
        first.objects.doors.get(door4).map(|door| door.open),
        Some(true)
    );

    let squad = first.squad().clone();
    assert!(!squad.is_empty(), "h_house даёт отряд для возврата");
    drop(first);

    // Заход №2 — возврат С ОТРЯДОМ: не новая игра, мемо читается.
    let again = GameScene::open(
        assets,
        LoadRequest::new(LevelSource::Name("h_house"))
            .incoming(Incoming {
                combat_flag: None,
                squad,
                landing_point: None,
                camera_pose: None,
                rng: None,
                maps: None,
                purse: None,
                handbook: None,
            })
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("h_house must load with an incoming squad");

    // Открытость НЕ восстанавливается (`sub_524280` на нормальных перезаходах не исполняется): обычная дверь запирается каждый заход. Дверь ЗАКРЫТА и запечатана, окна движения нет.
    assert_eq!(
        again.objects.doors.get(door05).map(|door| door.open),
        Some(false),
        "клик-открытая дверь при возврате ЗАПЕРТА: дерево 1 хранит только «уже \
             употреблено», открытость между заходами не переносится [ВЕЩ]"
    );
    let (open, moving) = again.debug_door_state(door05).expect("door05 is a door");
    assert!(
        !open && !moving,
        "никакого SetOpen при входе -- дверь стоит в загрузочном состоянии"
    );
    let cells = again.objects.doors.cells().cells(door05).to_vec();
    assert!(
        !cells.is_empty(),
        "the re-entered scene registered the same doors"
    );
    let blocked = cells
        .iter()
        .filter(|&&(x, y)| {
            again
                .world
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

    // Мемо «уже вскрывали» пережило: повторный клик пускает без ключа.
    assert!(
        again.objects.doors.was_used(door05),
        "употребление помнится -- гейт «already used» пускает повторный клик без ключа"
    );
    assert_eq!(
        again.objects.doors.get(door4).map(|door| door.open),
        Some(false),
        "скрипто-открытая дверь при возврате ЗАПЕРТА: дерево 1 наполняет только клик \
             (sub_57A960 ← sub_56FE80), скриптовые open() переигрываются триггерами заново \
             (KDR-132, аудит 2026-09-10 §9)"
    );
}

/// Баг #4 вживую: клик-открытая ОБЫЧНАЯ дверь перезахода не переживает. `china_town door_02` (дверь к Сам-Ли, `use uo_maindoor`, без ключа, порог 0): «ушёл на другую карту, вернулся — дверь ОТКРЫТА», а в оригинале закрыта и открывается кликом снова.
/// Отряд приезжает с `h_house` (`open`): память не новая игра, мемо читается — и дверь всё равно обязана стоять запертой с запечатанными гексами, `was_used` = true.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn a_click_opened_plain_door_relocks_on_reentry() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
    }
    crate::logic::door_memory::reset_for_tests();
    let assets = Rc::new(Assets::new(base));
    let source =
        GameScene::load(Rc::clone(&assets), "h_house").expect("h_house must load stand-alone");
    let squad = source.squad().clone();
    assert!(!squad.is_empty(), "h_house даёт отряд для перехода");
    drop(source);

    // Заход №1: клик-открыть door_02 (обычная дверь — порог 0, без ключа).
    let mut china = GameScene::open(
        Rc::clone(&assets),
        LoadRequest::new(LevelSource::Name("china_town"))
            .incoming(Incoming {
                combat_flag: None,
                squad,
                landing_point: None,
                camera_pose: None,
                rng: None,
                maps: None,
                purse: None,
                handbook: None,
            })
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("china_town must load with an incoming squad");
    let door = "door_02";
    let cells = china.objects.doors.cells().cells(door).to_vec();
    assert_eq!(
        cells,
        vec![(44, 78)],
        "china_town names `{door}` on one cell"
    );
    let actor = select_a_body_with_wisdom(&mut china);
    assert!(actor > 0, "нужен боец, способный открыть незапертую дверь");
    let actor_number = china.world.selected.expect("помощник выделил бойца");
    assert!(china.debug_teleport_body(actor_number, a_hex_beside(&china, &cells)));
    let door_hex = china
        .world
        .sealed_grid
        .as_ref()
        .and_then(|grid| grid.index(cells[0].0, cells[0].1))
        .expect("the door hex exists");
    china.debug_set_cursor_hex(Some(door_hex));
    assert!(china.debug_use_at_cursor(), "клик открывает door_02");
    assert_eq!(
        china.objects.doors.get(door).map(|state| state.open),
        Some(true)
    );
    let squad = china.squad().clone();
    drop(china);

    // Заход №2: дверь ЗАПЕРТА, гексы запечатаны, мемо «уже вскрывали» на месте.
    let again = GameScene::open(
        assets,
        LoadRequest::new(LevelSource::Name("china_town"))
            .incoming(Incoming {
                combat_flag: None,
                squad,
                landing_point: None,
                camera_pose: None,
                rng: None,
                maps: None,
                purse: None,
                handbook: None,
            })
            .config(&SystemConfig::default())
            .progress(&mut ignore_load_progress),
    )
    .expect("china_town must load with an incoming squad");
    assert_eq!(
        again.objects.doors.get(door).map(|state| state.open),
        Some(false),
        "дверь к Сам-Ли заперта каждым заходом -- наблюдение владельца #4 [ВЕЩ]"
    );
    let sealed_solid = again
        .world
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
        again.objects.doors.was_used(door),
        "мемо «уже вскрывали» пережило перезаход (дерево 1, sub_57A760)"
    );
}

/// Death-ячейка резолвится из КОЛОНКИ ОРУЖИЯ, а не из запасной `Freehands`. Якорь — данные с РАЗНЫМИ колонками смерти: `prostitute.txt` в `Simple Stand` несёт `Freehands`-ячейку `death_01..08` и `Rifle`-ячейку `women_death_01..06`.
/// Мутация «death-ветка всегда в `Freehands`» на `army.txt` невидима (обе колонки — один `new_death_01..08`, замер), а здесь рвёт равенство пулов с независимо отрезолвленными ссылками `Rifle`-колонки.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_death_cell_resolves_from_the_weapon_column_not_freehands() {
    let base = game_dir();
    if !base.is_dir() {
        panic!("KDR game dir unavailable ({})", base.display());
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
    // Сверка по ЗНАЧЕНИЮ с независимо загруженными клипами: подмена колонки внутри death-ветки (или на `civilian`-файл) даёт другой набор клипов.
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

// Формула выстрела.

/// Три числа формулы выстрела читаются из ЗАПИСЕЙ оружия и патрона, а не стоят константами: `k16` несёт `max_scatter 14` и `basic_accuracy 72%`, `standart_army_shell` — `falloff_level 7`, `fiery_army_shell` — доп-тип `flame` (код 6, он же коэффициент фаллоффа урона). С константами `(cone 1.0, falloff 1.0, 0.0)` проверка красная.
#[cfg_attr(not(feature = "scene"), ignore = "нужна игра: --features scene")]
#[test]
fn the_shot_formula_reads_the_weapon_and_cartridge_rows() {
    let scene = real_h_house();
    let weapon = scene
        .level
        .item_tables
        .weapons
        .get("k16")
        .expect("shipped k16 row");
    let army = scene
        .level
        .item_tables
        .ammunition
        .get("standart_army_shell")
        .expect("shipped army cartridge");
    let fiery = scene
        .level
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

/// Удержанный кадр загрузки на уровне: по умолчанию один quad (чёрные поля, как было); с `port.loading.blur_background "1"` перед ним встаёт размытый фон на весь холст, а сам кадр остаётся на прежнем месте (1:1 по центру).
#[test]
fn the_held_loading_frame_gets_a_blurred_backdrop_only_when_the_key_is_on() {
    use crate::core::config::SystemConfig;
    use crate::shell::loading_screen::loading_presentation;
    let mut canvas = Canvas::new(800, 600);
    canvas.fill(0xFF80_4020);
    let plain = loading_presentation(&SystemConfig::parse(""));
    assert_eq!(plain, skin_ui::scene::CanvasPresentation::Native);
    let frame = gpu_scene::loading_frame_ui_in(plain, &canvas, 1600, 1200, 1.0);
    assert_eq!(frame.quads.len(), 1, "умолчание: чёрные поля, как было");
    assert_eq!(frame.quads[0].dst, [400, 300, 1200, 900]);

    let blurred = loading_presentation(&SystemConfig::parse(
        "port.loading.blur_background \"1\"\r\nport.menu.blur_brightness \"100\"\r\n",
    ));
    assert_eq!(
        blurred,
        skin_ui::scene::CanvasPresentation::NativeBlurred(100)
    );
    let frame = gpu_scene::loading_frame_ui_in(blurred, &canvas, 1600, 1200, 1.0);
    assert_eq!(frame.quads.len(), 2);
    assert_eq!(frame.quads[0].dst, [0, 0, 1600, 1200], "фон на всё окно");
    assert_eq!(frame.quads[0].texture, 0);
    assert_eq!(frame.quads[1].dst, [400, 300, 1200, 900]);
    assert_eq!(frame.quads[1].texture, 1);
    assert_eq!(frame.textures.len(), 2);
    // Однотонный кадр при 100% даёт однотонный фон того же цвета (RGBA: R,G,B).
    assert_eq!(
        &frame.textures[0].image.rgba[..4],
        &[0x80, 0x40, 0x20, 0xFF]
    );

    // Окно, которое картинка занимает целиком, полей не имеет — фон не строится.
    let frame = gpu_scene::loading_frame_ui_in(blurred, &canvas, 800, 600, 1.0);
    assert_eq!(frame.quads.len(), 1);
}

/// Ролик на уровне — 1:1 в пикселях поверхности по центру (решение владельца): холст 800×600 при
/// окне 1280×800 логических и множителе 2 (поверхность 2560×1600) занимает 800×600 физических,
/// то есть 400×300 логических со смещением 440×250; прежнее вписывание растягивало его на всё окно.
#[test]
fn the_movie_frame_is_shown_one_to_one_in_surface_pixels() {
    let canvas = Canvas::new(800, 600);
    let frame = gpu_scene::movie_frame_ui(&mut None, &canvas, 1280, 800, 2.0);
    assert_eq!(frame.quads.len(), 1);
    assert_eq!(frame.quads[0].dst, [440, 250, 840, 550]);
    // Окно меньше холста — вписывается вниз, без обрезки.
    let small = gpu_scene::movie_frame_ui(&mut None, &canvas, 640, 400, 1.0);
    assert_eq!(small.quads[0].dst, [53, 0, 586, 400]);
}

/// HD-фильм на уровне: холст 4:3 с множителем больше 1 вписывается во всё окно нецелым множителем (а не 1:1), и картинка слоя уменьшена до вьюпорта.
#[test]
fn an_hd_movie_frame_is_fitted_to_the_window_and_reduced() {
    let mut canvas = Canvas::new(1280, 960);
    canvas.scale = 2;
    canvas.fill(0xFF11_2233);
    // Окно 1600×900 логических, множитель 1: 4:3 вписывается по высоте — 1200×900 со смещением 200.
    let frame = gpu_scene::movie_frame_ui(&mut None, &canvas, 1600, 900, 1.0);
    assert_eq!(frame.quads.len(), 1);
    assert_eq!(frame.quads[0].dst, [200, 0, 1400, 900]);
    let picture = &frame.textures[0].image;
    assert_eq!(
        (picture.width, picture.height),
        (1200, 900),
        "уменьшен до вьюпорта"
    );
    assert_eq!(&picture.rgba[..4], &[0x11, 0x22, 0x33, 0xFF]);
}

/// Кадр ролика как интерфейсный слой: байты RGBA те же, что давала перекладка по пикселю; тот же кадр подряд отдаёт ТОТ ЖЕ `Arc` картинки (проход не заливает его заново), другой — новый.
#[test]
fn the_movie_frame_layer_keeps_its_bytes_and_reuses_an_unchanged_picture() {
    let mut canvas = Canvas::new(5, 3);
    for (index, pixel) in canvas.px.iter_mut().enumerate() {
        let i = index as u32;
        *pixel = (i * 17 % 256) << 24 | (i * 29 % 256) << 16 | (i * 53 % 256) << 8 | (i * 97 % 256);
    }
    let mut cache = None;
    let first = gpu_scene::movie_frame_ui(&mut cache, &canvas, 800, 600, 1.0);
    let expected: Vec<u8> = canvas
        .px
        .iter()
        .flat_map(|&argb| {
            [
                (argb >> 16) as u8,
                (argb >> 8) as u8,
                argb as u8,
                (argb >> 24) as u8,
            ]
        })
        .collect();
    assert_eq!(first.textures[0].image.rgba, expected);
    let again = gpu_scene::movie_frame_ui(&mut cache, &canvas, 800, 600, 1.0);
    assert!(std::sync::Arc::ptr_eq(
        &first.textures[0].image,
        &again.textures[0].image
    ));
    canvas.px[7] ^= 0x0001_0000;
    let changed = gpu_scene::movie_frame_ui(&mut cache, &canvas, 800, 600, 1.0);
    assert!(!std::sync::Arc::ptr_eq(
        &first.textures[0].image,
        &changed.textures[0].image
    ));
}

/// Удержанный HD-кадр загрузки на уровне: вписан во всё окно нецелым множителем 4:3 (родной размер ему не нужен) и уменьшен до размера вьюпорта, а не отдан 3200×2400.
#[test]
fn the_held_hd_loading_frame_is_reduced_to_the_fitted_viewport() {
    use skin_ui::scene::CanvasPresentation as P;
    let mut canvas = Canvas::with_scale(800, 600, 4);
    canvas.fill(0xFF80_4020);
    for mode in [P::Native, P::Letterbox] {
        let frame = gpu_scene::loading_frame_ui_in(mode, &canvas, 1920, 1080, 1.0);
        assert_eq!(frame.quads.len(), 1);
        assert_eq!(frame.quads[0].dst, [240, 0, 1680, 1080], "{mode:?}");
        assert_eq!(
            (
                frame.textures[0].image.width,
                frame.textures[0].image.height
            ),
            (1440, 1080)
        );
        assert_eq!(
            &frame.textures[0].image.rgba[..4],
            &[0x80, 0x40, 0x20, 0xFF]
        );
    }
    // Размытые поля — отдельный первый quad на всё окно, чёткий кадр вторым.
    let frame = gpu_scene::loading_frame_ui_in(P::NativeBlurred(100), &canvas, 1920, 1080, 1.0);
    assert_eq!(frame.quads.len(), 2);
    assert_eq!(frame.quads[0].dst, [0, 0, 1920, 1080]);
    assert_eq!(frame.quads[1].dst, [240, 0, 1680, 1080]);
}
