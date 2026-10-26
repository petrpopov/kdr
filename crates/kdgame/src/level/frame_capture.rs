//! Снимок кадра в PNG: внеэкранная цель, чтение обратно и кодирование. Нужен сводке сцены (`GameScene::scene_dump`), чтобы один скриншот и строки журнала лежали рядом под одним номером.

use skin_ui::scene::GpuFrame;
use std::path::Path;

/// Внеэкранная цель того же размера и формата, что кадр; вторая половина — [`FrameCapture::finish`].
pub struct FrameCapture {
    texture: wgpu::Texture,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
}

impl FrameCapture {
    /// Создаёт цель по размеру и формату кадра окна.
    #[must_use]
    pub fn new(frame: &GpuFrame<'_>) -> Self {
        let texture = frame.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("scene-dump-color"),
            size: wgpu::Extent3d {
                width: frame.width,
                height: frame.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: frame.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Self {
            texture,
            format: frame.format,
            width: frame.width,
            height: frame.height,
        }
    }

    /// Вид цели для `GpuFrame::color`.
    #[must_use]
    pub fn view(&self) -> wgpu::TextureView {
        self.texture
            .create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// Дописывает копию в буфер к `encoder`, отправляет его, ждёт и пишет PNG в `path`.
    ///
    /// # Errors
    /// Формат кадра не 8 бит на канал, чтение не удалось или файл не записался; текст ошибки идёт в журнал.
    pub fn finish(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mut encoder: wgpu::CommandEncoder,
        path: &Path,
    ) -> Result<(), String> {
        let bgra = match self.format {
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => true,
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => false,
            other => return Err(format!("формат кадра {other:?} не снимается в PNG")),
        };
        let unpadded = self.width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded = unpadded.div_ceil(align) * align;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scene-dump-readback"),
            size: u64::from(padded) * u64::from(self.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        receiver
            .recv()
            .map_err(|error| format!("чтение кадра: {error}"))?
            .map_err(|error| format!("чтение кадра: {error:?}"))?;
        let mapped = slice.get_mapped_range().expect("буфер отображён");
        let mut rgba = Vec::with_capacity((unpadded * self.height) as usize);
        for row in mapped.chunks(padded as usize).take(self.height as usize) {
            for pixel in row[..unpadded as usize].chunks_exact(4) {
                if bgra {
                    rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
                } else {
                    rgba.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
                }
            }
        }
        drop(mapped);
        buffer.unmap();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let file =
            std::fs::File::create(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|error| format!("{}: {error}", path.display()))?;
        writer
            .write_image_data(&rgba)
            .map_err(|error| format!("{}: {error}", path.display()))
    }
}
