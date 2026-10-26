//! Внеэкранная отрисовка для тестов: устройство wgpu, кадр сцены, кадр с чтением пикселей.

use crate::level::scene::GameScene;
use skin_ui::scene::{GpuFrame, GpuScene};

/// Устройство для внеэкранной отрисовки. Адаптера нет — паника: GPU-слой включают осознанно
/// (`--features gpu`), и молчаливый пропуск превращал бы зелёный прогон в пустой.
///
/// # Panics
/// Если ни один адаптер wgpu не нашёлся или устройство не создалось.
pub fn test_device() -> (wgpu::Device, wgpu::Queue) {
    try_test_device()
        .expect("нет адаптера wgpu: GPU-тесты требуют настоящего устройства (Metal/Vulkan/DX12)")
}

/// [`test_device`] без паники — для тестов вне слоя `gpu`, где адаптера может не быть.
pub fn try_test_device() -> Option<(wgpu::Device, wgpu::Queue)> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
                ..Default::default()
            })
            .await
            .ok()?;
        adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("kdgame-test"),
                required_features: wgpu::Features::empty(),
                required_limits: adapter.limits(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
                ..Default::default()
            })
            .await
            .ok()
    })
}

/// Размер и формат внеэкранного кадра.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
}

impl Target {
    pub const fn new(width: u32, height: u32, format: wgpu::TextureFormat) -> Self {
        Self {
            width,
            height,
            format,
        }
    }
}

fn color_texture(device: &wgpu::Device, target: Target, readback: bool) -> wgpu::Texture {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if readback {
        usage |= wgpu::TextureUsages::COPY_SRC;
    }
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("testkit-color"),
        size: wgpu::Extent3d {
            width: target.width,
            height: target.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: target.format,
        usage,
        view_formats: &[],
    })
}

fn encode(
    scene: &mut GameScene,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    target: Target,
    view: &wgpu::TextureView,
    encoder: &mut wgpu::CommandEncoder,
) {
    let mut frame = GpuFrame {
        device,
        queue,
        encoder,
        color: view,
        format: target.format,
        width: target.width,
        height: target.height,
        scale_factor: 1.0,
    };
    scene.render(&mut super::scene::ctx(), &mut frame);
}

/// Один кадр сцены во внеэкранную текстуру, без чтения пикселей (собрать уровень, позы, буферы).
pub fn render_frame(
    scene: &mut GameScene,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    target: Target,
) {
    let color = color_texture(device, target, false);
    let view = color.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    encode(scene, device, queue, target, &view, &mut encoder);
    queue.submit([encoder.finish()]);
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
}

/// Один кадр сцены и его пиксели: строки сверху вниз, по 4 байта на пиксель в формате `target`.
pub fn render_pixels(
    scene: &mut GameScene,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    target: Target,
) -> Vec<u8> {
    let color = color_texture(device, target, true);
    let view = color.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    encode(scene, device, queue, target, &view, &mut encoder);
    read_texture(device, queue, &color, encoder, target.width, target.height)
}

/// Копирует 4-байтовую текстуру в память: подаёт `encoder` с копией и ждёт отображения буфера.
pub fn read_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    mut encoder: wgpu::CommandEncoder,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let padded = (width * 4).div_ceil(256) * 256;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("testkit-readback"),
        size: u64::from(padded) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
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
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let mapped = slice.get_mapped_range().expect("буфер отображён");
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for row in 0..height {
        let start = (row * padded) as usize;
        pixels.extend_from_slice(&mapped[start..start + (width * 4) as usize]);
    }
    pixels
}
