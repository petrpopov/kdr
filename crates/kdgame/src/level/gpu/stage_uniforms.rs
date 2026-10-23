//! Общие буферы uniform стадий уровня: вместо одного `wgpu::Buffer` на стадию — куски фиксированного размера, где у каждой стадии своя ячейка со смещением, выровненным под `min_uniform_buffer_offset_alignment`.
//!
//! Зачем: каждый `queue.write_buffer` на Metal создаёт и тут же уничтожает временный буфер (`IOGPUResourceCreate`), а покадровая перезапись uniform шла по вызову на стадию (небо, анимированные стадии, оверрайды матриц дверей). Теперь запись идёт в CPU-зеркало, сравнивается с тем, что уже лежит на видеокарте, и за кадр уходит одной заливкой на кусок ([`StageUniforms::flush`]) и только по изменившемуся диапазону.
//!
//! Куски никогда не пересоздаются и не растут: bind group стадии держит `(буфер, смещение, размер)`, а перевыпущенный буфер сделал бы её недействительной. Ячейка освобождается, когда стадия (`GpuStageDraw`) уничтожается пересборкой уровня ([`UniformSlot`]).

use super::DrawUniform;
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};

/// Ячеек в одном куске.
const SLOTS_PER_CHUNK: u32 = 256;

#[derive(Clone, Copy)]
struct SlotId {
    chunk: u32,
    index: u32,
}

type FreeList = Arc<Mutex<Vec<SlotId>>>;

/// Ячейка стадии; возвращается в общий список свободных при уничтожении.
pub(super) struct UniformSlot {
    id: SlotId,
    free: FreeList,
}

impl Drop for UniformSlot {
    fn drop(&mut self) {
        if let Ok(mut free) = self.free.lock() {
            free.push(self.id);
        }
    }
}

struct Chunk {
    buffer: wgpu::Buffer,
    /// Зеркало содержимого буфера на видеокарте (с учётом ещё не залитых записей).
    cpu: Vec<u8>,
    /// Байтовый диапазон, изменённый с прошлого [`StageUniforms::flush`].
    dirty: Option<(usize, usize)>,
}

pub(super) struct StageUniforms {
    chunks: Vec<Chunk>,
    free: FreeList,
    /// Размер ячейки: `DrawUniform`, добитый до выравнивания смещений uniform-буфера.
    stride: usize,
    /// Сколько ячеек уже выдано подряд (дальше — только из списка свободных или новый кусок).
    bumped: u32,
}

impl StageUniforms {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let alignment = device.limits().min_uniform_buffer_offset_alignment.max(1) as usize;
        let size = std::mem::size_of::<DrawUniform>();
        Self {
            chunks: Vec::new(),
            free: Arc::new(Mutex::new(Vec::new())),
            stride: size.div_ceil(alignment) * alignment,
            bumped: 0,
        }
    }

    /// Выдаёт ячейку и кладёт в неё `value` (на видеокарту уйдёт при ближайшем [`Self::flush`]).
    pub(super) fn alloc(&mut self, device: &wgpu::Device, value: &DrawUniform) -> UniformSlot {
        let recycled = self.free.lock().ok().and_then(|mut free| free.pop());
        let id = recycled.unwrap_or_else(|| {
            let chunk = self.bumped / SLOTS_PER_CHUNK;
            let index = self.bumped % SLOTS_PER_CHUNK;
            self.bumped += 1;
            if chunk as usize == self.chunks.len() {
                let size = self.stride * SLOTS_PER_CHUNK as usize;
                self.chunks.push(Chunk {
                    buffer: device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("level stage transforms"),
                        size: size as u64,
                        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    }),
                    cpu: vec![0; size],
                    dirty: None,
                });
            }
            SlotId { chunk, index }
        });
        let slot = UniformSlot {
            id,
            free: Arc::clone(&self.free),
        };
        // Ячейка из списка свободных хранит чужое значение: запись заменит его, а «без изменений» значит, что зеркало (после `flush` и видеокарта) уже держит то же.
        self.write(&slot, value);
        slot
    }

    /// Привязка ячейки для bind group стадии.
    pub(super) fn binding(&self, slot: &UniformSlot) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: &self.chunks[slot.id.chunk as usize].buffer,
            offset: (slot.id.index as usize * self.stride) as u64,
            size: NonZeroU64::new(std::mem::size_of::<DrawUniform>() as u64),
        })
    }

    /// Пишет значение в зеркало; без изменений относительно уже лежащего — ничего не помечает.
    pub(super) fn write(&mut self, slot: &UniformSlot, value: &DrawUniform) {
        let bytes = bytemuck::bytes_of(value);
        let start = slot.id.index as usize * self.stride;
        let chunk = &mut self.chunks[slot.id.chunk as usize];
        let target = &mut chunk.cpu[start..start + bytes.len()];
        if target == bytes {
            return;
        }
        target.copy_from_slice(bytes);
        let end = start + bytes.len();
        chunk.dirty = Some(match chunk.dirty {
            Some((low, high)) => (low.min(start), high.max(end)),
            None => (start, end),
        });
    }

    /// Заливает изменённые диапазоны: не больше одного `write_buffer` на кусок.
    pub(super) fn flush(&mut self, queue: &wgpu::Queue) {
        for chunk in &mut self.chunks {
            if let Some((low, high)) = chunk.dirty.take() {
                queue.write_buffer(&chunk.buffer, low as u64, &chunk.cpu[low..high]);
            }
        }
    }
}
