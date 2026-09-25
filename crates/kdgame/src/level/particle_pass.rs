//! The GPU side of particle sprites: one dynamic vertex buffer, one pipeline and one draw call per
//! material.
//!
//! Structurally this is [`super::halo_pass`] with two differences, both forced by the data:
//!
//! * **The simulation lives here.** A [`super::gpu::PreparedLevel`] is an immutable snapshot shared
//!   between frames, so the pass clones the level's systems at create time and owns them from then
//!   on: every frame it calls [`ParticleSystem::update`] and then [`ParticleSystem::sprites`].
//!   Skipping the `update` is not a small error -- `FlySystem::sprites` takes no time argument at
//!   all, so its fireflies would hang motionless in mid-air.
//! * **There is no single material.** The five shipped systems name five different materials with
//!   three different blends and, for `smoke`, an alpha test, so the pass groups its systems by
//!   material and draws one group at a time.
//!
//! All the arithmetic lives in [`super::particles`], which knows nothing about wgpu; this module
//! only turns its output into billboards and moves them into a buffer.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use super::assets::DecodedTexture;
use super::particles::{ParticleSprite, ParticleSystem, SpriteOrientation, SPRITE_SCALE};

/// Vertices per particle: two triangles, unindexed, exactly as the original builds them.
const VERTICES_PER_SPRITE: usize = 6;

/// One vertex of a particle quad. Position is already in world space.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct ParticleVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

/// Matches `particles.wgsl`'s `MaterialUniform`: `x` is the alpha-test threshold, the rest is
/// padding to the 16-byte uniform minimum.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct MaterialUniform {
    alpha_ref: [f32; 4],
}

