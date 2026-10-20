use kdgame::level::assets::{DecodedTexture, MipLevel};
use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::effect_table::EffectDef;
use kdgame::level::gpu::{
    Floor, FloorVisibility, GpuLevel, GpuVertex, GridLayerMaterial, GridMaterials,
    ParticleMaterial, PlacedParticles, PreparedLevel,
};
use kdgame::level::grid_pass::GridOverlayLayers;
use kdgame::level::particles::ParticleSystem;
use kdgame::level::shader::{BlendFactor, BlendMode, CullMode, MaterialState, UnmodeledDirectives};
use skin_ui::scene::GpuFrame;
use std::sync::Arc;
use vis::algebra::{Matrix3, Point2, Point3, Vector3};
use vis_mesh::geometry::Obb3;
use vis_mesh::RenderPiece;

fn identity() -> Matrix3 {
    Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ])
}

/// These GPU pixel/lifecycle tests don't exercise render state (the fixed single pipeline
/// this file builds does not consume `PreparedDraw::state` yet); a plain opaque, unculled,
/// non-alpha-tested state keeps them focused on what they actually assert.
fn opaque_state() -> MaterialState {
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
}

fn fixture() -> PreparedLevel {
    let texture = DecodedTexture::new(
        2,
        2,
        vec![
            255, 0, 0, 255, 0, 255, 0, 255, // top: red, green
            0, 0, 255, 255, 255, 255, 0, 255, // bottom: blue, yellow
        ],
    )
    .unwrap();
    let piece = RenderPiece {
        name: "triangle".into(),
        positions: vec![
            Point3([-0.8, 0.0, -0.4]),
            Point3([0.8, 0.0, -0.4]),
            Point3([0.0, 0.0, 0.8]),
        ],
        normals: vec![],
        // File UV origin is top-left, matching the decoded texture rows; V passes through as-is.
        tex_coords: vec![Point2([0.0, 0.0]), Point2([1.0, 0.0]), Point2([0.5, 1.0])],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: Some("fixture/checker.tga".into()),
        world: identity(),
    };
    PreparedLevel::from_pieces(
        [(
            piece,
            "Textures\\Fixture\\Checker.tga",
            texture,
            [2.0, 3.0],
            opaque_state(),
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap()
}

/// A deterministic +Y-facing test view.  GPU pixel tests must not depend on the game's
/// user-facing elevated startup camera.
fn test_camera(bounds: &Obb3) -> Camera {
    Camera::from_pose(
        bounds,
        CameraPose {
            position: glam::Vec3::new(0.0, -3.0, 0.0),
            yaw_radians: 0.0,
            pitch_radians: 0.0,
        },
    )
}

#[test]
fn prepared_packets_interleave_vertices_group_materials_and_pass_file_v_through() {
    let prepared = fixture();
    assert_eq!(prepared.draws.len(), 1);
    assert_eq!(prepared.textures.len(), 1);
    assert_eq!(prepared.draws[0].texture, 0);
    assert_eq!(prepared.draws[0].uv_scale, [2.0, 3.0]);
    assert_eq!(prepared.draws[0].indices, vec![0, 1, 2]);
    assert_eq!(
        prepared.draws[0].vertices[0],
        GpuVertex {
            position: [-0.8, 0.0, -0.4],
            uv: [0.0, 0.0],
            lm_uv: [0.0, 0.0],
            // The fixture piece carries no normals; `prepare_geometry`'s defensive fallback.
            normal: [0.0, 0.0, 1.0],
        }
    );
    assert_eq!(prepared.draws[0].vertices[2].uv, [0.5, 1.0]);
    assert!(prepared.draws[0]
        .model
        .iter()
        .all(|value| value.is_finite()));
    assert_eq!(prepared.bounds, Obb3::aabb([0.0; 3], [1.0; 3]));
}

#[test]
fn legacy_single_stage_path_threads_material_state_clamp_into_the_prepared_stage() {
    // `prepare_draw` (старый путь одной стадии/свёрнутый: все грани скайбокса и прочие
    // одностадийные материалы) жёстко ставил `clamp: false` в `PreparedStage` независимо от
    // `MaterialState`, у которого поля `clamp` не было. Проводка проверяется в обе стороны —
    // регресс ловится и на `false`, и на `true`.
    let texture = DecodedTexture::checkerboard();
    let piece = |name: &str| RenderPiece {
        name: name.into(),
        positions: vec![
            Point3([-0.8, 0.0, -0.4]),
            Point3([0.8, 0.0, -0.4]),
            Point3([0.0, 0.0, 0.8]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.0, 0.0]), Point2([1.0, 0.0]), Point2([0.5, 1.0])],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: Some(name.to_owned()),
        world: identity(),
    };

    let wrapped_state = opaque_state();
    assert!(!wrapped_state.clamp);
    let wrapped = PreparedLevel::from_pieces(
        [(
            piece("env/wrap"),
            "env/wrap",
            texture.clone(),
            [1.0, 1.0],
            wrapped_state,
            Floor::Sky,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap();
    assert!(!wrapped.draws[0].stages[0].clamp);

    let clamped_state = MaterialState {
        clamp: true,
        ..opaque_state()
    };
    let clamped = PreparedLevel::from_pieces(
        [(
            piece("env/clamp"),
            "env/clamp",
            texture,
            [1.0, 1.0],
            clamped_state,
            Floor::Sky,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap();
    assert!(clamped.draws[0].stages[0].clamp);
}

#[test]
fn malformed_render_data_returns_structured_error_without_panicking() {
    let mut piece = RenderPiece {
        name: "bad".into(),
        positions: vec![Point3([0.0; 3])],
        normals: vec![],
        tex_coords: vec![],
        lightmap_uv: Vec::new(),
        indices: vec![1, 1, 1],
        material_name: None,
        world: identity(),
    };
    let texture = DecodedTexture::checkerboard();
    assert!(PreparedLevel::from_pieces(
        [(
            piece.clone(),
            "bad",
            texture.clone(),
            [1.0, 1.0],
            opaque_state(),
            Floor::Unassigned
        )],
        Obb3::empty()
    )
    .is_err());
    piece.indices = vec![0, 0, 0];
    piece.tex_coords = vec![Point2([f32::NAN, 0.0])];
    assert!(PreparedLevel::from_pieces(
        [(
            piece,
            "bad",
            texture,
            [1.0, 1.0],
            opaque_state(),
            Floor::Unassigned
        )],
        Obb3::empty()
    )
    .is_err());
}

#[test]
fn missing_uv_channel_falls_back_to_zeroed_coordinates() {
    // A piece carrying valid positions/indices but no TexCoord2 channel must still prepare (with
    // zeroed UVs) so untextured static geometry renders instead of aborting the whole level.
    let piece = RenderPiece {
        name: "no-uv".into(),
        positions: vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ],
        normals: vec![],
        tex_coords: vec![],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: None,
        world: identity(),
    };
    let prepared = PreparedLevel::from_pieces(
        [(
            piece,
            "no-uv",
            DecodedTexture::checkerboard(),
            [1.0, 1.0],
            opaque_state(),
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .expect("missing UVs must not abort level preparation");
    assert_eq!(prepared.draws.len(), 1);
    assert_eq!(prepared.draws[0].vertices.len(), 3);
    assert!(prepared.draws[0]
        .vertices
        .iter()
        .all(|vertex| vertex.uv == [0.0, 0.0]));
}

#[test]
fn gpu_renderer_renders_offscreen_and_recreates_only_size_or_format_resources() {
    let (device, queue) = test_device();
    let prepared = fixture();
    let camera = test_camera(&prepared.bounds);
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut gpu = create_gpu(
        &device,
        &queue,
        &prepared,
        64,
        64,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    let first = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb),
        &mut gpu,
    );
    assert!(first.iter().any(|pixel| *pixel != [46, 59, 77, 255]));
    assert!(first.iter().any(|pixel| pixel[0] > 200 && pixel[1] < 80));
    let initial = gpu.stats();
    let second = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb),
        &mut gpu,
    );
    assert_eq!(first, second);
    assert_eq!(initial, gpu.stats());
    let _ = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (32, 48, wgpu::TextureFormat::Rgba8UnormSrgb),
        &mut gpu,
    );
    assert_eq!(gpu.stats().buffers_generation, initial.buffers_generation);
    assert_eq!(gpu.stats().textures_generation, initial.textures_generation);
    assert!(gpu.stats().depth_generation > initial.depth_generation);
    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}

fn test_device() -> (wgpu::Device, wgpu::Queue) {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await
            .or_else(|| {
                pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    force_fallback_adapter: true,
                    compatible_surface: None,
                }))
            })?;
        adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("gpu-smoke"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_defaults(),
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                },
                None,
            )
            .await
            .ok()
    })
    .expect("нет адаптера wgpu (даже запасного): GPU-тесты требуют устройства")
}

fn offscreen(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView, wgpu::CommandEncoder) {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let encoder = device.create_command_encoder(&Default::default());
    (color, view, encoder)
}

fn create_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> GpuLevel {
    let (_, view, mut encoder) = offscreen(device, width, height, format);
    let frame = GpuFrame {
        device,
        queue,
        encoder: &mut encoder,
        color: &view,
        format,
        width,
        height,
        scale_factor: 1.0,
    };
    GpuLevel::create(&frame, prepared).unwrap()
}

fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    target: (u32, u32, wgpu::TextureFormat),
    gpu: &mut GpuLevel,
) -> Vec<[u8; 4]> {
    render_with_floors(
        device,
        queue,
        prepared,
        camera,
        target,
        gpu,
        FloorVisibility::All,
    )
}

/// Like `render`, but selects which floors draw (the per-frame filter in `GpuLevel::render`).
fn render_with_floors(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    target: (u32, u32, wgpu::TextureFormat),
    gpu: &mut GpuLevel,
    floors: FloorVisibility,
) -> Vec<[u8; 4]> {
    render_frames(device, queue, prepared, camera, target, gpu, floors, &[0.0])
}

/// Renders a sequence of frames through ONE `GpuLevel` and reads back the last one.
///
/// Each frame gets its own encoder and submission, because `Queue::write_buffer` lands before the
/// *next* submission -- two frames sharing one encoder would both draw the second frame's vertices.
#[allow(clippy::too_many_arguments)]
fn render_frames(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    target: (u32, u32, wgpu::TextureFormat),
    gpu: &mut GpuLevel,
    floors: FloorVisibility,
    clocks: &[f32],
) -> Vec<[u8; 4]> {
    let (width, height, format) = target;
    let (color, view, mut encoder) = offscreen(device, width, height, format);
    for (index, clock) in clocks.iter().enumerate() {
        if index > 0 {
            queue.submit(Some(encoder.finish()));
            encoder = device.create_command_encoder(&Default::default());
        }
        let mut frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format,
            width,
            height,
            scale_factor: 1.0,
        };
        gpu.render(&mut frame, prepared, camera, floors, *clock, 1.0)
            .unwrap();
    }
    let bytes_per_row = 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(bytes_per_row * height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::ImageCopyTexture {
            texture: &color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::ImageCopyBuffer {
            buffer: &readback,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::Maintain::Wait);
    let data = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        for x in 0..width {
            let i = (y * bytes_per_row + x * 4) as usize;
            pixels.push([data[i], data[i + 1], data[i + 2], data[i + 3]]);
        }
    }
    drop(data);
    readback.unmap();
    pixels
}

