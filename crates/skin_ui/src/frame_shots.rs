//! Снимки показанных кадров в PNG для разработчика: картинки для README и проверки вида без рук
//! (экран может быть заблокирован, системный снимок окна тогда недоступен). Добавка порта.
//!
//! Включается переменной окружения `KDR_FRAME_SHOTS=<папка>`: каждые `KDR_FRAME_SHOTS_EVERY`
//! секунд (по умолчанию 5) кадр, уходящий на экран, пишется в `<папка>/frame_NNN.png` — меню,
//! экран загрузки, уровень с интерфейсом, всё как видит игрок. Без переменной ничего не делается.
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Переменная окружения с папкой снимков.
pub const DIR_VAR: &str = "KDR_FRAME_SHOTS";
/// Переменная окружения с промежутком между снимками в секундах.
pub const EVERY_VAR: &str = "KDR_FRAME_SHOTS_EVERY";

/// Расписание снимков: папка, промежуток, номер следующего файла.
pub struct FrameShots {
    dir: PathBuf,
    every: Duration,
    next_at: Instant,
    serial: u32,
}

impl FrameShots {
    /// Из переменных окружения; `None` — снимки выключены.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        let dir = std::env::var_os(DIR_VAR).filter(|dir| !dir.is_empty())?;
        let every = std::env::var(EVERY_VAR)
            .ok()
            .and_then(|text| text.trim().parse::<f32>().ok())
            .filter(|secs| secs.is_finite() && *secs > 0.0)
            .unwrap_or(5.0);
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        Some(Self {
            dir,
            every: Duration::from_secs_f32(every),
            next_at: Instant::now() + Duration::from_secs_f32(every),
            serial: 0,
        })
    }

    /// Пора ли снимать: проверка без смены расписания (кадр, который иначе пропустили бы, нужно показать).
    #[must_use]
    pub fn is_due(&self) -> bool {
        Instant::now() >= self.next_at
    }

    /// Пора ли снимать этот кадр; если да — отдаёт путь файла и переводит расписание.
    pub fn due(&mut self) -> Option<PathBuf> {
        let now = Instant::now();
        if now < self.next_at {
            return None;
        }
        self.next_at = now + self.every;
        self.serial += 1;
        Some(self.dir.join(format!("frame_{:03}.png", self.serial)))
    }
}

/// Строка буфера для копии текстуры: ширина × 4 байта, выровненная по требованию wgpu.
fn padded_row(width: u32) -> u32 {
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    (width * 4).div_ceil(align) * align
}

/// Буфер под копию кадра, ждущую записи в файл.
pub struct PendingShot {
    buffer: wgpu::Buffer,
    width: u32,
    height: u32,
    bgra: bool,
    path: PathBuf,
}

/// Дописывает в `encoder` копию `texture` (поверхность с `COPY_SRC`) в буфер; файл пишет [`PendingShot::finish`] после отправки.
#[must_use]
pub fn copy_frame(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    texture: &wgpu::Texture,
    path: PathBuf,
) -> Option<PendingShot> {
    let bgra = match texture.format() {
        wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => true,
        wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => false,
        _ => return None,
    };
    let (width, height) = (texture.width(), texture.height());
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("kdrport frame shot"),
        size: u64::from(padded_row(width)) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row(width)),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    Some(PendingShot {
        buffer,
        width,
        height,
        bgra,
        path,
    })
}

impl PendingShot {
    /// Ждёт копию и пишет PNG (без альфы: кадр на экране непрозрачен). Ошибка — строка в журнал.
    pub fn finish(self, device: &wgpu::Device) {
        let slice = self.buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let data = slice.get_mapped_range().expect("буфер отображён");
        let row = padded_row(self.width) as usize;
        let mut rgb = Vec::with_capacity(self.width as usize * self.height as usize * 3);
        for line in data.chunks_exact(row).take(self.height as usize) {
            for px in line[..self.width as usize * 4].chunks_exact(4) {
                if self.bgra {
                    rgb.extend_from_slice(&[px[2], px[1], px[0]]);
                } else {
                    rgb.extend_from_slice(&px[..3]);
                }
            }
        }
        drop(data);
        self.buffer.unmap();
        let written = std::fs::File::create(&self.path)
            .map_err(|e| e.to_string())
            .and_then(|file| {
                let mut encoder =
                    png::Encoder::new(std::io::BufWriter::new(file), self.width, self.height);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                encoder
                    .write_header()
                    .and_then(|mut writer| writer.write_image_data(&rgb))
                    .map_err(|e| e.to_string())
            });
        match written {
            Ok(()) => eprintln!("kdrport frame shot: {}", self.path.display()),
            Err(error) => eprintln!(
                "kdrport frame shot: {} не записан: {error}",
                self.path.display()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_padded_to_the_copy_alignment() {
        assert_eq!(padded_row(64), 256);
        assert_eq!(padded_row(65), 512);
        assert_eq!(padded_row(1), 256);
    }

    #[test]
    fn the_schedule_numbers_files_and_waits_between_shots() {
        let mut shots = FrameShots {
            dir: PathBuf::from("/tmp/x"),
            every: Duration::from_secs(3600),
            next_at: Instant::now(),
            serial: 0,
        };
        assert_eq!(shots.due(), Some(PathBuf::from("/tmp/x/frame_001.png")));
        assert_eq!(shots.due(), None);
    }
}
