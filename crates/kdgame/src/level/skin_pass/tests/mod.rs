use super::*;
use crate::level::assets::DecodedTexture;
use crate::level::shader::BlendMode;
use crate::model::skel::{Bone as SkelBone, PositionKey, RotationKey, Skel, Track};
use crate::model::skn2::{BoneBind, Skin, SkinPiece, SkinVertex as SknVertex, Skinning};
use crate::testkit::gpu::try_test_device as test_device;

/// Один кусок, одна вершина, целиком (вес `1.0`) на кость `"bone"` со смещением `(1, 0, 0)` — хватает, чтобы [`update_moves_the_deformed_vertex_when_the_clock_advances`] различил два момента; индекс — вырожденный треугольник (0,0,0): фикстура проверяет только деформацию.
fn one_bone_one_vertex_mesh() -> SkinMesh {
    let piece = SkinPiece {
        name: "test_material".to_owned(),
        vertices: vec![SknVertex {
            position: [0.0; 3],
            normal: [0.0; 3],
            uv: [0.0, 0.0],
        }],
        indices: vec![0, 0, 0],
    };
    let mut bone_slots: [String; 5] = Default::default();
    bone_slots[0] = "bone".to_owned();
    let bind = BoneBind {
        bone_slots,
        pad0: 0,
        pad1: 0,
    };
    let skinning = Skinning {
        bucket_counts: [1, 0, 0, 0, 0],
        block_b: [0; 5],
        aux: 0,
        weight_blocks: [
            vec![vec![1.0, 0.0, 0.0, 1.0, 0.0]],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        binds: vec![bind],
    };
    let skin = Skin {
        payload_size: 0,
        version: 0x8001,
        pieces: vec![piece],
        skinning,
    };
    SkinMesh::build(&skin).expect("valid fixture mesh")
}

/// Клип: кость `"bone"` идёт прямо от `(0,0,0)` при `t=0` до `(20,0,0)` при `t=10` (тождественный поворот).
fn moving_clip() -> Clip {
    let skel = Skel {
        version: 0x8001,
        root: Track::default(),
        bones: vec![SkelBone {
            name: "bone".to_owned(),
            track: Track {
                rotation: vec![RotationKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    w: 1.0,
                }],
                position: vec![
                    PositionKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    PositionKey {
                        time: 10.0,
                        x: 20.0,
                        y: 0.0,
                        z: 0.0,
                    },
                ],
            },
        }],
    };
    Clip::from_skel(skel)
}

/// Клип: кость `"bone"` не движется; пустой трек даёт `(0,0,0)`/тождество в любой момент (`crate::model::pose::sample_position`/`sample_rotation`), поэтому длительность `0.0` — цикл `Instance::update` прерывается на `duration <= 0.0`, пул из одного такого клипа не переключается и не смешивается, и тест изолирует остальное в `update` (трансформ размещения/поворота).
fn static_clip() -> Clip {
    let skel = Skel {
        version: 0x8001,
        root: Track::default(),
        bones: vec![SkelBone {
            name: "bone".to_owned(),
            track: Track::default(),
        }],
    };
    Clip::from_skel(skel)
}

/// Клип: кость в фиксированной `(x, 0, 0)` всю (нулевую) длительность — как [`static_clip`], но с позицией по выбору, чтобы два клипа различались.
fn constant_position_clip(x: f32) -> Clip {
    let skel = Skel {
        version: 0x8001,
        root: Track::default(),
        bones: vec![SkelBone {
            name: "bone".to_owned(),
            track: Track {
                rotation: vec![RotationKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    w: 1.0,
                }],
                position: vec![PositionKey {
                    time: 0.0,
                    x,
                    y: 0.0,
                    z: 0.0,
                }],
            },
        }],
    };
    Clip::from_skel(skel)
}

/// Клип: кость в фиксированной `(x, 0, 0)` всю НЕнулевую `duration` (два одинаковых ключа, `t = 0` и `t = duration`): в отличие от [`constant_position_clip`] этот ЗАКАНЧИВАЕТСЯ и диспетчеризуется (цикл `Instance::update` прерывается только на `duration <= 0.0`), но позиция постоянна, так что КОГДА происходит переключение, считать не нужно.
fn finishing_clip(x: f32, duration: f32) -> Clip {
    let skel = Skel {
        version: 0x8001,
        root: Track::default(),
        bones: vec![SkelBone {
            name: "bone".to_owned(),
            track: Track {
                rotation: vec![RotationKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    w: 1.0,
                }],
                position: vec![
                    PositionKey {
                        time: 0.0,
                        x,
                        y: 0.0,
                        z: 0.0,
                    },
                    PositionKey {
                        time: duration,
                        x,
                        y: 0.0,
                        z: 0.0,
                    },
                ],
            },
        }],
    };
    Clip::from_skel(skel)
}

/// Клип: кость идёт от `(0,0,0)` при `t=0` до `(end_x,0,0)` при `t=duration`; короткая `duration` позволяет закончить быстро.
fn moving_clip_of_duration(end_x: f32, duration: f32) -> Clip {
    let skel = Skel {
        version: 0x8001,
        root: Track::default(),
        bones: vec![SkelBone {
            name: "bone".to_owned(),
            track: Track {
                rotation: vec![RotationKey {
                    time: 0.0,
                    x: 0.0,
                    y: 0.0,
                    z: 0.0,
                    w: 1.0,
                }],
                position: vec![
                    PositionKey {
                        time: 0.0,
                        x: 0.0,
                        y: 0.0,
                        z: 0.0,
                    },
                    PositionKey {
                        time: duration,
                        x: end_x,
                        y: 0.0,
                        z: 0.0,
                    },
                ],
            },
        }],
    };
    Clip::from_skel(skel)
}

/// Строит [`SkinPass`] из одного вида и одного экземпляра над [`one_bone_one_vertex_mesh`] для тестов, варьирующих `clip_pool`/`position`/`facing_degrees`/`rng_seed`; `None` (пропуск) как у [`test_device`].
fn build_test_pass(
    clip_pool: Vec<Arc<Clip>>,
    position: [f32; 3],
    facing_degrees: f32,
    rng_seed: u32,
) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
    build_test_pass_with_lazy(clip_pool, Vec::new(), position, facing_degrees, rng_seed)
}

/// Как [`build_test_pass`], но через [`SkinPass::create_with_idle_pools`] с явным `lazy_pool` — для тестов диспетчеризации покоя.
fn build_test_pass_with_lazy(
    stay_pool: Vec<Arc<Clip>>,
    lazy_pool: Vec<Arc<Clip>>,
    position: [f32; 3],
    facing_degrees: f32,
    rng_seed: u32,
) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
    let (device, queue) = test_device()?;
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let mesh = Arc::new(one_bone_one_vertex_mesh());
    let texture = DecodedTexture::checkerboard();
    let kinds = vec![SkinKindSetup {
        mesh: Arc::clone(&mesh),
        materials: vec![SkinMaterialSetup {
            name: "test_material",
            texture: &texture,
            blend: BlendMode::Opaque,
            alpha_test: None,
        }],
    }];
    let instances = vec![IdleInstanceSetup {
        base: SkinInstanceSetup {
            kind: 0,
            clip_pool: Arc::from(stay_pool),
            position,
            facing_degrees,
            rng_seed,
        },
        lazy_pool: Arc::from(lazy_pool),
        // Тесты Stay/Lazy действий `Walk`/`Run`/`Turn` не просят, пустой пул им безразличен; ходьба/бег/поворот — [`build_test_pass_with_idle_pools`].
        walk_pool: Arc::from(Vec::new()),
        run_pool: Arc::from(Vec::new()),
        turn_pool: Arc::from(Vec::new()),
        shoot_pool: Arc::from(Vec::new()),
        shoot_recoil_pool: Arc::from(Vec::new()),
        hurt_pool: Arc::from(Vec::new()),
        fall_pool: Arc::from(Vec::new()),
        death_pool: Arc::from(Vec::new()),
        held_kind: None,
    }];
    let pass = SkinPass::create_with_idle_pools(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        kinds,
        instances,
    );
    Some((device, queue, pass))
}

/// Как [`build_test_pass_with_lazy`], с явными `walk_pool`/`run_pool`/`turn_pool` — для тестов `request_action`/`set_character_action`, где телу есть во что переключаться.
#[allow(clippy::too_many_arguments)]
fn build_test_pass_with_idle_pools(
    stay_pool: Vec<Arc<Clip>>,
    lazy_pool: Vec<Arc<Clip>>,
    walk_pool: Vec<Arc<Clip>>,
    run_pool: Vec<Arc<Clip>>,
    turn_pool: Vec<Arc<Clip>>,
    position: [f32; 3],
    facing_degrees: f32,
    rng_seed: u32,
) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
    let (device, queue) = test_device()?;
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let mesh = Arc::new(one_bone_one_vertex_mesh());
    let texture = DecodedTexture::checkerboard();
    let kinds = vec![SkinKindSetup {
        mesh: Arc::clone(&mesh),
        materials: vec![SkinMaterialSetup {
            name: "test_material",
            texture: &texture,
            blend: BlendMode::Opaque,
            alpha_test: None,
        }],
    }];
    let instances = vec![IdleInstanceSetup {
        base: SkinInstanceSetup {
            kind: 0,
            clip_pool: Arc::from(stay_pool),
            position,
            facing_degrees,
            rng_seed,
        },
        lazy_pool: Arc::from(lazy_pool),
        walk_pool: Arc::from(walk_pool),
        run_pool: Arc::from(run_pool),
        turn_pool: Arc::from(turn_pool),
        shoot_pool: Arc::from(Vec::new()),
        shoot_recoil_pool: Arc::from(Vec::new()),
        hurt_pool: Arc::from(Vec::new()),
        fall_pool: Arc::from(Vec::new()),
        death_pool: Arc::from(Vec::new()),
        held_kind: None,
    }];
    let pass = SkinPass::create_with_idle_pools(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        kinds,
        instances,
    );
    Some((device, queue, pass))
}

