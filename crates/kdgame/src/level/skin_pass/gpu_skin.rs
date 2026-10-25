//! Скиннинг тел на видеокарте: статические вершины вида и общий буфер матриц кадра.
//!
//! # Формат привязки `.SKIN`
//!
//! Вершина несёт до пяти влияний (`SkinMesh::influences`): смещение в пространстве кости, вес и кость (по имени, один номер на кость меша). Это гладкий скиннинг, не «одна кость на вершину»: 26.4 % вершин корпуса имеют больше одной кости. Деформация — `позиция = Σ вес · (матрица_кости · смещение)`, затем мировая матрица тела (`поворот · позиция + место`).
//!
//! # Что где живёт
//!
//! * Один раз на вид и кусок ([`GpuSkinVertex`], `KindPiece::skin_vertices`): `uv`, влияния и номера костей. От позы тела не зависят, делятся всеми телами вида.
//! * Каждое обновление ([`FrameBuffer`]): один общий буфер `vec4`. На каждое рисуемое тело подряд три строки мировой матрицы (3x4) и по три строки на кость меша ([`Instance::fill_gpu_rows`]). Матрицу кости даёт тот же [`crate::model::pose::BonePose::matrix`], что и [`crate::model::pose::BonePose::transform_point`] на процессоре; кость, которой нет в позе, получает тождество (как `SkinMesh::deform`). Смешивание клипов (`blend_from`) остаётся на процессоре: на видеокарту уходят уже готовые матрицы смешанной позы.
//! * Начало данных тела — `first_instance` вызова рисования (`instance_index` в шейдере): без отдельной таблицы тел и без uniform на вызов.
//!
//! Предмет в руке — тот же путь: вершины его вида (одна кость, вес `1.0`), палитра тождеств и мировая матрица `objWorld ∘ boneMatrix` руки ([`HeldProp::gpu_rows`]).
//!
//! Мировые вершины на процессоре (тени, курсор, пули, взрывы) считаются по требованию из `last_pose` ([`Instance::world_pieces`]) и от этого пути не зависят. Откат на прежний скиннинг на процессоре — `KDR_CPU_SKIN=1` ([`gpu_skinning_requested`]) или [`SkinPass::set_gpu_skinning`].

use super::*;

/// Вершина вида для скиннинга на видеокарте; раскладка совпадает с `VertexInput` в `skin_gpu.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub(super) struct GpuSkinVertex {
    pub(super) uv: [f32; 2],
    /// Кости влияний `0..5`; шестой элемент — число влияний.
    pub(super) bones: [u16; 6],
    /// `xyz` — смещение в пространстве кости, `w` — вес; лишние влияния нулевые.
    pub(super) influences: [[f32; 4]; MAX_INFLUENCES],
}

/// Сколько влияний на вершину умеет раскладка (число слотов костей `.SKIN`).
pub(super) const MAX_INFLUENCES: usize = 5;

/// Атрибуты вершины видеокарты, [`GpuSkinVertex`] построчно.
pub(super) const GPU_VERTEX_ATTRIBUTES: [wgpu::VertexAttribute; 8] = wgpu::vertex_attr_array![
    0 => Float32x2,
    1 => Uint16x4,
    2 => Uint16x2,
    3 => Float32x4,
    4 => Float32x4,
    5 => Float32x4,
    6 => Float32x4,
    7 => Float32x4,
];

/// Вершины одного куска: статика из [`SkinMesh`], без позы.
pub(super) fn skin_vertices(mesh: &SkinMesh, piece_index: usize) -> Vec<GpuSkinVertex> {
    let piece = &mesh.pieces()[piece_index];
    (0..piece.uvs.len())
        .map(|vertex| {
            let mut out = GpuSkinVertex {
                uv: piece.uvs[vertex],
                ..GpuSkinVertex::default()
            };
            let influences = mesh.influences(piece_index, vertex);
            for (slot, influence) in influences.iter().take(MAX_INFLUENCES).enumerate() {
                out.bones[slot] = u16::try_from(influence.bone).unwrap_or(u16::MAX);
                out.influences[slot] = [
                    influence.offset.x,
                    influence.offset.y,
                    influence.offset.z,
                    influence.weight,
                ];
            }
            out.bones[MAX_INFLUENCES] = influences.len().min(MAX_INFLUENCES) as u16;
            out
        })
        .collect()
}

/// Строки `x, y, z` матрицы для `dot(строка, (p, 1))` шейдера: те же числа, что в `Mat4::transform_point3`.
pub(super) fn matrix_rows(matrix: &Mat4) -> [[f32; 4]; 3] {
    [
        [
            matrix.x_axis.x,
            matrix.y_axis.x,
            matrix.z_axis.x,
            matrix.w_axis.x,
        ],
        [
            matrix.x_axis.y,
            matrix.y_axis.y,
            matrix.z_axis.y,
            matrix.w_axis.y,
        ],
        [
            matrix.x_axis.z,
            matrix.y_axis.z,
            matrix.z_axis.z,
            matrix.w_axis.z,
        ],
    ]
}

