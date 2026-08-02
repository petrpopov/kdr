//! Offscreen single-frame capture WITH the M5.3 tactical hex overlay forced on.
//!
//! `examples/shoot.rs` never shows the overlay (`GameScene::grid_overlay_visible` starts `false`
//! and this example does not drive `on_event`'s `KeyG` at all), so this is a separate, small
//! example rather than a flag bolted onto it -- see that file's own doc for the ordinary capture
//! path this one is a variant of.
//!
//! Usage:
//!   cargo run -p kdgame --example shoot_grid --release -- <level> <x,y,z,yawDeg,pitchDeg> \
//!       <out.png> [width height]

use std::path::PathBuf;
use std::rc::Rc;

use kdgame::level::camera::{Camera, CameraPose};
use kdgame::level::gpu::{FloorVisibility, GpuLevel, PreparedLevel};
use kdgame::level::grid_pass::GridOverlayLayers;
use kdgame::level::scene::GameScene;
use kdgame::shell::Assets;
use skin_ui::scene::GpuFrame;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

fn device() -> (wgpu::Device, wgpu::Queue) {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .expect("adapter");
        adapter
            .request_device(&wgpu::DeviceDescriptor::default(), None)
            .await
            .expect("device")
    })
}

#[allow(clippy::too_many_arguments)]
fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    prepared: &PreparedLevel,
    camera: &Camera,
    overlay: &GridOverlayLayers,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shoot-grid-color"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = color.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    let mut gpu = {
        let frame = GpuFrame {
            device,
            queue,
            encoder: &mut encoder,
            color: &view,
            format: FORMAT,
            width,
            height,
        };
        GpuLevel::create(&frame, prepared).expect("create GPU level")
    };
    gpu.update_grid_overlay(device, queue, overlay);
    let mut frame = GpuFrame {
        device,
        queue,
        encoder: &mut encoder,
        color: &view,
        format: FORMAT,
        width,
        height,
    };
    // clock 0.6 (past the halo/particle fade-in) and gamma 1.0, the same "settled frame" values
    // `shoot.rs` lands on by its default arguments -- the overlay itself does not animate.
    gpu.render(&mut frame, prepared, camera, FloorVisibility::All, 0.6, 1.0)
        .expect("render");

    let padded = (width * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shoot-grid-readback"),
        size: u64::from(padded) * u64::from(height),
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
            buffer: &buffer,
            layout: wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit([encoder.finish()]);
    let slice = buffer.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::Maintain::Wait);
    let mapped = slice.get_mapped_range();
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&mapped[start..start + (width * 4) as usize]);
    }
    drop(mapped);
    buffer.unmap();
    pixels
}

fn main() {
    let mut args = std::env::args().skip(1);
    let level = args.next().expect("level");
    let spec = args.next().expect("x,y,z,yawDeg,pitchDeg");
    let out = PathBuf::from(args.next().expect("out.png"));
    let width: u32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(800);
    let height: u32 = args.next().and_then(|v| v.parse().ok()).unwrap_or(600);
    let parts: Vec<f32> = spec.split(',').map(|p| p.trim().parse().unwrap()).collect();
    assert_eq!(parts.len(), 5, "pose is x,y,z,yawDeg,pitchDeg");

    let base = PathBuf::from(
        std::env::var("KDR_GAME_DIR")
            .unwrap_or_else(|_| "/Volumes/T7/Games/ParadiseCrackedRemaster".to_owned()),
    );
    let maps = base.join("Data_unpacked/kdr_maps/Maps");
    let assets = Rc::new(Assets::new(base));
    let bytes = std::fs::read(maps.join(format!("{level}.mllev"))).expect("read level");
    let scene = GameScene::load_from_bytes(assets, &level, &bytes).expect("load");
    let overlay = scene.grid_overlay_layers();
    eprintln!(
        "grid overlay: path={} front={} joint={} land={}",
        overlay.path.len(),
        overlay.front.len(),
        overlay.joint.len(),
        overlay.land.len()
    );
    let prepared = scene.prepared();
    let camera = Camera::from_pose(
        &prepared.bounds,
        CameraPose {
            position: glam::Vec3::new(parts[0], parts[1], parts[2]),
            yaw_radians: parts[3].to_radians(),
            pitch_radians: parts[4].to_radians(),
        },
    );
    let (device, queue) = device();
    let pixels = render(&device, &queue, prepared, &camera, &overlay, width, height);

    let file = std::fs::File::create(&out).expect("create png");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("png header")
        .write_image_data(&pixels)
        .expect("png data");
    println!("wrote {} ({width}x{height})", out.display());
}
