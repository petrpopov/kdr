use super::*;
use crate::level::assets::DecodedTexture;
use crate::level::shader::BlendMode;
use crate::model::skel::{Bone as SkelBone, PositionKey, RotationKey, Skel, Track};
use crate::model::skn2::{BoneBind, Skin, SkinPiece, SkinVertex as SknVertex, Skinning};

/// The vertex struct is what the pipeline's `array_stride` and `vertex_attr_array` claim it
/// is; a padded or reordered struct would silently shear every triangle.
#[test]
fn the_vertex_layout_is_tightly_packed() {
    assert_eq!(std::mem::size_of::<SkinVertex>(), 5 * 4);
    assert_eq!(std::mem::size_of::<MaterialUniform>(), 16);
}

fn test_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await?;
        adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("skin-pass-test"),
                    required_features: wgpu::Features::empty(),
                    required_limits: adapter.limits(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                },
                None,
            )
            .await
            .ok()
    })
}

/// One piece, one vertex, bound entirely (weight `1.0`) to a bone named `"bone"` with a local
/// offset of `(1, 0, 0)` -- just enough for [`update_moves_the_deformed_vertex_when_the_clock_advances`]
/// to tell two different sampled times apart. The index list is a degenerate single (0,0,0)
/// "triangle" -- fine for this fixture, which only exercises deformation, never a real draw.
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

/// A clip whose one bone (`"bone"`) moves in a straight line from `(0,0,0)` at `t=0` to
/// `(20,0,0)` at `t=10` (identity rotation throughout) -- a visibly different position at any
/// two distinct sample times in `[0, 10]`.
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

/// A clip whose one bone (`"bone"`) never moves: an empty track samples to `(0,0,0)`/identity
/// at any time (`crate::model::pose::sample_position`/`sample_rotation`'s own doc), so this
/// clip's DURATION is also `0.0` -- `Instance::update`'s loop breaks on `duration <= 0.0`
/// before ever trying to switch, which is exactly the point: a single-clip pool built from this
/// never re-picks or blends, so a test using it isolates whatever else `update` is doing (the
/// placement/rotation transform) from clip-switch/cross-fade behavior entirely.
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

/// A clip whose one bone (`"bone"`) sits at the fixed `(x, 0, 0)` for its whole (zero) duration
/// -- like [`static_clip`] but at a caller-chosen, non-zero position, so two clips built from
/// this with different `x` are trivially distinguishable by which one a test observes played.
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

/// A clip whose one bone (`"bone"`) sits at the fixed `(x, 0, 0)` for its whole NON-zero
/// `duration` (two identical-position keys, one at `t = 0` and one at `t = duration`) -- unlike
/// [`constant_position_clip`], this one DOES finish and dispatch (`Instance::update`'s loop
/// only ever breaks on `duration <= 0.0`, module doc), while still sampling to the same trivial
/// constant position throughout its whole life, so a test using it can reason about WHEN a
/// switch happens without also having to hand-compute a moving position at that instant.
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

/// A clip whose one bone (`"bone"`) moves in a straight line from `(0,0,0)` at `t=0` to
/// `(end_x,0,0)` at `t=duration` -- like [`moving_clip`] but with a caller-chosen, short
/// `duration` so a test can make it finish quickly without waiting out `moving_clip`'s own
/// 10-unit (5 real second) length.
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

/// Builds a one-kind, one-instance [`SkinPass`] over [`one_bone_one_vertex_mesh`], for the
/// mutation-coverage tests below that only vary `clip_pool`/`position`/`facing_degrees`/
/// `rng_seed`. Returns `None` (caller should skip) exactly like [`test_device`] itself.
fn build_test_pass(
    clip_pool: Vec<Arc<Clip>>,
    position: [f32; 3],
    facing_degrees: f32,
    rng_seed: u32,
) -> Option<(wgpu::Device, wgpu::Queue, SkinPass)> {
    build_test_pass_with_lazy(clip_pool, Vec::new(), position, facing_degrees, rng_seed)
}

/// Like [`build_test_pass`], but through [`SkinPass::create_with_idle_pools`] with an
/// explicit, possibly non-empty, `lazy_pool` -- for the idle-dispatch integration tests below.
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
        // c: the Stay/Lazy-only tests calling this helper never request `Action::Walk`/
        // `Action::Run`/`Action::Turn`, so an empty pool here is inert for them --
        // `build_test_pass_with_idle_pools` below is the richer helper the walk/run/turn tests
        // use instead.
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

/// Like [`build_test_pass_with_lazy`], but with explicit `walk_pool`/`run_pool`/`turn_pool` too
/// (M5.5c) -- for the `request_action`/`set_character_action` integration tests below,
/// which need a body that actually HAS something to switch into.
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