const IDENTITY_ROWS: [[f32; 4]; 3] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
];

/// Сколько `vec4` занимает тело или предмет вида с `bones` костями: мировая матрица и палитра.
pub(super) fn rows_len(bones: usize) -> usize {
    3 + 3 * bones
}

impl Instance {
    /// Строки кадра тела: мировая матрица (`поворот · v + место`) и матрица на каждую кость меша по привязке и позе `pose`. Зовётся из параллельной части обновления, только для рисуемого тела.
    pub(super) fn fill_gpu_rows(&mut self, kind: &Kind, pose: &Pose) {
        let world = Mat4::from_rotation_translation(self.rotation, self.position);
        self.gpu_rows.clear();
        self.gpu_rows.extend(matrix_rows(&world));
        for pose_bone in self.binding.pose_index() {
            match pose_bone {
                Some(index) => self
                    .gpu_rows
                    .extend(matrix_rows(&pose.bone(*index).matrix())),
                None => self.gpu_rows.extend(IDENTITY_ROWS),
            }
        }
        debug_assert_eq!(self.gpu_rows.len(), rows_len(kind.mesh.bone_count()));
    }

    /// Кладёт строки тела и его предмета в общий буфер кадра и запоминает начала; не рисуемое тело начала теряет.
    pub(super) fn append_gpu_rows(&mut self, frame: &mut Vec<[f32; 4]>, kinds: &[Kind]) {
        self.gpu_base = None;
        if let Some(held) = self.held.as_mut() {
            held.gpu_base = None;
        }
        if self.gpu_rows.is_empty() {
            return;
        }
        self.gpu_base = u32::try_from(frame.len()).ok();
        frame.extend_from_slice(&self.gpu_rows);
        if let Some(held) = self.held.as_mut().filter(|held| held.visible) {
            if held.gpu_rows.is_empty() {
                return;
            }
            held.gpu_base = u32::try_from(frame.len()).ok();
            frame.extend_from_slice(&held.gpu_rows);
            debug_assert_eq!(
                held.gpu_rows.len(),
                rows_len(kinds[held.kind].mesh.bone_count())
            );
        }
    }
}

impl HeldProp {
    /// Строки кадра предмета: мировая матрица руки и тождественная палитра (вершины предмета уже в пространстве кости руки).
    pub(super) fn fill_gpu_rows(&mut self, world: &Mat4, bones: usize) {
        self.gpu_rows.clear();
        self.gpu_rows.extend(matrix_rows(world));
        for _ in 0..bones {
            self.gpu_rows.extend(IDENTITY_ROWS);
        }
    }
}

/// Общий буфер кадра ([`SkinPass::update`] заливает, [`SkinPass::draw_with_hidden`] читает).
pub(super) struct FrameBuffer {
    buffer: wgpu::Buffer,
    pub(super) bind_group: wgpu::BindGroup,
    /// Ёмкость буфера в `vec4`.
    capacity: usize,
    /// Данные текущего обновления; переиспользуется.
    pub(super) data: Vec<[f32; 4]>,
}

/// Начальная ёмкость буфера кадра, `vec4` (дальше растёт под сумму потребностей тел, [`SkinPass::reserve_frame`]).
const INITIAL_FRAME_CAPACITY: usize = 1024;

impl FrameBuffer {
    pub(super) fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        Self::with_capacity(device, layout, INITIAL_FRAME_CAPACITY)
    }

    fn with_capacity(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        capacity: usize,
    ) -> Self {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("skin frame matrices"),
            size: (capacity * std::mem::size_of::<[f32; 4]>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("skin frame bindings"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Self {
            buffer,
            bind_group,
            capacity,
            data: Vec::new(),
        }
    }

    /// Гарантирует ёмкость не меньше `needed` (`vec4`): рост удвоением, буфер и bind group пересоздаются.
    pub(super) fn reserve(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        needed: usize,
    ) {
        if needed <= self.capacity {
            return;
        }
        let capacity = needed.max(self.capacity * 2);
        let data = std::mem::take(&mut self.data);
        *self = Self::with_capacity(device, layout, capacity);
        self.data = data;
    }

    /// Заливает данные обновления одной записью.
    pub(super) fn flush(&self, queue: &wgpu::Queue) {
        if self.data.is_empty() {
            return;
        }
        debug_assert!(self.data.len() <= self.capacity, "буфер кадра мал");
        let count = self.data.len().min(self.capacity);
        queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.data[..count]));
    }
}

/// Просит ли окружение скиннинг на видеокарте: по умолчанию да, `KDR_CPU_SKIN=1` возвращает прежний на процессоре (сравнение, слабое железо или драйвер).
pub(super) fn gpu_skinning_requested() -> bool {
    !std::env::var_os("KDR_CPU_SKIN").is_some_and(|value| value != "0" && !value.is_empty())
}