/// The six vertices of one sprite's quad, in the original's own order.
///
/// All four particle classes build it identically -- recon `0x4D7860` (`FireEffect`), `0x4D6690`
/// (`SmokeEffect`), `0x4D6240` (`HeavySmokeEffect`) and `0x4D5F40` (`FlyEffect`) each take the
/// camera's right and up axes, scale them by the particle's size and the engine-wide
/// [`SPRITE_SCALE`], and write two triangles straight into the vertex buffer with no index buffer.
///
/// ⭐ KDR-48 (декали `MarkEffect`): спрайт с ориентацией [`SpriteOrientation::GroundFlat`] строит
/// базис из ПЛОСКОСТИ ЗЕМЛИ (`right = +X`, `up = +Y`) — декаль лежит на земле, а не стоит
/// билбордом. wgsl при этом не меняется вовсе: квад и там и там приходит готовыми мировыми
/// вершинами.
///
/// ⭐ Тело рендера `LineEffect` ПРОЧИТАНО (`sub_4DE0F0`, слот 2 vtable `0x68B41C`): квад
/// [`SpriteOrientation::Segment`] — трапеция: длинная сторона ВДОЛЬ оси штриха
/// (`axis * length/2`), поперечина — `normalize(cross(axis, МИРОВОЙ up))` с ПОЛУширинами
/// концов (`width_first` у ГОЛОВЫ, `width_second` у хвоста; полная ширина = 2W). У оригинала
/// поперечина = `cross(dir, up)` при up из ОБЪЕКТА эффекта (`this+8` → float[24..26]);
/// объектный up не идентифицирован, принят мировой `(0, 1, 0)` по вырожденности — при нём
/// поперечина строго горизонтальна, лента стоит вертикально вдоль трассы и камеру квад не
/// читает вовсе (прежний «цилиндрический билборд» по `view_dir` снят). UV приклеены к
/// штриху (`sub_4DEB20`): ГОЛОВА u=0, хвост u=1 — текстура летит вместе с ним. Камерный
/// [`SPRITE_SCALE`] к ширине не применяется — `Width*` — мировые колонки данных `sub_4DCBD0`.
///
/// The colour goes into every one of the six vertices because that is what the materials read:
/// `rgbGen vertex` / `alphaGen vertex` is genuine per-vertex colour here, unlike level geometry
/// where this port renders those directives as identity.
#[must_use]
pub fn sprite_vertices(
    sprite: &ParticleSprite,
    right: [f32; 3],
    up: [f32; 3],
) -> [ParticleVertex; VERTICES_PER_SPRITE] {
    let center = sprite.position;
    let [u0, v0, u1, v1] = sprite.uv;
    let vertex = |position, uv| ParticleVertex {
        position,
        uv,
        color: sprite.color,
    };
    // Две оси квада, УЖЕ в полуразмерах: длинная `r` и поперечная `u` в мировых единицах.
    let (r, u) = match sprite.orientation {
        // ⭐ Глазная доводка 10.09: ДЕКАЛЬ (GroundFlat) не умножается на камерный множитель --
        // её `Radius` из данных уже мировые единицы (blackmark Radius=1.0 ≈ гекс). Умножение
        // раздувало след взрыва до 4+ клеток «чёрными ромбами».
        SpriteOrientation::GroundFlat => (
            scaled([1.0, 0.0, 0.0], sprite.size),
            scaled([0.0, 1.0, 0.0], sprite.size),
        ),
        // Штрих трассера: трапеция по мировому up (см. доку функции). Отдельная ветвь —
        // у неё ПОЛУширины РАЗНЫЕ на концах, общий парный базис (r, u) не подходит.
        SpriteOrientation::Segment {
            axis,
            length,
            width_first,
            width_second,
        } => {
            let axis = normalized(axis);
            // Поперечина = cross(axis, МИРОВОЙ up) — оригинал берёт up объекта эффекта
            // (`sub_4DE0F0`), не камеру.
            let mut side = cross(axis, WORLD_UP);
            let side_len = (side[0] * side[0] + side[1] * side[1] + side[2] * side[2]).sqrt();
            if side_len <= 1e-6 {
                // Вырождение `axis ∥ up` (вертикальный выстрел): у оригинала квад честно
                // схлопывается в линию (perp = 0, все 4 вершины на оси). Порт пустоту не
                // рисует — фолбэк-поперечина от +X (горизонталь), расхождение записано
                // в `oracle/KNOWN_DIVERGENCES.md`.
                side = cross(axis, [1.0, 0.0, 0.0]);
            }
            let side = normalized(side);
            let long = scaled(axis, 0.5 * length);
            let corner = |end: f32, across: f32| {
                // ПОЛУширина конца: у головы width_first, у хвоста width_second.
                let half = if end > 0.0 { width_first } else { width_second };
                [
                    center[0] + long[0] * end + side[0] * across * half,
                    center[1] + long[1] * end + side[1] * across * half,
                    center[2] + long[2] * end + side[2] * across * half,
                ]
            };
            // UV приклеены к штриху (`sub_4DEB20`): вдоль — ГОЛОВА 0, ХВОСТ 1 (текстура
            // летит вместе с ним, прежнее зеркальное отображение снято), поперёк — на весь
            // квад.
            let uv_of = |end: f32, across: f32| {
                [
                    u0 + (u1 - u0) * (1.0 - end) * 0.5,
                    v0 + (v1 - v0) * (1.0 - across) * 0.5,
                ]
            };
            return [
                vertex(corner(-1.0, 1.0), uv_of(-1.0, 1.0)),
                vertex(corner(1.0, 1.0), uv_of(1.0, 1.0)),
                vertex(corner(1.0, -1.0), uv_of(1.0, -1.0)),
                vertex(corner(-1.0, 1.0), uv_of(-1.0, 1.0)),
                vertex(corner(1.0, -1.0), uv_of(1.0, -1.0)),
                vertex(corner(-1.0, -1.0), uv_of(-1.0, -1.0)),
            ];
        }
        SpriteOrientation::Billboard => {
            let extent = sprite.size * SPRITE_SCALE;
            (scaled(right, extent), scaled(up, extent))
        }
        // ⭐ W3.7: плоский диск ⟂ траектории (`TailCircleEffect`, слот 11 `sub_4E58D0`):
        // базис мировой `cross(axis, X)` (фолбэк `cross(axis, мировой up)` при вырождении)
        // и его ортогональ; размер -- СЫРОЙ размер пыха, БЕЗ камерного множителя (как у
        // декалей): оригинал множит `side` только на размер затяжки.
        SpriteOrientation::Disc { axis } => {
            let axis = normalized(axis);
            let mut side = cross(axis, [1.0, 0.0, 0.0]);
            if side[0] * side[0] + side[1] * side[1] + side[2] * side[2] <= 1e-6 {
                side = cross(axis, WORLD_UP);
            }
            let side = normalized(side);
            let other = normalized(cross(axis, side));
            (scaled(side, sprite.size), scaled(other, sprite.size))
        }
    };
    let corner = |sr: f32, su: f32| {
        [
            center[0] + r[0] * sr + u[0] * su,
            center[1] + r[1] * sr + u[1] * su,
            center[2] + r[2] * sr + u[2] * su,
        ]
    };
    [
        vertex(corner(-1.0, 1.0), [u0, v0]),
        vertex(corner(1.0, 1.0), [u1, v0]),
        vertex(corner(1.0, -1.0), [u1, v1]),
        vertex(corner(-1.0, 1.0), [u0, v0]),
        vertex(corner(1.0, -1.0), [u1, v1]),
        vertex(corner(-1.0, -1.0), [u0, v1]),
    ]
}

