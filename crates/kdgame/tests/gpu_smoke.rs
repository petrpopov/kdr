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
use std::sync::{Arc, Once};
use vis::algebra::{Matrix3, Point2, Point3, Vector3};
use vis_mesh::RenderPiece;
use vis_mesh::geometry::Obb3;

fn identity() -> Matrix3 {
    Matrix3([
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ])
}

/// These GPU pixel/lifecycle tests don't exercise M2.2 render state (the fixed single pipeline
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
    assert!(
        prepared.draws[0]
            .model
            .iter()
            .all(|value| value.is_finite())
    );
    assert_eq!(prepared.bounds, Obb3::aabb([0.0; 3], [1.0; 3]));
}

#[test]
fn legacy_single_stage_path_threads_material_state_clamp_into_the_prepared_stage() {
    // Review finding: `prepare_draw` (the legacy single-stage/folded path every skybox face and
    // every other single-stage material goes through) used to hard-code `clamp: false` on its one
    // `PreparedStage` regardless of what `MaterialState` said -- because `MaterialState` had no
    // `clamp` field to say anything with. Assert the real wiring end to end, both ways, so a
    // regression on either the `false` OR the `true` side is caught.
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
    assert!(
        PreparedLevel::from_pieces(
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
        .is_err()
    );
    piece.indices = vec![0, 0, 0];
    piece.tex_coords = vec![Point2([f32::NAN, 0.0])];
    assert!(
        PreparedLevel::from_pieces(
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
        .is_err()
    );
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
    assert!(
        prepared.draws[0]
            .vertices
            .iter()
            .all(|vertex| vertex.uv == [0.0, 0.0])
    );
}

#[test]
fn gpu_renderer_renders_offscreen_and_recreates_only_size_or_format_resources() {
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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

fn skip_no_adapter() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| eprintln!("gpu_smoke skipped: no compatible wgpu adapter/device"));
}

fn test_device() -> Option<(wgpu::Device, wgpu::Queue)> {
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

/// Like `render`, but selects which floors draw (M2.4's per-frame filter in `GpuLevel::render`).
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
/// Needed by anything whose state lives across frames rather than being rebuilt from scratch: a
/// particle system is advanced by `GpuLevel::render` itself, so a single frame only ever shows its
/// starting population. Each frame gets its own encoder and submission, because `Queue::write_buffer`
/// lands before the *next* submission -- two frames sharing one encoder would both draw the second
/// frame's vertices.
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
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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

// --- M2.4: per-floor visibility ---

#[test]
fn ground_only_visibility_hides_the_numbered_upper_floor_and_reveals_what_is_behind_it() {
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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
    // apart without depending on exact projected pixel coordinates. A real floor1 draw is present
    // (unlike a floor2-only level) so `ground_floor` is unambiguously 1, not 2.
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
    assert!(
        PreparedLevel::from_pieces(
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
        .is_err()
    );
    let zero = DecodedTexture {
        width: 0,
        height: 0,
        rgba: vec![],
        shipped_mips: vec![],
    };
    assert!(
        PreparedLevel::from_pieces(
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
        .is_err()
    );
}

#[test]
fn four_corner_texture_keeps_file_v_orientation_through_the_gpu_pipeline() {
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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
        // Interior file UVs avoid Repeat's exact-1 wrap. Authored the way the shipped corpus does
        // it: the vertices HIGHER in the world carry the SMALLER V, so with V passed through they
        // land on the decoded texture's top row.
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
    // An 8x8 texture of four SOLID 4x4 quadrants, not a 2x2 four-texel one: M2.7 item 2 turned on
    // real trilinear (bilinear + mip) filtering, so a UV sampled right at the boundary between
    // two single differently-colored texels (the old 2x2 fixture) is no longer a plateau of exact
    // color -- linear filtering blends it with its neighbor everywhere except an
    // infinitesimal point, which rasterization will not hit exactly. Each sampled UV below
    // (0.25/0.75) instead lands in the MIDDLE of a same-colored 4x4 block, several texels away
    // from any seam, so ordinary bilinear blending between identical neighboring texels still
    // returns the exact, unblended color.
    let texture = solid_quadrant_texture();
    // `nomipmap` (M2.7 item 2): this test is about UV/V orientation through the pipeline, not
    // mip filtering, so it opts the fixture texture out of the mip chain entirely -- belt and
    // braces alongside the larger solid-block texture above, since this test's fixed camera
    // distance/quad size was never chosen to pin down a specific mip level.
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

// --- M2.7 item 2: mipmaps and filtering. `create_texture`'s real wgpu upload path (mip level
// count, per-level `bytes_per_row`/extents) is what these exercise -- the downsampler's own
// arithmetic is unit-tested without a GPU in `level::mipmap`'s tests, and the shipped-mip-chain
// decode is unit-tested in `level::dds`'s tests (including the real 10-level shipped file). ---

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

/// A gradient of the requested size, for exercising the generated mip chain through the actual GPU
/// upload (not just the pure-Rust unit tests in `level::mipmap`).
///
/// Both sizes the caller uses matter. **16x8** is the ordinary power-of-two case: the original's
/// generator halves by rounding up, which for a power of two is the same as wgpu's `base >> level`,
/// so the whole chain (8x4 and 4x2 -- it stops once the shorter side reaches 2, since the original
/// never creates a level with a side of 1: `sub_4BF530` @ `0x4BF530`) really is uploaded, level by
/// level, through `queue.write_texture`. **5x3** is non-power-of-two, where the two
/// halving rules disagree from the first level on, so `mip_upload_levels` stops the chain and
/// uploads the base alone -- also a path that must not produce a wgpu validation error.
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
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
    // 4x4 base + a shipped 2x2 and 1x1 level (M2.7 item 2's "prefer the shipped mips over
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
    // Review finding: a malformed/hostile shipped DDS `dwMipMapCount` can request more mip levels
    // than a texture's own dimensions support (`dds.rs` clamps the declared count to `[1, 32]`,
    // not to what the dimensions actually need) -- e.g. a 512x512 DXT1 declaring `dwMipMapCount =
    // 15`, whose valid chain is only 10 levels (levels 11-15 all decode as 1x1, so the
    // truncated-block-data check never fires on the ~40 trailing bytes such a file needs).
    // Reproduced here at a fast, deterministic scale: a 4x4 base only supports 3 levels (4x4, 2x2,
    // 1x1), but this texture's `shipped_mips` carries FOUR extra entries -- the same "keep
    // repeating 1x1 once the pyramid bottoms out" shape a real over-declared DDS produces. Before
    // the fix, `create_texture` passed `mip_level_count: 5` straight to
    // `wgpu::Device::create_texture`, which wgpu rejects; this test deliberately does NOT push an
    // error scope, matching the real `GameScene::render` -> `GpuLevel::create` production path, so
    // an unbounded count here previously reached wgpu's default uncaptured-error handler and
    // PANICKED THE PROCESS on this untrusted shipped-data path.
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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
    Arc::make_mut(&mut rgba.textures)[0].rgba[0] ^= 0xFF;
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
    // Room for the fixed-size `CameraUniform` (32 * 4 = 128 bytes, since M2.5 Task 6 added its own
    // view matrix alongside view-projection), `DrawUniform` (40 * 4 = 160 bytes, since M2.6 added
    // `tex_transform`/`color_multiplier`), and the 3-vertex fixture's vertex buffer
    // (3 * size_of::<GpuVertex>() = 120 bytes), but not for the oversized cases below.
    limits.max_buffer_size = 176;
    let mut oversized_vertex = prepared.clone();
    Arc::make_mut(&mut oversized_vertex.draws)[0]
        .vertices
        .extend([
            GpuVertex {
                position: [0.0; 3],
                uv: [0.0; 2],
                lm_uv: [0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
            },
            GpuVertex {
                position: [0.0; 3],
                uv: [0.0; 2],
                lm_uv: [0.0, 0.0],
                normal: [0.0, 0.0, 1.0],
            },
        ]);
    assert!(matches!(
        kdgame::level::gpu::validate_gpu_requirements(&oversized_vertex, 1, 1, &limits),
        Err(kdgame::level::gpu::GpuError::LimitExceeded {
            resource: "vertex buffer",
            ..
        })
    ));
    let mut oversized_index = prepared.clone();
    // 90 * size_of::<u16>() = 180 bytes, over the 176-byte limit above.
    Arc::make_mut(&mut oversized_index.draws)[0].indices = vec![0; 90];
    assert!(matches!(
        kdgame::level::gpu::validate_gpu_requirements(&oversized_index, 1, 1, &limits),
        Err(kdgame::level::gpu::GpuError::LimitExceeded {
            resource: "index buffer",
            ..
        })
    ));
    // `validate_gpu_requirements` checks `camera uniform` before `draw uniform`, unconditionally --
    // a binding size of 79 rejects `CameraUniform` (128 bytes, since M2.5 Task 6) regardless of
    // `DrawUniform`'s own size (160 bytes since M2.6, now actually the larger of the two), since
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

// --- M2.1: base texture x lightmap x 2 ---
//
// The shipped shaders pair an opaque base stage (`blendFunc ONE ZERO`) with a `map $lightmap`
// stage at `blendFunc DST_COLOR SRC_COLOR`, which resolves to base*light + light*base, i.e. a 2x
// overbright multiply. See crates/kdgame/recon/LEVEL-FORMAT.md.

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
    // Mirrors the M2 zero-fill hardening for a missing base UV: a piece with no lightmap UV must
    // still render rather than abort the level.
    let prepared = fixture();
    assert!(
        prepared.draws[0]
            .vertices
            .iter()
            .all(|vertex| vertex.lm_uv == [0.0, 0.0])
    );
}

#[test]
fn a_level_without_an_atlas_has_no_lightmap_texture() {
    assert!(fixture().lightmap.is_none());
}

#[test]
fn offscreen_multiply_is_base_times_light_times_two() {
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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

    // Base-only must be the base color exactly -- the M2 path is unchanged.
    assert_eq!(
        [unlit_texel[0], unlit_texel[1], unlit_texel[2]],
        [base[0], base[1], base[2]],
        "the lightmaps-off path must stay byte-identical to M2"
    );

    // base * light * 2 in GAMMA space. The original is a fixed-function 8-bit DirectDraw blend, so
    // the arithmetic runs directly on the encoded values -- which is what makes a lightmap texel of
    // 0.5 neutral under the 2x overbright. Multiplying the linearized samples instead would crush
    // mid-grey to roughly a third of its value.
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

// --- M2.7 item 1: `effective_cull`/`effective_front_face` now resolve `cull back`/`cull front`
// per placed-object ([`Floor::Unassigned`]) draw, using that draw's own majority-vote
// `FrontFacePolarity` (`level/winding.rs`, `SHADER-RENDER-STATE.md`'s "Object-mesh winding —
// second measurement round"), instead of the M2.2/M2.6 blanket `CullMode::None`. `general/basis`
// (`Floor::Numbered`) keeps its own settled, polarity-independent convention unchanged. ---

#[test]
fn per_asset_front_face_culls_majority_polarity_object_geometry_and_leaves_ambiguous_geometry_two_sided()
 {
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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
    // A real, camera-facing stored normal -- unlike `prepare_geometry`'s `[0, 0, 1]` fallback,
    // which is orthogonal to every triangle this test builds (all flat in the XZ plane) and would
    // make `vote_front_face_polarity`'s dot exactly zero for every winding, a coincidence of the
    // fallback rather than a meaningful vote.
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

    // --- Half 1: a majority-polarity asset (one triangle -- its vote is trivially 100% one
    // polarity, never ambiguous) now honors `cull back` under `Floor::Unassigned` too, instead of
    // the old blanket `CullMode::None`. Note this is NOT tested by flipping the SAME triangle's
    // winding and comparing the two independently: `effective_front_face` deliberately picks
    // `Cw`/`Ccw` PER ASSET so that piece's own (self-consistent) winding renders correctly --
    // flipping one lone triangle's winding produces a SECOND, independently-consistent asset
    // whose vote and paired front face are just as internally self-consistent as the first, so
    // both would (correctly) still render. The actual `cull back` effect is a SINGLE fixed
    // asset viewed from two different camera angles: its own front (outward-normal) side must
    // render, and its back must not -- exactly the M2.2/M2.6 gap this item closes, since the old
    // code rendered both.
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
    // Regression: `general/basis` (`Floor::Numbered`) keeps culling exactly as before --
    // `effective_cull`/`effective_front_face` never consult a draw's polarity for it, so
    // (unlike the object case above) flipping a lone triangle's raw winding under the SAME fixed
    // camera and the SAME fixed `Cw` convention must still flip which one renders.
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

    // --- Half 2: a genuinely mixed-winding asset (the recon doc's ~6.10% "Ambiguous" bucket)
    // stays two-sided. Two triangles, translated copies of the very same shape (so both are
    // equally camera-facing in real 3D space, occupying the left and right halves of the frame
    // respectively) sharing the SAME stored outward normal but built with a transposed (opposite)
    // relative vertex order -- a transposition of two vertices always flips the sign of
    // `cross(v1-v0, v2-v0)`, so with an identical mean normal on both, their
    // `vote_front_face_polarity` dot signs are GUARANTEED opposite: an even 1-vs-1 split, below
    // the 90% majority threshold either way, regardless of which absolute winding this camera
    // pose happens to treat as clockwise.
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
        // KDR-48: second-point/to argument -- a static placement is single-point, so no direction.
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
            }],
        )
        .unwrap()
}

/// Fire particles actually reach the framebuffer, and being additive they only ever ADD light.
///
/// The same level is rendered twice, once with its particle system and once without, with nothing
/// else changed. This is the gate that separates "the pass ran" from "the quads were built and then
/// thrown away by a depth test, a blend state or a zero colour" -- the failure a capture looked at
/// by eye does not catch.
#[test]
fn fire_particles_add_light_to_the_frame_and_never_subtract_it() {
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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

    // One more frame, at ten seconds -- several times `small_flame`'s 1.8s `LifeTime`. The
    // simulation is advanced by the pass itself, so a pass that asked for `sprites(now)` without
    // calling `update(now)` first would find every particle long past the end of its life and
    // faded to nothing, and this frame would come out identical to the particle-free one.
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

/// The material's `alphaFunc` threshold reaches the shader.
///
/// Same systems, same blend, same texture -- only the alpha test differs. `1.0` keeps nothing (the
/// test is "keep when `alpha > threshold`" and a particle's alpha never exceeds one), so the frame
/// must come out byte-identical to the one with no particles at all. If the uniform were ignored,
/// this frame would be the lit one from the test above.
#[test]
fn a_particle_materials_alpha_test_discards_the_sprites_it_rejects() {
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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

/// M5.3 device gate: `GpuLevel::set_grid_overlay` + `render` actually build and submit the
/// tactical hex overlay pass through a real `wgpu` device without a validation error, and
/// `GpuLevel::grid_stats` reports the hex counts the pushed [`GridOverlayLayers`] describes.
///
/// Nothing before this test exercised `PreparedLevel::with_grid_materials`, the `merge` branch
/// that carries `grid_materials` forward, `grid_layer_setup`, `GridPass::create`, or the
/// buffer-growth path in `GridLayer::update` against a real device at all -- the grid_pass.rs unit
/// tests are deliberately GPU-free (pure geometry), and the corpus test only checks that materials
/// RESOLVE, not that a device accepts the pipelines/buffers built from them.
#[test]
fn grid_overlay_pass_updates_and_renders_without_wgpu_validation_errors() {
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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

    // A second render call with nothing newly pushed must still succeed (and draw the same
    // content) -- `GpuLevel::set_grid_overlay`'s own "caller sets, render uploads" contract means
    // a frame that calls neither `set_grid_overlay` again nor toggles anything keeps drawing
    // whatever was last pushed, not nothing.
    let _ = render(&device, &queue, &prepared, &camera, target, &mut gpu);
    assert_eq!(gpu.grid_stats(), [2, 0, 0, 0]);

    assert!(
        pollster::block_on(device.pop_error_scope()).is_none(),
        "wgpu validation error"
    );
}

/// ⭐ KDR-147/TD-H03 device gate: пятый слот пасса меток (`purewhite`, контуры зон
/// видимости `sub_443FA0`) реально собирается, заливается через
/// [`GpuLevel::set_visibility_contours`] + `render` и рисуется без wgpu-ошибок валидации;
/// [`GpuLevel::contour_stats`] считает отрезки ([`ContourStroke`]). Синтетический
/// непрозрачный материал (`purewhite` без `blendfunc`) — то же tolerant-правило, что и у
/// гекс-теста выше.
#[test]
fn the_visibility_contour_slot_uploads_and_renders_without_wgpu_validation_errors() {
    use kdgame::level::grid_pass::ContourStroke;

    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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

/// ⭐ M8.4: the interface overlay really reaches the framebuffer — pictures AND glyphs.
///
/// This is the pass that puts the widget engine on the screen. The assertion is deliberately
/// end-to-end rather than a unit test of `UiPass`: the whole point of the pass is that it survives
/// `GpuLevel::render`'s present blit, which CLEARS its attachment — an overlay placed even one
/// statement earlier would be wiped and every unit test would still pass.
///
/// The screen is synthetic, not shipped: this test must run wherever the GPU does, and the corpus
/// gates for the real tables and fonts are `tests/interface_corpus.rs` and `tests/model_font.rs`.
#[test]
fn the_interface_overlay_lands_on_the_frame_after_the_present_blit() {
    use kdgame::level::ui::{UiBuilder, UiResources};
    use kdgame::logic::interface::Screen;
    use kdgame::logic::screens::apply_anchors;
    use kdgame::model::font::{BLOCK_LEN, Font, GLYPHS, MAGIC};

    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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

/// ⭐ M8 block 9: the hidden-movement curtain really BLACKS THE FRAME.
///
/// `HiddenMovementScreen`'s render slot opens with `device->Clear(0, 0, D3DCLEAR_TARGET,
/// dwColor = 0, 1.0f, 0)` (`sub_474CC0`, disassembled in `crate::logic::hidden_movement_screen`),
/// so during a computer side's turn the player sees the backdrop on black and NOT the world. The
/// backdrop is 640x480 and every window is bigger, so this is not cosmetic: without the clear the
/// level shows around the picture and the whole point of the screen is lost.
///
/// Measured in pixels rather than eyeballed — the assertion is "every channel is exactly zero",
/// which no shade of the fixture's own dark-navy clear can pass.
#[test]
fn the_curtain_clears_the_whole_frame_to_black() {
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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

/// M8.4: the colour key really removes a picture's background.
///
/// `SurfaceMgr::Load` installs `DDCKEY_SRCBLT` with green|blue and no red — pure cyan
/// (`sub_4BC680` @ `0x4BC80D`, disassembled in `level/ui.rs`), and 300 of the 774 shipped 24-bit
/// interface TGAs are more than 15% exactly that colour. Without the key the HUD frame is a solid
/// cyan slab over the whole bottom-left of the screen, which is precisely the failure this test
/// exists to catch.
#[test]
fn a_cyan_texel_is_not_drawn_at_all() {
    use kdgame::level::ui::{UiBlend, UiFrame, UiQuad, UiTexture};
    use std::sync::Arc;

    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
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