#[test]
fn nearer_triangle_hides_farther_triangle_and_format_rebuilds_only_pipeline() {
    let (device, queue) = test_device();
    let piece = |name: &str, y: f32| RenderPiece {
        name: name.into(),
        positions: vec![
            Point3([-0.8, y, -0.4]),
            Point3([0.8, y, -0.4]),
            Point3([0.0, y, 0.8]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: Some(name.into()),
        world: identity(),
    };
    let red = DecodedTexture::new(1, 1, vec![255, 0, 0, 255]).unwrap();
    let green = DecodedTexture::new(1, 1, vec![0, 255, 0, 255]).unwrap();
    // Far first is green. The identically shaped red triangle is one unit closer to the camera.
    let prepared = PreparedLevel::from_pieces(
        [
            (
                piece("far", 5.0),
                "far.tga",
                green,
                [1.0, 1.0],
                opaque_state(),
                Floor::Unassigned,
            ),
            (
                piece("near", 4.0),
                "near.tga",
                red,
                [1.0, 1.0],
                opaque_state(),
                Floor::Unassigned,
            ),
        ],
        Obb3::aabb([0.0, 4.5, 0.0], [1.0, 0.5, 1.0]),
    )
    .unwrap();
    let camera = test_camera(&Obb3::aabb([0.0; 3], [1.0; 3]));
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut gpu = create_gpu(
        &device,
        &queue,
        &prepared,
        64,
        64,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    let image = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb),
        &mut gpu,
    );
    assert_eq!(
        image[32 * 64 + 32],
        [255, 0, 0, 255],
        "near red triangle must win the depth test"
    );
    let before_format = gpu.stats();
    let _ = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (64, 64, wgpu::TextureFormat::Rgba8Unorm),
        &mut gpu,
    );
    assert_eq!(
        gpu.stats().buffers_generation,
        before_format.buffers_generation
    );
    assert_eq!(
        gpu.stats().textures_generation,
        before_format.textures_generation
    );
    assert_eq!(gpu.stats().depth_generation, before_format.depth_generation);
    assert!(gpu.stats().pipeline_generation > before_format.pipeline_generation);
    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}

// per-floor visibility ---

#[test]
fn ground_only_visibility_hides_the_numbered_upper_floor_and_reveals_what_is_behind_it() {
    let (device, queue) = test_device();
    let piece = |name: &str, y: f32| RenderPiece {
        name: name.into(),
        positions: vec![
            Point3([-0.8, y, -0.4]),
            Point3([0.8, y, -0.4]),
            Point3([0.0, y, 0.8]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: Some(name.into()),
        world: identity(),
    };
    let blue = DecodedTexture::new(1, 1, vec![0, 0, 255, 255]).unwrap();
    let red = DecodedTexture::new(1, 1, vec![255, 0, 0, 255]).unwrap();
    // Floor 1 (ground, blue) is farther; floor 2 (upper, red) is one unit closer, so it normally
    // wins the depth test -- mirroring the "far"/"near" fixture above, but tagged by floor rather
    // than left `Unassigned`.
    let prepared = PreparedLevel::from_pieces(
        [
            (
                piece("floor1", 5.0),
                "floor1.tga",
                blue,
                [1.0, 1.0],
                opaque_state(),
                Floor::Numbered(1),
            ),
            (
                piece("floor2", 4.0),
                "floor2.tga",
                red,
                [1.0, 1.0],
                opaque_state(),
                Floor::Numbered(2),
            ),
        ],
        Obb3::aabb([0.0, 4.5, 0.0], [1.0, 0.5, 1.0]),
    )
    .unwrap();
    let camera = test_camera(&Obb3::aabb([0.0; 3], [1.0; 3]));
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut gpu = create_gpu(
        &device,
        &queue,
        &prepared,
        64,
        64,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    let target = (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb);
    let all = render_with_floors(
        &device,
        &queue,
        &prepared,
        &camera,
        target,
        &mut gpu,
        FloorVisibility::All,
    );
    assert_eq!(
        all[32 * 64 + 32],
        [255, 0, 0, 255],
        "with every floor visible, the nearer floor2 draw wins the depth test as usual"
    );
    let ground_only = render_with_floors(
        &device,
        &queue,
        &prepared,
        &camera,
        target,
        &mut gpu,
        FloorVisibility::GroundOnly,
    );
    assert_eq!(
        ground_only[32 * 64 + 32],
        [0, 0, 255, 255],
        "hiding the upper floor must reveal the ground floor draw behind it, not just blend it"
    );
    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}

#[test]
fn ground_only_visibility_never_hides_unassigned_draws() {
    let (device, queue) = test_device();
    let piece = |name: &str, x: f32| RenderPiece {
        name: name.into(),
        positions: vec![
            Point3([x - 0.8, 4.0, -0.4]),
            Point3([x + 0.8, 4.0, -0.4]),
            Point3([x, 4.0, 0.8]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: Some(name.into()),
        world: identity(),
    };
    let blue = DecodedTexture::new(1, 1, vec![0, 0, 255, 255]).unwrap();
    let red = DecodedTexture::new(1, 1, vec![255, 0, 0, 255]).unwrap();
    let green = DecodedTexture::new(1, 1, vec![0, 255, 0, 255]).unwrap();
    // Side by side in view, non-overlapping, so a plain full-image color search tells the three
    // apart without depending on exact projected pixel coordinates.
    let prepared = PreparedLevel::from_pieces(
        [
            (
                piece("floor1", -3.0),
                "floor1.tga",
                blue,
                [1.0, 1.0],
                opaque_state(),
                Floor::Numbered(1),
            ),
            (
                piece("floor2", 0.0),
                "floor2.tga",
                red,
                [1.0, 1.0],
                opaque_state(),
                Floor::Numbered(2),
            ),
            (
                piece("placed-object", 3.0),
                "object.tga",
                green,
                [1.0, 1.0],
                opaque_state(),
                Floor::Unassigned,
            ),
        ],
        Obb3::aabb([0.0, 4.5, 0.0], [4.0, 0.5, 1.0]),
    )
    .unwrap();
    let camera = test_camera(&Obb3::aabb([0.0; 3], [1.0; 3]));
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut gpu = create_gpu(
        &device,
        &queue,
        &prepared,
        64,
        64,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    let target = (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb);
    let all = render_with_floors(
        &device,
        &queue,
        &prepared,
        &camera,
        target,
        &mut gpu,
        FloorVisibility::All,
    );
    assert!(
        all.contains(&[0, 0, 255, 255])
            && all.contains(&[255, 0, 0, 255])
            && all.contains(&[0, 255, 0, 255]),
        "sanity check: all three draws must be in view before toggling floors"
    );
    let ground_only = render_with_floors(
        &device,
        &queue,
        &prepared,
        &camera,
        target,
        &mut gpu,
        FloorVisibility::GroundOnly,
    );
    assert!(
        ground_only.iter().all(|pixel| *pixel != [255, 0, 0, 255]),
        "the numbered floor2 draw must not render under GroundOnly"
    );
    assert!(
        ground_only.contains(&[0, 0, 255, 255]),
        "the numbered floor1 (ground) draw must still render under GroundOnly"
    );
    assert!(
        ground_only.contains(&[0, 255, 0, 255]),
        "an Unassigned draw must still render under GroundOnly"
    );
    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}

#[test]
fn prepared_material_keys_deduplicate_and_reject_nonfinite_transform_or_zero_texture() {
    let piece = |name: &str, world: Matrix3| RenderPiece {
        name: name.into(),
        positions: vec![Point3([0.0; 3]); 3],
        normals: vec![],
        tex_coords: vec![Point2([0.0; 2]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: None,
        world,
    };
    let texture = DecodedTexture::checkerboard();
    let prepared = PreparedLevel::from_pieces(
        [
            (
                piece("first", identity()),
                "shared\\material.tga",
                texture.clone(),
                [1.0, 1.0],
                opaque_state(),
                Floor::Unassigned,
            ),
            (
                piece("second", identity()),
                "Shared/material.tga",
                texture,
                [1.0, 1.0],
                opaque_state(),
                Floor::Unassigned,
            ),
        ],
        Obb3::empty(),
    )
    .unwrap();
    assert_eq!(
        prepared.texture_keys.as_ref(),
        ["shared/material.tga".to_owned()]
    );
    assert_eq!(
        prepared
            .draws
            .iter()
            .map(|draw| draw.texture)
            .collect::<Vec<_>>(),
        [0, 0]
    );
    let mut nonfinite = identity();
    nonfinite.0[12] = f32::NAN;
    assert!(PreparedLevel::from_pieces(
        [(
            piece("nonfinite", nonfinite),
            "valid",
            DecodedTexture::checkerboard(),
            [1.0, 1.0],
            opaque_state(),
            Floor::Unassigned
        )],
        Obb3::empty()
    )
    .is_err());
    let zero = DecodedTexture {
        width: 0,
        height: 0,
        rgba: vec![],
        shipped_mips: vec![],
    };
    assert!(PreparedLevel::from_pieces(
        [(
            piece("zero", identity()),
            "zero",
            zero,
            [1.0, 1.0],
            opaque_state(),
            Floor::Unassigned
        )],
        Obb3::empty()
    )
    .is_err());
}

#[test]
fn four_corner_texture_keeps_file_v_orientation_through_the_gpu_pipeline() {
    let (device, queue) = test_device();
    let piece = RenderPiece {
        name: "four-corner quad".into(),
        // Bottom-left, bottom-right, top-left, top-right in the Z-up world.
        positions: vec![
            Point3([-0.9, 4.0, -0.9]),
            Point3([0.9, 4.0, -0.9]),
            Point3([-0.9, 4.0, 0.9]),
            Point3([0.9, 4.0, 0.9]),
        ],
        normals: vec![],
        // Interior file UVs avoid Repeat's exact-1 wrap.
        tex_coords: vec![
            Point2([0.25, 0.75]), // bottom-left  -> decoded bottom-left (blue)
            Point2([0.75, 0.75]), // bottom-right -> decoded bottom-right (yellow)
            Point2([0.25, 0.25]), // top-left     -> decoded top-left (red)
            Point2([0.75, 0.25]), // top-right    -> decoded top-right (green)
        ],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2, 2, 1, 3],
        material_name: Some("four-corner".into()),
        world: identity(),
    };
    // Текстура 8x8 из четырёх СПЛОШНЫХ квадрантов 4x4, не 2x2: с мипмаппингом включилась
    // трилинейная фильтрация — UV на границе двух текселей уже не плато цвета (смешивается с
    // соседом везде, кроме бесконечно малой точки), а UV 0.25/0.75 попадают в СЕРЕДИНУ блока и дают
    // точный цвет.
    let texture = solid_quadrant_texture();
    // `nomipmap`: тест про ориентацию UV/V через конвейер, не про мип-фильтрацию — фикстура
    // выведена из мип-цепочки целиком (страховка к большой текстуре выше: фиксированные камера и
    // квад не рассчитаны на конкретный мип-уровень).
    let state = MaterialState {
        no_mipmap: true,
        ..opaque_state()
    };
    let prepared = PreparedLevel::from_pieces(
        [(
            piece,
            "fixture/four-corner.tga",
            texture,
            [1.0, 1.0],
            state,
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0, 4.0, 0.0], [1.0, 0.1, 1.0]),
    )
    .unwrap();
    let camera = test_camera(&Obb3::aabb([0.0; 3], [1.0; 3]));
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut gpu = create_gpu(
        &device,
        &queue,
        &prepared,
        64,
        64,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    let image = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb),
        &mut gpu,
    );
    // Search interior windows rather than edge pixels: rasterization and perspective may move an
    // edge by a pixel, but cannot move a whole fixture quadrant to the wrong window.
    assert_window_contains(&image, 64, 12..28, 12..28, [255, 0, 0, 255], "top-left red");
    assert_window_contains(
        &image,
        64,
        36..52,
        12..28,
        [0, 255, 0, 255],
        "top-right green",
    );
    assert_window_contains(
        &image,
        64,
        12..28,
        36..52,
        [0, 0, 255, 255],
        "bottom-left blue",
    );
    assert_window_contains(
        &image,
        64,
        36..52,
        36..52,
        [255, 255, 0, 255],
        "bottom-right yellow",
    );
    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}

/// An 8x8 RGBA8 texture of four solid 4x4 quadrants (top-left red, top-right green, bottom-left
/// blue, bottom-right yellow) -- see
/// `four_corner_texture_keeps_file_v_orientation_through_the_gpu_pipeline`'s own comment for why
/// this replaced a 2x2 four-single-texel texture once trilinear filtering became real.
fn solid_quadrant_texture() -> DecodedTexture {
    const SIZE: usize = 8;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let color: [u8; 4] = match (x < SIZE / 2, y < SIZE / 2) {
                (true, true) => [255, 0, 0, 255],
                (false, true) => [0, 255, 0, 255],
                (true, false) => [0, 0, 255, 255],
                (false, false) => [255, 255, 0, 255],
            };
            let index = (y * SIZE + x) * 4;
            rgba[index..index + 4].copy_from_slice(&color);
        }
    }
    DecodedTexture::new(SIZE as u32, SIZE as u32, rgba).unwrap()
}

// --- Mipmaps and filtering.

fn single_quad_piece(texture_key: &'static str) -> RenderPiece {
    RenderPiece {
        name: "mip-quad".into(),
        positions: vec![
            Point3([-0.8, 0.0, -0.4]),
            Point3([0.8, 0.0, -0.4]),
            Point3([0.0, 0.0, 0.8]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.0, 0.0]), Point2([1.0, 0.0]), Point2([0.5, 1.0])],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: Some(texture_key.into()),
        world: identity(),
    }
}

/// Градиент заданного размера — проверка мип-цепочки через реальную загрузку в GPU (не только
/// чистые тесты `level::mipmap`). **16x8** — обычная степень двойки: генератор оригинала делит с
/// округлением вверх (для степени двойки это `base >> level` wgpu), вся цепочка (8x4 и 4x2; стоп,
/// когда короткая сторона достигает 2 — оригинал не создаёт уровень со стороной 1: `sub_4BF530` @
/// `0x4BF530`) идёт через `queue.write_texture`. **5x3** — не степень двойки: правила деления
/// расходятся с первого уровня, поэтому `mip_upload_levels` останавливает цепочку и грузит одну
/// базу — тоже путь без ошибки валидации wgpu.
fn gradient_texture(width: usize, height: usize) -> DecodedTexture {
    let mut rgba = vec![0u8; width * height * 4];
    for y in 0..height {
        for x in 0..width {
            let index = (y * width + x) * 4;
            rgba[index..index + 4].copy_from_slice(&[(x * 40) as u8, (y * 60) as u8, 128, 255]);
        }
    }
    DecodedTexture::new(width as u32, height as u32, rgba).unwrap()
}

#[test]
fn generated_and_single_level_textures_both_render_without_wgpu_validation_errors() {
    let (device, queue) = test_device();
    let bounds = Obb3::aabb([0.0; 3], [1.0; 3]);
    let camera = test_camera(&bounds);
    for (width, height) in [(16usize, 8usize), (5, 3)] {
        for no_mipmap in [false, true] {
            let state = MaterialState {
                no_mipmap,
                ..opaque_state()
            };
            let prepared = PreparedLevel::from_pieces(
                [(
                    single_quad_piece("mip-test"),
                    "mip-test",
                    gradient_texture(width, height),
                    [1.0, 1.0],
                    state,
                    Floor::Unassigned,
                )],
                bounds,
            )
            .unwrap();
            device.push_error_scope(wgpu::ErrorFilter::Validation);
            let mut gpu = create_gpu(
                &device,
                &queue,
                &prepared,
                64,
                64,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            );
            let image = render(
                &device,
                &queue,
                &prepared,
                &camera,
                (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb),
                &mut gpu,
            );
            assert!(
                image.iter().any(|pixel| *pixel != image[0]),
                "{width}x{height} no_mipmap={no_mipmap}: the quad must actually render, \
                 not just clear to background"
            );
            assert!(
                pollster::block_on(device.pop_error_scope()).is_none(),
                "wgpu validation error uploading a mip chain \
                 ({width}x{height}, no_mipmap={no_mipmap})"
            );
        }
    }
}

#[test]
fn a_shipped_mip_chain_is_preferred_over_a_generated_one_and_uploads_without_validation_errors() {
    let (device, queue) = test_device();
    // 4x4 base + a shipped 2x2 and 1x1 level (the "prefer the shipped mips over
    // generated ones where they exist"): `create_texture`/`mip_upload_levels` must upload THESE
    // three levels, not a hand-generated chain, when `shipped_mips` is non-empty.
    let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4])
        .unwrap()
        .with_shipped_mips(vec![
            MipLevel {
                width: 2,
                height: 2,
                rgba: vec![100u8; 2 * 2 * 4],
            },
            MipLevel {
                width: 1,
                height: 1,
                rgba: vec![50u8; 4],
            },
        ]);
    let bounds = Obb3::aabb([0.0; 3], [1.0; 3]);
    let camera = test_camera(&bounds);
    let prepared = PreparedLevel::from_pieces(
        [(
            single_quad_piece("shipped-mip-test"),
            "shipped-mip-test",
            texture,
            [1.0, 1.0],
            opaque_state(),
            Floor::Unassigned,
        )],
        bounds,
    )
    .unwrap();
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut gpu = create_gpu(
        &device,
        &queue,
        &prepared,
        64,
        64,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    let image = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb),
        &mut gpu,
    );
    assert!(image.iter().any(|pixel| *pixel != image[0]));
    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error uploading a shipped mip chain"
    );
}