/// Мировой вертикальный up — опорная ось поперечины трассера (`sub_4DE0F0` читает up
/// объекта эффекта `this+8`; объектный up не идентифицирован, принят мировой).
const WORLD_UP: [f32; 3] = [0.0, 1.0, 0.0];

/// Векторное произведение — локальный хелпер: у прохода частиц векторной математики не было,
/// тянуть зависимость ради одного векторного произведения излишне.
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Растянуть вектор на скаляр (полуоси квада).
fn scaled(v: [f32; 3], k: f32) -> [f32; 3] {
    [v[0] * k, v[1] * k, v[2] * k]
}

/// Нормировка с защитным фолбэком: нулевой (или вырожденный) вектор даёт `+X`, а не NaN —
/// проход не должен паниковать и не должен рисовать вырожденные вершины.
fn normalized(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// One placed system as the pass runs it: the pass's own mutable clone of the prepared level's
/// system, plus the index of the material it draws with.
#[derive(Clone, Debug)]
pub struct ParticleSimulation {
    pub system: ParticleSystem,
    pub material: usize,
}

/// One material the pass builds a pipeline for, already reduced to GPU terms by the caller so this
/// module never has to know how `blendfunc` is spelled in a `.shader` file.
pub struct ParticleMaterialSetup<'a> {
    /// Only used to label the GPU objects, which is what makes a validation message name the
    /// material a human can look up.
    pub name: &'a str,
    /// The sprite atlas, already decoded to RGBA8.
    pub texture: &'a DecodedTexture,
    /// From the material's own `blendfunc`, resolved through the same `blend_state` the level's
    /// stage pipelines use -- `fire` is `src_alpha one`, `fire_fly` is `add`, the smokes are an
    /// ordinary `blend`.
    pub blend: Option<wgpu::BlendState>,
    /// `alphaFunc`'s threshold in "keep when `alpha > threshold`" form; only `smoke` ships one.
    pub alpha_test: Option<f32>,
}

/// The GPU-side settings a [`ParticlePass`] is built with.
pub struct ParticlePassSetup<'a> {
    pub camera_layout: &'a wgpu::BindGroupLayout,
    pub color_format: wgpu::TextureFormat,
    pub depth_format: wgpu::TextureFormat,
    pub materials: &'a [ParticleMaterialSetup<'a>],
    /// Sprites per material this pass reserves buffer space for ON TOP of its own systems' fixed
    /// particle counts — the pool the EVENT effects (`level/effects.rs`) draw out of.
    ///
    /// **This is the whole answer to "a static pass cannot draw a dynamic effect".** A shot or an
    /// explosion is a system born and killed inside a frame, while every buffer here is sized once
    /// in [`ParticlePass::create`]; rather than grow a buffer mid-frame, the pass reserves a fixed
    /// slice per material and [`ParticlePass::set_event_sprites`] fills it. Since TD-E03 the live
    /// list on the producing side has NO bound (the original's tree has none either), so a full
    /// pool clips the NEWCOMER's sprites for this frame only — logic time of hits and fire never
    /// depends on graphics. `0` keeps the pass exactly as static as it was.
    pub dynamic_reserve: usize,
}

