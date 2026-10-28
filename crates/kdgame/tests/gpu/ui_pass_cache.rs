//! Интерфейсный проход пропускает сборку и заливку, когда кадр не изменился: после серии разных кадров картинка побайтно равна той, что даёт свежий проход (принудительная сборка с нуля).
//! Не требует игры: квады и текстуры синтетические.

use crate::common::gpu::test_device;
use kdgame::level::assets::DecodedTexture;
use kdgame::level::ui::{UiBlend, UiFrame, UiQuad, UiTexture};
use kdgame::level::ui_pass::{UiPass, EPHEMERAL_KEY_PREFIX};
use std::sync::Arc;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const SIZE: u32 = 64;

fn solid(rgba: [u8; 4], side: u32) -> Arc<DecodedTexture> {
    let pixels = (side * side) as usize;
    let bytes: Vec<u8> = std::iter::repeat(rgba).take(pixels).flatten().collect();
    Arc::new(DecodedTexture::new(side, side, bytes).unwrap())
}

fn quad(texture: usize, at: i32, side: i32) -> UiQuad {
    UiQuad {
        texture,
        dst: [at, at, at + side, at + side],
        src: [0, 0, side, side],
        color: [1.0, 1.0, 1.0, 1.0],
        blend: UiBlend::Picture,
    }
}

fn frame(key: &str, image: &Arc<DecodedTexture>, quads: Vec<UiQuad>) -> UiFrame {
    UiFrame {
        textures: vec![UiTexture {
            key: key.to_owned(),
            image: Arc::clone(image),
        }],
        quads,
    }
}

/// Рисует `ui` проходом `pass` на чёрный кадр и читает пиксели.
fn render(device: &wgpu::Device, queue: &wgpu::Queue, pass: &mut UiPass, ui: &UiFrame) -> Vec<u8> {
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ui-cache-color"),
        size: wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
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
    pass.set_frame(device, queue, ui, SIZE, SIZE, 1.0);
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ui-cache"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            multiview_mask: None,
            timestamp_writes: None,
        });
        pass.draw(&mut rp);
    }
    let bytes_per_row = SIZE * 4;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ui-cache-readback"),
        size: u64::from(bytes_per_row * SIZE),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &color,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(SIZE),
            },
        },
        wgpu::Extent3d {
            width: SIZE,
            height: SIZE,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let data = slice.get_mapped_range().expect("буфер отображён").to_vec();
    readback.unmap();
    data
}

#[test]
fn reused_pass_matches_a_fresh_pass_after_any_sequence_of_frames() {
    let (device, queue) = test_device();
    let red = solid([255, 0, 0, 255], 8);
    let green = solid([0, 255, 0, 255], 8);
    let big = solid([0, 0, 255, 255], 16);
    let ephemeral = format!("{EPHEMERAL_KEY_PREFIX}clip");
    let film_a = solid([200, 100, 0, 255], 16);
    let film_b = solid([0, 100, 200, 255], 16);
    let film_small = solid([50, 50, 50, 255], 4);
    let frames = [
        frame("a.tga", &red, vec![quad(0, 4, 8)]),
        // Тот же кадр подряд: сборка пропускается.
        frame("a.tga", &red, vec![quad(0, 4, 8)]),
        frame("a.tga", &red, vec![quad(0, 20, 8)]),
        frame("b.tga", &green, vec![quad(0, 20, 8)]),
        frame("a.tga", &red, vec![quad(0, 20, 8)]),
        frame(&ephemeral, &film_a, vec![quad(0, 0, 16)]),
        // Тот же `Arc`: заливка пропускается.
        frame(&ephemeral, &film_a, vec![quad(0, 0, 16)]),
        // Другое содержимое, тот же размер: перезаливка в готовую текстуру.
        frame(&ephemeral, &film_b, vec![quad(0, 0, 16)]),
        // Другой размер: текстура заводится заново.
        frame(&ephemeral, &film_small, vec![quad(0, 0, 4)]),
        frame(&ephemeral, &film_b, vec![quad(0, 8, 16)]),
        UiFrame::default(),
        frame("c.tga", &big, vec![quad(0, 2, 16), quad(0, 30, 16)]),
        frame("c.tga", &big, vec![quad(0, 2, 16), quad(0, 30, 16)]),
    ];
    let mut reused = UiPass::create(&device, FORMAT);
    let mut shown = Vec::new();
    for (index, ui) in frames.iter().enumerate() {
        let mut fresh = UiPass::create(&device, FORMAT);
        let expected = render(&device, &queue, &mut fresh, ui);
        let actual = render(&device, &queue, &mut reused, ui);
        assert_eq!(
            actual, expected,
            "кадр {index}: проход с пропуском сборки разошёлся со свежим"
        );
        shown.push(actual);
    }
    // Страховка от пустого теста: разные кадры действительно разные, одинаковые подряд — одинаковые.
    assert_eq!(shown[0], shown[1]);
    assert_ne!(shown[1], shown[2]);
    assert_ne!(
        shown[6], shown[7],
        "перезаливка эфемерной текстуры должна дойти до экрана"
    );
    assert_eq!(shown[11], shown[12]);
}