/// `Instance::create` не должен игнорировать `facing_degrees` (жёсткий [`Quat::IDENTITY`] оставлял бы все прочие тесты зелёными — ни один не брал ненулевой курс со смещённой bind-позой): смещение `(1, 0, 0)` [`one_bone_one_vertex_mesh`] при повороте на 90° вокруг `+Z` обязано лечь в `(0, 1, 0)`.
#[test]
fn instance_create_applies_facing_degrees_as_a_real_rotation_about_z() {
    let Some((_device, queue, mut pass)) =
        build_test_pass(vec![Arc::new(static_clip())], [0.0, 0.0, 0.0], 90.0, 1)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    let expected = Vec3::new(0.0, 1.0, 0.0);
    assert!(
        (vertex - expected).length() < 1e-4,
        "a 90 degree facing must rotate the fixture's (1, 0, 0) offset to (0, 1, 0): got \
             {vertex:?}"
    );
}

/// `Instance::create` не должен жёстко брать `clip_pool[0]` (вместо `rng.next_below(clip_count)`): остальные тесты берут пул из одного клипа или не смотрят, КАКОЙ клип играл. `rng_seed: 2` выбран так, что `Lehmer::new(2).next_below(2) == 1` (сверено шагом Парка–Миллера, `logic::rng`): ПЕРВЫЙ жребий выбирает `clip_pool[1]`.
#[test]
fn instance_create_picks_its_first_clip_from_the_rng_not_always_index_zero() {
    let clip_pool = vec![
        Arc::new(constant_position_clip(0.0)),
        Arc::new(constant_position_clip(100.0)),
    ];
    // Зерно 22245, а не 2: целочисленный жребий движка (`sub_50B8E0`) делит состояние на `0x7FFFFFFE / n` ДО остатка, поэтому при `n = 2` единицу даёт только состояние верхней половины домена; 22245 — наименьшее зерно с таким первым шагом.
    let Some((_device, queue, mut pass)) = build_test_pass(clip_pool, [0.0, 0.0, 0.0], 0.0, 22245)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    // Фиксированное bind-смещение фикстуры `(1, 0, 0)` ложится поверх позиции выбранной кости.
    assert!(
        (vertex.x - 101.0).abs() < 1e-4,
        "первый `next_below(2)` при зерне 22245 равен 1, значит играть должен `clip_pool[1]` \
             (кость в x=100), а не `clip_pool[0]` (кость в x=0): получено {vertex:?}"
    );
}

/// Живая `game.anispeed` должна доходить до СЭМПЛЕРА, а не просто храниться в проходе. Сторона логики `crate::level::scene` делит корневое движение на то же число ([`crate::logic::movement::walking_speed`]); принятый и проигнорированный [`SkinPass::set_anispeed`] гнал бы тела по карте со скоростью конфига при ногах на умолчании компиляции — «ноги не совпадают с путём» ([`DEFAULT_ANISPEED`]), которое проверка самого значения конфига не поймает.
///
/// [`moving_clip`] двигает кость `(0,0,0) -> (20,0,0)` за `duration()` `10.0`, позиция линейна по `raw_time = clock * anispeed`: при `clock = 1.0` `anispeed 1.5` даёт `3.0`, `anispeed 3.0` (что `Options.exe` пишет в `system.cfg`) — `6.0`; bind-смещение `(1, 0, 0)` сверху.
#[test]
fn set_anispeed_changes_the_pose_the_sampler_lands_on() {
    let expect_x = |anispeed: Option<f32>, clock: f32| -> Option<f32> {
        let (_device, queue, mut pass) =
            build_test_pass(vec![Arc::new(moving_clip())], [0.0, 0.0, 0.0], 0.0, 1)?;
        if let Some(anispeed) = anispeed {
            pass.set_anispeed(anispeed);
        }
        pass.update(&queue, clock);
        let x = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex")
            .x;
        Some(x)
    };
    let Some(shipped) = expect_x(None, 1.0) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    assert!(
        (shipped - 4.0).abs() < 1e-3,
        "an untouched pass must still run at the registry default 1.5 (20 * 1.5/10 + 1 = 4.0), \
             got {shipped}"
    );
    let doubled = expect_x(Some(3.0), 1.0).expect("the adapter was there a moment ago");
    assert!(
        (doubled - 7.0).abs() < 1e-3,
        "at anispeed 3.0 the same instant must sample twice as far along the clip \
             (20 * 3.0/10 + 1 = 7.0), got {doubled} -- the value never reached `Clip::sample`"
    );
    // Значение, замораживающее или разворачивающее воспроизведение, отвергается, не хранится (`set_anispeed`).
    let guarded = expect_x(Some(0.0), 1.0).expect("the adapter was there a moment ago");
    assert!((guarded - shipped).abs() < 1e-3, "got {guarded}");
    let guarded = expect_x(Some(f32::NAN), 1.0).expect("the adapter was there a moment ago");
    assert!((guarded - shipped).abs() < 1e-3, "got {guarded}");
}

/// `update` обязан брать смешанную позу в окне активного кросс-фейда (иначе мутация, всегда берущая несмешанную `pose`, оставляла остальные тесты зелёными). Пул из одного клипа [`moving_clip`] (`(0,0,0)` → `(20,0,0)` за `10.0`, `DEFAULT_ANISPEED = 1.5`, проход `10.0 / 1.5 = 6.6667` с) перевыбирает тот же клип на петле, поэтому `clock_seconds = 6.8` лежит на `0.2` (масштабированных) после детерминированного переключения, внутри окна `0.5` `Clip::blend_duration`.
#[test]
fn update_blends_the_previous_clips_frozen_pose_into_the_new_one_after_a_switch() {
    let Some((_device, queue, mut pass)) =
        build_test_pass(vec![Arc::new(moving_clip())], [0.0, 0.0, 0.0], 0.0, 1)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 6.8);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    // Ожидание руками: один прыжок `update` от создания к `6.8` проходит дроссель покоя (`6.8 - 0.0 >= idle::UPDATE_THROTTLE_SECONDS`), переключение происходит. Закончившаяся петля заморозила кость на (20, 0, 0); пул `Stay` из одного клипа (`lazy_pool` пуст, жребий `Stay -> Lazy` падает обратно в `Stay`) — тот же клип стартует заново: новая петля с raw_time=0.2 даёт кость (0.4, 0, 0); вес смешивания по РЕАЛЬНОМУ времени: прошло `0.2 / 1.5 = 2/15` с из окна `min(0.9, 0.9 * 10 / 1.5)` = `0.9` с, вес `2/13.5 = 0.148`: `20 * 0.852 + 0.4 * 0.148 = 17.096`, плюс bind `(1, 0, 0)` → `18.0963...` (смешивание по масштабированному времени дало бы `16.6444`); несмешанное чтение дало бы `0.4 + 1 = 1.4`.
    assert!(
        (vertex.x - 18.0963).abs() < 1e-2,
        "the cross-fade must still be blending in the previous clip's frozen pose at this \
             instant: got {vertex:?}, expected x near 18.0963 (an unblended `1.4` would mean the \
             cross-fade never ran)"
    );
}

/// Размещение должно доходить до ЗАГРУЖЕННОЙ вершины: тесты «поза верна» проверяют CPU-поле [`super::gpu::PlacedCharacterInstance::position`], и замена `world = self.rotation * *position + self.position` на `self.rotation * *position` оставляла их зелёными. Здесь проверяется ЗАГРУЖЕННЫЙ вывод `character_world_vertices`: при тождественном повороте (`facing_degrees: 0.0`) и кости в локальном начале клипа при `t = 0.0` (`moving_clip`) вершина фикстуры деформируется в bind-смещение `(1, 0, 0)` ([`one_bone_one_vertex_mesh`]) в ЛОКАЛЬНОМ пространстве, мировая вершина обязана быть [`Instance::position`] плюс это смещение.
#[test]
fn update_applies_the_body_s_world_placement_to_the_uploaded_vertex() {
    let Some((device, queue)) = test_device() else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let mesh = Arc::new(one_bone_one_vertex_mesh());
    let clip = Arc::new(moving_clip());
    let texture = DecodedTexture::checkerboard();
    let kinds = vec![SkinKindSetup {
        mesh: Arc::clone(&mesh),
        materials: vec![SkinMaterialSetup {
            name: "test_material",
            texture: &texture,
            blend: BlendMode::Opaque,
            alpha_test: None,
        }],
    }];
    let placement = [10.0, 5.0, -3.0];
    let instances = vec![SkinInstanceSetup {
        kind: 0,
        clip_pool: Arc::from(vec![Arc::clone(&clip)]),
        position: placement,
        facing_degrees: 0.0,
        rng_seed: 1,
    }];
    let mut pass = SkinPass::create(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        kinds,
        instances,
    );

    pass.update(&queue, 0.0);
    let world_vertices: Vec<Vec3> = pass.character_world_vertices(0).collect();
    // Bind-смещение фикстуры `(1, 0, 0)`, кость в локальном начале клипа при `t = 0.0` (`moving_clip`): локальная вершина `(1, 0, 0)`, мировое размещение — поверх.
    let expected = Vec3::from(placement) + Vec3::new(1.0, 0.0, 0.0);

    assert_eq!(
        world_vertices,
        vec![expected],
        "the fixture's one vertex deforms to (1, 0, 0) in local space at t=0, so its UPLOADED \
             world position must be exactly the body's placement offset by that -- dropping `+ \
             self.position` from `update` would leave this at (1, 0, 0) instead"
    );
}