/// Everything needed to draw the systems that share one material.
struct MaterialGroup {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    vertex: wgpu::Buffer,
    /// CPU-side staging, reused across frames so a frame allocates nothing.
    vertices: Vec<ParticleVertex>,
    /// Vertices the buffer was sized for. Particle counts are fixed for a system's whole life (a
    /// dead particle is reborn in place rather than removed), so this is never exceeded in
    /// practice; the write path clamps to it anyway rather than trusting that.
    capacity: usize,
    /// How many vertices the last [`ParticlePass::update`] produced for this material.
    live_vertices: usize,
    /// ...and how many of those came from event effects rather than placed systems.
    event_vertices: usize,
}

/// Everything needed to draw one level's particles.
pub struct ParticlePass {
    /// Parallel to the materials the pass was created with, so a system's `material` index selects
    /// its group directly.
    groups: Vec<MaterialGroup>,
    systems: Vec<ParticleSimulation>,
    /// This frame's EVENT-effect sprites per material index, set from outside by
    /// [`Self::set_event_sprites`] and consumed by [`Self::update`]. Kept rather than uploaded on
    /// the spot because this type never sees a `queue` outside `update`, the same "caller sets,
    /// render uploads" contract every other mutable pass in this renderer follows.
    pending_events: Vec<(usize, Vec<ParticleSprite>)>,
}