#[test]
fn a_shipped_mip_chain_deeper_than_the_texture_supports_is_truncated_not_panicked_on() {
    // Битый/враждебный шипнутый DDS: `dwMipMapCount` может запросить больше мип-уровней, чем держат
    // размеры (`dds.rs` ограничивает заявленное `[1, 32]`, не нужным числом): 512x512 DXT1 с
    // `dwMipMapCount = 15` при валидной цепочке в 10 уровней (уровни 11-15 — 1x1, проверка
    // усечённых блоков на ~40 хвостовых байтах не срабатывает).
    let (device, queue) = test_device();
    let texture = DecodedTexture::new(4, 4, vec![200u8; 4 * 4 * 4])
        .unwrap()
        .with_shipped_mips(vec![
            MipLevel {
                width: 2,
                height: 2,
                rgba: vec![150u8; 2 * 2 * 4],
            },
            MipLevel {
                width: 1,
                height: 1,
                rgba: vec![100u8; 4],
            },
            MipLevel {
                width: 1,
                height: 1,
                rgba: vec![100u8; 4],
            },
            MipLevel {
                width: 1,
                height: 1,
                rgba: vec![100u8; 4],
            },
        ]);
    let bounds = Obb3::aabb([0.0; 3], [1.0; 3]);
    let camera = test_camera(&bounds);
    let prepared = PreparedLevel::from_pieces(
        [(
            single_quad_piece("oversized-mip-chain"),
            "oversized-mip-chain",
            texture,
            [1.0, 1.0],
            opaque_state(),
            Floor::Unassigned,
        )],
        bounds,
    )
    .unwrap();
    let mut gpu = create_gpu(
        &device,
        &queue,
        &prepared,
        64,
        64,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );
    let image = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb),
        &mut gpu,
    );
    assert!(
        image.iter().any(|pixel| *pixel != image[0]),
        "the quad must still render (with a truncated mip chain), not panic"
    );
}

fn assert_window_contains(
    image: &[[u8; 4]],
    width: usize,
    x: std::ops::Range<usize>,
    y: std::ops::Range<usize>,
    expected: [u8; 4],
    quadrant: &str,
) {
    assert!(
        y.flat_map(|row| x.clone().map(move |column| image[row * width + column]))
            .any(|pixel| pixel == expected),
        "expected {expected:?} inside {quadrant} window"
    );
}

#[test]
fn gpu_level_rejects_same_length_prepared_resource_mutations() {
    let (device, queue) = test_device();
    let prepared = two_texture_fixture();
    let camera = test_camera(&prepared.bounds);
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let mut gpu = create_gpu(
        &device,
        &queue,
        &prepared,
        64,
        64,
        wgpu::TextureFormat::Rgba8UnormSrgb,
    );

    let mut geometry = prepared.clone();
    Arc::make_mut(&mut geometry.draws)[0].vertices[0].position[0] += 0.125;
    assert_resource_mismatch(&device, &queue, &mut gpu, &geometry, &camera);
    let mut texture_ref = prepared.clone();
    Arc::make_mut(&mut texture_ref.draws)[0].texture = 1;
    assert_resource_mismatch(&device, &queue, &mut gpu, &texture_ref, &camera);
    let mut key = prepared.clone();
    Arc::make_mut(&mut key.texture_keys)[0] = "mutated/key.tga".into();
    assert_resource_mismatch(&device, &queue, &mut gpu, &key, &camera);
    let mut rgba = prepared.clone();
    Arc::make_mut(&mut Arc::make_mut(&mut rgba.textures)[0]).rgba[0] ^= 0xFF;
    assert_resource_mismatch(&device, &queue, &mut gpu, &rgba, &camera);
    let mut bounds = prepared.clone();
    bounds.bounds.center[0] = 42.0;
    assert_resource_mismatch(&device, &queue, &mut gpu, &bounds, &camera);
    device.poll(wgpu::Maintain::Wait);
    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}