/// Первый клип [`Instance::create`] берётся из `Action::Stay`, а не `Action::Lazy` (и поля [`IdleInstanceSetup`] в `stay_pool`/`lazy_pool` не перепутаны): иначе тест прочёл бы отличительную позицию `Lazy` (`999`) вместо `Stay` (`100`). Оба пула нулевой длительности (`constant_position_clip`) — тест изолирует, на каком пуле стартует свежее тело.
#[test]
fn a_fresh_body_defaults_to_the_stay_pool_not_lazy() {
    let stay_pool = vec![Arc::new(constant_position_clip(100.0))];
    let lazy_pool = vec![Arc::new(constant_position_clip(999.0))];
    let Some((_device, queue, mut pass)) =
        build_test_pass_with_lazy(stay_pool, lazy_pool, [0.0, 0.0, 0.0], 0.0, 1)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 101.0).abs() < 1e-4,
        "a fresh body must default to Action::Stay's pool (bone at x=100, +1 bind offset = \
             101), not Lazy's (x=999): got {vertex:?}"
    );
}

/// Дроссель `Instance::update` (1/3 с) нельзя убрать: цикл проверки конца клипа каждый кадр (прежняя форма) уже ко ВТОРОМУ утверждению переключил бы клип и сдвинул позицию с замороженной. `Stay`-клип фикстуры кончается за `0.137 / 1.5 = 0.091` с, `idle::UPDATE_THROTTLE_SECONDS` ≈ `0.333`: вызов при `clock = 0.3` далеко за концом клипа, но до первого момента, когда дроссель вообще пускает проверку — рендер обязан держать последний кадр клипа.
#[test]
fn a_finished_clip_freezes_until_the_throttle_allows_a_dispatch_check() {
    // ДВИЖУЩИЙСЯ клип, не постоянный: перезапуск даёт заметно иную позицию, чем заморозка на последнем кадре — тест отличает «заморожен» от «тихо переключился» (мутация без дросселя проходила против клипа с постоянной позицией). `0.137`, не круглое `0.1`: цикл догоняния ниже перезапускает клип несколько раз, длительность, делящая часы нацело, посадила бы последний перезапуск ровно на границу (`raw_time == 0`) и совпала бы с замороженным значением случайно (ловушка, от которой у `sub_44AF50` настоящий джиттер — «свой дроссель» в модуле).
    let stay_pool = vec![Arc::new(moving_clip_of_duration(100.0, 0.137))];
    let Some((_device, queue, mut pass)) = build_test_pass(stay_pool, [0.0, 0.0, 0.0], 0.0, 1)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    // За концом клипа (raw_time = 0.28 * 1.5 = 0.42 > 0.137), но дроссель ещё НЕ срабатывал (0.28 < idle::UPDATE_THROTTLE_SECONDS): рендер держит ПОСЛЕДНИЙ кадр (x=100, +1 bind = 101), не перезапускает.
    pass.update(&queue, 0.28);
    let frozen = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (frozen.x - 101.0).abs() < 1e-3,
        "a finished clip must freeze at its own last frame (bone x=100, +1 bind offset = 101) \
             until the throttle allows a dispatch check: got {frozen:?}"
    );

    // За дросселем (0.9 >= idle::UPDATE_THROTTLE_SECONDS): проверка наконец идёт (возможно несколько раз, догоняя циклы, `MAX_CLIP_SWITCHES_PER_UPDATE`) и садит посреди заново стартовавшего (и ещё смешиваемого) клипа, а не на замороженном конце — заморозка выше не была вечной.
    pass.update(&queue, 0.9);
    let after_dispatch = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (after_dispatch.x - frozen.x).abs() > 1.0,
        "once the throttle allows it, the body must actually resume (a mid-cycle/blended \
             position, not still pinned to the frozen {frozen:?}): got {after_dispatch:?}"
    );
}

/// У нарисованного тела в кадре дросселя нет: `sub_44AF50` при `+0x248 && +0x249` пропускает сравнение времени и проверяет конец клипа каждый кадр. Тот же кадр `0.28`, на котором тело БЕЗ флага ещё заморожено на последней позе ([`a_finished_clip_freezes_until_the_throttle_allows_a_dispatch_check`]), у такого тела уже перезапустил клип.
#[test]
fn a_drawn_body_in_frame_is_not_throttled_and_restarts_a_finished_clip_at_once() {
    let stay_pool = vec![Arc::new(moving_clip_of_duration(100.0, 0.137))];
    let Some((_device, queue, mut pass)) = build_test_pass(stay_pool, [0.0, 0.0, 0.0], 0.0, 1)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.set_unthrottled(&[0]);
    pass.update(&queue, 0.28);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 101.0).abs() > 1.0,
        "a drawn in-frame body must not freeze at the clip end (101) while waiting for the throttle: got {vertex:?}"
    );
}

/// Проводка между [`Instance`] и `crate::logic::idle` (вероятность и невозможность `Lazy -> Lazy` покрыты статистически в `crate::logic::idle`): тело, чей `Stay`-клип кончился и жребий удался, обязано начать играть ОТДЕЛЬНЫЙ `Lazy`-пул. Подмена `Action::Lazy`/`Action::Stay` в [`Instance::pool_for`] или устаревший `current_action` в `idle::dispatch` дали бы позицию `Stay` (`0`) вместо `Lazy` (`500`).
#[test]
fn a_successful_stay_to_lazy_roll_actually_plays_the_distinct_lazy_pool() {
    // Ищем зерно, чьё ПЕРВОЕ вращение жребия конца клипа удаётся, повторяя три розыгрыша `Instance`: один на выбор первого клипа из пула `Stay` в один клип (`rng.next_below(clip_count)`, всегда `0`, имитируется розыгрышем той же формы); один на джиттер срабатывания дросселя (`idle::throttle_jitter_seconds` ДО цикла диспетчера); затем `Stay -> Lazy` у `idle::dispatch`.
    let seed = (1u32..10_000)
        .find(|&seed| {
            let mut rng = Lehmer::new(seed);
            let _ = rng.next_below(1);
            let _ = idle::throttle_jitter_seconds(&mut rng);
            matches!(
                idle::dispatch(Action::Stay, &mut rng),
                DispatchOutcome::Switch {
                    action: Action::Lazy
                }
            )
        })
        .expect("~6.1% of seeds succeed; 10_000 seeds must contain at least one");

    // `Stay` длительностью 0.1 (масштабированных) кончается за 0.1 / 1.5 = 0.067 с, задолго до разрешения дросселя, поэтому переключение идёт на ПЕРВОМ вызове за `idle::UPDATE_THROTTLE_SECONDS`. `Lazy` 2.0 — не успеет кончиться (и вернуться в `Stay`) к моменту выборки.
    let stay_pool = vec![Arc::new(finishing_clip(0.0, 0.1))];
    let lazy_pool = vec![Arc::new(finishing_clip(500.0, 2.0))];
    let Some((_device, queue, mut pass)) =
        build_test_pass_with_lazy(stay_pool, lazy_pool, [0.0, 0.0, 0.0], 0.0, seed)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    // За дросселем (0.4 >= idle::UPDATE_THROTTLE_SECONDS): `Stay` давно кончился (raw_time = 0.6 > 0.1), проверка идёт, жребий (зерно гарантирует успех) и переключение на Lazy.
    pass.update(&queue, 0.4);
    // За собственным окном смешивания Lazy 0.9 с (`idle::requested_blend_seconds(Lazy)`, предел `Clip::blend_duration` `1.8` — применяется несрезанный `0.9`): переключение оставило `clip_start_clock` на `0.067`, РЕАЛЬНОЕ время с него `1.2 - 0.067 = 1.13` с больше `0.9` (Lazy 2.0 кончится лишь через `2.0 / 1.5 = 1.33` с), смешивание целиком села на Lazy, а не усредняет замороженный Stay.
    pass.update(&queue, 1.2);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 501.0).abs() < 1e-2,
        "a successful Stay -> Lazy roll must actually play the Lazy pool (bone x=500, +1 bind \
             offset = 501), not remain on Stay's (x=0): got {vertex:?}"
    );
}

