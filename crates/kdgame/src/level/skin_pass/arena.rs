//! Один общий вершинный буфер на всё население прохода: вместо отдельного `wgpu::Buffer` на каждый кусок каждого тела (и по `queue.write_buffer` на кусок в каждом кадре) у куска теперь диапазон в [`VertexArena`], а за кадр на видеокарту уходит одна заливка ([`VertexArena::flush`]).
//!
//! Зачем: `write_buffer` на Metal создаёт и уничтожает временный буфер на каждый вызов; сотни кусков в кадре давали десятки процентов времени главного потока.
//!
//! Буфер растёт удвоением, когда не хватает места: зеркало на CPU держит всё содержимое, поэтому новый буфер заливается целиком, а рисование всегда берёт `arena.buffer` заново (диапазон куска — смещение, не ссылка). Диапазон освобождается, когда кусок уничтожается ([`ArenaRange`]) и переиспользуется куском того же размера.

use super::SkinVertex;
use std::sync::{Arc, Mutex};

/// Начальный размер буфера в вершинах (растёт удвоением).
const INITIAL_CAPACITY: usize = 1 << 16;

type FreeList = Arc<Mutex<Vec<(u32, u32)>>>;

/// Диапазон вершин куска в [`VertexArena`]; возвращается в список свободных при уничтожении.
pub(super) struct ArenaRange {
    offset: u32,
    len: u32,
    free: FreeList,
}

impl Drop for ArenaRange {
    fn drop(&mut self) {
        if let Ok(mut free) = self.free.lock() {
            free.push((self.offset, self.len));
        }
    }
}

pub(super) struct VertexArena {
    buffer: wgpu::Buffer,
    /// Содержимое буфера на видеокарте с учётом ещё не залитых записей.
    cpu: Vec<SkinVertex>,
    /// Сколько вершин уже выдано подряд (дальше — из списка свободных или рост).
    bumped: usize,
    free: FreeList,
    /// Диапазон вершин, изменённый с прошлого [`Self::flush`].
    dirty: Option<(usize, usize)>,
    /// Буфер пересоздан и пуст: на видеокарту нужно залить всё выданное.
    full_upload: bool,
}

fn create_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("skin population vertices"),
        size: (capacity * std::mem::size_of::<SkinVertex>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl VertexArena {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        Self {
            buffer: create_buffer(device, INITIAL_CAPACITY),
            cpu: vec![SkinVertex::default(); INITIAL_CAPACITY],
            bumped: 0,
            free: Arc::new(Mutex::new(Vec::new())),
            dirty: None,
            full_upload: false,
        }
    }

    fn mark(&mut self, low: usize, high: usize) {
        self.dirty = Some(match self.dirty {
            Some((old_low, old_high)) => (old_low.min(low), old_high.max(high)),
            None => (low, high),
        });
    }

    /// Выдаёт диапазон на `len` вершин (минимум одна), обнулённый — как раньше нулями заливался собственный буфер куска.
    pub(super) fn alloc(&mut self, device: &wgpu::Device, len: usize) -> ArenaRange {
        let len = len.max(1);
        let recycled = self.free.lock().ok().and_then(|mut free| {
            let at = free.iter().position(|&(_, size)| size as usize == len)?;
            Some(free.swap_remove(at))
        });
        let offset = if let Some((offset, _)) = recycled {
            offset as usize
        } else {
            let offset = self.bumped;
            let needed = offset + len;
            if needed > self.cpu.len() {
                let capacity = needed.max(self.cpu.len() * 2);
                self.cpu.resize(capacity, SkinVertex::default());
                self.buffer = create_buffer(device, capacity);
                self.full_upload = true;
            }
            self.bumped = needed;
            offset
        };
        self.cpu[offset..offset + len].fill(SkinVertex::default());
        self.mark(offset, offset + len);
        ArenaRange {
            offset: u32::try_from(offset).unwrap_or(u32::MAX),
            len: u32::try_from(len).unwrap_or(u32::MAX),
            free: Arc::clone(&self.free),
        }
    }

    /// Кладёт вершины куска в зеркало (на видеокарту уйдут при ближайшем [`Self::flush`]); лишнее сверх диапазона отбрасывается.
    pub(super) fn store(&mut self, range: &ArenaRange, vertices: &[SkinVertex]) {
        let start = range.offset as usize;
        let count = vertices.len().min(range.len as usize);
        let target = &mut self.cpu[start..start + count];
        if target == &vertices[..count] {
            return;
        }
        target.copy_from_slice(&vertices[..count]);
        self.mark(start, start + count);
    }

    /// Срез буфера под вершины куска для `set_vertex_buffer`.
    pub(super) fn slice(&self, range: &ArenaRange) -> wgpu::BufferSlice<'_> {
        let size = std::mem::size_of::<SkinVertex>() as u64;
        self.buffer.slice(
            u64::from(range.offset) * size..(u64::from(range.offset) + u64::from(range.len)) * size,
        )
    }

    /// Одна заливка изменённого диапазона (или всего выданного после роста буфера).
    pub(super) fn flush(&mut self, queue: &wgpu::Queue) {
        let range = if std::mem::take(&mut self.full_upload) {
            self.dirty = None;
            Some((0, self.bumped))
        } else {
            self.dirty.take()
        };
        if let Some((low, high)) = range.filter(|(low, high)| high > low) {
            let size = std::mem::size_of::<SkinVertex>() as u64;
            queue.write_buffer(
                &self.buffer,
                low as u64 * size,
                bytemuck::cast_slice(&self.cpu[low..high]),
            );
        }
    }
}