#[test]
fn pure_gpu_limit_validation_rejects_before_allocation_or_upload() {
    let prepared = fixture();
    let mut limits = wgpu::Limits::downlevel_defaults();
    limits.max_texture_dimension_2d = 32;
    assert!(matches!(
        kdgame::level::gpu::validate_gpu_requirements(&prepared, 64, 16, &limits),
        Err(kdgame::level::gpu::GpuError::LimitExceeded {
            resource: "target/depth texture width",
            ..
        })
    ));
    limits.max_texture_dimension_2d = 1;
    assert!(matches!(
        kdgame::level::gpu::validate_gpu_requirements(&prepared, 1, 1, &limits),
        Err(kdgame::level::gpu::GpuError::LimitExceeded {
            resource: "texture width",
            ..
        })
    ));
    assert!(kdgame::level::gpu::rgba8_bytes_per_row(u32::MAX).is_err());
    limits = wgpu::Limits::downlevel_defaults();
    // Место под `CameraUniform` (32 * 4 = 128 байт: своя view-матрица рядом с view-projection),
    // `DrawUniform` (68 * 4 = 272: с `tex_transform`/`color_multiplier` и полями слоя второй
    // стадии) и вершинный буфер фикстуры из 3 вершин (3 * size_of::<GpuVertex>() = 120), но не под
    // негабаритные случаи ниже.
    limits.max_buffer_size = 272;
    let mut oversized_vertex = prepared.clone();
    // 7 * 40 = 280 байт, больше 272.
    Arc::make_mut(&mut oversized_vertex.draws)[0]
        .vertices
        .extend(
            [GpuVertex {
                position: [0.0; 3],
                uv: [0.0; 2],
                lm_uv: [0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
            }; 4],
        );
    assert!(matches!(
        kdgame::level::gpu::validate_gpu_requirements(&oversized_vertex, 1, 1, &limits),
        Err(kdgame::level::gpu::GpuError::LimitExceeded {
            resource: "vertex buffer",
            ..
        })
    ));
    let mut oversized_index = prepared.clone();
    // 90 * size_of::<u32>() = 360 байт, больше 272.
    Arc::make_mut(&mut oversized_index.draws)[0].indices = vec![0; 90];
    assert!(matches!(
        kdgame::level::gpu::validate_gpu_requirements(&oversized_index, 1, 1, &limits),
        Err(kdgame::level::gpu::GpuError::LimitExceeded {
            resource: "index buffer",
            ..
        })
    ));
    // `validate_gpu_requirements` checks `camera uniform` before `draw uniform`, unconditionally --
    // a binding size of 79 rejects `CameraUniform` regardless of `DrawUniform`'s own size, since
    // the camera check runs first and returns immediately.
    limits = wgpu::Limits::downlevel_defaults();
    limits.max_uniform_buffer_binding_size = 79;
    assert!(matches!(
        kdgame::level::gpu::validate_gpu_requirements(&prepared, 1, 1, &limits),
        Err(kdgame::level::gpu::GpuError::LimitExceeded {
            resource: "camera uniform",
            ..
        })
    ));
    limits = wgpu::Limits::downlevel_defaults();
    limits.max_bind_groups = 2;
    assert!(matches!(
        kdgame::level::gpu::validate_gpu_requirements(&prepared, 1, 1, &limits),
        Err(kdgame::level::gpu::GpuError::LimitExceeded {
            resource: "bind groups",
            ..
        })
    ));
}

fn two_texture_fixture() -> PreparedLevel {
    let piece = |name: &str| RenderPiece {
        name: name.into(),
        positions: vec![Point3([0.0; 3]); 3],
        normals: vec![],
        tex_coords: vec![Point2([0.0; 2]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: None,
        world: identity(),
    };
    PreparedLevel::from_pieces(
        [
            (
                piece("first"),
                "first.tga",
                DecodedTexture::new(1, 1, vec![255, 0, 0, 255]).unwrap(),
                [1.0, 1.0],
                opaque_state(),
                Floor::Unassigned,
            ),
            (
                piece("second"),
                "second.tga",
                DecodedTexture::new(1, 1, vec![0, 255, 0, 255]).unwrap(),
                [1.0, 1.0],
                opaque_state(),
                Floor::Unassigned,
            ),
        ],
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap()
}

fn assert_resource_mismatch(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    gpu: &mut GpuLevel,
    prepared: &PreparedLevel,
    camera: &Camera,
) {
    let (_, view, mut encoder) = offscreen(device, 64, 64, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut frame = GpuFrame {
        device,
        queue,
        encoder: &mut encoder,
        color: &view,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        width: 64,
        height: 64,
        scale_factor: 1.0,
    };
    assert!(matches!(
        gpu.render(&mut frame, prepared, camera, FloorVisibility::All, 0.0, 1.0),
        Err(kdgame::level::gpu::GpuError::ResourceMismatch)
    ));
}

#[test]
fn prepared_level_rejects_nonfinite_bounds_before_gpu_creation() {
    let piece = RenderPiece {
        name: "bounds".into(),
        positions: vec![Point3([0.0; 3]); 3],
        normals: vec![],
        tex_coords: vec![Point2([0.0; 2]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: None,
        world: identity(),
    };
    for bounds in [
        Obb3 {
            empty: 0,
            axes: [f32::NAN; 9],
            half: [1.0; 3],
            center: [0.0; 3],
        },
        Obb3 {
            empty: 0,
            axes: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
            half: [f32::INFINITY, 1.0, 1.0],
            center: [0.0; 3],
        },
        Obb3 {
            empty: 1,
            axes: [0.0; 9],
            half: [0.0; 3],
            center: [f32::NEG_INFINITY, 0.0, 0.0],
        },
    ] {
        assert!(
            PreparedLevel::from_pieces(
                [(
                    piece.clone(),
                    "bounds.tga",
                    DecodedTexture::checkerboard(),
                    [1.0, 1.0],
                    opaque_state(),
                    Floor::Unassigned
                )],
                bounds,
            )
            .is_err(),
            "non-finite bounds must be rejected: {bounds:?}"
        );
    }
}

#[test]
fn buffer_init_allocation_matches_wgpu_alignment_before_limit_checks() {
    use kdgame::level::gpu::buffer_init_allocation_size;

    assert_eq!(buffer_init_allocation_size(0).unwrap(), 0);
    let allocated = buffer_init_allocation_size(6).unwrap();
    assert_eq!(
        allocated, 8,
        "wgpu create_buffer_init rounds 3 u16 indices to 8 bytes"
    );
    let fits_synthetic_limit = |limit| allocated <= limit;
    assert!(
        !fits_synthetic_limit(6),
        "synthetic max_buffer_size=6 must reject"
    );
    assert!(
        !fits_synthetic_limit(7),
        "synthetic max_buffer_size=7 must reject"
    );
    assert!(
        fits_synthetic_limit(8),
        "synthetic max_buffer_size=8 accepts"
    );
    assert!(matches!(
        buffer_init_allocation_size(u64::MAX),
        Err(kdgame::level::gpu::GpuError::ArithmeticOverflow { .. })
    ));
}

// base texture x lightmap x 2 ---
//
// See crates/kdgame/recon/LEVEL-FORMAT.md.

/// A full-screen-ish quad carrying BOTH UV sets, sampling a flat base and a flat lightmap.
fn lightmapped_fixture(base: [u8; 4], light: [u8; 4]) -> PreparedLevel {
    let piece = RenderPiece {
        name: "lightmapped quad".into(),
        positions: vec![
            Point3([-0.9, 4.0, -0.9]),
            Point3([0.9, 4.0, -0.9]),
            Point3([-0.9, 4.0, 0.9]),
            Point3([0.9, 4.0, 0.9]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.5, 0.5]); 4],
        lightmap_uv: vec![Point2([0.5, 0.5]); 4],
        indices: vec![0, 1, 2, 2, 1, 3],
        material_name: Some("flat".into()),
        world: identity(),
    };
    let base = DecodedTexture::new(1, 1, base.to_vec()).unwrap();
    let light = DecodedTexture::new(1, 1, light.to_vec()).unwrap();
    PreparedLevel::from_pieces(
        [(
            piece,
            "flat/base.tga",
            base,
            [1.0, 1.0],
            opaque_state(),
            Floor::Unassigned,
        )],
        Obb3::aabb([0.0; 3], [1.0; 3]),
    )
    .unwrap()
    .with_lightmap(light)
    .unwrap()
}

#[test]
fn prepare_interleaves_both_uv_sets() {
    let piece = RenderPiece {
        name: "two-uv".into(),
        positions: vec![
            Point3([0.0, 0.0, 0.0]),
            Point3([1.0, 0.0, 0.0]),
            Point3([0.0, 1.0, 0.0]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.0, 0.0]), Point2([4.0, 0.0]), Point2([0.0, 4.0])],
        lightmap_uv: vec![
            Point2([0.25, 0.0]),
            Point2([0.75, 0.0]),
            Point2([0.25, 1.0]),
        ],
        indices: vec![0, 1, 2],
        material_name: Some("m".into()),
        world: identity(),
    };
    let texture = DecodedTexture::new(1, 1, vec![255; 4]).unwrap();
    let prepared = PreparedLevel::from_pieces(
        [(
            piece,
            "m",
            texture,
            [1.0, 1.0],
            opaque_state(),
            Floor::Unassigned,
        )],
        Obb3::empty(),
    )
    .unwrap();
    let vertices = &prepared.draws[0].vertices;

    // Both sets survive as distinct channels, and neither is flipped: the file V origin is
    // top-left already.
    assert_eq!(vertices[0].uv, [0.0, 0.0]);
    assert_eq!(vertices[0].lm_uv, [0.25, 0.0]);
    assert_eq!(vertices[1].uv, [4.0, 0.0]);
    assert_eq!(vertices[1].lm_uv, [0.75, 0.0]);
    assert_eq!(vertices[2].uv, [0.0, 4.0]);
    assert_eq!(vertices[2].lm_uv, [0.25, 1.0]);
}

#[test]
fn a_piece_without_lightmap_uvs_gets_a_zeroed_second_set() {
    // Mirrors the zero-fill hardening for a missing base UV: a piece with no lightmap UV must
    // still render rather than abort the level.
    let prepared = fixture();
    assert!(prepared.draws[0]
        .vertices
        .iter()
        .all(|vertex| vertex.lm_uv == [0.0, 0.0]));
}

#[test]
fn a_level_without_an_atlas_has_no_lightmap_texture() {
    assert!(fixture().lightmap.is_none());
}

#[test]
fn offscreen_multiply_is_base_times_light_times_two() {
    let (device, queue) = test_device();
    // Deliberately mid-range values so the 2x overbright neither saturates nor rounds to zero:
    // 0.5 base x 0.25 light x 2 = 0.25.
    let base = [128, 64, 32, 255];
    let light = [64, 128, 255, 255];
    let target = (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb);

    let lit = lightmapped_fixture(base, light);
    let mut gpu = create_gpu(&device, &queue, &lit, target.0, target.1, target.2);
    let lit_pixels = render(
        &device,
        &queue,
        &lit,
        &test_camera(&lit.bounds),
        target,
        &mut gpu,
    );

    let unlit = lightmapped_fixture(base, light);
    let unlit = PreparedLevel {
        lightmap: None,
        ..unlit
    };
    let mut gpu = create_gpu(&device, &queue, &unlit, target.0, target.1, target.2);
    let unlit_pixels = render(
        &device,
        &queue,
        &unlit,
        &test_camera(&unlit.bounds),
        target,
        &mut gpu,
    );

    let center = (target.1 as usize / 2) * target.0 as usize + target.0 as usize / 2;
    let lit_texel = lit_pixels[center];
    let unlit_texel = unlit_pixels[center];

    // Base-only must be the base color exactly -- the base path is unchanged.
    assert_eq!(
        [unlit_texel[0], unlit_texel[1], unlit_texel[2]],
        [base[0], base[1], base[2]],
        "the lightmaps-off path must stay byte-identical to M2"
    );

    // base * light * 2 в ГАММА-пространстве: оригинал — фиксированный 8-битный DirectDraw-бленд,
    // арифметика над закодированными значениями, поэтому тексель лайтмапа `0.5` нейтрален под 2x
    // overbright; умножение линеаризованных сэмплов раздавило бы середину серого примерно до трети.
    for channel in 0..3 {
        let gamma = |value: u8| f64::from(value) / 255.0;
        let expected = ((gamma(base[channel]) * gamma(light[channel]) * 2.0).clamp(0.0, 1.0)
            * 255.0)
            .round() as i32;
        let actual = i32::from(lit_texel[channel]);
        assert!(
            (actual - expected).abs() <= 3,
            "channel {channel}: expected ~{expected}, got {actual} (lit={lit_texel:?})"
        );
        if expected != i32::from(unlit_texel[channel]) {
            assert_ne!(
                lit_texel[channel], unlit_texel[channel],
                "channel {channel}: the multiply must change the result"
            );
        }
    }

    // The defining property of the 2x overbright: a lightmap value of 128 is NEUTRAL, leaving the
    // base untouched. Channel 1 above is exactly that case (light = 128), and it is only true
    // because the multiply runs in gamma space.
    assert_eq!(light[1], 128, "channel 1 is the neutral-lightmap case");
    assert_eq!(
        lit_texel[1], base[1],
        "a lightmap value of 128 must leave the base color unchanged"
    );
    // Channel 0 darkens (light 64 < 128) and channel 2 brightens (light 255 > 128).
    assert!(
        lit_texel[0] < base[0],
        "a lightmap value below 128 must darken"
    );
    assert!(
        lit_texel[2] > base[2],
        "a lightmap value above 128 must brighten"
    );
}

/// Слой на второй стадии устройства рисуется в проходе первой стадии ({ДИЗ sub_4B36B0 →
/// sub_4B4980}): `BLENDTEXTUREALPHA` берёт цвет слоя, альфы перемножаются, проверку альфы и
/// смешивание с кадром делает состояние первой стадии. Первая стадия — маска с проверкой альфы
/// (левая половина альфа 0, правая 255), слой — красный с альфой 255, как `met_constr` ВЗ.
/// Левая половина остаётся фоном; отдельным проходом слой залил бы её красным.
#[test]
fn a_folded_layer_draws_only_where_the_first_stage_passes_its_alpha_test() {
    use kdgame::level::gpu::{StageInput, StageTextureInput};
    use kdgame::level::shader::{AlphaGen, RgbGen, SecondUnitOp, StageUvSet};
    let (device, queue) = test_device();
    let target = (64, 64, wgpu::TextureFormat::Rgba8Unorm);
    let piece = RenderPiece {
        name: "mask quad".into(),
        positions: vec![
            Point3([-0.9, 4.0, -0.9]),
            Point3([0.9, 4.0, -0.9]),
            Point3([-0.9, 4.0, 0.9]),
            Point3([0.9, 4.0, 0.9]),
        ],
        normals: vec![],
        tex_coords: vec![
            Point2([0.0, 0.0]),
            Point2([1.0, 0.0]),
            Point2([0.0, 1.0]),
            Point2([1.0, 1.0]),
        ],
        lightmap_uv: vec![],
        indices: vec![0, 1, 2, 2, 1, 3],
        material_name: Some("met_constr".into()),
        world: identity(),
    };
    let alpha_blend = BlendMode::Blend {
        source: BlendFactor::SrcAlpha,
        destination: BlendFactor::InvSrcAlpha,
    };
    let stage = |key: &'static str, texture: DecodedTexture, alpha_test, fold| StageInput {
        texture: StageTextureInput::Map { key, texture },
        blend: alpha_blend,
        uv_scale: [1.0, 1.0],
        alpha_test,
        depth_write: false,
        depth_equal: false,
        clamp: true,
        reflection: false,
        no_mipmap: true,
        rgb_gen: RgbGen::None,
        alpha_gen: AlphaGen::None,
        tcmod: Vec::new(),
        zbias: None,
        uv_set: StageUvSet::Surface,
        fold,
    };
    // Маска 2×1: слева альфа 0, справа 255 (цвет у обеих — серый).
    let mask = DecodedTexture::new(2, 1, vec![90, 90, 90, 0, 90, 90, 90, 255]).unwrap();
    let red = DecodedTexture::new(1, 1, vec![255, 0, 0, 255]).unwrap();
    let render_with = |fold: Option<SecondUnitOp>| {
        let prepared = PreparedLevel::from_multistage_pieces(
            [(
                piece.clone(),
                MaterialState {
                    blend: alpha_blend,
                    alpha_test: Some(0.5),
                    ..opaque_state()
                },
                vec![
                    stage("mask.tga", mask.clone(), Some(0.5), None),
                    stage("run.tga", red.clone(), None, fold),
                ],
                Floor::Unassigned,
            )],
            Obb3::aabb([0.0; 3], [1.0; 3]),
        )
        .unwrap();
        let mut gpu = create_gpu(&device, &queue, &prepared, target.0, target.1, target.2);
        let pixels = render(
            &device,
            &queue,
            &prepared,
            &test_camera(&prepared.bounds),
            target,
            &mut gpu,
        );
        (prepared.draws[0].stages.len(), pixels)
    };
    let row = target.1 as usize / 2 * target.0 as usize;
    let is_red = |pixel: [u8; 4]| pixel[0] > 200 && pixel[1] < 40 && pixel[2] < 40;
    let red_columns = |pixels: &[[u8; 4]]| {
        (0..target.0 as usize)
            .filter(|&x| is_red(pixels[row + x]))
            .collect::<Vec<_>>()
    };

    // Слой своим проходом красит всю поверхность — то, что было до правки; по нему же видно,
    // где в кадре квадрат.
    let (stages, separate) = render_with(None);
    assert_eq!(stages, 2);
    let quad = red_columns(&separate);
    let (&left, &right) = (quad.first().unwrap(), quad.last().unwrap());
    assert!(right - left >= 4, "квадрат в кадре: {quad:?}");

    let (stages, folded) = render_with(Some(SecondUnitOp::BlendTextureAlpha));
    assert_eq!(stages, 1, "слой ушёл во вторую стадию прохода маски");
    assert!(
        !is_red(folded[row + left]),
        "маска отсекла левую половину: {:?}",
        folded[row + left]
    );
    assert!(
        is_red(folded[row + right]),
        "справа маска пропустила слой: {:?}",
        folded[row + right]
    );
    assert!(red_columns(&folded).len() < quad.len());
}

// `effective_cull`/`effective_front_face` теперь разрешают `cull back`/`cull front` на draw
// размещённого объекта ([`Floor::Unassigned`]) по его мажоритарной `FrontFacePolarity`
// (`level/winding.rs`), а не общим `CullMode::None`.

#[test]
fn per_asset_front_face_culls_majority_polarity_object_geometry_and_leaves_ambiguous_geometry_two_sided(
) {
    let (device, queue) = test_device();
    let white = DecodedTexture::new(1, 1, vec![255, 255, 255, 255]).unwrap();
    let cull_back_state = MaterialState {
        cull: CullMode::Back,
        ..opaque_state()
    };
    let bounds = Obb3::aabb([0.0; 3], [1.0; 3]);
    // Looks toward `+Y` from `(0, -3, 0)`: this is the "front" pose every other test in this file
    // calls `test_camera` -- it sees a flat XZ-plane triangle's `-Y`-outward-normal side.
    let front_camera = test_camera(&bounds);
    // The SAME triangle's opposite side: `(0, 3, 0)` looking toward `-Y` (`yaw = PI` negates
    // `forward()`'s `sin_yaw`/`cos_yaw`, per `camera.rs`'s `forward()`), i.e. viewed from behind
    // relative to a `-Y`-outward stored normal.
    let back_camera = Camera::from_pose(
        &bounds,
        CameraPose {
            position: glam::Vec3::new(0.0, 3.0, 0.0),
            yaw_radians: std::f32::consts::PI,
            pitch_radians: 0.0,
        },
    );
    // Настоящая камеро-обращённая сохранённая нормаль — запасная `[0, 0, 1]` у `prepare_geometry`
    // ортогональна каждому треугольнику теста (все плоские в XZ) и обнуляла бы скалярное
    // произведение `vote_front_face_polarity` при любой намотке: совпадение запаса, не осмысленный
    // голос.
    let outward_normal = Vector3([0.0, -1.0, 0.0]);

    let render_piece = |piece: RenderPiece, floor: Floor, camera: &Camera| -> Vec<[u8; 4]> {
        let prepared = PreparedLevel::from_pieces(
            [(
                piece,
                "winding.tga",
                white.clone(),
                [1.0, 1.0],
                cull_back_state,
                floor,
            )],
            bounds,
        )
        .unwrap();
        let mut gpu = create_gpu(
            &device,
            &queue,
            &prepared,
            64,
            64,
            wgpu::TextureFormat::Rgba8UnormSrgb,
        );
        render(
            &device,
            &queue,
            &prepared,
            camera,
            (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb),
            &mut gpu,
        )
    };
    // Pixel (0, 0) never lands inside any triangle this test builds, so it is always the render
    // pass's own clear/background color -- read per-image rather than hardcoded, since the exact
    // clear byte value is a render-target/backend detail this test does not care about.
    let background_pixel = |image: &[[u8; 4]]| image[0];
    let center_pixel = 32 * 64 + 32;
    let visible = |piece: RenderPiece, floor: Floor, camera: &Camera| -> bool {
        let image = render_piece(piece, floor, camera);
        image[center_pixel] != background_pixel(&image)
    };
    // True when some pixel whose column falls in `columns` differs from the image's own
    // background -- used for the two-triangle "ambiguous" piece below, whose two triangles occupy
    // different (left/right) halves of the frame rather than a single shared center pixel.
    let any_differs_in_columns = |image: &[[u8; 4]], columns: std::ops::Range<usize>| -> bool {
        let background = background_pixel(image);
        (0..64).any(|row| {
            columns
                .clone()
                .any(|column| image[row * 64 + column] != background)
        })
    };

    let single_triangle = |indices: [u32; 3]| RenderPiece {
        name: "single-winding".into(),
        positions: vec![
            Point3([-0.8, 0.0, -0.4]),
            Point3([0.8, 0.0, -0.4]),
            Point3([0.0, 0.0, 0.8]),
        ],
        normals: vec![outward_normal; 3],
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: indices.to_vec(),
        material_name: Some("winding".into()),
        world: identity(),
    };

    // Половина 1: ассет мажоритарной полярности (один треугольник — голос тривиально 100%) теперь
    // соблюдает `cull back` и под `Floor::Unassigned` (раньше общий `CullMode::None`). Проверка НЕ
    // переворотом намотки того же треугольника: `effective_front_face` выбирает `Cw`/`Ccw` ПО
    // АССЕТУ, и перевёрнутый одинокий треугольник — второй, столь же согласованный ассет, оба верно
    // рисуются. Настоящий эффект `cull back` — ОДИН фиксированный ассет с двух ракурсов: лицевая
    // (по нормали) сторона рисуется, обратная нет.
    let object_piece = single_triangle([0, 2, 1]);
    assert!(
        visible(object_piece.clone(), Floor::Unassigned, &front_camera),
        "a majority-polarity Floor::Unassigned draw must render from its own front \
         (outward-normal) side"
    );
    assert!(
        !visible(object_piece, Floor::Unassigned, &back_camera),
        "a majority-polarity Floor::Unassigned draw must now cull its back side under \
         `cull back`, instead of the pre-M2.7 blanket CullMode::None (which rendered both sides)"
    );
    // Регресс: `general/basis` (`Floor::Numbered`) режется как раньше —
    // `effective_cull`/`effective_front_face` полярность для него не спрашивают, поэтому (в отличие
    // от объектов) переворот намотки одинокого треугольника при ТОЙ ЖЕ камере и ТОЙ ЖЕ конвенции
    // `Cw` по-прежнему меняет, какой рисуется.
    let basis_forward = visible(
        single_triangle([0, 1, 2]),
        Floor::Numbered(1),
        &front_camera,
    );
    let basis_reversed = visible(
        single_triangle([0, 2, 1]),
        Floor::Numbered(1),
        &front_camera,
    );
    assert_ne!(
        basis_forward, basis_reversed,
        "general/basis winding-convention culling must be unaffected by M2.7 item 1"
    );

    // --- Half 2: a genuinely mixed-winding asset (the recon doc's ~6.10% "Ambiguous" bucket) stays
    // two-sided.
    let mixed_piece = RenderPiece {
        name: "mixed-winding".into(),
        positions: vec![
            // Left triangle.
            Point3([-0.9, 0.0, -0.4]),
            Point3([-0.1, 0.0, -0.4]),
            Point3([-0.5, 0.0, 0.8]),
            // Right triangle: the SAME shape, translated -- equally camera-facing.
            Point3([0.1, 0.0, -0.4]),
            Point3([0.9, 0.0, -0.4]),
            Point3([0.5, 0.0, 0.8]),
        ],
        normals: vec![outward_normal; 6],
        tex_coords: vec![Point2([0.0, 0.0]); 6],
        lightmap_uv: Vec::new(),
        // Left triangle: (0, 2, 1). Right triangle: (0, 1, 2) relative to ITS OWN three vertices
        // -- the transposed order, guaranteeing the opposite dot sign from the left triangle.
        indices: vec![0, 2, 1, 3, 4, 5],
        material_name: Some("winding".into()),
        world: identity(),
    };
    let image = render_piece(mixed_piece, Floor::Unassigned, &front_camera);
    assert!(
        any_differs_in_columns(&image, 0..32),
        "an ambiguous-polarity asset's left triangle must still render two-sided"
    );
    assert!(
        any_differs_in_columns(&image, 32..64),
        "an ambiguous-polarity asset's right triangle must still render two-sided -- if the tie \
         had been broken toward either polarity instead of staying CullMode::None, exactly one \
         of these two (opposite-wound) triangles would be culled instead of both rendering"
    );
}

// --- Particle sprites (`level/particle_pass.rs`) ---

/// The shipped `small_flame` row of `3DEffects.txt`, minus the column names the table parser
/// already strips: `VelXY VelZ SizeBegin SizeRnd SizeRange LifeTime`.
fn small_flame_def() -> EffectDef {
    EffectDef {
        class: "FireEffect".into(),
        material: "fire".into(),
        // `small_flame`'s shipped row leaves both sound columns blank.
        sound: String::new(),
        sound_moves: false,
        params: ["0.5", "2.0", "0.05", "0.05", "0.04", "1.8"]
            .iter()
            .map(|value| (*value).to_owned())
            .collect(),
        param_keys: Vec::new(),
    }
}

/// The `fixture()` level with one `small_flame` burning between the camera and its triangle.
///
/// `alpha_test` is a parameter because the shipped materials disagree about it (only `smoke` has
/// one) and because it is the cheapest way to prove the per-material uniform reaches the shader.
fn fixture_with_fire(alpha_test: Option<f32>) -> PreparedLevel {
    // Opaque white, so the only thing the frame's added light can come from is the particle
    // colours: `FireSystem` emits `(a, 0.7a, 0.5a, a)`.
    let sprite = DecodedTexture::new(2, 2, vec![255; 16]).unwrap();
    let system = ParticleSystem::from_def(
        &small_flame_def(),
        // Between the test camera at y=-3 and the fixture triangle at y=0, so the particles are in
        // front of solid geometry rather than behind it.
        [0.0, -1.0, 0.2],
        // second-point/to argument -- a static placement is single-point, so no direction.
        [0.0, -1.0, 0.2],
        1.0,
        7,
        0.0,
    )
    .expect("the shipped small_flame row must resolve");
    fixture()
        .with_particles(
            vec![PlacedParticles {
                system_name: "small_flame".into(),
                system,
                material: 0,
            }],
            vec![ParticleMaterial {
                name: "fire".into(),
                texture: sprite,
                // `blendfunc src_alpha one`, as `Shaders.sys/effects.shader` spells it.
                blend: BlendMode::Blend {
                    source: BlendFactor::SrcAlpha,
                    destination: BlendFactor::One,
                },
                alpha_test,
                stage: kdgame::level::gpu::ParticleStage::default(),
            }],
        )
        .unwrap()
}

/// Fire particles actually reach the framebuffer, and being additive they only ever ADD light.
#[test]
fn fire_particles_add_light_to_the_frame_and_never_subtract_it() {
    let (device, queue) = test_device();
    let with_fire = fixture_with_fire(None);
    let without_fire = fixture();
    let camera = test_camera(&with_fire.bounds);
    let target = (64, 64, wgpu::TextureFormat::Rgba8Unorm);
    device.push_error_scope(wgpu::ErrorFilter::Validation);

    // Two frames: at the level clock's zero every particle is still on top of the effect's origin
    // (`position = origin + velocity * age`), so the second frame is the one with a spread-out
    // flame to measure.
    let clocks = [0.0, 0.4];
    let mut gpu = create_gpu(&device, &queue, &with_fire, 64, 64, target.2);
    let lit = render_frames(
        &device,
        &queue,
        &with_fire,
        &camera,
        target,
        &mut gpu,
        FloorVisibility::All,
        &clocks,
    );
    let (systems, sprites) = gpu.particle_stats().expect("the fixture places one system");
    assert_eq!(systems, 1);
    assert_eq!(
        sprites, 60,
        "small_flame is `density * 50 + 10` particles, and every one of them must be drawn"
    );

    let mut bare = create_gpu(&device, &queue, &without_fire, 64, 64, target.2);
    assert!(bare.particle_stats().is_none());
    let unlit = render_frames(
        &device,
        &queue,
        &without_fire,
        &camera,
        target,
        &mut bare,
        FloorVisibility::All,
        &clocks,
    );

    // `src_alpha one` cannot darken anything: a pixel that got dimmer means the sprites are being
    // blended some other way, or are writing depth and hiding the geometry behind them.
    let (brighter, darker) = brightness_difference(&lit, &unlit);
    assert_eq!(darker, 0, "additive fire must never darken a pixel");
    assert!(
        brighter > 100,
        "fire changed only {brighter} pixels of 4096 -- the pass is not reaching the framebuffer"
    );

    // Ещё кадр, на десятой секунде — в разы больше `LifeTime` 1.8 с у `small_flame`: симуляцию
    // двигает сам проход; без `update(now)` перед `sprites(now)` все частицы давно мертвы и
    // выцвели, и кадр совпал бы с кадром без частиц.
    let late = render_frames(
        &device,
        &queue,
        &with_fire,
        &camera,
        target,
        &mut gpu,
        FloorVisibility::All,
        &[10.0],
    );
    let (still_burning, darker) = brightness_difference(&late, &unlit);
    assert_eq!(darker, 0);
    assert!(
        still_burning > 0,
        "the flame went out after its particles' lifetime -- the systems are not being updated"
    );
    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}

/// Pixels of `lit` that are brighter, and pixels that are darker, than the same pixel of `unlit`.
fn brightness_difference(lit: &[[u8; 4]], unlit: &[[u8; 4]]) -> (usize, usize) {
    let mut brighter = 0usize;
    let mut darker = 0usize;
    for (lit_pixel, unlit_pixel) in lit.iter().zip(unlit.iter()) {
        let lit_sum: i32 = lit_pixel[..3].iter().map(|c| i32::from(*c)).sum();
        let unlit_sum: i32 = unlit_pixel[..3].iter().map(|c| i32::from(*c)).sum();
        match lit_sum.cmp(&unlit_sum) {
            std::cmp::Ordering::Greater => brighter += 1,
            std::cmp::Ordering::Less => darker += 1,
            std::cmp::Ordering::Equal => {}
        }
    }
    (brighter, darker)
}

/// Порог `alphaFunc` материала доходит до шейдера: те же системы, бленд и текстура, различается
/// только альфа-тест. `1.0` не оставляет ничего (тест «сохранить при `alpha > threshold`», альфа
/// частицы единицы не превышает), кадр обязан совпасть побайтно с кадром без частиц; игнорируй
/// шейдер uniform — вышел бы освещённый кадр теста выше.
#[test]
fn a_particle_materials_alpha_test_discards_the_sprites_it_rejects() {
    let (device, queue) = test_device();
    let discarded = fixture_with_fire(Some(1.0));
    let drawn = fixture_with_fire(None);
    let without_fire = fixture();
    let camera = test_camera(&drawn.bounds);
    let target = (64, 64, wgpu::TextureFormat::Rgba8Unorm);
    let frame_of = |prepared: &PreparedLevel| {
        let mut gpu = create_gpu(&device, &queue, prepared, 64, 64, target.2);
        render_frames(
            &device,
            &queue,
            prepared,
            &camera,
            target,
            &mut gpu,
            FloorVisibility::All,
            &[0.0, 0.4],
        )
    };
    let bare = frame_of(&without_fire);
    assert_eq!(
        frame_of(&discarded),
        bare,
        "an alpha test that rejects every texel must leave the frame untouched"
    );
    assert_ne!(
        frame_of(&drawn),
        bare,
        "without the alpha test the very same sprites must be visible -- otherwise the assertion \
         above passes for the wrong reason"
    );
}

/// Device gate: `GpuLevel::set_grid_overlay` + `render` actually build and submit the
/// tactical hex overlay pass through a real `wgpu` device without a validation error, and
/// `GpuLevel::grid_stats` reports the hex counts the pushed [`GridOverlayLayers`] describes.
#[test]
fn grid_overlay_pass_updates_and_renders_without_wgpu_validation_errors() {
    let (device, queue) = test_device();
    let texture = DecodedTexture::new(2, 2, vec![255; 16]).unwrap();
    let prepared = fixture()
        .with_grid_materials(GridMaterials {
            path: Some(GridLayerMaterial {
                texture,
                blend: BlendMode::Blend {
                    source: BlendFactor::SrcAlpha,
                    destination: BlendFactor::InvSrcAlpha,
                },
            }),
            front: None,
            joint: None,
            land: None,
            contour: None,
        })
        .unwrap();
    let camera = test_camera(&prepared.bounds);
    let target = (64, 64, wgpu::TextureFormat::Rgba8Unorm);
    device.push_error_scope(wgpu::ErrorFilter::Validation);

    let mut gpu = create_gpu(&device, &queue, &prepared, 64, 64, target.2);
    assert_eq!(
        gpu.grid_stats(),
        [0, 0, 0, 0],
        "nothing pushed yet -- every slot starts at zero hexes"
    );
    gpu.set_grid_overlay(GridOverlayLayers {
        path: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
        front: Vec::new(),
        joint: Vec::new(),
        land: Vec::new(),
    });
    let _ = render(&device, &queue, &prepared, &camera, target, &mut gpu);
    assert_eq!(
        gpu.grid_stats(),
        [2, 0, 0, 0],
        "path=2 hexes pushed and no other slot has a material to draw with"
    );

    // Второй вызов render без новых пушей обязан пройти и нарисовать то же: контракт
    // `GpuLevel::set_grid_overlay` «вызывающий ставит, render загружает» — кадр без повторного
    // `set_grid_overlay` рисует последнее положенное, не ничего.
    let _ = render(&device, &queue, &prepared, &camera, target, &mut gpu);
    assert_eq!(gpu.grid_stats(), [2, 0, 0, 0]);

    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}

/// Device gate: пятый слот пасса меток (`purewhite`, контуры зон видимости `sub_443FA0`) реально
/// собирается, заливается через [`GpuLevel::set_visibility_contours`] + `render` и рисуется без
/// wgpu-ошибок валидации; [`GpuLevel::contour_stats`] считает отрезки ([`ContourStroke`]).
#[test]
fn the_visibility_contour_slot_uploads_and_renders_without_wgpu_validation_errors() {
    use kdgame::level::grid_pass::ContourStroke;

    let (device, queue) = test_device();
    let texture = DecodedTexture::new(2, 2, vec![255; 16]).unwrap();
    let prepared = fixture()
        .with_grid_materials(GridMaterials {
            path: None,
            front: None,
            joint: None,
            land: None,
            contour: Some(GridLayerMaterial {
                texture,
                // `purewhite` shipped: no `blendfunc` — opaque.
                blend: BlendMode::Opaque,
            }),
        })
        .unwrap();
    let camera = test_camera(&prepared.bounds);
    let target = (64, 64, wgpu::TextureFormat::Rgba8Unorm);
    device.push_error_scope(wgpu::ErrorFilter::Validation);

    let mut gpu = create_gpu(&device, &queue, &prepared, 64, 64, target.2);
    assert_eq!(
        gpu.contour_stats(),
        0,
        "ничего не залито — слот контуров пуст"
    );

    // Конус «замочной скважины» вокруг (0,0): дуга радиуса 5 через 120° + замыкающая
    // дуга радиуса 1. Замкнутый 36-вершинный контур, как в sub_443FA0.
    let mut points = Vec::new();
    let fov = 120f32.to_radians();
    for step in 0..=16 {
        let angle = -fov * 0.5 + fov * (step as f32) / 16.0;
        points.push([5.0 * angle.cos(), 5.0 * angle.sin(), 0.1]);
    }
    for step in 0..=16 {
        let angle = fov * 0.5 + (std::f32::consts::TAU - fov) * (step as f32) / 16.0;
        points.push([1.0 * angle.cos(), 1.0 * angle.sin(), 0.1]);
    }
    points.push(points[0]);
    gpu.set_visibility_contours(vec![ContourStroke { points }]);
    let _ = render(&device, &queue, &prepared, &camera, target, &mut gpu);
    assert!(
        gpu.contour_stats() > 0,
        "контур залит и отрезки считаются: {}",
        gpu.contour_stats()
    );

    // Повторный render без нового пуша — тот же кадр, контур продолжает рисоваться.
    let _ = render(&device, &queue, &prepared, &camera, target, &mut gpu);
    assert!(gpu.contour_stats() > 0);

    // Пустой список (конусы выключены) — слот опустевает без ошибок.
    gpu.set_visibility_contours(Vec::new());
    let _ = render(&device, &queue, &prepared, &camera, target, &mut gpu);
    assert_eq!(gpu.contour_stats(), 0, "конусы выключены — слот пуст");

    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}

/// Оверлей интерфейса доходит до кадра — картинки И глифы. Проход ставит движок виджетов на экран;
/// проверка сквозная, не юнит `UiPass`: проход должен пережить present-блит `GpuLevel::render`,
/// который ОЧИЩАЕТ свой аттачмент — оверлей на одну команду раньше был бы стёрт, а все юнит-тесты
/// прошли бы. Экран синтетический: тест должен идти везде, где есть GPU; корпусные проверки
/// реальных таблиц и шрифтов — `tests/interface_corpus.rs`, `tests/model_font.rs`.
#[test]
fn the_interface_overlay_lands_on_the_frame_after_the_present_blit() {
    use kdgame::level::ui::{UiBuilder, UiResources};
    use kdgame::logic::interface::Screen;
    use kdgame::logic::screens::apply_anchors;
    use kdgame::model::font::{Font, BLOCK_LEN, GLYPHS, MAGIC};

    let (device, queue) = test_device();
    // A one-glyph font: every code points at the same solid 8x8 block, so any character draws.
    let font = {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&24u32.to_le_bytes());
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.resize(24, 0);
        bytes.extend_from_slice(&(BLOCK_LEN as u32).to_le_bytes());
        bytes.extend_from_slice(&8u32.to_le_bytes());
        for _ in 0..GLYPHS {
            for value in [0i32, 0, 8, 8] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        for _ in 0..GLYPHS {
            for value in [0i32, 8, 0] {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&8u32.to_le_bytes());
        bytes.extend_from_slice(&8u32.to_le_bytes());
        bytes.resize(24 + BLOCK_LEN + 64, 0xFF);
        Font::parse("solid.mlf", &bytes).expect("synthetic font")
    };
    // One `widget` row with a picture anchored to the bottom-left, exactly as 35 of
    // `GameScreen.txt`'s rows are, and one `text` row.
    const SHEET: &str = "name\ttype\tregion\tlink\timage\ttext_font\ttext_color\ttext_text\t\
text_align\r\n\
\t\t0,0,640,480\t\t\t\t\t\t\r\n\
panel\twidget\t0,464,64,480\tleft_bottom\tpanel.tga\t\t\t\t\r\n\
label\ttext\t0,0,64,8\t\t\tsolid\t16777215\txxxxxxxx\tleft|top\r\n";
    let mut screen = Screen::parse("Synthetic.txt", SHEET.as_bytes()).expect("screen");
    // A solid green 64x16 picture, and nothing in it is the cyan colour key.
    let picture = kdgame::level::assets::DecodedTexture::new(
        64,
        16,
        (0..64 * 16).flat_map(|_| [0u8, 255, 0, 255]).collect(),
    )
    .expect("picture");

    let mut resources = UiResources::new();
    resources.insert_picture("panel.tga", picture);
    resources.insert_font("solid", font);

    let prepared = fixture();
    let camera = test_camera(&prepared.bounds);
    let (width, height) = (64u32, 64u32);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut gpu = create_gpu(&device, &queue, &prepared, width, height, format);

    let before = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (width, height, format),
        &mut gpu,
    );
    assert_eq!(gpu.ui_quads_drawn(), 0, "nothing was asked for yet");

    // The window is 64x64, the sheet 640x480: the anchor moves the panel by dy = -416, which is
    // what puts it back on the bottom edge of the REAL frame.
    apply_anchors(&mut screen, width as i32, height as i32);
    assert_eq!(
        screen.widget("panel").expect("panel").region.bounds(),
        (0, 48, 64, 64)
    );
    let mut builder = UiBuilder::new(&resources);
    builder.screen(&screen, [0, 0, width as i32, height as i32]);
    assert!(builder.missing().is_empty(), "{:?}", builder.missing());
    let frame = builder.finish();
    assert_eq!(frame.counts(), (1, 8), "one panel and eight glyphs");

    gpu.set_ui(frame);
    let after = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (width, height, format),
        &mut gpu,
    );
    assert_eq!(gpu.ui_pictures_drawn(), 1);
    assert_eq!(gpu.text_glyphs_drawn(), 8);
    assert_eq!(gpu.ui_quads_drawn(), 9);
    assert_eq!(gpu.ui_textures_cached(), 2, "the picture and one atlas");
    assert_ne!(before, after, "the overlay changed the frame");
    // Green, and only from the panel: the fixture's own quad does not fill the frame.
    let greened = before
        .iter()
        .zip(&after)
        .filter(|(b, a)| a[1] > b[1].saturating_add(32) && a[0] < 32)
        .count();
    assert!(
        greened >= 64 * 16 / 2,
        "the panel should have covered its own 64x16 strip, only {greened} pixels changed"
    );
    // ...and the glyph row is white where the panel is not.
    let whitened = before
        .iter()
        .zip(&after)
        .enumerate()
        .filter(|(index, (b, a))| {
            *index < (width * 8) as usize && a[0] > b[0].saturating_add(32) && a[2] > 200
        })
        .count();
    assert!(
        whitened > 32,
        "the text row should be white, got {whitened}"
    );

    // ...and taking it away puts the frame back exactly as it was.
    gpu.set_ui(kdgame::level::ui::UiFrame::default());
    let cleared = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (width, height, format),
        &mut gpu,
    );
    assert_eq!(gpu.ui_quads_drawn(), 0);
    assert_eq!(cleared, before, "an empty overlay draws nothing at all");
}

/// The hidden-movement curtain really BLACKS THE FRAME.
///
/// `HiddenMovementScreen`'s render slot opens with `device->Clear(0, 0, D3DCLEAR_TARGET, dwColor =
/// 0, 1.0f, 0)` (`sub_474CC0`, disassembled in `crate::logic::hidden_movement_screen`), so during a
/// computer side's turn the player sees the backdrop on black and NOT the world.
#[test]
fn the_curtain_clears_the_whole_frame_to_black() {
    let (device, queue) = test_device();
    let prepared = fixture();
    let camera = test_camera(&prepared.bounds);
    let (width, height) = (64u32, 64u32);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut gpu = create_gpu(&device, &queue, &prepared, width, height, format);

    let world = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (width, height, format),
        &mut gpu,
    );
    assert!(!gpu.curtain());
    assert!(
        world.iter().any(|pixel| pixel[..3] != [0, 0, 0]),
        "the level frame is not black to begin with"
    );

    gpu.set_curtain(true);
    let curtained = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (width, height, format),
        &mut gpu,
    );
    assert!(gpu.curtain());
    assert!(
        curtained
            .iter()
            .all(|pixel| pixel[0] == 0 && pixel[1] == 0 && pixel[2] == 0),
        "every pixel under the curtain must be the Clear's own zero, got {:?}",
        curtained.iter().find(|pixel| pixel[..3] != [0, 0, 0])
    );
    // ...and the alpha is opaque, because this port presents the level frame opaque.
    assert!(curtained.iter().all(|pixel| pixel[3] == 255));

    // Lowering it puts the world back exactly as it was.
    gpu.set_curtain(false);
    let back = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (width, height, format),
        &mut gpu,
    );
    assert_eq!(back, world, "the curtain leaves nothing behind");
}

