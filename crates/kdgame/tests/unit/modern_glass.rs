//! YOLO «современное стекло»: узнавание стекла по данным материала и перепись стадий (без GPU и данных игры).

use kdgame::level::assets::DecodedTexture;
use kdgame::level::gpu::modern_glass::{match_glass, FRESNEL_GAIN, FRESNEL_GAIN_MASK};
use kdgame::level::gpu::{
    Floor, PreparedLevel, PreparedStage, SecondLayer, StageInput, StageSource, StageTextureInput,
};
use kdgame::level::shader::{
    AlphaGen, BlendFactor, BlendMode, CullMode, MaterialState, RgbGen, SecondUnitOp, StageUvSet,
    TcModEntry, UnmodeledDirectives,
};
use std::sync::Arc;
use vis::algebra::{Matrix3, Point2, Point3};
use vis_mesh::geometry::Obb3;
use vis_mesh::RenderPiece;

const ALPHA: BlendMode = BlendMode::Blend {
    source: BlendFactor::SrcAlpha,
    destination: BlendFactor::InvSrcAlpha,
};
const ADD: BlendMode = BlendMode::Blend {
    source: BlendFactor::One,
    destination: BlendFactor::One,
};
const MODULATE: BlendMode = BlendMode::Blend {
    source: BlendFactor::DstColor,
    destination: BlendFactor::SrcColor,
};

fn stage(source: StageSource, blend: BlendMode, reflection: bool) -> PreparedStage {
    PreparedStage {
        source,
        blend,
        uv_scale: [1.0, 1.0],
        alpha_test: None,
        depth_write: false,
        depth_equal: false,
        clamp: false,
        reflection,
        no_mipmap: false,
        rgb_gen: RgbGen::None,
        alpha_gen: AlphaGen::None,
        tcmod: Vec::new(),
        zbias: None,
        uv_set: StageUvSet::Surface,
        second: None,
        reflection_fresnel: 0.0,
    }
}

/// Текстура 1×1 с заданной альфой.
fn texture(alpha: u8) -> Arc<DecodedTexture> {
    Arc::new(DecodedTexture::new(1, 1, vec![40, 50, 90, alpha]).unwrap())
}

/// Пул: 0 — подложка/окно с альфой 66 (как `lighted_window`), 1 — отражение, 2 — почти непрозрачная картинка.
fn pool() -> Vec<Arc<DecodedTexture>> {
    vec![texture(66), texture(255), texture(250), texture(66)]
}

/// `cr_glass` «Власти Закона»: чёрная подложка `add`, окно слоем на второй стадии, отражение `add`.
fn cr_glass() -> Vec<PreparedStage> {
    let mut base = stage(StageSource::Texture(1), ADD, false);
    base.second = Some(SecondLayer {
        source: StageSource::Texture(0),
        op: SecondUnitOp::BlendTextureAlpha,
        blend: ALPHA,
        clamp: false,
        uv_set: StageUvSet::SECOND_AS_IS,
        tcmod: Vec::new(),
        no_mipmap: false,
    });
    vec![base, stage(StageSource::Texture(1), ADD, true)]
}

/// Типичное стекло ремастера: окно по альфе, отражение по альфе, лайтмап.
fn remaster_glass() -> Vec<PreparedStage> {
    vec![
        stage(StageSource::Texture(0), ALPHA, false),
        stage(StageSource::Texture(1), ALPHA, true),
        stage(StageSource::Lightmap, MODULATE, false),
    ]
}

#[test]
fn cr_glass_is_recognised_and_its_window_is_the_folded_layer() {
    let found = match_glass(&cr_glass(), &pool()).expect("cr_glass — стекло");
    assert_eq!(
        found.pane_texture, 0,
        "окно — сложенный слой, не чёрная подложка"
    );
    assert_eq!(found.pane_stage, 0);
    assert_eq!(found.reflections, vec![1]);
}

#[test]
fn remaster_glass_is_recognised() {
    let found = match_glass(&remaster_glass(), &pool()).expect("стекло ремастера");
    assert_eq!((found.pane_stage, found.pane_texture), (0, 0));
}

#[test]
fn a_material_without_the_glass_shape_is_left_alone() {
    let pool = pool();
    // Окно здания: непрозрачная база, потом отражение.
    let building = vec![
        stage(StageSource::Texture(0), BlendMode::Opaque, false),
        stage(StageSource::Lightmap, MODULATE, false),
        stage(StageSource::Texture(1), ALPHA, true),
    ];
    assert!(match_glass(&building, &pool).is_none(), "непрозрачная база");
    // Без отражения нечего «делать стеклом».
    let plain = vec![stage(StageSource::Texture(0), ALPHA, false)];
    assert!(match_glass(&plain, &pool).is_none(), "нет отражения");
    // Вода: бегущий tcMod.
    let mut water = remaster_glass();
    water[0].tcmod = vec![TcModEntry::Scroll {
        speed_uv: [0.0, 0.1],
    }];
    assert!(match_glass(&water, &pool).is_none(), "анимированный tcMod");
    // Решётка/трафарет: у окна проверка альфы.
    let mut grille = remaster_glass();
    grille[0].alpha_test = Some(0.5);
    assert!(match_glass(&grille, &pool).is_none(), "проверка альфы");
    // Предмет с альфа-маской: окно почти непрозрачно.
    let mut item = remaster_glass();
    item[0].source = StageSource::Texture(2);
    assert!(
        match_glass(&item, &pool).is_none(),
        "средняя альфа выше порога"
    );
    // Лишняя текстурная стадия (маска, грязь) — неизвестная схема.
    let mut extra = remaster_glass();
    extra.insert(1, stage(StageSource::Texture(3), ALPHA, false));
    assert!(match_glass(&extra, &pool).is_none(), "вторая текстура окна");
}