impl ParticlePass {
    /// Builds the pass for a level's particle systems.
    ///
    /// Depth is tested but never written: these are blended sprites, and one that wrote depth would
    /// punch a hole in everything drawn after it. The halo pass does the same.
    pub fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        setup: ParticlePassSetup<'_>,
        systems: Vec<ParticleSimulation>,
    ) -> Self {
        let ParticlePassSetup {
            camera_layout,
            color_format,
            depth_format,
            materials,
            dynamic_reserve,
        } = setup;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("particle shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("particles.wgsl").into()),
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particle material layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        // `clampmap`, not `map`: every particle material addresses its texture clamped, and here it
        // is load-bearing rather than cosmetic -- the sprite textures are 2x2 atlases and a
        // particle samples one quadrant of one, so repeat addressing would bleed the opposite
        // quadrant into the quad's edge texels.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("particle sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("particle pipeline layout"),
            bind_group_layouts: &[camera_layout, &material_layout],
            push_constant_ranges: &[],
        });
        let groups = materials
            .iter()
            .enumerate()
            .map(|(index, material)| {
                let capacity = systems
                    .iter()
                    .filter(|simulation| simulation.material == index)
                    .map(|simulation| simulation.system.particle_count() * VERTICES_PER_SPRITE)
                    .sum::<usize>()
                    + dynamic_reserve * VERTICES_PER_SPRITE;
                MaterialGroup::create(
                    device,
                    queue,
                    &shader,
                    &pipeline_layout,
                    &material_layout,
                    &sampler,
                    MaterialGroupSetup {
                        material,
                        color_format,
                        depth_format,
                        capacity,
                    },
                )
            })
            .collect();
        Self {
            groups,
            systems,
            pending_events: Vec::new(),
        }
    }

    /// Records this frame's EVENT-effect sprites (`level::effects::EffectManager::sprites_by_material`),
    /// already grouped by material INDEX into the list this pass was created with.
    ///
    /// Replaces whatever the previous call left: an event effect that stopped simply stops
    /// appearing here, which is what makes a manager that owns the lifetimes and a pass that owns
    /// the buffers agree without either of them holding the other's state. A group index the pass
    /// does not have is dropped by [`Self::update`] rather than panicked on, the same way an
    /// out-of-range static system's is.
    pub fn set_event_sprites(&mut self, sprites: Vec<(usize, Vec<ParticleSprite>)>) {
        self.pending_events = sprites;
    }

    /// How many sprites the last [`Self::update`] drew that came from event effects rather than
    /// from the level's own placements. Diagnostic and test seam: this is the number that says a
    /// shot or an explosion actually reached the screen.
    #[must_use]
    pub fn event_sprites(&self) -> usize {
        self.groups
            .iter()
            .map(|group| group.event_vertices)
            .sum::<usize>()
            / VERTICES_PER_SPRITE
    }

    /// How many systems this level placed.
    #[must_use]
    pub fn len(&self) -> usize {
        self.systems.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.systems.is_empty()
    }

    /// How many sprites the last [`Self::update`] wrote. Diagnostic: this is what tells a test that
    /// the simulations are still producing particles rather than having quietly emptied themselves.
    #[must_use]
    pub fn drawn_sprites(&self) -> usize {
        self.groups
            .iter()
            .map(|group| group.live_vertices / VERTICES_PER_SPRITE)
            .sum()
    }

    /// Advances every system to `now`, rebuilds its billboards for the current camera and uploads
    /// them.
    ///
    /// **Nothing here is sorted, and that is deliberate.** The original fills its vertex buffer in
    /// particle index order (`0x4D7860` writes at `index * 6`) and draws its systems in the order
    /// the level placed them; there is no depth sort within a system and none between systems. For
    /// `fire` and `fire_fly` the blend is additive and therefore commutative, so order provably
    /// cannot matter; for the smokes it is an ordinary alpha blend and the original simply does not
    /// care. Adding a sort would look different from the game.
    ///
    /// The one ordering difference from the original is grouping, not sorting: systems sharing a
    /// material are drawn together rather than strictly interleaved in placement order. Placement
    /// order is preserved WITHIN a material, so the difference can only show where two systems of
    /// DIFFERENT materials overlap on screen and at least one is alpha-blended -- i.e. only around
    /// the corpus's five `heavy_smoke`/`vapour`/`smoke` placements (of 11 in all). It is accepted because the
    /// alternative is a pipeline switch and a draw call per placement, to reproduce an order the
    /// original never chose deliberately either.
    pub fn update(&mut self, queue: &wgpu::Queue, right: [f32; 3], up: [f32; 3], now: f32) {
        for group in &mut self.groups {
            group.vertices.clear();
        }
        for simulation in &mut self.systems {
            // `update` then `sprites`: the two halves are separate in the original too, and
            // skipping the first would freeze `FlySystem` outright -- its `sprites` takes no time
            // argument, so its whole animation lives in the update.
            simulation.system.update(now);
            let Some(group) = self.groups.get_mut(simulation.material) else {
                // Unreachable for a validated level (`PreparedLevel::validate` rejects an
                // out-of-range material index); skipped rather than panicked on because this crate
                // stays panic-free on data paths.
                continue;
            };
            for sprite in simulation.system.sprites(now) {
                if group.vertices.len() + VERTICES_PER_SPRITE > group.capacity {
                    break;
                }
                group.vertices.extend(sprite_vertices(&sprite, right, up));
            }
        }
        for group in &mut self.groups {
            group.event_vertices = 0;
        }
        // The event effects go in AFTER the level's own systems, so a full buffer clips the
        // newcomer rather than the placement that was already on screen -- and within a material
        // they keep the manager's own order, which is the order the effects were born in.
        for (material, sprites) in &self.pending_events {
            let Some(group) = self.groups.get_mut(*material) else {
                continue;
            };
            for sprite in sprites {
                if group.vertices.len() + VERTICES_PER_SPRITE > group.capacity {
                    break;
                }
                group.vertices.extend(sprite_vertices(sprite, right, up));
                group.event_vertices += VERTICES_PER_SPRITE;
            }
        }
        for group in &mut self.groups {
            group.live_vertices = group.vertices.len();
            if group.live_vertices > 0 {
                queue.write_buffer(&group.vertex, 0, bytemuck::cast_slice(&group.vertices));
            }
        }
    }

    /// Draws whatever the last [`Self::update`] produced, one draw call per material.
    pub fn draw<'pass>(
        &'pass self,
        pass: &mut wgpu::RenderPass<'pass>,
        camera_bind_group: &'pass wgpu::BindGroup,
    ) {
        for group in &self.groups {
            if group.live_vertices == 0 {
                continue;
            }
            pass.set_pipeline(&group.pipeline);
            pass.set_bind_group(0, camera_bind_group, &[]);
            pass.set_bind_group(1, &group.bind_group, &[]);
            let bytes = (group.live_vertices * std::mem::size_of::<ParticleVertex>())
                as wgpu::BufferAddress;
            pass.set_vertex_buffer(0, group.vertex.slice(..bytes));
            pass.draw(0..group.live_vertices as u32, 0..1);
        }
    }
}