/// The colour key really removes a picture's background.
///
/// `SurfaceMgr::Load` installs `DDCKEY_SRCBLT` with green|blue and no red — pure cyan (`sub_4BC680`
/// @ `0x4BC80D`, disassembled in `level/ui.rs`), and 300 of the 774 shipped 24-bit interface TGAs
/// are more than 15% exactly that colour.
#[test]
fn a_cyan_texel_is_not_drawn_at_all() {
    use kdgame::level::ui::{UiBlend, UiFrame, UiQuad, UiTexture};
    use std::sync::Arc;

    let (device, queue) = test_device();
    let prepared = fixture();
    let camera = test_camera(&prepared.bounds);
    let (width, height) = (64u32, 64u32);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut gpu = create_gpu(&device, &queue, &prepared, width, height, format);

    let solid_cyan = kdgame::level::assets::DecodedTexture::new(
        8,
        8,
        (0..8 * 8).flat_map(|_| [0u8, 255, 255, 255]).collect(),
    )
    .expect("texture");
    let before = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (width, height, format),
        &mut gpu,
    );
    gpu.set_ui(UiFrame {
        textures: vec![UiTexture {
            key: "cyan.tga".to_owned(),
            image: Arc::new(solid_cyan),
        }],
        quads: vec![UiQuad {
            texture: 0,
            dst: [0, 0, 64, 64],
            src: [0, 0, 8, 8],
            color: [1.0, 1.0, 1.0, 1.0],
            blend: UiBlend::Picture,
        }],
    });
    let after = render(
        &device,
        &queue,
        &prepared,
        &camera,
        (width, height, format),
        &mut gpu,
    );
    assert_eq!(gpu.ui_pictures_drawn(), 1, "the quad really was submitted");
    assert_eq!(
        after, before,
        "a wholly keyed picture must leave the frame untouched"
    );
}