impl KindPiece {
    /// Заливает статические вершины куска для скиннинга на видеокарте.
    pub(super) fn attach_skin_vertices(
        &mut self,
        device: &wgpu::Device,
        mesh: &SkinMesh,
        piece_index: usize,
    ) {
        let mut vertices = skin_vertices(mesh, piece_index);
        if vertices.is_empty() {
            // Пустой буфер вершин wgpu не принимает.
            vertices.push(GpuSkinVertex::default());
        }
        self.skin_vertices = Some(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("skin static vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
        );
    }
}

impl SkinPass {
    /// Рисует ли проход тела скиннингом на видеокарте (иначе вершины тел считает процессор).
    #[must_use]
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn gpu_skinning(&self) -> bool {
        self.skinning_on_gpu
    }

    /// Переключает скиннинг тел; `true` включится, только если проход собран с ресурсами видеокарты (без `KDR_CPU_SKIN=1` при сборке). Возвращает действующий режим. Вступает в силу со следующего [`Self::update`]: кадр до него рисует то, что насчитал прежний.
    #[cfg_attr(not(feature = "internals"), expect(dead_code, reason = "для тестов"))]
    pub fn set_gpu_skinning(&mut self, on: bool) -> bool {
        self.skinning_on_gpu = on && self.resources.gpu.is_some();
        self.skinning_on_gpu
    }

    /// Сколько `vec4` нужно буферу кадра, чтобы вместить всех тел и предметы в руках сразу.
    fn frame_need(&self) -> usize {
        self.instances
            .iter()
            .map(|instance| {
                rows_len(self.kinds[instance.kind].mesh.bone_count())
                    + instance
                        .held
                        .as_ref()
                        .map_or(0, |held| rows_len(self.kinds[held.kind].mesh.bone_count()))
            })
            .sum()
    }

    /// Расширяет буфер кадра под нынешний состав тел (после сборки, смены облика и предмета в руке); `update` устройства не получает, поэтому ёмкость берётся заранее с запасом на «все тела рисуются».
    pub(super) fn reserve_frame(&mut self, device: &wgpu::Device) {
        let need = self.frame_need();
        if let (Some(gpu), Some(frame)) = (self.resources.gpu.as_ref(), self.frame.as_mut()) {
            frame.reserve(device, &gpu.frame_layout, need);
        }
    }

    /// Рисование тел скиннингом на видеокарте: один вызов на кусок, начало данных тела — `first_instance`.
    pub(super) fn draw_skinned<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
        hidden: Option<usize>,
        unseen: &std::collections::HashSet<usize>,
    ) {
        let Some(frame) = self.frame.as_ref() else {
            return;
        };
        pass.set_bind_group(0, camera_bind_group, &[]);
        pass.set_bind_group(2, &frame.bind_group, &[]);
        for (index, instance) in self.instances.iter().enumerate() {
            if hidden == Some(index) || unseen.contains(&index) {
                continue;
            }
            let Some(base) = instance.gpu_base else {
                continue;
            };
            self.draw_skinned_pieces(pass, &self.kinds[instance.kind], base);
            if let Some(held) = instance.held.as_ref().filter(|held| held.visible) {
                if let Some(base) = held.gpu_base {
                    self.draw_skinned_pieces(pass, &self.kinds[held.kind], base);
                }
            }
        }
        // Лежащие предметы остаются на вершинах процессора (статичны, пересобираются только на изменение списка): их конвейер другой, группа 2 им не нужна.
        self.draw_scattered(pass);
    }

    fn draw_skinned_pieces<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        kind: &'pass Kind,
        base: u32,
    ) {
        for kind_piece in &kind.pieces {
            let (Some(pipeline), Some(vertices)) = (
                self.gpu_pipelines.get(&kind_piece.pipeline_key),
                kind_piece.skin_vertices.as_ref(),
            ) else {
                continue;
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(1, &kind_piece.bind_group, &[]);
            pass.set_vertex_buffer(0, vertices.slice(..));
            pass.set_index_buffer(kind_piece.index.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..kind_piece.index_count, 0, base..base + 1);
        }
    }
}

/// Конвейерная часть видеокарты: модуль шейдера, раскладка группы 2 и раскладка конвейера.
pub(super) struct GpuSkinResources {
    pub(super) shader: Arc<wgpu::ShaderModule>,
    pub(super) frame_layout: Arc<wgpu::BindGroupLayout>,
    pub(super) pipeline_layout: Arc<wgpu::PipelineLayout>,
}

/// Строит конвейер скиннинга на видеокарте.
pub(super) fn build_gpu_pipeline(
    device: &wgpu::Device,
    gpu: &GpuSkinResources,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> Arc<wgpu::RenderPipeline> {
    crate::level::gpu::overlay_pipeline(
        device,
        "skin gpu pipeline",
        &gpu.shader,
        &gpu.pipeline_layout,
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GpuSkinVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &GPU_VERTEX_ATTRIBUTES,
        },
        color_format,
        depth_format,
        blend,
        true,
    )
}