/// Переход `Stay -> Lazy` отдаётся сцене РОВНО один раз ({ПСК sub_448B40} бит `1` играет реплику на смене состояния): повторный вызов без нового перехода пуст.
#[test]
fn a_stay_to_lazy_switch_is_reported_exactly_once() {
    let seed = (1u32..10_000)
        .find(|&seed| {
            let mut rng = Lehmer::new(seed);
            let _ = rng.next_below(1);
            let _ = idle::throttle_jitter_seconds(&mut rng);
            matches!(
                idle::dispatch(Action::Stay, &mut rng),
                DispatchOutcome::Switch {
                    action: Action::Lazy
                }
            )
        })
        .expect("~6.1% of seeds succeed; 10_000 seeds must contain at least one");
    let stay_pool = vec![Arc::new(finishing_clip(0.0, 0.1))];
    let lazy_pool = vec![Arc::new(finishing_clip(500.0, 2.0))];
    let Some((_device, queue, mut pass)) =
        build_test_pass_with_lazy(stay_pool, lazy_pool, [0.0, 0.0, 0.0], 0.0, seed)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.4);
    assert_eq!(pass.take_lazy_entries(), vec![0], "переход замечен");
    assert!(pass.take_lazy_entries().is_empty(), "и отдан один раз");
}

/// Тело, впервые обновлённое на позднем часе уровня (пересборка `GpuLevel` посреди хода рождает свежие инстансы с началом клипа `0`), НЕ догоняет пропущенные клипы жребиями: оригинал бросает `rand() < 2000` ровно по одному разу за конец клипа, а цикл догоняния давал до 64 бросков (~98% «Lazy» на каждое тело) и реплику `lazy` от всего населения разом. {ДИЗ sub_443880/sub_44AF50}: один вызов на проверку, клип перезапускается от «сейчас».
#[test]
fn a_fresh_body_updated_late_does_not_roll_dice_for_the_missed_clips() {
    let mut lazy_entries = 0;
    for seed in 1..=40 {
        let stay_pool = vec![Arc::new(finishing_clip(0.0, 0.1))];
        let lazy_pool = vec![Arc::new(finishing_clip(500.0, 2.0))];
        let Some((_device, queue, mut pass)) =
            build_test_pass_with_lazy(stay_pool, lazy_pool, [0.0, 0.0, 0.0], 0.0, seed)
        else {
            crate::testkit::skip::no_data("no wgpu adapter");
            return;
        };
        pass.update(&queue, 600.0);
        lazy_entries += pass.take_lazy_entries().len();
    }
    assert_eq!(
        lazy_entries, 0,
        "пропущенное время не превращается в жребии Stay -> Lazy"
    );
}

// `set_character_action`/`request_action` (`sub_448B40`).

/// Свежее тело по умолчанию `Stay` ([`a_fresh_body_defaults_to_the_stay_pool_not_lazy`]); один `set_character_action(Walk)` обязан переключить на ОТДЕЛЬНЫЙ пул `Walk` без ожидания конца клипа (автодиспетчеризация `Instance::update` этого не делает: `Action::Walk` недостижим через `ONE_SHOT_MASK` в `crate::logic::idle::dispatch`). Подмена действия в `pool_for`/`resolved_next_action` или no-op `request_action` независимо от `should_restart` дали бы позицию `Stay` (`0`) вместо `Walk` (`500`).
#[test]
fn set_character_action_switches_a_standing_body_straight_into_its_walk_pool() {
    let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
    let walk_pool = vec![Arc::new(constant_position_clip(500.0))];
    let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
        stay_pool,
        Vec::new(),
        walk_pool,
        Vec::new(),
        Vec::new(),
        [0.0, 0.0, 0.0],
        0.0,
        1,
    ) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    pass.set_character_action(0, Action::Walk, 0.0);
    // За собственным смешиванием `Walk` (`idle::requested_blend_seconds(Walk)` = 0.5 с, без среза: клип фикстуры нулевой длительности): переключение села.
    pass.update(&queue, 0.6);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 501.0).abs() < 1e-2,
        "requesting Action::Walk must actually play the Walk pool (bone x=500, +1 bind offset \
             = 501), not remain on Stay's (x=0): got {vertex:?}"
    );
}

/// То же переключение строкой ниже по матрице вида: `Action::Run` играет СВОЙ пул `Run`, не `Walk` и не `Stay` — рендерная половина «бег берёт строку `Run`» (`crate::logic::movement::action_for`). Три пула несут три разные позиции, чтобы схлопывание `Run` на соседа было видно неверным числом.
#[test]
fn set_character_action_run_plays_the_run_pool_not_the_walk_pool() {
    let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
    let walk_pool = vec![Arc::new(constant_position_clip(500.0))];
    let run_pool = vec![Arc::new(constant_position_clip(900.0))];
    let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
        stay_pool,
        Vec::new(),
        walk_pool,
        run_pool,
        Vec::new(),
        [0.0, 0.0, 0.0],
        0.0,
        1,
    ) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    pass.set_character_action(0, Action::Run, 0.0);
    pass.update(&queue, 0.6);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 901.0).abs() < 1e-2,
        "requesting Action::Run must play the Run pool (bone x=900, +1 bind offset = 901), \
             not the Walk pool's 501 and not Stay's 1: got {vertex:?}"
    );
}

/// Свой запасной вариант пустого пула (как у `Lazy`/`Turn`): тело с пустой ячейкой `Run` падает в `Stay`, а не в панику по индексу. Для настоящего тела недостижимо (`crate::logic::movepoints::can_run` не пускает в `Gait::Run` при пустом пуле), но `request_action` от этого зависеть не должен.
#[test]
fn requesting_run_with_an_empty_run_pool_falls_back_to_stay() {
    let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
    let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
        stay_pool,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        [0.0, 0.0, 0.0],
        0.0,
        1,
    ) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    pass.set_character_action(0, Action::Run, 0.0);
    pass.update(&queue, 0.6);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 1.0).abs() < 1e-2,
        "an empty Run pool must fall back to Stay (bone x=0, +1 bind offset = 1): got {vertex:?}"
    );
}

/// Пока тело идёт, автодиспетчеризация ЦИКЛИЧЕСКОЙ группы `Instance::update` (ветка `Walk`/`Turn`/`Run` у `crate::logic::idle::dispatch`) держит то же действие, лишь перевыбирая вариант: до `set_character_action` ничто не гоняло `idle::dispatch(Action::Walk, ..)` вживую. Пул `Walk` с короткой длительностью и двумя РАЗНЫМИ позициями показывает перевыбор (клип кончается, берётся, возможно, другой, но остаётся `Action::Walk`), а не падение в `Stay`.
#[test]
fn a_walking_body_rerolls_within_the_walk_pool_instead_of_falling_back_to_stay() {
    let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
    let walk_pool = vec![
        Arc::new(finishing_clip(500.0, 0.1)),
        Arc::new(finishing_clip(600.0, 0.1)),
    ];
    let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
        stay_pool,
        Vec::new(),
        walk_pool,
        Vec::new(),
        Vec::new(),
        [0.0, 0.0, 0.0],
        0.0,
        1,
    ) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.set_character_action(0, Action::Walk, 0.0);
    // Клип `Walk` (реальные 0.05 с) давно кончился к первому разрешению дросселя (~0.333 с); несколько `update` дают циклу догоняния `MAX_CLIP_SWITCHES_PER_UPDATE` хотя бы раз перебросить жребий.
    pass.update(&queue, 0.5);
    pass.update(&queue, 1.0);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 501.0).abs() < 1e-2 || (vertex.x - 601.0).abs() < 1e-2,
        "a body left walking must keep playing a Walk-pool clip (500 or 600, +1 bind offset), \
             never fall back to Stay's x=0: got {vertex:?}"
    );
}

/// Защита `should_restart` от повтора: тот же запрос действия, что тело уже играет, не перезапускает клип — позиция остаётся на СВОЁМ серединном значении после повторного `set_character_action(Walk)`, как зовёт ходок (`crate::level::scene::GameScene`) каждый кадр движения.
#[test]
fn repeating_the_same_action_request_does_not_restart_the_clip() {
    let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
    // Достаточно долгий (6.7 с реальных при anispeed 1.5), чтобы не кончиться и не перебросить жребий в ходе теста — изолирует «перезапустил ли сам повтор».
    let walk_pool = vec![Arc::new(moving_clip_of_duration(100.0, 10.0))];
    let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
        stay_pool,
        Vec::new(),
        walk_pool,
        Vec::new(),
        Vec::new(),
        [0.0, 0.0, 0.0],
        0.0,
        1,
    ) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.set_character_action(0, Action::Walk, 0.0);
    pass.update(&queue, 2.0);
    let mid_playback = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    // Повторный запрос уже играющего действия в ПОЗДНИЙ момент: перезапуск откинул бы следующий сэмпл к началу клипа (x около 0), а не продолжил бы с `mid_playback`.
    pass.set_character_action(0, Action::Walk, 2.0);
    pass.update(&queue, 2.1);
    let after_repeat = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        after_repeat.x > mid_playback.x,
        "a repeated same-action request must not restart the clip (position must keep \
             advancing, not snap back toward its start): mid={mid_playback:?} \
             after_repeat={after_repeat:?}"
    );
}

/// Свой запасной вариант пустого пула (как у `Lazy`): `Action::Turn` для тела без `turn_pool` разрешается в `Stay`, не паникует и не индексирует пустой срез.
#[test]
fn requesting_turn_with_an_empty_turn_pool_falls_back_to_stay() {
    let stay_pool = vec![Arc::new(constant_position_clip(100.0))];
    let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
        stay_pool,
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        [0.0, 0.0, 0.0],
        0.0,
        1,
    ) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    pass.set_character_action(0, Action::Turn, 0.0);
    pass.update(&queue, 0.6);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 101.0).abs() < 1e-2,
        "an empty Turn pool must fall back to Stay (bone x=100, +1 bind offset = 101), not \
             panic or read a different pool: got {vertex:?}"
    );
}