/// Плоский квад `2*half` на `2*half` в плоскости `z` (отсечение выключено, обход не важен).
fn horizontal_quad(name: &str, z: f32, half: f32) -> RenderPiece {
    RenderPiece {
        name: name.into(),
        positions: vec![
            Point3([-half, -half, z]),
            Point3([half, -half, z]),
            Point3([half, half, z]),
            Point3([-half, half, z]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.0, 0.0]); 4],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2, 0, 2, 3],
        material_name: Some(name.into()),
        world: identity(),
    }
}

/// Пол, на нём гекс, над гексом полупрозрачное стекло (вид сверху): средний пиксель кадра.
/// `glass == false` — то же без стекла. Гекс синий (непрозрачная текстура, смешивание `blend`), пол красный, стекло зелёное с альфой 0.5.
fn hex_under_glass_pixel(glass: bool) -> [u8; 4] {
    let (device, queue) = test_device();
    let floor_texture = DecodedTexture::new(1, 1, vec![255, 0, 0, 255]).unwrap();
    let glass_texture = DecodedTexture::new(1, 1, vec![0, 255, 0, 128]).unwrap();
    let blend = BlendMode::Blend {
        source: BlendFactor::SrcAlpha,
        destination: BlendFactor::InvSrcAlpha,
    };
    let mut items = vec![(
        horizontal_quad("floor", 0.0, 4.0),
        "floor.tga",
        floor_texture,
        [1.0, 1.0],
        opaque_state(),
        Floor::Unassigned,
    )];
    if glass {
        items.push((
            horizontal_quad("glass", 2.0, 4.0),
            "glass.tga",
            glass_texture,
            [1.0, 1.0],
            MaterialState {
                blend,
                depth_write: false,
                ..opaque_state()
            },
            Floor::Unassigned,
        ));
    }
    let prepared = PreparedLevel::from_pieces(items, Obb3::aabb([0.0, 0.0, 1.0], [4.0, 4.0, 2.0]))
        .unwrap()
        .with_grid_materials(GridMaterials {
            path: Some(GridLayerMaterial {
                texture: DecodedTexture::new(1, 1, vec![0, 0, 255, 255]).unwrap(),
                blend,
            }),
            front: None,
            joint: None,
            land: None,
            contour: None,
        })
        .unwrap();
    let camera = Camera::from_pose(
        &prepared.bounds,
        CameraPose {
            position: glam::Vec3::new(0.0, 0.0, 6.0),
            yaw_radians: 0.0,
            pitch_radians: -89f32.to_radians(),
        },
    );
    let target = (64, 64, wgpu::TextureFormat::Rgba8Unorm);
    let mut gpu = create_gpu(&device, &queue, &prepared, 64, 64, target.2);
    gpu.set_grid_overlay(GridOverlayLayers {
        path: vec![[0.0, 0.0, 0.0]],
        front: Vec::new(),
        joint: Vec::new(),
        land: Vec::new(),
    });
    let image = render(&device, &queue, &prepared, &camera, target, &mut gpu);
    image[32 * 64 + 32]
}

