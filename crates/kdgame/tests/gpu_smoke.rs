use kdgame::level::assets::DecodedTexture;
use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::gpu::{Floor, FloorVisibility, GpuLevel, GpuVertex, PreparedLevel};
use kdgame::level::shader::{BlendMode, CullMode, MaterialState, UnmodeledDirectives};
use skin_ui::scene::GpuFrame;
use std::sync::{Arc, Once};
use vis::algebra::{Matrix3, Point2, Point3};
use vis_mesh::geometry::Obb3;
use vis_mesh::RenderPiece;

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
    assert!(first.iter().any(|pixel| *pixel != [7, 11, 19, 255]));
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
    let (width, height, format) = target;
    let (color, view, mut encoder) = offscreen(device, width, height, format);
    {
        let mut frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format,
            width,
            height,
        };
        gpu.render(&mut frame, prepared, camera, floors).unwrap();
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
    let texture = DecodedTexture::new(
        2,
        2,
        vec![
            255, 0, 0, 255, 0, 255, 0, 255, // decoded top: red, green
            0, 0, 255, 255, 255, 255, 0, 255, // decoded bottom: blue, yellow
        ],
    )
    .unwrap();
    let prepared = PreparedLevel::from_pieces(
        [(
            piece,
            "fixture/four-corner.tga",
            texture,
            [1.0, 1.0],
            opaque_state(),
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
    // view matrix alongside view-projection) and the 3-vertex fixture's vertex buffer
    // (3 * size_of::<GpuVertex>() = 120 bytes), but not for the oversized cases below.
    limits.max_buffer_size = 144;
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
    // 90 * size_of::<u16>() = 180 bytes, over the 144-byte limit above (60 indices, the old
    // value, no longer exceeds it now that the limit itself grew for `CameraUniform`).
    Arc::make_mut(&mut oversized_index.draws)[0].indices = vec![0; 90];
    assert!(matches!(
        kdgame::level::gpu::validate_gpu_requirements(&oversized_index, 1, 1, &limits),
        Err(kdgame::level::gpu::GpuError::LimitExceeded {
            resource: "index buffer",
            ..
        })
    ));
    // `validate_gpu_requirements` checks `camera uniform` before `draw uniform`, and
    // `CameraUniform` (128 bytes, since M2.5 Task 6) is now the larger of the two, so any binding
    // size small enough to reject `draw uniform` (80 bytes) also rejects `camera uniform` first --
    // this now exercises the same `validate_uniform_buffer_limit` call via the uniform that
    // actually trips it.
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
        gpu.render(&mut frame, prepared, camera, FloorVisibility::All),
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

// --- Cull-winding review fix: `effective_cull` scopes `cull back`/`cull front` to `general/basis`
// (`Floor::Numbered`) geometry, the only stream `SHADER-RENDER-STATE.md`'s winding-convention
// measurement actually covers, and forces placed-object (`Floor::Unassigned`) draws two-sided
// regardless of their material's `cull` value. ---

#[test]
fn effective_cull_keeps_placed_object_geometry_two_sided_while_basis_still_culls() {
    let Some((device, queue)) = test_device() else {
        skip_no_adapter();
        return;
    };
    let triangle = |indices: [u16; 3]| RenderPiece {
        name: "winding".into(),
        positions: vec![
            Point3([-0.8, 0.0, -0.4]),
            Point3([0.8, 0.0, -0.4]),
            Point3([0.0, 0.0, 0.8]),
        ],
        normals: vec![],
        tex_coords: vec![Point2([0.0, 0.0]); 3],
        lightmap_uv: Vec::new(),
        indices: indices.to_vec(),
        material_name: Some("winding".into()),
        world: identity(),
    };
    let white = DecodedTexture::new(1, 1, vec![255, 255, 255, 255]).unwrap();
    let cull_back_state = MaterialState {
        cull: CullMode::Back,
        ..opaque_state()
    };
    let bounds = Obb3::aabb([0.0; 3], [1.0; 3]);
    let camera = test_camera(&bounds);
    let center_pixel = 32 * 64 + 32;
    // Pixel (0, 0) never lands inside the fixture triangle at any camera pose this test uses, so
    // it is always the render pass's clear/background color -- read per-image rather than assumed
    // as a hardcoded constant, since the exact clear byte value is a render-target/backend detail
    // this fix does not touch.
    let background_pixel = 0;

    // Returns whether the triangle actually rendered at `center_pixel` (its color differs from the
    // image's own background), for this `indices` winding order and `floor` tag.
    let visible = |indices: [u16; 3], floor: Floor| -> bool {
        let prepared = PreparedLevel::from_pieces(
            [(
                triangle(indices),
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
        let image = render(
            &device,
            &queue,
            &prepared,
            &camera,
            (64, 64, wgpu::TextureFormat::Rgba8UnormSrgb),
            &mut gpu,
        );
        image[center_pixel] != image[background_pixel]
    };

    // Step 1: empirically determine which index order is front-facing under `cull back` on
    // `Floor::Numbered` (the geometry the measurement covers), rather than assuming CW/CCW -- this
    // keeps the test correct even if the camera or winding convention changes later.
    let forward_visible = visible([0, 1, 2], Floor::Numbered(1));
    let reversed_visible = visible([0, 2, 1], Floor::Numbered(1));
    assert_ne!(
        forward_visible, reversed_visible,
        "exactly one winding must be front-facing under `cull back`"
    );
    let (front, back) = if forward_visible {
        ([0u16, 1, 2], [0u16, 2, 1])
    } else {
        ([0u16, 2, 1], [0u16, 1, 2])
    };

    // Regression: `general/basis` (`Floor::Numbered`) keeps honoring `cull back` exactly as before.
    assert!(
        visible(front, Floor::Numbered(1)),
        "front-facing basis geometry must still render under `cull back`"
    );
    assert!(
        !visible(back, Floor::Numbered(1)),
        "back-facing basis geometry must still be culled"
    );

    // The fix under test: the SAME back-facing winding, tagged `Floor::Unassigned` (placed-object
    // geometry `SHADER-RENDER-STATE.md`'s corpus measurement never covered), must render anyway.
    assert!(
        visible(back, Floor::Unassigned),
        "placed-object (Floor::Unassigned) geometry must stay two-sided even when its material \
         says `cull back`"
    );
}