/// Mutation coverage (M4.7 review, part 5(c) of the follow-up task): a mutation hardcoding
/// `Instance::create`'s `rotation` to [`Quat::IDENTITY`] (ignoring `facing_degrees` entirely)
/// leaves every EXISTING test green -- none of them used a nonzero facing with an offset bind
/// pose that would visibly rotate. [`one_bone_one_vertex_mesh`]'s fixed local-space offset
/// `(1, 0, 0)` rotated 90 degrees about `+Z` must land at `(0, 1, 0)`, not stay at `(1, 0, 0)`.
#[test]
fn instance_create_applies_facing_degrees_as_a_real_rotation_about_z() {
    let Some((_device, queue, mut pass)) =
        build_test_pass(vec![Arc::new(static_clip())], [0.0, 0.0, 0.0], 90.0, 1)
    else {
        eprintln!("skip: no wgpu adapter");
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

/// Mutation coverage (M4.7 review, part 5(b) of the follow-up task): a mutation that replaces
/// `Instance::create`'s `rng.next_below(clip_count)` with a hardcoded `0` (always playing
/// `clip_pool[0]`, the M4.5 shape `TODO(M4.5)` marked for replacement) leaves every existing
/// test green -- all of them either use a length-one pool or don't check WHICH clip played.
/// `rng_seed: 2` is chosen so `Lehmer::new(2).next_below(2) == 1` (hand-verified against the
/// generator's own Park-Miller step, `logic::rng`'s own module doc) -- the FIRST draw
/// `Instance::create` makes picks `clip_pool[1]`, never `clip_pool[0]`.
#[test]
fn instance_create_picks_its_first_clip_from_the_rng_not_always_index_zero() {
    let clip_pool = vec![
        Arc::new(constant_position_clip(0.0)),
        Arc::new(constant_position_clip(100.0)),
    ];
    // Зерно 22245, а не 2. Целочисленный жребий движка (`sub_50B8E0`) делит
    // состояние на `0x7FFFFFFE / n` ДО остатка, поэтому при `n = 2` единицу даёт только
    // состояние из верхней половины домена; 22245 — наименьшее зерно с таким первым шагом.
    let Some((_device, queue, mut pass)) = build_test_pass(clip_pool, [0.0, 0.0, 0.0], 0.0, 22245)
    else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    // The fixture's fixed `(1, 0, 0)` bind offset (module doc) rides along on top of whichever
    // clip's bone position was picked.
    assert!(
        (vertex.x - 101.0).abs() < 1e-4,
        "первый `next_below(2)` при зерне 22245 равен 1, значит играть должен `clip_pool[1]` \
             (кость в x=100), а не `clip_pool[0]` (кость в x=0): получено {vertex:?}"
    );
}

/// A3: the live `game.anispeed` must reach the SAMPLER, not just be stored on the pass.
///
/// This is the half of the wiring a config-side test cannot see. `crate::level::scene`'s logic
/// side divides root motion by the same number ([`crate::logic::movement::walking_speed`]), so a
/// build where [`SkinPass::set_anispeed`] is accepted and then ignored walks bodies across the
/// map at the config speed while their legs cycle at the compile-time default — the exact
/// "legs stop matching the travel" failure [`DEFAULT_ANISPEED`]'s own doc warns about, and one
/// that no assertion about the config value itself would catch.
///
/// [`moving_clip`] moves the bone `(0,0,0) -> (20,0,0)` over a `duration()` of `10.0`, so the
/// sampled position is linear in `raw_time = clock * anispeed`: at `clock = 1.0`, `anispeed
/// 1.5` samples `3.0` and `anispeed 3.0` (what the original's `Options.exe` writes into
/// `system.cfg`) samples `6.0`. The fixture's fixed `(1, 0, 0)` bind offset (module doc) is on
/// top of both.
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
        eprintln!("skip: no wgpu adapter");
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
    // A value that would freeze or reverse playback is refused, not stored (`set_anispeed`).
    let guarded = expect_x(Some(0.0), 1.0).expect("the adapter was there a moment ago");
    assert!((guarded - shipped).abs() < 1e-3, "got {guarded}");
    let guarded = expect_x(Some(f32::NAN), 1.0).expect("the adapter was there a moment ago");
    assert!((guarded - shipped).abs() < 1e-3, "got {guarded}");
}

/// Mutation coverage (M4.7 review, part 5(a) of the follow-up task): a mutation that always
/// takes `update`'s unblended `pose` (dropping the `previous_pose`/`blend_duration` cross-fade
/// branch entirely) leaves every existing test green -- none of them samples a point inside an
/// active cross-fade window. A single-clip pool built from [`moving_clip`] (bone moving `(0,0,0)`
/// to `(20,0,0)` over a `duration()` of `10.0`, `DEFAULT_ANISPEED = 1.5` so one real playthrough
/// takes `10.0 / 1.5 = 6.6667` wall-clock seconds) always re-picks the SAME clip on loop (a
/// length-one pool has nothing else to draw), so `clock_seconds = 6.8` lands `0.2` (scaled) past
/// a deterministic switch, inside the default `0.5`-scaled blend window `Clip::blend_duration`
/// caps this clip's request to.
#[test]
fn update_blends_the_previous_clips_frozen_pose_into_the_new_one_after_a_switch() {
    let Some((_device, queue, mut pass)) =
        build_test_pass(vec![Arc::new(moving_clip())], [0.0, 0.0, 0.0], 0.0, 1)
    else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    pass.update(&queue, 6.8);
    let vertex = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    // Hand-computed expectation (module doc's own numbers): a single `update` jump from
    // creation straight to `6.8` still clears the idle-dispatch throttle (`6.8 - 0.0 >=
    // idle::UPDATE_THROTTLE_SECONDS`), so the switch still happens on this one call. The
    // finished loop's last pose froze at bone position (20, 0, 0); `Stay`'s pool has only this
    // one clip (a length-one pool, `lazy_pool` empty, so `dispatch`'s `Stay -> Lazy` roll always
    // falls back to `Stay` too), so the SAME clip restarts: the new loop resumed at
    // raw_time=0.2 (scaled), sampling bone position (0.4, 0, 0); blend weight = 0.2 / 0.9 =
    // 2/9, so the blended bone position is `20 * (7/9) + 0.4 * (2/9) = 15.6444...`. The
    // fixture's fixed `(1, 0, 0)` bind offset (module doc) adds on top: `16.6444...`. An
    // unblended read would instead land at `0.4 + 1 = 1.4`.
    assert!(
        (vertex.x - 16.6444).abs() < 1e-2,
        "the cross-fade must still be blending in the previous clip's frozen pose at this \
             instant: got {vertex:?}, expected x near 16.6444 (an unblended `1.4` would mean the \
             cross-fade never ran)"
    );
}

/// Mutation coverage (Part C of the M4.6 task): a mutation that hardcodes `update`'s sampled
/// `time` to `0.0` (freezing every body's pose) leaves `at_zero == at_one` here; the real
/// computation (`(clock_seconds - clip_start_clock) * DEFAULT_ANISPEED`) does not.
#[test]
fn update_moves_the_deformed_vertex_when_the_clock_advances() {
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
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
    let instances = vec![SkinInstanceSetup {
        kind: 0,
        clip_pool: Arc::from(vec![Arc::clone(&clip)]),
        position: [0.0, 0.0, 0.0],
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
    let at_zero = pass.instances[0].pieces[0].vertices[0].position;
    pass.update(&queue, 1.0);
    let at_one = pass.instances[0].pieces[0].vertices[0].position;

    assert_ne!(
        at_zero, at_one,
        "the deformed vertex must move as the clock advances -- a frozen `time` would leave \
             both equal"
    );
}

/// Mutation coverage (M4.7 review, part 2 of the follow-up task): the existing "postured
/// correctly" tests all validate [`super::gpu::PlacedCharacterInstance::position`] (a CPU
/// field, unrelated to what actually got written to a vertex buffer), so a mutation that
/// changes `Instance::update`'s `world = self.rotation * *position + self.position` to just
/// `self.rotation * *position` (dropping the placement entirely) left every one of them green.
/// This asserts against `character_world_vertices`'s own UPLOADED output instead: with an
/// identity rotation (`facing_degrees: 0.0`) and the single fixture bone sitting at its clip's
/// local origin at `t = 0.0` (`moving_clip`'s own doc), the fixture's one vertex deforms to its
/// bind offset `(1, 0, 0)` (`one_bone_one_vertex_mesh`'s own doc) in LOCAL space, so the
/// UPLOADED world vertex must be exactly [`Instance::position`] plus that fixed offset --
/// [`Instance::position`] alone (`[0.0; 3]` with the offset only) would mean the placement
/// never made it into the buffer at all.
#[test]
fn update_applies_the_body_s_world_placement_to_the_uploaded_vertex() {
    let Some((device, queue)) = test_device() else {
        eprintln!("skip: no wgpu adapter");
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
    // `one_bone_one_vertex_mesh`'s own doc: the fixture's bind offset is `(1, 0, 0)`, and the
    // bone sits at its clip's local origin at `t = 0.0` (`moving_clip`'s own doc), so the
    // deformed LOCAL vertex is `(1, 0, 0)` -- the body's world placement is added on top of it.
    let expected = Vec3::from(placement) + Vec3::new(1.0, 0.0, 0.0);

    assert_eq!(
        world_vertices,
        vec![expected],
        "the fixture's one vertex deforms to (1, 0, 0) in local space at t=0, so its UPLOADED \
             world position must be exactly the body's placement offset by that -- dropping `+ \
             self.position` from `update` would leave this at (1, 0, 0) instead"
    );
}

/// Mutation coverage: a mutation that made [`Instance::create`] pick its very first clip
/// from `Action::Lazy` instead of `Action::Stay` (or that swapped which field
/// [`IdleInstanceSetup`] feeds into `stay_pool`/`lazy_pool`) would read the `Lazy` pool's
/// distinguishing position (`999`) here instead of `Stay`'s (`100`). Both pools are zero
/// duration (`constant_position_clip`), so nothing ever switches during this test -- it isolates
/// exactly which pool a fresh body starts on.
#[test]
fn a_fresh_body_defaults_to_the_stay_pool_not_lazy() {
    let stay_pool = vec![Arc::new(constant_position_clip(100.0))];
    let lazy_pool = vec![Arc::new(constant_position_clip(999.0))];
    let Some((_device, queue, mut pass)) =
        build_test_pass_with_lazy(stay_pool, lazy_pool, [0.0, 0.0, 0.0], 0.0, 1)
    else {
        eprintln!("skip: no wgpu adapter");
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

/// Mutation coverage (task's "троттлинг 1/3с" requirement): a mutation that dropped
/// `Instance::update`'s throttle guard entirely (running the clip-finished check every frame,
/// M4.6's shape) would already have switched/restarted the clip by the SECOND assertion below,
/// changing the sampled position away from the frozen end-of-clip value this test expects.
///
/// The fixture's `Stay` clip finishes (real time) at `0.137 / 1.5 = 0.091`s; `idle::
/// UPDATE_THROTTLE_SECONDS` is `~0.333`, so a call at `clock = 0.3` is well past the clip's own
/// end but still short of the FIRST time the throttle is even allowed to check for it (module
/// doc's "own throttle" section) -- the render must simply hold the clip's last frame, not
/// advance past it or restart.
#[test]
fn a_finished_clip_freezes_until_the_throttle_allows_a_dispatch_check() {
    // A MOVING clip, not a constant one (unlike `finishing_clip`/`constant_position_clip`):
    // restarting it samples a visibly different position than freezing on its last frame does,
    // which is exactly what lets this test tell "still frozen" apart from "silently switched"
    // -- a clip that always resamples to the same constant value could not (a mutation dropping
    // the throttle guard entirely still passed against a constant-position fixture, since
    // freezing on it and restarting it look identical).
    // `0.137` (not a round `0.1`): the throttle-catch-up loop below restarts this clip several
    // times before the final assertion's `clock_seconds`, and a duration that evenly divides
    // that clock would land the final restart EXACTLY on its own boundary (`raw_time == 0`,
    // matching the frozen end value by coincidence, the same trap `sub_44AF50`'s real jitter
    // exists to avoid at the population level -- module doc's "own throttle" section).
    let stay_pool = vec![Arc::new(moving_clip_of_duration(100.0, 0.137))];
    let Some((_device, queue, mut pass)) = build_test_pass(stay_pool, [0.0, 0.0, 0.0], 0.0, 1)
    else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    // Past the clip's own end (raw_time = 0.28 * 1.5 = 0.42 > duration 0.137) but the throttle
    // has NEVER fired yet (0.28 - 0.0 = 0.28 < idle::UPDATE_THROTTLE_SECONDS): the render must
    // hold the clip's LAST frame (bone x=100, +1 bind offset = 101), not restart it.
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

    // Now past the throttle (0.9 - 0.0 = 0.9 >= idle::UPDATE_THROTTLE_SECONDS): the dispatch
    // check finally runs (possibly several times, catching up on every cycle the clip
    // completed while frozen -- module doc's `MAX_CLIP_SWITCHES_PER_UPDATE` bound), landing
    // partway through a freshly restarted (and still cross-fading) clip rather than pinned to
    // the frozen end value -- proving the freeze above was not simply a permanently stuck body.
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

/// Integration coverage for the WIRING between [`Instance`] and `crate::logic::idle` (the
/// probability itself, and the impossibility of `Lazy -> Lazy`, are covered directly and
/// statistically in `crate::logic::idle`'s own tests): a body whose `Stay` clip finishes and
/// whose roll succeeds must actually start playing its DISTINCT `Lazy` pool. Mutation coverage:
/// a mutation that swapped `Action::Lazy`/`Action::Stay` in [`Instance::pool_for`], or that fed
/// `idle::dispatch` a stale `current_action`, would read the `Stay` pool's position (`0`) here
/// instead of `Lazy`'s (`500`).
#[test]
fn a_successful_stay_to_lazy_roll_actually_plays_the_distinct_lazy_pool() {
    // Finds a seed whose FIRST clip-finish roll succeeds -- mirrors exactly the three draws
    // `Instance` itself makes before reaching that roll: one to pick the very first clip out of
    // a length-one `Stay` pool (`Instance::create`'s own `rng.next_below(clip_count)`, always
    // `0` here regardless of its value, so simulated with a throwaway draw of the same shape);
    // one for the throttle firing's own jitter draw (`Instance::update`'s
    // `idle::throttle_jitter_seconds` call, BEFORE the dispatch loop even starts); then
    // `idle::dispatch`'s own `Stay -> Lazy` roll.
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

    // Duration 0.1 (scaled): finishes in real time at 0.1 / 1.5 = 0.067s, well before the
    // throttle even allows a check, so the actual switch happens on the FIRST call past
    // `idle::UPDATE_THROTTLE_SECONDS`. Duration 2.0 (scaled) for `Lazy`: long enough that it has
    // not ALSO finished (and dispatched back to `Stay`, `Lazy`'s own one-shot rule) by the time
    // this test samples it.
    let stay_pool = vec![Arc::new(finishing_clip(0.0, 0.1))];
    let lazy_pool = vec![Arc::new(finishing_clip(500.0, 2.0))];
    let Some((_device, queue, mut pass)) =
        build_test_pass_with_lazy(stay_pool, lazy_pool, [0.0, 0.0, 0.0], 0.0, seed)
    else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    // Past the throttle (0.4 - 0.0 = 0.4 >= idle::UPDATE_THROTTLE_SECONDS): the Stay clip has
    // long finished (raw_time = 0.6 > duration 0.1), so the dispatch check runs, rolls (this
    // seed's guaranteed success), and switches to Lazy.
    pass.update(&queue, 0.4);
    // Past Lazy's own 0.9s blend window (`idle::requested_blend_seconds(Lazy)`, capped by
    // `Clip::blend_duration` -- `0.9 * 2.0 = 1.8` would be the cap, so the UNCAPPED request of
    // `0.9` applies directly): the switch left `clip_start_clock` at `0.1 / 1.5 = 0.067`, so
    // raw_time since it is `(0.7 - 0.067) * 1.5 = 0.95`, past `0.9`, and the blend has fully
    // settled on Lazy's own pose rather than still averaging in Stay's frozen one.
    pass.update(&queue, 0.7);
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

// --- M5.5c: `set_character_action`/`request_action` (`sub_448B40`) -------------------------

/// A fresh body defaults to `Stay` ([`a_fresh_body_defaults_to_the_stay_pool_not_lazy`]); one
/// `set_character_action(Walk)` request must switch it straight to the DISTINCT `Walk` pool,
/// with no clip having to finish first (`Instance::update`'s own auto-dispatch never does this
/// on its own -- `Action::Walk` is not reachable through `crate::logic::idle::dispatch`'s
/// `ONE_SHOT_MASK` at all). Mutation coverage: a mutation that fed `pool_for`/
/// `resolved_next_action` the wrong action, or that made `request_action` a no-op regardless of
/// `should_restart`, would read the `Stay` pool's position (`0`) here instead of `Walk`'s
/// (`500`).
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
        eprintln!("skip: no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    pass.set_character_action(0, Action::Walk, 0.0);
    // Past `Walk`'s own requested blend (`idle::requested_blend_seconds(Walk)` = 0.5s,
    // uncapped since the fixture clip is zero-duration): the switch has fully settled.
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

/// The same switch, one row further down the species matrix. `Action::Run` must play the
/// body's OWN `Run` pool, not its `Walk` pool and not `Stay` -- the renderer half of "running
/// picks the `Run` row" (`crate::logic::movement::action_for`). The three pools carry three
/// distinct positions precisely so a mutation collapsing `Run` onto either neighbour is visible
/// as a wrong number rather than as a passing test.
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
        eprintln!("skip: no wgpu adapter");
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

/// 's own empty-pool fallback (the same one `Lazy`/`Turn` already have): a body whose `Run`
/// cell is blank in the data falls back to `Stay`, never to an empty-pool index panic. Not a
/// reachable path for a real body -- `crate::logic::movepoints::can_run` refuses to put one into
/// `Gait::Run` at all when this pool is empty -- but `request_action` itself must not depend on
/// that being true.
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
        eprintln!("skip: no wgpu adapter");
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

/// Once walking, `Instance::update`'s own LOOPING-group auto-dispatch (`crate::logic::idle::
/// dispatch`'s `Walk`/`Turn`/`Run` branch) must keep the SAME action, only re-picking a variant
/// -- this is the "Walk/Turn/Run branches ... get real inputs" wiring the task asks for:
/// nothing in this crate ever exercised `idle::dispatch(Action::Walk, ..)` live before
/// `set_character_action` existed to put a body into `Walk` in the first place. A short-duration
/// `Walk` pool with two DISTINCT positions lets this test see the reroll actually happen (one
/// clip finishes, `Instance::update` picks -- possibly the other one -- but stays `Action::Walk`
/// either way) rather than falling back to `Stay`.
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
        eprintln!("skip: no wgpu adapter");
        return;
    };
    pass.set_character_action(0, Action::Walk, 0.0);
    // The Walk clip's own duration (real time 0.05s) has long finished by the time the throttle
    // first allows a dispatch check (~0.333s); a few more `update` calls let
    // `MAX_CLIP_SWITCHES_PER_UPDATE`'s catch-up loop actually reroll at least once.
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

/// `should_restart`'s own no-op guard (module doc): requesting the SAME action a body is
/// already playing must not restart its clip -- observed here as the sampled position staying
/// on the clip's OWN mid-playback value (not snapped back to its start) after a repeated
/// `set_character_action(Walk)` call, exactly the way a real walker
/// (`crate::level::scene::GameScene`) pushes `Action::Walk` every single frame it is moving.
#[test]
fn repeating_the_same_action_request_does_not_restart_the_clip() {
    let stay_pool = vec![Arc::new(constant_position_clip(0.0))];
    // Long enough (6.7s real, at the shipped anispeed 1.5) that it does not finish/reroll within
    // this test's own timeline, isolating "did the repeated request itself restart it".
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
        eprintln!("skip: no wgpu adapter");
        return;
    };
    pass.set_character_action(0, Action::Walk, 0.0);
    pass.update(&queue, 2.0);
    let mid_playback = pass
        .character_world_vertices(0)
        .next()
        .expect("one instance, one vertex");
    // A repeat request for the action already playing, at a LATER clock -- if this restarted
    // the clip, the very next sample would jump back toward the clip's OWN start (bone x near
    // 0) instead of continuing to advance from `mid_playback`.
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

/// C's own empty-pool fallback (mirroring `Lazy`'s, module doc): requesting `Action::Turn`
/// against a body with no `turn_pool` at all must resolve to `Stay`, never panic or silently
/// index an empty slice.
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
        eprintln!("skip: no wgpu adapter");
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

/// M13 (P1-16): the LAST link of the chain the user's symptom hangs on -- `Action::Shoot` and
/// `Action::ShootRecoil` must actually play their OWN pools, not silently fall back to `Stay`.
///
/// `crate::level::scene::GameScene::advance_active_shot` pushes these two actions (anim codes
/// `12` and `13` of the disassembled `sub_545CF0` table); everything upstream of this test only
/// proves they were ASKED for. This is the one that proves a different pose comes out.
///
/// The pools are swapped in through `sub_449800`'s own seam ([`SkinPass::set_character_stance_pools`])
/// rather than through a wider constructor, so no existing fixture changes shape.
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
        eprintln!("skip: no wgpu adapter");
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
    // Anim code 12: the weapon comes up.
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
    // Anim code 13: the shot. A DIFFERENT pool again, and it is retriggerable
    // (`idle::RETRIGGERABLE_MASK`), which is what lets every bullet of a burst replay it.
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

/// The move from `Action::Walk` back to `Action::Stay` (a real walker's own "arrived" moment,
/// `crate::level::scene::GameScene::take_stopped_movement_action`) must also actually restart
/// the Stay clip -- `Action::Stay` is in `idle::RETRIGGERABLE_MASK`, so this is the OTHER half
/// of [`repeating_the_same_action_request_does_not_restart_the_clip`]'s guard: a genuinely
/// different action always restarts (`idle::should_restart`'s own doc).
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
        eprintln!("skip: no wgpu adapter");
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

// --- held item (M4 phase B, `sub_444CB0`) --------------------------------------------------

/// The prop fixture's one vertex, in `Bip01 R Hand`'s local space -- non-zero on more than one
/// axis so no axis-dropping mutation can pass by coincidence.
const PROP_LOCAL: Vec3 = Vec3::new(0.5, 0.0, 0.0);
/// A second prop's local offset — deliberately unequal to [`PROP_LOCAL`] on every axis, so a
/// live prop swap is visible in the one vertex the fixture draws.
const SECOND_PROP_LOCAL: Vec3 = Vec3::new(-0.25, 0.75, 0.4);
/// Where the fixture body's `Bip01 R Hand` sits in model space. Deliberately NOT on the `+Z`
/// axis: an off-axis bone position is what makes `objWorld ∘ bone` and `bone ∘ objWorld` give
/// different answers under a rotation about `+Z` (they commute for a purely vertical offset,
/// which would let a swapped-order mutation slip through).
const HAND_BONE_POSITION: Vec3 = Vec3::new(0.3, 0.0, 1.2);
/// Where the fixture body's OTHER bone sits -- far from [`HAND_BONE_POSITION`], so attaching
/// the prop to the wrong bone is unmistakable.
const OTHER_BONE_POSITION: Vec3 = Vec3::new(0.0, 0.0, -7.0);

/// One piece, one vertex, weight `1.0` on a bone the caller names, at local offset
/// [`PROP_LOCAL`] -- [`one_bone_one_vertex_mesh`] with the bone name and offset parameterized,
/// which is exactly the shape every shipped weapon `.SKIN` has (one bone, `Bip01 R Hand`, one
/// influence per vertex, weight 1.0 -- see `SkinMesh::rest_positions`' own doc).
fn prop_mesh(bone: &str) -> SkinMesh {
    prop_mesh_at(bone, PROP_LOCAL)
}

/// 2026-08-14 (round 3): [`prop_mesh`] with the local offset parameterized too, so a test can
/// build a SECOND prop kind that is distinguishable from the first by where its one vertex
/// lands — which is what proves [`SkinPass::set_held_kind`] really swapped the geometry rather
/// than only the index.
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

/// A zero-duration clip carrying the body fixture's own bone (`"bone"`, at
/// [`OTHER_BONE_POSITION`]) plus, when `with_hand` is set, a `Bip01 R Hand` bone at
/// [`HAND_BONE_POSITION`]. Both have identity rotation, so a bone's `transform_point` is a
/// plain `local + position` and the expected value below can be written out by hand.
///
/// `with_hand: false` is the shipped `mor_*` case (a clip with no hand track at all).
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
            // Deliberately not the exact capitalization `HELD_ITEM_BONE` spells: the lookup is
            // case-insensitive on purpose (`Pose::index_of`), and the shipped corpus needs it.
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

/// A two-kind, one-instance [`SkinPass`]: kind 0 is the body ([`one_bone_one_vertex_mesh`]),
/// kind 1 the prop, held by the single instance.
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
        // 2026-08-14 (round 3): kind 2 -- a SECOND prop nobody holds at construction, so
        // its `rest` geometry is deliberately NOT built by `create_with_idle_pools`.
        // `SkinPass::set_held_kind` has to build it on first use, and a body swapped onto it
        // has to draw at `SECOND_PROP_LOCAL` rather than at [`PROP_LOCAL`].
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

/// `sub_444CB0`'s whole chain, end to end: a held prop's world position is
/// `objWorld ∘ boneMatrix ∘ localPoint`, with nothing else in it.
///
/// Every factor is non-trivial and non-commuting, which is the point -- this one assertion is
/// what the three mutations in the tests' own names would each break:
/// * dropping the bone matrix (placing the prop by `objWorld` alone) loses the `1.2` in `z`;
/// * swapping the composition order (`bone ∘ objWorld`) leaves `x` at `10.3` instead of `10.0`,
///   because [`HAND_BONE_POSITION`] is off the rotation axis;
/// * reading the on-disk vertex position instead of the influence offsets loses
///   [`PROP_LOCAL`], i.e. `0.5` of `y` after the 90-degree facing.
#[test]
fn a_held_prop_lands_at_objworld_times_bonematrix_times_its_local_offset() {
    let position = [10.0, 20.0, 30.0];
    let facing_degrees = 90.0;
    let Some((_device, queue, mut pass)) =
        build_held_test_pass(HELD_ITEM_BONE_FIXTURE, true, position, facing_degrees)
    else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);

    // Written out from the fixture's own numbers rather than by calling the code under test:
    // identity bone rotation makes `transform_point` a plain add, and the object matrix is a
    // rotation about `+Z` then a translation.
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

/// The bone is `"Bip01 R Hand"` and nothing else. The prop's OWN bone name is irrelevant to
/// where it lands (`sub_444CB0` hardcodes the wielder's bone; the prop mesh is only ever
/// unposed geometry here), so naming it something else must not move the result -- a mutation
/// that "helpfully" bound the prop mesh to the body's pose by name would send this fixture's
/// prop to [`OTHER_BONE_POSITION`] instead.
#[test]
fn a_held_props_own_bone_name_does_not_choose_the_attachment_bone() {
    let position = [10.0, 20.0, 30.0];
    let facing_degrees = 90.0;
    let Some((_device, queue, mut pass)) =
        build_held_test_pass("bone", true, position, facing_degrees)
    else {
        eprintln!("skip: no wgpu adapter");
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

/// A body whose current clip carries no `Bip01 R Hand` track (the shipped `mor_*` clips) draws
/// no prop at all, rather than one collapsed onto the body's own origin.
#[test]
fn a_body_whose_clip_has_no_hand_bone_draws_no_prop() {
    let Some((_device, queue, mut pass)) =
        build_held_test_pass(HELD_ITEM_BONE_FIXTURE, false, [10.0, 20.0, 30.0], 90.0)
    else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    assert_eq!(
        pass.held_prop_world_vertices(0).count(),
        0,
        "a clip with no {HELD_ITEM_BONE_FIXTURE:?} must leave the prop undrawn"
    );
    // The BODY itself still draws -- the missing hand bone is not a reason to drop its owner.
    assert_eq!(pass.character_world_vertices(0).count(), 1);
}

/// The prop mesh, textures and index buffers are per KIND, never per body: `held_prop_stats`
/// counts per-body staging (which is genuinely per body) while `stats` keeps reporting only the
/// bodies. Guards the "49 models for 434 bodies" budget from a future edit that gave each body
/// its own copy of the mesh.
#[test]
fn held_prop_stats_count_bodies_and_their_prop_vertices() {
    let Some((_device, queue, mut pass)) =
        build_held_test_pass(HELD_ITEM_BONE_FIXTURE, true, [0.0, 0.0, 0.0], 0.0)
    else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    pass.update(&queue, 0.0);
    assert_eq!(pass.held_prop_stats(), (1, 1));
    // The prop's own kind is NOT an extra body: `stats` counts instances, and there is one.
    assert_eq!(pass.stats().0, 1);
}

/// 2026-08-14 (round 3) — the GPU half of "the model in the hand follows the ACTIVE item"
/// (`sub_548020`, [ДИЗ] `0x548098 push 0x305` / `0x54809F call 0x516A10`).
///
/// Three separate facts:
/// 1. the swap is REAL geometry, not a relabelled index — the one drawn vertex moves from
///    [`PROP_LOCAL`] to [`SECOND_PROP_LOCAL`], through the same `objWorld ∘ bone` chain;
/// 2. a prop nobody held at construction (kind 2, whose `rest` was never built) works anyway —
///    [`SkinPass::set_held_kind`] builds it on first use;
/// 3. `None` empties the hand outright, which is `sub_548020`'s own no-active-item arm.
#[test]
fn the_held_prop_can_be_swapped_after_construction() {
    let position = [10.0, 20.0, 30.0];
    let facing_degrees = 90.0;
    let Some((device, queue, mut pass)) =
        build_held_test_pass(HELD_ITEM_BONE_FIXTURE, true, position, facing_degrees)
    else {
        eprintln!("skip: no wgpu adapter");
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

    // 1 + 2: onto a kind nobody has ever held.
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

    // 3: the empty hand.
    pass.set_held_kind(&device, 0, None);
    assert_eq!(pass.held_kind(0), None);
    pass.update(&queue, 0.0);
    assert_eq!(pass.held_prop_world_vertices(0).count(), 0);

    // ...and back again, from nothing, for a body that is currently holding nothing at all.
    pass.set_held_kind(&device, 0, Some(1));
    pass.update(&queue, 0.0);
    let back = pass
        .held_prop_world_vertices(0)
        .next()
        .expect("an empty hand can be filled again");
    assert!((back - place(PROP_LOCAL)).length() < 1e-4);
}

/// Spelled differently from [`crate::model::attachment::HELD_ITEM_BONE`] on purpose: the tests
/// above assert on the bone the ENGINE hardcodes, and importing the constant would make a
/// mutation that changed it invisible here. Kept equal by
/// [`the_fixture_names_the_same_bone_the_engine_hardcodes`].
const HELD_ITEM_BONE_FIXTURE: &str = "Bip01 R Hand";

#[test]
fn the_fixture_names_the_same_bone_the_engine_hardcodes() {
    assert_eq!(HELD_ITEM_BONE_FIXTURE, attachment::HELD_ITEM_BONE);
}

// The `Death` row. A dead body plays its own death cell, the variant chosen ONCE on
// the logic side replays through restorations, and an empty cell degrades to `Stay`.

/// One stance row whose `Death` cell carries a distinct pose (bone x=400) against the stay
/// pool's own (x=0); every other cell is empty, like most shipped rows are.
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

/// The death strategy's last order (`[ДИЗ 0x5823B0..0x5823B9]`, anim code 3) must put
/// a body INTO its death cell, not leave it on the standing idle. The vertex must come out of
/// the `Death` pool's clip (x=400, +1 bind offset), not `Stay`'s (x=0). A mutation dropping
/// the `Action::Death` arm from [`Instance::pool_for`] plays `Stay` here and goes red.
#[test]
fn a_dead_body_plays_the_death_pool_and_not_stay() {
    let Some((_device, queue, mut pass)) =
        build_pass_with_death_pool(vec![Arc::new(constant_position_clip(400.0))], 1)
    else {
        eprintln!("skip: no wgpu adapter");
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

/// Fact 6: the original keeps the CHOSEN clip variant on the entity (`+0x160`,
/// `[ДИЗ 0x44A107..0x44A10E]`), so a rebuild replays it; the port carries it across BOTH
/// switch seams. The pinned index must win over the instance's own roll even when the roll
/// would have chosen differently (`rng_seed: 4` rolls clip 0 first on a three-clip pool --
/// hand-pinned by the `None` arm's assertion). A request or a restore that ignores
/// `fixed_clip` re-rolls and lands on clip 0, not the pinned 2: red.
#[test]
fn a_pinned_death_clip_wins_over_the_instance_roll_in_both_seams() {
    let death_pool = vec![
        Arc::new(constant_position_clip(400.0)),
        Arc::new(constant_position_clip(500.0)),
        Arc::new(constant_position_clip(600.0)),
    ];
    let Some((_device, queue, mut pass)) = build_pass_with_death_pool(death_pool, 4) else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    // The death order with the logic side's pinned variant: exactly clip 2, on the FIRST
    // (cross-faded, `sub_448B40`-shaped) switch.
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
    // Sanity for the discriminator below: THIS body's own roll (seed 4) lands on clip 0.
    pass.restore_character_action(0, Action::Death, 1.0, None);
    pass.update(&queue, 1.1);
    assert_eq!(
        pass.character_clip(0),
        Some((Action::Death, 0)),
        "the un-pinned roll must differ from the pinned variant, or this proves nothing"
    );
    // The rebuild-style restore with the pinned variant again: exactly clip 2 again.
    pass.restore_character_action(0, Action::Death, 5.0, Some(2));
    pass.update(&queue, 5.1);
    assert_eq!(
        pass.character_clip(0),
        Some((Action::Death, 2)),
        "труп обязан переиграть ВЫБРАННЫЙ клип смерти, а не перебросить жребий"
    );
}

/// The recorded degradation: an EMPTY death cell (the shipped `Suit` block's blank `Death`
/// string; the original's `sub_44A000` leaves an empty cell playing nothing) resolves the
/// death order to `Stay` and freezes there. A pin picked from a NON-EMPTY cell must not
/// panic the render path when it arrives against the degraded row, either.
#[test]
fn an_empty_death_cell_degrades_to_stay_and_a_foreign_pin_does_not_panic() {
    let Some((_device, queue, mut pass)) = build_pass_with_death_pool(Vec::new(), 1) else {
        eprintln!("skip: no wgpu adapter");
        return;
    };
    pass.set_character_action_clip(0, Action::Death, 0.0, Some(0));
    pass.update(&queue, 0.1);
    assert_eq!(
        pass.character_clip(0).map(|(action, _)| action),
        Some(Action::Stay),
        "пустая death-ячейка обязана отфолбэкаться на Stay (записанная деградация)"
    );
    // The same order through the restore seam, pin still out of range for the fallback pool:
    // degradation, not a panic.
    pass.restore_character_action(0, Action::Death, 2.0, Some(3));
    pass.update(&queue, 2.1);
    assert_eq!(
        pass.character_clip(0).map(|(action, _)| action),
        Some(Action::Stay)
    );
}