/// Порядок кадра оригинала {ДИЗ 0x4034F0}: гексы рисуются ДО прозрачного прохода, поэтому стекло над гексом ложится поверх него. Раньше накладка шла последней, и гекс просвечивал сквозь стекло чистым синим.
#[test]
fn glass_drawn_after_the_hex_overlay_covers_it_and_without_glass_the_hex_shows() {
    let bare = hex_under_glass_pixel(false);
    assert!(
        bare[2] > 200 && bare[0] < 60,
        "без стекла гекс виден синим над красным полом: {bare:?}"
    );
    let covered = hex_under_glass_pixel(true);
    assert!(
        covered[1] > 60,
        "стекло (зелёное, альфа 0.5) лежит поверх гекса: {covered:?}"
    );
    assert!(
        covered[2] < bare[2],
        "синий гекс стеклом приглушён: {covered:?} против {bare:?}"
    );
}

/// `GpuLevel::rebuild` поверх прежнего уровня обязана нарисовать ровно то же, что новая сборка
/// того же снимка: спрятанный дроу (опустошённые индексы — разрушение, выбитая дверь), сдвинутая
/// матрица (истёкший осколок стекла обнуляет её) и дописанный дроу (новые осколки). При этом
/// текстуры и конвейеры не пересоздаются, пока новых нет: меняются только буферы изменившихся дроу.
#[test]
fn a_rebuilt_level_draws_what_a_fresh_build_of_the_same_snapshot_draws() {
    let (device, queue) = test_device();
    let target = (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb);
    let piece = |name: &str, y: f32| RenderPiece {
        name: name.into(),
        positions: vec![
            Point3([-0.8, y, -0.4]),
            Point3([0.8, y, -0.4]),
            Point3([0.0, y, 0.8]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: vec![0, 1, 2],
        material_name: Some(name.into()),
        world: identity(),
    };
    let red = DecodedTexture::new(1, 1, vec![255, 0, 0, 255]).unwrap();
    let green = DecodedTexture::new(1, 1, vec![0, 255, 0, 255]).unwrap();
    let blue = DecodedTexture::new(1, 1, vec![0, 0, 255, 255]).unwrap();
    let level = |pieces: Vec<(&str, f32, DecodedTexture)>| {
        PreparedLevel::from_pieces(
            pieces.into_iter().map(|(name, y, texture)| {
                (
                    piece(name, y),
                    format!("{name}.tga"),
                    texture,
                    [1.0, 1.0],
                    opaque_state(),
                    Floor::Unassigned,
                )
            }),
            Obb3::aabb([0.0, 4.5, 0.0], [1.0, 0.5, 1.0]),
        )
        .unwrap()
    };
    let camera = test_camera(&Obb3::aabb([0.0; 3], [1.0; 3]));
    let rebuild = |gpu: GpuLevel, prepared: &PreparedLevel| {
        let (_, view, mut encoder) = offscreen(&device, target.0, target.1, target.2);
        let frame = GpuFrame {
            device: &device,
            queue: &queue,
            encoder: &mut encoder,
            color: &view,
            format: target.2,
            width: target.0,
            height: target.1,
            scale_factor: 1.0,
        };
        gpu.rebuild(&frame, prepared).unwrap()
    };
    let fresh_image = |prepared: &PreparedLevel| {
        let mut gpu = create_gpu(&device, &queue, prepared, target.0, target.1, target.2);
        render(&device, &queue, prepared, &camera, target, &mut gpu)
    };
    device.push_error_scope(wgpu::ErrorFilter::Validation);

    let mut prepared = level(vec![("far", 5.0, green), ("near", 4.0, red)]);
    let mut gpu = create_gpu(&device, &queue, &prepared, target.0, target.1, target.2);
    let image = render(&device, &queue, &prepared, &camera, target, &mut gpu);
    assert_eq!(image[32 * 64 + 32], [255, 0, 0, 255], "ближний красный");
    let initial = gpu.stats();

    // Ближний спрятан: виден дальний зелёный.
    Arc::make_mut(&mut prepared.draws)[1].indices.clear();
    gpu = rebuild(gpu, &prepared);
    assert!(!gpu.was_full_build(), "пересборка, а не новая сборка");
    let image = render(&device, &queue, &prepared, &camera, target, &mut gpu);
    assert_eq!(
        image[32 * 64 + 32],
        [0, 255, 0, 255],
        "спрятанный ближний не рисуется"
    );
    assert!(
        image == fresh_image(&prepared),
        "спрятанный дроу: как новая сборка"
    );
    assert_eq!(gpu.stats().textures_generation, initial.textures_generation);
    assert_eq!(gpu.stats().pipeline_generation, initial.pipeline_generation);

    // Дальний уехал матрицей в сторону: в центре пусто.
    Arc::make_mut(&mut prepared.draws)[0].model[12] = 10.0;
    gpu = rebuild(gpu, &prepared);
    let image = render(&device, &queue, &prepared, &camera, target, &mut gpu);
    assert_ne!(
        image[32 * 64 + 32],
        [0, 255, 0, 255],
        "сдвинутый дроу ушёл из центра"
    );
    assert!(
        image == fresh_image(&prepared),
        "сдвинутая матрица: как новая сборка"
    );

    // Дописан синий дроу ближе всех (как осколки, которые разрушение добавляет к снимку).
    let appended = prepared.merge(level(vec![("shard", 3.5, blue)])).unwrap();
    gpu = rebuild(gpu, &appended);
    let image = render(&device, &queue, &appended, &camera, target, &mut gpu);
    assert_eq!(
        image[32 * 64 + 32],
        [0, 0, 255, 255],
        "дописанный дроу рисуется"
    );
    assert!(
        image == fresh_image(&appended),
        "дописанный дроу: как новая сборка"
    );
    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}