/// Последнее звено цепочки симптома: `Action::Shoot` и `Action::ShootRecoil` играют СВОИ пулы, а не падают в `Stay`. `GameScene::advance_active_shot` толкает эти два действия (анимкоды `12` и `13` таблицы `sub_545CF0`); всё выше доказывало лишь, что их ПРОСИЛИ — этот тест доказывает другую позу. Пулы подменяются швом `sub_449800` ([`SkinPass::set_character_stance_pools`]), конструктор шире не делается.
#[test]
fn requesting_the_shoot_rows_plays_the_shoot_pools_and_not_stay() {
    let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
    let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
        stay_pool.clone(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
        [0.0, 0.0, 0.0],
        0.0,
        1,
    ) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.set_character_stance_pools(
        0,
        StancePools {
            stay: Arc::from(stay_pool),
            lazy: Arc::from(Vec::new()),
            walk: Arc::from(Vec::new()),
            run: Arc::from(Vec::new()),
            turn: Arc::from(Vec::new()),
            shoot: Arc::from(vec![Arc::new(constant_position_clip(300.0))]),
            shoot_recoil: Arc::from(vec![Arc::new(constant_position_clip(700.0))]),
            hurt: Arc::from(Vec::new()),
            fall: Arc::from(Vec::new()),
            death: Arc::from(Vec::new()),
        },
        0.0,
    );
    // Анимкод 12: оружие поднимается.
    pass.set_character_action(0, Action::Shoot, 0.0);
    pass.update(&queue, 0.6);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 301.0).abs() < 1e-2,
        "Action::Shoot must play the Shoot pool (bone x=300, +1 bind offset), not Stay's 1: \
             got {vertex:?}"
    );
    // Анимкод 13: выстрел. Ещё ДРУГОЙ пул, перезапускаемый (`idle::RETRIGGERABLE_MASK`) — поэтому каждая пуля очереди проигрывает его заново.
    pass.set_character_action(0, Action::ShootRecoil, 0.6);
    pass.update(&queue, 1.2);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 701.0).abs() < 1e-2,
        "Action::ShootRecoil must play the Shoot Recoil pool (bone x=700, +1 bind offset): \
             got {vertex:?}"
    );
}

/// Переход `Walk` → `Stay` (момент «пришёл» ходока, `GameScene::take_stopped_movement_action`) тоже перезапускает клип `Stay` (`idle::RETRIGGERABLE_MASK`): ДРУГАЯ половина защиты [`repeating_the_same_action_request_does_not_restart_the_clip`] — иное действие перезапускает всегда (`idle::should_restart`).
#[test]
fn stopping_a_walk_switches_back_to_the_distinct_stay_pool() {
    let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
    let walk_pool = vec![Arc::new(constant_position_clip(500.0))];
    let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
        stay_pool,
        Vec::new(),
        walk_pool,
        Vec::new(),
        Vec::new(),
        [0.0, 0.0, 0.0],
        0.0,
        1,
    ) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.set_character_action(0, Action::Walk, 0.0);
    pass.update(&queue, 0.6);
    pass.set_character_action(0, Action::Stay, 0.6);
    pass.update(&queue, 1.2);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 1.0).abs() < 1e-2,
        "stopping must switch back to Stay (bone x=0, +1 bind offset = 1), not remain on \
             Walk's x=500: got {vertex:?}"
    );
}

// Удерживаемый предмет (`sub_444CB0`).

/// Единственная вершина предмета в локальном пространстве `Bip01 R Hand`; ненулевая более чем по одной оси, чтобы мутация, роняющая ось, не прошла случайно.
const PROP_LOCAL: Vec3 = Vec3::new(0.5, 0.0, 0.0);
/// Локальное смещение второго предмета — неравное [`PROP_LOCAL`] по каждой оси: живая смена видна по единственной вершине.
const SECOND_PROP_LOCAL: Vec3 = Vec3::new(-0.25, 0.75, 0.4);
/// Где `Bip01 R Hand` тела в пространстве модели. НЕ на оси `+Z`: вне оси `objWorld ∘ bone` и `bone ∘ objWorld` различаются при повороте вокруг `+Z` (на вертикальном смещении коммутируют, перестановка порядка проскочила бы).
const HAND_BONE_POSITION: Vec3 = Vec3::new(0.3, 0.0, 1.2);
/// Где ДРУГАЯ кость тела — далеко от [`HAND_BONE_POSITION`]: привязка предмета не к той кости очевидна.
const OTHER_BONE_POSITION: Vec3 = Vec3::new(0.0, 0.0, -7.0);

/// Один кусок, одна вершина, вес `1.0` на названную кость, смещение [`PROP_LOCAL`] — [`one_bone_one_vertex_mesh`] с параметрами кости и смещения; такова форма каждого шипнутого `.SKIN` оружия (одна кость `Bip01 R Hand`, одно влияние на вершину, вес 1.0, `SkinMesh::rest_positions`).
fn prop_mesh(bone: &str) -> SkinMesh {
    prop_mesh_at(bone, PROP_LOCAL)
}

/// [`prop_mesh`] с параметром смещения: второй вид предмета, различимый по месту единственной вершины — доказывает, что [`SkinPass::set_held_kind`] сменил геометрию, а не индекс.
fn prop_mesh_at(bone: &str, local: Vec3) -> SkinMesh {
    let piece = SkinPiece {
        name: "prop_material".to_owned(),
        vertices: vec![SknVertex {
            position: [0.0; 3],
            normal: [0.0; 3],
            uv: [0.0, 0.0],
        }],
        indices: vec![0, 0, 0],
    };
    let mut bone_slots: [String; 5] = Default::default();
    bone_slots[0] = bone.to_owned();
    let skinning = Skinning {
        bucket_counts: [1, 0, 0, 0, 0],
        block_b: [0; 5],
        aux: 0,
        weight_blocks: [
            vec![vec![local.x, local.y, local.z, 1.0, 0.0]],
            vec![],
            vec![],
            vec![],
            vec![],
        ],
        binds: vec![BoneBind {
            bone_slots,
            pad0: 0,
            pad1: 0,
        }],
    };
    let skin = Skin {
        payload_size: 0,
        version: 0x8001,
        pieces: vec![piece],
        skinning,
    };
    SkinMesh::build(&skin).expect("valid prop fixture mesh")
}

/// Клип нулевой длительности с костью тела (`"bone"` в [`OTHER_BONE_POSITION`]) и, если `with_hand`, костью `Bip01 R Hand` в [`HAND_BONE_POSITION`]; повороты тождественные, `transform_point` — `local + position`, ожидание считается руками. `with_hand: false` — шипнутый случай `mor_*` (клип без трека руки).
fn body_clip_with_hand(with_hand: bool) -> Clip {
    let identity_track = |position: Vec3| Track {
        rotation: vec![RotationKey {
            time: 0.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            w: 1.0,
        }],
        position: vec![PositionKey {
            time: 0.0,
            x: position.x,
            y: position.y,
            z: position.z,
        }],
    };
    let mut bones = vec![SkelBone {
        name: "bone".to_owned(),
        track: identity_track(OTHER_BONE_POSITION),
    }];
    if with_hand {
        bones.push(SkelBone {
            // Нарочно не тот регистр, каким `HELD_ITEM_BONE` пишется: поиск без учёта регистра (`Pose::index_of`), корпусу он нужен.
            name: "BIP01 R HAND".to_owned(),
            track: identity_track(HAND_BONE_POSITION),
        });
    }
    Clip::from_skel(Skel {
        version: 0x8001,
        root: Track::default(),
        bones,
    })
}

