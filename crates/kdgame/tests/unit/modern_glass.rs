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

/// Окно остановки «Китайского квартала» (`windowbigalpha`): рама непрозрачна, середина ≈ 0.57, цвет серо-голубой.
fn framed_pane() -> DecodedTexture {
    const SIDE: usize = 16;
    let mut rgba = Vec::new();
    for y in 0..SIDE {
        for x in 0..SIDE {
            let edge = x == 0 || y == 0 || x == SIDE - 1 || y == SIDE - 1;
            rgba.extend_from_slice(&[92, 102, 108, if edge { 255 } else { 146 }]);
        }
    }
    DecodedTexture::new(SIDE as u32, SIDE as u32, rgba).unwrap()
}

/// Сплошное полотно без рамы (вода): альфа везде 0.5.
fn flat_sheet() -> DecodedTexture {
    DecodedTexture::new(2, 2, [30u8, 60, 90, 128].repeat(4)).unwrap()
}

/// Яркая картинка с той же рамой и прозрачностью (неоновая вывеска): цвет разный.
fn neon_picture() -> DecodedTexture {
    let mut rgba = Vec::new();
    for index in 0..256u32 {
        let (x, y) = (index % 16, index / 16);
        let edge = x == 0 || y == 0 || x == 15 || y == 15;
        let colour = if (x + y) % 2 == 0 {
            [250, 230, 20]
        } else {
            [10, 20, 240]
        };
        rgba.extend_from_slice(&[
            colour[0],
            colour[1],
            colour[2],
            if edge { 255 } else { 146 },
        ]);
    }
    DecodedTexture::new(16, 16, rgba).unwrap()
}

/// Окно с дырами (решётка): половина внутренних пикселей прозрачна.
fn grille() -> DecodedTexture {
    let mut rgba = Vec::new();
    for index in 0..256u32 {
        let (x, y) = (index % 16, index / 16);
        let edge = x == 0 || y == 0 || x == 15 || y == 15;
        let alpha = if edge {
            255
        } else if x % 2 == 0 {
            0
        } else {
            146
        };
        rgba.extend_from_slice(&[92, 102, 108, alpha]);
    }
    DecodedTexture::new(16, 16, rgba).unwrap()
}

fn bare_pool(pane: DecodedTexture) -> Vec<Arc<DecodedTexture>> {
    vec![Arc::new(pane)]
}

/// `MetroGlassShad`: окно по альфе и лайтмап, стадии отражения нет.
fn bus_stop_glass() -> Vec<PreparedStage> {
    vec![
        stage(StageSource::Texture(0), ALPHA, false),
        stage(StageSource::Lightmap, MODULATE, false),
    ]
}

/// `MetroGlass_2Shad`: то же окно, но данные нарисовали его непрозрачным (`ONE ZERO`).
fn bus_stop_cracked_glass() -> Vec<PreparedStage> {
    vec![
        stage(StageSource::Texture(0), BlendMode::Opaque, false),
        stage(StageSource::Lightmap, MODULATE, false),
    ]
}

#[test]
fn a_framed_pane_without_a_reflection_stage_is_glass() {
    let found = match_glass(&bus_stop_glass(), &bare_pool(framed_pane()))
        .expect("окно с рамой — стекло и без отражения");
    assert!(found.reflections.is_empty(), "стадии отражения нет");
    assert_eq!((found.pane_stage, found.pane_texture), (0, 0));
    let cracked = match_glass(&bus_stop_cracked_glass(), &bare_pool(framed_pane()))
        .expect("то же окно, нарисованное непрозрачным");
    assert_eq!(cracked.pane_texture, 0);
}

#[test]
fn only_a_framed_translucent_pane_counts_without_a_reflection_stage() {
    for (what, texture) in [
        ("полотно без рамы (вода)", flat_sheet()),
        ("яркая картинка (вывеска)", neon_picture()),
        ("решётка с дырами", grille()),
    ] {
        assert!(
            match_glass(&bus_stop_glass(), &bare_pool(texture)).is_none(),
            "{what}: не окно"
        );
    }
    // Непрозрачный материал со сплошной текстурой (стена с альфа-каналом) не трогается.
    let solid = DecodedTexture::new(2, 2, [90u8, 90, 90, 255].repeat(4)).unwrap();
    assert!(match_glass(&bus_stop_cracked_glass(), &bare_pool(solid)).is_none());
    // Бегущий tcMod и проверка альфы по-прежнему исключают.
    let mut scrolling = bus_stop_glass();
    scrolling[0].tcmod = vec![TcModEntry::Scroll {
        speed_uv: [0.0, 0.1],
    }];
    assert!(match_glass(&scrolling, &bare_pool(framed_pane())).is_none());
    let mut tested = bus_stop_glass();
    tested[0].alpha_test = Some(0.5);
    assert!(match_glass(&tested, &bare_pool(framed_pane())).is_none());
    // Лишняя текстурная стадия — неизвестная схема.
    let mut extra = bus_stop_glass();
    extra.insert(1, stage(StageSource::Texture(0), ALPHA, false));
    assert!(match_glass(&extra, &bare_pool(framed_pane())).is_none());
}