/// The per-material half of [`ParticlePass::create`]'s arguments, grouped so the constructor below
/// keeps a readable signature.
struct MaterialGroupSetup<'a> {
    material: &'a ParticleMaterialSetup<'a>,
    color_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    capacity: usize,
}

impl MaterialGroup {
    fn create(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        shader: &wgpu::ShaderModule,
        pipeline_layout: &wgpu::PipelineLayout,
        material_layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        setup: MaterialGroupSetup<'_>,
    ) -> Self {
        let MaterialGroupSetup {
            material,
            color_format,
            depth_format,
            capacity,
        } = setup;
        let texture = material.texture;
        let gpu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&format!("particle sprite {}", material.name)),
            size: wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            // Gamma-encoded bytes kept raw, matching every other texture in this renderer.
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &gpu_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &texture.rgba,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(texture.width * 4),
                rows_per_image: Some(texture.height),
            },
            wgpu::Extent3d {
                width: texture.width,
                height: texture.height,
                depth_or_array_layers: 1,
            },
        );
        let view = gpu_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("particle material {}", material.name)),
            contents: bytemuck::bytes_of(&MaterialUniform {
                // `-1.0` disables the test, the same convention `base_texture.wgsl` uses.
                alpha_ref: [material.alpha_test.unwrap_or(-1.0), 0.0, 0.0, 0.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("particle bindings {}", material.name)),
            layout: material_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(&format!("particle pipeline {}", material.name)),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: "vs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ParticleVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3,
                        1 => Float32x2,
                        2 => Float32x4,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: "fs_main",
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: material.blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                // A camera-facing quad has no meaningful winding to cull by.
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let vertex = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("particle vertices {}", material.name)),
            contents: bytemuck::cast_slice(&vec![ParticleVertex::default(); capacity.max(1)]),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        Self {
            pipeline,
            bind_group,
            vertex,
            vertices: Vec::with_capacity(capacity),
            capacity,
            live_vertices: 0,
            event_vertices: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sprite() -> ParticleSprite {
        ParticleSprite {
            position: [10.0, 20.0, 30.0],
            size: 0.5,
            color: [0.25, 0.5, 0.75, 0.125],
            uv: [0.0, 0.5, 0.5, 1.0],
            orientation: SpriteOrientation::Billboard,
        }
    }

    /// The quad is two triangles over the camera's own axes, with the half-edges the original
    /// scales by: `size * SPRITE_SCALE` along each.
    #[test]
    fn a_sprite_becomes_six_vertices_on_the_camera_axes() {
        let vertices = sprite_vertices(&sprite(), [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let extent = 0.5 * SPRITE_SCALE;

        assert_eq!(vertices.len(), 6);
        // 0 left-top, 1 right-top, 2 right-bottom, 5 left-bottom; 3 and 4 repeat 0 and 2 to close
        // the second triangle, which is what makes this a triangle LIST with no index buffer.
        assert_eq!(vertices[0].position, [10.0 - extent, 20.0, 30.0 + extent]);
        assert_eq!(vertices[1].position, [10.0 + extent, 20.0, 30.0 + extent]);
        assert_eq!(vertices[2].position, [10.0 + extent, 20.0, 30.0 - extent]);
        assert_eq!(vertices[3].position, vertices[0].position);
        assert_eq!(vertices[4].position, vertices[2].position);
        assert_eq!(vertices[5].position, [10.0 - extent, 20.0, 30.0 - extent]);

        // The quad is centred on the particle: the six corners average back to its position.
        let mean = vertices.iter().fold([0.0f32; 3], |acc, vertex| {
            [
                acc[0] + vertex.position[0] / 6.0,
                acc[1] + vertex.position[1] / 6.0,
                acc[2] + vertex.position[2] / 6.0,
            ]
        });
        for (value, expected) in mean.iter().zip(sprite().position.iter()) {
            assert!((value - expected).abs() < 1e-3, "{mean:?}");
        }
    }

    /// The billboard follows whatever axes it is handed -- a tilted camera tilts the quad, which is
    /// the whole point of rebuilding it every frame.
    #[test]
    fn the_quad_lies_in_the_plane_of_the_axes_it_is_given() {
        let right = [0.0, 1.0, 0.0];
        let up = [0.0, 0.0, 1.0];
        let vertices = sprite_vertices(&sprite(), right, up);
        let extent = 0.5 * SPRITE_SCALE;
        // With right = +Y the quad no longer spans X at all, and spans Y instead.
        assert_eq!(vertices[1].position, [10.0, 20.0 + extent, 30.0 + extent]);
        assert_eq!(vertices[5].position, [10.0, 20.0 - extent, 30.0 - extent]);
    }

    /// ⭐ KDR-48: декаль (`MarkEffect`) игнорирует камеру и лежит на ЗЕМЛЕ -- базис квада
    /// (+X, +Y), z всех вершин равен z центра.
    #[test]
    fn a_ground_flat_sprite_ignores_the_camera_and_lies_on_the_ground_plane() {
        let mut sprite = sprite();
        sprite.orientation = SpriteOrientation::GroundFlat;
        // ⭐ Глазная доводка 10.09: декаль НЕ умножается на камерный SPRITE_SCALE — её Radius
        // из данных уже мировые единицы (blackmark Radius=1.0 ≈ гекс).
        let extent = 0.5;
        // Камера «повёрнута» -- билборд бы лёг по ней, декаль нет.
        let vertices = sprite_vertices(&sprite, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        for vertex in &vertices {
            assert_eq!(vertex.position[2], 30.0, "z не меняется: {vertex:?}");
            assert!(
                (vertex.position[0] - 10.0).abs() <= extent * 1.001,
                "квад расползается по X: {vertex:?}"
            );
            assert!(
                (vertex.position[1] - 20.0).abs() <= extent * 1.001,
                "квад расползается по Y: {vertex:?}"
            );
        }
        // Углы доходят ровно до extent по обеим осям земли (right-top / left-bottom).
        assert_eq!(vertices[1].position, [10.0 + extent, 20.0 + extent, 30.0]);
        assert_eq!(vertices[5].position, [10.0 - extent, 20.0 - extent, 30.0]);
    }

    /// ⭐ Тело рендера прочитано (`sub_4DE0F0`): квад `Segment` — трапеция вдоль оси,
    /// поперечина = `cross(axis, МИРОВОЙ up)` — строго горизонтальна (y-смещений нет при
    /// горизонтальной оси), ПОЛУширины концов: голова `width_first`, хвост `width_second`
    /// (полная ширина = 2W). Камера в построении не участвует вовсе.
    #[test]
    fn a_segment_sprite_is_a_trapezoid_across_the_world_up_not_the_camera() {
        let mut sprite = sprite();
        sprite.orientation = SpriteOrientation::Segment {
            axis: [1.0, 0.0, 0.0],
            length: 2.0,
            width_first: 0.05,
            width_second: 0.08,
        };
        // Камера «повёрнута» — билборд лёг бы по ней, трассер нет.
        let vertices = sprite_vertices(&sprite, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);

        // side = cross((1,0,0),(0,1,0)) = (0,0,1): поперечина по Z, y-смещений нет,
        // вертикальная лента.
        let heads: Vec<_> = vertices.iter().filter(|v| v.position[0] > 10.5).collect();
        let tails: Vec<_> = vertices.iter().filter(|v| v.position[0] < 9.5).collect();
        assert_eq!(heads.len(), 3, "три вершины головного конца");
        assert_eq!(tails.len(), 3, "три вершины хвостового конца");
        // Голова на x = 11 = 10 + length/2, полуширина 0.05 (полная 2*0.05 = 0.1);
        // хвост на x = 9, полуширина 0.08.
        for vertex in &heads {
            assert_eq!(
                vertex.position[1], 20.0,
                "поперечина ⊥ мировому up: {vertex:?}"
            );
            assert!((vertex.position[0] - 11.0).abs() < 1e-6, "{vertex:?}");
            assert!(
                (vertex.position[2] - 30.0).abs() <= 0.05 + 1e-6,
                "полуширина головы: {vertex:?}"
            );
        }
        for vertex in &tails {
            assert_eq!(
                vertex.position[1], 20.0,
                "поперечина ⊥ мировому up: {vertex:?}"
            );
            assert!((vertex.position[0] - 9.0).abs() < 1e-6, "{vertex:?}");
            assert!(
                (vertex.position[2] - 30.0).abs() <= 0.08 + 1e-6,
                "полуширина хвоста: {vertex:?}"
            );
        }
        // Оба знака поперечины на каждом конце — квад, а не линия.
        assert!(heads.iter().any(|v| v.position[2] > 30.0));
        assert!(heads.iter().any(|v| v.position[2] < 30.0));
        assert!(tails.iter().any(|v| v.position[2] > 30.0));
        assert!(tails.iter().any(|v| v.position[2] < 30.0));
        // UV приклеены к штриху: у ГОЛОВЫ u=0, у ХВОСТА u=1 (`sub_4DEB20`; прежняя
        // зеркальная ориентация снята).
        for vertex in &heads {
            assert_eq!(vertex.uv[0], sprite.uv[0], "голова u=0: {vertex:?}");
        }
        for vertex in &tails {
            assert_eq!(vertex.uv[0], sprite.uv[2], "хвост u=1: {vertex:?}");
        }
    }

    /// Вырождение `axis ∥ мировому up` (вертикальный выстрел): у оригинала квад честно
    /// схлопывается в линию (perp = 0); порт рисует фолбэк-поперечину от +X —
    /// cross((0,1,0),(1,0,0)) = (0,0,−1), вершины конечны, квад по-прежнему вытянут вдоль
    /// оси. Расхождение записано в `oracle/KNOWN_DIVERGENCES.md`.
    #[test]
    fn a_segment_parallel_to_the_world_up_falls_back_without_nan() {
        let mut sprite = sprite();
        sprite.orientation = SpriteOrientation::Segment {
            axis: [0.0, 1.0, 0.0],
            length: 2.0,
            width_first: 0.05,
            width_second: 0.08,
        };
        let vertices = sprite_vertices(&sprite, [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        for vertex in &vertices {
            for component in vertex.position {
                assert!(component.is_finite(), "фолбэк без NaN: {vertex:?}");
            }
        }
        // Фолбэк-поперечина по Z (±полуширина), вдоль оси — по Y: хвост y=19, голова y=21.
        assert_eq!(vertices[0].position, [10.0, 19.0, 30.0 - 0.08]);
        assert_eq!(vertices[2].position, [10.0, 21.0, 30.0 + 0.05]);
    }

    /// `rgbGen vertex` / `alphaGen vertex` read the colour off the vertex, and the original writes
    /// the SAME packed colour into all six -- a quad with colour on only the first vertex would be
    /// interpolated into a gradient across the sprite.
    #[test]
    fn every_vertex_of_a_quad_carries_the_particles_colour() {
        let sprite = sprite();
        let vertices = sprite_vertices(&sprite, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        for vertex in &vertices {
            assert_eq!(vertex.color, sprite.color);
        }
    }

    /// The UVs pair with the corners: `(u0,v0)` at the top-left corner and so on around the quad,
    /// with 3 and 4 repeating 0 and 2 exactly as the positions do.
    #[test]
    fn the_uv_rectangle_maps_onto_the_corners_in_the_originals_order() {
        let sprite = sprite();
        let vertices = sprite_vertices(&sprite, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let [u0, v0, u1, v1] = sprite.uv;
        let uvs: Vec<[f32; 2]> = vertices.iter().map(|vertex| vertex.uv).collect();
        assert_eq!(
            uvs,
            vec![[u0, v0], [u1, v0], [u1, v1], [u0, v0], [u1, v1], [u0, v1],]
        );
    }

    /// A zero-size particle still produces six vertices, all at its position: the pass must not
    /// special-case it, because the count of vertices is what the draw call is derived from.
    #[test]
    fn a_zero_size_particle_degenerates_rather_than_disappearing() {
        let mut sprite = sprite();
        sprite.size = 0.0;
        let vertices = sprite_vertices(&sprite, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        for vertex in &vertices {
            assert_eq!(vertex.position, sprite.position);
        }
    }

    /// The vertex struct is what the pipeline's `array_stride` and `vertex_attr_array` claim it is;
    /// a padded or reordered struct would silently shear every quad.
    #[test]
    fn the_vertex_layout_is_tightly_packed() {
        assert_eq!(std::mem::size_of::<ParticleVertex>(), 9 * 4);
        assert_eq!(std::mem::size_of::<MaterialUniform>(), 16);
    }
}