fn piece() -> RenderPiece {
    RenderPiece {
        name: "pane".into(),
        positions: vec![
            Point3([-0.5, 0.0, -0.5]),
            Point3([0.5, 0.0, -0.5]),
            Point3([0.0, 0.0, 0.5]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.0, 0.0]), Point2([1.0, 0.0]), Point2([0.5, 1.0])],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: Some("glass".into()),
        world: Matrix3([
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]),
    }
}

fn state() -> MaterialState {
    MaterialState {
        blend: BlendMode::Opaque,
        cull: CullMode::None,
        alpha_test: None,
        depth_write: false,
        depth_equal: false,
        lightmapped: true,
        trans: false,
        nonsolid: false,
        no_mipmap: false,
        no_picmip: false,
        clamp: false,
        unmodeled: UnmodeledDirectives::default(),
    }
}

fn input(
    key: &'static str,
    alpha: u8,
    blend: BlendMode,
    reflection: bool,
    lightmap: bool,
    fold: Option<SecondUnitOp>,
) -> StageInput<&'static str, DecodedTexture> {
    StageInput {
        texture: if lightmap {
            StageTextureInput::Lightmap
        } else {
            StageTextureInput::Map {
                key,
                texture: DecodedTexture::new(1, 1, vec![40, 50, 90, alpha]).unwrap(),
            }
        },
        blend,
        uv_scale: [1.0, 1.0],
        alpha_test: None,
        depth_write: false,
        depth_equal: false,
        clamp: false,
        reflection,
        no_mipmap: false,
        rgb_gen: RgbGen::None,
        alpha_gen: AlphaGen::None,
        tcmod: Vec::new(),
        zbias: None,
        uv_set: StageUvSet::Surface,
        fold,
    }
}

fn build(modern: bool) -> PreparedLevel {
    PreparedLevel::from_multistage_pieces_with(
        [(
            piece(),
            state(),
            vec![
                input("window.tga", 66, ALPHA, false, false, None),
                input("sky.tga", 255, MODULATE, true, false, None),
                input("", 0, MODULATE, false, true, None),
            ],
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
        modern,
    )
    .unwrap()
}

#[test]
fn the_switch_off_changes_nothing_and_the_switch_on_rewrites_only_glass() {
    let off = build(false);
    let default = PreparedLevel::from_multistage_pieces(
        [(
            piece(),
            state(),
            vec![
                input("window.tga", 66, ALPHA, false, false, None),
                input("sky.tga", 255, MODULATE, true, false, None),
                input("", 0, MODULATE, false, true, None),
            ],
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap();
    assert_eq!(off.draws, default.draws, "выключено — тот же уровень");
    assert_eq!(off.draws[0].stages.len(), 3);
    assert!(off.draws[0].trace_blocks_override.is_none());
    assert!(off.draws[0]
        .stages
        .iter()
        .all(|stage| stage.reflection_fresnel == 0.0));

    let on = build(true);
    let stages = &on.draws[0].stages;
    assert_eq!(stages.len(), 2, "окно и отражение, лайтмапа нет");
    assert_eq!(stages[0].blend, ALPHA);
    assert!(!stages[0].reflection && stages[0].second.is_none());
    assert_eq!(stages[0].uv_set, StageUvSet::Surface);
    assert!(stages[1].reflection);
    assert_eq!(
        stages[1].blend,
        BlendMode::Blend {
            source: BlendFactor::One,
            destination: BlendFactor::One
        },
        "отражение-модуляция становится прибавкой"
    );
    assert_eq!(stages[1].reflection_fresnel, FRESNEL_GAIN_MASK);
    // Лучи: лайтмап делал это стекло сплошным для трассеров — остаётся таким.
    assert_eq!(on.draws[0].trace_blocks_override, Some(true));
}

#[test]
fn an_alpha_reflection_is_added_through_its_own_alpha_with_the_full_gain() {
    // Окно + отражение по альфе, без лайтмапа.
    let level = PreparedLevel::from_multistage_pieces_with(
        [(
            piece(),
            state(),
            vec![
                input("window.tga", 66, ALPHA, false, false, None),
                input("sky.tga", 255, ALPHA, true, false, None),
            ],
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
        true,
    )
    .unwrap();
    let reflection = &level.draws[0].stages[1];
    assert_eq!(
        reflection.blend,
        BlendMode::Blend {
            source: BlendFactor::SrcAlpha,
            destination: BlendFactor::One
        }
    );
    assert_eq!(reflection.reflection_fresnel, FRESNEL_GAIN);
}

#[test]
fn cr_glass_window_is_drawn_by_surface_uv_not_by_the_missing_second_set() {
    // Слой окна у `cr_glass` читает второй набор UV (его у меша нет); после переписи окно — своя стадия по UV поверхности.
    let level = PreparedLevel::from_multistage_pieces_with(
        [(
            piece(),
            state(),
            vec![
                input("black.tga", 255, ADD, false, false, None),
                input(
                    "window.tga",
                    66,
                    ALPHA,
                    false,
                    false,
                    Some(SecondUnitOp::BlendTextureAlpha),
                ),
                input("sky.tga", 255, ADD, true, false, None),
            ],
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
        true,
    )
    .unwrap();
    let draw = &level.draws[0];
    assert_eq!(draw.stages.len(), 2);
    let StageSource::Texture(index) = draw.stages[0].source else {
        panic!("окно — текстура");
    };
    assert_eq!(level.texture_keys[index], "window.tga");
    assert_eq!(draw.stages[0].uv_set, StageUvSet::Surface);
    assert!(draw.stages[0].second.is_none());
}