fn pane_input(
    key: &'static str,
    texture: DecodedTexture,
    blend: BlendMode,
    lightmap: bool,
) -> StageInput<&'static str, DecodedTexture> {
    let mut stage = input(key, 255, blend, false, lightmap, None);
    if !lightmap {
        stage.texture = StageTextureInput::Map { key, texture };
    }
    stage
}

/// Уровень «остановка + стекло с отражением по соседству»; `with_neighbour` — есть ли отражающее стекло (образец отражения).
fn bus_stop_level(modern: bool, with_neighbour: bool) -> PreparedLevel {
    let mut pieces = vec![(
        piece(),
        state(),
        vec![
            pane_input("pane.tga", framed_pane(), ALPHA, false),
            pane_input("", framed_pane(), MODULATE, true),
        ],
        Floor::Unassigned,
    )];
    if with_neighbour {
        pieces.push((
            piece(),
            state(),
            vec![
                input("window.tga", 66, ALPHA, false, false, None),
                input("sky.tga", 255, MODULATE, true, false, None),
            ],
            Floor::Unassigned,
        ));
    }
    PreparedLevel::from_multistage_pieces_with(pieces, Obb3::aabb([0.0; 3], [1.0; 3]), modern)
        .unwrap()
}

#[test]
fn the_bus_stop_pane_gets_the_level_reflection_and_stays_solid_for_rays() {
    let off = bus_stop_level(false, true);
    assert_eq!(off.draws[0].stages.len(), 2, "выключено — окно и лайтмап");
    assert!(off.draws[0].trace_blocks_override.is_none());

    let on = bus_stop_level(true, true);
    let stages = &on.draws[0].stages;
    assert_eq!(stages.len(), 2, "окно и отражение");
    assert_eq!(stages[0].blend, ALPHA);
    assert!(!stages[0].reflection);
    assert!(stages[1].reflection && stages[1].reflection_fresnel > 0.0);
    // Отражение — то же, что у стекла по соседству.
    assert_eq!(stages[1], on.draws[1].stages[1]);
    assert_eq!(on.draws[0].trace_blocks_override, Some(true));
}

#[test]
fn without_any_reflecting_glass_on_the_level_the_pane_is_left_alone() {
    let on = bus_stop_level(true, false);
    let off = bus_stop_level(false, false);
    assert_eq!(
        on.draws, off.draws,
        "образца отражения нет — ничего не меняется"
    );
}

#[test]
fn an_opaque_cracked_pane_becomes_translucent_and_keeps_its_scale() {
    // Legacy-путь: одна непрозрачная стадия (свёрнутая пара с лайтмапом), как у `MetroGlass_2Shad`.
    let legacy = PreparedLevel::from_pieces(
        [(
            piece(),
            "crash.tga".to_owned(),
            framed_pane(),
            [2.0, 3.0],
            MaterialState {
                lightmapped: false,
                ..state()
            },
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap();
    assert!(legacy.draws[0].folds_lightmap);
    let neighbour = bus_stop_level(true, true);
    let mut merged = legacy.merge(neighbour).unwrap();
    // До правки — как данные: непрозрачно.
    assert_eq!(merged.draws[0].stages[0].blend, BlendMode::Opaque);
    merged.modernize_opaque_panes();
    let draw = &merged.draws[0];
    assert_eq!(draw.stages.len(), 2);
    assert_eq!(draw.stages[0].blend, ALPHA, "окно прозрачно");
    assert!(draw.stages[1].reflection);
    assert!(!draw.folds_lightmap, "теперь общий путь");
    assert_eq!(
        draw.stages[0].tcmod,
        vec![TcModEntry::Scale {
            scale_uv: [2.0, 3.0]
        }],
        "масштаб материала не потерян"
    );
    assert_eq!(draw.trace_blocks_override, Some(true), "для лучей сплошное");
}
