//! HD-текстуры интерфейса в проходе `UiPass`: `src` квада остаётся в ЛОГИЧЕСКИХ пикселях, а видеокарта читает тексели в `scale` раз мельче; голубой в HD-рисунке — обычный цвет (ключа нет); дробный множитель интерфейса кладёт края квадов на границы физических пикселей. Не требует игры: текстуры синтетические.

use crate::common::gpu::test_device;
use kdgame::level::assets::DecodedTexture;
use kdgame::level::ui::{UiBlend, UiFrame, UiQuad, UiTexture};
use kdgame::level::ui_pass::UiPass;
use std::sync::Arc;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const SIZE: u32 = 64;

/// Текстура `side`×`side` тексселей, у которой каждый тексель цвета `colors[квадрант]`, с множителем `scale`.
fn quadrants(side: u32, colors: [[u8; 4]; 4], scale: u32) -> Arc<DecodedTexture> {
    let mut rgba = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let quadrant = usize::from(x >= side / 2) + 2 * usize::from(y >= side / 2);
            rgba.extend_from_slice(&colors[quadrant]);
        }
    }
    let mut texture = DecodedTexture::new(side, side, rgba).unwrap();
    texture.scale = scale;
    Arc::new(texture)
}

fn frame(image: &Arc<DecodedTexture>, dst: [i32; 4], src: [i32; 4]) -> UiFrame {
    UiFrame {
        textures: vec![UiTexture {
            key: format!("hd-test-{}.tga", Arc::as_ptr(image) as usize),
            image: Arc::clone(image),
        }],
        quads: vec![UiQuad {
            texture: 0,
            dst,
            src,
            color: [1.0; 4],
            blend: UiBlend::Picture,
        }],
    }
}

/// Рисует кадр на чёрное и читает пиксели `SIZE`×`SIZE` (RGBA).
fn render(ui: &UiFrame, ui_scale: f32) -> Vec<u8> {
    let (device, queue) = test_device();
    let mut pass = UiPass::create(&device, FORMAT);
    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ui-hd-color"),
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
    pass.set_frame(&device, &queue, ui, SIZE, SIZE, ui_scale);
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ui-hd"),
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
        label: Some("ui-hd-readback"),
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

fn at(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let offset = ((y * SIZE + x) * 4) as usize;
    pixels[offset..offset + 4].try_into().unwrap()
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];
const BLACK: [u8; 4] = [0, 0, 0, 255];

/// Картинка 8×8 тексселей с множителем 4 — это 2×2 логических пикселя. Квад `[0,0,2,2]` с `src` `[0,0,2,2]` при множителе интерфейса 16 занимает 32×32 пикселя и показывает все четыре цвета; если бы `src` читался текселями, были бы видны только красный и его соседи.
#[test]
fn an_hd_picture_is_addressed_in_logical_pixels() {
    let image = quadrants(8, [RED, GREEN, BLUE, WHITE], 4);
    let pixels = render(&frame(&image, [0, 0, 2, 2], [0, 0, 2, 2]), 16.0);
    assert_eq!(at(&pixels, 8, 8), RED);
    assert_eq!(at(&pixels, 24, 8), GREEN);
    assert_eq!(at(&pixels, 8, 24), BLUE);
    assert_eq!(at(&pixels, 24, 24), WHITE);
    assert_eq!(at(&pixels, 40, 40), BLACK, "за квадом — фон");
}

/// Часть картинки: `src` `[1,0,2,1]` — правая верхняя логическая клетка, то есть зелёный квадрант.
#[test]
fn a_sub_rectangle_of_an_hd_picture_picks_the_right_texels() {
    let image = quadrants(8, [RED, GREEN, BLUE, WHITE], 4);
    let pixels = render(&frame(&image, [0, 0, 1, 1], [1, 0, 2, 1]), 16.0);
    assert_eq!(at(&pixels, 8, 8), GREEN);
    assert_eq!(at(&pixels, 4, 12), GREEN);
}

/// Голубой цвет внутри HD-картинки не отбрасывается: у HD нет ключа прозрачности (у 1× — есть).
#[test]
fn cyan_in_an_hd_picture_is_a_colour_and_in_a_plain_one_a_key() {
    let cyan = [0, 255, 255, 255];
    let hd = quadrants(8, [cyan; 4], 4);
    let pixels = render(&frame(&hd, [0, 0, 2, 2], [0, 0, 2, 2]), 8.0);
    assert_eq!(at(&pixels, 8, 8), cyan);
    let plain = quadrants(2, [cyan; 4], 1);
    let pixels = render(&frame(&plain, [0, 0, 2, 2], [0, 0, 2, 2]), 8.0);
    assert_eq!(
        at(&pixels, 8, 8),
        BLACK,
        "1×: голубой — ключ, тексель не рисуется"
    );
}

/// Альфа HD-картинки смешивается с тем, что под ней.
#[test]
fn hd_alpha_is_blended() {
    let clear = [255, 0, 0, 0];
    let image = quadrants(8, [clear, clear, RED, RED], 4);
    let pixels = render(&frame(&image, [0, 0, 2, 2], [0, 0, 2, 2]), 16.0);
    assert_eq!(at(&pixels, 8, 8), BLACK, "верх прозрачен");
    assert_eq!(at(&pixels, 8, 24), RED);
}

/// Дробный множитель: край квада 4×4 при ×1.5 — на 6-м физическом пикселе, без полос ни внутри, ни снаружи; обычная (1×) текстура выбирается «ближайшим» и остаётся ровной.
#[test]
fn a_fractional_ui_scale_puts_quad_edges_on_whole_pixels() {
    let image = quadrants(4, [RED; 4], 1);
    let pixels = render(&frame(&image, [0, 0, 4, 4], [0, 0, 4, 4]), 1.5);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let expected = if x < 6 && y < 6 { RED } else { BLACK };
            assert_eq!(at(&pixels, x, y), expected, "({x}, {y})");
        }
    }
}

/// HD-картинка, показанная уменьшенной (множитель интерфейса 4/3 при плотности 4), остаётся ровной в середине однотонного поля: mip-цепочка и трилинейная выборка не вносят цвета из ничего.
#[test]
fn a_minified_flat_hd_picture_stays_flat() {
    let image = quadrants(32, [GREEN; 4], 4);
    let pixels = render(&frame(&image, [0, 0, 8, 8], [0, 0, 8, 8]), 4.0 / 3.0);
    for y in 1..9 {
        for x in 1..9 {
            assert_eq!(at(&pixels, x, y), GREEN, "({x}, {y})");
        }
    }
}