/// [`SkinPass`] из двух видов и одного экземпляра: вид 0 — тело ([`one_bone_one_vertex_mesh`]), вид 1 — предмет в руках единственного экземпляра.
fn build_held_test_pass(
    prop_bone: &str,
    with_hand: bool,
    position: [f32; 3],
    facing_degrees: f32,
) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
    let (device, queue) = test_device()?;
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let texture = DecodedTexture::checkerboard();
    let kinds = vec![
        SkinKindSetup {
            mesh: Arc::new(one_bone_one_vertex_mesh()),
            materials: vec![SkinMaterialSetup {
                name: "test_material",
                texture: &texture,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        },
        SkinKindSetup {
            mesh: Arc::new(prop_mesh(prop_bone)),
            materials: vec![SkinMaterialSetup {
                name: "prop_material",
                texture: &texture,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        },
        // Вид 2 — ВТОРОЙ предмет, который при построении никто не держит: его `rest` НЕ строится `create_with_idle_pools`; `SkinPass::set_held_kind` строит его при первом использовании, и тело на нём рисуется в `SECOND_PROP_LOCAL`, а не в [`PROP_LOCAL`].
        SkinKindSetup {
            mesh: Arc::new(prop_mesh_at(prop_bone, SECOND_PROP_LOCAL)),
            materials: vec![SkinMaterialSetup {
                name: "second_prop_material",
                texture: &texture,
                blend: BlendMode::Opaque,
                alpha_test: None,
            }],
        },
    ];
    let instances = vec![IdleInstanceSetup {
        base: SkinInstanceSetup {
            kind: 0,
            clip_pool: Arc::from(vec![Arc::new(body_clip_with_hand(with_hand))]),
            position,
            facing_degrees,
            rng_seed: 1,
        },
        lazy_pool: Arc::from(Vec::new()),
        walk_pool: Arc::from(Vec::new()),
        run_pool: Arc::from(Vec::new()),
        turn_pool: Arc::from(Vec::new()),
        shoot_pool: Arc::from(Vec::new()),
        shoot_recoil_pool: Arc::from(Vec::new()),
        hurt_pool: Arc::from(Vec::new()),
        fall_pool: Arc::from(Vec::new()),
        death_pool: Arc::from(Vec::new()),
        held_kind: Some(1),
    }];
    let pass = SkinPass::create_with_idle_pools(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        kinds,
        instances,
    );
    Some((device, queue, pass))
}

/// Вся цепочка `sub_444CB0`: мировая позиция удерживаемого предмета = `objWorld ∘ boneMatrix ∘ localPoint`, и ничего больше. Все множители нетривиальны и некоммутируют — один assert ломается тремя мутациями из имён тестов:
/// * без матрицы кости (размещение одним `objWorld`) теряется `1.2` по `z`;
/// * перестановка порядка (`bone ∘ objWorld`) оставляет `x` на `10.3` вместо `10.0`, потому что [`HAND_BONE_POSITION`] вне оси поворота;
/// * чтение позиции вершины с диска вместо смещений влияний теряет [`PROP_LOCAL`], то есть `0.5` по `y` после курса 90°.
#[test]
fn a_held_prop_lands_at_objworld_times_bonematrix_times_its_local_offset() {
    let position = [10.0, 20.0, 30.0];
    let facing_degrees = 90.0;
    let Some((_device, queue, mut pass)) =
        build_held_test_pass(HELD_ITEM_BONE_FIXTURE, true, position, facing_degrees)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);

    // Выписано из чисел фикстуры, а не вызовом проверяемого кода: тождественный поворот кости делает `transform_point` сложением, матрица объекта — поворот вокруг `+Z`, затем сдвиг.
    let expected = Quat::from_rotation_z(facing_degrees.to_radians())
        * (HAND_BONE_POSITION + PROP_LOCAL)
        + Vec3::from(position);
    let got = pass
        .held_prop_world_vertices(0)
        .next()
        .expect("the one instance holds the one-vertex prop");
    assert!(
        (got - expected).length() < 1e-4,
        "held prop must land at objWorld * bone * local = {expected:?}, got {got:?}"
    );
}

/// Кость — `"Bip01 R Hand"` и никакая другая. Имя СОБСТВЕННОЙ кости предмета на место не влияет (`sub_444CB0` зашивает кость владельца, меш предмета здесь — непозированная геометрия): «услужливая» привязка меша к позе тела по имени послала бы предмет в [`OTHER_BONE_POSITION`].
#[test]
fn a_held_props_own_bone_name_does_not_choose_the_attachment_bone() {
    let position = [10.0, 20.0, 30.0];
    let facing_degrees = 90.0;
    let Some((_device, queue, mut pass)) =
        build_held_test_pass("bone", true, position, facing_degrees)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    let expected = Quat::from_rotation_z(facing_degrees.to_radians())
        * (HAND_BONE_POSITION + PROP_LOCAL)
        + Vec3::from(position);
    let got = pass
        .held_prop_world_vertices(0)
        .next()
        .expect("the one instance holds the one-vertex prop");
    assert!(
        (got - expected).length() < 1e-4,
        "a prop whose own bone is called \"bone\" must still hang off the WIELDER's \
             {HELD_ITEM_BONE_FIXTURE:?}: expected {expected:?}, got {got:?}"
    );
}

/// Тело, чей клип не несёт трека `Bip01 R Hand` (шипнутые `mor_*`), не рисует предмет вовсе, а не сваливает его в свой origin.
#[test]
fn a_body_whose_clip_has_no_hand_bone_draws_no_prop() {
    let Some((_device, queue, mut pass)) =
        build_held_test_pass(HELD_ITEM_BONE_FIXTURE, false, [10.0, 20.0, 30.0], 90.0)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    assert_eq!(
        pass.held_prop_world_vertices(0).count(),
        0,
        "a clip with no {HELD_ITEM_BONE_FIXTURE:?} must leave the prop undrawn"
    );
    // САМО тело рисуется: нет кости руки — не повод ронять владельца.
    assert_eq!(pass.character_world_vertices(0).count(), 1);
}

/// Меш, текстуры и индексные буферы предмета — на ВИД, не на тело: `held_prop_stats` считает покадровый буфер (он на тело), `stats` — только тела. Охраняет бюджет «49 моделей на 434 тела» от правки, давшей каждому телу свою копию меша.
#[test]
fn held_prop_stats_count_bodies_and_their_prop_vertices() {
    let Some((_device, queue, mut pass)) =
        build_held_test_pass(HELD_ITEM_BONE_FIXTURE, true, [0.0, 0.0, 0.0], 0.0)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    assert_eq!(pass.held_prop_stats(), (1, 1));
    // Вид предмета — не лишнее тело: `stats` считает экземпляры, он один.
    assert_eq!(pass.stats().0, 1);
}

/// GPU-половина «модель в руке следует за АКТИВНЫМ предметом» (`sub_548020`, {ДИЗ} `0x548098 push 0x305` / `0x54809F call 0x516A10`). Три факта:
/// 1. смена — настоящая геометрия, а не переименованный индекс: единственная вершина уходит из [`PROP_LOCAL`] в [`SECOND_PROP_LOCAL`] через ту же цепочку `objWorld ∘ bone`;
/// 2. предмет, который никто не держал при построении (вид 2, `rest` не строился), работает: [`SkinPass::set_held_kind`] строит его при первом использовании;
/// 3. `None` опустошает руку — ветка `sub_548020` без активного предмета.
#[test]
fn the_held_prop_can_be_swapped_after_construction() {
    let position = [10.0, 20.0, 30.0];
    let facing_degrees = 90.0;
    let Some((device, queue, mut pass)) =
        build_held_test_pass(HELD_ITEM_BONE_FIXTURE, true, position, facing_degrees)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    assert_eq!(pass.held_kind(0), Some(1), "built holding kind 1");

    let place = |local: Vec3| {
        Quat::from_rotation_z(facing_degrees.to_radians()) * (HAND_BONE_POSITION + local)
            + Vec3::from(position)
    };
    let first = pass
        .held_prop_world_vertices(0)
        .next()
        .expect("the body holds the one-vertex prop");
    assert!((first - place(PROP_LOCAL)).length() < 1e-4);

    // 1 + 2: на вид, который никто не держал.
    pass.set_held_kind(&device, 0, Some(2));
    assert_eq!(pass.held_kind(0), Some(2));
    pass.update(&queue, 0.0);
    let second = pass
        .held_prop_world_vertices(0)
        .next()
        .expect("the swapped-in prop draws");
    assert!(
        (second - place(SECOND_PROP_LOCAL)).length() < 1e-4,
        "the swapped prop must draw its OWN geometry, got {second:?}"
    );
    assert!(
        (second - first).length() > 1e-3,
        "a swap that changed nothing on screen is the defect, not the fix"
    );

    // 3: пустая рука.
    pass.set_held_kind(&device, 0, None);
    assert_eq!(pass.held_kind(0), None);
    pass.update(&queue, 0.0);
    assert_eq!(pass.held_prop_world_vertices(0).count(), 0);

    // ...и обратно, из ничего, для тела, не державшего ничего.
    pass.set_held_kind(&device, 0, Some(1));
    pass.update(&queue, 0.0);
    let back = pass
        .held_prop_world_vertices(0)
        .next()
        .expect("an empty hand can be filled again");
    assert!((back - place(PROP_LOCAL)).length() < 1e-4);
}

/// Живая смена облика тела (`sub_449430`, броня надета/снята): меш другого вида ложится на ТУ ЖЕ позу, клип и место не сбрасываются, тот же вид и негодные индексы — no-op.
#[test]
fn a_body_can_change_its_look_after_construction() {
    let position = [10.0, 20.0, 30.0];
    let facing_degrees = 90.0;
    let Some((device, queue, mut pass)) =
        build_held_test_pass(HELD_ITEM_BONE_FIXTURE, true, position, facing_degrees)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    assert_eq!(pass.character_kind(0), Some(0));
    let place = |local: Vec3| {
        Quat::from_rotation_z(facing_degrees.to_radians()) * (OTHER_BONE_POSITION + local)
            + Vec3::from(position)
    };
    // Меш второго вида привязан к кости руки (так построен `build_held_test_pass`), поэтому и ложится на неё.
    let place_on_hand = |local: Vec3| {
        Quat::from_rotation_z(facing_degrees.to_radians()) * (HAND_BONE_POSITION + local)
            + Vec3::from(position)
    };
    let before = pass.character_world_vertices(0).next().expect("one vertex");
    assert!((before - place(Vec3::new(1.0, 0.0, 0.0))).length() < 1e-4);

    pass.set_character_kind(&device, 0, 2);
    assert_eq!(pass.character_kind(0), Some(2));
    pass.update(&queue, 0.0);
    let after = pass.character_world_vertices(0).next().expect("one vertex");
    assert!(
        (after - place_on_hand(SECOND_PROP_LOCAL)).length() < 1e-4,
        "the body must draw the NEW mesh on the same pose, got {after:?}"
    );

    // Негодное не ломает тело.
    pass.set_character_kind(&device, 0, 99);
    pass.set_character_kind(&device, 7, 1);
    assert_eq!(pass.character_kind(0), Some(2));
    // Предмет в руке пережил смену облика.
    assert_eq!(pass.held_kind(0), Some(1));
    // Обратно.
    pass.set_character_kind(&device, 0, 0);
    pass.update(&queue, 0.0);
    let back = pass.character_world_vertices(0).next().expect("one vertex");
    assert!((back - before).length() < 1e-4);
}

/// Написано иначе, чем [`crate::model::attachment::HELD_ITEM_BONE`], нарочно: тесты проверяют кость, которую зашивает ДВИЖОК, а импорт константы скрыл бы её мутацию.
const HELD_ITEM_BONE_FIXTURE: &str = "Bip01 R Hand";

// Строка `Death`: мёртвое тело играет свою ячейку смерти, вариант выбран ОДИН раз на стороне логики и переигрывается восстановлениями, пустая ячейка вырождается в `Stay`.

/// Одна строка стойки, чья ячейка `Death` несёт отличную позу (кость x=400) против `stay` (x=0); прочие ячейки пусты, как у большинства шипнутых строк.
fn build_pass_with_death_pool(
    death_pool: Vec<Arc<Clip>>,
    rng_seed: u32,
) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
    let (device, queue, mut pass) = build_test_pass(
        vec![Arc::new(constant_position_clip(0.0))],
        [0.0, 0.0, 0.0],
        0.0,
        rng_seed,
    )?;
    pass.set_character_stance_pools(
        0,
        StancePools {
            stay: Arc::from(vec![Arc::new(constant_position_clip(0.0))]),
            lazy: Arc::from(Vec::new()),
            walk: Arc::from(Vec::new()),
            run: Arc::from(Vec::new()),
            turn: Arc::from(Vec::new()),
            shoot: Arc::from(Vec::new()),
            shoot_recoil: Arc::from(Vec::new()),
            hurt: Arc::from(Vec::new()),
            fall: Arc::from(Vec::new()),
            death: Arc::from(death_pool),
        },
        0.0,
    );
    Some((device, queue, pass))
}

/// Последний приказ стратегии смерти (`{ДИЗ 0x5823B0..0x5823B9}`, анимкод 3) ставит тело В ячейку смерти, а не оставляет на стоячем покое: вершина из клипа `Death` (x=400, +1 bind), не `Stay` (x=0). Выпавшая ветка `Action::Death` в [`Instance::pool_for`] играла бы `Stay`.
#[test]
fn a_dead_body_plays_the_death_pool_and_not_stay() {
    let Some((_device, queue, mut pass)) =
        build_pass_with_death_pool(vec![Arc::new(constant_position_clip(400.0))], 1)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.set_character_action_clip(0, Action::Death, 0.0, Some(0));
    pass.update(&queue, 0.1);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert_eq!(
        pass.character_clip(0),
        Some((Action::Death, 0)),
        "тело должно играть строку Death, а не запасную Stay"
    );
    assert!(
        (vertex.x - 401.0).abs() < 1e-2,
        "Action::Death must play the Death pool (bone x=400, +1 bind offset), not Stay's 1: \
             got {vertex:?}"
    );
}

/// Факт 6: оригинал держит ВЫБРАННЫЙ вариант клипа на сущности (`+0x160`, `{ДИЗ 0x44A107..0x44A10E}`), пересборка его переигрывает; порт несёт его через ОБА шва переключения. Закреплённый индекс побеждает собственный жребий экземпляра даже когда тот выбрал бы иначе (`rng_seed: 4` первым даёт клип 0 на пуле из трёх — закреплено утверждением ветки `None`). Запрос или восстановление, игнорирующие `fixed_clip`, перебросили бы жребий и дали клип 0, не закреплённый 2.
#[test]
fn a_pinned_death_clip_wins_over_the_instance_roll_in_both_seams() {
    let death_pool = vec![
        Arc::new(constant_position_clip(400.0)),
        Arc::new(constant_position_clip(500.0)),
        Arc::new(constant_position_clip(600.0)),
    ];
    let Some((_device, queue, mut pass)) = build_pass_with_death_pool(death_pool, 4) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    // Приказ смерти с закреплённым логикой вариантом: ровно клип 2 на ПЕРВОМ (с кросс-фейдом, формы `sub_448B40`) переключении.
    pass.set_character_action_clip(0, Action::Death, 0.0, Some(2));
    pass.update(&queue, 0.1);
    assert_eq!(
        pass.character_clip(0),
        Some((Action::Death, 2)),
        "заказ смерти обязан играть ВЫБРАННЫЙ клип, а не бросать жребий инстанса"
    );
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!((vertex.x - 601.0).abs() < 1e-2, "got {vertex:?}");
    // Проверка различителя ниже: СОБСТВЕННЫЙ жребий тела (зерно 4) садит на клип 0.
    pass.restore_character_action(0, Action::Death, 1.0, None);
    pass.update(&queue, 1.1);
    assert_eq!(
        pass.character_clip(0),
        Some((Action::Death, 0)),
        "the un-pinned roll must differ from the pinned variant, or this proves nothing"
    );
    // Восстановление в стиле пересборки с закреплённым вариантом: снова ровно клип 2.
    pass.restore_character_action(0, Action::Death, 5.0, Some(2));
    pass.update(&queue, 5.1);
    assert_eq!(
        pass.character_clip(0),
        Some((Action::Death, 2)),
        "труп обязан переиграть ВЫБРАННЫЙ клип смерти, а не перебросить жребий"
    );
}

/// Записанное вырождение: ПУСТАЯ ячейка смерти (пустая строка `Death` шипнутого блока `Suit`; `sub_44A000` оставляет пустую ячейку играющей ничего) разрешает приказ смерти в `Stay` и замирает. Закрепление из НЕпустой ячейки не должно ронять путь рендера и против вырожденной строки.
#[test]
fn an_empty_death_cell_degrades_to_stay_and_a_foreign_pin_does_not_panic() {
    let Some((_device, queue, mut pass)) = build_pass_with_death_pool(Vec::new(), 1) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.set_character_action_clip(0, Action::Death, 0.0, Some(0));
    pass.update(&queue, 0.1);
    assert_eq!(
        pass.character_clip(0).map(|(action, _)| action),
        Some(Action::Stay),
        "пустая death-ячейка обязана отфолбэкаться на Stay (записанная деградация)"
    );
    // Тот же приказ через шов восстановления; закрепление вне диапазона запасного пула: вырождение, не паника.
    pass.restore_character_action(0, Action::Death, 2.0, Some(3));
    pass.update(&queue, 2.1);
    assert_eq!(
        pass.character_clip(0).map(|(action, _)| action),
        Some(Action::Stay)
    );
}

/// Ходьба не замирает на конце клипа: у движущегося тела проверка конца клипа идёт на каждом кадре, дроссель `sub_44AF50` (`0.333` с) — только у тела без маршрута (`this+44 == 0`). Замирание на последнем кадре до `0.333` с давало «коньки» (тело едет, ноги стоят).
#[test]
fn a_walking_body_keeps_animating_through_clip_ends_without_a_freeze() {
    let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
    let walk_pool = vec![Arc::new(moving_clip_of_duration(100.0, 0.137))];
    let Some((_device, queue, mut pass)) = build_test_pass_with_idle_pools(
        stay_pool,
        Vec::new(),
        walk_pool,
        Vec::new(),
        Vec::new(),
        [0.0, 0.0, 0.0],
        0.0,
        1,
    ) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    pass.set_character_action(0, Action::Walk, 0.0);
    let mut previous: Option<f32> = None;
    for step in 0..30 {
        let clock = 1.0 + step as f32 * 0.02;
        pass.update(&queue, clock);
        let x = pass
            .character_world_vertices(0)
            .next()
            .expect("one instance, one vertex")
            .x;
        if let Some(previous) = previous {
            assert!(
                (x - previous).abs() > 1e-3,
                "the walk pose froze between clock {} and {clock}: x stayed {x}",
                clock - 0.02
            );
        }
        previous = Some(x);
    }
}

/// Труп, обновлённый через долгую паузу (пересборка, снимок сцены), держит ПОСЛЕДНЮЮ позу смерти: замирающий клип не перезапускается защитой от пропущенного времени — иначе падение крутилось по кругу (run.log 2026-10-07: `клип=Death#7 t=2.60/1.60`, затем `t=1.57`, `t=0.96`).
#[test]
fn a_corpse_updated_after_a_long_pause_holds_its_last_death_pose() {
    let Some((_device, queue, mut pass)) =
        build_pass_with_death_pool(vec![Arc::new(moving_clip_of_duration(100.0, 1.0))], 1)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    pass.set_character_action_clip(0, Action::Death, 0.0, Some(0));
    pass.update(&queue, 0.5);
    pass.update(&queue, 30.0);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    assert!(
        (vertex.x - 101.0).abs() < 1.0,
        "труп обязан лежать в конце клипа смерти (x≈101), а не начинать падение заново: {vertex:?}"
    );
}

/// Пирамида вида из камеры в `eye`, смотрящей в `target` (правая система, `Z` вверх), как её строит рендер.
fn frustum_looking_at(eye: Vec3, target: Vec3) -> Mat4 {
    Mat4::perspective_rh(0.7, 16.0 / 9.0, 0.5, 200.0) * Mat4::look_at_rh(eye, target, Vec3::Z)
}

/// Что наружу видно про тело: вершины, треугольники, сводка (клип, время, габарит).
fn observable(pass: &SkinPass, index: usize, clock: f32) -> (Vec<Vec3>, Vec<[Vec3; 3]>, String) {
    let snapshot = pass.character_snapshot(index, clock).expect("тело есть");
    (
        pass.character_world_vertices(index).collect(),
        pass.character_world_triangles(index).collect(),
        format!("{snapshot:?}"),
    )
}

/// Тело, которого кадр не рисует (спрятанное, под туманом, вне пирамиды), не деформируется в `update`, но читатели (тени, курсор, пуля) получают ровно те же вершины, треугольники и сводку, что у рисуемого, на каждом кадре и после возвращения в кадр.
#[test]
fn an_undrawn_body_yields_the_same_world_vertices_on_demand() {
    let clips = || {
        vec![
            Arc::new(moving_clip_of_duration(8.0, 0.4)),
            Arc::new(moving_clip_of_duration(3.0, 0.7)),
        ]
    };
    let Some((_da, queue_a, mut drawn)) = build_test_pass(clips(), [4.0, 2.0, 0.5], 33.0, 7) else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    let (_db, queue_b, mut undrawn) =
        build_test_pass(clips(), [4.0, 2.0, 0.5], 33.0, 7).expect("адаптер уже нашёлся");
    // Сравнение «залитых» вершин с вершинами по требованию имеет смысл только при скиннинге на процессоре: у видеокарты залитых вершин на процессоре нет.
    drawn.set_gpu_skinning(false);
    undrawn.set_gpu_skinning(false);
    let behind_camera = frustum_looking_at(Vec3::new(4.0, 60.0, 5.0), Vec3::new(4.0, 200.0, 5.0));
    let unseen: std::collections::HashSet<usize> = [0].into();
    let nobody = std::collections::HashSet::new();
    let modes: [(
        Option<usize>,
        &std::collections::HashSet<usize>,
        Option<Mat4>,
    ); 3] = [
        (Some(0), &nobody, None),
        (None, &unseen, None),
        (None, &nobody, Some(behind_camera)),
    ];
    for (hidden, unseen_set, frustum) in modes {
        let mut clock = 0.0;
        for step in 0..40 {
            clock += 0.11;
            undrawn.set_view(hidden, unseen_set, frustum);
            drawn.update(&queue_a, clock);
            undrawn.update(&queue_b, clock);
            assert!(
                undrawn.instances[0].lazy.is_some(),
                "тело не рисуется, деформации быть не должно (кадр {step})"
            );
            assert_eq!(
                observable(&drawn, 0, clock),
                observable(&undrawn, 0, clock),
                "кадр {step}: вершины по требованию обязаны совпасть с залитыми"
            );
        }
        // Вернулось в кадр: снова считается в `update`, и всё по-прежнему совпадает.
        undrawn.set_view(None, &nobody, None);
        clock += 0.11;
        drawn.update(&queue_a, clock);
        undrawn.update(&queue_b, clock);
        assert!(undrawn.instances[0].lazy.is_none());
        assert_eq!(observable(&drawn, 0, clock), observable(&undrawn, 0, clock));
    }
}

/// Вершины по требованию (тени, курсор, пуля) побитно те же, считает ли тело видеокарта или процессор: ленивый путь от режима не зависит, а строки кадра появляются только у видеокарты.
#[test]
fn on_demand_vertices_are_bitwise_the_same_in_both_skinning_modes() {
    let clips = || {
        vec![
            Arc::new(moving_clip_of_duration(8.0, 0.4)),
            Arc::new(moving_clip_of_duration(3.0, 0.7)),
        ]
    };
    let Some((_da, queue_a, mut on_gpu)) = build_test_pass(clips(), [4.0, 2.0, 0.5], 33.0, 7)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    let (_db, queue_b, mut on_cpu) =
        build_test_pass(clips(), [4.0, 2.0, 0.5], 33.0, 7).expect("адаптер уже нашёлся");
    if !on_gpu.set_gpu_skinning(true) {
        crate::testkit::skip::no_data("проход собран без скиннинга на видеокарте");
        return;
    }
    assert!(!on_cpu.set_gpu_skinning(false));
    let mut clock = 0.0;
    for step in 0..40 {
        clock += 0.11;
        on_gpu.update(&queue_a, clock);
        on_cpu.update(&queue_b, clock);
        assert!(
            on_gpu.instances[0].gpu_base.is_some(),
            "кадр {step}: тело не получило строк кадра"
        );
        assert!(on_cpu.instances[0].gpu_base.is_none());
        assert_eq!(
            observable(&on_gpu, 0, clock),
            observable(&on_cpu, 0, clock),
            "кадр {step}: вершины по требованию разошлись"
        );
    }
}

/// Тело в пирамиде вида рисуется (не отсекается): отсекающий шар консервативен.
#[test]
fn a_body_inside_the_view_frustum_is_still_deformed() {
    let Some((_device, queue, mut pass)) =
        build_test_pass(vec![Arc::new(moving_clip())], [4.0, 2.0, 0.5], 0.0, 1)
    else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    let view = frustum_looking_at(Vec3::new(4.0, -20.0, 10.0), Vec3::new(4.0, 2.0, 0.5));
    pass.set_gpu_skinning(false);
    pass.set_view(None, &Default::default(), Some(view));
    pass.update(&queue, 0.5);
    assert!(pass.instances[0].lazy.is_none());
    // Тот же кадр на видеокарте: тело рисуется (получило данные в буфере кадра), вершины на процессоре — по требованию.
    if pass.set_gpu_skinning(true) {
        pass.update(&queue, 0.5);
        assert!(pass.instances[0].gpu_base.is_some());
        let behind = frustum_looking_at(Vec3::new(4.0, 60.0, 5.0), Vec3::new(4.0, 200.0, 5.0));
        pass.set_view(None, &Default::default(), Some(behind));
        pass.update(&queue, 0.5);
        assert!(pass.instances[0].gpu_base.is_none());
    }
}

/// Параллельный обход тел не смешивает их состояния: у каждого из 20 тел (больше порога раздачи работы) своя последовательность клипов и вершин, ровно такая же, как у того же тела в одиночном проходе. Часть тел при этом не рисуется.
#[test]
fn parallel_update_matches_each_body_run_alone() {
    const COUNT: usize = 20;
    let pool = || {
        vec![
            Arc::new(finishing_clip(1.0, 0.3)),
            Arc::new(moving_clip_of_duration(5.0, 0.5)),
            Arc::new(finishing_clip(-2.0, 0.9)),
        ]
    };
    let lazy = || vec![Arc::new(moving_clip_of_duration(9.0, 0.6))];
    let place = |i: usize| [i as f32 * 3.0, (i % 3) as f32, 0.0];
    let facing = |i: usize| i as f32 * 17.0;
    let Some((device, queue)) = test_device() else {
        crate::testkit::skip::no_data("no wgpu adapter");
        return;
    };
    let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("test camera layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let mesh = Arc::new(one_bone_one_vertex_mesh());
    let texture = DecodedTexture::checkerboard();
    let kinds = vec![SkinKindSetup {
        mesh: Arc::clone(&mesh),
        materials: vec![SkinMaterialSetup {
            name: "test_material",
            texture: &texture,
            blend: BlendMode::Opaque,
            alpha_test: None,
        }],
    }];
    let instances = (0..COUNT)
        .map(|i| IdleInstanceSetup {
            base: SkinInstanceSetup {
                kind: 0,
                clip_pool: Arc::from(pool()),
                position: place(i),
                facing_degrees: facing(i),
                rng_seed: 100 + i as u32,
            },
            lazy_pool: Arc::from(lazy()),
            walk_pool: Arc::from(Vec::new()),
            run_pool: Arc::from(Vec::new()),
            turn_pool: Arc::from(Vec::new()),
            shoot_pool: Arc::from(Vec::new()),
            shoot_recoil_pool: Arc::from(Vec::new()),
            hurt_pool: Arc::from(Vec::new()),
            fall_pool: Arc::from(Vec::new()),
            death_pool: Arc::from(Vec::new()),
            held_kind: None,
        })
        .collect();
    let mut many = SkinPass::create_with_idle_pools(
        &device,
        &queue,
        SkinPassSetup {
            camera_layout: &camera_layout,
            color_format: wgpu::TextureFormat::Rgba8Unorm,
            depth_format: wgpu::TextureFormat::Depth32Float,
        },
        kinds,
        instances,
    );
    let mut alone: Vec<SkinPass> = (0..COUNT)
        .map(|i| {
            build_test_pass_with_lazy(pool(), lazy(), place(i), facing(i), 100 + i as u32)
                .expect("адаптер уже нашёлся")
                .2
        })
        .collect();
    let unseen: std::collections::HashSet<usize> = (0..COUNT).step_by(3).collect();
    many.set_view(None, &unseen, None);
    let mut clock = 0.0;
    for _ in 0..60 {
        clock += 0.13;
        many.update(&queue, clock);
        for pass in &mut alone {
            pass.update(&queue, clock);
        }
        for (i, pass) in alone.iter().enumerate() {
            assert_eq!(
                observable(&many, i, clock),
                observable(pass, 0, clock),
                "тело {i}, часы {clock}"
            );
        }
    }
}
